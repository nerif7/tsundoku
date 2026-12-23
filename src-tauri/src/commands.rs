use crate::data::{self, BackupInfo, ImportPreview, ImportResult, RestoreResult};
use crate::isbn;
use crate::models::{Book, KINDS, OWNERSHIPS};
use rusqlite::{params, Connection, OptionalExtension, Row};
use std::path::PathBuf;
use std::sync::Mutex;
use tauri::{AppHandle, State};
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
    let e = |e: rusqlite::Error| e.to_string();
    match series_id {
        Some(s) => conn.execute("DELETE FROM series_tags WHERE series_id = ?1", [s]).map_err(e)?,
        None => conn.execute("DELETE FROM book_tags WHERE book_id = ?1", [book_id]).map_err(e)?,
    };
    for name in names {
        conn.execute("INSERT OR IGNORE INTO tags (name) VALUES (?1)", [&name]).map_err(e)?;
        let tag: i64 = conn.query_row("SELECT id FROM tags WHERE name = ?1", [&name], |r| r.get(0)).map_err(e)?;
        match series_id {
            Some(s) => conn.execute("INSERT OR IGNORE INTO series_tags VALUES (?1, ?2)", params![s, tag]).map_err(e)?,
            None => conn.execute("INSERT OR IGNORE INTO book_tags VALUES (?1, ?2)", params![book_id, tag]).map_err(e)?,
        };
    }
    Ok(())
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
                        cover_file=COALESCE(?18, cover_file),
                        updated_at=CURRENT_TIMESTAMP
                     WHERE id=?19",
                    params![
                        isbn, book.title.trim(), book.author, book.publisher, book.year, book.pages,
                        book.cover_url, book.description, book.status, book.rating, book.notes,
                        series_id, book.volume, book_kind, clean(&book.language), ownership, loaned_to,
                        clean(&book.cover_file), id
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

#[tauri::command]
pub fn delete_book(id: i64, state: State<DbState>) -> Result<(), String> {
    let conn = state.0.lock().map_err(|e| e.to_string())?;
    conn.execute("DELETE FROM books WHERE id=?1", params![id])
        .map_err(|e| e.to_string())?;
    prune_unused(&conn)
}

// ---------------------------------------------------------------- backup / export / import

/// Backup manual ke folder `backup/` di sebelah `books.db`. Mengembalikan path file backup.
#[tauri::command]
pub fn backup_db(state: State<DbState>, path: State<DbPath>) -> Result<String, String> {
    let conn = state.0.lock().map_err(|e| e.to_string())?;
    let dest = data::backup_manual(&conn, &path.0)?;
    Ok(dest.to_string_lossy().to_string())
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
