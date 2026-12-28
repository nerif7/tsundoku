import { convertFileSrc, invoke } from "@tauri-apps/api/core";
import type { Book } from "../types";

// Pembungkus command backup / export / import di `src-tauri/src/commands.rs`.

export interface ImportPreview {
  path: string;
  total: number;
  new_count: number;
  same_count: number;
  /** Judul buku yang sudah ada tetapi isinya berbeda dengan file. */
  changed: string[];
  /** "Judul: alasan" untuk entri yang dilewati. */
  invalid: string[];
  exported_at?: string | null;
  /** "json" = file export, "db" = file backup. */
  source: "json" | "db";
}

export interface BackupInfo {
  path: string;
  book_count: number;
  schema_version: number;
  current_count: number;
}

export interface RestoreResult {
  book_count: number;
  backup_path: string;
}

export interface ImportResult {
  added: number;
  updated: number;
  skipped: number;
  backup_path: string;
}

/** Satu backup terverifikasi di `backup/manifest.json`. */
export interface BackupEntry {
  file: string;
  kind: "otomatis" | "tutup" | "manual";
  /** Waktu lokal "YYYY-MM-DD HH:MM:SS". */
  created_at: string;
  size: number;
  fingerprint: string;
  books: number;
  series: number;
  /** Waktu unggah ke Cloudflare R2; tidak ada = belum (antrean). */
  uploaded?: string | null;
}

export interface BackupStatus {
  last: BackupEntry | null;
  count: number;
  warning: string | null;
  cloud_configured: boolean;
  last_upload: string | null;
  pending_upload: number;
  cloud_warning: string | null;
}

export interface CloseCheck {
  changed: boolean;
  summary: string;
}

export interface CheckResult {
  file: string;
  ok: boolean;
  message: string;
}

/** Backup otomatis saat dibuka; null kalau tidak perlu (sudah hari ini / data tidak berubah). */
export const autoBackup = () => invoke<BackupEntry | null>("auto_backup");

export const backupStatus = () => invoke<BackupStatus>("backup_status");

export const closeCheck = () => invoke<CloseCheck>("close_check");

/** null kalau data sama dengan backup terakhir (tidak perlu backup baru). */
export const backupOnClose = () => invoke<BackupEntry | null>("backup_on_close");

export const checkBackups = () => invoke<CheckResult[]>("check_backups");

// ---- Cloudflare R2 (kunci hanya dikirim saat disimpan; tidak pernah dibaca balik)

export interface CloudInfo {
  account_id: string | null;
  bucket: string | null;
  /** Kunci tersimpan di Windows Credential Manager. */
  has_keys: boolean;
}

export interface SyncResult {
  uploaded: number;
  deleted: number;
  /** Sampul baru yang diunggah. */
  covers: number;
}

// ---- Sampul lokal (`covers\` di sebelah books.db)

export interface CacheResult {
  saved: number;
  /** "Judul: alasan" */
  failed: string[];
}

/** URL untuk file sampul lokal (protokol `cover://`, dilayani sisi Rust). */
export const coverSrc = (file: string) => convertFileSrc(file, "cover");

/** Simpan sampul satu buku ke lokal; buku terbaru, atau null kalau tidak ada yang perlu. */
export const cacheCover = (id: number) => invoke<Book | null>("cache_cover", { id });

/** "Unduh semua sampul" yang belum tersimpan lokal. */
export const cacheMissingCovers = () => invoke<CacheResult>("cache_missing_covers");

export interface RemoteBackup {
  key: string;
  kind: "otomatis" | "tutup" | "manual";
  created_at: string;
  size: number;
}

export const cloudInfo = () => invoke<CloudInfo>("cloud_info");

/** Kunci kosong = tetap pakai kunci yang tersimpan. */
export const cloudSave = (accountId: string, bucket: string, accessKeyId?: string, secretAccessKey?: string) =>
  invoke<void>("cloud_save", { accountId, bucket, accessKeyId, secretAccessKey });

export const cloudClear = () => invoke<void>("cloud_clear");
export const cloudTest = () => invoke<void>("cloud_test");

/** null kalau cloud belum diatur. */
export const cloudSync = () => invoke<SyncResult | null>("cloud_sync");

export const cloudListBackups = () => invoke<RemoteBackup[]>("cloud_list_backups");
export const cloudDownloadBackup = (key: string) => invoke<BackupInfo>("cloud_download_backup", { key });

/** Jalankan `cloudSync`, tapi menyerah menunggu setelah `ms` (unggahan dilanjutkan lain kali). */
export async function cloudSyncWithin(ms: number): Promise<"ok" | "timeout" | "off"> {
  const timeout = new Promise<"timeout">((r) => setTimeout(() => r("timeout"), ms));
  const run = cloudSync().then((r) => (r ? ("ok" as const) : ("off" as const)));
  return Promise.race([run, timeout]);
}

/** "2026-12-23 09:12:00" -> "hari ini 09:12" / "kemarin 22:05" / "20 Des 2026 09:12" */
export function formatBackupTime(t: string): string {
  const [date, time = ""] = t.split(" ");
  const hm = time.slice(0, 5);
  const now = new Date();
  const iso = (d: Date) =>
    `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;
  if (date === iso(now)) return `hari ini ${hm}`;
  const y = new Date(now);
  y.setDate(now.getDate() - 1);
  if (date === iso(y)) return `kemarin ${hm}`;
  const months = ["Jan", "Feb", "Mar", "Apr", "Mei", "Jun", "Jul", "Agu", "Sep", "Okt", "Nov", "Des"];
  const [yy, mm, dd] = date.split("-").map(Number);
  return `${dd} ${months[mm - 1] ?? "?"} ${yy} ${hm}`;
}

/** Mengembalikan path file backup. */
export const backupDb = () => invoke<string>("backup_db");

export const openBackupFolder = () => invoke<void>("open_backup_folder");

/** Mengembalikan path file, atau null kalau dialog dibatalkan. */
export const exportBooks = (format: "json" | "csv") =>
  invoke<string | null>("export_books", { format });

/** Membuka dialog pilih file; null kalau dibatalkan. Belum mengubah database. */
export const previewImport = () => invoke<ImportPreview | null>("preview_import");

export const applyImport = (filePath: string, updateChanged: boolean) =>
  invoke<ImportResult>("apply_import", { filePath, updateChanged });

/** Membuka dialog pilih file .db (di folder backup); null kalau dibatalkan. Belum mengubah database. */
export const pickRestoreFile = () => invoke<BackupInfo | null>("pick_restore_file");

export const applyRestore = (filePath: string) =>
  invoke<RestoreResult>("apply_restore", { filePath });

/** "E:\\dist\\Personal Library\\backup\\books_2026-12-14.db" -> "books_2026-12-14.db" */
export function fileName(path: string): string {
  return path.split(/[\\/]/).pop() ?? path;
}

// ---- Genre & buku terhapus

export interface TagStat {
  name: string;
  series: number;
  books: number;
}

export const getTagStats = () => invoke<TagStat[]>("get_tag_stats");
/** true kalau digabung dengan genre yang sudah ada. */
export const renameTag = (oldName: string, newName: string) => invoke<boolean>("rename_tag", { old: oldName, new: newName });
export const deleteTag = (name: string) => invoke<void>("delete_tag", { name });

export interface DeletedEntry {
  index: number;
  deleted_at: string;
  book: Book;
  /** Buku dengan judul, seri, dan volume yang sama sudah ada lagi. */
  exists: boolean;
}

export const getDeletedBooks = () => invoke<DeletedEntry[]>("get_deleted_books");
export const restoreDeletedBook = (index: number) => invoke<Book>("restore_deleted_book", { index });

// ---------------------------------------------------------------- Pantau terbitan (Gramedia)

export type GramediaLine = "light_novel" | "plain";
export type GramediaReason = "other_line" | "not_this_series" | "sibling_series" | "no_volume" | "duplicate_sku";

export interface GramediaItem {
  title: string;
  sku: string;
  url: string;
  in_stock: boolean;
  /** Sampul di Gramedia. */
  image: string;
  /** Special Set / + Merchandise / bundel. */
  variant: boolean;
  /** SKU berpola komik padahal lolos aturan judul. */
  sku_warning: boolean;
}

export interface GramediaVolume {
  volume: number;
  items: GramediaItem[];
  /** Hanya ada sebagai Special Set / bundel. */
  only_variant: boolean;
  /** Judul = nama seri saja, dianggap Vol. 1. */
  assumed: boolean;
}

export interface GramediaAnalysis {
  keyword: string;
  line: GramediaLine;
  volumes: GramediaVolume[];
  unnumbered: GramediaItem[];
  rejected: { title: string; sku: string; reason: GramediaReason }[];
}

export interface GramediaSeriesPreview {
  id: number;
  name: string;
  keyword: string;
  /** Kata kunci khusus tersimpan (bukan nama seri). */
  custom_keyword: boolean;
  /** Lini pilihan user; null = otomatis. */
  line_override: GramediaLine | null;
  /** Tebakan lini dari produk yang ditemukan. */
  guessed_line: GramediaLine | null;
  original_title: string | null;
  /** Saran sampai volume ini sudah diabaikan. */
  ignored_volume: number | null;
  /** Seri tanpa nomor: judul baru yang belum dikenal + SKU yang ikut ditandai. */
  new_titles: { item: GramediaItem; skus: string[] }[];
  /** Seri tanpa nomor yang baru pertama dicek: produk yang dicatat sebagai dikenal. */
  record_known: string[];
  /** Hanya di tampilan: konfirmasi setelah Simpan. */
  saved_note?: string;
  skipped: string | null;
  /** Saklar "Pantau di Gramedia". */
  monitor: boolean;
  owned: number[];
  latest_volume: number | null;
  analysis: GramediaAnalysis | null;
  suggestion: { latest_volume: number; only_variant: boolean } | null;
  error: string | null;
}

/** Pratinjau hanya-baca dari Gramedia (±1 detik per seri). Tidak mengubah data. */
export const gramediaPreview = () => invoke<GramediaSeriesPreview[]>("gramedia_preview");

/** "Coba": cek satu seri dengan kata kunci / lini isian, tanpa menyimpan. */
export const gramediaTry = (seriesId: number, keyword: string, line: GramediaLine | null) =>
  invoke<GramediaSeriesPreview>("gramedia_try", { seriesId, keyword, line });

/** Simpan cara pencarian (null = bawaan: nama seri / lini otomatis). */
export const gramediaSaveSearch = (seriesId: number, keyword: string | null, line: GramediaLine | null) =>
  invoke<void>("gramedia_save_search", { seriesId, keyword, line });

/**
 * Simpan saran: isi "terbit s/d volume". `expected` = nilai saat pengecekan (ditolak kalau
 * sudah berubah); `skus` = produk judul baru yang ikut ditandai dikenal.
 */
export const gramediaApplyLatest = (
  seriesId: number,
  volume: number,
  expected: number | null,
  skus: string[] = [],
  wishlist: WishItem[] = [],
) => invoke<number[]>("gramedia_apply_latest", { seriesId, volume, expected, skus, wishlist });

/** Volume yang dimasukkan ke wishlist saat menyimpan saran. */
export interface WishItem {
  volume: number;
  title: string;
  cover_url: string | null;
}

/** Notifikasi "belum lengkap": [id seri, abaikan sampai volume]. */
export const incompleteDismissed = () => invoke<[number, number][]>("incomplete_dismissed");

/** Abaikan seri di notifikasi "belum lengkap" sampai "terbit s/d volume" naik melewati `upto`. */
export const dismissIncomplete = (seriesId: number, upto: number) =>
  invoke<void>("dismiss_incomplete", { seriesId, upto });

/** Abaikan saran sampai volume ini. */
export const gramediaIgnore = (seriesId: number, volume: number) => invoke<void>("gramedia_ignore", { seriesId, volume });

/** Abaikan judul baru: tandai produknya sebagai dikenal. */
export const gramediaMarkKnown = (seriesId: number, skus: string[]) =>
  invoke<void>("gramedia_mark_known", { seriesId, skus });

/** Nyalakan / matikan pantau Gramedia untuk satu seri (pengaturan, bukan data koleksi). */
export const gramediaSetMonitor = (seriesId: number, on: boolean) =>
  invoke<void>("gramedia_set_monitor", { seriesId, on });
