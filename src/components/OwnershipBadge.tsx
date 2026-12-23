import type { Book } from "../types";

/** Badge kecil untuk buku yang tidak sekadar "dimiliki". Buku milik sendiri tanpa badge. */
export function OwnershipBadge({ book }: { book: Book }) {
  const o = book.ownership ?? "owned";
  if (o === "owned") return null;
  const text =
    o === "loaned" ? (book.loaned_to ? `Dipinjam: ${book.loaned_to}` : "Dipinjamkan")
    : o === "wishlist" ? "Wishlist"
    : "Dijual";
  return (
    <span
      title={o === "loaned" ? "Sedang dipinjamkan" : undefined}
      className="inline-block max-w-full truncate text-xs font-medium px-2 py-0.5 rounded-full border border-dashed border-line-strong text-ink-soft whitespace-nowrap"
    >
      {text}
    </span>
  );
}
