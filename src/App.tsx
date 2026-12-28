import { useEffect, useRef, useState } from "react";
import { getVersion } from "@tauri-apps/api/app";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { DataMenu, type Notice } from "./components/DataMenu";
import { IncompleteNotice } from "./components/IncompleteNotice";
import { ImportDialog } from "./components/ImportDialog";
import { RestoreDialog } from "./components/RestoreDialog";
import { autoBackup, cacheMissingCovers, closeCheck, cloudSync, fileName, type BackupInfo, type CloseCheck, type ImportPreview } from "./lib/dataApi";
import { CloseBackupDialog } from "./components/CloseBackupDialog";
import type { Book, BookFormData } from "./types";
import { errorMessage, findSeries, matchesFilters, useBookStore, useFilteredBooks } from "./store/bookStore";
import { SeriesEditDialog } from "./components/SeriesEditDialog";
import { UndoToasts } from "./components/UndoToasts";
import { BookCard } from "./components/BookCard";
import { BookGridCard } from "./components/BookGridCard";
import { BookModal } from "./components/BookModal";
import { SeriesView } from "./components/SeriesView";
import { SeriesDetail } from "./components/SeriesDetail";
import { StatsBar } from "./components/StatsBar";
import { Toolbar, type ViewMode } from "./components/Toolbar";
import { ThemeToggle } from "./components/ThemeToggle";
import { Logo } from "./components/Logo";
import { BooksIcon, CloseIcon, PlusIcon } from "./components/icons";

export default function App() {
  const { fetchBooks, reloadBooks, loading, error, clearError, books: allBooks, series: seriesInfo, flushDeletes } = useBookStore();
  // Seri yang sedang diedit di dialog Edit Seri.
  const [editSeriesName, setEditSeriesName] = useState<string | null>(null);
  const editSeries = findSeries(seriesInfo, editSeriesName);

  // Saat jendela ditutup: jalankan penghapusan yang masih menunggu (tombol Batalkan),
  // lalu ingatkan backup kalau data berubah sejak backup terakhir.
  const [closePrompt, setClosePrompt] = useState<CloseCheck | null>(null);
  const allowClose = useRef(false);
  async function closeApp() {
    allowClose.current = true;
    await getCurrentWindow().destroy();
  }
  useEffect(() => {
    let unlisten: (() => void) | undefined;
    let cancelled = false;
    getCurrentWindow()
      .onCloseRequested(async (event) => {
        await flushDeletes();
        if (allowClose.current) return;
        try {
          const check = await closeCheck();
          if (check.changed) {
            event.preventDefault();
            setClosePrompt(check);
          }
        } catch {
          // Pemeriksaan gagal: jangan menahan aplikasi agar tetap bisa ditutup.
        }
      })
      .then((u) => (cancelled ? u() : (unlisten = u)))
      .catch(() => {});
    return () => {
      cancelled = true;
      unlisten?.();
    };
  }, [flushDeletes]);
  const books = useFilteredBooks();
  // Rak & halaman seri menampilkan semua volume, kecuali yang tersaring oleh filter kepemilikan
  // (bawaan: buku yang sudah dijual/dilepas tidak tampil).
  const filterOwnership = useBookStore((s) => s.filterOwnership);
  const shelfBooks = allBooks.filter((b) => matchesFilters(b, "all", null, filterOwnership));
  const [modalOpen, setModalOpen] = useState(false);
  const [editBook, setEditBook] = useState<Book | undefined>();
  const [preset, setPreset] = useState<Partial<BookFormData> | undefined>();
  const [viewMode, setViewMode] = useState<ViewMode>("series"); // dibuka sebagai rak buku per seri
  const [notice, setNotice] = useState<Notice | null>(null);
  const [importPreview, setImportPreview] = useState<ImportPreview | null>(null);
  const [restoreInfo, setRestoreInfo] = useState<BackupInfo | null>(null);
  const [appVersion, setAppVersion] = useState<string | null>(null);

  // Versi dari tauri.conf.json (versi exe yang sedang berjalan).
  useEffect(() => {
    getVersion().then(setAppVersion).catch(() => setAppVersion(null));
  }, []);

  // Notifikasi sukses hilang sendiri; error tetap sampai ditutup.
  useEffect(() => {
    if (notice?.kind !== "success") return;
    const t = setTimeout(() => setNotice(null), 6000);
    return () => clearTimeout(t);
  }, [notice]);
  // Seri yang sedang dibuka di tampilan Seri (null = daftar semua seri).
  const [openSeries, setOpenSeries] = useState<string | null>(null);

  function changeView(v: ViewMode) {
    setViewMode(v);
    setOpenSeries(null);
  }

  function showSeries(name: string | null) {
    setOpenSeries(name);
    window.scrollTo({ top: 0 });
  }

  // Muat koleksi, lalu backup otomatis harian (dilewati kalau sudah ada hari ini
  // atau data tidak berubah). Gagal backup tidak menghalangi pemakaian aplikasi.
  useEffect(() => {
    fetchBooks()
      .then(() => autoBackup())
      .catch((e) => setNotice({ kind: "error", text: `Backup otomatis gagal: ${errorMessage(e)}` }))
      // Sampul yang belum tersimpan lokal (buku baru saat offline, setelah pulihkan, ...).
      .then(() => cacheMissingCovers())
      .then((r) => (r.saved > 0 ? reloadBooks() : undefined))
      .catch(() => {})
      // Unggah antrean ke Cloudflare di latar belakang. Gagal (mis. offline) tidak
      // diberitahukan di sini: statusnya terlihat di menu Data dan dicoba lagi nanti.
      .then(() => cloudSync())
      .catch(() => {});
  }, []);

  function openAdd(initial?: Partial<BookFormData>) {
    setEditBook(undefined);
    setPreset(initial);
    setModalOpen(true);
  }

  function openEdit(book: Book) {
    setEditBook(book);
    setPreset(undefined);
    setModalOpen(true);
  }

  return (
    <div className="min-h-screen bg-paper text-ink">
      <header className="h-14 bg-surface border-b border-line px-6 flex items-center justify-between gap-4">
        <div className="flex items-center gap-3">
          <Logo />
          <h1 className="font-display text-xl font-bold text-ink">Tsundoku</h1>
          <span lang="ja" className="font-display text-sm text-muted" title="tsundoku: menumpuk buku yang belum dibaca">積読</span>
          {appVersion && <span className="text-xs text-muted px-2 py-0.5 border border-line rounded-full">v{appVersion}</span>}
        </div>
        <div className="flex items-center gap-2">
          <IncompleteNotice onOpenSeries={(name) => { setViewMode("series"); showSeries(name); }} />
          <ThemeToggle />
          <DataMenu onNotice={setNotice} onImportPreview={setImportPreview} onRestorePick={setRestoreInfo} />
        </div>
      </header>

      <main className="max-w-5xl mx-auto px-4 py-6">
        {error && (
          <div className="mb-4 flex items-start justify-between gap-3 text-sm text-danger bg-danger-soft border border-danger-line rounded-lg px-4 py-2">
            <span>{error}</span>
            <button onClick={clearError} className="shrink-0 -mr-2 w-7 h-7 flex items-center justify-center rounded opacity-70 hover:opacity-100" title="Tutup" aria-label="Tutup">
              <CloseIcon size={14} />
            </button>
          </div>
        )}
        <StatsBar />
        <Toolbar onAdd={() => openAdd()} viewMode={viewMode} onViewChange={changeView} />

        {loading ? (
          <div className="text-center py-16 text-muted">Memuat koleksi…</div>
        ) : viewMode === "series" && openSeries ? (
          <SeriesDetail
            name={openSeries}
            allBooks={shelfBooks}
            onBack={() => showSeries(null)}
            onEdit={openEdit}
            onAddNext={openAdd}
            onEditSeries={setEditSeriesName}
          />
        ) : allBooks.length === 0 ? (
          <div className="flex flex-col items-center text-center py-16 gap-3">
            <div className="w-16 h-16 rounded-full bg-sunken border border-line flex items-center justify-center text-muted">
              <BooksIcon size={28} />
            </div>
            <div>
              <p className="font-display text-lg font-bold text-ink">Raknya masih kosong</p>
              <p className="text-muted text-sm">Tambahkan buku pertamamu untuk mulai menyusun koleksi.</p>
            </div>
            <button
              onClick={() => openAdd()}
              className="mt-1 h-10 flex items-center gap-2 px-4 bg-accent text-on-accent rounded-lg text-sm font-medium hover:bg-accent-hover transition-colors"
            >
              <PlusIcon />
              Tambah Buku
            </button>
          </div>
        ) : books.length === 0 ? (
          <div className="text-center py-16 text-muted text-sm">
            Tidak ada buku yang cocok dengan pencarian atau filter.
          </div>
        ) : viewMode === "series" ? (
          <SeriesView
            books={books}
            allBooks={shelfBooks}
            onEdit={openEdit}
            onAddNext={openAdd}
            onOpenSeries={showSeries}
            onEditSeries={setEditSeriesName}
          />
        ) : viewMode === "list" ? (
          <div className="space-y-3">
            {books.map((book) => (
              <BookCard key={book.id} book={book} onEdit={openEdit} />
            ))}
          </div>
        ) : (
          <div className="grid grid-cols-3 sm:grid-cols-4 md:grid-cols-5 gap-3">
            {books.map((book) => (
              <BookGridCard key={book.id} book={book} onEdit={openEdit} />
            ))}
          </div>
        )}
      </main>

      {importPreview && (
        <ImportDialog
          preview={importPreview}
          onClose={() => setImportPreview(null)}
          onDone={(r) => {
            setImportPreview(null);
            fetchBooks();
            setNotice({
              kind: "success",
              text: `Import selesai: ${r.added} ditambah, ${r.updated} diperbarui, ${r.skipped} dilewati.`,
            });
          }}
        />
      )}

      {restoreInfo && (
        <RestoreDialog
          info={restoreInfo}
          onClose={() => setRestoreInfo(null)}
          onDone={(r) => {
            setRestoreInfo(null);
            setOpenSeries(null);
            fetchBooks();
            setNotice({
              kind: "success",
              text: `Dipulihkan: ${r.book_count} buku. Isi sebelumnya disimpan di ${fileName(r.backup_path)}.`,
            });
          }}
        />
      )}

      {notice && (
        <div
          role="status"
          className={`fixed bottom-4 right-4 z-50 max-w-sm flex items-start gap-3 rounded-lg px-4 py-3 text-sm shadow-2xl border ${
            notice.kind === "success"
              ? "bg-success-soft border-success-line text-success"
              : "bg-danger-soft border-danger-line text-danger"
          }`}
        >
          <span className="break-all">{notice.text}</span>
          <button onClick={() => setNotice(null)} className="shrink-0 -mr-2 -mt-0.5 w-7 h-7 flex items-center justify-center rounded opacity-70 hover:opacity-100" title="Tutup" aria-label="Tutup">
            <CloseIcon size={14} />
          </button>
        </div>
      )}

      {editSeries && (
        <SeriesEditDialog
          series={editSeries}
          ownedCount={allBooks.filter((b) => b.series?.toLowerCase() === editSeries.name.toLowerCase()).length}
          onClose={() => setEditSeriesName(null)}
          onSaved={(saved) => {
            // Halaman seri yang terbuka ikut nama barunya.
            if (openSeries && openSeries.toLowerCase() === editSeries.name.toLowerCase()) {
              setOpenSeries(saved.name);
            }
            setEditSeriesName(null);
            setNotice({ kind: "success", text: `Seri "${saved.name}" disimpan.` });
          }}
        />
      )}

      <UndoToasts />

      {closePrompt && (
        <CloseBackupDialog
          check={closePrompt}
          onCloseApp={closeApp}
          onCancel={() => setClosePrompt(null)}
        />
      )}

      {modalOpen && (
        <BookModal book={editBook} preset={preset} onClose={() => setModalOpen(false)} />
      )}
    </div>
  );
}
