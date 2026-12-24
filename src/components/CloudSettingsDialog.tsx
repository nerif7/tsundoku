import { useEffect, useState } from "react";
import { cloudClear, cloudInfo, cloudSave, cloudSync, cloudTest, type CloudInfo } from "../lib/dataApi";
import { errorMessage } from "../store/bookStore";
import { Dialog } from "./Dialog";
import type { Notice } from "./DataMenu";

interface Props {
  onClose: () => void;
  onNotice: (n: Notice) => void;
}

/**
 * Pengaturan Cloudflare R2. Kunci (Access Key ID + Secret) dikirim ke Rust hanya saat
 * disimpan, lalu disimpan di Windows Credential Manager; tidak pernah dibaca balik ke sini.
 */
export function CloudSettingsDialog({ onClose, onNotice }: Props) {
  const [info, setInfo] = useState<CloudInfo | null>(null);
  const [accountId, setAccountId] = useState("");
  const [bucket, setBucket] = useState("tsundoku");
  const [changeKeys, setChangeKeys] = useState(false);
  const [keyId, setKeyId] = useState("");
  const [secret, setSecret] = useState("");
  const [busy, setBusy] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [confirmClear, setConfirmClear] = useState(false);

  useEffect(() => {
    cloudInfo()
      .then((i) => {
        setInfo(i);
        if (i.account_id) setAccountId(i.account_id);
        if (i.bucket) setBucket(i.bucket);
        setChangeKeys(!i.has_keys);
      })
      .catch((e) => setError(errorMessage(e)));
  }, []);

  useEffect(() => {
    if (!confirmClear) return;
    const t = setTimeout(() => setConfirmClear(false), 4000);
    return () => clearTimeout(t);
  }, [confirmClear]);

  async function save(e: React.FormEvent) {
    e.preventDefault();
    if (busy) return;
    setError(null);
    try {
      setBusy("Menyimpan…");
      await cloudSave(accountId, bucket, changeKeys ? keyId : undefined, changeKeys ? secret : undefined);
      setKeyId("");
      setSecret("");
      setBusy("Menguji koneksi…");
      await cloudTest();
      setBusy("Mengunggah backup…");
      const r = await cloudSync();
      onNotice({
        kind: "success",
        text: r && r.uploaded > 0
          ? `Tersambung ke Cloudflare. ${r.uploaded} backup diunggah.`
          : "Tersambung ke Cloudflare. Semua backup sudah terunggah.",
      });
      onClose();
    } catch (err) {
      setError(errorMessage(err));
      setBusy(null);
      // Pengaturan mungkin sudah tersimpan walau uji/unggah gagal.
      cloudInfo().then((i) => { setInfo(i); setChangeKeys(!i.has_keys); }).catch(() => {});
    }
  }

  async function clear() {
    if (!confirmClear) {
      setConfirmClear(true);
      return;
    }
    setBusy("Menghapus…");
    try {
      await cloudClear();
      onNotice({ kind: "success", text: "Pengaturan Cloudflare dan kuncinya dihapus dari komputer ini. Isi bucket tidak disentuh." });
      onClose();
    } catch (err) {
      setError(errorMessage(err));
      setBusy(null);
    }
  }

  const inp = "w-full h-10 bg-sunken border border-line rounded-lg px-3 text-sm text-ink placeholder-muted focus:outline-none focus:ring-2 focus:ring-accent focus:border-transparent";
  const lbl = "block text-xs font-medium text-muted mb-1";
  const configured = !!(info?.account_id && info?.bucket && info?.has_keys);

  const footer = (
    <>
      {configured && (
        <button type="button" onClick={clear} disabled={!!busy}
          className={`h-10 px-3 rounded-lg text-sm transition-colors disabled:opacity-60 ${
            confirmClear ? "bg-danger-solid text-white font-medium" : "text-danger hover:bg-danger-soft"
          }`}>
          {confirmClear ? "Yakin hapus?" : "Hapus pengaturan"}
        </button>
      )}
      <div className="flex-1" />
      <button type="button" onClick={onClose} disabled={!!busy}
        className="h-10 px-4 border border-line-strong text-ink-soft rounded-lg text-sm hover:bg-sunken transition-colors disabled:opacity-60">
        Batal
      </button>
      <button type="submit" form="cloud-form" disabled={!!busy || !info}
        className="h-10 px-5 bg-accent text-on-accent rounded-lg text-sm font-medium hover:bg-accent-hover transition-colors disabled:opacity-60 disabled:cursor-wait">
        {busy ?? "Simpan & uji"}
      </button>
    </>
  );

  return (
    <Dialog title="Cloudflare R2" onClose={onClose} busy={!!busy} footer={footer}>
      <form id="cloud-form" onSubmit={save} className="space-y-4" autoComplete="off">
        <p className="text-sm text-ink-soft -mt-1">
          Setiap backup juga diunggah ke bucket privat di Cloudflare R2, sebagai salinan di luar laptop.
        </p>

        <div>
          <label htmlFor="cl-account" className={lbl}>Account ID</label>
          <input id="cl-account" className={inp + " font-mono"} value={accountId} required spellCheck={false}
            placeholder="32 karakter, mis. 0123456789abcdef…" onChange={(e) => setAccountId(e.target.value.trim())} />
          <p className="mt-1 text-xs text-muted">
            Ada di alamat dashboard: dash.cloudflare.com/<span className="font-medium">Account ID</span>/…
          </p>
        </div>

        <div>
          <label htmlFor="cl-bucket" className={lbl}>Bucket</label>
          <input id="cl-bucket" className={inp + " font-mono"} value={bucket} required spellCheck={false}
            onChange={(e) => setBucket(e.target.value.trim())} />
        </div>

        {changeKeys ? (
          <div className="space-y-3 rounded-lg border border-line p-3">
            <p className="text-xs text-muted">
              Dari R2 → <span className="font-medium">Manage API tokens</span> → token dengan izin
              <span className="font-medium"> Object Read & Write</span> untuk bucket ini saja.
              Disimpan di Windows Credential Manager, tidak di database atau backup.
            </p>
            <div>
              <label htmlFor="cl-key" className={lbl}>Access Key ID</label>
              <input id="cl-key" className={inp + " font-mono"} value={keyId} required spellCheck={false}
                autoComplete="off" onChange={(e) => setKeyId(e.target.value.trim())} />
            </div>
            <div>
              <label htmlFor="cl-secret" className={lbl}>Secret Access Key</label>
              <input id="cl-secret" type="password" className={inp + " font-mono"} value={secret} required
                autoComplete="new-password" onChange={(e) => setSecret(e.target.value.trim())} />
            </div>
            {info?.has_keys && (
              <button type="button" onClick={() => { setChangeKeys(false); setKeyId(""); setSecret(""); }}
                className="text-xs text-muted hover:text-ink underline">
                Batal ganti, pakai kunci yang tersimpan
              </button>
            )}
          </div>
        ) : (
          <div className="flex items-center justify-between gap-3 rounded-lg border border-line px-3 py-2.5">
            <p className="text-sm text-ink-soft">Kunci tersimpan di Windows Credential Manager.</p>
            <button type="button" onClick={() => setChangeKeys(true)}
              className="shrink-0 h-8 px-3 rounded-lg text-sm border border-line text-ink-soft hover:bg-sunken">
              Ganti kunci
            </button>
          </div>
        )}

        {error && (
          <p className="text-sm text-danger bg-danger-soft border border-danger-line rounded-lg px-3 py-2">{error}</p>
        )}
      </form>
    </Dialog>
  );
}
