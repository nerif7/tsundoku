import { useState } from "react";
import {
  gramediaPreview,
  gramediaSaveSearch,
  gramediaSetMonitor,
  gramediaTry,
  type GramediaLine,
  type GramediaItem,
  type GramediaReason,
  type GramediaSeriesPreview,
} from "../lib/dataApi";
import { formatVolume } from "../lib/series";
import { errorMessage, useBookStore } from "../store/bookStore";
import { Dialog } from "./Dialog";

interface Props {
  onClose: () => void;
}

const REASON: Record<GramediaReason, string> = {
  other_line: "Lini judul lain (mis. komik)",
  sibling_series: "Seri saudara",
  no_volume: "Tanpa nomor volume / spin-off",
  not_this_series: "Bukan seri ini",
  duplicate_sku: "Produk dobel",
};

const LINE = { light_novel: 'judul berawalan "Light Novel"', plain: "judul tanpa awalan" } as const;
const LINE_SHORT = { light_novel: "Light Novel", plain: "Tanpa awalan" } as const;

/** [1,2,3,4,4.5,5,7] → "1–4, 4.5, 5, 7" */
export function volumeRanges(vols: number[]): string {
  const sorted = [...vols].sort((a, b) => a - b);
  const parts: string[] = [];
  let i = 0;
  while (i < sorted.length) {
    let j = i;
    while (
      j + 1 < sorted.length &&
      Number.isInteger(sorted[j]) &&
      Number.isInteger(sorted[j + 1]) &&
      sorted[j + 1] === sorted[j] + 1
    ) j++;
    parts.push(j - i >= 2 ? `${formatVolume(sorted[i])}–${formatVolume(sorted[j])}` : formatVolume(sorted[i]));
    if (j - i === 1) parts.push(formatVolume(sorted[j]));
    i = j + 1;
  }
  return parts.join(", ");
}

type Verdict = "saran" | "gagal" | "cocok" | "manual" | "kosong" | "menunggu" | "dilewati";

function verdict(p: GramediaSeriesPreview): Verdict {
  if (p.skipped) return "dilewati";
  if (!p.analysis && !p.error) return "menunggu";
  if (p.error) return "gagal";
  if (p.suggestion) return "saran";
  const a = p.analysis;
  if (!a || (a.volumes.length === 0 && a.unnumbered.length === 0)) return "kosong";
  if (a.volumes.length === 0) return "manual";
  return "cocok";
}

const ORDER: Verdict[] = ["saran", "gagal", "manual", "kosong", "menunggu", "cocok", "dilewati"];

const BADGE: Record<Verdict, { text: (p: GramediaSeriesPreview) => string; cls: string }> = {
  saran: { text: (p) => `Saran: terbit s/d Vol. ${formatVolume(p.suggestion!.latest_volume)}`, cls: "bg-accent-soft text-accent" },
  gagal: { text: () => "Gagal dicek", cls: "bg-danger-soft text-danger" },
  manual: { text: () => "Tanpa nomor (pantau manual)", cls: "bg-warn-soft text-warn" },
  kosong: { text: () => "Tidak ditemukan", cls: "bg-warn-soft text-warn" },
  cocok: { text: () => "Sesuai", cls: "bg-success-soft text-success" },
  menunggu: { text: () => "Dicek saat Cek ulang", cls: "bg-info-soft text-info" },
  dilewati: { text: (p) => `Dilewati: ${p.skipped}`, cls: "bg-sunken text-muted" },
};

/**
 * Pantau terbitan — pratinjau (plan.md → D15, tahap 2).
 * Hanya membaca: mencari setiap seri yang diikuti di Gramedia dan memperlihatkan
 * apa yang dibaca penyaring, apa yang dibuang, dan saran. Tidak ada tombol simpan.
 */
export function GramediaPreviewDialog({ onClose }: Props) {
  const series = useBookStore((s) => s.series);
  const [rows, setRows] = useState<GramediaSeriesPreview[] | null>(null);
  const [toggling, setToggling] = useState<number | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const checkable = series.filter((s) => s.follow !== false && s.status !== "tamat").length;

  async function start() {
    setBusy(true);
    setError(null);
    try {
      setRows(await gramediaPreview());
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(false);
    }
  }

  /** Saklar pantau: simpan, lalu hitung ulang alasan "dilewati" tanpa mengecek ulang. */
  async function toggle(p: GramediaSeriesPreview) {
    const on = !p.monitor;
    setToggling(p.id);
    setError(null);
    try {
      await gramediaSetMonitor(p.id, on);
      const info = series.find((s) => s.id === p.id);
      const skipped = !on
        ? "Pantau dimatikan"
        : info?.follow === false
          ? "Tidak diikuti"
          : info?.status === "tamat"
            ? "Tamat"
            : null;
      setRows((rs) => rs && rs.map((r) => (r.id === p.id ? { ...r, monitor: on, skipped } : r)));
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setToggling(null);
    }
  }

  const sorted = rows
    ? [...rows].sort((a, b) => ORDER.indexOf(verdict(a)) - ORDER.indexOf(verdict(b)) || a.name.localeCompare(b.name))
    : [];
  const count = (v: Verdict) => (rows ?? []).filter((r) => verdict(r) === v).length;

  return (
    <Dialog
      title="Pantau terbitan — pratinjau"
      onClose={onClose}
      busy={busy}
      width="max-w-2xl"
      footer={
        <>
          <p className="flex-1 text-xs text-muted">Hanya melihat. Tidak ada data koleksi yang diubah.</p>
          <button onClick={onClose} disabled={busy}
            className="h-9 px-4 rounded-lg border border-line text-sm text-ink hover:bg-sunken disabled:opacity-60">
            Tutup
          </button>
          <button onClick={start} disabled={busy}
            className="h-9 px-4 rounded-lg bg-accent hover:bg-accent-hover text-on-accent text-sm font-medium disabled:opacity-60">
            {busy ? "Memeriksa…" : rows ? "Cek ulang" : "Mulai pengecekan"}
          </button>
        </>
      }
    >
      {!rows && !busy && (
        <div className="text-sm text-ink-soft space-y-2">
          <p>
            Setiap seri yang <span className="font-medium text-ink">diikuti</span> (dan belum tamat) dicari di
            katalog Gramedia. Hasilnya dibandingkan dengan volume yang kamu punya dan "terbit s/d volume".
          </p>
          <p>
            Komik, spin-off, dan seri saudara dibuang; Special Set dan bundel dihitung sebagai volume yang sama.
            Lihat bagian <span className="font-medium text-ink">Rincian</span> di tiap seri untuk memeriksa keputusannya.
          </p>
          <p>
            Saklar <span className="font-medium text-ink">Pantau</span> di tiap seri langsung tersimpan: matikan untuk
            seri yang tidak perlu dicari (mis. sudah lengkap).
          </p>
          <p className="text-muted">
            Sekitar {checkable} seri akan dicek, sekitar {Math.max(1, checkable)} detik (satu permintaan per detik).
          </p>
        </div>
      )}

      {busy && (
        <p className="py-10 text-center text-sm text-muted">
          Memeriksa {checkable} seri di Gramedia… (±{Math.max(1, checkable)} detik)
        </p>
      )}

      {error && (
        <p className="text-sm text-danger bg-danger-soft border border-danger-line rounded-lg px-3 py-2">{error}</p>
      )}

      {rows && !busy && (
        <>
          <p className="text-sm text-ink-soft mb-3">
            {rows.length - count("dilewati")} seri dicek · <span className="text-accent font-medium">{count("saran")} saran</span>
            {count("gagal") > 0 && <> · <span className="text-danger">{count("gagal")} gagal</span></>}
            {count("manual") + count("kosong") > 0 && <> · {count("manual") + count("kosong")} perlu dilihat</>}
            {count("dilewati") > 0 && <> · {count("dilewati")} dilewati</>}
          </p>
          <ul className="space-y-2">
            {sorted.map((p) => (
              <SeriesRow key={p.id} p={p} onToggle={() => toggle(p)} toggling={toggling === p.id}
                onUpdate={(row) => setRows((rs) => rs && rs.map((r) => (r.id === row.id ? row : r)))} />
            ))}
          </ul>
        </>
      )}
    </Dialog>
  );
}

function SeriesRow({ p: saved, onToggle, toggling, onUpdate }: {
  p: GramediaSeriesPreview;
  onToggle: () => void;
  toggling: boolean;
  onUpdate: (row: GramediaSeriesPreview) => void;
}) {
  const [editing, setEditing] = useState(false);
  /** Hasil "Coba" yang belum disimpan; selama ada, baris menampilkan hasil ini. */
  const [trial, setTrial] = useState<{ row: GramediaSeriesPreview; keyword: string; line: GramediaLine | null } | null>(null);
  const p = trial?.row ?? saved;
  const v = verdict(p);
  const a = p.analysis;
  // Peringatan SKU yang berpengaruh: produk di volume terhitung, atau kandidat tanpa nomor
  // kalau seri ini memang tanpa nomor (untuk seri bernomor, kandidat itu tidak dipakai).
  const warnings = a
    ? [...a.volumes.flatMap((x) => x.items), ...(a.volumes.length === 0 ? a.unnumbered : [])].filter((i) => i.sku_warning)
    : [];
  const topOnlyVariant = a && a.volumes.length > 0 ? a.volumes[a.volumes.length - 1].only_variant : false;

  return (
    <li className="rounded-lg border border-line bg-surface px-3.5 py-2.5">
      <div className="flex items-start gap-3">
        <div className="flex-1 min-w-0">
          <p className="text-sm font-medium text-ink truncate">{p.name}</p>
          <p className="text-xs text-muted mt-0.5">
            Kamu punya: {p.owned.length ? `Vol. ${volumeRanges(p.owned)}` : "—"}
            {" · "}Terbit s/d: {p.latest_volume != null ? `Vol. ${formatVolume(p.latest_volume)}` : "belum diisi"}
            {a && a.volumes.length > 0 && <> · Gramedia: Vol. {volumeRanges(a.volumes.map((x) => x.volume))}</>}
          </p>
          {a && p.guessed_line && (
            <p className="text-xs text-muted">
              Lini: {LINE[a.line]}{p.line_override ? " (diatur)" : ""}
              {" · "}{p.custom_keyword ? "kata kunci khusus" : "kata kunci"} "{a.keyword}"
            </p>
          )}
        </div>
        <div className="shrink-0 flex flex-col items-end gap-1.5">
          <span className={`text-xs font-medium rounded-full px-2.5 py-1 ${BADGE[v].cls}`}>{BADGE[v].text(p)}</span>
          <MonitorSwitch on={saved.monitor} busy={toggling} onClick={onToggle} name={p.name} />
          {!editing && (
            <button type="button" onClick={() => setEditing(true)} className="text-xs text-accent hover:underline">
              Atur pencarian
            </button>
          )}
        </div>
      </div>

      {trial && (
        <div className="mt-2 flex items-center gap-3 rounded-lg bg-info-soft text-info px-3 py-2 text-xs">
          <span className="flex-1">Hasil coba — belum disimpan. Pakai cara pencarian ini untuk pengecekan berikutnya?</span>
          <SaveTrial saved={saved} trial={trial} onSaved={(row) => { setTrial(null); setEditing(false); onUpdate(row); }} />
          <button type="button" onClick={() => setTrial(null)} className="text-info hover:underline">Batal</button>
        </div>
      )}

      {editing && (
        <SearchPanel
          p={saved}
          guessed={p.guessed_line}
          onTrial={(t) => setTrial(t)}
          onReset={(row) => { setTrial(null); setEditing(false); onUpdate(row); }}
          onClose={() => { setEditing(false); setTrial(null); }}
        />
      )}

      {p.error && <p className="mt-1.5 text-xs text-danger">{p.error}</p>}
      {v === "menunggu" && (
        <p className="mt-1.5 text-xs text-ink-soft">Pantau dinyalakan. Seri ini ikut dicek saat kamu klik "Cek ulang".</p>
      )}
      {p.skipped === "Tamat" && (
        <p className="mt-1.5 text-xs text-muted">Status seri "Tamat" (Edit seri). Seri tamat tidak dicek.</p>
      )}
      {v === "saran" && topOnlyVariant && (
        <p className="mt-1.5 text-xs text-warn">Volume terbaru di Gramedia hanya ada sebagai Special Set / bundel.</p>
      )}
      {v === "manual" && (
        <p className="mt-1.5 text-xs text-ink-soft">
          Judul di Gramedia tidak bernomor, jadi nomor volume tidak ditebak. Nanti seri ini memakai
          pemberitahuan "judul baru" yang nomornya kamu isi sendiri.
        </p>
      )}
      {v === "kosong" && (
        <p className="mt-1.5 text-xs text-ink-soft">
          Tidak ada produk yang cocok dengan kata kunci "{p.keyword}". Nama seri di Gramedia mungkin berbeda —
          ubah lewat <span className="font-medium">Atur pencarian</span>.
        </p>
      )}
      {warnings.length > 0 && (
        <p className="mt-1.5 text-xs text-warn">
          {warnings.length} produk lolos aturan judul tapi kode SKU-nya berpola komik — periksa di Rincian.
        </p>
      )}

      {a && (a.volumes.length > 0 || a.rejected.length > 0 || a.unnumbered.length > 0) && <Details a={a} />}
    </li>
  );
}

function Details({ a }: { a: NonNullable<GramediaSeriesPreview["analysis"]> }) {
  const groups = new Map<GramediaReason, string[]>();
  for (const r of a.rejected) groups.set(r.reason, [...(groups.get(r.reason) ?? []), r.title]);
  // Seri bernomor: judul tanpa nomor (spin-off) tidak dipakai = dibuang.
  // Seri tanpa nomor: judul itu kandidat untuk pemberitahuan "judul baru".
  const numbered = a.volumes.length > 0;
  const dropped = a.rejected.length + (numbered ? a.unnumbered.length : 0);

  return (
    <details className="mt-1.5 group">
      <summary className="text-xs text-accent cursor-pointer select-none w-fit">
        Rincian ({numbered ? `${a.volumes.length} volume terbaca` : `${a.unnumbered.length} kandidat`}, {dropped} dibuang)
      </summary>
      <div className="mt-2 space-y-2.5 text-xs">
        {a.volumes.length > 0 && (
          <div>
            <p className="text-muted mb-1">Dipakai</p>
            <ul className="space-y-0.5">
              {a.volumes.map((v) => (
                <li key={v.volume} className="flex gap-2">
                  <span className="w-14 shrink-0 text-ink font-medium">Vol. {formatVolume(v.volume)}</span>
                  <span className="text-ink-soft min-w-0">
                    {v.items.map((i, k) => (
                      <ItemTitle key={i.sku || k} item={i} />
                    ))}
                    {v.assumed && (
                      <span className="block text-muted" title="Judul di Gramedia hanya nama seri, tanpa nomor">
                        (dianggap Vol. 1: judul hanya nama seri)
                      </span>
                    )}
                  </span>
                </li>
              ))}
            </ul>
          </div>
        )}
        {a.unnumbered.length > 0 && (
          <div>
            <p className="text-muted mb-1">
              {numbered
                ? `Dibuang — judul tanpa nomor volume (${a.unnumbered.length})`
                : "Tanpa nomor (kandidat pantau manual)"}
            </p>
            <ul className={`space-y-0.5 ${numbered ? "text-muted line-through decoration-line-strong" : "text-ink-soft"}`}>
              {a.unnumbered.map((i, k) => (
                <li key={i.sku || k}><ItemTitle item={i} dropped={numbered} /></li>
              ))}
            </ul>
          </div>
        )}
        {[...groups.entries()].map(([reason, titles]) => (
          <div key={reason}>
            <p className="text-muted mb-1">Dibuang — {REASON[reason]} ({titles.length})</p>
            <ul className="space-y-0.5 text-muted line-through decoration-line-strong">
              {titles.map((t, k) => (
                <li key={k}>{t}</li>
              ))}
            </ul>
          </div>
        ))}
      </div>
    </details>
  );
}

/** `dropped`: produk tidak dipakai, jadi tanda SKU komik cukup keterangan, bukan peringatan. */
function ItemTitle({ item, dropped = false }: { item: GramediaItem; dropped?: boolean }) {
  return (
    <span className="block">
      {item.title}
      {item.variant && <span className="ml-1.5 text-muted">(varian)</span>}
      {!item.in_stock && <span className="ml-1.5 text-muted">· stok habis</span>}
      {item.sku_warning && (
        <span className={`ml-1.5 ${dropped ? "text-muted" : "text-warn"}`}>· SKU berpola komik</span>
      )}
    </span>
  );
}

/** Saklar kecil "Pantau": menyala = seri ini dicari di Gramedia. */
function MonitorSwitch({ on, busy, onClick, name }: { on: boolean; busy: boolean; onClick: () => void; name: string }) {
  return (
    <button
      type="button"
      role="switch"
      aria-checked={on}
      aria-label={`Pantau ${name} di Gramedia`}
      title={on ? "Matikan: seri ini tidak dicari lagi di Gramedia" : "Nyalakan: seri ini dicari di Gramedia"}
      onClick={onClick}
      disabled={busy}
      className="flex items-center gap-1.5 text-xs text-muted hover:text-ink disabled:opacity-60"
    >
      Pantau
      <span className={`relative inline-flex h-4 w-7 rounded-full transition-colors ${on ? "bg-accent" : "bg-line-strong"}`}>
        <span className={`absolute top-0.5 h-3 w-3 rounded-full bg-surface shadow transition-transform ${on ? "translate-x-3.5" : "translate-x-0.5"}`} />
      </span>
    </button>
  );
}

/** Panel "Atur pencarian": kata kunci + lini judul, Coba (tanpa simpan), Kembalikan bawaan. */
function SearchPanel({ p, guessed, onTrial, onReset, onClose }: {
  p: GramediaSeriesPreview;
  /** Tebakan lini dari hasil terakhir yang tampil (hasil Coba kalau ada). */
  guessed: GramediaLine | null;
  onTrial: (t: { row: GramediaSeriesPreview; keyword: string; line: GramediaLine | null }) => void;
  onReset: (row: GramediaSeriesPreview) => void;
  onClose: () => void;
}) {
  const [keyword, setKeyword] = useState(p.keyword);
  const [line, setLine] = useState<GramediaLine | "auto">(p.line_override ?? "auto");
  const [busy, setBusy] = useState<"try" | "reset" | null>(null);
  const [error, setError] = useState("");
  const id = `kw-${p.id}`;
  const custom = p.custom_keyword || p.line_override !== null;

  async function tryIt() {
    if (!keyword.trim()) {
      setError("Isi kata kunci dulu.");
      return;
    }
    setBusy("try");
    setError("");
    try {
      const l = line === "auto" ? null : line;
      onTrial({ row: await gramediaTry(p.id, keyword, l), keyword, line: l });
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(null);
    }
  }

  async function reset() {
    setBusy("reset");
    setError("");
    try {
      await gramediaSaveSearch(p.id, null, null);
      onReset({
        ...p, keyword: p.name, custom_keyword: false, line_override: null, guessed_line: null,
        analysis: null, suggestion: null, error: null,
      });
    } catch (e) {
      setError(errorMessage(e));
      setBusy(null);
    }
  }

  return (
    <div className="mt-2 rounded-lg border border-line bg-sunken px-3 py-2.5 text-xs">
      <div className="grid grid-cols-[84px_minmax(0,1fr)] gap-x-3 gap-y-2 items-center">
        <label htmlFor={id} className="text-muted">Kata kunci</label>
        <div className="flex items-center gap-2">
          <input id={id} value={keyword} maxLength={100} aria-describedby={`${id}-err`}
            onChange={(e) => { setKeyword(e.target.value); setError(""); }}
            onKeyDown={(e) => e.key === "Enter" && tryIt()}
            className="flex-1 min-w-0 h-8 bg-surface border border-line rounded-md px-2.5 text-xs text-ink focus:outline-none focus:ring-2 focus:ring-accent" />
          {p.original_title && p.original_title !== keyword && (
            <button type="button" onClick={() => { setKeyword(p.original_title!); setError(""); }}
              className="shrink-0 text-accent hover:underline" title={p.original_title}>
              Pakai judul asli
            </button>
          )}
        </div>
        <label htmlFor={`${id}-line`} className="text-muted">Lini judul</label>
        <select id={`${id}-line`} value={line} onChange={(e) => setLine(e.target.value as GramediaLine | "auto")}
          className="h-8 bg-surface border border-line rounded-md px-2 text-xs text-ink focus:outline-none focus:ring-2 focus:ring-accent">
          <option value="auto">Otomatis{guessed ? ` — tertebak: ${LINE_SHORT[guessed]}` : ""}</option>
          <option value="light_novel">Light Novel (judul berawalan "Light Novel")</option>
          <option value="plain">Tanpa awalan</option>
        </select>
      </div>
      <p id={`${id}-err`} aria-live="polite" className="mt-1.5 min-h-4 text-danger">{error}</p>
      <div className="mt-1 flex items-center gap-2">
        <button type="button" onClick={tryIt} disabled={busy !== null}
          className="h-8 px-3.5 rounded-md border border-line-strong text-ink hover:bg-surface disabled:opacity-60">
          {busy === "try" ? "Mencoba…" : "Coba"}
        </button>
        <span className="text-muted">Coba = cek sekarang tanpa menyimpan.</span>
        <span className="flex-1" />
        {custom && (
          <button type="button" onClick={reset} disabled={busy !== null} className="text-muted hover:text-ink">
            {busy === "reset" ? "Mengembalikan…" : "Kembalikan bawaan"}
          </button>
        )}
        <button type="button" onClick={onClose} disabled={busy !== null} className="text-muted hover:text-ink">Tutup</button>
      </div>
    </div>
  );
}

/** Tombol "Simpan" untuk hasil Coba. Pantau & alasan dilewati tetap milik baris tersimpan. */
function SaveTrial({ saved, trial, onSaved }: {
  saved: GramediaSeriesPreview;
  trial: { row: GramediaSeriesPreview; keyword: string; line: GramediaLine | null };
  onSaved: (row: GramediaSeriesPreview) => void;
}) {
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  async function save() {
    setBusy(true);
    setError("");
    try {
      await gramediaSaveSearch(saved.id, trial.keyword, trial.line);
      onSaved({ ...trial.row, monitor: saved.monitor, skipped: saved.skipped });
    } catch (e) {
      setError(errorMessage(e));
      setBusy(false);
    }
  }
  return (
    <>
      {error && <span className="text-danger">{error}</span>}
      <button type="button" onClick={save} disabled={busy}
        className="h-7 px-3 rounded-md bg-surface border border-info-solid text-info font-medium hover:bg-sunken disabled:opacity-60">
        {busy ? "Menyimpan…" : "Simpan"}
      </button>
    </>
  );
}
