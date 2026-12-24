import { useBookStore } from "../store/bookStore";

export function StatsBar() {
  const all = useBookStore((s) => s.books);
  // Statistik koleksi hanya menghitung buku yang dimiliki (termasuk yang sedang dipinjamkan).
  const books = all.filter((b) => (b.ownership ?? "owned") === "owned" || b.ownership === "loaned");
  const wishlist = all.filter((b) => b.ownership === "wishlist").length;
  const loaned = all.filter((b) => b.ownership === "loaned").length;
  const total = books.length;
  const finished = books.filter((b) => b.status === "finished").length;
  const reading  = books.filter((b) => b.status === "reading").length;
  const unread   = books.filter((b) => b.status === "unread").length;

  if (!total) return null;

  const pct = Math.round((finished / total) * 100);
  const stats = [
    { label: "Total buku",    value: total,    cls: "text-ink" },
    { label: "Selesai",       value: finished, cls: "text-success" },
    { label: "Sedang dibaca", value: reading,  cls: "text-info" },
    { label: "Antrian",       value: unread,   cls: "text-ink" },
  ];

  return (
    <section aria-label="Statistik koleksi" className="grid grid-cols-3 sm:grid-cols-5 gap-3 mb-4">
      {stats.map((s) => (
        <div key={s.label} className="bg-surface border border-line rounded-lg px-4 py-3">
          <div className="text-xs text-muted">{s.label}</div>
          <div className={`font-display text-2xl font-bold leading-tight ${s.cls}`}>{s.value}</div>
          {s.label === "Total buku" && (wishlist > 0 || loaned > 0) && (
            <div className="text-[11px] text-muted mt-0.5">
              {[loaned > 0 ? `${loaned} dipinjamkan` : null, wishlist > 0 ? `+${wishlist} wishlist` : null]
                .filter(Boolean)
                .join(" · ")}
            </div>
          )}
        </div>
      ))}
      <div className="bg-surface border border-line rounded-lg px-4 py-3">
        <div className="text-xs text-muted">Progres</div>
        <div className="font-display text-2xl font-bold leading-tight text-accent">{pct}%</div>
        <div
          className="mt-1.5 h-1 bg-sunken rounded-full overflow-hidden"
          role="progressbar"
          aria-valuenow={pct}
          aria-valuemin={0}
          aria-valuemax={100}
          aria-label="Persentase buku selesai"
        >
          <div className="h-full bg-accent" style={{ width: `${pct}%` }} />
        </div>
      </div>
    </section>
  );
}
