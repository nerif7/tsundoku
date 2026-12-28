import { useEffect, useRef, useState } from "react";
import { dismissIncomplete, incompleteDismissed } from "../lib/dataApi";
import { formatVolume, missingInfo } from "../lib/series";
import { errorMessage, useBookStore } from "../store/bookStore";

interface Props {
  /** Buka halaman seri di tampilan Seri. */
  onOpenSeries: (name: string) => void;
}

/**
 * Tanda kecil di header: "N seri belum lengkap" = seri yang diikuti dengan "terbit s/d volume"
 * lebih tinggi dari volume yang dimiliki (wishlist belum dihitung punya). Dihitung dari koleksi,
 * tanpa internet. Abaikan = sembunyikan sampai "terbit s/d volume" naik lagi.
 */
export function IncompleteNotice({ onOpenSeries }: Props) {
  const books = useBookStore((s) => s.books);
  const series = useBookStore((s) => s.series);
  const updateSeries = useBookStore((s) => s.updateSeries);
  const [dismissed, setDismissed] = useState<Map<number, number>>(new Map());
  const [open, setOpen] = useState(false);
  const [busy, setBusy] = useState<number | null>(null);
  const [error, setError] = useState("");
  const ref = useRef<HTMLDivElement>(null);

  useEffect(() => {
    incompleteDismissed().then((d) => setDismissed(new Map(d))).catch(() => {});
  }, []);

  useEffect(() => {
    if (!open) return;
    const close = (e: MouseEvent) => !ref.current?.contains(e.target as Node) && setOpen(false);
    const esc = (e: KeyboardEvent) => e.key === "Escape" && setOpen(false);
    document.addEventListener("mousedown", close);
    document.addEventListener("keydown", esc);
    return () => {
      document.removeEventListener("mousedown", close);
      document.removeEventListener("keydown", esc);
    };
  }, [open]);

  const items = series
    .filter((s) => s.id != null && s.follow !== false && s.latest_volume != null)
    .filter((s) => (dismissed.get(s.id!) ?? 0) < s.latest_volume!)
    .map((s) => ({
      info: s,
      missing: missingInfo(books.filter((b) => b.series?.toLowerCase() === s.name.toLowerCase()), s.latest_volume),
    }))
    .filter((x): x is { info: typeof x.info; missing: NonNullable<typeof x.missing> } => x.missing !== null)
    .sort((a, b) => a.info.name.localeCompare(b.info.name));

  if (items.length === 0) return null;

  async function ignore(id: number, upto: number) {
    setBusy(id);
    setError("");
    try {
      await dismissIncomplete(id, upto);
      setDismissed((d) => new Map(d).set(id, upto));
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(null);
    }
  }

  async function unfollow(info: (typeof items)[number]["info"]) {
    setBusy(info.id!);
    setError("");
    try {
      await updateSeries(info.id!, { ...info, follow: false });
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(null);
    }
  }

  return (
    <div className="relative" ref={ref}>
      <button
        onClick={() => setOpen((o) => !o)}
        aria-expanded={open}
        aria-haspopup="dialog"
        className="h-9 flex items-center gap-2 px-3 rounded-lg text-sm text-accent bg-accent-soft hover:opacity-90 transition-opacity"
      >
        <span className="w-1.5 h-1.5 rounded-full bg-accent" aria-hidden="true" />
        {items.length} seri belum lengkap
      </button>
      {open && (
        <div role="dialog" aria-label="Seri belum lengkap"
          className="absolute right-0 mt-2 w-96 bg-surface border border-line rounded-xl shadow-2xl z-40 py-2">
          <p className="px-4 pb-2 text-xs text-muted border-b border-line">
            Volume sudah terbit (menurut "terbit s/d volume") tapi belum kamu punya. Wishlist belum dihitung punya.
          </p>
          <ul className="max-h-80 overflow-y-auto divide-y divide-line">
            {items.map(({ info, missing }) => (
              <li key={info.id} className="px-4 py-2.5">
                <p className="text-sm text-ink truncate">{info.name}</p>
                <p className="text-xs text-muted">
                  Belum punya Vol. {formatVolume(missing.from)}
                  {missing.to > missing.from ? `–${formatVolume(missing.to)}` : ""}
                  {missing.inWishlist > 0 ? ` · ${missing.inWishlist} di wishlist` : ""}
                </p>
                <div className="mt-1.5 flex items-center gap-3 text-xs">
                  <button onClick={() => { setOpen(false); onOpenSeries(info.name); }} className="text-accent hover:underline">
                    Lihat
                  </button>
                  <button onClick={() => ignore(info.id!, info.latest_volume!)} disabled={busy !== null}
                    title="Sembunyikan sampai ada volume baru"
                    className="text-ink-soft hover:text-ink disabled:opacity-60">
                    Abaikan
                  </button>
                  <button onClick={() => unfollow(info)} disabled={busy !== null}
                    title='Matikan "Diikuti": peringatan "Belum punya" untuk seri ini juga hilang'
                    className="text-muted hover:text-ink disabled:opacity-60">
                    Berhenti mengikuti
                  </button>
                </div>
              </li>
            ))}
          </ul>
          {error && <p className="px-4 pt-2 text-xs text-danger">{error}</p>}
        </div>
      )}
    </div>
  );
}
