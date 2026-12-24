import { useState } from "react";
import {
  kindLabel, seriesStatusLabel,
  type BookKind, type SeriesInfo, type SeriesStatus,
} from "../types";
import { useBookStore, errorMessage } from "../store/bookStore";
import { formatVolume } from "../lib/series";
import { Dialog } from "./Dialog";
import { TagInput } from "./TagInput";

interface Props {
  series: SeriesInfo;
  /** Jumlah volume yang dimiliki, untuk keterangan di kolom volume terakhir. */
  ownedCount: number;
  onClose: () => void;
  /** Dipanggil dengan data tersimpan (nama bisa berubah). */
  onSaved: (saved: SeriesInfo) => void;
}

/** Dialog Edit Seri: data yang berlaku untuk semua volume sebuah seri. */
export function SeriesEditDialog({ series, ownedCount, onClose, onSaved }: Props) {
  const { updateSeries, tags: allTags } = useBookStore();
  const [name, setName] = useState(series.name);
  const [originalTitle, setOriginalTitle] = useState(series.original_title ?? "");
  const [kind, setKind] = useState<BookKind>(series.kind ?? "light_novel");
  const [status, setStatus] = useState<SeriesStatus>(series.status ?? "tidak_tahu");
  const [latest, setLatest] = useState(series.latest_volume != null ? formatVolume(series.latest_volume) : "");
  const [follow, setFollow] = useState(series.follow ?? true);
  const [tags, setTags] = useState<string[]>(series.tags);
  const [description, setDescription] = useState(series.description ?? "");
  const [notes, setNotes] = useState(series.notes ?? "");
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);

  async function handleSubmit(e: React.FormEvent) {
    e.preventDefault();
    if (saving || series.id == null) return;
    const latestNum = latest.trim() ? parseFloat(latest.replace(",", ".")) : undefined;
    if (latestNum !== undefined && Number.isNaN(latestNum)) {
      setError("Volume terakhir terbit harus berupa angka.");
      return;
    }
    setSaving(true);
    setError(null);
    try {
      const saved = await updateSeries(series.id, {
        name: name.trim(),
        original_title: originalTitle.trim() || null,
        kind,
        status,
        latest_volume: latestNum ?? null,
        follow,
        description: description.trim() || null,
        notes: notes.trim() || null,
        tags,
      });
      onSaved(saved);
    } catch (err) {
      setError(errorMessage(err));
      setSaving(false);
    }
  }

  const inp = "w-full h-10 bg-sunken border border-line rounded-lg px-3 text-sm text-ink placeholder-muted focus:outline-none focus:ring-2 focus:ring-accent focus:border-transparent";
  const lbl = "block text-xs font-medium text-muted mb-1";

  const footer = (
    <>
      <div className="flex-1" />
      <button type="button" onClick={onClose} disabled={saving}
        className="h-10 px-4 border border-line-strong text-ink-soft rounded-lg text-sm hover:bg-sunken transition-colors disabled:opacity-60">
        Batal
      </button>
      <button type="submit" form="series-form" disabled={saving}
        className="h-10 px-5 bg-accent text-on-accent rounded-lg text-sm font-medium hover:bg-accent-hover transition-colors disabled:opacity-60 disabled:cursor-wait">
        {saving ? "Menyimpan…" : "Simpan"}
      </button>
    </>
  );

  return (
    <Dialog title="Edit Seri" onClose={onClose} busy={saving} width="max-w-xl" footer={footer}>
      <form id="series-form" onSubmit={handleSubmit} className="space-y-4">
        <p className="text-xs text-muted -mt-1">Berlaku untuk semua {ownedCount} volume di seri ini.</p>

        <div>
          <label htmlFor="se-name" className={lbl}>Nama seri <span className="text-danger">*</span></label>
          <input id="se-name" required className={inp + " font-display text-base"} value={name}
            onChange={(e) => setName(e.target.value)} />
        </div>

        <div>
          <label htmlFor="se-orig" className={lbl}>Judul asli</label>
          <input id="se-orig" className={inp} value={originalTitle} placeholder="mis. 氷菓 atau romaji-nya"
            onChange={(e) => setOriginalTitle(e.target.value)} />
        </div>

        <div className="grid grid-cols-2 gap-3">
          <div>
            <label htmlFor="se-kind" className={lbl}>Jenis</label>
            <select id="se-kind" className={inp} value={kind} onChange={(e) => setKind(e.target.value as BookKind)}>
              {Object.entries(kindLabel).map(([v, l]) => <option key={v} value={v}>{l}</option>)}
            </select>
          </div>
          <div>
            <label htmlFor="se-status" className={lbl}>Status terbit</label>
            <select id="se-status" className={inp} value={status} onChange={(e) => setStatus(e.target.value as SeriesStatus)}>
              {Object.entries(seriesStatusLabel).map(([v, l]) => <option key={v} value={v}>{l}</option>)}
            </select>
          </div>
        </div>

        <div className="grid grid-cols-2 gap-3 items-end">
          <div>
            <label htmlFor="se-latest" className={lbl}>Volume terakhir terbit (Indonesia)</label>
            <input id="se-latest" type="number" min={0} step="any" className={inp} value={latest}
              placeholder="Kosongkan kalau tidak tahu" onChange={(e) => setLatest(e.target.value)} />
          </div>
          <label className="h-10 flex items-center gap-2 text-sm text-ink cursor-pointer select-none">
            <input type="checkbox" checked={follow} onChange={(e) => setFollow(e.target.checked)}
              className="w-4 h-4 accent-accent" />
            Masih saya ikuti (beli)
          </label>
        </div>

        <div>
          <label htmlFor="se-tags" className={lbl}>Genre</label>
          <TagInput id="se-tags" value={tags} onChange={setTags} suggestions={allTags} />
        </div>

        <div>
          <label htmlFor="se-desc" className={lbl}>Sinopsis</label>
          <textarea id="se-desc" rows={3} className={inp + " h-auto py-2 resize-none"} value={description}
            onChange={(e) => setDescription(e.target.value)} />
        </div>

        <div>
          <label htmlFor="se-notes" className={lbl}>Catatan</label>
          <textarea id="se-notes" rows={2} className={inp + " h-auto py-2 resize-none"} value={notes}
            onChange={(e) => setNotes(e.target.value)} />
        </div>

        {error && (
          <p className="text-sm text-danger bg-danger-soft border border-danger-line rounded-lg px-3 py-2">
            Gagal menyimpan: {error}
          </p>
        )}
      </form>
    </Dialog>
  );
}
