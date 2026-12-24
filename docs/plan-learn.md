# Rencana dokumentasi hex.sh: Learn dan Library

**Status: disetujui (Damaera, 2026-12-02); D304–D307 diputuskan sesuai
usulan, juga daftar pelajaran dan langkah proyek.** **Diubah hari itu
juga (D313):** tidak ada playground dulu, jadi halaman `/play` (LRN4)
dan tautan Play di header (LRN3) dibuang dari rencana ini; judulnya
semula "Learn, Library, Play". Diminta
Damaera 2026-12-02: dokumentasi direncanakan matang, dengan tiga bagian:
belajar (tutorial), playground (nanti, menunggu WASM) dan standard
library. Dipilih hari itu: Learn adalah tour dan satu proyek terpandu;
stdlib didokumentasikan lengkap ditambah panduan per area; playground
disiapkan sekarang dan tombol Run menyusul WASM.

**Diputuskan (Damaera, 2026-12-13, D352):** (a1) layanan Run memanggil
`hex`, (b1) program satu file, error compile, paket beberapa file, dan
ekspresi doc, (c1) tugasnya di rencana ini (LRN18–LRN21). `Http.serve`
di-build dan tidak dijalankan.

Rencana ini melanjutkan `docs/plan-web.md` (situs, selesai) dan
`docs/plan-docs.md` (situs dokumentasi; DOC15 host, DOC16 playground,
DOC19 dan DOC20 masih terbuka). DOC20 pindah ke sini (LRN13), DOC16
diganti D306 dan LRN4. Tugasnya berawalan `LRN`, terpisah dari
milestone, seperti `DOC` dan `WEB`.

## Titik awal (2026-12-02)

- Situs `site/web` dengan Aurelle: landing page, `/install`, `/design`,
  tiga buku spec (`/overview`, `/reference`, `/stdlib`) dan referensi
  modul `/std` dari `doc.json`, pencarian, cek tautan, 104 halaman.
- Belum ada tutorial. Satu-satunya prosa untuk pemula adalah `/install`
  dan landing page; spec ditulis sebagai referensi, bukan pelajaran.
- Stdlib: 63 modul, 2 dengan dokumen modul; 1564 item, 92 tanpa dokumen,
  312 tanpa contoh. Contoh doc comment dijalankan `hex test -std` (D114).
- Playground: D215 terbuka; WASM baru di M8 (T311). Sesudahnya: D306,
  lalu D313 (tidak ada playground dulu).
- Contoh terbaik untuk proyek: `examples/m6/htmx` (catatan, pencarian,
  route bertipe, htmx), dan `examples/site`.

## Kapan selesai

- `/learn`: tour sekitar 24 pelajaran pendek dan satu proyek terpandu
  (aplikasi web catatan dengan `Http`, `Html`, `Htmx` dan `Sqlite`), di
  Markdown, setiap contoh di-build dan dijalankan test (D305);
- `/guides/:area`: enam panduan (web, data, sistem, konkurensi, test,
  keamanan), dengan contoh yang dicek;
- stdlib: setiap modul punya dokumen modul, setiap item `pub` punya
  dokumen, setiap fungsi punya contoh (kecuali yang dibebaskan D307), dan
  test penjaga menolak yang kurang;
- setiap contoh yang dicek bertanda (D305 (d)); tidak ada `/play`
  (D313);
- header dan `/docs` menuju Learn, Language dan Library (D304, tanpa
  Play menurut D313); pencarian mencakup pelajaran dan panduan;
- semua halaman baru lolos cek tautan, dijaga `docs_site_builds`, dan
  diperiksa di browser (terang, gelap, 375 px dan desktop).

Yang tidak termasuk: tombol Run (menunggu T311, D306), host (DOC15),
terjemahan.

## Cara kerja

Seperti `plan-web.md`: satu tugas kecil per kali, test yang tersentuh
selama bekerja, `cargo test` penuh sekali sebelum commit. Isi ditulis
dalam bahasa Inggris, singkat, dengan kalimat pendek dan satu gagasan per
pelajaran. Setiap fakta tentang bahasa diambil dari spec atau dari `hex`
yang jalan, bukan dari ingatan; contoh yang tidak di-build tidak boleh ada
(D305). Batch isi dibaca Damaera di browser sebelum batch berikutnya
dimulai, karena suara dan urutan tutorial lebih mudah dibetulkan di awal.

Tugas yang menyentuh `lib/` (F4) dikerjakan per kelompok modul, hanya
untuk file yang sedang tidak diubah sesi lain (`git status` dan
`docs/plan-m6.md` dulu), dan commit lewat index sementara.

## Isi tour (usulan, diputuskan di LRN0)

Setiap pelajaran: satu gagasan, satu atau dua program pendek dengan
keluarannya, dan satu kalimat "Next". Kelompok menjadi bagian di kolom
samping.

| # | Pelajaran | Isi |
| --- | --- | --- |
| **Dasar** (urutan manual ReScript, 2026-12-12) | | |
| 1 | Hello | `pub let main`, `Console.log`, komentar, `hex build`, `hex dev` |
| 2 | Values | `let`, blok, shadowing, `let mut`, copy-on-write |
| 3 | Types | inferensi, anotasi, `type` dan alias |
| 4 | Numbers and booleans | `int`, `float`, tipe berukuran, operator, `&&` `\|\|` `!`, `==` |
| 5 | Strings | template `` `${x}` ``, `String.*` dengan nama JS, `->` |
| 6 | Tuples | tuple dan membongkarnya |
| 7 | Records | record, field opsional, spread `{...r, x}` |
| 8 | Variants | variant dan pencocokan lengkap |
| 9 | Option | `option`, `Some`, `None`, `Option.*` |
| 10 | Arrays | array, `Array.map`, `filter`, `reduce` |
| 11 | Maps and sets | `Map`, `Set` |
| 12 | Functions | fungsi, argumen berlabel dan opsional, `let rec`, `...` |
| 13 | Choices and loops | `if`, `switch` dasar, `for`, `while`, `return` |
| 14 | Pipe | `->` dan rantai pemanggilan |
| 15 | Pattern matching | `switch` penuh: `\|`, bersarang, array, alias, guard |
| 16 | Changing data | field `mut`, `let mut` pada record dan array |
| 17 | Results and errors | `result`, `?`, `@deriving(From)`, `let ... else`, `panic` |
| **Kode yang lebih besar** | | |
| 18 | Modules | file sebagai modul, `pub`, `pub(package)`, `opaque` |
| 19 | Packages | `hex.toml`, `src/`, `hex test`, file `.test.hex` |
| 20 | Generics | `'a`, `option<'a>` |
| 21 | Traits | `Eq`, `Ord`, `Hash`, `Show`, `@deriving` |
| 22 | JSON | `@deriving(Json)`, `Json.parse` |
| 23 | Testing | `Test.*`, contoh di doc comment, `Fs.withMemory` |
| **Bersamaan dan di luar** | | |
| 24 | Tasks | `Task.spawn`, `Task.scope`, tanpa async |
| 25 | Shared and channels | `Shared`, `Channel` |
| 26 | Panics | `panic` hanya untuk bug, status 101 |
| 27 | Files and flags | `Fs`, `Path`, `@deriving(Flag)` |
| 28 | A web server | `Http.router`, route bertipe, `Http.serve` |

Proyek terpandu, "Notes" (aplikasi web satu binary):

| Langkah | Isi |
| --- | --- |
| 1 | Paket dan `hex.toml`; halaman pertama dengan `Html` |
| 2 | Route bertipe dan tautan `Http.href` |
| 3 | Skema SQLite, `@deriving(Query.Table)`, `Query` dan `Query.migrate` |
| 4 | Form, validasi, `result` sampai ke halaman |
| 5 | htmx: tambah dan hapus tanpa memuat ulang |
| 6 | Test dengan `Http.test` dan database di memori |
| 7 | Build release, satu binary, menjalankannya di server |

## Tugas

### F0. Keputusan

- [x] **LRN0: D304, D305, D306, D307 diputuskan,** juga daftar pelajaran
  dan langkah proyek di atas.

### F1. Kerangka (sesudah LRN0)

- [x] **LRN1: Isi sebagai halaman.** Pembaca `content/learn/`,
  `content/project/` dan `content/guides/` (urutan dari nomor, judul dari
  `#`, alamat dari slug, dua slug sama adalah error yang menyebut
  keduanya), route `Learn`, `Lesson`, `Project`, `ProjectStep`, `Guide`,
  kolom samping per bagian, tautan sebelumnya dan berikutnya, cek
  tautan, dan pencarian (`search.json`) untuk pelajaran dan panduan.
  Selesai 2026-12-11: `src/content.hex` dan lima route (`/learn`,
  `/learn/:lesson`, `/learn/project`, `/learn/project/:step`,
  `/guides/:area`); isi sementara (2 pelajaran, 2 langkah, 1 panduan)
  untuk LRN5, LRN10 dan LRN16; `hex test` di `site/web` 100 test (12 baru
  di `src/lessons.test.hex`), `docs_site_builds` lolos (121 halaman).
  D351 (bagian dan `/guides`) diputuskan 2026-12-12 dan dikerjakan
  sesudahnya: lihat catatan di bawah LRN3.
- [x] **LRN2: Contoh yang dicek** (D305 (b), (d)): test e2e
  `learn_examples` yang mengambil setiap pagar `hex` dari `content/`,
  mem-build dan menjalankannya, dan membandingkan keluarannya dengan pagar
  `text` berikutnya; pesan gagal menyebut file, baris dan pagarnya; label
  "Checked" di halaman. Selesai 2026-12-11:
  `crates/hex-cli/tests/learn_examples.rs` (3 test: isi `content/`, pesan
  gagal menyebut file, baris dan pagar, pembaca pagar); label di
  `Pages.codeBlock` untuk halaman `content/` saja; `hex file=` dan
  `hex ignore` diatur di README `site/web`.
- [x] **LRN3: Header dan `/docs`** (D304, D313): Learn, Language dan
  Library di header, tanpa Play; Design ke footer, `/docs` menjadi pusat
  dengan tiga jalan itu. Selesai 2026-12-11: header Learn, Language,
  Library; `/docs` berjudul "Documentation" dengan tiga jalan; footer
  berisi Docs dan Design system; `Layout.sectionOf` menandai halaman
  `/overview` di bawah Language dan `/stdlib` dan `/guides` di bawah
  Library (penempatan panduan ikut D351). `hex test` di `site/web`: 103.
  Sesudahnya D351 dikerjakan (2026-12-12): tour boleh berbagian
  (`content/learn/NN-bagian/` dengan `index.md`; nama bagian di kolom
  samping dan `/learn`), `/guides` membuka panduan dan ditaut dari
  `/docs`, `/guides` tetap di bawah Library; isi sementara pindah ke
  `01-basics/`. `hex test` di `site/web`: 106.
- **LRN4: `/play`** batal dulu (D313, 2026-12-02), lalu hidup lagi di
  D352 sebagai LRN18–LRN21: halaman program, bukan halaman status.

### F2. Tour (sesudah F1), satu batch per kelompok, dibaca dulu

- [x] **LRN5: Dasar 1–7.** Selesai 2026-12-12 (Sonnet 5.5); urutan lalu
  diubah mengikuti manual ReScript (Hello, Values, Types, Numbers and
  booleans, Strings, Tuples, Records, Variants, Functions, Choices and
  loops) di
  `content/learn/01-basics/`; tiap program di-build dan dijalankan
  `learn_examples`; keluaran dan pesan error disalin dari `hex`. Batch 1
  (1–3) direvisi atas catatan Damaera: inferensi tipe, `let mut` dan tipe
  angka berukuran. Menunggu Damaera membaca 4–7 di browser.
- [x] **LRN6: Dasar 9–11 dan 14–17** (Option, Arrays, Maps and sets, Pipe,
  Pattern matching, Changing data, Results and errors). Selesai
  2026-12-12 (Sonnet 5.5): semua Dasar (1–17) ada di
  `content/learn/01-basics/` dalam urutan manual ReScript; contoh di-build
  dan dijalankan `learn_examples`. Menunggu Damaera membaca.
- [x] **LRN7: Kode yang lebih besar 18–23.** Selesai 2026-12-12 (Sonnet 5.5):
  Modules, Packages, Generics, Traits, JSON dan Testing di
  `content/learn/02-bigger-code/`. Contoh satu file di-build dan
  dijalankan `learn_examples`; yang butuh paket (dua file, `hex test`)
  ditulis `hex ignore` dengan kalimat pembuka, dan keluarannya disalin
  dari paket contoh yang dijalankan sungguhan. Menunggu dibaca Damaera.
- [x] **LRN8: Bersamaan dan di luar 24–28.** Selesai 2026-12-12 (Sonnet 5.5):
  Tasks, Shared and channels, Panics, Files and flags dan A web server di
  `content/learn/03-at-the-same-time/`. Server web diuji lewat
  `Http.test` supaya contohnya selesai; `Http.serve` ditulis `hex ignore`.
  Menunggu dibaca Damaera.

### F3. Proyek (sesudah LRN5, sejajar dengan sisa F2)

- [x] **LRN9: `examples/learn-notes/`** (D305 (c)). Selesai 2026-12-12
  (Sonnet 5.5): paket `notes` (route bertipe, SQLite lewat `Query` dengan
  migration, form, htmx, 4 test, `--release`), di-build dan di-test; test
  `learn_project` merakit paket tiap langkah dari pagar
  `<bahasa> file=<path>`, menjalankan `hex build`, `hex test` dan pagar
  `text run`, dan mencocokkan langkah terakhir dengan folder, file demi
  file. Halaman menampilkan path file dan tanda "Checked". Alur htmx
  (tambah, galat, hapus) dicoba di browser sungguhan.
- [x] **LRN10: Langkah 1–4** (Start the package, Routes and links, A
  database, A form). Ditulis bersama LRN9, 2026-12-12; menunggu dibaca
  Damaera.
- [x] **LRN11: Langkah 5–7** (Without reloading, Tests, One binary).
  Ditulis bersama LRN9, 2026-12-12; menunggu dibaca Damaera.

### F4. Standard library (sejajar dengan F2, tidak menyentuh `content/`)

- [x] **LRN12: Penjaga** (D307 (c)): test atas `doc.json`, dimulai
  dengan daftar pengecualian berisi yang kurang sekarang, yang lalu
  dikosongkan oleh LRN13–LRN16. Selesai 2026-12-17: test
  `doc_guard` di `hex-cli` menjalankan `hex doc --json` pada paket
  `hex new` (5 detik) dan gagal untuk modul tanpa dokumen modul, item
  tanpa dokumen, atau fungsi tanpa pagar `hex` di dokumennya; juga gagal
  kalau satu baris daftar sudah tidak benar, jadi daftarnya hanya
  memendek. Daftar awal (`tests/doc_guard.missing`): 65 modul dari 73
  tanpa dokumen modul, 2 item tanpa dokumen (`derive` di `Json`), 16
  fungsi tanpa contoh (semuanya fungsi trait). Angka LRN14 dan LRN15 di
  bawah sudah lama: dari 92 dan 312 tinggal 2 dan 16.
- [x] **LRN13: Dokumen modul untuk 61 modul** (DOC20, D307 (a)), per
  kelompok: inti, sistem, jaringan, data, test. Selesai 2026-12-17,
  kecuali `Formal`: 53 file `lib/` mendapat `/*** */` (satu paragraf dan
  satu contoh), yaitu 64 modul, karena `Int`..`U128` dan `Float`/`F32`
  dibuat dari dua template. Contohnya dijalankan
  `the_examples_of_the_standard_library_run`; yang butuh jaringan atau
  server sungguhan (`Net`, `Tls`, `Dgram`, `Dns`, `Postgres`) dan yang
  hanya berarti di file test atau dengan tipe pengguna (`Test`, `Bench`,
  `Flag`, `Query`, `Validate`, `Console`) memakai `hex ignore`, seperti
  contoh fungsinya. `Formal` tetap di `doc_guard.missing`: file itu
  sedang dirombak di worktree `formal-verify`. Nomor baris bergeser:
  snapshot `hex-types`, `hex-codegen` dan `hex-cli` diterima sesudah
  diperiksa hanya berubah di nomor baris atau dokumen modul yang kini
  muncul; test hover `hex-lsp` kini mencocokkan awal teks.
- [x] **LRN14: Dokumen untuk 92 item** (fungsi elemen `Html` dengan satu
  kalimat dan contoh bersama, D307 (b1); `Htmx`). Selesai 2026-12-17:
  90 sudah ditulis sesi lain sebelumnya; dua yang tersisa adalah
  `derive Codec for record` dan `for variant` di `Json`, kini dengan
  dokumen dan contoh (`@case`, `@key`, `@skip`, `@default`; bentuk
  `tag`/`value` sebuah varian).
- [x] **LRN15: Contoh untuk 312 item,** per kelompok modul; contoh yang
  tidak bisa dijalankan di test (jaringan sungguhan) memakai test double
  yang sudah ada (`Http.test`, `Fs.withMemory`, `Time.withFixed`).
  Selesai 2026-12-17: tinggal 16, semuanya fungsi trait (`Json.Codec`,
  `Http.Route`, `Query.Table`, `Doc.Documented`, `Symmetry.Rename`,
  `Validate.Rules`/`Length`/`Text`, `Values.Values`). Yang butuh tipe
  dengan `@deriving` memakai `hex ignore`. Contoh fungsi trait tidak
  dijalankan test (lihat temuan), jadi semuanya, juga yang `hex
  ignore`, dibuktikan dengan program yang di-build dan dijalankan.
  Diperbaiki sekalian: contoh `Http.Route` menulis `Search({q:
  Some("a b")})`, yang tidak ter-build; yang benar `Search({q: "a
  b"})`. `doc_guard.missing` tinggal `module Formal`.
- [x] **LRN16: Enam panduan per area** (D307 (d)), di `content/guides/`.
  Selesai 2026-12-17: `web` (route bertipe, halaman, form dengan
  `formAs` dan `Validate`, htmx, middleware), `data` (JSON, TOML, SQL,
  `Query`, Markdown), `system` (file, path, proses, `Env.load`, flag,
  jam), `concurrency` (`Task.map`, kumpulan pekerja, cache bersama,
  pekerjaan yang bisa gagal, tabel pilihan), `testing` (tabel kasus,
  pengganti untuk test, `PageTest`, benchmark, fuzz, perintah) dan
  `security` (escaping, kata sandi, cookie bertanda tangan, CSRF,
  `seal`/`sign`, TLS). 25 contoh `hex` dengan keluaran dan tiga paket
  `run=` dengan test, semuanya dicek `learn_examples`; yang butuh
  server, benchmark atau fuzz memakai `hex ignore` dengan keluaran yang
  disalin dari `hex` yang jalan. `/guides`, kolom samping dan tautan
  sebelum/sesudah sebuah panduan area kini hanya memuat panduan area
  (`Pages.areaGuides`). Contoh kata sandi memakai 100.000 putaran
  PBKDF2 supaya selesai dalam batas Run; teksnya menyebut 600.000 untuk
  server. Menunggu dibaca Damaera.

### F5. Penutup

- [x] **LRN17: Penutup.** Cek tautan dan `docs_site_builds` dengan kedua
  backend, `learn_examples` dengan LLVM, pemeriksaan browser terakhir,
  README `site/web`, temuan dogfooding. Selesai 2026-12-17.
  - Tautan: situs sungguhan 167 halaman, 17.143 tautan di dalam situs
    dan 502 ke luar, 0 putus, 0 id berulang (`hex test` di `site/web`,
    133 test). Pencarian memuat 41 pelajaran dan langkah dan 9 panduan.
  - `docs_site_builds` lolos dengan Cranelift dan LLVM (keluaran sama).
  - `learn_examples` dengan LLVM: saklar baru `HEX_LEARN_RELEASE=1`
    (`--release` untuk build, `-release` untuk `hex test`); 7 test
    lolos.
  - Browser: 59 halaman (34 pelajaran, 7 langkah, 9 panduan, dan
    halaman indeks) dicek di 375 px dan 1100 px tanpa geser ke samping;
    mode terang dan gelap dilihat pada panduan, langkah proyek dan
    pelajaran, di kedua lebar.
  - Penjaga stdlib: `doc_guard.missing` tinggal `module Formal`.
  - Yang tersisa di luar rencana ini: dokumen modul `Formal` (sesi
    `formal-verify`); contoh fungsi trait tidak dijalankan test (temuan
    LRN15); batas Run 3 detik saat mesin sibuk (temuan LRN18; dinaikkan
    ke 10 detik, Damaera 2026-12-18). Bagian
    "Kapan selesai" masih menulis "tidak ada `/play`" menurut D313;
    D352 kemudian menghidupkan Play (LRN18-LRN21).

### Review sesudah selesai (2026-12-18)

Tiga pembaca baru (tur; proyek dan panduan; Language lawan Learn) membaca
semua halaman. Yang dikerjakan dari temuannya (Damaera: "lanjut nomor 1 dan
2"):

- Urutan bagian 2 menjadi pilihan dan loop, fungsi, pipe: pelajaran fungsi
  memakai `if` dan `switch`. Ini menggeser urutan D354 di dalam satu bagian.
- Tur: `Error.t` dan `Error.fail` (results), parameter `mut` dan fungsi
  pustaka yang mengubah nama `let mut` (changing data), teks ke angka dan
  sebaliknya, escape (strings), argumen dan `Env.get` (files and flags).
- Yang salah: keluaran langkah 5 proyek (partial `fields` hilang), header
  `hx-request` yang tidak dipakai, `x := 1`, `mpsc::channel()` dan kalimat
  panic di halaman "Coming from", kalimat `Hash`, dan kalimat yang
  bertentangan antar halaman (`sqlite:`, `Env.load`, teks error di halaman).
- Satu rumah per fakta (Damaera: "Ya, lanjut", 2026-12-18): tiap pelajaran
  berakhir dengan tautan ke bab reference-nya, modul pustakanya, dan
  panduan yang melanjutkannya; `/learn` menaut reference dan `/reference`
  menaut Learn (`Pages.toLearn`). Yang dobel dibuang dari panduan: tabel
  kasus dan tabel perintah di panduan testing, contoh `Flag` di panduan
  system; panduan web menyebut apa yang ditambahkannya pada pelajaran.
  Tabel pendek di pelajaran (tipe angka, pola, tanda `pub`, tipe Rust)
  tetap: pelajaran tidak terbaca tanpa itu, dan sekarang menaut bab
  lengkapnya. Pengulangan di dalam tur (`let mut` di 2 dan 17, `->` di 5
  dan 8, panic di 13 dan 32) juga tetap: yang pertama perkenalan, yang
  kedua isinya.
- Sisa review (Damaera: "lanjut sisa review: langkah 3 proyek dan
  panduan", 2026-12-18): langkah 3 proyek dipecah dua. "A database"
  berhenti di `main` yang membuka database dan menghitung catatan;
  langkah baru "Notes on the page" (`04-list.md`) membawa `appError`,
  `~onError`, `Log` dan halamannya. Proyek sekarang 8 langkah; alamat
  langkah lain tidak berubah. Panduan: mengubah, menghapus dan paginasi
  dengan `Query`, dan migrasi kedua (data); "Signing in" (security);
  "Logs" (system); "On a server" (web).
- Belum dikerjakan: pertentangan di dalam reference (§7 lawan §8, status
  derive); itu spec.

### F6. Playground (D352), sesudah F1

- [x] **LRN18: Layanan Run.** `POST /run` memanggil `hex build` lalu
  binary-nya, di folder sementara. Batas: sumber 64 KB, 16 file, keluaran
  32 KB, build 20 detik, jalan 10 detik (3 detik sampai 2026-12-18). `Http.serve` di-build dan tidak
  dijalankan; paket yang punya test menjalankan `hex test` (dan `-v`
  kalau ada `Test.run`). Compiler dari `HEX`, atau `target/debug/hex`
  dan `target/release/hex` di atas direktori kerja, dan baru `hex` di
  `PATH` kalau `--version`-nya berawalan `hex `.
- [x] **LRN19: Tombol Run, `/play`, dan header.** Editor di contoh yang
  bisa dijalankan, halaman `/play` untuk program kosong, dan Play di
  header sesudah Library. Keluaran ditulis dengan `textContent`.
- [x] **LRN20: Yang dijalankan.** Pagar `hex` dan `rescript` (buku
  bahasa, `/install`, beranda); `hex ignore`, termasuk yang tanpa
  `main` dan yang memanggil `Http.serve` (di-build, tidak dijalankan);
  paket `run=<id> file=<path>` (dan langkah proyek, dengan file langkah
  sebelumnya); cuplikan tanpa `pub let main` dan ekspresi doc comment
  dibungkus program yang mencetak hasilnya, dengan `type` di luar
  `main`. `learn_examples` mem-build tiap kelompok `run=`.
- [x] **LRN21: Test.** `runner.test.hex` menolak path di luar folder,
  menjalankan program, error compile, ekspresi, timeout, paket
  perpustakaan lewat `hex test`, dan `Http.serve` yang tidak
  dijalankan. `hex test` di `site/web`: 117. `learn_examples` ikut
  mem-build tiap kelompok `run=`.

### F7. Pembaca yang sudah bisa satu bahasa (D354)

- [x] **LRN22: Urutan tour mengikuti tour Gleam.** Selesai 2026-12-16.
  Enam bagian: `01-basics` (1–5), `02-functions-and-flow` (6–8),
  `03-data` (9–14), `04-collections` (15–17), `05-bigger-code` (18–23),
  `06-at-the-same-time` (24–28). Alamat `/learn/<slug>` tidak berubah.
  Kalimat penunjuk antar pelajaran dirapikan; contoh `for` di Arrays
  dibuang (sudah ada di Choices and loops); Values tidak lagi memakai
  `for`. Diperbaiki: keluaran test gagal di Testing (dulu tidak cocok
  dengan contohnya, sekarang disalin dari `hex test`), aturan huruf
  besar nama modul di Modules, tautan `/install` di Hello.
- [x] **LRN23: "Coming from JavaScript".** Selesai 2026-12-16.
  `content/guides/from-javascript.md`: tabel padanan, enam contoh yang
  dicek `learn_examples`, dan pelajaran yang dibaca atau dilewati.
  `/learn` menaut panduan `from-*` yang ada (`Pages.learn`). Menunggu
  dibaca Damaera.
- [x] **LRN24: "Coming from Rust" dan "Coming from Go".** Selesai
  2026-12-16. `content/guides/from-rust.md` (enam contoh) dan
  `from-go.md` (lima contoh), bentuknya sama dengan halaman JavaScript;
  semua dicek `learn_examples`. `/learn` menaut ketiganya.
- [x] **LRN25: Proyek menandai baris yang berubah.** Selesai
  2026-12-17 (D355 (a)). Di atas editor setiap file langkah proyek ada
  satu baris: "New file", "Changed: lines 9-15, 20" atau "Lines
  removed", dihitung `src/changes.hex` (baris yang tidak ada di versi
  langkah sebelumnya, lewat urutan bersama terpanjang). Langkah pertama
  tanpa keterangan. Sumber tetap salinan persis (D305); tanpa skrip.
  Setiap editor bernomor baris di tepi kiri (2026-12-17), tetap di
  tempat saat baris panjang digeser, dan mengikuti teks yang diketik.

- [x] **LRN26: Deriving, derive buatan sendiri, dan kode Rust.**
  Selesai 2026-12-16, diminta Damaera. Tiga pelajaran baru di "Bigger
  code": `deriving` (22: `Validate`, beberapa derive sekaligus, tabel
  derive bawaan), `your-own-derive` (24: `derive ... for record`, `for
  variant`, `@attribute`, error per field) dan `rust` (26: `[native]`,
  `#[export]`, `src/native.hex`, tabel tipe). Tour jadi 31 pelajaran;
  "At the same time" bernomor 27–31. Paket Rust memakai pagar
  `check=<id>` (D356): di-build `learn_examples`, ditampilkan tanpa Run.
  `derive` diwarnai sebagai kata kunci.

- [x] **LRN27: Fitur bahasa yang belum punya pelajaran.** Selesai
  2026-12-17, diminta Damaera. Tiga pelajaran baru di "Bigger code":
  `dependencies` (20: `path`, `as`, `[modules]`, git, registry,
  `hex.lock`, workspace, tabel perintah), `built-in-traits` (23: `impl`
  untuk `Eq`/`Hash`, `Ord`, `Show`, `Num`, `Iterable`, `From`;
  `@noShow`, `@noEq`, `@noWildcard`) dan `tools` (29: `hex fmt`,
  `--release`, `--target`, `hex prof`, `hex doc`, pilihan `hex test`,
  `hex lsp`). Tambalan di pelajaran lama: `=?` dan tail call
  (functions), `age: ?m` dan spread tipe (records), `+%`,
  `Int.checkedAdd` dan NaN (numbers), `include` (modules), `SharedMap`
  (shared-and-channels). Tour jadi 34 pelajaran; "At the same time"
  bernomor 30-34. Contoh dependency `path` dan workspace memakai
  `run=`: layanan Run membangunnya (0,65 detik). Baris git, registry,
  `hex.lock` dan keluaran `hex prof`/`hex doc` adalah teks, bukan
  contoh yang di-build; keluarannya disalin dari `hex` yang jalan.

### F8. Yang baru di M7 (dicatat T435, 2026-12-21)

Fitur M7 yang belum diajarkan di `site/web/content/`. Deriving buatan
sendiri (LRN26), `Validate`, `Env.load` dan `PageTest` di panduan sudah
ada; `Task.isolate` di pelajaran 32 dan panduan konkurensi tetap benar
sesudah T457 (tidak ada yang menyebut "its own task").

- [ ] **LRN28: Kontrak, klien bertipe dan `hex api`.** Di panduan web
  (`guides/web.md`, bagian baru sesudah "Routes and answers"): record
  `@deriving(Http.Contract)` di samping route, `Http.contract` dengan
  `handlers`, `Http.client` di layanan lain, `Validate.errors` sebagai
  422, dan `hex api openapi` / `hex api ts` (stdlib §5, D330).
  Kandidat langkah proyek: `examples/learn-notes/` memakai kontrak untuk
  route JSON-nya.
- [ ] **LRN29: Replikasi Turso.** Di panduan data (`guides/data.md`):
  `Turso.connect` dengan `~replication`, penulis dan replica,
  `Turso.position` dan `Turso.waitFor` untuk membaca tulisan sendiri,
  dan `Query.migrate` di replica (stdlib §6, D334). Ditandai
  eksperimental, seperti di spec.
- [ ] **LRN30: Tambalan bahasa dari M7.** Template string beberapa baris
  (`learn/01-basics/05-strings.md`, D325); `{}` sebagai record yang
  semua field-nya opsional, dan konstruktor bernama sama di dua tipe
  yang dipilih dari tipe yang diharapkan (`learn/03-data/10-records.md`
  dan `11-variants.md`, D331, D276 (C)); `Fs.embedText` dan
  `Fs.embedBytes` (`guides/system.md`, bagian Files, D326).
- [ ] **LRN31: Proyek memakai `PageTest`.** Langkah 7 ("Tests",
  `project/07-tests.md`) masih memeriksa teks HTML jawaban dengan
  `String.includes`; `PageTest.visit`, `fill`, `click` dan `expect`
  menguji alur yang sama seperti pengunjung (D188).

### Sesudah rencana: setiap Run jalan (D372, 2026-12-23)

- [x] Semua tombol Run dicek; layanan Run diperbaiki, contoh yang kurang
  dilengkapi lewat `Setup` (`site/web/content/run.txt`), potongan di pustaka
  tanpa Run, program server ditanya `/`. Penjaganya test `docs_run`.

### Nanti, bukan bagian rencana ini

- **Sandbox publik** (D251): batas waktu dan ukuran di LRN18 cukup
  selama situs jalan di mesin ini. Batas memori lewat address space
  menyusul host.

## Urutan

LRN0 dulu. F1 berurutan (LRN1, lalu LRN2 dan LRN3; LRN4 hidup lagi sebagai
LRN18–LRN21). F2 dan F4 bisa sejajar di
dua sesi, karena F2 hanya menyentuh `site/web/content/` dan F4 hanya
`lib/`; F3 mulai sesudah LRN5, supaya suara tutorial sudah disetujui.
LRN17 terakhir.

## Siapa yang mengerjakan

Kerangka (F1) dan penjaga (LRN12) di sesi biasa. Isi (F2, F3, LRN16)
paling baik ditulis satu sesi per batch dengan model kuat untuk prosa, dan
dibaca Damaera di browser sebelum batch berikutnya. LRN13–LRN15 mekanis
dan banyak: model lebih murah, per kelompok modul, satu sesi per kelompok
yang tidak bentrok dengan sesi `lib/` lain.

## Temuan dogfooding

| Tugas | Temuan | Ke mana |
| --- | --- | --- |
| LRN26 | Trait dengan `let blank: unit => self` menolak `impl` yang menulis `let blank = () => 0`: "expected `unit => int`, found `() => int`". Pemanggilan `Blank.blank()` juga ditolak ("takes 1 argument, but 0 were given"). Fungsi trait tanpa argumen tidak bisa ditulis dengan cara yang wajar | D368 (2 (a)): `() => self` adalah cara menulisnya; kedua pesan sekarang menyebutnya (R26, 2026-12-23) |
| LRN26 | `hex-ffi`: `i64` Rust menjadi `i64` di Hex, bukan `int`, padahal `int` juga 64 bit bertanda; pemanggil harus menulis `10i64` atau `I64.fromInt`. `bool`, `char`, `isize` dan `usize` ditolak `#[export]` | tanya Damaera; spec bagian 13 belum menyebut `bool` |
| LRN26 | Spec bagian 8 masih menulis "not built yet" untuk derive buatan sendiri, padahal sudah jalan (`lib/hex/Validate.hex` ditulis dengan itu) | T435 (dokumentasi M7): dihapus 2026-12-21, juga di stdlib §1 (`Fields`, `Constructors`, `Type`) dan `hex new --lib` di overview |
| LRN27 | Spec 13 menyebut `[registry]` sebagai "a registry other than the default", tetapi `hex add slugify` tanpa `[registry]` berhenti: "this package has no `[registry]`; add `path` or `url`". Belum ada registry bawaan; pelajaran menulis registry sebagai folder atau URL yang disebut di `hex.toml` | Sesi release / spec |
| LRN27 | Argumen opsional `~port: option<int>=?` tidak bisa diberi `option` yang sudah ada: `dial(~port=?maybe)` ditolak ("expected an expression, found `?`"), padahal field opsional punya `age: ?maybe`. Pelajaran tidak menunjukkannya | Sesi M7 / spec 5 |
| LRN18 | Test `runner.test.hex` kena timeout 3 detik kalau mesin sibuk: jalan pertama binary baru di macOS menunggu pemeriksa sistem (`syspolicyd`, XProtect). Lolos kalau mesin tenang | batas waktu Run; dinaikkan ke 10 detik (Damaera, 2026-12-18) |
| LRN15 | Contoh di dokumen fungsi sebuah trait tidak dijalankan: `hex test` dan `the_examples_of_the_standard_library_run` menjalankan contoh item, constructor dan modul (`hex-types/src/examples.rs`), tetapi pagar `hex` di atas `let` dalam `pub trait` dilewati. Contoh yang salah di sana tetap lolos | sesi compiler (`hex-types`); 12 contoh LRN15 dibuktikan dengan program terpisah |
| Review 2026-12-18 | Pustaka tidak punya cara membaca masukan standar (stdin): tidak ada `Console.read` atau sejenisnya di `lib/core` dan `lib/hex`. Tur hanya bisa mengajarkan argumen `main`, `Env.get` dan file | pustaka; belum diputuskan |
| Review 2026-12-18 | Reference §2 menulis template string boleh lebih dari satu baris, tetapi compiler menolaknya ("unclosed template string ... close it with a backtick on the same line") | spec atau compiler; belum diputuskan |
