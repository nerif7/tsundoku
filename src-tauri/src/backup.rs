//! Mesin backup lokal (tahap 3 schema v2, lihat `plan.md` → "Mekanisme backup").
//!
//! Satu backup: hitung sidik jari data → `VACUUM INTO` ke `*.db.tmp` → verifikasi
//! (`integrity_check` + sidik jari salinan = sidik jari asli) → ganti nama ke nama akhir →
//! catat di `backup/manifest.json` → rapikan backup lama sesuai retensi.
//!
//! Jenis backup yang dikelola di sini (tercatat di manifest):
//! - `otomatis_…` saat aplikasi dibuka, sekali sehari, dilewati kalau data tidak berubah;
//! - `tutup_…` dari dialog pengingat saat aplikasi ditutup;
//! - `manual_…` dari tombol "Backup sekarang" (selalu dibuat).
//!
//! Backup `sebelum-…` (migrasi, import, pulihkan) dibuat `data::backup_with_prefix` dan
//! tidak tercatat di manifest; di sini hanya ikut dirapikan (10 terakhir per jenis).
//! File lain di folder backup (mis. `books_….db` dari versi lama, `terhapus.jsonl`) tidak
//! pernah disentuh.

use crate::data::{backup_dir, local_time};
use rusqlite::types::ValueRef;
use rusqlite::{Connection, OpenFlags};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// Satu proses saja yang boleh membaca-ubah-tulis `manifest.json` pada satu waktu
/// (backup dan unggah ke cloud berjalan di thread berbeda).
static MANIFEST_LOCK: Mutex<()> = Mutex::new(());

pub const MANIFEST: &str = "manifest.json";

/// Retensi (keputusan D11): backup otomatis & tutup.
pub const KEEP_DAYS: i64 = 7;
pub const KEEP_WEEKS: i64 = 8;
pub const KEEP_MONTHS: i64 = 24;
/// Backup manual yang disimpan.
pub const KEEP_MANUAL: usize = 10;
/// Backup `sebelum-…` yang disimpan per jenis (sebelum-import, sebelum-migrasi-v2, ...).
pub const KEEP_BEFORE: usize = 10;
/// Peringatan kalau backup terakhir lebih lama dari ini (hari).
pub const WARN_AFTER_DAYS: i64 = 7;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Saat aplikasi dibuka.
    Auto,
    /// Dari pengingat saat aplikasi ditutup.
    Close,
    /// Tombol "Backup sekarang".
    Manual,
}

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Kind::Auto => "otomatis",
            Kind::Close => "tutup",
            Kind::Manual => "manual",
        }
    }
}

/// Satu backup yang sudah terverifikasi, seperti tercatat di `manifest.json`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct BackupEntry {
    /// Nama file di folder backup, mis. `otomatis_2026-12-23_091200.db`.
    pub file: String,
    /// otomatis | tutup | manual
    pub kind: String,
    /// Waktu lokal "YYYY-MM-DD HH:MM:SS".
    pub created_at: String,
    pub size: u64,
    /// SHA-256 isi data (lihat `fingerprint`).
    pub fingerprint: String,
    pub books: i64,
    pub series: i64,
    /// Waktu lokal saat berhasil diunggah ke Cloudflare R2; kosong = belum (antrean).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub uploaded: Option<String>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct Manifest {
    #[serde(default)]
    pub version: u32,
    #[serde(default)]
    pub entries: Vec<BackupEntry>,
}

// ---------------------------------------------------------------- sidik jari

/// Tabel yang ikut sidik jari, dengan urutan baris yang tetap.
/// Kunci `settings` berawalan `status.` (mis. waktu unggah terakhir) tidak dihitung,
/// supaya mencatat status tidak dianggap "data berubah".
const FINGERPRINT_TABLES: [(&str, &str); 6] = [
    ("books", "SELECT * FROM books ORDER BY id"),
    ("series", "SELECT * FROM series ORDER BY id"),
    ("tags", "SELECT * FROM tags ORDER BY id"),
    ("series_tags", "SELECT * FROM series_tags ORDER BY series_id, tag_id"),
    ("book_tags", "SELECT * FROM book_tags ORDER BY book_id, tag_id"),
    ("settings", "SELECT * FROM settings WHERE key NOT LIKE 'status.%' ORDER BY key"),
];

/// SHA-256 dari isi semua tabel data, dalam urutan tetap. Sama persis untuk database
/// asli dan salinan `VACUUM INTO`-nya, berubah begitu satu nilai pun berubah.
pub fn fingerprint(conn: &Connection) -> Result<String, String> {
    let e = |e: rusqlite::Error| e.to_string();
    let mut h = Sha256::new();
    for (table, sql) in FINGERPRINT_TABLES {
        h.update(table.as_bytes());
        h.update([0u8]);
        let mut stmt = conn.prepare(sql).map_err(e)?;
        let cols = stmt.column_count();
        let mut rows = stmt.query([]).map_err(e)?;
        while let Some(row) = rows.next().map_err(e)? {
            h.update([b'R']);
            for i in 0..cols {
                match row.get_ref(i).map_err(e)? {
                    ValueRef::Null => h.update([b'N']),
                    ValueRef::Integer(v) => {
                        h.update([b'I']);
                        h.update(v.to_le_bytes());
                    }
                    ValueRef::Real(v) => {
                        h.update([b'F']);
                        h.update(v.to_le_bytes());
                    }
                    ValueRef::Text(t) => {
                        h.update([b'T']);
                        h.update((t.len() as u64).to_le_bytes());
                        h.update(t);
                    }
                    ValueRef::Blob(b) => {
                        h.update([b'B']);
                        h.update((b.len() as u64).to_le_bytes());
                        h.update(b);
                    }
                }
            }
        }
    }
    Ok(h.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

fn counts(conn: &Connection) -> Result<(i64, i64), String> {
    let books = conn.query_row("SELECT COUNT(*) FROM books", [], |r| r.get(0)).map_err(|e| e.to_string())?;
    let series = conn.query_row("SELECT COUNT(*) FROM series", [], |r| r.get(0)).map_err(|e| e.to_string())?;
    Ok((books, series))
}

// ---------------------------------------------------------------- manifest

fn manifest_path(db_path: &Path) -> PathBuf {
    backup_dir(db_path).join(MANIFEST)
}

/// Baca manifest. File yang hilang dari folder (dihapus manual) dibuang dari daftar.
/// Manifest yang rusak disimpan sebagai `manifest.rusak.json` dan diganti daftar kosong.
pub fn load_manifest(db_path: &Path) -> Manifest {
    let path = manifest_path(db_path);
    let Ok(text) = fs::read_to_string(&path) else {
        return Manifest::default();
    };
    match serde_json::from_str::<Manifest>(&text) {
        Ok(mut m) => {
            let dir = backup_dir(db_path);
            m.entries.retain(|e| dir.join(&e.file).is_file());
            m
        }
        Err(_) => {
            let _ = fs::rename(&path, path.with_file_name("manifest.rusak.json"));
            Manifest::default()
        }
    }
}

/// Tulis manifest lewat file sementara lalu ganti nama, supaya tidak pernah setengah jadi.
fn save_manifest(db_path: &Path, m: &Manifest) -> Result<(), String> {
    let path = manifest_path(db_path);
    let tmp = path.with_extension("json.tmp");
    let text = serde_json::to_string_pretty(&Manifest { version: 1, entries: m.entries.clone() })
        .map_err(|e| e.to_string())?;
    fs::write(&tmp, text).map_err(|e| format!("Gagal menulis {MANIFEST}: {e}"))?;
    fs::rename(&tmp, &path).map_err(|e| format!("Gagal menyimpan {MANIFEST}: {e}"))
}

/// Backup terbaru (jenis apa pun yang tercatat di manifest).
pub fn last_entry(m: &Manifest) -> Option<&BackupEntry> {
    m.entries.iter().max_by(|a, b| a.created_at.cmp(&b.created_at))
}

/// Hapus sisa `*.tmp` dari backup yang terputus (mis. aplikasi crash di tengah backup).
pub fn clean_tmp(db_path: &Path) {
    let Ok(entries) = fs::read_dir(backup_dir(db_path)) else { return };
    for e in entries.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        if name.ends_with(".db.tmp") || name == "manifest.json.tmp" {
            let _ = fs::remove_file(e.path());
        }
    }
}

// ---------------------------------------------------------------- membuat backup

/// Buka salinan read-only lalu pastikan utuh dan isinya sama dengan sidik jari asli.
fn verify(path: &Path, expected_fp: &str) -> Result<(), String> {
    let c = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)
        .map_err(|e| format!("tidak bisa dibuka: {e}"))?;
    let check: String = c
        .query_row("PRAGMA integrity_check", [], |r| r.get(0))
        .map_err(|e| format!("integrity_check gagal: {e}"))?;
    if check != "ok" {
        return Err(format!("integrity_check: {check}"));
    }
    let fp = fingerprint(&c).map_err(|e| format!("isi tidak terbaca: {e}"))?;
    if fp != expected_fp {
        return Err("isi salinan berbeda dengan database".into());
    }
    Ok(())
}

/// Buat backup jenis `kind`. Kalau `force` = false dan data sama persis dengan backup
/// terakhir, tidak ada yang dibuat (`Ok(None)`).
pub fn create(conn: &Connection, db_path: &Path, kind: Kind, force: bool) -> Result<Option<BackupEntry>, String> {
    let _guard = MANIFEST_LOCK.lock().map_err(|e| e.to_string())?;
    let dir = backup_dir(db_path);
    fs::create_dir_all(&dir).map_err(|e| format!("Gagal membuat folder backup: {e}"))?;
    let mut manifest = load_manifest(db_path);
    let fp = fingerprint(conn)?;
    if !force && last_entry(&manifest).is_some_and(|e| e.fingerprint == fp) {
        return Ok(None);
    }
    // Koleksi kosong (mis. folder baru sebelum "Pulihkan dari Cloudflare"): tidak ada yang
    // perlu dilindungi, dan backup kosong hanya akan mengotori daftar pulihkan di R2.
    if !force && last_entry(&manifest).is_none() && counts(conn)? == (0, 0) {
        return Ok(None);
    }

    let stamp = local_time(conn, "%Y-%m-%d_%H%M%S")?;
    let mut name = format!("{}_{stamp}.db", kind.name());
    let mut n = 2;
    while dir.join(&name).exists() {
        name = format!("{}_{stamp}_{n}.db", kind.name());
        n += 1;
    }
    let dest = dir.join(&name);
    let tmp = dir.join(format!("{name}.tmp"));
    let _ = fs::remove_file(&tmp);

    conn.execute("VACUUM INTO ?1", [tmp.to_string_lossy().to_string()])
        .map_err(|e| format!("Gagal membuat backup: {e}"))?;
    if let Err(msg) = verify(&tmp, &fp) {
        let _ = fs::remove_file(&tmp);
        return Err(format!("Backup gagal diverifikasi ({msg}). Database tidak diubah."));
    }
    fs::rename(&tmp, &dest).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        format!("Gagal menyimpan backup: {e}")
    })?;

    let (books, series) = counts(conn)?;
    let entry = BackupEntry {
        file: name,
        kind: kind.name().into(),
        created_at: local_time(conn, "%Y-%m-%d %H:%M:%S")?,
        size: fs::metadata(&dest).map(|m| m.len()).unwrap_or(0),
        fingerprint: fp,
        books,
        series,
        uploaded: None,
    };
    manifest.entries.push(entry.clone());
    let today = local_time(conn, "%Y-%m-%d")?;
    prune(&dir, &mut manifest, &today);
    save_manifest(db_path, &manifest)?;
    Ok(Some(entry))
}

/// Backup otomatis saat aplikasi dibuka: sekali sehari, dan hanya kalau data berubah
/// sejak backup terakhir.
pub fn auto_on_open(conn: &Connection, db_path: &Path) -> Result<Option<BackupEntry>, String> {
    clean_tmp(db_path);
    let today = local_time(conn, "%Y-%m-%d")?;
    let done_today = load_manifest(db_path)
        .entries
        .iter()
        .any(|e| e.kind == Kind::Auto.name() && e.created_at.starts_with(&today));
    if done_today {
        return Ok(None);
    }
    create(conn, db_path, Kind::Auto, false)
}

// ---------------------------------------------------------------- retensi

/// Jumlah hari sejak 1970-01-01 untuk "YYYY-MM-DD…" (algoritma days-from-civil).
fn day_number(date: &str) -> Option<i64> {
    let y: i64 = date.get(0..4)?.parse().ok()?;
    let m: i64 = date.get(5..7)?.parse().ok()?;
    let d: i64 = date.get(8..10)?.parse().ok()?;
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    Some(era * 146_097 + doe - 719_468)
}

/// Nomor minggu (mulai Senin). 1970-01-01 adalah Kamis.
fn week_number(day: i64) -> i64 {
    (day + 3).div_euclid(7)
}

fn month_number(date: &str) -> Option<i64> {
    let y: i64 = date.get(0..4)?.parse().ok()?;
    let m: i64 = date.get(5..7)?.parse().ok()?;
    Some(y * 12 + m - 1)
}

/// Rapikan backup lama. Yang disimpan:
/// - otomatis & tutup: semua dari 7 hari terakhir, yang terbaru per minggu untuk 8 minggu
///   terakhir, dan yang terbaru per bulan untuk 24 bulan terakhir;
/// - manual: 10 terakhir;
/// - `sebelum-…`: 10 terakhir per jenis (file di luar manifest).
pub fn prune(dir: &Path, manifest: &mut Manifest, today: &str) {
    let items: Vec<(&str, &str, &str)> = manifest
        .entries
        .iter()
        .map(|e| (e.file.as_str(), e.kind.as_str(), e.created_at.as_str()))
        .collect();
    let Some(keep) = keep_set(&items, today) else { return };
    manifest.entries.retain(|e| {
        if keep.contains(&e.file) {
            true
        } else {
            let _ = fs::remove_file(dir.join(&e.file));
            false
        }
    });
    prune_before_backups(dir);
}

/// Aturan retensi untuk daftar `(nama, jenis, waktu)`: nama yang disimpan.
/// Dipakai untuk folder backup lokal dan untuk isi `db/` di Cloudflare R2.
/// `None` kalau `today` tidak terbaca (tidak ada yang boleh dihapus).
pub fn keep_set(items: &[(&str, &str, &str)], today: &str) -> Option<HashSet<String>> {
    let today_day = day_number(today)?;
    let today_month = month_number(today)?;
    let mut keep: HashSet<String> = HashSet::new();

    // Terbaru dulu.
    let mut sorted: Vec<&(&str, &str, &str)> = items.iter().collect();
    sorted.sort_by(|a, b| b.2.cmp(a.2));

    let mut seen_week = HashSet::new();
    let mut seen_month = HashSet::new();
    let mut manual = 0;
    for &&(file, kind, created_at) in &sorted {
        if kind == Kind::Manual.name() {
            if manual < KEEP_MANUAL {
                keep.insert(file.to_string());
            }
            manual += 1;
            continue;
        }
        let (Some(day), Some(month)) = (day_number(created_at), month_number(created_at)) else {
            keep.insert(file.to_string()); // tanggal tidak terbaca: jangan dihapus
            continue;
        };
        let week = week_number(day);
        let newest_of_week = seen_week.insert(week);
        let newest_of_month = seen_month.insert(month);
        if today_day - day < KEEP_DAYS
            || (newest_of_week && week_number(today_day) - week < KEEP_WEEKS)
            || (newest_of_month && today_month - month < KEEP_MONTHS)
        {
            keep.insert(file.to_string());
        }
    }
    Some(keep)
}

/// `otomatis_2026-12-23_091200.db` (atau `…_091200_2.db`) → (jenis, "2026-12-23 09:12:00").
/// `None` untuk nama yang bukan backup buatan mesin ini.
pub fn parse_backup_name(name: &str) -> Option<(&'static str, String)> {
    let stem = name.strip_suffix(".db")?;
    let (kind, rest) = stem.split_once('_')?;
    let kind = [Kind::Auto, Kind::Close, Kind::Manual].into_iter().find(|k| k.name() == kind)?.name();
    let date = rest.get(0..10)?;
    let time = rest.get(11..17)?;
    day_number(date)?;
    if rest.as_bytes().get(10) != Some(&b'_') || !time.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let extra = &rest[17..];
    let extra_ok = extra.is_empty()
        || (extra.len() > 1 && extra.starts_with('_') && extra[1..].bytes().all(|b| b.is_ascii_digit()));
    if !extra_ok {
        return None;
    }
    Some((kind, format!("{date} {}:{}:{}", &time[0..2], &time[2..4], &time[4..6])))
}

/// Backup yang belum diunggah, terlama dulu.
pub fn pending_uploads(db_path: &Path) -> Vec<BackupEntry> {
    let mut v: Vec<BackupEntry> = load_manifest(db_path).entries.into_iter().filter(|e| e.uploaded.is_none()).collect();
    v.sort_by(|a, b| a.created_at.cmp(&b.created_at));
    v
}

/// Tandai satu backup sudah diunggah (`at` = waktu lokal).
pub fn mark_uploaded(db_path: &Path, file: &str, at: &str) -> Result<(), String> {
    let _guard = MANIFEST_LOCK.lock().map_err(|e| e.to_string())?;
    let mut m = load_manifest(db_path);
    if let Some(e) = m.entries.iter_mut().find(|e| e.file == file) {
        e.uploaded = Some(at.to_string());
        save_manifest(db_path, &m)?;
    }
    Ok(())
}

/// Isi `manifest.json` lokal apa adanya (untuk diunggah).
pub fn manifest_bytes(db_path: &Path) -> Option<Vec<u8>> {
    let _guard = MANIFEST_LOCK.lock().ok()?;
    fs::read(manifest_path(db_path)).ok()
}

/// `sebelum-import_2026-12-16_080110.db` → jenis `sebelum-import`; simpan 10 terakhir per jenis.
fn prune_before_backups(dir: &Path) {
    let Ok(entries) = fs::read_dir(dir) else { return };
    let mut groups: HashMap<String, Vec<String>> = HashMap::new();
    for e in entries.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        if !name.starts_with("sebelum-") || !name.ends_with(".db") {
            continue;
        }
        let Some((kind, rest)) = name.split_once('_') else { continue };
        // Bagian setelah jenis harus diawali tanggal, supaya file lain tidak ikut.
        if day_number(rest).is_none() {
            continue;
        }
        groups.entry(kind.to_string()).or_default().push(name);
    }
    for names in groups.values_mut() {
        names.sort(); // nama berisi tanggal & jam, jadi urutan nama = urutan waktu
        if names.len() > KEEP_BEFORE {
            for old in &names[..names.len() - KEEP_BEFORE] {
                let _ = fs::remove_file(dir.join(old));
            }
        }
    }
}

// ---------------------------------------------------------------- status & pemeriksaan

#[derive(Debug, Serialize)]
pub struct BackupStatus {
    pub last: Option<BackupEntry>,
    /// Jumlah backup yang tercatat di manifest.
    pub count: usize,
    /// Peringatan untuk ditampilkan (mis. backup terakhir sudah lama).
    pub warning: Option<String>,
    /// Cloudflare R2 sudah diatur (bucket + kunci).
    pub cloud_configured: bool,
    /// Waktu unggah terakhir yang berhasil.
    pub last_upload: Option<String>,
    /// Backup yang belum terunggah.
    pub pending_upload: usize,
    /// Peringatan cloud (mis. tertunda lebih dari 3 hari).
    pub cloud_warning: Option<String>,
}

/// Peringatan kalau ada backup yang belum terunggah lebih lama dari ini (hari).
pub const WARN_PENDING_DAYS: i64 = 3;

pub fn status(conn: &Connection, db_path: &Path, cloud_configured: bool) -> Result<BackupStatus, String> {
    let m = load_manifest(db_path);
    let last = last_entry(&m).cloned();
    let today = day_number(&local_time(conn, "%Y-%m-%d")?).unwrap_or(0);
    let warning = match &last {
        None => Some("Belum ada backup.".to_string()),
        Some(e) => match day_number(&e.created_at) {
            Some(d) if today - d > WARN_AFTER_DAYS => Some(format!("Backup terakhir sudah {} hari yang lalu.", today - d)),
            _ => None,
        },
    };
    let pending: Vec<&BackupEntry> = m.entries.iter().filter(|e| e.uploaded.is_none()).collect();
    let last_upload = m.entries.iter().filter_map(|e| e.uploaded.clone()).max();
    let oldest_pending = pending.iter().filter_map(|e| day_number(&e.created_at)).min();
    let cloud_warning = match oldest_pending {
        Some(d) if cloud_configured && today - d > WARN_PENDING_DAYS => {
            Some(format!("Ada backup yang belum terunggah sejak {} hari lalu.", today - d))
        }
        _ => None,
    };
    Ok(BackupStatus {
        last,
        count: m.entries.len(),
        warning,
        cloud_configured,
        last_upload,
        pending_upload: if cloud_configured { pending.len() } else { 0 },
        cloud_warning,
    })
}

#[derive(Debug, Serialize)]
pub struct CloseCheck {
    /// Ada perubahan sejak backup terakhir.
    pub changed: bool,
    /// Ringkasan perubahan untuk dialog, mis. "3 buku ditambah, 1 diubah".
    pub summary: String,
}

/// Apakah data berubah sejak backup terakhir, dan apa saja (dibandingkan per buku
/// dengan isi file backup terakhir).
pub fn close_check(conn: &Connection, db_path: &Path) -> Result<CloseCheck, String> {
    let m = load_manifest(db_path);
    let fp = fingerprint(conn)?;
    let Some(last) = last_entry(&m) else {
        if counts(conn)? == (0, 0) {
            return Ok(CloseCheck { changed: false, summary: String::new() });
        }
        return Ok(CloseCheck { changed: true, summary: "Belum ada backup sama sekali.".into() });
    };
    if last.fingerprint == fp {
        return Ok(CloseCheck { changed: false, summary: String::new() });
    }
    let summary = diff_summary(conn, &backup_dir(db_path).join(&last.file))
        .unwrap_or_else(|_| "Data berubah sejak backup terakhir.".into());
    Ok(CloseCheck { changed: true, summary })
}

fn book_rows(conn: &Connection) -> rusqlite::Result<HashMap<i64, String>> {
    // Isi baris buku sebagai satu teks untuk dibandingkan (tanpa kolom id).
    let mut stmt = conn.prepare("SELECT * FROM books")?;
    let cols = stmt.column_count();
    let rows = stmt.query_map([], |r| {
        let id: i64 = r.get("id")?;
        let mut s = String::new();
        for i in 0..cols {
            s.push_str(&format!("{:?}|", r.get_ref(i)?));
        }
        Ok((id, s))
    })?;
    rows.collect()
}

fn diff_summary(conn: &Connection, backup: &Path) -> Result<String, String> {
    let e = |e: rusqlite::Error| e.to_string();
    let old_conn = Connection::open_with_flags(backup, OpenFlags::SQLITE_OPEN_READ_ONLY).map_err(e)?;
    let old = book_rows(&old_conn).map_err(e)?;
    let new = book_rows(conn).map_err(e)?;
    let added = new.keys().filter(|id| !old.contains_key(id)).count();
    let removed = old.keys().filter(|id| !new.contains_key(id)).count();
    let changed = new.iter().filter(|(id, row)| old.get(id).is_some_and(|o| o != *row)).count();
    let mut parts = vec![];
    if added > 0 {
        parts.push(format!("{added} buku ditambah"));
    }
    if changed > 0 {
        parts.push(format!("{changed} diubah"));
    }
    if removed > 0 {
        parts.push(format!("{removed} dihapus"));
    }
    Ok(if parts.is_empty() {
        "Data seri atau genre berubah.".into()
    } else {
        format!("{}.", parts.join(", "))
    })
}

#[derive(Debug, Serialize)]
pub struct CheckResult {
    pub file: String,
    pub ok: bool,
    pub message: String,
}

/// "Periksa semua backup": buka setiap backup di manifest, cek utuh dan isinya masih sama
/// dengan sidik jari saat dibuat.
pub fn check_all(db_path: &Path) -> Vec<CheckResult> {
    let dir = backup_dir(db_path);
    let mut out: Vec<CheckResult> = load_manifest(db_path)
        .entries
        .iter()
        .map(|e| match verify(&dir.join(&e.file), &e.fingerprint) {
            Ok(()) => CheckResult { file: e.file.clone(), ok: true, message: "utuh".into() },
            Err(msg) => CheckResult { file: e.file.clone(), ok: false, message: msg },
        })
        .collect();
    out.sort_by(|a, b| b.file.cmp(&a.file));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::save_book;
    use crate::data::tests::test_book;
    use crate::db::init_db;

    fn temp_dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("tsundoku_backup_{name}_{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    fn setup(name: &str) -> (Connection, PathBuf) {
        let dir = temp_dir(name);
        let db = dir.join("books.db");
        let conn = init_db(&db).unwrap();
        save_book(&conn, &test_book("Hyouka 1", None, "finished", Some("Hyouka"), Some(1.0)), None).unwrap();
        save_book(&conn, &test_book("Wee!!!", None, "unread", None, None), None).unwrap();
        (conn, db)
    }

    fn files(db: &Path) -> Vec<String> {
        let mut v: Vec<String> = fs::read_dir(backup_dir(db))
            .map(|r| r.flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect())
            .unwrap_or_default();
        v.sort();
        v
    }

    #[test]
    fn tanggal_minggu_bulan() {
        assert_eq!(day_number("1970-01-01"), Some(0));
        assert_eq!(day_number("2000-03-01"), Some(11_017));
        assert_eq!(day_number("2026-12-23 09:12:00"), Some(20_810));
        // 2026-12-21 (Senin) s/d 2026-12-27 (Minggu) satu minggu; 2026-12-20 minggu sebelumnya.
        let w = |d| week_number(day_number(d).unwrap());
        assert_eq!(w("2026-12-21"), w("2026-12-27"));
        assert_eq!(w("2026-12-20") + 1, w("2026-12-21"));
        assert_eq!(month_number("2027-01-05").unwrap() - month_number("2026-12-31").unwrap(), 1);
        assert_eq!(day_number("bukan tanggal"), None);
    }

    #[test]
    fn sidik_jari_sama_untuk_salinan_dan_berubah_kalau_data_berubah() {
        let (conn, db) = setup("sidik");
        let a = fingerprint(&conn).unwrap();
        assert_eq!(a.len(), 64);
        assert_eq!(a, fingerprint(&conn).unwrap());
        let copy = db.with_file_name("salinan.db");
        conn.execute("VACUUM INTO ?1", [copy.to_string_lossy().to_string()]).unwrap();
        assert_eq!(a, fingerprint(&Connection::open(&copy).unwrap()).unwrap());

        // Kunci status.* tidak dihitung; pengaturan lain dihitung.
        conn.execute("INSERT INTO settings VALUES ('status.last_upload', 'x')", []).unwrap();
        assert_eq!(a, fingerprint(&conn).unwrap());
        conn.execute("INSERT INTO settings VALUES ('backup.keep_daily', '7')", []).unwrap();
        let b = fingerprint(&conn).unwrap();
        assert_ne!(a, b);
        conn.execute("UPDATE books SET notes = 'baru' WHERE title = 'Wee!!!'", []).unwrap();
        assert_ne!(b, fingerprint(&conn).unwrap());
    }

    #[test]
    fn backup_dilewati_kalau_tidak_berubah_manual_selalu_dibuat() {
        let (conn, db) = setup("lewati");
        let first = create(&conn, &db, Kind::Auto, false).unwrap().unwrap();
        assert!(first.file.starts_with("otomatis_") && first.file.ends_with(".db"));
        assert_eq!((first.books, first.series), (2, 1));
        assert!(first.size > 0);
        // Data sama: otomatis & tutup dilewati, manual tetap dibuat.
        assert!(create(&conn, &db, Kind::Close, false).unwrap().is_none());
        let manual = create(&conn, &db, Kind::Manual, true).unwrap().unwrap();
        assert_eq!(manual.fingerprint, first.fingerprint);
        // Setelah berubah, backup tutup dibuat.
        save_book(&conn, &test_book("Hyouka 2", None, "unread", Some("Hyouka"), Some(2.0)), None).unwrap();
        let close = create(&conn, &db, Kind::Close, false).unwrap().unwrap();
        assert!(close.file.starts_with("tutup_"));
        assert_eq!(close.books, 3);

        let m = load_manifest(&db);
        assert_eq!(m.entries.len(), 3);
        assert_eq!(last_entry(&m).unwrap().file, close.file);
        // Tidak ada file .tmp tersisa; semua backup lolos pemeriksaan.
        assert!(files(&db).iter().all(|f| !f.ends_with(".tmp")));
        assert!(check_all(&db).iter().all(|c| c.ok));
    }

    #[test]
    fn koleksi_kosong_tidak_dibackup_otomatis() {
        let dir = temp_dir("kosong");
        let db = dir.join("books.db");
        let conn = init_db(&db).unwrap();
        assert!(auto_on_open(&conn, &db).unwrap().is_none());
        assert!(create(&conn, &db, Kind::Close, false).unwrap().is_none());
        assert!(!close_check(&conn, &db).unwrap().changed);
        // Manual tetap boleh.
        assert!(create(&conn, &db, Kind::Manual, true).unwrap().is_some());
        // Setelah ada isi lalu semuanya dihapus: itu perubahan yang harus di-backup.
        let id = save_book(&conn, &test_book("Wee!!!", None, "unread", None, None), None).unwrap();
        create(&conn, &db, Kind::Close, false).unwrap().unwrap();
        conn.execute("DELETE FROM books WHERE id=?1", [id]).unwrap();
        assert!(close_check(&conn, &db).unwrap().changed);
        assert!(create(&conn, &db, Kind::Close, false).unwrap().is_some());
    }

    #[test]
    fn otomatis_sekali_sehari() {
        let (conn, db) = setup("harian");
        assert!(auto_on_open(&conn, &db).unwrap().is_some());
        assert!(auto_on_open(&conn, &db).unwrap().is_none());
        // Berubah di hari yang sama: tetap tidak ada backup otomatis kedua (itu tugas pengingat tutup).
        save_book(&conn, &test_book("Hyouka 2", None, "unread", Some("Hyouka"), Some(2.0)), None).unwrap();
        assert!(auto_on_open(&conn, &db).unwrap().is_none());
        assert_eq!(load_manifest(&db).entries.len(), 1);
    }

    #[test]
    fn sisa_tmp_dibersihkan_saat_dibuka() {
        let (conn, db) = setup("tmp");
        fs::create_dir_all(backup_dir(&db)).unwrap();
        fs::write(backup_dir(&db).join("otomatis_2026-12-20_090000.db.tmp"), b"setengah").unwrap();
        fs::write(backup_dir(&db).join("manifest.json.tmp"), b"{").unwrap();
        fs::write(backup_dir(&db).join("terhapus.jsonl"), b"{}\n").unwrap();
        auto_on_open(&conn, &db).unwrap();
        let f = files(&db);
        assert!(f.iter().all(|n| !n.ends_with(".tmp")), "{f:?}");
        assert!(f.contains(&"terhapus.jsonl".to_string()));
    }

    #[test]
    fn pengingat_tutup_meringkas_perubahan() {
        let (conn, db) = setup("tutup");
        // Belum ada backup sama sekali.
        assert!(close_check(&conn, &db).unwrap().changed);
        create(&conn, &db, Kind::Auto, false).unwrap();
        let c = close_check(&conn, &db).unwrap();
        assert!(!c.changed && c.summary.is_empty());

        save_book(&conn, &test_book("Hyouka 2", None, "unread", Some("Hyouka"), Some(2.0)), None).unwrap();
        save_book(&conn, &test_book("Hyouka 3", None, "unread", Some("Hyouka"), Some(3.0)), None).unwrap();
        conn.execute("UPDATE books SET status = 'finished' WHERE title = 'Wee!!!'", []).unwrap();
        let c = close_check(&conn, &db).unwrap();
        assert!(c.changed);
        assert_eq!(c.summary, "2 buku ditambah, 1 diubah.");

        create(&conn, &db, Kind::Close, false).unwrap();
        conn.execute("DELETE FROM books WHERE title = 'Hyouka 3'", []).unwrap();
        assert_eq!(close_check(&conn, &db).unwrap().summary, "1 dihapus.");

        create(&conn, &db, Kind::Close, false).unwrap();
        conn.execute("UPDATE series SET latest_volume = 6", []).unwrap();
        assert_eq!(close_check(&conn, &db).unwrap().summary, "Data seri atau genre berubah.");
    }

    fn fake_entry(dir: &Path, kind: &str, created_at: &str) -> BackupEntry {
        let file = format!("{kind}_{}.db", created_at.replace([' ', ':'], "_"));
        fs::write(dir.join(&file), b"x").unwrap();
        BackupEntry {
            file,
            kind: kind.into(),
            created_at: created_at.into(),
            size: 1,
            fingerprint: created_at.into(),
            books: 1,
            series: 0,
            uploaded: None,
        }
    }

    #[test]
    fn retensi_harian_mingguan_bulanan_dan_manual() {
        let dir = temp_dir("retensi");
        let mut m = Manifest::default();
        // Hari ini Rabu 2026-12-23. Dua backup per hari selama 400 hari ke belakang.
        let today = day_number("2026-12-23").unwrap();
        for back in 0..400 {
            let d = civil(today - back);
            for (kind, time) in [("otomatis", "09:00:00"), ("tutup", "22:00:00")] {
                m.entries.push(fake_entry(&dir, kind, &format!("{d} {time}")));
            }
        }
        for i in 0..15 {
            m.entries.push(fake_entry(&dir, "manual", &format!("2026-11-{:02} 12:00:00", i + 1)));
        }
        prune(&dir, &mut m, "2026-12-23");

        let kept: HashSet<&str> = m.entries.iter().map(|e| e.created_at.as_str()).collect();
        // 7 hari terakhir: semua (2 per hari).
        for back in 0..7 {
            let d = civil(today - back);
            assert!(kept.contains(format!("{d} 09:00:00").as_str()), "{d}");
            assert!(kept.contains(format!("{d} 22:00:00").as_str()), "{d}");
        }
        assert!(!kept.contains("2026-12-16 09:00:00")); // hari ke-8, bukan terbaru minggunya
        // Mingguan: yang terbaru per minggu = Minggu 22:00.
        assert!(kept.contains("2026-12-20 22:00:00"));
        // 8 minggu = minggu ini + 7 sebelumnya: Minggu 2026-11-08 masih, 2026-11-01 tidak lagi.
        assert!(kept.contains("2026-11-08 22:00:00"));
        assert!(!kept.contains("2026-11-08 09:00:00"));
        assert!(!kept.contains("2026-11-01 22:00:00"));
        // Bulanan: yang terbaru per bulan = tanggal terakhir bulan itu.
        assert!(kept.contains("2026-06-30 22:00:00"));
        assert!(kept.contains("2025-12-31 22:00:00"));
        assert!(!kept.contains("2026-06-29 22:00:00"));
        // Manual: 10 terakhir.
        let manual: Vec<_> = m.entries.iter().filter(|e| e.kind == "manual").collect();
        assert_eq!(manual.len(), KEEP_MANUAL);
        assert!(!kept.contains("2026-11-05 12:00:00"));
        assert!(kept.contains("2026-11-06 12:00:00"));

        // File yang dibuang dari manifest juga hilang dari folder; yang disimpan masih ada.
        let on_disk: HashSet<String> = fs::read_dir(&dir).unwrap().flatten()
            .map(|e| e.file_name().to_string_lossy().to_string()).collect();
        let listed: HashSet<String> = m.entries.iter().map(|e| e.file.clone()).collect();
        assert_eq!(on_disk, listed);
        // Total jauh lebih kecil dari 815 backup awal.
        assert!(m.entries.len() < 14 + 8 + 14 + KEEP_MANUAL + 2, "{}", m.entries.len());
    }

    /// Kebalikan `day_number` (untuk tes).
    fn civil(day: i64) -> String {
        let z = day + 719_468;
        let era = z.div_euclid(146_097);
        let doe = z - era * 146_097;
        let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let d = doy - (153 * mp + 2) / 5 + 1;
        let m = if mp < 10 { mp + 3 } else { mp - 9 };
        let y = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
        format!("{y:04}-{m:02}-{d:02}")
    }

    #[test]
    fn sebelum_disimpan_10_per_jenis_file_lain_tidak_disentuh() {
        let dir = temp_dir("sebelum");
        for i in 0..13 {
            fs::write(dir.join(format!("sebelum-import_2026-12-{:02}_080000.db", i + 1)), b"x").unwrap();
        }
        for i in 0..3 {
            fs::write(dir.join(format!("sebelum-migrasi-v1_2026-12-{:02}_080000.db", i + 1)), b"x").unwrap();
        }
        for name in ["books_2026-12-01_080000.db", "terhapus.jsonl", "sebelum-catatan.txt", "sebelum-x_bukan.db"] {
            fs::write(dir.join(name), b"x").unwrap();
        }
        prune(&dir, &mut Manifest::default(), "2026-12-23");
        let names: Vec<String> = fs::read_dir(&dir).unwrap().flatten()
            .map(|e| e.file_name().to_string_lossy().to_string()).collect();
        assert_eq!(names.iter().filter(|n| n.starts_with("sebelum-import_")).count(), 10);
        assert!(!names.contains(&"sebelum-import_2026-12-03_080000.db".to_string()));
        assert!(names.contains(&"sebelum-import_2026-12-04_080000.db".to_string()));
        assert_eq!(names.iter().filter(|n| n.starts_with("sebelum-migrasi-v1_")).count(), 3);
        for name in ["books_2026-12-01_080000.db", "terhapus.jsonl", "sebelum-catatan.txt", "sebelum-x_bukan.db"] {
            assert!(names.contains(&name.to_string()), "{name}");
        }
    }

    #[test]
    fn manifest_rusak_dan_backup_rusak_ketahuan() {
        let (conn, db) = setup("rusak");
        let e = create(&conn, &db, Kind::Manual, true).unwrap().unwrap();
        // Backup diubah dari luar -> pemeriksaan gagal.
        fs::write(backup_dir(&db).join(&e.file), b"bukan database").unwrap();
        let r = check_all(&db);
        assert_eq!(r.len(), 1);
        assert!(!r[0].ok);
        // File backup dihapus manual -> hilang dari daftar.
        fs::remove_file(backup_dir(&db).join(&e.file)).unwrap();
        assert!(load_manifest(&db).entries.is_empty());
        // Manifest rusak -> disimpan sebagai manifest.rusak.json, mulai daftar baru.
        fs::write(backup_dir(&db).join(MANIFEST), b"{ rusak").unwrap();
        assert!(load_manifest(&db).entries.is_empty());
        assert!(backup_dir(&db).join("manifest.rusak.json").is_file());
        assert!(create(&conn, &db, Kind::Auto, false).unwrap().is_some());
    }

    #[test]
    fn status_memberi_peringatan() {
        let (conn, db) = setup("status");
        let s = status(&conn, &db, false).unwrap();
        assert!(s.last.is_none() && s.warning.is_some());
        create(&conn, &db, Kind::Auto, false).unwrap();
        let s = status(&conn, &db, false).unwrap();
        assert_eq!(s.count, 1);
        assert!(s.warning.is_none());
        // Backup terakhir 10 hari lalu.
        let mut m = load_manifest(&db);
        m.entries[0].created_at = "2000-01-01 09:00:00".into();
        save_manifest(&db, &m).unwrap();
        assert!(status(&conn, &db, false).unwrap().warning.unwrap().contains("hari yang lalu"));
    }
}

#[cfg(test)]
mod real_db {
    use super::*;

    /// Backup salinan DB asli: `BOOK_MANAGER_TEST_DB=<salinan books.db> cargo test backup_db_asli -- --ignored`
    #[test]
    #[ignore]
    fn backup_db_asli_terverifikasi() {
        let src = std::env::var("BOOK_MANAGER_TEST_DB").expect("BOOK_MANAGER_TEST_DB belum diisi");
        let dir = std::env::temp_dir().join(format!("tsundoku_backup_asli_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let db = dir.join("books.db");
        fs::copy(&src, &db).unwrap();
        let conn = crate::db::init_db(&db).unwrap();
        let e = auto_on_open(&conn, &db).unwrap().unwrap();
        println!("{e:?}");
        assert_eq!(e.books, 56);
        assert!(!close_check(&conn, &db).unwrap().changed);
        assert!(check_all(&db).iter().all(|c| c.ok));
    }
}
