use serde::{Deserialize, Serialize};

/// Satu buku, seperti dikirim ke tampilan dan disimpan di file export.
///
/// `series` dan `genre` adalah nilai tampilan: nama seri (dari tabel `series`) dan daftar
/// genre dipisah koma (dari tabel `tags`; untuk volume seri = genre seri-nya).
/// Field baru di schema v2 memakai `#[serde(default)]` supaya file export lama tetap terbaca.
#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct Book {
    pub id: Option<i64>,
    pub isbn: Option<String>,
    pub title: String,
    pub author: Option<String>,
    pub publisher: Option<String>,
    pub year: Option<i32>,
    pub pages: Option<i32>,
    pub genre: Option<String>,
    pub cover_url: Option<String>,
    pub description: Option<String>,
    pub status: String,
    pub rating: Option<i32>,
    pub notes: Option<String>,
    pub series: Option<String>,
    pub volume: Option<f64>,
    pub created_at: Option<String>,
    pub updated_at: Option<String>,
    /// light_novel | manga | novel | lainnya. Untuk volume seri = jenis seri-nya.
    #[serde(default)]
    pub kind: Option<String>,
    /// Kode bahasa edisi, default `id`.
    #[serde(default)]
    pub language: Option<String>,
    /// owned | wishlist | loaned | sold, default `owned`.
    #[serde(default)]
    pub ownership: Option<String>,
    #[serde(default)]
    pub loaned_to: Option<String>,
    /// Nama file sampul lokal di folder `covers/` (diisi mulai tahap sampul lokal).
    #[serde(default)]
    pub cover_file: Option<String>,
}

/// Data per seri. Ikut di file export (format 2) supaya bisa dipulihkan lewat import.
#[derive(Debug, Serialize, Deserialize, Clone, PartialEq)]
pub struct SeriesInfo {
    /// ID di database; hanya dikirim ke tampilan, tidak ditulis ke file export.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<i64>,
    pub name: String,
    #[serde(default)]
    pub original_title: Option<String>,
    #[serde(default)]
    pub kind: Option<String>,
    /// ongoing | tamat | hiatus | tidak_tahu
    #[serde(default)]
    pub status: Option<String>,
    /// Volume terakhir yang terbit di Indonesia (diisi manual).
    #[serde(default)]
    pub latest_volume: Option<f64>,
    /// Masih diikuti (dibeli) atau tidak.
    #[serde(default)]
    pub follow: Option<bool>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub notes: Option<String>,
    #[serde(default)]
    pub tags: Vec<String>,
}

pub const KINDS: [&str; 4] = ["light_novel", "manga", "novel", "lainnya"];
pub const OWNERSHIPS: [&str; 4] = ["owned", "wishlist", "loaned", "sold"];
pub const SERIES_STATUSES: [&str; 4] = ["ongoing", "tamat", "hiatus", "tidak_tahu"];
