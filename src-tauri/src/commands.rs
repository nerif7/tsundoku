use crate::backup::{self, BackupEntry, BackupStatus, CheckResult, CloseCheck};
use crate::cloud::{self, CloudInfo, RemoteBackup, SyncResult};
use crate::covers::{self, CacheResult};
use crate::data::{self, BackupInfo, ImportPreview, ImportResult, RestoreResult};
use crate::isbn;
use crate::models::{Book, SeriesInfo, KINDS, OWNERSHIPS, SERIES_STATUSES};
use rusqlite::{params, Connection, OptionalExtension, Row};
use std::path::PathBuf;
use std::sync::Mutex;
use tauri::{AppHandle, Manager, State};
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_opener::OpenerExt;

pub struct DbState(pub Mutex<Connection>);
/// Lokasi file `books.db` (untuk backup).
pub struct DbPath(pub PathBuf);

/// Kolom buku untuk tampilan. `series` = nama seri, `genre` = tag dipisah koma
/// (untuk volume seri: tag seri-nya), `kind` = jenis efektif (seri dulu, lalu buku).
pub(crate) const SELECT_COLUMNS: &str = "SELECT b.id, b.isbn, b.title, b.author, b.publisher, b.year, b.pages,
    (SELECT group_concat(name, ', ') FROM (
        SELECT t.name AS name FROM tags t
        WHERE (b.series_id IS NOT NULL AND t.id IN (SELECT tag_id FROM series_tags WHERE series_id = b.series_id))
           OR (b.series_id IS NULL AND t.id IN (SELECT tag_id FROM book_tags WHERE book_id = b.id))
        ORDER BY t.name COLLATE NOCASE)) AS genre,
    b.cover_url, b.description, b.status, b.rating, b.notes, b.created_at, b.updated_at,
    s.name, b.volume, COALESCE(s.kind, b.kind), b.language, b.ownership, b.loaned_to, b.cover_file
    FROM books b LEFT JOIN series s ON s.id = b.series_id";

const VALID_STATUSES: [&str; 3] = ["unread", "reading", "finished"];

pub(crate) fn row_to_book(row: &Row) -> rusqlite::Result<Book> {
    Ok(Book {
        id: row.get(0)?,
        isbn: row.get(1)?,
        title: row.get(2)?,
        author: row.get(3)?,
        publisher: row.get(4)?,
        year: row.get(5)?,
        pages: row.get(6)?,
        genre: row.get(7)?,
        cover_url: row.get(8)?,
        description: row.get(9)?,
        status: row.get(10)?,
        rating: row.get(11)?,
        notes: row.get(12)?,
        created_at: row.get(13)?,
        updated_at: row.get(14)?,
        series: row.get(15)?,
        volume: row.get(16)?,
        kind: row.get(17)?,
        language: row.get(18)?,
        ownership: row.get(19)?,
        loaned_to: row.get(20)?,
        cover_file: row.get(21)?,
    })
}

pub(crate) fn get_book_by_id(conn: &Connection, id: i64) -> Result<Book, String> {
    conn.query_row(
        &format!("{SELECT_COLUMNS} WHERE b.id = ?1"),
        params![id],
        row_to_book,
    )
    .map_err(|e| e.to_string())
}

fn clean(s: &Option<String>) -> Option<String> {
    s.as_deref().map(str::trim).filter(|s| !s.is_empty()).map(str::to_string)
}

/// Validasi data sebelum disimpan. Mengembalikan pesan error dalam Bahasa Indonesia
/// supaya bisa langsung ditampilkan di UI.
pub(crate) fn validate(book: &Book) -> Result<(), String> {
    if book.title.trim().is_empty() {
        return Err("Judul tidak boleh kosong.".into());
    }
    if !VALID_STATUSES.contains(&book.status.as_str()) {
        return Err(format!("Status tidak valid: {}", book.status));
    }
    if let Some(r) = book.rating {
        if !(1..=5).contains(&r) {
            return Err("Rating harus antara 1 dan 5.".into());
        }
    }
    if let Some(v) = book.volume {
        if !v.is_finite() || v < 0.0 {
            return Err("Volume tidak valid.".into());
        }
    }
    if let Some(p) = book.pages {
        if p < 0 {
            return Err("Jumlah halaman tidak boleh negatif.".into());
        }
    }
    if let Some(k) = clean(&book.kind) {
        if !KINDS.contains(&k.as_str()) {
            return Err(format!("Jenis buku tidak valid: {k}"));
        }
    }
    if let Some(o) = clean(&book.ownership) {
        if !OWNERSHIPS.contains(&o.as_str()) {
            return Err(format!("Status kepemilikan tidak valid: {o}"));
        }
    }
    Ok(())
}

/// Pemeriksaan tambahan untuk input dari form: ISBN dengan checksum salah ditolak
/// (data dari import/backup tidak diperiksa ini supaya tidak ada buku yang tertolak).
pub(crate) fn validate_form(book: &Book) -> Result<(), String> {
    validate(book)?;
    if let Err(code) = isbn::normalize(book.isbn.as_deref()) {
        return Err(format!(
            "ISBN tidak valid: {code}. Angka terakhirnya tidak cocok (checksum), kemungkinan salah ketik."
        ));
    }
    Ok(())
}

/// ID seri dengan nama ini (tanpa beda huruf besar/kecil); dibuat kalau belum ada.
/// Nama kosong -> `None` (buku lepas).
pub(crate) fn ensure_series(conn: &Connection, name: &Option<String>) -> Result<Option<i64>, String> {
    let Some(name) = clean(name) else { return Ok(None) };
    let found: Option<i64> = conn
        .query_row("SELECT id FROM series WHERE name = ?1", [&name], |r| r.get(0))
        .optional()
        .map_err(|e| e.to_string())?;
    if let Some(id) = found {
        return Ok(Some(id));
    }
    conn.execute("INSERT INTO series (name) VALUES (?1)", [&name])
        .map_err(|e| e.to_string())?;
    Ok(Some(conn.last_insert_rowid()))
}

/// Ganti daftar genre. Genre volume seri disimpan di seri-nya; genre kosong untuk volume seri
/// tidak menghapus genre seri (genre seri diubah lewat seri, bukan lewat satu volume).
pub(crate) fn set_genre(conn: &Connection, book_id: i64, series_id: Option<i64>, genre: &Option<String>) -> Result<(), String> {
    let names: Vec<String> = clean(genre)
        .map(|g| {
            g.split([',', ';'])
                .map(str::trim)
                .filter(|n| !n.is_empty())
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();
    if series_id.is_some() && names.is_empty() {
        return Ok(());
    }
    replace_tags(conn, book_id, series_id, &names)
}

/// Ganti seluruh genre seri (`series_id` = Some) atau buku lepas dengan `names`.
/// Daftar kosong menghapus semua genre-nya.
fn replace_tags(conn: &Connection, book_id: i64, series_id: Option<i64>, names: &[String]) -> Result<(), String> {
    let e = |e: rusqlite::Error| e.to_string();
    match series_id {
        Some(s) => conn.execute("DELETE FROM series_tags WHERE series_id = ?1", [s]).map_err(e)?,
        None => conn.execute("DELETE FROM book_tags WHERE book_id = ?1", [book_id]).map_err(e)?,
    };
    for name in names.iter().map(|n| n.trim()).filter(|n| !n.is_empty()) {
        conn.execute("INSERT OR IGNORE INTO tags (name) VALUES (?1)", [name]).map_err(e)?;
        let tag: i64 = conn.query_row("SELECT id FROM tags WHERE name = ?1", [name], |r| r.get(0)).map_err(e)?;
        match series_id {
            Some(s) => conn.execute("INSERT OR IGNORE INTO series_tags VALUES (?1, ?2)", params![s, tag]).map_err(e)?,
            None => conn.execute("INSERT OR IGNORE INTO book_tags VALUES (?1, ?2)", params![book_id, tag]).map_err(e)?,
        };
    }
    Ok(())
}

// ---------------------------------------------------------------- seri & genre

fn validate_series(s: &SeriesInfo) -> Result<(), String> {
    if s.name.trim().is_empty() {
        return Err("Nama seri tidak boleh kosong.".into());
    }
    if let Some(k) = clean(&s.kind) {
        if !KINDS.contains(&k.as_str()) {
            return Err(format!("Jenis buku tidak valid: {k}"));
        }
    }
    if let Some(st) = clean(&s.status) {
        if !SERIES_STATUSES.contains(&st.as_str()) {
            return Err(format!("Status terbit tidak valid: {st}"));
        }
    }
    if let Some(v) = s.latest_volume {
        if !v.is_finite() || v < 0.0 {
            return Err("Volume terakhir terbit tidak valid.".into());
        }
    }
    Ok(())
}

/// Ubah data satu seri, termasuk namanya dan seluruh genre-nya (`tags` menggantikan
/// genre lama; daftar kosong = tanpa genre). Nama yang sudah dipakai seri lain ditolak;
/// mengganti huruf besar/kecil nama seri sendiri boleh.
pub(crate) fn save_series(conn: &Connection, id: i64, s: &SeriesInfo) -> Result<(), String> {
    validate_series(s)?;
    let e = |e: rusqlite::Error| e.to_string();
    let name = s.name.trim();
    let taken: Option<String> = conn
        .query_row("SELECT name FROM series WHERE name = ?1 AND id <> ?2", params![name, id], |r| r.get(0))
        .optional()
        .map_err(e)?;
    if let Some(other) = taken {
        return Err(format!(
            "Sudah ada seri bernama \"{other}\". Pindahkan volumenya lewat form buku kalau ingin menggabungkan."
        ));
    }
    let changed = conn
        .execute(
            "UPDATE series SET name = ?1, original_title = ?2, kind = COALESCE(?3, kind),
                status = COALESCE(?4, status), latest_volume = ?5, follow = COALESCE(?6, follow),
                description = ?7, notes = ?8, updated_at = CURRENT_TIMESTAMP
             WHERE id = ?9",
            params![
                name,
                clean(&s.original_title),
                clean(&s.kind),
                clean(&s.status),
                s.latest_volume,
                s.follow.map(i64::from),
                clean(&s.description),
                clean(&s.notes),
                id
            ],
        )
        .map_err(e)?;
    if changed == 0 {
        return Err(format!("Seri dengan id {id} tidak ditemukan."));
    }
    replace_tags(conn, 0, Some(id), &s.tags)?;
    prune_unused(conn)
}

/// Satu genre dengan jumlah pemakaiannya (untuk "Kelola genre").
#[derive(Debug, serde::Serialize, PartialEq)]
pub struct TagStat {
    pub name: String,
    /// Seri yang memakai genre ini.
    pub series: i64,
    /// Buku yang terkena: volume dari seri itu + buku lepas dengan genre ini.
    pub books: i64,
}

pub(crate) fn tag_stats(conn: &Connection) -> Result<Vec<TagStat>, String> {
    let mut stmt = conn
        .prepare(
            "SELECT t.name,
                (SELECT COUNT(*) FROM series_tags st WHERE st.tag_id = t.id),
                (SELECT COUNT(*) FROM books b JOIN series_tags st ON st.series_id = b.series_id WHERE st.tag_id = t.id)
                  + (SELECT COUNT(*) FROM book_tags bt WHERE bt.tag_id = t.id)
             FROM tags t ORDER BY t.name COLLATE NOCASE",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], |r| Ok(TagStat { name: r.get(0)?, series: r.get(1)?, books: r.get(2)? }))
        .map_err(|e| e.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;
    Ok(rows)
}

fn tag_id(conn: &Connection, name: &str) -> Result<Option<i64>, String> {
    conn.query_row("SELECT id FROM tags WHERE name = ?1", [name.trim()], |r| r.get(0))
        .optional()
        .map_err(|e| e.to_string())
}

/// Ganti nama genre. Kalau nama baru sudah dipakai genre lain (tanpa beda huruf besar/kecil),
/// keduanya digabung: semua seri dan buku dengan genre lama pindah ke genre itu.
/// Hasil: `true` kalau digabung.
pub(crate) fn rename_tag_inner(conn: &Connection, old: &str, new: &str) -> Result<bool, String> {
    let new = new.trim();
    if new.is_empty() {
        return Err("Nama genre tidak boleh kosong.".into());
    }
    if new.contains([',', ';']) {
        return Err("Nama genre tidak boleh berisi koma atau titik koma.".into());
    }
    let e = |e: rusqlite::Error| e.to_string();
    let from = tag_id(conn, old)?.ok_or_else(|| format!("Genre \"{old}\" tidak ditemukan."))?;
    match tag_id(conn, new)? {
        Some(to) if to != from => {
            conn.execute(
                "INSERT OR IGNORE INTO series_tags (series_id, tag_id) SELECT series_id, ?2 FROM series_tags WHERE tag_id = ?1",
                params![from, to],
            )
            .map_err(e)?;
            conn.execute(
                "INSERT OR IGNORE INTO book_tags (book_id, tag_id) SELECT book_id, ?2 FROM book_tags WHERE tag_id = ?1",
                params![from, to],
            )
            .map_err(e)?;
            conn.execute("DELETE FROM series_tags WHERE tag_id = ?1", [from]).map_err(e)?;
            conn.execute("DELETE FROM book_tags WHERE tag_id = ?1", [from]).map_err(e)?;
            conn.execute("DELETE FROM tags WHERE id = ?1", [from]).map_err(e)?;
            Ok(true)
        }
        _ => {
            conn.execute("UPDATE tags SET name = ?1 WHERE id = ?2", params![new, from]).map_err(e)?;
            Ok(false)
        }
    }
}

/// Hapus genre dari semua seri dan buku.
pub(crate) fn delete_tag_inner(conn: &Connection, name: &str) -> Result<(), String> {
    let e = |e: rusqlite::Error| e.to_string();
    let id = tag_id(conn, name)?.ok_or_else(|| format!("Genre \"{name}\" tidak ditemukan."))?;
    conn.execute("DELETE FROM series_tags WHERE tag_id = ?1", [id]).map_err(e)?;
    conn.execute("DELETE FROM book_tags WHERE tag_id = ?1", [id]).map_err(e)?;
    conn.execute("DELETE FROM tags WHERE id = ?1", [id]).map_err(e)?;
    prune_unused(conn)
}

/// Semua nama genre, urut abjad (untuk saran saat mengetik).
pub(crate) fn all_tags(conn: &Connection) -> Result<Vec<String>, String> {
    let mut stmt = conn
        .prepare("SELECT name FROM tags ORDER BY name COLLATE NOCASE")
        .map_err(|e| e.to_string())?;
    let tags = stmt
        .query_map([], |r| r.get(0))
        .map_err(|e| e.to_string())?
        .collect::<Result<Vec<String>, _>>()
        .map_err(|e| e.to_string())?;
    Ok(tags)
}

/// Hapus seri tanpa buku yang juga tidak punya data apa pun, dan tag yang tidak dipakai.
pub(crate) fn prune_unused(conn: &Connection) -> Result<(), String> {
    conn.execute_batch(
        "DELETE FROM series
         WHERE id NOT IN (SELECT series_id FROM books WHERE series_id IS NOT NULL)
           AND id NOT IN (SELECT series_id FROM series_tags)
           AND original_title IS NULL AND description IS NULL AND notes IS NULL AND latest_volume IS NULL;
         DELETE FROM tags
         WHERE id NOT IN (SELECT tag_id FROM series_tags) AND id NOT IN (SELECT tag_id FROM book_tags);",
    )
    .map_err(|e| e.to_string())
}

/// Simpan buku (baru kalau `id` = None, ubah kalau ada) dan kembalikan ID-nya.
///
/// - ISBN dirapikan (validasi sudah dilakukan `validate`).
/// - Seri dibuat otomatis kalau belum ada; jenis buku volume seri disimpan di seri.
/// - Field yang tidak dikirim tampilan (`None`) untuk language/ownership/cover_file tidak
///   mengubah nilai yang tersimpan, supaya form lama tidak menghapus data baru.
/// - `created_at` hanya dipakai saat membuat buku baru (mis. dari import).
pub(crate) fn save_book(conn: &Connection, book: &Book, id: Option<i64>) -> Result<i64, String> {
    let e = |e: rusqlite::Error| e.to_string();
    // Dirapikan saja; checksum sudah diperiksa `validate_form` untuk input dari form.
    let isbn = isbn::normalize(book.isbn.as_deref()).unwrap_or_else(Some);
    let series_id = ensure_series(conn, &book.series)?;
    let kind = clean(&book.kind);
    if let (Some(s), Some(k)) = (series_id, &kind) {
        conn.execute("UPDATE series SET kind = ?1, updated_at = CURRENT_TIMESTAMP WHERE id = ?2 AND kind <> ?1", params![k, s])
            .map_err(e)?;
    }
    // Volume seri tidak menyimpan jenis sendiri (ikut seri).
    let book_kind = if series_id.is_some() { None } else { kind.clone() };
    let ownership = clean(&book.ownership);
    let loaned_to = if ownership.as_deref() == Some("loaned") { clean(&book.loaned_to) } else { None };

    // Sampul lokal: `cover_file` = "" dari form berarti "hapus sampul". Kalau link sampul
    // diganti, file lokal lama dilepas (sampul baru diunduh oleh `covers`).
    let clear_cover = book.cover_file.as_deref() == Some("");

    let id = match id {
        None => {
            conn.execute(
                "INSERT INTO books (isbn, title, author, publisher, year, pages, cover_url, description, status,
                    rating, notes, series_id, volume, kind, language, ownership, loaned_to, cover_file,
                    created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13,
                    CASE WHEN ?12 IS NULL THEN COALESCE(?14, 'light_novel') END,
                    COALESCE(?15, 'id'), COALESCE(?16, 'owned'), ?17, ?18,
                    COALESCE(?19, CURRENT_TIMESTAMP), CURRENT_TIMESTAMP)",
                params![
                    isbn, book.title.trim(), book.author, book.publisher, book.year, book.pages,
                    book.cover_url, book.description, book.status, book.rating, book.notes,
                    series_id, book.volume, book_kind, clean(&book.language), ownership, loaned_to,
                    clean(&book.cover_file), book.created_at
                ],
            )
            .map_err(e)?;
            conn.last_insert_rowid()
        }
        Some(id) => {
            let changed = conn
                .execute(
                    "UPDATE books SET isbn=?1, title=?2, author=?3, publisher=?4, year=?5, pages=?6,
                        cover_url=?7, description=?8, status=?9, rating=?10, notes=?11, series_id=?12,
                        volume=?13,
                        kind=CASE WHEN ?12 IS NOT NULL THEN NULL ELSE COALESCE(?14, kind, 'light_novel') END,
                        language=COALESCE(?15, language),
                        ownership=COALESCE(?16, ownership),
                        loaned_to=CASE WHEN ?16 IS NULL THEN loaned_to ELSE ?17 END,
                        cover_file=CASE
                            WHEN ?20 THEN NULL
                            WHEN cover_url IS ?7 THEN COALESCE(?18, cover_file)
                            ELSE ?18 END,
                        updated_at=CURRENT_TIMESTAMP
                     WHERE id=?19",
                    params![
                        isbn, book.title.trim(), book.author, book.publisher, book.year, book.pages,
                        book.cover_url, book.description, book.status, book.rating, book.notes,
                        series_id, book.volume, book_kind, clean(&book.language), ownership, loaned_to,
                        clean(&book.cover_file), id, clear_cover
                    ],
                )
                .map_err(e)?;
            if changed == 0 {
                return Err(format!("Buku dengan id {id} tidak ditemukan."));
            }
            id
        }
    };
    set_genre(conn, id, series_id, &book.genre)?;
    prune_unused(conn)?;
    Ok(id)
}

#[tauri::command]
pub fn get_books(state: State<DbState>) -> Result<Vec<Book>, String> {
    let conn = state.0.lock().map_err(|e| e.to_string())?;
    let mut stmt = conn
        .prepare(&format!("{SELECT_COLUMNS} ORDER BY b.created_at DESC, b.id DESC"))
        .map_err(|e| e.to_string())?;

    let books = stmt
        .query_map([], row_to_book)
        .map_err(|e| e.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;

    Ok(books)
}

/// Menyimpan buku baru dan mengembalikan baris lengkap dari database
/// (termasuk `created_at` / `updated_at` yang diisi SQLite).
#[tauri::command]
pub fn add_book(mut book: Book, state: State<DbState>) -> Result<Book, String> {
    validate_form(&book)?;
    book.created_at = None;
    let mut conn = state.0.lock().map_err(|e| e.to_string())?;
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    let id = save_book(&tx, &book, None)?;
    tx.commit().map_err(|e| e.to_string())?;
    get_book_by_id(&conn, id)
}

/// Memperbarui buku dan mengembalikan baris lengkap yang sudah tersimpan.
#[tauri::command]
pub fn update_book(book: Book, state: State<DbState>) -> Result<Book, String> {
    let id = book.id.ok_or("ID buku tidak ada.")?;
    validate_form(&book)?;
    let mut conn = state.0.lock().map_err(|e| e.to_string())?;
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    save_book(&tx, &book, Some(id))?;
    tx.commit().map_err(|e| e.to_string())?;
    get_book_by_id(&conn, id)
}

/// Hapus permanen. Isi lengkap buku dicatat dulu ke `backup/terhapus.jsonl`; kalau
/// pencatatan gagal, buku tidak dihapus. (Tombol Batalkan 5 detik ada di tampilan:
/// command ini baru dipanggil setelah waktunya habis.)
#[tauri::command]
pub fn delete_book(id: i64, state: State<DbState>, path: State<DbPath>) -> Result<(), String> {
    let conn = state.0.lock().map_err(|e| e.to_string())?;
    delete_book_logged(&conn, &path.0, id)
}

pub(crate) fn delete_book_logged(conn: &Connection, db_path: &std::path::Path, id: i64) -> Result<(), String> {
    let book = get_book_by_id(conn, id)?;
    data::log_deleted(conn, db_path, &book)?;
    conn.execute("DELETE FROM books WHERE id=?1", params![id])
        .map_err(|e| e.to_string())?;
    prune_unused(conn)
}

#[tauri::command]
pub fn get_series(state: State<DbState>) -> Result<Vec<SeriesInfo>, String> {
    let conn = state.0.lock().map_err(|e| e.to_string())?;
    data::all_series(&conn)
}

#[tauri::command]
pub fn get_tag_stats(state: State<DbState>) -> Result<Vec<TagStat>, String> {
    let conn = state.0.lock().map_err(|e| e.to_string())?;
    tag_stats(&conn)
}

/// Ganti nama atau gabungkan genre; `true` kalau digabung dengan genre yang sudah ada.
#[tauri::command]
pub fn rename_tag(old: String, new: String, state: State<DbState>) -> Result<bool, String> {
    let mut conn = state.0.lock().map_err(|e| e.to_string())?;
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    let merged = self::rename_tag_inner(&tx, &old, &new)?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok(merged)
}

#[tauri::command]
pub fn delete_tag(name: String, state: State<DbState>) -> Result<(), String> {
    let mut conn = state.0.lock().map_err(|e| e.to_string())?;
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    self::delete_tag_inner(&tx, &name)?;
    tx.commit().map_err(|e| e.to_string())
}

/// Buku di `backup/terhapus.jsonl`, terbaru dulu.
#[tauri::command]
pub fn get_deleted_books(state: State<DbState>, path: State<DbPath>) -> Result<Vec<data::DeletedEntry>, String> {
    let conn = state.0.lock().map_err(|e| e.to_string())?;
    data::deleted_books(&conn, &path.0)
}

/// "Tambahkan kembali": buku dari baris ke-`index` di `terhapus.jsonl` disimpan sebagai buku baru.
#[tauri::command]
pub fn restore_deleted_book(index: usize, state: State<DbState>, path: State<DbPath>) -> Result<Book, String> {
    let mut conn = state.0.lock().map_err(|e| e.to_string())?;
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    let id = data::restore_deleted(&tx, &path.0, index)?;
    tx.commit().map_err(|e| e.to_string())?;
    get_book_by_id(&conn, id)
}

#[tauri::command]
pub fn get_tags(state: State<DbState>) -> Result<Vec<String>, String> {
    let conn = state.0.lock().map_err(|e| e.to_string())?;
    all_tags(&conn)
}

/// Simpan perubahan seri dan kembalikan datanya yang tersimpan.
#[tauri::command]
pub fn update_series(id: i64, series: SeriesInfo, state: State<DbState>) -> Result<SeriesInfo, String> {
    let mut conn = state.0.lock().map_err(|e| e.to_string())?;
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    save_series(&tx, id, &series)?;
    tx.commit().map_err(|e| e.to_string())?;
    data::all_series(&conn)?
        .into_iter()
        .find(|s| s.id == Some(id))
        .ok_or_else(|| format!("Seri dengan id {id} tidak ditemukan."))
}

// ---------------------------------------------------------------- backup / export / import

/// Backup manual ke folder `backup/` di sebelah `books.db`. Mengembalikan path file backup.
#[tauri::command]
pub fn backup_db(state: State<DbState>, path: State<DbPath>) -> Result<String, String> {
    let conn = state.0.lock().map_err(|e| e.to_string())?;
    let dest = data::backup_manual(&conn, &path.0)?;
    Ok(dest.to_string_lossy().to_string())
}

/// Jalankan pekerjaan backup di thread terpisah supaya tampilan tidak tertahan.
async fn with_db<T: Send + 'static>(
    app: AppHandle,
    f: impl FnOnce(&Connection, &std::path::Path) -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<DbState>();
        let path = app.state::<DbPath>();
        let conn = state.0.lock().map_err(|e| e.to_string())?;
        f(&conn, &path.0)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Backup otomatis saat aplikasi dibuka (sekali sehari, hanya kalau data berubah).
/// `None` = tidak perlu backup.
#[tauri::command]
pub async fn auto_backup(app: AppHandle) -> Result<Option<BackupEntry>, String> {
    with_db(app, backup::auto_on_open).await
}

#[tauri::command]
pub async fn backup_status(app: AppHandle) -> Result<BackupStatus, String> {
    with_db(app, |conn, path| backup::status(conn, path, cloud::is_configured(conn))).await
}

/// Dipanggil saat jendela akan ditutup: apakah ada perubahan sejak backup terakhir.
#[tauri::command]
pub async fn close_check(app: AppHandle) -> Result<CloseCheck, String> {
    with_db(app, backup::close_check).await
}

/// "Backup & tutup" di dialog pengingat.
#[tauri::command]
pub async fn backup_on_close(app: AppHandle) -> Result<Option<BackupEntry>, String> {
    with_db(app, |conn, path| backup::create(conn, path, backup::Kind::Close, false)).await
}

/// "Periksa semua backup".
#[tauri::command]
pub async fn check_backups(app: AppHandle) -> Result<Vec<CheckResult>, String> {
    with_db(app, |_, path| Ok(backup::check_all(path))).await
}

// ---------------------------------------------------------------- sampul lokal

/// Simpan sampul satu buku ke `covers\` (dipanggil setelah buku disimpan). Mengembalikan
/// buku yang sudah diperbarui, atau `None` kalau tidak ada yang perlu dikerjakan.
#[tauri::command]
pub async fn cache_cover(app: AppHandle, id: i64) -> Result<Option<Book>, String> {
    let r = cache_covers(app.clone(), Some(id)).await?;
    if r.saved == 0 {
        if let Some(reason) = r.failed.first() {
            return Err(format!("Sampul tidak tersimpan lokal: {reason}"));
        }
        return Ok(None);
    }
    with_db(app, move |conn, _| get_book_by_id(conn, id).map(Some)).await
}

/// "Unduh semua sampul": semua buku yang belum punya file sampul lokal, satu per satu.
#[tauri::command]
pub async fn cache_missing_covers(app: AppHandle) -> Result<CacheResult, String> {
    cache_covers(app, None).await
}

/// Database hanya dikunci saat membaca daftar dan mencatat hasil, tidak selama mengunduh.
async fn cache_covers(app: AppHandle, only_id: Option<i64>) -> Result<CacheResult, String> {
    let (jobs, cloud_client) = with_db(app.clone(), move |conn, path| {
        let jobs = covers::jobs(conn, path, only_id)?;
        let client = match (cloud::load_config(conn)?, cloud::load_keys().ok().flatten()) {
            (Some(cfg), Some(keys)) if jobs.iter().any(|j| j.cover_file.is_some()) => Some(cloud::Client::new(&cfg, keys)),
            _ => None,
        };
        Ok((jobs, client))
    })
    .await?;
    let mut result = CacheResult::default();
    for (i, job) in jobs.into_iter().enumerate() {
        if i > 0 {
            // Jeda pendek supaya tidak membanjiri server gambar.
            tokio_sleep(300).await;
        }
        let path = app.state::<DbPath>().0.clone();
        let client = cloud_client.as_ref().map(|c| c.clone());
        let j = job.clone();
        let fetched = tauri::async_runtime::spawn_blocking(move || covers::fetch(&j, &path, client.as_ref()))
            .await
            .map_err(|e| e.to_string())?;
        match fetched {
            Ok(name) => {
                let job2 = job.clone();
                if with_db(app.clone(), move |conn, _| covers::apply(conn, &job2, &name)).await? {
                    result.saved += 1;
                }
            }
            Err(reason) => result.failed.push(format!("{}: {reason}", job.title)),
        }
    }
    if only_id.is_none() {
        with_db(app, |conn, path| covers::prune_unused(conn, path)).await?;
    }
    Ok(result)
}

async fn tokio_sleep(ms: u64) {
    let _ = tauri::async_runtime::spawn_blocking(move || std::thread::sleep(std::time::Duration::from_millis(ms))).await;
}

// ---------------------------------------------------------------- Pantau terbitan (Gramedia)

/// Pratinjau hanya-baca: cek seri yang diikuti di Gramedia dan tampilkan hasil penyaring.
/// Database hanya dibaca sebentar di awal, lalu dilepas selama jaringan berjalan.
/// Tidak ada yang disimpan (plan.md → D15, tahap 2).
#[tauri::command]
pub async fn gramedia_preview(app: AppHandle) -> Result<Vec<crate::gramedia::SeriesPreview>, String> {
    let inputs = with_db(app.clone(), |conn, _| crate::gramedia::inputs(conn)).await?;
    let out = tauri::async_runtime::spawn_blocking(move || crate::gramedia::preview_live(inputs))
        .await
        .map_err(|e| e.to_string())?;
    // Seri tanpa nomor yang baru pertama dicek: catat produknya sebagai dikenal (status.*,
    // bukan data koleksi, tidak memicu pengingat backup).
    let copy = out.clone();
    with_db(app, move |conn, _| crate::gramedia::persist_first_records(conn, &copy)).await?;
    Ok(out)
}

/// Simpan saran: isi "terbit s/d volume", masukkan volume yang dipilih ke wishlist, dan
/// (seri tanpa nomor) tandai SKU dikenal, semuanya dalam satu transaksi.
/// `expected` = nilai saat pengecekan. Mengembalikan ID buku wishlist yang dibuat.
#[tauri::command]
pub async fn gramedia_apply_latest(
    app: AppHandle,
    series_id: i64,
    volume: f64,
    expected: Option<f64>,
    skus: Vec<String>,
    wishlist: Vec<crate::gramedia::WishItem>,
) -> Result<Vec<i64>, String> {
    with_db(app, move |conn, _| {
        crate::gramedia::apply_suggestion(conn, series_id, volume, expected, &skus, &wishlist)
    })
    .await
}

/// Notifikasi "belum lengkap": seri yang diabaikan sampai ada volume baru.
#[tauri::command]
pub async fn incomplete_dismissed(app: AppHandle) -> Result<Vec<(i64, f64)>, String> {
    with_db(app, |conn, _| crate::gramedia::incomplete_dismissed(conn)).await
}

/// Abaikan seri di notifikasi "belum lengkap" sampai "terbit s/d volume" naik melewati `upto`.
#[tauri::command]
pub async fn dismiss_incomplete(app: AppHandle, series_id: i64, upto: f64) -> Result<(), String> {
    with_db(app, move |conn, _| crate::gramedia::dismiss_incomplete(conn, series_id, upto)).await
}

/// Abaikan saran sampai volume ini.
#[tauri::command]
pub async fn gramedia_ignore(app: AppHandle, series_id: i64, volume: f64) -> Result<(), String> {
    with_db(app, move |conn, _| crate::gramedia::ignore_suggestion(conn, series_id, volume)).await
}

/// Abaikan judul baru (seri tanpa nomor): tandai produknya sebagai dikenal.
#[tauri::command]
pub async fn gramedia_mark_known(app: AppHandle, series_id: i64, skus: Vec<String>) -> Result<(), String> {
    with_db(app, move |conn, _| crate::gramedia::mark_known(conn, series_id, &skus)).await
}

/// "Coba" di panel Atur pencarian: cek satu seri dengan isian sementara, tanpa menyimpan.
#[tauri::command]
pub async fn gramedia_try(
    app: AppHandle,
    series_id: i64,
    keyword: String,
    line: Option<crate::gramedia::Line>,
) -> Result<crate::gramedia::SeriesPreview, String> {
    let input = with_db(app, move |conn, _| {
        let s = crate::gramedia::inputs(conn)?
            .into_iter()
            .find(|s| s.id == series_id)
            .ok_or("Seri tidak ditemukan.")?;
        crate::gramedia::trial_input(s, &keyword, line)
    })
    .await?;
    tauri::async_runtime::spawn_blocking(move || crate::gramedia::preview_live(vec![input]).remove(0))
        .await
        .map_err(|e| e.to_string())
}

/// Simpan cara pencarian satu seri (`keyword`/`line` kosong = bawaan). Hanya pengaturan.
#[tauri::command]
pub async fn gramedia_save_search(
    app: AppHandle,
    series_id: i64,
    keyword: Option<String>,
    line: Option<crate::gramedia::Line>,
) -> Result<(), String> {
    with_db(app, move |conn, _| crate::gramedia::save_search(conn, series_id, keyword.as_deref(), line)).await
}

/// Saklar "Pantau di Gramedia" per seri (hanya pengaturan, bukan data koleksi).
#[tauri::command]
pub async fn gramedia_set_monitor(app: AppHandle, series_id: i64, on: bool) -> Result<(), String> {
    with_db(app, move |conn, _| crate::gramedia::set_monitored(conn, series_id, on)).await
}

// ---------------------------------------------------------------- Cloudflare R2

#[tauri::command]
pub async fn cloud_info(app: AppHandle) -> Result<CloudInfo, String> {
    with_db(app, |conn, _| cloud::info(conn)).await
}

/// Simpan pengaturan R2. Kunci kosong = pakai kunci yang sudah tersimpan.
#[tauri::command]
pub async fn cloud_save(
    app: AppHandle,
    account_id: String,
    bucket: String,
    access_key_id: Option<String>,
    secret_access_key: Option<String>,
) -> Result<(), String> {
    let keys = match (access_key_id, secret_access_key) {
        (Some(a), Some(s)) if !a.trim().is_empty() || !s.trim().is_empty() => {
            Some(cloud::Keys { access_key_id: a, secret_access_key: s })
        }
        _ => None,
    };
    with_db(app, move |conn, _| cloud::save(conn, &account_id, &bucket, keys)).await
}

#[tauri::command]
pub async fn cloud_clear(app: AppHandle) -> Result<(), String> {
    with_db(app, |conn, _| cloud::clear(conn)).await
}

/// Klien R2 dari pengaturan tersimpan (database dibuka sebentar saja).
async fn cloud_client(app: &AppHandle) -> Result<cloud::Client, String> {
    with_db(app.clone(), |conn, _| {
        let config = cloud::load_config(conn)?.ok_or("Cloudflare belum diatur.")?;
        let keys = cloud::load_keys()?.ok_or("Kunci Cloudflare belum disimpan.")?;
        Ok(cloud::Client::new(&config, keys))
    })
    .await
}

#[tauri::command]
pub async fn cloud_test(app: AppHandle) -> Result<(), String> {
    let client = cloud_client(&app).await?;
    tauri::async_runtime::spawn_blocking(move || client.test()).await.map_err(|e| e.to_string())?
}

/// Unggah backup yang belum terunggah. `None` kalau cloud belum diatur.
/// Database hanya dikunci saat menyiapkan data, tidak selama unggahan berjalan.
#[tauri::command]
pub async fn cloud_sync(app: AppHandle) -> Result<Option<SyncResult>, String> {
    let Some(input) = with_db(app.clone(), |conn, _| cloud::prepare(conn)).await? else {
        return Ok(None);
    };
    let path = app.state::<DbPath>().0.clone();
    tauri::async_runtime::spawn_blocking(move || cloud::sync(&path, &input).map(Some))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn cloud_list_backups(app: AppHandle) -> Result<Vec<RemoteBackup>, String> {
    let client = cloud_client(&app).await?;
    tauri::async_runtime::spawn_blocking(move || cloud::list_remote(&client)).await.map_err(|e| e.to_string())?
}

/// Unduh satu snapshot dari R2 ke folder sementara, lalu periksa seperti file backup
/// yang dipilih manual (hasilnya dipakai dialog Pulihkan yang sama).
#[tauri::command]
pub async fn cloud_download_backup(app: AppHandle, key: String) -> Result<BackupInfo, String> {
    if !key.starts_with(cloud::DB_PREFIX) || key.contains("..") {
        return Err("Nama backup tidak valid.".into());
    }
    let client = cloud_client(&app).await?;
    let name = key.trim_start_matches(cloud::DB_PREFIX).to_string();
    let dest = tauri::async_runtime::spawn_blocking(move || -> Result<PathBuf, String> {
        let bytes = client.get(&key)?;
        let dir = std::env::temp_dir().join("tsundoku-dari-cloud");
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let dest = dir.join(&name);
        std::fs::write(&dest, bytes).map_err(|e| format!("Gagal menyimpan unduhan: {e}"))?;
        Ok(dest)
    })
    .await
    .map_err(|e| e.to_string())??;
    let (schema_version, book_count) = data::inspect_backup(&dest)?;
    let current_count = with_db(app, |conn, _| Ok(data::all_books(conn)?.len())).await?;
    Ok(BackupInfo { path: dest.to_string_lossy().to_string(), book_count, schema_version, current_count })
}

#[tauri::command]
pub fn open_backup_folder(app: AppHandle, path: State<DbPath>) -> Result<(), String> {
    let dir = data::backup_dir(&path.0);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    app.opener()
        .open_path(dir.to_string_lossy().to_string(), None::<&str>)
        .map_err(|e| e.to_string())
}

/// Export ke JSON (`format = "json"`, bisa di-import balik) atau CSV (`"csv"`, untuk Excel).
/// Mengembalikan path file, atau `None` kalau user membatalkan dialog.
/// Async supaya dialog tidak memblokir thread utama.
#[tauri::command]
pub async fn export_books(app: AppHandle, state: State<'_, DbState>, format: String) -> Result<Option<String>, String> {
    let (content, date) = {
        let conn = state.0.lock().map_err(|e| e.to_string())?;
        let content = match format.as_str() {
            "json" => data::export_json(&conn)?,
            "csv" => data::export_csv(&conn)?,
            other => return Err(format!("Format export tidak dikenal: {other}")),
        };
        (content, data::local_time(&conn, "%Y-%m-%d")?)
    };
    let (label, ext) = if format == "json" { ("JSON", "json") } else { ("CSV", "csv") };

    let Some(file) = app
        .dialog()
        .file()
        .set_title("Simpan export koleksi")
        .add_filter(label, &[ext])
        .set_file_name(format!("koleksi-buku_{date}.{ext}"))
        .blocking_save_file()
    else {
        return Ok(None);
    };
    let dest = file.into_path().map_err(|e| e.to_string())?;
    std::fs::write(&dest, content).map_err(|e| format!("Gagal menyimpan file: {e}"))?;
    Ok(Some(dest.to_string_lossy().to_string()))
}

/// Pilih file JSON lalu hitung apa yang akan terjadi, tanpa mengubah database.
#[tauri::command]
pub async fn preview_import(app: AppHandle, state: State<'_, DbState>) -> Result<Option<ImportPreview>, String> {
    let Some(file) = app
        .dialog()
        .file()
        .set_title("Pilih file export (.json) atau backup (.db)")
        .add_filter("Export / backup Tsundoku", &["json", "db"])
        .blocking_pick_file()
    else {
        return Ok(None);
    };
    let path = file.into_path().map_err(|e| e.to_string())?;
    let conn = state.0.lock().map_err(|e| e.to_string())?;
    data::preview_import(&conn, &path).map(Some)
}

/// Jalankan import dari file yang sudah di-preview. Backup otomatis dibuat dulu.
#[tauri::command]
pub fn apply_import(
    file_path: String,
    update_changed: bool,
    state: State<DbState>,
    path: State<DbPath>,
) -> Result<ImportResult, String> {
    let mut conn = state.0.lock().map_err(|e| e.to_string())?;
    data::apply_import(&mut conn, &path.0, std::path::Path::new(&file_path), update_changed)
}

/// Pilih file backup `.db` (dialog dibuka di folder backup) dan periksa isinya.
/// Belum mengubah apa pun.
#[tauri::command]
pub async fn pick_restore_file(
    app: AppHandle,
    state: State<'_, DbState>,
    path: State<'_, DbPath>,
) -> Result<Option<BackupInfo>, String> {
    let dir = data::backup_dir(&path.0);
    let mut dialog = app
        .dialog()
        .file()
        .set_title("Pilih file backup untuk dipulihkan")
        .add_filter("Backup Tsundoku", &["db"]);
    if dir.is_dir() {
        dialog = dialog.set_directory(&dir);
    }
    let Some(file) = dialog.blocking_pick_file() else {
        return Ok(None);
    };
    let src = file.into_path().map_err(|e| e.to_string())?;
    let (schema_version, book_count) = data::inspect_backup(&src)?;
    let current_count = {
        let conn = state.0.lock().map_err(|e| e.to_string())?;
        data::all_books(&conn)?.len()
    };
    Ok(Some(BackupInfo {
        path: src.to_string_lossy().to_string(),
        book_count,
        schema_version,
        current_count,
    }))
}

/// Ganti seluruh koleksi dengan isi file backup (backup otomatis dibuat dulu).
#[tauri::command]
pub fn apply_restore(file_path: String, state: State<DbState>, path: State<DbPath>) -> Result<RestoreResult, String> {
    let mut conn = state.0.lock().map_err(|e| e.to_string())?;
    data::restore_backup(&mut conn, &path.0, std::path::Path::new(&file_path))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::tests::test_book;
    use crate::data::{all_series, backup_dir, DELETED_LOG};
    use crate::db::init_db;
    use std::fs;

    fn temp_dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("tsundoku_cmd_{name}_{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    fn series_named(conn: &Connection, name: &str) -> SeriesInfo {
        all_series(conn).unwrap().into_iter().find(|s| s.name == name).unwrap()
    }

    #[test]
    fn edit_seri_ganti_nama_data_dan_genre() {
        let dir = temp_dir("edit_seri");
        let conn = init_db(&dir.join("books.db")).unwrap();
        let mut b = test_book("Hyouka 1", None, "unread", Some("Hyouka"), Some(1.0));
        b.genre = Some("Mystery".into());
        let b1 = save_book(&conn, &b, None).unwrap();
        let b2 = save_book(&conn, &test_book("Hyouka 2", None, "unread", Some("Hyouka"), Some(2.0)), None).unwrap();

        let mut s = series_named(&conn, "Hyouka");
        let id = s.id.unwrap();
        s.name = "Hyouka (Classic Literature Club)".into();
        s.original_title = Some("氷菓".into());
        s.kind = Some("novel".into());
        s.status = Some("ongoing".into());
        s.latest_volume = Some(6.0);
        s.follow = Some(false);
        s.description = Some("  ".into()); // kosong -> NULL
        s.tags = vec!["School".into(), "mystery".into()];
        save_series(&conn, id, &s).unwrap();

        let saved = series_named(&conn, "Hyouka (Classic Literature Club)");
        assert_eq!(saved.id, Some(id));
        assert_eq!(saved.original_title.as_deref(), Some("氷菓"));
        assert_eq!(saved.kind.as_deref(), Some("novel"));
        assert_eq!(saved.status.as_deref(), Some("ongoing"));
        assert_eq!(saved.latest_volume, Some(6.0));
        assert_eq!(saved.follow, Some(false));
        assert_eq!(saved.description, None);
        // "mystery" memakai genre "Mystery" yang sudah ada (tanpa beda huruf).
        assert_eq!(saved.tags, vec!["Mystery", "School"]);
        assert_eq!(all_tags(&conn).unwrap(), vec!["Mystery", "School"]);

        // Kedua volume ikut nama, jenis, dan genre seri.
        for id in [b1, b2] {
            let book = get_book_by_id(&conn, id).unwrap();
            assert_eq!(book.series.as_deref(), Some("Hyouka (Classic Literature Club)"));
            assert_eq!(book.kind.as_deref(), Some("novel"));
            assert_eq!(book.genre.as_deref(), Some("Mystery, School"));
        }

        // Genre dikosongkan -> seri tanpa genre, tag yang tidak dipakai lagi dibuang.
        s.name = "HYOUKA (classic literature club)".into(); // ganti huruf saja boleh
        s.tags.clear();
        save_series(&conn, id, &s).unwrap();
        assert!(series_named(&conn, "HYOUKA (classic literature club)").tags.is_empty());
        assert!(all_tags(&conn).unwrap().is_empty());
    }

    #[test]
    fn edit_seri_menolak_nama_dipakai_dan_isian_salah() {
        let dir = temp_dir("seri_tolak");
        let conn = init_db(&dir.join("books.db")).unwrap();
        save_book(&conn, &test_book("Hyouka 1", None, "unread", Some("Hyouka"), Some(1.0)), None).unwrap();
        save_book(&conn, &test_book("Kino 1", None, "unread", Some("Kino no Tabi"), Some(1.0)), None).unwrap();
        let mut s = series_named(&conn, "Kino no Tabi");
        let id = s.id.unwrap();

        s.name = "hyouka".into();
        assert!(save_series(&conn, id, &s).unwrap_err().contains("Sudah ada seri"));
        s.name = " ".into();
        assert!(save_series(&conn, id, &s).is_err());
        s.name = "Kino no Tabi".into();
        s.kind = Some("komik".into());
        assert!(save_series(&conn, id, &s).is_err());
        s.kind = None;
        s.status = Some("selesai".into());
        assert!(save_series(&conn, id, &s).is_err());
        s.status = None;
        s.latest_volume = Some(-1.0);
        assert!(save_series(&conn, id, &s).is_err());
        assert!(save_series(&conn, 999, &series_named(&conn, "Hyouka")).is_err());
        // Tidak ada yang berubah.
        assert_eq!(series_named(&conn, "Kino no Tabi").latest_volume, None);
    }

    #[test]
    fn hapus_buku_dicatat_di_terhapus_jsonl() {
        let dir = temp_dir("terhapus");
        let db = dir.join("books.db");
        let conn = init_db(&db).unwrap();
        let mut b = test_book("Wee!!!", Some("9786230306433"), "reading", None, None);
        b.genre = Some("Comedy".into());
        b.notes = Some("catatan penting".into());
        let id1 = save_book(&conn, &b, None).unwrap();
        let id2 = save_book(&conn, &test_book("Hyouka 1", None, "unread", Some("Hyouka"), Some(1.0)), None).unwrap();

        delete_book_logged(&conn, &db, id1).unwrap();
        delete_book_logged(&conn, &db, id2).unwrap();
        assert!(get_book_by_id(&conn, id1).is_err());

        let log = fs::read_to_string(backup_dir(&db).join(DELETED_LOG)).unwrap();
        let lines: Vec<serde_json::Value> = log.lines().map(|l| serde_json::from_str(l).unwrap()).collect();
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0]["book"]["title"], "Wee!!!");
        assert_eq!(lines[0]["book"]["genre"], "Comedy");
        assert_eq!(lines[0]["book"]["notes"], "catatan penting");
        assert_eq!(lines[0]["book"]["isbn"], "9786230306433");
        assert_eq!(lines[1]["book"]["series"], "Hyouka");
        assert!(lines[0]["deleted_at"].as_str().unwrap().len() == 19);

        // Isi catatan bisa dibaca balik sebagai Book (untuk "Tambahkan kembali" nanti).
        let back: Book = serde_json::from_value(lines[0]["book"].clone()).unwrap();
        assert_eq!(back.title, "Wee!!!");

        // Buku yang tidak ada: error, catatan tidak bertambah.
        assert!(delete_book_logged(&conn, &db, 999).is_err());
        assert_eq!(fs::read_to_string(backup_dir(&db).join(DELETED_LOG)).unwrap().lines().count(), 2);
    }
    #[test]
    fn kelola_genre_ganti_nama_gabung_dan_hapus() {
        let dir = temp_dir("genre");
        let conn = init_db(&dir.join("books.db")).unwrap();
        let mut h1 = test_book("Hyouka 1", None, "unread", Some("Hyouka"), Some(1.0));
        h1.genre = Some("Mystery, Schol".into()); // salah ketik
        save_book(&conn, &h1, None).unwrap();
        save_book(&conn, &test_book("Hyouka 2", None, "unread", Some("Hyouka"), Some(2.0)), None).unwrap();
        let mut k1 = test_book("Kino 1", None, "unread", Some("Kino"), Some(1.0));
        k1.genre = Some("School, Adventure".into());
        save_book(&conn, &k1, None).unwrap();
        let mut wee = test_book("Wee!!!", None, "unread", None, None);
        wee.genre = Some("schol".into());
        let wee_id = save_book(&conn, &wee, None).unwrap();

        let stat = |name: &str| tag_stats(&conn).unwrap().into_iter().find(|t| t.name == name);
        assert_eq!(stat("Schol"), Some(TagStat { name: "Schol".into(), series: 1, books: 3 })); // 2 volume + 1 buku lepas
        assert_eq!(stat("School").unwrap().books, 1);

        // Ganti nama ke genre yang sudah ada -> digabung.
        assert!(rename_tag_inner(&conn, "schol", "school").unwrap());
        assert!(stat("Schol").is_none());
        assert_eq!(stat("School"), Some(TagStat { name: "School".into(), series: 2, books: 4 }));
        assert_eq!(get_book_by_id(&conn, wee_id).unwrap().genre.as_deref(), Some("School"));
        let hyouka = data::all_series(&conn).unwrap().into_iter().find(|s| s.name == "Hyouka").unwrap();
        assert_eq!(hyouka.tags, vec!["Mystery", "School"]);

        // Ganti nama biasa (termasuk hanya huruf besar/kecil).
        assert!(!rename_tag_inner(&conn, "Mystery", "Misteri").unwrap());
        assert!(!rename_tag_inner(&conn, "misteri", "MISTERI").unwrap());
        assert!(stat("MISTERI").is_some());
        assert!(rename_tag_inner(&conn, "School", " ").is_err());
        assert!(rename_tag_inner(&conn, "School", "A, B").is_err());
        assert!(rename_tag_inner(&conn, "Tidak ada", "X").is_err());

        // Hapus genre dari semua seri & buku.
        delete_tag_inner(&conn, "school").unwrap();
        assert!(stat("School").is_none());
        assert_eq!(get_book_by_id(&conn, wee_id).unwrap().genre, None);
        assert_eq!(all_tags(&conn).unwrap(), vec!["Adventure", "MISTERI"]);
    }

    #[test]
    fn tambahkan_kembali_dari_terhapus_jsonl() {
        let dir = temp_dir("kembali");
        let db = dir.join("books.db");
        let conn = init_db(&db).unwrap();
        let mut b = test_book("Hyouka 3", Some("9786237351337"), "finished", Some("Hyouka"), Some(3.0));
        b.genre = Some("Mystery".into());
        b.notes = Some("catatan".into());
        b.rating = Some(5);
        let id = save_book(&conn, &b, None).unwrap();
        let created: String = conn.query_row("SELECT created_at FROM books WHERE id=?1", [id], |r| r.get(0)).unwrap();
        delete_book_logged(&conn, &db, id).unwrap();
        let other = save_book(&conn, &test_book("Wee!!!", None, "unread", None, None), None).unwrap();
        delete_book_logged(&conn, &db, other).unwrap();
        // Satu baris rusak tidak menghalangi yang lain.
        {
            use std::io::Write;
            let mut f = fs::OpenOptions::new().append(true).open(backup_dir(&db).join(DELETED_LOG)).unwrap();
            writeln!(f, "{{ rusak").unwrap();
        }

        let list = data::deleted_books(&conn, &db).unwrap();
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].book.title, "Wee!!!"); // terbaru dulu
        assert_eq!(list[1].book.title, "Hyouka 3");
        assert!(list.iter().all(|e| !e.exists));

        let new_id = data::restore_deleted(&conn, &db, list[1].index).unwrap();
        assert_ne!(new_id, id);
        let back = get_book_by_id(&conn, new_id).unwrap();
        assert_eq!(back.title, "Hyouka 3");
        assert_eq!(back.series.as_deref(), Some("Hyouka"));
        assert_eq!(back.volume, Some(3.0));
        assert_eq!(back.genre.as_deref(), Some("Mystery"));
        assert_eq!(back.notes.as_deref(), Some("catatan"));
        assert_eq!(back.rating, Some(5));
        assert_eq!(back.isbn.as_deref(), Some("9786237351337"));
        assert_eq!(back.created_at.as_deref(), Some(created.as_str()));
        // Sekarang ditandai sudah ada; catatannya tetap.
        let list = data::deleted_books(&conn, &db).unwrap();
        assert!(list.iter().find(|e| e.book.title == "Hyouka 3").unwrap().exists);
        assert!(data::restore_deleted(&conn, &db, 99).is_err());
        assert!(data::restore_deleted(&conn, &db, 2).is_err()); // baris rusak
    }

}
