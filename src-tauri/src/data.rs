//! Backup, export (JSON/CSV) dan import (JSON) koleksi.
//!
//! Semua fungsi di sini hanya butuh `rusqlite::Connection`, tanpa Tauri,
//! supaya bisa diuji langsung. Dialog file & command Tauri ada di `commands.rs`.

use crate::commands::{ensure_series, prune_unused, row_to_book, save_book, validate, SELECT_COLUMNS};
use crate::isbn;
use crate::db::{migrate, open_db, SCHEMA_VERSION};
use crate::models::{Book, SeriesInfo, KINDS, SERIES_STATUSES};
use rusqlite::{params, Connection, OpenFlags, MAIN_DB};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

/// Folder backup, dibuat di sebelah `books.db`.
pub const BACKUP_DIR: &str = "backup";
/// Versi format file export JSON. Naikkan kalau struktur file berubah.
pub const EXPORT_FORMAT_VERSION: u32 = 2;

// ---------------------------------------------------------------- waktu

/// Waktu lokal dari SQLite (supaya tidak perlu crate tanggal tambahan).
pub fn local_time(conn: &Connection, fmt: &str) -> Result<String, String> {
    conn.query_row("SELECT strftime(?1, 'now', 'localtime')", [fmt], |r| r.get(0))
        .map_err(|e| e.to_string())
}

// ---------------------------------------------------------------- backup

pub fn backup_dir(db_path: &Path) -> PathBuf {
    db_path
        .parent()
        .map(|p| p.join(BACKUP_DIR))
        .unwrap_or_else(|| PathBuf::from(BACKUP_DIR))
}

/// Salin database ke `backup/<prefix>_<tanggal>.db` memakai `VACUUM INTO`
/// (aman walaupun koneksi sedang terbuka). Mengembalikan path file backup.
pub fn backup_with_prefix(conn: &Connection, db_path: &Path, prefix: &str) -> Result<PathBuf, String> {
    let dir = backup_dir(db_path);
    fs::create_dir_all(&dir).map_err(|e| format!("Gagal membuat folder backup: {e}"))?;
    let stamp = local_time(conn, "%Y-%m-%d_%H%M%S")?;

    let mut dest = dir.join(format!("{prefix}_{stamp}.db"));
    let mut n = 2;
    while dest.exists() {
        dest = dir.join(format!("{prefix}_{stamp}_{n}.db"));
        n += 1;
    }
    conn.execute("VACUUM INTO ?1", [dest.to_string_lossy().to_string()])
        .map_err(|e| format!("Gagal membuat backup: {e}"))?;
    Ok(dest)
}

/// Catatan buku yang dihapus, satu baris JSON per buku, di folder backup.
pub const DELETED_LOG: &str = "terhapus.jsonl";

/// Tambahkan satu baris `{"deleted_at": ..., "book": {...}}` ke `backup/terhapus.jsonl`
/// sebelum buku dihapus, supaya buku yang terhapus bisa ditambahkan kembali tanpa
/// memulihkan seluruh backup. File ini tidak pernah dipangkas otomatis.
pub fn log_deleted(conn: &Connection, db_path: &Path, book: &Book) -> Result<(), String> {
    use std::io::Write;
    let dir = backup_dir(db_path);
    fs::create_dir_all(&dir).map_err(|e| format!("Gagal membuat folder backup: {e}"))?;
    let line = serde_json::json!({
        "deleted_at": local_time(conn, "%Y-%m-%d %H:%M:%S")?,
        "book": book,
    });
    let mut file = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join(DELETED_LOG))
        .map_err(|e| format!("Gagal membuka {DELETED_LOG}: {e}"))?;
    writeln!(file, "{line}").map_err(|e| format!("Gagal menulis {DELETED_LOG}: {e}"))
}

/// Satu buku di `terhapus.jsonl`.
#[derive(Debug, Serialize)]
pub struct DeletedEntry {
    /// Nomor baris (mulai 0), untuk `restore_deleted`.
    pub index: usize,
    pub deleted_at: String,
    pub book: Book,
    /// Sudah ada buku dengan judul, seri, dan volume yang sama di koleksi.
    pub exists: bool,
}

fn deleted_lines(db_path: &Path) -> Vec<String> {
    fs::read_to_string(backup_dir(db_path).join(DELETED_LOG))
        .map(|t| t.lines().map(str::to_string).collect())
        .unwrap_or_default()
}

/// Isi `terhapus.jsonl`, terbaru dulu. Baris yang tidak terbaca dilewati.
pub fn deleted_books(conn: &Connection, db_path: &Path) -> Result<Vec<DeletedEntry>, String> {
    let key = |b: &Book| {
        (
            b.title.trim().to_lowercase(),
            b.series.as_deref().unwrap_or("").trim().to_lowercase(),
            b.volume.map(|v| v.to_bits()),
        )
    };
    let current: std::collections::HashSet<_> = all_books(conn)?.iter().map(key).collect();
    let mut out: Vec<DeletedEntry> = deleted_lines(db_path)
        .iter()
        .enumerate()
        .filter_map(|(index, line)| {
            let v: serde_json::Value = serde_json::from_str(line).ok()?;
            let book: Book = serde_json::from_value(v.get("book")?.clone()).ok()?;
            Some(DeletedEntry {
                index,
                deleted_at: v.get("deleted_at").and_then(|d| d.as_str()).unwrap_or("").to_string(),
                exists: current.contains(&key(&book)),
                book,
            })
        })
        .collect();
    out.reverse();
    Ok(out)
}

/// Simpan lagi buku dari baris ke-`index` sebagai buku baru (ID baru, `created_at` asli).
/// `terhapus.jsonl` tidak diubah.
pub fn restore_deleted(conn: &Connection, db_path: &Path, index: usize) -> Result<i64, String> {
    let line = deleted_lines(db_path).into_iter().nth(index).ok_or("Catatan buku terhapus tidak ditemukan.")?;
    let v: serde_json::Value = serde_json::from_str(&line).map_err(|_| "Catatan buku terhapus rusak.")?;
    let mut book: Book =
        serde_json::from_value(v.get("book").cloned().unwrap_or_default()).map_err(|_| "Catatan buku terhapus rusak.")?;
    book.id = None;
    crate::isbn::tidy(&mut book);
    crate::commands::save_book(conn, &book, None)
}

/// Backup manual dari tombol "Backup sekarang" (selalu dibuat, lewat mesin backup:
/// terverifikasi, tercatat di manifest, 10 backup manual terakhir disimpan).
pub fn backup_manual(conn: &Connection, db_path: &Path) -> Result<PathBuf, String> {
    let entry = crate::backup::create(conn, db_path, crate::backup::Kind::Manual, true)?
        .ok_or("Backup manual tidak dibuat.")?;
    Ok(backup_dir(db_path).join(entry.file))
}

// ---------------------------------------------------------------- export

#[derive(Serialize, Deserialize)]
pub struct ExportFile {
    pub app: String,
    pub format_version: u32,
    pub schema_version: i64,
    pub exported_at: String,
    pub book_count: usize,
    pub books: Vec<Book>,
    /// Data per seri (format 2). File format 1 tidak punya ini.
    #[serde(default)]
    pub series: Vec<SeriesInfo>,
}

pub fn all_books(conn: &Connection) -> Result<Vec<Book>, String> {
    let mut stmt = conn
        .prepare(&format!("{SELECT_COLUMNS} ORDER BY b.id"))
        .map_err(|e| e.to_string())?;
    let books = stmt
        .query_map([], row_to_book)
        .map_err(|e| e.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;
    Ok(books)
}

/// Semua seri beserta genre-nya, urut nama.
pub fn all_series(conn: &Connection) -> Result<Vec<SeriesInfo>, String> {
    let e = |e: rusqlite::Error| e.to_string();
    let mut stmt = conn
        .prepare(
            "SELECT s.id, s.name, s.original_title, s.kind, s.status, s.latest_volume, s.follow,
                    s.description, s.notes
             FROM series s ORDER BY s.name COLLATE NOCASE",
        )
        .map_err(e)?;
    let rows = stmt
        .query_map([], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                SeriesInfo {
                    id: Some(r.get(0)?),
                    name: r.get(1)?,
                    original_title: r.get(2)?,
                    kind: r.get(3)?,
                    status: r.get(4)?,
                    latest_volume: r.get(5)?,
                    follow: Some(r.get::<_, i64>(6)? == 1),
                    description: r.get(7)?,
                    notes: r.get(8)?,
                    tags: vec![],
                },
            ))
        })
        .map_err(e)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(e)?;
    let mut tag_stmt = conn
        .prepare(
            "SELECT t.name FROM tags t JOIN series_tags st ON st.tag_id = t.id
             WHERE st.series_id = ?1 ORDER BY t.name COLLATE NOCASE",
        )
        .map_err(e)?;
    let mut out = Vec::with_capacity(rows.len());
    for (id, mut info) in rows {
        info.tags = tag_stmt
            .query_map([id], |r| r.get(0))
            .map_err(e)?
            .collect::<Result<Vec<String>, _>>()
            .map_err(e)?;
        out.push(info);
    }
    Ok(out)
}

pub fn export_json(conn: &Connection) -> Result<String, String> {
    let books = all_books(conn)?;
    let mut series = all_series(conn)?;
    // ID database tidak ikut file: import mencocokkan seri lewat nama.
    series.iter_mut().for_each(|s| s.id = None);
    let file = ExportFile {
        app: "book_manager".into(),
        format_version: EXPORT_FORMAT_VERSION,
        schema_version: SCHEMA_VERSION,
        exported_at: local_time(conn, "%Y-%m-%d %H:%M:%S")?,
        book_count: books.len(),
        books,
        series,
    };
    serde_json::to_string_pretty(&file).map_err(|e| e.to_string())
}

fn csv_field(value: &str) -> String {
    if value.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", value.replace('"', "\"\""))
    } else {
        value.to_string()
    }
}

fn format_volume(v: f64) -> String {
    if v.fract() == 0.0 { format!("{}", v as i64) } else { format!("{v}") }
}

fn status_label(s: &str) -> &str {
    match s {
        "unread" => "Belum Dibaca",
        "reading" => "Sedang Dibaca",
        "finished" => "Selesai",
        other => other,
    }
}

fn kind_label(k: Option<&str>) -> &str {
    match k {
        Some("light_novel") => "Light novel",
        Some("manga") => "Manga",
        Some("novel") => "Novel",
        Some("lainnya") => "Lainnya",
        Some(other) => other,
        None => "",
    }
}

fn ownership_label(o: Option<&str>) -> &str {
    match o {
        Some("owned") => "Dimiliki",
        Some("wishlist") => "Wishlist",
        Some("loaned") => "Dipinjamkan",
        Some("sold") => "Dilepas",
        Some(other) => other,
        None => "",
    }
}

/// CSV untuk dibuka di Excel / Google Sheets (bukan untuk import balik — pakai JSON).
/// Diawali BOM UTF-8 supaya huruf non-ASCII tampil benar di Excel.
pub fn export_csv(conn: &Connection) -> Result<String, String> {
    let books = all_books(conn)?;
    let header = [
        "Judul", "Seri", "Volume", "Penulis", "Penerbit", "Tahun", "Halaman", "Genre", "ISBN",
        "Status", "Rating", "Catatan", "Deskripsi", "Cover", "Ditambahkan", "Diubah",
        "Jenis", "Bahasa", "Kepemilikan", "Dipinjam oleh",
    ];
    let mut out = String::from("\u{FEFF}");
    out.push_str(&header.join(","));
    out.push_str("\r\n");

    let opt = |s: &Option<String>| s.clone().unwrap_or_default();
    let num = |n: Option<i32>| n.map(|v| v.to_string()).unwrap_or_default();
    for b in &books {
        // Cover dari file (data URL base64) bisa ratusan KB — tidak dimasukkan ke CSV.
        let cover = match &b.cover_url {
            Some(c) if c.starts_with("data:") => "(gambar lokal)".to_string(),
            other => opt(other),
        };
        let row = [
            b.title.clone(),
            opt(&b.series),
            b.volume.map(format_volume).unwrap_or_default(),
            opt(&b.author),
            opt(&b.publisher),
            num(b.year),
            num(b.pages),
            opt(&b.genre),
            opt(&b.isbn),
            status_label(&b.status).to_string(),
            num(b.rating),
            opt(&b.notes),
            opt(&b.description),
            cover,
            opt(&b.created_at),
            opt(&b.updated_at),
            kind_label(b.kind.as_deref()).to_string(),
            opt(&b.language),
            ownership_label(b.ownership.as_deref()).to_string(),
            opt(&b.loaned_to),
        ];
        out.push_str(&row.iter().map(|f| csv_field(f)).collect::<Vec<_>>().join(","));
        out.push_str("\r\n");
    }
    Ok(out)
}

// ---------------------------------------------------------------- import

#[derive(Debug, Serialize, Clone)]
pub struct ImportPreview {
    pub path: String,
    pub total: usize,
    pub new_count: usize,
    pub same_count: usize,
    /// Judul buku yang sudah ada tetapi isinya berbeda dengan file.
    pub changed: Vec<String>,
    /// "Judul: alasan" untuk entri yang akan dilewati.
    pub invalid: Vec<String>,
    pub exported_at: Option<String>,
    /// "json" (file export) atau "db" (file backup).
    pub source: String,
}

#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct ImportResult {
    pub added: usize,
    pub updated: usize,
    pub skipped: usize,
    pub backup_path: String,
}

#[derive(Debug, PartialEq)]
enum Plan {
    New,
    Same,
    Changed(i64),
    Invalid(String),
}

/// Baca file import: export JSON (`ExportFile` atau array buku polos) atau file backup `.db`.
pub fn read_import_file(path: &Path) -> Result<(Vec<Book>, Option<String>), String> {
    let (mut books, exported_at, _) = read_import_file_full(path)?;
    for b in &mut books {
        isbn::tidy(b);
    }
    Ok((books, exported_at))
}

/// Isi file import: buku, waktu export (kalau ada), data seri.
type ImportFile = (Vec<Book>, Option<String>, Vec<SeriesInfo>);

/// Seperti `read_import_file`, ditambah data seri (kalau file menyimpannya).
fn read_import_file_full(path: &Path) -> Result<ImportFile, String> {
    if is_sqlite_file(path) {
        return read_db_file(path).map(|(b, s)| (b, None, s));
    }
    let text = fs::read_to_string(path).map_err(|e| format!("Gagal membaca file: {e}"))?;
    let text = text.trim_start_matches('\u{FEFF}');
    if let Ok(file) = serde_json::from_str::<ExportFile>(text) {
        if file.format_version > EXPORT_FORMAT_VERSION {
            return Err(format!(
                "File ini dibuat oleh versi aplikasi yang lebih baru (format {}). Perbarui aplikasi dulu.",
                file.format_version
            ));
        }
        return Ok((file.books, Some(file.exported_at), file.series));
    }
    serde_json::from_str::<Vec<Book>>(text)
        .map(|books| (books, None, vec![]))
        .map_err(|e| format!("File bukan export Tsundoku yang valid: {e}"))
}

fn clean(s: &Option<String>) -> Option<String> {
    s.as_deref().map(str::trim).filter(|s| !s.is_empty()).map(str::to_string)
}

fn title_key(t: &str) -> String {
    t.trim().to_lowercase()
}

/// Genre sebagai himpunan (urutan dan huruf besar/kecil tidak penting).
fn genre_key(g: &Option<String>) -> Vec<String> {
    let mut v: Vec<String> = g
        .as_deref()
        .unwrap_or("")
        .split([',', ';'])
        .map(|s| s.trim().to_lowercase())
        .filter(|s| !s.is_empty())
        .collect();
    v.sort();
    v
}

/// Isi yang dibandingkan saat import (tanpa id & timestamp).
fn same_content(a: &Book, b: &Book) -> bool {
    clean(&a.isbn) == clean(&b.isbn)
        && a.title.trim() == b.title.trim()
        && clean(&a.author) == clean(&b.author)
        && clean(&a.publisher) == clean(&b.publisher)
        && a.year == b.year
        && a.pages == b.pages
        && (b.genre.is_none() || genre_key(&a.genre) == genre_key(&b.genre))
        && clean(&a.cover_url) == clean(&b.cover_url)
        && clean(&a.description) == clean(&b.description)
        && a.status == b.status
        && a.rating == b.rating
        && clean(&a.notes) == clean(&b.notes)
        && clean(&a.series).map(|s| s.to_lowercase()) == clean(&b.series).map(|s| s.to_lowercase())
        && a.volume.map(|v| (v * 1000.0).round() as i64) == b.volume.map(|v| (v * 1000.0).round() as i64)
        // Field schema v2 hanya dibandingkan kalau file menyimpannya (file format 1 tidak).
        && (b.kind.is_none() || clean(&a.kind) == clean(&b.kind))
        && (b.language.is_none() || clean(&a.language) == clean(&b.language))
        && (b.ownership.is_none()
            || (clean(&a.ownership) == clean(&b.ownership) && clean(&a.loaned_to) == clean(&b.loaned_to)))
}

/// Tentukan nasib setiap buku di file: baru / sama / berubah / tidak valid.
/// Buku dicocokkan lewat ISBN dulu, kalau ISBN kosong lewat judul (tanpa beda huruf besar/kecil).
fn plan_import(conn: &Connection, incoming: &[Book]) -> Result<Vec<Plan>, String> {
    let existing = all_books(conn)?;
    let mut by_isbn: HashMap<String, &Book> = HashMap::new();
    let mut by_title: HashMap<String, &Book> = HashMap::new();
    for b in &existing {
        if let Some(i) = clean(&b.isbn) {
            by_isbn.entry(i).or_insert(b);
        }
        by_title.entry(title_key(&b.title)).or_insert(b);
    }

    let mut seen: HashSet<String> = HashSet::new();
    let mut plans = Vec::with_capacity(incoming.len());
    for b in incoming {
        if let Err(e) = validate(b) {
            plans.push(Plan::Invalid(e));
            continue;
        }
        let key = clean(&b.isbn).map(|i| format!("isbn:{i}")).unwrap_or_else(|| format!("title:{}", title_key(&b.title)));
        if !seen.insert(key) {
            plans.push(Plan::Invalid("muncul lebih dari sekali di file".into()));
            continue;
        }
        let found = clean(&b.isbn)
            .and_then(|i| by_isbn.get(&i).copied())
            .or_else(|| by_title.get(&title_key(&b.title)).copied());
        plans.push(match found {
            None => Plan::New,
            Some(e) if same_content(e, b) => Plan::Same,
            Some(e) => Plan::Changed(e.id.unwrap_or_default()),
        });
    }
    Ok(plans)
}

pub fn preview_import(conn: &Connection, path: &Path) -> Result<ImportPreview, String> {
    let (books, exported_at) = read_import_file(path)?;
    let plans = plan_import(conn, &books)?;
    let mut p = ImportPreview {
        path: path.to_string_lossy().to_string(),
        total: books.len(),
        new_count: 0,
        same_count: 0,
        changed: vec![],
        invalid: vec![],
        exported_at,
        source: if is_sqlite_file(path) { "db" } else { "json" }.into(),
    };
    for (b, plan) in books.iter().zip(&plans) {
        match plan {
            Plan::New => p.new_count += 1,
            Plan::Same => p.same_count += 1,
            Plan::Changed(_) => p.changed.push(b.title.clone()),
            Plan::Invalid(why) => p.invalid.push(format!("{}: {why}", if b.title.trim().is_empty() { "(tanpa judul)" } else { &b.title })),
        }
    }
    Ok(p)
}

/// Jalankan import dalam satu transaksi. Backup otomatis dibuat dulu.
/// `update_changed = false` → hanya menambah buku baru.
pub fn apply_import(conn: &mut Connection, db_path: &Path, path: &Path, update_changed: bool) -> Result<ImportResult, String> {
    let (mut books, _, series) = read_import_file_full(path)?;
    for b in &mut books {
        isbn::tidy(b);
    }
    let plans = plan_import(conn, &books)?;
    let backup = backup_with_prefix(conn, db_path, "sebelum-import")?;

    let tx = conn.transaction().map_err(|e| e.to_string())?;
    import_series(&tx, &series)?;
    let (mut added, mut updated, mut skipped) = (0, 0, 0);
    for (mut b, plan) in books.into_iter().zip(plans) {
        match plan {
            Plan::New => {
                b.id = None;
                save_book(&tx, &b, None)?;
                added += 1;
            }
            Plan::Changed(id) if update_changed => {
                b.created_at = None;
                save_book(&tx, &b, Some(id))?;
                updated += 1;
            }
            _ => skipped += 1,
        }
    }
    prune_unused(&tx)?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok(ImportResult { added, updated, skipped, backup_path: backup.to_string_lossy().to_string() })
}

/// Data seri dari file: seri yang belum ada dibuat lengkap dengan datanya; seri yang sudah ada
/// hanya diisi bagian yang masih kosong (data di aplikasi tidak ditimpa).
fn import_series(conn: &Connection, series: &[SeriesInfo]) -> Result<(), String> {
    let e = |e: rusqlite::Error| e.to_string();
    for s in series {
        let existed: bool = conn
            .query_row("SELECT EXISTS(SELECT 1 FROM series WHERE name = ?1)", [s.name.trim()], |r| r.get(0))
            .map_err(e)?;
        let Some(id) = ensure_series(conn, &Some(s.name.clone()))? else { continue };
        let kind = s.kind.as_deref().filter(|k| KINDS.contains(k));
        let status = s.status.as_deref().filter(|k| SERIES_STATUSES.contains(k));
        let follow = s.follow.map(i64::from);
        if existed {
            // Hanya isi yang masih kosong / belum ditentukan.
            conn.execute(
                "UPDATE series SET
                    original_title = COALESCE(original_title, ?1),
                    status = CASE WHEN status = 'tidak_tahu' THEN COALESCE(?2, status) ELSE status END,
                    latest_volume = COALESCE(latest_volume, ?3),
                    description = COALESCE(description, ?4),
                    notes = COALESCE(notes, ?5)
                 WHERE id = ?6",
                params![s.original_title, status, s.latest_volume, s.description, s.notes, id],
            )
            .map_err(e)?;
        } else {
            conn.execute(
                "UPDATE series SET original_title = ?1, kind = COALESCE(?2, kind), status = COALESCE(?3, status),
                    latest_volume = ?4, follow = COALESCE(?5, follow), description = ?6, notes = ?7
                 WHERE id = ?8",
                params![s.original_title, kind, status, s.latest_volume, follow, s.description, s.notes, id],
            )
            .map_err(e)?;
        }
        let has_tags: bool = conn
            .query_row("SELECT EXISTS(SELECT 1 FROM series_tags WHERE series_id = ?1)", [id], |r| r.get(0))
            .map_err(e)?;
        if !has_tags && !s.tags.is_empty() {
            crate::commands::set_genre(conn, 0, Some(id), &Some(s.tags.join(", ")))?;
        }
    }
    Ok(())
}

// ---------------------------------------------------------------- file backup .db (pulihkan & import)

/// Ringkasan file backup sebelum dipulihkan.
#[derive(Debug, Serialize, Clone)]
pub struct BackupInfo {
    pub path: String,
    pub book_count: usize,
    pub schema_version: i64,
    /// Jumlah buku di koleksi sekarang, untuk perbandingan di dialog.
    pub current_count: usize,
}

#[derive(Debug, Serialize, Clone)]
pub struct RestoreResult {
    pub book_count: usize,
    pub backup_path: String,
}

fn is_sqlite_file(path: &Path) -> bool {
    let mut head = [0u8; 16];
    fs::File::open(path)
        .and_then(|mut f| f.read_exact(&mut head))
        .map(|_| &head == b"SQLite format 3\0")
        .unwrap_or(false)
}

/// Pastikan file adalah database Tsundoku yang utuh dan tidak lebih baru dari aplikasi.
/// Dibuka read-only, jadi file tidak berubah. Mengembalikan (versi schema, jumlah buku).
pub fn inspect_backup(path: &Path) -> Result<(i64, usize), String> {
    if !is_sqlite_file(path) {
        return Err("File ini bukan database Tsundoku (.db).".into());
    }
    let conn = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)
        .map_err(|e| format!("Gagal membuka file backup: {e}"))?;
    let ok: String = conn
        .query_row("PRAGMA integrity_check", [], |r| r.get(0))
        .map_err(|e| format!("File backup rusak: {e}"))?;
    if ok != "ok" {
        return Err(format!("File backup rusak: {ok}"));
    }
    let has_books: bool = conn
        .query_row("SELECT COUNT(*) > 0 FROM pragma_table_info('books') WHERE name = 'title'", [], |r| r.get(0))
        .map_err(|e| e.to_string())?;
    if !has_books {
        return Err("File ini database SQLite, tetapi bukan database Tsundoku.".into());
    }
    let version: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0)).map_err(|e| e.to_string())?;
    if version > SCHEMA_VERSION {
        return Err(format!(
            "Backup ini dibuat oleh versi aplikasi yang lebih baru (schema v{version}). Perbarui aplikasi dulu."
        ));
    }
    let count: i64 = conn.query_row("SELECT COUNT(*) FROM books", [], |r| r.get(0)).map_err(|e| e.to_string())?;
    Ok((version, count as usize))
}

/// Baca semua buku dari file `.db` tanpa mengubahnya: salin ke file sementara,
/// migrasikan salinan itu ke schema terbaru, lalu baca.
fn read_db_file(path: &Path) -> Result<(Vec<Book>, Vec<SeriesInfo>), String> {
    inspect_backup(path)?;
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or_default();
    let tmp = std::env::temp_dir().join(format!("tsundoku_baca_{}_{nanos}.db", std::process::id()));
    fs::copy(path, &tmp).map_err(|e| format!("Gagal membaca file backup: {e}"))?;
    let result = open_db(&tmp, false)
        .map_err(|e| format!("Gagal membaca file backup: {e}"))
        .and_then(|conn| Ok((all_books(&conn)?, all_series(&conn)?)));
    let _ = fs::remove_file(&tmp);
    result
}

fn same_file(a: &Path, b: &Path) -> bool {
    match (fs::canonicalize(a), fs::canonicalize(b)) {
        (Ok(x), Ok(y)) => x == y,
        _ => false,
    }
}

/// Ganti seluruh isi database dengan isi file backup.
/// Isi sekarang disalin dulu ke `backup/sebelum-pulihkan_<tanggal>.db`.
/// Backup dari schema lama otomatis dimigrasi ke schema terbaru.
pub fn restore_backup(conn: &mut Connection, db_path: &Path, src: &Path) -> Result<RestoreResult, String> {
    if same_file(src, db_path) {
        return Err("Itu database yang sedang dipakai. Pilih file dari folder backup.".into());
    }
    inspect_backup(src)?;
    let backup = backup_with_prefix(conn, db_path, "sebelum-pulihkan")?;
    conn.restore(MAIN_DB, src, None::<fn(rusqlite::backup::Progress)>)
        .map_err(|e| format!("Gagal memulihkan: {e}"))?;
    migrate(conn).map_err(|e| format!("Backup dipulihkan, tetapi migrasi gagal: {e}"))?;
    let count: i64 = conn.query_row("SELECT COUNT(*) FROM books", [], |r| r.get(0)).map_err(|e| e.to_string())?;
    Ok(RestoreResult { book_count: count as usize, backup_path: backup.to_string_lossy().to_string() })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::db::init_db;

    fn temp_dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("bm_test_{name}_{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    pub(crate) fn test_book(title: &str, isbn: Option<&str>, status: &str, series: Option<&str>, volume: Option<f64>) -> Book {
        Book {
            id: None,
            isbn: isbn.map(str::to_string),
            title: title.into(),
            author: None,
            publisher: None,
            year: None,
            pages: None,
            genre: None,
            cover_url: None,
            description: None,
            status: status.into(),
            rating: None,
            notes: Some("catatan, dengan \"kutip\"".into()),
            series: series.map(str::to_string),
            volume,
            created_at: None,
            updated_at: None,
            kind: None,
            language: None,
            ownership: None,
            loaned_to: None,
            cover_file: None,
        }
    }

    fn seed(conn: &Connection) {
        let rows = [
            ("Hyouka 1 : Hyouka", Some("9786235467269"), "finished", Some("Hyouka"), Some(1.0)),
            ("Hyouka 2 : Credit Roll Of The Fool", Some("9786026383501"), "finished", Some("Hyouka"), Some(2.0)),
            ("Classroom of the Elite 04.5", None, "unread", Some("Classroom of the Elite"), Some(4.5)),
            ("Wee!!!", None, "reading", None, None),
        ];
        for (t, isbn, st, s, v) in rows {
            save_book(conn, &test_book(t, isbn, st, s, v), None).unwrap();
        }
    }

    #[test]
    fn backup_manual_menyimpan_10_terakhir() {
        let dir = temp_dir("backup");
        let db = dir.join("books.db");
        let conn = init_db(&db).unwrap();
        seed(&conn);
        for _ in 0..12 {
            backup_manual(&conn, &db).unwrap();
        }
        let files: Vec<_> = fs::read_dir(backup_dir(&db))
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().to_string())
            .filter(|n| n.starts_with("manual_"))
            .collect();
        assert_eq!(files.len(), crate::backup::KEEP_MANUAL);
        assert_eq!(crate::backup::load_manifest(&db).entries.len(), crate::backup::KEEP_MANUAL);
        // file backup adalah database yang valid dengan isi yang sama
        let latest = fs::read_dir(backup_dir(&db))
            .unwrap()
            .map(|e| e.unwrap().path())
            .filter(|p| p.extension().is_some_and(|x| x == "db"))
            .max()
            .unwrap();
        let b = Connection::open(latest).unwrap();
        assert_eq!(b.query_row("SELECT COUNT(*) FROM books", [], |r| r.get::<_, i64>(0)).unwrap(), 4);
    }

    #[test]
    fn export_json_lalu_import_ke_db_kosong() {
        let dir = temp_dir("roundtrip");
        let src_db = dir.join("src.db");
        let src = init_db(&src_db).unwrap();
        seed(&src);
        let json_path = dir.join("export.json");
        fs::write(&json_path, export_json(&src).unwrap()).unwrap();

        // DB sumber vs file sendiri: semua sama
        let p = preview_import(&src, &json_path).unwrap();
        assert_eq!((p.total, p.new_count, p.same_count, p.changed.len()), (4, 0, 4, 0));

        // DB kosong: semua baru, created_at ikut terbawa
        let dst_db = dir.join("dst.db");
        let mut dst = init_db(&dst_db).unwrap();
        let r = apply_import(&mut dst, &dst_db, &json_path, false).unwrap();
        assert_eq!((r.added, r.updated, r.skipped), (4, 0, 0));
        assert!(Path::new(&r.backup_path).exists());
        let p = preview_import(&dst, &json_path).unwrap();
        assert_eq!(p.same_count, 4);
        let a = all_books(&src).unwrap();
        let b = all_books(&dst).unwrap();
        assert_eq!(a.iter().map(|x| &x.created_at).collect::<Vec<_>>(), b.iter().map(|x| &x.created_at).collect::<Vec<_>>());
        assert_eq!(b[2].volume, Some(4.5));

        // Import kedua kali tidak menggandakan apa pun
        let r = apply_import(&mut dst, &dst_db, &json_path, true).unwrap();
        assert_eq!((r.added, r.updated, r.skipped), (0, 0, 4));
        assert_eq!(all_books(&dst).unwrap().len(), 4);
    }

    #[test]
    fn import_buku_berubah_hanya_diperbarui_kalau_diminta() {
        let dir = temp_dir("changed");
        let db = dir.join("books.db");
        let mut conn = init_db(&db).unwrap();
        seed(&conn);
        let mut file: ExportFile = serde_json::from_str(&export_json(&conn).unwrap()).unwrap();
        file.books[3].status = "finished".into(); // Wee!!! (tanpa ISBN → dicocokkan lewat judul)
        file.books[0].rating = Some(5); // Hyouka 1 (dicocokkan lewat ISBN)
        let mut extra = file.books[0].clone();
        extra.title = "Hyouka 7".into();
        extra.isbn = None;
        extra.volume = Some(7.0);
        file.books.push(extra);
        let mut bad = file.books[1].clone();
        bad.title = "   ".into();
        file.books.push(bad);
        let path = dir.join("ubah.json");
        fs::write(&path, serde_json::to_string(&file).unwrap()).unwrap();

        let p = preview_import(&conn, &path).unwrap();
        assert_eq!((p.new_count, p.same_count), (1, 2));
        assert_eq!(p.changed, vec!["Hyouka 1 : Hyouka".to_string(), "Wee!!!".to_string()]);
        assert_eq!(p.invalid.len(), 1);

        let r = apply_import(&mut conn, &db, &path, false).unwrap();
        assert_eq!((r.added, r.updated), (1, 0));
        assert_eq!(all_books(&conn).unwrap()[3].status, "reading");

        let r = apply_import(&mut conn, &db, &path, true).unwrap();
        assert_eq!((r.added, r.updated), (0, 2));
        let books = all_books(&conn).unwrap();
        assert_eq!(books[3].status, "finished");
        assert_eq!(books[0].rating, Some(5));
        assert_eq!(books.len(), 5);
    }

    #[test]
    fn file_rusak_ditolak() {
        let dir = temp_dir("rusak");
        let db = dir.join("books.db");
        let conn = init_db(&db).unwrap();
        let path = dir.join("x.json");
        fs::write(&path, "{\"bukan\": \"export\"}").unwrap();
        assert!(preview_import(&conn, &path).is_err());
        let newer = serde_json::json!({"app":"book_manager","format_version":99,"schema_version":9,"exported_at":"x","book_count":0,"books":[]});
        fs::write(&path, newer.to_string()).unwrap();
        assert!(preview_import(&conn, &path).unwrap_err().contains("lebih baru"));
    }

    #[test]
    fn csv_untuk_excel() {
        let dir = temp_dir("csv");
        let conn = init_db(&dir.join("books.db")).unwrap();
        seed(&conn);
        let csv = export_csv(&conn).unwrap();
        assert!(csv.starts_with('\u{FEFF}'));
        let lines: Vec<&str> = csv.trim_end().split("\r\n").collect();
        assert_eq!(lines.len(), 5);
        assert!(lines[1].contains("\"catatan, dengan \"\"kutip\"\"\""));
        assert!(lines[3].contains(",4.5,"));
        assert!(lines[1].contains("Selesai"));
    }

    #[test]
    fn backup_otomatis_sebelum_migrasi() {
        let dir = temp_dir("migrasi");
        let db = dir.join("books.db");
        {
            // Buat DB versi 0 (tanpa kolom series/volume) yang berisi data
            let c = Connection::open(&db).unwrap();
            c.execute_batch(
                "CREATE TABLE books (id INTEGER PRIMARY KEY AUTOINCREMENT, isbn TEXT, title TEXT NOT NULL,
                 author TEXT, publisher TEXT, year INTEGER, pages INTEGER, genre TEXT, cover_url TEXT,
                 description TEXT, status TEXT DEFAULT 'unread', rating INTEGER, notes TEXT,
                 created_at DATETIME DEFAULT CURRENT_TIMESTAMP, updated_at DATETIME DEFAULT CURRENT_TIMESTAMP);
                 INSERT INTO books (title) VALUES ('Hyouka 1 : Hyouka');",
            )
            .unwrap();
        }
        init_db(&db).unwrap();
        let names: Vec<String> = fs::read_dir(backup_dir(&db))
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().to_string())
            .collect();
        assert_eq!(names.len(), 1);
        assert!(names[0].starts_with("sebelum-migrasi-v0_"));
        // Backup berisi versi lama (belum ada kolom series)
        let b = Connection::open(backup_dir(&db).join(&names[0])).unwrap();
        let v: i64 = b.query_row("PRAGMA user_version", [], |r| r.get(0)).unwrap();
        assert_eq!(v, 0);
        // Dibuka lagi: sudah versi terbaru, tidak ada backup baru
        init_db(&db).unwrap();
        assert_eq!(fs::read_dir(backup_dir(&db)).unwrap().count(), 1);
    }

    fn titles(conn: &Connection) -> Vec<String> {
        all_books(conn).unwrap().into_iter().map(|b| b.title).collect()
    }

    #[test]
    fn pulihkan_dari_backup_mengembalikan_isi_persis() {
        let dir = temp_dir("pulihkan");
        let db = dir.join("books.db");
        let mut conn = init_db(&db).unwrap();
        seed(&conn);
        let before = titles(&conn);
        let backup = backup_manual(&conn, &db).unwrap();

        // Setelah backup: hapus satu, tambah satu, ubah satu
        conn.execute("DELETE FROM books WHERE title = 'Wee!!!'", []).unwrap();
        conn.execute("INSERT INTO books (title) VALUES ('Buku Baru')", []).unwrap();
        conn.execute("UPDATE books SET status = 'finished' WHERE title LIKE 'Classroom%'", []).unwrap();

        let (v, n) = inspect_backup(&backup).unwrap();
        assert_eq!((v, n), (SCHEMA_VERSION, 4));
        let r = restore_backup(&mut conn, &db, &backup).unwrap();
        assert_eq!(r.book_count, 4);
        assert_eq!(titles(&conn), before);
        assert_eq!(all_books(&conn).unwrap()[2].status, "unread");
        // Isi sebelum dipulihkan tersimpan
        let pre = Connection::open(&r.backup_path).unwrap();
        assert!(titles(&pre).contains(&"Buku Baru".to_string()));
        assert!(Path::new(&r.backup_path).file_name().unwrap().to_string_lossy().starts_with("sebelum-pulihkan_"));
        // Koneksi tetap bisa dipakai menulis setelah dipulihkan
        conn.execute("INSERT INTO books (title) VALUES ('Setelah Pulih')", []).unwrap();
    }

    #[test]
    fn pulihkan_backup_schema_lama_ikut_dimigrasi() {
        let dir = temp_dir("pulihkan_v0");
        let old = dir.join("lama.db");
        {
            let c = Connection::open(&old).unwrap();
            c.execute_batch(
                "CREATE TABLE books (id INTEGER PRIMARY KEY AUTOINCREMENT, isbn TEXT, title TEXT NOT NULL,
                 author TEXT, publisher TEXT, year INTEGER, pages INTEGER, genre TEXT, cover_url TEXT,
                 description TEXT, status TEXT DEFAULT 'unread', rating INTEGER, notes TEXT,
                 created_at DATETIME DEFAULT CURRENT_TIMESTAMP, updated_at DATETIME DEFAULT CURRENT_TIMESTAMP);
                 INSERT INTO books (title) VALUES ('Eighty Six Ep. 3 : Run Through the Battlefront');",
            )
            .unwrap();
        }
        let db = dir.join("books.db");
        let mut conn = init_db(&db).unwrap();
        seed(&conn);
        assert_eq!(inspect_backup(&old).unwrap(), (0, 1));
        restore_backup(&mut conn, &db, &old).unwrap();
        let v: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0)).unwrap();
        assert_eq!(v, SCHEMA_VERSION);
        let b = &all_books(&conn).unwrap()[0];
        assert_eq!((b.series.as_deref(), b.volume), (Some("Eighty Six"), Some(3.0)));
        // File backup lama tidak ikut berubah
        assert_eq!(inspect_backup(&old).unwrap().0, 0);
    }

    #[test]
    fn pulihkan_menolak_file_yang_salah() {
        let dir = temp_dir("pulihkan_tolak");
        let db = dir.join("books.db");
        let mut conn = init_db(&db).unwrap();
        seed(&conn);
        // database yang sedang dipakai
        assert!(restore_backup(&mut conn, &db, &db).unwrap_err().contains("sedang dipakai"));
        // bukan SQLite
        let txt = dir.join("bukan.db");
        fs::write(&txt, "halo").unwrap();
        assert!(inspect_backup(&txt).unwrap_err().contains("bukan database"));
        // SQLite tapi bukan Tsundoku
        let other = dir.join("lain.db");
        Connection::open(&other).unwrap().execute_batch("CREATE TABLE x (a);").unwrap();
        assert!(inspect_backup(&other).unwrap_err().contains("bukan database Tsundoku"));
        // schema lebih baru
        let newer = dir.join("baru.db");
        fs::copy(&db, &newer).unwrap();
        Connection::open(&newer).unwrap().execute_batch("PRAGMA user_version = 99;").unwrap();
        assert!(inspect_backup(&newer).unwrap_err().contains("lebih baru"));
        // gagal = koleksi tidak berubah, tidak ada backup "sebelum-pulihkan"
        assert!(restore_backup(&mut conn, &db, &newer).is_err());
        assert_eq!(all_books(&conn).unwrap().len(), 4);
        assert!(!backup_dir(&db).exists());
    }

    #[test]
    fn import_gabungkan_dari_file_backup_db() {
        let dir = temp_dir("import_db");
        let db = dir.join("books.db");
        let mut conn = init_db(&db).unwrap();
        seed(&conn);
        let backup = backup_manual(&conn, &db).unwrap();
        conn.execute("DELETE FROM books WHERE title = 'Wee!!!'", []).unwrap();
        conn.execute("INSERT INTO books (title) VALUES ('Buku Baru')", []).unwrap();

        let p = preview_import(&conn, &backup).unwrap();
        assert_eq!((p.source.as_str(), p.total, p.new_count, p.same_count), ("db", 4, 1, 3));
        let r = apply_import(&mut conn, &db, &backup, false).unwrap();
        assert_eq!(r.added, 1);
        // Menggabungkan: buku yang ditambahkan setelah backup tetap ada
        let t = titles(&conn);
        assert!(t.contains(&"Wee!!!".to_string()) && t.contains(&"Buku Baru".to_string()));
        // File backup tidak berubah dan tidak ada file sementara yang tertinggal di folder backup
        assert_eq!(inspect_backup(&backup).unwrap().1, 4);
    }

    /// Uji dengan database asli: BOOK_MANAGER_TEST_DB=/path/books.db cargo test -- --ignored
    #[test]
    #[ignore]
    fn db_asli_export_import_bolak_balik() {
        let src = std::env::var("BOOK_MANAGER_TEST_DB").expect("set BOOK_MANAGER_TEST_DB");
        let dir = temp_dir("asli");
        let db = dir.join("books.db");
        fs::copy(&src, &db).unwrap();
        let conn = init_db(&db).unwrap();
        let n = all_books(&conn).unwrap().len();
        let json = dir.join("export.json");
        fs::write(&json, export_json(&conn).unwrap()).unwrap();
        fs::write(dir.join("export.csv"), export_csv(&conn).unwrap()).unwrap();
        let p = preview_import(&conn, &json).unwrap();
        assert_eq!((p.total, p.same_count, p.new_count, p.changed.len(), p.invalid.len()), (n, n, 0, 0, 0), "{p:?}");

        let empty_db = dir.join("kosong.db");
        let mut empty = init_db(&empty_db).unwrap();
        let r = apply_import(&mut empty, &empty_db, &json, false).unwrap();
        assert_eq!(r.added, n);
        let a = all_books(&conn).unwrap();
        let b = all_books(&empty).unwrap();
        for (x, y) in a.iter().zip(&b) {
            assert!(same_content(x, y), "{} berbeda", x.title);
            assert_eq!(x.created_at, y.created_at);
        }

        // Backup lalu pulihkan: isi kembali persis
        let mut conn = conn;
        let backup = backup_manual(&conn, &db).unwrap();
        conn.execute("DELETE FROM books", []).unwrap();
        let r = restore_backup(&mut conn, &db, &backup).unwrap();
        assert_eq!(r.book_count, n);
        for (x, y) in a.iter().zip(&all_books(&conn).unwrap()) {
            assert!(same_content(x, y) && x.id == y.id, "{} berbeda setelah dipulihkan", x.title);
        }

        // Opsional: pulihkan dari database versi lama (mis. sebelum fitur seri)
        if let Ok(old) = std::env::var("BOOK_MANAGER_TEST_DB_OLD") {
            let (v, m) = inspect_backup(Path::new(&old)).unwrap();
            let r = restore_backup(&mut conn, &db, Path::new(&old)).unwrap();
            let with_series = all_books(&conn).unwrap().iter().filter(|b| b.series.is_some()).count();
            println!("DB lama: schema v{v}, {m} buku -> dipulihkan {} buku, {with_series} punya seri", r.book_count);
        }
        println!("OK: {n} buku, folder uji {}", dir.display());
    }
}
