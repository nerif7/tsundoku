/**
 * Data tampilan HP: snapshot JSON yang diunggah aplikasi Windows ke R2
 * (format export v2, lihat src-tauri/src/data.rs `export_json`).
 */

export interface Book {
  id?: number | null;
  isbn?: string | null;
  title: string;
  author?: string | null;
  publisher?: string | null;
  year?: number | null;
  pages?: number | null;
  genre?: string | null;
  cover_url?: string | null;
  description?: string | null;
  status: string; // unread | reading | finished
  rating?: number | null;
  notes?: string | null;
  series?: string | null;
  volume?: number | null;
  created_at?: string | null;
  updated_at?: string | null;
  kind?: string | null;
  language?: string | null;
  ownership?: string | null; // owned | wishlist | loaned | sold
  loaned_to?: string | null;
  cover_file?: string | null;
}

export interface SeriesInfo {
  name: string;
  original_title?: string | null;
  kind?: string | null;
  status?: string | null; // ongoing | tamat | hiatus | tidak_tahu
  latest_volume?: number | null;
  follow?: boolean | null;
  description?: string | null;
  notes?: string | null;
  tags?: string[];
}

export interface Snapshot {
  app: string;
  format_version: number;
  exported_at: string;
  book_count: number;
  books: Book[];
  series: SeriesInfo[];
}

// ------------------------------------------------------------------ ambil data

const DATA_CACHE = "tsundoku-data-v1";
const DATA_KEY = "/api/snapshot";

export type Source = "network" | "cache";
export type Problem = "login" | "offline" | "error" | null;

export interface Loaded {
  snapshot: Snapshot;
  source: Source;
  /** Kapan HP terakhir berhasil mengambil data (ms). */
  fetchedAt: number;
}

export class LoginNeeded extends Error {}

function parse(text: string): Snapshot {
  const raw = JSON.parse(text) as Partial<Snapshot>;
  if (!raw || !Array.isArray(raw.books)) throw new Error("Isi data tidak dikenali.");
  return {
    app: raw.app ?? "",
    format_version: raw.format_version ?? 1,
    exported_at: raw.exported_at ?? "",
    book_count: raw.book_count ?? raw.books.length,
    books: raw.books,
    series: Array.isArray(raw.series) ? raw.series : [],
  };
}

export async function fetchSnapshot(): Promise<Loaded> {
  let res: Response;
  try {
    // manual: kalau login Access habis, jawabannya pengalihan → kita tahu perlu login.
    res = await fetch(DATA_KEY, { cache: "no-store", redirect: "manual", credentials: "same-origin" });
  } catch {
    throw new TypeError("offline");
  }
  if (res.type === "opaqueredirect" || res.status === 401 || res.status === 403) throw new LoginNeeded();
  const text = await res.text();
  if (!res.ok) {
    let msg = `Server menjawab ${res.status}.`;
    try {
      msg = (JSON.parse(text) as { error?: string }).error ?? msg;
    } catch {
      /* bukan JSON */
    }
    throw new Error(msg);
  }
  const snapshot = parse(text);
  const fetchedAt = Date.now();
  try {
    const cache = await caches.open(DATA_CACHE);
    await cache.put(
      DATA_KEY,
      new Response(text, { headers: { "Content-Type": "application/json", "X-Fetched-At": String(fetchedAt) } }),
    );
  } catch {
    /* tanpa Cache API (mis. bukan https): tetap tampil, hanya tidak tersimpan */
  }
  return { snapshot, source: "network", fetchedAt };
}

export async function cachedSnapshot(): Promise<Loaded | null> {
  try {
    const cache = await caches.open(DATA_CACHE);
    const res = await cache.match(DATA_KEY);
    if (!res) return null;
    const fetchedAt = Number(res.headers.get("X-Fetched-At")) || 0;
    return { snapshot: parse(await res.text()), source: "cache", fetchedAt };
  } catch {
    return null;
  }
}

// ------------------------------------------------------------------ label

export const STATUS_LABEL: Record<string, string> = {
  unread: "Belum dibaca",
  reading: "Sedang dibaca",
  finished: "Selesai",
};

export const OWNERSHIP_LABEL: Record<string, string> = {
  owned: "Dimiliki",
  wishlist: "Wishlist",
  loaned: "Dipinjamkan",
  sold: "Dilepas",
};

export const KIND_LABEL: Record<string, string> = {
  light_novel: "Light novel",
  manga: "Manga",
  novel: "Novel",
  lainnya: "Lainnya",
};

export const SERIES_STATUS_LABEL: Record<string, string> = {
  ongoing: "Masih terbit",
  tamat: "Tamat",
  hiatus: "Hiatus",
  tidak_tahu: "",
};

const LANGUAGE_LABEL: Record<string, string> = {
  id: "Indonesia",
  en: "Inggris",
  ja: "Jepang",
};

export const languageLabel = (code?: string | null) =>
  code ? (LANGUAGE_LABEL[code] ?? code.toUpperCase()) : "Indonesia";

export const ownership = (b: Book) => b.ownership || "owned";
/** Ada di rak: dimiliki atau sedang dipinjamkan (bukan wishlist, bukan dilepas). */
export const onShelf = (b: Book) => ownership(b) === "owned" || ownership(b) === "loaned";

export const fmtVol = (v: number) => (Number.isInteger(v) ? String(v) : String(v).replace(".", ","));

const MONTHS = ["Jan", "Feb", "Mar", "Apr", "Mei", "Jun", "Jul", "Agu", "Sep", "Okt", "Nov", "Des"];

/** "2026-12-24 14:05:00" (waktu lokal laptop) → "24 Des 14:05" */
export function fmtExportedAt(s: string): string {
  const m = s.match(/^(\d{4})-(\d{2})-(\d{2})[ T](\d{2}):(\d{2})/);
  if (!m) return s;
  const year = Number(m[1]);
  const base = `${Number(m[3])} ${MONTHS[Number(m[2]) - 1]}`;
  return `${year === new Date().getFullYear() ? base : `${base} ${year}`} ${m[4]}:${m[5]}`;
}

export function fmtIsbn(isbn: string): string {
  const d = isbn.replace(/[^0-9Xx]/g, "");
  if (d.length === 13) return `${d.slice(0, 3)} ${d.slice(3, 6)} ${d.slice(6, 10)} ${d.slice(10)}`;
  if (d.length === 10) return `${d.slice(0, 3)} ${d.slice(3, 6)} ${d.slice(6)}`;
  return isbn;
}

export const splitGenre = (g?: string | null) =>
  (g ?? "").split(",").map((x) => x.trim()).filter(Boolean);

// ------------------------------------------------------------------ olahan

export interface SeriesGroup {
  name: string;
  info?: SeriesInfo;
  /** Semua buku seri ini (termasuk wishlist dan dilepas), urut volume. */
  books: Book[];
  /** Yang ada di rak. */
  shelf: Book[];
  author: string;
  genres: string[];
  finished: number;
  /** Volume (bilangan bulat) yang belum ada di rak: celah 1..N dan yang sudah terbit. */
  missing: number[];
  /** Volume berikut yang mungkin dibeli kalau tidak ada data terbit. */
  nextGuess: number | null;
  /** Masih diikuti (default ya). */
  follow: boolean;
}

export interface Library {
  snapshot: Snapshot;
  series: SeriesGroup[];
  bySeries: Map<string, SeriesGroup>;
  standalone: Book[];
  books: Book[];
  /** id buku → buku (id dari database; kalau kosong, nomor urut). */
  byKey: Map<string, Book>;
  keyOf: (b: Book) => string;
}

const byVolume = (a: Book, b: Book) =>
  (a.volume ?? Number.MAX_SAFE_INTEGER) - (b.volume ?? Number.MAX_SAFE_INTEGER) ||
  a.title.localeCompare(b.title, "id");

export function buildLibrary(snapshot: Snapshot): Library {
  const keys = new WeakMap<Book, string>();
  const byKey = new Map<string, Book>();
  snapshot.books.forEach((b, i) => {
    const k = b.id != null ? String(b.id) : `n${i}`;
    keys.set(b, k);
    byKey.set(k, b);
  });

  const infos = new Map(snapshot.series.map((s) => [s.name, s]));
  const groups = new Map<string, Book[]>();
  const standalone: Book[] = [];
  for (const b of snapshot.books) {
    const name = b.series?.trim();
    if (!name) {
      standalone.push(b);
      continue;
    }
    const list = groups.get(name) ?? [];
    list.push(b);
    groups.set(name, list);
  }

  const series: SeriesGroup[] = [...groups.entries()].map(([name, list]) => {
    list.sort(byVolume);
    const info = infos.get(name);
    const shelf = list.filter(onShelf);
    const owned = new Set(shelf.filter((b) => b.volume != null).map((b) => b.volume as number));
    const maxOwned = Math.floor(Math.max(0, ...owned));
    const latest = info?.latest_volume ? Math.floor(info.latest_volume) : 0;
    const top = Math.max(maxOwned, latest);
    const missing: number[] = [];
    for (let v = 1; v <= top; v++) if (!owned.has(v)) missing.push(v);
    const follow = info?.follow !== false;
    const ended = info?.status === "tamat" && latest > 0 && maxOwned >= latest;
    const tags = info?.tags?.filter(Boolean) ?? [];
    const genres = tags.length ? tags : [...new Set(list.flatMap((b) => splitGenre(b.genre)))];
    return {
      name,
      info,
      books: list,
      shelf,
      author: list.find((b) => b.author)?.author ?? "",
      genres,
      finished: shelf.filter((b) => b.status === "finished").length,
      missing,
      nextGuess: !ended && follow && !latest && shelf.length ? maxOwned + 1 : null,
      follow,
    };
  });
  series.sort((a, b) => a.name.localeCompare(b.name, "id", { sensitivity: "base" }));
  standalone.sort((a, b) => a.title.localeCompare(b.title, "id"));

  const books = [...snapshot.books].sort(
    (a, b) =>
      (a.series ?? a.title).localeCompare(b.series ?? b.title, "id", { sensitivity: "base" }) || byVolume(a, b),
  );

  return {
    snapshot,
    series,
    bySeries: new Map(series.map((s) => [s.name, s])),
    standalone,
    books,
    byKey,
    keyOf: (b) => keys.get(b) ?? "",
  };
}

// ------------------------------------------------------------------ cari

const norm = (s: string) =>
  s.normalize("NFKD").replace(/[\u0300-\u036f]/g, "").toLowerCase();

export function search(lib: Library, query: string): Book[] {
  const q = norm(query.trim());
  if (!q) return [];
  const digits = query.replace(/[^0-9Xx]/g, "");
  const words = q.split(/\s+/);
  return lib.books.filter((b) => {
    if (digits.length >= 4 && digits.length === query.replace(/[\s-]/g, "").length) {
      return (b.isbn ?? "").replace(/[^0-9Xx]/g, "").includes(digits);
    }
    const hay = norm(
      [b.title, b.series, b.author, b.publisher, b.genre, b.volume != null ? `vol ${b.volume}` : ""]
        .filter(Boolean)
        .join(" "),
    );
    return words.every((w) => hay.includes(w));
  });
}
