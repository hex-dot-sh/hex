# Hex lawan Blood (2027-01-02)

Perbandingan dengan [Blood](https://github.com/anomalyco/blood) dari Anomaly
(bukan `jkindrix/blood`). Semua angka di bagian "Hasil ukur" diukur di sini;
klaim mereka ada di bagian sendiri.

- **Hex:** `main` di `a4a7e36d` (`0.1.0-pre.5`), `hex` dan runtime build
  release. Branch lain (cache compile global, PR #8) tidak diukur.
- **Blood:** rilis 0.0.30 (2026-12-31, tag `c28f0905`), arsip resmi macOS
  arm64, SHA-256 cocok dengan catatan rilisnya.
- **Mesin:** Apple M3 Pro, 11 core, 18 GB, macOS 26.6.2, Apple Clang 21,
  Rust 1.101.0 (kolom Rust memakai mimalloc kecuali array record), Go 1.26.2
  (hanya pembangkit beban).
- **Mesin sibuk:** load 9 sampai 37 karena sesi lain. Yang paling bisa
  dipercaya adalah jumlah instruksi (berulang dalam 1–3%, paling jauh 8%,
  kecuali baris task), lalu waktu CPU, baru waktu jam.

Mengulang: `BLOOD=<blood> HEX_BIN=<hex> bench/blood/run.sh [cpu|build|http|api]`.
Skrip memeriksa output kedua bahasa sama sebelum mencatat waktunya.

## Sesudah perbaikan: branch `damaera/banding-blood`

Semua usulan di akhir dokumen ini dicoba di branch ini, **belum digabung ke
`main`**. Kolom `main` diukur ulang di rangkaian yang sama (2027-01-02), jadi
sedikit berbeda dari tabel di atas. Waktu CPU, median lima putaran, load 10
sampai 17; rasio adalah instruksi dibagi instruksi Blood.

| Program | `main` | Branch | Blood | Rasio `main` | Rasio branch |
| --- | ---: | ---: | ---: | ---: | ---: |
| Binary trees, depth 18 | 1110 ms | 710 ms | 500 ms | 1,9 | 1,3 |
| JSON ke pohon nilai dan kembali | 700 ms | **260 ms** | 360–480 ms | 1,7 | **0,6** |
| JSON ke record dan kembali | 950 ms | 480 ms | 230–280 ms | 3,6 | 1,7 |
| Loop integer | 870 ms | 740 ms | 530–650 ms | 1,2 | 1,1 |
| Array record: isi | 810 ms | 300 ms | 160–200 ms | 5,6 | 1,6 |
| Array record: baca | 440 ms | 250 ms | 150–180 ms | 2,0 | 1,4 |
| Array record: ubah | 400 ms | 130 ms | 90–110 ms | 2,9 | 1,3 |
| Array record: map lalu filter | 1000 ms | 360 ms | 160–180 ms | 7,1 | 1,6 |
| Array record: sort | 720 ms | 350 ms | 240–260 ms | 3,5 | 2,0 |
| Array record dengan string | 780 ms | 530 ms | 170 ms | 4,0 | 3,2 |
| Map, kunci int: cari | 180 ms | 180 ms | 20 ms | 3,3 | 3,2 |
| Map, kunci int: hitung | 840 ms | 820 ms | 140 ms | 3,3 | 3,3 |
| Map, kunci string: cari | 270 ms | 280 ms | 120–130 ms | 1,4 | 1,3 |
| String: interpolasi | 410 ms | 370 ms | 270–280 ms | 1,1 | 1,0 |
| String: split | 210 ms | 210 ms | 40 ms | 4,1 | 4,1 |
| String: menyambung | 270 ms | 240 ms | 220–230 ms | 0,9 | 0,9 |
| String: replace | 160 ms | 160 ms | 60 ms | 1,5 | 1,4 |
| 1 juta task kecil | 11.100 ms | **3560 ms** | 4410–4470 ms | | |
| 1000 binary trees paralel | 3560 ms | **2010 ms** | 3800–3930 ms | 0,6 | 0,4 |

- **Waktu jam task:** satu juta task kecil 2,9 → 0,73 detik (Blood 0,58–0,80);
  trees paralel 0,60 → 0,23 detik (Blood 0,41–0,43), dan memorinya
  820 → 83 MB (Blood 46–50).
- **Memori** lain hampir tidak berubah, kecuali binary trees (67 → 56 MB). JSON
  ke record antara 19 dan 43 MB di beberapa pengukuran.

**Sesudah digabung dengan `main` yang baru** (PR #8, 2027-01-02). Tabel di
atas dari sebelum penggabungan. Diukur lagi bergantian dengan program lama,
load 14 sampai 28:

| Yang diukur | Sebelum digabung | Sesudah | Blood |
| --- | ---: | ---: | ---: |
| Array record: isi, instruksi | 7,3 miliar | 5,4 miliar | 3,1 miliar |
| Array record: map lalu filter, instruksi | 6,3 miliar | 4,6 miliar | 2,7 miliar |
| Array record: sort, instruksi | 7,8 miliar | 6,7 miliar | 3,3 miliar |
| Array record: ubah, instruksi | 3,5 miliar | 4,1 miliar | 2,0 miliar |
| 1 juta task kecil, waktu jam | 2,9 s | 1,1 s | 0,8 s |
| 1000 binary trees paralel, waktu jam | 0,30–0,41 s | 0,43–0,50 s | 0,43–0,45 s |
| 1000 binary trees paralel, memori | 84–104 MB | **961–985 MB** | 46–48 MB |

- Program lain, SQLite dan HTTP tetap dalam beberapa persen, paling jauh 6%.
- **Memori trees paralel kembali seperti `main`.** Hematnya datang dari
  giliran paling sedikit 5 ms, yang bertentangan dengan giliran pendek di
  `main` (D484): yang dibangunkan tidak boleh lama menunggu. Yang dipakai
  aturan `main`.
- **Latensi terburuk.** Satu task tidur 1 ms seribu kali, di samping task
  lain yang terus berhitung, 11 worker, satu kali jalan (milidetik, termasuk
  tidurnya):

| Task yang berhitung | Median | p99 | Terburuk |
| ---: | ---: | ---: | ---: |
| 0 | 1 | 8 | 13 |
| 11 | 1 | 5 | 59 |
| 100 | 1 | 4 | 11 |
| 1000 | 1 | 5 | 22 |

  Yang terburuk didominasi mesin yang sibuk: tanpa task lain pun 13 ms.

**Di Linux** (arm64, 4 core, VM di mesin yang sama), dibanding `main`:
query Postgres 3–5% lebih sedikit, `/plaintext` dengan 64
koneksi 264–286 lawan 258–278 ribu, dan sejuta task kecil sekitar 0,8 lawan
4,5 detik. Ini sesudah worker yang menganggur tidak lagi berputar mencari
kerja, yang di CI membuat Postgres separuh lebih lambat.

**HTTP.** Permintaan per detik terlalu berderau untuk dibandingkan. Instruksi
per permintaan stabil: `/plaintext` 64 → 53 ribu, `/json` 63 → 51 ribu,
`/update` 89 → 67 ribu (Blood: 29 ribu untuk dua yang pertama). CPU per
permintaan `/plaintext`, di rangkaian yang paling tenang:

| Server | `main` | Branch | Blood |
| --- | ---: | ---: | ---: |
| 1 worker | 8,7 µs | 7,7 µs | 4,3 µs (1 thread) |
| 11 worker | 23,4 µs | 18,2 µs | |

**Build**, proyek 100 ribu baris yang sama:

| Yang diukur | `main` | Branch | Blood |
| --- | ---: | ---: | ---: |
| Debug dari nol | 2,15 s | **1,89 s** | 6,55 s |
| Debug sesudah satu baris berubah | 1,38 s | 1,30 s | **0,57 s** |
| Release sesudah satu baris berubah | 2,98 s | 3,02 s | **0,96 s** |
| Cek tipe dari nol | 0,59 s | **0,52 s** (`hex check`) | 1,59 s |
| Cek tipe sesudah satu baris berubah | tidak ada | 0,38 s | **0,04 s** |

Kolom `main` di tabel ini dari pengukuran pertama, saat load lebih rendah.
Di mesin yang tenang, debug satu baris 1,12 → 0,93 detik dan `hex check`
0,24–0,28 detik. Release dari nol tidak berubah (17,7 dan 16,6 detik,
bergantian); binary release proyek itu 5% lebih besar.

**Yang memburuk:** di build debug, `map` lalu `filter` atas array record
sekitar 20% dan `sort` sekitar 35% lebih banyak instruksi, karena closure di
sana masih menerima objek.

## Hasil ukur: kecepatan dan memori (`main`)

Median lima putaran bergantian, `--release` di kedua bahasa. "Rasio" adalah
instruksi Hex dibagi instruksi Blood; di bawah 1 berarti Hex lebih hemat.

| Program | CPU Hex | CPU Blood | CPU Rust | Rasio | Memori Hex | Memori Blood |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Binary trees, depth 18 | 1290 ms | 520 ms | 1010 ms | 1,9 | 67 MB | 18 MB |
| JSON ke pohon nilai dan kembali (a) | 870 ms | 480 ms | 450 ms | 1,7 | 23 MB | 15 MB |
| JSON ke record dan kembali | 1080 ms | 270 ms | — | 3,6 | 36 MB | 7 MB |
| Loop integer | 1060 ms | 590 ms | — | 1,2 | 7 MB | 1 MB |
| Array record: isi | 850 ms | 180 ms | 210 ms | 5,6 | 21 MB | 9 MB |
| Array record: baca | 690 ms | 210 ms | 180 ms | 2,0 | 14 MB | 8 MB |
| Array record: ubah | 420 ms | 100 ms | 90 ms | 2,9 | 14 MB | 8 MB |
| Array record: map lalu filter | 1270 ms | 180 ms | 110 ms | 7,3 | 48 MB | 14 MB |
| Array record: sort | 880 ms | 330 ms | 200 ms | 3,5 | 17 MB | 12 MB |
| Array record dengan string (b) | 910 ms | 200 ms | 170 ms | 4,0 | 30 MB | 13 MB |
| Map, kunci int: cari | 300 ms | 30 ms | — | 3,3 | 58 MB | 62 MB |
| Map, kunci int: hitung | 1030 ms | 190 ms | — | 3,3 | 7 MB | 2 MB |
| Map, kunci string: cari | 400 ms | 200 ms | — | 1,5 | 130 MB | 107 MB |
| String: interpolasi | 470 ms | 350 ms | — | 1,1 | 7 MB | 1 MB |
| String: split | 270 ms | 50 ms | — | 4,1 | 99 MB | 47 MB |
| String: menyambung | 310 ms | 270 ms | — | 0,9 | 284 MB | 242 MB |
| String: replace | 180 ms | 70 ms | — | 1,5 | 7 MB | 2 MB |

Yang membuat barisnya tidak sepenuhnya setara:

- **Model memori** berbeda di semua baris: Hex menghitung referensi, Blood
  memakai kepemilikan seperti Rust. Keduanya memeriksa overflow integer dan
  batas array di build release.
- **(a)** Blood menyimpan angka JSON sebagai teks aslinya, jadi tidak
  mengubahnya ke float dan kembali. Hex (dan serde) melakukannya. Outputnya
  juga beda: `0.00` tetap `0.00` di Blood. Baris "JSON ke record" adil:
  float dibaca di keduanya, dan jumlah byte outputnya sama.
- **(b)** Nama di program ini muat di 23 byte, batas string Blood tanpa
  alokasi. Nama yang lebih panjang akan disalin di Blood dan dibagi di Hex.
- **Loop dan ubah:** versi Blood memakai `for p in mut xs`; versi Hex
  memakai indeks, seperti yang sudah ada di `bench/`.
- **Iter:** Blood tidak punya adaptor malas atas rentang angka, jadi rantai
  `Iter` tidak punya pasangan.

## Hasil ukur: konkurensi

`Task` Hex adalah green thread. Task Blood (`PoolTasks`) berjalan di pool
thread OS selebar jumlah core.

| Program | Hex | Blood | Memori Hex | Memori Blood |
| --- | ---: | ---: | ---: | ---: |
| 1000 task yang masing-masing menunggu 10 ms | 20 ms | 1070 ms | 25 MB | 2 MB |
| 1 juta task kecil | 2740 ms | 660 ms | 24 MB | 2 MB |
| 500 ribu pesan bolak-balik | 130 ms | 90 ms | 7 MB | 2 MB |
| 1000 binary trees paralel | 850 ms | 480 ms | 858 MB | 48 MB |

Waktu jam, median lima putaran. Di putaran lain baris terakhir 370 ms lawan
410 ms, jadi anggap seri; selisih memorinya tetap. Waktu CPU satu juta task:
12,4 detik di Hex, 4,2 detik di Blood.

## Hasil ukur: HTTP

64 koneksi, tiga putaran tiga detik, pembangkit beban di mesin yang sama.

| Rute | Server | Request/detik | CPU per request | Memori |
| --- | --- | ---: | ---: | ---: |
| `/plaintext` | Hex, 11 worker | 143 ribu | 18,4 µs | 13 MB |
| | Hex, 1 worker | 80 ribu | 10,8 µs | 9 MB |
| | Blood, 1 thread | 153 ribu | 5,1 µs | 2 MB |
| `/json` | Hex, 11 worker | 134 ribu | 18,8 µs | 12 MB |
| | Hex, 1 worker | 94 ribu | 10,0 µs | 9 MB |
| | Blood, 1 thread | 140 ribu | 5,3 µs | 2 MB |
| `/update` | Hex, 11 worker | 124 ribu | 20,7 µs | 14 MB |
| | Hex, 1 worker | 42 ribu | 16,5 µs | 9 MB |
| | Blood, 1 thread | 131 ribu | 5,6 µs | 2 MB |

- **Request per detik sangat berderau:** di tiga pengukuran Blood bergeser
  antara 58 dan 153 ribu, Hex antara 106 dan 182 ribu, dan pemenangnya
  bergantian. Pembangkit beban ikut memakai core yang sama. Yang bertahan di
  semua pengukuran adalah CPU per request: Hex (11 worker) 2,4–3,7 kali
  Blood.
- `http.serve` Blood berjalan di satu thread, jadi handler yang berat atau
  menunggu akan menahan semua koneksi. Blood punya server beberapa shard
  lewat `SO_REUSEPORT`, yang tidak diukur di sini.

## Hasil ukur: API JSON dan SQLite

Program yang sama di kedua bahasa (`bench/blood/hex/api` dan
`bench/blood/api`), jawaban dan checksum dicek sama. Hex memakai SQLite asli
(C); Blood memakai `bsqlite`, SQLite yang ditulis ulang di Blood. Load 13
sampai 19.

**SQLite tanpa HTTP**, satu task, WAL dengan `synchronous = NORMAL`, median
lima putaran, waktu CPU (miliar instruksi). "Sebelum" adalah branch ini
sebelum perbaikan SQLite (D525); di sini `main` hampir sama dengannya.

| Test | Sebelum | Branch | Blood |
| --- | ---: | ---: | ---: |
| 100 ribu kali cari satu baris | 250 ms (3,2) | **240 ms** (3,0) | 550 ms (6,4) |
| 5000 kali baca 100 baris | 210 ms (3,6) | 130 ms (2,4) | 130 ms (2,5) |
| 200 kali pindai 10 ribu baris | 90 ms (1,7) | 90 ms (1,7) | **30 ms** (0,9) |
| Tulis 100 ribu baris, satu transaksi | 110 ms (1,7) | **110 ms** (1,5) | 210 ms (3,2) |
| Tulis 5000 baris, satu per transaksi | 40 ms (0,58) | **40 ms** (0,56) | 70 ms (0,78) |

Waktu jam untuk tulis satu per transaksi tidak dibandingkan: di macOS Blood
memakai `F_BARRIERFSYNC`, SQLite di Hex `fsync` biasa, yang menjanjikan
lebih sedikit.

**API lewat HTTP**, 64 koneksi, tiga putaran dua detik. Angka `main` dari
rangkaian lain di hari yang sama:

| Rute | Server | Request/detik | CPU per request | Memori |
| --- | --- | ---: | ---: | ---: |
| 100 record dari memori | Hex `main` | 59 ribu | 101 µs | 20 MB |
| | Hex branch | **120 ribu** | 34 µs | 16 MB |
| | Hex branch, 1 worker | 49 ribu | 23 µs | 12 MB |
| | Blood, 1 thread | 62 ribu | 14 µs | 5 MB |
| Terima 100 record | Hex `main` | 61 ribu | 87 µs | 40 MB |
| | Hex branch | **85 ribu** | 52 µs | 16 MB |
| | Hex branch, 1 worker | 28 ribu | 39 µs | 12 MB |
| | Blood, 1 thread | 69 ribu | 13 µs | 6 MB |
| SQLite, satu baris | Hex `main` | 115 ribu | 30 µs | 20 MB |
| | Hex branch | **143 ribu** | 25 µs | 19 MB |
| | Hex branch, 1 worker | 88 ribu | 14 µs | 12 MB |
| | Blood, 1 thread | 76 ribu | 12 µs | 6 MB |
| SQLite, 100 baris | Hex `main` | 43 ribu | 156 µs | 96 MB |
| | Hex branch | **72 ribu** | 78 µs | 75 MB |
| | Hex branch, 1 worker | 19 ribu | 55 µs | 12 MB |
| | Blood, 1 thread | 21 ribu | 46 µs | 6 MB |
| SQLite, tulis satu baris | Hex `main` | 15 ribu (a) | 42 µs | 24 MB |
| | Hex branch | **48 ribu** | 32 µs | 19 MB |
| | Hex branch, 1 worker | 49 ribu | 23 µs | 14 MB |
| | Blood, 1 thread | 32 ribu | 20 µs | 12 MB |

- **(a)** Di `main`, `PRAGMA synchronous = NORMAL` hanya sampai ke satu dari
  delapan koneksi; tulis di koneksi lain tetap `FULL`. Dengan `FULL` di
  semuanya, branch mencapai 19 ribu.
- Hex menang request per detik karena memakai semua core; `http.serve` Blood
  satu thread. Per core Blood lebih hemat, paling jauh di menerima JSON.

## Hasil ukur: build

Proyek buatan yang sama: 216 modul, 100.445 baris Hex, 126.800 baris Blood,
fungsi dan outputnya sama. Median tiga putaran (satu baris: sembilan).

| Yang diukur | Hex | Blood | CPU Hex | CPU Blood |
| --- | ---: | ---: | ---: | ---: |
| Debug dari nol | **2,15 s** | 5,35 s | 5,6 s | 22,8 s |
| Debug sesudah satu baris berubah | 1,38 s | **0,51 s** | 1,9 s | 0,7 s |
| Release dari nol | 17,97 s | **7,28 s** | 100,4 s | 32,5 s |
| Release sesudah satu baris berubah | 2,98 s | **0,68 s** | 8,1 s | 1,0 s |
| Cek tipe dari nol (c) | **0,59 s** | 1,33 s | 0,6 s | 5,0 s |
| Cek tipe sesudah satu baris berubah | tidak ada | **0,04 s** | — | 0,01 s |
| Tanpa perubahan | 0,05 s | 0,03 s | | |

| Ukuran binary | Hex | Blood |
| --- | ---: | ---: |
| `hello`, release | 893 KB (673 KB tanpa simbol) | 119 KB |
| Server HTTP, release | 2,9 MB (2,3 MB) | 585 KB |
| Proyek 100 ribu baris, release | 11,5 MB | 2,7 MB |
| Proyek 100 ribu baris, debug | 17,8 MB | 15,3 MB |

- **(c)** Hex tidak punya perintah cek saja. Angkanya dari build yang
  berhenti di satu salah tipe di `main`; sudah dicek bahwa kesalahan di modul
  pertama, modul ke-200 dan `main` dilaporkan bersama, jadi semua modul
  memang diperiksa. Sesudah satu baris berubah, pekerjaan itu diulang penuh.
- **Dari nol** di Blood berarti cache berisi pustaka standar saja, seperti
  runtime Hex yang sudah jadi. Build debug Hex memakai Cranelift; build debug
  Blood memakai Clang, yang mengambil sekitar setengah waktunya.

## Klaim mereka

| Klaim | Status |
| --- | --- |
| Cek ulang satu baris di 3,6 juta baris sekitar 0,2 detik | Tidak diulang pada kode mereka. Di proyek 127 ribu baris di atas 0,04 detik, jadi masuk akal |
| `bgrep` lebih cepat dari ripgrep | Benar di satu uji kecil: regex atas log 55 MB, satu thread, 0,02 lawan 0,08 detik (ripgrep 15.1.0). Kata biasa terlalu cepat untuk waktu jam; instruksinya 39 lawan 100 juta |
| `bfd` lebih cepat dari fd, `bjq` dari jaq | Tidak diuji |
| WebAssembly 25–27% lebih kecil dari Rust | Tidak diuji; Hex di `main` belum punya target itu |

Cara ukur mereka rapi: output dicocokkan dengan SHA-256 sebelum waktunya
dicatat, urutan jalan diselang-seling, dan README mencatat baris yang tidak
setara.

## Di luar benchmark

| | Hex | Blood |
| --- | --- | --- |
| Memori | Hitung referensi otomatis, tanpa anotasi; salin saat ditulis | Satu pemilik per nilai, dicek saat compile; `mut` dan `move` ditulis, tanpa lifetime |
| Kode tidak aman | Tidak ada di Hex; lewat Rust | Ada, lewat izin `std.Unsafe` dan FFI C |
| Error | `result`, `try`, `catch` | `fails { E }` di tanda tangan, `?`, `catch` |
| Akses sistem | Bebas; stdlib punya pengganti untuk test | `needs { Fs }` di tanda tangan, dan izin per paket |
| Konkurensi | Green thread, `Shared`, `Channel` | Pool thread OS, scope, `Mutex`, `Channel` |
| Stdlib | HTTP, SQL, HTML, JSON dan lainnya bawaan | `std` ditambah lebih dari 90 paket di repo yang sama; TLS lewat AWS-LC, versi sendiri belum diaudit |
| Tooling | build, dev, test, fmt, lsp, prof, verify | build, check, test, lint, bench, profile, lsp, rewrite; test yang hasilnya tidak bisa berubah dilewati |
| Target | macOS, Linux | macOS arm64, Linux; Windows percobaan; wasm, iOS dan Android lewat cross build |
| Kematangan | Pra-rilis 0.1 | "Early pre-alpha", 0.0.30; repo GitHub dibuat 2026-12-12, compiler ditulis dalam Blood |

Blood berubah sangat cepat. Antara tag 0.0.30 dan `main` sehari kemudian,
server HTTP dan nama layer task sudah berganti, jadi kode `bench/blood/` bisa
berhenti cocok dengan rilis berikutnya. Di GitHub ada sekitar 3.400 issue
terbuka; pencarian "miscompile" menemukan 51 dan "use-after-free" 107. Itu
jumlah hasil pencarian teks, bukan jumlah bug yang dipastikan.

## Kesimpulan

**Hex kalah** di hampir semua program satu thread, di CPU per request HTTP,
memori puncak, ukuran binary, build release, dan build ulang. **Hex menang**
di build debug dan cek tipe dari nol, dan di task yang menunggu. Hex juga
tidak meminta pemakainya memikirkan kepemilikan (`move`, `.clone()`, view
yang masih hidup).

Sebab yang terlihat dari `HEX_STATS`:

- **Satu alokasi 64 byte per record di array.** Blood dan Rust menyimpan 32
  byte rata, tanpa alokasi per record. Ini sebab utama baris isi dan
  map+filter.
- **17,7 juta kenaikan hitungan** untuk sepuluh kali sort 100 ribu record.
- **Satu alokasi per string pendek.** Blood menyimpan sampai 23 byte di
  tempat.
- **JSON ke record lewat pohon nilai dulu:** 315 ribu alokasi per putaran,
  lawan 155 ribu untuk pohonnya saja.
- **Build ulang mengompilasi satu fungsi saja**, tetapi tetap 1,4 detik.
  Cek tipe penuh sekitar 0,6 detik di antaranya; sisanya belum dilacak.

Biaya per request HTTP dan per task, memori 858 MB di trees paralel, dan
selisih di `Map` belum dilacak sebabnya.

Yang layak ditiru, sebagai usulan (urut dari dampak dibanding biaya).
Semuanya sudah dicoba; hasilnya di "Sesudah perbaikan":

1. **JSON langsung ke record**, tanpa pohon nilai. Terbatas di satu tempat,
   dan dipakai setiap server.
2. **Front end inkremental:** simpan hasil cek tipe per modul, dan perintah
   `hex check`. Menolong setiap penyimpanan file.
3. **String pendek di tempat.** Ternyata sudah ada untuk sampai 7 byte
   (D131). Menaikkannya ke 23 byte seperti Blood membuat setiap nilai string
   tiga kali lebih lebar, jadi tidak dikerjakan.
4. **Buka lagi keputusan array record datar** (D280). Waktu itu dihentikan
   karena taksirannya menolong sedikit; selisih 5,6 dan 7,3 kali di sini
   patut diuji dengan percobaan kecil dulu. Ini perubahan paling besar.
5. **Lacak biaya HTTP per request**, mulai dari selisih satu worker dan
   sebelas worker.
