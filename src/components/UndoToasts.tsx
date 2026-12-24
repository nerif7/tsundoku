import { useEffect, useState } from "react";
import { UNDO_MS, useBookStore } from "../store/bookStore";
import { TrashIcon } from "./icons";

/**
 * Notifikasi "… dihapus · Batalkan" di kiri bawah, satu per buku, ditumpuk.
 * Database baru diubah setelah hitungan mundur habis.
 */
export function UndoToasts() {
  const { pendingDeletes, undoDelete } = useBookStore();
  const [now, setNow] = useState(() => Date.now());

  useEffect(() => {
    if (pendingDeletes.length === 0) return;
    const t = setInterval(() => setNow(Date.now()), 250);
    return () => clearInterval(t);
  }, [pendingDeletes.length]);

  if (pendingDeletes.length === 0) return null;

  return (
    <div className="fixed bottom-4 left-4 z-50 flex flex-col gap-2 w-80" aria-live="polite">
      {pendingDeletes.map(({ book, at }) => {
        const left = Math.max(0, UNDO_MS - (now - at));
        return (
          <div key={book.id} role="status"
            className="relative overflow-hidden flex items-center gap-3 bg-surface border border-line-strong rounded-lg pl-3 pr-2 py-2 shadow-2xl text-sm">
            <TrashIcon size={14} className="shrink-0 text-muted" />
            <span className="flex-1 min-w-0 truncate text-ink">
              <span className="font-medium">“{book.title}”</span> dihapus
            </span>
            {left > 0 ? (
              <button onClick={() => undoDelete(book.id!)}
                className="shrink-0 h-8 px-3 rounded-md text-sm font-semibold text-accent hover:bg-accent-soft transition-colors">
                Batalkan ({Math.ceil(left / 1000)})
              </button>
            ) : (
              <span className="shrink-0 h-8 px-3 flex items-center text-xs text-muted">Menghapus…</span>
            )}
            <span aria-hidden="true" className="absolute bottom-0 left-0 h-0.5 bg-accent"
              style={{ width: `${(left / UNDO_MS) * 100}%`, transition: "width 250ms linear" }} />
          </div>
        );
      })}
    </div>
  );
}
