import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  type Loaded,
  LoginNeeded,
  buildLibrary,
  cachedSnapshot,
  fetchSnapshot,
  fmtExportedAt,
  search,
} from "./data";
import { useRoute } from "./router";
import { BottomNav, Empty, Icon } from "./components/ui";
import { Shelf } from "./screens/Shelf";
import { SeriesDetail } from "./screens/SeriesDetail";
import { BookDetail } from "./screens/BookDetail";
import { AllBooks, Results, Wishlist } from "./screens/Lists";

type Problem = { kind: "login" | "offline" | "error"; message?: string } | null;

const REFRESH_AFTER_MS = 5 * 60 * 1000;

export default function App() {
  const route = useRoute();
  const [loaded, setLoaded] = useState<Loaded | null>(null);
  const [problem, setProblem] = useState<Problem>(null);
  const [busy, setBusy] = useState(true);
  const [query, setQuery] = useState("");
  const lastTab = useRef<"rak" | "semua" | "wishlist">("rak");

  const refresh = useCallback(async () => {
    setBusy(true);
    try {
      setLoaded(await fetchSnapshot());
      setProblem(null);
    } catch (e) {
      if (e instanceof LoginNeeded) setProblem({ kind: "login" });
      else if (e instanceof TypeError) setProblem({ kind: "offline" });
      else setProblem({ kind: "error", message: e instanceof Error ? e.message : String(e) });
    } finally {
      setBusy(false);
    }
  }, []);

  // Tampilkan salinan terakhir dulu (cepat, juga saat offline), lalu ambil yang baru.
  useEffect(() => {
    let alive = true;
    cachedSnapshot().then((c) => {
      if (alive && c) setLoaded((cur) => cur ?? c);
    });
    refresh();
    return () => {
      alive = false;
    };
  }, [refresh]);

  // Kembali ke aplikasi setelah lama di latar belakang: ambil data terbaru.
  useEffect(() => {
    const onVisible = () => {
      if (document.visibilityState !== "visible") return;
      if (!loaded || Date.now() - loaded.fetchedAt > REFRESH_AFTER_MS) refresh();
    };
    document.addEventListener("visibilitychange", onVisible);
    return () => document.removeEventListener("visibilitychange", onVisible);
  }, [loaded, refresh]);

  const lib = useMemo(() => (loaded ? buildLibrary(loaded.snapshot) : null), [loaded]);
  const results = useMemo(() => (lib && query.trim() ? search(lib, query) : null), [lib, query]);

  if (route.name === "rak" || route.name === "semua" || route.name === "wishlist") lastTab.current = route.name;
  const isMain = route.name === "rak" || route.name === "semua" || route.name === "wishlist";

  if (!lib) {
    return (
      <div className="pt-safe mx-auto max-w-xl">
        <Brand />
        {busy ? (
          <Empty>Memuat koleksi…</Empty>
        ) : (
          <div className="px-6 py-14 text-center text-[13px] leading-relaxed text-muted">
            <ProblemText problem={problem} />
            <button onClick={problem?.kind === "login" ? () => location.reload() : refresh}
              className="mt-4 rounded-lg bg-accent px-4 py-2 text-[13px] font-medium text-on-accent">
              {problem?.kind === "login" ? "Masuk lagi" : "Coba lagi"}
            </button>
          </div>
        )}
      </div>
    );
  }

  const source = loaded!;
  const stale = problem != null;

  return (
    <div className="mx-auto max-w-xl pb-[calc(70px+env(safe-area-inset-bottom))]">
      {isMain ? (
        <header className="pt-safe sticky top-0 z-10 border-b border-line bg-paper px-4 pb-2.5">
          <div className="flex items-baseline gap-1.5 pt-2">
            <b className="font-display text-xl font-bold">Tsundoku</b>
            <span className="text-xs text-muted">積読</span>
            <button
              onClick={refresh}
              className="ml-auto flex items-center gap-1 text-[10.5px] text-muted"
              aria-label="Ambil data terbaru"
            >
              <i className={`h-1.5 w-1.5 rounded-full ${busy ? "animate-pulse bg-muted" : stale ? "bg-warn" : "bg-success"}`} />
              {source.snapshot.exported_at ? `Data per ${fmtExportedAt(source.snapshot.exported_at)}` : "Data"}
              <Icon.refresh className={`ml-0.5 h-3 w-3 ${busy ? "animate-spin" : ""}`} />
            </button>
          </div>
          <label className="mt-2 flex h-[38px] items-center gap-2 rounded-[10px] border border-line bg-surface px-3 text-muted">
            <Icon.search className="h-4 w-4 shrink-0" />
            <input
              value={query}
              onChange={(e) => setQuery(e.target.value)}
              placeholder="Cari judul, seri, penulis, ISBN…"
              enterKeyHint="search"
              className="min-w-0 flex-1 bg-transparent text-[13.5px] text-ink outline-none placeholder:text-muted"
            />
            {query && (
              <button onClick={() => setQuery("")} aria-label="Hapus pencarian" className="-mr-1 p-1">
                <Icon.x className="h-4 w-4" />
              </button>
            )}
          </label>
        </header>
      ) : (
        <div className="pt-safe" />
      )}

      {stale && isMain && (
        <div className="mx-3 mt-2.5 flex items-center gap-2 rounded-xl bg-warn-soft px-3 py-2 text-[12px] leading-snug text-warn">
          <div className="flex-1">
            <ProblemText problem={problem} cached />
          </div>
          {problem?.kind === "login" && (
            <button onClick={() => location.reload()} className="shrink-0 rounded-lg bg-warn-solid px-2.5 py-1 text-[12px] font-medium text-white">
              Masuk lagi
            </button>
          )}
        </div>
      )}

      {isMain && results ? (
        <Results lib={lib} books={results} />
      ) : route.name === "rak" ? (
        <Shelf lib={lib} />
      ) : route.name === "semua" ? (
        <AllBooks lib={lib} />
      ) : route.name === "wishlist" ? (
        <Wishlist lib={lib} />
      ) : route.name === "seri" ? (
        <SeriesDetail lib={lib} name={route.series} />
      ) : (
        <BookDetail lib={lib} bookKey={route.key} />
      )}

      <BottomNav active={lastTab.current} />
    </div>
  );
}

function Brand() {
  return (
    <div className="flex items-baseline gap-1.5 px-4 pt-3">
      <b className="font-display text-xl font-bold">Tsundoku</b>
      <span className="text-xs text-muted">積読</span>
    </div>
  );
}

function ProblemText({ problem, cached = false }: { problem: Problem; cached?: boolean }) {
  const tail = cached ? " Yang tampil adalah salinan terakhir di HP ini." : "";
  switch (problem?.kind) {
    case "login":
      return <>Sesi login sudah habis.{tail}</>;
    case "offline":
      return <>{cached ? "Sedang offline." : "Tidak ada koneksi dan belum ada salinan di HP ini."}{tail}</>;
    case "error":
      return <>Gagal mengambil data: {problem.message}{tail}</>;
    default:
      return null;
  }
}
