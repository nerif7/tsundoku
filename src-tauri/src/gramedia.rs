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
//! 4. Varian (`special set`, `+ merchandise…`) dan SKU dobel digabung per nomor volume.
//!    Varian = bukti volume ada; kalau satu volume hanya punya varian, ditandai.
//! 5. Judul **tidak pernah** dipakai untuk menyimpulkan seri tamat (`(Akhir)` = akhir arc).
//! 6. Kode SKU hanya pemeriksa silang (pola tidak terdokumentasi), tidak pernah memutuskan.
//! 7. Saran hanya **menaikkan**; tidak ada saran kalau Gramedia tidak lebih tinggi.

// Belum dipanggil dari command (tahap 2 = pratinjau). Tes di bawah memakai semuanya.
#![allow(dead_code)]

use regex::Regex;
use serde::{Deserialize, Serialize};
use std::sync::OnceLock;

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
    /// Diawali kata kunci lalu kata, bukan nomor (spin-off, atau seri tanpa nomor).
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
    /// Special Set / + Merchandise / bundel.
    pub variant: bool,
    /// Lini dari SKU berbeda dengan keputusan dari judul (perlu dilihat user).
    pub sku_warning: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct VolumeHit {
    pub volume: f64,
    /// Versi biasa dulu, lalu varian.
    pub items: Vec<Item>,
    /// Volume ini hanya ada sebagai varian (mis. SAO 10 hanya Special Set).
    pub only_variant: bool,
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
        let Some(after) = strip_keyword(rest, &key) else {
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

        let variant = variant_re().is_match(after);
        // Lolos aturan judul, tapi SKU-nya berpola komik → tampilkan sebagai peringatan.
        let sku_warning = sku_kind(&p.sku) == Some(SkuKind::Comic);
        let item = Item {
            title: p.title.clone(),
            sku: p.sku.clone(),
            url: p.url.clone(),
            in_stock: p.in_stock,
            variant,
            sku_warning,
        };

        match parse_volume(after) {
            Some(v) => match volumes.iter_mut().find(|h| h.volume == v) {
                Some(h) => h.items.push(item),
                None => volumes.push(VolumeHit {
                    volume: v,
                    items: vec![item],
                    only_variant: false,
                }),
            },
            None if after.is_empty() || after.starts_with(|c: char| c.is_alphabetic()) => {
                // Judul = nama seri saja, atau nama seri + kata (Rascal "of bunny girl senpai").
                // Bisa spin-off (SAO "the movie"), jadi hanya dipakai di mode manual.
                if after.is_empty() {
                    unnumbered.push(item);
                } else {
                    rejected.push(reject(Reason::NoVolume));
                    unnumbered.push(item);
                }
            }
            None => rejected.push(reject(Reason::NoVolume)),
        }
    }

    for h in &mut volumes {
        h.items.sort_by_key(|i| i.variant); // biasa dulu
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
        // Vol 1 punya dua SKU LN ("1" lama dan "01"), Vol 3 punya Special Set.
        assert_eq!(a.volumes[0].items.len(), 2);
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
    fn hyouka_tanpa_nomor() {
        let a = run("hyouka", "Hyouka");
        assert_eq!(a.line, Line::Plain);
        assert!(a.volumes.is_empty(), "nomor tidak boleh ditebak");
        assert_eq!(a.unnumbered.len(), 1); // "Hyouka"
        assert_eq!(count(&a, Reason::NotThisSeries), 2); // "(Hyouka 5)", "(Hyouka 6)"
    }

    #[test]
    fn rascal_tanpa_nomor() {
        let a = run("rascal-does-not-dream", "Rascal Does Not Dream");
        assert_eq!(a.line, Line::LightNovel);
        assert!(a.volumes.is_empty());
        // LN "of Bunny Girl Senpai" + Special Set-nya = kandidat mode manual.
        assert_eq!(a.unnumbered.len(), 2);
        assert_eq!(count(&a, Reason::OtherLine), 2); // komik 1 dan 2 (END)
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
        // 5 komik "the Movie - Ordinal Scale" bukan volume.
        assert_eq!(count(&a, Reason::NoVolume), 5);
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
}
