//! Unggah backup ke Cloudflare R2 (tahap 4 schema v2, lihat `plan.md` → "Arsitektur Cloudflare").
//!
//! R2 memakai API yang kompatibel dengan S3. Request ditandatangani sendiri dengan
//! AWS Signature Version 4 (region `auto`, layanan `s3`); tanda tangannya diuji terhadap
//! hasil `botocore` (library resmi AWS) di tes `tanda_tangan_sama_dengan_botocore`.
//!
//! Isi bucket:
//! - `db/<nama backup>.db`: snapshot dari `backup/` (otomatis, tutup, manual);
//! - `snapshot/tsundoku-terbaru.json`: export lengkap format v2 (untuk tampilan Android);
//! - `manifest.json`: salinan manifest lokal.
//!
//! PUT di S3/R2 bersifat atomik (objek baru terlihat setelah unggahan selesai), jadi
//! pembaca tidak pernah melihat file setengah jadi tanpa perlu nama sementara.
//!
//! **Kunci (Access Key ID + Secret) hanya disimpan di Windows Credential Manager**
//! (`keyring`), tidak pernah di database, file, log, atau pesan error. Account ID dan nama
//! bucket bukan rahasia dan disimpan di tabel `settings` (`cloud.account_id`, `cloud.bucket`).

use crate::backup;
use crate::db::{delete_setting, get_setting, set_setting};
use hmac::{Hmac, Mac};
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::io::Read;
use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const KEY_ACCOUNT: &str = "cloud.account_id";
const KEY_BUCKET: &str = "cloud.bucket";
const KEYRING_SERVICE: &str = "tsundoku-r2";
const KEYRING_USER: &str = "default";
const REGION: &str = "auto";

pub const SNAPSHOT_KEY: &str = "snapshot/tsundoku-terbaru.json";
pub const MANIFEST_KEY: &str = "manifest.json";
pub const DB_PREFIX: &str = "db/";

// ---------------------------------------------------------------- pengaturan & kunci

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Keys {
    pub access_key_id: String,
    pub secret_access_key: String,
}

/// Yang ditampilkan di dialog pengaturan (tanpa kunci).
#[derive(Debug, Serialize)]
pub struct CloudInfo {
    pub account_id: Option<String>,
    pub bucket: Option<String>,
    /// Kunci tersimpan di Credential Manager.
    pub has_keys: bool,
}

#[derive(Debug, Clone)]
pub struct Config {
    pub account_id: String,
    pub bucket: String,
}

fn keyring_entry() -> Result<keyring::Entry, String> {
    keyring::Entry::new(KEYRING_SERVICE, KEYRING_USER).map_err(|e| format!("Credential Manager tidak bisa dibuka: {e}"))
}

pub fn load_keys() -> Result<Option<Keys>, String> {
    match keyring_entry()?.get_password() {
        Ok(text) => Ok(serde_json::from_str(&text).ok()),
        Err(keyring::Error::NoEntry) => Ok(None),
        Err(e) => Err(format!("Kunci Cloudflare tidak bisa dibaca dari Credential Manager: {e}")),
    }
}

fn save_keys(keys: &Keys) -> Result<(), String> {
    let text = serde_json::to_string(keys).map_err(|e| e.to_string())?;
    keyring_entry()?
        .set_password(&text)
        .map_err(|e| format!("Kunci Cloudflare tidak bisa disimpan ke Credential Manager: {e}"))
}

fn delete_keys() -> Result<(), String> {
    match keyring_entry()?.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(e) => Err(format!("Kunci Cloudflare tidak bisa dihapus dari Credential Manager: {e}")),
    }
}

pub fn load_config(conn: &Connection) -> Result<Option<Config>, String> {
    let account = get_setting(conn, KEY_ACCOUNT)?;
    let bucket = get_setting(conn, KEY_BUCKET)?;
    Ok(match (account, bucket) {
        (Some(account_id), Some(bucket)) => Some(Config { account_id, bucket }),
        _ => None,
    })
}

pub fn info(conn: &Connection) -> Result<CloudInfo, String> {
    Ok(CloudInfo {
        account_id: get_setting(conn, KEY_ACCOUNT)?,
        bucket: get_setting(conn, KEY_BUCKET)?,
        has_keys: load_keys().ok().flatten().is_some(),
    })
}

/// Pengaturan lengkap (Account ID, bucket, dan kunci) sudah ada.
pub fn is_configured(conn: &Connection) -> bool {
    matches!(load_config(conn), Ok(Some(_))) && matches!(load_keys(), Ok(Some(_)))
}

fn validate_account(id: &str) -> Result<(), String> {
    if id.len() == 32 && id.bytes().all(|b| b.is_ascii_hexdigit()) {
        Ok(())
    } else {
        Err("Account ID harus 32 karakter heksadesimal (lihat di URL dashboard Cloudflare atau halaman R2).".into())
    }
}

fn validate_bucket(b: &str) -> Result<(), String> {
    let ok = (3..=63).contains(&b.len())
        && b.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')
        && !b.starts_with('-')
        && !b.ends_with('-');
    if ok {
        Ok(())
    } else {
        Err("Nama bucket hanya boleh huruf kecil, angka, dan tanda hubung (3–63 karakter).".into())
    }
}

/// Simpan pengaturan. Kunci hanya diganti kalau keduanya diisi; kosong = pakai yang tersimpan.
pub fn save(conn: &Connection, account_id: &str, bucket: &str, keys: Option<Keys>) -> Result<(), String> {
    let account_id = account_id.trim().to_lowercase();
    let bucket = bucket.trim().to_string();
    validate_account(&account_id)?;
    validate_bucket(&bucket)?;
    if let Some(k) = &keys {
        if k.access_key_id.trim().is_empty() || k.secret_access_key.trim().is_empty() {
            return Err("Access Key ID dan Secret Access Key harus diisi keduanya.".into());
        }
    }
    if keys.is_none() && load_keys()?.is_none() {
        return Err("Isi Access Key ID dan Secret Access Key.".into());
    }
    if let Some(k) = keys {
        save_keys(&Keys {
            access_key_id: k.access_key_id.trim().to_string(),
            secret_access_key: k.secret_access_key.trim().to_string(),
        })?;
    }
    set_setting(conn, KEY_ACCOUNT, &account_id)?;
    set_setting(conn, KEY_BUCKET, &bucket)
}

/// Hapus pengaturan cloud dan kuncinya (isi bucket tidak disentuh).
pub fn clear(conn: &Connection) -> Result<(), String> {
    delete_keys()?;
    delete_setting(conn, KEY_ACCOUNT)?;
    delete_setting(conn, KEY_BUCKET)
}

// ---------------------------------------------------------------- tanda tangan SigV4

type HmacSha256 = Hmac<Sha256>;

fn hmac(key: &[u8], data: &str) -> Vec<u8> {
    let mut mac = HmacSha256::new_from_slice(key).expect("HMAC menerima kunci sepanjang apa pun");
    mac.update(data.as_bytes());
    mac.finalize().into_bytes().to_vec()
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

pub fn sha256_hex(data: &[u8]) -> String {
    hex(&Sha256::digest(data))
}

/// Encode satu bagian URI menurut aturan SigV4: huruf, angka, `-_.~` apa adanya;
/// `/` dibiarkan kalau `keep_slash` (path), sisanya `%XX` huruf besar.
fn uri_encode(s: &str, keep_slash: bool) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            b'/' if keep_slash => out.push('/'),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// Query string kanonik: parameter diurutkan, kunci dan nilai di-encode.
fn canonical_query(query: &[(&str, &str)]) -> String {
    let mut pairs: Vec<(String, String)> =
        query.iter().map(|(k, v)| (uri_encode(k, false), uri_encode(v, false))).collect();
    pairs.sort();
    pairs.iter().map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>().join("&")
}

/// Header `Authorization` SigV4 untuk request dengan header `host`, `x-amz-content-sha256`,
/// dan `x-amz-date`. `amz_date` = "YYYYMMDDTHHMMSSZ" (UTC).
fn authorization(
    keys: &Keys,
    method: &str,
    host: &str,
    canonical_uri: &str,
    canonical_query: &str,
    payload_hash: &str,
    amz_date: &str,
) -> String {
    let date = &amz_date[..8];
    let signed_headers = "host;x-amz-content-sha256;x-amz-date";
    let canonical_request = format!(
        "{method}\n{canonical_uri}\n{canonical_query}\nhost:{host}\nx-amz-content-sha256:{payload_hash}\nx-amz-date:{amz_date}\n\n{signed_headers}\n{payload_hash}"
    );
    let scope = format!("{date}/{REGION}/s3/aws4_request");
    let string_to_sign = format!("AWS4-HMAC-SHA256\n{amz_date}\n{scope}\n{}", sha256_hex(canonical_request.as_bytes()));
    let k_date = hmac(format!("AWS4{}", keys.secret_access_key).as_bytes(), date);
    let k_region = hmac(&k_date, REGION);
    let k_service = hmac(&k_region, "s3");
    let k_signing = hmac(&k_service, "aws4_request");
    let signature = hex(&hmac(&k_signing, &string_to_sign));
    format!(
        "AWS4-HMAC-SHA256 Credential={}/{scope}, SignedHeaders={signed_headers}, Signature={signature}",
        keys.access_key_id
    )
}

/// Waktu UTC sekarang sebagai "YYYYMMDDTHHMMSSZ".
fn amz_now() -> String {
    let secs = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
    let (days, rem) = (secs.div_euclid(86_400), secs.rem_euclid(86_400));
    // civil-from-days
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
    format!("{y:04}{m:02}{d:02}T{:02}{:02}{:02}Z", rem / 3600, rem % 3600 / 60, rem % 60)
}

// ---------------------------------------------------------------- klien

#[derive(Clone)]
pub struct Client {
    /// mis. `https://<account>.r2.cloudflarestorage.com` (tanpa `/` di akhir).
    base_url: String,
    host: String,
    bucket: String,
    keys: Keys,
    agent: ureq::Agent,
}

/// Satu objek di bucket.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Object {
    pub key: String,
    pub size: u64,
}

impl Client {
    pub fn new(config: &Config, keys: Keys) -> Self {
        Self::with_base_url(&format!("https://{}.r2.cloudflarestorage.com", config.account_id), &config.bucket, keys)
    }

    /// Untuk tes dengan server S3 tiruan.
    pub fn with_base_url(base_url: &str, bucket: &str, keys: Keys) -> Self {
        let base_url = base_url.trim_end_matches('/').to_string();
        let host = base_url.split("://").nth(1).unwrap_or(&base_url).to_string();
        let agent = ureq::AgentBuilder::new()
            .timeout_connect(Duration::from_secs(10))
            .timeout(Duration::from_secs(60))
            .build();
        Self { base_url, host, bucket: bucket.to_string(), keys, agent }
    }

    /// Kirim satu request; hasil (kode status, isi). Kode 4xx/5xx bukan error di sini.
    fn send(&self, method: &str, key: Option<&str>, query: &[(&str, &str)], body: &[u8], content_type: Option<&str>) -> Result<(u16, Vec<u8>), String> {
        let path = match key {
            Some(k) => format!("/{}/{}", self.bucket, k),
            None => format!("/{}", self.bucket),
        };
        let canonical_uri = uri_encode(&path, true);
        let query_str = canonical_query(query);
        let payload_hash = sha256_hex(body);
        let amz_date = amz_now();
        let auth = authorization(&self.keys, method, &self.host, &canonical_uri, &query_str, &payload_hash, &amz_date);
        let url = if query_str.is_empty() {
            format!("{}{canonical_uri}", self.base_url)
        } else {
            format!("{}{canonical_uri}?{query_str}", self.base_url)
        };
        let mut req = self
            .agent
            .request(method, &url)
            .set("x-amz-date", &amz_date)
            .set("x-amz-content-sha256", &payload_hash)
            .set("Authorization", &auth);
        if let Some(ct) = content_type {
            req = req.set("Content-Type", ct);
        }
        let resp = if body.is_empty() && method != "PUT" { req.call() } else { req.send_bytes(body) };
        let resp = match resp {
            Ok(r) => r,
            Err(ureq::Error::Status(_, r)) => r,
            Err(ureq::Error::Transport(t)) => {
                return Err(format!("Tidak bisa terhubung ke Cloudflare ({}). Periksa koneksi internet.", t.kind()));
            }
        };
        let status = resp.status();
        let mut buf = Vec::new();
        resp.into_reader().take(64 * 1024 * 1024).read_to_end(&mut buf).map_err(|e| e.to_string())?;
        Ok((status, buf))
    }

    fn check(&self, status: u16, body: &[u8], what: &str) -> Result<(), String> {
        if (200..300).contains(&status) {
            return Ok(());
        }
        let text = String::from_utf8_lossy(body);
        let code = xml_tag(&text, "Code").unwrap_or_default();
        Err(match (status, code.as_str()) {
            (_, "NoSuchBucket") => format!("Bucket \"{}\" tidak ditemukan. Periksa nama bucket dan Account ID.", self.bucket),
            (401 | 403, _) | (_, "InvalidAccessKeyId" | "SignatureDoesNotMatch" | "AccessDenied") => {
                "Kunci ditolak Cloudflare. Periksa Access Key ID dan Secret Access Key, dan pastikan token punya izin baca & tulis untuk bucket ini.".into()
            }
            _ if code.is_empty() => format!("{what} gagal (HTTP {status})."),
            _ => format!("{what} gagal (HTTP {status}, {code})."),
        })
    }

    pub fn put(&self, key: &str, body: &[u8], content_type: &str) -> Result<(), String> {
        let (status, resp) = self.send("PUT", Some(key), &[], body, Some(content_type))?;
        self.check(status, &resp, &format!("Unggah {key}"))
    }

    pub fn get(&self, key: &str) -> Result<Vec<u8>, String> {
        let (status, resp) = self.send("GET", Some(key), &[], &[], None)?;
        self.check(status, &resp, &format!("Unduh {key}"))?;
        Ok(resp)
    }

    pub fn delete(&self, key: &str) -> Result<(), String> {
        let (status, resp) = self.send("DELETE", Some(key), &[], &[], None)?;
        self.check(status, &resp, &format!("Hapus {key}"))
    }

    /// Semua objek berawalan `prefix` (mengikuti halaman lanjutan).
    pub fn list(&self, prefix: &str) -> Result<Vec<Object>, String> {
        let mut out = vec![];
        let mut token: Option<String> = None;
        loop {
            let mut q = vec![("list-type", "2"), ("prefix", prefix)];
            if let Some(t) = &token {
                q.push(("continuation-token", t.as_str()));
            }
            let (status, resp) = self.send("GET", None, &q, &[], None)?;
            self.check(status, &resp, "Membaca isi bucket")?;
            let text = String::from_utf8_lossy(&resp);
            out.extend(parse_list(&text));
            match (xml_tag(&text, "IsTruncated").as_deref(), xml_tag(&text, "NextContinuationToken")) {
                (Some("true"), Some(t)) => token = Some(t),
                _ => break,
            }
        }
        Ok(out)
    }

    /// Uji koneksi: baca isi bucket (paling banyak 1 objek).
    pub fn test(&self) -> Result<(), String> {
        let (status, resp) = self.send("GET", None, &[("list-type", "2"), ("max-keys", "1")], &[], None)?;
        self.check(status, &resp, "Uji koneksi")
    }
}

fn xml_unescape(s: &str) -> String {
    s.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'").replace("&amp;", "&")
}

/// Isi tag pertama `<tag>…</tag>`.
fn xml_tag(text: &str, tag: &str) -> Option<String> {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    let start = text.find(&open)? + open.len();
    let end = text[start..].find(&close)? + start;
    Some(xml_unescape(&text[start..end]))
}

fn parse_list(text: &str) -> Vec<Object> {
    text.split("<Contents>")
        .skip(1)
        .filter_map(|block| {
            let block = block.split("</Contents>").next()?;
            Some(Object {
                key: xml_tag(block, "Key")?,
                size: xml_tag(block, "Size").and_then(|s| s.parse().ok()).unwrap_or(0),
            })
        })
        .collect()
}

// ---------------------------------------------------------------- sinkronisasi

/// Data yang diambil dari database (selagi terkunci) sebelum unggahan dimulai, supaya
/// database tidak tertahan selama menunggu jaringan.
pub struct SyncInput {
    pub client: Client,
    /// Export JSON lengkap saat ini.
    pub snapshot_json: String,
    /// Waktu lokal "YYYY-MM-DD HH:MM:SS" untuk dicatat sebagai waktu unggah.
    pub now_local: String,
    /// Nama file sampul yang dipakai buku saat ini (`covers\`).
    pub cover_files: Vec<String>,
}

#[derive(Debug, Serialize, Default, PartialEq)]
pub struct SyncResult {
    /// Snapshot `.db` yang diunggah kali ini.
    pub uploaded: usize,
    /// Backup lama di R2 yang dihapus sesuai retensi.
    pub deleted: usize,
    /// Sampul baru yang diunggah ke `covers/`.
    pub covers: usize,
}

/// Siapkan unggahan; `None` kalau cloud belum diatur.
pub fn prepare(conn: &Connection) -> Result<Option<SyncInput>, String> {
    let Some(config) = load_config(conn)? else { return Ok(None) };
    let Some(keys) = load_keys()? else { return Ok(None) };
    Ok(Some(SyncInput {
        client: Client::new(&config, keys),
        snapshot_json: crate::data::export_json(conn)?,
        now_local: crate::data::local_time(conn, "%Y-%m-%d %H:%M:%S")?,
        cover_files: crate::covers::used_files(conn)?.into_iter().collect(),
    }))
}

/// Unggah sampul yang belum ada di R2, lalu semua backup yang belum terunggah (terlama
/// dulu), JSON terbaru, rapikan `db/` di R2 dengan aturan retensi yang sama dengan lokal,
/// dan terakhir `manifest.json`. Kalau tidak ada backup maupun sampul baru, hanya daftar
/// `covers/` yang dibaca. Kalau gagal di tengah jalan, yang sudah terunggah tetap tercatat;
/// sisanya dicoba lagi lain kali.
///
/// Sampul di R2 tidak pernah dihapus otomatis: backup lama bisa masih memakainya.
pub fn sync(db_path: &Path, input: &SyncInput) -> Result<SyncResult, String> {
    let c = &input.client;
    let mut result = SyncResult { covers: upload_covers(c, db_path, &input.cover_files)?, ..Default::default() };
    let pending = backup::pending_uploads(db_path);
    if pending.is_empty() && result.covers == 0 {
        return Ok(result);
    }
    let dir = crate::data::backup_dir(db_path);
    for e in &pending {
        let Ok(bytes) = std::fs::read(dir.join(&e.file)) else { continue }; // sudah dirapikan
        c.put(&format!("{DB_PREFIX}{}", e.file), &bytes, "application/vnd.sqlite3")?;
        backup::mark_uploaded(db_path, &e.file, &input.now_local)?;
        result.uploaded += 1;
    }
    c.put(SNAPSHOT_KEY, input.snapshot_json.as_bytes(), "application/json")?;
    result.deleted = prune_remote(c, &input.now_local[..10])?;
    if let Some(m) = backup::manifest_bytes(db_path) {
        c.put(MANIFEST_KEY, &m, "application/json")?;
    }
    Ok(result)
}

/// Unggah sampul yang dipakai buku tetapi belum ada di `covers/` R2. Nama file = hash isi,
/// jadi sampul yang sudah ada tidak pernah diunggah ulang.
fn upload_covers(c: &Client, db_path: &Path, used: &[String]) -> Result<usize, String> {
    if used.is_empty() {
        return Ok(0);
    }
    let prefix = crate::covers::R2_PREFIX;
    let remote: std::collections::HashSet<String> =
        c.list(prefix)?.into_iter().filter_map(|o| o.key.strip_prefix(prefix).map(str::to_string)).collect();
    let dir = crate::covers::covers_dir(db_path);
    let mut n = 0;
    for name in used {
        if remote.contains(name) || !crate::covers::is_valid_name(name) {
            continue;
        }
        let Ok(bytes) = std::fs::read(dir.join(name)) else { continue }; // belum diunduh
        c.put(&format!("{prefix}{name}"), &bytes, crate::covers::content_type(name))?;
        n += 1;
    }
    Ok(n)
}

/// Terapkan retensi pada `db/` di R2. Hanya objek bernama seperti backup buatan mesin ini
/// yang bisa dihapus; nama lain di bucket tidak disentuh. Dihitung dari isi R2 sendiri,
/// jadi aman walau folder backup lokal kosong (mis. laptop baru).
fn prune_remote(c: &Client, today: &str) -> Result<usize, String> {
    let objects = c.list(DB_PREFIX)?;
    let parsed: Vec<(String, &'static str, String)> = objects
        .iter()
        .filter_map(|o| {
            let name = o.key.strip_prefix(DB_PREFIX)?;
            let (kind, at) = backup::parse_backup_name(name)?;
            Some((o.key.clone(), kind, at))
        })
        .collect();
    let items: Vec<(&str, &str, &str)> = parsed.iter().map(|(k, kind, at)| (k.as_str(), *kind, at.as_str())).collect();
    let Some(keep) = backup::keep_set(&items, today) else { return Ok(0) };
    let mut deleted = 0;
    for (key, _, _) in &parsed {
        if !keep.contains(key) {
            c.delete(key)?;
            deleted += 1;
        }
    }
    Ok(deleted)
}

/// Satu snapshot di R2, untuk "Pulihkan dari cloud".
#[derive(Debug, Serialize)]
pub struct RemoteBackup {
    pub key: String,
    pub kind: String,
    pub created_at: String,
    pub size: u64,
}

/// Snapshot di R2, terbaru dulu.
pub fn list_remote(c: &Client) -> Result<Vec<RemoteBackup>, String> {
    let mut v: Vec<RemoteBackup> = c
        .list(DB_PREFIX)?
        .into_iter()
        .filter_map(|o| {
            let (kind, created_at) = backup::parse_backup_name(o.key.strip_prefix(DB_PREFIX)?)?;
            Some(RemoteBackup { key: o.key, kind: kind.into(), created_at, size: o.size })
        })
        .collect();
    v.sort_by(|a, b| b.created_at.cmp(&a.created_at));
    Ok(v)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys() -> Keys {
        Keys { access_key_id: "AKIDEXAMPLE".into(), secret_access_key: "wJalrXUtnFEMI/K7MDENG+bPxRfiCYEXAMPLEKEY".into() }
    }

    /// Nilai acuan dihitung dengan botocore 1.45.8 (`S3SigV4Auth`, region "auto"),
    /// host `0123456789abcdef.r2.cloudflarestorage.com`, waktu 2026-12-24 05:06:07 UTC.
    #[test]
    fn tanda_tangan_sama_dengan_botocore() {
        let host = "0123456789abcdef.r2.cloudflarestorage.com";
        let date = "20261224T050607Z";
        let sig = |method: &str, path: &str, query: &[(&str, &str)], body: &[u8]| {
            let auth = authorization(&keys(), method, host, &uri_encode(path, true), &canonical_query(query), &sha256_hex(body), date);
            assert!(auth.starts_with("AWS4-HMAC-SHA256 Credential=AKIDEXAMPLE/20261224/auto/s3/aws4_request, SignedHeaders=host;x-amz-content-sha256;x-amz-date, Signature="));
            auth.rsplit('=').next().unwrap().to_string()
        };
        assert_eq!(
            sig("PUT", "/tsundoku/db/otomatis_2026-12-24_120000.db", &[], b"isi backup"),
            "97cf9a4302a2f716c5e9910f7b855c1ddeacdd4a58bfa3731a75727432949ec2"
        );
        // Urutan parameter sengaja diacak: harus diurutkan seperti botocore.
        assert_eq!(
            sig("GET", "/tsundoku", &[("prefix", "db/"), ("list-type", "2"), ("max-keys", "1000")], b""),
            "99da5c6f414b338af479927029f5494ecba3fc0174ffd20b6b2c07ce7c8b7f4b"
        );
        assert_eq!(
            sig("DELETE", "/tsundoku/db/manual_2026-01-01_000000.db", &[], b""),
            "01019d4ab8468b7b5ccc80c55b3b4f5d080ab283d907ba2b225fdb1890c40df3"
        );
        // Spasi di nama objek di-encode sebagai %20.
        assert_eq!(
            sig("GET", "/tsundoku/snapshot/tsundoku terbaru.json", &[], b""),
            "6e98b248cb2a8a614e38994a3edeba338c978de07fad5a6ff8db205b7c4cd1f4"
        );
    }

    #[test]
    fn waktu_amz_berformat_benar() {
        let t = amz_now();
        assert_eq!(t.len(), 16);
        assert_eq!(&t[8..9], "T");
        assert!(t.ends_with('Z'));
        assert!(t.starts_with("20"));
    }

    #[test]
    fn baca_xml_daftar_objek() {
        let xml = r#"<?xml version="1.0" encoding="UTF-8"?><ListBucketResult><Name>tsundoku</Name><IsTruncated>true</IsTruncated>
            <Contents><Key>db/otomatis_2026-12-23_091200.db</Key><Size>81920</Size></Contents>
            <Contents><Key>db/a&amp;b.db</Key><Size>5</Size></Contents>
            <NextContinuationToken>abc==</NextContinuationToken></ListBucketResult>"#;
        assert_eq!(
            parse_list(xml),
            vec![
                Object { key: "db/otomatis_2026-12-23_091200.db".into(), size: 81920 },
                Object { key: "db/a&b.db".into(), size: 5 },
            ]
        );
        assert_eq!(xml_tag(xml, "IsTruncated").as_deref(), Some("true"));
        assert_eq!(xml_tag(xml, "NextContinuationToken").as_deref(), Some("abc=="));
        assert_eq!(xml_tag("<Error><Code>NoSuchBucket</Code></Error>", "Code").as_deref(), Some("NoSuchBucket"));
    }

    #[test]
    fn validasi_pengaturan() {
        assert!(validate_account("0123456789abcdef0123456789abcdef").is_ok());
        assert!(validate_account("0123456789abcdef0123456789abcde").is_err());
        assert!(validate_account("https://dash.cloudflare.com/").is_err());
        assert!(validate_bucket("tsundoku").is_ok());
        assert!(validate_bucket("Tsundoku").is_err());
        assert!(validate_bucket("ts").is_err());
        assert!(validate_bucket("-tsundoku").is_err());
    }
}

#[cfg(test)]
mod s3_tiruan {
    //! Uji alur unggah lengkap terhadap server S3 tiruan (mis. `moto_server -p 5055`):
    //! `TSUNDOKU_S3_TEST_URL=http://localhost:5055 cargo test s3_tiruan -- --ignored`
    use super::*;
    use crate::backup::{create, load_manifest, Kind};
    use crate::commands::save_book;
    use crate::data::tests::test_book;
    use crate::db::init_db;
    use std::fs;

    #[test]
    #[ignore]
    fn sync_lengkap_ke_s3_tiruan() {
        let url = std::env::var("TSUNDOKU_S3_TEST_URL").expect("TSUNDOKU_S3_TEST_URL belum diisi");
        let bucket = format!("tsundoku-tes-{}", std::process::id());
        let keys = Keys { access_key_id: "testing".into(), secret_access_key: "testing".into() };
        let c = Client::with_base_url(&url, &bucket, keys.clone());
        // Buat bucket (hanya untuk server tiruan; di R2 bucket dibuat di dashboard).
        let cfg = b"<CreateBucketConfiguration><LocationConstraint>auto</LocationConstraint></CreateBucketConfiguration>";
        let (status, body) = c.send("PUT", None, &[], cfg, Some("application/xml")).unwrap();
        assert!((200..300).contains(&status), "buat bucket: {status} {}", String::from_utf8_lossy(&body));
        assert!(c.test().is_ok());

        // Backup lama di R2 (di luar retensi) dan objek lain yang tidak boleh disentuh.
        c.put("db/otomatis_2024-01-03_090000.db", b"lama", "application/octet-stream").unwrap();
        c.put("db/otomatis_2024-01-02_090000.db", b"lama", "application/octet-stream").unwrap();
        c.put("db/catatan-saya.txt", b"x", "text/plain").unwrap();

        let dir = std::env::temp_dir().join(format!("tsundoku_s3_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let db = dir.join("books.db");
        let conn = init_db(&db).unwrap();
        save_book(&conn, &test_book("Hyouka 1", None, "finished", Some("Hyouka"), Some(1.0)), None).unwrap();
        let auto = create(&conn, &db, Kind::Auto, false).unwrap().unwrap();
        let manual = create(&conn, &db, Kind::Manual, true).unwrap().unwrap();
        // Satu sampul lokal (GIF 1×1).
        let gif: &[u8] = b"GIF89a\x01\x00\x01\x00\x00\x00\x00;";
        let cover = crate::covers::store(&crate::covers::covers_dir(&db), gif).unwrap();

        let input = SyncInput {
            client: Client::with_base_url(&url, &bucket, keys.clone()),
            snapshot_json: crate::data::export_json(&conn).unwrap(),
            now_local: crate::data::local_time(&conn, "%Y-%m-%d %H:%M:%S").unwrap(),
            cover_files: vec![cover.clone()],
        };
        let r = sync(&db, &input).unwrap();
        assert_eq!(r.uploaded, 2);
        assert_eq!(r.covers, 1);
        // 2024-01-02 dan 2024-01-03 satu bulan; yang lebih baru tetap terlalu tua (> 24 bulan).
        assert_eq!(r.deleted, 2);

        let keys_now: Vec<String> = c.list("").unwrap().into_iter().map(|o| o.key).collect();
        assert!(keys_now.contains(&format!("db/{}", auto.file)));
        assert!(keys_now.contains(&format!("db/{}", manual.file)));
        assert!(keys_now.contains(&"db/catatan-saya.txt".to_string()));
        assert!(!keys_now.iter().any(|k| k.contains("2024-01")));
        assert!(keys_now.contains(&SNAPSHOT_KEY.to_string()));
        assert!(keys_now.contains(&MANIFEST_KEY.to_string()));

        // Isi yang diunduh sama persis dengan file lokal; JSON dan manifest terbaca.
        let local = fs::read(crate::data::backup_dir(&db).join(&auto.file)).unwrap();
        assert_eq!(c.get(&format!("db/{}", auto.file)).unwrap(), local);
        let snap: serde_json::Value = serde_json::from_slice(&c.get(SNAPSHOT_KEY).unwrap()).unwrap();
        assert_eq!(snap["books"][0]["title"], "Hyouka 1");
        let remote_manifest: serde_json::Value = serde_json::from_slice(&c.get(MANIFEST_KEY).unwrap()).unwrap();
        assert_eq!(remote_manifest["entries"].as_array().unwrap().len(), 2);
        assert!(remote_manifest["entries"][0]["uploaded"].is_string());

        // Semua sudah tercatat terunggah; sync berikutnya tidak mengunggah apa pun.
        assert!(load_manifest(&db).entries.iter().all(|e| e.uploaded.is_some()));
        assert_eq!(sync(&db, &input).unwrap(), SyncResult::default());
        assert_eq!(c.get(&format!("covers/{cover}")).unwrap(), gif);

        // Backup baru -> hanya itu yang diunggah.
        save_book(&conn, &test_book("Hyouka 2", None, "unread", Some("Hyouka"), Some(2.0)), None).unwrap();
        create(&conn, &db, Kind::Close, false).unwrap().unwrap();
        assert_eq!(sync(&db, &input).unwrap().uploaded, 1);

        // Daftar untuk "Pulihkan dari cloud": terbaru dulu, hanya nama backup.
        let remote = list_remote(&c).unwrap();
        assert_eq!(remote.len(), 3);
        assert!(remote.windows(2).all(|w| w[0].created_at >= w[1].created_at));
        assert!(remote.iter().any(|b| b.kind == "tutup"));
        assert!(remote.iter().all(|b| b.size > 0));

        // Bucket yang tidak ada -> pesan jelas.
        let wrong = Client::with_base_url(&url, "tidak-ada-bucket-ini", keys);
        assert!(wrong.test().unwrap_err().contains("tidak ditemukan"));
    }
}
