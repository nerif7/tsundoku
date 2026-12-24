import { splitGenre, type Book } from "../types";
import { useBookStore } from "../store/bookStore";
import { StatusBadge } from "./StatusBadge";
import { Cover } from "./Cover";
import { GenreChips } from "./TagInput";
import { OwnershipBadge } from "./OwnershipBadge";
import { EditIcon, TrashIcon } from "./icons";
import { formatVolume } from "../lib/series";

interface Props {
  book: Book;
  onEdit: (book: Book) => void;
}

export function BookCard({ book, onEdit }: Props) {
  const deleteBook = useBookStore((s) => s.deleteBook);

  const meta = [book.year, book.pages != null ? `${book.pages} hal` : null].filter(Boolean);

  return (
    <article className="group bg-surface rounded-lg border border-line flex gap-4 p-3 hover:border-line-strong transition-colors">
      <button
        onClick={() => onEdit(book)}
        aria-label={`Edit ${book.title}`}
        className="shrink-0 rounded-md focus:outline-none focus-visible:ring-2 focus-visible:ring-accent"
      >
        <Cover url={book.cover_url} file={book.cover_file} title={book.title} className="w-16 h-24 rounded-md" />
      </button>

      <div className="flex-1 min-w-0 flex flex-col gap-1 py-0.5">
        <div className="flex items-start justify-between gap-3">
          <h3 className="font-display font-semibold text-ink text-base leading-snug line-clamp-2">
            {book.title}
          </h3>
          <StatusBadge status={book.status} />
        </div>

        {book.author && <p className="text-sm text-muted truncate">{book.author}</p>}

        <div className="flex items-center gap-2 flex-wrap text-xs text-muted">
          {book.volume != null && (
            <span className="bg-sunken border border-line text-ink font-medium px-2 py-0.5 rounded-full" title={book.series}>
              Vol. {formatVolume(book.volume)}
            </span>
          )}
          <OwnershipBadge book={book} />
          <GenreChips tags={splitGenre(book.genre)} size="xs" />
          {meta.length > 0 && <span>{meta.join(" · ")}</span>}
        </div>

        {book.rating != null && book.rating > 0 && (
          <p className="text-sm tracking-wider mt-auto" aria-label={`Rating ${book.rating} dari 5`}>
            <span className="text-star">{"★".repeat(Math.min(book.rating, 5))}</span>
            <span className="text-line-strong">{"★".repeat(Math.max(5 - book.rating, 0))}</span>
          </p>
        )}
      </div>

      <div className="shrink-0 flex flex-col gap-1">
        <button
          onClick={() => onEdit(book)}
          className="w-9 h-9 flex items-center justify-center text-muted hover:text-ink hover:bg-sunken rounded-lg transition-colors"
          title="Edit"
          aria-label="Edit"
        >
          <EditIcon />
        </button>
        <button
          onClick={() => deleteBook(book)}
          className="w-9 h-9 flex items-center justify-center rounded-lg text-muted hover:text-danger hover:bg-danger-soft transition-colors"
          title="Hapus (bisa dibatalkan selama 5 detik)"
          aria-label="Hapus"
        >
          <TrashIcon />
        </button>
      </div>
    </article>
  );
}
