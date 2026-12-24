import type { ReactNode } from "react";
import { kindLabel, splitGenre, type BookKind, type ReadStatus, type SortKey } from "../types";
import { hasExtraFilters, useBookStore, type OwnershipFilter } from "../store/bookStore";

const ownershipOptions: { value: OwnershipFilter; label: string }[] = [
  { value: "active", label: "Koleksi" },
  { value: "owned", label: "Dimiliki" },
  { value: "wishlist", label: "Wishlist" },
  { value: "loaned", label: "Dipinjamkan" },
  { value: "sold", label: "Dijual" },
  { value: "all", label: "Semua + dijual" },
];

const statusOptions: { value: ReadStatus | "all"; label: string }[] = [
  { value: "all",      label: "Semua" },
  { value: "unread",   label: "Belum Dibaca" },
  { value: "reading",  label: "Sedang Dibaca" },
  { value: "finished", label: "Selesai" },
];

const sortOptions: { value: SortKey; label: string }[] = [
  { value: "created_at", label: "Tanggal Ditambah" },
  { value: "title",      label: "Judul" },
  { value: "author",     label: "Penulis" },
  { value: "rating",     label: "Rating" },
  { value: "series",     label: "Seri & Volume" },
];

export type ViewMode = "list" | "grid" | "series";

interface Props {
  onAdd: () => void;
  viewMode: ViewMode;
  onViewChange: (v: ViewMode) => void;
}

const svg = {
  width: 16, height: 16, viewBox: "0 0 24 24", fill: "none", stroke: "currentColor",
  strokeWidth: 2, strokeLinecap: "round" as const, strokeLinejoin: "round" as const, "aria-hidden": true,
};

const viewButtons: { value: ViewMode; title: string; icon: ReactNode }[] = [
  {
    value: "list", title: "Tampilan list",
    icon: <svg {...svg}><path d="M8 6h13M8 12h13M8 18h13M3 6h.01M3 12h.01M3 18h.01" /></svg>,
  },
  {
    value: "grid", title: "Tampilan grid",
    icon: (
      <svg {...svg}>
        <rect x="3" y="3" width="7" height="7" rx="1" /><rect x="14" y="3" width="7" height="7" rx="1" />
        <rect x="3" y="14" width="7" height="7" rx="1" /><rect x="14" y="14" width="7" height="7" rx="1" />
      </svg>
    ),
  },
  {
    value: "series", title: "Tampilan per seri",
    icon: <svg {...svg}><path d="M12 3l9 5-9 5-9-5 9-5zM3 13l9 5 9-5" /></svg>,
  },
];

export function Toolbar({ onAdd, viewMode, onViewChange }: Props) {
  const {
    search, filterStatus, setSearch, setFilterStatus,
    sortBy, sortDirection, setSortBy, toggleSortDirection,
    books, tags, filterKind, filterGenre, filterOwnership, setFilterKind, setFilterGenre, setFilterOwnership,
  } = useBookStore();
  const extra = hasExtraFilters({ filterKind, filterGenre, filterOwnership });

  // Filter tambahan hanya tampil kalau ada gunanya (mis. koleksi berisi lebih dari satu jenis).
  const kinds = [...new Set(books.map((b) => b.kind ?? "light_novel"))];
  const usedGenres = tags.filter((t) => books.some((b) => splitGenre(b.genre).some((g) => g.toLowerCase() === t.toLowerCase())));
  const showKind = kinds.length > 1 || filterKind !== "all";
  const showGenre = usedGenres.length > 0 || !!filterGenre;
  const showOwnership = books.some((b) => (b.ownership ?? "owned") !== "owned") || filterOwnership !== "active";
  const sel = (active: boolean) =>
    `h-8 max-w-40 text-[13px] px-1.5 border rounded-lg focus:outline-none focus:ring-2 focus:ring-accent cursor-pointer ${
      active ? "bg-ink text-surface border-ink" : "bg-sunken text-ink border-line"
    }`;

  return (
    <section aria-label="Cari dan filter" className="bg-surface border border-line rounded-lg p-3 mb-6 space-y-3">
      {/* Baris 1: cari + tambah */}
      <div className="flex gap-3">
        <label className="flex-1 min-w-0 flex items-center gap-2 h-10 px-3 bg-sunken border border-line rounded-lg text-muted focus-within:ring-2 focus-within:ring-accent focus-within:border-transparent">
          <svg {...svg}><circle cx="11" cy="11" r="7" /><path d="M20 20l-3.5-3.5" /></svg>
          <span className="sr-only">Cari</span>
          <input
            type="search"
            placeholder="Cari judul, seri, penulis, genre…"
            className="flex-1 min-w-0 bg-transparent text-sm text-ink placeholder-muted focus:outline-none"
            value={search}
            onChange={(e) => setSearch(e.target.value)}
          />
        </label>
        <button
          onClick={onAdd}
          className="shrink-0 h-10 flex items-center gap-2 px-4 bg-accent text-on-accent rounded-lg text-sm font-medium hover:bg-accent-hover transition-colors"
        >
          <svg {...svg} strokeWidth={2.4}><path d="M12 5v14M5 12h14" /></svg>
          Tambah Buku
        </button>
      </div>

      {/* Baris 2: filter status | urutkan + tampilan */}
      <div className="flex flex-wrap items-center gap-x-3 gap-y-2">
        <div role="group" aria-label="Filter status" className="flex flex-wrap gap-1.5">
          {statusOptions.map((opt) => {
            const active = filterStatus === opt.value;
            return (
              <button
                key={opt.value}
                onClick={() => setFilterStatus(opt.value)}
                aria-pressed={active}
                className={`h-8 px-3 rounded-lg border text-[13px] font-medium transition-colors ${
                  active
                    ? "bg-ink text-surface border-ink"
                    : "bg-transparent text-ink-soft border-line hover:border-line-strong hover:text-ink"
                }`}
              >
                {opt.label}
              </button>
            );
          })}
        </div>

        {(showKind || showGenre || showOwnership) && (
          <div role="group" aria-label="Filter lain" className="flex flex-wrap items-center gap-1.5">
            {showGenre && (
              <select aria-label="Filter genre" value={filterGenre ?? ""} className={sel(!!filterGenre)}
                onChange={(e) => setFilterGenre(e.target.value || null)}>
                <option value="">Genre</option>
                {usedGenres.map((g) => <option key={g} value={g}>{g}</option>)}
              </select>
            )}
            {showKind && (
              <select aria-label="Filter jenis" value={filterKind} className={sel(filterKind !== "all")}
                onChange={(e) => setFilterKind(e.target.value as BookKind | "all")}>
                <option value="all">Jenis</option>
                {(Object.keys(kindLabel) as BookKind[]).map((k) => <option key={k} value={k}>{kindLabel[k]}</option>)}
              </select>
            )}
            {showOwnership && (
              <select aria-label="Filter kepemilikan" title="Koleksi = semua kecuali yang sudah dijual" value={filterOwnership} className={sel(filterOwnership !== "active")}
                onChange={(e) => setFilterOwnership(e.target.value as OwnershipFilter)}>
                {ownershipOptions.map((o) => <option key={o.value} value={o.value}>{o.label}</option>)}
              </select>
            )}
            {extra && (
              <button onClick={() => { setFilterGenre(null); setFilterKind("all"); setFilterOwnership("active"); }}
                title="Hapus filter genre, jenis, dan kepemilikan" aria-label="Hapus filter"
                className="w-8 h-8 flex items-center justify-center rounded-lg text-muted hover:text-ink hover:bg-sunken">
                <svg {...svg} width={14} height={14}><path d="M18 6L6 18M6 6l12 12" /></svg>
              </button>
            )}
          </div>
        )}

        <div className="ml-auto flex items-center gap-2">
          <label className="flex items-center gap-2 text-[13px] text-muted">
            <span className="sr-only">Urutkan</span>
            <select
              value={sortBy}
              onChange={(e) => setSortBy(e.target.value as SortKey)}
              title="Urutkan"
              className="h-8 bg-sunken text-ink text-[13px] px-2 border border-line rounded-lg focus:outline-none focus:ring-2 focus:ring-accent cursor-pointer"
            >
              {sortOptions.map((opt) => (
                <option key={opt.value} value={opt.value}>
                  {opt.label}
                </option>
              ))}
            </select>
          </label>
          <button
            onClick={toggleSortDirection}
            aria-label={sortDirection === "asc" ? "Urutan naik (klik untuk turun)" : "Urutan turun (klik untuk naik)"}
            title={sortDirection === "asc" ? "Naik" : "Turun"}
            className="w-8 h-8 flex items-center justify-center rounded-lg border border-line bg-sunken text-ink-soft hover:bg-sunken-hover hover:text-ink transition-colors"
          >
            {sortDirection === "asc" ? (
              <svg {...svg}><path d="M12 19V5M6 11l6-6 6 6" /></svg>
            ) : (
              <svg {...svg}><path d="M12 5v14M6 13l6 6 6-6" /></svg>
            )}
          </button>

          <div role="group" aria-label="Tampilan" className="flex gap-0.5 p-0.5 bg-sunken border border-line rounded-lg">
            {viewButtons.map((v) => {
              const active = viewMode === v.value;
              return (
                <button
                  key={v.value}
                  onClick={() => onViewChange(v.value)}
                  title={v.title}
                  aria-label={v.title}
                  aria-pressed={active}
                  className={`w-8 h-7 flex items-center justify-center rounded-md transition-colors ${
                    active ? "bg-surface text-accent shadow-sm" : "text-muted hover:text-ink"
                  }`}
                >
                  {v.icon}
                </button>
              );
            })}
          </div>
        </div>
      </div>
    </section>
  );
}
