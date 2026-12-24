import { invoke } from "@tauri-apps/api/core";
import { create } from "zustand";
import { splitGenre, type Book, type BookKind, type ReadStatus, type SeriesInfo, type SortKey, type SortDirection } from "../types";

/** Filter kepemilikan. "active" (bawaan) = semua kecuali yang sudah dijual/dilepas. */
export type OwnershipFilter = "active" | "owned" | "wishlist" | "loaned" | "sold" | "all";

/** Lama tombol Batalkan tampil setelah buku dihapus. */
export const UNDO_MS = 5000;

/** Buku yang baru dihapus dari tampilan; database baru diubah setelah UNDO_MS. */
export interface PendingDelete {
  book: Book;
  /** Date.now() saat dihapus, untuk hitungan mundur di notifikasi. */
  at: number;
}

// Timer penghapusan per id buku (di luar state karena tidak perlu ditampilkan).
const deleteTimers = new Map<number, ReturnType<typeof setTimeout>>();

interface BookStore {
  books: Book[];
  /** Data per seri (nama, jenis, genre, ...). */
  series: SeriesInfo[];
  /** Semua nama genre, untuk saran saat mengetik. */
  tags: string[];
  pendingDeletes: PendingDelete[];
  search: string;
  filterStatus: ReadStatus | "all";
  loading: boolean;
  error: string | null;
  sortBy: SortKey;
  sortDirection: SortDirection;
  fetchBooks: () => Promise<void>;
  clearError: () => void;
  addBook: (book: Omit<Book, "id">) => Promise<void>;
  updateBook: (book: Book) => Promise<void>;
  /** Muat ulang daftar buku tanpa tampilan "Memuat…". */
  reloadBooks: () => Promise<void>;
  /** Muat ulang buku, seri, dan genre tanpa tampilan "Memuat…" (mis. setelah Kelola genre). */
  reloadAll: () => Promise<void>;
  filterKind: BookKind | "all";
  filterGenre: string | null;
  filterOwnership: OwnershipFilter;
  setFilterKind: (k: BookKind | "all") => void;
  setFilterGenre: (g: string | null) => void;
  setFilterOwnership: (o: OwnershipFilter) => void;
  /** Muat ulang daftar seri & genre tanpa tampilan "Memuat…". */
  refreshMeta: () => Promise<void>;
  /** Simpan seri (melempar error ke pemanggil), lalu muat ulang buku & seri. */
  updateSeries: (id: number, series: SeriesInfo) => Promise<SeriesInfo>;
  /**
   * Hapus buku dari tampilan sekarang, dari database setelah UNDO_MS
   * (kecuali dibatalkan dengan `undoDelete`).
   */
  deleteBook: (book: Book) => void;
  undoDelete: (id: number) => void;
  /** Jalankan semua penghapusan yang masih menunggu sekarang juga (saat aplikasi ditutup). */
  flushDeletes: () => Promise<void>;
  setSearch: (s: string) => void;
  setFilterStatus: (s: ReadStatus | "all") => void;
  setSortBy: (key: SortKey) => void;
  toggleSortDirection: () => void;
}

export const useBookStore = create<BookStore>((set, get) => {
  /** Penghapusan sungguhan di database; kalau gagal, buku dikembalikan ke tampilan. */
  async function commitDelete(id: number) {
    deleteTimers.delete(id);
    const pending = get().pendingDeletes.find((p) => p.book.id === id);
    if (!pending) return;
    try {
      await invoke("delete_book", { id });
      set((s) => ({ pendingDeletes: s.pendingDeletes.filter((p) => p.book.id !== id) }));
      get().refreshMeta();
    } catch (e) {
      set((s) => ({
        pendingDeletes: s.pendingDeletes.filter((p) => p.book.id !== id),
        books: [pending.book, ...s.books],
        error: `Gagal menghapus "${pending.book.title}": ${errorMessage(e)}`,
      }));
    }
  }

  /** Simpan sampul buku ini ke `covers\` tanpa menunggu; buku di daftar diganti setelah selesai. */
  function cacheCoverInBackground(book: Book) {
    if (book.id == null || book.cover_file || !book.cover_url) return;
    invoke<Book | null>("cache_cover", { id: book.id })
      .then((b) => b && set((s) => ({ books: s.books.map((x) => (x.id === b.id ? b : x)) })))
      .catch(() => {}); // gagal (mis. offline): dicoba lagi saat aplikasi dibuka berikutnya
  }

  return {
  books: [],
  series: [],
  tags: [],
  pendingDeletes: [],
  search: "",
  filterStatus: "all",
  loading: false,
  error: null,
  sortBy: "created_at",
  sortDirection: "desc",

  setSortBy: (key) => set({ sortBy: key }),
  toggleSortDirection: () =>
    set((s) => ({ sortDirection: s.sortDirection === "asc" ? "desc" : "asc" })),

  clearError: () => set({ error: null }),

  fetchBooks: async () => {
    set({ loading: true, error: null });
    try {
      const [books, series, tags] = await Promise.all([
        invoke<Book[]>("get_books"),
        invoke<SeriesInfo[]>("get_series"),
        invoke<string[]>("get_tags"),
      ]);
      // Buku yang sedang menunggu dihapus tetap disembunyikan.
      const hidden = new Set(get().pendingDeletes.map((p) => p.book.id));
      set({ books: books.filter((b) => !hidden.has(b.id)), series, tags });
    } catch (e) {
      set({ error: `Gagal memuat koleksi: ${errorMessage(e)}` });
    } finally {
      set({ loading: false });
    }
  },
  // addBook & updateBook melempar error ke pemanggil (BookModal) supaya
  // pesan error bisa ditampilkan di form dan modal tidak tertutup.
  addBook: async (book) => {
    const added = await invoke<Book>("add_book", { book });
    set((s) => ({ books: [added, ...s.books] }));
    await get().refreshMeta();
    cacheCoverInBackground(added);
  },
  updateBook: async (book) => {
    const updated = await invoke<Book>("update_book", { book });
    set((s) => ({
      books: s.books.map((b) => (b.id === updated.id ? updated : b)),
    }));
    await get().refreshMeta();
    cacheCoverInBackground(updated);
  },
  filterKind: "all",
  filterGenre: null,
  filterOwnership: "active",
  setFilterKind: (filterKind) => set({ filterKind }),
  setFilterGenre: (filterGenre) => set({ filterGenre }),
  setFilterOwnership: (filterOwnership) => set({ filterOwnership }),
  reloadAll: async () => {
    try {
      const [books, series, tags] = await Promise.all([
        invoke<Book[]>("get_books"),
        invoke<SeriesInfo[]>("get_series"),
        invoke<string[]>("get_tags"),
      ]);
      const hidden = new Set(get().pendingDeletes.map((p) => p.book.id));
      const genre = get().filterGenre;
      set({
        books: books.filter((b) => !hidden.has(b.id)),
        series,
        tags,
        // Genre yang sedang difilter bisa saja baru diganti nama atau dihapus.
        filterGenre: genre && tags.some((t) => t.toLowerCase() === genre.toLowerCase()) ? genre : null,
      });
    } catch (e) {
      set({ error: `Gagal memuat ulang koleksi: ${errorMessage(e)}` });
    }
  },
  reloadBooks: async () => {
    try {
      const books = await invoke<Book[]>("get_books");
      const hidden = new Set(get().pendingDeletes.map((p) => p.book.id));
      set({ books: books.filter((b) => !hidden.has(b.id)) });
    } catch (e) {
      set({ error: `Gagal memuat ulang koleksi: ${errorMessage(e)}` });
    }
  },
  refreshMeta: async () => {
    try {
      const [series, tags] = await Promise.all([
        invoke<SeriesInfo[]>("get_series"),
        invoke<string[]>("get_tags"),
      ]);
      set({ series, tags });
    } catch (e) {
      set({ error: `Gagal memuat data seri: ${errorMessage(e)}` });
    }
  },
  updateSeries: async (id, series) => {
    const saved = await invoke<SeriesInfo>("update_series", { id, series });
    // Nama, jenis, dan genre seri tampil di setiap volumenya: muat ulang semuanya.
    const [books, all, tags] = await Promise.all([
      invoke<Book[]>("get_books"),
      invoke<SeriesInfo[]>("get_series"),
      invoke<string[]>("get_tags"),
    ]);
    const hidden = new Set(get().pendingDeletes.map((p) => p.book.id));
    set({ books: books.filter((b) => !hidden.has(b.id)), series: all, tags });
    return saved;
  },
  deleteBook: (book) => {
    const id = book.id;
    if (id == null || deleteTimers.has(id)) return;
    set((s) => ({
      books: s.books.filter((b) => b.id !== id),
      pendingDeletes: [...s.pendingDeletes, { book, at: Date.now() }],
    }));
    deleteTimers.set(id, setTimeout(() => commitDelete(id), UNDO_MS));
  },
  undoDelete: (id) => {
    const timer = deleteTimers.get(id);
    if (timer === undefined) return; // sudah sedang dihapus
    clearTimeout(timer);
    deleteTimers.delete(id);
    set((s) => {
      const pending = s.pendingDeletes.find((p) => p.book.id === id);
      return {
        pendingDeletes: s.pendingDeletes.filter((p) => p.book.id !== id),
        books: pending ? [pending.book, ...s.books] : s.books,
      };
    });
  },
  flushDeletes: async () => {
    const ids = [...deleteTimers.keys()];
    ids.forEach((id) => clearTimeout(deleteTimers.get(id)));
    await Promise.all(ids.map(commitDelete));
  },
  setSearch: (search) => set({ search }),
  setFilterStatus: (filterStatus) => set({ filterStatus }),
  };
});

/** Data seri dengan nama ini (tanpa beda huruf besar/kecil). */
export function findSeries(series: SeriesInfo[], name?: string | null): SeriesInfo | undefined {
  if (!name) return undefined;
  const key = name.trim().toLowerCase();
  return series.find((s) => s.name.toLowerCase() === key);
}

export function errorMessage(e: unknown): string {
  if (typeof e === "string") return e;
  if (e instanceof Error) return e.message;
  return String(e);
}

/** SQLite CURRENT_TIMESTAMP = "YYYY-MM-DD HH:MM:SS" dalam UTC (tanpa zona waktu). */
function parseDbTime(value?: string): number {
  if (!value) return 0;
  const t = Date.parse(value.replace(" ", "T") + "Z");
  return Number.isNaN(t) ? 0 : t;
}

export function useFilteredBooks() {
  const { books, search, filterStatus, sortBy, sortDirection, filterKind, filterGenre, filterOwnership } = useBookStore();

  const filtered = books.filter((b) => {
    const matchStatus = filterStatus === "all" || b.status === filterStatus;
    if (!matchesFilters(b, filterKind, filterGenre, filterOwnership)) return false;
    const q = search.toLowerCase();
    const matchSearch =
      !q ||
      b.title.toLowerCase().includes(q) ||
      (b.series ?? "").toLowerCase().includes(q) ||
      (b.author ?? "").toLowerCase().includes(q) ||
      (b.genre ?? "").toLowerCase().includes(q);
    return matchStatus && matchSearch;
  });

  const sorted = [...filtered].sort((a, b) => {
    let cmp = 0;
    switch (sortBy) {
      case "title":
        cmp = a.title.localeCompare(b.title);
        break;
      case "author":
        cmp = (a.author ?? "").localeCompare(b.author ?? "");
        break;
      case "rating":
        cmp = (a.rating ?? 0) - (b.rating ?? 0);
        break;
      case "series": {
        // Buku tanpa seri diurutkan dengan judulnya sendiri, jadi tetap tersusun alfabetis.
        const sa = a.series ?? a.title;
        const sb = b.series ?? b.title;
        cmp = sa.localeCompare(sb, undefined, { sensitivity: "base" });
        if (cmp === 0) cmp = (a.volume ?? 0) - (b.volume ?? 0);
        if (cmp === 0) cmp = a.title.localeCompare(b.title);
        break;
      }
      case "created_at":
      default:
        cmp = parseDbTime(a.created_at) - parseDbTime(b.created_at);
        // Buku yang ditambah di detik yang sama: urutkan berdasarkan id.
        if (cmp === 0) cmp = (a.id ?? 0) - (b.id ?? 0);
        break;
    }
    return sortDirection === "asc" ? cmp : -cmp;
  });
  return sorted;
}

/** Filter jenis, genre, dan kepemilikan (dipakai daftar buku dan rak seri). */
export function matchesFilters(
  b: Book,
  kind: BookKind | "all",
  genre: string | null,
  ownership: OwnershipFilter,
): boolean {
  if (kind !== "all" && (b.kind ?? "light_novel") !== kind) return false;
  if (genre && !splitGenre(b.genre).some((g) => g.toLowerCase() === genre.toLowerCase())) return false;
  const o = b.ownership ?? "owned";
  switch (ownership) {
    case "active": return o !== "sold";
    case "owned": return o === "owned" || o === "loaned";
    case "all": return true;
    default: return o === ownership;
  }
}

/** Ada filter selain status/cari yang sedang aktif. */
export function hasExtraFilters(s: { filterKind: string; filterGenre: string | null; filterOwnership: OwnershipFilter }) {
  return s.filterKind !== "all" || !!s.filterGenre || s.filterOwnership !== "active";
}
