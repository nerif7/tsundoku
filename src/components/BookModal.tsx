import { useMemo, useRef, useState } from "react";
import {
  kindLabel, languageLabel, ownershipLabel, splitGenre,
  type Book, type BookFormData, type BookKind, type Ownership, type ReadStatus,
} from "../types";
import { useBookStore, errorMessage, findSeries } from "../store/bookStore";
import { parseSeries, formatVolume } from "../lib/series";
import { Dialog } from "./Dialog";
import { Cover } from "./Cover";
import { GenreChips, TagInput } from "./TagInput";
import { CheckIcon, CloseIcon, TrashIcon, UploadIcon } from "./icons";

const statusOptions: { value: ReadStatus; label: string }[] = [
  { value: "unread", label: "Belum Dibaca" },
  { value: "reading", label: "Sedang Dibaca" },
  { value: "finished", label: "Selesai" },
];

interface Props {
  book?: Book;
  /** Isian awal untuk buku baru, mis. dari tombol "+ Volume berikutnya". */
  preset?: Partial<BookFormData>;
  onClose: () => void;
}

const empty: BookFormData = {
  isbn: "", title: "", author: "", publisher: "",
  year: "", pages: "", genre: "", cover_url: "",
  description: "", status: "unread", rating: "", notes: "",
  series: "", volume: "",
  kind: "light_novel", language: "id", ownership: "owned", loaned_to: "",
};

function bookToForm(book: Book): BookFormData {
  return {
    isbn: book.isbn ?? "",
    title: book.title,
    author: book.author ?? "",
    publisher: book.publisher ?? "",
    year: book.year?.toString() ?? "",
    pages: book.pages?.toString() ?? "",
    genre: book.genre ?? "",
    cover_url: book.cover_url ?? "",
    description: book.description ?? "",
    status: book.status,
    rating: book.rating?.toString() ?? "",
    notes: book.notes ?? "",
    series: book.series ?? "",
    volume: book.volume != null ? formatVolume(book.volume) : "",
    kind: book.kind ?? "light_novel",
    language: book.language ?? "id",
    ownership: book.ownership ?? "owned",
    loaned_to: book.loaned_to ?? "",
  };
}

function toFloat(value: string): number | undefined {
  if (!value.trim()) return undefined;
  const n = parseFloat(value.replace(",", "."));
  return Number.isNaN(n) ? undefined : n;
}

/** "" atau input tidak valid -> undefined, selain itu bilangan bulat. */
function toInt(value: string): number | undefined {
  if (!value.trim()) return undefined;
  const n = parseInt(value, 10);
  return Number.isNaN(n) ? undefined : n;
}

export function BookModal({ book, preset, onClose }: Props) {
  const { addBook, updateBook, deleteBook, books, series: allSeries, tags: allTags } = useBookStore();

  // Hapus cukup sekali klik: notifikasi "Batalkan" muncul 5 detik sebelum database diubah.
  function handleDelete() {
    if (!book) return;
    deleteBook(book);
    onClose();
  }
  // Modal di-mount ulang setiap dibuka, jadi isi awal cukup dihitung sekali di sini.
  const [form, setForm] = useState<BookFormData>(() =>
    book ? bookToForm(book) : { ...empty, ...preset }
  );
  // Field seri/volume yang sudah berisi (dari data lama atau preset) atau sudah diketik user
  // tidak ditimpa lagi oleh isian otomatis dari judul.
  const seriesTouched = useRef(!!form.series);
  const volumeTouched = useRef(!!form.volume);

  const seriesNames = useMemo(() => {
    const names = new Set<string>();
    books.forEach((b) => b.series && names.add(b.series));
    return [...names].sort((a, b) => a.localeCompare(b));
  }, [books]);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const fileInputRef = useRef<HTMLInputElement>(null);
  const [hoverRating, setHoverRating] = useState(0);
  const isEdit = !!book;
  // Sampul lokal (`covers\`) berlaku selama link sampul tidak diganti di form.
  const [coverFile, setCoverFile] = useState(book?.cover_file ?? "");
  const localCover = coverFile && form.cover_url === (book?.cover_url ?? "") ? coverFile : null;
  // Seri yang sudah ada menyimpan jenis & genre sendiri (diubah lewat Edit Seri).
  const seriesName = form.series.trim();
  const existingSeries = findSeries(allSeries, seriesName);
  const genreTags = splitGenre(form.genre);

  function handleFilePick(e: React.ChangeEvent<HTMLInputElement>) {
    const file = e.target.files?.[0];
    if (!file) return;
    const reader = new FileReader();
    reader.onload = () => set("cover_url", reader.result as string);
    reader.readAsDataURL(file);
    // Reset so the same file can be re-selected
    e.target.value = "";
  }

  function handleTitleChange(title: string) {
    const parsed = parseSeries(title);
    setForm((f) => {
      const next = { ...f, title };
      if (!seriesTouched.current) {
        // Pakai penulisan seri yang sudah ada kalau cocok (beda huruf besar/kecil saja).
        const existing = parsed
          ? seriesNames.find((n) => n.toLowerCase() === parsed.series.toLowerCase())
          : undefined;
        next.series = existing ?? parsed?.series ?? "";
      }
      if (!volumeTouched.current) {
        next.volume = parsed ? formatVolume(parsed.volume) : "";
      }
      return next;
    });
  }

  function set(field: keyof BookFormData, value: string) {
    setForm((f) => ({ ...f, [field]: value }));
  }

  async function handleSubmit(e: React.FormEvent) {
    e.preventDefault();
    if (saving) return;
    const bookData: Omit<Book, "id"> = {
      isbn: form.isbn || undefined,
      title: form.title,
      author: form.author || undefined,
      publisher: form.publisher || undefined,
      year: toInt(form.year),
      pages: toInt(form.pages),
      // Volume seri yang sudah ada: genre & jenis diatur di seri, tidak dikirim dari sini.
      genre: existingSeries ? undefined : form.genre || undefined,
      cover_url: form.cover_url || undefined,
      // "" = sampul dihapus di form (termasuk sampul lokal tanpa link).
      cover_file: book?.cover_file && !coverFile ? "" : undefined,
      description: form.description || undefined,
      status: form.status,
      rating: toInt(form.rating),
      notes: form.notes || undefined,
      series: form.series.trim() || undefined,
      volume: toFloat(form.volume),
      kind: existingSeries ? undefined : form.kind,
      language: form.language,
      ownership: form.ownership,
      loaned_to: form.ownership === "loaned" ? form.loaned_to.trim() || undefined : undefined,
    };
    setSaving(true);
    setError(null);
    try {
      if (isEdit) {
        await updateBook({ ...bookData, id: book!.id });
      } else {
        await addBook(bookData);
      }
      onClose();
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setSaving(false);
    }
  }

  const inp = "w-full h-10 bg-sunken border border-line rounded-lg px-3 text-sm text-ink placeholder-muted focus:outline-none focus:ring-2 focus:ring-accent focus:border-transparent";
  const lbl = "block text-xs font-medium text-muted mb-1";
  const rating = toInt(form.rating) ?? 0;
  const shownRating = hoverRating || rating;
  const busy = saving;

  const footer = (
    <>
      {isEdit && (
        <button type="button" onClick={handleDelete} disabled={busy}
          title="Hapus buku ini (bisa dibatalkan selama 5 detik)"
          className="h-10 flex items-center gap-2 px-3 rounded-lg text-sm text-danger hover:bg-danger-soft transition-colors disabled:opacity-60">
          <TrashIcon />
          Hapus
        </button>
      )}
      <div className="flex-1" />
      <button type="button" onClick={onClose} disabled={busy}
        className="h-10 px-4 border border-line-strong text-ink-soft rounded-lg text-sm hover:bg-sunken transition-colors disabled:opacity-60">
        Batal
      </button>
      <button type="submit" form="book-form" disabled={busy}
        className="h-10 px-5 bg-accent text-on-accent rounded-lg text-sm font-medium hover:bg-accent-hover transition-colors disabled:opacity-60 disabled:cursor-wait">
        {saving ? "Menyimpan…" : isEdit ? "Simpan" : "Tambah"}
      </button>
    </>
  );

  return (
    <Dialog title={isEdit ? "Edit Buku" : "Tambah Buku"} onClose={onClose} busy={busy} width="max-w-2xl" footer={footer}>
      <form id="book-form" onSubmit={handleSubmit} className="space-y-5">

        {/* Sampul + data utama */}
        <div className="flex gap-5">
          <div className="shrink-0 w-28 space-y-2">
            <Cover
              url={form.cover_url || undefined}
              file={localCover}
              title={form.series || form.title || "?"}
              label={form.cover_url || localCover ? undefined : (form.volume || undefined)}
              className="w-28 h-42 rounded-md border border-line"
              initialClass="text-4xl"
            />
            <button
              type="button"
              onClick={() => fileInputRef.current?.click()}
              className="w-full h-8 flex items-center justify-center gap-1.5 rounded-lg border border-line text-xs text-ink-soft hover:bg-sunken transition-colors"
              title="Pilih gambar dari file"
            >
              <UploadIcon size={14} />
              Pilih file
            </button>
            {(form.cover_url || localCover) && (
              <button
                type="button"
                onClick={() => { set("cover_url", ""); setCoverFile(""); }}
                className="w-full h-7 flex items-center justify-center gap-1 text-xs text-muted hover:text-danger transition-colors"
              >
                <CloseIcon size={12} />
                Hapus sampul
              </button>
            )}
            <input ref={fileInputRef} type="file" accept="image/*" className="hidden" onChange={handleFilePick} />
          </div>

          <div className="flex-1 min-w-0 space-y-4">
            <div>
              <label htmlFor="bm-title" className={lbl}>
                Judul <span className="text-danger">*</span>
              </label>
              <input id="bm-title" required autoFocus={!isEdit} className={inp + " font-display text-base"} value={form.title}
                placeholder={form.series ? `${form.series} ${form.volume}` : undefined}
                onChange={(e) => handleTitleChange(e.target.value)} />
            </div>

            <div className="grid grid-cols-4 gap-3">
              <div className="col-span-3">
                <label htmlFor="bm-series" className={lbl}>Seri</label>
                <input id="bm-series" className={inp} value={form.series} list="series-names"
                  placeholder="Kosongkan kalau bukan seri"
                  onChange={(e) => { seriesTouched.current = true; set("series", e.target.value); }} />
                <datalist id="series-names">
                  {seriesNames.map((n) => <option key={n} value={n} />)}
                </datalist>
              </div>
              <div>
                <label htmlFor="bm-volume" className={lbl}>Volume</label>
                <input id="bm-volume" type="number" min={0} step="any" className={inp} value={form.volume}
                  onChange={(e) => { volumeTouched.current = true; set("volume", e.target.value); }} />
              </div>
            </div>
            {!isEdit && (!seriesTouched.current || !volumeTouched.current) && form.series && (
              <p className="-mt-2 text-xs text-muted">Seri & volume diisi otomatis dari judul. Ubah kalau kurang tepat.</p>
            )}

            <div className="grid grid-cols-2 gap-3">
              <div>
                <label htmlFor="bm-author" className={lbl}>Penulis</label>
                <input id="bm-author" className={inp} value={form.author}
                  onChange={(e) => set("author", e.target.value)} />
              </div>
              <div>
                <label htmlFor="bm-publisher" className={lbl}>Penerbit</label>
                <input id="bm-publisher" className={inp} value={form.publisher}
                  onChange={(e) => set("publisher", e.target.value)} />
              </div>
            </div>
          </div>
        </div>

        {/* URL sampul */}
        <div>
          <label htmlFor="bm-cover" className={lbl}>URL sampul</label>
          <input id="bm-cover" className={inp} value={form.cover_url.startsWith("data:") ? "" : form.cover_url}
            onChange={(e) => set("cover_url", e.target.value)}
            placeholder={form.cover_url.startsWith("data:") ? "Memakai gambar dari file" : "Tempel URL gambar…"} />
          {form.cover_url.startsWith("data:") && (
            <p className="mt-1 flex items-center gap-1 text-xs text-success"><CheckIcon size={12} /> Gambar lokal tersimpan</p>
          )}
        </div>

        {/* Status + rating */}
        <div className="grid grid-cols-[1fr_auto] gap-x-6 gap-y-1 items-end">
          <span className={lbl + " mb-0"}>Status</span>
          <span className={lbl + " mb-0"}>Rating</span>
          <div role="radiogroup" aria-label="Status" className="flex gap-1.5">
            {statusOptions.map((o) => {
              const active = form.status === o.value;
              return (
                <button key={o.value} type="button" role="radio" aria-checked={active}
                  onClick={() => set("status", o.value)}
                  className={`flex-1 h-10 px-3 rounded-lg border text-sm font-medium transition-colors ${
                    active
                      ? "bg-ink text-surface border-ink"
                      : "text-ink-soft border-line hover:border-line-strong hover:text-ink"
                  }`}>
                  {o.label}
                </button>
              );
            })}
          </div>
          <div className="h-10 flex items-center" onMouseLeave={() => setHoverRating(0)}>
            {[1, 2, 3, 4, 5].map((n) => (
              <button key={n} type="button"
                onClick={() => set("rating", rating === n ? "" : String(n))}
                onMouseEnter={() => setHoverRating(n)}
                aria-label={`${n} bintang`}
                aria-pressed={rating === n}
                title={rating === n ? "Klik lagi untuk menghapus rating" : `${n} bintang`}
                className={`w-8 h-10 text-2xl leading-none transition-colors ${n <= shownRating ? "text-star" : "text-line-strong hover:text-muted"}`}>
                ★
              </button>
            ))}
          </div>
        </div>

        {/* Jenis & genre: milik seri kalau seri-nya sudah ada */}
        {existingSeries ? (
          <div className="rounded-lg border border-line bg-sunken/50 px-3 py-2.5 text-sm">
            <p className="text-ink-soft">
              <span className="text-muted">Jenis & genre mengikuti seri </span>
              <span className="font-medium text-ink">{existingSeries.name}</span>
              <span className="text-muted">: </span>
              {kindLabel[existingSeries.kind ?? "light_novel"]}
            </p>
            {existingSeries.tags.length > 0 ? (
              <div className="mt-1.5"><GenreChips tags={existingSeries.tags} size="xs" /></div>
            ) : (
              <p className="mt-0.5 text-xs text-muted">Seri ini belum punya genre.</p>
            )}
            <p className="mt-1.5 text-xs text-muted">Ubah lewat tombol "Edit seri" di halaman seri.</p>
          </div>
        ) : (
          <div className="grid grid-cols-[10rem_1fr] gap-3">
            <div>
              <label htmlFor="bm-kind" className={lbl}>Jenis</label>
              <select id="bm-kind" className={inp} value={form.kind}
                onChange={(e) => set("kind", e.target.value as BookKind)}>
                {Object.entries(kindLabel).map(([v, l]) => <option key={v} value={v}>{l}</option>)}
              </select>
            </div>
            <div>
              <label htmlFor="bm-genre" className={lbl}>
                Genre{seriesName && <span className="font-normal"> (untuk seri baru "{seriesName}")</span>}
              </label>
              <TagInput id="bm-genre" value={genreTags} suggestions={allTags}
                onChange={(t) => set("genre", t.join(", "))} />
            </div>
          </div>
        )}

        {/* Kepemilikan & edisi */}
        <div className="grid grid-cols-3 gap-3">
          <div>
            <label htmlFor="bm-ownership" className={lbl}>Kepemilikan</label>
            <select id="bm-ownership" className={inp} value={form.ownership}
              onChange={(e) => set("ownership", e.target.value as Ownership)}>
              {Object.entries(ownershipLabel).map(([v, l]) => <option key={v} value={v}>{l}</option>)}
            </select>
          </div>
          {form.ownership === "loaned" ? (
            <div>
              <label htmlFor="bm-loaned" className={lbl}>Dipinjam oleh</label>
              <input id="bm-loaned" className={inp} value={form.loaned_to} placeholder="Nama peminjam"
                onChange={(e) => set("loaned_to", e.target.value)} />
            </div>
          ) : <div />}
          <div>
            <label htmlFor="bm-language" className={lbl}>Bahasa edisi</label>
            <select id="bm-language" className={inp} value={form.language}
              onChange={(e) => set("language", e.target.value)}>
              {Object.entries(languageLabel).map(([v, l]) => <option key={v} value={v}>{l}</option>)}
              {!(form.language in languageLabel) && <option value={form.language}>{form.language}</option>}
            </select>
          </div>
        </div>

        {/* Detail */}
        <div className="grid grid-cols-4 gap-3">
          <div>
            <label htmlFor="bm-year" className={lbl}>Tahun</label>
            <input id="bm-year" type="number" min={0} max={9999} className={inp} value={form.year}
              onChange={(e) => set("year", e.target.value)} />
          </div>
          <div>
            <label htmlFor="bm-pages" className={lbl}>Halaman</label>
            <input id="bm-pages" type="number" min={0} className={inp} value={form.pages}
              onChange={(e) => set("pages", e.target.value)} />
          </div>
          <div className="col-span-2">
            <label htmlFor="bm-isbn" className={lbl}>ISBN</label>
            <input id="bm-isbn" className={inp} value={form.isbn} placeholder="mis. 9786026383457"
              onChange={(e) => set("isbn", e.target.value)} />
          </div>
        </div>

        <div>
          <label htmlFor="bm-notes" className={lbl}>Catatan</label>
          <textarea id="bm-notes" rows={3} className={inp + " h-auto py-2 resize-none"} value={form.notes}
            onChange={(e) => set("notes", e.target.value)} />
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
