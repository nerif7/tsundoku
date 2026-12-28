# Rencana backup & struktur data Tsundoku

Terakhir diperbarui: 17 Desember 2026 · Sumber: [dokumen Claude Docs](https://claude.ai/artifact/EVnLTS7M3SntHuehLPa3Re) (diekspor ke file ini)

## Ringkasan

Rencananya adalah satu migrasi ke schema v2 (tabel seri, genre sebagai tag, kolom kepemilikan dan jenis buku, sampul lokal) dan mesin backup yang menyimpan salinan terverifikasi di lokal dan di Cloudflare R2. Cloudflare sekaligus menjadi sumber data untuk tampilan Android yang hanya untuk melihat. Semuanya dikerjakan setelah CI + Releases dan dirilis sebagai v0.4.0; tampilan Android menyusul tanpa perubahan schema.

Prinsip "sekali untuk jangka panjang" diterapkan dengan tiga cara: semua kolom yang mungkin dibutuhkan masuk dalam satu migrasi; data per seri punya tabel sendiri; dan backup mencakup database, sampul, serta salinan JSON yang tetap bisa dibaca walaupun aplikasinya tidak ada.

### Keputusan yang perlu diambil

Ubah kolom Keputusan di setiap baris; penjelasan lengkapnya ada di bagian "Keputusan yang perlu diambil".

| # | Keputusan | Rekomendasi | Keputusan |
| --- | --- | --- | --- |
| D1 | Seri sebagai tabel sendiri | Ya, tabel `series` | Setuju |
| D2 | Bentuk genre | Tabel tag, banyak genre per seri | Setuju |
| D3 | Kolom kepemilikan/wishlist sekarang | Ya, UI menyusul | Setuju |
| D4 | Ilustrator & penerjemah | Dua kolom terpisah | Tidak Perlu |
| D5 | Jenis buku (LN/manga/novel) | Kolom `kind` | Setuju |
| D6 | Hapus permanen atau Sampah | Sampah, kosong otomatis 30 hari | Ubah — Permanen saja, dengan opsi undo selama 5 detik, jaga jaga tidak sengaja |
| D7 | Sampul lokal | File `covers\<hash>` | Setuju |
| D8 | Folder kedua | Folder cloud (OneDrive/Google Drive), pilih yang mana | Ubah — Kalau di cloudflare bagaimana, saya mau nnti ada versi android hanya untuk melihat, sebagai pengingat kalau belanja ke toko buku<br>fungsi edit tetap di versi windows |
| D9 | Database langsung di cloud | Tidak | Setuju |
| D10 | Pemicu backup | Saat dibuka + saat ditutup | Ubah — Pengingat backup setiap mau ditutup<br>dan ada backup otomatis sebagai jaga jaga |
| D11 | Retensi | 7 harian, 8 mingguan, 24 bulanan, 10 manual | Setuju |
| D12 | Format backup | `.db` + sampul + JSON terbaru | Setuju |
| D13 | Tempat pengaturan | Tabel `settings` | Setuju |
| D14 | Integrasi API | Kolom sekarang, tombol AniList nanti | Tidak Perlu |

## Kondisi sekarang

Database harian (`E:\dist\Personal Library\books.db`, 36 KB, schema v1) berisi 56 buku dan **belum punya satu pun backup**: folder `backup\` di sebelahnya tidak ada. Satu-satunya salinan adalah `books_sebelum_rapikan.db` dari 14 Desember 2026, di disk yang sama.

### Isi data nyata (dicek dari salinan, 16 Desember 2026)

| Field | Terisi | Catatan |
| --- | --- | --- |
| title, author, publisher, year, pages, cover\_url, status | 56/56 | Lengkap |
| isbn | 55/56 | 52 ISBN-13 valid; 3 berisi kode produk Gramedia 9 digit |
| series, volume | 52/56 | 12 seri, tanpa celah volume; 4 buku lepas |
| notes | 1/56 | Hampir tidak dipakai |
| genre | 0/56 | Kolom ada, belum pernah diisi |
| rating | 0/56 | Kolom ada, belum pernah diisi |
| description | 0/56 | Kolom ada, tidak ada di form |

Pola koleksi: 4 penerbit (Phoenix Gramedia 30, m&c! 18, Haru 7, Akad 1), status 42 belum dibaca / 1 sedang / 13 selesai, tahun terbit edisi Indonesia 2017–2026 (22 buku tahun 2026).

### Yang sudah ada di kode

- **Schema**: satu tabel `books` + indeks seri. Versi disimpan di `PRAGMA user_version`; migrasi bertahap di `db.rs`, dengan backup otomatis sebelum migrasi.
- **Backup manual**: tombol "Backup sekarang" memakai `VACUUM INTO` ke `backup/books_<tanggal>.db`, menyimpan 5 terakhir.
- **Backup otomatis terbatas**: hanya sebelum migrasi, import, dan pulihkan (prefix `sebelum-…`), tanpa batas jumlah.
- **Export**: JSON (format v1, bisa di-import balik) dan CSV (untuk Excel). **Pulihkan** dari file `.db` dengan cek integritas dan migrasi otomatis.

### Celah yang ditemukan

1. **Semua salinan ada di satu disk.** Kalau disk `E:` rusak atau hilang, data dan backup-nya hilang bersamaan.
2. **Sampul tidak ikut backup.** 51 dari 56 sampul adalah link ke `image.gramedia.net` (2 Amazon, 2 Imgur, 1 Google). Kalau link itu mati, backup database tidak bisa mengembalikan gambarnya.
3. **Tidak ada backup rutin.** Backup hanya terjadi kalau diingat atau saat migrasi/import.
4. **Tidak ada catatan kapan backup terakhir** dan tidak ada peringatan kalau sudah lama tidak backup.

## Struktur data yang diusulkan (schema v2)

Usulannya adalah satu migrasi besar ke schema v2 yang memasukkan semua kolom dan tabel yang mungkin dibutuhkan beberapa tahun ke depan, termasuk yang tampilannya baru dibuat nanti. Kolom kosong di SQLite hampir tidak memakan tempat, sedangkan setiap migrasi tambahan berarti backup, tes, dan risiko baru.

### Prinsip

- **Data per seri disimpan sekali**, di tabel `series`. Volume tidak lagi menyalin genre, judul asli, atau jenis buku masing-masing.
- **Data per buku fisik** (edisi Indonesia yang kamu pegang) tetap di `books`.
- **Kolom ditambah sekarang, tampilan boleh menyusul.** Contohnya kepemilikan/wishlist: kolomnya masuk v2, form-nya dibuat saat fiturnya dikerjakan.
- **Tidak ada data yang dibuang.** Semua isi lama dipindahkan; yang tidak cocok masuk `notes`.

### Tabel baru: `series`

| Kolom | Tipe | Isi | Alasan |
| --- | --- | --- | --- |
| id | INTEGER PK |  | Seri bisa diganti nama tanpa menyentuh semua volume |
| name | TEXT UNIQUE NOCASE | "Sword Art Online" | Pengganti kolom teks `books.series` |
| original\_title | TEXT | "ソードアート・オンライン" / romaji | Pencarian dengan judul asli |
| kind | TEXT | light\_novel, manga, novel, lainnya | Filter dan statistik per jenis |
| status | TEXT | ongoing, tamat, hiatus, tidak\_tahu | Tahu apakah masih ada volume yang akan terbit |
| latest\_volume | REAL | 12 | Volume terakhir yang terbit di Indonesia (diisi manual), untuk tanda "Vol. 12 sudah terbit" |
| follow | INTEGER 0/1 | 1 | Seri yang masih kamu ikuti; 0 = berhenti beli, celah tidak ditandai |
| description | TEXT |  | Sinopsis seri (lebih berguna daripada per volume) |
| notes | TEXT |  | Catatan bebas |
| created\_at, updated\_at | TEXT |  | Sama seperti buku |

### Kolom baru dan berubah di `books`

| Kolom | Tipe | Isi | Alasan |
| --- | --- | --- | --- |
| series\_id | INTEGER → series.id |  | Menggantikan teks `series` |
| kind | TEXT | Sama seperti di seri | Untuk buku lepas; volume mengikuti seri-nya |
| language | TEXT | id, en, ja | Default `id` |
| ownership | TEXT | owned, wishlist, loaned, sold | Dasar fitur wishlist dan pinjaman; default `owned` |
| loaned\_to | TEXT |  | Diisi kalau `ownership = loaned` |
| cover\_file | TEXT | `a3f9….jpg` | Nama file sampul lokal di folder `covers\` |

Kolom yang tetap: isbn, title, author, publisher, year, pages, cover\_url (jadi sumber asal gambar), description, status, rating, notes, volume, created\_at, updated\_at. Kolom `books.genre` dan `books.series` diganti oleh tabel di bawah dan `series_id`.

### Tabel genre/tag

- `tags (id, name UNIQUE NOCASE)` — daftar genre: Romance, School, Fantasy, …
- `series_tags (series_id, tag_id)` dan `book_tags (book_id, tag_id)` — genre melekat ke seri; buku lepas punya genre sendiri.

Satu buku bisa punya banyak genre, nama genre tidak tertulis berbeda-beda ("Rom-Com" vs "romcom"), dan statistik genre jadi satu query.

### Tabel `settings`

`settings (key TEXT PK, value TEXT)` menyimpan pengaturan aplikasi di dalam database, sehingga ikut backup: nama bucket dan endpoint Cloudflare, folder kedua lokal (opsional), retensi, waktu unggah terakhir. Contoh kunci: `cloud.bucket`, `cloud.endpoint`, `backup.keep_daily`. **Token API Cloudflare tidak disimpan di sini**, karena tabel ini ikut terunggah; token ada di Windows Credential Manager.

### Aturan data yang diperketat

- **ISBN**: disimpan tanpa tanda hubung dan spasi. Checksum diperiksa hanya untuk kode 10 atau 13 digit yang dimasukkan lewat form, supaya salah ketik ketahuan. Kode yang bukan ISBN (3 kode Gramedia) tetap di kolom ISBN (keputusan 17 Desember 2026).
- **Volume** tetap REAL (mendukung 4.5); unik per seri kecuali buku lain sengaja dibedakan edisinya.
- **Kunci asing aktif** (`PRAGMA foreign_keys = ON`): buku tidak bisa menunjuk ke seri yang tidak ada.

### Yang sengaja tidak dimasukkan

Tanggal beli dan harga, tanggal mulai/selesai baca, serta sort tahun dibuang sesuai keputusan 16 Desember 2026. Kondisi fisik buku, rak/lokasi fisik, dan multi-pengguna juga tidak dimasukkan karena tidak ada kebutuhan yang jelas.

## Sumber data & API

**Keputusan (16 Desember 2026): integrasi API tidak dipakai.** Aplikasi tetap sepenuhnya offline untuk data buku; genre, judul asli, dan status seri diisi manual. Bagian ini disimpan sebagai referensi kalau suatu saat dibutuhkan.

Tidak ada sumber yang bisa melengkapi data edisi Indonesia secara otomatis dan andal. Sumber terbaik untuk data per buku tetap kamu sendiri (buku fisik dan halaman toko), sedangkan AniList cocok untuk data per seri (genre, judul asli, status terbit di Jepang).

| Sumber | Cakupan untuk koleksimu | Data yang berguna | Akses | Peran yang diusulkan |
| --- | --- | --- | --- | --- |
| [AniList GraphQL](https://docs.anilist.co/guide/rate-limiting) | Seri aslinya (Jepang); light novel ada di tipe MANGA format NOVEL | Genre, tag, judul romaji/Jepang, status terbit, jumlah volume Jepang, sinopsis | Tanpa key untuk data publik; 90 request/menit, kadang diturunkan ke 30 | **Utama untuk data seri**: isi genre, judul asli, status |
| [MangaUpdates API](https://www.mangaupdates.com/topic/4sw0ahm/mangaupdates-api-comments-suggestions-bugs) | Manga, manhwa, light novel | Genre, kategori, judul alternatif, penerbit | `api.mangaupdates.com`; baca data dibatasi hanya oleh proteksi DDoS; dokumentasi minim | Cadangan kalau AniList tidak punya serinya |
| [MangaBaka](https://mangabaka.org/api) | Gabungan beberapa sumber (termasuk AniList/MAL) | Data seri | Endpoint publik tanpa login; gratis untuk pemakaian pribadi dengan atribusi | Alternatif; belum perlu |
| [Google Books](https://developers.google.com/books/docs/v1/using) | Sebagian edisi Indonesia ada, tapi tipis | Judul, penulis, penerbit, tahun | Query `isbn:`; tanpa key sangat terbatas, dengan API key kuotanya resmi | Opsional: isi otomatis saat menambah buku baru dari ISBN |
| [Open Library](https://openlibrary.org/dev/docs/api/books) | Lemah untuk buku Indonesia | Data buku dan sampul per ISBN | Tanpa key; sampul per ISBN dibatasi | Tidak diusulkan |
| [ISBN Perpusnas](https://isbn.perpusnas.go.id) | Basis data ISBN resmi Indonesia | Judul, penulis, penerbit per ISBN | Pencarian web; tidak ditemukan API publik | Cek manual, misalnya untuk 3 kode Gramedia |
| Situs Gramedia | Asal 51 dari 56 sampulmu | Sampul, sinopsis | Tidak ada API publik; scraping rapuh dan melanggar aturan situs | Tidak diusulkan; cukup unduh sampul dari link yang kamu tempel sendiri |

### Hasil uji cakupan

- `Sword Art Online 001 Aincrad` (ISBN 9786230305528) **ditemukan** di Google Books: penerbit M&C!, tahun 2021. Jumlah halaman, kategori, dan sampul **tidak ada**.
- Dua ISBN lain yang diuji (Phoenix Gramedia dan m&c! lama) tidak bisa dibuka dari sini, jadi cakupannya belum pasti. Kesimpulannya, Google Books hanya membantu sebagian dan tidak bisa diandalkan untuk melengkapi koleksi lama.
- AniList dan MangaUpdates tidak bisa diuji langsung dari sini; datanya tentang karya aslinya, bukan edisi Indonesia.

### Yang bisa dilengkapi otomatis

| Data | Sumber | Cara |
| --- | --- | --- |
| Genre per seri | AniList | Tombol "Cari di AniList" di halaman seri → pilih hasil yang cocok → genre diusulkan, kamu yang menyetujui |
| Judul asli, status ongoing/tamat | AniList | Sama, sekali per seri |
| Sinopsis seri | AniList | Sama; bahasa Inggris |
| Penulis/penerbit/tahun buku baru | Google Books | Opsional saat mengetik ISBN di form Tambah Buku |
| Sampul | Link yang kamu tempel | Diunduh dan disimpan lokal (lihat Mekanisme backup) |
| Jumlah halaman, penerjemah, ilustrator edisi Indonesia | Tidak ada sumber andal | Manual dari buku fisik |

### Aturan untuk semua integrasi

- **Tidak pernah menimpa data tanpa persetujuan.** Hasil API ditampilkan sebagai usulan berdampingan dengan data sekarang.
- **Hanya dipanggil saat kamu klik**, tidak berjalan otomatis di belakang. Aplikasi tetap bekerja penuh tanpa internet.
- **Yang dikirim hanya judul atau ISBN.** Tidak ada data pribadi.
- ID hasil pencocokan disimpan (`anilist_id`), jadi pencarian berikutnya langsung tepat.
- Butuh izin jaringan di Tauri (request dari sisi Rust) dan pengaturan CSP. Ini pekerjaan terpisah dan bisa dikerjakan setelah schema v2 dan backup selesai.

## Mekanisme backup

Backup otomatis berjalan sekali sehari saat aplikasi dibuka, dan saat ditutup kamu diingatkan kalau ada perubahan. Setiap backup membuat salinan terverifikasi di folder `backup\` di sebelah `books.db`, lalu mengunggahnya ke Cloudflare R2 bersama sampul dan versi JSON yang bisa dibaca tanpa aplikasi.

### Tiga lapis salinan

| Lapis | Lokasi | Isi | Melindungi dari |
| --- | --- | --- | --- |
| 1. Data hidup | `E:\dist\Personal Library\books.db` + `covers\` | Database dan sampul yang dipakai | — |
| 2. Backup lokal | `E:\dist\Personal Library\backup\` | Snapshot `.db` bertanggal, catatan buku terhapus | Salah hapus, salah import, file rusak, update aplikasi bermasalah |
| 3. Cloudflare R2 | Bucket privat `tsundoku` | Snapshot `.db`, sampul, JSON terbaru | Disk `E:` rusak/hilang, laptop rusak atau hilang; juga sumber data tampilan Android |
| (Opsional) Folder kedua lokal | Flashdisk/HDD eksternal | Sama dengan R2 | Cadangan tanpa internet |

Ini mengikuti prinsip 3-2-1: tiga salinan, dua media berbeda, satu di luar perangkat.

### Kapan backup dibuat

| Pemicu | Kondisi | Nama file |
| --- | --- | --- |
| Aplikasi dibuka (otomatis, jaga-jaga) | Belum ada backup otomatis hari ini | `otomatis_2026-12-16_0912.db` |
| Aplikasi ditutup (dengan pengingat) | Ada perubahan dan kamu memilih "Backup & tutup" | `tutup_2026-12-16_2230.db` |
| Tombol "Backup sekarang" | Selalu | `manual_2026-12-16_1505.db` |
| Sebelum migrasi, import, pulihkan | Selalu (sudah ada) | `sebelum-import_….db`, dst. |

Backup saat dibuka menangkap keadaan sebelum kamu mengubah apa pun hari itu, sehingga selalu ada titik aman untuk kembali. Backup saat ditutup menangkap hasil kerja hari itu.

### Langkah satu kali backup

1. **Cek perubahan.** Hitung sidik jari isi data (SHA-256 dari isi semua tabel dalam urutan tetap). Kalau sama dengan backup terakhir, lewati, kecuali backup manual.
2. **Buat snapshot** dengan `VACUUM INTO` ke file sementara `*.tmp` di `backup\`. Cara ini aman walaupun database sedang terbuka, dan sudah dipakai sekarang.
3. **Verifikasi**: buka file `.tmp` read-only, jalankan `PRAGMA integrity_check`, dan pastikan jumlah buku dan seri sama dengan aslinya. Kalau gagal, hapus file dan tampilkan peringatan.
4. **Ganti nama** `.tmp` menjadi nama akhirnya. Penggantian nama bersifat atomik, jadi tidak pernah ada file setengah jadi dengan nama asli.
5. **Unggah ke R2**: snapshot `.db`, sampul yang hash-nya belum ada di R2, dan `tsundoku-terbaru.json` (export lengkap format v2). Setiap file diunggah ke nama sementara lalu disalin ke nama akhirnya.
6. **Kalau offline atau unggahan gagal**: catat di antrean, coba lagi di backup berikutnya. Backup lokal tetap dianggap berhasil.
7. **(Opsional) Salin ke folder kedua lokal** dengan pola `.tmp` lalu ganti nama yang sama.
8. **Catat di `manifest.json`** (lokal dan di R2): waktu, nama file, ukuran, sidik jari, jumlah buku, hasil verifikasi, status unggah.
9. **Rapikan** backup lama sesuai retensi, di lokal dan di R2.

Semua langkah berjalan di thread terpisah. Kegagalan apa pun tidak menghentikan aplikasi, hanya memunculkan pemberitahuan.

### Susunan folder

```
E:\dist\Personal Library\
  tsundoku.exe
  books.db
  covers\a3f9c1….jpg
  backup\
    otomatis_2026-12-16_0912.db
    tutup_2026-12-16_2230.db
    manual_2026-12-16_1505.db
    sebelum-import_2026-12-10_2001.db
    terhapus.jsonl
    manifest.json

R2 bucket "tsundoku"
  db/otomatis_2026-12-16_0912.db …
  covers/a3f9c1….jpg
  snapshot/tsundoku-terbaru.json
  manifest.json
```

### Retensi

| Jenis | Disimpan | Ukuran perkiraan |
| --- | --- | --- |
| Otomatis harian | 7 hari terakhir | 7 × 40 KB |
| Otomatis mingguan | Satu per minggu, 8 minggu terakhir | 8 × 40 KB |
| Otomatis bulanan | Satu per bulan, 24 bulan terakhir | 24 × 40 KB |
| Manual | 10 terakhir | 10 × 40 KB |
| Sebelum-… (migrasi, import, pulihkan) | 10 terakhir per jenis | Kecil |
| Sampul | Semua yang masih dipakai; yang tidak dipakai lagi dihapus setelah 90 hari | ± 10–15 MB untuk 56 buku |

Total database backup di bawah 3 MB walaupun koleksi bertambah beberapa kali lipat. Yang terbesar adalah sampul.

### Sampul disimpan lokal

- Saat buku disimpan dengan `cover_url` berupa link, aplikasi mengunduh gambarnya ke `covers\<hash>.<ext>` dan mengisi `cover_file`. Link aslinya tetap disimpan sebagai sumber.
- Sampul dari file (sekarang disimpan sebagai base64 di database) dipindah ke `covers\` saat migrasi.
- Tampilan memakai file lokal; kalau file tidak ada, memakai link; kalau link juga gagal, memakai sampul pengganti.
- Tombol "Unduh semua sampul" untuk mengisi 56 sampul yang sudah ada, sekali jalan.

### Status dan peringatan

- Menu Data menampilkan "Backup terakhir: hari ini 09:12 · Cloud: terunggah 09:12" (atau "Cloud: tertunda").
- Peringatan muncul kalau backup terakhir lebih dari 7 hari, unggahan tertunda lebih dari 3 hari, atau verifikasi gagal.
- Dialog Pengaturan Backup: isi akun Cloudflare (endpoint, bucket, token), uji koneksi, lihat daftar backup lokal dan di R2, buka folder, "Backup sekarang", "Periksa semua backup".

### Pemulihan

- Pulihkan dari `.db` tetap seperti sekarang (dengan backup "sebelum-pulihkan"), ditambah daftar backup bertanggal di dialog sehingga tidak perlu mencari file.
- **Pulihkan dari cloud**: kalau `backup\` lokal hilang (mis. laptop baru), pilih snapshot dari daftar di R2; aplikasi mengunduhnya lalu memakai jalur pulihkan yang sama, dan sampul diunduh dari `covers/` di R2.
- **Buku yang terhapus**: dari `terhapus.jsonl`, pilih buku lalu "Tambahkan kembali", tanpa memulihkan seluruh database.
- Kalau aplikasi sama sekali tidak bisa dipakai, `tsundoku-terbaru.json` bisa dibuka di editor teks atau di-import ke aplikasi versi mana pun yang mendukung format v2.

## Migrasi ke schema v2

Migrasi berjalan sekali saat versi baru pertama kali dibuka, di dalam satu transaksi, setelah backup `sebelum-migrasi-v1` dibuat otomatis. Kalau satu langkah gagal, database kembali persis seperti sebelumnya.

### Langkah di dalam transaksi

1. Buat tabel `series`, `tags`, `series_tags`, `book_tags`, `settings`.
2. Isi `series` dari nilai unik `books.series` (12 seri), dengan penulisan huruf yang sudah dirapikan di v1. `kind` diisi `light_novel` sebagai tebakan awal; bisa diubah per seri.
3. Bangun ulang tabel `books` dengan kolom baru (`series_id`, `kind`, `language`, `ownership`, `loaned_to`, `cover_file`). SQLite tidak bisa mengubah struktur kolom dengan aman di tempat, jadi caranya: buat `books_new`, salin semua baris, hapus `books` lama, ganti nama. ID buku dipertahankan.
4. Isi `series_id` dari nama seri; `ownership = owned`, `language = id`.
5. Rapikan ISBN: hapus tanda hubung dan spasi. Tiga kode 9 digit tetap di kolom ISBN.
6. Buat ulang indeks dan aktifkan `PRAGMA foreign_keys`.
7. `PRAGMA user_version = 2`, lalu commit.

### Langkah setelah transaksi

- **Sampul base64 ke file**: kalau ada `cover_url` berupa `data:`, tulis ke `covers\<hash>.<ext>` dan isi `cover_file`. Langkah ini di luar transaksi karena menyentuh file, dan aman diulang: kalau terputus, dilanjutkan saat aplikasi dibuka berikutnya.
- **Pengunduhan sampul dari link** tidak dilakukan otomatis saat migrasi, karena butuh internet. Dijalankan lewat tombol "Unduh semua sampul".

### Kompatibilitas

| Hal | Perilaku setelah v2 |
| --- | --- |
| Backup `.db` lama (v0, v1) | Bisa dipulihkan; otomatis dimigrasi ke v2 (jalur yang sama dengan sekarang) |
| Export JSON v1 | Tetap bisa di-import; nama seri dicocokkan ke tabel `series`, seri baru dibuat otomatis |
| Export JSON v2 | Format baru: berisi `books`, `series`, `tags`; setiap buku membawa nama seri dan daftar genre, sehingga file tetap bisa dibaca manusia |
| Export CSV | Kolom bertambah: Jenis, Ilustrator, Penerjemah, Genre, Kepemilikan |
| Aplikasi versi lama membuka DB v2 | Ditolak dengan pesan "dibuat oleh versi yang lebih baru" (perilaku yang sudah ada) |

### Pengujian sebelum dipakai

- Tes otomatis: migrasi dari DB v0 dan v1 buatan tes, cek jumlah baris, seri, ISBN, dan ID buku tidak berubah.
- Tes dengan salinan `books.db` asli (tes `--ignored` yang sudah ada): migrasi di folder sementara, lalu bandingkan 56 buku satu per satu dengan aslinya.
- Tes pulihkan: backup v1 dipulihkan ke aplikasi v2.

## Keputusan yang perlu diambil

Ada 14 keputusan. Masing-masing berisi pilihan, kelebihan, kekurangan, dan rekomendasi. Ringkasannya ada di tabel paling atas dokumen.

### D1. Seri sebagai tabel sendiri atau tetap teks di buku

| Pilihan | Kelebihan | Kekurangan |
| --- | --- | --- |
| **Tabel `series`** | Data seri (genre, judul asli, status) disimpan sekali; ganti nama seri cukup di satu tempat; dasar untuk fitur "volume baru terbit" | Migrasi lebih besar; form perlu dialog "Edit seri"; format export naik ke v2 |
| Tetap teks | Tidak ada perubahan | Genre per seri harus disalin ke semua volume; data seri tidak punya tempat |

**Rekomendasi: tabel `series`.** Hampir semua rencana yang tersisa (genre per seri, volume terlewat, wishlist per seri) bergantung pada tempat menyimpan data per seri.

### D2. Bentuk genre

| Pilihan | Kelebihan | Kekurangan |
| --- | --- | --- |
| **Tabel tag (banyak-ke-banyak)** | Banyak genre per seri; nama konsisten; statistik mudah; filter per genre | Tiga tabel tambahan; UI pemilih tag |
| Teks dipisah koma | Sederhana | Penulisan tidak konsisten; filter dan statistik rawan salah |
| Satu genre saja | Paling sederhana | LN hampir selalu punya beberapa genre (romcom + school) |

**Rekomendasi: tabel tag.**

**Cara kerjanya**

- **Data**: tabel `tags` berisi satu baris per genre ("Romance", "School"). Tabel penghubung `series_tags` (seri ↔ genre) dan `book_tags` (buku lepas ↔ genre). Nama genre unik tanpa membedakan huruf besar/kecil, jadi "romance" dan "Romance" adalah genre yang sama.
- **Mengisi**: di dialog Edit Seri ada kolom genre berbentuk chip. Saat mengetik, muncul saran dari genre yang sudah ada; Enter pada nama baru membuat genre baru. Buku lepas punya kolom yang sama di form buku.
- **Volume mewarisi genre seri.** Genre tidak disalin ke setiap volume; tampilan dan filter membaca genre dari seri-nya. Mengubah genre seri langsung berlaku untuk semua volume.
- **Menampilkan**: chip genre di header rak seri dan di kartu buku lepas.
- **Filter dan statistik**: dropdown "Genre" di toolbar menampilkan buku yang serinya, atau buku lepasnya, punya genre itu. Statistik "jumlah buku per genre" adalah satu query hitung.
- **Merapikan**: menu "Kelola genre" untuk mengganti nama atau menggabungkan dua genre. Karena nama genre hanya tersimpan di satu baris, perubahannya langsung berlaku di semua seri.

### D3. Kolom kepemilikan (wishlist, dipinjamkan) dimasukkan sekarang?

| Pilihan | Kelebihan | Kekurangan |
| --- | --- | --- |
| **Kolom masuk v2, UI menyusul** | Tidak perlu migrasi lagi saat fitur wishlist dibuat | Ada kolom yang belum terpakai |
| Tunggu sampai fiturnya dikerjakan | Schema hanya berisi yang dipakai | Migrasi v3 nanti, dengan backup dan tes lagi |

**Rekomendasi: masuk sekarang.** Wishlist masih di daftar Ditunda, bukan Dibuang.

**Cara kerjanya**

- **Data**: `ownership` berisi `owned` (default), `wishlist`, `loaned`, atau `sold`; `loaned_to` berisi nama peminjam. Migrasi mengisi semua 56 buku dengan `owned`, jadi tidak ada yang berubah.
- **Di v0.4.0**: form buku mendapat dropdown "Kepemilikan" dan kolom "Dipinjam oleh". Belum ada tampilan khusus.
- **Saat fitur wishlist dibuat nanti**: slot "+ Vol. N" di rak punya pilihan "Tambah ke wishlist". Buku wishlist tampil di rak sebagai sampul pudar bergaris putus-putus, tidak dihitung di statistik koleksi, dan bisa diubah jadi `owned` dengan satu klik setelah dibeli.
- **Dipinjamkan**: badge "Dipinjam: nama" di sampul, dan daftar "Sedang dipinjam" di statistik.
- **Dijual/dilepas**: buku tetap tercatat untuk riwayat, tapi disembunyikan dari rak secara default.
- **Kaitan dengan versi Android (D8)**: daftar wishlist adalah isi paling berguna saat berada di toko buku, jadi kolom ini sebaiknya sudah ada sebelum versi Android dibuat.

### D4. Ilustrator dan penerjemah

| Pilihan | Kelebihan | Kekurangan |
| --- | --- | --- |
| **Kolom `illustrator` + `translator`** | Sederhana; cukup untuk LN dan manga | Kalau ada peran lain, masuk catatan |
| Tabel kontributor dengan peran | Fleksibel untuk peran apa pun | Berlebihan untuk koleksi pribadi |
| Tetap di `author` | Tidak ada perubahan | Pencarian per ilustrator dan statistik penulis tercampur |

**Keputusan: tidak perlu.** Kolom `author` tetap seperti sekarang (mis. "Reki Kawahara / ABEC"), tanpa kolom ilustrator atau penerjemah, dan migrasi tidak memisahkan nama.

### D5. Jenis buku (light novel, manga, novel)

**Rekomendasi: kolom `kind` di seri dan di buku lepas.** Murah dan langsung berguna untuk filter dan statistik. Tanpa kolom ini, koleksi manga nanti tercampur dengan LN.

**Cara kerjanya**

- **Data**: `series.kind` untuk seri, `books.kind` hanya untuk buku lepas. Jenis efektif sebuah buku = jenis serinya kalau ada, kalau tidak jenis bukunya sendiri. Ini satu ekspresi SQL (`COALESCE`), jadi volume tidak perlu menyimpan salinan.
- **Nilai**: `light_novel`, `manga`, `novel`, `lainnya` (artbook, panduan, dan sebagainya).
- **Migrasi**: 12 seri diisi `light_novel`. Empat buku lepas (I want to eat your pancreas, 5 Centimeters per Second, Frieren Prelude, Wee!!!) juga diisi `light_novel` sementara, lalu dikoreksi manual lewat form karena jenisnya tidak bisa ditebak dari data.
- **Tampilan**: dropdown di dialog Edit Seri dan di form buku lepas; chip filter "Semua / Light novel / Manga / Novel" di toolbar; label kecil di header rak; statistik per jenis.

### D6. Hapus permanen atau Sampah

| Pilihan | Kelebihan | Kekurangan |
| --- | --- | --- |
| **Sampah (`deleted_at`)** | Salah hapus bisa dikembalikan tanpa memulihkan seluruh backup; hapus permanen tetap ada di menu Sampah | Semua query harus menyaring `deleted_at IS NULL` |
| Hapus langsung (sekarang) | Sederhana | Satu-satunya cara mengembalikan adalah pulihkan backup, yang juga membuang perubahan lain |

**Keputusan: hapus permanen, dengan tombol Batalkan selama 5 detik.** Tidak ada Sampah dan tidak ada kolom `deleted_at`.

**Cara kerjanya**

1. Klik ikon hapus (cukup sekali). Buku langsung hilang dari tampilan.
2. Di bawah layar muncul notifikasi "“Judul buku” dihapus · **Batalkan**" dengan hitungan mundur 5 detik.
3. **Selama 5 detik itu, database belum diubah.** Penghapusan baru dijalankan setelah waktu habis. Klik Batalkan mengembalikan buku ke tampilan tanpa menyentuh database sama sekali.
4. Kalau aplikasi ditutup sebelum 5 detik habis, penghapusan dijalankan saat menutup. Kalau aplikasi crash, buku justru tidak terhapus; kesalahannya ke arah yang aman.
5. Beberapa buku dihapus berturut-turut: setiap buku punya notifikasinya sendiri, ditumpuk.
6. File sampulnya tidak ikut dihapus saat itu, melainkan oleh pembersihan sampul tak terpakai setelah 90 hari.

**Jaring pengaman tambahan (usulan):** setiap buku yang benar-benar terhapus dicatat satu baris di `backup\terhapus.jsonl` (isi lengkap buku + waktu). Kalau penghapusan baru disadari berhari-hari kemudian, buku itu bisa ditambahkan kembali dari catatan ini tanpa memulihkan seluruh backup, yang akan membuang perubahan lain.

### D7. Sampul lokal

| Pilihan | Kelebihan | Kekurangan |
| --- | --- | --- |
| **File di `covers\`, nama = hash isi** | Sampul tetap ada walau link mati; ikut backup; tidak membengkakkan database; backup sampul cukup menyalin file baru | Perlu izin akses file lokal di Tauri; ± 10–15 MB |
| Base64 di database | Satu file saja | Database membengkak; setiap backup ikut membesar |
| Tetap link saja | Tidak ada pekerjaan | 51 sampul bergantung pada server Gramedia |

**Rekomendasi: file di `covers\`.**

**Cara kerjanya**

1. **Saat buku disimpan** dengan link sampul baru, sisi Rust mengunduh gambar itu (batas waktu 10 detik, maksimal 5 MB, harus berupa gambar).
2. Isi file di-hash dengan SHA-256. Nama file = hash + ekstensi, misalnya `covers\a3f9c1….jpg`. File ditulis ke `.tmp` lalu diganti nama.
3. `cover_file` diisi nama file itu. `cover_url` tetap menyimpan link aslinya sebagai sumber.
4. **Sampul dari file** di komputer langsung di-hash dan disalin ke `covers\`, tanpa base64.
5. **Menampilkan**: aplikasi memuat file lokal lewat protokol aset Tauri, yang dibatasi hanya untuk folder `covers\`. Urutannya: file lokal → link asli → sampul pengganti.
6. **Tanpa internet** saat menyimpan: buku tetap tersimpan, sampul diunduh saat aplikasi dibuka berikutnya dan sedang online.
7. **"Unduh semua sampul"** menjalankan langkah 1–3 untuk semua buku yang belum punya `cover_file`, satu per satu dengan jeda pendek.

Gambar yang sama hanya tersimpan sekali karena nama file berasal dari isinya. File yang tidak dipakai buku mana pun dihapus setelah 90 hari. Di cloud, hanya sampul dengan hash baru yang diunggah, jadi unggahan kedua dan seterusnya sangat kecil.

### D8. Folder kedua

| Pilihan | Kelebihan | Kekurangan |
| --- | --- | --- |
| **Folder sinkron cloud (OneDrive/Google Drive)** | Otomatis keluar dari perangkat; tersedia di laptop lain | Butuh aplikasi sinkron; kapasitas gratis jauh lebih dari cukup untuk ±20 MB backup |
| Flashdisk/HDD eksternal | Tidak butuh internet | Hanya tersalin saat terpasang; mudah lupa |
| Disk lain di laptop (C:) | Selalu ada | Tidak melindungi dari laptop rusak atau hilang |
| Tanpa folder kedua | Tidak ada pengaturan | Celah terbesar sekarang tetap terbuka |

**Keputusan: Cloudflare sebagai lokasi kedua, sekaligus sumber data untuk versi Android yang hanya untuk melihat.** Edit tetap hanya di Windows.

### Arsitektur Cloudflare

| Bagian | Layanan Cloudflare | Fungsi |
| --- | --- | --- |
| Penyimpanan | **R2** (bucket privat `tsundoku`) | Snapshot `.db`, sampul `covers/<hash>`, `snapshot/tsundoku-terbaru.json`, `manifest.json` |
| Pengunggah | Aplikasi Windows lewat API R2 yang kompatibel dengan S3 | Dijalankan sebagai langkah terakhir setiap backup |
| Tampilan Android | **Pages** (halaman web) + Pages Function yang membaca R2 | Daftar koleksi untuk dilihat di HP |
| Pengaman | **Access** | Hanya akunmu yang bisa membuka tampilan Android |

Kuota gratis jauh di atas kebutuhan. [R2](https://www.cloudflare.com/r2/) gratis setiap bulan sampai 10 GB penyimpanan, 1 juta operasi tulis (Class A), dan 10 juta operasi baca (Class B), dan [tidak ada biaya transfer keluar](https://developers.cloudflare.com/r2/pricing). Backup Tsundoku sekitar 20 MB dengan beberapa puluh unggahan per bulan. Di Pages, [request ke file statis gratis tanpa batas](https://developers.cloudflare.com/pages/functions/pricing/), sedangkan request Function masuk kuota harian gratis Workers (100.000 per hari). [Access](https://www.cloudflare.com/en-au/products/cloudflare-access) punya paket gratis untuk tim di bawah 50 pengguna.

### Alur data (satu arah)

1. Aplikasi Windows membuat backup lokal seperti biasa (snapshot, verifikasi).
2. Kalau online, aplikasi mengunggah ke R2: snapshot `.db`, sampul dengan hash baru saja, dan `tsundoku-terbaru.json`. Semua file ditulis dengan nama sementara lalu disalin ke nama akhirnya, jadi HP tidak pernah membaca file setengah jadi.
3. Kalau offline, unggahan dicatat sebagai antrean dan dicoba lagi pada backup berikutnya. Status "Cloud: tertunda" muncul di menu Data.
4. HP membuka halaman Tsundoku, login lewat Access, lalu halaman membaca `tsundoku-terbaru.json` dan sampul dari R2.
5. Halaman menyimpan salinan di HP (service worker), jadi tetap bisa dibuka di toko buku walau sinyal lemah. Ada keterangan "Data per: 16 Des 2026 22:30".

### Kunci akses

- Token API R2 dibuat khusus untuk bucket `tsundoku` dengan izin baca/tulis objek saja.
- Token disimpan di **Windows Credential Manager**, bukan di tabel `settings`. Tabel `settings` ikut backup dan ikut terunggah ke cloud, jadi tidak boleh berisi kunci.
- Bucket tidak publik. HP tidak pernah memegang token R2; ia hanya membaca lewat Pages Function yang dilindungi Access.

### Versi Android: dua jalur

| Jalur | Kelebihan | Kekurangan |
| --- | --- | --- |
| **Halaman web (PWA) di Pages** | Tidak perlu membangun APK; bisa "Tambahkan ke layar utama" sehingga terasa seperti aplikasi; update cukup deploy ulang | Butuh browser; fitur offline terbatas pada data yang sudah tersimpan |
| Aplikasi Android dari Tauri 2 | Kode React yang sama; aplikasi sungguhan | Butuh Android SDK, NDK, JDK; [minimal Android 7](https://v2.tauri.app/de/distribute/google-play/); APK harus ditandatangani dan kunci tanda tangan tidak boleh hilang |

**Rekomendasi: halaman web dulu.** Kebutuhannya hanya melihat, dan semua data sudah tersedia di R2. Aplikasi Android sungguhan bisa dibuat nanti dari data yang sama, tanpa mengubah apa pun di sisi Windows.

### Isi tampilan Android

- Cari judul atau seri.
- Rak per seri: volume yang dimiliki, volume terakhir terbit di Indonesia, dan "volume berikutnya yang perlu dibeli".
- Daftar wishlist (setelah fitur wishlist ada).
- Detail buku: sampul, ISBN (berguna untuk dicocokkan di toko), status baca.

### Yang perlu dicek saat eksekusi

- ~~Apakah alamat bawaan `*.pages.dev` bisa dilindungi Access, atau perlu domain sendiri yang dikelola di Cloudflare.~~ Dicek 2026-12-24: bisa tanpa domain sendiri. Di Pages, Access bawaannya hanya melindungi alamat pratinjau; alamat utama `*.pages.dev` perlu langkah manual tambahan. Di Workers, alamat utama `workers.dev` dilindungi lewat satu tombol (*Settings > Domains & Routes > Enable Cloudflare Access*).
- Folder kedua lokal (mis. flashdisk) tetap tersedia sebagai pilihan tambahan, tapi tidak wajib lagi.

### Keputusan tampilan Android (user, 2026-12-24)

| Keputusan | Pilihan | Alasan singkat |
| --- | --- | --- |
| Hosting | **Cloudflare Worker** dengan static assets + binding R2 (bukan Pages) | Cloudflare menyarankan Workers untuk proyek baru; mengunci alamat utama dengan Access cukup satu tombol (di Pages ada langkah manual yang kalau terlewat membuat halaman terbuka tanpa login); satu kesatuan (file halaman + kode baca R2) |
| Login | **Kode sekali pakai lewat email** (Access One-time PIN), hanya email user yang diizinkan | Tanpa pengaturan di luar Cloudflare; gratis (paket Access gratis untuk < 50 pengguna) |
| Tampilan | **Washi versi HP**: warna, huruf, dan rak seri yang sama dengan aplikasi Windows, disusun ulang untuk layar sempit | Terasa satu aplikasi dengan versi Windows |
| Pindai barcode ISBN | **Nanti**, setelah versi lihat & cari dipakai beberapa waktu | Rilis pertama tetap kecil |

Susunan teknis yang direncanakan:
- Folder `viewer/` di repo ini: halaman (React + Tailwind, memakai token warna Washi yang sama) dan `wrangler.jsonc` (nama Worker, folder assets, binding R2 ke bucket `tsundoku`).
- Kode Worker hanya melayani dua hal dari R2: `snapshot/tsundoku-terbaru.json` dan `covers/<hash>`; selain itu file halaman. Hanya baca, tidak ada jalur tulis.
- Access dinyalakan untuk alamat `workers.dev` dan alamat pratinjau; kebijakan: hanya email user.
- Service worker menyimpan halaman, JSON terakhir, dan sampul yang pernah dilihat, untuk dibuka tanpa sinyal; tampil "Data per …".
- Deploy dengan `npx wrangler deploy` dari laptop (login Wrangler lewat browser; tidak ada token di repo). Deploy otomatis lewat GitHub Actions bisa menyusul.

### D9. Database langsung di folder cloud?

**Rekomendasi: tidak.** Aplikasi sinkron bisa menyalin `books.db` saat sedang ditulis atau membuat file konflik. Yang ditaruh di cloud hanya file backup yang sudah selesai.

**Cara kerjanya dan alasannya**

Ada tiga cara menaruh data di cloud. Hanya cara ketiga yang aman untuk SQLite dan tetap membuat aplikasi Windows jalan tanpa internet.

| Cara | Yang terjadi | Masalah |
| --- | --- | --- |
| File `books.db` di folder sinkron | Aplikasi sinkron menyalin file database saat aplikasi sedang menulis | File di cloud bisa setengah jadi atau rusak; muncul file konflik |
| Database utama di cloud (Cloudflare D1) | Setiap tambah, edit, dan baca lewat internet | Aplikasi tidak jalan tanpa internet; semua kode database ditulis ulang |
| **Database lokal sebagai sumber utama, cloud menerima salinan** | Setelah backup, salinan yang sudah selesai dan terverifikasi diunggah | Data di cloud tertinggal sampai backup berikutnya (dalam hitungan jam) |

Aliran datanya satu arah: Windows → cloud → Android. Karena Android hanya membaca, tidak pernah ada dua versi data yang harus digabungkan.

### D10. Pemicu backup

| Pilihan | Kelebihan | Kekurangan |
| --- | --- | --- |
| **Saat dibuka (sekali sehari) + saat ditutup (kalau berubah)** | Titik aman sebelum dan sesudah kerja hari itu; tidak ada backup kosong | Kalau aplikasi ditutup paksa, backup tutup terlewat |
| Setiap perubahan | Tidak ada data hilang sama sekali | Puluhan file per hari; berlebihan |
| Hanya manual | Tidak ada otomatisasi | Bergantung pada ingatan; terbukti tidak terjadi |

**Keputusan: pengingat backup setiap aplikasi ditutup, ditambah backup otomatis sebagai jaga-jaga.**

**Cara kerjanya**

1. **Saat jendela ditutup**, aplikasi menahan penutupan sebentar dan membandingkan sidik jari data dengan backup terakhir.
2. **Kalau tidak ada perubahan**, aplikasi langsung tertutup tanpa dialog.
3. **Kalau ada perubahan**, muncul dialog: "Ada perubahan sejak backup terakhir (3 buku ditambah, 1 diubah). Backup sebelum keluar?" dengan tombol **Backup & tutup**, **Tutup tanpa backup**, dan **Batal**.
4. **Backup & tutup** menjalankan backup lokal lalu unggah ke Cloudflare, dengan progres. Kalau unggahan lebih dari 15 detik atau sedang offline, aplikasi tetap tertutup; unggahan masuk antrean untuk dibuka berikutnya.
5. **Backup otomatis jaga-jaga**: saat aplikasi dibuka, kalau belum ada backup hari ini, backup lokal + unggah dibuat otomatis tanpa bertanya. Jadi walaupun kamu memilih "Tutup tanpa backup" atau aplikasi crash, perubahan hari sebelumnya tetap tertangkap keesokan harinya.
6. Backup otomatis sebelum migrasi, import, dan pulihkan tetap berjalan seperti sekarang.

### D11. Retensi

**Rekomendasi: 7 harian, 8 mingguan, 24 bulanan, 10 manual, 10 per jenis "sebelum-".** Totalnya di bawah 3 MB. Alternatifnya "simpan semua": paling aman, tapi folder jadi sulit dibaca setelah setahun.

### D12. Format backup

| Pilihan | Kelebihan | Kekurangan |
| --- | --- | --- |
| **`.db` + sampul + JSON terbaru** | `.db` bisa dipulihkan persis; JSON bisa dibaca tanpa aplikasi; sampul terpisah tidak disalin ulang | Tiga jenis file |
| Satu file ZIP | Satu file per backup | Sampul tersalin ulang setiap kali (15 MB × jumlah backup) |
| Hanya `.db` | Paling sederhana | Sampul tidak terlindungi; perlu aplikasi untuk membacanya |

**Rekomendasi: `.db` + sampul + JSON.**

### D13. Tempat menyimpan pengaturan

| Pilihan | Kelebihan | Kekurangan |
| --- | --- | --- |
| **Tabel `settings` di database** | Ikut backup dan pulihkan; satu tempat | Path folder kedua bisa tidak valid di laptop lain (ditangani dengan peringatan) |
| File `tsundoku.config.json` di sebelah exe | Bisa diedit manual | Tidak ikut backup database |
| localStorage | Mudah | Tidak ikut backup; lokasinya di luar folder portable |

**Rekomendasi: tabel `settings`.**

### D14. Integrasi API

| Pilihan | Kelebihan | Kekurangan |
| --- | --- | --- |
| **Kolom ID dan tag sekarang; tombol AniList di tahap terpisah** | Schema tidak perlu berubah lagi; backup tidak tertunda oleh pekerjaan jaringan | Genre masih diisi manual sampai tahap itu |
| Langsung bersama v2 | Genre bisa langsung terisi | Pekerjaan jauh lebih besar; menunda perlindungan data |
| Tidak sama sekali | Aplikasi tetap 100% offline | Genre 12 seri diisi manual (sekali, ±15 menit) |

**Keputusan: tidak perlu.** Tidak ada integrasi API dan tidak ada kolom ID eksternal (`anilist_id`, `mangaupdates_id`). Genre 12 seri diisi manual sekali. Kalau suatu saat dibutuhkan, kolom ID bisa ditambahkan lewat migrasi kecil tanpa mengubah tabel lain.

**Cara kerjanya kalau suatu saat dipakai (referensi, tidak dikerjakan)**

1. Di dialog Edit Seri ada tombol **"Cari di AniList"**. Tombol ini nonaktif kalau tidak ada internet.
2. Sisi Rust mengirim satu query GraphQL ke AniList berisi nama seri, dengan filter tipe MANGA format NOVEL atau MANGA.
3. Muncul sampai 5 kandidat: sampul, judul romaji/Jepang, format, tahun mulai. Kamu memilih yang benar.
4. Data AniList tampil berdampingan dengan data sekarang, dengan centang per field: genre (dicocokkan ke tabel tag), judul asli, status (FINISHED → tamat, RELEASING → ongoing, HIATUS → hiatus), sinopsis. Field yang sudah kamu isi tidak dicentang secara default.
5. Simpan. `anilist_id` disimpan, sehingga tombol berubah menjadi **"Perbarui dari AniList"**, yang langsung mengambil seri yang sama tanpa mencari lagi (misalnya untuk mengecek apakah status berubah jadi tamat).

Satu klik = satu atau dua request, jauh di bawah batas 90 per menit. Google Books bekerja dengan pola yang sama di form Tambah Buku: setelah ISBN valid diketik, tombol "Isi dari ISBN" mengisi hanya kolom yang masih kosong.

### D15. Pantau terbitan lewat Gramedia (keputusan user, 2026-12-28)

Menggantikan sebagian **D14** untuk satu hal saja: mengetahui volume terbaru yang terbit di Indonesia. Alasan berubah: Gramedia kini punya **API pencarian JSON resmi untuk agen** (`https://www.gramedia.com/ai`, ditunjuk dari `robots.txt` → `llms.txt`), jadi tidak perlu mengurai HTML seperti percobaan lama yang dibatalkan. Genre/sinopsis tetap manual (D14 tetap berlaku untuk itu).

**API** (dicek 2026-12-28): `GET /ai/search?q=<kata kunci>&size=<≤50>&page=<n>` (juga `sort`, `min_price`, `max_price`, `in_stock`). Hasil per produk: `title`, `slug`, `url`, `author`, `format`, `isbn`, `sku`, `image`, `price{current,original,discount_percent,currency}`, `in_stock`, `total_sold`; ada `total_data` untuk paginasi. **Tidak ada** tanggal terbit, pre-order, penerbit; `isbn` kosong; `format` selalu "soft-cover". Tidak ada aturan pakai/batas permintaan tertulis.

**Uji 12 seri (2026-12-28, ringkasan; data mentah disimpan sebagai fixture di tahap 0):**

| Seri | LN di Gramedia | Kerancuan |
| --- | --- | --- |
| Aku Berteman… | 1–2 | — |
| Aku Dimanjakan… | 1–4 | Special Set vol 3 |
| Chitose… | 1 (`Light Novel: … Vol. 1`) | komik 01–05 tanpa awalan, satu komik dobel (SKU beda) |
| Classroom of the Elite | 1–5, 4.5 (`Light Novel Classroom of the Elite 05`) | komik `Vol 1–12` (penulis vol 1–2 = ilustrator komik, vol 3+ = Kinugasa), "2nd Year" ikut, Special Set, `2Nd`/`2nd` |
| CotE – 2nd Year | 1–4 | dua lini judul (`… - 2Nd Year Vol. 1` dan `Light Novel … - 2nd Year 01`) |
| Eighty Six | 1–6 (`Ep. 6 : …`) | `+ Merchandise`, `+ Merchandise Mousepad` |
| Gimai Seikatsu | 1–4 | Special Set vol 1–2 |
| Hyouka | 1, 5, 6 | vol 2–4 berjudul Inggris tanpa "Hyouka" (hanya ketemu lewat nama penulis, bercampur buku lain) |
| Rascal… | 1 tanpa nomor | komik `1`, `2 (END)` |
| Silent Witch | 1–2 | — (vol 2 = wishlist user, cocok) |
| Sword Art Online | 1–11 (`011 …`) | komik `the Movie - Ordinal Scale 01–05 - Tamat`; **vol 10 hanya ada sebagai Special Set** |
| Eminence in Shadow | 1–6 (`Light Novel The Eminence in Shadow 6`) | komik `1–14` tanpa awalan, Special Set |

**Keputusan user:**
- **Special Set / bundel = bukti volume ada**, bukan dibuang total (kalau dibuang, SAO vol 10 terbaca belum terbit). Satu volume dihitung satu; versi biasa diutamakan; kalau hanya ada Special Set, saran diberi catatan "(hanya Special Set)". Special Set tetap harus lolos lini judul & nomor volume (Special Set komik tetap terbuang).
- **Seri tanpa nomor (Rascal) = "pantau manual + judul baru"**: tidak pernah menebak nomor. Aplikasi mencatat SKU yang sudah dikenal; produk baru yang lolos aturan → "Ada judul baru: … — volume berapa? [ ] Simpan · Abaikan". Pengecekan pertama hanya merekam (tanpa pemberitahuan). Hyouka (tamat, lengkap) tidak dipantau.
- **Branch harus matang**: data koleksi baru boleh tersentuh di tahap terakhir, dan selalu lewat persetujuan.

**Aturan penyaring (urutan):**
1. Seragamkan judul: huruf kecil, spasi tunggal, `–`/`—` → `-`, buang spasi di sekitar `:`.
2. Buang awalan lini (`light novel:`, `light novel`) dan catat lininya. Lini per seri ditetapkan sekali (tebakan: jenis LN + ada hasil berawalan "Light Novel" → lini itu; selain itu tanpa awalan), dikonfirmasi user di pratinjau.
3. Sisa judul harus diawali nama/kata kunci seri, lalu **langsung token volume** (`001`, `01`, `vol. 1`, `vol 1`, `ep. 1`, `4.5`, angka di akhir, `(… 5)`). Selain itu ditolak (spin-off `the movie - …`, seri saudara `- 2nd year …`).
4. Tandai varian: `special set`, `+ merchandise…`, SKU dobel → digabung per nomor volume. **`(end)`/`tamat`/`(akhir)` tidak dipakai sebagai petunjuk seri tamat** (lihat temuan fixture).
5. Hasil per seri: daftar volume, produk yang dipakai per volume, produk dibuang + alasannya.

**Temuan dari fixture data mentah (2026-12-28, `src-tauri/tests/fixtures/gramedia/`, 14 pencarian):**
- Struktur jawaban: `{query, results[], pagination{page, size, total_data, total_page, has_next}}`; `total_sold` berupa teks (`"400+"`).
- `(Akhir)` di *Eighty Six Ep. 3 … (Akhir)* = akhir arc, bukan akhir seri; `(END)`/`- Tamat` muncul di komik. Jadi judul **tidak** boleh mengubah status seri.
- CotE – 2nd Year juga punya komik (`Classroom of the Elite - 2Nd Year Vol. 1`, tanpa awalan); LN-nya `Light Novel Classroom of the Elite - 2nd Year 01`.
- Satu volume LN bisa punya dua SKU (CotE LN `1` stok habis + `01`); awalan bisa `Light Novel:` atau `Light Novel ` (tanpa titik dua).
- **Kode SKU tampaknya memuat lini produk** (tidak terdokumentasi, hanya pengamatan): Phoenix 9 digit, digit 5–6 `02` = LN, `01` = komik (mis. LN `512402020`, komik `512401028`); m&c! `90` = LN, `80` = bundel merchandise, `60` = komik (SAO `532490007`, Eighty Six + merch `532680002`, SAO the Movie `532460025`). Dipakai hanya sebagai **pemeriksa silang**: kalau lini judul dan lini SKU tidak sepakat → ditandai di pratinjau, tidak diputuskan diam-diam.

**Pengaman:**
- Saran hanya **menaikkan** `latest_volume`, tidak pernah menurunkan; produk hilang ≠ belum terbit.
- Tidak ada yang tersimpan tanpa klik user; "Abaikan" diingat per SKU.
- **Tidak ada pengecekan otomatis** (keputusan user 2026-12-28): Gramedia hanya dihubungi saat user membuka "Pantau terbitan" dan klik "Mulai pengecekan" / "Cek ulang" / "Coba".
- Satu permintaan per seri yang dicek (+ halaman berikut kalau `has_next`, maks. 5), jeda 1 detik, timeout 10 detik, User-Agent jujur; gagal di satu seri tidak menghentikan seri lain.
- Hanya seri `follow = 1`, status bukan `tamat`, dan saklar **Pantau** menyala (bawaan menyala; `gramedia.off.<id>`).
- **Tanpa riwayat & Batalkan** (keputusan user 2026-12-28): keputusan Simpan diambil saat itu dengan Rincian di depan mata; nilai bisa diubah di Edit seri, backup harian menyimpan nilai lama.

**Tahap (branch `feat/pantau-terbitan`):**
0. **Fixture**: `scripts/gramedia-fixtures.mjs` (dijalankan user di laptop) menyimpan jawaban mentah 12 seri + pencarian penulis Hyouka ke `src-tauri/tests/fixtures/gramedia/`. Semua tes berikutnya memakai data asli ini.
1. **Penyaring murni** (`gramedia.rs`, tanpa jaringan & tanpa DB) + tes terhadap fixture: hasil tiap seri harus sama dengan tabel di atas (LN saja, Special Set digabung, spin-off/komik dibuang, Rascal = tanpa nomor). Tes negatif: komik tidak pernah lolos, nomor tidak pernah turun.
2. **Pratinjau hanya-baca**: dialog "Pantau terbitan — pratinjau" (ambil langsung dari Gramedia, tampilkan per seri volume terbaca + produk dibuang & alasan + lini). Tidak menulis apa pun. User memeriksa hasil untuk semua seri.
3. **Pengaturan per seri** ✅: kata kunci (`gramedia.keyword.<id>`), lini judul (`gramedia.line.<id>`), saklar Pantau (`gramedia.off.<id>`) di tabel `settings`, tanpa migrasi; "Coba" tanpa simpan. Alat perbaikan, bukan wajib diisi.
4. **Saran** ✅: Simpan / Abaikan di dialog Pantau terbitan (tanpa pengecekan mingguan); judul baru untuk seri tanpa nomor dengan SKU dikenal di `status.gramedia.known.<id>`.
   - **4b** ✅: Simpan sekaligus memasukkan volume yang sudah terbit tapi belum ada ke **wishlist** (centang, bawaan menyala; satu transaksi). Notifikasi kecil **"N seri belum lengkap"** di header, dihitung dari koleksi tanpa internet; Abaikan per seri sampai "terbit s/d volume" naik, atau Berhenti mengikuti. Wishlist tidak dihitung sebagai "sudah punya".
5. **Uji akhir & rilis** (v0.5.0): salinan DB asli, matikan jaringan, API mengembalikan error/HTML/JSON aneh → tidak ada yang berubah.

**Selesai kalau:** 12 seri di pratinjau cocok dengan koleksi (tanpa satu pun komik/spin-off lolos), tidak ada jalur yang menulis data tanpa klik, dan aplikasi tetap normal saat Gramedia tidak bisa dihubungi.

## Risiko & mitigasi

Risiko terbesar ada di migrasi v2, karena hanya migrasi yang mengubah data yang sudah ada. Mekanisme backup sendiri hanya menambah file baru.

| Risiko | Dampak | Kemungkinan | Mitigasi |
| --- | --- | --- | --- |
| Migrasi v2 merusak atau kehilangan data | Tinggi | Rendah | Satu transaksi; backup `sebelum-migrasi-v1` otomatis; tes dengan salinan DB asli; bandingkan 56 buku satu per satu sebelum rilis |
| Salah hapus disadari setelah 5 detik | Sedang | Sedang | `terhapus.jsonl` untuk menambahkan kembali; backup harian |
| Token Cloudflare bocor | Sedang | Rendah | Token hanya untuk satu bucket; disimpan di Credential Manager, tidak di database atau backup; bisa dicabut dan dibuat ulang di dashboard |
| Tampilan Android terbuka untuk orang lain | Sedang | Rendah | Bucket privat; halaman di belakang Access; tidak ada token di HP |
| Unggahan ke R2 gagal terus tanpa ketahuan | Sedang | Sedang | Status "Cloud: tertunda" di menu Data; peringatan kalau tertunda lebih dari 3 hari |
| Akun Cloudflare terkunci atau layanan berubah | Sedang | Rendah | Backup lokal tetap lengkap; folder kedua lokal opsional; JSON bisa dipindah ke layanan lain |
| Backup rusak tanpa ketahuan | Tinggi | Rendah | Verifikasi `integrity_check` setiap backup; "Periksa semua backup" di dialog |
| File setengah jadi terbaca HP atau tersinkron | Sedang | Rendah | Tulis ke nama sementara, ganti nama setelah selesai |
| "Tutup tanpa backup" dipilih terus | Rendah | Sedang | Backup otomatis harian saat dibuka menangkap perubahannya keesokan hari |
| Aplikasi crash sebelum backup tutup | Rendah | Rendah | Sama: backup otomatis saat dibuka berikutnya |
| Retensi menghapus backup yang dibutuhkan | Sedang | Rendah | Bulanan disimpan 24 bulan; "sebelum-…" terpisah; manual hanya dihapus kalau melebihi 10 |
| Link sampul mati sebelum sempat diunduh | Sedang | Sedang | "Unduh semua sampul" dijalankan segera setelah rilis v2 |
| Versi lama aplikasi membuka DB v2 | Rendah | Rendah | Sudah ditolak dengan pesan jelas; ganti exe lama sekaligus |

### Yang tetap di luar jangkauan rencana ini

- Kehilangan laptop dan akun cloud sekaligus. Untuk ini, salinan JSON sesekali di flashdisk masih disarankan.
- Kesalahan isi data (judul salah ketik) yang tersimpan berhari-hari. Backup bulanan memberi kesempatan kembali, tapi pemulihan selalu seluruh database.

## Rencana eksekusi

Pekerjaan dibagi menjadi enam tahap setelah CI + Releases selesai. Setiap tahap bisa di-commit dan dicek sendiri, dan rilisnya sekali sebagai v0.4.0 setelah tahap 6.

0. **Prasyarat: CI + Releases** (prioritas pertama yang sudah disepakati). Tes migrasi dan backup akan berjalan otomatis di CI.
1. **Schema v2 + migrasi** (Rust: `db.rs`)
   - Tabel baru, rebuild `books`, pemindahan data, rapikan ISBN.
   - Tes: migrasi v0 → v2 dan v1 → v2, ID tidak berubah, kunci asing aktif; dry run dengan salinan `books.db` asli.
2. **Lapisan data** (Rust: `commands.rs`, `data.rs`; TS: `types.ts`, store)
   - Query membaca seri dari tabel; tambah/edit seri; tag; kepemilikan.
   - Export/import JSON v2 dan tetap menerima v1; CSV dengan kolom baru.
3. **Mesin backup lokal** (Rust: modul baru `backup.rs`)
   - Sidik jari, snapshot `.tmp` → verifikasi → ganti nama, `manifest.json`, retensi, `terhapus.jsonl`, backup otomatis saat dibuka.
   - Pengingat saat ditutup (tahan penutupan jendela, dialog tiga tombol).
   - Tes dengan folder sementara: retensi harian/mingguan/bulanan, lewati kalau tidak berubah, file `.tmp` sisa crash dibersihkan.
4. **Unggah ke Cloudflare R2** (Rust)
   - Buat bucket dan token (sekali, di dashboard Cloudflare); simpan token di Credential Manager.
   - Unggah snapshot, sampul baru, JSON terbaru; antrean kalau offline; retensi di R2; pulihkan dari R2.
5. **Sampul lokal** (Rust + konfigurasi Tauri)
   - Unduh ke `covers\<hash>`, pindahkan base64 lama, tampilkan file lokal, "Unduh semua sampul".
6. **Tampilan Windows**
   - Dialog Pengaturan Backup (Cloudflare) dan status di menu Data.
   - Form buku: jenis, kepemilikan; dialog Edit Seri (nama, judul asli, jenis, status, genre, volume terakhir terbit).
   - Hapus dengan Batalkan 5 detik; "Tambahkan kembali" dari `terhapus.jsonl`.
7. **Uji akhir & rilis v0.4.0**
   - Jalankan di salinan folder `E:\dist\Personal Library` dulu, bukan aslinya.
   - Bandingkan 56 buku sebelum dan sesudah; coba pulihkan dari backup v1 dan dari R2.
   - Setelah aman: tutup aplikasi lama, timpa exe, buka, isi pengaturan Cloudflare, jalankan "Unduh semua sampul".

Setelah v0.4.0, tanpa perubahan schema: **tampilan Android** (halaman web di Cloudflare Pages + Access, membaca `tsundoku-terbaru.json` dan sampul dari R2).

Integrasi API (AniList, Google Books) tidak dikerjakan, sesuai keputusan 16 Desember 2026.

### Selesai kalau

Dicek saat rilis v0.4.0 (2026-12-24, rincian di CLAUDE.md → "Schema v2 tahap 7"):

- [x] `books.db` asli bermigrasi ke v2 tanpa kehilangan satu buku atau field pun (Uji A: 56 buku, semua kolom sama persis)
- [x] Backup otomatis muncul di `backup\` dan di R2 setelah aplikasi dibuka
- [x] Dialog pengingat muncul saat menutup aplikasi hanya kalau ada perubahan (tes `pengingat_tutup_meringkas_perubahan`)
- [x] Backup tidak dibuat ulang kalau data tidak berubah (tes `backup_dilewati_kalau_tidak_berubah_manual_selalu_dibuat`)
- [ ] Semua backup lolos "Periksa semua backup" — ada tes otomatis (`manifest_rusak_dan_backup_rusak_ketahuan`), tapi belum tercatat dijalankan di folder harian
- [x] 56 sampul tersimpan di `covers\` dan di R2
- [x] Pulihkan dari R2 di folder kosong mengembalikan data dan sampul (Uji B)
- [x] Hapus bisa dibatalkan dalam 5 detik; buku terhapus bisa ditambahkan kembali dari `terhapus.jsonl`
- [x] Export JSON v2 bisa di-import ke database kosong dengan hasil identik (tes `export_json_lalu_import_ke_db_kosong`)
- [x] CI hijau, CLAUDE.md diperbarui (schema, mekanisme backup, keputusan)

### Sambil menunggu

Sampai v0.4.0 dipakai, klik **Data → Backup sekarang** dan **Data → Export JSON** sekali, lalu salin file JSON-nya ke cloud atau flashdisk. Saat ini database harian belum punya backup sama sekali.
