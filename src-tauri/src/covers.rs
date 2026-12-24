//! Sampul lokal (tahap 5 schema v2, lihat `plan.md` → "Sampul disimpan lokal" dan D7).
//!
//! Setiap sampul disimpan sekali di `covers\<sha256 isi>.<jpg|png|webp|gif>` di sebelah
//! `books.db`; `books.cover_file` berisi nama file itu, `books.cover_url` tetap menyimpan
//! link aslinya sebagai sumber. Gambar yang sama hanya tersimpan satu kali.
//!
//! Tampilan memuat file lewat protokol `cover://` (lihat `lib.rs`), yang hanya melayani
//! nama file berpola hash di folder `covers\`. Urutan tampil: file lokal → link asli →
//! sampul pengganti.
//!
//! Sumber sampul untuk buku yang belum punya file lokal, berurutan:
//! 1. `covers/<cover_file>` di Cloudflare R2 (kalau `cover_file` sudah terisi tapi filenya
//!    tidak ada, mis. setelah pulihkan di laptop baru);
//! 2. `cover_url` berupa `data:` (sampul dari file, versi lama) → didekode, lalu
//!    `cover_url` dikosongkan supaya base64 tidak tersimpan di database;
//! 3. `cover_url` berupa link http(s) → diunduh (10 detik, maks. 5 MB, harus gambar).

use base64::Engine;
use rusqlite::{params, Connection};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

pub const MAX_BYTES: u64 = 5 * 1024 * 1024;
/// File sampul yang tidak dipakai buku mana pun dihapus setelah sekian hari.
pub const UNUSED_DAYS: u64 = 90;
pub const R2_PREFIX: &str = "covers/";

pub fn covers_dir(db_path: &Path) -> PathBuf {
    db_path.parent().unwrap_or(Path::new(".")).join("covers")
}

/// Nama file sampul yang sah: 64 huruf heksadesimal kecil + ekstensi gambar.
pub fn is_valid_name(name: &str) -> bool {
    let Some((hash, ext)) = name.split_once('.') else { return false };
    hash.len() == 64
        && hash.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        && matches!(ext, "jpg" | "png" | "webp" | "gif" | "avif")
}

pub fn content_type(name: &str) -> &'static str {
    match name.rsplit('.').next() {
        Some("png") => "image/png",
        Some("webp") => "image/webp",
        Some("gif") => "image/gif",
        Some("avif") => "image/avif",
        _ => "image/jpeg",
    }
}

/// Jenis gambar dari beberapa byte pertamanya (bukan dari nama atau header server).
fn sniff(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("jpg")
    } else if bytes.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]) {
        Some("png")
    } else if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        Some("webp")
    } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        Some("gif")
    } else if bytes.len() >= 12 && &bytes[4..8] == b"ftyp" && matches!(&bytes[8..12], b"avif" | b"avis") {
        Some("avif")
    } else {
        None
    }
}

/// Keterangan singkat isi yang bukan gambar, untuk pesan error.
fn describe(bytes: &[u8]) -> String {
    let head = &bytes[..bytes.len().min(512)];
    let text = String::from_utf8_lossy(head).to_lowercase();
    if bytes.is_empty() {
        "isinya kosong".into()
    } else if text.trim_start().starts_with('<') || text.contains("<html") {
        "server mengirim halaman HTML, bukan gambar".into()
    } else if bytes.len() >= 12 && &bytes[4..8] == b"ftyp" {
        format!("format {} (HEIC/HEIF) tidak didukung", String::from_utf8_lossy(&bytes[8..12]).trim())
    } else {
        let hex: String = bytes.iter().take(8).map(|b| format!("{b:02x}")).collect();
        format!("bukan gambar JPG/PNG/WebP/GIF/AVIF (awal file: {hex})")
    }
}

/// Simpan gambar ke `covers\` dengan nama dari hash isinya (ditulis ke `.tmp` lalu diganti
/// nama). Kalau file dengan nama itu sudah ada, tidak ditulis ulang.
pub fn store(dir: &Path, bytes: &[u8]) -> Result<String, String> {
    if bytes.len() as u64 > MAX_BYTES {
        return Err("gambar lebih dari 5 MB".into());
    }
    let ext = sniff(bytes).ok_or_else(|| describe(bytes))?;
    let hash: String = Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect();
    let name = format!("{hash}.{ext}");
    let dest = dir.join(&name);
    if dest.is_file() {
        return Ok(name);
    }
    fs::create_dir_all(dir).map_err(|e| format!("folder covers tidak bisa dibuat: {e}"))?;
    let tmp = dir.join(format!("{name}.tmp"));
    fs::write(&tmp, bytes).map_err(|e| format!("gagal menulis sampul: {e}"))?;
    fs::rename(&tmp, &dest).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        format!("gagal menyimpan sampul: {e}")
    })?;
    Ok(name)
}

/// Isi `data:image/...;base64,....`.
fn decode_data_url(url: &str) -> Result<Vec<u8>, String> {
    let (meta, data) = url.strip_prefix("data:").and_then(|r| r.split_once(',')).ok_or("data URL tidak valid")?;
    if !meta.ends_with(";base64") {
        return Err("data URL bukan base64".into());
    }
    base64::engine::general_purpose::STANDARD
        .decode(data.trim())
        .map_err(|_| "base64 sampul rusak".to_string())
}

/// Unduh gambar dari link http(s): 10 detik, maksimal 5 MB. Header `Accept` meniru browser
/// supaya server gambar (mis. imgproxy di image.gramedia.net) mengirim format yang biasa.
pub fn download(url: &str) -> Result<Vec<u8>, String> {
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        return Err("link bukan http(s)".into());
    }
    let agent = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(10))
        .timeout(Duration::from_secs(10))
        .redirects(5)
        .build();
    let resp = agent
        .get(url)
        .set("User-Agent", "Tsundoku/0.4 (koleksi buku pribadi)")
        .set("Accept", "image/avif,image/webp,image/png,image/jpeg,image/*;q=0.8,*/*;q=0.5")
        .call()
        .map_err(|e| match e {
            ureq::Error::Status(code, _) => format!("server menjawab HTTP {code}"),
            ureq::Error::Transport(t) => format!("tidak bisa terhubung ({})", t.kind()),
        })?;
    let mut buf = Vec::new();
    resp.into_reader()
        .take(MAX_BYTES + 1)
        .read_to_end(&mut buf)
        .map_err(|e| format!("unduhan terputus: {e}"))?;
    if buf.len() as u64 > MAX_BYTES {
        return Err("gambar lebih dari 5 MB".into());
    }
    Ok(buf)
}

/// Satu buku yang sampulnya perlu disimpan lokal.
#[derive(Debug, Clone)]
pub struct Job {
    pub id: i64,
    pub title: String,
    pub cover_url: Option<String>,
    pub cover_file: Option<String>,
}

/// Buku yang punya sumber sampul tapi belum punya file lokal (atau filenya hilang).
pub fn jobs(conn: &Connection, db_path: &Path, only_id: Option<i64>) -> Result<Vec<Job>, String> {
    let dir = covers_dir(db_path);
    let mut stmt = conn
        .prepare(
            "SELECT id, title, cover_url, cover_file FROM books
             WHERE (?1 IS NULL OR id = ?1)
               AND (COALESCE(cover_url, '') <> '' OR COALESCE(cover_file, '') <> '')
             ORDER BY id",
        )
        .map_err(|e| e.to_string())?;
    let all = stmt
        .query_map([only_id], |r| {
            Ok(Job { id: r.get(0)?, title: r.get(1)?, cover_url: r.get(2)?, cover_file: r.get(3)? })
        })
        .map_err(|e| e.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;
    Ok(all
        .into_iter()
        .filter(|j| match j.cover_file.as_deref() {
            Some(f) if is_valid_name(f) => !dir.join(f).is_file(),
            _ => true,
        })
        .collect())
}

/// Ambil gambar untuk satu buku (tanpa menyentuh database). Hasil: nama file di `covers\`.
pub fn fetch(job: &Job, db_path: &Path, cloud: Option<&crate::cloud::Client>) -> Result<String, String> {
    let dir = covers_dir(db_path);
    // 1. Dari R2, kalau nama filenya sudah diketahui.
    if let (Some(file), Some(c)) = (job.cover_file.as_deref(), cloud) {
        if is_valid_name(file) {
            if let Ok(bytes) = c.get(&format!("{R2_PREFIX}{file}")) {
                let name = store(&dir, &bytes)?;
                if name == file {
                    return Ok(name);
                }
            }
        }
    }
    // 2–3. Dari cover_url.
    let url = job.cover_url.as_deref().map(str::trim).unwrap_or("");
    if url.is_empty() {
        return Err("tidak ada sumber sampul".into());
    }
    let bytes = if url.starts_with("data:") { decode_data_url(url)? } else { download(url)? };
    store(&dir, &bytes)
}

/// Catat hasil di database, hanya kalau sumbernya belum diubah sejak pekerjaan dimulai.
/// `updated_at` tidak diubah (ini salinan, bukan perubahan oleh pengguna). Sampul `data:`
/// dipindah: `cover_url` dikosongkan.
pub fn apply(conn: &Connection, job: &Job, name: &str) -> Result<bool, String> {
    let is_data = job.cover_url.as_deref().is_some_and(|u| u.starts_with("data:"));
    let n = conn
        .execute(
            "UPDATE books SET cover_file = ?1,
                cover_url = CASE WHEN ?2 THEN NULL ELSE cover_url END
             WHERE id = ?3 AND cover_url IS ?4 AND cover_file IS ?5",
            params![name, is_data, job.id, job.cover_url, job.cover_file],
        )
        .map_err(|e| e.to_string())?;
    Ok(n > 0)
}

/// Semua nama file sampul yang dipakai buku.
pub fn used_files(conn: &Connection) -> Result<HashSet<String>, String> {
    let mut stmt = conn
        .prepare("SELECT DISTINCT cover_file FROM books WHERE cover_file IS NOT NULL")
        .map_err(|e| e.to_string())?;
    let set = stmt
        .query_map([], |r| r.get::<_, String>(0))
        .map_err(|e| e.to_string())?
        .filter_map(Result::ok)
        .filter(|f| is_valid_name(f))
        .collect();
    Ok(set)
}

/// Hapus file sampul yang tidak dipakai buku mana pun dan lebih lama dari `UNUSED_DAYS`,
/// juga sisa `.tmp`. Hanya nama berpola hash yang pernah dihapus. Hasil: jumlah yang dihapus.
pub fn prune_unused(conn: &Connection, db_path: &Path) -> Result<usize, String> {
    let used = used_files(conn)?;
    let Ok(entries) = fs::read_dir(covers_dir(db_path)) else { return Ok(0) };
    let limit = Duration::from_secs(UNUSED_DAYS * 24 * 3600);
    let mut deleted = 0;
    for e in entries.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        let old = e
            .metadata()
            .and_then(|m| m.modified())
            .map(|t| SystemTime::now().duration_since(t).unwrap_or_default() > limit)
            .unwrap_or(false);
        let stale_tmp = name.ends_with(".tmp") && is_valid_name(name.trim_end_matches(".tmp"));
        if stale_tmp || (is_valid_name(&name) && !used.contains(&name) && old) {
            if fs::remove_file(e.path()).is_ok() {
                deleted += 1;
            }
        }
    }
    Ok(deleted)
}

#[derive(Debug, Serialize, Default, PartialEq)]
pub struct CacheResult {
    /// Sampul yang baru disimpan lokal.
    pub saved: usize,
    /// "Judul: alasan" untuk yang gagal (dicoba lagi lain kali).
    pub failed: Vec<String>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::save_book;
    use crate::data::tests::test_book;
    use crate::db::init_db;

    // PNG 1×1 piksel.
    const PNG: &[u8] = &[
        0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52, 0x00, 0x00,
        0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1F, 0x15, 0xC4, 0x89, 0x00, 0x00, 0x00,
        0x0D, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0xF8, 0xCF, 0xC0, 0xF0, 0x1F, 0x00, 0x05, 0x00, 0x01, 0xFF,
        0x89, 0x99, 0x3D, 0x1D, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
    ];

    fn setup(name: &str) -> (Connection, PathBuf) {
        let d = std::env::temp_dir().join(format!("tsundoku_covers_{name}_{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        let db = d.join("books.db");
        (init_db(&db).unwrap(), db)
    }

    #[test]
    fn nama_jenis_dan_simpan_sekali() {
        let (_c, db) = setup("simpan");
        let dir = covers_dir(&db);
        let name = store(&dir, PNG).unwrap();
        assert!(is_valid_name(&name) && name.ends_with(".png"));
        assert_eq!(fs::read(dir.join(&name)).unwrap(), PNG);
        // Isi sama -> nama sama, tidak ada file kedua.
        assert_eq!(store(&dir, PNG).unwrap(), name);
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
        // Bukan gambar / terlalu besar ditolak.
        assert!(store(&dir, b"<html>404</html>").unwrap_err().contains("HTML"));
        let mut big = vec![0xFF, 0xD8, 0xFF];
        big.resize(MAX_BYTES as usize + 1, 0);
        assert!(store(&dir, &big).is_err());

        assert_eq!(sniff(b"RIFF\0\0\0\0WEBPVP8 "), Some("webp"));
        assert_eq!(sniff(b"GIF89a.."), Some("gif"));
        assert_eq!(sniff(b"\0\0\0\x1cftypavif\0\0"), Some("avif"));
        assert_eq!(sniff(b"\0\0\0\x18ftypheic\0\0"), None);
        assert!(describe(b"\0\0\0\x18ftypheic\0\0").contains("HEIC"));
        assert!(describe(b"<!DOCTYPE html><html>").contains("HTML"));
        assert!(describe(&[1, 2, 3, 4, 5, 6, 7, 8, 9]).contains("0102030405060708"));
        assert!(is_valid_name(&format!("{}.avif", "a".repeat(64))));
        assert!(!is_valid_name("../books.db"));
        assert!(!is_valid_name(&format!("{}.exe", "a".repeat(64))));
        assert!(!is_valid_name(&format!("{}.jpg", "A".repeat(64))));
        assert_eq!(content_type("x.webp"), "image/webp");
    }

    #[test]
    fn data_url_dipindah_ke_file_dan_dikosongkan() {
        let (conn, db) = setup("data");
        let mut b = test_book("Wee!!!", None, "unread", None, None);
        let encoded = base64::engine::general_purpose::STANDARD.encode(PNG);
        b.cover_url = Some(format!("data:image/png;base64,{encoded}"));
        let id = save_book(&conn, &b, None).unwrap();
        let before: String = conn.query_row("SELECT updated_at FROM books WHERE id=?1", [id], |r| r.get(0)).unwrap();

        let js = jobs(&conn, &db, None).unwrap();
        assert_eq!(js.len(), 1);
        let name = fetch(&js[0], &db, None).unwrap();
        assert!(apply(&conn, &js[0], &name).unwrap());
        let (url, file, after): (Option<String>, Option<String>, String) = conn
            .query_row("SELECT cover_url, cover_file, updated_at FROM books WHERE id=?1", [id], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?))
            })
            .unwrap();
        assert_eq!(url, None);
        assert_eq!(file.as_deref(), Some(name.as_str()));
        assert_eq!(before, after, "updated_at tidak berubah");
        assert!(jobs(&conn, &db, None).unwrap().is_empty());

        // File hilang -> buku masuk daftar lagi (mis. setelah pulihkan di laptop baru).
        fs::remove_file(covers_dir(&db).join(&name)).unwrap();
        assert_eq!(jobs(&conn, &db, Some(id)).unwrap().len(), 1);
        assert!(fetch(&jobs(&conn, &db, None).unwrap()[0], &db, None).is_err()); // tidak ada sumber lain
        assert!(decode_data_url("data:image/png;base64,@@@").is_err());
    }

    #[test]
    fn hasil_tidak_ditulis_kalau_sumber_sudah_diganti() {
        let (conn, db) = setup("ganti");
        let mut b = test_book("Hyouka 1", None, "unread", None, None);
        b.cover_url = Some("https://contoh.test/a.jpg".into());
        let id = save_book(&conn, &b, None).unwrap();
        let job = jobs(&conn, &db, None).unwrap().remove(0);
        // Pengguna mengganti link sampul selagi unduhan berjalan.
        b.cover_url = Some("https://contoh.test/b.jpg".into());
        save_book(&conn, &b, Some(id)).unwrap();
        assert!(!apply(&conn, &job, &store(&covers_dir(&db), PNG).unwrap()).unwrap());
        let file: Option<String> = conn.query_row("SELECT cover_file FROM books WHERE id=?1", [id], |r| r.get(0)).unwrap();
        assert_eq!(file, None);
    }

    #[test]
    fn ganti_atau_hapus_link_mengosongkan_file_lokal() {
        let (conn, db) = setup("reset");
        let mut b = test_book("Hyouka 1", None, "unread", None, None);
        b.cover_url = Some("https://contoh.test/a.jpg".into());
        let id = save_book(&conn, &b, None).unwrap();
        let name = store(&covers_dir(&db), PNG).unwrap();
        conn.execute("UPDATE books SET cover_file=?1 WHERE id=?2", params![name, id]).unwrap();
        let file = |conn: &Connection| -> Option<String> {
            conn.query_row("SELECT cover_file FROM books WHERE id=?1", [id], |r| r.get(0)).unwrap()
        };
        // Simpan tanpa mengubah link: file lokal tetap.
        b.notes = Some("catatan".into());
        save_book(&conn, &b, Some(id)).unwrap();
        assert_eq!(file(&conn).as_deref(), Some(name.as_str()));
        // Link diganti: file lokal dikosongkan (diunduh ulang dari link baru).
        b.cover_url = Some("https://contoh.test/b.jpg".into());
        save_book(&conn, &b, Some(id)).unwrap();
        assert_eq!(file(&conn), None);
        // Sampul dihapus dari form (cover_file = ""): kosong walau link sudah kosong.
        conn.execute("UPDATE books SET cover_url=NULL, cover_file=?1 WHERE id=?2", params![name, id]).unwrap();
        b.cover_url = None;
        b.cover_file = Some(String::new());
        save_book(&conn, &b, Some(id)).unwrap();
        assert_eq!(file(&conn), None);
    }

    #[test]
    fn sampul_tak_terpakai_dirapikan_setelah_90_hari() {
        let (conn, db) = setup("rapikan");
        let dir = covers_dir(&db);
        let used = store(&dir, PNG).unwrap();
        let mut b = test_book("Wee!!!", None, "unread", None, None);
        b.cover_file = Some(used.clone());
        save_book(&conn, &b, None).unwrap();
        let unused_new = format!("{}.jpg", "b".repeat(64));
        let unused_old = format!("{}.jpg", "c".repeat(64));
        for n in [&unused_new, &unused_old] {
            fs::write(dir.join(n), b"x").unwrap();
        }
        fs::write(dir.join(format!("{}.jpg.tmp", "d".repeat(64))), b"x").unwrap();
        fs::write(dir.join("catatan.txt"), b"x").unwrap();
        let old = SystemTime::now() - Duration::from_secs((UNUSED_DAYS + 1) * 24 * 3600);
        fs::File::options().write(true).open(dir.join(&unused_old)).unwrap().set_modified(old).unwrap();

        assert_eq!(prune_unused(&conn, &db).unwrap(), 2); // yang lama + sisa .tmp
        let names: HashSet<String> =
            fs::read_dir(&dir).unwrap().flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect();
        assert!(names.contains(&used));
        assert!(names.contains(&unused_new));
        assert!(names.contains("catatan.txt"));
        assert!(!names.contains(&unused_old));
    }
}

#[cfg(test)]
mod http_tiruan {
    //! `TSUNDOKU_HTTP_TEST_URL=http://127.0.0.1:5066 cargo test http_tiruan -- --ignored`
    //! (server menyediakan /sampul.png, /bukan.jpg berisi HTML, /pindah → /sampul.png).
    use super::*;

    #[test]
    #[ignore]
    fn unduh_dari_server_tiruan() {
        let base = std::env::var("TSUNDOKU_HTTP_TEST_URL").expect("TSUNDOKU_HTTP_TEST_URL belum diisi");
        let dir = std::env::temp_dir().join(format!("tsundoku_http_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let png = download(&format!("{base}/sampul.png")).unwrap();
        let name = store(&dir, &png).unwrap();
        assert!(name.ends_with(".png"));
        // Pengalihan diikuti, hasilnya file yang sama.
        assert_eq!(store(&dir, &download(&format!("{base}/pindah")).unwrap()).unwrap(), name);
        // HTML dengan nama .jpg ditolak saat disimpan.
        let html = download(&format!("{base}/bukan.jpg")).unwrap();
        assert!(store(&dir, &html).unwrap_err().contains("HTML"));
        // 404 dan server mati: pesan jelas.
        assert!(download(&format!("{base}/tidak-ada.jpg")).unwrap_err().contains("404"));
        assert!(download("http://127.0.0.1:1/x.jpg").unwrap_err().contains("tidak bisa terhubung"));
        assert!(download("ftp://contoh/x.jpg").is_err());
    }
}
