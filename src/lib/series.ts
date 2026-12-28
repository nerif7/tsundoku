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
  /** Volume yang sudah terbit tapi belum dimiliki, urut naik (termasuk yang terlewat di tengah/awal). */
  volumes: number[];
  /** Berapa dari volume itu yang sudah ada di wishlist. */
  inWishlist: number;
}

/**
 * Volume yang sudah terbit tapi belum dimiliki: setiap nomor bulat 1 s/d "terbit s/d volume"
 * yang tidak dimiliki/dipinjamkan (punya Vol. 3 dari seri yang terbit s/d 5 → 1, 2, 4, 5).
 * Volume pecahan (4.5) tidak bisa ditebak, jadi hanya dihitung kalau itu "terbit s/d" sendiri.
 * Wishlist dan buku dilepas tidak dihitung sebagai punya. `books` = buku satu seri (kepemilikan apa pun).
 */
export function missingInfo(
  books: { volume?: number | null; ownership?: string | null }[],
  latest: number | null | undefined,
): MissingInfo | null {
  if (latest == null || latest <= 0) return null;
  const owned = new Set(books.filter((b) => isOwned(b.ownership)).map((b) => b.volume ?? -1));
  const volumes: number[] = [];
  for (let v = 1; v <= Math.floor(latest); v++) if (!owned.has(v)) volumes.push(v);
  if (!Number.isInteger(latest) && !owned.has(latest)) volumes.push(latest);
  if (volumes.length === 0) return null;
  const wish = new Set(books.filter((b) => b.ownership === "wishlist").map((b) => b.volume ?? -1));
  return { volumes, inWishlist: volumes.filter((v) => wish.has(v)).length };
}

/** [1, 2, 4, 5, 6] -> "1, 2, 4–6" (rentang hanya untuk 3 nomor bulat berurutan atau lebih). */
export function volumeRanges(vols: number[]): string {
  const sorted = [...vols].sort((a, b) => a - b);
  const parts: string[] = [];
  let i = 0;
  while (i < sorted.length) {
    let j = i;
    while (
      j + 1 < sorted.length &&
      Number.isInteger(sorted[j]) &&
      Number.isInteger(sorted[j + 1]) &&
      sorted[j + 1] === sorted[j] + 1
    ) j++;
    parts.push(j - i >= 2 ? `${formatVolume(sorted[i])}–${formatVolume(sorted[j])}` : formatVolume(sorted[i]));
    if (j - i === 1) parts.push(formatVolume(sorted[j]));
    i = j + 1;
  }
  return parts.join(", ");
}
