import { useEffect, useState } from "react";
import { formatBackupTime, getDeletedBooks, restoreDeletedBook, type DeletedEntry } from "../lib/dataApi";
import { errorMessage, useBookStore } from "../store/bookStore";
import { formatVolume } from "../lib/series";
import { Cover } from "./Cover";
import { Dialog } from "./Dialog";
import type { Notice } from "./DataMenu";

interface Props {
  onClose: () => void;
  onNotice: (n: Notice) => void;
}

/** Buku dari `backup/terhapus.jsonl`: pilih satu lalu "Tambahkan kembali" (tanpa memulihkan seluruh koleksi). */
export function DeletedBooksDialog({ onClose, onNotice }: Props) {
  const reloadAll = useBookStore((s) => s.reloadAll);
  const [items, setItems] = useState<DeletedEntry[] | null>(null);
  const [query, setQuery] = useState("");
  const [busy, setBusy] = useState<number | null>(null);
  const [error, setError] = useState<string | null>(null);

  async function load() {
    try {
      setItems(await getDeletedBooks());
    } catch (e) {
      setError(errorMessage(e));
    }
  }
  useEffect(() => { load(); }, []);

  async function restore(e: DeletedEntry) {
    if (busy !== null) return;
    setBusy(e.index);
    setError(null);
    try {
      const book = await restoreDeletedBook(e.index);
      await Promise.all([reloadAll(), load()]);
      onNotice({ kind: "success", text: `"${book.title}" ditambahkan kembali ke koleksi.` });
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setBusy(null);
    }
  }

  const q = query.trim().toLowerCase();
  const shown = (items ?? []).filter(
    (e) => !q || e.book.title.toLowerCase().includes(q) || (e.book.series ?? "").toLowerCase().includes(q),
  );

  return (
    <Dialog title="Buku yang terhapus" onClose={onClose} busy={busy !== null} width="max-w-lg">
      <p className="text-sm text-ink-soft -mt-1 mb-3">
        Setiap buku yang dihapus dicatat di <span className="font-medium">backup\terhapus.jsonl</span>.
        Tambahkan kembali satu per satu tanpa memulihkan seluruh koleksi.
      </p>
      {items && items.length > 6 && (
        <input type="search" value={query} onChange={(e) => setQuery(e.target.value)} placeholder="Cari judul atau seri…"
          aria-label="Cari buku terhapus"
          className="w-full h-9 mb-2 bg-sunken border border-line rounded-lg px-3 text-sm text-ink placeholder-muted focus:outline-none focus:ring-2 focus:ring-accent" />
      )}
      {items === null && !error && <p className="text-sm text-muted py-6 text-center">Memuat…</p>}
      {items && items.length === 0 && <p className="text-sm text-muted py-6 text-center">Belum ada buku yang terhapus.</p>}
      {shown.length > 0 && (
        <ul className="max-h-96 overflow-y-auto -mx-1 divide-y divide-line">
          {shown.map((e) => (
            <li key={e.index} className="flex items-center gap-3 px-1 py-2">
              <Cover url={e.book.cover_url} file={e.book.cover_file} title={e.book.series || e.book.title}
                label={e.book.volume != null ? formatVolume(e.book.volume) : undefined}
                className="w-9 h-13 rounded shrink-0" initialClass="text-sm" />
              <div className="flex-1 min-w-0">
                <p className="text-sm text-ink truncate">{e.book.title}</p>
                <p className="text-xs text-muted truncate">
                  Dihapus {e.deleted_at ? formatBackupTime(e.deleted_at) : "—"}
                  {e.book.series ? ` · ${e.book.series}` : ""}
                </p>
              </div>
              {e.exists ? (
                <span className="shrink-0 text-xs text-muted" title="Buku dengan judul, seri, dan volume yang sama sudah ada di koleksi">
                  Sudah ada
                </span>
              ) : (
                <button onClick={() => restore(e)} disabled={busy !== null}
                  className="shrink-0 h-8 px-3 rounded-lg border border-line text-sm text-ink hover:bg-sunken disabled:opacity-60">
                  {busy === e.index ? "Menambahkan…" : "Tambahkan kembali"}
                </button>
              )}
            </li>
          ))}
        </ul>
      )}
      {error && (
        <p className="mt-3 text-sm text-danger bg-danger-soft border border-danger-line rounded-lg px-3 py-2">{error}</p>
      )}
    </Dialog>
  );
}
