// Deteksi seri & nomor volume dari judul buku.
// Logika yang sama ada di `src-tauri/src/series.rs` (dipakai saat migrasi database).
// Kalau salah satu diubah, ubah juga yang lain.

const PATTERNS = [
  // Penanda eksplisit: "Vol. 2", "Volume 2", "Ep. 3"
  /^(.+?)\s+(?:vol\.?|volume|ep\.?)\s*(\d{1,3}(?:\.\d+)?)(?:\s*[:\-–]\s*|\s+|$)/i,
  // Angka setelah judul seri: "Hyouka 1 : ...", "SAO 001 Aincrad", "COTE 04.5"
  /^(.+?)\s+(\d{1,3}(?:\.\d+)?)(?:\s*[:\-–]\s*|\s+|$)/,
];

export interface ParsedSeries {
  series: string;
  volume: number;
}

export function parseSeries(title: string): ParsedSeries | null {
  const t = title.trim();
  for (const re of PATTERNS) {
    const m = t.match(re);
    if (!m) continue;
    const series = m[1].replace(/[\s\-–:]+$/, "").trim();
    const volume = parseFloat(m[2]);
    if (series && !Number.isNaN(volume)) return { series, volume };
  }
  return null;
}

/** 4 -> "4", 4.5 -> "4.5" */
export function formatVolume(v: number): string {
  return Number.isInteger(v) ? String(v) : String(Math.round(v * 100) / 100);
}

/** Kepemilikan yang dihitung "sudah punya" (bukan wishlist / dilepas). */
export function isOwned(ownership?: string | null): boolean {
  return (ownership ?? "owned") === "owned" || ownership === "loaned";
}

export interface MissingInfo {
  /** Volume pertama yang belum dimiliki (setelah volume tertinggi yang dimiliki). */
  from: number;
  /** "Terbit s/d volume". */
  to: number;
  /** Berapa dari volume itu yang sudah ada di wishlist. */
  inWishlist: number;
}

/**
 * Volume yang sudah terbit tapi belum dimiliki: dari volume tertinggi yang dimiliki/dipinjamkan
 * sampai "terbit s/d volume". Wishlist dan buku dilepas tidak dihitung sebagai punya.
 * `books` = buku satu seri (kepemilikan apa pun).
 */
export function missingInfo(
  books: { volume?: number | null; ownership?: string | null }[],
  latest: number | null | undefined,
): MissingInfo | null {
  if (latest == null) return null;
  const maxOwned = Math.max(0, ...books.filter((b) => isOwned(b.ownership)).map((b) => b.volume ?? 0));
  if (latest <= maxOwned) return null;
  const inWishlist = books.filter(
    (b) => b.ownership === "wishlist" && (b.volume ?? 0) > maxOwned && (b.volume ?? 0) <= latest,
  ).length;
  return { from: Math.floor(maxOwned) + 1, to: latest, inWishlist };
}
