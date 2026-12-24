import { useEffect, useState } from "react";
import {
  cloudDownloadBackup, cloudListBackups, formatBackupTime,
  type BackupInfo, type RemoteBackup,
} from "../lib/dataApi";
import { errorMessage } from "../store/bookStore";
import { Dialog } from "./Dialog";

interface Props {
  onClose: () => void;
  /** Backup sudah diunduh dan diperiksa; lanjut ke konfirmasi Pulihkan yang biasa. */
  onPicked: (info: BackupInfo) => void;
}

const kindLabel: Record<RemoteBackup["kind"], string> = {
  otomatis: "otomatis",
  tutup: "saat tutup",
  manual: "manual",
};

/** Pilih snapshot di Cloudflare R2 untuk dipulihkan (mis. di laptop baru). */
export function CloudRestoreDialog({ onClose, onPicked }: Props) {
  const [items, setItems] = useState<RemoteBackup[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [downloading, setDownloading] = useState<string | null>(null);

  useEffect(() => {
    cloudListBackups().then(setItems).catch((e) => setError(errorMessage(e)));
  }, []);

  async function pick(key: string) {
    if (downloading) return;
    setDownloading(key);
    setError(null);
    try {
      onPicked(await cloudDownloadBackup(key));
    } catch (e) {
      setError(errorMessage(e));
      setDownloading(null);
    }
  }

  return (
    <Dialog title="Pulihkan dari Cloudflare" onClose={onClose} busy={!!downloading}>
      <p className="text-sm text-ink-soft -mt-1 mb-3">
        Pilih backup. File diunduh dulu, lalu kamu masih bisa melihat isinya sebelum koleksi diganti.
      </p>
      {items === null && !error && <p className="text-sm text-muted py-6 text-center">Membaca isi bucket…</p>}
      {items && items.length === 0 && (
        <p className="text-sm text-muted py-6 text-center">Belum ada backup di Cloudflare.</p>
      )}
      {items && items.length > 0 && (
        <ul className="max-h-80 overflow-y-auto -mx-1 divide-y divide-line">
          {items.map((b) => (
            <li key={b.key}>
              <button onClick={() => pick(b.key)} disabled={!!downloading}
                className="w-full flex items-center justify-between gap-3 px-2 py-2.5 rounded-lg text-left hover:bg-sunken disabled:opacity-60">
                <span>
                  <span className="block text-sm text-ink">{formatBackupTime(b.created_at)}</span>
                  <span className="block text-xs text-muted">{kindLabel[b.kind]} · {Math.max(1, Math.round(b.size / 1024))} KB</span>
                </span>
                <span className="text-xs text-accent">{downloading === b.key ? "Mengunduh…" : "Pilih"}</span>
              </button>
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
