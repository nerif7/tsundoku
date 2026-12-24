import { useState } from "react";
import { type Book, type Library, ownership } from "../data";
import { href } from "../router";
import { BookRow, Cover, Empty } from "../components/ui";

type AllFilter = "semua" | "unread" | "reading" | "finished" | "loaned" | "sold";

/** Semua buku dalam satu daftar, urut seri lalu volume. */
export function AllBooks({ lib }: { lib: Library }) {
  const [filter, setFilter] = useState<AllFilter>("semua");
  const active = (b: Book) => ownership(b) === "owned" || ownership(b) === "loaned";
  const tests: Record<AllFilter, (b: Book) => boolean> = {
    semua: active,
    unread: (b) => active(b) && b.status === "unread",
    reading: (b) => active(b) && b.status === "reading",
    finished: (b) => active(b) && b.status === "finished",
    loaned: (b) => ownership(b) === "loaned",
    sold: (b) => ownership(b) === "sold",
  };
  const chips: [AllFilter, string][] = [
    ["semua", "Semua"],
    ["unread", "Belum dibaca"],
    ["reading", "Sedang"],
    ["finished", "Selesai"],
    ["loaned", "Dipinjamkan"],
    ["sold", "Dilepas"],
  ];
  const counts = Object.fromEntries(chips.map(([id]) => [id, lib.books.filter(tests[id]).length])) as Record<AllFilter, number>;
  const list = lib.books.filter(tests[filter]);

  return (
    <>
      <div className="no-scrollbar flex gap-1.5 overflow-x-auto px-4 pt-2.5">
        {chips
          .filter(([id]) => id === "semua" || id === filter || counts[id] > 0)
          .map(([id, label]) => (
            <button
              key={id}
              onClick={() => setFilter(id)}
              className={`flex h-[30px] shrink-0 items-center gap-1 rounded-full border px-3 text-[12.5px] ${
                filter === id ? "border-ink bg-ink text-paper" : "border-line text-ink-soft"
              }`}
            >
              {label}
              <small className="text-[11px] opacity-75">{counts[id]}</small>
            </button>
          ))}
      </div>
      <div className="pt-1.5">
        {list.length === 0 ? (
          <Empty>Tidak ada buku untuk pilihan ini.</Empty>
        ) : (
          list.map((b) => <BookRow key={lib.keyOf(b)} book={b} bookKey={lib.keyOf(b)} />)
        )}
      </div>
    </>
  );
}

/** Wishlist + volume yang sudah terbit tapi belum dimiliki: daftar belanja di toko. */
export function Wishlist({ lib }: { lib: Library }) {
  const wanted = lib.books.filter((b) => ownership(b) === "wishlist");
  const gaps = lib.series
    .filter((s) => s.follow)
    .map((s) => {
      const has = new Set(s.books.filter((b) => ownership(b) !== "sold").map((b) => b.volume));
      return { s, vols: s.missing.filter((v) => !has.has(v)) };
    })
    .filter((x) => x.vols.length > 0);

  if (wanted.length === 0 && gaps.length === 0) {
    return (
      <Empty>
        Wishlist kosong.
        <br />
        Tandai buku sebagai "Wishlist" atau isi "terbit s/d volume" di seri lewat aplikasi Windows.
      </Empty>
    );
  }

  return (
    <>
      {gaps.length > 0 && (
        <>
          <h2 className="px-4 pt-3.5 font-display text-sm font-bold text-ink-soft">Belum punya</h2>
          <div className="px-4 pb-1 text-[11.5px] text-muted">Volume yang sudah terbit atau terlewat di seri yang kamu ikuti.</div>
          {gaps.map(({ s, vols }) => {
            const last = s.shelf[s.shelf.length - 1] ?? s.books[0];
            return (
              <a key={s.name} href={href.seri(s.name)} className="flex items-center gap-3 px-4 py-2.5 active:bg-sunken">
                <Cover book={last} className="h-[60px] w-10" />
                <div className="min-w-0 flex-1">
                  <div className="truncate text-[13.5px] font-medium">{s.name}</div>
                  <div className="text-[12px] font-medium text-accent">Vol. {vols.join(", ")}</div>
                </div>
                <span className="text-lg text-muted">›</span>
              </a>
            );
          })}
        </>
      )}
      {wanted.length > 0 && (
        <>
          <h2 className="px-4 pt-4 font-display text-sm font-bold text-ink-soft">Wishlist</h2>
          {wanted.map((b) => (
            <BookRow key={lib.keyOf(b)} book={b} bookKey={lib.keyOf(b)} />
          ))}
        </>
      )}
    </>
  );
}

/** Hasil pencarian dari kotak cari di atas. */
export function Results({ lib, books }: { lib: Library; books: Book[] }) {
  if (books.length === 0) return <Empty>Tidak ada yang cocok.</Empty>;
  return (
    <>
      <div className="px-4 pt-2.5 pb-0.5 text-[11.5px] text-muted">{books.length} buku ditemukan</div>
      {books.map((b) => (
        <BookRow key={lib.keyOf(b)} book={b} bookKey={lib.keyOf(b)} />
      ))}
    </>
  );
}
