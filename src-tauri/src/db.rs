use crate::data::backup_with_prefix;
use crate::isbn;
use crate::series::parse_series;
use rusqlite::{params, Connection, Result, Transaction};
use std::collections::HashMap;
use std::path::Path;

/// Versi schema terbaru (tersimpan di `PRAGMA user_version`).
/// Setiap perubahan schema = naikkan angka ini + satu langkah baru di `migrate`.
pub const SCHEMA_VERSION: i64 = 2;

/// Buka database aplikasi: buat tabel kalau belum ada, backup kalau perlu migrasi, lalu migrasi.
/// Error berupa kalimat siap tampil (dipakai pesan saat aplikasi gagal dibuka).
pub fn init_db(path: &Path) -> std::result::Result<Connection, String> {
    open_db(path, true)
}

/// Seperti `init_db`, dengan pilihan tanpa backup sebelum migrasi
/// (untuk salinan sementara saat membaca file backup `.db`).
pub(crate) fn open_db(path: &Path, backup_before_migrating: bool) -> std::result::Result<Connection, String> {
    let open_err = |e: rusqlite::Error| format!("Database tidak bisa dibuka: {e}");
    let mut conn = Connection::open(path).map_err(open_err)?;
    // Mati selama migrasi (v2 membangun ulang tabel `books`), lalu dinyalakan permanen.
    conn.execute_batch("PRAGMA foreign_keys = OFF").map_err(open_err)?;
    // Schema versi 0 (bentuk awal tabel). Kolom baru ditambahkan lewat migrasi di bawah,
    // supaya database lama dan database baru melewati jalur yang sama.
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS books (
            id          INTEGER PRIMARY KEY AUTOINCREMENT,
            isbn        TEXT,
            title       TEXT NOT NULL,
            author      TEXT,
            publisher   TEXT,
            year        INTEGER,
            pages       INTEGER,
            genre       TEXT,
            cover_url   TEXT,
            description TEXT,
            status      TEXT DEFAULT 'unread',
            rating      INTEGER,
            notes       TEXT,
            created_at  DATETIME DEFAULT CURRENT_TIMESTAMP,
            updated_at  DATETIME DEFAULT CURRENT_TIMESTAMP
        );",
    )
    .map_err(open_err)?;
    if backup_before_migrating {
        backup_before_migration(&conn, path)?;
    }
    migrate(&mut conn).map_err(|e| format!("Migrasi database gagal: {e}"))?;
    conn.execute_batch("PRAGMA foreign_keys = ON").map_err(open_err)?;
    Ok(conn)
}

/// Kalau database lama yang berisi data akan dimigrasi, salin dulu ke
/// `backup/sebelum-migrasi-v<versi>_<tanggal>.db`. Kalau backup gagal, migrasi **dibatalkan**
/// (database tidak diubah): lebih baik aplikasi tidak terbuka daripada bermigrasi tanpa salinan.
fn backup_before_migration(conn: &Connection, path: &Path) -> std::result::Result<(), String> {
    let version: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0)).unwrap_or(SCHEMA_VERSION);
    let count: i64 = conn.query_row("SELECT COUNT(*) FROM books", [], |r| r.get(0)).unwrap_or(0);
    if version < SCHEMA_VERSION && count > 0 {
        backup_with_prefix(conn, path, &format!("sebelum-migrasi-v{version}")).map_err(|e| {
            format!("Database perlu diperbarui ke versi baru, tapi backup sebelum pembaruan gagal ({e}). Pembaruan dibatalkan; database tidak diubah.")
        })?;
    }
    Ok(())
}

pub(crate) fn migrate(conn: &mut Connection) -> Result<()> {
    let version: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;

    if version < 1 {
        let tx = conn.transaction()?;
        migrate_v1_series(&tx)?;
        tx.execute_batch("PRAGMA user_version = 1")?;
        tx.commit()?;
    }

    if version < 2 {
        // Pembangunan ulang tabel butuh foreign key mati (tidak bisa diubah di dalam transaksi).
        let fk: i64 = conn.query_row("PRAGMA foreign_keys", [], |r| r.get(0))?;
        conn.execute_batch("PRAGMA foreign_keys = OFF")?;
        let tx = conn.transaction()?;
        migrate_v2(&tx)?;
        tx.execute_batch("PRAGMA user_version = 2")?;
        tx.commit()?;
        if fk == 1 {
            conn.execute_batch("PRAGMA foreign_keys = ON")?;
        }
    }

    // Migrasi berikutnya: if version < 3 { let tx = conn.transaction()?; ...; tx.execute_batch("PRAGMA user_version = 3")?; tx.commit()?; }

    Ok(())
}

/// v2: tabel `series`, genre sebagai tag, `settings`, dan kolom baru di `books`
/// (series_id, kind, language, ownership, loaned_to, cover_file).
/// ID buku dipertahankan. ISBN dirapikan (kode lain tetap disimpan apa adanya).
fn migrate_v2(tx: &Transaction) -> Result<()> {
    tx.execute_batch(
        "CREATE TABLE series (
            id             INTEGER PRIMARY KEY AUTOINCREMENT,
            name           TEXT NOT NULL UNIQUE COLLATE NOCASE,
            original_title TEXT,
            kind           TEXT NOT NULL DEFAULT 'light_novel'
                           CHECK (kind IN ('light_novel','manga','novel','lainnya')),
            status         TEXT NOT NULL DEFAULT 'tidak_tahu'
                           CHECK (status IN ('ongoing','tamat','hiatus','tidak_tahu')),
            latest_volume  REAL,
            follow         INTEGER NOT NULL DEFAULT 1 CHECK (follow IN (0, 1)),
            description    TEXT,
            notes          TEXT,
            created_at     DATETIME DEFAULT CURRENT_TIMESTAMP,
            updated_at     DATETIME DEFAULT CURRENT_TIMESTAMP
        );
        CREATE TABLE tags (
            id   INTEGER PRIMARY KEY AUTOINCREMENT,
            name TEXT NOT NULL UNIQUE COLLATE NOCASE
        );
        CREATE TABLE series_tags (
            series_id INTEGER NOT NULL REFERENCES series(id) ON DELETE CASCADE,
            tag_id    INTEGER NOT NULL REFERENCES tags(id) ON DELETE CASCADE,
            PRIMARY KEY (series_id, tag_id)
        );
        CREATE TABLE settings (
            key   TEXT PRIMARY KEY,
            value TEXT
        );

        -- Satu baris per seri; penulisan huruf sudah diseragamkan di v1.
        INSERT OR IGNORE INTO series (name, created_at, updated_at)
            SELECT trim(series), MIN(created_at), MIN(created_at)
            FROM books
            WHERE series IS NOT NULL AND trim(series) <> ''
            GROUP BY lower(trim(series));

        CREATE TABLE books_new (
            id          INTEGER PRIMARY KEY AUTOINCREMENT,
            isbn        TEXT,
            title       TEXT NOT NULL,
            author      TEXT,
            publisher   TEXT,
            year        INTEGER,
            pages       INTEGER,
            cover_url   TEXT,
            description TEXT,
            status      TEXT NOT NULL DEFAULT 'unread'
                        CHECK (status IN ('unread','reading','finished')),
            rating      INTEGER CHECK (rating IS NULL OR rating BETWEEN 1 AND 5),
            notes       TEXT,
            series_id   INTEGER REFERENCES series(id) ON DELETE SET NULL,
            volume      REAL,
            -- Hanya untuk buku lepas; volume seri memakai jenis seri-nya.
            kind        TEXT CHECK (kind IS NULL OR kind IN ('light_novel','manga','novel','lainnya')),
            language    TEXT NOT NULL DEFAULT 'id',
            ownership   TEXT NOT NULL DEFAULT 'owned'
                        CHECK (ownership IN ('owned','wishlist','loaned','sold')),
            loaned_to   TEXT,
            cover_file  TEXT,
            created_at  DATETIME DEFAULT CURRENT_TIMESTAMP,
            updated_at  DATETIME DEFAULT CURRENT_TIMESTAMP
        );

        INSERT INTO books_new (id, isbn, title, author, publisher, year, pages, cover_url, description,
                               status, rating, notes, series_id, volume, kind, created_at, updated_at)
            SELECT b.id, b.isbn, b.title, b.author, b.publisher, b.year, b.pages, b.cover_url, b.description,
                   CASE WHEN b.status IN ('unread','reading','finished') THEN b.status ELSE 'unread' END,
                   CASE WHEN b.rating BETWEEN 1 AND 5 THEN b.rating END,
                   b.notes,
                   (SELECT s.id FROM series s WHERE s.name = trim(b.series)),
                   b.volume,
                   CASE WHEN b.series IS NULL OR trim(b.series) = '' THEN 'light_novel' END,
                   b.created_at, b.updated_at
            FROM books b;",
    )?;

    // Genre lama (teks bebas, mungkin dipisah koma) -> tag. Untuk volume seri, genre jadi milik seri.
    let genres: Vec<(i64, Option<i64>, String)> = {
        let mut stmt = tx.prepare(
            "SELECT b.id, n.series_id, b.genre FROM books b JOIN books_new n ON n.id = b.id
             WHERE b.genre IS NOT NULL AND trim(b.genre) <> ''",
        )?;
        let rows = stmt
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
            .collect::<Result<Vec<_>>>()?;
        rows
    };

    tx.execute_batch(
        "DROP TABLE books;
         ALTER TABLE books_new RENAME TO books;
         CREATE TABLE book_tags (
             book_id INTEGER NOT NULL REFERENCES books(id) ON DELETE CASCADE,
             tag_id  INTEGER NOT NULL REFERENCES tags(id) ON DELETE CASCADE,
             PRIMARY KEY (book_id, tag_id)
         );
         CREATE INDEX idx_books_series ON books(series_id, volume);
         CREATE INDEX idx_book_tags_tag ON book_tags(tag_id);
         CREATE INDEX idx_series_tags_tag ON series_tags(tag_id);",
    )?;

    for (book_id, series_id, genre) in &genres {
        for name in genre.split([',', ';']).map(str::trim).filter(|g| !g.is_empty()) {
            tx.execute("INSERT OR IGNORE INTO tags (name) VALUES (?1)", [name])?;
            let tag_id: i64 = tx.query_row("SELECT id FROM tags WHERE name = ?1", [name], |r| r.get(0))?;
            match series_id {
                Some(s) => tx.execute("INSERT OR IGNORE INTO series_tags VALUES (?1, ?2)", params![s, tag_id])?,
                None => tx.execute("INSERT OR IGNORE INTO book_tags VALUES (?1, ?2)", params![book_id, tag_id])?,
            };
        }
    }

    // ISBN: hanya dirapikan (tanpa tanda hubung/spasi). Kode lain tetap di kolom isbn.
    // updated_at sengaja tidak diubah: ini perapian data otomatis, bukan edit oleh user.
    let isbns: Vec<(i64, String)> = {
        let mut stmt = tx.prepare("SELECT id, isbn FROM books WHERE isbn IS NOT NULL")?;
        let rows = stmt
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<Result<Vec<_>>>()?;
        rows
    };
    for (id, raw) in isbns {
        let clean = match isbn::normalize(Some(&raw)) {
            Ok(v) => v,
            Err(code) => Some(code),
        };
        if clean.as_deref() != Some(raw.as_str()) {
            tx.execute("UPDATE books SET isbn = ?1 WHERE id = ?2", params![clean, id])?;
        }
    }

    // Semua referensi harus utuh sebelum commit.
    let broken: i64 = tx.query_row("SELECT COUNT(*) FROM pragma_foreign_key_check", [], |r| r.get(0))?;
    if broken > 0 {
        return Err(rusqlite::Error::SqliteFailure(
            rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_CONSTRAINT),
            Some(format!("migrasi v2: {broken} referensi rusak")),
        ));
    }
    Ok(())
}

/// v1: kolom `series` + `volume`, lalu isi otomatis dari judul buku yang sudah ada.
fn migrate_v1_series(tx: &Transaction) -> Result<()> {
    tx.execute_batch(
        "ALTER TABLE books ADD COLUMN series TEXT;
         ALTER TABLE books ADD COLUMN volume REAL;
         CREATE INDEX IF NOT EXISTS idx_books_series ON books(series COLLATE NOCASE, volume);",
    )?;

    let rows: Vec<(i64, String)> = {
        let mut stmt = tx.prepare("SELECT id, title FROM books ORDER BY id")?;
        let rows = stmt
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<Result<Vec<_>>>()?;
        rows
    };

    let parsed: Vec<(i64, String, f64)> = rows
        .iter()
        .filter_map(|(id, title)| parse_series(title).map(|(s, v)| (*id, s, v)))
        .collect();

    // Satu seri bisa tertulis dengan huruf besar/kecil berbeda
    // ("Classroom of The Elite" vs "Classroom of the Elite").
    // Pakai penulisan yang paling sering muncul; kalau seri, pakai yang muncul duluan.
    let mut casing: HashMap<String, Vec<(String, usize)>> = HashMap::new();
    for (_, s, _) in &parsed {
        let variants = casing.entry(s.to_lowercase()).or_default();
        match variants.iter_mut().find(|(v, _)| v == s) {
            Some((_, n)) => *n += 1,
            None => variants.push((s.clone(), 1)),
        }
    }
    let canonical: HashMap<String, String> = casing
        .into_iter()
        .map(|(key, variants)| {
            let best = variants
                .iter()
                .fold(&variants[0], |best, cur| if cur.1 > best.1 { cur } else { best });
            (key, best.0.clone())
        })
        .collect();

    // updated_at sengaja tidak diubah: ini pengisian data otomatis, bukan edit oleh user.
    let mut update = tx.prepare("UPDATE books SET series = ?1, volume = ?2 WHERE id = ?3")?;
    for (id, s, v) in &parsed {
        update.execute(params![canonical[&s.to_lowercase()], v, id])?;
    }
    Ok(())
}

// ---------------------------------------------------------------- settings

/// Nilai pengaturan di tabel `settings`. **Jangan simpan kunci/token di sini** (ikut backup).
pub fn get_setting(conn: &Connection, key: &str) -> Result<Option<String>, String> {
    use rusqlite::OptionalExtension;
    conn.query_row("SELECT value FROM settings WHERE key = ?1", [key], |r| r.get(0))
        .optional()
        .map_err(|e| e.to_string())
}

pub fn set_setting(conn: &Connection, key: &str, value: &str) -> Result<(), String> {
    conn.execute(
        "INSERT INTO settings (key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        [key, value],
    )
    .map(|_| ())
    .map_err(|e| e.to_string())
}

pub fn delete_setting(conn: &Connection, key: &str) -> Result<(), String> {
    conn.execute("DELETE FROM settings WHERE key = ?1", [key]).map(|_| ()).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::{get_book_by_id, save_book};
    use crate::data::{all_books, all_series, backup_dir};
    use std::fs;
    use std::path::PathBuf;

    fn temp_dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("tsundoku_v2_{name}_{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    /// Database schema v1 (bentuk persis sebelum v2), berisi data contoh.
    fn make_v1(path: &Path) {
        let c = Connection::open(path).unwrap();
        c.execute_batch(
            "CREATE TABLE books (id INTEGER PRIMARY KEY AUTOINCREMENT, isbn TEXT, title TEXT NOT NULL,
             author TEXT, publisher TEXT, year INTEGER, pages INTEGER, genre TEXT, cover_url TEXT,
             description TEXT, status TEXT DEFAULT 'unread', rating INTEGER, notes TEXT,
             created_at DATETIME DEFAULT CURRENT_TIMESTAMP, updated_at DATETIME DEFAULT CURRENT_TIMESTAMP,
             series TEXT, volume REAL);
             CREATE INDEX idx_books_series ON books(series COLLATE NOCASE, volume);
             INSERT INTO books (id, isbn, title, author, status, series, volume, genre, notes, rating, created_at, updated_at) VALUES
               (3,  '978-623-030-552-8', 'Sword Art Online 001 Aincrad', 'Reki Kawahara / ABEC', 'finished', 'Sword Art Online', 1, 'Action, Fantasy', NULL, 5, '2026-06-02 00:14:51', '2026-06-03 00:00:00'),
               (7,  '9786230306433', 'Sword Art Online 002 Aincrad', 'Reki Kawahara / ABEC', 'unread', 'sword art online', 2, 'fantasy', NULL, NULL, '2026-06-05 00:00:00', '2026-06-05 00:00:00'),
               (9,  '512402026', 'The Eminence in Shadow 2', NULL, 'unread', 'The Eminence in Shadow', 2, NULL, 'beli di toko', NULL, '2026-07-01 00:00:00', '2026-07-01 00:00:00'),
               (12, NULL, 'Wee!!!', NULL, 'reading', NULL, NULL, 'Comedy', NULL, 9, '2026-08-01 00:00:00', '2026-08-01 00:00:00'),
               (20, NULL, 'Buku status aneh', NULL, 'dibaca', NULL, NULL, NULL, NULL, NULL, '2026-09-01 00:00:00', '2026-09-01 00:00:00');
             PRAGMA user_version = 1;",
        )
        .unwrap();
    }

    #[test]
    fn migrasi_dibatalkan_kalau_backup_gagal() {
        let dir = temp_dir("backup_gagal");
        let db = dir.join("books.db");
        make_v1(&db);
        // `backup` berupa file, jadi folder backup tidak bisa dibuat
        fs::write(backup_dir(&db), b"bukan folder").unwrap();
        let err = init_db(&db).map(|_| ()).unwrap_err();
        assert!(err.contains("Pembaruan dibatalkan"), "{err}");

        // Database tetap v1 dengan isi yang sama
        let c = Connection::open(&db).unwrap();
        let v: i64 = c.query_row("PRAGMA user_version", [], |r| r.get(0)).unwrap();
        assert_eq!(v, 1);
        let n: i64 = c.query_row("SELECT COUNT(*) FROM books", [], |r| r.get(0)).unwrap();
        assert_eq!(n, 5);
        drop(c);

        // Setelah folder backup bisa dibuat, migrasi berjalan seperti biasa
        fs::remove_file(backup_dir(&db)).unwrap();
        let conn = init_db(&db).unwrap();
        let v: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0)).unwrap();
        assert_eq!(v, 2);
        assert_eq!(all_books(&conn).unwrap().len(), 5);
    }

    #[test]
    fn database_rusak_memberi_pesan() {
        let dir = temp_dir("rusak");
        let db = dir.join("books.db");
        fs::write(&db, "ini bukan database SQLite, hanya teks yang cukup panjang untuk header").unwrap();
        let err = init_db(&db).map(|_| ()).unwrap_err();
        assert!(err.starts_with("Database tidak bisa dibuka"), "{err}");
        // File asli tidak disentuh
        assert!(fs::read_to_string(&db).unwrap().starts_with("ini bukan database"));
    }

    #[test]
    fn migrasi_v1_ke_v2_tanpa_kehilangan_data() {
        let dir = temp_dir("migrasi");
        let db = dir.join("books.db");
        make_v1(&db);
        let conn = init_db(&db).unwrap();

        let v: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0)).unwrap();
        assert_eq!(v, 2);
        let fk: i64 = conn.query_row("PRAGMA foreign_keys", [], |r| r.get(0)).unwrap();
        assert_eq!(fk, 1);

        // Backup sebelum migrasi dibuat
        let names: Vec<String> = fs::read_dir(backup_dir(&db))
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().to_string())
            .collect();
        assert!(names.len() == 1 && names[0].starts_with("sebelum-migrasi-v1_"), "{names:?}");

        let books = all_books(&conn).unwrap();
        // ID dan urutan tetap
        assert_eq!(books.iter().map(|b| b.id.unwrap()).collect::<Vec<_>>(), vec![3, 7, 9, 12, 20]);
        let by_id = |id| books.iter().find(|b| b.id == Some(id)).unwrap();

        // Seri: satu baris per seri walau huruf berbeda
        let series = all_series(&conn).unwrap();
        assert_eq!(series.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), vec!["Sword Art Online", "The Eminence in Shadow"]);
        assert_eq!(by_id(7).series.as_deref(), Some("Sword Art Online"));
        assert_eq!(series[0].tags, vec!["Action".to_string(), "Fantasy".to_string()]);
        assert_eq!(by_id(3).genre.as_deref(), Some("Action, Fantasy"));
        assert_eq!(by_id(7).genre.as_deref(), Some("Action, Fantasy"));
        // Buku lepas: genre sendiri, jenis default
        assert_eq!(by_id(12).genre.as_deref(), Some("Comedy"));
        assert_eq!(by_id(12).series, None);
        assert_eq!(by_id(12).kind.as_deref(), Some("light_novel"));
        assert_eq!(by_id(3).kind.as_deref(), Some("light_novel"));

        // ISBN dirapikan; kode bukan ISBN pindah ke catatan
        assert_eq!(by_id(3).isbn.as_deref(), Some("9786230305528"));
        // Kode produk Gramedia tetap di kolom ISBN, catatan tidak berubah
        assert_eq!(by_id(9).isbn.as_deref(), Some("512402026"));
        assert_eq!(by_id(9).notes.as_deref(), Some("beli di toko"));

        // Nilai tidak valid dirapikan, field lain utuh
        assert_eq!(by_id(20).status, "unread");
        assert_eq!(by_id(12).rating, None);
        assert_eq!(by_id(3).rating, Some(5));
        assert_eq!(by_id(3).author.as_deref(), Some("Reki Kawahara / ABEC"));
        assert_eq!(by_id(3).created_at.as_deref(), Some("2026-06-02 00:14:51"));
        assert_eq!(by_id(3).updated_at.as_deref(), Some("2026-06-03 00:00:00"));
        assert_eq!((by_id(3).ownership.as_deref(), by_id(3).language.as_deref()), (Some("owned"), Some("id")));

        // Buku baru melanjutkan ID, tidak memakai ulang
        let mut conn = conn;
        let tx = conn.transaction().unwrap();
        let id = save_book(&tx, &crate::data::tests::test_book("Baru", None, "unread", None, None), None).unwrap();
        tx.commit().unwrap();
        assert_eq!(id, 21);

        // Dibuka lagi: tidak migrasi ulang, tidak ada backup baru
        drop(conn);
        init_db(&db).unwrap();
        assert_eq!(fs::read_dir(backup_dir(&db)).unwrap().count(), 1);
    }

    #[test]
    fn simpan_buku_mengatur_seri_genre_dan_field_baru() {
        let dir = temp_dir("simpan");
        let conn = init_db(&dir.join("books.db")).unwrap();
        let mut b = crate::data::tests::test_book("Hyouka 1", Some("978-6235467269"), "unread", Some("Hyouka"), Some(1.0));
        b.genre = Some("Mystery, School".into());
        b.kind = Some("light_novel".into());
        let id = save_book(&conn, &b, None).unwrap();
        let saved = get_book_by_id(&conn, id).unwrap();
        assert_eq!(saved.isbn.as_deref(), Some("9786235467269"));
        assert_eq!(saved.genre.as_deref(), Some("Mystery, School"));

        // Volume kedua dengan huruf berbeda masuk seri yang sama dan mewarisi genre
        let b2 = crate::data::tests::test_book("Hyouka 2", None, "unread", Some("HYOUKA"), Some(2.0));
        let id2 = save_book(&conn, &b2, None).unwrap();
        let saved2 = get_book_by_id(&conn, id2).unwrap();
        assert_eq!(saved2.series.as_deref(), Some("Hyouka"));
        assert_eq!(saved2.genre.as_deref(), Some("Mystery, School"));

        // Jenis volume seri disimpan di seri
        let mut b2m = saved2.clone();
        b2m.kind = Some("manga".into());
        save_book(&conn, &b2m, Some(id2)).unwrap();
        assert_eq!(get_book_by_id(&conn, id).unwrap().kind.as_deref(), Some("manga"));

        // Form lama tanpa field baru tidak menghapus kepemilikan
        conn.execute("UPDATE books SET ownership = 'loaned', loaned_to = 'Andi' WHERE id = ?1", [id]).unwrap();
        let mut old_form = get_book_by_id(&conn, id).unwrap();
        old_form.ownership = None;
        old_form.loaned_to = None;
        old_form.language = None;
        old_form.status = "finished".into();
        save_book(&conn, &old_form, Some(id)).unwrap();
        let after = get_book_by_id(&conn, id).unwrap();
        assert_eq!((after.ownership.as_deref(), after.loaned_to.as_deref(), after.status.as_str()), (Some("loaned"), Some("Andi"), "finished"));

        // Pindah ke buku lepas: seri lama tetap karena masih ada volume lain
        let mut lone = get_book_by_id(&conn, id2).unwrap();
        lone.series = None;
        lone.genre = Some("Slice of Life".into());
        save_book(&conn, &lone, Some(id2)).unwrap();
        let lone = get_book_by_id(&conn, id2).unwrap();
        assert_eq!((lone.series, lone.genre.as_deref()), (None, Some("Slice of Life")));
        assert_eq!(all_series(&conn).unwrap().len(), 1);

        // Hapus volume terakhir: seri tanpa data ikut hilang, genre-nya tetap ada di tag lain kalau dipakai
        conn.execute("DELETE FROM books WHERE id = ?1", [id]).unwrap();
        crate::commands::prune_unused(&conn).unwrap();
        assert_eq!(all_series(&conn).unwrap().len(), 1, "seri dengan genre disimpan walau kosong");

        // Kode produk diterima; ISBN dengan checksum salah ditolak saat disimpan dari form
        let code = crate::data::tests::test_book("X", Some("512402026"), "unread", None, None);
        assert!(crate::commands::validate_form(&code).is_ok());
        let typo = crate::data::tests::test_book("X", Some("9786230305529"), "unread", None, None);
        assert!(crate::commands::validate_form(&typo).unwrap_err().contains("ISBN tidak valid"));
        // ...tapi lewat jalur import tetap tersimpan apa adanya
        assert!(crate::commands::validate(&typo).is_ok());
        let id_typo = save_book(&conn, &typo, None).unwrap();
        assert_eq!(get_book_by_id(&conn, id_typo).unwrap().isbn.as_deref(), Some("9786230305529"));
    }

    #[test]
    fn hapus_buku_menghapus_tag_buku_lewat_foreign_key() {
        let dir = temp_dir("fk");
        let conn = init_db(&dir.join("books.db")).unwrap();
        let mut b = crate::data::tests::test_book("Lepas", None, "unread", None, None);
        b.genre = Some("Drama".into());
        let id = save_book(&conn, &b, None).unwrap();
        conn.execute("DELETE FROM books WHERE id = ?1", [id]).unwrap();
        let n: i64 = conn.query_row("SELECT COUNT(*) FROM book_tags", [], |r| r.get(0)).unwrap();
        assert_eq!(n, 0);
    }

    /// Dry run migrasi dengan salinan database asli:
    /// BOOK_MANAGER_TEST_DB=/path/books.db cargo test db_asli_migrasi -- --ignored --nocapture
    #[test]
    #[ignore]
    fn db_asli_migrasi_v2_utuh() {
        let src = std::env::var("BOOK_MANAGER_TEST_DB").expect("set BOOK_MANAGER_TEST_DB");
        let dir = temp_dir("asli_v2");
        let db = dir.join("books.db");
        fs::copy(&src, &db).unwrap();

        // Baca isi asli langsung dari salinan (sebelum migrasi)
        type Row = (i64, Option<String>, String, Option<String>, Option<String>, Option<i32>, Option<i32>,
                    Option<String>, Option<String>, String, Option<i32>, Option<String>, Option<String>,
                    Option<f64>, Option<String>, Option<String>);
        let before: Vec<Row> = {
            let c = Connection::open(&db).unwrap();
            let v: i64 = c.query_row("PRAGMA user_version", [], |r| r.get(0)).unwrap();
            assert_eq!(v, 1, "salinan harus schema v1");
            let mut st = c.prepare(
                "SELECT id, isbn, title, author, publisher, year, pages, cover_url, description, status, rating,
                        notes, series, volume, created_at, updated_at FROM books ORDER BY id").unwrap();
            let rows = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?,
                r.get(6)?, r.get(7)?, r.get(8)?, r.get(9)?, r.get(10)?, r.get(11)?, r.get(12)?, r.get(13)?,
                r.get(14)?, r.get(15)?))).unwrap().collect::<Result<Vec<_>>>().unwrap();
            rows
        };

        let conn = init_db(&db).unwrap();
        let after = all_books(&conn).unwrap();
        assert_eq!(after.len(), before.len());
        let mut not_isbn = vec![];
        for (o, n) in before.iter().zip(&after) {
            assert_eq!(Some(o.0), n.id);
            assert_eq!(o.2, n.title, "judul id {}", o.0);
            assert_eq!((&o.3, &o.4, o.5, o.6), (&n.author, &n.publisher, n.year, n.pages), "{}", o.2);
            assert_eq!((&o.7, &o.8, &o.9, o.10), (&n.cover_url, &n.description, &n.status, n.rating), "{}", o.2);
            assert_eq!(o.12.as_deref().map(str::to_lowercase), n.series.as_deref().map(str::to_lowercase), "{}", o.2);
            assert_eq!((o.13, &o.14, &o.15), (n.volume, &n.created_at, &n.updated_at), "{}", o.2);
            assert_eq!(o.1.as_deref().map(|a| a.replace(['-', ' '], "").to_uppercase()), n.isbn, "{}", o.2);
            assert_eq!(&o.11, &n.notes, "{}", o.2);
            if let Some(code) = &n.isbn {
                if !crate::isbn::is_valid_isbn(code) {
                    not_isbn.push(format!("{} ({code})", o.2));
                }
            }
        }
        let series = all_series(&conn).unwrap();
        println!("OK: {} buku, {} seri, kode bukan ISBN (tetap di kolom isbn): {:?}", after.len(), series.len(), not_isbn);
        for s in &series {
            let n = after.iter().filter(|b| b.series.as_deref() == Some(&s.name)).count();
            println!("  {} ({} volume, {})", s.name, n, s.kind.as_deref().unwrap_or("-"));
        }
        let lone: Vec<_> = after.iter().filter(|b| b.series.is_none()).map(|b| b.title.as_str()).collect();
        println!("  tanpa seri: {lone:?}");
        let fk: i64 = conn.query_row("SELECT COUNT(*) FROM pragma_foreign_key_check", [], |r| r.get(0)).unwrap();
        assert_eq!(fk, 0);
    }
}
