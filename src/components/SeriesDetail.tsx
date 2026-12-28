import { kindLabel, seriesStatusLabel, type Book, type BookFormData } from "../types";
import { useBookStore, findSeries } from "../store/bookStore";
import { formatVolume, missingInfo } from "../lib/series";
import { GenreChips } from "./TagInput";
import { BookGridCard } from "./BookGridCard";
import { nextVolumePreset, type SeriesGroup } from "./SeriesView";
import { ChevronLeftIcon, EditIcon, PlusIcon } from "./icons";

const statusFilterLabel: Record<string, string> = {
  unread: "Belum Dibaca",
  reading: "Sedang Dibaca",
  finished: "Selesai",
};

interface Props {
  name: string;
  allBooks: Book[];
  onBack: () => void;
  onEdit: (book: Book) => void;
  onAddNext: (preset: Partial<BookFormData>) => void;
  onEditSeries: (name: string) => void;
}

/** Grid khusus satu seri, dibuka dari tampilan Seri. */
export function SeriesDetail({ name, allBooks, onBack, onEdit, onAddNext, onEditSeries }: Props) {
  const filterStatus = useBookStore((s) => s.filterStatus);
  const allSeriesBooks = useBookStore((s) => s.books);
  const info = findSeries(useBookStore((s) => s.series), name);

  const volumes = allBooks
    .filter((b) => b.series?.toLowerCase() === name.toLowerCase())
    .sort((a, b) => (a.volume ?? 0) - (b.volume ?? 0) || a.title.localeCompare(b.title));

  const backButton = (
    <button
      onClick={onBack}
      className="h-8 inline-flex items-center gap-1 pl-1 pr-3 rounded-lg text-sm text-muted hover:text-ink hover:bg-sunken transition-colors"
    >
      <ChevronLeftIcon />
      Semua seri
    </button>
  );

  if (volumes.length === 0) {
    return (
      <div className="space-y-4">
        {backButton}
        <p className="text-center py-16 text-muted text-sm">Seri ini sudah tidak punya buku.</p>
      </div>
    );
  }

  const group: SeriesGroup = { name: volumes[0].series!, volumes };
  const shown = filterStatus === "all" ? volumes : volumes.filter((b) => b.status === filterStatus);
  const finished = volumes.filter((b) => b.status === "finished").length;
  const reading = volumes.filter((b) => b.status === "reading").length;
  const pct = Math.round((finished / volumes.length) * 100);
  const last = volumes[volumes.length - 1];
  const nextVol = Math.floor(last.volume ?? 0) + 1;
  const authors = [...new Set(volumes.map((b) => b.author).filter(Boolean))].join(", ");
  const publishers = [...new Set(volumes.map((b) => b.publisher).filter(Boolean))].join(", ");
  const latest = info?.latest_volume ?? null;
  // Dari semua buku seri (bukan hanya yang lolos filter tampilan); wishlist ≠ punya.
  const missing = missingInfo(
    allSeriesBooks.filter((b) => b.series?.toLowerCase() === name.toLowerCase()),
    latest,
  );
  const facts = [
    info?.kind ? kindLabel[info.kind] : null,
    info?.status && info.status !== "tidak_tahu" ? seriesStatusLabel[info.status] : null,
    latest != null ? `Terbit s/d Vol. ${formatVolume(latest)}` : null,
    info?.follow === false ? "Tidak diikuti lagi" : null,
  ].filter(Boolean);

  return (
    <div className="space-y-4">
      {backButton}

      <div className="bg-surface rounded-lg border border-line p-4">
        <div className="flex items-start justify-between gap-4">
          <div className="min-w-0">
            <h2 className="font-display text-xl font-semibold text-ink leading-tight">{group.name}</h2>
            {info?.original_title && (
              <p className="font-display text-sm text-ink-soft mt-0.5">{info.original_title}</p>
            )}
            <p className="text-sm text-muted mt-1">
              {[authors, publishers, `${volumes.length} volume`].filter(Boolean).join(" · ")}
            </p>
            {facts.length > 0 && <p className="text-xs text-muted mt-1">{facts.join(" · ")}</p>}
            {info && info.tags.length > 0 && <div className="mt-2"><GenreChips tags={info.tags} /></div>}
          </div>
          <div className="shrink-0 flex items-center gap-2">
          <button
            onClick={() => onEditSeries(group.name)}
            className="h-8 inline-flex items-center gap-1.5 px-3 rounded-lg text-sm border border-line text-ink-soft hover:text-ink hover:bg-sunken transition-colors"
          >
            <EditIcon size={14} />
            Edit seri
          </button>
          <button
            onClick={() => onAddNext(nextVolumePreset(group))}
            className="h-8 inline-flex items-center gap-1.5 px-3 rounded-lg text-sm font-medium border border-dashed border-line-strong text-ink-soft hover:text-accent hover:border-accent transition-colors"
          >
            <PlusIcon size={14} />
            Vol. {nextVol}
          </button>
          </div>
        </div>

        {info?.description && (
          <p className="text-sm text-ink-soft mt-3 whitespace-pre-line">{info.description}</p>
        )}
        {missing && info?.follow !== false && (
          <p className="text-sm text-accent mt-3">
            Belum punya: Vol. {formatVolume(missing.from)}
            {missing.to > missing.from ? `–${formatVolume(missing.to)}` : ""} sudah terbit
            {missing.inWishlist > 0 ? ` (${missing.inWishlist} ada di wishlist)` : ""}.
          </p>
        )}
        {info?.notes && (
          <p className="text-xs text-muted mt-2 whitespace-pre-line">Catatan: {info.notes}</p>
        )}

        <div className="flex items-center gap-3 mt-3">
          <div className="flex-1 h-1.5 bg-sunken rounded-full overflow-hidden">
            <div className="h-full bg-accent" style={{ width: `${pct}%` }} />
          </div>
          <span className="text-xs text-muted whitespace-nowrap">
            {finished}/{volumes.length} selesai{reading > 0 ? ` · ${reading} sedang dibaca` : ""}
          </span>
        </div>
      </div>

      {filterStatus !== "all" && (
        <p className="text-xs text-muted">
          Menampilkan {shown.length} dari {volumes.length} volume (filter: {statusFilterLabel[filterStatus]})
        </p>
      )}

      {shown.length > 0 ? (
        <div className="grid grid-cols-3 sm:grid-cols-4 md:grid-cols-5 gap-3">
          {shown.map((b) => (
            <BookGridCard key={b.id} book={b} onEdit={onEdit} />
          ))}
        </div>
      ) : (
        <p className="text-center py-12 text-muted text-sm">Tidak ada volume dengan status ini.</p>
      )}
    </div>
  );
}
