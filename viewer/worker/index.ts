/**
 * Worker tampilan Android Tsundoku (hanya melihat).
 *
 * Tugasnya sempit:
 * - `GET /api/snapshot`          → isi `snapshot/tsundoku-terbaru.json` dari R2
 * - `GET /api/covers/<hash>.<ext>` → satu sampul dari `covers/` di R2 (ukuran asli, untuk detail buku)
 * - `GET /api/thumbs/<hash>.<ext>` → sampul yang sama, dikecilkan ke lebar 300 px (WebP) lewat
 *   binding Cloudflare Images, untuk rak dan daftar. Kalau tidak bisa dikecilkan (mis. AVIF, yang
 *   hanya diterima paket Enterprise, atau kuota gratis habis), dikirim versi aslinya.
 * Semua halaman lain (HTML, JS, CSS, ikon) dilayani langsung oleh Workers Assets.
 *
 * R2 dibaca lewat binding, jadi HP tidak pernah memegang kunci R2.
 * Worker tidak punya rute untuk menulis atau menghapus apa pun.
 *
 * Lapisan keamanan:
 * 1. Cloudflare Access di depan workers.dev (login kode email, hanya email pemilik).
 * 2. Worker ini memeriksa ulang token Access (JWT) di setiap permintaan /api.
 *    Kalau secret ACCESS_* belum diisi, semua /api ditolak (gagal tertutup),
 *    jadi salah atur di dashboard tidak membuat data terbuka.
 */

export interface Env {
  BUCKET: R2Bucket;
  ASSETS: Fetcher;
  /** Binding Cloudflare Images untuk mengecilkan sampul (gratis 5.000 transformasi unik/bulan). */
  IMAGES?: ImagesBinding;
  /** Contoh: https://nama-tim.cloudflareaccess.com (secret, tidak ada di repo) */
  ACCESS_TEAM_DOMAIN?: string;
  /** "Application Audience (AUD) Tag" aplikasi Access (secret) */
  ACCESS_AUD?: string;
  /** Email yang boleh melihat (secret). Pemeriksaan kedua selain kebijakan Access. */
  ACCESS_EMAIL?: string;
  /** Hanya dari .dev.vars untuk `wrangler dev` di laptop. Tidak pernah ikut deploy. */
  ALLOW_LOCAL?: string;
}

const SNAPSHOT_KEY = "snapshot/tsundoku-terbaru.json";
const COVER_RE = /^[0-9a-f]{64}\.(jpg|png|webp|gif|avif)$/;
const COVER_TYPES: Record<string, string> = {
  jpg: "image/jpeg",
  png: "image/png",
  webp: "image/webp",
  gif: "image/gif",
  avif: "image/avif",
};

export default {
  async fetch(request: Request, env: Env): Promise<Response> {
    const url = new URL(request.url);
    if (!url.pathname.startsWith("/api/")) return env.ASSETS.fetch(request);

    if (request.method !== "GET" && request.method !== "HEAD") {
      return json({ error: "Hanya untuk melihat." }, 405, { Allow: "GET, HEAD" });
    }

    const auth = await checkAccess(request, env, url);
    if (!auth.ok) return json({ error: auth.reason }, auth.status);

    if (url.pathname === "/api/snapshot") return snapshot(env);

    const cover = url.pathname.match(/^\/api\/covers\/([^/]+)$/);
    if (cover) return coverFile(env, cover[1]);

    const thumb = url.pathname.match(/^\/api\/thumbs\/([^/]+)$/);
    if (thumb) return thumbFile(env, thumb[1]);

    return json({ error: "Tidak ditemukan." }, 404);
  },
} satisfies ExportedHandler<Env>;

async function snapshot(env: Env): Promise<Response> {
  const obj = await env.BUCKET.get(SNAPSHOT_KEY);
  if (!obj) {
    return json({ error: "Belum ada data. Jalankan \"Sinkron ke cloud\" di aplikasi Windows." }, 404);
  }
  return new Response(obj.body, {
    headers: {
      "Content-Type": "application/json; charset=utf-8",
      "Cache-Control": "private, no-store",
      "Last-Modified": obj.uploaded.toUTCString(),
      ...securityHeaders,
    },
  });
}

async function coverFile(env: Env, name: string): Promise<Response> {
  if (!COVER_RE.test(name)) return json({ error: "Nama sampul tidak sah." }, 400);
  const obj = await env.BUCKET.get(`covers/${name}`);
  if (!obj) return json({ error: "Sampul tidak ada." }, 404);
  const ext = name.slice(name.lastIndexOf(".") + 1);
  return new Response(obj.body, {
    headers: {
      "Content-Type": COVER_TYPES[ext],
      // Nama file = hash isinya, jadi isinya tidak pernah berubah.
      "Cache-Control": "private, max-age=31536000, immutable",
      ...securityHeaders,
    },
  });
}

/** Lebar sampul kecil: cukup tajam untuk grid 3 kolom di layar HP 3x. */
const THUMB_WIDTH = 300;

async function thumbFile(env: Env, name: string): Promise<Response> {
  if (!COVER_RE.test(name)) return json({ error: "Nama sampul tidak sah." }, 400);
  const ext = name.slice(name.lastIndexOf(".") + 1);
  // AVIF hanya bisa dikecilkan di paket Enterprise; GIF bisa beranimasi. Kirim aslinya saja.
  if (!env.IMAGES || ext === "avif" || ext === "gif") return coverFile(env, name);

  const obj = await env.BUCKET.get(`covers/${name}`);
  if (!obj) return json({ error: "Sampul tidak ada." }, 404);
  try {
    const result = await env.IMAGES.input(obj.body)
      .transform({ width: THUMB_WIDTH, fit: "scale-down" })
      .output({ format: "image/webp", quality: 78 });
    return new Response(result.image(), {
      headers: {
        "Content-Type": result.contentType(),
        "Cache-Control": "private, max-age=31536000, immutable",
        ...securityHeaders,
      },
    });
  } catch {
    // Gagal dikecilkan (format tidak didukung, kuota habis, dsb.): kirim ukuran asli.
    return coverFile(env, name);
  }
}

// ------------------------------------------------------------------ Access

type AuthResult = { ok: true } | { ok: false; status: number; reason: string };

async function checkAccess(request: Request, env: Env, url: URL): Promise<AuthResult> {
  const local = url.hostname === "localhost" || url.hostname === "127.0.0.1";
  if (local && env.ALLOW_LOCAL === "1") return { ok: true };

  const team = env.ACCESS_TEAM_DOMAIN?.replace(/\/+$/, "");
  if (!team || !env.ACCESS_AUD || !env.ACCESS_EMAIL) {
    return { ok: false, status: 503, reason: "Login Access belum diatur di Worker." };
  }

  const token = request.headers.get("Cf-Access-Jwt-Assertion") ?? cookie(request, "CF_Authorization");
  if (!token) return { ok: false, status: 401, reason: "Perlu login." };

  try {
    const payload = await verifyJwt(token, team);
    const now = Math.floor(Date.now() / 1000);
    const aud = Array.isArray(payload.aud) ? payload.aud : [payload.aud];
    if (payload.iss !== team) throw new Error("iss");
    if (!aud.includes(env.ACCESS_AUD)) throw new Error("aud");
    if (typeof payload.exp !== "number" || payload.exp < now - 60) throw new Error("exp");
    if (typeof payload.nbf === "number" && payload.nbf > now + 60) throw new Error("nbf");
    if (String(payload.email ?? "").toLowerCase() !== env.ACCESS_EMAIL.toLowerCase()) throw new Error("email");
    return { ok: true };
  } catch {
    return { ok: false, status: 401, reason: "Login tidak sah atau sudah habis. Muat ulang halaman." };
  }
}

interface JwtPayload {
  iss?: string;
  aud?: string | string[];
  exp?: number;
  nbf?: number;
  email?: string;
}

let certCache: { team: string; at: number; keys: JsonWebKey[] } | null = null;

async function accessKeys(team: string, force: boolean): Promise<JsonWebKey[]> {
  if (!force && certCache && certCache.team === team && Date.now() - certCache.at < 3600_000) {
    return certCache.keys;
  }
  const res = await fetch(`${team}/cdn-cgi/access/certs`);
  if (!res.ok) throw new Error("certs");
  const body = (await res.json()) as { keys?: JsonWebKey[] };
  const keys = body.keys ?? [];
  certCache = { team, at: Date.now(), keys };
  return keys;
}

async function verifyJwt(token: string, team: string): Promise<JwtPayload> {
  const parts = token.split(".");
  if (parts.length !== 3) throw new Error("format");
  const [h, p, s] = parts;
  const header = JSON.parse(b64urlText(h)) as { alg?: string; kid?: string };
  if (header.alg !== "RS256" || !header.kid) throw new Error("alg");

  // Kunci Access berganti berkala: kalau kid tidak dikenal, ambil ulang sekali.
  let jwk = (await accessKeys(team, false)).find((k) => (k as { kid?: string }).kid === header.kid);
  if (!jwk) jwk = (await accessKeys(team, true)).find((k) => (k as { kid?: string }).kid === header.kid);
  if (!jwk) throw new Error("kid");

  const key = await crypto.subtle.importKey(
    "jwk",
    jwk,
    { name: "RSASSA-PKCS1-v1_5", hash: "SHA-256" },
    false,
    ["verify"],
  );
  const valid = await crypto.subtle.verify(
    "RSASSA-PKCS1-v1_5",
    key,
    b64urlBytes(s),
    new TextEncoder().encode(`${h}.${p}`),
  );
  if (!valid) throw new Error("signature");
  return JSON.parse(b64urlText(p)) as JwtPayload;
}

function b64urlBytes(s: string): Uint8Array {
  const b64 = s.replace(/-/g, "+").replace(/_/g, "/").padEnd(Math.ceil(s.length / 4) * 4, "=");
  const bin = atob(b64);
  const out = new Uint8Array(bin.length);
  for (let i = 0; i < bin.length; i++) out[i] = bin.charCodeAt(i);
  return out;
}

function b64urlText(s: string): string {
  return new TextDecoder().decode(b64urlBytes(s));
}

function cookie(request: Request, name: string): string | null {
  const raw = request.headers.get("Cookie");
  if (!raw) return null;
  for (const part of raw.split(";")) {
    const [k, ...v] = part.trim().split("=");
    if (k === name) return v.join("=");
  }
  return null;
}

// ------------------------------------------------------------------ util

const securityHeaders = {
  "X-Content-Type-Options": "nosniff",
};

function json(body: unknown, status: number, extra: Record<string, string> = {}): Response {
  return new Response(JSON.stringify(body), {
    status,
    headers: {
      "Content-Type": "application/json; charset=utf-8",
      "Cache-Control": "no-store",
      ...securityHeaders,
      ...extra,
    },
  });
}
