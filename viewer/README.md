# Tsundoku viewer (Android, read-only)

A small web app (PWA) for looking at the Tsundoku collection on a phone.
It runs as a Cloudflare Worker with static assets and reads the data that the
Windows app uploads to R2:

- `snapshot/tsundoku-terbaru.json`: full JSON export (format v2)
- `covers/<sha256>.<ext>`: local cover files

Shelves and lists use covers scaled down to 300 px wide (WebP) by the
Cloudflare Images binding (`/api/thumbs/…`); book details use the original
(`/api/covers/…`). AVIF and GIF covers are always sent as they are. If scaling
fails (for example when the free monthly quota is used up), the original is sent.

The phone never holds R2 keys: the Worker reads R2 through a binding, and it has
no route that writes or deletes anything. Cloudflare Access (one-time PIN by email)
sits in front of the Worker, and the Worker validates the Access JWT on every
`/api` request as a second check. If the `ACCESS_*` secrets are missing, every
`/api` request is refused.

## Layout

```
viewer/
├── worker/index.ts      # /api/snapshot, /api/covers/<hash>.<ext>, /api/thumbs/<hash>.<ext>, Access JWT check
├── wrangler.jsonc       # Worker config: assets, R2 and Images bindings (no secrets)
├── src/                 # React + Tailwind (Washi theme copied from ../src/index.css)
│   ├── data.ts          # snapshot types, offline copy, shelves, missing volumes, search
│   ├── router.ts        # hash routes (#/seri/<name>, #/buku/<id>) + scroll memory
│   ├── components/ui.tsx
│   └── screens/         # Shelf, SeriesDetail, BookDetail, Lists (all, wishlist, search)
├── public/sw.js         # service worker: offline shell, cached covers
└── public/manifest.webmanifest, public/icons/
```

## Develop

```sh
cd viewer
npm install
npm run dev        # Vite; /api is served from dev-data/ (git-ignored)
npm run check      # TypeScript (app, worker, vite config)
npm run build
```

`dev-data/` holds `tsundoku-terbaru.json` (an export from the Windows app) and
`covers/` (a copy of the data folder's `covers\`).

To run the real Worker locally with a local R2 copy:

```sh
npx wrangler r2 object put tsundoku/snapshot/tsundoku-terbaru.json --local --file dev-data/tsundoku-terbaru.json
echo ALLOW_LOCAL=1 > .dev.vars   # skips the Access check on localhost only; never deployed
npm run preview
```

## Deploy

```sh
npx wrangler login
npm run deploy
npx wrangler secret put ACCESS_TEAM_DOMAIN   # https://<team>.cloudflareaccess.com
npx wrangler secret put ACCESS_AUD           # Access application audience (AUD) tag
npx wrangler secret put ACCESS_EMAIL         # the one allowed email
```

Then enable Access on the Worker in the dashboard (Workers & Pages → tsundoku →
Access), allow only one email, and use the one-time PIN login method.
