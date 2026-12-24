import { useEffect, useLayoutEffect, useState } from "react";

/**
 * Rute lewat hash (#/seri/Hyouka), supaya tombol kembali di HP bekerja
 * tanpa pengaturan server, dan posisi gulir tiap layar diingat.
 */
export type Route =
  | { name: "rak" }
  | { name: "semua" }
  | { name: "wishlist" }
  | { name: "seri"; series: string }
  | { name: "buku"; key: string };

export function parseRoute(hash: string): Route {
  const parts = hash.replace(/^#\/?/, "").split("/").map(decodeURIComponent);
  switch (parts[0]) {
    case "semua":
      return { name: "semua" };
    case "wishlist":
      return { name: "wishlist" };
    case "seri":
      return parts[1] ? { name: "seri", series: parts.slice(1).join("/") } : { name: "rak" };
    case "buku":
      return parts[1] ? { name: "buku", key: parts[1] } : { name: "rak" };
    default:
      return { name: "rak" };
  }
}

export const href = {
  rak: "#/",
  semua: "#/semua",
  wishlist: "#/wishlist",
  seri: (name: string) => `#/seri/${encodeURIComponent(name)}`,
  buku: (key: string) => `#/buku/${encodeURIComponent(key)}`,
};

const scrollMemory = new Map<string, number>();

export function useRoute(): Route {
  const [hash, setHash] = useState(() => location.hash);

  useEffect(() => {
    if ("scrollRestoration" in history) history.scrollRestoration = "manual";
    let current = location.hash;
    let depth = depthOf(history.state);
    const onChange = () => {
      scrollMemory.set(current, window.scrollY);
      current = location.hash;
      // Entri baru (bukan kembali/maju): catat kedalamannya di history.state.
      if (history.state?.tsundokuDepth == null) history.replaceState({ tsundokuDepth: depth + 1 }, "");
      depth = depthOf(history.state);
      setHash(current);
    };
    window.addEventListener("hashchange", onChange);
    return () => window.removeEventListener("hashchange", onChange);
  }, []);

  useLayoutEffect(() => {
    window.scrollTo(0, scrollMemory.get(hash) ?? 0);
  }, [hash]);

  return parseRoute(hash);
}

const depthOf = (state: unknown) =>
  (state as { tsundokuDepth?: number } | null)?.tsundokuDepth ?? 0;

/** Kembali ke layar sebelumnya; kalau layar ini dibuka langsung, ke fallback. */
export function goBack(fallback: string) {
  if (depthOf(history.state) > 0) history.back();
  else location.replace(fallback);
}
