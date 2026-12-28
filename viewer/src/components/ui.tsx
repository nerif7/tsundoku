import { useState, type ReactNode } from "react";
import { type Book, fmtVol, ownership, STATUS_LABEL, OWNERSHIP_LABEL } from "../data";
import { href } from "../router";

// ------------------------------------------------------------------ sampul

const PLACEHOLDER = ["bg-cover-1", "bg-cover-2", "bg-cover-3", "bg-cover-4"];

function placeholderColor(seed: string) {
  let h = 0;
  for (const ch of seed) h = (h * 31 + ch.charCodeAt(0)) | 0;
  return PLACEHOLDER[Math.abs(h) % PLACEHOLDER.length];
}

/**
 * Sampul buku: file di R2 (kecil di rak, asli di detail) → link asli → sampul pengganti.
 * Pita kuning = sedang dibaca, garis hijau bawah = selesai, garis putus = wishlist.
 */
export function Cover({ book, className = "", big = false }: { book: Book; className?: string; big?: boolean }) {
  // Rak & daftar: sampul kecil dulu (hemat data); detail buku: ukuran asli.
  const sources = [
    book.cover_file && !big ? `/api/thumbs/${book.cover_file}` : null,
    book.cover_file ? `/api/covers/${book.cover_file}` : null,
    book.cover_url && /^https?:\/\//.test(book.cover_url) ? book.cover_url : null,
  ].filter((x): x is string => !!x);
  const [index, setIndex] = useState(0);
  const src = sources[index];
  const own = ownership(book);

  return (
    <div
      className={`relative shrink-0 overflow-hidden rounded-[2px_3px_3px_2px] shadow-[0_1px_2px_rgb(0_0_0/0.2)] ${
        own === "wishlist" ? "opacity-45 outline-[1.5px] outline-dashed -outline-offset-[1.5px] outline-muted" : ""
      } ${own === "sold" ? "opacity-40 grayscale" : ""} ${className}`}
    >
      {src ? (
        <img
          src={src}
          alt=""
          loading="lazy"
          decoding="async"
          referrerPolicy="no-referrer"
          onError={() => setIndex((i) => i + 1)}
          className="block h-full w-full object-cover"
        />
      ) : (
        <div
          className={`flex h-full w-full items-center justify-center p-1 text-center font-display font-bold text-white/90 ${placeholderColor(
            book.series || book.title,
          )} ${big ? "text-2xl" : "text-base"}`}
        >
          {book.volume != null ? fmtVol(book.volume) : big ? book.title : book.title.slice(0, 1)}
        </div>
      )}
      {book.status === "reading" && (
        <i className={`ribbon absolute top-0 bg-ribbon ${big ? "right-4 h-8 w-4" : "right-[5px] h-3.5 w-[7px]"}`} />
      )}
      {book.status === "finished" && <i className={`absolute inset-x-0 bottom-0 bg-success ${big ? "h-1.5" : "h-[3px]"}`} />}
    </div>
  );
}

// ------------------------------------------------------------------ label kecil

export function StatusPill({ status }: { status: string }) {
  const tone =
    status === "finished"
      ? "bg-success-soft text-success"
      : status === "reading"
        ? "bg-info-soft text-info"
        : "bg-sunken text-muted";
  return <Pill className={tone}>{STATUS_LABEL[status] ?? status}</Pill>;
}

export function OwnershipPill({ book }: { book: Book }) {
  const own = ownership(book);
  const tone = own === "wishlist" ? "bg-accent-soft text-accent" : own === "loaned" ? "bg-warn-soft text-warn" : "bg-sunken text-muted";
  return <Pill className={tone}>{OWNERSHIP_LABEL[own] ?? own}</Pill>;
}

export function Pill({ children, className = "" }: { children: ReactNode; className?: string }) {
  return (
    <span className={`inline-flex h-[22px] items-center rounded-full px-2.5 text-[11px] font-medium whitespace-nowrap ${className}`}>
      {children}
    </span>
  );
}

export function Chip({ children }: { children: ReactNode }) {
  return (
    <span className="inline-flex h-[22px] items-center rounded-full border border-line px-2.5 text-[11px] text-ink-soft">
      {children}
    </span>
  );
}

// ------------------------------------------------------------------ baris buku

export function BookRow({ book, bookKey, showSeries = true }: { book: Book; bookKey: string; showSeries?: boolean }) {
  const own = ownership(book);
  const sub = [
    showSeries && book.series && !book.title.toLowerCase().includes(book.series.toLowerCase()) ? book.series : null,
    book.volume != null ? `Vol. ${fmtVol(book.volume)}` : null,
    book.author,
  ]
    .filter(Boolean)
    .join(" · ");
  return (
    <a href={href.buku(bookKey)} className="flex items-center gap-3 px-4 py-2.5 active:bg-sunken">
      <Cover book={book} className="h-[60px] w-10" />
      <div className="min-w-0 flex-1">
        <div className="truncate text-[13.5px] font-medium">{book.title}</div>
        {sub && <div className="truncate text-[11.5px] text-muted">{sub}</div>}
        <div className="mt-1 flex gap-1.5">
          <StatusPill status={book.status} />
          {own !== "owned" && <OwnershipPill book={book} />}
        </div>
      </div>
      <span className="text-lg text-muted">›</span>
    </a>
  );
}

// ------------------------------------------------------------------ ikon

const stroke = { fill: "none", stroke: "currentColor", strokeWidth: 1.8, strokeLinecap: "round", strokeLinejoin: "round" } as const;

export const Icon = {
  shelf: (p: { className?: string }) => (
    <svg viewBox="0 0 24 24" {...stroke} {...p}>
      <path d="M4 4v16M9 4v16M14 5l4 15M3 20h18" />
    </svg>
  ),
  list: (p: { className?: string }) => (
    <svg viewBox="0 0 24 24" {...stroke} {...p}>
      <path d="M8 6h13M8 12h13M8 18h13M3.5 6h.01M3.5 12h.01M3.5 18h.01" />
    </svg>
  ),
  heart: (p: { className?: string }) => (
    <svg viewBox="0 0 24 24" {...stroke} {...p}>
      <path d="M12 20s-7-4.4-7-10a4 4 0 0 1 7-2.6A4 4 0 0 1 19 10c0 5.6-7 10-7 10z" />
    </svg>
  ),
  search: (p: { className?: string }) => (
    <svg viewBox="0 0 24 24" {...stroke} strokeWidth={2} {...p}>
      <circle cx="11" cy="11" r="7" />
      <path d="M20 20l-3.5-3.5" />
    </svg>
  ),
  bell: (p: { className?: string }) => (
    <svg viewBox="0 0 24 24" {...stroke} strokeWidth={2} {...p}>
      <path d="M6 16V11a6 6 0 1 1 12 0v5l1.5 2h-15zM10 20.5a2 2 0 0 0 4 0" />
    </svg>
  ),
  refresh: (p: { className?: string }) => (
    <svg viewBox="0 0 24 24" {...stroke} strokeWidth={2} {...p}>
      <path d="M20 11a8 8 0 1 0-2.3 5.7M20 4v7h-7" />
    </svg>
  ),
  x: (p: { className?: string }) => (
    <svg viewBox="0 0 24 24" {...stroke} strokeWidth={2} {...p}>
      <path d="M6 6l12 12M18 6L6 18" />
    </svg>
  ),
};

// ------------------------------------------------------------------ bilah bawah

export function BottomNav({ active }: { active: "rak" | "semua" | "wishlist" }) {
  const items = [
    { id: "rak", label: "Rak", icon: Icon.shelf, to: href.rak },
    { id: "semua", label: "Semua buku", icon: Icon.list, to: href.semua },
    { id: "wishlist", label: "Wishlist", icon: Icon.heart, to: href.wishlist },
  ] as const;
  return (
    <nav className="pb-safe fixed inset-x-0 bottom-0 z-20 border-t border-line bg-surface">
      <div className="mx-auto flex h-[58px] max-w-xl items-center justify-around">
        {items.map(({ id, label, icon: I, to }) => (
          <a
            key={id}
            href={to}
            onClick={(e) => {
              // Tab yang sama diketuk lagi: kembali ke atas.
              if (id === active) {
                e.preventDefault();
                window.scrollTo({ top: 0, behavior: "smooth" });
              }
            }}
            className={`flex min-w-20 flex-col items-center gap-0.5 text-[10.5px] ${
              id === active ? "font-medium text-accent" : "text-muted"
            }`}
          >
            <I className="h-5 w-5" />
            {label}
          </a>
        ))}
      </div>
    </nav>
  );
}

export function BackLink({ label, onClick }: { label: string; onClick: () => void }) {
  return (
    <button onClick={onClick} className="flex items-center gap-1 py-1 text-[13px] text-accent">
      <span className="text-lg leading-none">‹</span>
      {label}
    </button>
  );
}

export function Empty({ children }: { children: ReactNode }) {
  return <div className="px-8 py-16 text-center text-[13px] leading-relaxed text-muted">{children}</div>;
}
