# Rencana deploy hex.sh: situs dilayani binary Hex

**Status: host dan urutan disetujui (Damaera, 2026-12-23); yang masih
terbuka ada di DEP0.** Diminta Damaera 2026-12-18: domain
`hex.sh` sudah ada, deploy dari GitHub, organisasinya belum ada.
Diputuskan hari itu (D361 (a)): situs dilayani programnya sendiri,
binary `web` dari `site/web`, bukan salinan statis `dist/` ("kita kan
dah buat sitenya pake hex juga"), dan (f): pemasangan ikut ("Installnya
juga"), jadi `curl -fsSL https://hex.sh/install.sh | sh` harus bekerja
saat situs terbit. Diputuskan 2026-12-23: host-nya Fly.io, dan tombol
Run menyusul. Sisanya di D361 dijawab di DEP0.

Rencana ini mengisi REL17 di `docs/plan-release.md` (host dan deploy,
DOC15) dan mengubah tiga hal di sana: usulan vendor (dulu GitHub Pages
dengan `dist/`), D251 (dulu "satu skrip dari mesin ini"), dan D315 (a)
(dulu "hanya v0.1, sesudah M7; tanpa pratinjau"): pemasangan yang
bekerja sebelum M7 diterima berarti ada binary pratinjau. Tugas `REL`
yang dibutuhkan untuk itu dikerjakan lebih awal (F4); isinya tetap di
rencana rilis. Tugasnya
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
- Repo belum punya `.github/`. (Sejak 2026-12-18 remote-nya ada:
  `hex-dot-sh/hex`, privat.)
- `install.sh` membaca `https://hex.sh/releases/latest`; belum ada
  rilis, jadi ia berhenti dengan "Hex may not be released yet".
- Yang sudah ada di rencana rilis dan dipakai di sini: REL6 (lisensi),
  REL7 (pemeriksaan riwayat git sebelum repo dibuka), REL8 (CI test).

Sejak 2026-12-27 spec tidak lagi di situs, jadi `docs/spec/` dan
`--spec-dir` tidak ikut dikirim.

## Kapan selesai

`https://hex.sh` dijawab binary `web` hasil `hex build --release`,
dengan TLS; setiap push ke `main` yang lolos CI memperbaruinya tanpa
tangan; tombol Run bekerja dari mesin yang terpisah dari halaman dan
terisolasi; cek sesudah deploy membandingkan beberapa alamat dengan
server lokal dan gagal kalau berbeda; dan baris `curl` di `/install`
memasang `hex` yang mem-build dan menjalankan satu program, di macOS
dan Linux, arm64 dan x86-64.

## Bentuk

```
GitHub (push ke main)
  └─ Actions: build hex → hex doc --json → hex build --release site/web
       ├─ image halaman: web, content/, public/, spec/, doc.json
       │    └─ hex.sh       web --port 8080 --preload, RUN_URL
       └─ image run: web, hex, runtime, cc
            └─ run.hex.sh   web --port 8080 --only-run
```

- **Satu binary, dua aplikasi.** Image halaman hanya berisi binary dan
  isinya; image Run ditambah compiler (DEP4). Aplikasi
  halaman tidak menjawab `/run`; aplikasi Run hanya menjawab `/run`.
  Kalau mesin Run dirusak atau dibanjiri, halaman tetap hidup.
- **TLS di proxy Fly.io.** `web` melayani HTTP biasa di port lokal.
- **Isolasi Run:** tanpa jaringan keluar, sistem file hanya-baca
  kecuali folder sementara, bukan root, batas memori dan jumlah proses,
  dan batas laju per alamat IP. Mesinnya dibuang dan dibuat lagi secara
  berkala.

> **Diubah D375 (2026-12-23):** halaman adalah berkas statis di
> Cloudflare (`scripts/site-deploy.sh`), Run di Fly.io, arsip pemasangan di
> R2, dan halaman terbit sebelum pemasangan bekerja. Di atas, aplikasi
> halaman di Fly.io tidak dipakai lagi. DEP7 menjadi Worker aset statis
> `hex-site` dan domainnya, DEP9 menjadi `site/cloudflare/_headers`, DEP14
> menunjuk R2. Urutan: F2, lalu F4 dan F3.

## Biaya dan batas Fly.io (dibaca dari dokumentasinya, 2026-12-23)

- **Paket Free:** pemakaian sampai $5 per bulan gratis dengan kartu
  kredit terdaftar. Hanya organisasi pribadi, satu anggota, paling
  banyak 3 mesin. Tanpa kartu: $1 sekali, 7 hari.
- **Lewat $5:** akun pindah ke paket berbayar dan seluruh bulan itu
  ditagih dari sen pertama. Jadi Run butuh batas laju (DEP3) dan batas
  jumlah mesin sebelum dinyalakan.
- **Harga mesin yang menyala terus** (wilayah termurah, `iad`/`ewr`):
  256 MB $2,19, 512 MB $3,69, 1 GB $6,70 per bulan; Singapura 1 GB
  $8,50. Mesin yang berhenti hanya membayar disknya ($0,15 per GB per
  bulan). Data keluar $0,02 per GB di Amerika Utara dan Eropa, $0,04 di
  Asia.
- **Pembagian:** aplikasi halaman satu mesin yang menyala terus
  (`fly deploy --ha=false`, karena bawaannya dua); aplikasi Run satu
  mesin yang berhenti sendiri saat tidak dipakai.
- **Memori:** `web` cukup dengan 256 MB (diukur, DEP4).
- **Belum diukur:** memori satu build Run, dan cara menutup jaringan
  keluar dari mesin Run (DEP10).

## Keputusan

| Keputusan | Isi | Status |
| --- | --- | --- |
| D361 (a) | Situs dilayani binary `web`, bukan `dist/` statis | diputuskan (Damaera, 2026-12-18) |
| D361 (b) | Host: Fly.io, paket Free, untuk halaman dan Run | diputuskan (Damaera, 2026-12-23) |
| D361 (c) | `hex-dot-sh/hex`, privat | diputuskan dan dibuat (Damaera, 2026-12-18) |
| D361 (d) | Run ikut di peluncuran pertama, atau menyusul | diputuskan: menyusul, F3 (Damaera, 2026-12-23) |
| D361 (e) | Situs terbit sekarang, sebelum v0.1 (mengubah D251: "terbit bersama rilis") | terbuka, DEP0 |
| D361 (f) | Pemasangan ikut: `install.sh` bekerja saat situs terbit, dengan binary pratinjau (mengubah D315 (a)) | diputuskan (Damaera, 2026-12-18) |
| D361 (g) | Nama versi binary pratinjau, dan apa yang dijanjikannya | terbuka, DEP0; usulan: `0.1.0-pre.N`, "belum stabil, bisa berubah tanpa pemberitahuan" |
| D251 | Dulu: deploy satu skrip dari mesin ini. Diganti deploy dari CI kalau D361 disetujui | diubah oleh D361 |

## Tugas

### F0. Keputusan

- [ ] **DEP0: Sisa D361 dijawab.** (b), (c) dan (d) sudah. Terbuka:
  (e), (g), dan tempat arsip pemasangan (DEP14). Wilayahnya
  Ashburn, `iad` (Damaera, 2026-12-23: yang termurah, pembacanya
  kebanyakan di luar Indonesia).
  Repo privat, jadi REL6 dan REL7 dikerjakan sebelum ia dibuka, dan
  deploy tidak menunggunya.

### F1. Binary dan image (tidak menunggu DEP0)

- [x] **DEP1: Flag `--no-run` dan `--only-run`.** `Options` dan
  `App`: aplikasi halaman menjawab `/run` dengan 404 dan halamannya
  tidak menampilkan tombol Run kalau alamat Run tidak diatur;
  `--only-run` hanya menjawab `/run` (dan satu alamat cek hidup). Test
  di `site.test.hex` dan `runner.test.hex`.
  - **Catatan hasil (2026-12-23):** bukan `--no-run` tetapi variabel
    `RUN_URL` (`off`, atau alamat server Run), karena halaman dan
    konfigurasi host membacanya di satu tempat (`src/service.hex`).
    Tanpa Run: tidak ada tombol, `play.js` atau tautan ke Play, `/run`
    404, dan `/play` berkata belum bisa. `--only-run` seperti rencana.
    `/health` ada di keduanya. Test di `runsite.test.hex`.
- [x] **DEP2: Alamat Run bisa diatur.** `--run-url` (bawaan `/run`):
  `play.js` mengirim ke sana; layanan Run menjawab `OPTIONS` dan
  mengizinkan asal situs saja (CORS). Test: asal lain ditolak.
  - **Catatan hasil (2026-12-23):** lewat `RUN_URL` dan `RUN_ORIGIN`
    (DEP1) dan `Http.Middleware.cors`. Asal lain tidak mendapat header,
    jadi browser-nya menolak; programnya tetap dijalankan, jadi DEP3 dan
    DEP10 tetap perlu.
- [x] **DEP3: Batas laju `/run`.** Per alamat IP (dari header proxy
  yang dipercaya), dengan jawaban 429. Kalau stdlib belum punya
  middleware untuk itu: dicatat sebagai temuan dogfooding dan
  ditanyakan dulu.
  - **Catatan hasil (2026-12-25):** `Http.Middleware.rateLimit`, 20
    program per menit per `fly-client-ip`, yang ditulis proxy Fly.io.
    `play.js` berkata tunggu satu menit.
- [x] **DEP4: `Dockerfile`.** Dua tahap: build (`cargo build` compiler,
  `hex doc --json`, `hex build --release` di `site/web`) dan jalan
  (binary, folder isi, `hex`, runtime, `cc`). Percobaan dulu: apakah
  `web` bisa `--target x86_64-linux` statis, dan berapa besar image-nya.
  Diukur juga: memori `web` saat melayani semua halaman (cukup 256 MB
  atau tidak) dan memori satu build Run.
  Test: skrip yang menjalankan image di Docker lokal dan membandingkan
  sepuluh alamat dengan `./web` di mesin ini.
  - **Catatan hasil (2026-12-23), untuk image halaman:** `web` bisa
    dibangun statis (`--target x86_64-linux`, juga `aarch64-linux`), jadi
    image-nya `FROM scratch` tanpa compiler: 2,9 MB terkompresi, 10,6 MB
    di disk. `scripts/site-image.sh` membangunnya dan
    `scripts/site-image-check.sh` mengeceknya: 168 alamat sama dengan
    server lokal (status, tipe, isi), dengan sistem file hanya-baca.
  - **Memori:** dengan 256 MB dan 20 permintaan sekaligus, server mati
    kehabisan memori, karena `doc.json` (1,2 MB) dibaca di tiap
    permintaan. Dengan `--preload` (dibaca sekali saat mulai): 17 MB saat
    mulai, 100 sampai 127 MB sesudah beban sampai 60 permintaan
    sekaligus. Mesin 256 MB cukup.
  - **Kapasitas (2026-12-23, Docker arm64 di laptop, 256 MB):** dengan
    jatah dasar `shared-cpu-1x` (6,25% core) 50 halaman Learn, 11 halaman
    `/std/Array`, 270 `search.json` dan 420 `aurelle.css` per detik; dengan
    satu core 2.150, 470, 2.900 dan 11.000. `search.json` dulu 0,7 dan 41,
    dan sepuluh sekaligus mematikan server (D374). Belum diukur di Fly.io.
  - **Akibatnya untuk "Bentuk":** bukan satu image untuk dua aplikasi.
    Image Run, dengan `hex`, runtime dan `cc`, dibuat di DEP10, dan
    memori satu build Run diukur di sana.
- [x] **DEP5: Cek hidup dan berhenti.** Satu alamat ringan untuk host;
  dicoba bahwa SIGTERM mengakhiri server tanpa memutus request yang
  sedang jalan. Kalau tidak: temuan dogfooding.
  - **Catatan hasil (2026-12-23):** `/health`. Server di container
    berhenti dengan status 0 sesudah SIGTERM. Bahwa request yang sedang
    jalan diselesaikan adalah janji `Http.serve` (stdlib) dan tidak
    diuji ulang di sini.

### F2. Halaman terbit (sesudah DEP0, DEP1, DEP4)

- [ ] **DEP6: Workflow deploy.** GitHub Actions di push ke `main`:
  test situs (`hex test`, `docs_site`, `learn_examples`), build image,
  deploy aplikasi halaman. Token host sebagai rahasia repo, dipasang
  Damaera. Menolak deploy kalau test gagal.
- [ ] **DEP7: Konfigurasi host dan DNS.** `fly.toml` aplikasi halaman
  (satu mesin kecil di `iad`, tidak berhenti sendiri), sertifikat
  untuk `hex.sh` dan `www`, HTTP ke HTTPS. Catatan DNS dipasang Damaera.
  - **Catatan hasil (2026-12-24):** `hex.sh` terbit sebagai Worker aset
    statis `hex-site` (`site/cloudflare/wrangler.jsonc`), dengan DNS dan
    sertifikat dari Cloudflare. Catatan email domain tidak diubah.
    Alamat `workers.dev` diblokir DNS XL Axiata; `hex.sh` tidak.
  - **Sisa:** `http://hex.sh` masih menjawab 200, belum dialihkan ke
    HTTPS ("Always Use HTTPS" di zona Cloudflare), dan `www.hex.sh`
    belum ada.
- [x] **DEP8: Cek sesudah deploy.** Skrip yang membandingkan beberapa
  alamat dari `hex.sh` dengan server lokal: `/`, satu pelajaran, satu
  modul `/std`, `/search.json`, `/install.sh` (tipe isinya), alamat
  yang tidak ada (404), dan `/favicon.svg`. Dijalankan workflow sesudah
  deploy.
  - **Catatan hasil (2026-12-24):** `scripts/site-check.py` membandingkan
    semua berkas dengan `site/cloudflare/dist`, juga 404 dan header
    keamanan: 175 alamat `https://hex.sh` sama. Dijalankan dengan tangan
    sampai DEP6 ada.
- [x] **DEP9: Header keamanan dan cache** (`site/cloudflare/_headers`, D375)**.** `strict-transport-security`,
  `content-security-policy` yang hanya mengizinkan asal situs sendiri
  (halaman tidak memuat apa pun dari luar, D369) dan alamat Run, dan
  `cache-control` untuk `public/`. Test di `site.test.hex`.

### F3. Run terbit (sesudah F2, DEP2, DEP3)

- [x] **DEP10: Aplikasi Run terisolasi.** Konfigurasi kedua dari image
  yang sama, dengan isolasi di "Bentuk". Percobaan dulu, ditulis
  hasilnya: program yang mencoba membuka jaringan, menulis di luar
  folder sementara, memakai memori tanpa batas dan membuat banyak
  proses, masing-masing harus gagal tanpa menjatuhkan layanan.
  - **Catatan hasil (2026-12-25):** aplikasi `hex-run`, satu mesin 1 GB
    di `iad`, dari arsip rilis x86-64 (`scripts/run-image.sh`, lalu
    `fly deploy -c site/run/fly.toml -a hex-run --image hex-run:amd64
    --local-only --ha=false`). Firewall menutup jalan keluar; tiap build
    dan program dikurung `bwrap` (`site/run/sandbox.sh`).
    `scripts/run-check.py` ke mesin di Fly.io: 0 salah (11 program jahat,
    dan program baik sesudah masing-masing; dua belas program, empat
    bersamaan, paling lama 1,4 detik).
  - `scripts/run-pages.py` mengirim semua program di halaman situs ke
    image arm64 di Docker: 1.564 program, dua salah. `Net.serve` tidak
    pernah selesai, jadi tidak lagi punya Run; satu contoh `U128`
    kehabisan waktu di mesin yang sibuk dan lolos saat diulang.
  - GNU ld memakai 213 MB per build, sehingga empat build HTTP bersamaan
    kehabisan memori. Image memakai lld: 66 MB, dan build 0,8 detik,
    bukan 2,1.
  - Program biasa 0,6 detik. Mesin tidur (`suspend`) saat tidak dipakai;
    program pertama sesudahnya 3,3 detik, dan 16-18 detik sesudah mati
    total (deploy).
  - Mesin ini tidak mengambil paket. Program yang memakai htmx mendapat
    paketnya dari image (`RUN_HTMX`), juga proyek yang menulisnya di
    `hex.toml`. Test `docs_run` menutup git supaya ini ikut teruji.
  - Alamatnya `run.hex.sh`: CNAME ke `hex-run.fly.dev`, tanpa proxy
    Cloudflare, supaya batas laju melihat alamat pengunjung.
- [x] **DEP11: Tombol Run dinyalakan.** Aplikasi halaman diberi
  `--run-url https://run.hex.sh/run`. Cek sesudah deploy menjalankan
  satu program dan satu yang melewati batas waktu.
  - **Catatan hasil (2026-12-25):** `scripts/site-deploy.sh` memakai
    `https://run.hex.sh/run` sebagai bawaan. Dicek di Chrome di
    `hex.sh`: beranda, `/play`, `/learn/values` (375 px, gelap) dan
    `/std/Array`.
- [x] **DEP12: Yang terjadi saat Run mati.** Halaman tetap terbaca;
  tombol Run berkata layanannya sedang tidak ada. Test di `play.js`
  lewat `PageTest` kalau bisa, kalau tidak dicek di browser.
  - **Catatan hasil (2026-12-25):** dicek di Chrome dengan alamat Run
    yang tidak menjawab: "Run does not answer now. Try again later, or
    build the program on your machine." Halamannya tetap utuh.

### F4. Pemasangan bekerja (D361 (f); F1 rencana rilis tidak menunggu DEP0)

Tugas `REL` di bawah ini ada di `docs/plan-release.md` dan dicentang di
sana. Yang ditunda tetap ditunda: Homebrew (REL13), `hex upgrade`
(REL12), registry (REL15, REL16), notarisasi (REL10, kecuali `curl`
ternyata terkena Gatekeeper).

- [ ] **DEP13: Binary yang bisa dipindah.** REL1 (`hex --version`
  dengan commit), REL2 (macOS tanpa pustaka Homebrew), REL3 (Linux:
  glibc lama atau musl), REL4 (`scripts/release.sh`, susunan arsip),
  REL5 (uji asap di mesin bersih).
  - **Catatan hasil (2026-12-24), macOS arm64:** `scripts/release.sh`
    membangun dari salinan commit, dengan Rust 1.99.1, tanpa jalur mesin
    ini. Arsipnya 52,4 MB. `scripts/release-smoke.sh` lolos tanpa akses
    ke Homebrew, Rust dan checkout. Belum dicoba di macOS lain. Linux
    dikerjakan di `m7-f3`; macOS x86-64 butuh runner.
- [ ] **DEP14: Rilis pratinjau dari CI.** REL9 dengan satu perbedaan:
  tag `v0.1.0-pre.N` (D361 (g)) menerbitkan rilis yang ditandai
  pratinjau, bukan draf. Sebelum itu REL8 (CI test). Repo privat,
  jadi arsipnya tidak bisa diunduh `curl` dari GitHub Releases.
  Pilihannya: dilayani dari Fly.io (satu vendor; data keluarnya ikut
  dihitung ke $5), dari Cloudflare R2 (10 GB gratis, unduhan tidak
  dibayar, tetapi akun kedua), atau repo dibuka dulu (REL6, REL7).
  Dijawab di DEP0, sesudah ukuran arsipnya diketahui (DEP13).
  - **Catatan hasil (2026-12-24):** `0.1.0-pre.1` (commit 37031c1 di
    riwayat lama, 58dccf2 sesudah riwayat dibersihkan) untuk
    macOS arm64 diunggah dari mesin ini dengan
    `scripts/release-publish.sh` ke bucket R2 `hex-releases`, dilayani
    `https://dl.hex.sh`. Workflow CI belum ada.
- [ ] **DEP15: `releases/latest` dilayani `web`.** Workflow rilis
  menulis berkas daftar (baris `version`, lalu `<target> <sha256>
  <url>`) ke tempat yang dibaca aplikasi halaman, tanpa build ulang
  image kalau bisa. Sisa REL11: uji Docker dengan arsip sungguhan.
  - **Catatan hasil (2026-12-24):** daftarnya berkas statis,
    `site/cloudflare/releases/`, terbit bersama situs. Perintah `curl` di
    `/install` dijalankan dari alamat aslinya di HOME kosong: `hex new`,
    `build`, `build --release` dan `test` jalan. Sisa: uji Docker,
    sesudah arsip Linux ada.
- [x] **DEP16: Halaman `/install`.** REL18, dengan kalimat pratinjau:
  apa yang belum stabil, yang dibutuhkan (`cc`), cara menghapus. Label
  "HEX 0.1, NOT RELEASED YET" di beranda diganti. Cek sesudah deploy
  (DEP8) ditambah: unduh `install.sh` dari `hex.sh`, pasang ke folder
  sementara, `hex --version`.

### F5. Sesudahnya

- [ ] **DEP17: Catatan operasi.** `docs/deploy.md`: cara deploy dengan
  tangan, cara mundur ke image sebelumnya, cara menarik rilis yang
  rusak, di mana log dibaca, dan siapa yang memegang akun.

## Urutan

F1 bisa mulai sekarang dan seluruhnya dicoba di mesin ini. F2 butuh
sisa jawaban DEP0 dan akun Fly.io dari Damaera. F3 adalah yang paling berisiko;
situs bisa diumumkan tanpa itu. F4 adalah yang paling besar: DEP13
bisa mulai sekarang, dan situs terbit (F2) sesudah F4 selesai, supaya
baris `curl` di `/install` tidak menuju ke pesan gagal.

## Belum di rencana ini

- Lebih dari satu wilayah, dan CDN di depan `web`.
- Pemantauan dan peringatan selain cek hidup dari host.
- Run di WASM di browser: tidak ada di rencana (D389); Run tetap lewat F3.
