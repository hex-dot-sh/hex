# Rencana deploy hex.sh: situs dilayani binary Hex

**Status: draf, belum disetujui.** Diminta Damaera 2026-12-18: domain
`hex.sh` sudah ada, deploy dari GitHub, organisasinya belum ada.
Diputuskan hari itu (D361 (a)): situs dilayani programnya sendiri,
binary `web` dari `site/web`, bukan salinan statis `dist/` ("kita kan
dah buat sitenya pake hex juga"). Yang lain di D361 masih terbuka dan
dijawab di DEP0.

Rencana ini mengisi REL17 di `docs/plan-release.md` (host dan deploy,
DOC15) dan mengubah dua hal di sana: usulan vendor (dulu GitHub Pages
dengan `dist/`) dan D251 (dulu "satu skrip dari mesin ini"). Tugasnya
berawalan `DEP`. Membuat organisasi dan repo di GitHub, akun host, DNS
dan rahasia (token) dilakukan Damaera; tugas di sini menyiapkan berkas,
workflow dan perubahan kode, dan mencobanya di mesin ini lebih dulu.

## Titik awal (2026-12-18)

- `site/web` adalah paket Hex. `./web --port N` melayani semua halaman
  dan `POST /run`; `./web --build` menulis `dist/` (168 halaman).
- Saat jalan, server membaca `content/`, `public/`, `docs/spec/*.md`
  (`--spec-dir`) dan `target/doc/doc.json` (`--doc-json`) di tiap
  request. Jadi yang dikirim ke server adalah binary dan folder itu.
- `POST /run` (D352) memanggil `hex build` lalu binary hasilnya, di
  folder sementara: sumber 64 KB, 16 file, keluaran 32 KB, build 20
  detik, jalan 10 detik. Ia butuh compiler `hex` (variabel `HEX`),
  runtime-nya dan `cc` di mesin itu. **Batas itu bukan sandbox:**
  program pengunjung bisa membaca file, membuka jaringan dan
  menjalankan proses lain.
- Repo belum punya remote dan belum punya `.github/`.
- `install.sh` membaca `https://hex.sh/releases/latest`; belum ada
  rilis, jadi ia berhenti dengan "Hex may not be released yet".
- Yang sudah ada di rencana rilis dan dipakai di sini: REL6 (lisensi),
  REL7 (pemeriksaan riwayat git sebelum repo dibuka), REL8 (CI test).

## Kapan selesai

`https://hex.sh` dijawab binary `web` hasil `hex build --release`,
dengan TLS; setiap push ke `main` yang lolos CI memperbaruinya tanpa
tangan; tombol Run bekerja dari mesin yang terpisah dari halaman dan
terisolasi; cek sesudah deploy membandingkan beberapa alamat dengan
server lokal dan gagal kalau berbeda.

## Bentuk

```
GitHub (push ke main)
  └─ Actions: build hex → hex doc --json → hex build --release site/web
       └─ image container: web, content/, public/, spec/, doc.json, hex, cc
            ├─ aplikasi "halaman"  hex.sh       web --port 8080 --no-run
            └─ aplikasi "run"      run.hex.sh   web --port 8080 --only-run
```

- **Satu image, dua aplikasi.** Keduanya binary yang sama. Aplikasi
  halaman tidak menjawab `/run`; aplikasi Run hanya menjawab `/run`.
  Kalau mesin Run dirusak atau dibanjiri, halaman tetap hidup.
- **TLS di proxy host.** `web` melayani HTTP biasa di port lokal. (Di
  VPS sendiri: `Http.serve(~tls)` atau proxy di depannya.)
- **Isolasi Run:** tanpa jaringan keluar, sistem file hanya-baca
  kecuali folder sementara, bukan root, batas memori dan jumlah proses,
  dan batas laju per alamat IP. Mesinnya dibuang dan dibuat lagi secara
  berkala.

## Keputusan

| Keputusan | Isi | Status |
| --- | --- | --- |
| D361 (a) | Situs dilayani binary `web`, bukan `dist/` statis | diputuskan (Damaera, 2026-12-18) |
| D361 (b) | Host: Fly.io (usulan) atau VPS sendiri | terbuka, DEP0 |
| D361 (c) | Organisasi dan nama repo di GitHub; publik atau privat saat pertama didorong | terbuka, DEP0 (sama dengan pertanyaan REL0) |
| D361 (d) | Run ikut di peluncuran pertama, atau menyusul | terbuka, DEP0; usulan: menyusul (F3) |
| D361 (e) | Situs terbit sekarang, sebelum v0.1 (mengubah D251: "terbit bersama rilis") | terbuka, DEP0 |
| D251 | Dulu: deploy satu skrip dari mesin ini. Diganti deploy dari CI kalau D361 disetujui | diubah oleh D361 |

## Tugas

### F0. Keputusan

- [ ] **DEP0: D361 (b) sampai (e) dijawab.** Juga dua akibatnya:
  kalau repo dibuka sebelum v0.1, REL6 dan REL7 dikerjakan dulu; kalau
  privat, deploy tetap bisa jalan dan repo dibuka nanti.

### F1. Binary dan image (tidak menunggu DEP0)

- [ ] **DEP1: Flag `--no-run` dan `--only-run`.** `Options` dan
  `App`: aplikasi halaman menjawab `/run` dengan 404 dan halamannya
  tidak menampilkan tombol Run kalau alamat Run tidak diatur;
  `--only-run` hanya menjawab `/run` (dan satu alamat cek hidup). Test
  di `site.test.hex` dan `runner.test.hex`.
- [ ] **DEP2: Alamat Run bisa diatur.** `--run-url` (bawaan `/run`):
  `play.js` mengirim ke sana; layanan Run menjawab `OPTIONS` dan
  mengizinkan asal situs saja (CORS). Test: asal lain ditolak.
- [ ] **DEP3: Batas laju `/run`.** Per alamat IP (dari header proxy
  yang dipercaya), dengan jawaban 429. Kalau stdlib belum punya
  middleware untuk itu: dicatat sebagai temuan dogfooding dan
  ditanyakan dulu.
- [ ] **DEP4: `Dockerfile`.** Dua tahap: build (`cargo build` compiler,
  `hex doc --json`, `hex build --release` di `site/web`) dan jalan
  (binary, folder isi, `hex`, runtime, `cc`). Percobaan dulu: apakah
  `web` bisa `--target x86_64-linux` statis, dan berapa besar image-nya.
  Test: skrip yang menjalankan image di Docker lokal dan membandingkan
  sepuluh alamat dengan `./web` di mesin ini.
- [ ] **DEP5: Cek hidup dan berhenti.** Satu alamat ringan untuk host;
  dicoba bahwa SIGTERM mengakhiri server tanpa memutus request yang
  sedang jalan. Kalau tidak: temuan dogfooding.

### F2. Halaman terbit (sesudah DEP0, DEP1, DEP4)

- [ ] **DEP6: Workflow deploy.** GitHub Actions di push ke `main`:
  test situs (`hex test`, `docs_site`, `learn_examples`), build image,
  deploy aplikasi halaman. Token host sebagai rahasia repo, dipasang
  Damaera. Menolak deploy kalau test gagal.
- [ ] **DEP7: Konfigurasi host dan DNS.** Berkas konfigurasi aplikasi
  halaman (satu mesin kecil, satu wilayah), sertifikat untuk `hex.sh`
  dan `www`, HTTP ke HTTPS. Catatan DNS dipasang Damaera.
- [ ] **DEP8: Cek sesudah deploy.** Skrip yang membandingkan beberapa
  alamat dari `hex.sh` dengan server lokal: `/`, satu pelajaran, satu
  modul `/std`, `/search.json`, `/install.sh` (tipe isinya), alamat
  yang tidak ada (404), dan `/favicon.svg`. Dijalankan workflow sesudah
  deploy.
- [ ] **DEP9: Header keamanan dan cache.** `strict-transport-security`,
  `content-security-policy` yang cocok dengan font Google dan
  `play.js`, dan `cache-control` untuk `public/`. Test di
  `site.test.hex`.

### F3. Run terbit (sesudah F2, DEP2, DEP3)

- [ ] **DEP10: Aplikasi Run terisolasi.** Konfigurasi kedua dari image
  yang sama, dengan isolasi di "Bentuk". Percobaan dulu, ditulis
  hasilnya: program yang mencoba membuka jaringan, menulis di luar
  folder sementara, memakai memori tanpa batas dan membuat banyak
  proses, masing-masing harus gagal tanpa menjatuhkan layanan.
- [ ] **DEP11: Tombol Run dinyalakan.** Aplikasi halaman diberi
  `--run-url https://run.hex.sh/run`. Cek sesudah deploy menjalankan
  satu program dan satu yang melewati batas waktu.
- [ ] **DEP12: Yang terjadi saat Run mati.** Halaman tetap terbaca;
  tombol Run berkata layanannya sedang tidak ada. Test di `play.js`
  lewat `PageTest` kalau bisa, kalau tidak dicek di browser.

### F4. Sesudahnya

- [ ] **DEP13: `releases/latest` dan registry.** Menyambung REL9,
  REL11 dan REL16: berkas itu ikut dilayani `web` dari `public/` atau
  dari folder yang diisi workflow rilis. Menunggu rencana rilis.
- [ ] **DEP14: Catatan operasi.** `docs/deploy.md`: cara deploy dengan
  tangan, cara mundur ke image sebelumnya, di mana log dibaca, dan
  siapa yang memegang akun.

## Urutan

F1 bisa mulai sekarang dan seluruhnya dicoba di mesin ini. F2 butuh
jawaban DEP0 dan akun dari Damaera. F3 adalah yang paling berisiko;
situs bisa diumumkan tanpa itu. F4 mengikuti rencana rilis.

## Belum di rencana ini

- Lebih dari satu wilayah, dan CDN di depan `web`.
- Pemantauan dan peringatan selain cek hidup dari host.
- Run di WASM di browser (M8, T311), yang akan menggantikan F3.
