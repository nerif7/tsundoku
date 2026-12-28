import { useEffect, useRef, useState, type ReactNode } from "react";
import {
  backupDb, backupStatus, cacheMissingCovers, checkBackups, cloudSync, exportBooks, fileName, formatBackupTime,
  openBackupFolder, pickRestoreFile, previewImport,
  type BackupInfo, type BackupStatus, type ImportPreview,
} from "../lib/dataApi";
import { errorMessage, useBookStore } from "../store/bookStore";
import { CloudSettingsDialog } from "./CloudSettingsDialog";
import { CloudRestoreDialog } from "./CloudRestoreDialog";
import { GenreManagerDialog } from "./GenreManagerDialog";
import { DeletedBooksDialog } from "./DeletedBooksDialog";
import { GramediaPreviewDialog } from "./GramediaPreviewDialog";

export type Notice = { kind: "success" | "error"; text: string };

interface Props {
  onNotice: (n: Notice) => void;
  onImportPreview: (p: ImportPreview) => void;
  onRestorePick: (info: BackupInfo) => void;
}

interface Item {
  label: string;
  /** Keterangan, tampil sebagai tooltip. */
  hint: string;
  action: () => Promise<void>;
}

interface Group {
  id: string;
  label: string;
  icon: ReactNode;
  items: Item[];
}

const svg = {
  width: 16, height: 16, viewBox: "0 0 24 24", fill: "none", stroke: "currentColor",
  strokeWidth: 2, strokeLinecap: "round" as const, strokeLinejoin: "round" as const, "aria-hidden": true,
};
const icons = {
  save: <svg {...svg}><path d="M5 3h11l3 3v15H5zM8 3v6h8V3M8 21v-7h8v7" /></svg>,
  restore: <svg {...svg}><path d="M3 12a9 9 0 1 0 3-6.7L3 8M3 3v5h5M12 7v5l3 2" /></svg>,
  cloud: <svg {...svg}><path d="M7 18a4.5 4.5 0 0 1-.5-9A6 6 0 0 1 18 8.5a4 4 0 0 1-1 9.5z" /></svg>,
  files: <svg {...svg}><path d="M14 3H6v18h12V7zM14 3v4h4M9 13h6M9 17h6" /></svg>,
  chevron: <svg {...svg} width={14} height={14}><path d="M6 9l6 6 6-6" /></svg>,
};

/**
 * Menu "Data" di header: status backup, "Backup sekarang", lalu tiga kelompok yang bisa
 * dibuka-tutup (satu terbuka pada satu waktu). Keterangan tiap item tampil sebagai tooltip.
 */
export function DataMenu({ onNotice, onImportPreview, onRestorePick }: Props) {
  const [open, setOpen] = useState(false);
  const [busy, setBusy] = useState(false);
  const [openGroup, setOpenGroup] = useState<string | null>(null);
  const ref = useRef<HTMLDivElement>(null);
  const [status, setStatus] = useState<BackupStatus | null>(null);
  const [dialog, setDialog] = useState<"cloud" | "cloudRestore" | "genres" | "deleted" | "gramedia" | null>(null);
  const cloudOn = !!status?.cloud_configured;
  const reloadBooks = useBookStore((s) => s.reloadBooks);

  // Status backup dibaca ulang setiap menu dibuka.
  useEffect(() => {
    if (!open) return;
    backupStatus().then(setStatus).catch(() => setStatus(null));
  }, [open]);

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

  async function run(action: () => Promise<void>) {
    setOpen(false);
    setBusy(true);
    try {
      await action();
    } catch (e) {
      onNotice({ kind: "error", text: errorMessage(e) });
    } finally {
      setBusy(false);
    }
  }

  const backupNow: Item = {
    label: "Backup sekarang",
    hint: "Salinan terverifikasi, lalu diunggah ke Cloudflare kalau sudah diatur",
    action: async () => {
      const path = await backupDb();
      const saved = `Backup tersimpan: ${fileName(path)}`;
      try {
        const r = await cloudSync();
        onNotice({ kind: "success", text: r ? `${saved}, dan diunggah ke Cloudflare.` : saved });
      } catch (e) {
        onNotice({ kind: "error", text: `${saved}. Unggah ke Cloudflare gagal (dicoba lagi nanti): ${errorMessage(e)}` });
      }
    },
  };

  const groups: Group[] = [
    {
      id: "restore",
      label: "Pulihkan & periksa",
      icon: icons.restore,
      items: [
        {
          label: "Dari backup lokal…",
          hint: "Ganti seluruh koleksi dengan isi file backup (backup pengaman dibuat dulu)",
          action: async () => {
            const info = await pickRestoreFile();
            if (info) onRestorePick(info);
          },
        },
        ...(cloudOn
          ? [{
              label: "Dari Cloudflare…",
              hint: "Untuk laptop baru atau folder backup yang hilang",
              action: async () => setDialog("cloudRestore"),
            }]
          : []),
        {
          label: "Buku yang terhapus…",
          hint: "Tambahkan kembali satu buku dari catatan terhapus.jsonl",
          action: async () => setDialog("deleted"),
        },
        {
          label: "Periksa semua backup",
          hint: "Pastikan setiap file backup utuh",
          action: async () => {
            const results = await checkBackups();
            const bad = results.filter((r) => !r.ok);
            if (results.length === 0) {
              onNotice({ kind: "error", text: "Belum ada backup yang tercatat." });
            } else if (bad.length === 0) {
              onNotice({ kind: "success", text: `Semua ${results.length} backup utuh.` });
            } else {
              onNotice({
                kind: "error",
                text: `${bad.length} dari ${results.length} backup rusak: ${bad.map((r) => `${r.file} (${r.message})`).join("; ")}`,
              });
            }
          },
        },
        {
          label: "Buka folder backup",
          hint: "Otomatis harian, saat tutup, manual, sebelum import/pulihkan",
          action: () => openBackupFolder(),
        },
      ],
    },
    {
      id: "cloud",
      label: "Cloudflare",
      icon: icons.cloud,
      items: [
        ...(cloudOn
          ? [{
              label: "Unggah sekarang",
              hint: "Kirim backup dan sampul yang belum terunggah",
              action: async () => {
                const r = await cloudSync();
                const parts = [
                  r && r.uploaded > 0 ? `${r.uploaded} backup` : null,
                  r && r.covers > 0 ? `${r.covers} sampul` : null,
                ].filter(Boolean);
                onNotice({
                  kind: "success",
                  text: parts.length > 0 ? `${parts.join(" dan ")} diunggah ke Cloudflare.` : "Semua sudah ada di Cloudflare.",
                });
              },
            }]
          : []),
        {
          label: cloudOn ? "Pengaturan…" : "Atur Cloudflare R2…",
          hint: cloudOn ? "Account ID, bucket, dan kunci" : "Simpan salinan backup di luar laptop",
          action: async () => setDialog("cloud"),
        },
      ],
    },
    {
      id: "files",
      label: "Koleksi & file",
      icon: icons.files,
      items: [
        {
          label: "Kelola genre…",
          hint: "Ganti nama, gabungkan, atau hapus genre",
          action: async () => setDialog("genres"),
        },
        {
          label: "Pantau terbitan (pratinjau)…",
          hint: "Cek volume terbaru seri yang diikuti di Gramedia. Hanya melihat, tidak mengubah data",
          action: async () => setDialog("gramedia"),
        },
        {
          label: "Unduh semua sampul",
          hint: "Simpan sampul ke folder covers, tetap tampil walau offline",
          action: async () => {
            const r = await cacheMissingCovers();
            if (r.saved > 0) await reloadBooks();
            if (r.failed.length === 0) {
              onNotice({
                kind: "success",
                text: r.saved > 0 ? `${r.saved} sampul disimpan di folder covers.` : "Semua sampul sudah tersimpan lokal.",
              });
            } else {
              onNotice({
                kind: "error",
                text: `${r.saved} sampul disimpan, ${r.failed.length} gagal (dicoba lagi lain kali): ${r.failed.join("; ")}`,
              });
            }
            if (r.saved > 0) cloudSync().catch(() => {});
          },
        },
        {
          label: "Export JSON",
          hint: "Lengkap, bisa di-import kembali",
          action: async () => {
            const path = await exportBooks("json");
            if (path) onNotice({ kind: "success", text: `Export tersimpan: ${fileName(path)}` });
          },
        },
        {
          label: "Export CSV",
          hint: "Untuk dibuka di Excel / Google Sheets",
          action: async () => {
            const path = await exportBooks("csv");
            if (path) onNotice({ kind: "success", text: `Export tersimpan: ${fileName(path)}` });
          },
        },
        {
          label: "Import (gabungkan)…",
          hint: "Dari export .json atau backup .db, tanpa menghapus",
          action: async () => {
            const preview = await previewImport();
            if (preview) onImportPreview(preview);
          },
        },
      ],
    },
  ];

  const row = "w-full flex items-center gap-2.5 text-left px-3.5 h-9 text-sm text-ink hover:bg-sunken transition-colors";

  return (
    <div className="relative" ref={ref}>
      <button
        onClick={() => setOpen((o) => !o)}
        disabled={busy}
        className="h-9 flex items-center gap-2 px-3 rounded-lg text-sm font-medium text-ink border border-line hover:bg-sunken transition-colors disabled:opacity-60 disabled:cursor-wait"
        aria-haspopup="menu"
        aria-expanded={open}
      >
        <svg {...svg}>
          <ellipse cx="12" cy="5" rx="8" ry="3" />
          <path d="M4 5v6c0 1.7 3.6 3 8 3s8-1.3 8-3V5M4 11v6c0 1.7 3.6 3 8 3s8-1.3 8-3v-6" />
        </svg>
        {busy ? "Memproses…" : "Data"}
        {!busy && icons.chevron}
      </button>
      {open && (
        <div role="menu" className="absolute right-0 mt-2 w-64 bg-surface border border-line rounded-xl shadow-2xl py-1 z-40">
          {status && (
            <div className="px-3.5 pt-1.5 pb-2 mb-1 border-b border-line">
              <p className="text-xs text-muted">Backup terakhir</p>
              <p className="text-sm text-ink">
                {status.last ? `${formatBackupTime(status.last.created_at)} · ${status.last.kind}` : "Belum ada"}
              </p>
              {status.warning && <p className="mt-0.5 text-xs text-danger">{status.warning}</p>}
              {status.cloud_configured && (
                <p className="text-xs text-muted">
                  Cloudflare:{" "}
                  {status.pending_upload > 0
                    ? `${status.pending_upload} belum terunggah`
                    : status.last_upload
                      ? `terunggah ${formatBackupTime(status.last_upload)}`
                      : "belum ada unggahan"}
                </p>
              )}
              {status.cloud_warning && <p className="mt-0.5 text-xs text-danger">{status.cloud_warning}</p>}
            </div>
          )}

          <button role="menuitem" title={backupNow.hint} onClick={() => run(backupNow.action)} className={row}>
            <span className="text-muted">{icons.save}</span>
            {backupNow.label}
          </button>

          {groups.map((g) => {
            const expanded = openGroup === g.id;
            return (
              <div key={g.id}>
                <button
                  onClick={() => setOpenGroup(expanded ? null : g.id)}
                  aria-expanded={expanded}
                  className={`${row} ${expanded ? "bg-sunken/60" : ""}`}
                >
                  <span className="text-muted">{g.icon}</span>
                  <span className="flex-1">{g.label}</span>
                  <span className={`text-muted transition-transform ${expanded ? "rotate-180" : ""}`}>{icons.chevron}</span>
                </button>
                {expanded && (
                  <div className="pb-1">
                    {g.items.map((it) => (
                      <button
                        key={it.label}
                        role="menuitem"
                        title={it.hint}
                        onClick={() => run(it.action)}
                        className="w-full text-left pl-10 pr-3.5 h-8 text-sm text-ink-soft hover:text-ink hover:bg-sunken transition-colors"
                      >
                        {it.label}
                      </button>
                    ))}
                  </div>
                )}
              </div>
            );
          })}
        </div>
      )}
      {dialog === "cloud" && <CloudSettingsDialog onClose={() => setDialog(null)} onNotice={onNotice} />}
      {dialog === "cloudRestore" && (
        <CloudRestoreDialog
          onClose={() => setDialog(null)}
          onPicked={(info) => {
            setDialog(null);
            onRestorePick(info);
          }}
        />
      )}
      {dialog === "genres" && <GenreManagerDialog onClose={() => setDialog(null)} onNotice={onNotice} />}
      {dialog === "deleted" && <DeletedBooksDialog onClose={() => setDialog(null)} onNotice={onNotice} />}
      {dialog === "gramedia" && <GramediaPreviewDialog onClose={() => setDialog(null)} />}
    </div>
  );
}
