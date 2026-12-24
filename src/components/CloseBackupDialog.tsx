import { useState } from "react";
import { backupOnClose, cloudSyncWithin, type CloseCheck } from "../lib/dataApi";
import { errorMessage } from "../store/bookStore";
import { Dialog } from "./Dialog";

interface Props {
  check: CloseCheck;
  /** Tutup aplikasi sekarang (tanpa bertanya lagi). */
  onCloseApp: () => Promise<void>;
  /** Batal: aplikasi tetap terbuka. */
  onCancel: () => void;
}

/** Pengingat saat aplikasi ditutup dan ada perubahan sejak backup terakhir. */
export function CloseBackupDialog({ check, onCloseApp, onCancel }: Props) {
  const [busy, setBusy] = useState(false);
  const [step, setStep] = useState("Membuat backup…");
  const [error, setError] = useState<string | null>(null);

  async function backupAndClose() {
    setBusy(true);
    setError(null);
    try {
      await backupOnClose();
      // Unggah ke Cloudflare paling lama 15 detik; kalau belum selesai atau offline,
      // aplikasi tetap ditutup dan unggahan dicoba lagi saat dibuka berikutnya.
      setStep("Mengunggah ke Cloudflare…");
      await cloudSyncWithin(15_000).catch(() => "gagal");
      await onCloseApp();
    } catch (e) {
      setError(errorMessage(e));
      setBusy(false);
    }
  }

  async function closeWithoutBackup() {
    setBusy(true);
    await onCloseApp();
  }

  const footer = (
    <>
      <button type="button" onClick={onCancel} disabled={busy}
        className="h-10 px-4 rounded-lg text-sm text-ink-soft hover:bg-sunken transition-colors disabled:opacity-60">
        Batal
      </button>
      <div className="flex-1" />
      <button type="button" onClick={closeWithoutBackup} disabled={busy}
        className="h-10 px-4 border border-line-strong text-ink-soft rounded-lg text-sm hover:bg-sunken transition-colors disabled:opacity-60">
        Tutup tanpa backup
      </button>
      <button type="button" onClick={backupAndClose} disabled={busy} autoFocus
        className="h-10 px-5 bg-accent text-on-accent rounded-lg text-sm font-medium hover:bg-accent-hover transition-colors disabled:opacity-60 disabled:cursor-wait">
        {busy ? step : "Backup & tutup"}
      </button>
    </>
  );

  return (
    <Dialog title="Backup sebelum keluar?" onClose={onCancel} busy={busy} footer={footer}>
      <p className="text-sm text-ink">Ada perubahan sejak backup terakhir:</p>
      <p className="mt-1 text-sm font-medium text-ink">{check.summary}</p>
      <p className="mt-3 text-xs text-muted">
        Backup disimpan di folder <span className="font-medium">backup</span> di sebelah database.
        Kalau tidak di-backup sekarang, perubahan ini tetap ikut backup otomatis saat aplikasi dibuka lagi.
      </p>
      {error && (
        <p className="mt-3 text-sm text-danger bg-danger-soft border border-danger-line rounded-lg px-3 py-2">
          Backup gagal: {error}. Database tidak diubah; kamu bisa mencoba lagi atau tutup tanpa backup.
        </p>
      )}
    </Dialog>
  );
}
