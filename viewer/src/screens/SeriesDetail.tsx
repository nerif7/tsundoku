import { useState } from "react";
import { type Library, KIND_LABEL, SERIES_STATUS_LABEL, fmtVol, ownership } from "../data";
import { goBack, href } from "../router";
import { BackLink, Chip, Cover, Empty, Icon } from "../components/ui";

export function SeriesDetail({ lib, name }: { lib: Library; name: string }) {
  const s = lib.bySeries.get(name);
  const [more, setMore] = useState(false);
  if (!s) {
    return (
      <>
        <Top />
        <Empty>Seri "{name}" tidak ada di data terbaru.</Empty>
      </>
    );
  }

  const info = s.info;
  const latest = info?.latest_volume ?? null;
  const sold = new Set(s.books.filter((b) => ownership(b) === "sold").map((b) => b.volume));
  const alert = s.missing.filter((v) => !sold.has(v));
  const listed = new Set(s.books.map((b) => b.volume));
  const placeholders = s.missing.filter((v) => !listed.has(v));
  const kind = info?.kind ?? s.books.find((b) => b.kind)?.kind;
  const statusLabel = info?.status ? SERIES_STATUS_LABEL[info.status] : "";
  const publisher = s.books.find((b) => b.publisher)?.publisher;

  const facts = [
    `Punya ${s.shelf.length}`,
    latest ? `terbit s/d Vol. ${fmtVol(latest)}` : null,
    `${s.finished}/${s.shelf.length} selesai`,
  ]
    .filter(Boolean)
    .join(" · ");

  return (
    <>
      <Top />
      <div className="px-4 pt-1 pb-3">
        <h1 className="font-display text-[21px] leading-tight font-bold">{s.name}</h1>
        {info?.original_title && <div className="mt-0.5 text-[12px] text-muted">{info.original_title}</div>}
        <div className="mt-1 text-[11.5px] text-muted">{[s.author, publisher].filter(Boolean).join(" · ")}</div>
        <div className="mt-2 flex flex-wrap gap-1.5">
          {s.genres.map((g) => (
            <Chip key={g}>{g}</Chip>
          ))}
          {kind && KIND_LABEL[kind] && <Chip>{KIND_LABEL[kind]}</Chip>}
          {statusLabel && <Chip>{statusLabel}</Chip>}
          {!s.follow && <Chip>Tidak diikuti</Chip>}
        </div>
        <div className="mt-2 text-[11.5px] text-muted">{facts}</div>
      </div>

      {s.follow && alert.length > 0 && (
        <div className="mx-4 mb-3 flex gap-2 rounded-xl bg-accent-soft px-3 py-2.5 text-[12.5px] leading-snug text-accent">
          <Icon.bell className="mt-0.5 h-4 w-4 shrink-0" />
          <div>
            <b className="font-bold">Belum punya: Vol. {alert.join(", ")}</b>
            <br />
            {latest ? "Sudah terbit di Indonesia, belum ada di koleksi." : "Ada celah di antara volume yang kamu punya."}
          </div>
        </div>
      )}

      <div className="grid grid-cols-3 gap-x-2.5 gap-y-3 px-4 pb-4">
        {s.books.map((b) => {
          const k = lib.keyOf(b);
          const own = ownership(b);
          const right =
            own === "wishlist" ? "Wishlist" : own === "sold" ? "Dilepas" : own === "loaned" ? "Dipinjam" :
            b.status === "finished" ? "Selesai" : b.status === "reading" ? "Dibaca" : "Belum";
          return (
            <a key={k} href={href.buku(k)} className="min-w-0">
              <Cover book={b} className="aspect-[2/3] w-full" />
              <div className="mt-1 flex justify-between gap-1 text-[11px] text-muted">
                <b className="font-medium text-ink">{b.volume != null ? `Vol. ${fmtVol(b.volume)}` : "—"}</b>
                <span className="truncate">{right}</span>
              </div>
            </a>
          );
        })}
        {s.follow &&
          placeholders.map((v) => (
            <div key={`m${v}`} className="min-w-0">
              <div className="flex aspect-[2/3] w-full flex-col items-center justify-center rounded-[3px] border-[1.5px] border-dashed border-accent bg-accent-soft text-center text-[11px] leading-tight text-accent">
                <b className="text-sm">Vol. {v}</b>
                {latest && v <= latest ? "sudah terbit" : "belum punya"}
              </div>
              <div className="mt-1 text-[11px] text-muted">Belum punya</div>
            </div>
          ))}
      </div>

      {(info?.description || info?.notes) && (
        <div className="mx-4 mb-5 rounded-[14px] border border-line bg-surface px-3.5 py-3 text-[12.5px] leading-relaxed">
          {info?.description && (
            <p className={`whitespace-pre-line ${more ? "" : "line-clamp-4"}`} onClick={() => setMore(!more)}>
              {info.description}
            </p>
          )}
          {info?.notes && (
            <p className="mt-2 border-t border-line pt-2 whitespace-pre-line text-ink-soft">
              <span className="text-muted">Catatan: </span>
              {info.notes}
            </p>
          )}
        </div>
      )}
    </>
  );
}

function Top() {
  return (
    <div className="px-4 pt-1">
      <BackLink label="Kembali" onClick={() => goBack(href.rak)} />
    </div>
  );
}
