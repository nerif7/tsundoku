import type { Book } from "../types";
import { StatusBadge } from "./StatusBadge";
import { Cover } from "./Cover";
import { OwnershipBadge } from "./OwnershipBadge";
import { formatVolume } from "../lib/series";

interface Props {
  book: Book;
  onEdit: (book: Book) => void;
}

export function BookGridCard({ book, onEdit }: Props) {
  return (
    <button
      onClick={() => onEdit(book)}
      title={book.title}
      className="group flex flex-col text-left bg-surface rounded-lg border border-line overflow-hidden hover:border-line-strong hover:-translate-y-0.5 transition-all focus:outline-none focus-visible:ring-2 focus-visible:ring-accent"
    >
      <div className="relative">
        {book.volume != null && (
          <span className="absolute top-1.5 left-1.5 z-10 text-xs font-medium bg-surface/90 text-ink px-1.5 py-0.5 rounded">
            Vol. {formatVolume(book.volume)}
          </span>
        )}
        <Cover
          url={book.cover_url}
          file={book.cover_file}
          title={book.title}
          className="aspect-[2/3]"
          initialClass="text-4xl"
          imgClassName="group-hover:scale-[1.03] transition-transform duration-300"
        />
      </div>

      <div className="p-2 space-y-1.5">
        <p className="font-display text-sm font-semibold text-ink line-clamp-2 leading-snug">
          {book.title}
        </p>
        {book.author && <p className="text-xs text-muted truncate">{book.author}</p>}
        <div className="flex flex-wrap gap-1">
          <StatusBadge status={book.status} />
          <OwnershipBadge book={book} />
        </div>
      </div>
    </button>
  );
}
