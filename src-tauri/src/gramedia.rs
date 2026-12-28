//! Pantau terbitan lewat Gramedia — **penyaring murni** (tahap 1, `plan.md` → D15).
//!
//! Modul ini tidak memakai jaringan dan tidak menyentuh database. Ia menerima daftar
//! produk dari API pencarian Gramedia (`/ai/search`) lalu memutuskan, untuk satu seri:
//! volume mana yang terbit, produk mana yang dibuang (dan kenapa), dan apakah ada saran
//! menaikkan "terbit s/d volume".
//!
//! Aturan (urutan penting):
//! 1. Seragamkan judul: huruf kecil, `’` → `'`, `–`/`—` → `-`, spasi tunggal.
//! 2. Lini judul: awalan `light novel:` / `light novel ` = lini LN; tanpa awalan = lini polos.
//!    Produk di lini lain dibuang (komik Phoenix tidak berawalan, LN-nya berawalan).
//! 3. Sisa judul harus diawali kata kunci seri (batas kata), lalu **langsung token volume**
//!    (`001`, `01`, `vol. 1`, `vol 1`, `ep. 1`, `4.5`). Sisa yang diawali `-` = seri saudara
//!    (`- 2nd year`), sisa berupa kata = spin-off atau judul tanpa nomor.
//!    Pengecualian: judul yang diakhiri `(<kata kunci> N)` = volume N (pola Haru); judul =
//!    nama seri saja = Vol. 1 (ditandai `assumed`), hanya kalau seri itu bernomor dan Vol. 1
//!    belum ada.
//! 4. Varian (`special set`, `+ merchandise…`) dan SKU dobel digabung per nomor volume.
//!    Varian = bukti volume ada; kalau satu volume hanya punya varian, ditandai.
//! 5. Judul **tidak pernah** dipakai untuk menyimpulkan seri tamat (`(Akhir)` = akhir arc).
//! 6. Kode SKU hanya pemeriksa silang (pola tidak terdokumentasi), tidak pernah memutuskan.
//! 7. Saran hanya **menaikkan**; tidak ada saran kalau Gramedia tidak lebih tinggi.

// Sebagian (mis. `Suggestion` untuk tahap 4) belum dipakai command; tes memakai semuanya.
#![allow(dead_code)]

use regex::Regex;
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use std::sync::OnceLock;
use std::time::Duration;

// ------------------------------------------------------------------ data API

/// Satu produk dari `results` di jawaban `/ai/search`. Field lain diabaikan.
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
pub struct Product {
    pub title: String,
    #[serde(default)]
    pub sku: String,
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub in_stock: bool,
    /// Alamat gambar sampul di Gramedia (dipakai untuk entri wishlist).
    #[serde(default)]
    pub image: String,
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct Pagination {
    pub page: u32,
    #[serde(default)]
    pub total_data: u32,
    #[serde(default)]
    pub total_page: u32,
    #[serde(default)]
    pub has_next: bool,
}

#[derive(Debug, Deserialize)]
struct SearchResponse {
    results: Vec<Product>,
    pagination: Option<Pagination>,
}

/// Membaca satu halaman jawaban API. Jawaban yang bukan bentuk yang dikenal = error
/// (jangan pernah menebak dari JSON yang aneh).
pub fn parse_response(body: &str) -> Result<(Vec<Product>, Option<Pagination>), String> {
    let r: SearchResponse =
        serde_json::from_str(body).map_err(|e| format!("Jawaban Gramedia tidak dikenali: {e}"))?;
    Ok((r.results, r.pagination))
}

// ------------------------------------------------------------------ seragamkan

/// Huruf kecil, tanda baca seragam, spasi tunggal.
pub fn normalize(s: &str) -> String {
    let mapped: String = s
        .chars()
        .map(|c| match c {
            '’' | '‘' | '`' => '\'',
            '“' | '”' => '"',
            '–' | '—' | '−' => '-',
            c if c.is_whitespace() => ' ',
            c => c,
        })
        .collect::<String>()
        .to_lowercase();
    let mut out = String::with_capacity(mapped.len());
    for w in mapped.split(' ').filter(|w| !w.is_empty()) {
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(w);
    }
    out
}

// ------------------------------------------------------------------ lini judul

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Line {
    /// Judul berawalan "Light Novel" (lini LN Phoenix Gramedia).
    LightNovel,
    /// Judul tanpa awalan (mis. m&c!, Haru).
    Plain,
}

/// Memisahkan awalan lini dari judul yang sudah diseragamkan.
fn split_line(norm: &str) -> (Line, &str) {
    for p in ["light novel:", "light novel -", "light novel"] {
        if let Some(rest) = norm.strip_prefix(p) {
            // "light novelist ..." bukan awalan.
            if rest.is_empty() || rest.starts_with(' ') || p.ends_with(':') || p.ends_with('-') {
                return (Line::LightNovel, rest.trim_start());
            }
        }
    }
    (Line::Plain, norm)
}

/// Tebakan lini untuk satu seri: kalau ada produk berawalan "Light Novel" yang memang
/// milik seri ini, pakai lini LN; selain itu lini polos. User mengonfirmasi di pratinjau.
pub fn guess_line(products: &[Product], keyword: &str) -> Line {
    let key = normalize(keyword);
    let has_ln = products.iter().any(|p| {
        let n = normalize(&p.title);
        let (line, rest) = split_line(&n);
        line == Line::LightNovel && strip_keyword(rest, &key).is_some()
    });
    if has_ln {
        Line::LightNovel
    } else {
        Line::Plain
    }
}

// ------------------------------------------------------------------ pemeriksa silang SKU

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SkuKind {
    LightNovel,
    Comic,
    Bundle,
}

/// Pola yang diamati di fixture (tidak terdokumentasi oleh Gramedia): SKU 9 digit,
/// digit ke-5–6: Phoenix `02` = LN, `01` = komik; m&c! `90` = LN, `80` = bundel, `60` = komik.
/// Hanya untuk peringatan di pratinjau.
pub fn sku_kind(sku: &str) -> Option<SkuKind> {
    if sku.len() != 9 || !sku.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    match &sku[4..6] {
        "02" | "90" => Some(SkuKind::LightNovel),
        "01" | "60" => Some(SkuKind::Comic),
        "80" => Some(SkuKind::Bundle),
        _ => None,
    }
}

// ------------------------------------------------------------------ nomor volume

fn volume_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| {
        // Token volume di awal sisa judul, lalu akhir / spasi / ':' / '-' / '(' / '+'.
        Regex::new(r"^(?:(?:vol|volume|ep|episode)\.?\s*)?(\d{1,3}(?:[.,]\d{1,2})?)(?:$|[\s:\-(+])")
            .unwrap()
    })
}

/// `… (<kata kunci> 5)` di akhir judul (pola Haru: "Approximating … (Hyouka 5)").
fn paren_volume(norm: &str, key: &str) -> Option<f64> {
    let inner = norm.trim_end().strip_suffix(')')?;
    let open = inner.rfind('(')?;
    let after = strip_keyword(inner[open + 1..].trim(), key)?;
    let v: f64 = after.trim().replace(',', ".").parse().ok()?;
    (after
        .trim()
        .chars()
        .all(|c| c.is_ascii_digit() || c == '.' || c == ',')
        && v > 0.0
        && v < 1000.0)
        .then_some(v)
}

fn variant_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| {
        Regex::new(r"special set|\+\s*merchandise|\bbundl(?:e|ing)\b|\bbox ?set\b").unwrap()
    })
}

/// Sisa judul setelah kata kunci, kalau judul diawali kata kunci (batas kata).
fn strip_keyword<'a>(rest: &'a str, key: &str) -> Option<&'a str> {
    if key.is_empty() {
        return None;
    }
    let after = rest.strip_prefix(key)?;
    match after.chars().next() {
        None => Some(""),
        Some(c) if c.is_alphanumeric() => None, // "eighty sixty" bukan "eighty six"
        Some(_) => Some(after.trim_start()),
    }
}

fn parse_volume(s: &str) -> Option<f64> {
    let c = volume_re().captures(s)?;
    let v: f64 = c[1].replace(',', ".").parse().ok()?;
    (v > 0.0 && v < 1000.0).then_some(v)
}

// ------------------------------------------------------------------ hasil

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Reason {
    /// Lini judul lain (mis. komik tanpa awalan saat seri memakai lini LN).
    OtherLine,
    /// Judul tidak diawali kata kunci seri.
    NotThisSeries,
    /// Diawali kata kunci tapi lanjut ke seri saudara (`- 2nd year`).
    SiblingSeries,
    /// Diawali kata kunci lalu tanda baca aneh, bukan nomor. (Sisa berupa kata masuk
    /// `unnumbered`, bukan ke sini.)
    NoVolume,
    /// SKU sama sudah dihitung.
    DuplicateSku,
}

#[derive(Debug, Clone, Serialize)]
pub struct Item {
    pub title: String,
    pub sku: String,
    pub url: String,
    pub in_stock: bool,
    pub image: String,
    /// Special Set / + Merchandise / bundel.
    pub variant: bool,
    /// Lini dari SKU berbeda dengan keputusan dari judul (perlu dilihat user).
    pub sku_warning: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct VolumeHit {
    pub volume: f64,
    /// Versi biasa yang ada stoknya dulu, lalu yang habis, lalu varian.
    pub items: Vec<Item>,
    /// Volume ini hanya ada sebagai varian (mis. SAO 10 hanya Special Set).
    pub only_variant: bool,
    /// Tidak bernomor di Gramedia: judul = nama seri saja, dianggap Vol. 1 (lihat `analyze`).
    pub assumed: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct Rejected {
    pub title: String,
    pub sku: String,
    pub reason: Reason,
}

#[derive(Debug, Clone, Serialize)]
pub struct Analysis {
    pub keyword: String,
    pub line: Line,
    /// Urut naik.
    pub volumes: Vec<VolumeHit>,
    /// Milik seri ini tapi tanpa nomor (untuk mode manual: "ada judul baru").
    pub unnumbered: Vec<Item>,
    pub rejected: Vec<Rejected>,
}

impl Analysis {
    pub fn latest(&self) -> Option<f64> {
        self.volumes.last().map(|v| v.volume)
    }
    pub fn volume_numbers(&self) -> Vec<f64> {
        self.volumes.iter().map(|v| v.volume).collect()
    }
    /// Produk (volume terhitung maupun kandidat tanpa nomor) yang SKU-nya berpola komik.
    pub fn sku_warnings(&self) -> Vec<&Item> {
        self.volumes
            .iter()
            .flat_map(|v| v.items.iter())
            .chain(self.unnumbered.iter())
            .filter(|i| i.sku_warning)
            .collect()
    }
}

/// Inti penyaring untuk satu seri.
pub fn analyze(products: &[Product], keyword: &str, line: Line) -> Analysis {
    let key = normalize(keyword);
    let mut volumes: Vec<VolumeHit> = Vec::new();
    let mut unnumbered: Vec<Item> = Vec::new();
    let mut rejected = Vec::new();
    let mut seen_sku: Vec<String> = Vec::new();
    // Judul = nama seri saja (tanpa nomor/subjudul), mis. "Hyouka".
    let mut bare: Vec<Item> = Vec::new();

    for p in products {
        let reject = |reason| Rejected {
            title: p.title.clone(),
            sku: p.sku.clone(),
            reason,
        };
        if !p.sku.is_empty() {
            if seen_sku.contains(&p.sku) {
                rejected.push(reject(Reason::DuplicateSku));
                continue;
            }
            seen_sku.push(p.sku.clone());
        }

        let norm = normalize(&p.title);
        let (p_line, rest) = split_line(&norm);
        // Judul tidak diawali kata kunci, tapi diakhiri "(kata kunci N)": volume N.
        let paren = strip_keyword(rest, &key)
            .is_none()
            .then(|| paren_volume(rest, &key))
            .flatten();
        let Some(after) = strip_keyword(rest, &key).or(paren.map(|_| "")) else {
            rejected.push(reject(Reason::NotThisSeries));
            continue;
        };
        if p_line != line {
            rejected.push(reject(Reason::OtherLine));
            continue;
        }
        if after.starts_with('-') && parse_volume(after.trim_start_matches(['-', ' '])).is_none() {
            rejected.push(reject(Reason::SiblingSeries));
            continue;
        }

        let variant = variant_re().is_match(if paren.is_some() { rest } else { after });
        // Lolos aturan judul, tapi SKU-nya berpola komik → tampilkan sebagai peringatan.
        let sku_warning = sku_kind(&p.sku) == Some(SkuKind::Comic);
        let item = Item {
            title: p.title.clone(),
            sku: p.sku.clone(),
            url: p.url.clone(),
            in_stock: p.in_stock,
            image: p.image.clone(),
            variant,
            sku_warning,
        };

        match paren.or_else(|| parse_volume(after)) {
            Some(v) => match volumes.iter_mut().find(|h| h.volume == v) {
                Some(h) => h.items.push(item),
                None => volumes.push(VolumeHit {
                    volume: v,
                    items: vec![item],
                    only_variant: false,
                    assumed: false,
                }),
            },
            None if after.is_empty() || after.starts_with(|c: char| c.is_alphabetic()) => {
                // Judul = nama seri saja, atau nama seri + kata (Rascal "of bunny girl senpai").
                // Bisa juga spin-off (SAO "the movie"): untuk seri bernomor daftar ini dianggap
                // dibuang, untuk seri tanpa nomor menjadi kandidat mode manual. Satu tempat saja.
                if after.is_empty() && paren.is_none() {
                    bare.push(item);
                } else {
                    unnumbered.push(item);
                }
            }
            None => rejected.push(reject(Reason::NoVolume)),
        }
    }

    // Judul = nama seri saja dianggap Vol. 1, tapi hanya kalau seri ini memang bernomor
    // (ada volume lain) dan belum ada Vol. 1. Kalau tidak, tetap kandidat tanpa nomor.
    if !bare.is_empty() && !volumes.is_empty() && !volumes.iter().any(|h| h.volume == 1.0) {
        volumes.push(VolumeHit {
            volume: 1.0,
            items: std::mem::take(&mut bare),
            only_variant: false,
            assumed: true,
        });
    }
    unnumbered.extend(bare);

    for h in &mut volumes {
        h.items.sort_by_key(|i| (i.variant, !i.in_stock)); // biasa & ada stok dulu
        h.only_variant = h.items.iter().all(|i| i.variant);
    }
    volumes.sort_by(|a, b| a.volume.total_cmp(&b.volume));

    Analysis {
        keyword: keyword.to_string(),
        line,
        volumes,
        unnumbered,
        rejected,
    }
}

// ------------------------------------------------------------------ saran

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Suggestion {
    /// Nilai baru untuk "terbit s/d volume".
    pub latest_volume: f64,
    /// Volume terbaru di Gramedia hanya ada sebagai Special Set / bundel.
    pub only_variant: bool,
}

/// Saran hanya kalau Gramedia **lebih tinggi** dari yang sudah diketahui
/// (`latest_volume` seri dan volume tertinggi yang dimiliki). Tidak pernah menurunkan.
pub fn suggest(
    a: &Analysis,
    current_latest: Option<f64>,
    owned_max: Option<f64>,
) -> Option<Suggestion> {
    let top = a.volumes.last()?;
    let known = current_latest.unwrap_or(0.0).max(owned_max.unwrap_or(0.0));
    (top.volume > known).then_some(Suggestion {
        latest_volume: top.volume,
        only_variant: top.only_variant,
    })
}

// ------------------------------------------------------------------ pratinjau (tahap 2)

/// Alamat API pencarian Gramedia (resmi untuk agen, ditunjuk dari robots.txt → llms.txt).
pub const SEARCH_URL: &str = "https://www.gramedia.com/ai/search";
const PAGE_SIZE: u32 = 50;
/// Batas halaman per seri: 5 × 50 produk sudah jauh di atas seri mana pun di koleksi.
const MAX_PAGES: u32 = 5;
const USER_AGENT: &str = concat!(
    "tsundoku-personal/",
    env!("CARGO_PKG_VERSION"),
    " (+https://github.com/nerif7/tsundoku)"
);

/// Data satu seri dari database yang dibutuhkan pratinjau.
#[derive(Debug, Clone)]
pub struct SeriesInput {
    pub id: i64,
    pub name: String,
    pub kind: Option<String>,
    pub status: Option<String>,
    pub latest_volume: Option<f64>,
    pub follow: bool,
    /// Saklar "Pantau di Gramedia" (bawaan menyala). Terpisah dari `follow`.
    pub monitor: bool,
    /// Volume yang ada di rak (dimiliki + dipinjamkan), urut naik.
    pub owned: Vec<f64>,
    /// Judul asli dari Edit seri (untuk tombol "Pakai judul asli").
    pub original_title: Option<String>,
    /// Kata kunci khusus (tahap 3); `None` = nama seri.
    pub keyword: Option<String>,
    /// Lini judul pilihan user (tahap 3); `None` = tebak otomatis.
    pub line: Option<Line>,
    /// Saran sampai volume ini sudah diabaikan (tahap 4).
    pub ignored_volume: Option<f64>,
    /// SKU yang sudah dikenal untuk seri tanpa nomor; `None` = belum pernah dicatat.
    pub known: Option<Vec<String>>,
}

/// Hasil pratinjau satu seri. Hanya dibaca; tidak ada yang disimpan.
#[derive(Debug, Clone, Serialize)]
pub struct SeriesPreview {
    pub id: i64,
    pub name: String,
    pub keyword: String,
    /// Kata kunci khusus tersimpan (bukan nama seri).
    pub custom_keyword: bool,
    /// Lini pilihan user; `None` = otomatis.
    pub line_override: Option<Line>,
    /// Hasil tebakan lini dari produk yang ditemukan (ditampilkan di "Otomatis — tertebak: …").
    pub guessed_line: Option<Line>,
    pub original_title: Option<String>,
    /// Saran sampai volume ini sudah diabaikan (saran ≤ nilai ini tidak ditampilkan).
    pub ignored_volume: Option<f64>,
    /// Seri tanpa nomor: produk baru yang belum dikenal ("judul baru — volume berapa?").
    pub new_titles: Vec<NewTitle>,
    /// Seri tanpa nomor yang baru pertama kali dicek: SKU yang perlu dicatat sebagai dikenal
    /// (dicatat oleh command, tanpa pemberitahuan).
    pub record_known: Vec<String>,
    /// Kenapa seri tidak dicek (tidak diikuti / tamat / pantau dimatikan); `None` = dicek.
    pub skipped: Option<String>,
    /// Saklar "Pantau di Gramedia" untuk seri ini.
    pub monitor: bool,
    pub owned: Vec<f64>,
    pub latest_volume: Option<f64>,
    pub analysis: Option<Analysis>,
    pub suggestion: Option<Suggestion>,
    /// Gagal mengambil/membaca jawaban untuk seri ini (seri lain tetap jalan).
    pub error: Option<String>,
}

/// Kunci pengaturan saklar pantau per seri (tabel `settings`, ikut backup; tanpa migrasi).
/// Hanya disimpan kalau dimatikan; menyala = kunci tidak ada.
fn monitor_key(series_id: i64) -> String {
    format!("gramedia.off.{series_id}")
}

pub fn is_monitored(conn: &Connection, series_id: i64) -> Result<bool, String> {
    Ok(crate::db::get_setting(conn, &monitor_key(series_id))?.is_none())
}

/// Nyalakan / matikan pantau untuk satu seri. Hanya mengubah pengaturan, bukan data koleksi.
pub fn set_monitored(conn: &Connection, series_id: i64, on: bool) -> Result<(), String> {
    let exists: bool = conn
        .query_row(
            "SELECT 1 FROM series WHERE id = ?1",
            [series_id],
            |_| Ok(()),
        )
        .map(|_| true)
        .or_else(|e| match e {
            rusqlite::Error::QueryReturnedNoRows => Ok(false),
            e => Err(e.to_string()),
        })?;
    if !exists {
        return Err("Seri tidak ditemukan.".into());
    }
    if on {
        crate::db::delete_setting(conn, &monitor_key(series_id))?;
    } else {
        crate::db::set_setting(conn, &monitor_key(series_id), "1")?;
    }
    prune_orphans(conn)
}

fn keyword_key(series_id: i64) -> String {
    format!("gramedia.keyword.{series_id}")
}

fn line_key(series_id: i64) -> String {
    format!("gramedia.line.{series_id}")
}

fn line_from_str(s: &str) -> Option<Line> {
    match s {
        "light_novel" => Some(Line::LightNovel),
        "plain" => Some(Line::Plain),
        _ => None,
    }
}

fn line_to_str(l: Line) -> &'static str {
    match l {
        Line::LightNovel => "light_novel",
        Line::Plain => "plain",
    }
}

/// Rapikan & periksa kata kunci: tidak kosong, paling panjang 100 karakter, tanpa karakter kontrol.
pub fn clean_keyword(k: &str) -> Result<String, String> {
    let k = k.split_whitespace().collect::<Vec<_>>().join(" ");
    if k.is_empty() {
        return Err("Kata kunci tidak boleh kosong.".into());
    }
    if k.chars().count() > 100 {
        return Err("Kata kunci paling panjang 100 karakter.".into());
    }
    if k.chars().any(char::is_control) {
        return Err("Kata kunci berisi karakter yang tidak sah.".into());
    }
    Ok(k)
}

fn series_name(conn: &Connection, series_id: i64) -> Result<String, String> {
    conn.query_row("SELECT name FROM series WHERE id = ?1", [series_id], |r| {
        r.get(0)
    })
    .map_err(|e| match e {
        rusqlite::Error::QueryReturnedNoRows => "Seri tidak ditemukan.".to_string(),
        e => e.to_string(),
    })
}

/// Simpan cara pencarian satu seri. `keyword`: `None` atau sama dengan nama seri = bawaan
/// (kunci dihapus). `line`: `None` = otomatis (kunci dihapus). Hanya pengaturan.
pub fn save_search(
    conn: &Connection,
    series_id: i64,
    keyword: Option<&str>,
    line: Option<Line>,
) -> Result<(), String> {
    let name = series_name(conn, series_id)?;
    let keyword = keyword.map(clean_keyword).transpose()?;
    match keyword {
        Some(k) if normalize(&k) != normalize(&name) => {
            crate::db::set_setting(conn, &keyword_key(series_id), &k)?
        }
        _ => crate::db::delete_setting(conn, &keyword_key(series_id))?,
    }
    match line {
        Some(l) => crate::db::set_setting(conn, &line_key(series_id), line_to_str(l))?,
        None => crate::db::delete_setting(conn, &line_key(series_id))?,
    }
    prune_orphans(conn)
}

fn ignore_key(series_id: i64) -> String {
    format!("gramedia.ignore.{series_id}")
}

/// SKU dikenal (seri tanpa nomor). Berawalan `status.` = tidak ikut sidik jari backup,
/// jadi mencatatnya tidak memicu pengingat backup.
fn known_key(series_id: i64) -> String {
    format!("status.gramedia.known.{series_id}")
}

fn read_known(conn: &Connection, series_id: i64) -> Result<Option<Vec<String>>, String> {
    Ok(crate::db::get_setting(conn, &known_key(series_id))?
        .and_then(|v| serde_json::from_str::<Vec<String>>(&v).ok()))
}

/// Tambahkan SKU ke daftar dikenal (untuk Abaikan / Simpan judul baru, dan pencatatan pertama).
pub fn mark_known(conn: &Connection, series_id: i64, skus: &[String]) -> Result<(), String> {
    series_name(conn, series_id)?;
    let mut list = read_known(conn, series_id)?.unwrap_or_default();
    for sku in skus.iter().map(|s| s.trim()).filter(|s| !s.is_empty()) {
        if !list.iter().any(|k| k == sku) {
            list.push(sku.to_string());
        }
    }
    crate::db::set_setting(
        conn,
        &known_key(series_id),
        &serde_json::to_string(&list).unwrap(),
    )
}

/// Abaikan saran sampai volume ini; saran baru muncul lagi kalau Gramedia lebih tinggi.
pub fn ignore_suggestion(conn: &Connection, series_id: i64, volume: f64) -> Result<(), String> {
    series_name(conn, series_id)?;
    if !volume.is_finite() || volume <= 0.0 {
        return Err("Nomor volume tidak sah.".into());
    }
    let prev: f64 = crate::db::get_setting(conn, &ignore_key(series_id))?
        .and_then(|v| v.parse().ok())
        .unwrap_or(0.0);
    crate::db::set_setting(conn, &ignore_key(series_id), &volume.max(prev).to_string())?;
    prune_orphans(conn)
}

/// Simpan saran: isi "terbit s/d volume" satu seri. Satu-satunya jalur tahap ini yang
/// mengubah data koleksi, jadi aturannya ketat:
/// - hanya kolom `latest_volume` (+ `updated_at`) yang berubah;
/// - `expected` harus sama dengan nilai sekarang (tidak menimpa perubahan sejak pengecekan);
/// - nilai baru harus lebih tinggi dari nilai sekarang dan dari volume tertinggi di rak.
pub fn apply_latest(
    conn: &Connection,
    series_id: i64,
    volume: f64,
    expected: Option<f64>,
) -> Result<(), String> {
    if !volume.is_finite() || volume <= 0.0 || volume >= 1000.0 {
        return Err("Nomor volume tidak sah.".into());
    }
    let current: Option<f64> = conn
        .query_row(
            "SELECT latest_volume FROM series WHERE id = ?1",
            [series_id],
            |r| r.get(0),
        )
        .map_err(|e| match e {
            rusqlite::Error::QueryReturnedNoRows => "Seri tidak ditemukan.".to_string(),
            e => e.to_string(),
        })?;
    if current != expected {
        return Err(
            "\"Terbit s/d volume\" seri ini sudah berubah sejak pengecekan. Klik Cek ulang dulu."
                .into(),
        );
    }
    let owned_max: Option<f64> = conn
        .query_row(
            "SELECT MAX(volume) FROM books
             WHERE series_id = ?1 AND ownership IN ('owned', 'loaned')",
            [series_id],
            |r| r.get(0),
        )
        .map_err(|e| e.to_string())?;
    let known = current.unwrap_or(0.0).max(owned_max.unwrap_or(0.0));
    if volume <= known {
        return Err(format!(
            "Vol. {volume} tidak lebih tinggi dari yang sudah ada (Vol. {known}). Tidak ada yang diubah."
        ));
    }
    conn.execute(
        "UPDATE series SET latest_volume = ?1, updated_at = CURRENT_TIMESTAMP WHERE id = ?2",
        rusqlite::params![volume, series_id],
    )
    .map(|_| ())
    .map_err(|e| e.to_string())
}

/// Satu volume yang dimasukkan ke wishlist saat menyimpan saran.
#[derive(Debug, Clone, Deserialize)]
pub struct WishItem {
    pub volume: f64,
    /// Judul produk Gramedia (versi biasa).
    pub title: String,
    /// Sampul dari Gramedia; hanya https yang dipakai.
    #[serde(default)]
    pub cover_url: Option<String>,
}

/// Masukkan volume yang belum ada ke wishlist seri ini. Volume yang sudah ada di koleksi
/// (kepemilikan apa pun) dilewati, jadi tidak pernah dobel. Penulis, penerbit, dan bahasa
/// mengikuti buku lain di seri yang sama (data penulis Gramedia kadang bercampur ilustrator);
/// jenis & genre mengikuti seri. Mengembalikan ID buku yang dibuat.
pub fn add_wishlist(
    conn: &Connection,
    series_id: i64,
    items: &[WishItem],
) -> Result<Vec<i64>, String> {
    let e = |e: rusqlite::Error| e.to_string();
    let name = series_name(conn, series_id)?;
    let mut existing: Vec<f64> = {
        let mut st = conn
            .prepare("SELECT volume FROM books WHERE series_id = ?1 AND volume IS NOT NULL")
            .map_err(e)?;
        let rows = st
            .query_map([series_id], |r| r.get::<_, f64>(0))
            .map_err(e)?;
        rows.collect::<Result<_, _>>().map_err(e)?
    };
    let (author, publisher, language): (Option<String>, Option<String>, Option<String>) = conn
        .query_row(
            "SELECT author, publisher, language FROM books WHERE series_id = ?1
             ORDER BY (author IS NULL), volume DESC LIMIT 1",
            [series_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .unwrap_or((None, None, None));
    let mut ids = Vec::new();
    for it in items {
        if !it.volume.is_finite() || it.volume <= 0.0 || it.volume >= 1000.0 {
            return Err("Nomor volume wishlist tidak sah.".into());
        }
        if existing.contains(&it.volume) {
            continue;
        }
        let title = it.title.split_whitespace().collect::<Vec<_>>().join(" ");
        if title.is_empty() || title.chars().count() > 300 {
            return Err("Judul wishlist tidak sah.".into());
        }
        let cover_url = it
            .cover_url
            .as_deref()
            .map(str::trim)
            .filter(|u| u.starts_with("https://") && u.len() <= 2000)
            .map(str::to_string);
        let book = crate::models::Book {
            id: None,
            isbn: None,
            title,
            author: author.clone(),
            publisher: publisher.clone(),
            year: None,
            pages: None,
            genre: None,
            cover_url,
            description: None,
            status: "unread".into(),
            rating: None,
            notes: None,
            series: Some(name.clone()),
            volume: Some(it.volume),
            created_at: None,
            updated_at: None,
            kind: None,
            language: language.clone(),
            ownership: Some("wishlist".into()),
            loaned_to: None,
            cover_file: None,
        };
        ids.push(crate::commands::save_book(conn, &book, None)?);
        existing.push(it.volume);
    }
    Ok(ids)
}

/// Simpan saran lengkap dalam **satu transaksi**: "terbit s/d volume", entri wishlist, dan
/// SKU dikenal. Gagal di langkah mana pun = tidak ada yang berubah.
pub fn apply_suggestion(
    conn: &Connection,
    series_id: i64,
    volume: f64,
    expected: Option<f64>,
    skus: &[String],
    wishlist: &[WishItem],
) -> Result<Vec<i64>, String> {
    let tx = conn.unchecked_transaction().map_err(|e| e.to_string())?;
    apply_latest(&tx, series_id, volume, expected)?;
    if wishlist.iter().any(|w| w.volume > volume) {
        return Err("Volume wishlist melebihi \"terbit s/d volume\" yang disimpan.".into());
    }
    let ids = add_wishlist(&tx, series_id, wishlist)?;
    if !skus.is_empty() {
        mark_known(&tx, series_id, skus)?;
    }
    tx.commit().map_err(|e| e.to_string())?;
    Ok(ids)
}

/// Catat SKU seri tanpa nomor yang baru pertama kali dicek (hasil `preview_with`).
pub fn persist_first_records(conn: &Connection, previews: &[SeriesPreview]) -> Result<(), String> {
    for p in previews.iter().filter(|p| !p.record_known.is_empty()) {
        mark_known(conn, p.id, &p.record_known)?;
    }
    Ok(())
}

/// Notifikasi "belum lengkap": seri diabaikan sampai "terbit s/d volume" naik melewati nilai ini.
fn incomplete_key(series_id: i64) -> String {
    format!("koleksi.abaikan_belum_lengkap.{series_id}")
}

/// Abaikan seri di notifikasi "belum lengkap" sampai ada volume baru (`upto` = terbit s/d saat ini).
pub fn dismiss_incomplete(conn: &Connection, series_id: i64, upto: f64) -> Result<(), String> {
    series_name(conn, series_id)?;
    if !upto.is_finite() || upto <= 0.0 {
        return Err("Nomor volume tidak sah.".into());
    }
    crate::db::set_setting(conn, &incomplete_key(series_id), &upto.to_string())?;
    prune_orphans(conn)
}

/// `(id seri, abaikan sampai volume)` untuk semua seri yang diabaikan di notifikasi.
pub fn incomplete_dismissed(conn: &Connection) -> Result<Vec<(i64, f64)>, String> {
    let mut st = conn
        .prepare("SELECT key, value FROM settings WHERE key LIKE 'koleksi.abaikan_belum_lengkap.%'")
        .map_err(|e| e.to_string())?;
    let rows = st
        .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))
        .map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for row in rows {
        let (k, v) = row.map_err(|e| e.to_string())?;
        if let (Some(id), Ok(upto)) = (k.rsplit('.').next().and_then(|x| x.parse().ok()), v.parse())
        {
            out.push((id, upto));
        }
    }
    Ok(out)
}

/// Hapus pengaturan `gramedia.*` milik seri yang sudah tidak ada (mis. terhapus otomatis
/// saat buku terakhirnya dihapus). Dipanggil saat pengaturan disimpan, bukan saat pratinjau.
fn prune_orphans(conn: &Connection) -> Result<(), String> {
    conn.execute(
        "DELETE FROM settings
         WHERE (key LIKE 'gramedia.off.%' OR key LIKE 'gramedia.keyword.%' OR key LIKE 'gramedia.line.%'
                OR key LIKE 'gramedia.ignore.%' OR key LIKE 'status.gramedia.known.%'
                OR key LIKE 'koleksi.abaikan_belum_lengkap.%')
           AND CAST(substr(key, length(rtrim(key, '0123456789')) + 1) AS INTEGER)
               NOT IN (SELECT id FROM series)",
        [],
    )
    .map(|_| ())
    .map_err(|e| e.to_string())
}

/// Seri + volume di rak, dibaca sekali dari database (lalu koneksi dilepas sebelum jaringan).
pub fn inputs(conn: &Connection) -> Result<Vec<SeriesInput>, String> {
    let e = |e: rusqlite::Error| e.to_string();
    let mut out: Vec<SeriesInput> = crate::data::all_series(conn)?
        .into_iter()
        .filter_map(|s| {
            Some(SeriesInput {
                id: s.id?,
                name: s.name,
                kind: s.kind,
                status: s.status,
                latest_volume: s.latest_volume,
                follow: s.follow.unwrap_or(true),
                monitor: true,
                owned: vec![],
                original_title: s.original_title,
                keyword: None,
                line: None,
                ignored_volume: None,
                known: None,
            })
        })
        .collect();
    for s in &mut out {
        s.monitor = is_monitored(conn, s.id)?;
        s.keyword = crate::db::get_setting(conn, &keyword_key(s.id))?;
        s.line = crate::db::get_setting(conn, &line_key(s.id))?
            .as_deref()
            .and_then(line_from_str);
        s.ignored_volume =
            crate::db::get_setting(conn, &ignore_key(s.id))?.and_then(|v| v.parse().ok());
        s.known = read_known(conn, s.id)?;
    }
    let mut stmt = conn
        .prepare(
            "SELECT series_id, volume FROM books
             WHERE series_id IS NOT NULL AND volume IS NOT NULL
               AND ownership IN ('owned', 'loaned')
             ORDER BY volume",
        )
        .map_err(e)?;
    let rows = stmt
        .query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, f64>(1)?)))
        .map_err(e)?;
    for row in rows {
        let (sid, vol) = row.map_err(e)?;
        if let Some(s) = out.iter_mut().find(|s| s.id == sid) {
            s.owned.push(vol);
        }
    }
    Ok(out)
}

/// Kenapa seri tidak perlu dicek.
fn skip_reason(s: &SeriesInput) -> Option<&'static str> {
    if !s.monitor {
        Some("Pantau dimatikan")
    } else if !s.follow {
        Some("Tidak diikuti")
    } else if s.status.as_deref() == Some("tamat") {
        Some("Tamat")
    } else {
        None
    }
}

/// Semua produk untuk satu kata kunci (mengikuti `has_next`, paling banyak `MAX_PAGES`).
/// `fetch(kata_kunci, halaman)` mengembalikan isi jawaban mentah.
fn fetch_all(
    keyword: &str,
    fetch: &mut dyn FnMut(&str, u32) -> Result<String, String>,
    pause: &mut dyn FnMut(),
) -> Result<Vec<Product>, String> {
    let mut all = Vec::new();
    for page in 1..=MAX_PAGES {
        if page > 1 {
            pause();
        }
        let body = fetch(keyword, page)?;
        let (items, pg) = parse_response(&body)?;
        let more = pg.map(|p| p.has_next).unwrap_or(false);
        all.extend(items);
        if !more {
            break;
        }
    }
    Ok(all)
}

/// Inti pratinjau, tanpa jaringan sungguhan (dipakai tes dengan fixture).
pub fn preview_with(
    inputs: Vec<SeriesInput>,
    fetch: &mut dyn FnMut(&str, u32) -> Result<String, String>,
    pause: &mut dyn FnMut(),
) -> Vec<SeriesPreview> {
    let mut out = Vec::with_capacity(inputs.len());
    let mut first = true;
    for s in inputs {
        let keyword = s.keyword.clone().unwrap_or_else(|| s.name.clone());
        let owned_max = s.owned.last().copied();
        let mut p = SeriesPreview {
            id: s.id,
            name: s.name.clone(),
            keyword: keyword.clone(),
            custom_keyword: s.keyword.is_some(),
            line_override: s.line,
            guessed_line: None,
            original_title: s.original_title.clone(),
            ignored_volume: s.ignored_volume,
            new_titles: vec![],
            record_known: vec![],
            skipped: skip_reason(&s).map(str::to_string),
            monitor: s.monitor,
            owned: s.owned.clone(),
            latest_volume: s.latest_volume,
            analysis: None,
            suggestion: None,
            error: None,
        };
        if p.skipped.is_none() {
            if !first {
                pause();
            }
            first = false;
            match fetch_all(&keyword, fetch, pause) {
                Ok(products) => {
                    let guessed = guess_line(&products, &keyword);
                    // Tanpa produk tidak ada yang bisa ditebak.
                    p.guessed_line = (!products.is_empty()).then_some(guessed);
                    let a = analyze(&products, &keyword, s.line.unwrap_or(guessed));
                    p.suggestion = suggest(&a, s.latest_volume, owned_max)
                        .filter(|sg| sg.latest_volume > s.ignored_volume.unwrap_or(0.0));
                    if a.volumes.is_empty() && !a.unnumbered.is_empty() {
                        // Seri tanpa nomor: pertama kali = catat diam-diam; berikutnya = judul baru.
                        match &s.known {
                            None => {
                                p.record_known =
                                    a.unnumbered.iter().map(|i| i.sku.clone()).collect()
                            }
                            Some(known) => p.new_titles = new_titles(&a.unnumbered, known),
                        }
                    }
                    p.analysis = Some(a);
                }
                Err(err) => p.error = Some(err),
            }
        }
        out.push(p);
    }
    out
}

/// Judul baru (seri tanpa nomor) + semua SKU yang ikut ditandai dikenal saat Simpan/Abaikan
/// (versi biasa + Special Set/bundel dengan judul dasar yang sama).
#[derive(Debug, Clone, Serialize)]
pub struct NewTitle {
    pub item: Item,
    pub skus: Vec<String>,
}

/// Produk tanpa nomor yang belum dikenal, dikelompokkan per judul dasar supaya satu volume
/// (versi biasa + Special Set) muncul sekali. Versi biasa diutamakan sebagai wakil.
fn new_titles(unnumbered: &[Item], known: &[String]) -> Vec<NewTitle> {
    let base = |i: &Item| {
        let n = normalize(&i.title);
        match variant_re().find(&n) {
            Some(m) => n[..m.start()].trim_end_matches([' ', '-', '+']).to_string(),
            None => n,
        }
    };
    let mut groups: Vec<(String, Vec<&Item>)> = Vec::new();
    for i in unnumbered.iter().filter(|i| !known.contains(&i.sku)) {
        let b = base(i);
        match groups.iter_mut().find(|(k, _)| *k == b) {
            Some((_, v)) => v.push(i),
            None => groups.push((b, vec![i])),
        }
    }
    groups
        .into_iter()
        .map(|(_, mut v)| {
            v.sort_by_key(|i| i.variant);
            NewTitle {
                item: v[0].clone(),
                skus: v.iter().map(|i| i.sku.clone()).collect(),
            }
        })
        .collect()
}

/// Pratinjau sungguhan: satu permintaan per seri yang dicek, jeda 1 detik, batas waktu 10 detik.
/// Gagal di satu seri tidak menghentikan seri lain. Tidak menulis apa pun.
pub fn preview_live(inputs: Vec<SeriesInput>) -> Vec<SeriesPreview> {
    let agent = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(10))
        .timeout(Duration::from_secs(10))
        .user_agent(USER_AGENT)
        .build();
    let mut fetch = |q: &str, page: u32| http_get(&agent, q, page);
    let mut pause = || std::thread::sleep(Duration::from_secs(1));
    preview_with(inputs, &mut fetch, &mut pause)
}

/// "Coba" (tahap 3): cek satu seri dengan kata kunci/lini yang sedang diisi, **tanpa menyimpan**.
/// Dicek walaupun pantau dimatikan / tidak diikuti / tamat, karena user memintanya langsung.
pub fn trial_input(
    mut s: SeriesInput,
    keyword: &str,
    line: Option<Line>,
) -> Result<SeriesInput, String> {
    let k = clean_keyword(keyword)?;
    s.keyword = (normalize(&k) != normalize(&s.name)).then_some(k);
    s.line = line;
    s.monitor = true;
    s.follow = true;
    s.status = None;
    // Coba tidak mencatat apa pun: anggap SKU sudah dikenal supaya tidak ada pencatatan pertama.
    if s.known.is_none() {
        s.known = Some(vec![]);
    }
    Ok(s)
}

fn http_get(agent: &ureq::Agent, q: &str, page: u32) -> Result<String, String> {
    let res = agent
        .get(SEARCH_URL)
        .query("q", q)
        .query("size", &PAGE_SIZE.to_string())
        .query("page", &page.to_string())
        .set("Accept", "application/json")
        .call()
        .map_err(|e| match e {
            ureq::Error::Status(code, _) => format!("Gramedia menjawab HTTP {code}"),
            ureq::Error::Transport(t) => format!("Tidak bisa terhubung ke Gramedia ({})", t.kind()),
        })?;
    if !res.content_type().contains("json") {
        return Err(format!(
            "Gramedia tidak menjawab JSON ({})",
            res.content_type()
        ));
    }
    res.into_string()
        .map_err(|e| format!("Gagal membaca jawaban Gramedia: {e}"))
}

// ------------------------------------------------------------------ tes

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    /// Semua produk dari satu file fixture (semua halaman).
    fn fixture(name: &str) -> Vec<Product> {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/gramedia")
            .join(format!("{name}.json"));
        let raw =
            std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        let v: serde_json::Value = serde_json::from_str(&raw).unwrap();
        let mut out = Vec::new();
        for page in v["pages"].as_array().unwrap() {
            let body = serde_json::to_string(&page["response"]).unwrap();
            let (items, pg) = parse_response(&body).unwrap();
            assert!(pg.is_some(), "{name}: pagination hilang");
            out.extend(items);
        }
        out
    }

    /// Seri dengan kata kunci = nama seri di koleksi user, lini ditebak otomatis.
    fn run(name: &str, keyword: &str) -> Analysis {
        let products = fixture(name);
        let line = guess_line(&products, keyword);
        analyze(&products, keyword, line)
    }

    fn count(a: &Analysis, r: Reason) -> usize {
        a.rejected.iter().filter(|x| x.reason == r).count()
    }

    fn ints(v: &[f64]) -> Vec<f64> {
        v.to_vec()
    }

    #[test]
    fn seragamkan_judul() {
        assert_eq!(
            normalize("  Light Novel  The Eminence in Shadow 3 - Special  Set "),
            "light novel the eminence in shadow 3 - special set"
        );
        assert_eq!(
            normalize("Sword Art Online 010 Alicization Running – Special Set"),
            "sword art online 010 alicization running - special set"
        );
        assert_eq!(normalize("Mother’s Rosario"), "mother's rosario");
        assert_eq!(
            normalize("Classroom of the Elite - 2Nd Year"),
            "classroom of the elite - 2nd year"
        );
    }

    #[test]
    fn token_volume() {
        for (s, v) in [
            ("001 aincrad", 1.0),
            ("01 - hari-hariku", 1.0),
            ("vol. 2", 2.0),
            ("vol 12", 12.0),
            ("ep. 6 : fajar", 6.0),
            ("ep. 1: eighty six", 1.0),
            ("4.5", 4.5),
            ("4", 4.0),
            ("3 - special set", 3.0),
        ] {
            assert_eq!(parse_volume(s), Some(v), "{s}");
        }
        for s in [
            "2nd year 01",
            "of bunny girl senpai",
            "the movie - ordinal scale 01",
            "",
            "0",
            "x 3",
        ] {
            assert_eq!(parse_volume(s), None, "{s}");
        }
    }

    #[test]
    fn kata_kunci_batas_kata() {
        assert_eq!(
            strip_keyword("eighty six ep. 1", "eighty six"),
            Some("ep. 1")
        );
        assert_eq!(strip_keyword("eighty sixty 1", "eighty six"), None);
        assert_eq!(strip_keyword("hyouka", "hyouka"), Some(""));
        assert_eq!(strip_keyword("hyouka", ""), None);
    }

    #[test]
    fn sku_pemeriksa_silang() {
        assert_eq!(sku_kind("512402020"), Some(SkuKind::LightNovel)); // CotE LN 01
        assert_eq!(sku_kind("512401028"), Some(SkuKind::Comic)); // CotE komik vol 3
        assert_eq!(sku_kind("532490007"), Some(SkuKind::LightNovel)); // SAO 006
        assert_eq!(sku_kind("532680002"), Some(SkuKind::Bundle)); // Eighty Six + merch
        assert_eq!(sku_kind("532460025"), Some(SkuKind::Comic)); // SAO the Movie
        assert_eq!(sku_kind("FR0226020"), None);
        assert_eq!(sku_kind("208363922"), None); // Haru: pola lain
    }

    // ---- 12 seri koleksi: hasil harus sama dengan koleksi user ----

    #[test]
    fn aku_berteman() {
        let a = run(
            "aku-berteman-dengan-gadis-tercantik-ke-2-di-kelas",
            "Aku Berteman dengan Gadis Tercantik Ke-2 di Kelas",
        );
        assert_eq!(a.line, Line::LightNovel);
        assert_eq!(a.volume_numbers(), ints(&[1.0, 2.0]));
        assert!(a.rejected.is_empty());
    }

    #[test]
    fn aku_dimanjakan_special_set_digabung() {
        let a = run(
            "aku-dimanjakan-tetanggaku-yang-seperti-malaikat",
            "Aku Dimanjakan Tetanggaku yang Seperti Malaikat",
        );
        assert_eq!(a.line, Line::LightNovel);
        assert_eq!(a.volume_numbers(), ints(&[1.0, 2.0, 3.0, 4.0]));
        let v3 = &a.volumes[2];
        assert_eq!(v3.items.len(), 2);
        assert!(
            !v3.items[0].variant && v3.items[1].variant,
            "versi biasa harus di depan"
        );
        assert!(!v3.only_variant);
    }

    #[test]
    fn chitose_komik_dibuang() {
        let a = run(
            "chitose-is-in-the-ramune-bottle",
            "Chitose is in the Ramune Bottle",
        );
        assert_eq!(a.line, Line::LightNovel);
        assert_eq!(a.volume_numbers(), ints(&[1.0]));
        // 6 komik (termasuk 02 dobel dengan SKU lain) dibuang karena lini.
        assert_eq!(count(&a, Reason::OtherLine), 6);
    }

    #[test]
    fn classroom_of_the_elite() {
        let a = run("classroom-of-the-elite", "Classroom of the Elite");
        assert_eq!(a.line, Line::LightNovel);
        assert_eq!(a.volume_numbers(), ints(&[1.0, 2.0, 3.0, 4.0, 4.5, 5.0]));
        // komik Vol 1–12 + komik 2nd Year Vol 1–4 = 16 lini lain; LN 2nd Year 01–04 = seri saudara.
        assert_eq!(count(&a, Reason::OtherLine), 16);
        assert_eq!(count(&a, Reason::SiblingSeries), 4);
        // Vol 1 punya dua SKU LN ("1" lama stok habis, dan "01"): yang ada stok di depan.
        assert_eq!(a.volumes[0].items.len(), 2);
        assert!(a.volumes[0].items[0].in_stock && !a.volumes[0].items[1].in_stock);
        assert_eq!(a.volumes[2].items.len(), 2);
        assert!(a.sku_warnings().is_empty());
    }

    #[test]
    fn classroom_of_the_elite_2nd_year() {
        let a = run(
            "classroom-of-the-elite-2nd-year",
            "Classroom of the Elite - 2nd Year",
        );
        assert_eq!(a.line, Line::LightNovel);
        assert_eq!(a.volume_numbers(), ints(&[1.0, 2.0, 3.0, 4.0]));
        assert_eq!(count(&a, Reason::OtherLine), 4); // komik "2Nd Year Vol. N"
    }

    #[test]
    fn eighty_six_merchandise_digabung() {
        let a = run("eighty-six", "Eighty Six");
        assert_eq!(a.line, Line::Plain);
        assert_eq!(a.volume_numbers(), ints(&[1.0, 2.0, 3.0, 4.0, 5.0, 6.0]));
        assert!(a.rejected.is_empty());
        for v in [4, 5, 6] {
            let h = &a.volumes[v - 1];
            assert_eq!(h.items.len(), 2, "vol {v}");
            assert!(!h.only_variant);
        }
        // "(Akhir)" di Ep. 3 hanya akhir arc: tidak ada yang menandai seri tamat.
        assert!(!a.volumes[2].items[0].variant);
    }

    #[test]
    fn gimai_seikatsu() {
        let a = run("gimai-seikatsu", "Gimai Seikatsu");
        assert_eq!(a.line, Line::LightNovel);
        assert_eq!(a.volume_numbers(), ints(&[1.0, 2.0, 3.0, 4.0]));
        assert!(a.volumes.iter().all(|v| !v.only_variant));
    }

    #[test]
    fn hyouka_nomor_dalam_kurung() {
        let a = run("hyouka", "Hyouka");
        assert_eq!(a.line, Line::Plain);
        // "Hyouka" (dianggap Vol. 1), "Approximating … (Hyouka 5)", "Even Though … (Hyouka 6)"
        assert_eq!(a.volume_numbers(), ints(&[1.0, 5.0, 6.0]));
        assert!(a.volumes[0].assumed && !a.volumes[1].assumed && !a.volumes[2].assumed);
        assert!(a.unnumbered.is_empty());
        assert!(a.rejected.is_empty());
        // Punya 1–6 → tidak ada saran.
        assert_eq!(suggest(&a, None, Some(6.0)), None);
    }

    #[test]
    fn hyouka_lewat_nama_penulis_buku_lain_tetap_dibuang() {
        let a = run("yonezawa-honobu", "Hyouka");
        assert_eq!(a.volume_numbers(), ints(&[1.0, 5.0, 6.0]));
        // Credit Roll, Silent Separation, Kudryavka, Goodbye Fairy: tidak memuat "Hyouka".
        assert_eq!(count(&a, Reason::NotThisSeries), 4);
    }

    #[test]
    fn judul_nama_seri_saja_hanya_dianggap_vol1_kalau_seri_bernomor() {
        let p = |t: &str, sku: &str| Product {
            title: t.into(),
            sku: sku.into(),
            url: String::new(),
            author: String::new(),
            in_stock: true,
            image: String::new(),
        };
        // Hanya judul tanpa nomor: tetap kandidat, tidak ditebak.
        let a = analyze(&[p("Hyouka", "1")], "Hyouka", Line::Plain);
        assert!(a.volumes.is_empty());
        assert_eq!(a.unnumbered.len(), 1);
        // Sudah ada Vol. 1 bernomor: judul polos tidak menggantikan, tetap di luar.
        let a = analyze(
            &[p("Contoh 1", "1"), p("Contoh 2", "2"), p("Contoh", "3")],
            "Contoh",
            Line::Plain,
        );
        assert_eq!(a.volume_numbers(), ints(&[1.0, 2.0]));
        assert!(!a.volumes[0].assumed);
        assert_eq!(a.unnumbered.len(), 1);
        // Rascal: judul + subjudul bukan "nama seri saja".
        let r = run("rascal-does-not-dream", "Rascal Does Not Dream");
        assert!(r.volumes.is_empty());
        assert_eq!(r.unnumbered.len(), 2);
    }

    #[test]
    fn nomor_dalam_kurung_ketat() {
        assert_eq!(
            paren_volume("approximating the distance (hyouka 5)", "hyouka"),
            Some(5.0)
        );
        assert_eq!(paren_volume("judul (hyouka 4.5)", "hyouka"), Some(4.5));
        assert_eq!(
            paren_volume("judul (hyouka 5) bonus", "hyouka"),
            None,
            "harus di akhir"
        );
        assert_eq!(paren_volume("judul (hyouka special)", "hyouka"), None);
        assert_eq!(
            paren_volume("judul (hyoukaa 5)", "hyouka"),
            None,
            "batas kata"
        );
        assert_eq!(paren_volume("judul (5)", "hyouka"), None);
        assert_eq!(paren_volume("judul (hyouka 5 6)", "hyouka"), None);
    }

    #[test]
    fn rascal_tanpa_nomor() {
        let a = run("rascal-does-not-dream", "Rascal Does Not Dream");
        assert_eq!(a.line, Line::LightNovel);
        assert!(a.volumes.is_empty());
        // LN "of Bunny Girl Senpai" + Special Set-nya = kandidat mode manual.
        assert_eq!(a.unnumbered.len(), 2);
        assert_eq!(count(&a, Reason::OtherLine), 2); // komik 1 dan 2 (END)
        assert_eq!(
            a.rejected.len(),
            2,
            "kandidat tanpa nomor tidak ikut dihitung dibuang"
        );
    }

    #[test]
    fn silent_witch() {
        let a = run("secrets-of-the-silent-witch", "Secrets of The Silent Witch");
        assert_eq!(a.line, Line::LightNovel);
        assert_eq!(a.volume_numbers(), ints(&[1.0, 2.0]));
        // User punya Vol. 1, latest_volume kosong → saran Vol. 2.
        assert_eq!(
            suggest(&a, None, Some(1.0)),
            Some(Suggestion {
                latest_volume: 2.0,
                only_variant: false
            })
        );
    }

    #[test]
    fn sword_art_online_vol10_hanya_special_set() {
        let a = run("sword-art-online", "Sword Art Online");
        assert_eq!(a.line, Line::Plain);
        let want: Vec<f64> = (1..=11).map(f64::from).collect();
        assert_eq!(a.volume_numbers(), want);
        let v10 = &a.volumes[9];
        assert!(
            v10.only_variant,
            "vol 10 hanya Special Set, tapi tetap terhitung"
        );
        // 5 komik "the Movie - Ordinal Scale" bukan volume: tidak terhitung, hanya di `unnumbered`.
        assert_eq!(count(&a, Reason::NoVolume), 0);
        // Volume yang dihitung bersih dari peringatan SKU...
        assert!(a
            .volumes
            .iter()
            .flat_map(|v| &v.items)
            .all(|i| !i.sku_warning));
        // ...sedangkan komik the Movie (kandidat tanpa nomor, hanya untuk mode manual)
        // ditandai pemeriksa silang SKU sebagai komik.
        let movie: Vec<_> = a
            .unnumbered
            .iter()
            .filter(|i| i.title.contains("Movie"))
            .collect();
        assert_eq!(movie.len(), 5);
        assert!(movie.iter().all(|i| i.sku_warning));
    }

    #[test]
    fn eminence_in_shadow_komik_dibuang() {
        let a = run("the-eminence-in-shadow", "The Eminence in Shadow");
        assert_eq!(a.line, Line::LightNovel);
        assert_eq!(a.volume_numbers(), ints(&[1.0, 2.0, 3.0, 4.0, 5.0, 6.0]));
        assert_eq!(count(&a, Reason::OtherLine), 14); // komik 1–14
        assert!(a.sku_warnings().is_empty());
    }

    // ---- sifat umum ----

    #[test]
    fn komik_tidak_pernah_lolos_di_semua_fixture() {
        let cases = [
            (
                "chitose-is-in-the-ramune-bottle",
                "Chitose is in the Ramune Bottle",
            ),
            ("classroom-of-the-elite", "Classroom of the Elite"),
            (
                "classroom-of-the-elite-2nd-year",
                "Classroom of the Elite - 2nd Year",
            ),
            ("rascal-does-not-dream", "Rascal Does Not Dream"),
            ("the-eminence-in-shadow", "The Eminence in Shadow"),
            ("sword-art-online", "Sword Art Online"),
            ("eighty-six", "Eighty Six"),
        ];
        for (f, k) in cases {
            let a = run(f, k);
            for v in &a.volumes {
                for i in &v.items {
                    assert_ne!(
                        sku_kind(&i.sku),
                        Some(SkuKind::Comic),
                        "{f}: komik lolos: {}",
                        i.title
                    );
                }
            }
        }
    }

    #[test]
    fn saran_hanya_naik() {
        let a = run("eighty-six", "Eighty Six");
        assert_eq!(
            suggest(&a, Some(6.0), Some(6.0)),
            None,
            "sama = tidak ada saran"
        );
        assert_eq!(
            suggest(&a, Some(8.0), Some(6.0)),
            None,
            "lebih rendah = tidak pernah menurunkan"
        );
        assert_eq!(
            suggest(&a, None, Some(9.0)),
            None,
            "punya lebih banyak = tidak ada saran"
        );
        assert_eq!(
            suggest(&a, Some(5.0), Some(5.0)).map(|s| s.latest_volume),
            Some(6.0)
        );
        let kosong = analyze(&[], "Eighty Six", Line::Plain);
        assert_eq!(suggest(&kosong, None, None), None, "Gramedia kosong = diam");
    }

    #[test]
    fn jawaban_aneh_ditolak() {
        assert!(parse_response("<html>maintenance</html>").is_err());
        assert!(parse_response("{\"results\": \"x\"}").is_err());
        assert!(parse_response("{}").is_err());
        let (items, pg) = parse_response("{\"results\": [], \"pagination\": null}").unwrap();
        assert!(items.is_empty() && pg.is_none());
    }

    #[test]
    fn seri_saudara_dan_lini_lain_tidak_dicampur_dengan_kata_kunci_lebih_panjang() {
        // Kata kunci CotE 2nd Year tidak boleh mengambil CotE biasa.
        let a = run(
            "classroom-of-the-elite",
            "Classroom of the Elite - 2nd Year",
        );
        assert_eq!(a.volume_numbers(), ints(&[1.0, 2.0, 3.0, 4.0]));
    }
    // ---- pratinjau (tahap 2): alur lengkap dengan fixture, tanpa jaringan ----

    fn fixture_name(keyword: &str) -> String {
        normalize(keyword)
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
            .collect::<String>()
            .split('-')
            .filter(|w| !w.is_empty())
            .collect::<Vec<_>>()
            .join("-")
    }

    /// `fetch` palsu: membaca halaman dari fixture sesuai kata kunci.
    fn fixture_fetch(q: &str, page: u32) -> Result<String, String> {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/gramedia")
            .join(format!("{}.json", fixture_name(q)));
        let raw = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let v: serde_json::Value = serde_json::from_str(&raw).unwrap();
        let pg = v["pages"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["page"] == page)
            .ok_or("halaman tidak ada")?;
        Ok(serde_json::to_string(&pg["response"]).unwrap())
    }

    fn input(id: i64, name: &str, owned: &[f64], latest: Option<f64>) -> SeriesInput {
        SeriesInput {
            id,
            name: name.into(),
            kind: Some("light_novel".into()),
            status: None,
            latest_volume: latest,
            follow: true,
            monitor: true,
            owned: owned.to_vec(),
            original_title: None,
            keyword: None,
            line: None,
            ignored_volume: None,
            known: None,
        }
    }

    #[test]
    fn pratinjau_koleksi_user_tanpa_saran_kecuali_silent_witch() {
        // Volume yang dimiliki = koleksi user (2026-12-28).
        let r = |a: u32, b: u32| (a..=b).map(f64::from).collect::<Vec<_>>();
        let inputs = vec![
            input(
                1,
                "Aku Berteman dengan Gadis Tercantik Ke-2 di Kelas",
                &r(1, 2),
                None,
            ),
            input(
                2,
                "Aku Dimanjakan Tetanggaku yang Seperti Malaikat",
                &r(1, 4),
                None,
            ),
            input(3, "Chitose is in the Ramune Bottle", &r(1, 1), None),
            input(
                4,
                "Classroom of the Elite",
                &[1.0, 2.0, 3.0, 4.0, 4.5, 5.0],
                None,
            ),
            input(5, "Classroom of the Elite - 2nd Year", &r(1, 4), None),
            input(6, "Eighty Six", &r(1, 6), None),
            input(7, "Gimai Seikatsu", &r(1, 4), None),
            input(8, "Hyouka", &r(1, 6), None),
            input(9, "Rascal Does Not Dream", &r(1, 1), None),
            input(10, "Secrets of The Silent Witch", &r(1, 1), None),
            input(11, "Sword Art Online", &r(1, 11), None),
            input(12, "The Eminence in Shadow", &r(1, 6), None),
        ];
        let mut pauses = 0;
        let out = preview_with(inputs, &mut fixture_fetch, &mut || pauses += 1);
        assert_eq!(out.len(), 12);
        assert!(
            out.iter().all(|p| p.error.is_none()),
            "{:?}",
            out.iter().map(|p| &p.error).collect::<Vec<_>>()
        );
        let with_suggestion: Vec<_> = out
            .iter()
            .filter(|p| p.suggestion.is_some())
            .map(|p| p.name.as_str())
            .collect();
        assert_eq!(with_suggestion, vec!["Secrets of The Silent Witch"]);
        assert_eq!(
            pauses, 11,
            "jeda di antara 12 seri, bukan sebelum yang pertama"
        );
    }

    #[test]
    fn pratinjau_lewati_tidak_diikuti_dan_tamat_tanpa_permintaan() {
        let mut a = input(1, "Eighty Six", &[1.0], None);
        a.follow = false;
        let mut b = input(2, "Hyouka", &[1.0], None);
        b.status = Some("tamat".into());
        let mut calls = 0;
        let mut fetch = |_: &str, _: u32| -> Result<String, String> {
            calls += 1;
            Err("tidak boleh dipanggil".into())
        };
        let out = preview_with(vec![a, b], &mut fetch, &mut || {});
        assert_eq!(calls, 0);
        assert_eq!(out[0].skipped.as_deref(), Some("Tidak diikuti"));
        assert_eq!(out[1].skipped.as_deref(), Some("Tamat"));
        assert!(out
            .iter()
            .all(|p| p.analysis.is_none() && p.suggestion.is_none()));
    }

    #[test]
    fn pratinjau_gagal_di_satu_seri_tidak_menghentikan_lainnya() {
        let inputs = vec![
            input(1, "Eighty Six", &[1.0], None),
            input(2, "Seri Rusak", &[1.0], None),
            input(3, "Seri HTML", &[1.0], None),
            input(4, "Gimai Seikatsu", &[1.0], None),
        ];
        let mut fetch = |q: &str, page: u32| -> Result<String, String> {
            match q {
                "Seri Rusak" => Err("Tidak bisa terhubung ke Gramedia (Dns)".into()),
                "Seri HTML" => Ok("<html>sedang perbaikan</html>".into()),
                _ => fixture_fetch(q, page),
            }
        };
        let out = preview_with(inputs, &mut fetch, &mut || {});
        assert!(out[0].error.is_none() && out[0].suggestion.is_some());
        assert!(out[1].error.as_deref().unwrap().contains("terhubung"));
        assert!(out[2].error.as_deref().unwrap().contains("tidak dikenali"));
        assert!(out[1].suggestion.is_none() && out[2].suggestion.is_none());
        assert!(out[3].error.is_none());
    }

    #[test]
    fn pratinjau_mengikuti_halaman_berikut() {
        let page = |titles: &[&str], has_next: bool, n: u32| {
            let results: Vec<_> = titles
                .iter()
                .enumerate()
                .map(|(i, t)| serde_json::json!({"title": t, "sku": format!("5124020{n}{i}"), "in_stock": true}))
                .collect();
            serde_json::json!({"results": results, "pagination": {"page": n, "total_data": 3, "total_page": 2, "has_next": has_next}})
                .to_string()
        };
        let mut seen = vec![];
        let mut fetch = |_: &str, p: u32| -> Result<String, String> {
            seen.push(p);
            Ok(match p {
                1 => page(&["Light Novel: Contoh 1", "Light Novel: Contoh 2"], true, 1),
                2 => page(&["Light Novel: Contoh 3"], false, 2),
                _ => panic!("halaman {p} tidak boleh diminta"),
            })
        };
        let mut pauses = 0;
        let out = preview_with(
            vec![input(1, "Contoh", &[1.0], None)],
            &mut fetch,
            &mut || pauses += 1,
        );
        assert_eq!(seen, vec![1, 2]);
        assert_eq!(pauses, 1, "jeda sebelum halaman 2");
        assert_eq!(
            out[0].analysis.as_ref().unwrap().volume_numbers(),
            vec![1.0, 2.0, 3.0]
        );
        assert_eq!(out[0].suggestion.as_ref().unwrap().latest_volume, 3.0);
    }

    #[test]
    fn pratinjau_pantau_dimatikan_tidak_meminta() {
        let mut a = input(1, "Eighty Six", &[1.0], None);
        a.monitor = false;
        let mut calls = 0;
        let mut fetch = |_: &str, _: u32| -> Result<String, String> {
            calls += 1;
            Err("tidak boleh dipanggil".into())
        };
        let out = preview_with(vec![a], &mut fetch, &mut || {});
        assert_eq!(calls, 0);
        assert_eq!(out[0].skipped.as_deref(), Some("Pantau dimatikan"));
        assert!(!out[0].monitor);
    }

    #[test]
    fn saklar_pantau_tersimpan_per_seri() {
        use crate::commands::save_book;
        use crate::data::tests::test_book;
        let dir =
            std::env::temp_dir().join(format!("tsundoku_gramedia_saklar_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let conn = crate::db::init_db(&dir.join("books.db")).unwrap();
        save_book(
            &conn,
            &test_book("Hyouka 1", None, "finished", Some("Hyouka"), Some(1.0)),
            None,
        )
        .unwrap();
        save_book(
            &conn,
            &test_book(
                "Eighty Six 1",
                None,
                "unread",
                Some("Eighty Six"),
                Some(1.0),
            ),
            None,
        )
        .unwrap();
        let id = |n: &str| {
            inputs(&conn)
                .unwrap()
                .into_iter()
                .find(|s| s.name == n)
                .unwrap()
                .id
        };
        let hy = id("Hyouka");

        assert!(is_monitored(&conn, hy).unwrap(), "bawaan menyala");
        set_monitored(&conn, hy, false).unwrap();
        let got = inputs(&conn).unwrap();
        assert!(!got.iter().find(|s| s.name == "Hyouka").unwrap().monitor);
        assert!(
            got.iter().find(|s| s.name == "Eighty Six").unwrap().monitor,
            "seri lain tidak ikut"
        );
        set_monitored(&conn, hy, true).unwrap();
        assert!(is_monitored(&conn, hy).unwrap());
        assert!(
            crate::db::get_setting(&conn, "gramedia.off.1")
                .unwrap()
                .is_none(),
            "menyala = kunci dihapus"
        );
        assert!(
            set_monitored(&conn, 9999, false).is_err(),
            "seri tak dikenal ditolak"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    // ---- tahap 3: kata kunci & lini judul per seri ----

    #[test]
    fn kata_kunci_khusus_dipakai_untuk_cari_dan_cocokkan() {
        let mut s = input(1, "Otonari no Tenshi", &[1.0, 2.0, 3.0, 4.0], None);
        s.keyword = Some("Aku Dimanjakan Tetanggaku yang Seperti Malaikat".into());
        let mut asked = vec![];
        let mut fetch = |q: &str, p: u32| {
            asked.push(q.to_string());
            fixture_fetch(q, p)
        };
        let out = preview_with(vec![s], &mut fetch, &mut || {});
        assert_eq!(
            asked,
            vec!["Aku Dimanjakan Tetanggaku yang Seperti Malaikat"]
        );
        let p = &out[0];
        assert!(p.custom_keyword);
        assert_eq!(
            p.name, "Otonari no Tenshi",
            "nama seri di koleksi tidak berubah"
        );
        assert_eq!(
            p.analysis.as_ref().unwrap().volume_numbers(),
            ints(&[1.0, 2.0, 3.0, 4.0])
        );
        assert!(p.suggestion.is_none());
    }

    #[test]
    fn lini_pilihan_mengalahkan_tebakan_dan_peringatan_sku_muncul() {
        let mut s = input(
            1,
            "Classroom of the Elite",
            &[1.0, 2.0, 3.0, 4.0, 4.5, 5.0],
            None,
        );
        s.line = Some(Line::Plain); // salah pilih: memaksa lini tanpa awalan (= komik)
        let out = preview_with(vec![s], &mut fixture_fetch, &mut || {});
        let p = &out[0];
        assert_eq!(
            p.guessed_line,
            Some(Line::LightNovel),
            "tebakan tetap dilaporkan"
        );
        // Tanpa produk: tidak ada tebakan.
        let mut empty = |_: &str, _: u32| -> Result<String, String> {
            Ok(r#"{"results":[],"pagination":{"page":1,"total_data":0,"total_page":0,"has_next":false}}"#.into())
        };
        let none = preview_with(
            vec![input(2, "Otonari no Tenshi", &[1.0], None)],
            &mut empty,
            &mut || {},
        );
        assert_eq!(none[0].guessed_line, None);
        assert_eq!(p.line_override, Some(Line::Plain));
        let a = p.analysis.as_ref().unwrap();
        assert_eq!(a.line, Line::Plain);
        assert_eq!(a.latest(), Some(12.0), "komik terbaca karena lini dipaksa");
        assert!(
            !a.sku_warnings().is_empty(),
            "peringatan SKU membantu mendeteksi salah pilih"
        );
    }

    #[test]
    fn coba_memakai_isian_tanpa_mengubah_input_asli_di_db() {
        let mut s = input(1, "Hyouka", &[1.0], None);
        s.monitor = false;
        s.status = Some("tamat".into());
        let t = trial_input(s.clone(), "  Hyouka  ", None).unwrap();
        assert_eq!(t.keyword, None, "sama dengan nama seri = bawaan");
        assert!(
            t.monitor && t.follow && t.status.is_none(),
            "Coba tetap dicek walau dilewati"
        );
        let t = trial_input(s.clone(), "Yonezawa  Honobu", Some(Line::Plain)).unwrap();
        assert_eq!(t.keyword.as_deref(), Some("Yonezawa Honobu"));
        assert_eq!(t.line, Some(Line::Plain));
        assert!(trial_input(s, "   ", None).is_err());
    }

    #[test]
    fn simpan_dan_kembalikan_bawaan_cara_pencarian() {
        use crate::commands::save_book;
        use crate::data::tests::test_book;
        use crate::db::get_setting;
        let dir =
            std::env::temp_dir().join(format!("tsundoku_gramedia_cari_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let conn = crate::db::init_db(&dir.join("books.db")).unwrap();
        save_book(
            &conn,
            &test_book(
                "Otonari 1",
                None,
                "unread",
                Some("Otonari no Tenshi"),
                Some(1.0),
            ),
            None,
        )
        .unwrap();
        let id = inputs(&conn).unwrap()[0].id;

        save_search(
            &conn,
            id,
            Some(" Aku Dimanjakan  Tetanggaku "),
            Some(Line::LightNovel),
        )
        .unwrap();
        let s = &inputs(&conn).unwrap()[0];
        assert_eq!(s.keyword.as_deref(), Some("Aku Dimanjakan Tetanggaku"));
        assert_eq!(s.line, Some(Line::LightNovel));

        // Kata kunci = nama seri (beda huruf besar/kecil) dianggap bawaan.
        save_search(&conn, id, Some("otonari NO tenshi"), None).unwrap();
        assert!(get_setting(&conn, &keyword_key(id)).unwrap().is_none());
        assert!(get_setting(&conn, &line_key(id)).unwrap().is_none());

        // Isian tidak sah ditolak dan tidak mengubah apa pun.
        save_search(&conn, id, Some("Kata Kunci"), None).unwrap();
        assert!(save_search(&conn, id, Some("   "), None).is_err());
        assert!(save_search(&conn, id, Some(&"x".repeat(101)), None).is_err());
        assert_eq!(
            get_setting(&conn, &keyword_key(id)).unwrap().as_deref(),
            Some("Kata Kunci")
        );
        assert!(
            save_search(&conn, 9999, Some("x"), None).is_err(),
            "seri tak dikenal ditolak"
        );

        // Kembalikan bawaan.
        save_search(&conn, id, None, None).unwrap();
        let s = &inputs(&conn).unwrap()[0];
        assert!(s.keyword.is_none() && s.line.is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn pengaturan_seri_yang_terhapus_dibersihkan() {
        use crate::commands::save_book;
        use crate::data::tests::test_book;
        use crate::db::{get_setting, set_setting};
        let dir =
            std::env::temp_dir().join(format!("tsundoku_gramedia_yatim_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let conn = crate::db::init_db(&dir.join("books.db")).unwrap();
        save_book(
            &conn,
            &test_book(
                "Eighty Six 1",
                None,
                "unread",
                Some("Eighty Six"),
                Some(1.0),
            ),
            None,
        )
        .unwrap();
        let id = inputs(&conn).unwrap()[0].id;
        // Seri 777 sudah tidak ada; kunci lain di luar gramedia.* tidak boleh tersentuh.
        set_setting(&conn, "gramedia.off.777", "1").unwrap();
        set_setting(&conn, "gramedia.keyword.777", "lama").unwrap();
        set_setting(&conn, "gramedia.line.777", "plain").unwrap();
        set_setting(&conn, "cloud.bucket", "tsundoku").unwrap();
        set_monitored(&conn, id, false).unwrap();
        for k in [
            "gramedia.off.777",
            "gramedia.keyword.777",
            "gramedia.line.777",
        ] {
            assert!(
                get_setting(&conn, k).unwrap().is_none(),
                "{k} harus dihapus"
            );
        }
        assert!(
            get_setting(&conn, &monitor_key(id)).unwrap().is_some(),
            "milik seri yang ada tetap"
        );
        assert_eq!(
            get_setting(&conn, "cloud.bucket").unwrap().as_deref(),
            Some("tsundoku")
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    // ---- tahap 4: simpan / abaikan saran, judul baru ----

    fn db_with(series: &str, vols: &[(f64, &str)]) -> (Connection, std::path::PathBuf, i64) {
        use crate::commands::save_book;
        use crate::data::tests::test_book;
        // Nomor urut: dua tes boleh memakai nama seri yang sama dan berjalan paralel.
        static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "tsundoku_gramedia_t4_{}_{}_{n}",
            series.replace(' ', "_"),
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let conn = crate::db::init_db(&dir.join("books.db")).unwrap();
        for (v, own) in vols {
            let mut b = test_book(
                &format!("{series} {v}"),
                None,
                "unread",
                Some(series),
                Some(*v),
            );
            b.ownership = Some((*own).into());
            save_book(&conn, &b, None).unwrap();
        }
        let id = inputs(&conn).unwrap()[0].id;
        (conn, dir, id)
    }

    fn series_row(conn: &Connection, id: i64) -> crate::models::SeriesInfo {
        crate::data::all_series(conn)
            .unwrap()
            .into_iter()
            .find(|s| s.id == Some(id))
            .unwrap()
    }

    #[test]
    fn simpan_saran_hanya_mengubah_terbit_sd_volume() {
        let (conn, dir, id) = db_with(
            "Eighty Six",
            &[(1.0, "owned"), (2.0, "owned"), (3.0, "wishlist")],
        );
        let before = series_row(&conn, id);
        let books_before = crate::data::all_books(&conn).unwrap();
        apply_latest(&conn, id, 7.0, None).unwrap();
        let after = series_row(&conn, id);
        assert_eq!(after.latest_volume, Some(7.0));
        assert_eq!(
            crate::models::SeriesInfo {
                latest_volume: before.latest_volume,
                ..after.clone()
            },
            before,
            "kolom lain tidak berubah"
        );
        let dump = |b: Vec<crate::models::Book>| serde_json::to_string(&b).unwrap();
        assert_eq!(
            dump(crate::data::all_books(&conn).unwrap()),
            dump(books_before),
            "buku tidak tersentuh"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn simpan_saran_ditolak_kalau_turun_sama_basi_atau_tidak_sah() {
        let (conn, dir, id) = db_with("Gimai Seikatsu", &[(1.0, "owned"), (4.0, "loaned")]);
        assert!(
            apply_latest(&conn, id, 4.0, None).is_err(),
            "tidak lebih tinggi dari rak"
        );
        assert!(apply_latest(&conn, id, 3.0, None).is_err());
        apply_latest(&conn, id, 6.0, None).unwrap();
        // Pengecekan lama masih mengira nilainya kosong → ditolak, tidak menimpa.
        let err = apply_latest(&conn, id, 8.0, None).unwrap_err();
        assert!(err.contains("sudah berubah"), "{err}");
        assert!(
            apply_latest(&conn, id, 6.0, Some(6.0)).is_err(),
            "sama = ditolak"
        );
        assert!(
            apply_latest(&conn, id, 5.0, Some(6.0)).is_err(),
            "turun = ditolak"
        );
        for bad in [f64::NAN, f64::INFINITY, 0.0, -1.0, 1000.0] {
            assert!(apply_latest(&conn, id, bad, Some(6.0)).is_err(), "{bad}");
        }
        assert!(apply_latest(&conn, 9999, 9.0, None).is_err());
        assert_eq!(
            series_row(&conn, id).latest_volume,
            Some(6.0),
            "semua penolakan tidak mengubah apa pun"
        );
        apply_latest(&conn, id, 7.0, Some(6.0)).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn abaikan_saran_sampai_volume_itu_saja() {
        let (conn, dir, id) = db_with(
            "Eighty Six",
            &[
                (1.0, "owned"),
                (2.0, "owned"),
                (3.0, "owned"),
                (4.0, "owned"),
                (5.0, "owned"),
            ],
        );
        let run_once = |conn: &Connection| {
            let mut s = inputs(conn).unwrap().remove(0);
            s.name = "Eighty Six".into();
            preview_with(vec![s], &mut fixture_fetch, &mut || {}).remove(0)
        };
        assert_eq!(run_once(&conn).suggestion.unwrap().latest_volume, 6.0);
        ignore_suggestion(&conn, id, 6.0).unwrap();
        let p = run_once(&conn);
        assert!(p.suggestion.is_none(), "Vol. 6 diabaikan");
        assert_eq!(p.ignored_volume, Some(6.0));
        // Abaikan nilai lebih rendah tidak menurunkan batas.
        ignore_suggestion(&conn, id, 2.0).unwrap();
        assert_eq!(inputs(&conn).unwrap()[0].ignored_volume, Some(6.0));
        // Gramedia kelak punya Vol. 7 → saran muncul lagi.
        let mut s = inputs(&conn).unwrap().remove(0);
        let mut fetch = |q: &str, pg: u32| -> Result<String, String> {
            let mut v: serde_json::Value = serde_json::from_str(&fixture_fetch(q, pg)?).unwrap();
            v["results"]
                .as_array_mut()
                .unwrap()
                .push(serde_json::json!({
                    "title": "Eighty Six Ep. 7 : Mist", "sku": "532790001", "in_stock": true
                }));
            Ok(v.to_string())
        };
        s.name = "Eighty Six".into();
        let p = preview_with(vec![s], &mut fetch, &mut || {}).remove(0);
        assert_eq!(p.suggestion.unwrap().latest_volume, 7.0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn seri_tanpa_nomor_dicatat_dulu_lalu_judul_baru() {
        let (conn, dir, id) = db_with("Rascal Does Not Dream", &[(1.0, "owned")]);
        // Pengecekan pertama: dicatat diam-diam, tanpa judul baru.
        let s = inputs(&conn).unwrap().remove(0);
        let out = preview_with(vec![s], &mut fixture_fetch, &mut || {});
        assert!(out[0].new_titles.is_empty());
        assert_eq!(out[0].record_known.len(), 2, "LN + Special Set-nya");
        persist_first_records(&conn, &out).unwrap();
        assert_eq!(inputs(&conn).unwrap()[0].known.as_ref().unwrap().len(), 2);

        // Pengecekan berikutnya, Gramedia punya volume baru (+ Special Set-nya).
        let mut fetch = |q: &str, pg: u32| -> Result<String, String> {
            let mut v: serde_json::Value = serde_json::from_str(&fixture_fetch(q, pg)?).unwrap();
            let r = v["results"].as_array_mut().unwrap();
            r.push(serde_json::json!({"title": "Light Novel: Rascal Does Not Dream of Petite Devil Kohai", "sku": "512702001", "in_stock": true}));
            r.push(serde_json::json!({"title": "Light Novel: Rascal Does Not Dream of Petite Devil Kohai - Special Set", "sku": "512702002", "in_stock": true}));
            Ok(v.to_string())
        };
        let s = inputs(&conn).unwrap().remove(0);
        let p = preview_with(vec![s], &mut fetch, &mut || {}).remove(0);
        assert!(p.record_known.is_empty());
        assert_eq!(
            p.new_titles.len(),
            1,
            "Special Set tidak dobel dengan versi biasanya"
        );
        assert!(p.new_titles[0].item.title.contains("Petite Devil Kohai"));
        assert!(!p.new_titles[0].item.variant, "versi biasa yang mewakili");
        assert_eq!(
            p.new_titles[0].skus,
            vec!["512702001".to_string(), "512702002".to_string()]
        );
        assert!(
            p.suggestion.is_none(),
            "seri tanpa nomor tidak pernah memberi saran angka"
        );

        // Simpan dengan nomor dari user + tandai dikenal → tidak muncul lagi.
        apply_latest(&conn, id, 2.0, None).unwrap();
        mark_known(&conn, id, &p.new_titles[0].skus).unwrap();
        let s = inputs(&conn).unwrap().remove(0);
        let p = preview_with(vec![s], &mut fetch, &mut || {}).remove(0);
        assert!(p.new_titles.is_empty());
        assert_eq!(series_row(&conn, id).latest_volume, Some(2.0));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn coba_tidak_mencatat_sku_dikenal() {
        let s = input(1, "Rascal Does Not Dream", &[1.0], None);
        let t = trial_input(s, "Rascal Does Not Dream", None).unwrap();
        let p = preview_with(vec![t], &mut fixture_fetch, &mut || {}).remove(0);
        assert!(p.record_known.is_empty());
    }

    // ---- tahap 4b: wishlist saat Simpan, notifikasi belum lengkap ----

    fn wish(v: f64, t: &str) -> WishItem {
        WishItem {
            volume: v,
            title: t.into(),
            cover_url: Some("https://cdn.gramedia.com/x.jpg".into()),
        }
    }

    #[test]
    fn simpan_dengan_wishlist_satu_transaksi_tanpa_dobel() {
        use crate::commands::save_book;
        use crate::data::tests::test_book;
        let (conn, dir, id) = db_with(
            "The Eminence in Shadow",
            &[
                (1.0, "owned"),
                (2.0, "owned"),
                (3.0, "owned"),
                (4.0, "owned"),
                (5.0, "owned"),
            ],
        );
        // Penulis/penerbit seri diambil dari buku yang ada.
        let mut b = test_book(
            "The Eminence in Shadow 5b",
            None,
            "unread",
            Some("The Eminence in Shadow"),
            Some(5.5),
        );
        b.author = Some("Daisuke Aizawa".into());
        b.publisher = Some("Phoenix Gramedia Indonesia".into());
        save_book(&conn, &b, None).unwrap();
        // Vol. 7 sudah ada di wishlist → dilewati.
        let mut w7 = test_book(
            "Eminence 7 lama",
            None,
            "unread",
            Some("The Eminence in Shadow"),
            Some(7.0),
        );
        w7.ownership = Some("wishlist".into());
        save_book(&conn, &w7, None).unwrap();

        let ids = apply_suggestion(
            &conn,
            id,
            7.0,
            None,
            &[],
            &[
                wish(6.0, "Light Novel The Eminence in Shadow 6"),
                wish(7.0, "Light Novel The Eminence in Shadow 7"),
            ],
        )
        .unwrap();
        assert_eq!(ids.len(), 1, "Vol. 7 sudah ada, tidak dobel");
        assert_eq!(series_row(&conn, id).latest_volume, Some(7.0));
        let books = crate::data::all_books(&conn).unwrap();
        let v6 = books.iter().find(|b| b.volume == Some(6.0)).unwrap();
        assert_eq!(v6.ownership.as_deref(), Some("wishlist"));
        assert_eq!(v6.series.as_deref(), Some("The Eminence in Shadow"));
        assert_eq!(v6.author.as_deref(), Some("Daisuke Aizawa"));
        assert_eq!(v6.publisher.as_deref(), Some("Phoenix Gramedia Indonesia"));
        assert_eq!(
            v6.cover_url.as_deref(),
            Some("https://cdn.gramedia.com/x.jpg")
        );
        assert_eq!(books.iter().filter(|b| b.volume == Some(7.0)).count(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn simpan_gagal_berarti_tidak_ada_yang_berubah() {
        let (conn, dir, id) = db_with("Gimai Seikatsu", &[(1.0, "owned"), (2.0, "owned")]);
        let n = crate::data::all_books(&conn).unwrap().len();
        // Judul kosong di item kedua → gagal setelah latest_volume dan item pertama ditulis.
        let err = apply_suggestion(
            &conn,
            id,
            4.0,
            None,
            &[],
            &[wish(3.0, "Gimai 3"), wish(4.0, "  ")],
        );
        assert!(err.is_err());
        assert_eq!(
            series_row(&conn, id).latest_volume,
            None,
            "latest_volume ikut dibatalkan"
        );
        assert_eq!(
            crate::data::all_books(&conn).unwrap().len(),
            n,
            "tidak ada wishlist tersisa"
        );
        // Wishlist melebihi nilai yang disimpan ditolak.
        assert!(apply_suggestion(&conn, id, 3.0, None, &[], &[wish(4.0, "Gimai 4")]).is_err());
        assert_eq!(series_row(&conn, id).latest_volume, None);
        // Sampul bukan https diabaikan, buku tetap dibuat.
        let mut w = wish(3.0, "Gimai 3");
        w.cover_url = Some("http://contoh/x.jpg".into());
        apply_suggestion(&conn, id, 3.0, None, &[], &[w]).unwrap();
        let v3 = crate::data::all_books(&conn)
            .unwrap()
            .into_iter()
            .find(|b| b.volume == Some(3.0))
            .unwrap();
        assert_eq!(v3.cover_url, None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn notifikasi_belum_lengkap_diabaikan_per_seri() {
        let (conn, dir, id) = db_with("Eighty Six", &[(1.0, "owned")]);
        assert!(incomplete_dismissed(&conn).unwrap().is_empty());
        dismiss_incomplete(&conn, id, 6.0).unwrap();
        assert_eq!(incomplete_dismissed(&conn).unwrap(), vec![(id, 6.0)]);
        assert!(dismiss_incomplete(&conn, 9999, 6.0).is_err());
        assert!(dismiss_incomplete(&conn, id, f64::NAN).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn input_dari_database_hanya_volume_di_rak() {
        use crate::commands::save_book;
        use crate::data::tests::test_book;
        let dir = std::env::temp_dir().join(format!("tsundoku_gramedia_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let conn = crate::db::init_db(&dir.join("books.db")).unwrap();
        for (v, own) in [
            (1.0, "owned"),
            (2.0, "loaned"),
            (3.0, "wishlist"),
            (4.0, "sold"),
        ] {
            let mut b = test_book(
                &format!("Eighty Six {v}"),
                None,
                "unread",
                Some("Eighty Six"),
                Some(v),
            );
            b.ownership = Some(own.into());
            save_book(&conn, &b, None).unwrap();
        }
        let got = inputs(&conn).unwrap();
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].name, "Eighty Six");
        assert_eq!(
            got[0].owned,
            vec![1.0, 2.0],
            "wishlist & dilepas tidak dihitung"
        );
        assert!(got[0].follow);
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// Uji ke Gramedia sungguhan (jaringan). Diabaikan bawaan; jalankan di laptop:
/// `cargo test gramedia_asli -- --ignored --nocapture`
#[cfg(test)]
mod gramedia_asli {
    use super::*;

    #[test]
    #[ignore]
    fn gramedia_asli_eighty_six_dan_cote() {
        let mk = |id, name: &str, owned: Vec<f64>| SeriesInput {
            id,
            name: name.into(),
            kind: Some("light_novel".into()),
            status: None,
            latest_volume: None,
            follow: true,
            monitor: true,
            owned,
            original_title: None,
            keyword: None,
            line: None,
            ignored_volume: None,
            known: None,
        };
        let out = preview_live(vec![
            mk(1, "Eighty Six", (1..=6).map(f64::from).collect()),
            mk(
                2,
                "Classroom of the Elite",
                vec![1.0, 2.0, 3.0, 4.0, 4.5, 5.0],
            ),
        ]);
        for p in &out {
            let a = p
                .analysis
                .as_ref()
                .unwrap_or_else(|| panic!("{}: {:?}", p.name, p.error));
            println!(
                "{}: lini {:?}, volume {:?}, saran {:?}",
                p.name,
                a.line,
                a.volume_numbers(),
                p.suggestion
            );
            for r in &a.rejected {
                println!("   dibuang ({:?}): {}", r.reason, r.title);
            }
            assert!(
                a.volume_numbers().len() >= 6,
                "{}: terlalu sedikit volume",
                p.name
            );
            assert!(
                a.latest().unwrap() < 30.0,
                "{}: angka tidak masuk akal (komik lolos?)",
                p.name
            );
        }
    }
}
