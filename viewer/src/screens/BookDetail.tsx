import { useState, type ReactNode } from "react";
import { type Library, KIND_LABEL, fmtIsbn, fmtVol, languageLabel, ownership, splitGenre } from "../data";
import { goBack, href } from "../router";
import { BackLink, Cover, Empty, OwnershipPill, StatusPill } from "../components/ui";

export function BookDetail({ lib, bookKey }: { lib: Library; bookKey: string }) {
  const book = lib.byKey.get(bookKey);
  const [copied, setCopied] = useState(false);
  const [more, setMore] = useState(false);

  if (!book) {
    return (
      <>
        <div className="px-4 pt-1">
          <BackLink label="Kembali" onClick={() => goBack(href.rak)} />
        </div>
        <Empty>Buku ini tidak ada di data terbaru.</Empty>
      </>
    );
  }

  const group = book.series ? lib.bySeries.get(book.series) : undefined;
  const genres = splitGenre(book.genre);
  const genreText = (genres.length ? genres : (group?.genres ?? [])).join(", ");
  const own = ownership(book);

  const copy = async () => {
    if (!book.isbn) return;
    try {
      await navigator.clipboard.writeText(book.isbn.replace(/[^0-9Xx]/g, ""));
      setCopied(true);
      setTimeout(() => setCopied(false), 1500);
    } catch {
      /* clipboard ditolak: biarkan */
    }
  };

  const rows: [string, ReactNode][] = [
    ["Penerbit", book.publisher],
    ["Tahun", book.year],
    ["Halaman", book.pages],
    ["Genre", genreText],
    ["Jenis", book.kind ? KIND_LABEL[book.kind] ?? book.kind : null],
    ["Bahasa", languageLabel(book.language)],
    ["Dipinjam oleh", own === "loaned" ? book.loaned_to || "—" : null],
    ["Nilai", book.rating ? "★".repeat(book.rating) + "☆".repeat(Math.max(0, 5 - book.rating)) : null],
  ];

  return (
    <>
      <div className="px-4 pt-1">
        <BackLink label={book.series ?? "Kembali"} onClick={() => goBack(book.series ? href.seri(book.series) : href.rak)} />
      </div>

      <div className="flex justify-center pt-1.5 pb-3.5">
        <Cover
          book={book}
          big
          className="h-[225px] w-[150px] rounded-[4px_6px_6px_4px] shadow-[0_6px_18px_rgb(0_0_0/0.2)]"
        />
      </div>

      <div className="px-5 text-center">
        <h1 className="font-display text-[19px] leading-snug font-bold">{book.title}</h1>
        <div className="mt-1 text-[12px] text-muted">
          {[book.series && (group ? <a key="s" href={href.seri(book.series)} className="text-ink-soft underline decoration-line-strong underline-offset-2">{book.series}</a> : book.series),
            book.volume != null ? `Vol. ${fmtVol(book.volume)}` : null,
            book.author]
            .filter(Boolean)
            .map((x, i) => (
              <span key={i}>
                {i > 0 && " · "}
                {x}
              </span>
            ))}
        </div>
      </div>

      <div className="mt-2.5 mb-3.5 flex justify-center gap-1.5">
        <StatusPill status={book.status} />
        <OwnershipPill book={book} />
      </div>

      {book.isbn ? (
        <div className="mx-4 rounded-[14px] border border-line bg-surface px-3.5 py-3">
          <small className="text-[11px] text-muted">ISBN — cocokkan dengan buku di toko</small>
          <div className="mt-0.5 flex items-center gap-2">
            <code className="font-sans text-[21px] font-bold tracking-[1px] whitespace-nowrap text-ink tabular-nums">
              {fmtIsbn(book.isbn)}
            </code>
            <button
              onClick={copy}
              className="ml-auto rounded-lg border border-line px-2 py-1 text-[11.5px] text-accent active:bg-sunken"
            >
              {copied ? "Tersalin" : "Salin"}
            </button>
          </div>
        </div>
      ) : (
        <div className="mx-4 rounded-[14px] border border-dashed border-line-strong px-3.5 py-3 text-[12px] text-muted">
          Belum ada ISBN. Bisa diisi di aplikasi Windows.
        </div>
      )}

      <div className="mx-4 mt-3 mb-3 overflow-hidden rounded-[14px] border border-line bg-surface">
        {rows
          .filter(([, v]) => v != null && v !== "")
          .map(([k, v]) => (
            <div key={k} className="flex justify-between gap-4 border-t border-line px-3.5 py-2.5 text-[12.5px] first:border-t-0">
              <span className="shrink-0 text-muted">{k}</span>
              <span className="text-right">{v}</span>
            </div>
          ))}
      </div>

      {(book.description || book.notes) && (
        <div className="mx-4 mb-5 rounded-[14px] border border-line bg-surface px-3.5 py-3 text-[12.5px] leading-relaxed">
          {book.description && (
            <p className={`whitespace-pre-line ${more ? "" : "line-clamp-5"}`} onClick={() => setMore(!more)}>
              {book.description}
            </p>
          )}
          {book.notes && (
            <p className={`whitespace-pre-line text-ink-soft ${book.description ? "mt-2 border-t border-line pt-2" : ""}`}>
              <span className="text-muted">Catatan: </span>
              {book.notes}
            </p>
          )}
        </div>
      )}
    </>
  );
}
