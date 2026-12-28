// Mengambil jawaban mentah API pencarian Gramedia (/ai/search) untuk seri di koleksi,
// lalu menyimpannya sebagai bahan uji penyaring "Pantau terbitan" (plan.md → D15).
//
//   node scripts/gramedia-fixtures.mjs
//
// Hasil: src-tauri/tests/fixtures/gramedia/<nama>.json (satu file per kata kunci, semua halaman).
// Jalankan dari root repo. Sopan: satu permintaan per detik, berhenti kalau ada yang aneh.
// Isi file hanya data katalog publik Gramedia (judul, harga, stok); tidak ada data pribadi.

import { mkdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";

const BASE = "https://www.gramedia.com/ai/search";
const SIZE = 50;
const OUT = join(process.cwd(), "src-tauri", "tests", "fixtures", "gramedia");
const HEADERS = {
  Accept: "application/json",
  "User-Agent": "tsundoku-personal/0.4 (+https://github.com/nerif7/tsundoku)",
};

// Kata kunci = nama seri persis seperti di koleksi (itu yang dipakai fitur secara bawaan),
// ditambah beberapa pencarian pembanding untuk kasus sulit.
const QUERIES = [
  "Aku Berteman dengan Gadis Tercantik Ke-2 di Kelas",
  "Aku Dimanjakan Tetanggaku yang Seperti Malaikat",
  "Chitose is in the Ramune Bottle",
  "Classroom of the Elite",
  "Classroom of the Elite - 2nd Year",
  "Eighty Six",
  "Gimai Seikatsu",
  "Hyouka",
  "Rascal Does Not Dream",
  "Secrets of The Silent Witch",
  "Sword Art Online",
  "The Eminence in Shadow",
  // pembanding
  "Yonezawa Honobu",
  "Rascal Does Not Dream of Bunny Girl Senpai",
];

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

const slug = (s) =>
  s.toLowerCase().normalize("NFKD").replace(/[^a-z0-9]+/g, "-").replace(/^-|-$/g, "");

/** Cari angka total_data di mana pun dalam JSON (struktur pastinya belum diketahui). */
function findTotal(v) {
  if (v && typeof v === "object") {
    for (const [k, x] of Object.entries(v)) {
      if (k === "total_data" && typeof x === "number") return x;
      const inner = findTotal(x);
      if (inner != null) return inner;
    }
  }
  return null;
}

/** Cari larik produk: larik objek pertama yang punya `title`. */
function findProducts(v) {
  if (Array.isArray(v)) {
    if (v.length && v.every((x) => x && typeof x === "object" && "title" in x)) return v;
    for (const x of v) {
      const inner = findProducts(x);
      if (inner) return inner;
    }
  } else if (v && typeof v === "object") {
    for (const x of Object.values(v)) {
      const inner = findProducts(x);
      if (inner) return inner;
    }
  }
  return null;
}

async function fetchPage(q, page) {
  const url = `${BASE}?q=${encodeURIComponent(q)}&size=${SIZE}&page=${page}`;
  const res = await fetch(url, { headers: HEADERS, signal: AbortSignal.timeout(15000) });
  const text = await res.text();
  let json = null;
  try {
    json = JSON.parse(text);
  } catch {
    /* bukan JSON */
  }
  return { url, status: res.status, contentType: res.headers.get("content-type"), json, text };
}

mkdirSync(OUT, { recursive: true });
let failed = 0;

for (const q of QUERIES) {
  const pages = [];
  let page = 1;
  let total = null;
  let count = 0;
  for (;;) {
    const r = await fetchPage(q, page);
    await sleep(1000);
    if (r.status !== 200 || !r.json) {
      console.error(`✗ ${q} (hal. ${page}): HTTP ${r.status}, ${r.contentType}; awal: ${r.text.slice(0, 120)}`);
      failed++;
      pages.push({ page, url: r.url, status: r.status, content_type: r.contentType, raw: r.text.slice(0, 2000) });
      break;
    }
    const products = findProducts(r.json) ?? [];
    total ??= findTotal(r.json);
    count += products.length;
    pages.push({ page, url: r.url, status: r.status, response: r.json });
    if (!products.length || total == null || count >= total || page >= 10) break;
    page++;
  }
  const file = join(OUT, `${slug(q)}.json`);
  writeFileSync(
    file,
    JSON.stringify({ query: q, fetched_at: new Date().toISOString(), total_data: total, product_count: count, pages }, null, 2) + "\n",
  );
  console.log(`✓ ${q}: ${count} produk${total != null ? ` (total_data ${total})` : ""} → ${slug(q)}.json`);
}

if (failed) {
  console.error(`\n${failed} pencarian gagal. Kirim pesan di atas ke Claude; jangan jalankan berulang-ulang.`);
  process.exit(1);
}
console.log(`\nSelesai: ${QUERIES.length} file di ${OUT}`);
