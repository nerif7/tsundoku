export type ReadStatus = "unread" | "reading" | "finished";
export type BookKind = "light_novel" | "manga" | "novel" | "lainnya";
export type Ownership = "owned" | "wishlist" | "loaned" | "sold";
export type SeriesStatus = "ongoing" | "tamat" | "hiatus" | "tidak_tahu";

export const kindLabel: Record<BookKind, string> = {
  light_novel: "Light novel",
  manga: "Manga",
  novel: "Novel",
  lainnya: "Lainnya",
};

export const ownershipLabel: Record<Ownership, string> = {
  owned: "Dimiliki",
  wishlist: "Wishlist",
  loaned: "Dipinjamkan",
  sold: "Dijual / dilepas",
};

export const seriesStatusLabel: Record<SeriesStatus, string> = {
  ongoing: "Masih terbit",
  tamat: "Tamat",
  hiatus: "Hiatus",
  tidak_tahu: "Tidak tahu",
};

export const languageLabel: Record<string, string> = {
  id: "Indonesia",
  en: "Inggris",
  ja: "Jepang",
};

/** Data per seri (tabel `series`), dari command `get_series`. */
export interface SeriesInfo {
  id?: number;
  name: string;
  original_title?: string | null;
  kind?: BookKind | null;
  status?: SeriesStatus | null;
  /** Volume terakhir yang sudah terbit di Indonesia (diisi manual). */
  latest_volume?: number | null;
  /** Masih dibeli / diikuti. */
  follow?: boolean | null;
  description?: string | null;
  notes?: string | null;
  tags: string[];
}

export interface Book {
  id?: number;
  isbn?: string;
  title: string;
  author?: string;
  publisher?: string;
  year?: number;
  pages?: number;
  genre?: string;
  cover_url?: string;
  description?: string;
  status: ReadStatus;
  rating?: number;
  notes?: string;
  series?: string;
  volume?: number;
  created_at?: string;
  updated_at?: string;
  // Schema v2. Kalau tidak dikirim saat menyimpan, nilai yang tersimpan tidak berubah.
  /** Jenis efektif: untuk volume seri = jenis seri-nya. */
  kind?: BookKind;
  /** Kode bahasa edisi, default "id". */
  language?: string;
  ownership?: Ownership;
  loaned_to?: string;
  /** Nama file sampul lokal di folder covers/ (belum dipakai tampilan). */
  cover_file?: string;
}

export interface BookFormData {
  isbn: string;
  title: string;
  author: string;
  publisher: string;
  year: string;
  pages: string;
  genre: string;
  cover_url: string;
  description: string;
  status: ReadStatus;
  rating: string;
  notes: string;
  series: string;
  volume: string;
  kind: BookKind;
  language: string;
  ownership: Ownership;
  loaned_to: string;
}

/** "Romance, School" -> ["Romance", "School"] */
export function splitGenre(genre?: string | null): string[] {
  return (genre ?? "").split(/[,;]/).map((g) => g.trim()).filter(Boolean);
}

export type SortKey = "title" | "author" | "rating" | "created_at" | "series";
export type SortDirection = "asc" | "desc";

