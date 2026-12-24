import { useEffect, useRef, useState } from "react";
import {
  backupDb, backupStatus, cacheMissingCovers, checkBackups, cloudSync, exportBooks, fileName, formatBackupTime, openBackupFolder,
  pickRestoreFile, previewImport,
  type BackupInfo, type BackupStatus, type ImportPreview,
} from "../lib/dataApi";
import { errorMessage, useBookStore } from "../store/bookStore";
import { CloudSettingsDialog } from "./CloudSettingsDialog";
import { CloudRestoreDialog } from "./CloudRestoreDialog";

export type Notice = { kind: "success" | "error"; text: string };

interface Props {
  onNotice: (n: Notice) => void;
  onImportPreview: (p: ImportPreview) => void;
  onRestorePick: (info: BackupInfo) => void;
}

/** Menu "Data" di header: backup, export, import. */
export function DataMenu({ onNotice, onImportPreview, onRestorePick }: Props) {
  const [open, setOpen] = useState(false);
  const [busy, setBusy] = useState(false);
  const ref = useRef<HTMLDivElement>(null);
  const [status, setStatus] = useState<BackupStatus | null>(null);
  const [cloudSettings, setCloudSettings] = useState(false);
  const [cloudRestore, setCloudRestore] = useState(false);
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

  const items: { label: string; hint: string; sep?: boolean; action: () => Promise<void> }[] = [
    {
      label: "Backup sekarang",
      hint: "Salinan terverifikasi; 10 backup manual terakhir disimpan",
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
    },
    {
      label: "Pulihkan dari backup…",
      hint: "Kembalikan seluruh koleksi ke isi file backup",
      action: async () => {
        const info = await pickRestoreFile();
        if (info) onRestorePick(info);
      },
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
      sep: true,
      label: "Cloudflare R2…",
      hint: cloudOn ? "Pengaturan salinan di Cloudflare" : "Belum diatur: simpan salinan di luar laptop",
      action: async () => setCloudSettings(true),
    },
    ...(cloudOn
      ? [
          {
            label: "Unggah sekarang",
            hint: "Kirim backup yang belum terunggah",
            action: async () => {
              const r = await cloudSync();
              onNotice({
                kind: "success",
                text: r && r.uploaded > 0 ? `${r.uploaded} backup diunggah ke Cloudflare.` : "Semua backup sudah ada di Cloudflare.",
              });
            },
          },
          {
            label: "Pulihkan dari Cloudflare…",
            hint: "Untuk laptop baru atau folder backup yang hilang",
            action: async () => setCloudRestore(true),
          },
        ]
      : []),
    {
      sep: true,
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
      sep: true,
      label: "Import (gabungkan)…",
      hint: "Dari export .json atau backup .db, tanpa menghapus",
      action: async () => {
        const preview = await previewImport();
        if (preview) onImportPreview(preview);
      },
    },
  ];

  return (
    <div className="relative" ref={ref}>
      <button
        onClick={() => setOpen((o) => !o)}
        disabled={busy}
        className="h-9 flex items-center gap-2 px-3 rounded-lg text-sm font-medium text-ink border border-line hover:bg-sunken transition-colors disabled:opacity-60 disabled:cursor-wait"
        aria-haspopup="menu"
        aria-expanded={open}
      >
        <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
          <ellipse cx="12" cy="5" rx="8" ry="3" />
          <path d="M4 5v6c0 1.7 3.6 3 8 3s8-1.3 8-3V5M4 11v6c0 1.7 3.6 3 8 3s8-1.3 8-3v-6" />
        </svg>
        {busy ? "Memproses…" : "Data"}
        {!busy && (
          <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
            <path d="M6 9l6 6 6-6" />
          </svg>
        )}
      </button>
      {open && (
        <div role="menu" className="absolute right-0 mt-2 w-72 bg-surface border border-line rounded-xl shadow-2xl py-1 z-40">
          {status && (
            <div className="px-4 pt-2 pb-2.5 mb-1 border-b border-line">
              <p className="text-xs text-muted">Backup terakhir</p>
              <p className="text-sm text-ink">
                {status.last
                  ? `${formatBackupTime(status.last.created_at)} · ${status.last.kind}`
                  : "Belum ada"}
              </p>
              {status.warning && <p className="mt-0.5 text-xs text-danger">{status.warning}</p>}
              {status.cloud_configured && (
                <p className="mt-1 text-xs text-muted">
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
          {items.map((it) => (
            <button
              key={it.label}
              role="menuitem"
              onClick={() => run(it.action)}
              className={`w-full text-left px-4 py-2 hover:bg-sunken transition-colors ${
                it.sep ? "border-t border-line" : ""
              }`}
            >
              <span className="block text-sm text-ink">{it.label}</span>
              <span className="block text-xs text-muted">{it.hint}</span>
            </button>
          ))}
        </div>
      )}
      {cloudSettings && <CloudSettingsDialog onClose={() => setCloudSettings(false)} onNotice={onNotice} />}
      {cloudRestore && (
        <CloudRestoreDialog
          onClose={() => setCloudRestore(false)}
          onPicked={(info) => {
            setCloudRestore(false);
            onRestorePick(info);
          }}
        />
      )}
    </div>
  );
}
