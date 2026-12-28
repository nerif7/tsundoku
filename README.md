<img src="public/icon.svg" width="72" alt="Tsundoku icon">

# Tsundoku

**Tsundoku** (積ん読, Japanese for letting unread books pile up) is a desktop app for managing a personal book collection, built around series (light novels, manga). Track what you own, what you want, what you lent out, your reading status, ratings and notes, and which volumes of a series you are still missing.

Data lives in a local SQLite file next to the app. Optionally, backups can be copied to your own Cloudflare R2 bucket, and a small read-only web app shows the collection on your phone.

Built with **Tauri 2** (Rust backend) and **React + TypeScript** (frontend).

> The app's interface is in Indonesian.

## Download

Get `tsundoku.exe` from [Releases](https://github.com/nerif7/tsundoku/releases) (Windows, portable, no installer). Put it in a folder of its own: the database (`books.db`), `backup/` and `covers/` are created next to the exe. To update, replace the exe and keep the folder.

## Features

**Collection**
- **Add, edit and delete books**: title, series, volume, author, publisher, year, pages, ISBN (checksum-checked for ISBN-10/13), status, rating, notes, edition language.
- **Ownership**: owned, wishlist, lent out (to whom) or sold/let go. Wishlist books are faded on the shelf, sold books are hidden by default, and neither counts in the stats.
- **Kind**: light novel, manga, novel or other.
- **Genres as tags** with suggestions while typing. Volumes of a series share the series' genres. *Manage genres* renames, merges or removes a genre everywhere.
- **Delete with undo**: a deleted book disappears with a 5-second *Undo*. Every deletion is also logged to `backup/terhapus.jsonl`, and *Deleted books* can add any of them back.
- **Covers** from an image link or a local file, stored as files in `covers\` (named by their SHA-256), so they keep working if the link dies. JPEG, PNG, WebP, GIF and AVIF.
- **Quick stats**: total books, count per status and percentage finished.
- **Light and dark theme** (Washi), following the system or chosen by hand.

**Series & volumes**
- **Series and volume are detected from the title.** Typing `Sword Art Online 012 Alicization Uniting` fills in series *Sword Art Online*, volume *12*. Decimal volumes such as `4.5` work.
- **Shelf view**: one shelf per series with reading progress, plus a shelf for standalone books. Click a series to open all its volumes in a grid.
- **Series data** (*Edit series*): original title, kind, publication status, latest volume published, whether you still follow it, genres, synopsis and notes.
- **Missing volumes**: "Not owned yet: Vol. 1, 2, 4, 5" for every published volume of a followed series that you don't own, including gaps at the start or in the middle (owning only Vol. 3 of five lists 1, 2, 4 and 5). Wishlist and sold books don't count as owned. "+ Vol. N" adds the next volume with series, author, publisher and genres copied over.
- **"N series incomplete"** in the header: a small notice that lists those series, worked out from the collection without going online. Per series: *View*, *Dismiss* (hidden until a newer volume is published) or *Stop following*.

**New volume monitor (Gramedia)** (*Data* → *Collection & files* → *Pantau terbitan*)
- Checks the latest volume of each followed series in the Gramedia online store (Indonesia), using the JSON search endpoint Gramedia publishes for agents (`/ai/search`). Only when you click *Start check*; there is no background or scheduled check.
- **Nothing changes until you click Save** on a series. Saving only raises "latest volume published", never lowers it, and is refused if the series changed since the check. The missing released volumes can go straight to the wishlist (ticked by default), with the store's cover, in the same transaction.
- **Light novels only**: titles must start with the series name (or a custom keyword) followed directly by a volume number (`001`, `Vol. 1`, `Ep. 1`, `4.5`, `(Hyouka 5)`), in the series' title line ("Light Novel …" or plain). Comics, spin-offs and sibling series are dropped, with the reason shown under *Details*. Special Sets and merchandise bundles count as proof that a volume exists and are merged per volume.
- *Dismiss* hides a suggestion until a newer volume appears. Series without volume numbers get a "new title" notice instead, and you type the volume number yourself.
- Per series: a *Monitor* switch (separate from *Following*), and *Search settings* (keyword, title line) with a *Try* button that doesn't save.
- Series whose titles carry neither the series name nor a number can't be monitored; switch *Monitor* off and fill in "latest volume published" by hand.

**Finding & sorting**
- **Search** by title, series, author or genre.
- **Filter** by status, genre, kind and ownership.
- **Sort** by date added, title, author, rating, or series & volume.
- **Three views**: shelf (series), list and grid.

**Backups** (the *Data* menu)
- **Automatic daily backup** when the app opens, skipped if nothing changed since the last one.
- **Reminder on close** when the collection changed since the last backup: *Back up & close*, *Close without backup* or *Cancel*.
- **Back up now** for a manual backup.
- Every backup is written with `VACUUM INTO`, verified (`integrity_check` plus a SHA-256 fingerprint of the data) and only then put in place. Each one is listed in `backup/manifest.json`.
- **Retention**: automatic and on-close backups keep everything from the last 7 days, then one per week for 8 weeks, then one per month for 24 months. The last 10 manual backups are kept.
- **Safety backups** are made before every schema migration, import and restore.
- **Restore from backup**, and **Check all backups**.

**Cloudflare R2 (optional)**
- Copies backups (`db/`), a JSON snapshot of the collection (`snapshot/tsundoku-terbaru.json`) and covers (`covers/`) to your own private R2 bucket. This happens after the daily backup, after *Back up now*, on *Back up & close*, or with *Upload now*.
- Uses the same retention rules in R2, worked out from the bucket's own contents.
- **Restore from Cloudflare** downloads a backup and restores it like a local one.
- Requests are signed in the app (AWS SigV4, no SDK). The access key and secret are stored only in **Windows Credential Manager**, never in the database, files or logs.

**Export & import**
- **Export JSON** (complete, can be imported again) and **Export CSV** (for Excel or Google Sheets).
- **Import (merge)** from a JSON export or a `.db` backup:
  - A summary comes first (new / identical / different).
  - Then you choose to add only new books, or also update the ones that differ.
  - Nothing is ever deleted.

> **Restore or import?** *Restore* puts the collection back exactly as it was in the backup. *Import* only adds or updates books.

## Phone viewer (read-only)

[`viewer/`](./viewer) is a separate web app (PWA) for looking at the collection on Android:
- shelves per series, missing volumes, a wishlist and shopping list, book details with a large ISBN, and search;
- covers on shelves are scaled down to 300 px by Cloudflare Images (about 9× less data than the originals);
- usable offline after the first visit.

It runs as a Cloudflare Worker that reads the R2 snapshot and covers through a binding. The phone never holds R2 keys, and the Worker has no route that writes anything. Cloudflare Access (one-time PIN by email) sits in front of it, and the Worker checks the Access token again on every data request.

See [`viewer/README.md`](./viewer/README.md) for development and deployment.

## Tech stack

| Part | Technology |
|---|---|
| Desktop shell | [Tauri 2](https://tauri.app/) |
| Backend | Rust: [rusqlite](https://github.com/rusqlite/rusqlite) (bundled SQLite), regex, sha2/hmac (signing & fingerprints), ureq (HTTP: R2, covers, Gramedia search), keyring (Credential Manager), tauri-plugin-dialog |
| Frontend | React 19, TypeScript, Vite, Tailwind CSS v4, Zustand |
| Phone viewer | Cloudflare Workers + static assets + R2 and Images bindings, React, Tailwind, service worker |

## Prerequisites

- [Node.js](https://nodejs.org/) (LTS; the viewer's Wrangler needs Node 22.19 or newer)
- [Rust](https://www.rust-lang.org/tools/install) (via `rustup`)
- Tauri's prerequisites for your OS. On Windows: **Microsoft C++ Build Tools** and **WebView2** (WebView2 is preinstalled on Windows 10/11). On Linux (Debian/Ubuntu): `libwebkit2gtk-4.1-dev`, `libayatana-appindicator3-dev`, `librsvg2-dev`, `build-essential` and friends. Full guide: <https://tauri.app/start/prerequisites/>

## Development

```bash
npm install
npm run tauri dev
```

This starts Vite (port 1420) and opens the app window with hot reload. Changes to Rust code trigger a rebuild. During development the database is `src-tauri/target/debug/books.db`.

Checks (the same ones CI runs):

```bash
node scripts/check-version.mjs   # version is the same in all version files
npm run build                    # TypeScript + frontend build
cd src-tauri && cargo test
cd viewer && npm ci && npm run build   # phone viewer
```

The Gramedia filter is tested against raw search responses saved in `src-tauri/tests/fixtures/gramedia/` (refresh them with `node scripts/gramedia-fixtures.mjs`).

Tests against a copy of a real database, end-to-end tests against a fake S3 server or HTTP server, and a live Gramedia check are marked `#[ignore]`. Run them on request:

```bash
cd src-tauri
BOOK_MANAGER_TEST_DB=/path/to/books.db cargo test -- --ignored --nocapture
TSUNDOKU_S3_TEST_URL=http://localhost:5055 cargo test s3_tiruan -- --ignored      # needs `moto_server -p 5055`
TSUNDOKU_HTTP_TEST_URL=http://127.0.0.1:5066 cargo test http_tiruan -- --ignored
cargo test gramedia_asli -- --ignored --nocapture                                 # real Gramedia requests
```

## Building

```bash
npm run tauri build -- --no-bundle   # portable exe: src-tauri/target/release/tsundoku.exe
npm run tauri build                  # also builds an NSIS installer in src-tauri/target/release/bundle/nsis/
```

Releases are built by GitHub Actions. Pushing a `vX.Y.Z` tag builds the portable `tsundoku.exe` on Windows and creates a draft release with the exe and its SHA-256.

## Data

### Files next to the exe

| Path | Contents |
|---|---|
| `books.db` | The collection (SQLite). Falls back to the app data folder if the exe folder can't be used. |
| `backup/` | Backups, `manifest.json`, `terhapus.jsonl` (log of deleted books) |
| `covers/` | Cover images, named `<sha256>.<ext>` |

Never commit these; `.gitignore` already excludes `*.db`, `backup/` and `covers/`.

### Backup files

| File | Created | Kept |
|---|---|---|
| `otomatis_<date>.db` | When the app opens, once a day, if the data changed | 7 days, then weekly for 8 weeks, monthly for 24 months |
| `tutup_<date>.db` | *Back up & close* | Same as automatic |
| `manual_<date>.db` | *Back up now* | The last 10 |
| `sebelum-migrasi-…`, `sebelum-import_…`, `sebelum-pulihkan_…` | Before a migration, import or restore | The last 10 of each kind |

If the app won't start at all, close it and copy a backup over `books.db` by hand.

### Export format

JSON exports contain `app`, `format_version` (currently 2), `schema_version`, `exported_at`, `book_count`, `books` and `series` (series data and genres). Files from a newer `format_version` are refused with a request to update the app. Format 1 files (books only) can still be imported.

### Schema migrations

The schema version is stored in `PRAGMA user_version`. A newer app updates the database automatically the first time it opens it, after making a backup.

| Version | Change |
|---|---|
| 0 | Initial schema |
| 1 | `series` and `volume` columns, filled in from titles |
| 2 | `series`, `tags`, `series_tags`, `book_tags` and `settings` tables; ownership, kind, language, lent-to and local cover file per book. IDs and timestamps are kept. |

A database at schema 2 can't be opened by v0.3.x or older.

## Project structure

```
tsundoku/
├── src/                          # React frontend (desktop)
│   ├── App.tsx                   # Layout, views, close reminder
│   ├── components/               # Shelf (SeriesView), SeriesDetail, BookModal, Toolbar, DataMenu, dialogs …
│   ├── lib/                      # series detection, data commands, theme
│   └── store/bookStore.ts        # State (Zustand), filters, delete with undo
├── src-tauri/src/                # Rust backend
│   ├── db.rs                     # Schema & migrations
│   ├── commands.rs               # Tauri commands: books, series, genres, validation
│   ├── backup.rs                 # Verified backups, manifest, retention, close check
│   ├── cloud.rs                  # Cloudflare R2: SigV4, upload queue, retention, restore
│   ├── covers.rs                 # Local covers: download, type check, cleanup
│   ├── gramedia.rs               # New volume monitor: Gramedia search, title filter, save/dismiss, wishlist
│   ├── data.rs                   # Export/import, restore
│   └── series.rs, isbn.rs, models.rs, lib.rs
├── src-tauri/tests/fixtures/     # Raw Gramedia search responses used by the tests
├── viewer/                       # Phone viewer (separate npm package, Cloudflare Worker)
├── scripts/check-version.mjs     # Checks the version is the same everywhere
├── scripts/gramedia-fixtures.mjs # Refreshes the Gramedia test fixtures
└── .github/workflows/            # ci.yml (every push), release.yml (tags)
```

## Roadmap

The full plan, decisions and development log are in [`CLAUDE.md`](./CLAUDE.md) and [`plan.md`](./plan.md) (Indonesian). Ideas on the list:

- Scanning an ISBN barcode with the phone camera to check "do I own this?"
- A dated backup list in the local restore dialog, and an optional second local backup folder
- "Add to wishlist" straight from the "+ Vol. N" slot on a shelf
- The "N series incomplete" list on the phone viewer
- Keyboard shortcuts (`Ctrl+N`, `/`)

## Recommended IDE

[VS Code](https://code.visualstudio.com/) with the [Tauri](https://marketplace.visualstudio.com/items?itemName=tauri-apps.tauri-vscode) and [rust-analyzer](https://marketplace.visualstudio.com/items?itemName=rust-lang.rust-analyzer) extensions.
