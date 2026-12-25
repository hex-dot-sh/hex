# Roadmap

Spec v0.1 adalah desain lengkap. Yang dibangun duluan sekecil mungkin,
asal bisa dipakai. Setiap milestone diakhiri sesuatu yang benar-benar jalan.

## M1 — Bahasa inti: "program CLI kecil bisa jalan"
- Parser (sintaks ReScript-style), type checker (inferensi, record, variant,
  switch exhaustive, option/result, `?`, `return`, `let mut`, modul, `pub`)
- Trait bawaan otomatis: Eq, Ord, Show, Num
- Codegen Cranelift; reference counting sederhana yang benar (belum Perceus)
- Stdlib: Int, Float, String, Array, Option, Result, Console, Fs dasar
- Tooling: `hex build`, `hex dev` (rebuild + restart), `hex fmt`
- Platform: Linux dan macOS
- Selesai kalau: semua program di `examples/m1/` jalan dan lolos test

## M2 — Server: "todo API jalan" → rilis publik pertama
- Runtime green thread, scheduler, io lewat mio (epoll/kqueue, D43); task
  stack 1 MB virtual
- Task, Shared, Channel
- Server Http HTTP/1.1 di atas httparse (D38; klien di M5, D44),
  Json + @deriving(json/from), Error.t, Log, Time, Env
- HashMap dan HashSet (D40); subset Flag + @deriving(flags) (D39)
- `hex test`: prefix test, Test.equal, Http.test, Fs.withMemory
- Benchmark pertama HTTP/JSON vs Go
- Selesai kalau: `examples/todo-api/` jalan persis seperti ditulis

## M3 — Cepat
- Perceus, borrow inference, escape analysis (stack), request arena
- LLVM untuk release, cache monomorphization
- Benchmark di CI; target Performance plan diganti angka sungguhan

## M4 — Ekosistem
- trait/impl buatan pengguna
- `hex add` dan registry
- Jembatan Rust `#[hex::export]` untuk pengguna
- LSP lengkap (LSP dasar sudah ada lebih awal, D53), `hex doc`

## M5 — Web lengkap
- Html/Attr/Htmx dan Alpine bertipe (D101), Sql + hex/postgres + hex/sqlite
- TLS, HTTP/2, cross-compile antar macOS dan Linux (Windows ditunda, D113)
- Klien Http (D44), sisa Flag (D39), Crypto, `hex prof`, fuzz dan bench

## M6 — Bertipe dari SQL sampai HTML (`docs/plan-m6.md`)
- Std inti dan modul bawaan (D136, D138): hanya modul `lib/core` terlihat
  di setiap file; `Http`, `Fs`, `Crypto` dan modul `hex/...` lain dipakai
  dengan namanya, tanpa `import`; `hex/postgres` dan `hex/sqlite` bawaan
  tanpa `hex.toml`; file test `.test.hex`
- Web: htmx 4 bertipe dengan ekstensi resminya (D133, D134), `Alpine`
  dihapus, dan island WASM dibatalkan
- SQL bertipe (D102, D140): `@deriving(Query.Table)`, `Query` yang
  diterjemahkan ke SQL saat build, database dipilih di kode
  (`Postgres.connect`, `Sqlite.connect`, `Sql.t<'d>`), skema di kode dan
  migration lewat `hex db generate` dan `Query.migrate`; Postgres dan
  SQLite, juga di satu program
- Sisa stdlib: `Path`, `Process`, `Toml`, `Regex`, `Compress`, `Iter`,
  `Fs.openFile` dengan `File`, zona waktu bernama; `Test.golden`,
  `Test.serial`, `-cover`, override `Time`/`Env`/`Log`; `hex dev`
  me-reload browser
- Server untuk htmx 4 (D135): cookie bertanda tangan, body streaming dan
  SSE, WebSocket, form dengan field file, JSON bertipe, file statis dan
  middleware dasar
- Route bertipe dengan pattern matching (D109, D143): route sebagai
  variant dengan `@deriving(Http.Route)`, untuk router, link dan htmx;
  tanpa kontrak jawaban
- Paket: workspace untuk monorepo (D110) dan dependency dari git (D111)
- Diterima 2026-12-04 (T186): `examples/m6/`, workspace `contract`,
  `api` dan `web`, jalan persis seperti ditulis dengan kedua backend di
  macOS dan Linux; cek akhir fase lolos 2026-12-04 (benchmark penuh,
  Linux arm64 dan x86-64; angka akhir di `docs/bench/m6.md`)

## M7 — Deriving buatan pengguna (`docs/plan-m7.md`; D112, D311)
Cakupannya dijawab 2026-12-02 (D311, D312); rencananya disetujui
2026-12-04.
M7 jatuh sebelum v0.1, jadi deriving buatan pengguna masuk spec v0.1.
- Derive ditulis sebagai kode Hex biasa yang membaca tipe saat compile
  (reference §8), di atas lapisan refleksi internal dari M6; tingkat 1
  (D150), dengan `@deriving(Json)` ditulis ulang dalam Hex sebagai bukti
- `Validate` (D154) dan `Env.load` bertipe (D156), sebagai pustaka di
  atas deriving
- Kontrak route (D143): tipe body dan jawaban per route, klien bertipe,
  dan generator OpenAPI dan TypeScript; route tetap terpisah dari
  kontrak, tetapi tetap aman
- Pustaka test tingkat halaman untuk web, mirip test Phoenix (D188):
  buka halaman, klik, isi form dan periksa isinya di dalam proses, tanpa
  browser; aksi htmx diikuti lewat `Http.test`
- Konstruktor: tanpa record kalau semua field-nya opsional (D260), dan
  dikenali dari tipe yang diharapkan (D276)
- Replikasi di atas Turso (D198, D312): satu penulis dan beberapa
  replica baca, cara LiteFS
- Dukungan editor diterbitkan (D314): ekstensi VS Code di Marketplace
  dan Open VSX, grammar tree-sitter dengan `hex lsp` untuk Zed, Neovim
  dan Helix, dan Linguist; terbit begitu siap. Yang menunggu nama
  publisher dan repo publik (T439, pengajuan T441) pindah ke rilis v0.1
  (D385, REL21)
- Tambahan sebelum dimulai (D322, 2026-12-04), masing-masing menurut
  keputusannya: JSON langsung untuk array dan tipe bawaan (D323),
  `Html.t` yang bisa dibaca (D324), template string beberapa baris
  (D325), isi file saat compile (D326), `hex new` (D327), pesan error
  di sekitar `open`, dan satu sapuan kebenaran sebelum v0.1
- Diterima 2026-12-23 (T436): `examples/m7/`, workspace `contract`,
  `api` dan `client`, jalan persis seperti ditulis dengan kedua backend
  di macOS dan Linux; cek akhir fase tanpa regresi. Tabel angka akhir
  terhadap Go dan Rust menunggu mesin tenang (`docs/bench/m7.md`)

## Sesudah v0.1 (D389)
Isi stdlib cukup yang sekarang; yang baru menjadi paket di repo sendiri,
seperti `turso` dan `htmx`. M8 bukan lagi milestone Hex.
- Yang dibutuhkan paket dengan jendela dari Hex: task yang tetap di main
  thread, library sistem yang diminta crate native ikut di-link, dan
  `bool` di jembatan Rust
- Paket `Ui` (`docs/plan-m8.md`, draf; D172), dan game engine kalau jadi
- `Formal` menjadi paket, sesudah diputuskan bagaimana `hex verify`
  mengenalnya
- Situs hex.sh pindah ke repo sendiri; spec, `install.sh` dan materi Learn
  tetap di sini
- Target WASM untuk paket seperti `Ui` (`docs/plan-wasm.md`; D390), tanpa
  island (itu milik paket `Ui`, D393) dan tanpa playground

## Setelahnya
- Rilis publik v0.1 (`docs/plan-release.md`, disetujui 2026-12-23;
  D315): rilis pertama, sesudah M7 dan tanpa binary pratinjau (yang
  ditulis di M2 di atas tidak pernah terjadi). Repo dibuka di GitHub,
  binary macOS dan Linux dibangun CI di sana; dipasang dengan skrip
  install, Homebrew tap atau `hex upgrade`; registry statis di hex.sh
  yang hanya diisi dari repo ini; situs di-host (DOC15). Terpisah dari
  milestone, tugas berawalan `REL`; persiapannya tidak menunggu M7.
- Coverage stdlib Hex dan Rust (`docs/plan-coverage.md`, draf): Rust 84%
  baris, stdlib Hex 57% statement (2026-11-24). Belum milestone.
- Situs dokumentasi Hex yang dibuat dengan Hex (`docs/plan-docs.md`,
  disetujui 2026-11-29; D210): referensi bahasa dari spec dan referensi
  stdlib dari doc comment, lewat `Http.prerender`. Terpisah dari
  milestone, tugas berawalan `DOC`. Sudah dibuat sampai penerimaan
  (DOC14): `scripts/docs.sh` menulis `site/web/dist/` (101 halaman saat itu,
  `404.html` di antaranya, kode berwarna, pencarian, setiap tautan dicek saat build),
  dijaga test e2e `docs_site`. Belum di-host: terbit bersama rilis publik bahasa, di `hex.sh`
  (D251, DOC15). Tombol Run jalan lewat server
  (D352, D375), bukan WASM.
- Situs hex.sh (`docs/plan-web.md`, selesai 2026-12-02; D288–D290):
  `site/web` (situs dokumentasi pindah ke sini) dengan landing page,
  `/install` dan `/design`, memakai design system Aurelle yang dibuat
  ulang di Hex (`site/aurelle`), seluruh CSS-nya ditulis dengan
  `Html.Css`, yang untuk itu mendapat pseudo-class, `@media`,
  `@keyframes` dan nilai baru (D289). `scripts/docs.sh` menulis 104
  halaman ke `site/web/dist/`. Host tetap DOC15.
- Aturan produk yang diperiksa mesin (`docs/plan-formal.md`, disetujui
  2026-12-04; D267): logika produk sebagai keadaan dan aksi dengan satu
  `step`, modul bawaan `Formal` yang mencoba habis setiap keadaan di
  dunia kecil (`Formal.verify`, seperti TLC), `hex verify` untuk halaman
  spec-nya, dan skill untuk alur dari file perubahan sampai kode.
  Terpisah dari milestone, tugas berawalan `FV`. Dua sketsa jalan dengan
  compiler waktu itu (sekarang `examples/formal/`), dan spec Quint proyek contoh-mail sudah
  dipindahkan ke Hex dengan hasil yang sama; keputusannya dijawab (FV1,
  dan D267 (k) sampai (o)); FV2 sampai FV7 selesai: `Formal.verify`,
  pembacanya (`replay`, `table`, `diagram`, `page`, `paths`), dua
  contoh di `examples/formal/`, dan fungsi `verify...` yang dijalankan
  `hex test` sebagai pemeriksaan model; FV10: `@noWildcard` pada
  variant, supaya `switch` atasnya menyebut setiap konstruktor.
  FV13 dan FV14: `hex verify` menulis halaman spec tiap pemeriksaan
  model (`--json` untuk program), dan jejak menunjukkan apa yang
  diubah tiap langkah. F6 (FV22, FV23, FV25 sampai FV27, FV29): `hex
  verify --play` melayani pemain yang bisa diklik untuk tiap model,
  dengan `step` yang asli, tabel dan diagram yang ikut, pelanggaran
  yang bisa diputar, beberapa tampilan status untuk reducer akar
  (`~views`), dan tata letak dengan bilah samping, dasbor dan tab.
  FV15: `Formal.sample`, jalan acak dengan benih tetap untuk model yang
  terlalu besar. FV17: satu skill `hex-formal` dengan rujukannya di
  `skills/hex-formal/reference.md`. FV18 sampai FV20a: langkah `change`,
  `apply`, `counterexample` dan `model` skill itu, masing-masing diuji
  agen. FV20b: `Formal.follow`, gerbang yang
  memutar urutan model lewat sistem asli (handler dan database) dan
  mengirim juga aksi yang ditolak model. FV20c dan FV20d: contoh
  `order` tersambung ke route dan SQLite dengan gerbang itu, dan
  langkah `wire` ditulis. FV20e: `hex test` menolak file biasa yang
  menyebut item `pub` file test; langkah `wire` diikuti agen baru sampai
  gerbangnya pada model `Ticket`, jadi FV20 selesai (2026-12-09).
  FV8: modul inti `Values` (`@deriving(Values)`, semua nilai kecil
  sebuah tipe) dan `Formal.values` untuk daftar aksi sebuah model,
  ditulis sebagai derive dalam Hex di atas F1 M7. FV16 (skala), dari
  angka model contoh-mail: aturan yang selesai tidak dibaca lagi
  (kira-kira dua kali lebih cepat), `~symmetry` di `Formal.verify`
  untuk id yang bisa ditukar (6,8 kali lebih sedikit keadaan di model
  itu, jejak tetap jalan `step`), dan modul inti `Symmetry` dengan
  `Formal.symmetric` yang membuat kuncinya dari nilai id; tingkat
  yang lebar diperiksa di 4 task dengan laporan yang sama persis (1,2
  sampai 1,6 kali lebih cepat, dibatasi hitungan referensi closure yang
  dipakai bersama); sidik jari ditunda. FV16 selesai (2026-12-09).
  FV13b dan FV14 (2026-12-10): doc comment di atas konstruktor
  variant (parser, `hex fmt`, hover, `hex doc`), `c.doc` di derive,
  modul inti `Doc` (`@deriving(Doc)`, `Doc.of`), dan `~statusDoc`,
  `~actionDoc`, `~errorDoc` di `Formal.verify`, yang artinya tampil
  di halaman spec, `--json` dan pemain.
- Desain Hex yang diperiksa `Formal` (`docs/plan-model.md`, disetujui
  2026-12-12; D342): protokol runtime, server dan replikasi ditulis
  sebagai model kecil dalam Hex di `models/`, dijalankan `cargo test`.
  Terpisah dari milestone, tugas berawalan `MD`. Sketsa pertamanya,
  kunci sel `Shared` (D321), menemukan wakeup yang hilang saat waiter
  yang dibangunkan dibatalkan bersamaan (MD2, MD3); model replikasi
  Turso (MD4) ditulis sebelum T432.
- Modul bawaan `Markdown` (D192): CommonMark + GFM lewat `pulldown-cmark`,
  dengan tipe `Markdown.t` dan `Markdown.toHtml` ke `Html.t`; spec-nya
  di stdlib §6 (DOC2). Dimajukan ke rencana dokumentasi (DOC2–DOC4,
  D210); bukan tugas milestone.

WebSocket, select, dyn dan associated types, stack yang disalin, mode
embedded.
