import { useState } from "react";
import { type Book, type Library, type SeriesGroup, fmtVol, onShelf } from "../data";
import { href } from "../router";
import { Cover, Empty } from "../components/ui";

type Filter = "semua" | "unread" | "reading";

/** Layar Rak: satu rak kecil per seri, lalu buku tanpa seri. */
export function Shelf({ lib }: { lib: Library }) {
  const [filter, setFilter] = useState<Filter>(() => (sessionStorageGet("rak.filter") as Filter) || "semua");
  const choose = (f: Filter) => {
    setFilter(f);
    sessionStorageSet("rak.filter", f);
  };

  const shelfBooks = lib.books.filter(onShelf);
  const count = (s: string) => shelfBooks.filter((b) => b.status === s).length;
  const match = (b: Book) => filter === "semua" || b.status === filter;

  const series = lib.series.filter((s) => s.shelf.some(match) || (filter === "semua" && s.books.length > 0));
  const standalone = lib.standalone.filter((b) => onShelf(b) && match(b));
  const finished = count("finished");

  const tabs: [Filter, string, number | null][] = [
    ["semua", "Semua", null],
    ["unread", "Belum dibaca", count("unread")],
    ["reading", "Sedang", count("reading")],
  ];

  return (
    <>
      <div className="no-scrollbar flex gap-1.5 overflow-x-auto px-4 pt-2.5">
        {tabs.map(([id, label, n]) => (
          <button
            key={id}
            onClick={() => choose(id)}
            className={`flex h-[30px] shrink-0 items-center gap-1 rounded-full border px-3 text-[12.5px] ${
              filter === id ? "border-ink bg-ink text-paper" : "border-line text-ink-soft"
            }`}
          >
            {label}
            {n != null && <small className="text-[11px] opacity-75">{n}</small>}
          </button>
        ))}
      </div>

      <div className="px-4 pt-2.5 pb-0.5 text-[11.5px] text-muted">
        {shelfBooks.length} buku · {lib.series.length} seri · {finished} selesai
      </div>

      {series.length === 0 && standalone.length === 0 && <Empty>Tidak ada buku untuk pilihan ini.</Empty>}

      {series.map((s) => (
        <SeriesCard key={s.name} group={s} books={filter === "semua" ? s.books : s.shelf.filter(match)} />
      ))}

      {standalone.length > 0 && (
        <>
          <h2 className="px-4 pt-3.5 font-display text-sm font-bold text-ink-soft">Tanpa seri</h2>
          <div className="mx-3 my-2.5 rounded-[14px] border border-line bg-surface p-3">
            <div className="no-scrollbar flex gap-1.5 overflow-x-auto border-b-[3px] border-shelf pb-1.5">
              {standalone.map((b) => (
                <a key={lib.keyOf(b)} href={href.buku(lib.keyOf(b))}>
                  <Cover book={b} className="h-[69px] w-[46px]" />
                </a>
              ))}
            </div>
            <div className="mt-1.5 text-[11.5px] leading-snug text-muted">{standalone.map((b) => b.title).join(" · ")}</div>
          </div>
        </>
      )}
    </>
  );
}

function SeriesCard({ group: s, books }: { group: SeriesGroup; books: Book[] }) {
  const shown = books.filter((b) => b.ownership !== "sold");
  const listed = new Set(s.books.map((b) => b.volume));
  const notListed = s.missing.filter((v) => !listed.has(v));
  const progress = s.shelf.length ? Math.round((s.finished / s.shelf.length) * 100) : 0;
  const meta = [s.author, `${s.shelf.length} volume`, s.genres.slice(0, 3).join(", ")].filter(Boolean).join(" · ");

  return (
    <a href={href.seri(s.name)} className="mx-3 my-2.5 block rounded-[14px] border border-line bg-surface px-3 pt-3 pb-2.5 active:bg-sunken">
      <div className="flex items-start gap-2">
        <div className="min-w-0">
          <h3 className="font-display text-[15px] leading-snug font-bold">{s.name}</h3>
          <div className="mt-0.5 text-[11.5px] text-muted">{meta}</div>
        </div>
        <span className="ml-auto text-lg leading-none text-muted">›</span>
      </div>
      <div className="my-2 h-[3px] overflow-hidden rounded-sm bg-sunken">
        <i className="block h-full bg-accent" style={{ width: `${progress}%` }} />
      </div>
      <div className="no-scrollbar flex gap-1.5 overflow-x-auto border-b-[3px] border-shelf pb-1.5">
        {shown.map((b, i) => (
          <Cover key={i} book={b} className="h-[69px] w-[46px]" />
        ))}
        {s.follow && notListed.length > 0 && (
          <div className="flex h-[69px] w-[46px] shrink-0 flex-col items-center justify-center rounded-[3px] border-[1.5px] border-dashed border-accent bg-accent-soft text-center text-[9.5px] leading-tight text-accent">
            <b className="text-xs">Vol. {notListed.length > 1 ? `${notListed[0]}+` : notListed[0]}</b>
            {notListed.length > 1 ? `${notListed.length} belum` : "belum punya"}
          </div>
        )}
        {notListed.length === 0 && s.nextGuess != null && (
          <div className="flex h-[69px] w-[46px] shrink-0 flex-col items-center justify-center rounded-[3px] border-[1.5px] border-dashed border-line-strong text-center text-[9.5px] leading-tight text-muted">
            <b className="text-xs">Vol. {fmtVol(s.nextGuess)}</b>berikut
          </div>
        )}
      </div>
    </a>
  );
}

function sessionStorageGet(k: string) {
  try {
    return sessionStorage.getItem(k);
  } catch {
    return null;
  }
}
function sessionStorageSet(k: string, v: string) {
  try {
    sessionStorage.setItem(k, v);
  } catch {
    /* tidak apa-apa */
  }
}
