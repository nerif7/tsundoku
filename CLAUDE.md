# Tsundoku (Book Manager) — Project Log

## Tujuan
**Tsundoku** (repo: `tsundoku`, dulu `book_manager`) — aplikasi desktop PC untuk mengelola koleksi buku pribadi. Koleksi utama: light novel & manga terbitan Indonesia (m&c!, Phoenix Gramedia Indonesia, Haru), jadi fitur seri & volume adalah inti aplikasi.

Repo: <https://github.com/nerif7/tsundoku> · Folder kerja lokal: `E:\Private_project\book_manager` (Windows), `/home/nerif/projects/book_manager` (Linux)

---

## Stack & Keputusan Teknis

| Komponen | Pilihan | Alasan |
|---|---|---|
| Framework | Tauri 2 | Ringan (Rust backend), bundle kecil, performa native |
| UI | React + TypeScript | Ekosistem luas, familiar, bisa pakai component library |
| Styling | Tailwind CSS v4 + token tema | Utility-first; semua warna lewat token tema Washi di `src/index.css` (lihat Panduan Kerja → Tema) |
| Database | SQLite via `rusqlite` (Tauri command) | Lokal, ringan, tidak perlu server |
| State management | Zustand | Minimal boilerplate dibanding Redux |
| Input data | Manual (form) | Lookup otomatis sudah dicoba & dibatalkan, lihat "Keputusan: Input Manual" |

---

## Fitur yang Direncanakan

### MVP (Phase 1)
- [x] ~~Tambah buku via ISBN lookup otomatis~~ — dibatalkan, diganti input manual
- [x] Tambah buku manual (ISBN opsional)
- [x] List koleksi buku dengan cover art (URL atau file lokal), tampilan list & grid
- [x] Edit & hapus buku (sejak tahap 2 schema v2: hapus sekali klik + tombol Batalkan 5 detik; sebelumnya konfirmasi dua klik)
- [x] Status baca: `Belum Dibaca` / `Sedang Dibaca` / `Selesai`
- [x] Search & filter koleksi

### Phase 2
- [x] Rating bintang (1–5)
- [x] Catatan/review per buku
- [~] Statistik koleksi — sudah: total, per status, % selesai. Belum: genre terbanyak
- [x] Sort — tanggal ditambah / judul / penulis / rating / seri & volume (sort tahun dibuang 2026-12-16)
- [x] Seri & volume (lihat Progress 2026-12-14)

### Phase 3 (nice to have)
- [x] Export koleksi ke JSON & CSV + backup (lihat Progress 2026-12-14)
- [x] Import dari JSON atau backup `.db` + pulihkan dari backup (import CSV sengaja tidak dibuat: CSV hanya untuk Excel/Sheets)
- [x] Mode terang & gelap — tema Washi, ikut pengaturan sistem atau tombol di header (2026-12-16)

### Status per 2026-12-14
Aplikasi dianggap cukup lengkap untuk dipakai sehari-hari. Rencana berikutnya **belum diprioritaskan** — dipakai dulu beberapa waktu, lalu dibahas lagi.

### Prioritas berikutnya (keputusan user, 2026-12-16)
1. ✅ ~~**GitHub Actions (CI) + GitHub Releases**~~ — **selesai 2026-12-16**: CI hijau dan di-merge ke `main`; Release `v0.3.0` dibuat lewat Run workflow, `tsundoku.exe` dari Release sudah dicoba dan berjalan baik, lalu di-publish. Keputusan: repo **public**, Release berisi **exe portable saja**, CI jalan di **semua branch**. Detail di Panduan Kerja → "CI & rilis".
   - Tidak memakai `tauri-action`: build lewat `npm run tauri build -- --no-bundle` + `gh release` (lebih sedikit action pihak ketiga dengan izin tulis).
   - Belum dikerjakan (opsional): kunci versi Rust lewat `rust-toolchain.toml` supaya build CI = lokal.
   - **Updater otomatis (plugin updater Tauri) sengaja ditunda**: butuh kunci tanda tangan (hilang = tidak bisa update, bocor = risiko update palsu), dan update satu klik bisa membawa migrasi DB tanpa persiapan.
2. ✅ ~~**Schema v2 + backup otomatis**~~ — **selesai 2026-12-24, rilis `v0.4.0`** (merge `feat/data-v2-backup` → `main`, commit `ecabf60`, tag `v0.4.0`, Release dipublish). Rincian per tahap di "Riwayat perubahan" (2026-12-17 s/d 2026-12-24) dan di `plan.md`.
   - Terpasang di `E:\dist\Personal Library` sejak 2026-12-24 14:02: 56 buku lama sama persis dengan v1, backup otomatis & manual terunggah ke Cloudflare, 57/57 sampul lokal, pengaturan Cloudflare terisi.
3. ⭐ **Tampilan Android (hanya melihat)** — **terpasang 2026-12-24** (dari branch `feat/android-viewer`, di-merge ke `main` 2026-12-24 sebagai `07022bb`; branch sudah dihapus). Worker `tsundoku` di workers.dev dilindungi Access, sudah dibuka & dipasang di HP. Rincian di Progress 2026-12-24 dan Panduan Kerja → "Tampilan Android". Rancangan di `plan.md` → "Versi Android: dua jalur" dan "Isi tampilan Android".
   - Bentuk: halaman web (PWA) di Cloudflare Worker (static assets + binding R2) yang membaca R2 (`snapshot/tsundoku-terbaru.json`, `covers/`), dilindungi Cloudflare Access (login kode email, hanya user). HP tidak pernah memegang kunci R2.
   - Bisa: cari judul/seri, rak per seri (dimiliki, terbit terakhir, volume berikutnya yang perlu dibeli), detail buku (sampul, ISBN, status, genre, kepemilikan), daftar wishlist & dipinjamkan, buka tanpa sinyal setelah pernah dibuka (service worker), keterangan "Data per …".
   - Tidak bisa: tambah/edit/hapus apa pun (edit tetap di Windows), data real-time (hanya per unggahan terakhir dari Windows), backup/pulihkan/pengaturan, buka pertama kali tanpa internet.
   - Ide nanti (tetap hanya melihat): pindai barcode ISBN dengan kamera untuk cek "sudah punya?".
   - **Keputusan (2026-12-24, rincian di `plan.md` → "Keputusan tampilan Android")**: hosting **Cloudflare Worker** (static assets + binding R2, bukan Pages), login **kode email** (Access One-time PIN, hanya email user), tampilan **Washi versi HP**, pindai barcode **nanti**.
   - Kode di folder `viewer/` (React + Tailwind + `wrangler.jsonc`); Worker hanya membaca `snapshot/tsundoku-terbaru.json` dan `covers/<hash>` dari R2; deploy `npx wrangler deploy` dari laptop, tanpa token di repo.
4. ✅ ~~**Pantau terbitan lewat Gramedia**~~ — **selesai 2026-12-28, rilis `v0.5.0`** (merge `feat/pantau-terbitan` → `main` sebagai `2a86930`, branch dihapus, tag `v0.5.0`, Release dipublish; keputusan user 2026-12-28; rincian, hasil uji 12 seri, aturan penyaring, dan tahap di `plan.md` → "D15").
   - Sumber: API JSON resmi Gramedia untuk agen (`/ai/search`). Hanya **menyarankan** kenaikan "terbit s/d volume"; tidak pernah menyimpan tanpa klik user, tidak pernah menurunkan.
   - Komik & spin-off dibuang lewat lini judul + aturan "sisa judul harus diawali nomor volume"; Special Set = bukti volume ada (digabung per nomor); seri tanpa nomor = pemberitahuan "judul baru" yang nomornya diisi user.
   - Branch harus matang: fixture data asli → penyaring + tes → pratinjau hanya-baca → pengaturan per seri → saran → uji akhir → rilis v0.5.0. Fitur mati secara bawaan.

### Ditunda (keputusan user, 2026-12-14 & 2026-12-15)
- **Genre per seri & statistik genre** — genre masih kosong di semua buku. Ide: isi sekali per seri, berlaku ke semua volumenya.
- **Field deskripsi/sinopsis di form** — kolom `description` sudah ada di DB.
- **Cover sebagai file lokal** — belum ada masalah: semua 56 cover masih URL (DB 36 KB). Bengkak hanya terjadi untuk cover dari file (base64 ≈ +33% ukuran gambar, mis. 56 × 300 KB ≈ 22 MB, ikut tersalin di setiap backup). Ambil lagi kalau ada URL cover yang mati atau cover dari file mulai sering dipakai. Perlu ikut dipikirkan: folder `covers/` di backup, pulihkan, dan export.
- **Wishlist / status kepemilikan** (ditunda 2026-12-15, dulu Rencana no. 3) — Punya / Wishlist / Dipinjamkan (ke siapa). Kartu seri bisa menampilkan "Vol. 7 belum punya"; "+ Vol. N" bisa langsung ke wishlist. Butuh migrasi schema v2.

### Dibuang (keputusan user, 2026-12-16) — jangan diusulkan lagi
- Tanggal beli & harga (statistik pengeluaran) — dulu Rencana no. 5
- Tanggal mulai & selesai baca (statistik per tahun, target baca) — dulu Rencana no. 6
- Sort berdasarkan tahun — dulu di "Ditunda"

### Rencana & ide (dibahas lain waktu)
Cepat & langsung terasa:
1. ~~**Identitas aplikasi**~~ — selesai 2026-12-15: nama "Tsundoku", ikon sendiri, versi di header (lihat Progress 2026-12-15).
2. ~~**Backup otomatis harian**~~ — dipindah ke "Ditunda" sebagai ⭐ prioritas (2026-12-15).

Fitur untuk koleksi LN:
3. ~~**Wishlist / status kepemilikan**~~ — dipindah ke "Ditunda" (2026-12-15).
4. ~~**Deteksi volume yang terlewat**~~ — selesai 2026-12-28 (v0.5.0): "Belum punya" dan notifikasi "N seri belum lengkap" menghitung setiap nomor 1 s/d "terbit s/d volume" yang tidak dimiliki (butuh "terbit s/d" terisi).

Teknis:
7. ~~**GitHub Actions**~~ — dipindah ke "Prioritas berikutnya" no. 1 (2026-12-16).
8. ~~**GitHub Releases**~~ — dipindah ke "Prioritas berikutnya" no. 1 (2026-12-16).
9. **Shortcut keyboard** — `Ctrl+N` tambah buku, `/` cari. (`Esc` tutup dialog sudah ada sejak 2026-12-16.)

Usulan urutan kalau dilanjutkan: ⭐ GitHub Actions + Releases, lalu ⭐ backup harian + folder kedua (lihat "Prioritas berikutnya"), lalu pilih dari 4 dan 9.

---

## Keputusan: Input Manual

Semua pendekatan lookup otomatis (ISBN, Gramedia URL scraping, PerpusNas) sudah dicoba dan tidak reliable untuk semua jenis buku. Keputusan: **input manual sepenuhnya**.

Alasan: Gramedia `productDetailMeta` tidak konsisten — buku tertentu punya DETAIL block di description, banyak lainnya (LN/manga) tidak. Tidak ada field publisher/tahun/halaman yang konsisten.

Form fields: Cover (URL atau file), Judul*, Seri, Volume, Penulis, Penerbit, Tahun, Halaman, Genre, ISBN, Status, Rating, Catatan.

---

## Struktur Proyek (Aktual)

```
tsundoku/
├── src/                      # React frontend
│   ├── App.tsx               # Layout utama, banner error, pilih tampilan seri (default)/list/grid/detail seri
│   ├── main.tsx              # Entry: import font (@fontsource), initTheme(), render App
│   ├── index.css             # Tema Washi: token warna terang/gelap, font, radius (satu-satunya tempat warna)
│   ├── types.ts              # Book, BookFormData, SeriesInfo, ReadStatus, SortKey, label jenis/kepemilikan/status terbit
│   ├── components/           # BookCard, BookGridCard, BookModal, Toolbar, StatsBar, StatusBadge
│   ├── components/Dialog.tsx # Kerangka dialog bersama (judul, tutup, Esc, footer)
│   ├── components/Cover.tsx  # Sampul buku + sampul pengganti (warna & inisial/nomor volume)
│   ├── components/icons.tsx  # Ikon SVG bersama (jangan pakai emoji di UI)
│   ├── components/Logo.tsx, ThemeToggle.tsx  # Logo header (ikut tema), tombol terang/gelap
│   ├── components/SeriesView.tsx  # Tampilan "rak": satu rak per seri + rak bertingkat "Tanpa seri", slot "+ Vol. N"
│   ├── components/SeriesDetail.tsx  # Grid satu seri + data seri (dibuka dari SeriesView)
│   ├── components/SeriesEditDialog.tsx  # Dialog Edit Seri (nama, jenis, status terbit, genre, ...)
│   ├── components/TagInput.tsx  # Input genre berbentuk chip + GenreChips (tampilan)
│   ├── components/CloudSettingsDialog.tsx, CloudRestoreDialog.tsx  # Pengaturan R2; pilih snapshot di R2 untuk dipulihkan
│   ├── components/GenreManagerDialog.tsx, DeletedBooksDialog.tsx  # Kelola genre; tambahkan kembali dari terhapus.jsonl
│   ├── components/CloseBackupDialog.tsx  # Pengingat backup saat aplikasi ditutup
│   ├── components/OwnershipBadge.tsx, UndoToasts.tsx  # Badge kepemilikan; notifikasi hapus + Batalkan 5 detik
│   ├── components/DataMenu.tsx, ImportDialog.tsx, RestoreDialog.tsx  # Menu Data, ringkasan import, konfirmasi pulihkan
│   ├── lib/series.ts         # Deteksi seri/volume dari judul (kembar dengan series.rs)
│   ├── lib/dataApi.ts        # Pembungkus command backup/export/import
│   ├── lib/theme.ts          # Mode terang/gelap: ikut sistem, pilihan manual disimpan di localStorage
│   └── store/bookStore.ts    # Zustand store (buku, seri, genre, hapus tertunda) + useFilteredBooks (filter & sort di client)
├── public/icon.svg           # Ikon (favicon & logo header), salinan icon-source.svg
├── src-tauri/                # Rust backend
│   ├── src/
│   │   ├── main.rs
│   │   ├── lib.rs            # Setup app, lokasi DB, registrasi command
│   │   ├── models.rs         # struct Book, SeriesInfo, daftar nilai jenis/kepemilikan/status terbit
│   │   ├── isbn.rs           # Rapikan & cek checksum ISBN
│   │   ├── db.rs             # init_db + migrasi schema (PRAGMA user_version) + backup sebelum migrasi
│   │   ├── backup.rs         # Mesin backup lokal: sidik jari, snapshot terverifikasi, manifest.json, retensi, pengingat tutup + tes
│   │   ├── cloud.rs          # Cloudflare R2: SigV4, klien S3 (put/get/delete/list), sync antrean, retensi di R2, kunci di Credential Manager + tes
│   │   ├── gramedia.rs           # Pantau terbitan: penyaring hasil /ai/search Gramedia + pratinjau (command gramedia_preview)
│   ├── covers.rs         # Sampul lokal: unduh/dekode, cek jenis gambar, simpan covers\<sha256>.<ext>, rapikan yang tak terpakai + tes
│   │   ├── data.rs           # Backup (VACUUM INTO), pulihkan (backup API), export JSON/CSV, import JSON/.db + tes
│   │   ├── series.rs         # Deteksi seri/volume dari judul (dipakai migrasi v1)
│   │   └── commands.rs       # CRUD buku & seri (save_book, save_series) + validasi + get_series / get_tags / update_series + backup_db / open_backup_folder / export_books / preview_import / apply_import / pick_restore_file / apply_restore
│   ├── icons/icon-source.svg # Sumber ikon; semua icons/*.png, .ico, .icns dibuat darinya
│   └── tauri.conf.json       # productName "Tsundoku", versi, jendela, bundle NSIS
├── viewer/                   # Tampilan Android (PWA, hanya melihat), paket npm sendiri — lihat viewer/README.md
│   ├── worker/index.ts       # Worker: /api/snapshot, /api/covers/<hash> (asli) & /api/thumbs/<hash> (300 px WebP via Images) dari R2, cek JWT Access
│   ├── wrangler.jsonc        # Nama Worker `tsundoku`, assets ./dist, R2 `tsundoku`; tanpa rahasia
│   ├── src/                  # React + Tailwind: data.ts (snapshot, salinan offline, rak, volume belum punya, cari), router.ts, screens/
│   └── public/               # sw.js (offline), manifest, ikon PWA (dari icon-source.svg)
├── README.md
└── CLAUDE.md
```

Catatan: `googleBooks.ts` dan `gramedia_product.rs` (lihat Progress 2026-06-01) sudah tidak ada di kode sejak keputusan input manual.

---

## Schema Database (SQLite) — v2

Rencana lengkap & alasannya: `plan.md`. Ringkasnya: data per seri di tabel `series`, genre sebagai tag, pengaturan di `settings`.

```sql
CREATE TABLE series (
  id             INTEGER PRIMARY KEY AUTOINCREMENT,
  name           TEXT NOT NULL UNIQUE COLLATE NOCASE,
  original_title TEXT,
  kind           TEXT NOT NULL DEFAULT 'light_novel',  -- light_novel | manga | novel | lainnya
  status         TEXT NOT NULL DEFAULT 'tidak_tahu',   -- ongoing | tamat | hiatus | tidak_tahu
  latest_volume  REAL,                                 -- volume terakhir terbit di Indonesia (manual)
  follow         INTEGER NOT NULL DEFAULT 1,           -- 1 = masih diikuti
  description    TEXT,
  notes          TEXT,
  created_at, updated_at DATETIME
);
CREATE TABLE books (
  id          INTEGER PRIMARY KEY AUTOINCREMENT,
  isbn        TEXT,                    -- tanpa tanda hubung/spasi; ISBN-10/13 dicek checksum di form; kode lain (mis. kode Gramedia) boleh
  title       TEXT NOT NULL,
  author, publisher TEXT, year, pages INTEGER,
  cover_url   TEXT,                    -- sumber gambar (link atau data URL lama)
  description TEXT,
  status      TEXT NOT NULL DEFAULT 'unread',   -- unread | reading | finished
  rating      INTEGER,                          -- 1-5 atau NULL
  notes       TEXT,
  series_id   INTEGER REFERENCES series(id) ON DELETE SET NULL,
  volume      REAL,                             -- REAL supaya 4.5 bisa
  kind        TEXT,                             -- hanya buku lepas; volume seri ikut series.kind
  language    TEXT NOT NULL DEFAULT 'id',
  ownership   TEXT NOT NULL DEFAULT 'owned',    -- owned | wishlist | loaned | sold
  loaned_to   TEXT,
  cover_file  TEXT,                             -- nama file di covers/ (tahap sampul lokal)
  created_at, updated_at DATETIME
);
CREATE TABLE tags (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL UNIQUE COLLATE NOCASE);
CREATE TABLE series_tags (series_id → series ON DELETE CASCADE, tag_id → tags, PRIMARY KEY (series_id, tag_id));
CREATE TABLE book_tags   (book_id → books ON DELETE CASCADE,   tag_id → tags, PRIMARY KEY (book_id, tag_id));
CREATE TABLE settings (key TEXT PRIMARY KEY, value TEXT);      -- JANGAN simpan token di sini (ikut backup)
```

- **Genre**: volume seri memakai genre seri (`series_tags`); buku lepas memakai `book_tags`. Di API (`Book.genre`) tetap satu teks dipisah koma.
- **API `Book`** tetap punya `series` (nama) dan `genre` (teks), plus field v2 opsional. Field v2 yang tidak dikirim (`None`) saat update tidak mengubah nilai tersimpan (`COALESCE` di `save_book`), supaya form lama tidak menghapus data.
- Semua tulis buku lewat `commands::save_book` (dipakai form & import): rapikan ISBN (checksum hanya dicek untuk input form, lewat `validate_form`; import/backup tidak pernah ditolak karena ISBN), buat seri kalau belum ada (tanpa beda huruf besar/kecil), simpan jenis volume ke seri, atur genre, lalu `prune_unused` (hapus seri tanpa buku & tanpa data, dan tag yang tidak dipakai).
- `PRAGMA foreign_keys = ON` di setiap koneksi; dimatikan sementara selama migrasi.
- **Seri** diubah lewat `commands::save_series` (command `update_series`): nama (nama yang dipakai seri lain ditolak; ganti huruf besar/kecil boleh), judul asli, jenis, status terbit, volume terakhir terbit, diikuti, sinopsis, catatan, dan **seluruh** genre (daftar kosong = tanpa genre). `get_series` mengembalikan `SeriesInfo` dengan `id`; `id` tidak ditulis ke file export (import mencocokkan seri lewat nama). `get_tags` = semua nama genre untuk saran.
- **Form buku**: untuk volume seri yang sudah ada, jenis & genre **tidak dikirim** (diatur di Edit Seri); untuk buku lepas atau seri baru, jenis & genre dikirim dari form.
- **Backup** (`backup.rs`, tahap 3): satu backup = sidik jari SHA-256 isi tabel data (urutan tetap; kunci `settings` berawalan `status.` tidak dihitung) → `VACUUM INTO` ke `<nama>.db.tmp` → verifikasi (`integrity_check` + sidik jari salinan = asli) → ganti nama → catat di `backup/manifest.json` (file, jenis, waktu, ukuran, sidik jari, jumlah buku & seri) → rapikan.
  - Jenis: `otomatis_…` (saat dibuka, sekali sehari, dilewati kalau data sama dengan backup terakhir), `tutup_…` (tombol "Backup & tutup" di pengingat), `manual_…` (tombol "Backup sekarang", selalu dibuat). `sebelum-…` tetap lewat `data::backup_with_prefix`, tidak masuk manifest.
  - Koleksi kosong (0 buku dan 0 seri) tanpa backup sebelumnya tidak dibackup otomatis/saat tutup dan tidak memunculkan pengingat tutup (mis. folder baru sebelum "Pulihkan dari Cloudflare"); backup manual tetap bisa.
  - Retensi: otomatis + tutup = semua dari 7 hari terakhir, terbaru per minggu 8 minggu (minggu ini + 7 sebelumnya), terbaru per bulan 24 bulan; manual 10; `sebelum-…` 10 per jenis. Hanya file di manifest dan `sebelum-<jenis>_<tanggal>….db` yang pernah dihapus; file lain (`books_….db` lama, `terhapus.jsonl`, `manifest.rusak.json`) tidak disentuh.
  - Manifest rusak → disimpan sebagai `manifest.rusak.json`, mulai daftar baru. File backup yang dihapus manual hilang dari daftar. Sisa `*.db.tmp` dibersihkan saat aplikasi dibuka.
  - Pengingat tutup: `onCloseRequested` → `flushDeletes` → `close_check` (sidik jari vs backup terakhir, ringkasan "2 buku ditambah, 1 diubah" dari perbandingan dengan file backup terakhir) → dialog Batal / Tutup tanpa backup / Backup & tutup. Kalau pemeriksaan gagal, jendela tetap tertutup.
  - Command backup berjalan di thread terpisah (`with_db` + `spawn_blocking`). Menu Data menampilkan "Backup terakhir" + peringatan (belum ada backup / lebih dari 7 hari) dan "Periksa semua backup".
- **Cloudflare R2** (`cloud.rs`, tahap 4): bucket privat; isi `db/<nama backup>.db`, `snapshot/tsundoku-terbaru.json` (export v2), `manifest.json`. Request ditandatangani sendiri (AWS SigV4, region `auto`) lewat `ureq`; tanda tangan diuji terhadap nilai acuan dari botocore. PUT S3 atomik, jadi tidak perlu nama sementara.
  - **Kunci (Access Key ID + Secret) hanya di Windows Credential Manager** (crate `keyring`, layanan `tsundoku-r2`). Tidak pernah di database, file, log, tes, atau pesan error, dan tidak pernah dikirim balik ke tampilan. Account ID dan bucket di `settings` (`cloud.account_id`, `cloud.bucket`). Repo publik: jangan pernah menulis Account ID/bucket/kunci asli ke kode atau tes.
  - Antrean: `BackupEntry.uploaded` (waktu unggah) di `manifest.json`; kosong = belum. `cloud_sync` mengunggah yang belum (terlama dulu), lalu JSON, lalu retensi `db/` di R2 (aturan sama dengan lokal, dihitung dari isi R2 sendiri, hanya nama backup buatan mesin yang dihapus), lalu manifest. Tidak ada unggahan kalau antrean kosong. Database hanya dikunci saat menyiapkan data (`cloud::prepare`), tidak selama jaringan.
  - Kapan: setelah backup otomatis saat dibuka (diam-diam; gagal = tetap di antrean), setelah "Backup sekarang", di "Backup & tutup" (paling lama 15 detik, lalu jendela tetap ditutup), dan "Unggah sekarang". `MANIFEST_LOCK` di `backup.rs` mencegah backup dan unggah menulis manifest bersamaan.
  - Menu Data: status "Cloudflare: N belum terunggah / terunggah …", peringatan kalau tertunda > 3 hari, "Cloudflare R2…" (pengaturan + Simpan & uji), "Unggah sekarang", "Pulihkan dari Cloudflare…" (unduh ke folder temp `tsundoku-dari-cloud`, lalu dialog Pulihkan yang biasa).
  - Tes ujung-ke-ujung (diabaikan bawaan): `moto_server -p 5055` lalu `TSUNDOKU_S3_TEST_URL=http://localhost:5055 cargo test s3_tiruan -- --ignored`.
- **Sampul lokal** (`covers.rs`, tahap 5): file di `covers\<sha256 isi>.<jpg|png|webp|gif|avif>` di sebelah `books.db`; `books.cover_file` = nama file, `books.cover_url` tetap link aslinya (sumber). Jenis gambar dicek dari byte pertamanya (HTML yang menyamar ditolak; pesan error menyebut isinya, mis. "halaman HTML" atau awal file dalam hex), maksimal 5 MB, unduhan 10 detik, header `Accept` meniru browser.
  - Tampil lewat protokol `cover://localhost/<nama>` (Windows: `http://cover.localhost/<nama>`, dibuat `convertFileSrc(file, "cover")`), didaftarkan di `lib.rs`; hanya nama berpola hash yang dilayani. Urutan di `Cover.tsx`: file lokal → link asli → sampul pengganti.
  - Sumber saat mengisi: `covers/<cover_file>` di R2 (file hilang, mis. setelah pulihkan) → `cover_url` `data:` (didekode, lalu `cover_url` dikosongkan) → link http(s). Hasil dicatat hanya kalau `cover_url`/`cover_file` belum diubah sejak mulai; `updated_at` tidak diubah.
  - `save_book`: link sampul diganti → `cover_file` dilepas; `cover_file = ""` dari form = hapus sampul.
  - Kapan: setelah buku disimpan (`cache_cover`, latar belakang), saat aplikasi dibuka (`cache_missing_covers`, setelah backup otomatis dan sebelum unggah), dan "Unduh semua sampul" di menu Data. File tak terpakai lebih dari 90 hari dihapus. Di R2, `covers/` hanya bertambah (sampul baru per hash), tidak pernah dihapus otomatis.
  - Tes ujung-ke-ujung unduhan (diabaikan bawaan): server HTTP tiruan, `TSUNDOKU_HTTP_TEST_URL=http://127.0.0.1:5066 cargo test http_tiruan -- --ignored`.
- **Genre** (tahap 6): `rename_tag` (nama yang sudah dipakai genre lain, tanpa beda huruf = digabung: semua seri & buku pindah), `delete_tag` (lepas dari semua seri & buku), `get_tag_stats` (jumlah seri & buku per genre). Dialog "Kelola genre" di menu Data.
- **Tambahkan kembali** (tahap 6): `get_deleted_books` membaca `terhapus.jsonl` (terbaru dulu, baris rusak dilewati, `exists` = judul+seri+volume yang sama sudah ada lagi); `restore_deleted_book(index)` menyimpan buku itu sebagai buku baru (ID baru, `created_at` asli). `terhapus.jsonl` tidak pernah diubah.
- **Filter** (tahap 6, `bookStore.ts` → `matchesFilters`): genre, jenis, kepemilikan (`active` bawaan = semua kecuali dijual). Pilihan filter hanya tampil kalau berguna (lebih dari satu jenis di koleksi, ada genre, ada buku yang bukan "dimiliki"). Rak & halaman seri memakai filter kepemilikan juga (buku dijual tidak tampil di rak secara bawaan). Statistik hanya menghitung buku dimiliki + dipinjamkan; wishlist dan dipinjamkan disebut kecil di bawah "Total buku".
- **Menu Data** (tahap 6): status backup, "Backup sekarang", lalu tiga kelompok buka-tutup (satu terbuka pada satu waktu): Pulihkan & periksa (dari backup lokal, dari Cloudflare, buku yang terhapus, periksa semua backup, buka folder), Cloudflare (unggah sekarang, pengaturan), Koleksi & file (kelola genre, unduh semua sampul, export JSON/CSV, import). Keterangan tiap item = tooltip (`title`).
- **Hapus**: tampilan menyembunyikan buku dan menunggu 5 detik (`UNDO_MS` di `bookStore.ts`) sebelum memanggil `delete_book`; Batalkan = database tidak pernah disentuh. Saat jendela ditutup, penghapusan yang menunggu dijalankan dulu (`onCloseRequested` → `flushDeletes`, butuh izin `core:window:allow-destroy` di `capabilities/default.json`). `delete_book` mencatat isi lengkap buku ke `backup/terhapus.jsonl` (satu baris JSON `{deleted_at, book}`) **sebelum** menghapus; kalau pencatatan gagal, buku tidak dihapus. File ini tidak dipangkas otomatis.

### Migrasi schema
- Versi schema disimpan di `PRAGMA user_version` (lihat `src-tauri/src/db.rs` → `migrate`).
- `CREATE TABLE` di `init_db` sengaja tetap bentuk v0; semua kolom baru lewat langkah migrasi, jadi DB lama & DB baru melewati jalur yang sama.
- v1 (2026-12-14): tambah `series` + `volume`, index `(series COLLATE NOCASE, volume)`, isi otomatis dari judul via `series.rs`. `updated_at` tidak diubah oleh migrasi.
- v2 (2026-12-16, branch `feat/data-v2-backup`): tabel `series`, `tags`, `series_tags`, `book_tags`, `settings`; tabel `books` dibangun ulang (ID dipertahankan) dengan kolom v2. Genre lama → tag; status/rating tidak valid dirapikan; ISBN hanya dirapikan (tanpa tanda hubung/spasi); kode yang bukan ISBN tetap di kolom `isbn` (keputusan user 2026-12-17). `updated_at` tidak diubah. Dicek dengan `PRAGMA foreign_key_check` sebelum commit.
- Dry run v2 dengan salinan DB asli (2026-12-16): 56 buku, 12 seri, semua field (termasuk ISBN & catatan) & timestamp sama, 0 referensi rusak. Tes: `BOOK_MANAGER_TEST_DB=<salinan books.db v1> cargo test db_asli -- --ignored --nocapture`.
- Perubahan schema berikutnya = tambah blok `if version < 3 { ... }`.

---

## Progress

### 2026-06-01
- [x] Diskusi stack: pilih Tauri + React + SQLite
- [x] Test ISBN lookup: Google Books API berhasil untuk buku Indonesia
- [x] Desain schema database awal
- [x] Desain fitur MVP
- [x] Scaffold project Tauri v2 + React + TypeScript via `create-tauri-app`
- [x] Install: Tailwind CSS v4 (`@tailwindcss/vite`), Zustand, `@tauri-apps/api`
- [x] Rust backend: `models.rs`, `db.rs`, `commands.rs` dengan SQLite (rusqlite bundled)
- [x] Tauri commands: `get_books`, `add_book`, `update_book`, `delete_book`
- [x] Frontend: `types.ts`, Zustand store, `googleBooks.ts` (ISBN lookup)
- [x] Komponen UI: `BookCard`, `BookModal`, `Toolbar`, `StatsBar`, `StatusBadge`
- [x] App wired end-to-end: App.tsx → store → invoke → Rust → SQLite
- [x] ISBN lookup: panjang debugging, akhirnya pakai Gramedia URL paste + Google Books (lihat bagian ISBN Lookup)
- [x] Gramedia product page scraping: ✅ `gramedia_product.rs` parse `productDetailMeta` dari `__NEXT_DATA__`
- [x] BookModal: field "URL Gramedia" (kotak kuning) untuk buku Indonesia, ISBN field untuk buku internasional
- (Catatan belakangan: semua lookup di atas kemudian dihapus, lihat "Keputusan: Input Manual". Bagian "ISBN Lookup" yang dirujuk sudah tidak ada.)

### 2026-12-14
Review repo + perbandingan dengan folder lokal: identik. Folder lokal di-`git init` dan disambungkan ke `origin/main`.

**`7dd7634` — Perbaikan bug & README**
- [x] `add_book` / `update_book` mengembalikan baris lengkap dari DB (termasuk `created_at`), sehingga sort "Tanggal Ditambah" langsung benar tanpa reload
- [x] Validasi di Rust: judul wajib, status hanya `unread|reading|finished`, rating 1–5, halaman ≥ 0; `update_book` error kalau id tidak ditemukan
- [x] Error handling di store: gagal muat/hapus → banner, gagal simpan → pesan di form (modal tidak tertutup), cegah double-submit
- [x] Kartu tidak lagi menampilkan "0" yang berdiri sendiri; `created_at` SQLite dibaca sebagai UTC
- [x] README.md ditulis ulang (sebelumnya template Tauri)

**`8dfddca` — Fitur seri & volume**
- [x] Kolom `series` + `volume` lewat migrasi v1, pertama kali memakai `PRAGMA user_version`
- [x] Isi otomatis data lama dari judul: 51/56 buku → 11 seri, tanpa salah kelompok. 5 buku tanpa seri: 5 Centimeters per Second, Frieren Prelude, I want to eat your pancreas, Rascal Does Not Dream of Bunny Girl Senpai, Wee!!!
- [x] Form: field Seri (datalist nama seri yang ada) + Volume; isian otomatis dari judul selama field belum diubah manual
- [x] Tampilan "Seri", sort "Seri & Volume", badge "Vol. N" di kartu list, tombol "+ Vol. N" (isi seri, volume, penulis, penerbit, genre dari volume terakhir)
- [x] Backend menyamakan penulisan nama seri dengan yang sudah ada (case-insensitive)
- Keputusan: "Classroom of the Elite" dan "Classroom of the Elite - 2nd Year" = 2 seri terpisah (penomoran volume mulai dari 1 lagi)

**`2c68c67` — Toolbar & detail seri**
- [x] Toolbar 2 baris: (cari + tambah) | (filter status, sort, tampilan rata kanan); pencarian juga mencocokkan nama seri
- [x] Klik kartu seri → `SeriesDetail.tsx`: header progres, "+ Vol. N", grid volume urut nomor, ikut filter status, "← Semua seri". Klik nomor volume tetap = edit buku. Ganti mode tampilan = kembali ke daftar seri
- [x] Grid card menampilkan label "Vol. N" di cover
- [x] Pesan kosong dibedakan: "belum ada buku" vs "tidak ada yang cocok dengan pencarian atau filter"

**`4781335` — Dokumentasi**
- [x] README.md diterjemahkan ke bahasa Inggris dan diperbarui (fitur seri, data & migrasi, struktur); CLAUDE.md dirapikan

**Perapian data** (langsung di DB dev `target\debug` dan DB standalone `E:\dist\Personal Library`; salinan sebelumnya: `books_sebelum_rapikan.db` di folder masing-masing)
- [x] ISBN Sword Art Online 003: spasi di depan dihapus
- [x] Eighty Six Ep. 2 & 3: "Run Trough" → "Run Through" (judul resmi; typo berasal dari halaman Gramedia)
- [x] Eighty Six Ep. 6: penulis "Asato Asato/ Shirabii" → "Asato Asato" (Shirabii = ilustrator)
- [x] Rascal Does Not Dream of Bunny Girl Senpai: penulis → "Hajime Kamoshida" (Mizoguchi = ilustrator); seri "Rascal Does Not Dream", volume 1 → sekarang 52/56 buku punya seri, 12 seri
- [x] "Classroom of The Elite 02/03" → "Classroom of the Elite 02/03" (konsisten dengan volume lain)
- 3 kode Gramedia 9 digit di kolom ISBN dibiarkan (keputusan user) — ditegaskan lagi 2026-12-17: tetap di kolom ISBN di schema v2

**Backup, export & import** (menu "Data" di header)
- [x] Backup manual → `backup/books_<tanggal>.db` di sebelah `books.db`, simpan 5 terakhir; tombol buka folder backup
- [x] Backup otomatis sebelum migrasi (`sebelum-migrasi-v<N>_…`) dan sebelum import (`sebelum-import_…`), tidak pernah dihapus otomatis
- [x] Export JSON (lengkap, `format_version` 1) dan CSV (BOM UTF-8, koma, status dalam Bahasa Indonesia, cover base64 diganti "(gambar lokal)")
- [x] Import JSON: ringkasan dulu (baru / sama / berbeda / tidak valid), lalu pilih "tambah baru saja" atau "tambah + timpa yang berbeda". Dicocokkan lewat ISBN, lalu judul. `created_at` dari file ikut dipakai untuk buku baru
- [x] Dialog file lewat `tauri-plugin-dialog` dari sisi Rust (command async), jadi tidak perlu permission tambahan di capabilities
- [x] Diuji: 8 unit test di `data.rs` + round-trip dengan DB asli (56 buku identik setelah export → import ke DB kosong). Pertama kali `cargo check` seluruh app berhasil dijalankan di workspace Claude
- Commit: `bd6d75b`

**Pulihkan dari backup & import dari `.db`** (masalah yang ditemukan user: backup berupa `.db`, tapi import hanya menerima JSON)
- [x] Data → "Pulihkan dari backup…": dialog dibuka di folder backup, file diperiksa (SQLite, ada tabel `books`, integrity ok, schema tidak lebih baru), konfirmasi dengan jumlah buku backup vs sekarang, lalu `Connection::restore` (rusqlite feature `backup`) + `migrate`. Isi sebelumnya disimpan sebagai `sebelum-pulihkan_…`
- [x] Backup dari schema lama (v0) otomatis dimigrasi setelah dipulihkan
- [x] Import (gabungkan) juga menerima `.db`: file disalin ke folder sementara, dimigrasi, dibaca; file aslinya tidak diubah. Dideteksi dari header SQLite, bukan ekstensi
- [x] Beda yang dijelaskan di UI: pulihkan = kembali persis ke isi backup; import = hanya menambah/memperbarui, tidak menghapus
- [x] Diuji: 12 unit test + DB asli (backup → hapus semua → pulihkan = identik termasuk id) + DB v0 asli dari awal proyek (56 buku, 51 otomatis punya seri)

- Commit (bersama "Hapus dari form edit" di bawah): `bc7e055`

**Hapus dari form edit** (user: hapus hanya ada di tampilan list, mudah terlewat)
- [x] Tombol "🗑️ Hapus" di kiri bawah form edit (tidak muncul saat tambah buku); klik pertama → "Yakin hapus?" (merah), batal sendiri setelah 4 detik; klik kedua → hapus & tutup form
- [x] `deleteBook` di store sekarang mengembalikan `true/false`, supaya form tetap terbuka dan menampilkan pesan kalau penghapusan gagal

**Dokumentasi rencana**
- [x] Prioritas lama (genre, sort tahun, deskripsi, cover lokal) ditandai ditunda beserta alasannya; 9 ide baru dicatat di "Rencana & ide"

### 2026-12-15
Pertama kali dijalankan di Linux (Ubuntu 26.04): semua dependency Tauri sudah ada, `npm ci` + `npm run tauri dev` langsung jalan. npm 11 memblokir install script esbuild, tapi esbuild tetap berfungsi (biner dari `@esbuild/linux-x64`).

**Identitas aplikasi → "Tsundoku"** (Rencana & ide no. 1)
- [x] Nama dipilih user dari 15 usulan: *tsundoku* (積ん読) = menumpuk buku yang belum dibaca
- [x] `productName`, judul jendela, header, `<title>`: "Tsundoku". Paket Cargo `tauri-app` → `tsundoku` (exe `tsundoku.exe`), lib `tsundoku_lib`, paket npm `tsundoku`
- [x] Ikon baru: tiga buku berdiri + satu buku bersandar di rak, warna indigo di latar slate (sesuai tema UI saat itu; diganti warna Washi 2026-12-16). Semua ukuran dibuat dengan `tauri icon`. Ikon juga dipakai sebagai favicon & logo di header
- [x] Nomor versi tampil kecil di sebelah nama di header
- [x] Versi dinaikkan 0.1.0 → **0.2.0** (rilis pertama dengan nama Tsundoku)
- [x] Tag git `v0.2.0` (annotated) di commit ini; mulai sekarang setiap versi diberi tag `vX.Y.Z`
- [x] Gambar sisa template dihapus: `public/vite.svg`, `public/tauri.svg`, `src/assets/react.svg`
- [x] Teks yang terlihat user ikut diganti: filter dialog file ("Backup Tsundoku", "Export / backup Tsundoku") dan pesan error import/pulihkan ("bukan database Tsundoku"). Bundle NSIS diberi `publisher` "nerif7", `copyright` "© 2026 nerif7" + deskripsi (tampil di installer & "Apps & features" Windows)
- Sengaja tidak diganti: `identifier` `com.bookmanager.app`, field `app` di export JSON, env var tes `BOOK_MANAGER_TEST_DB*`
- [x] Repo GitHub di-rename user `book_manager` → `tsundoku` (URL lama dialihkan GitHub). Remote lokal: `git remote set-url origin git@github.com:nerif7/tsundoku.git` (Linux sudah; Windows perlu dijalankan sendiri)
- **Saat memperbarui versi standalone di Windows**: taruh `tsundoku.exe` di `E:\dist\Personal Library\` lalu hapus `tauri-app.exe` yang lama. `books.db` & `backup/` tetap di tempatnya, jadi data tidak hilang. Shortcut lama yang menunjuk ke `tauri-app.exe` perlu dibuat ulang

### 2026-12-16
Repo lokal Windows diperbarui ke `v0.2.0`, remote diganti ke `tsundoku`, folder lokal di-rename `E:\Private_project\tsundoku`. Setelah rename folder, `cargo clean` di `src-tauri` diperlukan (cache build menyimpan path lama). `npm audit fix` → 0 kerentanan.

**Redesign tampilan → tema "Washi"** (branch `redesign`)
- 4 arah tema dibuat sebagai preview (Perpustakaan hangat, Washi, Minimalis modern, Slate dipoles); user memilih **Washi**: kertas washi + tinta sumi + aksen vermilion, sudut tajam
- [x] Token tema: semua kelas warna Tailwind langsung (`bg-slate-800`, `text-indigo-400`, ...) diganti token (`bg-surface`, `text-muted`, `bg-accent`, `text-danger`, ...). Palet terang & gelap hanya di `src/index.css`
- [x] Mode terang/gelap: default ikut sistem; tombol bulan/matahari di header menyimpan pilihan (`localStorage`, kunci `tsundoku-theme`). `initTheme()` dipanggil sebelum render supaya tidak ada kilatan warna
- [x] Font: Zen Kaku Gothic New (teks) + Shippori Mincho (judul, kelas `font-display`) via `@fontsource`, dibundel lokal, **hanya subset Latin** (±120 KB; subset Jepang ±87 MB). Huruf Jepang memakai font bawaan Windows (Yu Mincho / Yu Gothic)
- [x] Header lebih tipis, logo ikut tema, 積読 di samping judul; statistik jadi 5 kartu + progress bar; toolbar dalam satu kartu dengan filter pill dan ikon tampilan
- [x] Kartu buku: ikon SVG edit/hapus, badge "Belum Dibaca" hanya bergaris tepi, sampul pengganti (juga saat URL sampul mati)
- [x] **Tampilan Seri jadi "rak buku"** dan jadi tampilan default saat aplikasi dibuka: satu rak per seri (volume berjajar, bisa digeser ke samping), garis hijau = selesai, pita emas = sedang dibaca, slot "+ Vol. N" di ujung rak; buku tanpa seri di rak bertingkat
- [x] Form buku & dialog: kerangka `Dialog` bersama (Esc menutup), form lebih lebar dengan sampul di kiri, status = tombol pilihan, rating = bintang yang bisa diklik
- [x] Ikon aplikasi diganti warna Washi; semua emoji di UI diganti ikon SVG; `src/App.css` (sisa template, tidak di-import) dihapus
- [x] Versi dinaikkan 0.2.0 → **0.3.0** (rilis tema Washi) di `tauri.conf.json`, `Cargo.toml`, `Cargo.lock`, `package.json`, `package-lock.json`; tag `v0.3.0`

### 2026-12-23
**Schema v2 tahap 1** di-commit (`8272768`, CI hijau). Database dev dipulihkan dari `sebelum-migrasi-v1_…` lalu dimigrasi ulang dengan aturan ISBN final (3 kode Gramedia tetap di kolom ISBN).

**Schema v2 tahap 2: lapisan data + tampilan seri, kepemilikan, hapus dengan Batalkan** (branch `feat/data-v2-backup`)
- [x] Command baru `get_series`, `get_tags`, `update_series`; `delete_book` mencatat ke `backup/terhapus.jsonl`
- [x] Dialog **Edit Seri** (`SeriesEditDialog.tsx`): dari ikon pensil di header rak dan tombol "Edit seri" di halaman seri. Ganti nama seri ikut memindahkan halaman seri yang sedang terbuka
- [x] Input genre berbentuk chip (`TagInput.tsx`): saran dari genre yang ada, Enter/koma menambah, Backspace menghapus chip terakhir, penulisan genre yang sudah ada dipakai kalau hanya beda huruf
- [x] Halaman seri: judul asli, jenis, status terbit, "Terbit s/d Vol. N", genre, sinopsis, catatan, dan "Belum punya: Vol. x–N sudah terbit" (kalau volume terakhir terbit > volume yang dimiliki dan seri masih diikuti)
- [x] Form buku: Jenis + Genre (buku lepas / seri baru) atau ringkasan jenis & genre seri (seri yang sudah ada); Kepemilikan, Dipinjam oleh, Bahasa edisi; ISBN pindah ke baris Tahun/Halaman
- [x] Badge kepemilikan di kartu list & grid; di rak: label "Dipinjam", sampul wishlist/dijual dipudarkan
- [x] Hapus sekali klik (form & list) + notifikasi "… dihapus · Batalkan (5)" di kiri bawah, ditumpuk per buku (`UndoToasts.tsx`)
- [x] Tes: 21 lulus (baru: edit seri & genre, nama seri bentrok/isian salah ditolak, hapus tercatat di `terhapus.jsonl`); DB asli tetap lolos migrasi & export/import. Tampilan dicek lewat pratinjau browser dengan data salinan DB

**Schema v2 tahap 3: mesin backup lokal**
- [x] Modul `backup.rs` (detail di "Schema Database" → Backup); crate baru `sha2`
- [x] Backup otomatis harian saat dibuka (setelah koleksi dimuat), pengingat saat ditutup (`CloseBackupDialog.tsx`), backup manual lewat mesin yang sama (`manual_…`, 10 terakhir; sebelumnya `books_…`, 5 terakhir)
- [x] Menu Data: status backup terakhir + peringatan, "Periksa semua backup"
- [x] Tes: 31 lulus (baru 10: sidik jari, lewati kalau sama, sekali sehari, sisa .tmp, ringkasan tutup, retensi 400 hari, sebelum-… per jenis, manifest/backup rusak, status); salinan DB asli: backup otomatis 56 buku terverifikasi

**Schema v2 tahap 4: unggah ke Cloudflare R2** (2026-12-24)
- [x] R2 diaktifkan, bucket privat `tsundoku` (Standard, public access mati) dibuat di dashboard
- [x] Modul `cloud.rs` + command `cloud_info/save/clear/test/sync/list_backups/download_backup`; crate baru `ureq`, `hmac`, `keyring`
- [x] Dialog Cloudflare R2, status & item cloud di menu Data, unggah saat dibuka / backup manual / Backup & tutup, Pulihkan dari Cloudflare
- [x] Tes: 35 lulus (baru: tanda tangan = botocore, XML daftar objek, validasi pengaturan, format waktu) + uji ujung-ke-ujung terhadap S3 tiruan (moto): unggah, retensi di R2, objek lain tidak disentuh, isi unduhan sama persis, antrean, daftar pulihkan, bucket salah
- Belum diuji dengan R2 asli dan Credential Manager asli (butuh token dari user)

**Schema v2 tahap 5: sampul lokal** (2026-12-24)
- [x] Modul `covers.rs`, command `cache_cover` / `cache_missing_covers`, protokol `cover://`; crate baru `base64`
- [x] Sampul ikut diunggah ke `covers/` di R2 (hanya yang belum ada); `SyncResult.covers`
- [x] `Cover.tsx` memakai file lokal dulu; form: "Hapus sampul" juga untuk sampul lokal; menu Data: "Unduh semua sampul"
- [x] Tes: 40 lulus (baru 5: nama/jenis/simpan sekali, data URL dipindah, hasil tidak ditulis kalau sumber berubah, ganti/hapus link melepas file, rapikan 90 hari) + uji unduh ke server HTTP tiruan + uji R2 tiruan dengan sampul; urutan sumber sampul dicek di pratinjau
- Belum diuji dengan server gambar asli (Gramedia, Goodreads/Amazon, Imgur, Google) — sandbox tidak bisa menjangkaunya

**Schema v2 tahap 6: tampilan** (2026-12-24)
- [x] Menu Data dirapikan: kelompok buka-tutup (pilihan "E" dari pratinjau), keterangan jadi tooltip
- [x] Filter genre / jenis / kepemilikan di toolbar + tombol × hapus filter; label pendek supaya toolbar tetap dua baris
- [x] Statistik tanpa wishlist & dijual; "Kelola genre"; "Buku yang terhapus" → Tambahkan kembali
- [x] Tes: 42 lulus (baru: ganti nama/gabung/hapus genre, tambahkan kembali dari terhapus.jsonl); tampilan dicek di pratinjau
**Schema v2 tahap 7: uji akhir & rilis** (mulai 2026-12-24)
- Temuan: folder harian `E:\dist\Personal Library` sudah memakai exe dari tahap 2 sejak 2026-12-23 16:38 (migrasi v2 berjalan di data asli). Dicek: `sebelum-migrasi-v1_2026-12-23_163844.db` = salinan 14 Des persis; `books.db` v2 berisi 56 buku dengan semua kolom sama dengan v1; integrity & foreign key bersih; satu buku percobaan "AAA" ditambah lalu dihapus (ada di `terhapus.jsonl`). Exe itu belum punya backup otomatis/Cloudflare/sampul lokal; v0.3.0 tidak bisa membuka DB v2 lagi.
- [x] Backup otomatis/tutup dilewati untuk koleksi kosong (supaya uji "Pulihkan dari Cloudflare" di folder kosong tidak mengunggah backup 0 buku); tes baru, 43 lulus; tes DB asli (migrasi, export/import, backup) lolos pada `sebelum-migrasi-v1` dari folder harian
- [x] Versi 0.3.0 → **0.4.0** di 5 file (6 tempat), `node scripts/check-version.mjs v0.4.0` lolos
- [x] Build rilis 0.4.0 diuji 2026-12-24, dicek dengan skrip terhadap `sebelum-migrasi-v1` folder harian:
  - Uji A (`E:\dist\uji-v040`, dari v1): migrasi ke v2, 56 buku dengan semua kolom sama persis, integrity ok; `sebelum-migrasi-v1` = v1 persis; backup `otomatis` (56 buku) dan `tutup` (56 buku + sampul) utuh dan tercatat di manifest; 56/56 sampul tersimpan (sebagian kini AVIF dari Gramedia), nama file cocok dengan isi DB
  - Uji B (`E:\dist\uji-kosong`, folder kosong → Pulihkan dari Cloudflare): tidak ada backup otomatis untuk koleksi kosong; `sebelum-pulihkan` 0 buku; hasil pulihkan 56 buku (backup dari DB dev; satu-satunya beda `updated_at` satu buku yang memang diedit di dev); 56/56 sampul diambil dari R2 dan hash isinya cocok dengan namanya; pengaturan cloud ikut terpulihkan dari backup
- [x] Merge ke `main` (`ecabf60`), tag `v0.4.0`, Release dipublish; terpasang di folder harian 2026-12-24 14:02 (56 buku lama sama persis, backup terunggah, 57/57 sampul, Cloudflare terisi)

- Ditunda (bukan bagian v0.4.0): daftar backup bertanggal di dialog pulihkan lokal (sekarang pemilih file yang dibuka di folder backup), folder kedua lokal (D8 opsional), "Tambah ke wishlist" dari slot "+ Vol. N" di rak

### 2026-12-24 — tampilan Android (branch `feat/android-viewer`)
- [x] Keputusan user dicatat (Worker, kode email, Washi HP, barcode nanti) → commit di branch
- [x] Pratinjau 3 layar HP (Rak, Detail seri, Detail buku) dengan data asli → user: "sudah cocok"
- [x] Folder `viewer/` (paket npm sendiri, versi 0.1.0):
  - Worker: hanya `GET/HEAD` `/api/snapshot` dan `/api/covers/<sha256>.<jpg|png|webp|gif|avif>` (nama lain ditolak); halaman lain dilayani Workers Assets. Cek JWT Access (RS256, kunci dari `<team>/cdn-cgi/access/certs`, `iss`, `aud`, `exp`, email) di setiap `/api`; tanpa secret `ACCESS_*` semua `/api` ditolak 503. `preview_urls` dimatikan
  - Layar: Rak (tab Semua/Belum dibaca/Sedang, rak per seri, kotak "Vol. N belum punya"/"Vol. N berikut"), Semua buku (filter status, dipinjamkan, dilepas), Wishlist ("Belum punya" per seri yang diikuti + buku wishlist), Detail seri, Detail buku (ISBN besar + Salin), cari (judul/seri/penulis/penerbit/genre/ISBN). Terang/gelap ikut HP
  - Offline: salinan snapshot di Cache Storage (`tsundoku-data-v1`), service worker menyimpan halaman/JS/CSS/font sejak dipasang dan sampul yang pernah tampil; keterangan "Data per …" (titik kuning + pesan kalau offline/login habis, tombol "Masuk lagi")
- [x] Uji: `npm run build` (tsc 3 config) lolos; `wrangler dev` dengan R2 lokal berisi snapshot dari `export_json` asli (56 buku) + 56 sampul: tanpa secret 503, POST 405; JWT tiruan: sah 200 (header & cookie), email/aud/iss lain, kedaluwarsa, tanda tangan palsu, kid asing → 401; nama sampul aneh/`..` → 400/404; screenshot 390×844 terang & gelap, cari judul & ISBN, offline setelah dibuka sekali (halaman + sampul tampil)
- [x] CI: job baru `viewer` (npm ci + build di `viewer/`)
- Catatan: sampul dikirim ukuran asli (total 17 MB untuk 56 sampul, terbesar ±2 MB); dimuat per layar (lazy) dan disimpan di HP setelah tampil sekali. Thumbnail bisa ditambah nanti kalau terasa berat di data seluler
- [x] Deploy (2026-12-24, Node 26 — Wrangler butuh Node ≥ 22.19): Worker `tsundoku` di subdomain workers.dev akun (subdomain sengaja tidak diganti karena dipakai juga Worker lain, `vg-collection-sync`); bindings `BUCKET` (R2 `tsundoku`) dan `ASSETS`; Previews mati
- [x] Access: Zero Trust Free; Worker → tab Security → Enable access, **All traffic**, sesi **7 hari**; kebijakan `Cloudflare account members` + `Owner only` (Include → Emails = email user); login methods aplikasi: Cloudflare + **One-time PIN**; tiga secret `ACCESS_*` terpasang
- [x] Dicek user: login kode email di Incognito → rak tampil dengan data & sampul; terpasang di HP; `wrangler logout` setelahnya (viewer tetap jalan)

### 2026-12-28 — perbaikan teknis, rilis `v0.5.1` (merge `chore/teknis` → `main` sebagai `3d631b9`, branch dihapus, tag & Release dipublish)
- [x] **CSP** menggantikan `csp: null` (rincian di "Catatan teknis"). Diuji di sandbox dengan build tampilan + kebijakan yang sama: 56 sampul (web & file lokal), font, pratinjau file di form, dialog Pantau terbitan → tanpa pelanggaran; skrip sisipan & iframe asing terblokir. Konfigurasi lolos validasi `cargo build` (CSP tertanam di exe)
- [x] Checklist "Selesai kalau" schema v2 di `plan.md` dicentang dengan buktinya; "Periksa semua backup" di folder harian belum tercatat dijalankan
- [x] Analisis kode (2026-12-28) → diperbaiki di branch yang sama, rilis **v0.5.1**:
  - **Dependensi**: `cargo audit` menemukan 9 kerentanan di `Cargo.lock` (mis. `serde_json` stack overflow pada JSON tak tepercaya, CVE SQLite bawaan `libsqlite3-sys`, `url`, `cookie`, `quick-xml`). `cargo update` + `rusqlite` 0.32 → **0.44** (`DatabaseName::Main` → `MAIN_DB`) → tersisa `zbus` (hanya build Linux, tidak ada di exe Windows). npm: update patch dalam rentang (`@tauri-apps/api` 2.13 sejalan dengan crate `tauri` 2.13); `npm audit` bersih. Cek ulang sebelum rilis: `cargo install cargo-audit` lalu `cargo audit` di `src-tauri`
  - **Database gagal dibuka saat start** (rusak, folder tidak bisa ditulis, migrasi gagal): dulu `expect` → exe rilis tertutup tanpa pesan (tanpa konsol). Kini `startup_failed` di `lib.rs` menampilkan kotak pesan (`rfd`, sebelum jendela ada) berisi penyebab, lokasi `books.db`, dan cara memulihkan dari `backup\`, lalu keluar. `init_db`/`open_db` mengembalikan error berupa kalimat (`Result<Connection, String>`). **Jendela dibuat di `setup` setelah database siap** (`"create": false` di `tauri.conf.json` + `WebviewWindowBuilder::from_config`): uji pertama menunjukkan jendela dari config sudah terbuka di belakang kotak pesan dan memanggil `get_books`/backup otomatis sebelum `manage()` (banner error merah). Diuji user di Windows: `books.db` palsu → hanya kotak pesan; dihapus → jendela normal, koleksi baru
  - **Migrasi batal kalau backup sebelum migrasi gagal** (dulu hanya `eprintln!` lalu tetap migrasi): database tidak diubah, pesan "Pembaruan dibatalkan". Penting sebelum schema v3
  - Rapi: 12 peringatan clippy diperbaiki dengan tangan (tanpa rustfmt; `h.update(b"R")` = byte yang sama, sidik jari backup tidak berubah), CI kini menjalankan `cargo clippy --all-targets -- -D warnings`; jeda antarunduhan sampul pakai `tokio::time::sleep`
  - Tes +2 (migrasi dibatalkan saat folder backup tidak bisa dibuat lalu berjalan normal setelah bisa; file bukan SQLite → pesan, file tidak disentuh). `cargo test` 88 lolos, 6 diabaikan
  - Catatan: folder build di sandbox sempat berbeda format dari laptop (sisa rustfmt lama di `db/data/backup/covers/cloud/isbn/series.rs`); disamakan dari laptop sebelum diubah — **laptop = sumber kebenaran**
  - Pelajaran: folder build di sandbox juga punya `ImportDialog`/`RestoreDialog` versi lama, sehingga dua ikon yang dipakai di laptop terlihat "tidak terpakai" dan sempat dihapus (Vite di laptop langsung error; dikembalikan). Sebelum menghapus atau mengubah kode berdasarkan analisis, samakan seluruh `src/` dan `src-tauri/src/` dari laptop dulu
- Keputusan user: versi Rust **tidak dikunci** (laptop & CI ikut stable terbaru; `rustup update` sesekali, mis. sebelum rilis); deploy viewer lewat GitHub Actions **tidak dibuat** (butuh token Cloudflare di GitHub Secrets; `npm run deploy` dari laptop cukup); pindai barcode ISBN di HP **di-hold** (koleksi masih belasan seri)

### 2026-12-28 — pantau terbitan Gramedia, tahap 0–1 (branch `feat/pantau-terbitan`)
- [x] Keputusan user: Special Set = bukti volume ada (digabung per nomor); seri tanpa nomor = "pantau manual + judul baru"; branch harus matang (rincian `plan.md` → D15)
- [x] Tahap 0: `scripts/gramedia-fixtures.mjs` (dijalankan user) → 14 jawaban mentah `/ai/search` di `src-tauri/tests/fixtures/gramedia/` (12 seri + "Yonezawa Honobu" + nama Rascal lengkap). Temuan: `(Akhir)` = akhir arc (judul tidak boleh mengubah status seri); CotE 2nd Year juga punya komik; satu volume bisa dua SKU; kode SKU tampaknya memuat lini (hanya pemeriksa silang)
- [x] Tahap 1: `src-tauri/src/gramedia.rs` — penyaring murni (tanpa jaringan/DB): `normalize`, `guess_line`, `analyze` (lini judul, kata kunci + batas kata, seri saudara `- …`, token volume `001`/`Vol. 1`/`Ep. 1`/`4.5`, varian Special Set/+ Merchandise digabung, SKU dobel), `sku_kind` (peringatan saja), `suggest` (hanya naik), `parse_response` (JSON aneh = error). Modul belum dipanggil dari command (`#![allow(dead_code)]` sampai tahap 2)
- [x] Tes 20 (semua memakai fixture asli): 12 seri cocok dengan koleksi (CotE 1–5 + 4.5, SAO 1–11 dengan vol 10 hanya Special Set, Eminence 1–6, Eighty Six 1–6, …), komik tidak pernah lolos (dicek lewat SKU di 7 seri), Hyouka & Rascal tanpa nomor ditebak, saran tidak pernah turun/sama, jawaban HTML/rusak ditolak. `cargo test` 63 lolos, clippy bersih untuk modul ini
- [x] Tahap 2 (pratinjau hanya-baca):
  - Rust `gramedia.rs`: `inputs(conn)` (seri + volume di rak: dimiliki/dipinjamkan), `preview_with(inputs, fetch, pause)` (alur lengkap, `fetch` bisa diganti untuk tes), `preview_live` (ureq, User-Agent `tsundoku-personal/<versi>`, timeout 10 detik, jeda 1 detik antarpermintaan, ikuti `has_next` maks. 5 halaman, jawaban bukan JSON = error untuk seri itu saja). Seri tidak diikuti / tamat dilewati tanpa permintaan. Judul tanpa nomor hanya di `unnumbered` (seri bernomor: dianggap dibuang; seri tanpa nomor: kandidat). Dalam satu volume: versi biasa ber-stok dulu
  - Command `gramedia_preview` (DB dibaca sebentar lewat `with_db`, jaringan di `spawn_blocking`, tidak menulis apa pun)
  - Tampilan: menu Data → Koleksi & file → "Pantau terbitan (pratinjau)…" → `GramediaPreviewDialog` (tombol "Mulai pengecekan", ringkasan, urutan saran → gagal → tanpa nomor/tidak ditemukan → sesuai → dilewati; per seri: punya / terbit s/d / Gramedia, lini, badge, Rincian: dipakai per volume, dibuang per alasan, kandidat tanpa nomor, tanda varian/stok habis/SKU komik). Tidak ada tombol simpan
  - Tes +5 (alur 12 seri dengan fixture: hanya Silent Witch yang dapat saran, 11 jeda; seri dilewati tanpa permintaan; gagal/HTML di satu seri tidak menghentikan lainnya; ikut halaman 2; input DB hanya volume di rak) + 1 diabaikan `gramedia_asli` (jaringan sungguhan: `cargo test gramedia_asli -- --ignored --nocapture`). `cargo test` 68 lolos, 6 diabaikan
- [x] Masukan user dari pratinjau (Hyouka vol 5–6 terbaca "Bukan seri ini"):
  - Aturan baru `paren_volume`: judul yang **diakhiri** `(<kata kunci> N)` = volume N (pola Haru, mis. "Approximating … (Hyouka 5)"); ketat: harus di akhir, isi kurung = kata kunci utuh + angka saja. Hyouka kini terbaca Vol. 5, 6 (punya 1–6 → sesuai); "Hyouka" saja tetap tidak ditebak; buku lain penulis yang sama tetap dibuang
  - **Saklar "Pantau" per seri** (permintaan user): terpisah dari "Diikuti" (yang juga mengatur peringatan "Belum punya"). Disimpan di `settings` kunci `gramedia.off.<id seri>` = "1" hanya kalau dimatikan (menyala = kunci tidak ada; tanpa migrasi; ikut backup, jadi mengubahnya ikut dihitung "berubah" oleh backup/pengingat tutup). Command `gramedia_set_monitor(series_id, on)` (seri tak dikenal ditolak). Seri dimatikan = "Dilewati: Pantau dimatikan", tanpa permintaan ke Gramedia. Saklar ada di setiap baris dialog pratinjau; menyalakan seri yang dilewati → "Dicek saat Cek ulang"
  - Tes +6 (Hyouka kurung, Hyouka lewat nama penulis, aturan kurung ketat, pantau dimatikan tanpa permintaan, saklar tersimpan per seri). `cargo test` 72 lolos, 6 diabaikan
  - Masukan user berikutnya (Hyouka vol 1 "Hyouka" terbuang): judul = nama seri saja dianggap **Vol. 1** (`VolumeHit.assumed`, tampil "(dianggap Vol. 1: judul hanya nama seri)"), hanya kalau seri itu bernomor (ada volume lain) dan belum ada Vol. 1; kalau tidak, tetap kandidat tanpa nomor (Rascal tetap manual). Tidak memengaruhi saran (yang dipakai volume tertinggi). Hyouka kini Vol. 1, 5, 6. `cargo test` 73 lolos
- [x] Tahap 2 di-commit `382ffc5`
- [x] Tahap 3 — kata kunci & lini judul per seri (persiapan untuk seri yang namanya beda di Gramedia; keputusan user 2026-12-28: alat perbaikan, bukan wajib diisi):
  - `settings`: `gramedia.keyword.<id>` (hanya kalau beda dari nama seri, dibandingkan setelah `normalize`) dan `gramedia.line.<id>` (`light_novel`/`plain`; tidak ada = otomatis). `save_search` (kata kunci dirapikan: spasi tunggal, 1–100 karakter, tanpa karakter kontrol; seri tak dikenal ditolak), `prune_orphans` (hapus `gramedia.off/keyword/line.*` milik seri yang sudah tidak ada; dijalankan saat menyimpan pengaturan, bukan saat pratinjau)
  - `preview_with` memakai kata kunci khusus untuk pencarian **dan** pencocokan judul, lini pilihan mengalahkan tebakan; `SeriesPreview` + `custom_keyword`, `line_override`, `guessed_line` (kosong kalau tidak ada produk), `original_title`
  - "Coba": `trial_input` + command `gramedia_try(series_id, keyword, line)` — satu seri, dicek walau pantau mati/tidak diikuti/tamat, **tidak menyimpan**. Command `gramedia_save_search(series_id, keyword?, line?)` (null = bawaan)
  - Tampilan: tombol "Atur pencarian" di tiap baris → panel kata kunci (+ "Pakai judul asli" kalau ada judul asli) + lini judul (Otomatis — tertebak: …, Light Novel, Tanpa awalan) + Coba / Kembalikan bawaan / Tutup; hasil Coba tampil di baris dengan banner "Hasil coba — belum disimpan" + Simpan / Batal; baris menulis "kata kunci khusus" dan "(diatur)". Seri "Tidak ditemukan" diarahkan ke Atur pencarian
  - Tes +5 (kata kunci khusus: "Otonari no Tenshi" → fixture Aku Dimanjakan Vol. 1–4, nama seri tetap; lini dipaksa Tanpa awalan di CotE → komik terbaca + peringatan SKU, tanpa produk = tanpa tebakan; Coba tidak menyimpan & tetap dicek; simpan/bawaan/isian tidak sah; pengaturan seri terhapus dibersihkan tanpa menyentuh `cloud.*`). `cargo test` 78 lolos, 6 diabaikan
- [x] Tahap 4 — Simpan / Abaikan (keputusan user 2026-12-28: **tanpa pengecekan otomatis**, **tanpa riwayat & Batalkan** — keputusan diambil saat itu dengan Rincian di depan mata; nilai tetap bisa diubah di Edit seri dan backup harian menyimpan nilai lama):
  - `apply_latest(series_id, volume, expected)`: satu-satunya jalur fitur ini yang mengubah data koleksi — hanya `series.latest_volume` (+ `updated_at`); ditolak kalau `expected` ≠ nilai sekarang ("sudah berubah sejak pengecekan, klik Cek ulang"), kalau tidak lebih tinggi dari nilai sekarang **dan** dari volume tertinggi di rak (dimiliki/dipinjamkan), atau angka tidak sah (NaN/∞/≤0/≥1000). Command `gramedia_apply_latest(series_id, volume, expected, skus)`
  - Abaikan: `gramedia.ignore.<id>` = volume tertinggi yang diabaikan (tidak pernah turun); saran ≤ nilai itu disembunyikan, saran lebih tinggi muncul lagi. Command `gramedia_ignore`
  - Seri tanpa nomor: SKU dikenal di `status.gramedia.known.<id>` (JSON; `status.*` = tidak ikut sidik jari backup). Pengecekan pertama (`known` belum ada) mencatat semua kandidat diam-diam (`record_known`, ditulis `persist_first_records` di command `gramedia_preview`; "Coba" tidak pernah mencatat). Berikutnya produk baru = `new_titles` (`NewTitle {item, skus}`, dikelompokkan per judul dasar: versi biasa + Special Set = satu entri). Simpan = `apply_latest` dengan nomor dari user + tandai SKU dikenal; Abaikan = `gramedia_mark_known`
  - `prune_orphans` ikut membersihkan `gramedia.ignore.*` dan `status.gramedia.known.*`
  - Tampilan: menu "Pantau terbitan…" (bukan lagi "pratinjau"); baris saran: "Simpan: terbit s/d Vol. N" + Abaikan; baris "Judul baru (n)": judul, "+ n versi lain", isian "Volume berapa?" (bawaan = tertinggi + 1), Simpan / Abaikan; konfirmasi hijau "Tersimpan: … Rak sekarang menampilkan 'Belum punya'" + rak dimuat ulang; catatan "Saran sampai Vol. N sudah diabaikan" dan "n judul dicatat sebagai sudah dikenal"; kaki dialog "Tidak ada yang berubah sebelum kamu klik Simpan di sebuah seri"
  - Tes +5 (simpan hanya mengubah `latest_volume` — seri lain & semua buku identik; penolakan turun/sama/basi/tidak sah tidak mengubah apa pun; abaikan sampai volume itu saja, Vol. 7 kelak muncul lagi; seri tanpa nomor dicatat dulu lalu satu judul baru tanpa dobel Special Set, hilang setelah Simpan; Coba tidak mencatat). `cargo test` 83 lolos, 6 diabaikan
- [x] Tahap 4b — wishlist & notifikasi "belum lengkap" (permintaan user 2026-12-28; centang wishlist menyala secara bawaan):
  - `apply_suggestion(conn, id, volume, expected, skus, wishlist)` dalam **satu transaksi** (`unchecked_transaction`): `apply_latest` + `add_wishlist` + `mark_known`; gagal di mana pun = tidak ada yang berubah. Command `gramedia_apply_latest(…, wishlist: Vec<WishItem>) -> Vec<i64>` (id buku wishlist baru; tampilan memanggil `cacheCover` untuk tiap id)
  - `add_wishlist`: `WishItem {volume, title, cover_url}`; volume yang sudah ada di koleksi (kepemilikan apa pun) dilewati; volume di atas nilai yang disimpan ditolak; penulis/penerbit/bahasa dari buku seri itu; sampul hanya https; judul 1–300 karakter; `save_book` ownership `wishlist`, status `unread`
  - Tampilan: centang "Tambahkan Vol. … ke wishlist" (bawaan menyala) di baris saran = volume Gramedia ≤ saran yang belum ada di koleksi; di baris judul baru: "Tambahkan ke wishlist". Konfirmasi menyebut "n volume masuk wishlist"
  - **Perbaikan "Belum punya"**: `SeriesDetail` dulu menghitung buku wishlist sebagai dimiliki (peringatan hilang setelah masuk wishlist). Kini `missingInfo(books, latest)` di `lib/series.ts` (`isOwned`: hanya owned/loaned; wishlist & sold tidak) → "Belum punya: Vol. X–Y sudah terbit (n ada di wishlist)."
  - **Notifikasi header** `IncompleteNotice`: "N seri belum lengkap" = seri `follow ≠ false` dengan `missingInfo` tidak kosong dan belum diabaikan; dihitung dari koleksi, tanpa internet; hilang kalau 0. Popover per seri: Lihat (buka halaman seri), **Abaikan** = `koleksi.abaikan_belum_lengkap.<id>` = nilai "terbit s/d" saat itu (muncul lagi kalau nilai itu naik), **Berhenti mengikuti** = `follow=false`. Commands `incomplete_dismissed`, `dismiss_incomplete(series_id, upto)`; `prune_orphans` ikut membersihkan kuncinya
  - Tes +3 (transaksi gagal = buku & nilai tidak berubah; wishlist melewati volume yang sudah ada & menolak volume di atas saran; abaikan "belum lengkap" per nilai). Tes DB kini memakai folder sementara unik per tes (dua tes dengan nama seri sama dulu bisa bentrok saat paralel). `cargo test` 86 lolos, 6 diabaikan
- [x] "Belum punya" menghitung volume yang terlewat di awal/tengah (pertanyaan user 2026-12-28: beli Vol. 3 dari seri yang terbit s/d 5): `missingInfo` kini mengembalikan `volumes` = setiap nomor bulat 1 s/d "terbit s/d" yang tidak dimiliki/dipinjamkan (+ "terbit s/d" sendiri kalau pecahan) → "Belum punya: Vol. 1, 2, 4, 5". `volumeRanges` dipindah ke `lib/series.ts`. Kalau seri sengaja dimulai di tengah: Abaikan (sampai volume baru) atau Berhenti mengikuti
- [x] Versi 0.4.0 → **0.5.0** (5 file, 6 tempat); build rilis + uji salinan data asli di `E:\dist\uji-v050` lolos (tanpa internet: 12 seri "Gagal dicek", tidak ada yang berubah; dengan internet: hasil semua seri, Simpan + wishlist, Abaikan notifikasi bertahan setelah buka ulang)
- [x] Tahap 5 selesai: merge `2a86930`, tag & Release `v0.5.0` (2026-12-28). CI sempat merah karena `.gitignore` (`*secret*.json`) menahan fixture `secrets-of-the-silent-witch.json`; diberi pengecualian khusus file itu
- Catatan: seri yang judulnya tanpa nama seri & nomor (mis. Serial Bumi Tere Liye: Bumi, Bulan, Matahari, …) tidak bisa dipantau — matikan Pantau, isi nomor volume & "terbit s/d" sendiri
- ~~Berikutnya: tahap 5 — uji akhir dengan salinan DB asli (daftar seri asli, Simpan satu saran di salinan, offline / Gramedia error → tidak ada yang berubah), lalu rilis v0.5.0~~

### 2026-12-25 — sampul kecil di tampilan HP (viewer 0.1.1)
- [x] Keputusan user: dikecilkan oleh Cloudflare (bukan aplikasi Windows), lebar ±300 px
- [x] Worker: rute `/api/thumbs/<hash>.<ext>` → sampul dari R2 dikecilkan lewat binding **Cloudflare Images** (`"images": {"binding": "IMAGES"}` di `wrangler.jsonc`), `width 300, fit scale-down`, WebP kualitas 78. AVIF (input AVIF hanya paket Enterprise) dan GIF dikirim apa adanya; kalau pengecilan gagal (format, kuota) → sampul asli. Paket Images Free: 5.000 transformasi unik/bulan, ditagih per kombinasi gambar+parameter, jadi ±56 per bulan
- [x] Tampilan: rak, daftar, grid seri pakai `/api/thumbs/`, detail buku pakai `/api/covers/` (urutan cadangan: kecil → asli → link → pengganti). Service worker: cache sampul `tsundoku-covers-v2` (v1 berisi ukuran asli, dibuang otomatis)
- [x] Uji `wrangler dev` (Images disimulasikan lokal): 56 sampul 16,9 MB → 1,93 MB (49 WebP + 7 AVIF asli), contoh 300×439; rak memuat 56 `thumbs`, 0 `covers`; detail memuat 1 `covers`; screenshot 3x tetap tajam
- Deploy: `npx wrangler login` → `npm run deploy` (binding Images ikut otomatis)

---

## Panduan Kerja (untuk Claude & developer)

- **Bahasa**: UI dan CLAUDE.md dalam Bahasa Indonesia; README.md dalam bahasa Inggris (diperbarui menyeluruh untuk v0.4.0 + viewer pada 2026-12-24; perbarui setiap ada fitur yang terlihat pengguna).
- **Database dev**: `src-tauri/target/debug/books.db` (folder yang sama dengan `.exe` dev). Backup dulu sebelum menjalankan versi yang membawa migrasi.
  - **`cargo clean` ikut menghapus database dev** (`target\debug\books.db`, `backup\`, `covers\`). Salin ketiganya ke luar `target` dulu, jalankan `cargo clean`, lalu `cargo build` dan salin balik **sebelum** `npm run tauri dev` (kalau tidak, app dev membuat `books.db` kosong). `target` bisa tumbuh belasan GB setelah dependensi sering berganti versi (2026-12-28: 18,7 GiB); `cargo clean` sesekali setelah rilis cukup
- **Migrasi schema**: tambah blok `if version < N { ... }` di `db.rs` → `migrate`, dalam transaksi. Jangan ubah `CREATE TABLE` v0. Uji migrasi terhadap salinan DB asli, termasuk menjalankannya dua kali.
- **Deteksi seri** ada di dua tempat yang harus selalu sama: `src-tauri/src/series.rs` (migrasi) dan `src/lib/series.ts` (form). Pola yang dikenali: `Vol. N`, `Volume N`, `Ep. N`, atau angka 1–3 digit (boleh desimal) setelah nama seri yang diikuti spasi, `:`, `-`, atau akhir judul. Unit test ada di `series.rs`.
- **Cek sebelum commit**: `npx tsc --noEmit`, `npm run build`, `cargo check` / `cargo test` di `src-tauri`, lalu coba `npm run tauri dev`. Uji dengan DB asli (pada salinan): `BOOK_MANAGER_TEST_DB=<path> cargo test -- --ignored --nocapture` (tambahkan `BOOK_MANAGER_TEST_DB_OLD=<db lama>` untuk menguji pulihkan dari schema lama).
- **Backup**: folder `backup/` di sebelah `books.db`. Pulihkan lewat Data → Pulihkan dari backup; kalau aplikasi tidak bisa dibuka sama sekali, tutup aplikasi lalu salin file backup menimpa `books.db`. Sebelum mengubah DB secara manual, pakai Data → Backup sekarang.
- **Format export JSON**: kalau struktur file berubah, naikkan `EXPORT_FORMAT_VERSION` di `data.rs`; file dengan versi lebih tinggi ditolak oleh aplikasi versi lama.
- **Tema & warna**: jangan menulis warna Tailwind langsung (`bg-slate-800`, `text-red-400`, hex di `style`). Pakai token yang ada (`paper`, `surface`, `sunken`, `line`, `ink`, `ink-soft`, `muted`, `accent`, `danger`/`success`/`info`/`warn` + varian `-soft`/`-solid`/`-line`, `star`, `cover-1..4`, `shelf`, `ribbon`). Token baru: tambahkan di **tiga** tempat di `src/index.css` — blok `:root` (terang), `:root[data-theme="dark"]` (gelap), dan `@theme inline`. Cek di kedua mode. Kontras teks minimal 4.5:1.
- **Font**: judul pakai kelas `font-display` (Shippori Mincho), selain itu otomatis Zen Kaku Gothic New. Ketebalan baru → import file `latin-<berat>.css` + `latin-ext-<berat>.css` di `main.tsx`; jangan import `index.css` / subset `japanese` dari `@fontsource` (puluhan MB).
- **Ikon UI**: tambahkan di `src/components/icons.tsx`, jangan pakai emoji atau simbol teks (×, ▾, ☰).
- **Ikon**: sumbernya `src-tauri/icons/icon-source.svg`. Setelah mengubahnya, jalankan `npx tauri icon src-tauri/icons/icon-source.svg`, hapus folder `android/` & `ios/` yang ikut dibuat, lalu salin SVG ke `public/icon.svg` (favicon, tanpa baris komentar). Logo di header adalah komponen `Logo.tsx` yang warnanya ikut tema, jadi ubah juga bentuknya di sana kalau ikonnya diganti.
- **CI & rilis** (`.github/workflows/`):
  - `ci.yml` jalan di setiap push (semua branch) dan pull request, di Ubuntu: `npm ci` → `node scripts/check-version.mjs` → `npm run build` (termasuk `tsc`) → `cargo test`; job kedua `viewer`: `npm ci` + `npm run build` di `viewer/`. Merge ke `main` hanya kalau hijau.
  - `release.yml`: push tag `vX.Y.Z` → build `tsundoku.exe` portable di Windows (`--no-bundle`, tanpa installer) → **draft** release berisi `tsundoku.exe` + `tsundoku.exe.sha256` dan petunjuk memperbarui. Isi bagian "Perubahan", lalu Publish manual. Bisa juga dijalankan manual (Actions → Release → Run workflow, isi tag yang sudah ada).
  - Urutan rilis: naikkan versi di 5 file → `node scripts/check-version.mjs` → commit → merge ke `main` → `git tag -a vX.Y.Z -m "…"` → `git push origin vX.Y.Z`.
  - `scripts/check-version.mjs` membaca dari folder kerja; tanpa argumen = semua versi seragam, dengan tag (`v0.4.0`) = semua harus 0.4.0.
  - Folder `.github/workflows/` tidak bisa ditulis lewat sesi jarak jauh: file workflow baru/berubah dikirim ke user untuk disalin manual.
- **Rahasia**: repo ini **public**. Token (mis. Cloudflare R2) tidak pernah ditulis ke file di repo, ke tabel `settings`, atau ke tes; simpan di Windows Credential Manager. `.gitignore` sudah mengabaikan `.env*`, `*.pem`, `*.key`, `*secret*.json`, `*credentials*.json`, `*.db`, `backup/`, `covers/`, `.wrangler/`, `.dev.vars*`, `viewer/dev-data/`. Secret Worker (`ACCESS_*`) hanya lewat `npx wrangler secret put`.
- **Tampilan Android (`viewer/`)**: paket npm terpisah (tidak ikut `npm ci`/build aplikasi Windows; versinya sendiri, tidak dicek `check-version.mjs`).
  - Coba lokal: `cd viewer` → `npm install` → `npm run dev` (data dari `viewer/dev-data/`: `tsundoku-terbaru.json` hasil Export JSON + folder `covers/`; folder ini diabaikan git). Worker asli lokal: `npm run preview` dengan `.dev.vars` berisi `ALLOW_LOCAL=1` (hanya berlaku di localhost, tidak pernah ikut deploy).
  - Deploy dari laptop: `npx wrangler login` (sekali, lewat browser) → `npm run deploy` → alamat `https://tsundoku.<subdomain>.workers.dev`.
  - Access (sekali, menu dashboard per 2026-12-24):
    - Workers & Pages → Worker `tsundoku` → tab **Security** → **Enable access** → **All traffic**, sesi 7 hari → Apply.
    - Zero Trust → Integrations → **Identity providers**: One-time PIN harus ada (bawaan).
    - Zero Trust → Access controls → **Applications** → `tsundoku - Cloudflare Workers`: tab **Policies** → kebijakan Allow, Include → **Emails** (bukan "Email domain"/"Emails ending in": domain `gmail.com` membuka akses ke semua akun Gmail) = email user; tab **Login methods** → tambahkan **One-time PIN** → Save.
    - **AUD Tag**: halaman aplikasi yang sama, bagian "Application Audience (AUD) Tag" (64 karakter hex tanpa tanda hubung; bukan Policy ID/Application ID). Team domain: Zero Trust → Settings → Team domain (`https://<tim>.cloudflareaccess.com`).
  - Secret Worker (diketik di terminal, tidak pernah ke repo/chat): `npx wrangler secret put ACCESS_TEAM_DOMAIN`, `ACCESS_AUD`, `ACCESS_EMAIL`. Tanpa ketiganya semua `/api` menjawab 503.
  - Di HP: buka alamatnya di Chrome → login kode email → menu ⋮ → Tambahkan ke layar utama / Instal aplikasi. Data berganti setiap aplikasi Windows mengunggah ke Cloudflare (buka aplikasi / backup manual / Backup & tutup); ketuk "Data per …" di HP untuk memuat ulang.
  - Cabut akses (mis. HP hilang): Zero Trust → Team & Resources → Users → cabut sesi, atau ubah kebijakan aplikasi. `npx wrangler logout` hanya mencabut izin deploy di laptop; viewer, secret, dan Access tetap jalan.
  - Jangan tulis alamat workers.dev, email, team domain, AUD, atau Account ID ke repo (repo public).
  - Warna: token di `viewer/src/index.css` disalin dari `src/index.css`; kalau tema Windows berubah, salin ulang bagian token.
- **Versi**: ubah di `tauri.conf.json`, `Cargo.toml`, dan `package.json` (+ `package-lock.json`) bersamaan, lalu beri tag git `vX.Y.Z` pada commit-nya. Header membaca versi lewat `getVersion()` (dari `tauri.conf.json`), jadi di browser biasa (`npm run dev` tanpa Tauri) versi tidak tampil.
- **Line ending**: file di repo disimpan LF (kecuali yang lama). Peringatan "LF will be replaced by CRLF" di Windows aman diabaikan.
- **Database standalone (dipakai sehari-hari)**: `E:\dist\Personal Library\books.db`, di sebelah exe aplikasi (`tsundoku.exe`; sebelum 2026-12-15 `tauri-app.exe`). Update = timpa exe saja, jangan hapus folder. `books.db` dicari di folder exe, jadi nama exe bebas diganti asal foldernya sama. Ubah data hanya saat aplikasi tertutup, dan simpan salinan sebelumnya.
- **Data di halaman Gramedia tidak selalu benar**: typo judul ("Run Trough") dan ilustrator ikut di kolom penulis ("Asato Asato/ Shirabii"). Cek ke sumber resmi sebelum menyalin.
- **Data yang masih terbuka**: 3 "ISBN" 9 digit (`512402026` Aku Dimanjakan… 1, `512502028` Classroom of the Elite 03, `512402028` The Eminence in Shadow 2) adalah kode produk Gramedia, bukan ISBN. Sengaja dibiarkan sampai ISBN asli diambil dari buku fisiknya. Kolom `genre` masih kosong untuk semua buku.

## Catatan Teknis / TODO
- Cover dari file disimpan sebagai data URL base64 di kolom `cover_url` → DB cepat membengkak. Pertimbangkan simpan file ke app data dir dan simpan path-nya saja.
- Lokasi `books.db` saat ini di folder yang sama dengan `.exe` (fallback ke app data dir). Aman untuk install NSIS `currentUser`, tapi gagal di Program Files. Kalau dipindah, perlu migrasi file lama.
- Field `description` ada di schema & tipe tetapi belum ada di form (ditunda).
- `identifier` di `tauri.conf.json` sengaja tetap `com.bookmanager.app`: dipakai untuk app data dir (fallback lokasi DB). Mengubahnya = DB di app data dir lama tidak ditemukan.
- Field `app` di export JSON tetap `"book_manager"` (tidak divalidasi saat import; dibiarkan supaya file lama & baru seragam).
- CSP di `tauri.conf.json` (sejak branch `chore/teknis`, 2026-12-28): skrip hanya dari app, tanpa iframe/object, `connect-src` hanya IPC (jaringan Gramedia/R2/sampul lewat Rust, bukan tampilan), gambar dari `https:`/`http:`/`data:`/`blob:`/protokol `cover`. `devCsp` sama + `ws://localhost:1420` (HMR Vite). `dangerousDisableAssetCspModification: ["style-src"]` supaya Tauri tidak menambah hash ke `style-src` (hash membuat `'unsafe-inline'` diabaikan). Kalau menambah sumber baru di tampilan (fetch langsung, font/iframe luar), sesuaikan CSP-nya
