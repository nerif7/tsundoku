import type { ReactNode } from "react";
import { kindLabel, ownershipLabel, type Book, type BookFormData } from "../types";
import { useBookStore, findSeries } from "../store/bookStore";
import { GenreChips } from "./TagInput";
import { formatVolume } from "../lib/series";
import { Cover } from "./Cover";
import { ChevronRightIcon, EditIcon, PlusIcon } from "./icons";

interface Props {
  /** Buku yang lolos search/filter — menentukan seri mana yang tampil. */
  books: Book[];
  /** Semua buku — dipakai untuk progres & daftar volume lengkap tiap seri. */
  allBooks: Book[];
  onEdit: (book: Book) => void;
  onAddNext: (preset: Partial<BookFormData>) => void;
  /** Buka tampilan grid khusus satu seri. */
  onOpenSeries: (name: string) => void;
  /** Buka dialog Edit Seri. */
  onEditSeries: (name: string) => void;
}

export interface SeriesGroup {
  name: string;
  volumes: Book[];
}

export const statusLabel: Record<Book["status"], string> = {
  finished: "Selesai",
  reading: "Sedang dibaca",
  unread: "Belum dibaca",
};

const statusBar: Record<Book["status"], string> = {
  finished: "bg-success",
  reading: "bg-ribbon",
  unread: "bg-transparent",
};

function groupBySeries(allBooks: Book[], visible: Book[]): SeriesGroup[] {
  const visibleSeries = new Set(
    visible.filter((b) => b.series).map((b) => b.series!.toLowerCase())
  );
  const groups = new Map<string, SeriesGroup>();
  for (const b of allBooks) {
    if (!b.series) continue;
    const key = b.series.toLowerCase();
    if (!visibleSeries.has(key)) continue;
    if (!groups.has(key)) groups.set(key, { name: b.series, volumes: [] });
    groups.get(key)!.volumes.push(b);
  }
  for (const g of groups.values()) {
    g.volumes.sort((a, b) => (a.volume ?? 0) - (b.volume ?? 0) || a.title.localeCompare(b.title));
  }
  return [...groups.values()].sort((a, b) =>
    a.name.localeCompare(b.name, undefined, { sensitivity: "base" })
  );
}

export function nextVolumePreset(g: SeriesGroup): Partial<BookFormData> {
  const last = g.volumes[g.volumes.length - 1];
  const nextVol = Math.floor(last.volume ?? 0) + 1;
  return {
    series: g.name,
    volume: String(nextVol),
    author: last.author ?? "",
    publisher: last.publisher ?? "",
    genre: last.genre ?? "",
  };
}

/** Satu buku berdiri di rak. `colorKey` menyamakan warna sampul pengganti satu seri. */
function ShelfBook({ book, colorKey, label, onEdit }: {
  book: Book;
  colorKey: string;
  label?: string;
  onEdit: (b: Book) => void;
}) {
  const own = book.ownership ?? "owned";
  const ownText = own === "owned" ? ""
    : own === "loaned" && book.loaned_to ? ` · Dipinjam: ${book.loaned_to}`
    : ` · ${ownershipLabel[own]}`;
  return (
    <button
      onClick={() => onEdit(book)}
      title={`${book.title} — ${statusLabel[book.status]}${ownText}`}
      aria-label={`${book.title}, ${statusLabel[book.status]}${ownText}`}
      className="group shrink-0 w-[84px] flex flex-col gap-1.5 rounded-sm focus:outline-none focus-visible:ring-2 focus-visible:ring-accent"
    >
      <div className={`relative w-[84px] h-[126px] transition-transform duration-200 group-hover:-translate-y-1 ${
        own === "wishlist" || own === "sold" ? "opacity-45" : ""
      }`}>
        <Cover
          url={book.cover_url}
          file={book.cover_file}
          title={colorKey}
          label={label}
          className="w-full h-full rounded-[2px_3px_3px_2px] shadow-[0_1px_3px_rgb(0_0_0/0.25)]"
          initialClass="text-3xl"
        />
        {/* garis punggung buku di atas gambar sampul */}
        <span aria-hidden="true" className="absolute inset-y-0 left-0 w-1 bg-black/20 rounded-l-[2px]" />
        {own === "loaned" && (
          <span className="absolute bottom-1 inset-x-1 text-[10px] leading-tight font-medium text-center bg-surface/90 text-ink rounded px-1 py-0.5 truncate">
            Dipinjam
          </span>
        )}
        {book.status === "reading" && (
          <span
            aria-hidden="true"
            className="absolute top-0 right-2.5 w-3 h-[22px] bg-ribbon shadow-sm [clip-path:polygon(0_0,100%_0,100%_100%,50%_75%,0_100%)]"
          />
        )}
      </div>
      <span aria-hidden="true" className={`h-[3px] rounded-full ${statusBar[book.status]}`} />
    </button>
  );
}

/**
 * Rak bertingkat untuk buku lepas: buku mengalir ke baris berikutnya, dan tiap
 * baris punya papan rak sendiri (digambar dengan background berulang).
 * Satu baris = buku 126px + jarak 6px + garis status 3px = 135px, lalu papan 10px.
 */
function WrapShelf({ children }: { children: ReactNode }) {
  return (
    <div
      className="flex flex-wrap items-end gap-x-3 gap-y-[30px] px-4 pb-[10px]"
      style={{
        backgroundImage:
          "repeating-linear-gradient(to bottom, transparent 0 135px, var(--shelf) 135px 145px, transparent 145px 165px)",
      }}
    >
      {children}
    </div>
  );
}

/** Papan rak + buku-buku di atasnya. Bisa digeser ke samping kalau penuh. */
function Shelf({ children }: { children: ReactNode }) {
  return (
    <div className="px-4">
      <div className="flex items-end gap-3 overflow-x-auto pt-2">{children}</div>
      <div aria-hidden="true" className="h-2.5 -mx-4 bg-shelf rounded-sm shadow-[0_6px_10px_-6px_rgb(0_0_0/0.35)]" />
    </div>
  );
}

export function SeriesView({ books, allBooks, onEdit, onAddNext, onOpenSeries, onEditSeries }: Props) {
  const seriesInfo = useBookStore((s) => s.series);
  const groups = groupBySeries(allBooks, books);
  const standalone = books.filter((b) => !b.series);

  return (
    <div className="space-y-8">
      <div className="flex items-center gap-4 text-xs text-muted" aria-hidden="true">
        <span className="flex items-center gap-1.5"><span className="w-3.5 h-[3px] rounded-full bg-success" />Selesai</span>
        <span className="flex items-center gap-1.5">
          <span className="w-2 h-3 bg-ribbon [clip-path:polygon(0_0,100%_0,100%_100%,50%_75%,0_100%)]" />Sedang dibaca
        </span>
        <span className="flex items-center gap-1.5"><span className="w-3.5 h-[3px] rounded-full bg-line-strong" />Belum dibaca</span>
      </div>

      {groups.map((g) => {
        const finished = g.volumes.filter((b) => b.status === "finished").length;
        const pct = Math.round((finished / g.volumes.length) * 100);
        const last = g.volumes[g.volumes.length - 1];
        const nextVol = Math.floor(last.volume ?? 0) + 1;
        const authors = [...new Set(g.volumes.map((b) => b.author).filter(Boolean))].join(", ");
        const info = findSeries(seriesInfo, g.name);
        const kind = info?.kind && info.kind !== "light_novel" ? kindLabel[info.kind] : null;

        return (
          <section key={g.name} aria-label={g.name}>
            <div className="flex items-end justify-between gap-4 px-1 pb-2">
              <div className="min-w-0">
                <h2 className="font-display text-lg font-bold text-ink leading-snug truncate">{g.name}</h2>
                <p className="text-sm text-muted truncate">
                  {[kind, authors, `${g.volumes.length} volume`].filter(Boolean).join(" · ")}
                </p>
                {info && info.tags.length > 0 && (
                  <div className="mt-1"><GenreChips tags={info.tags} size="xs" /></div>
                )}
              </div>
              <div className="shrink-0 flex items-center gap-3">
                <span className="text-sm text-muted">{finished}/{g.volumes.length} selesai</span>
                <div className="w-24 h-1 bg-sunken border border-line rounded-full overflow-hidden" aria-hidden="true">
                  <div className="h-full bg-accent" style={{ width: `${pct}%` }} />
                </div>
                <button
                  onClick={() => onEditSeries(g.name)}
                  title="Edit seri"
                  aria-label={`Edit seri ${g.name}`}
                  className="w-8 h-8 flex items-center justify-center rounded-lg text-muted hover:text-ink hover:bg-sunken transition-colors"
                >
                  <EditIcon size={14} />
                </button>
                <button
                  onClick={() => onOpenSeries(g.name)}
                  className="h-8 flex items-center gap-1 pl-2.5 pr-1.5 rounded-lg text-sm text-ink-soft hover:text-ink hover:bg-sunken transition-colors"
                >
                  Buka seri
                  <ChevronRightIcon size={14} />
                </button>
              </div>
            </div>

            <Shelf>
              {g.volumes.map((b) => (
                <ShelfBook
                  key={b.id}
                  book={b}
                  colorKey={g.name}
                  label={b.volume != null ? formatVolume(b.volume) : "?"}
                  onEdit={onEdit}
                />
              ))}
              <button
                onClick={() => onAddNext(nextVolumePreset(g))}
                title="Tambah volume berikutnya"
                className="shrink-0 w-[84px] h-[126px] mb-[9px] flex flex-col items-center justify-center gap-1 rounded-sm border border-dashed border-line-strong text-sm text-muted hover:text-accent hover:border-accent transition-colors"
              >
                <PlusIcon size={18} />
                Vol. {nextVol}
              </button>
            </Shelf>
          </section>
        );
      })}

      {standalone.length > 0 && (
        <section aria-label="Tanpa seri">
          <div className="px-1 pb-2">
            <h2 className="font-display text-lg font-bold text-ink leading-snug">Tanpa seri</h2>
            <p className="text-sm text-muted">{standalone.length} buku</p>
          </div>
          <WrapShelf>
            {standalone.map((b) => (
              <ShelfBook key={b.id} book={b} colorKey={b.title} onEdit={onEdit} />
            ))}
          </WrapShelf>
        </section>
      )}
    </div>
  );
}
