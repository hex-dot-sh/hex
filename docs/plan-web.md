# Rencana situs hex.sh: `site/web`, dibuat dengan Hex

**Status: selesai (2026-12-02).** Disetujui Damaera 2026-12-01; D288–D290
diputuskan sesuai usulan. Semua syarat di "Kapan selesai" terpenuhi
(WEB13); host dan deploy tetap ditunda (DOC15, D251). Diminta
Damaera 2026-12-01: folder `site/web` berisi paket Hex untuk situs hex.sh
(landing page, dokumentasi, halaman lain), dengan design system Aurelle
(`~/Code/elegant-design-system`) dibuat ulang di Hex lebih dulu. Dua
pilihan sudah dibuat hari itu: situs dokumentasi `docs/site` pindah ke
`site/web` (D288), dan `Html.Css` diperluas sebelum design system dan
situs (D289).

Sumber:

- `docs/plan-docs.md` (D210; DOC0–DOC14 selesai, DOC15 host ditunda
  sampai rilis publik, D251) dan `docs/site/README.md`;
- stdlib §5 (`Html.Css`, D274–D277, T257) dan §6 (`Markdown`);
- Aurelle: `tokens.css`, `components.css`, `patterns.css` dan halaman
  contohnya (`patterns.html` untuk landing page).

## Titik awal (2026-12-01)

- `docs/site` adalah paket `docs`: spec per bab, referensi stdlib dari
  `doc.json`, pencarian, cek tautan sebelum build, `404.html`, pewarna
  kode, dan `public/style.css` 145 baris yang ditulis tangan. Dijaga
  `crates/hex-cli/tests/docs_site.rs` (kedua backend) dan
  `scripts/docs.sh`.
- `Html.Css` (T257): sekitar 85 properti, panjang `Px(int)`, `Rem`, `Em`,
  `Percent`, `Vw`, `Vh`, `Zero`, `Auto`, warna `Hex`, `Rgb`, `Rgba`,
  `Var`, selector tanpa pseudo-class, tanpa at-rule.
- Aurelle memakai yang belum bisa ditulis `Html.Css`: daftarnya di D289.

## Kapan selesai

- `Html.Css` menulis pseudo-class, pseudo-element, `@media`,
  `@keyframes` dan nilai di D289, dengan spec, doc dan test;
- `site/aurelle` (atau letak yang dipilih D290) memberi token dan
  komponen v1, dan stylesheet-nya seluruhnya ditulis dengan `Html.Css`
  (tidak ada CSS tulisan tangan selain yang disebut di temuan);
- `site/web` menggantikan `docs/site`: semua yang dijaga
  `docs_site.rs` tetap lolos dengan kedua backend, ditambah landing
  page, `/install` dan `/design`, semuanya dengan Aurelle, terang dan
  gelap, lebar ponsel sampai desktop;
- `scripts/docs.sh` (atau penggantinya) menulis seluruh situs dari
  checkout yang bersih; cek tautan mencakup halaman baru.

Host dan deploy tetap di luar (DOC15, D251).

## Cara kerja

Sama dengan M6 dan plan-docs: satu tugas kecil per kali; test yang
tersentuh selama bekerja, `cargo test` penuh sekali per tugas sebelum
commit; `cargo fmt` dan `cargo clippy`. Tugas F1 hanya menyentuh
`lib/hex/Html.hex` (stdlib tertanam di `hex`: build ulang `hex-cli`
sebelum mencoba) dan spec; tidak ada codegen atau runtime, jadi tanpa
`bench/check.sh` dan tanpa cek Linux per tugas. Halaman diperiksa di
browser (terang, gelap, lebar 375 px dan desktop) sebelum tugas halaman
selesai.

## Tugas

### F0. Keputusan

- [x] **WEB0: D288, D289, D290 diputuskan** (Damaera, 2026-12-01: semua
  sesuai usulan).

### F1. `Html.Css` diperluas (D289)

- [x] **WEB1: Spec.** Stdlib §5: pseudo-class dan pseudo-element di
  selector, `media`, `keyframes`, panjang dan warna baru, properti
  baru; kalimat "Pseudo-classes and media queries are not here yet"
  dan "Pseudo-classes such as `:checked` are not typed yet" diganti.
- [x] **WEB2: Selector** (sesudah WEB1): constructor baru di
  `Html.Css.Selector.t`, penulisannya (pseudo-element terakhir di
  `And`), panic untuk pseudo-element di selector `Htmx`, doc dengan
  contoh yang dijalankan sebagai test.
- [x] **WEB3: `media` dan `keyframes`** (sesudah WEB1, sejajar WEB2):
  `Media.t`, `rule` baru, `sheet` menulis blok bersarang.
- [x] **WEB4: Nilai dan properti** (sesudah WEB1): `Ch`, `Clamp`, `Raw`,
  `CurrentColor`, `Transparent`, properti baru, `TextWrap`.

WEB1–WEB4 selesai 2026-12-01 dalam satu sesi: spec stdlib §5,
`lib/hex/Html.hex`, contoh doc baru (`with`, `media`, `keyframes`), dan
test e2e `html_css_pseudo_classes_media_and_keyframes`. Pseudo-element
yang salah tempat panic dengan pesan yang menyebut bentuk benarnya; di
selector `Htmx` (`Selector.alone` dan `one`) pseudo-element selalu panic,
sedangkan `sheet` memakai `Selector.ofRule`.

WEB2–WEB4 menyentuh satu file (`lib/hex/Html.hex`), jadi dikerjakan
berurutan, bukan di sesi sejajar.

### F2. Situs pindah (D288 (a)), sejajar dengan F1

- [x] **WEB5: `docs/site` menjadi `site/web`.** `git mv`, nama paket
  `web`, `--spec-dir` bawaan, `docs_site.rs`, `scripts/docs.sh`,
  `.gitignore`, `docs/spec/README.md`, catatan di kepala
  `docs/plan-docs.md`. Tidak ada halaman yang berubah: daftar file
  `dist/` dan golden tetap byte demi byte.
  Selesai 2026-12-01: `dist/` dari `docs/site` di HEAD dan dari
  `site/web` sama byte demi byte (104 file, 101 halaman, 12484 tautan);
  `hex test` paket (84 test), `docs_site_builds` dan `scripts/docs.sh`
  lolos. Nama skrip tetap `scripts/docs.sh`. Test Hex yang membaca spec
  memakai `../../docs/spec`; `speclinks.test.hex` memakai `"../spec"`
  hanya sebagai label file di memori, jadi golden-nya tetap.
- [x] **WEB6: Alamat** (D288 (b)): beranda dokumentasi ke `/docs`,
  `/` sementara mengarah ke sana sampai WEB11. Selesai 2026-12-01:
  `Routes.Docs`; `/` adalah `Pages.forward(Routes.Docs)`, halaman dengan
  `meta refresh` dan satu tautan (host statis tidak bisa redirect), tanpa
  layout dan kotak cari; merek "Hex" di header dan halaman 404 menuju
  `/docs`. Golden berubah hanya di tautan merek itu; 102 halaman.

### F3. Design system (D290), sesudah F1

- [x] **WEB7: Paket dan token.** `site/aurelle`, token terang dan gelap,
  `Theme` (variabel CSS, mode gelap, reset dasar, font), test
  stylesheet-nya (golden).
- [x] **WEB8: Komponen v1** (D290 (c)), satu modul per komponen, class
  sebagai konstanta, golden per komponen.
- [x] **WEB9: `/design`** di `site/web`: setiap komponen dan varian di
  satu halaman, golden, diperiksa di browser.

WEB7–WEB9 selesai 2026-12-01: `site/aurelle` (14 modul, golden seluruh
stylesheet 944 baris, test markup), `site/web` bergantung padanya lewat
`path`, `/aurelle.css` (`Stylesheet`: Aurelle dan warna `tok-*` pewarna
situs lewat `Aurelle.Code.tokens`) dan `/design` (`Design`, dengan
`Frame`, bingkai halaman Aurelle yang juga dipakai WEB10–WEB11). Diperiksa
di browser: gelap, terang, lebar 375 px tanpa geser ke samping, tanpa
error di console. Cek tautan menemukan id ganda di `/design` (judul
`## Prose` contoh Markdown dan section `prose`) sebelum ditulis.
`docs_site_builds` menyalin `site/aurelle` juga, dan sekarang mengharap 3
tautan ke luar (font Google di `/design`).

### F4. Halaman, sesudah F2 dan F3

- [x] **WEB10: Dokumentasi memakai Aurelle.** `Layout` (header dengan nav
  pill dan kotak cari, kolom samping, daftar isi), halaman bab dan
  modul, warna pewarna kode dari token; `public/style.css` dihapus.
  Golden halaman yang berubah diperbarui dan dibaca satu per satu.
  Selesai 2026-12-02: `Frame` menjadi bingkai semua halaman (kotak cari
  ikut, dengan class yang dibaca `search.js`), `Layout` menjadi grid
  dokumentasi di dalamnya, aturan dokumentasi pindah ke `Stylesheet`
  (`Html.Css`), `public/style.css` dihapus. Diperiksa di browser: bab,
  modul, 404, pencarian di 375 px (pill `Aurelle.Nav` membungkus di ponsel,
  kotak cari satu baris sendiri), terang dan gelap. Golden berubah di
  bingkainya saja. Setiap halaman kecuali `/` kini punya 3 tautan font ke
  luar; `docs_site_builds` menghitungnya.
- [x] **WEB11: Landing page `/`.** Hero, contoh kode yang diwarnai,
  tujuan bahasa (overview "Goals"), tabel Go/Rust/Hex, cara memasang,
  footer. Isinya dari spec, tidak ada klaim yang tidak ada di spec atau
  `docs/bench/`.
- [x] **WEB12: `/install`** dari `site/web/content/install.md`
  (D288 (d1)) dan `scripts/install.sh`.

WEB11 dan WEB12 selesai 2026-12-02, bersama karena landing page menaut ke
`/install` dan cek tautan menolak tautan ke halaman yang belum ada.
Landing (`src/landing.hex`): hero dengan contoh server, tujuan, error
sebagai nilai, memori dan konkurensi, tabel Go/Rust/Hex, dan ajakan
mencoba; setiap klaim dari `overview.md`. Dua programnya adalah file
`samples/`: test situs membandingkan teksnya, dan `docs_site_builds`
mem-build keduanya. `/install` membaca `content/install.md` di setiap
request (500 dengan nama file kalau tidak ada). Diperiksa di browser:
1400 px gelap, 375 px terang, tanpa geser ke samping. Tag Aurelle kini
selebar isinya (`align-self`, `width: fit-content`), seperti aslinya.
Sesudahnya (2026-12-02) Damaera menulis ulang filosofi Hex untuk landing
page: "A small, strict language for whole apps. Fast like native code,
safe without a GC, complete without packages." dan enam gagasan (Simple,
Fast, Safe, Honest types, Batteries included, Easy to check), tiga kali
dua. "Easy to check" menunjuk arah `docs/plan-formal.md` (draf), jadi
ditulis "built for". Bagian "Goals" di spec overview tidak diubah; kalau
filosofi ini mau masuk spec, itu keputusan baru.
Diganti Damaera (2026-12-26): enam gagasan di ujung enam kaki logo, yang
berhadapan berpasangan: Small dan Complete, Fast dan Safe, Strict dan
Familiar.
Sejak 2026-12-27 halaman dibuka dengan enam program di tab (`samples/`),
dan bagian "Failure is a value" serta "Memory and concurrency" dihapus.
Hari itu juga susunan dokumentasi diubah (Damaera): header menjadi Learn,
Stdlib dan Play. Spec bahasa (`/overview`, `/reference`, `/stdlib`) tidak lagi
di situs, yang hanya ada di sana menjadi bagian "Look it up" di Learn, panduan
pindah ke Learn, dan modul stdlib ditaruh di rak menurut kegunaannya.
- [x] **WEB13: Penutup.** Cek tautan mencakup halaman baru,
  `docs_site.rs` (atau penggantinya) menjaga daftar file dan kedua
  backend, README `site/web` dan `site/aurelle`, pemeriksaan browser
  terakhir, temuan dogfooding dicatat di bawah. Selesai 2026-12-02:
  `scripts/docs.sh` menulis 107 file (104 halaman, 2,9 MB; 12728 tautan
  di dalam dicek, 313 ke luar: font di setiap halaman dan rustup) dalam
  sekitar 9 detik dengan `hex` debug; setiap alamat menjawab status dan
  content-type yang benar, tidak ada halaman yang lebih lebar dari 375 px,
  console tanpa error selain 404 yang disengaja; `docs_site_builds`
  menjaga daftar file, kedua backend, `aurelle.css` dan contoh landing
  page.

## Urutan

WEB0 dulu. Sesudahnya F1 (WEB1, lalu WEB2–WEB4 berurutan) dan F2 (WEB5,
WEB6) bisa jalan sejajar di dua sesi, karena tidak menyentuh file yang
sama. F3 menunggu F1; F4 menunggu F2 dan F3.

## Temuan dogfooding

| Tugas | Temuan | Ke mana |
| --- | --- | --- |
| WEB0 | `Html.Css` tidak bisa menulis pseudo-class, pseudo-element, `@media`, `@keyframes`, `clamp()`, `ch`, `0.5px`, dan beberapa properti yang dipakai Aurelle | D289 |
| WEB4 | `hex html-to-hex` belum membaca pseudo-class dan pseudo-element (`a:hover` tidak menjadi `A->with(Hover)`); tabelnya sudah memuat constructor baru | belum ada tugas |
| WEB7 | variabel CSS hanya bisa dideklarasikan dengan nilai string (`unsafe`): warna bertipe (`Rgba`) tidak bisa menjadi nilai variabel, jadi warna tema adalah string | belum ada tugas |
| WEB7 | `open Html.Css.Selector` membawa constructor elemen (`Small`, `Code`, `Table`, ...), dan modul itu tidak bisa lagi mendefinisikan constructor bernama sama (`Button.Small` menjadi `Compact`) | draf M7: T404, T430 dan T449 (D322) |
| WEB7 | selector tidak punya elemen `svg` (dan elemen lain di luar fungsi `Html`) | belum ada tugas |
| WEB7 | `!important` hanya lewat `unsafe` | dibiarkan |
| WEB9 | string tidak bisa beberapa baris, jadi contoh kode dan Markdown di `/design` dan landing page ditulis sebagai array baris yang digabung | D325 (terbuka); draf M7, T446 |
| WEB10 | properti yang masih lewat `unsafe`: `place-items`, `clip`, `scroll-margin-top`, `border-collapse`, `font-variant-numeric`, `tab-size`, `text-decoration-thickness`, `width: fit-content` dan awalan `-webkit-` | belum ada tugas |
| WEB11 | tidak ada cara memasukkan isi file saat compile, jadi program di landing page adalah salinan `samples/` yang dibandingkan test | D326 (terbuka); draf M7, T447 |
| WEB12 | `open Html` membawa fungsi atribut (`content`, `title`, `name`); fungsi bernama sama yang didefinisikan lebih bawah di file belum terlihat, dan pesan errornya ("`content` has no parameter `~shift`") tidak menyebut fungsi lokal yang dimaksud | draf M7, T449 (D322) |
