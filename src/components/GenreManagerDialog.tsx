import { useEffect, useState } from "react";
import { deleteTag, getTagStats, renameTag, type TagStat } from "../lib/dataApi";
import { errorMessage, useBookStore } from "../store/bookStore";
import { Dialog } from "./Dialog";
import { EditIcon, TrashIcon } from "./icons";
import type { Notice } from "./DataMenu";

interface Props {
  onClose: () => void;
  onNotice: (n: Notice) => void;
}

/**
 * Kelola genre: ganti nama (nama yang sudah ada = digabung) atau hapus dari semua seri
 * dan buku. Nama genre tersimpan di satu tempat, jadi perubahan langsung berlaku di mana-mana.
 */
export function GenreManagerDialog({ onClose, onNotice }: Props) {
  const reloadAll = useBookStore((s) => s.reloadAll);
  const [stats, setStats] = useState<TagStat[] | null>(null);
  const [editing, setEditing] = useState<string | null>(null);
  const [draft, setDraft] = useState("");
  const [confirmDelete, setConfirmDelete] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  async function load() {
    try {
      setStats(await getTagStats());
    } catch (e) {
      setError(errorMessage(e));
    }
  }
  useEffect(() => { load(); }, []);

  useEffect(() => {
    if (!confirmDelete) return;
    const t = setTimeout(() => setConfirmDelete(null), 4000);
    return () => clearTimeout(t);
  }, [confirmDelete]);

  const target = (name: string) =>
    stats?.find((t) => t.name.toLowerCase() === name.trim().toLowerCase() && t.name !== editing);

  async function saveRename(e: React.FormEvent) {
    e.preventDefault();
    if (!editing || busy) return;
    const next = draft.trim();
    if (next === editing) { setEditing(null); return; }
    setBusy(true);
    setError(null);
    try {
      const merged = await renameTag(editing, next);
      onNotice({
        kind: "success",
        text: merged ? `Genre "${editing}" digabung ke "${target(next)?.name ?? next}".` : `Genre "${editing}" diganti menjadi "${next}".`,
      });
      setEditing(null);
      await Promise.all([load(), reloadAll()]);
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setBusy(false);
    }
  }

  async function remove(name: string) {
    if (confirmDelete !== name) {
      setConfirmDelete(name);
      return;
    }
    setBusy(true);
    setError(null);
    try {
      await deleteTag(name);
      onNotice({ kind: "success", text: `Genre "${name}" dihapus dari semua seri dan buku.` });
      setConfirmDelete(null);
      await Promise.all([load(), reloadAll()]);
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setBusy(false);
    }
  }

  const mergeInto = editing ? target(draft) : undefined;

  return (
    <Dialog title="Kelola genre" onClose={onClose} busy={busy}>
      <p className="text-sm text-ink-soft -mt-1 mb-3">
        Ganti nama genre, atau ketik nama genre lain untuk menggabungkannya. Berlaku di semua seri dan buku.
      </p>
      {stats === null && !error && <p className="text-sm text-muted py-6 text-center">Memuat…</p>}
      {stats && stats.length === 0 && (
        <p className="text-sm text-muted py-6 text-center">Belum ada genre. Isi lewat Edit seri atau form buku.</p>
      )}
      {stats && stats.length > 0 && (
        <ul className="max-h-96 overflow-y-auto -mx-1 divide-y divide-line">
          {stats.map((t) => (
            <li key={t.name} className="px-1 py-1.5">
              {editing === t.name ? (
                <form onSubmit={saveRename} className="space-y-1.5">
                  <div className="flex gap-2">
                    <input autoFocus value={draft} onChange={(e) => setDraft(e.target.value)} aria-label={`Nama baru untuk ${t.name}`}
                      className="flex-1 h-9 bg-sunken border border-line rounded-lg px-3 text-sm text-ink focus:outline-none focus:ring-2 focus:ring-accent" />
                    <button type="submit" disabled={busy || !draft.trim()}
                      className="h-9 px-3 rounded-lg bg-accent text-on-accent text-sm font-medium hover:bg-accent-hover disabled:opacity-60">
                      {mergeInto ? "Gabungkan" : "Simpan"}
                    </button>
                    <button type="button" onClick={() => setEditing(null)} disabled={busy}
                      className="h-9 px-3 rounded-lg border border-line text-sm text-ink-soft hover:bg-sunken">
                      Batal
                    </button>
                  </div>
                  {mergeInto && (
                    <p className="text-xs text-accent">
                      Digabung ke "{mergeInto.name}" ({mergeInto.books} buku). "{t.name}" hilang.
                    </p>
                  )}
                </form>
              ) : (
                <div className="flex items-center gap-2">
                  <div className="flex-1 min-w-0">
                    <p className="text-sm text-ink truncate">{t.name}</p>
                    <p className="text-xs text-muted">
                      {t.books} buku{t.series > 0 ? ` · ${t.series} seri` : ""}
                    </p>
                  </div>
                  <button onClick={() => { setEditing(t.name); setDraft(t.name); setConfirmDelete(null); }} disabled={busy}
                    title="Ganti nama atau gabungkan" aria-label={`Ganti nama ${t.name}`}
                    className="w-8 h-8 flex items-center justify-center rounded-lg text-muted hover:text-ink hover:bg-sunken">
                    <EditIcon size={14} />
                  </button>
                  <button onClick={() => remove(t.name)} disabled={busy}
                    title="Hapus dari semua seri dan buku" aria-label={`Hapus genre ${t.name}`}
                    className={`h-8 flex items-center justify-center rounded-lg text-sm transition-colors ${
                      confirmDelete === t.name
                        ? "px-2.5 bg-danger-solid text-white font-medium"
                        : "w-8 text-muted hover:text-danger hover:bg-danger-soft"
                    }`}>
                    {confirmDelete === t.name ? "Yakin?" : <TrashIcon size={14} />}
                  </button>
                </div>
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
