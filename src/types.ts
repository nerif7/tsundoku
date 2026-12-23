export type ReadStatus = "unread" | "reading" | "finished";
export type BookKind = "light_novel" | "manga" | "novel" | "lainnya";
export type Ownership = "owned" | "wishlist" | "loaned" | "sold";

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
}

export type SortKey = "title" | "author" | "rating" | "created_at" | "series";
export type SortDirection = "asc" | "desc";

