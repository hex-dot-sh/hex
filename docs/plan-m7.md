# Rencana M7: deriving buatan pengguna

**Status: disetujui Damaera, 2026-12-04,** sesudah M6 selesai. Ditulis
2026-12-02 atas permintaan Damaera, yang menyadari hari itu bahwa
`docs/plan-m8.md` sudah ada sebagai draf sedangkan M7 belum pernah punya
rencana; M6 masih berjalan saat itu. Cakupan, urutan, letak terhadap v0.1 dan penerimaannya
dijawab Damaera hari itu juga (D311), dan replikasi di atas Turso
dimasukkan ke sini (D312), lalu penerbitan dukungan editor (D314, fase
F7b). WASM dan playground tidak (D313). Yang belum dijawab adalah
bentuk tiap bagian: itu pekerjaan fase F0 dan tugas pertama F4 dan F7,
dan jawabannya bisa mengubah tugas sesudahnya.

**Ditambah 2026-12-04 (D322),** sesudah M6 diterima dan sebelum M7
dimulai: tujuh usulan dari temuan dogfooding dan penerimaan M6, sebagai
keputusan terbuka (D323–D327) dengan tugas T443–T450, dan tiga perbaikan
cara kerja di T401, T410, T413 dan T450. Kalau sebuah keputusan dijawab
"tidak", tugasnya dibuang.

**Ditambah lagi 2026-12-04, sesudah cek akhir M6:** fase F7c (T451–T457),
percepatan dari pengukuran CPU dan memori hari itu: build debug paralel,
alokasi dan pembuangan array record, `String.length`, dan CPU per
request HTTP serta per query Postgres.

Nomor tugas T401–T457, tetap saat disetujui: M6 berakhir di T263 dan
draf M8 memakai T301–T322, jadi tidak ada yang bertabrakan. Seperti di
M6, nomor tidak
diubah saat rencana ditambah, jadi urutannya mengikuti fase, bukan
nomor: T437–T442 ada di F7b, sebelum penutup (T435, T436),
T443–T450 (D322) tersebar di F0, F2, F4, F6b dan F8, dan T451–T457 ada
di F7c. Jumlahnya 57.

Gagasannya: derive menjadi kode Hex biasa. Sampai M6, setiap
`@deriving(...)` adalah kode Rust di dalam compiler. Di M7 pengguna dan
pustaka bisa menulis derive sendiri, yang membaca bentuk sebuah tipe saat
compile dan menghasilkan `impl` trait, tanpa makro. Buktinya adalah
`@deriving(Json)` yang ditulis ulang dalam Hex dengan kecepatan yang
sama, lalu dua pustaka yang tidak mungkin tanpa itu: `Validate` dan
`Env.load`. Di sampingnya M7 membawa empat hal yang sudah dijanjikan ke
sini atau dipilih masuk di D311 dan D312: kontrak route dengan klien
bertipe dan generator OpenAPI dan TypeScript, pustaka test tingkat
halaman, dua perubahan kecil pada konstruktor, dan replikasi di atas
Turso. Yang terakhir masuk adalah penerbitan dukungan editor (D314).

Sumber:

- `CLAUDE.md` dan `docs/roadmap.md` (M7);
- reference §7 (variants), §8 (Deriving, "Custom deriving") dan §14;
  stdlib §4 (`Env`), §5 (typed routes), §6 (Databases) dan §7 (testing);
- D112 dan D150 (deriving buatan pengguna dan lima syarat lapisan
  refleksi), D151, D152, D171, D177 dan D178 (nama derive, beberapa
  derive, atribut pendek), D207 (`Json.Codec`);
- D154 (`Validate`, terbuka) dan D156 (`Env.load`, terbuka);
- D109 dan D143 (route tanpa kontrak di M6; kontrak ke M7);
- D188 (pustaka test tingkat halaman);
- D260 (C) dan D276 (C) (perubahan pada konstruktor);
- D137 dan D140 (`Query` di compiler; pindah ke pustaka ditinjau di M7);
- D198, D201 dan D202 (`hex/turso` dan catatan T246 untuk replikasi);
- D311 (cakupan M7), D312 (replikasi di M7), D313 (tanpa playground)
  dan D314 (dukungan editor diterbitkan);
- D53 (`hex lsp`), `editors/vscode/` dan `site/web/content/install.md`;
- D322 (tambahan sebelum M7 dimulai) dan D323–D327; D23 (string satu
  baris) dan D71 (`impl` bersyarat); temuan dogfooding di
  `docs/plan-web.md` (WEB7, WEB9, WEB11, WEB12) dan `docs/plan-docs.md`
  (DOC4, DOC8, DOC11, DOC12), dan catatan T186;
- `docs/plan-m6.md` (T172, T179, T236, "Belum di M6") dan
  `docs/plan-m8.md` (T305a, "Urutan dan ketergantungan");
- untuk F7c: `docs/bench/m6.md` ("Cek akhir fase M6", "Angka akhir
  M6"), D132 dan D280 (array record, T229, T230), F5b di
  `docs/plan-m6.md`, dan target di overview ("Benchmarks and targets").

## Titik awal (perkiraan, saat M6 selesai)

Bagian ini ditulis sebelum M6 selesai. Isinya diperiksa ulang saat
rencana disetujui.

- **Derive:** enam derive bawaan, semuanya kode Rust di `hex-types`.
  `Http.Route` dan `Query.Table` ditulis di atas lapisan refleksi
  internal (`reflect.rs`, `reflect/route.rs`, `query/table.rs`,
  `check/reflect.rs`, dan `lower/reflect.rs` di `hex-codegen`), yang
  memenuhi lima syarat D150 poin 5. `Json`, `Sql`, `Flag` dan `From`
  belum di lapisan itu (`check/json.rs`, `check/sql.rs`,
  `check/flags.rs`).
- **Nama derive:** `@deriving(Json)` menunjuk definisi hasil resolve
  (D151, T236), atribut boleh pendek di tipe yang punya derive-nya
  (`@key`, D177), dan beberapa derive pada satu tipe punya aturannya
  (D152). Tetapi daftar derive tertutup: `enum Derive` di `resolve.rs`,
  dan tidak ada sintaks untuk mendeklarasikan derive (D171 poin 2).
- **Lapisan refleksi:** bentuk tipe sebagai data polos (`Shape`), skema
  atribut (`AttrSchema`), laporan di tempat bentuk (`At`, `Report`),
  hasil berupa `impl` trait (`Derived`), dan kemampuan tingkat 2–4
  terpisah (`Compute`, `NewTypes`, `ReadLambdas`). Semuanya API Rust di
  dalam compiler; tidak ada yang terlihat dari kode Hex.
- **Yang belum terbukti** (D150): `impl` untuk variabel tipe polos (`for
  'a`), dan constraint atas tipe field (`fields<'a>: Encode`).
- **Validasi dan konfigurasi:** validasi ditulis tangan sebagai fungsi
  biasa dan tipe `opaque`. `Env` punya `get`, `cwd` dan `withVars`.
- **Route:** `@deriving(Http.Route)` dengan `Http.routes`, `Http.href`
  dan `Htmx.request` (T172, T210); body dibaca dengan
  `Http.Request.jsonAs` dan `formData` (T215). Tidak ada tipe jawaban
  per route, klien bertipe, atau generator.
- **Test web:** `Http.test`, `Http.withMock` dan `Test.golden`. Tidak
  ada cara mencari elemen di halaman hasil selain membandingkan teks.
  Body jawaban halaman masih berupa pohon (`Body.Html(Html.t)`).
- **Konstruktor:** unik per modul (D276), dan konstruktor yang
  record-nya semua opsional ditulis `Search({q: ?None})` (D260).
- **Turso:** `hex/turso` dengan MVCC dan `BEGIN CONCURRENT` (T247),
  crate `turso` 0.8.4 tanpa fitur, satu program per file (D202). Tidak
  ada replikasi.
- **Editor:** `hex lsp` ada di dalam `hex` (D53, T114–T115).
  `editors/vscode/` berisi ekstensi versi 0.0.1: grammar TextMate 121
  baris, konfigurasi bahasa, dan klien LSP 63 baris, dipasang dengan
  symlink. Tidak dikemas, tidak diterbitkan, tanpa test, dan README-nya
  berbahasa Indonesia. Tidak ada grammar tree-sitter. Hex belum
  dirilis: `/install` meminta checkout repo dan `scripts/install.sh`.

### Yang berubah sejak janji M7 dibuat

- **Lapisan refleksi sudah jadi dan lebih jauh dari rencana** (T172,
  T179, T180): tingkat 2–4 sudah dipakai derive bawaan, jadi M7 membuka
  tingkat 1 di atas lapisan yang sudah menanggung keempatnya.
- **Derive `Json` sudah memberi trait** (`Json.Codec`, D207), jadi arah
  "hasil derive adalah `impl` trait" sudah berlaku untuk derive lama
  yang paling banyak dipakai.
- **Island WASM dibatalkan** (D133). Pemakai kontrak route tinggal
  layanan Hex yang memanggil layanan Hex lain, dan generator untuk
  klien di luar Hex (D143).
- **Dokumentasi punya rencananya sendiri:** situs dokumentasi dan hex.sh
  selesai (`docs/plan-docs.md`, `docs/plan-web.md`), dan pelajaran serta
  panduan ada di `docs/plan-learn.md`. M7 menulis spec dan doc comment;
  halaman Learn untuk fitur M7 adalah tugas rencana itu.
- **M8 sudah punya draf** dan menunggu M7 dalam dua hal: T305a mengikuti
  kosakata pustaka test halaman, dan M8 baru mulai sesudah M7.
- **Replikasi di atas Turso pindah ke sini** (D312). Semula dicatat
  "diarahkan ke M8", tanpa memeriksa isi draf M8.
- **Yang masih berjalan di M6** saat ini ditulis: T190 (dependency git),
  sisa fase performa F5b (T249, T251–T253, T255, T256, T259), T185 dan
  T186. T255 (`@deriving(Json)` tanpa kerja per field yang sia-sia)
  menentukan angka pembanding untuk T413.

## Kapan M7 selesai

M7 selesai kalau:

- **deriving buatan pengguna (D112, D150):**
  - derive ditulis sebagai kode Hex, di paket sendiri atau di pustaka,
    dan dipakai dengan `@deriving(Nama)` seperti derive bawaan;
  - kode derive dicek sekali di tempat ia ditulis, dan error untuk tipe
    yang memakainya menunjuk field, konstruktor atau atributnya;
  - hasilnya secepat kode tulisan tangan: `@deriving(Json)` ditulis
    ulang dalam Hex dengan angka benchmark yang sama (T413);
  - reference §8 dan §14 menjelaskannya sebagai bagian v0.1 (D311 (c));
- **`Validate` dan `Env.load` (D154, D156):** pustaka `hex/validate`
  yang seluruhnya ditulis dalam Hex di atas deriving, tanpa pengetahuan
  validasi di compiler, dan konfigurasi bertipe dari environment;
- **kontrak route (D143):** tipe body dan jawaban per route, terpisah
  dari route tetapi tetap dicek compiler, klien bertipe antar-layanan
  Hex, dan `hex api openapi` serta `hex api ts`;
- **test tingkat halaman (D188):** buka halaman, klik, isi form, ikuti
  redirect dan aksi htmx di dalam proses, tanpa browser;
- **konstruktor (D331; D260, D276 (C)):** record yang semua field-nya
  opsional boleh ditulis `{}` di tempat ia diharapkan (`Search({})`),
  dan konstruktor bernama
  sama dikenali dari tipe yang diharapkan, keduanya menurut rincian yang
  diputuskan di T404;
- **replikasi di atas Turso (D312):** satu penulis dan beberapa replica
  baca, setiap node membaca dari file lokalnya, menurut bentuk yang
  diputuskan di T431 (D334: fase F7 lanjut, tidak berhenti di
  keputusannya);
- **dukungan editor (D314):** ekstensi VS Code terbit di Marketplace dan
  Open VSX dengan grammar yang dijaga test; grammar tree-sitter dengan
  `hex lsp` terpasang di Zed, Neovim dan Helix; dan pengajuan ke
  Linguist disiapkan, dengan syaratnya tercatat. Penerbitan dan
  pengajuannya tidak lagi menahan M7 (D385): REL21 di
  `docs/plan-release.md`;
- **tambahan D322,** masing-masing menurut jawaban keputusannya:
  `Http.json` menerima array dan tipe bawaan lain (D323), `Html.t` bisa
  dibaca dari luar stdlib (D324), template string boleh beberapa baris
  (D325), isi file bisa masuk saat compile (D326), `hex new` membuat
  paket yang langsung lolos `hex build` dan `hex test` (D327), dan pesan
  error di sekitar `open` menyebut dari mana sebuah nama datang;
- **performa (F7c):** build debug 100.000 baris dalam 1,5× Go (T451);
  alokasi dan pembuangan array record lebih murah dengan angka sebelum
  dan sesudah di `docs/bench/m7.md` (T452, T453), dan record datar
  diputuskan ulang dengan angka itu (T454); `String.length` tanpa
  memindai (T455); dan CPU per request HTTP serta per query Postgres
  diprofilkan dan diturunkan menurut targetnya (T456, T457), atau
  sebabnya dicatat kalau tidak tercapai;
- **waktu compile:** `hex build` untuk `examples/m6/` dan `site/web`
  tidak lebih lambat dari sebelum derive pindah ke Hex, di luar batas
  yang dicatat di `docs/bench/m7.md` (T410, T413);
- **penerimaan:**
  - `examples/m7/` jalan persis seperti ditulis (T436), dengan kedua
    backend, di macOS dan Linux;
  - penerimaan M1–M6 tetap lolos, dan penjaga regresi (T81) tidak
    menemukan regresi.

## Cara kerja

Sama dengan M6, ditambah:

- **Spec dulu, karena M7 sebelum v0.1** (D311 (c)). Tidak ada kode fitur
  sebelum T405 disetujui. Kalimat "after v0.1" di reference §8 dan §14
  diganti di tugas itu.
- **Keputusan sebelum bentuk.** D150 memutuskan arah, bukan sintaks;
  D154 dan D156 masih usulan; kontrak route, API test halaman dan bentuk
  replikasi belum punya entri. Setiap fase dimulai dari keputusannya
  (pertanyaan, opsi, usulan, lalu ditanyakan), bukan dari tebakan.
- **Pustaka di Hex, bukan di compiler.** `Validate`, pustaka test
  halaman dan klien bertipe ditulis dalam Hex. Kalau salah satunya butuh
  aturan khusus di checker atau codegen, itu tanda lapisan deriving
  kurang, dan dicatat sebagai keputusan, bukan ditambal.
- **Bukti dengan angka.** Derive yang pindah dari Rust ke Hex dibanding
  A/B pada benchmark yang ada (`bench/json`, `bench/db`) dan
  `bench/check.sh --stats-only`. Derive yang tidak mencapai angka lamanya
  tidak dipindah, dan sebabnya dicatat.
- **Satu tugas compiler per kali.** F1, F2 dan F6 menyentuh `hex-types`
  dan dikerjakan berurutan. F4 menyentuh `lib/`, kecuali T421, yang
  menambah satu nama di `hex-types` dan tempat panggilan di
  `hex-codegen` (D333 (a), (i)); F7 hanya `hex-runtime` dan
  `lib/hex/Turso.hex`.
- **Tanpa dependency besar baru.** Replikasi tidak menyalakan fitur
  `sync` crate `turso` (tokio, hyper), kecuali T431 memutuskan lain dan
  itu ditanyakan. T431 tidak memutuskan lain (D334 (k)): `turso_core`
  dan `turso_sync_engine`, yang sudah ada di `Cargo.lock` sebagai
  dependency `turso`, menjadi dependency langsung pada versi yang sama.

## Keputusan

Sudah diputuskan (lihat `docs/decisions.md`):

| Keputusan | Isi | Tugas |
| --- | --- | --- |
| D311 | Cakupan M7: deriving tingkat 1, `Validate` dan `Env.load`, kontrak route, pustaka test halaman, perubahan konstruktor (D260 (C), D276 (C)); deriving dulu dengan test halaman sejajar; M7 sebelum v0.1; `examples/m7/` baru | semua |
| D312 | Replikasi di atas Turso adalah fase di M7, bukan M8 | F7 |
| D313 | Tidak ada playground dulu, dan tidak ada pekerjaan WASM untuknya | tidak ada |
| D314 | Dukungan editor diterbitkan sebagai fase di M7: ekstensi VS Code ke Marketplace dan Open VSX, grammar tree-sitter untuk Zed, Neovim dan Helix, dan Linguist; terbit begitu siap, tidak menunggu rilis publik. `hex lsp` tetap bagian `hex` | F7b |
| D112, D150 | Deriving buatan pengguna: kode Hex yang membaca bentuk tipe saat compile; hasilnya `impl` trait; tetap opt-in; operasi dasar berupa intrinsik yang sedikit; M7 membuka tingkat 1, dengan `@deriving(Json)` ditulis ulang dalam Hex sebagai bukti; tingkat 2–4 diputuskan sendiri-sendiri sesudahnya | F1, F2 |
| D151, D152, D171 | Derive dinamai dengan nama yang di-resolve; aturan beberapa derive pada satu tipe; bentuk error untuk nama yang bukan derive | T406, T409 |
| D177, D178 | Atribut derive boleh pendek (`@key`) di tipe yang punya derive-nya; nama dekorator bahasa dilindungi, dan derive buatan pengguna mendapat cek yang sama di deklarasinya | T409 |
| D207 | Trait `Json.Codec` dari `@deriving(Json)`, `jsonAs` dan `Http.json` | T413, T426 |
| D109, D143 | Route tanpa kontrak di M6. Kontrak di M7, dirancang bersama generator OpenAPI dan TypeScript dan lapisan refleksi; syaratnya: route tetap terpisah dari kontrak, tetapi tetap aman | F5 |
| D188 | Pustaka test web tingkat (1), mirip test Phoenix: satu nilai sesi yang dialirkan dengan `->`; aksi htmx membaca atributnya dan memanggil `Http.test`. Menyetir browser tidak dibuat. Kosakata bersama dengan `Ui`: D333 (j) | F4 |
| D260, D276 | Konstruktor tanpa record untuk record yang semua field-nya opsional (C), dan konstruktor dikenali dari tipe yang diharapkan (C): dicatat untuk M7, masuk lewat D311 | T404, T429, T430 |
| D137, D140 | Penerjemah `Query` tetap di compiler; pindah ke `hex/query` dan dialek dari pustaka ditinjau di M7 | T415 |
| D322 | Tujuh usulan dari temuan dogfooding dan penerimaan M6 masuk draf sebagai keputusan terbuka, dengan tiga perbaikan cara kerja (2026-12-04) | T443–T450; T401, T404, T410, T413, T430 |
| D23, D71 | Baris baru mentah dilarang di string dan template string, "bisa dilonggarkan nanti"; `impl` bersyarat (`impl Show for box<'a> where 'a: Show`) | T446; T444 |
| D132, D280 | Array record: benchmark di suite (T229); tidak dibuat datar, dan yang dikejar biaya per akses (T248, T258, T259) | T452–T454 |
| D198, D201, D202 | `hex/turso`; bentuk replikasi yang dituju (cara LiteFS, pustaka dipakai langsung di tiap node) dan catatan T246: io bisa diganti, log logis `.db-log` di mode MVCC, CDC, `turso::sync` butuh server di luar crates.io; satu program per file | F7 |

Masih terbuka atau belum ditulis. Nomor entri baru diberikan saat
ditulis, dari `docs/decisions.md` saat itu:

| Keputusan | Status | Yang menunggu |
| --- | --- | --- |
| D154 | diputuskan, 2026-12-04 | `Validate`: `@nested` terang, `Http.Request.formAs`, 422 tetap di aplikasi (T402; T416, T419) |
| D156 | diputuskan, 2026-12-04 | `Env.all` dan `Env.load`: variabel kosong tidak ada, mode teks lewat nilai `Json` khusus, error baca yang pertama saja (T402; T417, T418) |
| D329 (bentuk deriving) | diputuskan, 2026-12-04 | `derive X for record where 'field: X`, intrinsik `Fields` dan `Constructors`, atribut sebagai fungsi, fungsi bernama dihapus, generator OpenAPI dalam Hex (T401; T406–T413, T427) |
| D330 (bentuk kontrak route) | diputuskan, 2026-12-04 | tabel bertipe dengan `@deriving(Http.Contract)`, `handlers` dan `client`, jawaban `result` (200 dan 422), `Http.Schema`, `hex api` (T403; T425–T428) |
| D331 (rincian konstruktor) | diputuskan, 2026-12-04 | `{}` sebagai record yang semua field-nya opsional, konstruktor dari tipe yang diharapkan juga yang tidak terlihat, `open` lawan nama lokal, `Html.Css` dibiarkan (T404; T429, T430) |
| D333 (API test halaman) | diputuskan, 2026-12-04 | modul test `PageTest`; sesi sebagai nilai (`visit`, `goto`); pemeriksaan mengembalikan `unit`; pencarian `Role`, `Any`, `Label`, `Text` dan `Css` bertipe; halaman dibaca dari `Html.t`; cookie, redirect dan CSRF seperti browser; pemicu, swap dan header htmx 4; baris kegagalan dari compiler; kosakata bersama `Ui` (T420; T445, T421–T424, dan T305a di M8) |
| D334 (bentuk replikasi) | diputuskan, 2026-12-05 | log logis MVCC yang ditangkap di io penulis dan diterapkan replica lewat `turso_sync_engine`; driver ke `turso_core` (mengubah D198 P2); `~replication` dengan `Turso.Writer` dan `Turso.Replica`; token wajib, TLS kalau diminta; salinan awal otomatis; tulis di replica ditolak; `Turso.position` dan `waitFor`; asinkron; ganti penulis lewat nyala ulang (T431; T432–T434) |
| tinjauan D137 | belum ditulis | `Query` ke pustaka: tetap, atau dijadwalkan (T415) |
| D323 | diputuskan (a), 2026-12-04 | `Json.Codec` untuk `array`, `option`, `Map` dan tipe dasar; daftar tipenya (T443, lalu T444) |
| D324 | diputuskan (a), 2026-12-04 | cara membaca `Html.t` dari luar stdlib; bentuknya `Html.nodes` dan `Html.Node.t` (D333 (e)) (T443, T420, lalu T445) |
| D325 | diputuskan (a), 2026-12-04 | template string beberapa baris, mengubah D23 (T443, lalu T446) |
| D326 | diputuskan (a), 2026-12-04 | isi file saat compile: nama, modul, satu file atau folder (T443, lalu T447) |
| D327 | diputuskan (c), 2026-12-04 | `hex new` dan `hex init`: isi paket baru dan templatnya (T443, lalu T448) |
| D335 (rincian F1) | diputuskan, 2026-12-05 | `derive` kata kunci; field `?` sama dengan field `option<...>` di mana pun (derive, `Fields.list` dengan `~optional=`, JSON tanpa `null`); `Type.t` dan `Type.make()` di modul inti `Type`; `self.name`; `tryBuild` memberi `result<self, 'e>` (T406–T409, T413) |
| D338 (rincian `Validate`) | diputuskan, 2026-12-11 | argumen berlabel di atribut (T458), `@with` pada tipe lewat lambda, `@pattern` teks, panjang string dalam karakter, `path` dengan nama field Hex (T416) |
| D341 (`formAs`) | diputuskan, 2026-12-11 | teks kosong berarti tidak ada, seperti `Env.load`; nama berulang memakai yang pertama (T419) |
| letak grammar tree-sitter | diputuskan, 2026-12-05 | di repo ini (`editors/tree-sitter-hex/`), `src/parser.c` di-commit (ABI 14), `tree-sitter-cli` 0.25.10 sebagai devDependency di folder itu (T440; T441) |
| nama penerbit ekstensi | belum ditulis | publisher di Marketplace dan Open VSX, lisensi dan ikon (T439) |

## Arsitektur M7

```
hex-syntax
  derive    deklarasi derive (sintaks dari T401), parser, fmt
  lexer     template string beberapa baris (D325)
hex-types
  resolve   derive buatan pengguna di samping enam bawaan; nama yang
            di-resolve (D151), juga dari paket lain dan [modules]
  reflect   lapisan M6, kini juga dipakai kode Hex: bentuk tipe, skema
            atribut yang dideklarasikan derive, laporan, impl trait
  check     kode derive dicek sekali, tipe field abstrak di balik trait
            dari `where`; intrinsik field dan varian
  check     konstruktor tanpa record dan konstruktor dari tipe yang
            diharapkan (D260 (C), D276 (C))
  contract  kontrak route (T403): tipe body dan jawaban per route
hex-codegen
  lower     operasi per field dibuka saat generik dijadikan konkret,
            lalu di-inline (T200); kunci cache compile (D69)
  backend   fungsi dikompilasi Cranelift di beberapa thread (T451);
            pembuangan array per tipe elemen (T453)
hex-cli
  api       hex api openapi, hex api ts
  new       hex new, hex init (D327)
  build     isi file saat compile ikut kunci cache (D326)
hex-lsp     hover, definisi dan completion untuk derive dan atributnya
hex-runtime
  turso     driver di atas `turso_core`; replikasi: frame log logis
            dari penulis ke replica (D334)
  alloc     jalur cepat alokasi (T452); tanda ASCII string (T455)
lib/core
  Json      @deriving(Json) ditulis dalam Hex (T413); mode teks (D156);
            impl Codec untuk array dan tipe bawaan lain (D323)
lib/hex
  Validate  hex/validate, seluruhnya dalam Hex (D154)
  Env       all, load (D156)
  Http      kontrak dan klien bertipe (D143)
  PageTest  pustaka test halaman, modul test (D188, D333)
  Html      pandangan baca untuk `Html.t`: `Html.nodes` dan
            `Html.Node.t` (D324, D333)
  Turso     `~replication` (`Writer`, `Replica`) saat connect,
            `position`, `waitFor`, `replication` (D334)
  Flag, Sql derive lama, dipindah ke Hex atau tinggal (T414)
editors
  vscode    ekstensi yang dikemas dan diterbitkan; grammar TextMate
            yang dijaga test terhadap lexer (D314)
  tree-sitter-hex, zed   grammar tree-sitter dan konfigurasi editor
            (letaknya dari T440)
```

- **Derive adalah `impl` yang ditulis atas bentuk tipe.** Tipe field
  abstrak di dalam derive dan hanya dipakai lewat trait yang disebut di
  `where`, jadi derive dicek sekali. Saat generik dijadikan konkret,
  operasi atas field dibuka menjadi kode per field dan di-inline. Tidak
  ada refleksi saat jalan.
- **Tetap opt-in.** `impl` itu hanya ada untuk tipe yang menulis
  `@deriving(...)`. Field privat dan tipe `opaque` hanya terbaca atas
  izin pemilik tipe.
- **Atribut milik derive.** Derive mendeklarasikan skema atributnya
  (nama, tempat, tipe argumen), dan compiler mengeceknya sebelum kode
  derive melihat nilainya, seperti derive bawaan sekarang.
- **Kontrak di samping route.** Variant route tidak berubah dan tetap
  dipakai router, link dan htmx. Kontrak menambah tipe body dan jawaban
  untuk route yang punya klien; bentuknya diputuskan di T403.
- **Test halaman bekerja pada halaman, bukan pada browser.** Satu nilai
  sesi memegang halaman terakhir dan cookie, dan setiap aksi berakhir
  sebagai panggilan `Http.test`.
- **Replikasi di bawah `Turso`.** Kode aplikasi tetap memakai `Sql` dan
  `Query` seperti biasa; yang berbeda hanya cara database dibuka.

## Tugas

### F0. Keputusan dan spec

Fase ini dikerjakan pertama, dan tidak menulis kode fitur. T401 dan T404
boleh memakai percobaan kecil di compiler yang dibuang lagi, seperti
T246.

- [x] **T401: Bentuk deriving buatan pengguna** (rincian D150), dicatat
  sebagai keputusan dan ditanyakan:
  - sintaks deklarasi derive (sketsa D150: `derive Encode for 'a where
    'a: Record, fields<'a>: Encode = {...}`), dan padanannya untuk
    varian;
  - intrinsik: membaca field (`Fields.map`, `Fields.fold`), membangun
    nilai dari fungsi per field (juga yang bisa gagal, untuk decode),
    konstruktor mana dan payload-nya, membangun dari nama konstruktor;
  - atribut buatan pengguna: cara skema dideklarasikan, argumen yang
    menyebut tipe, nilai dan fungsi, dan tiga tuntutan D154: syarat
    trait per atribut, field yang boleh tidak memenuhi trait-nya
    (dilewati, bukan error), dan jalur field;
  - visibilitas: field privat dan tipe `opaque`; derive `pub` dari
    paket lain, lewat `hex.toml` dan `[modules]`;
  - apa yang terjadi kalau dua derive memberi `impl` trait yang sama,
    dan `impl` tangan di samping derive (D152).

  Dimulai dengan percobaan untuk dua hal yang D150 catat belum terbukti:
  `impl` untuk variabel tipe polos, dan constraint atas tipe field.
  Kalau salah satunya tidak bisa dicek sekali di tempat derive ditulis,
  arah (a) D150 ditinjau lagi sebelum tugas lain dimulai. Percobaan itu
  juga mencoba `impl` atas tipe bawaan dari modul trait-nya (`impl Codec
  for array<'a> where 'a: Codec`, D323).

  **Tiga klien sebelum diputuskan (D322):** bentuk yang diusulkan
  ditulis dulu di atas kertas untuk tiga derive, bukan satu: `Json`
  (T413), `Validate` (T416) dan skema OpenAPI dari sebuah tipe (T427).
  Yang tidak bisa ditulis salah satunya di tingkat 1 dicatat di entri
  keputusannya, dengan pilihan: intrinsik ditambah, atau klien itu
  tinggal di compiler.

  Catatan hasil (2026-12-04), keputusannya D329:
  - **Percobaan** (di luar repo, `hex` hasil build hari itu, tanpa
    mengubah compiler). Kedua hal yang D150 catat belum terbukti ternyata
    sudah jalan: `impl Describe for 'a where 'a: Named` diterima dan
    badannya dicek sekali, dan langkah per field yang ditulis sebagai
    fungsi generik dengan `'f` abstrak (juga closure lokal yang menangkap
    variabel, dan arah baca) dicek sekali dengan error pemakai di
    field-nya. `impl Codec` atas `int`, `array<'a>`, `option<'a>` dan
    `Map.t<string, 'a>` dari modul trait-nya jalan, juga bersarang
    (D323). Arah (a) D150 tidak perlu ditinjau lagi.
  - **Angka** (record 9 field dengan array, record bersarang, varian
    berpayload dan `option`; tulisan tangan lawan bentuk hasil bukaan
    lewat trait; CPU pengguna, 15 kali bergantian, load mesin 33):

    | | alokasi | `inc`/`dec` | LLVM | Cranelift |
    | --- | --- | --- | --- | --- |
    | encode | sama | sama | 214 lawan 212 ms | 82 lawan 85 ms |
    | decode | sama | +1 per elemen array | 306 lawan 307 ms | 239 lawan 242 ms |

    Lawan `@deriving(Json)` bawaan (encode): keluaran sama byte demi
    byte, alokasi sama di LLVM dan 2.000 dari 127.685 lebih sedikit di
    Cranelift, waktu 208 lawan 223 ms dan 89 lawan 92 ms. Decode ke
    `Json.t` asli tidak bisa dicoba dari luar `Json.hex`: itu A/B T413.
  - **Yang belum ditelusuri:** `inc`/`dec` tambahan di decode datang dari
    `impl Codec for array<'a>` yang generik, bukan dari trait (panggilan
    trait pada tipe konkret dan atas parameter tipe sama dengan tulisan
    tangan). Masuk T410 dan T444.
  - **Diputuskan (Damaera, D329):** `derive X for record where 'field: X`
    dan `for variant`; intrinsik `Fields.map`, `fold`, `build`,
    `tryBuild` dan `list`, `Constructors.match`, `find` dan `list`,
    dengan `~optional=` untuk field opsional dan saksi tipe `f.type`;
    atribut adalah fungsi di blok derive (`@attribute(Field)`), dibaca
    `f.attrs.min`, dan atribut derive lain yang `pub` dibaca
    `f.attrs.Json.key` (D152 poin 5 dilonggarkan); derive ditulis di
    modul trait-nya; `@deriving` adalah izin membaca field, juga untuk
    `opaque`.
  - **Berbeda dari usulan:** fungsi bernama dihapus (`toJson`,
    `userToJson`), diganti `Json.toJson(user)` dan `Json.fromJson(json)`
    beranotasi, jadi T413 mengubah 43 pemakaian dan test `Json`; dan
    generator OpenAPI ditulis dalam Hex, bukan di compiler (T427).
  - **Tiga klien:** `Json` dan `Validate` bisa ditulis; skema OpenAPI
    bisa sesudah tiga tambahan di atas (`list`, `f.type`, membaca atribut
    derive lain). Risiko yang dicatat: `@Json.case` menjadi panggilan
    murni atas literal, dihitung sekali di `--release` tetapi tiap
    panggilan di build debug (diukur di T413). Alias `opaque` diperiksa
    terhadap perilaku `Json` sekarang di T407.
- [x] **T443: Tambahan D322 dijawab.** D323 (JSON untuk tipe bawaan),
  D324 (membaca `Html.t`, bersama T420), D325 (string beberapa baris),
  D326 (isi file saat compile) dan D327 (`hex new`) ditanyakan dalam
  satu kali, dengan usulan yang sudah tertulis. Yang dijawab "tidak"
  dibuang dari rencana ini bersama tugasnya (T444–T448) dan dipindah ke
  "Belum di M7". Tidak ada kode; D323 menunggu hasil percobaan T401.
  - **Dijawab (Damaera, 2026-12-04):** kelimanya sesuai usulan, jadi
    T444–T448 tetap. Yang masih terbuka: daftar akhir tipe D323 dan arti
    `option` di tingkat atas (percobaan T401), bentuk fungsi baca D324
    (bersama T420), serta nama, modul dan batas ukuran D326 (sebelum
    T447).
- [x] **T402: `Validate` dan `Env.load`** (D154, D156): kedua usulan
  dibaca ulang terhadap hasil T401, pertanyaan yang tersisa dijawab, dan
  statusnya diubah dari terbuka. Tidak ada kode.

  Catatan hasil (2026-12-04), dijawab Damaera:
  - **D154:** aturan adalah atribut D329 (fungsi di blok derive), dengan
    ejaan D151 dan D177 (`@min(0)`, `@Validate.min(0)`); trait-nya
    `Validate.Rules`. Pemeriksaan bersarang ditulis terang dengan
    `@nested`, jadi intrinsik "apakah tipe field punya trait" tidak
    dibuat. Form dibaca ke record dengan `Http.Request.formAs`. Jawaban
    422 tetap di aplikasi, atau lewat tipe error kontrak (D330).
  - **D156:** `let config: config = Env.load()?`; variabel kosong
    dianggap tidak ada; `Env.load` membaca `Env.withVars`. Mode teks
    adalah nilai `Json.t` khusus yang dibaca `impl Json.Codec` tipe dasar
    (D323), bukan argumen decoder.
  - **Berbeda dari usulan D156:** error baca hanya yang pertama (variabel
    hilang atau salah bentuk); semua error aturan `Validate` dilaporkan
    sesudahnya.
- [x] **T403: Bentuk kontrak route** (D143), dicatat sebagai keputusan
  dan ditanyakan: di mana kontrak ditulis (atribut di konstruktor route,
  tipe kedua di samping variant, atau fungsi handler bertipe), apa yang
  dicek compiler (handler mengembalikan tipe jawaban kontraknya; route
  dengan kontrak tanpa handler), bentuk klien dan error-nya, apakah ada
  tipe error per route, dan perintah serta keluaran `hex api openapi` dan
  `hex api ts`. Syarat D143 dipegang: route tetap terpisah dari kontrak.

  Catatan hasil (2026-12-04), keputusannya D330 (Damaera):
  - Kontrak adalah tipe record sebagai tabel, dengan derive bawaan
    `Http.Contract` dan `@routes(Routes.t)`: nama field adalah nama
    konstruktor route, tipe field jawabannya, dan tipe fungsi berarti
    body lalu jawaban. Derive menambah `handlers<'e>` dan `client` di
    samping tipe; handler yang hilang atau bertipe lain adalah error tipe
    biasa. Variant route tidak disentuh.
  - Route berkontrak ditulis di variant sendiri, atau cabang `switch`
    halamannya meneruskan dengan `Http.Contract.handle`.
  - Berbeda dari usulan: kontrak membawa tipe error. Tipe jawaban boleh
    `result<'a, 'e>`: `Ok` dikirim 200, `Error` 422, dan klien menerima
    `result` yang sama; error aplikasi tetap lewat `toResponse`.
    `Http.callError` adalah `Transport`, `Status` dan `Decode`.
  - Generator ditulis dalam Hex (D329): skema lewat `@deriving(Json,
    Http.Schema)` yang ditulis terang, dan `hex api openapi` serta `hex
    api ts` (`-p`, `-o`, `--contract`) mem-build dan menjalankan program.
- [x] **T404: Rincian perubahan konstruktor** (D260 (C), D276 (C)),
  dicatat sebagai keputusan dan ditanyakan:
  - konstruktor tanpa record: berlaku untuk record yang semua field-nya
    opsional saja; bentuknya di pattern (`| Search => ...`), dan
    hubungannya dengan konstruktor yang memang tanpa payload;
  - konstruktor dari tipe yang diharapkan: apa yang terjadi tanpa tipe
    yang diharapkan (error yang menyebut calonnya), aturan "unik per
    modul" yang digantikannya, pengaruhnya pada inferensi dan pesan
    `switch` yang tidak lengkap, dan apakah `Html.Css` (submodul per
    tipe, D276 (A)) disederhanakan atau dibiarkan;
  - konstruktor yang datang lewat `open` (D322 butir 3): apakah modul
    yang menulis `open Html.Css.Selector` boleh mendefinisikan `Small`
    sendiri, dan mana yang menang (WEB7); dan konstruktor modul lain
    tanpa awalan saat tipe yang di-`switch` sudah diketahui (DOC4).

  Catatan hasil (2026-12-04), keputusannya D331 (Damaera):
  - **Berbeda dari D260 (C):** tidak ada `Search` polos. `{}` adalah
    record di tempat yang mengharapkan record dengan semua field
    opsional: `Search({})`, `let o: opts = {}`, `render({})`. Di tempat
    lain `{}` tetap blok kosong. Di pattern tidak ada yang berubah:
    `Search({})` sudah cocok dengan payload apa pun (dicoba dengan `hex`
    hari itu). D260 (A) diubah; T429 mengikutinya.
  - Nama konstruktor unik per tipe, bukan per modul. Tanpa awalan, yang
    dipilih adalah konstruktor tipe yang diharapkan, juga kalau tidak
    terlihat (DOC4), di pattern dan di ekspresi; kalau tidak ada tipe,
    satu-satunya yang terlihat; nama kembar tanpa tipe adalah error yang
    menyebut calonnya.
  - Nama dari `open` bukan definisi modul: modul boleh punya `Small`
    sendiri, dan nama lokal menang tanpa tipe yang diharapkan (WEB7).
  - `Html.Css` dibiarkan: `{display: Flex, alignItems: Center}` jalan
    tanpa `open` karena tipe tiap field diketahui.
  - Keadaan compiler yang dibaca untuk ini: resolver memberi tiap
    pemakaian konstruktor satu definisi sebelum tipe dicek
    (`define_unique`, `use_path` di `resolve.rs`), dan petunjuk tipe
    checker (`hint`) dipakai literal record tetapi diabaikan konstruktor.
    Jadi T430 mengubah model resolver, bukan hanya checker.
- [x] **T405: Spec M7.** Spec diperbarui menurut T401–T404:
  - reference §8: "Custom deriving" ditulis sebagai bagian bahasa,
    menggantikan sketsa dan kalimat "comes after v0.1"; §14: baris
    "Custom deriving"; §7: dua aturan konstruktor;
  - stdlib: modul `Validate`, `Env.all` dan `Env.load` di §4, kontrak
    dan klien bertipe di §5, dan penanda tempat untuk pustaka test
    halaman di §7 (isinya ditulis di T420);
  - overview: `hex api`;
  - menurut jawaban T443: `Json.Codec` untuk tipe bawaan (reference §8,
    stdlib), pandangan baca `Html` (stdlib §5), template string
    beberapa baris (reference §2), isi file saat compile, dan `hex new`
    serta `hex init` di tabel perintah overview.

  Bagian replikasi di stdlib §6 ditulis di T431, sesudah percobaannya.
  Tidak ada kode di tugas ini; test korpus spec tetap lolos, dengan blok
  baru dilewati sampai tugasnya masing-masing.

  Catatan hasil (2026-12-04):
  - **Yang ditulis,** semuanya bertanda "not built yet" (D246):
    - reference §2 (template string beberapa baris, D325); §6
      (konstruktor di pattern dicari dari tipe nilai yang dicocokkan);
      §7 (`{}` sebagai record yang semua field-nya opsional, dan butir
      "Constructor names" dengan tiga langkahnya); §8 (baris trait
      `Validate.Rules`, `Http.Schema`, `Http.Contract`; tabel Deriving;
      `Json.Codec` untuk tipe bawaan; subbagian "Custom deriving"
      menggantikan sketsa: `derive ... for record`/`for variant`,
      `self` dan `'field`, tabel intrinsik, atribut dengan
      `@attribute(...)`, tempat derive, izin, error); §9 (`open` dan
      nama lokal); §13 (isi file saat build, D326); §14 (baris "Custom
      deriving");
    - stdlib §3 (`Fields`, `Constructors`); §4 (`Env.all`, `Env.load`);
      §5 (`Http.Request.formAs`, "Route contracts" dengan `hex api`,
      `Html.Css` dengan konstruktor pendek dan `{}`, pandangan baca
      `Html.t`, D324); §6 (baris `Json` dan `Validate`, "Validation");
      §7 (penanda tempat "Page tests");
    - overview: baris `hex new`/`hex init` (D327) dan `hex api`;
    - contoh lama yang memakai fungsi bernama (`User.toJson`,
      `Version.fromJson`) diubah ke `Json.toJson`/`Json.fromJson`.
  - **Yang sengaja tidak ditulis, karena belum diputuskan** (masuk
    tugasnya masing-masing; yang butuh keputusan dicatat di sana sebagai
    entri baru, mulai D333):
    - D329 (T406–T409): apakah `derive` kata kunci yang dicadangkan
      (§1 tidak diubah); nilai hasil `Fields.list` dan
      `Constructors.list`; tipe hasil `tryBuild`; apakah `list`
      menerima `~optional=`; modul `Type.t`; cara membaca nama tipe;
      alias `opaque`;
    - D323 (T444): arti `option` di tingkat atas, dan bentuk JSON
      `Map.t<string, 'a>`;
    - D330 (T425–T428): nama `handlers` dan `client` untuk tipe kontrak
      yang tidak bernama `t`; argumen route yang punya parameter dan
      body sekaligus; ke mana `hex api ts` menulis tanpa `-o`; apakah
      trait `Http.Contract` punya fungsi;
    - D154 (T416): tipe argumen `pattern`; cara nama field form
      dipetakan di `formAs`;
    - D156 (T418): tipe error `Env.load`;
    - D326: nama fungsi, modulnya dan batas ukuran; D327: nama yang
      tidak sah dan folder yang sudah ada; D324: nama fungsinya datang
      bersama T420;
    - pesan peralihan untuk ejaan lama (`User.toJson`) tidak masuk
      spec: itu urusan T413.
  - **Yang bertentangan dan cara spec menulisnya:**
    - contoh D154 `@validate.min(1)` pada `string` bukan error tipe
      (setiap tipe punya `Ord`), jadi contoh error tipe di spec adalah
      `@maxLength(1)` pada `int`;
    - "terlihat atau tidak" (D331) tidak membuka konstruktor tipe
      `opaque`: aturan privasi yang ada tetap berlaku;
    - pertanyaan terbuka stdlib §9 tentang dialek `Query` dibiarkan
      (T415 yang memutuskan).
  - **Test:** dua blok baru di reference §8 memakai `derive`, yang
    belum dikenal parser, jadi masuk tabel `SPECIAL` di
    `crates/hex-syntax/tests/corpus.rs` (`Mode::Skip`, sampai T406),
    menggantikan entri sketsa lama. Lolos: `hex-syntax --test corpus`,
    `hex-cli` `formatting_twice_changes_nothing` dan `textmate`,
    `hex-types --test query example_checks`, dan test yang membaca
    file spec: `hex-cli --test docs_site`, `--test markdown_html` dan
    `e2e markdown_reads_the_spec_files`. `cargo test` penuh tidak
    dijalankan (tugas dokumen; checkout dipakai sesi lain yang
    berkasnya setengah jadi).

### F1. Deriving buatan pengguna (tingkat 1)

Satu per satu: semuanya menyentuh `hex-types`.

- [x] **T406: Deklarasi derive.** Sintaks dari T401 di lexer, parser,
  AST dan `hex fmt`; resolver mengenal derive buatan pengguna di samping
  `enum Derive`, dan `@deriving(Nama)` menemukannya lewat nama yang
  di-resolve (D151), juga dari paket lain dan lewat `[modules]`. Pesan
  D171 poin 3 diperbarui (saran "derive buatan pengguna datang di M7"
  hilang). Grammar editor ikut mengenal sintaks itu (T438, T440). Test:
  snapshot parser dan formatter, snapshot error (nama
  yang bukan derive, derive privat dari modul lain), dan test paket
  dengan derive dari dependency.

  Catatan hasil (2026-12-05):
  - **Keputusan dulu:** yang tidak dijawab spec ditanyakan sebagai D335
    dan dijawab Damaera hari itu: `derive` kata kunci yang dicadangkan
    (reference §1); field `?` dan field `option<...>` sama di mana pun
    (derive, `Fields.list` dengan `~optional=`, JSON tanpa `null`, yang
    terakhir di T413); `Type.t` dan `Type.make()` di modul inti `Type`;
    `self.name`; `tryBuild` memberi `result<self, 'e>`. Spec §8 dan
    stdlib §3 diubah (commit `179d0a6`).
  - **Sintaks:** token `derive`; `ItemKind::Derive(DeriveItem)` dengan
    trait, bentuk (`record`/`variant`, kata biasa di tempat lain), `where`,
    dan item; isinya hanya `let` (error yang lain menunjuk itemnya).
    `hex fmt` dan cetakan AST mengenalnya. Grammar TextMate (`derive`
    sebagai kata kunci) dan tree-sitter (`derive_declaration`,
    `derive_shape`, kueri sorotan, contoh korpus dan sorotan; `src/`
    di-generate ulang dengan `tree-sitter-cli` 0.25.10, ABI 14).
  - **Resolver:** `Resolution::user_derives` (per span trait-nya:
    trait, bentuk, `self` dan `'field` sebagai variabel tipe bersama item
    blok, modul, file, visibilitas, span kepala); `Derive::User(trait)`
    di samping enam bawaan, ditemukan `derive_of` dari trait atau dari
    modul yang mendeklarasikan derive tepat satu trait. Error: derive di
    luar modul trait-nya, dua blok untuk satu bentuk, `where` atas
    variabel selain `'field`, derive privat atau `pub(package)` dari
    modul atau paket lain, dan modul dengan derive beberapa trait
    (menyebut `Two.A` atau `Two.B`). Pesan D171 poin 3 kini menyarankan
    `derive X for record = { ... }` atau `impl`.
  - **Belum di tugas ini:** blok derive belum dicek dan `@deriving` dengan
    derive buatan pengguna belum memberi `impl` (T407); atribut (T409).
  - **Test:** snapshot `traits` (deklarasi dan error), `format`
    (tata letak), `lexer` (kata kunci); `check
    derives_written_in_hex_are_declared`, `modules
    derives_of_other_modules`, `check derive_names_are_resolved`
    (pesan D171 baru); `hex-cli` `package a_derive_of_a_dependency`
    (dependency path: lewat trait dan lewat modul, privat dan
    `pub(package)`); test grammar `textmate` dan `treesitter` (dengan
    `HEX_REQUIRE_TREESITTER=1`); dua entri `SPECIAL` korpus spec dihapus.
- [x] **T407: Kode derive untuk record.** Kode derive dicek sekali di
  tempat ia ditulis: tipe field abstrak, hanya lewat trait di `where`.
  Intrinsik baca, lipat dan bangun (juga yang bisa gagal) untuk record,
  menurut D329: `Fields.map`, `fold`, `build`, `tryBuild`, dan `list`
  dengan saksi tipe `f.type` (tanpa nilai), masing-masing dengan
  `~optional=`.
  Derive memberi `impl` trait untuk tipe yang menulis `@deriving`.
  Test: derive `Encode` dan `Decode` kecil di test e2e; snapshot error
  di kode derive (memakai field di luar trait-nya) dan di tipe pemakai
  (field yang tipenya tidak punya trait itu, menunjuk field-nya dan
  menyarankan `@deriving` di tipe field).

  Catatan hasil (2026-12-09):
  - **Modul inti:** `Fields` (`field<'v, 'w>`, `slot<'w>`, dan `map`,
    `fold`, `build`, `tryBuild`, `list`) dan `Type` (`t<'a>`, `make`).
    Nama field `Fields.field` tidak ikut daftar yang dipakai `x.name`
    tanpa tipe, jadi kode lain tidak berubah. `f.type` dibaca setelah
    titik walau `type` kata kunci (contoh common_errors kini `p.let`),
    juga di grammar tree-sitter (`member_expression`).
  - **Dicek sekali:** blok derive dicek seperti `impl`, dengan `self`
    sebuah variabel kaku. Tiap fungsi yang diberikan ke intrinsik punya
    `'field` sendiri, dengan sifat dari `where` saja, di satu level di
    dalam blok. Kalau `'field` terikat ke variabel di luar, levelnya turun
    dan itu error "the type of a field leaves this function". `let` di
    dalamnya tidak menggeneralisasi `'field`. Fungsi harus ditulis di
    tempat. `value.id` pada `self` memberi pesan dari spec. Intrinsik di
    luar derive juga error. Saran `where` menyebut kepala derive.
  - **Tipe pemakai:** `@deriving` dengan derive buatan pengguna memberi
    `ImplHead` dan `ImplRecord` (dengan `self_var` baru) yang generik
    dalam parameter tipenya, dengan syarat `where` (D152). Tiap field
    dicek terhadap `where` setelah semua blok dicek. Field opsional
    dicek sebagai `option` kalau ada intrinsik tanpa `~optional`, dan
    sebagai isinya kalau ada yang dengan `~optional` (D335). Error-nya
    menunjuk field, dengan saran `@deriving(X)` kalau tipenya milik
    program dan trait-nya punya derive. Alias (juga `opaque`) ditolak di
    `@deriving` dengan pesan yang sama dengan `Json`. `opaque` record
    jalan.
  - **Codegen dasar:** blok derive diindeks seperti `impl`
    (`Encode[record].encode`). `builtin_operation` mengikat `self`.
    Panggilan intrinsik dibuka per field: `'field` diganti tipe field,
    `f.name`, `f.index`, dan `f.optional` menjadi konstanta, `f.value`
    membaca slot field-nya, dan `f.type` menjadi `()`. `f` menjadi
    record hanya kalau dipakai utuh atau ditangkap closure. Fungsi
    yang bisa keluar lebih awal (`return`, `?`) dibungkus `Block`/`Exit`.
    `tryBuild` keluar di `Error` pertama. Fungsi yang dibuka tidak membuat
    `let mut` di luarnya masuk box. Varian menunggu T408 (error
    sementara di `@deriving`).
  - **Test:** e2e `derives_written_in_hex_encode_and_decode` (`Encode`
    dengan `~optional`, `FromRow` dengan `tryBuild` dan `?`, `fold`
    dengan `let mut`, `list` lewat `Type.t`, `build`, `page<'a>`
    generik, record bersarang), dengan kedua backend; snapshot `check`
    `derive_code_is_checked_once` dan
    `types_that_ask_for_a_derive_are_checked_at_their_fields`; `traits`
    `the_witness_of_a_field_is_read_after_a_dot`; contoh `Type.make`
    jalan di `hex test -std`.
- [x] **T408: Kode derive untuk varian.** Konstruktor mana, payload-nya
  (tanpa payload, satu nilai, record), dan membangun dari nama
  konstruktor (`Constructors.match`, `find` dan `list`, D329). Test: bolak-balik encode dan decode untuk varian
  bersarang, `option` dan tipe generik (`t<'a>`); snapshot error.

  Catatan hasil (2026-12-09):
  - **Modul inti `Constructors`:** `payload` (`None | Tuple | Record`),
    `constructor` (`name`, `index`, `payload`), dan `match`, `find`,
    `list`. Field `constructor` tidak ikut daftar `x.name` tanpa tipe,
    sama dengan `Fields`. Karena konstruktor dari tipe yang diharapkan
    (T430) belum ada, `switch c.payload` ditulis dengan
    `Constructors.None` dan seterusnya. Nama modul memilih seperti biasa,
    jadi ini sesuai spec, dan nanti bisa ditulis pendek setelah T430.
  - **Dicek sekali:** fungsi yang diberikan ke `Constructors` mendapat
    `c` bertipe `Constructors.constructor`. Di derive untuk varian,
    `Fields.*` menerima `c` lebih dulu (`Fields.map(c, f => ...)`,
    `Fields.build(c, f => ...)`). `c` itu harus parameter fungsi
    `Constructors` tanpa fungsi biasa di antaranya, supaya diketahui saat
    dibuka. `map`/`fold` hanya untuk `c` dari `match` (yang punya nilai).
    `Constructors` di derive untuk record, `Fields.map(value, ...)` di
    derive untuk varian, dan `value.x` masing-masing punya pesan sendiri.
    `self.name` dibaca di blok derive (parser menerima `self` sebelum
    titik, resolver melewatinya di derive, dan error di luar derive).
    Properti `self` yang lain juga error.
  - **Tipe pemakai:** varian mendapat `impl` seperti record (error
    sementara T407 dibuang). Tiap nilai tiap konstruktor dicek terhadap
    `where`: nilai menurut posisi menunjuk tipenya ("value `1` of
    `Circle`"), field record inline menunjuk field-nya.
  - **Codegen:** `match` membaca tag (juga untuk `option` tanpa objek,
    D132) dan membuka fungsinya per konstruktor dalam `Block`/`Exit`.
    `find` membandingkan nama per konstruktor dan memberi `Some`/`None`
    lewat `some_of`/`none_of`. `list` menjadi array. `c.name`, `c.index`
    dan `c.payload` menjadi konstanta. `Fields.*(c, ...)` membaca slot
    payload dari nilai `match`, atau membangun dengan tag konstruktornya.
    `c` menjadi record hanya kalau dipakai utuh. Fungsi yang dibuka tidak
    dihitung sebagai closure di `whole`.
  - **Test:** e2e `derives_written_in_hex_for_variants` (payload kosong,
    posisi, record inline dengan field `?`, `box<'a>` generik, varian
    dalam record, `self.name`, `list`, `find` dengan `build` dan
    `tryBuild`) dan `derives_written_in_hex_round_trip_variants`
    (bolak-balik `scene` dengan varian bersarang, `option`, `box<shape>`,
    varian rekursif, dan error decode), dengan kedua backend; snapshot
    `check` `derive_code_for_variants_is_checked_once` dan
    `variants_that_ask_for_a_derive_are_checked_at_their_payloads`.
- [x] **T409: Atribut buatan pengguna.** Skema atribut dideklarasikan
  derive (nama, tempat, tipe argumen) dan dicek lapisan refleksi; bentuk
  pendek (D177) dan nama dekorator bahasa yang dilindungi (D178) berlaku
  sebagai error di deklarasi derive. Argumen yang menyebut tipe, nilai
  dan fungsi dicek terhadap field-nya; syarat trait per atribut; derive
  bisa bertanya apakah tipe sebuah field punya trait tertentu; jalur
  field tersedia. Menurut D329: atribut adalah fungsi di blok derive
  (`@attribute(Field)`), dicek sebagai panggilan di tempat ia ditulis,
  dibaca `f.attrs.min`; atribut derive lain yang `pub` dibaca
  `f.attrs.Json.key`; bertanya apakah tipe field punya trait hanya dibuat
  kalau T402 memutuskan pemeriksaan bersarang otomatis. Test: snapshot
  error untuk atribut di tempat yang
  salah, argumen bertipe salah, dan atribut pada tipe field yang tidak
  memenuhi syaratnya (menunjuk atributnya).
  Catatan hasil (2026-12-09):
  - **Deklarasi:** `let` di blok derive yang diberi `@attribute(Type)`,
    `Constructor`, `Field` atau `OptionalField` (boleh lebih dari satu).
    Error: `@attribute` tanpa tempat, tempat yang tidak dikenal, dan nama
    dekorator bahasa (D178; `attribute` masuk daftar itu). Atribut punya
    `'field` sendiri. `where 'field: Size` boleh ditulis walau `'field`
    tidak ada di tanda tangannya, dan tetap ada di skemanya, jadi tiap
    pemakaian memintanya dari tipe field.
  - **Di tipe:** dicek sebagai panggilan di tempatnya, dengan `'field`
    tipe field (di `OptionalField`, tipe di dalam `option`) dan `self`
    tipenya. Argumennya di-resolve sebagai ekspresi, jadi `@rule(isEmail)`
    jalan. Bentuk pendek, dua derive yang sama-sama punya atributnya, dan
    atribut yang ditulis dua kali memakai aturan derive bawaan (D177).
    Error baru: tempat yang salah, atribut yang tidak ada di blok untuk
    bentuk tipenya, dan `OptionalField` pada field yang tidak opsional.
  - **Dibaca:** `f.attrs.x`, `c.attrs.x`, `self.attrs.x` bertipe
    `option<R>`. Codegen menghitungnya di tempat (memanggil fungsi atribut
    dengan argumen yang ditulis di tipe) atau memberi `None`, untuk kedua
    backend. `f.attrs.Other.x` membaca atribut derive lain yang tertulis
    dalam Hex. Parser menerima huruf besar setelah `.attrs`. Namanya
    di-resolve setelah daftar item selesai dibaca, jadi derive itu boleh
    ditulis di bawah. Derive itu harus terlihat (`pub`, `pub(package)` di
    paket yang sama, atau file yang sama). Derive bawaan seperti `Json`
    error dulu ("built into the compiler") sampai T413 memindahkannya ke
    Hex.
  - **Bertanya trait sebuah field** tidak dibuat: D154 memilih `@nested`
    terang. **Jalur field** dibangun kode derive dari `f.name` (spec §8).
  - Test: snapshot check `derive_attributes_are_checked_where_they_are_written`
    (tiga error yang diminta, menunjuk atributnya) dan
    `derive_attributes_are_declared_and_read_by_name`, parser
    `the_attributes_of_another_derive_are_read_by_its_name`, e2e
    `derive_attributes_written_in_hex` (Cranelift dan LLVM).
- [x] **T410: Codegen dan cache.** Operasi per field dibuka saat generik
  dijadikan konkret dan di-inline (T200), dengan Cranelift dan LLVM;
  kunci cache compile (D69) ikut berubah kalau kode derive berubah.
  Test: e2e dengan kedua backend; snapshot IR yang menunjukkan tidak ada
  sisa refleksi saat jalan; `HEX_STATS` untuk encode sebuah record sama
  dengan kode tulisan tangan; mengubah derive meng-compile ulang
  pemakainya (`HEX_BUILD_STATS`). `bench/check.sh --stats-only`.
  **Waktu compile (D322):** waktu `hex build` bersih dan sesudah satu
  file diubah, untuk `examples/m6/` dan `site/web`, dicatat sebelum
  tugas ini sebagai angka dasar di `docs/bench/m7.md`, dan diukur lagi
  di sini dengan satu derive buatan pengguna pada tipe yang sama.
  Catatan hasil (2026-12-09):
  - **Dibuka saat diturunkan ke IR:** sudah begitu sejak T407 dan T408.
    Fungsi yang diberikan ke intrinsik di-inline per field atau per
    konstruktor, untuk Cranelift dan LLVM. Tidak ada kode baru di T410.
    Snapshot `lower.rs` `derives_written_in_hex_leave_no_reflection`
    memperlihatkan instance `Encode[record].encode<user>`: baca field di
    slot-nya, panggilan `encode` tipe field, dan array biasa. Tidak ada
    sisa `Fields` atau closure. Badannya sama baris demi baris dengan
    `impl Encode for user` tulisan tangan (diuji di test yang sama).
  - **`HEX_STATS` sama:** e2e
    `derived_encode_counts_what_hand_written_encode_counts`. Seribu
    record dengan `int`, `string` dan field `option`; derive lawan
    tulisan tangan; hitungan sama persis di kedua backend.
  - **Cache (D69):** kuncinya kode CLIF tiap fungsi sesudah derive
    dibuka, jadi tidak perlu diubah. Mengubah derive di modulnya
    meng-compile ulang dua instance di modul lain, dan build tanpa
    perubahan meng-compile 0 fungsi (e2e
    `changing_a_derive_compiles_its_types_again`, `HEX_BUILD_STATS`,
    debug saja karena cache milik Cranelift).
  - **"+1 `inc`/`dec` per elemen array" dari T401 tidak muncul lagi.**
    Tiga bentuk diuji dengan compiler sekarang: `impl Decode for
    array<'a>` generik lawan fungsi konkret dengan badan yang sama
    (`Array.concat`), lalu dengan `Array.push`, lalu helper `read`
    generik per field. Ketiganya memberi hitungan yang sama persis. Sisi
    tulisan tangan di T401 berbentuk lain (`hField` memberi `Ok(v)` lalu
    `?`), jadi selisih itu datang dari bentuk kodenya, bukan dari
    generik. T444 tidak perlu membawanya.
  - **Waktu compile:** angka dasar dan angka dengan satu derive ada di
    `docs/bench/m7.md` (T410). CPU, lima putaran bergantian, di mesin
    dengan load 33–38. Selisihnya −6% sampai +4%, di dalam rentang.
  - `bench/check.sh --stats-only` tanpa regresi (sesudah T409; T410
    tidak mengubah kode compiler).
- [x] **T411: Tooling.** LSP: hover dan go-to-definition dari
  `@deriving(Nama)` dan atributnya ke deklarasi derive, completion nama
  derive dan atribut, dan diagnostik dari kode derive. `hex doc`
  menampilkan derive sebuah modul dan `impl` yang datang dari derive.
  Test: test LSP dan snapshot `hex doc`.
  Catatan hasil (2026-12-09):
  - **Go-to-definition dan hover:** nama di `@deriving(Check)` menuju
    blok `derive Check for record` atau `for variant`, sesuai bentuk
    tipenya (dibaca dari `impl` yang diberikan derive). Hover-nya
    menampilkan kepala blok dan komentar trait. Atribut derive buatan
    pengguna, pendek (`@min`) atau lengkap (`@Check.min`), menuju `let`
    atributnya. Hover-nya menampilkan `@attribute(...)`, tipe `let` itu,
    derive pemiliknya dan komentarnya. Resolver kini mencatat nama
    atribut bentuk lengkap juga di `short_attributes`, jadi `key` di
    `@Json.key` mendapat hover atribut bawaan seperti `@key`.
  - **Completion:** di dalam `@deriving(...)`, derive bawaan dan trait
    yang punya derive buatan pengguna (dengan bentuk blok-bloknya).
    Sesudah `@`, dekorator bahasa dan atribut derive yang disebut
    `@deriving(...)` tipe itu. Tipe lain di bawahnya tidak melihat
    atribut tersebut. Server LSP memicu completion pada `@`.
  - **Diagnostik:** error kode derive sudah lewat `analyze` sejak T407.
    Test LSP memeriksa bahwa error "field ... has no `Check`" terbit di
    field-nya.
  - **`hex doc`:** derive `pub` tampil di halaman modulnya (jenis
    `derive`, anchor `derive.Trait.bentuk`), dengan `where`, atributnya
    dan komentarnya. `impl` dari derive buatan pengguna tampil tepat
    sesudah tipenya (jenis `impl`, "From `@deriving(...)`"), di HTML dan
    `--json`. Derive bawaan tidak memberi item `impl`, seperti
    sebelumnya; itu ikut T413–T415 kalau derive-nya pindah ke Hex.
  - Test: `ide.rs` `definition_and_hover_of_a_derive_written_in_hex`,
    `complete.rs` (dua snapshot), test server LSP
    `derives_written_in_hex_in_an_editor`, dan e2e
    `hex_doc_shows_derives_written_in_hex` (snapshot JSON dan anchor
    HTML).
- [x] **T412: Derive di paket.** Derive `pub` dipakai dari paket lain
  (path, registry, git, workspace), aturan izin untuk field privat dan
  tipe `opaque` menurut T401, dan `hex publish` membawa derive seperti
  item lain. Test: test paket dan workspace; snapshot error untuk tipe
  `opaque` dari paket lain.
  Catatan hasil (2026-12-09):
  - **Sudah jalan tanpa kode baru:** derive `pub` paket lain dipakai
    lewat nama paketnya (`@deriving(Codec.Encode.Encode)`), juga dengan
    nama dari `as` (`C.Encode.Encode`), dari registry sesudah `hex
    publish`, dan dari anggota workspace lain. Derive itu membaca field
    tipe `opaque` milik program yang memintanya, dengan atribut yang
    ditulis di sana (`@rename("key")`, `f.attrs.rename`). Semuanya lewat
    loader yang sama, dan `hex publish` mengemas file, jadi derive ikut
    seperti item lain. Git memakai loader yang sama dengan path dan
    registry (`git.rs`), jadi tidak dites terpisah. Izin `pub`,
    `pub(package)` dan privat sudah dites di T406
    (`a_derive_of_a_dependency`).
  - **Diperbaiki: saran error untuk tipe paket lain.** Field bertipe
    `opaque` paket lain (`Codec.Secret.t`) yang tidak punya trait-nya
    dulu mendapat saran `add @deriving(Encode) to Codec.Secret.t`. Itu
    tidak mungkin, karena deklarasinya bukan milik program. Saran itu
    kini hanya untuk tipe paket sendiri (`Resolution.file_packages`,
    dipindah dari resolver). Kalau trait dan tipenya sama-sama dari paket
    lain, saran `impl` juga tidak mungkin (coherence: `impl` ditulis di
    modul trait atau modul tipe). Sarannya kini: beri field itu tipe yang
    punya trait-nya.
  - Test: `package.rs` `derives_of_other_packages` (path, `as`, registry,
    workspace) dan `a_derive_of_another_package_on_its_opaque_type`
    (snapshot error).

Cek akhir fase F1 (2026-12-09): `bench/check.sh` penuh di macOS, Linux
arm64 dan x86-64 penuh, tanpa regresi dari kode. Yang lebih lambat dan
yang gagal adalah derau, waktu di emulator, atau sifat emulator; satu
cek ketersediaan Node di test editor diperbaiki. Rinciannya di
`docs/bench/m7.md`, "Cek akhir fase F1".

### F2. Derive bawaan pindah ke Hex

Bukti D150 poin 4. Kalau sebuah derive tidak mencapai angka lamanya,
ia tinggal di Rust dan sebabnya dicatat sebagai keputusan.

- [x] **T413: `@deriving(Json)` dalam Hex.** Ditulis ulang di
  `lib/core/Json.hex` di atas F1, dengan perilaku yang sama: `@key`,
  `@string`, `@default`, semua tipe angka (D209), bentuk error dan
  jalurnya, dan `Json.Codec` (D207). `check/json.rs` dihapus. Fungsi
  bernama (`toJson`, `userToJson`) dihapus (D329): `Json.toJson` dan
  `Json.fromJson` generik menggantikannya, 43 pemakaian di `examples/`,
  `site/` dan `lib/` serta test `Json` diubah ke ejaan itu, dan ejaan
  lama menjadi error yang menyebut ejaan baru. Test: seluruh test Json
  yang ada lolos sesudah ejaannya diganti, tanpa perubahan lain; A/B
  pada `bench/json`
  dan benchmark HTTP/JSON terhadap angka sesudah T255, dicatat di
  `docs/bench/m7.md`; `bench/check.sh --stats-only`. **D335:** field
  `option<...>` tanpa `?` sama dengan field `?`, jadi `None` menghilangkan
  kuncinya untuk keduanya (tidak ada `null`), mengubah perilaku
  `option` sekarang; tabel JSON di reference §8 ikut diubah di sini.
  Waktu `hex build`
  untuk `examples/m6/` dan `site/web` dibanding angka dasar T410
  (D322): kalau lebih lambat dari batas yang ditulis di sana, sebabnya
  dicari sebelum `check/json.rs` dihapus, dan kalau tidak teratasi itu
  ditanyakan seperti angka benchmark.
  Catatan hasil (2026-12-10), keputusannya D336 butir (1)–(3) (Damaera,
  semuanya sesuai usulan). Penggabungan: Damaera menjawab "Ya, gabung
  sendiri (Recommended)" (2026-12-10) untuk T413, T444, T414 dan T415,
  masing-masing sesudah verifikasinya lolos, dengan rebase ke `main`
  terbaru dan test derive dijalankan ulang; berhenti dan lapor dulu
  kalau Hex lebih lambat atau mengalokasi lebih banyak tanpa bisa
  ditutup, atau ada perubahan perilaku yang terlihat pengguna.
  - **Derive:** `pub derive Codec for record` dan `for variant` di
    `lib/core/Json.hex`, dengan atribut `@case`, `@key`, `@skip`,
    `@default` dan `@string` sebagai `@attribute(...)`, `impl Codec` untuk
    `Json.t`, `string`, `bool`, semua angka, `array<'a>` dan
    `option<'a>`, dan `Json.toJson`/`Json.fromJson` generik.
    `@deriving(Json)` menjadi `Derive::User(Json.Codec)` lewat aturan
    modul (D329); `Derive::Json`, `check/json.rs`, `json_values` dan
    penulis JSON di codegen dihapus. `lower/json.rs` tinggal untuk skema
    `Fuzz` dan kunci `Flag`, yang memanggil `impl` Hex itu.
  - **Tetap di compiler** (D336 (1)(a)): pembacaan `@case`, `@key` dan
    `@skip` untuk dua pemeriksaan (`@Json.case("shout")`, kunci ganda)
    dan untuk kunci yang dipakai `Fuzz`/`Flag`, sekitar 100 baris di
    `check/derives.rs`.
  - **Ejaan lama:** `toJson`, `userToJson`, `Todo.createFromJson` dan
    seterusnya kini error "`userToJson` is gone" dengan perbaikan
    `Json.toJson`/`Json.fromJson` (snapshot
    `json_named_functions_are_gone`). Pemakaian diganti di
    `examples/todo-api`, `site/web`, `bench/micro/json`, `bench/update`,
    contoh Linguist dan test Rust (`e2e.rs`, `check.rs`, `modules.rs`,
    `formal.rs`). Di `lib/` tidak ada yang memakai ejaan lama.
  - **Perbaikan mekanisme F1 yang ditemukan di sini:** atribut field
    yang disalin type spread (D28) kini dibaca `f.attrs.x` (`{...base}`
    dengan `@Json.key("ID")`); lookup `stdlib_instance` tidak lagi
    memilih anggota derive atau atribut bernama sama dari `HashMap`
    (build `site/web` kadang gagal "a type is not known here"); atribut
    fungsi tanpa parameter boleh ditulis tanpa kurung (`@Json.string`);
    `Array.length(Fields.list(...))` menjadi konstanta di dalam derive;
    reuse tidak lagi membuat parameter derive menjadi milik (inc/dec
    tambahan); pesan error menyebut `Json.Codec` dan `@deriving(Json)`
    (`trait_label`, `deriving_label`), juga di hover dan completion;
    "did you mean `@key`?" membaca atribut derive Hex; derive Hex yang
    disebut dua kali tidak lagi juga dilaporkan sebagai `impl` tangan;
    saran `impl` untuk trait dan tipe pustaka standar (dilarang
    coherence) diganti.
  - **Snapshot yang berubah, satu per satu:**
    `json_deriving_errors` (pesan F1, D336 (2); kunci ganda dan
    `@Json.case` tetap; `box<'a>` kini boleh, D336 (3));
    `json_deriving_signatures`, `json_numbers`,
    `no_wildcard_placement_errors`, `short_derive_attributes`,
    `derives_on_one_type` (ejaan baru; `@Json.case(...)` di saran),
    `derived_function_names_clash` (kini `Sql`, karena `Json` tidak
    menulis nama), `derive_attributes_are_declared_and_read_by_name`
    (`self.attrs.Json.key` kini error tempat), `derive_attributes_are_
    checked_where_they_are_written` (`@min(...)`, `@title(...)` di
    saran), `short_derive_attributes_errors` (`@key(...)` di saran),
    completion `attributes_are_completed_after_an_at` (tipe atribut di
    detail), enam snapshot `modules__*` (`Fields.hex` dan
    `Constructors.hex` ikut dimuat; `modules_across_files` memakai ejaan
    baru), dan test hover di `ide.rs` (hover `Json` kini kepala blok
    derive, hover `@key` kini `let`-nya).
  - **D335:** field `option<...>` tanpa `?` tidak lagi ditulis `null`,
    dan kunci yang hilang dibaca `None`. Tiga test e2e berubah karena
    itu saja (`json_numbers_of_every_type`, `json_deriving_round_trip`,
    `json_decode_errors_name_the_same_paths`), juga golden
    `site/web/src/testdata/search-small.golden` (kunci `itemKind`,
    `signature` dan `summary` yang `None` tidak ditulis lagi;
    `public/search.js` memakainya hanya sebagai nilai benar/salah dan di
    `join`, jadi kunci yang hilang sama dengan `null`); reference §8 dan
    stdlib.md diperbarui.
  - **Angka** (`docs/bench/m7.md`, T413): `bench/micro/json` decode
    −8,8% instruksi dan encode −0,4%, alokasi sama atau lebih sedikit di
    semua bentuk, di release dan debug; decode variant −25% sampai −62%; JSON di `bench/update` decode −6,5%;
    `bench/check.sh --stats-only` tanpa regresi. Waktu compile: build
    bersih `examples/m6` +3,1% dan `site/web` +2,8% instruksi, di dalam
    ±6% T410; build ulang satu file sama.
- [x] **T444: `Json.Codec` untuk tipe bawaan** (D323, kalau dijawab
  ya; sesudah T413). `impl Codec` di `lib/core/Json.hex` untuk tipe
  dalam daftar keputusannya, dipakai derive T413 untuk field, dan
  diterima `Http.json`, `Http.Request.jsonAs` dan klien bertipe (T426).
  `Json.array(xs, f)` tetap ada. Test: bolak-balik untuk tiap tipe,
  juga bersarang (`array<option<note>>`); `Http.json(notes)` dan
  `jsonAs` atas array lewat `Http.test`; snapshot error untuk
  `array<t>` yang `t`-nya tanpa `Codec` (menunjuk `t` dan menyarankan
  `@deriving(Json)`); A/B `bench/json`.
  Catatan hasil (2026-12-10):
  - **Sudah dari T413:** `impl Codec` untuk `Json.t`, `string`, `bool`,
    semua angka, `array<'a>` dan `option<'a>`, karena derive Hex
    memakainya untuk field. Yang baru di sini `impl Codec for
    Map.t<string, 'a> where 'a: Codec`: objek yang anggotanya entri
    map, menurut urutan map; anggota yang salah diberi path `.kunci`.
    Reference §8 dan stdlib.md tidak lagi menyebut "`Map.t` not built
    yet"; §8 menambah bentuk JSON `Map.t` dan `option` di tingkat atas
    (nilainya atau `null`), yang diputuskan percobaan T401.
  - **`jsonAs` memakai `Json.fromJson`**, bukan `Json.Codec.fromJson`:
    tanpa itu error untuk array atau angka di tingkat atas tidak punya
    `$` ("expected array at , found object"). Sama alokasinya, +0,07%
    instruksi pada 200.000 `jsonAs` sebuah record.
  - **Pesan:** "`secret` does not implement ``" dan `@deriving()` untuk
    derive yang ditulis dalam Hex (bug F1: `Derive::User` tidak punya
    nama statis), kini `Json.Codec`/`@deriving(Json)`, `Encode`/
    `@deriving(Encode)`; dua snapshot dari `main` yang menyimpan nama
    kosong itu ikut benar (`doc_of_needs_the_derive_on_a_variant`,
    `symmetry_needs_the_derive_on_every_type_inside`). Tipe pustaka
    standar tanpa `Codec` (`Map.t<int, note>`) tidak lagi disarankan
    `@deriving(Json)` di atas `type Map.t<...>`, tetapi diberi saran
    coherence. Daftar di saran field tanpa `Codec` menyebut
    `Map.t<string, ...>` (`json_deriving_errors`; sisanya di snapshot itu
    hanya nomor baris `Json.hex`).
  - **Test:** e2e `json_codecs_for_built_in_types` (bolak-balik tiap
    tipe, `array<option<note>>`, `Map.t<string, array<note>>` sebagai
    field, path error lewat ketiganya, `Http.json(notes)` dan `jsonAs`
    atas array lewat `Http.test`); snapshot
    `json_codecs_of_built_in_types_need_a_codec_inside`; contoh doc
    `Json.toJson`/`Json.fromJson` untuk `Map.t`.
  - **A/B:** `bench/micro/json` sama dengan T413 (alokasi sama persis,
    instruksi dalam derau), `bench/json` (`parse_print`) sama dengan
    sebelum T413 (775.025 alokasi, 789–796M instruksi di kedua sisi).
    `Json.print`, `Json.parse` dan derive tidak berubah.
- [x] **T414: `From`, `Flag` dan `Sql`.** Masing-masing dipindah ke Hex
  kalau tingkat 1 cukup, atau tinggal di Rust dengan alasan tertulis
  (misalnya `Flag` yang juga menulis teks bantuan saat compile). Test:
  test yang ada lolos tanpa diubah; A/B pada `bench/db` untuk `Sql`.
  Catatan hasil (2026-12-10): ketiganya tinggal di Rust. Tidak ada kode
  yang berubah, jadi test yang ada lolos tanpa diubah dan `bench/db`
  tidak perlu diukur. Alasannya, per derive:
  - **`From`** tidak bisa ditulis di tingkat 1: derive adalah cetakan
    satu `impl` per tipe, sedangkan `@deriving(From)` membuat satu
    `impl From<p>` untuk setiap konstruktor dengan satu payload, dengan
    kepala `impl` dari tipe payload-nya, dan memeriksa dua konstruktor
    yang membungkus tipe yang sama (`?` jadi ambigu, D16). Kodenya kecil
    (`derive_from` sekitar 60 baris di `check.rs`).
  - **`Flag`** bisa ditulis sebagai trait dengan `Fields.list` atas
    atribut `@Flag.name`, `@Flag.short`, `@Flag.help` dan `@Flag.rest`,
    tetapi dengan dua perubahan yang terlihat pengguna: field berupa
    pilihan (varian tanpa payload) sekarang tidak butuh derive apa pun,
    sedangkan derive Hex butuh `'field: ...` yang hanya dipenuhi varian
    yang ikut `@deriving(...)`; dan pemeriksaan saat compile (flag atau
    flag pendek yang dipakai dua field, `@Flag.rest` di field yang bukan
    `array<string>`, tipe field yang bukan flag) pindah ke saat jalan
    atau tetap di compiler seperti D336 (1)(a). Pembacaannya sudah
    Hex (`Flag.run` di `hex/Flag.hex`); yang di Rust hanya spesifikasi
    per field (`lower/flags.rs`, 179 baris) dan cek di
    `check/flags.rs` (287 baris).
  - **`Sql`** juga bisa ditulis di tingkat 1 (`Fields.tryBuild` dengan
    pencarian kolom per nama, `Constructors.find` untuk varian tanpa
    payload sebagai teks), dengan tiga perubahan yang terlihat:
    `userToSql` dan `userFromSql` hilang seperti fungsi `Json` di D329
    (`Sql.rows` lalu memakai trait); varian tanpa payload sebagai kolom
    butuh `@deriving(...)` sendiri, seperti di `Flag`; dan error "has no
    SQL form" menjadi error trait per field. Pemakainya satu contoh
    (`examples/m5/links`); jalan utama ke database adalah `Query.Table`
    (D140), yang memakai tingkat 2 dan 3.
  - Rencana ini memindah derive "kalau tingkat 1 cukup"; untuk perilaku
    yang sama tidak cukup, jadi tidak ada entri keputusan baru. Kalau
    Damaera ingin `Sql` atau `Flag` tetap dipindah dengan perubahan di
    atas, itu tugas dan keputusan sendiri.
- [x] **T415: Tinjauan D137.** Dengan tingkat 1 terbuka dan `Query`
  masih memakai tingkat 3 dan 4: apakah penerjemah `Query` dan dialek
  bisa pindah ke pustaka, apa yang harus dibuka untuk itu, dan apa
  harganya (SQL tidak lagi konstanta build). Hasilnya satu entri
  keputusan dengan usulan; tidak ada kode, dan pemindahannya sendiri
  bukan bagian M7.
  Catatan hasil (2026-12-10): D337, usulan (a): D137 (c)
  tetap sampai sesudah v0.1; diputuskan Damaera 2026-12-11 sesuai
  usulan ("Ya, tetap di compiler (Recommended)"), lalu dipindah ke
  `docs/decisions/m5.md`. `Query` memakai tingkat 4 (lambda sebagai
  pohon), 3 (`users`, `userInsert`) dan 2 (nama tabel dan kolom, DDL
  `hex db`); tingkat 1 tidak membuka satu pun. Yang bisa dipindah
  sekarang hanya dialek sebagai trait Hex yang merender pohon SQL netral
  saat jalan, dengan harga SQL bukan konstanta build dan error dialek
  saat jalan (mengubah D102), demi dialek ketiga yang belum direncanakan.

Cek akhir fase F2: selesai bersama cek akhir M7 (T436, 2026-12-23).
Semula ditunda; Damaera memilih "Nanti, sesudah
disk dan mesin lega (Recommended)" (2026-12-11): saat F2 selesai disk
hanya sekitar 7,6 GB bebas dan load mesin sekitar 7, terlalu sesak
untuk `bench/check.sh` penuh yang tenang dan untuk build Linux arm64
dan x86-64 penuh di Docker. Per tugas sudah lolos: `cargo test`
penuh, `bench/check.sh --stats-only` tanpa regresi, dan A/B
`bench/micro/json` (`docs/bench/m7.md`, T413 dan T444); runtime tidak
tersentuh, jadi tidak ada Linux `--quick`.

### F3. `Validate` dan `Env`

- [x] **T458: Argumen berlabel di atribut derive buatan pengguna**
  (D338 (a)), sebelum T416: parser menerima `~label=expr` di argumen
  decorator, checker mencocokkannya dengan parameter berlabel fungsi
  atribut (label yang tidak ada dan yang ditulis dua kali adalah error
  yang menunjuk argumennya), dan codegen mengisi bawaan parameter
  opsional yang tidak ditulis. Hari ini atribut dengan parameter
  berlabel opsional lolos checker lalu gagal di Cranelift ("got 1,
  expected 2"). Menyentuh `hex-syntax`, `hex-types` dan `hex-codegen`
  (lapisan F1). Test: snapshot parser, snapshot error, e2e dengan dan
  tanpa label, reference §8.
  - **Hasil (2026-12-11):** `Decorator.labeled` di AST, sesudah argumen
    posisional (posisional sesudah berlabel, dan `~label` tanpa `=`,
    adalah error parser); `hex fmt` dan printer menulisnya. Resolver
    menolak argumen berlabel di dekorator bahasa dan atribut derive
    bawaan ("takes no labeled arguments"); checker derive mencocokkan
    label (tidak dikenal, dua kali, tipe salah, wajib yang tidak ditulis);
    codegen mengisi parameter opsional yang ditinggalkan dengan `None`,
    jadi fungsinya menghitung bawaan (bug Cranelift hilang). **Bug kedua
    yang ditemukan dan diperbaiki:** atribut `@attribute(Field,
    OptionalField)` dicek dengan tipe di dalam `option` di tempat ia
    ditulis, tapi dibaca sebagai `option<...>` di `~optional=`; kini
    keduanya tipe di dalamnya (`Validate` butuh ini untuk aturan pada
    field opsional). Reference §8 menyebut keduanya. Test:
    `traits::decorators_take_labeled_arguments`,
    `format::labeled_attribute_arguments_come_out_in_one_layout`,
    `check::labeled_attribute_arguments_are_checked`, e2e
    `derive_attributes_take_labeled_arguments`. `cargo test` penuh
    (`HEX_REQUIRE_TEXTMATE=1`): lolos kecuali
    `package::a_version_is_fetched_from_the_local_registry`, yang lolos
    saat diulang sendiri (registry sementara yang bertabrakan saat load
    tinggi). `bench/check.sh --stats-only`: tanpa regresi. Runtime tidak tersentuh, jadi tanpa Linux `--quick`.
- [x] **T416: `hex/validate`** (D154), `lib/hex/Validate.hex`,
  seluruhnya dalam Hex: trait `Validate`, `Validate.check`,
  `Validate.errors` yang mengumpulkan semua error dengan jalurnya dan
  punya `@deriving(Json)`, aturan bawaan (`min`, `max`, `minLength`,
  `maxLength`, `nonEmpty`, `pattern`, `email`, `url`, `oneOf`) dengan
  `~message`, `@with(f)` pada field dan pada tipe, dan
  pemeriksaan ke dalam `array`, `option` dan tipe bersarang lewat
  `@nested` (D154; trait `Validate.Rules`). Test: tiap
  aturan, urutan dan jalur error, snapshot error compile
  (`@maxLength(1)` pada `int`, `@nested` pada tipe tanpa aturan), dan
  contoh di doc comment.
  - **Hasil (2026-12-11):** `lib/hex/Validate.hex` (D338), tanpa
    aturan khusus di compiler selain T458: tiap aturan adalah atribut
    `@attribute(Field, OptionalField)` yang memberi fungsi pemeriksa
    (`'field => option<string>`), dengan `where` aturan itu (`Ord`,
    `Eq`, `Show`, `Validate.Length`, `Validate.Text`, `Validate.Rules`)
    dicek di tempat atribut ditulis, jadi badan derive tidak butuh trait
    field. `@with` satu atribut untuk tipe dan field. `Validate.error`
    (`@deriving(Json)`), `errors = array<error>`, trait `Rules` (dengan
    `impl` untuk `array<'a>`, jalur `[i]`), `Length` (`string` dalam
    code point, `array` dalam item, dan `unit` untuk pesan), `Text`,
    `isEmail` (bentuk WHATWG, ditulis tangan tanpa `Regex`) dan `isUrl`.
    Pesan bawaan: `must have at least 2 characters`, `must have at most 2
    items`, `must be at least 13`, `must be one of "a", "b"`, dan
    seterusnya. Spec stdlib §6 dan reference §8 tidak lagi "not built
    yet"; stdlib §6 menulis urutan, panjang dalam karakter, `@with` pada
    tipe sebagai lambda, dan `Length`/`Text`. **Temuan, tidak ditambal:**
    alias tipe di signature trait (`let rules: (self, string) => errors`)
    tidak dibuka checker ("expected `array<'a>`, found `errors`"), jadi
    trait-nya menulis `array<error>`; dan error trait menyebut `Length`
    dan `Text` tanpa `Validate.` (sedang `Validate.Rules` lengkap), juga
    "`Rules` has no derive for a variant". Keduanya untuk "Perbaikan di
    luar fase". Test: e2e `validate_checks_every_rule` (semua aturan,
    `~message`, urutan, jalur, `@nested` ke record, `array` dan `option`,
    field opsional, `@with` pada tipe, JSON errors), snapshot
    `check::validate_rules_are_checked_where_they_are_written`, contoh doc
    di `the_examples_of_the_standard_library_run`, dan snapshot
    `docs_site` (halaman `std/Validate`). `hex doc --json` kini punya
    item `impl` di stdlib (`impl Codec for error`, T411), jadi
    `hex_doc_json_writes_one_file_with_the_modules_of_the_html` menerima
    jenis itu. `cargo test` penuh (`HEX_REQUIRE_TEXTMATE=1`), juga e2e
    `--release`: lolos, kecuali `fetch_like_whatwg` (EINVAL lawan
    ECONNREFUSED saat load tinggi) dan
    `package::a_version_is_fetched_from_the_local_registry`, yang lolos
    saat diulang sendiri. Hanya `lib/` dan satu baris `stdlib.rs`: tanpa
    `--stats-only` dan Linux.
- [x] **T417: Mode teks decoder `Json`** (D156 poin 3), sebagai nilai
  `Json.t` khusus yang dibaca `impl Json.Codec` tipe dasar: `int`, `float`,
  `bool` dan `string` dari teks dengan aturan ketat, field `?` yang
  tidak ada menjadi `None`, dan error "tidak didukung dari env" untuk
  array, record bersarang dan varian. Test: tabel nilai yang diterima
  dan ditolak, termasuk di luar jangkauan tiap tipe angka.
  - **Hasil (2026-12-11):** kasus tersembunyi `Unread(string)` di `node`
    (`lib/core/Json.hex`), dibuat hanya lewat `Json.unread` dan
    `Json.unreadObject` yang `pub(package)` (D339): pembaca `int` dan
    tipe bulat lain (desimal polos, jangkauan tipenya, `u64`, `i128`,
    `u128` dengan jangkauan penuh), `float` dan `f32` (angka JSON yang
    terhingga), `bool`, `string`, dan `option`; `Json.t` membacanya
    sebagai string, jadi `Unread` tidak pernah keluar dari `Json` dan
    printer runtime tidak melihatnya (runtime tidak berubah). Array,
    record dan varian: `expected array, found text, from which only a
    number, a bool or a string is read`. Doc example tidak bisa memakai
    item `pub(package)`, jadi tabelnya diuji lewat `Env.load`: e2e
    `env_load_reads_text_strictly` (T418), di kedua backend.
- [x] **T418: `Env.all` dan `Env.load`** (D156): nama `DATABASE_URL`
  menjadi `databaseUrl`, decode mode teks, lalu `Validate.check`; error
  baca yang pertama, atau semua error aturan, dengan nama variabelnya;
  variabel kosong dianggap tidak ada; keduanya membaca
  `Env.withVars`. Test: konfigurasi lengkap, variabel hilang dan salah
  bentuk (yang pertama disebut), beberapa aturan yang dilanggar (pesan
  menyebut semuanya), dan program yang keluar dengan status
  bukan nol sebelum melayani apa pun.
  - **Hasil (2026-12-11):** `Env.all()` (urut nama) lewat satu primitif
    runtime baru, `env_all` di `env.rs` (`#[export]`, record `Variable`,
    memakai variabel `Env.withVars` kalau ada) dan satu baris di tabel
    intrinsik codegen. `Env.load()` dan `Env.loadError` (D339:
    `Unreadable({variable, message})` atau `Invalid(array<Validate.
    error>)` dengan `path` nama variabel, `Show` satu baris `environment:
    PORT: ...; DATABASE_URL: ...`): hanya nama huruf besar snake case,
    diubah ke camelCase (`HTTP2_NAME` ke `http2Name`), variabel kosong
    dibuang, error baca yang pertama lalu semua error aturan. Spec stdlib
    §4 tidak lagi "not built yet". Test: e2e
    `env_load_reads_text_strictly` dan `env_load_reports_and_stops`
    (keluar status 1 dengan `error: environment: PORT: must be at most
    65535` sebelum mencetak apa pun sesudahnya), contoh doc `Env.all`, dan
    snapshot `hex doc` untuk `Env`. `Env.hex` kini memuat `Json`,
    `Validate`, `Url` dan `Regex` untuk tiap program yang menyebut `Env`
    (juga lewat `Date` dan `Test`; snapshot `modules` ikut): A/B dengan
    `hex` release sebelum dan sesudah, minimum 10 build program yang
    memakai `Env.get`: 0,14 lawan 0,17 detik (resolusi 10 ms, load
    tinggi), ukuran binary sama (`load` generik, tidak dibangun kalau
    tidak dipanggil). `open Validate` di `Env.hex` supaya signature
    `load` muat 80 kolom (formatter tidak memotong `where` fungsi tanpa
    parameter). `cargo test` penuh: lolos kecuali
    `a_program_migrates_turso_databases` (`hex_migrations already
    exists` sekali, lolos diulang sendiri); `bench/check.sh --stats-only`
    tanpa regresi; Linux arm64 `--quick`: dijalankan bersama T419 (lihat
    di sana).
- [x] **T419: `Validate` di jalur web,** menurut jawaban T402: form
  dibaca ke record dengan `Http.Request.formAs` (mode teks T417), dan
  `Validate.errors` sebagai jawaban 422 lewat `Http.json` di
  `toResponse` aplikasi. Test:
  e2e dengan `Http.test` untuk JSON dan form, dan satu form htmx yang
  menandai setiap field yang salah.
  - **Hasil (2026-12-11):** D341 (teks kosong berarti tidak ada, seperti
    `Env.load`; nama berulang memakai yang pertama). `Http.Request.
    formAs(req, ~maxBytes=10 MB)` di `lib/hex/Http.hex`: membaca lewat
    `formData` (jenis isi, batas dan error-nya sama), field file tidak
    dibaca, lalu `Json.unreadObject` dan `Json.Codec.fromJson`; teks yang
    tidak terbaca atau field yang hilang menjadi `JsonBody` dengan
    jalurnya (400). Perbaikan T417: `Json.t` yang dibaca dari objek teks
    yang belum dibaca kini mengubah anggotanya juga menjadi teks (dulu
    `Unread` sampai ke printer runtime dan memicu `unreachable`). Spec
    stdlib §5 tidak lagi "not built yet". Test: e2e
    `validate_on_the_web_path` (`hex test` dengan `PageTest`: JSON dan
    form dengan 422 dari `toResponse` aplikasi, 400 dengan jalur field,
    415, `_csrf` diabaikan, nama berulang, field kosong; form htmx dengan
    `Htmx.status("422")` yang memberi `aria-invalid` dan pesan pada tiap
    field yang salah, lalu lolos setelah diperbaiki), contoh doc
    `Http.Request.formAs`, dan dua snapshot bergeser (baris
    `Json.hex`; `Http` kini memuat `Set`). `cargo test` penuh: lolos
    kecuali `tls_clients_check_certificates` (`EINVAL` lawan
    `ECONNREFUSED`, di debug dan di run release), lolos diulang sendiri
    di keduanya. Tidak menyentuh codegen atau runtime, jadi tanpa
    `--stats-only`; Linux arm64 `--quick` (juga untuk T418): lolos
    (1328 test, 67 binary; jalan pertama gagal sekali di
    `a_program_migrates_turso_databases`, `hex_migrations already exists`,
    yang juga muncul sekali di macOS saat T418, lalu lolos diulang).

### F4. Pustaka test tingkat halaman (D188)

Menyentuh `lib/` dan test, kecuali T421 (satu nama di `hex-types` dan
tempat panggilan di `hex-codegen`, D333 (a) dan (i)); selebihnya boleh
sejajar dengan F1–F3. Bentuknya D333, dan stdlib §7 "Page tests" adalah
acuannya: yang tidak dijawab di sana dicatat sebagai keputusan baru di
tugasnya, bukan ditebak.

- [x] **T420: Bentuk API,** dicatat sebagai keputusan dan ditanyakan:
  nama modul; nilai sesi; pencarian menurut `role`, label dan teks
  (selector CSS hanya kalau terbukti perlu, D188); cara membaca halaman
  (pohon `Html.t` dari `Body.Html` langsung, atau teks HTML yang
  diurai); cookie, redirect dan token CSRF (T217); cakupan htmx; dan
  kosakata bersama dengan `Ui` (T305a di M8 mengikutinya). Bagian
  stdlib §7 ditulis di sini. "Cara membaca halaman" dijawab bersama
  D324 (T443): kalau `Html.t` mendapat pandangan baca publik, pustaka
  ini memakainya dan tidak punya jalan sendiri ke dalam `Html`.

  Catatan hasil (2026-12-04), keputusannya D333 (Damaera, semua butir
  sesuai usulan):
  - **Percobaan** (di luar repo): empat alur `examples/m6/web` ditulis
    ulang dengan API usulan (masuk dan keluar, catatan, komponen poll,
    unggah). Enam fungsi bantu tulisan tangan di `app.test.hex` hilang.
  - **Modul:** `PageTest`, modul test seperti `Test` (bukan `Page`:
    `site/aurelle/src/page.hex` sudah ada; bukan `Http.Test`).
  - **Sesi:** nilai yang tidak berubah; `visit(app, path)` pengunjung
    baru, `goto(s, path)` pengunjung yang sama; aksi mengembalikan sesi
    berikutnya, `within(s, locator)` menyempitkannya.
  - **Pemeriksaan mengembalikan `unit`** (`expect`, `expectNone`),
    karena test harus `() => unit` (dicoba dengan `hex test`); sisanya
    `Test.equal` atas `path`, `status`, `text`, `count`. Setiap
    kegagalan menghentikan test.
  - **Pencarian:** `Role(role, name)`, `Any(role)`, `Label(name)`,
    `Text(text)` dan `Css(Html.Css.Selector.t)`; tanpa selector string.
    `Css` terbukti perlu: `ul#results`, `article#detail` dan
    `input[name=file]` di m6 tidak punya peran atau nama.
  - **Halaman dibaca sebagai pohon** lewat `Html.nodes` dan
    `Html.Node.t` (bentuk D324); tidak ada pengurai HTML, isi `Html.raw`
    tidak dicari.
  - **Cookie, redirect dan CSRF** seperti browser, tanpa fungsi khusus;
    `fetch(s, request)` untuk request buatan tangan.
  - **htmx:** aksi memicu request seperti di browser, `trigger` untuk
    yang tidak; semua swap kecuali `Download`, `hx-status`, `hx-select`,
    `<hx-partial>`, `hx-swap-oob` dan header jawaban. Sesi mengisi
    `model` komponen D149 sendiri, dan klik yang hanya menjalankan
    JavaScript adalah kegagalan.
  - **Yang mengubah rencana:** baris kegagalan datang dari compiler
    (D333 (i)), dan `PageTest` masuk `TEST_MODULES`, jadi T421 menyentuh
    `hex-codegen` dan `hex-types` dan tidak lagi sejajar dengan tugas
    compiler lain; T423 butuh pembaca selector untuk yang ditulis
    `Html.Css.Selector`; T424 menunjuk `examples/m6/web` (folder
    `examples/m6/htmx` tidak ada).
  - **Tidak diputuskan,** jadi tidak ada di stdlib §7: daftar akhir
    `role` dan tabel tag ke peran (T421), tipe persis `html` dan `find`
    kalau berbeda dari yang tertulis, nama fungsi pembaca selector
    (T423), dan letak akhir tipe `role` bagi `Ui` (T305a).
  - Spec: stdlib §7 "Page tests" dan §5 "Read as data"; test korpus
    spec lolos. Tidak ada kode pustaka.
- [x] **T445: Membaca `Html.t`** (D324, D333 (e); sebelum T421). Di
  `lib/hex/Html.hex`: `Html.Node.t` (`Element({tag, attributes,
  children})`, `Text(string)`, `Raw(string)`) dan `Html.nodes(page):
  array<Html.Node.t>`; `t` tetap hanya bisa dibuat lewat fungsi `Html`,
  dan `Attr.t` tidak mendapat fungsi baca sendiri. Fragment dilebur ke
  induknya, elemen kosong tanpa anak, atribut boolean bernilai `""`,
  dan atribut yang tidak ditulis tidak ada. Test: tiap macam simpul,
  atribut htmx dan komponen D149 terbaca sebagai nama dan nilai, `Raw`
  tidak diurai; pengecek tautan `site/web` pindah dari memindai teks ke
  bentuk ini, dan `docs_site_builds` tetap lolos.

  Catatan hasil (2026-12-09):
  - **Dibuat:** `pub module Node` dengan `t` persis bentuk D333 (e) dan
    `Html.nodes`, di `lib/hex/Html.hex` sesudah `toString`. Atribut
    keluar dalam urutan ditulis, nilainya apa adanya (tanpa escape),
    teks juga; isi `script` dan `style` adalah `Text` biasa. Satu
    putaran atas pohon dengan array yang tumbuh di tempat, tanpa salinan
    per simpul. `Attr.t` tetap tanpa fungsi baca publik (yang dipakai
    `Attr.parts`, `pub(package)`).
  - **Pengecek tautan** (`site/web/src/linkcheck.hex`): `Linkcheck.page`
    sekarang `{path, html: Html.t}` dan `scan` berjalan di atas
    `Html.nodes`; pemotong teks dan `unescape` hilang. Urutan link sama
    seperti dulu (link `a` sesudah isinya, seperti tag penutupnya).
    `Site.build` mengambil pohon dari `Http.Body.Html` jawaban
    (`pageOf`; jawaban yang bukan halaman menghentikan build dengan
    pesan), dan router yang menulis halaman memakai pohon yang sama
    lewat `Http.html`, bukan `Html.raw` atas teksnya.
  - **Test:** e2e `html_pages_read_as_nodes` (snapshot: tiap macam
    simpul, fragment di akar dan di tengah, atribut htmx dari route dan
    komponen D149, `hidden(false)` dan `required(false)` tidak ada);
    contoh doc `Html.Node.t` dan `Html.nodes` (`hex test -std`); test
    `site/web` disesuaikan (`treeOf` di `sitelinks.test.hex` dan
    `searchindex.test.hex`); `docs_site_builds` lolos. `nodes` masuk
    daftar fungsi yang bukan elemen di `html_to_hex.rs`, dan snapshot
    `check__html_css_is_typed` bergeser nomor barisnya saja.
  - Verifikasi: `cargo fmt`, `cargo clippy --all-targets` bersih;
    `cargo test` penuh lolos.
  - Spec: stdlib §5 "Read as data" tidak lagi "not built yet".
  - Batasan: isi `Html.raw` tetap tidak terbaca, jadi tautan di dalam
    bagian mentah tidak diperiksa pengecek tautan (situs tidak punya).
- [x] **T421: Sesi, pencarian dan pemeriksaan** (D333 (a)–(e), (i)).
  `lib/hex/PageTest.hex`, modul test: namanya masuk `TEST_MODULES`
  (`hex-types`), jadi tugas ini tidak sejajar dengan tugas compiler
  lain. `visit`, `goto`, `within`, `expect`, `expectNone`, dan
  pembacaan `path`, `status`, `response`, `html`, `text`, `count` dan
  `find`. `locator` dengan `Role`, `Any`, `Label`, `Text` dan `Css`:
  peran dari atribut `role` atau dari tag dan atributnya (tabelnya
  ditulis di sini), nama menurut aturan D333 (d), dan selector bertipe
  dicocokkan terhadap pohon. Halaman dibaca lewat `Html.nodes` (T445);
  jawaban yang bukan `Body.Html` bukan halaman. Kegagalan menghentikan
  test lewat `Test.failAt`, dengan tempat panggilan dari compiler
  seperti `Test.equal` (`intrinsics.rs` di `hex-codegen`) dan jejak
  langkah sesi. Test: elemen yang tidak ditemukan memberi pesan yang
  menyebut baris test, yang dicari, yang ada di halaman dan jejak
  langkahnya (snapshot); dua elemen yang cocok adalah kegagalan yang
  menyebut keduanya; isi `Html.raw` tidak dicari dan pesannya berkata
  begitu; `PageTest` di luar file test adalah error.

  Catatan hasil (2026-12-09):
  - **Dibuat:** `lib/hex/PageTest.hex`, modul bawaan `hex/PageTest`
    (`stdlib.rs`) yang masuk `TEST_MODULES` (`resolve.rs`). Sesi
    `PageTest.t` opaque: router, alamat, jawaban terakhir, pohon halaman
    (`Html.nodes`, atau tidak ada kalau jawabannya bukan `Body.Html`),
    cakupan `within` sebagai tempat elemen di pohon, dan jejak langkah.
    `visit`, `goto`, `within`, `expect`, `expectNone`, `path`, `status`,
    `response`, `html`, `text`, `count`, `find`. `role` berisi sekitar 80
    nama ARIA dan `Other(name)`; `locator` persis D333 (c).
  - **Tabel peran** (HTML-AAM, di `roleOf`): atribut `role` (kata
    pertama) menang; `a`/`area` dengan `href` Link; `header`/`footer`
    Banner/ContentInfo kecuali di dalam `article`, `aside`, `main`, `nav`
    atau `section`; `section` Region hanya kalau bernama; `select`
    Listbox kalau `multiple` atau `size` > 1, selain itu Combobox;
    `input` menurut `type` (teks/email/tel/url Textbox, `search`
    Searchbox, dengan `list` Combobox, `number` SpinButton, `range`
    Slider, tombol Button); `img` dengan `alt=""` Presentation; `div`,
    `span` dan elemen teks biasa Generic; `output` Status; `td` Cell, `th`
    ColumnHeader, `tr` Row, dan seterusnya.
  - **Nama** (D333 (d)): `aria-label`, lalu `aria-labelledby`; field
    form: `label[for]` dan `label` yang membungkusnya, lalu
    `placeholder`, lalu `title`; `input` tombol: `value`, atau "Submit"
    dan "Reset" seperti browser; `img`: `alt`; selain itu teksnya, dengan
    `alt` gambar di dalamnya dan spasi di batas elemen blok. Spasi
    diciutkan, huruf besar-kecil tetap. `head`, `script`, `style`,
    `template`, `input` hidden dan `[hidden]` tidak dicari.
  - **Selector:** `Css` dicocokkan langsung pada pohon (kelas, id,
    atribut, `And`/`Any`, turunan dan anak, `:first-child`,
    `:nth-child`, `:not`, `:has`, `:checked`, `:disabled`, nama tag);
    pseudo-class yang butuh browser (`:hover`, `::before`, dan
    seterusnya) tidak pernah cocok. `Html.Css.Selector.tag` menjadi
    `pub(package)` untuk ini.
  - **Tempat panggilan (D333 (i)):** fungsi `PageTest` yang bisa gagal
    dideklarasikan tanpa badan; `intrinsics.rs` memanggil fungsi
    bernama sama dengan akhiran `At` dan menambahkan tempat panggilan
    sebagai argumen terakhir, seperti `Test.equal`. Kegagalan lewat
    `Test.failAt` dan menghentikan test.
  - **Test:** e2e `page_tests_find_and_check` (snapshot): satu test lolos
    yang membaca lewat peran, nama, label, teks dan selector bertipe,
    `within`, `count`, `find`, `text`, dan jawaban JSON; delapan
    kegagalan: tombol yang tidak ada (menyebut baris, yang dicari,
    tombol yang ada, jejak dan jawaban terakhir), dua tombol bernama sama
    (keduanya disebut), teks di dalam `Html.raw` (pesannya berkata raw
    tidak dicari), jawaban yang bukan halaman, `expectNone` yang
    menemukan satu, `within` yang tidak menemukan apa-apa, label yang
    tidak ada, dan peran yang tidak ada. `modules`
    `page_test_is_only_in_test_files` (snapshot); halaman `std/PageTest`
    masuk snapshot `docs_site_builds`.
  - Verifikasi: `cargo fmt`, `cargo clippy --all-targets` bersih;
    `cargo test` penuh lolos; `bench/check.sh --stats-only` tanpa
    regresi; Linux arm64 `--quick` lolos (test e2e
    `a_long_literal_of_constants_builds_in_seconds` sekali melewati
    batas 20 detik karena mesin sibuk, lalu lolos sendiri dalam 11,7
    detik; crate sesudahnya dan contoh T56 dijalankan ulang dan lolos).
  - Spec: stdlib §7 tidak lagi menyebut `PageTest` "not built yet";
    bagian aksi, cookie, redirect dan htmx masih.
  - Batasan: contoh doc `PageTest` ditulis `hex ignore`, karena contoh
    doc modul test tidak bisa berjalan di `hex test -std` ("only
    available in .test.hex files"); kelima belasnya diperiksa dengan
    menyalinnya ke file test. T424 yang membuatnya berjalan. Konstruktor
    ditulis dengan awalan (`PageTest.Role`) di luar `open PageTest`
    sampai D331 dibangun.
- [x] **T422: Link dan form** (D333 (f), (g)). `click` (link, tombol
  kirim, checkbox dan radio), `fill`, `check`, `uncheck`, `select`,
  `attach` dan `submit`; form dikirim seperti browser (urlencoded, dan
  multipart dengan field file, T215), dengan field tersembunyinya, jadi
  token CSRF tidak punya fungsi sendiri. Redirect diikuti (paling
  banyak 20; alamat di luar aplikasi menghentikan sesi), cookie
  disimpan menurut `Path` dan masa berlakunya pada jam task, dan
  `cookies`, `setCookie` dan `fetch`. Test: alur masuk dan keluar
  dengan cookie bertanda tangan (T212); sesi yang berakhir sesudah dua
  belas jam di bawah `Time.withFixed`; form tanpa token, dikirim dengan
  `fetch`, ditolak middleware CSRF; redirect yang berputar.

  Catatan hasil (2026-12-09):
  - **Dibuat** (`lib/hex/PageTest.hex`): `click` (link, juga `#...`
    yang hanya mengubah alamat; tombol kirim dengan `formaction`,
    `formmethod` dan `formenctype`; checkbox dibalik; radio dengan
    grupnya), `fill`, `check`, `uncheck`, `select` (juga `multiple`),
    `attach`, `submit`, `cookies`, `setCookie` dan `fetch`. Form dikirim
    seperti browser: field tersembunyi, checkbox tercentang, tombol
    pengirim (dan `x`/`y` untuk `image`), `select` dengan pilihan atau
    opsi pertama, `textarea`; `GET` menjadi query, `POST` urlencoded,
    atau multipart kalau `enctype`-nya begitu (file kosong kalau field
    file tidak diisi). Isian disimpan di pohon sesi (atribut `value`,
    `checked`, `selected`, isi `textarea`), jadi `html`, `find` dan
    `Css(Checked)` melihatnya.
  - **Redirect dan cookie:** 301/302/303 menjadi `GET`, 307/308 membawa
    method dan form-nya; paling banyak 20, dan alamat di luar aplikasi
    mengakhiri sesi dengan alamat itu sebagai `path` (mencari elemen
    sesudahnya gagal dengan pesan itu). Cookie disimpan menurut `Path`
    (tanpa `Path`: folder alamatnya), `Max-Age` menang atas `Expires`,
    dan masa berlakunya dibaca dari jam task (`Time.now`), jadi
    `Time.withFixed` dan `Time.advance` mengakhirinya; cookie dikirim
    dengan path terpanjang dulu. `fetch` menambah header `cookie` lewat
    `Http.withHeader` (`pub(package)`, baru, dengan `Http.targetOf`).
  - **Compiler:** `attach` punya label, dan tipe fungsi tanpa badan tidak
    boleh berlabel, jadi `attach` ditulis dengan badan dan `calls.rs`
    (`page_test_at`) mengalihkan panggilan berlabel ke `attachAt` dengan
    argumen menurut urutan `canonical` dan tempat panggilan di
    belakangnya, seperti `intrinsics.rs` untuk fungsi tanpa badan.
  - **Test:** e2e `page_tests_follow_links_and_send_forms` (snapshot):
    masuk dan keluar dengan cookie bertanda tangan di belakang
    `Http.Middleware.csrf` (sesi sebelum keluar tetap masuk: sesi adalah
    nilai); sesi yang berakhir sesudah dua belas jam di bawah
    `Time.withFixed`; form tanpa token lewat `fetch` dapat 403, dan
    cookie palsu lewat `setCookie` ditolak; alamat di luar aplikasi;
    form `GET` dengan checkbox, form multipart dengan file, `select`,
    radio dan `textarea`, form tanpa tombol lewat `submit`, 307 yang
    membawa form-nya; cookie menurut `Path`. Lima kegagalan dengan
    pesannya: redirect berputar, klik yang tidak berbuat apa-apa, opsi
    yang tidak ada, `fill` pada tombol, dan mencari sesudah keluar
    aplikasi. Kesepuluh contoh doc baru diperiksa dengan menyalinnya ke
    file test (tetap `hex ignore` sampai T424).
  - Spec: stdlib §7 hanya menyebut htmx "not built yet".
  - Batasan: `Domain`, `Secure` dan `SameSite` tidak dibaca (spec); tombol
    `reset` dan validasi browser tidak dijalankan.
  - Verifikasi: `cargo fmt`, `cargo clippy --all-targets` bersih;
    `cargo test` penuh lolos; `bench/check.sh --stats-only` tanpa
    regresi; Linux arm64 `--quick` lolos.
- [x] **T423: Aksi htmx** (D333 (g), (h)). Aksi menghasilkan `click`,
  `submit`, `input` dan `change`, `load` datang saat elemennya masuk
  halaman, dan `trigger` memicu sisanya; elemen yang menunggunya
  mengirim request seperti htmx 4 (method dan path, nilai form,
  `hx-include`, `hx-vals`, `hx-headers`, `:inherited` dan `:append`,
  header `HX-*`), lewat `Http.test`. Jawabannya ditukar ke halaman:
  semua `Htmx.swap` kecuali `Download`, morph dengan `hx-morph-skip`,
  `hx-target`, `hx-select`, `hx-status`, `<hx-partial>`,
  `hx-swap-oob`, dan header jawaban (`HX-Retarget`, `HX-Reswap`,
  `HX-Reselect`, `HX-Redirect`, `HX-Location`, `HX-Refresh`,
  `HX-Push-Url`, `HX-Replace-Url`). Selector di atribut dibaca kembali
  sejauh yang ditulis `Html.Css.Selector`: pembacanya dibuat di sini.
  `model` komponen D149 diisi dari `data-model`, dan klik yang hanya
  menjalankan JavaScript adalah kegagalan. Yang tidak tertangkap
  ditulis di dokumennya (daftar D333 (h)). Test: daftar dengan tambah,
  ubah dan hapus; jawaban 4xx yang ditukar menurut `hx-status`; satu
  komponen D149 (T232) dari awal sampai akhir, dengan komponen di
  dalamnya yang tetap memegang modelnya; selector tulisan tangan yang
  tidak terbaca.

  Catatan hasil (2026-12-09):
  - **Dibuat** (`lib/hex/PageTest.hex`): pembaca selector (kebalikan
    penulis `Html.Css.Selector`: tag sebagai `Custom`, kelas, id, atribut
    dengan escape `\3a `, `And`, `Descendant`, `Child`, daftar `a, b`
    dan `:is(...)`, `:not`, `:has`, `:nth-child(an+b)` dan pseudo-class
    lain); nilai htmx dengan `:inherited`, `:append` dan
    `:inherited:append` (objek JSON `hx-vals`/`hx-headers` digabung);
    trigger (bawaan menurut tag, `changed`, `from:` dan event yang tidak
    dibuat aksi hanya lewat `trigger`); request htmx 4 (method dan path
    dari `hx-get` sampai `hx-query` atau `hx-action`/`hx-method`, nilai
    form sekitarnya untuk method berbadan, nilai elemen sendiri,
    `hx-include`, `hx-vals`, `model` komponen dari `data-model` akar
    terdekat, `HX-Request`, `HX-Request-Type`, `HX-Source`, `HX-Target`
    kalau ada `hx-target`, `HX-Current-URL`, `HX-Boosted` untuk boost,
    `hx-headers`), dikirim lewat `Http.test` dengan cookie dan redirect
    seperti T422; jawaban ditukar dengan semua gaya `Htmx.swap`
    (`download` diabaikan), morph yang menjaga `hx-morph-skip`,
    `hx-target`, `hx-select`, `hx-status` (pola paling tepat), header
    `HX-Retarget`/`HX-Reswap`/`HX-Reselect`, `<hx-partial>` dan
    `hx-swap-oob` di tempatnya masing-masing, jawaban yang hanya berisi
    bagian, 204/304 tidak ditukar, `HX-Redirect`/`HX-Location`/
    `HX-Refresh` membuka halaman, `HX-Push-Url`/`HX-Replace-Url` dan
    `hx-push-url`/`hx-replace-url` mengubah `path`. `load` ditandai saat
    elemennya masuk halaman (juga halaman pertama) dan dijalankan di akhir
    tiap aksi, paling banyak 20 berturut-turut. Aksi membuat event:
    `click` (klik checkbox: `click` lalu `change`; tombol kirim memicu
    `submit` form dengan tombol itu sebagai pengirim; link dan form di
    bawah `hx-boost` lewat htmx), `fill` (`input` lalu `change`, dengan
    `changed` dari nilai lama), `check`/`uncheck`/`select`/`attach`
    (`change`), `submit`. `trigger(s, locator, t)` baru (tanpa badan,
    lewat `intrinsics.rs` yang sudah ada). Klik yang hanya punya `hx-on:`
    atau `hx-live` gagal dengan pesan bahwa JavaScript tidak dijalankan;
    selector yang tidak terbaca gagal dengan selector-nya dan saran
    memakai selector bertipe. Daftar yang tidak tertangkap (D333 (h)) ada
    di kepala modul; `sentOf` T422 menjadi `fieldParts` di tingkat atas.
  - **Test:** e2e `page_tests_follow_htmx` (snapshot): daftar dengan
    tambah, ubah dan hapus (`load`, `hx-swap-oob`, `closest li`,
    `outerHTML`, `delete`); 422 ke `#error` menurut `hx-status`,
    `HX-Retarget`/`HX-Reswap`, dan `<hx-partial>` yang mengosongkannya;
    cari sambil mengetik (`input delay:200ms`, `HX-Target`), `hx-select`,
    `trigger` untuk `revealed`; komponen poll dengan penghitung di
    dalamnya yang tetap memegang modelnya; link `hx-boost`; isi request
    (`hx-include`, `hx-vals`, `hx-headers:inherited` dan
    `:inherited:append`, `HX-Request-Type`, `HX-Source`); `upsert`,
    `beforebegin` dengan selector majemuk, `HX-Redirect`, `HX-Push-Url`,
    `afterbegin` lewat `HX-Reswap`, 204; sembilan belas selector yang
    ditulis `Html.Css.Selector` dibaca kembali dan menemukan elemen yang
    benar. Tiga kegagalan dengan pesannya: klik yang hanya menjalankan
    JavaScript, `#found ~ p` tulisan tangan, dan `trigger` yang tidak
    ditunggu. Contoh doc `trigger` diperiksa lewat file test (tetap
    `hex ignore` sampai T424).
  - Spec: catatan "not built yet" di stdlib §7 dihapus.
  - Batasan (spec): `delay`/`throttle` tidak ditunggu, `hx-sync`,
    `hx-indicator`, history, `HX-Trigger` dan JavaScript tidak dilihat.
  - Verifikasi: `cargo fmt`, `cargo clippy --all-targets` bersih;
    `cargo test` penuh lolos (snapshot T422 dan
    `page_test_is_only_in_test_files` diperbarui: pesan klik menyebut
    htmx, dan `PageTest` kini memuat `Htmx`); tanpa `bench/check.sh` dan
    Linux karena hanya `lib/` dan test yang berubah.
- [x] **T424: Dipakai.** `examples/m6/web` mendapat test tingkat
  halaman di samping `app.test.hex`: empat alur percobaan T420 (masuk
  dan keluar, catatan, poll, unggah), dan contoh di doc comment
  `PageTest` dijalankan `hex test`. Konstruktor ditulis tanpa awalan
  kalau T430 sudah selesai, kalau belum dengan `PageTest.Role`. Test:
  `hex test` di contoh itu.

  Catatan hasil (2026-12-09):
  - **Test halaman:** `examples/m6/web/src/main.test.hex`, empat alur:
    masuk dan keluar (dan nama yang ditolak, pesannya di `alert`);
    mencari sambil mengetik ke `#results`, membuka catatan di `#detail`,
    catatan tanpa judul yang 400-nya ke `#note-error` lalu catatan yang
    masuk dan mengosongkan galat; poll yang penghitung di dalamnya tetap
    memegang modelnya sesudah suara dan pertanyaan berikutnya; unggahan
    tanpa file (400 ke `#upload-error`) lalu dengan file lewat `attach`,
    disimpan di `Fs.withMemory`. Konstruktor ditulis `PageTest.Role`
    (T430 belum selesai). File-nya milik `Main`, bukan `Pages` di samping
    `app.test.hex`: test sebuah modul ikut modulnya dalam urutan
    pemeriksaan, dan `Pages` tidak boleh memakai `App`, yang memakai
    `Pages` (siklus); `Main` memakai semuanya. `m6_acceptance` kini
    mengharap `web 25 tests` (dan 26 dengan dependency git); README m6
    menyebutnya.
  - **Contoh doc:** 26 contoh `PageTest` tidak lagi `hex ignore` dan
    dijalankan `hex test -std`. `hex-types` (`resolve.rs`): contoh dari
    modul pustaka standar yang hanya untuk file test (`test_examples`)
    dibaca seperti file test, jadi boleh memakai modul itu; contoh di
    modul paket sendiri tetap ditolak. Spec stdlib §7 (Examples in doc
    comments) mendapat satu kalimat tentang itu. Contoh `Test` dan yang
    lain dibiarkan `hex ignore` (di luar tugas ini).
  - **Test:** `hex test` di `examples/m6/web` (25 test);
    `the_examples_of_the_standard_library_run` memeriksa
    `PageTest.click`; e2e baru
    `only_the_standard_library_s_test_modules_use_them_in_examples`.
  - Verifikasi: `cargo fmt`, `cargo clippy --all-targets` bersih;
    `cargo test` penuh lolos; tanpa `bench/check.sh` dan Linux karena
    yang berubah hanya resolver `hex-types`, `lib/`, contoh dan test
    (tidak ada codegen atau runtime).

### F5. Kontrak route (D143)

- [x] **T425: Kontrak.** Menurut T403 (D330): tipe record sebagai tabel
  dengan `@deriving(Http.Contract)` dan `@routes`, yang memberi
  `handlers<'e>` di samping tipe; `Http.contract` dan
  `Http.Contract.handle`; jawaban bertipe `result` dikirim 200 atau 422.
  Tipe body dan jawaban per route
  ditulis terpisah dari variant route, dan compiler mengecek handler
  terhadapnya. Route tanpa kontrak tetap seperti di M6. Test: snapshot
  error (jawaban bertipe lain, kontrak untuk route yang tidak ada, route
  berkontrak tanpa handler), dan e2e lewat `Http.test`.

  Catatan hasil (2026-12-16), `hex-types` (`reflect/contract.rs`,
  `check/contract.rs`), `hex-codegen` (`lower/contract.rs`) dan
  `lib/hex/Http.hex`:
  - **Derive:** `Http.Contract` adalah modul stdlib, seperti derive `Sql`
    dan `Flag`, dan berjalan di lapisan refleksi seperti `Query.Table`:
    ia hanya menambah tipe `handlers` (untuk tipe `t`) atau
    `{tipe}Handlers`, generik di `'e`. Checker mengecek: tipe record
    tanpa parameter, `@routes(R)` dengan `R` variant ber-`Http.Route`,
    tiap field punya konstruktor (``no route `Usr` in `route` ``, dengan
    nama terdekat), tanpa field opsional, fungsi satu parameter untuk
    body, `GET` tanpa body, payload route berupa record, dan `Json.Codec`
    untuk tiap tipe yang dikirim (kedua sisi jawaban `result`).
  - **Tanpa trait:** batas `'h: Handlers<'r, 'e>` tidak bisa ditulis
    (bound tidak punya argumen tipe), jadi hubungan `handlers<'e>` dengan
    router dan routes-nya dicek checker di panggilan `Http.contract` dan
    `Http.Contract.handle` ("`Http.contract` takes the handlers of a
    contract"), dan codegen membuat fungsinya per tipe handlers lewat
    intrinsic `contractCall`, `contractServe` dan `contractReads` di
    `Http.hex`, yang memanggil `routeParse`, `contractBody` dan
    `contractReply` dalam Hex.
  - **Jawaban:** body dibaca seperti `Http.Request.jsonAs`; yang gagal
    dijawab dengan status dari `errorStatus` (400, 413, 415) dan teks
    error-nya. `Contract.handle` untuk route tanpa kontrak panic.
  - **Belum:** cek `Http.Schema` menunggu trait-nya di T427, `client` di
    T426; spec menandainya begitu.
  - **Test:** dua snapshot checker (tipe `handlers` dan sepuluh error),
    dan e2e `contracts_answer_their_routes` dengan kedua backend.
- [x] **T426: Klien bertipe.** Layanan Hex memanggil layanan Hex lain
  dengan route dan kontrak dari paket bersama: body dan jawaban lewat
  `Json.Codec`, error menurut T403, di atas `Http.fetch`. Test:
  `Http.withMock`; dua program di satu workspace yang saling memanggil;
  snapshot error untuk body bertipe salah.

  Catatan hasil (2026-12-16), di atas T425:
  - **Tipe:** derive `Http.Contract` juga menambah `client` (untuk tipe
    `t`) atau `{tipe}Client`: satu fungsi per field, dari parameter route
    (kalau ada), lalu body (kalau ada), ke `result<jawaban,
    Http.callError>`. Route yang punya keduanya mengambil parameter dulu
    (`api.rename({id: 3}, {title: "Eggs"})`), seperti handler; spec hanya
    menyebut salah satunya, jadi kalimatnya ditambah.
  - **`Http.client(baseUrl)`:** tipenya harus diketahui di tempat ia
    dipanggil; aturan checker dicek di akhir (sesudah anotasi `let`
    menyatukannya): "the type of `Http.client(...)` is not known" atau
    "`Http.client` gives the client of a contract". Codegen membuat
    record closure yang menangkap `baseUrl`, lewat intrinsic
    `contractClient`; isinya ditulis dalam Hex (`clientFetch`,
    `clientFetchWith`, `clientBody`, `clientAnswer`,
    `clientResultAnswer`). `/` di akhir `baseUrl` dibuang.
  - **Error:** `Http.callError` sesuai D330: `Transport` dari `fetch`,
    `Status` untuk status di luar 2xx dan 422 yang tidak terbaca sebagai
    tipe errornya, `Decode` untuk body 2xx yang tidak terbaca.
  - **Test:** snapshot checker (tipe `client` dan lima error), e2e
    `clients_read_the_answers_of_their_contract` (`Http.withMock`) dan
    `a_client_calls_a_service_of_its_workspace` (workspace `contract`,
    `api`, `web`; server yang tidak ada adalah `Transport`), dengan kedua
    backend.
- [x] **T427: `hex api openapi`.** Ditulis dalam Hex (D329, D330): trait
  `Http.Schema` dengan derive tingkat 1 di `lib/hex/Http.hex`, dan
  perintah yang mem-build paket dengan `main` buatan lalu
  menjalankannya. Dokumen OpenAPI 3.1 dari route dan
  kontrak, termasuk jawaban 422 untuk tipe error: path dan parameter dari route, skema dari tipe
  `@deriving(Json)` (termasuk `@key` dan field opsional), dan batasan
  dari aturan `Validate`. Test: `Test.golden` untuk dokumen contoh, dan
  cek bentuk terhadap skema OpenAPI yang disimpan di `testdata/`.

  Catatan hasil (2026-12-16); keputusan D347 (batas `Validate`, nama
  komponen, cek bentuk; susulannya `self.moduleName` dan `Http.schema`):
  - **`self.moduleName`** di blok derive: modul tipe seperti paketnya
    sendiri menamainya (`Note`, `Note.Inner`), literal seperti
    `self.name` (checker `derive_self_field`, codegen di samping
    `self.name`).
  - **`Validate`:** atribut aturan memberi `Validate.rule<'field> =
    {check, bound}` dengan `Validate.bound<'a> = Value | Values | Count
    | Text | Nothing`; perilaku `Validate` tidak berubah (`@with` tetap
    memberi check saja).
  - **`Http.Schema`** di `lib/hex/Http.hex`: trait `let schema:
    Type.t<self> => Http.schema`; `Http.schema = {members, refs}` (anggota
    objek JSON Schema, karena `Json.t` opaque dari luar `Json`) dan
    `schemaRef = {name, moduleName, made}` yang dibuat malas, jadi tipe
    rekursif tidak berputar. `impl` untuk tipe bawaan (`int` dan
    teman-temannya, `i128`/`u128` sebagai digit, `array`, `option`
    sebagai `anyOf` dengan `null`, `Map.t<string, 'a>`, `Json.t`) dan
    `Validate.error` (ditulis di `Http.hex`, karena `Validate` tidak
    boleh memakai `Http`, yang memakainya). Derive record dan varian
    tingkat 1 membaca `f.attrs.Json.key`/`skip`/`string`/`default`,
    `self.attrs.Json.case` (fungsi nama kunci disalin dari `Json`, yang
    privat di `lib/core`) dan sembilan aturan `Validate`. Tanpa
    `additionalProperties: false`, karena pembaca JSON Hex mengabaikan
    kunci yang tidak dikenalnya.
  - **Kontrak:** tipe yang dikirim tanpa `Http.Schema` adalah error di
    field tabelnya (sekali per tipe; yang tanpa `Json.Codec` sudah punya
    errornya sendiri). Test T425 dan T426 kini memakai `@deriving(Json,
    Http.Schema)`.
  - **Dokumen:** `Http.Contract.openapi(witness, ~title, ~version)`
    ditulis dalam Hex di atas intrinsic `contractTable`, `contractEntry`
    dan `contractField` (codegen `lower/contract.rs`); kunci
    `components` dipilih di akhir dan `$ref` sementara (`Modul.nama`)
    diganti di teksnya. Fungsi itu `pub`, karena `main` buatan perintah
    dikompilasi di paket pengguna.
  - **Perintah:** `crates/hex-cli/src/api.rs`: cek paket dengan semua
    modul `src/` untuk mencari kontrak (juga dari dependency, seperti
    member `contract` workspace), pilih dengan `--contract`, build `main`
    buatan lewat `build::build_source` (bagian kedua `compile` yang
    dipisah), jalankan, lalu indentasi JSON-nya di Rust (tanpa
    `preserve_order` serde_json, supaya urutan JSON perintah lain tidak
    berubah).
  - **Test:** paket contoh `crates/hex-cli/tests/openapi` dengan
    `Test.golden` dokumennya (`hex test`), `tests/api.rs` (dokumen sama
    dengan `openapi.json`, sah menurut skema resmi OpenAPI 3.1
    `schema-base` di `tests/testdata/openapi-3.1/` lewat `jsonschema`
    sebagai dev-dependency, salinan rusak yang ditolak, dan pesan untuk
    paket tanpa kontrak atau dengan dua), snapshot error checker. Debug
    dan release memberi dokumen yang sama.
- [x] **T428: `hex api ts`.** Tipe TypeScript dan klien `fetch` kecil
  untuk route berkontrak, dari skema yang sama dengan T427. Test: `Test.golden`; keluaran dicek dengan
  `tsc --noEmit` di mesin yang punya `tsc`, dan dilewati dengan pesan
  di mesin yang tidak.
  - **Hasil (2026-12-16):** `hex api ts [-p] [-o] [--contract]` memakai
    langkah yang sama dengan `openapi` (build `main` buatan, jalankan),
    lalu menerjemahkan dokumen OpenAPI-nya ke TypeScript di Rust
    (`crates/hex-cli/src/api/typescript.rs`, dengan pembaca JSON kecil
    yang menjaga urutan kunci). Jadi aturan JSON dan skema tetap satu
    tempat, di `Http.Schema` dalam Hex; yang di Rust hanya pemetaan skema
    ke tipe (`$ref` ke nama komponen dalam Pascal case, `const`/`enum` ke
    literal, `oneOf`/`anyOf` ke union, `prefixItems` ke tuple,
    `additionalProperties` ke `Record`, `{}` ke `unknown`). Tanpa `-o`
    ke stdout, seperti `openapi` (pertanyaan D330 yang tersisa).
  - **Klien:** `Result<T, E>`, `CallError` (`transport`, `status`,
    `decode`, seperti `Http.callError`), tipe `Client` dan
    `createClient(baseUrl, fetchFn = globalThis.fetch)`: satu fungsi per
    operasi, parameter sebagai satu objek (opsional kalau semua
    parameternya opsional) lalu body; jawaban `result` kembali utuh di
    dalam `ok: true`, error-nya body 422; 422 yang bukan JSON adalah
    `status`. Path dengan `encodeURIComponent`, query dengan
    `URLSearchParams` (`+` dibaca sebagai spasi oleh
    `Url.SearchParams`). Nama yang dipakai file itu sendiri (`Result`,
    `Client`, `Array`, ...) tidak diambil komponen; bentrok diberi angka.
  - **Test:** bukan `Test.golden`, karena generatornya di Rust:
    `tests/api.rs` mencocokkan keluaran dengan
    `tests/openapi/client.ts` (juga lewat `-o`), menjalankan `tsc
    --noEmit --strict --exactOptionalPropertyTypes` atas klien dan
    program yang memakainya, dan atas salinan yang salah yang harus
    ditolak; `tsc` dicari di PATH lalu di `editors/vscode/node_modules`,
    dan test-nya dilewati dengan pesan kalau tidak ada. Satu paket lagi
    dengan `option`, `Map.t`, `Json.t`, `i128`, variant dengan tuple dan
    record, kunci yang bukan identifier dan `oneOf` angka (snapshot).
    Percobaan sekali dengan node dan `fetch` tiruan: 200, 422 sebagai
    error route, 422 bukan JSON, 404, JSON rusak, dan transport.

### F6. Konstruktor (D260 (C), D276 (C))

Menyentuh checker; tidak sejajar dengan F1 dan F2.

- [x] **T429: `{}` sebagai record yang semua field-nya opsional**
  (D331, menggantikan D260 (C)), menurut T404: di tempat yang
  mengharapkan record seperti itu `{}` adalah record itu, jadi
  `Search({})` sama dengan `Search({q: ?None})`; di tempat lain tetap
  blok kosong. Pattern tidak berubah.
  `hex fmt` tidak mengubah bentuk yang ditulis. Pesan error D260 (A)
  (`empty_record_help`) tinggal untuk record yang punya field wajib. Test: snapshot checker dan error; route bertipe dengan
  parameter query yang semuanya opsional, lewat `Http.href` dan
  `Http.test`.

  Catatan hasil (2026-12-11):
  - Checker: `{}` yang petunjuk tipenya (`hint`) record dengan semua
    field opsional (dan paling sedikit satu field) dicek sebagai literal
    record tanpa field, dan span-nya dicatat di `Checked::empty_records`;
    codegen menurunkannya sebagai record yang semua field-nya `None`.
    Bentuk blok tidak berubah di parser, `hex fmt` dan grammar editor
    (tidak ada sintaks baru, jadi kedua grammar tidak disentuh).
  - Tempat yang memberi petunjuk, dicoba di test: payload konstruktor
    (`Search({})`), anotasi, argumen fungsi, field record, dan tipe hasil
    fungsi yang ditulis (`(): opts => {}`). `Html.Css.rule(s, {})` juga
    jalan.
  - Tidak dijangkau saat T429: argumen konstruktor generik, `let x:
    option<opts> = Some({})` tetap `option<unit>` dan error, karena tipe
    hasil sebuah panggilan belum menjadi petunjuk bagi argumennya. T430
    menambah petunjuk itu untuk konstruktor, dan sejak itu kasus ini
    jalan.
  - `empty_record_help` tinggal untuk record yang punya field wajib;
    `{}` yang sudah `unit` saat bertemu record yang semua field-nya
    opsional (`let u = {}` lalu `let o: opts = u`) tidak diberi saran.
  - Test: snapshot checker `an_empty_block_is_a_record_where_one_is_expected`
    (menggantikan `an_empty_block_is_no_record` dari D260 (A)), e2e
    `empty_record_builds_an_all_optional_payload` (`Http.href`,
    `Http.Route.parse`, `Http.test`, `{}` di anotasi, argumen, field dan
    hasil fungsi, `let u = {}` tetap `()`), dan `hex fmt` tidak mengubah
    `{}` (`an_empty_record_keeps_its_form`). Reference §7 tidak lagi
    menulis "not built yet" untuk `{}`; contoh `Http.href` di stdlib
    memakai `Search({})`.
- [x] **T430: Konstruktor dari tipe yang diharapkan** (D276 (C)),
  menurut T404: dua tipe di satu modul boleh punya konstruktor bernama
  sama, dan checker memilih dari tipe yang diharapkan. Test: snapshot
  untuk tempat tanpa tipe yang diharapkan (error menyebut calonnya dan
  menyarankan anotasi), `switch` atas tiap tipe, pesan tidak lengkap,
  completion LSP yang menyaring menurut tipe; seluruh suite tetap lolos
  tanpa diubah, karena kode lama tidak punya nama kembar. Dua kasus dari
  dogfooding menjadi test tersendiri (D322 butir 3): konstruktor modul
  lain di `switch` atas nilai yang tipenya sudah diketahui (DOC4,
  `Routes.Home`), dan `open Html.Css.Selector` di samping konstruktor
  lokal bernama sama (WEB7), menurut jawaban T404.

  Catatan hasil (2026-12-11; rancangan disetujui Damaera di chat hari
  itu):
  - Resolver: nama konstruktor unik per tipe; kembar dalam satu tipe
    tetap error, di dua tipe tidak lagi. Untuk nama tanpa awalan,
    calonnya di scope terdalam yang punya nama itu: definisi sendiri, kalau
    tidak ada, `open` yang paling belakang (`opened_names` sekarang
    menyimpan nomor `open`). Satu calon masuk `uses` seperti dulu; lebih
    dari satu masuk `Resolution::ctor_candidates`; nama yang tidak
    terlihat tetap mendapat error "cannot find constructor" (atau "used
    before its definition" kalau konstruktor bernama itu baru didefinisikan
    di bawah), dengan indeksnya di `ctor_unresolved`. Checker menarik
    error itu kalau aturan 1 menjawabnya: `Html.css({padding: Px(8)})` di
    atas `type length = Px(int) | Auto` lokal memakai `Px` milik
    `Html.Css` (ada di test).
  - Checker (`check/ctors.rs`): aturan 1 (tipe yang diharapkan berupa
    variant, `option` atau `result`, juga konstruktor yang tidak terlihat,
    kecuali tipe `opaque` dari file lain), aturan 2 (calon tunggal), aturan
    3 (error yang menyebut tipe calonnya dan menyarankan anotasi, dan
    `Modul.Nama` kalau tipenya dari modul lain). Pilihan checker disimpan
    di `Checked::ctor_uses`; `check` sekarang menerima `&mut Resolution`,
    menulis pilihan itu ke `res.uses` dan membuang error resolver yang
    terjawab, sebelum `escape::analyze`. Codegen, LSP dan pemakai lain
    tidak berubah. 28 pemanggil `check` diubah dari `&res` ke `&mut res`
    secara mekanis, juga di 9 file test (isi test tidak berubah).
  - Petunjuk tipe yang sudah ada dan dipakai: anotasi, parameter fungsi
    (posisional dan berlabel), field record, tipe hasil yang ditulis dan
    `return`, cabang `if`/`switch`, pattern `switch` dan payload di
    dalamnya, assignment. Yang ditambah: callee konstruktor memakai
    petunjuk panggilannya (`Px(8)`); argumen konstruktor generik membaca
    petunjuk dari tipe hasil yang diharapkan dengan mencocokkan struktur
    tanpa unify (`Some(Center)`, `Ok(Center)`, dan `Some({})` dari T429
    ikut jalan); sisi kanan perbandingan dari sisi kiri, dan sisi kiri
    dari kanan kalau hanya kiri yang konstruktor yang belum bisa dipilih;
    elemen array dari `array<T>` yang diharapkan atau dari elemen
    sebelumnya. Petunjuk baru ini hanya diberikan ke konstruktor tanpa
    awalan, panggilannya, dan `{}`, supaya kode lain tidak berubah.
  - Tidak dijangkau petunjuk (aturan 2 dan 3 yang berlaku, bukan pilihan
    diam-diam): nilai di kiri `->` (`Center->f`); konstruktor sebagai nilai
    fungsi kalau tipe hasil fungsi yang diharapkan belum diketahui
    (`Array.map(xs, Search)`; kalau sudah diketahui, dipakai); argumen ke
    callee yang tipenya belum diketahui; elemen tuple; argumen fungsi
    generik biasa selain lewat tipe yang sudah terikat oleh argumen
    sebelumnya. Completion di posisi pattern butuh paling sedikit satu
    huruf, seperti sebelumnya.
  - Pesan: `switch` tidak lengkap menulis "`Center` of `align`" kalau nama
    itu dimiliki lebih dari satu konstruktor yang terlihat di file itu
    (`Resolution::shared_ctor_names`). Completion: checker mencatat tipe
    yang diharapkan di posisi probe (`Checked::expected_at`); untuk
    variant, `option` dan `result` hanya konstruktor tipe itu yang
    ditawarkan, termasuk yang tidak terlihat.
  - Snapshot lama yang berubah, keduanya karena keputusannya, sudah
    diselidiki: `resolve__duplicate_types_and_constructors` (`Red` di dua
    tipe tidak lagi error; bantuan untuk `C | C` menjadi "the constructors
    of one type need different names") dan
    `check__error_types_that_moved_to_their_modules` (`Error(NotFound(_))`
    atas `result<string, Fs.fsError>` sekarang sah menurut (i) (a); kasus
    tanpa tipe ditambahkan supaya pesan "moved" untuk pattern tetap
    teruji). Tidak ada snapshot lain yang berubah.
  - Test baru: `constructors_are_found_from_the_expected_type`,
    `a_shared_constructor_without_an_expected_type_names_its_types`,
    `a_missing_shared_constructor_names_its_type` (checker);
    `constructors_of_another_module_from_the_switched_type` (DOC4,
    `Routes.Home`) dan `an_opened_constructor_beside_a_local_one` (WEB7,
    `open Html.Css.Selector` dengan `Small` lokal) (modules);
    `constructors_filtered_by_the_expected_type` (completion). Tidak ada
    sintaks baru, jadi kedua grammar editor tidak berubah. Spec: penanda
    "not built yet" untuk D331 dibuang, dan daftar tempat tipe diketahui
    di reference §7 ditambah elemen array dan payload konstruktor.
  - Waktu compile: build hangat `examples/m6` (cache compile, jadi
    sebagian besar parse, resolve, check dan link), binary debug, 8
    putaran berselang-seling pada load sekitar 11: median 2,09 detik
    sebelum, 2,13 detik sesudah (sekitar 2%, dalam batas derau).

### F6b. Bahasa dan alat kecil (D322)

Ditambahkan 2026-12-04. Setiap tugas hanya jalan kalau keputusannya
dijawab ya di T443, dan specnya sudah masuk T405. T446 menyentuh lexer,
T447 checker dan build, T448 hanya `hex-cli`, T449 pesan checker.

- [x] **T446: Template string beberapa baris** (D325). Lexer, parser
  dan `hex fmt` (isi tidak disentuh); pesan D23 untuk `"..."` tetap, dan
  backtick yang lupa ditutup dilaporkan di baris pembukanya. Kedua
  grammar editor ikut (T438, T440), juga pewarnaan `hex doc`. Test:
  snapshot lexer dan formatter; snapshot error (backtick tidak ditutup,
  `${` tidak ditutup); contoh kode di `site/web` yang sekarang berupa
  array baris ditulis ulang dan halamannya tidak berubah satu byte pun.

  Catatan hasil (2026-12-12), lexer, parser, kedua grammar editor dan
  `site/web`:
  - **Lexer:** baris baru di teks template string menjadi bagian
    teksnya (`\r\n` dibaca sebagai `\n`). Baris baru di dalam `${ }`
    tetap error, dan pesannya sekarang menyarankan menutup `}` di
    baris yang sama; lexer lalu melanjutkan template dari baris baru
    itu, jadi backtick yang sama tidak dilaporkan dua kali. Pesan D23
    untuk `"..."` tidak berubah.
  - **Backtick yang lupa ditutup:** kalau template berjalan sampai akhir
    file, errornya di baris pembukanya, dengan help "a template string
    may span lines, so it ends at the next backtick". Ada catatan kedua
    kalau template sebelumnya juga berbeda baris, karena mungkin
    template itu yang kehilangan backtick-nya. Kalau backtick yang
    hilang membuat template berikutnya tertukar (template ditutup oleh
    pembuka template berikutnya), error pertama parser diberi catatan
    "this template string runs to the backtick on line N; if it ends on
    line M, its closing backtick is missing".
  - **D345 (diputuskan (a) oleh Damaera, 2026-12-12):** ``\` `` dan `\$`
    adalah escape di template string, seperti di JavaScript; di `"..."`
    keduanya tetap escape yang tidak dikenal, dan pesan escape di
    template menyebut keduanya. Spec reference §2 ikut.
  - **`hex fmt`:** tidak perlu diubah; teks template disalin apa adanya,
    termasuk spasi di akhir baris (test baru).
  - **Editor:** TextMate tidak lagi menutup template di akhir baris dan
    mewarnai ``\` `` dan `\$` sebagai escape (fixture dan snapshot
    scope ikut). Tree-sitter sudah membaca template beberapa baris;
    corpus ditambah ``\` ``. Test tree-sitter atas semua file sumber
    juga menemukan celah lama yang tidak terlihat karena test itu
    terlewati tanpa `node_modules`: `return []` dan `return (x)` dibaca
    sebagai `return` yang di-index atau dipanggil (`PageTest.hex`, dari
    T422–T424). Scanner sekarang memulai nilai `return` pada `(` dan
    `[` di baris yang sama; corpus ditambah.
  - **Pewarnaan:** highlighter situs (yang juga dipakai halaman `hex
    doc` di situs) sudah menerima baris baru dan escape; test pasangan
    token untuk template beberapa baris ditambah.
  - **`site/web`:** `sample` dan `prose` di `design.hex` sekarang
    template beberapa baris (dengan ``\` `` dan `\${`) dan fungsi
    `lines` dihapus; golden `design` tidak berubah. `hello` dan
    `errors` di landing page dipindah ke `samples/` oleh T447.
- [x] **T447: Isi file saat compile** (D326). Menurut keputusannya:
  jalur literal dari folder paket, dibaca saat build. Test: e2e dengan
  kedua backend untuk teks dan byte; snapshot error (file tidak ada,
  jalur bukan literal, jalur keluar dari paket), semuanya menunjuk
  panggilannya; mengubah file meng-compile ulang pemakainya
  (`HEX_BUILD_STATS`); `hex publish` membawa filenya; program di landing
  page dibaca dari `samples/` dan test pembandingnya dihapus.

  Catatan hasil (2026-12-12), keputusan D346:
  - **Bahasa:** `Fs.embedText(path)` dan `Fs.embedBytes(path)` di
    `lib/hex/Fs.hex`, juga dalam bentuk `"x"->Fs.embedText`. Checker
    (`check/embed.rs`) mencatat setiap panggilan; jalur harus string
    atau template tanpa `${ }`, tidak absolut dan tidak keluar lewat
    `..`. Menyebut fungsinya tanpa memanggil juga error.
  - **Build:** `hex build` dan `hex test` (`hex-cli/src/embeds.rs`)
    membaca file dari folder `hex.toml` paket file pemanggilnya (atau
    folder file itu sendiri tanpa paket) dan melaporkan di panggilannya:
    file tidak ada, folder, bukan UTF-8 untuk `embedText`, lebih dari
    16 MiB (dengan ukurannya), dan symlink yang keluar dari paket.
    Isinya menjadi objek statis berbentuk string (`Program.strings`
    sekarang byte, jadi `embedBytes` boleh berisi apa saja); kode yang
    memakainya menyebut objek itu, bukan isinya, jadi file yang berubah
    tidak meng-compile ulang fungsi apa pun (cache D69 tetap kena).
  - **`hex dev`** ikut mengawasi file yang dibaca build terakhir, juga
    yang belum ada. **`hex publish`** memasukkan file yang disebut di
    token sumber `src/` (bukan di komentar) ke arsip; paket dependency
    membaca dari foldernya sendiri.
  - **`site/web`:** `Landing.hello` dan `Landing.errors` sekarang
    `Fs.embedText("samples/...")`; fungsi `lines` dan test
    pembandingnya dihapus; golden situs tidak berubah.
- [x] **T448: `hex new` dan `hex init`** (D327). Menurut keputusannya.
  Test: e2e yang membuat paket lalu menjalankan `hex build`, `hex test`
  dan `hex fmt --check` di dalamnya, untuk program dan `--lib`; snapshot
  error (nama yang tidak sah, folder yang sudah berisi `hex.toml`);
  `hex help new`. `/install` dan uji asap rilis (REL5 di
  `docs/plan-release.md`) memakainya.

  Catatan hasil (2026-12-04), hanya `hex-cli` (`src/new.rs`) dan
  `site/web/content/install.md`:
  - **Perintah:** `hex new [--lib] <nama>` membuat folder baru dan
    `hex init [--lib] [--name <nama>]` mengisi folder yang sedang
    dibuka. Isinya `hex.toml` (`name`, `version = "0.1.0"`, `hex`),
    `src/main.hex` (`pub let greeting` dan `pub let main`) dan
    `src/main.test.hex`, dan `.gitignore` (`target/` dan binarynya);
    `--lib` menulis `src/greeting.hex` dan `src/greeting.test.hex` tanpa
    `main`, dan `.gitignore` hanya `target/`. Tanpa `git init` dan tanpa
    templat web. Semua file sudah dalam tata letak `hex fmt`. `hex help
    new`, `hex help init` dan baris di `hex help`.
  - **Pesan error** (status 1, menyebut apa yang bisa dilakukan): nama
    yang bukan nama paket (aturan `[package].name` di `hex.toml`; satu
    test menjaga keduanya tetap sama), folder atau file yang sudah ada
    di `hex new`, `hex.toml` yang sudah ada di `hex init`. Kesalahan
    baris perintah (tanpa nama, opsi tidak dikenal, argumen lebih)
    status 2 dengan baris usage, seperti perintah lain.
  - **Hal yang tidak dijawab D327 dan dipilih di sini** (rinciannya
    kecil; ubah kalau tidak cocok):
    1. `hex init` memberi nama paket dari nama foldernya; kalau itu
       bukan nama yang sah, errornya menyarankan `--name <nama>` (opsi
       itu hanya ada di `hex init`).
    2. Tidak ada yang ditimpa: kalau `hex.toml`, `src/main.hex` atau test
       yang akan ditulis sudah ada, `hex init` menyebut file pertamanya
       dan tidak menulis apa pun. Hanya `.gitignore` yang sudah ada
       dibiarkan apa adanya (tidak ditimpa, tidak ditambah).
    3. `src` dan `target` bukan nama paket yang boleh: binary program
       bernama `src` bertabrakan dengan foldernya.
    4. Nama modul pustaka tetap `greeting` (nama paket seperti `my-lib`
       bukan nama modul); dari paket lain dipakai sebagai
       `MyLib.Greeting.greeting`.
    5. `hex new` gagal menulis → folder yang baru dibuatnya dihapus.
  - **Test** (`tests/new.rs`, tujuh, dan tiga di `new.rs`): paket
    program lalu `hex build`, jalankan binarynya, `hex test` dan
    `hex fmt`; paket `--lib` lalu `hex test` dan `hex fmt`, dan satu
    program dari paket lain yang membangun terhadapnya lewat `path`;
    `hex init` untuk program, `--lib` dan `--name`, dan `.gitignore`
    yang sudah ada; snapshot error (nama tidak sah, folder ada,
    `hex.toml` ada, file di jalan), snapshot kesalahan baris perintah,
    dan snapshot `hex help new` dan `hex help init`.
  - **`hex fmt --check` tidak ada** (`hex fmt` tanpa opsi, D18): test
    menjalankan `hex fmt` dan memeriksa bahwa tidak ada file yang
    berubah.
  - **`/install`** (`site/web/content/install.md`): bagian paket memakai
    `hex new hello`, `hex build`, `hex test` dan menyebut `--lib`;
    halamannya tidak menambah tautan. Uji asap rilis (REL5) tidak
    dikerjakan.
  - **Belum:** baris `hex new` dan `hex init` di tabel perintah overview
    adalah bagian T405 (sesi lain). Di paket `--lib`, `hex build` dan
    `hex doc` berhenti dengan "has no `src/main.hex`" (perilaku yang
    sudah ada, `hex doc` tidak mengenal pustaka).
  - **Verifikasi:** `cargo fmt`, `cargo clippy --all-targets` bersih;
    `cargo test --no-fail-fast` penuh lolos semua, termasuk
    `docs_site_builds`; tanpa codegen atau runtime, jadi tanpa guard
    benchmark dan tanpa cek Linux. Satu build debug, tanpa `--release`.
- [x] **T449: Pesan error di sekitar `open`** (D322 butir 7; WEB7,
  WEB12). Tanpa aturan baru: kalau sebuah nama yang dipakai datang dari
  `open` dan modul itu sendiri mendefinisikan nama yang sama lebih bawah
  di file, pesan errornya menyebut keduanya dengan barisnya (sekarang:
  "`content` has no parameter `~shift`", tanpa menyebut fungsi lokal);
  dan konstruktor lokal yang bertabrakan dengan konstruktor dari `open`
  menyebut `open` yang membawanya. Kalau T404 mengubah aturannya,
  pesannya mengikuti. Test: snapshot untuk kedua kasus, diambil dari
  kode `site/web` yang menemukannya.

  Catatan hasil (2026-12-12), hanya `hex-types` (`resolve.rs`,
  `check/opens.rs`), tanpa aturan baru:
  - **Nilai dari `open`:** resolver mencatat pemakaian nilai yang dibawa
    `open` kalau scope yang sama mendefinisikan nama itu sendiri lebih
    bawah, atau sedang mendefinisikannya di sekitar pemakaian (`let title
    = ... title(t)` tanpa `rec`). Error pertama di panggilan itu (atau di
    nama itu) diberi label di path `open` dan di nama milik file, dan
    help-nya diganti: pindahkan definisinya ke atas atau beri nama lain,
    atau `let rec` untuk kasus kedua. Error berikutnya di panggilan yang
    sama tidak diubah.
  - **Konstruktor:** sesudah T430 konstruktor milik file menang atas yang
    dari `open` (D331 (2) (ii)), jadi tabrakannya tidak lagi error. Yang
    tersisa adalah tempat tanpa tipe yang diharapkan (`Small->rule(...)`,
    `id(Small)`): "mismatched types" yang mengharapkan tipe konstruktor
    dari `open` sekarang menunjuk `open` itu dan menyarankan
    `Html.Css.Selector.Small`.
  - **Test:** dua snapshot checker dengan kode dari `site/web`
    (`content(~shift=...)` di halaman) dan Aurelle (`Small` di
    `button.hex`).

### F7. Replikasi di atas Turso (D312)

Menyentuh `hex-runtime` dan `lib/hex/Turso.hex`, jadi diuji di macOS dan
Linux arm64 per tugas. Fase ini boleh berhenti di T431: Turso masih beta
dan kaitnya bisa berubah, jadi kalau percobaan menunjukkan harganya
tidak sepadan, fase ini berakhir di keputusannya dengan alasan tertulis,
dan itu ditanyakan dulu. Ditanyakan di T431: fase ini lanjut (D334 (l),
Damaera 2026-12-05).

T432 menunggu MD4 di `docs/plan-model.md` (D342 (f), Damaera
2026-12-12): desain D334 diperiksa sebagai model `Formal` dulu, dan
pertanyaan yang ditemukan model dijawab sebelum kodenya.

- [x] **T431: Percobaan dan bentuk replikasi,** sebelum kode, seperti
  T246, dimulai dari catatan T246 di D198. Program kecil di luar repo.
  Dicatat sebagai keputusan dan ditanyakan:
  - letak replikasi: membungkus io (`with_io_impl`, yang terlihat page
    dan `fsync`), mengirim frame log logis `.db-log` mode MVCC, CDC
    (`turso_cdc`), atau `turso::sync` (butuh server di luar crates.io,
    tokio dan hyper);
  - transport dan keamanan antar-node (di atas `Net` dan `Tls`), dan
    salinan awal untuk replica baru;
  - tulis dari replica: ditolak dengan error yang jelas, atau diteruskan
    ke penulis;
  - "baca tulisanku sendiri": replica menunggu posisi log tertentu;
  - siapa penulis dan cara menggantinya (dengan tangan; pemilihan
    otomatis ada di "Belum di M7");
  - hubungan dengan checkpoint, D202 (satu program per file) dan
    migration (`Query.migrate` hanya di penulis);
  - bentuk di `Turso` (pilihan saat `connect`) dan versi crate.

  Bagian stdlib §6 ditulis di sini.

  Catatan hasil (2026-12-04, macOS arm64; keputusannya D334, Damaera
  2026-12-05, semua butir sesuai usulan; angka lengkap di D334):
  - **Percobaan** (di luar repo, dibuang lagi): proyek Rust dengan
    `turso`, `turso_core` dan `turso_sync_engine` `=0.8.4`. Sesi lain
    sedang membangun (load 10 sampai 90), jadi yang dicatat median.
  - **Jalan yang dipilih, log logis MVCC:** koneksi penulis ditandai
    portabel (`set_portable_logical_changes_enabled`), frame `.db-log`
    ditangkap di io (`with_io_impl`: satu `pwrite` dan satu `fsync` per
    commit) dan dikirim apa adanya; replica menerapkannya ke filenya
    sendiri lewat `decode_raw_mvcc_logical_log_to_file`,
    `apply_logical_transactions_file_...` dan `DatabaseReplaySession`
    milik `turso_sync_engine` (sudah di `Cargo.lock`, tanpa tokio dan
    hyper). DDL, `insert`, `update`, `delete` dan checkpoint penulis
    lewat dengan benar.
  - **Dua proses lewat TCP:** lambat (dari `pwrite` log sampai commit
    di replica) p50 1,0 ms pada 75 transaksi/s, 0,31 ms pada 1.334
    (p99 1,4 ms), 0,28 ms pada 27.000 (p99 57 ms); terap 32 sampai 555
    µs per frame; baca lokal p50 25 sampai 70 µs; isi replica sama
    dengan penulis di semua jalan (sampai 16.001 frame).
  - **Biaya di penulis:** sama dengan tanpa replikasi (38 lawan 38 dan
    50 lawan 50 µs per transaksi di 1 thread, 62 lawan 62 dan 87 lawan
    90 di 4 thread), +42 byte log per transaksi.
  - **Replica dimatikan di tengah** (`kill -9`, dua kali): menyambung
    dari posisi yang disimpannya dalam transaksi yang sama dengan
    barisnya; tidak ada baris hilang atau ganda.
  - **Replica baru:** salinan `app.db` (hanya berubah saat checkpoint)
    ditambah frame generasi log yang berjalan: sama dengan penulis.
  - **Yang ternyata tidak bisa:** CDC di mode MVCC (175 naik sampai
    6.272 µs per transaksi dalam 8.000 transaksi, memangkas tidak
    menolong; `change_id` bukan urutan commit, dan batas amannya
    tertahan transaksi yang masih terbuka); byte di lapisan io
    (database yang terbuka tidak melihatnya; buka ulang 7 sampai 43
    ms); frame WAL fisik jalan tetapi hanya di mode WAL dan 13 kali
    byte-nya; `turso::sync` tetap butuh server di luar crates.io; crate
    `turso` tidak membuka koneksi inti, jadi driver pindah ke
    `turso_core` (mengubah D198 P2).
  - **Tidak dicoba, pindah ke tugas berikutnya:** penulis dimatikan di
    tengah (T434), Linux (T432), TLS dan token (T432), log lama sebagai
    file (T432), `commit_ts` sebagai posisi yang naik terus (T434).
- [x] **T432: Driver ke `turso_core`, dan penulis** (D334 (a), (b),
  (c), (d), (e), (k)).
  - Dulu, sendiri: `turso.rs` pindah dari crate `turso` ke
    `turso_core` (`prepare`, `bind_at`, `step`) untuk semua database
    Turso; `turso_core` dan `turso_sync_engine` `=0.8.4` menjadi
    dependency langsung, fitur `sync` tetap mati. Test T247 lolos tanpa
    diubah, di kedua mode. Ukuran binary (hello dan program `Sqlite`,
    macOS dan `--target aarch64-linux`, cara D147) dan A/B tulis Turso
    diukur sebelum lanjut; kalau ukurannya naik berarti, itu ditanyakan.
  - `Turso.connect(url, ~replication=Turso.Writer({listen, token, tls,
    keep}))`: koneksi ditandai portabel; io pembungkus menangkap frame
    `.db-log` sesudah `fsync`-nya; generasi log yang dipotong
    checkpoint disimpan sebagai file di samping database sampai `keep`
    (bawaan 64 MB); replica dilayani dari posisi yang diminta, dan yang
    tanpa file atau posisinya sudah tidak ada mendapat salinan `app.db`
    (checkpoint ditahan selama menyalin) lalu frame sesudahnya.
    Protokol sendiri di atas TCP di thread runtime; `token` dibuktikan
    dengan tantangan HMAC; TLS kalau `tls` diberi. `~replication`
    dengan `~mvcc=false` adalah `Error`.
  - Test: unit test untuk urutan, posisi dan pergantian generasi di
    checkpoint; satu test yang mengunci format "lml3" dan fungsi
    `turso_sync_engine` yang dipakai, supaya kenaikan versi crate gagal
    di sana; dua proses di satu mesin dengan file masing-masing; token
    salah ditolak; biaya tulis dengan dan tanpa `Writer` sama (A/B);
    Linux arm64 `--quick`.

  Catatan langkah pertama (2026-12-17), driver ke `turso_core`:
  - `crates/hex-runtime/src/turso.rs` memakai `turso_core` langsung:
    database dibuka seperti `turso_sdk_kit` membukanya (`PlatformIO`
    atau `MemoryIO` untuk `:memory:`, `DatabaseFile`, `open_async`,
    `DatabaseOpts::new()`), statement lewat `prepare`/`consume_stmt`,
    `bind_at` dan `step_with_waker`. Cache statement per koneksi sendiri
    (64, di-`reset` sesudah dipakai supaya `COMMIT` tidak melihat
    statement yang masih berjalan; yang gagal tidak disimpan). Kode
    error SQLite dipetakan langsung dari `LimboError` dengan teks yang
    sama dengan `turso` dulu; konflik sekarang dikenali dari variant
    `WriteWriteConflict`, bukan teksnya (test
    `a_conflict_has_its_own_error` menggantikan
    `a_conflict_is_told_by_its_text`).
  - **Menunggu:** io dijalankan di dalam `step`; seperti `block_on`
    lama, 64 kali pertama per statement memberi giliran thread, lalu
    park 200 µs, dan waker thread itu mengakhiri park begitu
    `turso_core` membangunkannya. Tanpa waker MVCC turun sekitar 15%;
    tanpa jeda sama sekali CPU tiga kali lipat (berputar).
  - **Dependency:** `turso` diganti `turso_core = "=0.8.4"` dengan fitur
    bawaan dan `pure-rust-crypto` (yang dulu dinyalakan `turso_sdk_kit`;
    tanpa fts dan io_uring). `turso_sdk_kit` dan `turso_sync_sdk_kit`
    hilang dari build; `turso_sync_engine` ditambahkan saat dipakai.
  - **Ukuran** (macOS arm64, program dibangun dengan `hex build`):
    hello debug 2.412.728 → 2.408.904 byte, release 870.488 → 870.440;
    program `Sqlite` debug 5.633.384 → 5.616.680, release 2.905.624 →
    2.905.432; program `Turso` debug 62.499.368 → 60.675.336, release
    19.397.240 → 18.563.352 (−0,8 MB); `libhex_runtime.a` release 75,0
    → 71,7 MB, debug 441 → 417 MB. Tidak ada yang naik.
  - **A/B tulis** (`bench/db/write.sh`, 8 worker, 5 putaran × 3 s,
    median, mesin dipakai sesi lain): Turso MVCC insert 70.651 dan
    70.525 lawan 64.161 txn/s, update 69.066 dan 69.855 lawan 61.293,
    CPU setara; Turso WAL dan `Sqlite` dalam derau.
  - Test T247 (`turso_*` di `tests/package.rs`, dua test migration di
    `tests/db.rs`) lolos tanpa diubah.
  - Verifikasi: `cargo test` penuh di macOS lolos; `bench/check.sh
    --stats-only` tanpa regresi; Linux arm64 `--quick` lolos (1359 test,
    68 binary; image dan volume dibangun ulang dari nol, dengan
    `CARGO_BUILD_JOBS=2` karena linker kehabisan memori). Ukuran di
    `--target aarch64-linux` belum diukur: diukur bersama penulis.

  Catatan hasil (2026-12-17), penulis:
  - **Bentuk** (D348, diputuskan sesuai usulan, 2026-12-19):
    `Turso.Writer({listen, token, tls?, keep?})` dengan `tls` sebuah
    `Tls.context` (seperti `Tls.serve(~context)`) dan `keep` dalam byte;
    `Turso.connect(url, ~replication=...)`. `Turso.replication` berisi
    `Writer` saja; `Replica` datang di T433. Replikasi dengan
    `~mvcc=false`, di memori, dengan token kosong, atau di alamat yang
    tidak bisa didengar adalah `Sql.Connection` dari `connect`.
  - **Log** (`crates/hex-runtime/src/turso/replication.rs`): io pembungkus
    (`WriterIo`) hanya untuk `app.db-log`; tulis yang selesai dan sync
    dicatat, dan yang dikirim hanya sampai sync terakhir. Byte dibaca lagi
    dari file, tidak disalin saat ditulis. Turso membuka file lewat path
    yang di-canonicalize (`/private/var/...` di macOS), jadi penulis
    membandingkan path yang sama.
  - **Generasi:** header dengan salt baru, atau potongan sampai ≤ 56 byte,
    mengakhiri generasi; frame yang sudah di-sync disalin ke
    `app.db-replication/<nomor>.log` sebelum Turso memotong, sampai
    `keep`. File `writer` di sana menyimpan id penulis, generasi dan salt
    header-nya, jadi penulis yang dinyalakan lagi melanjutkan generasinya.
    Log yang bukan miliknya (ditulis tanpa replikasi) di-checkpoint saat
    `connect`: dekoder melewati frame tanpa nama tabel tanpa error, jadi
    frame itu harus masuk `app.db` dulu.
  - **Salinan:** transaksi MVCC memegang kunci checkpoint sepanjang
    umurnya, dan checkpoint otomatis yang tidak mendapat kunci dilewati
    tanpa error. Salinan `app.db` (dan `app.db-wal`, kosong di luar
    checkpoint) dikirim langsung dari file di dalam satu transaksi baca,
    dan replica mulai dari awal generasi yang berjalan.
  - **Kawat:** salam `HEXTURSO`, versi 1 dan nonce dari kedua sisi; HMAC
    SHA-256 (`ring`) atas kedua nonce, dua arah; lalu pesan bertanda dan
    berpanjang. Frame dikirim utuh, sampai 1 MB per pesan, dengan benih
    CRC frame sebelumnya; kalau diam, posisi penulis tiap 1 s. TLS lewat
    rustls; `Tls.context` dipinjam fungsi `#[export]` lewat `HexOpaque`
    baru di `tls.rs`.
  - **Dependency:** `turso_sync_engine = "=0.8.4"` (juga menyalakan
    `conn_raw_api` di `turso_core`, yang dibutuhkan tanda portabel) dan
    `genawaiter` (sekarang hanya test; penerap T433). Keduanya sudah
    terunduh sejak D334; `Cargo.lock` +78 baris.
  - **Test** (runtime `turso::replication`, 11 test): pesan dan HMAC;
    frame utuh; log urut, posisi naik di tiap commit, generasi disimpan
    saat checkpoint, dan penulis yang dinyalakan lagi melanjutkannya;
    `keep` 0 membuang generasi; transaksi menahan checkpoint; replica test
    yang menerapkan lewat `decode_raw_mvcc_logical_log_to_file` dan replay
    session (DDL, index, `alter`, transaksi beberapa baris, `update`,
    `delete`, blob, checkpoint, sambung lagi dari posisinya, salinan baru
    sesudah checkpoint), yang sekaligus mengunci format "lml3" (header
    versi 3); token salah; TLS; error `connect`; log tanpa replikasi; dua
    proses (binary test dijalankan lagi sebagai penulis yang menulis dan
    checkpoint, replica menyambung ulang di tengah; jumlah dan jumlah id
    sama). hex-cli `turso_writer_from_hex`: API Hex, polos dan TLS.
  - **Ditemukan:** `apply_logical_transactions_file_..._excluding_client_txns`
    dengan id client `""` membuang semua transaksi penulis (origin-nya
    kosong); T433 memakai id lain.
  - **Biaya tulis** (mesin dipakai sesi lain, load average 15 sampai 24,
    jadi angkanya kasar): `bench/db/write.sh` dengan `ENGINES="turso
    turso-writer"` (mesin baru `turso-writer`: penulis tanpa replica),
    empat kali berselang-seling, 8 worker: `insert` 56,2/54,6/60,8/63,8
    ribu lawan 51,3/50,8/55,2/55,1 ribu txn/s (penulis 7 sampai 14% lebih
    lambat di keempatnya), `update` 50,3/55,8/64,9/47,1 lawan
    54,4/48,3/65,6/50,0 (dalam derau). Satu thread, 3.000 `insert` per
    jalan, 12 jalan berselang-seling dalam satu proses: median 37,0 µs
    biasa, 38,5 µs penulis, 38,9 µs koneksi portabel tanpa io pembungkus.
    Jadi io pembungkus tidak terukur; selisihnya dari log portabel (+42
    byte per transaksi, jadi checkpoint sekitar sepertiga lebih sering),
    seperti D334 (87 lawan 90 µs di 4 thread). Diulang di mesin tenang
    bersama cek akhir F7.
  - **Ukuran** (`hex build`, macOS arm64; langkah pertama → sekarang):
    hello debug 2.408.904 → 2.405.560, release 870.440 → 871.112; program
    `Sqlite` debug 5.616.680 → 5.612.200, release 2.905.432 → 2.906.136;
    program `Turso` debug 60.675.336 → 63.963.992, release 18.563.352 →
    19.388.792 (+0,83 MB, kembali ke angka sebelum langkah pertama:
    `conn_raw_api` dan jalur penulis ikut setiap program `Turso`);
    program dengan `Writer` 19.406.056. `libhex_runtime.a` release 71,7 →
    72,1 MB. `--target aarch64-linux` (runtime release, `hex build` tanpa
    `--release`; sebelum T432 → sekarang): hello 1.485.264 → 1.432.336,
    `Sqlite` 3.274.720 → 3.221.856, `Turso` 15.585.872 → 15.542.416,
    `Writer` 15.542.992; arsip runtime 106,0 → 100,8 MB.
  - **Verifikasi:** `cargo test` penuh di macOS lolos
    (`HEX_REQUIRE_TEXTMATE=1`; tiga kegagalan run pertama diperbaiki dan
    diulang); `cargo fmt`, `cargo clippy --all-targets` bersih;
    `bench/check.sh --stats-only` tanpa regresi. Linux arm64 `--quick`
    belum: run pertama gagal di linker karena disk Mac penuh, lalu
    penyimpanan Docker rusak (I/O error di image `hex-linux:arm64`);
    diulang sesudah Docker dinyalakan ulang, bersama T433 dan T434.
- [x] **T433: Replica** (D334 (a), (e), (f), (j)).
  `Turso.Replica({writer, token, tls})`: salinan awal di dalam
  `connect`; frame diterapkan lewat dekoder dan replay session
  `turso_sync_engine`, beberapa frame per transaksi kalau menumpuk,
  dengan posisi disimpan dalam transaksi yang sama; koneksi program
  memakai `PRAGMA query_only`, dan tulis adalah `Sql.Database` dengan
  kode `SQLITE_READONLY` yang menyebut alamat penulis; `busy_timeout`
  pada koneksi penerap dan pembaca (tanpa itu baca gagal "Database is
  busy" saat menerap); `Query.migrate` di replica tidak menjalankan
  apa-apa dan menunggu migration binary-nya datang lewat log (5 s, lalu
  `HEX_MIGRATION`). Test: baris yang ditulis di penulis terbaca di
  replica; DDL dan migration yang datang lewat log; tulis di replica;
  replica baru pada penulis yang sudah berisi dan sudah checkpoint;
  baca lokal berjalan selama menerap.
  - **Catatan hasil (2026-12-17):** `Turso.Replica({writer, token,
    tls?})`, dengan `tls?: Turso.trust` (`{ca?, servername?}`) dan rincian
    lain di D349 (diputuskan sesuai usulan, 2026-12-19). Kode di
    `crates/hex-runtime/src/turso/replica.rs`: tempat replica di tabel
    `hex_replication` filenya, ditulis lewat koneksi replay session
    sebelum `COMMIT`-nya; salinan diterima ke `app.db.copy` lalu
    di-rename sebelum Turso membuka file; satu thread `hex-turso-follow`
    menerima pesan dan menerapkan tiap pesan frame (sampai 1 MB, berapa
    pun transaksinya) sebagai satu transaksi; transaksi hasil dekode di
    file memori, bukan di disk. Koneksi program memakai
    `set_query_only(true)`, dan pesan Turso "in query_only mode" diubah
    menjadi `SQLITE_READONLY` "this database is a replica: writes go to
    its writer, at ...". Sesudah mengikuti, pesan `Copy` dari penulis
    (tempatnya sudah tidak disimpan) atau id penulis lain menghentikan
    replica dengan alasannya; baca tetap jalan. Penulis yang tidak
    terjangkau: dicoba lagi tiap 0,1 s sampai 5 s, berlipat dua.
    `Query.migrate` di replica memanggil field opsional baru
    `Sql.t.migrated`, yang di runtime menunggu baris `hex_migrations`
    sampai 5 s (bangun saat replica menerapkan), lalu `HEX_MIGRATION`
    yang menyebut alamat penulis.
  - **Test:** `turso/replica/follows.rs` (8: baris, DDL dan checkpoint
    lewat log; tulis ditolak di luar dan di dalam transaksi; replica
    lanjut dari tempatnya melewati checkpoint, dan terbuka tanpa
    penulis; salinan penulis 4.000 baris sesudah checkpoint; empat
    pembaca selama 2.000 tulis tanpa satu baca gagal dan hitungan tidak
    pernah mundur; migration lewat log dan batas 5 s; token salah, tanpa
    file dan tanpa penulis, memori; TLS dengan `ca` dan `servername`, dan
    nama atau otoritas yang salah), dan `a_replica_waits_for_the_writers_migrations`
    di `hex-cli/tests/db.rs` (program Hex: penulis dan replica,
    `Query.migrate` keduanya lewat `Task.both`, baca di replica, tulis
    ditolak, `~mvcc=false`).
  - **Verifikasi:** `cargo test` penuh di macOS lolos
    (`HEX_REQUIRE_TEXTMATE=1`); `cargo fmt`, `cargo clippy --all-targets`
    bersih; `bench/check.sh --stats-only` tanpa regresi. Linux arm64
    `--quick` belum (Docker masih rusak, lihat T432).
- [x] **T434: Posisi, status dan gagal** (D334 (g), (h), (i)).
  `Turso.position`, `Turso.Position.toString` dan `fromString`,
  `Turso.waitFor(db, position, ~timeout)`; isinya id penulis dan
  `commit_ts` frame, sesudah diperiksa bahwa `commit_ts` naik terus
  melewati checkpoint dan nyala ulang (kalau tidak: penghitung
  sendiri). `Turso.replication(db)`: peran, posisi, alamat penulis,
  tersambung atau tidak, posisi penulis yang terakhir diketahui, dan
  replica yang tersambung. Perilaku saat gagal: replica putus dan
  menyambung lagi dengan jeda yang membesar; penulis dimatikan
  (`kill -9`) dan dinyalakan, lalu melayani lagi dari log di disk;
  frame terpotong atau checksum salah; replica yang tertinggal
  melewati `keep` berhenti mengikuti dan statusnya mengatakannya;
  ganti penulis lewat nyala ulang, dengan replica yang menolak frame
  penulis lain tanpa salinan baru. Test: tiap kegagalan dengan proses
  sungguhan; tidak ada baris yang hilang atau ganda sesudah menyambung
  lagi; `waitFor` sesudah tulis di penulis. Cek Linux penuh di akhir
  fase (D47).
  - **Catatan hasil (2026-12-17):** rinciannya di D350 (terbuka,
    usulannya dipakai). Posisi adalah id penulis, generasi dan offset,
    bukan `commit_ts`: generasi sudah disimpan penulis dan naik di setiap
    checkpoint, jadi ini "penghitung sendiri" D334 (g), dan posisi
    penulis dan replica langsung bisa dibandingkan. Teksnya
    `<id>.<generasi>.<offset>`. Pesan `At` penulis sekarang berarti
    "semua log sampai sini sudah dikirim" (sebelumnya posisi penulis saat
    itu, yang bisa di depan apa yang dikirim), dan dikirim segera saat
    generasi berganti, jadi `waitFor` posisi penulis sesudah checkpoint
    tidak menunggu detak 1 s. `Turso.position`, `waitFor` dan
    `replication` sampai ke runtime lewat `PRAGMA hex_position`,
    `hex_wait_for`, `hex_replication` dan `hex_replicas`, yang dicegat
    `turso_execute` sebelum Turso. Penulis mencatat replica yang
    tersambung dan sejauh mana dikirimi. Penulis yang ditutup
    (`Sql.close`) mengirim sisa lognya ke tiap replica dulu, dan `close`
    menunggunya sampai 5 s (`turso_close` jadi `blocking`); fungsi yang
    menahan checkpoint memegang database lewat `Weak`, jadi thread
    replica tidak menahan file sesudah `close`.
  - **Test:** `turso/replica/fails.rs` (8): `waitFor` sesudah tiap tulis
    dan sesudah checkpoint (di bawah 500 ms), waktu habis, posisi penulis
    lain di kedua sisi, status kedua sisi dan daftar replica; penulis
    ditutup lalu dibuka lagi di alamat yang sama, replica membaca selama
    itu dan menyambung lagi; replica yang tertinggal melewati `keep` (0)
    berhenti dengan alasannya dan mengambil salinan saat dinyalakan
    lagi; penulis lain di alamat yang sama tidak diikuti, dan diikuti
    dari salinan sesudah nyala ulang; frame yang checksum-nya salah atau
    terpotong ditolak tanpa mengubah baris atau tempat; penulis di
    proses sendiri dibunuh `kill -9` dua kali sambil menulis dan
    dinyalakan lagi, dan replica berakhir dengan semua barisnya, tidak
    ada yang ganda (`count`, `sum`); penulis yang ditutup mengirim
    sisanya. Program Hex di `db.rs` memakai `position`,
    `Position.toString`/`fromString`, `waitFor` dan `replication`.
  - **Verifikasi:** `cargo test` penuh di macOS lolos
    (`HEX_REQUIRE_TEXTMATE=1`; satu kegagalan, `pub module Position`
    tanpa doc, diperbaiki dan test-nya diulang); `cargo fmt`, `cargo
    clippy --all-targets` bersih; `bench/check.sh --stats-only` tanpa
    regresi. Linux arm64 `--quick` belum (Docker masih rusak); cek Linux
    penuh F7 di akhir fase.
  - **Perbaikan sesudah simulasi autoscale (2026-12-18, D362):** dua
    sandbox gVisor di VM platform (writer dan replica, masing-masing
    dengan volume), min 0 max 2, tidur lewat `runsc checkpoint`, SIGTERM
    atau SIGKILL. Tidak ada tulisan yang dijawab 200 yang hilang, tetapi
    replica tanpa file yang menyala saat writer tidur langsung `Error`,
    dan replica yang tidur 40 s baru menyusul sekitar 7 s sesudah
    bangun (`waitFor` habis). Sekarang replica tanpa file mencoba writer
    sampai 30 s; writer diam 3 s dianggap pergi (dulu 10 s); `waitFor`
    yang tertinggal dengan writer diam 2 s langsung menyambung ulang.
    Test baru di `fails.rs`: koneksi yang dibekukan relay (seperti mesin
    yang di-suspend) diganti dalam batas `waitFor`, juga tanpa
    `waitFor`; writer yang baru start 300 ms sesudah replica tanpa file.
    Di simulasi, tunggu 40 s turun dari habis-waktu menjadi 117 ms, dan
    replica baru saat writer tidur (alamat replikasi lewat proxy yang
    membangunkan) siap dalam 2 s. 11 putaran sesudahnya (sekitar 47.500
    tulisan, ketiga mode) tanpa tulisan hilang dan dengan isi replica
    sama dengan writer. Satu putaran mode kill, yang berjalan bersama
    `cargo test` penuh (load average sekitar 90), punya 7 baca
    `x-position` yang gagal 500 di tengah burst; isi errornya tidak
    tercatat, dan 5 ulangan dengan isi error dicatat bersih.
    Verifikasi: `cargo test` penuh lolos (`HEX_REQUIRE_TEXTMATE=1`), fmt
    dan clippy bersih, `bench/check.sh --stats-only` tanpa regresi; Linux
    arm64 `--quick` belum (Docker).
  - **Replica yang belum siap (2026-12-18, D363, diputuskan Damaera):**
    `connect` di replica kembali setelah replica menyusul writer, dalam
    batas 30 s D362, jadi program tidak melayani apa-apa sebelum siap;
    replica berfile yang writer-nya tidak terjangkau tetap dibuka dengan
    datanya, tidak siap. `Turso.status` mendapat `ready` (tersambung,
    writer sudah mengatakan semuanya terkirim, dan terdengar dalam 3 s),
    untuk health check. Writer mengirim `At` begitu replica menyusul ujung
    lognya, tidak menunggu detak. Test
    `a_replica_is_ready_once_it_is_as_far_as_its_writer` (sekitar 3 MB
    tertinggal: siap dan lengkap saat `connect` kembali, gagal kalau
    penantiannya dimatikan; tidak siap saat writer pergi; dibuka tanpa
    writer sesudah batasnya, tidak siap; siap lagi saat writer kembali),
    dan program Hex di `db.rs` membaca `ready`. Di VM platform (demo
    dengan `/healthz`): replica yang start ulang saat writer tidur
    menunggu 30 s lalu melayani data lama dengan 503, dan 200 begitu
    writer bangun. Replica yang di-restore dari suspend sempat melapor
    siap dari keadaan lamanya; syarat "terdengar dalam 3 s" ditambahkan
    untuk itu, tetapi belum dicek ulang di gVisor (VM platform dimatikan
    sesi lain). Verifikasi: `cargo test` penuh lolos, fmt dan clippy
    bersih, `--stats-only` tanpa regresi; Linux arm64 `--quick` belum.
  - **`Http.fetch` dengan `connection: close` (2026-12-18):** ditemukan
    oleh demo `examples/turso-app` (writer dan replica sebagai app
    platform, `verify.sh` 40 cek lolos, juga diulang di sesi ini). Klien
    membuang header `connection` dari request dan tetap menyimpan
    koneksinya, jadi lewat proxy yang meneruskan TCP mentah (Edge
    platform) koneksi lama terpaku ke proses yang sudah di-checkpoint.
    Sekarang request dengan `connection: close` mengirimnya dan
    koneksinya tidak disimpan, seperti `fetch` Node. Test
    `fetch_with_connection_close_opens_a_new_connection` (gagal tanpa
    perbaikannya: satu koneksi untuk semuanya) dan unit test
    `a_request_that_says_close_is_sent_with_it`. Verifikasi: `cargo test`
    penuh lolos, fmt dan clippy bersih, `--stats-only` tanpa regresi.
  - **Linux arm64 `--quick` (2026-12-18, di `d928262`):** lolos, 1395
    test, 0 gagal. Ini menutup cek Linux yang tertunda untuk T432, T433,
    T434, D362, D363 dan perbaikan `Http.fetch` di atas. Cek Linux penuh
    (arm64 dan x86-64) tetap di akhir fase.

Cek akhir fase F7 (2026-12-18, pada `4dc7fb0`): `bench/check.sh` penuh
di macOS, Linux arm64 penuh (1399 lolos) dan x86-64 penuh (1704 lolos;
3 gagal dari emulator), tanpa regresi dari kode. Baris yang lebih lambat
di macOS adalah derau, dibuktikan dengan A/B langsung terhadap compiler
sebelum T432. `--stats-only` yang dicatat di T432 sampai perbaikan
`fetch` ternyata mengukur arsip runtime dari sebelum T432; cek ini
mengulangnya dengan runtime yang benar, tanpa regresi. Penulis Turso
2 sampai 4% lebih lambat untuk `insert`, `update` dalam derau. Cross
build x86-64 tidak selesai di emulator (`zig cc` di bawah Rosetta).
Rinciannya di `docs/bench/m7.md`, "Cek akhir fase F7".

### F7b. Dukungan editor diterbitkan (D314)

Ditambahkan 2026-12-02 atas permintaan Damaera. Hanya menyentuh
`editors/`, skrip dan dokumen; tidak ada crate compiler yang berubah.
`hex lsp` tidak diterbitkan terpisah: ia bagian `hex`, jadi sampai `hex`
bisa di-install (rilis publik, lihat "Belum di M7") LSP hanya jalan bagi
yang mem-build `hex` dari repo, dan ekstensi mengatakannya. Menerbitkan
ke marketplace dan membuka pull request ke repo orang lain dilakukan
dengan akun Damaera dan atas persetujuannya per kali; tugas di sini
menyiapkan paket, skrip dan isinya.

- [x] **T437: Ekstensi VS Code siap terbit.** `editors/vscode/`:
  README berbahasa Inggris (pewarnaan, LSP, cara mendapat `hex`),
  lisensi, ikon dan `CHANGELOG`; klien LSP dibundel menjadi satu file;
  `hex` dicari di `hex.serverPath`, `~/.hex/bin/hex`, lalu `PATH`
  (pencarian `target/debug/hex` hanya untuk repo Hex sendiri); kalau
  `hex` tidak ada, pewarnaan tetap jalan dan satu pesan menaut ke
  `/install`. `scripts/vscode-package.sh` menulis `.vsix`. Alat kerja
  baru (`@vscode/vsce`, bundler) ditanyakan dulu. Test: unit test
  pencarian `hex`; skrip memeriksa isi `.vsix` (grammar, konfigurasi,
  kode klien, tanpa sumber dan `node_modules` yang tidak perlu); dan
  ekstensi dipasang dari `.vsix` di VS Code dan Cursor sekali, dengan
  daftar periksa di README.

  Catatan hasil (2026-12-04):
  - **Alat kerja baru, ditanyakan dan disetujui Damaera sekali:**
    `@vscode/vsce` (membungkus `.vsix`), `esbuild` (satu file klien),
    `vscode-textmate` dan `vscode-oniguruma` (untuk T438), semuanya
    `devDependencies` di `editors/vscode`; `vscode-languageclient`
    pindah ke sana juga karena dibundel. Tidak ada dependency Rust baru.
  - **Pencarian `hex`** ada di `src/server.ts`, terpisah dari VS Code
    supaya bisa dites: `hex.serverPath` (kalau diisi dan salah, pesan
    menyebut setting itu dan tidak ada yang lain dicoba), `target/debug`
    lalu `target/release` hanya di folder yang repo Hex sendiri
    (`crates/hex-cli/Cargo.toml` ada) *dan* dipercaya
    (`workspace.isTrusted`: folder asing bisa berisi program bernama
    itu), `~/.hex/bin/hex`, lalu `hex` di `PATH` yang lebih dulu ditanya
    `hex lsp --help` karena program lain juga bernama `hex` (Elixir).
    Urutan repo di depan `~/.hex/bin` adalah pilihan saya: rencana hanya
    menyebut tiga yang lain. 13 test, termasuk Windows dan `isHex`
    dengan skrip sungguhan.
  - **Tanpa `hex`:** pewarnaan jalan, satu pesan dengan tombol ke
    `https://hex.sh/install`. Alamat itu baru ada saat situs terbit
    (D251); sebelum itu tombolnya membuka halaman kosong.
  - **Paket:** `scripts/vscode-package.sh` menulis
    `target/vscode/hex-0.1.0.vsix` (10 file, 92 KB; klien 350 KB
    di-minify), lalu `scripts/vscode-check-vsix.sh` memeriksa isinya
    (daftar file yang boleh ada, `dist/extension.js` tidak lagi
    `require` `vscode-languageclient`, `package.json` hanya menyebut
    file yang ada dan tanpa `dependencies`). `test/vsix.test.mjs`
    menjalankan keduanya dan lima kasus rusak (sumber, `node_modules`,
    tanpa grammar, klien tidak dibundel, `dependencies`). Versi 0.1.0
    (tadinya 0.0.1) supaya sama dengan `CHANGELOG`.
  - **Dokumen:** README berbahasa Inggris, `CHANGELOG.md`, ikon
    (`media/icon.png`, digambar `media/make-icon.mjs` tanpa pustaka
    gambar; sumbernya `icon.svg`), dan `LICENSE`. `editors/README.md`
    (tidak ikut paket) memuat cara kerja dan daftar periksa tangan.
  - **Pemeriksaan tangan:** dikerjakan sebagian. Paket yang sama
    berhasil dipasang oleh VS Code dan Cursor (`--install-extension`
    ke folder ekstensi dan data sementara, jadi editor Damaera tidak
    tersentuh) dan keduanya menaruh semua file. **Belum:** membuka
    editor pada `examples/m1` (pewarnaan, diagnostik, hover, definisi,
    format) dan jalur tanpa `hex`; tidak ada layar yang bisa saya lihat.
    Itu milik Damaera, dengan daftar periksa dan perintahnya di
    `editors/README.md`.
  - **Terbuka untuk Damaera (T439):** nama penerbit (`hex` di
    `package.json` belum tentu tersedia); `LICENSE` ekstensi menulis
    "Copyright (c) the Hex authors", memuat MIT dan hanya menaut ke teks
    Apache-2.0, karena repo belum punya file lisensi sama sekali meski
    `Cargo.toml` menyebut `MIT OR Apache-2.0`; tidak ada `repository`
    di `package.json` karena repo tidak punya remote (vsce dipanggil
    dengan `--allow-missing-repository`).
  - **Symlink lama:** `~/.cursor/extensions/hex.hex-0.0.1` menaut ke
    `editors/vscode` dan sekarang memuat `dist/extension.js`, yang
    dibangun `npm run build` (tidak di-commit): jalankan sekali.
- [x] **T438: Grammar TextMate yang dijaga.**
  `syntaxes/hex.tmLanguage.json` mencakup reference §1 dan yang ada
  sekarang: kata kunci, angka dengan akhiran, string dan interpolasi
  `${}` bersarang, komentar dan doc comment, dekorator dan atribut
  derive, variabel tipe, konstruktor dan modul. Test: setiap file `.hex`
  di `examples/` dan `lib/` di-tokenize dengan grammar itu dan
  dibandingkan dengan lexer `hex-syntax` untuk kata kunci, string,
  komentar dan angka, supaya grammar tidak diam-diam tertinggal dari
  bahasa; snapshot scope untuk satu file contoh. Tugas M7 yang mengubah
  sintaks (T406, T429, T430) memperbarui grammar ini dan grammar T440
  di tugasnya sendiri.

  Catatan hasil (2026-12-04):
  - **Grammar ditulis ulang menurut reference §1 dan lexer.** Yang
    salah di versi lama: `///` diwarnai sebagai doc comment, padahal
    hanya `/** */` dan `/*** */` yang mendokumentasikan (D103), dan
    `/**/` serta `/**** */` adalah blok biasa; `|>` (bukan operator
    Hex) ada, sedangkan `+%`, `-%`, `*%`, `...` dan `=` tidak; angka
    `0o`, `0b`, `1e9` tanpa titik dan akhiran sesudah `0x` tidak
    dikenal; escape `\r` dan `` \` `` dianggap sah, padahal lexer
    menolaknya; string yang tidak tertutup menelan sisa file (D23: berakhir
    di ujung baris); `${ }` tidak mengenal `{ }` bersarang. Ditambah:
    doc comment, nama dekorator bertitik (`@Json.key`), nama tipe,
    trait dan modul sesudah `type`, `trait`, `module`, `open` dan
    `include`, nama modul sebelum titik, label `~nama`, dan pemanggilan.
  - **Test** `crates/hex-syntax/tests/textmate.rs`, empat test, satu
    crate, tanpa suite penuh: (1) 127 file `.hex` di `examples/` dan
    `lib/` ditambah fixture `tests/textmate/syntax.hex` (setiap token
    reference §1, termasuk komentar bersarang, `${ }` bersarang, Unicode)
    di-tokenize oleh grammar lewat `editors/vscode/test/tokenize.mjs`
    (`vscode-textmate` dan Oniguruma, mesin VS Code sendiri) dan
    dibandingkan byte demi byte dengan lexer `hex-syntax` untuk
    kata kunci, string, char, angka dan komentar; (2) setiap kata
    cadangan di reference §1 adalah kata kunci di grammar, supaya kata
    baru yang belum dipakai di file mana pun tetap tertangkap; (3)
    snapshot scope fixture (`textmate__scopes.snap`, insta); (4)
    fixture tidak punya error lexer. Diuji dengan mematahkan grammar
    (`while` dihapus): test gagal dan menyebut file dan barisnya.
  - **Hasil pertama:** perbandingan langsung menemukan satu selisih,
    `0xffu32` (akhiran sesudah `0x` salah dilewatkan). Dua file
    dilewati karena lexer menolaknya, `lib/core/float.hex` dan
    `integer.hex`: isinya penanda templat `#float`/`#f32`, bukan Hex;
    test menyebutnya.
  - **Tanpa Node atau tanpa `npm ci`, test menyatakan dilewati** dan
    lolos, supaya mesin yang hanya punya Rust (Docker Linux di
    `linux.sh`) tidak gagal; `HEX_REQUIRE_TEXTMATE=1` mengubahnya jadi
    gagal, untuk mesin yang memang harus memeriksanya. Cek Linux
    penuh di akhir fase sebaiknya memasang Node dan mengaturnya.
  - **Snapshot** memakai fixture, bukan salah satu file di `examples/`,
    supaya perubahan contoh tidak memecahkannya.
- [ ] **T439: Terbit ke Marketplace VS Code dan Open VSX.** (Pindah ke
  REL21 di `docs/plan-release.md`; D385.) Nama
  penerbit dicatat sebagai keputusan (`hex` di `package.json` belum
  tentu tersedia). `scripts/vscode-publish.sh` menerbitkan `.vsix` yang
  sama ke keduanya, dengan token dari environment dan tidak pernah di
  repo. Versi ekstensi berjalan sendiri sampai `hex` punya versi rilis.
  Diterbitkan begitu T437 dan T438 selesai (D314 (c2)). Test: skrip
  dengan `--dry-run` di test; sesudah terbit, ekstensi dipasang dari
  kedua tempat dan dicoba pada `examples/m1/`.
- [x] **T440: Grammar tree-sitter.** Dimulai dengan keputusan letaknya
  (Zed, nvim-treesitter dan Helix mengambil grammar dari repo git dengan
  alamat dan revisi), apakah `parser.c` hasil generator di-commit, dan
  alat `tree-sitter` sebagai dependency kerja; ditanyakan dulu. Lalu
  `grammar.js` dan query (`highlights`, `indents`, `injections`,
  `locals`). Test: korpus tree-sitter; setiap file `.hex` di `examples/`
  dan `lib/` terurai tanpa simpul `ERROR`; test query highlight; dan
  file yang ditolak parser Hex tidak membuat grammar macet.

  Catatan hasil (2026-12-05):
  - **Keputusan (Damaera, 2026-12-05):** grammar di repo ini, di
    `editors/tree-sitter-hex/`; `src/parser.c` hasil generator di-commit
    (editor mengompilasinya tanpa CLI); `tree-sitter-cli` 0.25.10 jadi
    devDependency di folder itu, terkunci di `package-lock.json`. ABI 14
    (`--abi 14`, bukan 15 bawaan): runtime editor yang lebih lama belum
    membaca 15. Repo ini belum punya remote, jadi editor yang butuh repo
    git sendiri mengambilnya dari repo yang dipecah di T441, isinya sama.
  - **Isi:** `grammar.js` (mengikuti `parser.rs`, lebih longgar: pohon
    untuk kode setengah jadi), `src/scanner.c`, empat query, 77 kasus
    korpus di `test/corpus/` dan 82 pernyataan highlight di
    `test/highlight/`. Scanner membaca yang tidak bisa dibaca token:
    komentar blok bersarang dan doc comment (`/**` dan `/***`, bukan
    `/**/`, `/***/`, `/****`), teks template (spasi di tepi tetap
    teks), dan dua hal yang di Hex ditentukan baris: `(` atau `[` di
    baris yang sama adalah panggilan atau indeks, di baris berikutnya
    awal pernyataan; `return` mengambil nilai hanya kalau nilainya
    mulai di baris yang sama. `x->f(a)` menjadi satu `pipe_expression`
    (argumennya milik pipa, bukan `call_expression` atas pipa), dan
    `->Array.map` satu `pipe_path`.
  - **Test** `crates/hex-syntax/tests/treesitter.rs`, enam test, satu
    crate: (1) `src/` yang di-commit sama dengan hasil `generate`;
    (2) `tree-sitter test` (korpus dan highlight) lolos; (3) empat query
    dikompilasi; (4) 127 file `.hex` di `examples/` dan `lib/` yang
    diterima `hex-syntax` terurai tanpa `ERROR`/`MISSING`; (5) 697
    sumber rusak (file asli dipotong di sepertiga dan dua pertiga,
    kurung atau kutip hilang, `=>` jadi `=`) yang ditolak `hex-syntax`
    tetap menghasilkan pohon, dalam 0,4 detik, tanpa macet atau mati
    (629 punya simpul `ERROR`, sisanya longgar diterima); (6) setiap
    kata cadangan reference §1 adalah kata kunci grammar. Tanpa Node,
    `npm ci` di folder itu atau `cc`, test menyatakan dilewati;
    `HEX_REQUIRE_TREESITTER=1` mengubahnya jadi gagal (cek Linux di
    akhir fase sebaiknya mengaturnya).
  - **Hasil pertama:** perbandingan dengan file asli menemukan dua hal
    yang diperbaiki sebelum test lolos: `` ` `` bersarang di dalam
    `${ }` (teks template yang diawali spasi ikut dilewati sebagai
    extras, jadi `in this` terbaca sebagai kata kunci `in`; sekarang
    teksnya dibaca scanner), dan `xs->Array.map(f)->Array.length` yang
    terbaca `(x->Array).length` pada beberapa susunan.
  - **Dilewati:** `lib/core/float.hex` dan `integer.hex` (penanda
    `#float`, bukan Hex) dan fixture TextMate `syntax.hex` (deretan
    token, bukan program); test menyebutnya.
  - **Query** memakai nama nvim-treesitter; saat dua pola menangkap node
    yang sama, yang ditulis **terakhir** menang (itu aturan CLI dan
    nvim-treesitter), jadi `highlights.scm` berjalan dari umum ke
    khusus. Zed dan Helix punya nama sendiri untuk beberapa capture:
    T441 memetakannya di berkas tiap editor. `indents.scm` tidak
    menjorok isi `switch` (cabangnya mulai di kolom `switch`, seperti
    tulisan `hex fmt`).
  - **Belum:** tidak ada editor yang diuji dengan grammar ini (T441);
    `hex fmt` dan grammar tidak dibandingkan untuk indentasi.
- [ ] **T441: Zed, Neovim dan Helix.** (Pengajuan dan cek manual pindah
  ke REL21 di `docs/plan-release.md`; D385.) Untuk tiap editor: bahasa `hex`
  dengan grammar T440 dan `hex lsp` sebagai language server.
  - Zed: ekstensi (`extension.toml`, konfigurasi bahasa, query),
    diajukan ke daftar ekstensi Zed.
  - Neovim: entri `nvim-lspconfig` dan `nvim-treesitter`, diajukan ke
    kedua repo itu; sampai diterima, potongan konfigurasi di dokumen.
  - Helix: entri `languages.toml` dan query, diajukan ke Helix; sampai
    diterima, potongan konfigurasi di dokumen.

  Test: potongan konfigurasi di dokumen dicek test (nama perintah dan
  jalur query ada); tiap editor dicoba sekali pada `examples/m1/` dengan
  daftar periksa (pewarnaan, diagnostik, hover, definisi, format).

  Catatan hasil (2026-12-23), sebagian: semuanya siap dan diuji, kecuali
  pengajuan dan pemeriksaan tangan.
  - **Keputusan (Damaera, 2026-12-23):** disiapkan sekarang dan diajukan
    nanti: `github.com/hex-dot-sh/hex` belum publik, padahal Zed,
    nvim-treesitter dan Helix mengambil grammar dari repo git publik
    dengan revisi. Helix dipasang (`brew install helix`, 25.07.1) untuk
    mencobanya. `zed_extension_api` 0.7 disetujui sebagai dependency
    ekstensi Zed saja (di luar workspace: `exclude = ["editors/zed"]`).
  - **Zed** (`editors/zed/`): `extension.toml` dengan grammar dari repo
    ini (`path = "editors/tree-sitter-hex"`, `rev` sebuah commit yang
    memuatnya), `languages/hex/` (konfigurasi, highlights, brackets,
    indents, outline tanpa `let` lokal, injections), dan `src/lib.rs`
    yang menjalankan `hex lsp` (setting `lsp.hex-lsp.binary`, `PATH`,
    lalu `~/.hex/bin/hex`). Ter-compile ke `wasm32-wasip2` (300 KB),
    seperti yang dilakukan Zed. Belum dipasang di Zed: tidak ada layar.
  - **Neovim** (`editors/neovim/`): folder runtimepath tanpa plugin untuk
    0.11+: `plugin/hex.lua` (filetype, `vim.lsp.config` dan
    `vim.lsp.enable`, `vim.treesitter.start`), `build.sh` yang
    meng-compile `parser/hex.so`, dan `queries/hex` sebagai link ke query
    grammar. Entri nvim-lspconfig dan nvim-treesitter menunggu repo
    publik.
  - **Helix** (`editors/helix/`): tabel `languages.toml` (grammar dari
    `path` sampai repo publik; bentuk `git` dengan `subpath` tertulis di
    komentarnya) dan `queries/hex`. Helix 25.07 membaca pola seperti
    nvim-treesitter (yang belakang menang; query Rust-nya sendiri dimulai
    dengan `(identifier) @variable`), jadi highlights dan locals Helix
    dan Zed adalah query T440 dengan nama capture editornya, urutan sama.
    `indents.scm` dan `textobjects.scm` milik Helix sendiri.
  - **Dokumen:** README per editor, `editors/README.md` (daftar periksa
    tangan untuk ketiganya), bagian editor di `README.md` dan `/install`.
  - **Test** `crates/hex-cli/tests/editors.rs`, tujuh: query Helix dan
    Zed sama dengan query grammar sesudah nama capture diganti (uji
    mutasi: satu capture diubah, test gagal dengan baris pertamanya);
    query Neovim adalah link; konfigurasi menyebut yang ada (perintah
    `hex lsp`, grammar, `rev` sebuah commit yang memuat grammar);
    jalur `editors/...` di keenam dokumen ada; semua query Helix dan
    Zed terkompilasi dengan CLI tree-sitter; Neovim headless pada
    `examples/m1/hello.hex` (pohon tanpa error, capture `pub` dan
    `Console`, `hex lsp` terhubung, hover, format, 0 diagnostik) dan
    pada file dengan error tipe (1 diagnostik); dan `hx --health hex`
    dengan konfigurasi sementara menemukan parser, tiga query dan
    `hex lsp`. Tanpa `nvim`/`hx`/Node, bagian itu dilewati kecuali
    `HEX_REQUIRE_EDITORS=1` atau `HEX_REQUIRE_TREESITTER=1`.
    `cargo test` penuh dengan `HEX_REQUIRE_EDITORS=1`,
    `HEX_REQUIRE_TREESITTER=1` dan `HEX_REQUIRE_TEXTMATE=1`: 1435 lolos,
    5 gagal karena disk penuh (`No space left on device` saat build crate
    native; 4446 folder `hex-*` sisa test lama di `$TMPDIR`, 10 GB,
    dihapus); kelimanya lolos saat diulang. Tidak menyentuh codegen atau
    runtime.
  - **Terbuka:** (1) pengajuan ke daftar ekstensi Zed, nvim-lspconfig,
    nvim-treesitter dan Helix begitu repo publik (`rev` di
    `extension.toml` diganti commit terakhir grammar saat itu);
    (2) daftar periksa tangan di Zed, Neovim dan Helix pada
    `examples/m1` (`editors/README.md`), milik Damaera: tanpa layar saya
    hanya bisa memeriksa Neovim dan `hx --health` tanpa tampilan.
- [x] **T442: Linguist.** Pewarnaan `.hex` di GitHub. Linguist menerima
  bahasa baru hanya kalau sudah dipakai di banyak repo, jadi tugas ini
  mencatat syaratnya saat itu, menyiapkan yang diminta (grammar T438 di
  tempat yang bisa dirujuk dengan lisensinya, file contoh, warna
  bahasa), dan mengajukan saat syarat terpenuhi. Sampai itu, apakah repo
  Hex memakai `.gitattributes` untuk meminjam pewarnaan bahasa lain
  ditanyakan di tugas ini. Boleh berakhir sebagai catatan dengan syarat
  yang belum terpenuhi.

  Catatan hasil (2026-12-05), berakhir sebagai catatan dengan syarat yang
  belum terpenuhi:
  - **Syarat Linguist** (`CONTRIBUTING.md`, dibaca 2026-12-05), lengkap
    dengan keadaannya di `editors/linguist/README.md`: pemakaian nyata
    (pencarian kode GitHub setahun terakhir, tanpa fork, paling sedikit
    2000 file berekstensi itu tersebar di banyak `user/repo`; bahasa
    hobi ditolak); grammar TextMate berlisensi yang diterima, lewat
    `script/add-grammar <url-repo>` (tree-sitter tidak dipakai); contoh
    berkas nyata, bukan "hello world", dengan lisensinya; entri
    `languages.yml` (`language_id` ditulis `script/update-ids`); heuristik
    hanya kalau ekstensinya sudah dipakai bahasa lain; PR dengan templat
    terisi dan +1 staf GitHub.
  - **Belum terpenuhi:** pemakaian (Hex hanya dipakai di repo ini, yang
    belum di GitHub; jumlah `.hex` tidak bisa diukur), repo publik untuk
    grammar, dan berkas lisensi (repo ini tidak punya, padahal
    `Cargo.toml` menyebut `MIT OR Apache-2.0`).
  - **Disiapkan** di `editors/linguist/`: `languages-entry.yml` (Hex,
    programming, warna `#f5a623` dari ikon, `.hex`, `tm_scope:
    source.hex`, `ace_mode: text`), `samples/Hex/` (`api.hex`,
    `store.hex`, `titles.hex` dari `examples/`) dan README dengan
    langkah-langkahnya. **Tidak ada yang dikirim ke GitHub.** Test
    `crates/hex-syntax/tests/linguist.rs`: entri menyebut scope grammar
    TextMate dan `.hex`, tanpa `language_id`; contoh adalah Hex valid dan
    pendek.
  - **`.hex` belum dipakai bahasa mana pun** di `languages.yml` dan
    `heuristics.yml` (yang terdekat `.hexpat` milik ImHex); periksa lagi
    saat PR dibuat, karena berkas Intel HEX memakai ekstensi yang sama.
  - **`.gitattributes` (Damaera, 2026-12-05): tidak dipakai.** Meminjam
    bahasa lain (`*.hex linguist-language=...`) mewarnai Hex seperti
    bahasa itu tetapi menghitungnya sebagai bahasa itu di statistik.
    Berkas Hex di GitHub tampil tanpa warna sampai Linguist menerima.

### F7c. Performa, dari cek akhir M6

Ditambahkan 2026-12-04 atas permintaan Damaera, sesudah cek akhir M6
(`docs/bench/m6.md`, "Cek akhir fase M6" dan "Angka akhir M6"). Sumber
tugasnya adalah pengukuran hari itu pada `110e9f3`, `--release`, macOS
arm64, di mesin yang sedang dipakai proses lain:

- **Memori sudah baik:** memori puncak Hex sekitar separuh Go di HTTP
  (11–14 MB, Go 22–29), database (10–11 MB, Go 21–25), binary trees (68
  MB, Go 107, Rust 34) dan JSON (19 MB, Go 25), dan setara Go di array
  record. Tidak ada tugas memori di sini.
- **Yang tertinggal adalah CPU:**
  - build debug 100.000 baris berjalan di satu core;
  - array record yang membuat dan membuang record per elemen;
  - CPU per request HTTP;
  - CPU per query Postgres.
- **Instruksi per record per putaran** (`bench/records/run.sh`, Hex : Go
  : Rust):

  | Bagian | Hex | Go | Rust |
  | --- | ---: | ---: | ---: |
  | build | 291 | 138 | 31 |
  | read | 10,6 | 6,4 | 2,6 |
  | update | 33 | 21 | 8,5 |
  | `map` + `filter` | 322 | 50 | 16 |
  | sort | 1.234 | 722 | 287 |
  | string | 336 | 176 | 47 |

  Sort sudah lebih cepat dari Go dalam waktu (0,93×) dan tidak dikejar.

Fase ini menyentuh codegen, runtime dan `hex-cli`, jadi satu tugas per
kali, tidak sejajar dengan tugas lain yang menyentuh crate yang sama.
Setiap tugas dimulai dengan A/B kecil yang membuktikan dugaannya, seperti
F5b di M6, dan diakhiri dengan A/B instruksi pada benchmark yang disebut,
`bench/check.sh --stats-only` dan Linux arm64 `--quick`. Fase ditutup
dengan suite benchmark penuh di mesin yang tenang dan Linux penuh di
arm64 dan x86-64. Angka sebelum dan sesudah dicatat di `docs/bench/m7.md`.

- [x] **T451: Build debug paralel.**
  - **Terukur:**
    - Hex 5,68 s nyata dan 5,51 s CPU, jadi praktis satu core; Go 3,53
      s nyata dan 10,96 s CPU (sekitar tiga core). Kerja CPU Hex
      separuh Go, tetapi tidak dibagi.
    - Profil (`sample`): sekitar 62% di `hex-codegen`, yang sebagian
      besar Cranelift (alokasi register 11%); `hex-types` 5%, link 3%,
      SHA-256 untuk kunci cache 2%, dan verifier Cranelift 1%. Hanya
      parsing yang sudah paralel (`hex-parse`).
  - **Usulan:** fungsi dikompilasi Cranelift di beberapa thread, dengan
    objek yang byte demi byte sama berapa pun jumlah thread-nya, dan
    cache (D69, T262) tetap per fungsi. Verifier dimatikan di build
    biasa dan tetap jalan di test compiler. Kunci cache dihitung dengan
    hash yang lebih murah kalau A/B menunjukkan selisih yang berarti.
    Dependency baru (misalnya pool thread) ditanyakan dulu. Jumlah
    thread mengikuti jumlah core; flag untuk mengaturnya hanya kalau
    test atau Linux dengan memori kecil memerlukannya, dan itu
    ditanyakan.
  - **Target:** `compile.hex.ms` dalam 1,5× Go (overview; sekarang
    1,72×), build ulang tetap tidak lebih lambat dari Go.
  - **Test:** binary yang sama dari build satu thread dan banyak thread
    (contoh M1 dan `examples/m6/`), test cache yang ada lolos tanpa
    diubah, dan error compile tetap keluar dalam urutan yang sama.

  Catatan hasil (2026-12-04), dijawab Damaera; angkanya di
  `docs/bench/m7.md`:
  - **Angka** (`bench/suite.sh`, proyek 100.000 baris, `hex` release,
    mesin dipakai sesi lain): build debug 5355,7 ms di `main` (`a7a223b`,
    Go 3166,2, 1,69×) menjadi 2159,4 ms (0,68×), dan 2545,1 ms lawan Go
    3565,2 untuk binary akhir (0,71×). Target 1,5× tercapai. Build ulang
    2388,8 → 2016,6–2141,6 ms (0,60–0,65× Go). Waktu nyata 5,2–5,35 s →
    2,1–2,4 s; CPU 5,3 s → 6,4–7,0 s; instruksi 8,43 → 6,76 × 10¹⁰;
    memori maks 500 → sekitar 605 MB.
  - **Diubah** (`hex-codegen/src/backend.rs`, `cache.rs`): thread `hex`
    menerjemahkan fungsi ke CLIF menurut urutan, seperti dulu, karena
    itu mendeklarasikan fungsi runtime dan data di modul. Thread
    `hex-compile` (sebanyak core, `std::thread::scope`, antrean
    `mpsc` berbatas) mengompilasinya. Hasilnya didefinisikan di modul
    menurut urutan fungsi, jadi objeknya sama byte demi byte dengan
    sebelum T451 (dicek pada contoh M1, proyek 100.000 baris dan `web`
    dari `examples/m6/`). Cache per fungsi tetap: tiap fungsi membaca
    cache lama lewat `Lookup` di thread-nya, dan apa yang ia ambil dan
    tambahkan dicatat ke `Cache` menurut urutan fungsi, jadi file cache
    sama dengan build satu thread. Kalau ada fungsi yang gagal, yang
    pertama menurut urutan yang dilaporkan. Verifier Cranelift hanya
    jalan di `hex` debug (`cfg!(debug_assertions)`), yang dipakai test
    compiler. Kunci cache tetap SHA-256: hash-nya kini di thread
    kompilasi, jadi tidak dicoba diganti.
  - **Ditanyakan:** dependency tidak perlu (tanpa `rayon`). Jumlah
    thread: Damaera memilih variabel lingkungan tersembunyi
    `HEX_BUILD_THREADS` (default jumlah core, tanpa flag CLI, tanpa
    dokumentasi pengguna), seperti `HEX_BUILD_STATS`. Persetujuannya
    hanya untuk variabel itu; flag CLI atau dependency baru ditanyakan
    lagi.
  - **Test:** `hex-codegen/tests/backend.rs`: objek contoh M1 sama pada
    1, 2, 3, 8 dan 64 thread; objek dan file cache sama pada 1 dan 8
    thread (build dingin lalu satu perubahan); fungsi gagal pertama
    yang dilaporkan sama pada 1, 2 dan 8 thread. E2E
    `a_debug_build_is_the_same_on_one_thread_and_on_many`: binary contoh
    M1 dan `web` dari `examples/m6/` sama dengan `HEX_BUILD_THREADS=1`
    dan `8`, juga jumlah fungsi yang dikompilasi. Test cache yang ada
    lolos tanpa diubah.
  - **Verifikasi:** `cargo fmt`, `cargo clippy --all-targets` bersih.
    `cargo test --no-fail-fast` penuh: semua lolos kecuali
    `tls_clients_check_certificates` (goyah yang diketahui, lolos
    sendirian di debug dan release) dan
    `json::tests::a_key_seen_twice_keeps_its_first_place_and_its_last_value`
    di `hex-runtime` (goyah baru, tidak tersentuh tugas ini: menghitung
    objek hidup secara global, lolos sendirian dan dua dari tiga run
    crate-nya). `bench/check.sh --stats-only`: tanpa regresi. Linux
    arm64 `--quick` (`CARGO_BUILD_JOBS=2`): 1244 test lolos, 0 gagal,
    dengan `.git` checkout utama ikut di-mount (dari worktree, `git`
    di container tidak menemukan repositorinya).
  - **Batasan:** sekitar 1,9 s tetap di satu thread: turunan ke IR (0,72
    s), terjemahan ke CLIF (0,25 s), cek tipe (0,25 s), resolve, parse
    dan link. CPU total naik sekitar 25% karena core efisiensi; memori
    naik sekitar 100 MB. Build ulang hampir tidak berubah karena isinya
    bagian satu thread tadi. Suite benchmark penuh menunggu akhir fase
    di mesin yang tenang.
- [x] **T452: Jalur cepat alokasi.**
  - **Terukur:** di bagian `map` + `filter` sekitar 30% sampel ada di
    alokasi: `mi_zalloc`, `hex_alloc_heap`, `bzero`, dan
    `_tlv_get_addr` (thread-local dicari di setiap alokasi);
    `madvise` dari mimalloc 4%. Polanya sama di build dan string.
  - **Usulan:** tanpa pengosongan memori kalau codegen menulis semua
    field objek; heap thread dibaca tanpa pencarian thread-local per
    alokasi; dan pengembalian halaman mimalloc ke sistem diatur supaya
    tidak terjadi di setiap putaran. Kena ke semua yang mengalokasi, jadi
    A/B juga pada binary trees, JSON dan HTTP.
  - **Test:** `HEX_STATS` sama persis, leak check pada contoh M1 dan test
    e2e yang ada, objek di arena dan `Shared` tetap benar.
  - **Catatan hasil (2026-12-19):** dari tiga usulan, hanya yang pertama
    terbukti di A/B kecil; angkanya di `docs/bench/m7.md` ("T452").
    - **Tanpa pengosongan:** compiled code memanggil `hex_alloc_fields`
      dan `hex_alloc_heap_fields`, yang tidak mengosongkan memori (heap
      lewat `mi_malloc`, arena tanpa `write_bytes`). Codegen sudah
      menulis tag dan setiap slot; sekarang `zero_narrow` juga berlaku
      untuk objek baru, jadi isi objek sama seperti sebelumnya. String
      dari runtime juga lewat `hex_alloc_fields` (panjang dan teksnya
      ditulis runtime; `hex_string_with` menulis panjang 0). Sebagai
      panggilan, bukan di-inline: di-inline ke tiap fungsi string, JSON
      naik 0,5% instruksi. `hex_alloc` dan `hex_alloc_heap` tetap
      mengosongkan untuk runtime dan `hex-ffi`.
    - **Thread-local per alokasi: tidak ada.** mimalloc v3 di macOS
      membaca heap thread dari slot TLS tetap. `_tlv_get_addr` di profil
      datang dari `hex_dec` (`DROPPING` dan `PENDING`), jadi masuk T453.
    - **`madvise` mimalloc:** `MIMALLOC_PURGE_DELAY=-1` hanya −0,3%
      instruksi, dan waktu `user` dan `sys` sama. Tidak diubah.
    - **mimalloc v2** (feature `v2`) dicoba: +5% instruksi. Tetap v3.
    - **Test:** `new_objects_are_right_in_memory_used_before` (e2e,
      debug dan `--release`, leak check): memori berisi bit 1 dari
      konstruktor ber-tag bukan 0 dan string berbagai panjang dipakai
      lagi oleh record dengan field sempit dan `unit`, varian dan
      template string, di heap, di chunk arena dan di `Shared`. Test ini
      menangkap `hex_string_with` yang lupa menulis panjang (dicoba).
      `HEX_STATS` sama persis di keenam bagian records dan di
      `bench/check.sh --stats-only`. Test penuh macOS 1422 lolos; Linux
      arm64 `--quick` 1420 lolos, sesudah test skrip install dari `main`
      diperbaiki (`PATH`-nya tanpa `gzip`, yang dipanggil `tar` GNU).
- [x] **T453: Membuang array record lebih murah.**
  - **Terukur:** `hex_dec` dan `hex_drop_object_array` sekitar 35%
    sampel `map` + `filter` dan sekitar sepertiga sampel build. Setiap
    elemen dibuang lewat panggilan `hex_dec` yang tidak di-inline.
  - **Usulan:** pembuangan array per tipe elemen. Untuk record tanpa
    field pointer, satu loop memeriksa hitungan tiap elemen dan
    membebaskannya langsung. Elemen yang masih dipegang di tempat lain,
    array di arena dan di `Shared` tetap mengikuti aturan sekarang.
  - **Test:** test array dan copy-on-write yang ada lolos tanpa diubah;
    test baru untuk elemen yang masih dipegang variabel lain saat array
    dibuang (debug dan `--release`, leak check).
  - **Catatan hasil (2026-12-20):** angkanya di `docs/bench/m7.md`
    ("T453"): build −31,6%, `map` + `filter` −32,4%, string −25,7%,
    binary trees −10,4%, JSON −4,4% instruksi; `HEX_STATS` sama persis.
    - **Satu loop di runtime, bukan per tipe di codegen:**
      `hex_drop_object_array` memanggil `dec_all`, yang mengurangi
      hitungan tiap elemen di tempat (bagian `hex_dec` yang sama, di-inline)
      dan membebaskan elemen yang hitungannya jatuh ke nol langsung,
      tanpa antrean thread-local. Drop function elemen itu melepas
      field-nya lewat `hex_dec`, yang mengantre, jadi stack tetap datar.
      Hanya elemen yang sendiri array berisi objek masuk antrean, supaya
      array di dalam array tidak bersarang. Pemeriksaan `drop` per elemen
      cukup murah, jadi tidak perlu fungsi buang per tipe elemen.
    - **Thread-local `hex_dec`:** `DROPPING` dan `PENDING` digabung jadi
      satu `DROPS`, dicari sekali per pembebasan. Ini yang menurunkan
      binary trees.
    - Elemen yang masih dipegang di tempat lain, array di arena, slice
      dan array di `Shared` atau dibagi dengan task tetap lewat aturan
      yang sama: hitungan (atomik kalau dibagi) diperiksa dulu, dan
      `free` menangani objek arena dan stack seperti sebelumnya.
    - **Test:** `array_elements_held_elsewhere_outlive_the_array` (e2e,
      debug dan `--release`, leak check). Membebaskan elemen yang masih
      dipegang ditangkap (dicoba: status 139).
      Test penuh macOS 1423 lolos; Linux arm64 `--quick` 1421 lolos.
    - Sesudah T453 `map` + `filter` masih 3,9× instruksi Go, jadi T454
      menulis keputusan baru.
- [x] **T454: Record datar ditinjau ulang** (D280), sesudah T452 dan
  T453. Hanya keputusan, dengan angka baru:
  - D280 berhenti karena read dan sort tidak terbantu. Tetapi alokasi
    dan pembuangan per record adalah sekitar 65% dari `map` + `filter`
    (6,4× instruksi Go) dan dari build.
  - Kalau sesudah T452 dan T453 `map` + `filter` masih di atas 2×
    instruksi Go, ditulis keputusan baru: array datar untuk record yang
    hanya berisi skalar, dengan yang ikut berubah menurut daftar T230 di
    M6.
  - Kalau sudah di bawahnya, D280 tetap, dan angkanya dicatat.

  Keputusannya ditanyakan sebelum kode, seperti T230.
  - **Catatan hasil (2026-12-20):** D364. Sesudah T452 dan T453 per
    record: build 178 instruksi (Go 145), `map` + `filter` 196 (Go 51,
    3,9×), record dengan string 225 (Go 176); dalam waktu build dan sort
    sudah lebih cepat dari Go. Profil: alokasi dan pembebasan sekitar
    60% `map` + `filter`. Diputuskan (Damaera, 2026-12-20): datar
    terbatas, hanya record yang semua field-nya skalar (paling banyak 4
    word), sesudah v0.1; v0.1 keluar dengan D280. Tidak ada kode di M7.
- [x] **T455: `String.length` tanpa memindai string.**
  - **Terukur:** `hex_string_length` sekitar 10% sampel bagian string;
    panjang menurut JS (unit UTF-16) dihitung ulang di setiap panggilan.
  - **Usulan:** satu tanda "hanya ASCII" di string, diisi saat string
    dibuat, sehingga panjangnya langsung dari jumlah byte. Kalau itu
    mengubah header string (yang dibaca `hex-ffi` dan string pendek
    T201), bentuknya dicatat sebagai keputusan dulu.
  - **Test:** panjang string ASCII, non-ASCII, emoji (pasangan surrogate)
    dan string pendek, hasil `slice` dan `concat`, dan string dari
    `hex-ffi`; A/B pada bagian string dan pada JSON.
  - **Catatan hasil (2026-12-20): ditutup tanpa kode** (Damaera,
    2026-12-20). Premisnya salah: `String.length` menghitung byte (D13),
    bukan unit UTF-16, dan `hex_string_length` hanya membaca satu word
    (panjang di header, atau bit string pendek T201), tanpa memindai.
    Tanda "hanya ASCII" tidak menghemat apa pun. Sampel di profil adalah
    panggilan dan cache miss saat string pertama kali disentuh. Batas
    atas: `String.length` dihapus dari bagian string records (diganti
    membaca field `int`) −2,8% instruksi (2.306 → 2.241 juta) dan −4,5%
    waktu (125,8 → 120,2 ms); meng-inline-nya di kedua backend memberi
    kurang dari itu, jadi tidak dikerjakan.
- [x] **T456: CPU per request HTTP.**
  - **Terukur:** 30,5 µs CPU per request, Go 26,7–27,7 (+13%), dengan
    satu server baru per run dan 5 s beban. Di 256 koneksi Hex memakai
    sekitar 5 core penuh, dan throughput-nya 0,94–0,95× Go.
  - **Usulan:** profil jalur satu request (baca, parse, handler,
    tulis), lalu tugas per temuan yang dicatat di sini.
  - **Target:** throughput di 256 koneksi paling tidak setara Go
    (overview).
  - **Catatan hasil (2026-12-20):** target tercapai. Angkanya di
    `docs/bench/m7.md` ("T456"). Di 256 koneksi CPU per request 30,1 →
    24,3 µs (Go 24,8–26,1) dan throughput 175k → 196k per detik (Go
    187k–192k); di 64 koneksi juga setara Go.
    - **Temuan dari profil:** dua lock global yang diperebutkan setiap
      koneksi, bukan parse atau handler. Ketiganya diperbaiki di sini:
      - reactor dibangunkan hanya untuk timer yang jatuh tempo sebelum
        poll-nya berakhir; dulu setiap tunggu baca membangunkannya;
      - timer dalam 16 shard, masing-masing dengan lock-nya; reactor
        menerbitkan waktu bangunnya (`next`), dan `add_timer`
        membangunkannya kalau timer baru lebih awal, atau kalau reactor
        sedang membaca shard;
      - setiap koneksi menjalankan request-nya di scope-nya sendiri di
        dalam scope kerja server, jadi scope per request (`with_stream`)
        tidak lagi mengunci scope server. Membatalkan scope server tetap
        membatalkan semuanya.
    - **Test:** `timers_fire_in_time_whether_or_not_they_wake_the_reactor`
      (timer yang membangunkan reactor dan yang tidak, di semua shard;
      menangkap reactor yang tidak pernah dibangunkan dan yang hanya
      dibangunkan saat membaca). Test server yang ada (shutdown, batas
      waktu, koneksi idle) lolos tanpa diubah. `HEX_STATS` tanpa regresi.
      Test penuh macOS 1424 lolos; Linux arm64 `--quick` 1422 lolos.
    - **Temuan berikutnya: D365, T459.** Alokasi Rust di runtime
      (header, buffer, `format!`) memakai malloc sistem. Lewat mimalloc:
      −22% instruksi per request, tetapi `sys` naik; dan
      `#[global_allocator]` di `hex-runtime` juga mengikat compiler dan
      crate `[native]`.
    - Sisa di profil sesudahnya, kecil-kecil: `memset` buffer baca,
      `format!` untuk header jawaban, SipHash di `HashMap` scope, dan
      `Instant::now` per tunggu.
- [x] **T457: CPU driver Postgres.**
  - **Terukur:** 55 µs CPU per query, Go 38 dan Rust 19 (satu query dan
    20 query, 8 worker). Throughput 0,93–0,99× Go, karena yang membatasi
    adalah server Postgres; selisih CPU-nya tetap dibayar setiap layanan.
  - **Usulan:** profil driver (ditulis dalam Hex di atas `Net`), lalu
    perbaikan per temuan, termasuk lewat `Query`.
  - **Target:** CPU per query dalam 1,2× Go.
  - **Catatan hasil (2026-12-21):** target tercapai, lebih cepat dari Go.
    Angkanya di `docs/bench/m7.md` ("T457"): CPU per query 50 → 29–30 µs
    (Go 31–33), throughput 139 → 150–156 ribu query/s (Go 148–153 ribu),
    satu query dan 20 query sama.
    - **Temuan dari profil:** bukan driver-nya. `Sql.Pool.use` menjalankan
      setiap query di `Task.isolate`, yang men-spawn task dan menunggunya:
      kunci antrean scheduler, membangunkan worker lain, lalu
      membangunkan pemanggil lagi. Tanpa isolate sama sekali: 30,7 µs.
    - **Perbaikan (D366):** `Task.isolate` menjalankan `f` di task
      pemanggil (`hex_task_isolate`, batas unwind yang sama dengan
      `Task.timeout`); `f` memakai sisa stack pemanggil. Spec
      (`reference.md` §12, `stdlib.md`) dan doc `Task.isolate`
      diubah; `@onTask(0)` tetap.
    - **Test:** `isolate_runs_on_the_calling_task` (cell yang di-update di
      dalam update-nya sendiri lewat isolate dulu menunggu selamanya,
      sekarang panic R21 yang ditangkap; isolate bersarang dan stack
      overflow di dalamnya; panic paling dalam; pembatalan diteruskan);
      gagal dengan isolate lama. Test isolate yang ada (stack overflow,
      pembatalan, override, `formal`, panic `[native]`) lolos tanpa
      diubah. Snapshot `lower__task_scope_takes_over_its_closure` hanya
      bergeser nomor baris `Task.hex`. Test penuh macOS 1424 lolos dan satu
      gagal tidak tetap (`release_install_refuses_an_archive_that_is_not_a_build`,
      404 dari server file lokal saat mesin sibuk; lolos tiga kali saat
      dijalankan sendiri). Linux arm64 `--quick` 1423 lolos.
- [x] **T459: Alokasi Rust di runtime lewat mimalloc** (D365), sesudah
  T457.
  - **Terukur (T456):** malloc sistem sekitar 3.000 sampel di profil
    server HTTP; lewat mimalloc −22% instruksi per request, `user` 9,5 →
    5,8 µs, tetapi `sys` 14,3 → 16,2 µs (CPU −8%).
  - **Usulan:** crate staticlib kecil yang membungkus `hex-runtime` dan
    memasang `#[global_allocator]`; `libhex_runtime.a` dibuat dari crate
    itu. Compiler dan crate `[native]` tidak berubah.
  - **Dicek dulu:** program dengan crate `[native]` (yang memakai
    allocator bawaan, dan yang memasang allocator sendiri) tetap ter-link
    dan jalan; `sys` yang naik ditelusuri (pengembalian halaman
    mimalloc). Kalau `sys` tidak turun, tidak dipakai, dan angkanya
    dicatat.
  - **Test dan A/B:** test `[native]` dan `hex-ffi` yang ada, leak check;
    HTTP, JSON dan Postgres (T457).
  - **Catatan hasil (2026-12-21):** dipakai. Angkanya di
    `docs/bench/m7.md` ("T459"). `sys` yang naik di T456 tidak muncul lagi
    sesudah T456 dan T457 (datar dalam noise). HTTP: instruksi per
    request −22%, CPU per request −13 sampai −19%, throughput +3 sampai
    +8%. JSON: instruksi −13%. Postgres: CPU per query −4 sampai −7%.
    Harganya memori: RSS server HTTP +1,6–2,1 MB (Go 22–29 MB), JSON
    puncak 14 → 18 MB, Postgres 4,3 → 8,8 MB.
    - **Bentuknya:** kode runtime tetap di `crates/hex-runtime`, sebagai
      package `hex-runtime-core` (rlib, nama lib tetap `hex_runtime`,
      dipakai compiler dan test `hex-ffi`). Package `hex-runtime` sekarang
      `crates/hex-runtime/archive`: staticlib `libhex_runtime.a` yang
      membungkusnya dan memasang `#[global_allocator]` ke mimalloc. Jadi
      `cargo build -p hex-runtime` tetap membuat arsipnya, dan script
      serta test tidak berubah; test unit runtime sekarang
      `cargo test -p hex-runtime-core`. Macro `#[export]` memakai nama
      `hex-runtime` untuk package `hex-runtime-core`, karena compiler
      memanggil export runtime dengan nama itu.
    - **Ralat D365:** `hex-ffi` hanya memakai `hex-runtime` sebagai
      dev-dependency, jadi crate `[native]` tidak pernah membawa runtime.
    - **Crate `[native]`:** di-link sebelum arsip runtime, jadi shim
      allocator-nya yang dipakai seluruh kode Rust program: allocator
      pilihannya kalau ia memasang `#[global_allocator]`, malloc sistem
      kalau tidak (seperti sebelum T459). Satu allocator untuk semua,
      jadi benar; program dengan crate `[native]` saja yang tidak
      mendapat untungnya. Urutan link tidak diubah, supaya pilihan crate
      `[native]` tetap berlaku.
    - **Test:** `a_native_crate_with_an_allocator_of_its_own_links`
      (crate `[native]` dengan `#[global_allocator]` sendiri, bersama
      `Regex` runtime, leak check, Cranelift dan LLVM). Test `[native]`
      yang ada lolos tanpa diubah. `HEX_STATS` tanpa regresi. Test penuh
      macOS 1426 lolos; Linux arm64 `--quick` 1424 lolos.

### F8. Penutup

- [x] **T435: Dokumentasi.** Bagian deriving buatan pengguna,
  `Validate` dan `Env.load`, kontrak dan `hex api`, test tingkat halaman
  dan replikasi di `README.md`; bagian editor di `README.md` dan di
  `/install` (`site/web/content/install.md`) menurut F7b; `hex doc`
  untuk semua modul baru terbaca utuh, dengan dokumen modul dan contoh di setiap item `pub` (D307).
  Pelajaran dan panduan yang terkena di `docs/plan-learn.md` disebut di
  sana sebagai tugas rencana itu.

  Catatan hasil (2026-12-21), hanya dokumen:
  - **`README.md`:** tujuh butir M7 di "Yang ada sekarang" (deriving
    buatan pengguna, validasi dan konfigurasi, kontrak dan `hex api`,
    `PageTest`, replikasi, bahasa dan alat kecil, performa F7c), dan
    "Yang belum ada" tidak lagi menyebut deriving buatan pengguna.
    Bagian baru "Editor": `.vsix` dari `scripts/vscode-package.sh`
    untuk VS Code dan turunannya, grammar tree-sitter untuk Zed, Neovim
    dan Helix sampai T441. Paragraf status di atas dan angka akhir tetap
    milik T436.
  - **`/install`:** bagian "Editors" berbahasa Inggris dengan isi yang
    sama; ia tidak menjanjikan Marketplace (T439) atau konfigurasi
    editor tree-sitter (T441).
  - **`hex doc`:** penjaga D307 (`doc_guard`) lolos; satu-satunya baris
    `doc_guard.missing` adalah `module Formal`, milik rencana formal.
    Modul baru M7 (`Validate`, `Env`, `PageTest`, `Fields`,
    `Constructors`, `Type`, `Values`, `Doc`, `Turso`, `Symmetry`) punya
    dokumen modul, dan setiap fungsinya punya contoh; yang tanpa contoh
    hanya tipe, `impl` dan derive. HTML-nya dibaca: tanpa pagar atau
    `**` mentah.
  - **Spec:** "not built yet" dihapus di tempat yang sudah dibangun:
    derive buatan sendiri (reference §8, temuan LRN26), `Fields`,
    `Constructors` dan `Type` (stdlib §3), dan `hex new --lib`
    (overview). Empat sisanya bukan M7 dan belum dibangun.
  - **`docs/plan-learn.md`:** fase baru F8 dengan LRN28 (kontrak dan
    `hex api` di panduan web), LRN29 (replikasi di panduan data), LRN30
    (template beberapa baris, `{}`, konstruktor dari tipe yang
    diharapkan, `Fs.embedText`) dan LRN31 (langkah 7 proyek dengan
    `PageTest`). `Task.isolate` di pelajaran 32 dan panduan konkurensi
    tetap benar sesudah T457.
  - **Test:** `doc_guard`, `docs_site` dan `learn_examples` lolos;
    `cargo test` penuh di macOS 1425 lolos, satu gagal:
    `release_install_refuses_an_archive_that_is_not_a_build` (checksum
    unduhan dari server file lokal test tidak cocok; di T457 404 dari
    server yang sama). Lolos 3/3 sendirian; tidak menyentuh dokumen.
    Calon temuan T450: test itu berbagi sesuatu dengan test lain di
    binary yang sama.
- [x] **T450: Sapuan kebenaran sebelum v0.1** (D322). Seperti sapuan
  2026-11-28 yang menemukan R18 dengan sekitar 330 program kecil: kali
  ini atas yang baru di M7 dan yang paling sering dipakai orang baru:
  derive buatan pengguna (tipe field di luar trait-nya, izin field
  privat dan `opaque`, dua derive untuk satu trait), kedua aturan
  konstruktor, `impl` bersyarat untuk tipe bawaan, closure dan `let mut`
  lewat API baru, dan template string beberapa baris. Program yang
  seharusnya ditolak tetapi lolos, atau sebaliknya, menjadi perbaikan
  bernomor `R` di rencana ini dengan test regresinya. Selesai kalau
  jumlah program, yang ditemukan dan yang diperbaiki tercatat di sini.
  - **Hasil (2026-12-22):** 193 program kecil, masing-masing satu folder
    dengan hasil yang diharapkan (jalan dengan keluaran tertentu, error
    build dengan pesan tertentu, atau panic), dibangun dengan `hex build`
    debug: 60 derive buatan pengguna (tipe field di luar trait-nya, field
    `option` tanpa dan dengan `~optional`, `opaque` dan tipe modul lain,
    derive privat dan `pub(package)`, dua derive untuk satu trait, derive
    di luar modul trait-nya, atribut: salah tempat, dua kali, tidak
    dikenal, `where` yang tidak dipenuhi, label dan nilai bawaan, atribut
    derive lain; tipe rekursif, `return` dan closure yang keluar dari
    lambda intrinsik, `let mut` di lambda, panic, 30 field), 56 aturan
    konstruktor (D331: tiga langkah, `{}`, konstruktor yang tidak
    terlihat, `opaque`, pipa, tuple), 19 `impl` bersyarat untuk tipe bawaan
    (`array`, `option`, `result`, `Map.t`, tuple; modul yang salah, dua
    impl yang bertumpuk, syarat kedua yang tidak dipenuhi), 31 closure
    dan `let mut` lewat API baru (`Env.withVars`, `Env.load`,
    `Validate.check`, `Http.get`, `Task.spawn`, `Task.both`,
    `Task.isolate`, `Channel.send`, `Shared.update` dan `modify`, fungsi
    pengguna yang meneruskan atau menyimpan closure), 22 template
    string beberapa baris (indentasi, tab, baris kosong, CRLF menjadi
    `\n` seperti JS, escape, interpolasi, teks tak tertutup, 2000 baris;
    `hex fmt` tidak mengubah isinya), 4 nilai copy-on-write dari derive
    dan jalur `Validate` dalam array, dan satu `${}` generik tanpa `where`. Setiap error diperiksa berbunyi
    sesuai alasan yang dimaksud, bukan error lain.
  - **Ditemukan:** tidak ada program salah yang lolos. 11 program benar
    ditolak, semuanya satu hal: konstruktor yang namanya dipakai dua tipe,
    atau `{}`, tidak memakai tipe yang diharapkan di sisi kiri pipa, di
    parameter generik yang ditentukan argumen sebelumnya
    (`xs->Array.push(Center)`, `m->Map.set("k", Center)`, `pick(x,
    Center)`; untuk `{}` pesannya bahkan ``expected `opts`, found
    `unit` ``), dan di elemen tuple. Dicatat sebagai D367, diputuskan
    (a): diperbaiki sebagai R24.
  - **R24 (D367):** `hex-types`: argumen yang berupa konstruktor tanpa
    modul atau `{}` (juga di dalam tuple atau array) memakai tipe hasil
    yang diharapkan, atau kalau itu tidak menentukan, tipe parameternya
    sesudah argumen sebelumnya diterapkan (`hint_after`, seperti closure
    dan record sejak T75 dan T80); pipa membaca fungsinya dulu kalau
    nilainya konstruktor atau `{}`, lalu memakai parameter posisional
    pertama; tuple meneruskan tipe tiap elemennya. Reference §7
    menambahkan ketiganya ke daftar. Test regresi
    `check::the_expected_type_reaches_pipes_generic_arguments_and_tuples`.
    Sesudahnya ke-193 program sesuai harapan.
  - **Juga dicatat, bukan bug:** derive di modul yang tidak dipakai
    program tidak diperiksa (modul hanya dibaca kalau disebut); tipe
    rekursif bersama (`type rec a ... type rec b`) tidak didukung
    (`and` hanya untuk `let rec`), di luar T450. Program sapuan tidak
    di-commit (folder `target/sweep/` di worktree ini); yang menjadi test
    hanya regresi R24.
  - **Test lain yang berubah:** `check::errors_around_open_name_the_
    constructor_it_brings` (T449): `Small->rule(...)` kini memilih
    `Small` milik selektor karena pipa meneruskan tipe yang diharapkan;
    test menambah nilai dari `Small` milik file, yang tetap mismatch.
    Bantuan "also brings a ... of ..." di `opens.rs` kini jarang muncul
    (hanya kalau mismatch jatuh di konstruktornya), dan dibiarkan.
  - `cargo test` penuh (73 binary, 1426 lolos) dengan satu kegagalan,
    snapshot T449 di atas, yang diperbarui lalu `check` lolos (159).
    Clippy dan fmt bersih. Tidak menyentuh codegen atau runtime, jadi
    tanpa `--stats-only` dan Linux.
  - **Sapuan kedua (2026-12-23, D368):** 50 program derive buatan
    pengguna lagi, dari sesi lain yang belum melihat hasil di atas, dan
    9 untuk perbaikannya. Dua temuan yang tidak ada di atas: tipe dalam
    `type rec ... and ...` (yang didukung, bertentangan dengan catatan
    "`and` hanya untuk `let rec`") tidak bisa diberi derive, dan
    `unit => t` dari LRN26. Sisanya sesuai harapan sesudah kesalahan
    program sendiri (`?:`, `;`, `++`, anotasi `(x: t)`) dibetulkan.
  - **R25 (D368 1 (a)): dekorator sesudah `and`.** `and @deriving(Json)
    @noShow b = ...`; dekorator di atas `type` hanya milik tipe pertama.
    `hex-syntax`: `TypeDef.decorators`, `TypeItem::each` (tiap tipe
    dengan dekoratornya) dan `Item::type_views` (tiap tipe grup sebagai
    item sendiri, untuk fungsi derive yang membaca satu item), parser,
    `hex fmt` dan cetakan AST. `hex-types`: `type_item`,
    `field_decorators`, derive per tipe (`type_derives`), kepala impl
    derive, `labeled_args`, `note_later_types`, dan dekorator sesudah
    `and` dicek seperti yang lain. Grammar tree-sitter menerima
    dekorator sesudah `and` (korpus baru; `parser.c` dibangkitkan
    ulang); TextMate sudah mewarnai `@nama` di mana saja. Test:
    `types::decorators_after_and`, `format::decorators_after_and_stay_
    on_its_line`, `check::each_type_of_a_type_rec_has_its_own_derives`
    dan e2e `types_of_a_type_rec_derive_json_each` (JSON bolak-balik,
    `@key` di kedua tipe, kedua backend).
  - **R26 (D368 2 (a)): bantuan untuk `unit => t`.** Mismatch antara
    `unit => t` dan `() => t` (dua arah) dan panggilan tanpa argumen ke
    fungsi `unit => t` menjelaskan bahwa fungsi tanpa argumen ditulis
    `() => t`. Reference §5 menulisnya. Test:
    `check::unit_arrow_is_a_function_of_one_argument`.
  - R25 dan R26: `cargo test` penuh (`HEX_REQUIRE_TEXTMATE=1`,
    `HEX_REQUIRE_TREESITTER=1`) 1433 lolos, 0 gagal; fmt dan clippy
    bersih. Hanya `hex-syntax`, `hex-types` dan grammar, jadi tanpa
    `--stats-only` dan Linux.

- [x] **T436: Penerimaan M7.** `examples/m7/` jalan persis seperti
  ditulis, dengan kedua backend, di macOS dan Linux. Satu workspace:
  - paket bersama dengan tipe, route, kontrak, dan satu derive buatan
    sendiri (misalnya baris CSV untuk ekspor);
  - satu layanan: konfigurasi lewat `Env.load`, input JSON dan form
    lewat `Validate`, route yang memakai dua aturan konstruktor baru,
    dan database Turso dengan satu penulis dan satu replica yang
    menjawab halaman baca;
  - satu klien yang memanggil layanan itu dengan klien bertipe;
  - `openapi.json` dan klien TypeScript dari `hex api`, dijaga
    `Test.golden`;
  - test tingkat halaman untuk alur utamanya, lolos lewat `hex test`;
  - dari tambahan D322, yang dijawab ya: paketnya dibuat `hex new`,
    satu route menjawab array langsung lewat `Http.json`, satu halaman
    memuat teks dari file saat compile, dan satu template string
    beberapa baris.

  Kalau F7 berhenti di T431, bagian replica hilang dari contoh. Cek
  akhir: `cargo test` penuh, `bench/check.sh` penuh di mesin yang
  tenang, dan Linux penuh di arm64 dan x86-64. `docs/roadmap.md`,
  `README.md` dan bagian milestone di `CLAUDE.md` diperbarui, dan
  keputusan M7 yang selesai dipindah ke arsipnya.

  Catatan hasil (2026-12-23): contoh, test e2e, cek akhir dan dokumen
  penutup selesai. Angka akhirnya menyusul 2026-12-27 dari CI (butir
  terakhir).
  - **`examples/m7/`:** Patungan, buku pengeluaran bersama. `contract`
    (tipe dengan aturan `Validate` dan `Http.Schema`, route, kontrak,
    derive `Csv.Row`/`Csv.Cell` buatan sendiri dengan atribut
    `@column`), `api` (`Env.load`, Turso penulis atau replica dari
    `BOOK_ROLE`, form lewat `formAs` dan `Validate`, `Export` dan
    `Home({})` sebagai dua aturan D331, `/api/totals` array lewat
    `Http.json`, `Fs.embedText`, skema sebagai template beberapa baris,
    lima test `PageTest` dan `Test.golden` untuk OpenAPI) dan `client`
    (klien bertipe). Ketiganya dari `hex new`.
  - **Test e2e `m7_acceptance`:** build dari root, setting yang hilang,
    penulis dan replica di port bebas, keluaran `./client` sama dengan
    README, CSV dan totals dari penulis, halaman baca replica (dengan
    menunggu replikasinya) dan 503 untuk tulisan, `hex test`, dan `hex
    api openapi`/`ts` sama dengan file yang di-commit. Lolos dengan
    Cranelift dan LLVM di macOS dan Linux arm64 (Docker, hanya test
    ini).
  - **`cargo test` penuh (macOS):** 74 binary, 1741 lolos, 3 gagal di
    bawah beban suite (`test_std_cover_measures_the_standard_library` di
    kedua backend, `a_version_is_fetched_from_the_local_registry`, dan
    sekali `release_install_installs_checks_and_replaces`); ketiganya
    lolos berulang kali kalau dijalankan sendiri, dan tidak menyentuh
    yang diubah di sini.
  - **Temuan:** form tidak bisa mengirim `kind` (variant tidak dibaca
    dari teks di mode teks, D341), jadi form halaman tanpa field jenis;
    JSON dan klien bisa.
  - **Cek akhir (2026-12-23):** satu cek untuk seluruh M7, termasuk F2
    yang terutang. `cargo test` penuh di macOS, Postgres, dan Linux penuh
    di arm64 dan x86-64 tanpa kegagalan baru; `bench/check.sh` penuh
    menandai tiga baris yang di A/B langsung sama dengan akhir M6.
    Rinciannya di `docs/bench/m7.md`, "Cek akhir fase M7".
  - **Ditemukan di cek ini:** `helix_and_zed_queries_compile` gagal di
    container Linux tanpa `node`; sekarang dilewati di sana.
    `scripts/postgres.sh` dan `bench/db/run.sh` menerima port lain
    (`HEX_POSTGRES_PORT`, `HEX_BENCH_POSTGRES_PORT`).
  - **Penerbitan editor** tidak menahan M7 (D385); lihat REL21.
  - **Keputusan M7** yang selesai pindah ke `docs/decisions/m7.md` (D311
    dan seterusnya); D112, D150, D154 dan D156 ke `docs/decisions/m5.md`,
    menurut nomornya.
  - **Angka akhir terhadap Go dan Rust (2026-12-27):** dari suite penuh
    di CI (D397), di `docs/bench/m7.md`, "Angka akhir M7". Run 2026-12-23
    di mesin sibuk tidak dipakai. Temuan: SQLite di Linux 0,50× sampai
    0,73× Go; diperbaiki sesudahnya (D398).

## Urutan dan ketergantungan

- **Mulai setelah M6** (T186, selesai 2026-12-04). T420 dan T431 tidak
  menyentuh compiler (keputusan dan percobaan di luar repo), dan
  dimulai sejajar dengan F0 dan F1 (Damaera, 2026-12-04).
- **F0 dulu.** T401 sebelum T402 (tuntutan D154 masuk ke rancangan
  tingkat 1), T405 sesudah T401–T404. T403 dan T404 tidak bergantung
  pada T401.
- **F1 berurutan:** T406, T407, T408, T409, T410, T411, T412. T410
  dikerjakan seawal mungkin sesudah T407 kalau angka T413 diragukan.
- **F2 sesudah F1.** Angka pembanding T413 dari T255 (M6, selesai).
  T415 sesudah T414.
- **F3 sesudah T409 dan T413:** `Validate` butuh atribut buatan
  pengguna, dan mode teks mengubah kode `Json` yang sudah pindah ke Hex.
  T418 sesudah T416 dan T417. F3 hanya menyentuh `lib/`.
- **F4 sejajar** dengan F1–F3 (D311 (b1)), dan selesai sebelum T305a di
  M8. T420 dulu (selesai, D333); T445 sebelum T421; T423 sesudah T422.
  T421 menyentuh `hex-types` dan `hex-codegen` (D333 (a), (i)), jadi ia
  dikerjakan di antara tugas compiler, bukan sejajar dengannya; T445,
  T422, T423 dan T424 hanya menyentuh `lib/` dan contoh.
- **F5 sesudah F1,** dan T427 sesudah T416 (batasan dari `Validate`).
  T425 menyentuh `hex-types`, jadi tidak sejajar dengan F1, F2 dan F6.
- **F6 sesudah F2,** supaya derive yang baru pindah tidak diuji di atas
  checker yang sedang berubah. T429 sebelum T430.
- **Tambahan D322:** T443 di F0, sesudah percobaan T401 (untuk D323)
  dan bersama T420 (untuk D324). T444 sesudah T413 dan sebelum T426 dan
  T427. T445 sebelum T421. F6b sesudah F6, satu per satu untuk T446,
  T447 dan T449 (lexer dan checker); T448 hanya menyentuh `hex-cli` dan
  boleh kapan saja sesudah T443, paling lambat sebelum REL5. T450
  sesudah F6b dan sebelum T436.
- **F7 tidak bergantung pada fase lain** dan boleh sejajar dengan tugas
  yang tidak menyentuh `hex-runtime`. T431 dulu, lalu T432, T433, T434.
- **F7b tidak bergantung pada fase lain** dan tidak menyentuh crate
  mana pun. T437 dan T438 dulu, lalu T439; T440 sebelum T441; T442
  kapan saja sesudah T438. Karena terbit begitu siap (D314 (c2)), F7b
  dimulai sejajar dengan F0 dan F1 (Damaera, 2026-12-04), bergantian
  dengan percobaan T420 dan T431 supaya disk cukup; menerbitkan ke
  Marketplace dan Open VSX tetap ditanyakan dulu (T439). Sintaks baru dari T406, T429 dan T430 masuk ke kedua
  grammar di tugas itu, dan ekstensi diterbitkan ulang sesudahnya.
- **T451 sebelum F1** (Damaera, 2026-12-04): build debug yang cepat
  untuk seluruh M7. Ia menyentuh codegen sendirian, sesudah F0 dan
  sebelum T406, dengan angka sebelumnya diambil dari `main` saat itu.
- **Sisa F7c sesudah F2.** T410 dan T413 mengubah codegen, kunci cache
  dan angka `Json`, jadi T452–T455 tidak sejajar dengan F1 dan F2, dan
  angka sebelumnya diambil sesudah F2. Urutan di dalam fase: T452 dan
  T453, lalu T454
  (keputusan dengan angka keduanya), lalu T455, T456 dan T457, lalu
  T459 (temuan T456, D365). T456 dan
  T457 dimulai dengan profil, yang boleh sejajar dengan tugas lain
  karena tidak mengubah kode. Satu tugas runtime per kali, juga terhadap
  F7.
- **F8 terakhir.**
- **Risiko terbesar:** T407 dan T410 (derive dicek sekali dengan tipe
  field abstrak, dan tetap secepat tulisan tangan), T413 (angka `Json`
  yang sama), T430 (konstruktor dari tipe yang diharapkan menyentuh
  inferensi di banyak tempat), dan F7 (Turso beta, satu proses per
  file). T401 dan T431 dimulai dengan percobaan karena itu.
- **Rencana lain:** FV8 (`Formal.values`, `docs/plan-formal.md`) boleh
  ditulis sebagai derive sesudah F1. Letak `docs/plan-coverage.md`
  terhadap M7 (sebelum atau sesudah) belum dijawab di rencana itu dan
  tidak diputuskan di sini. M8 mulai sesudah M7.

## Belum di M7

- **Deriving tingkat 2–4 untuk pengguna** (D150): menghitung saat
  compile, membuat tipe baru, dan membaca lambda. Tetap kemampuan
  internal untuk `Http.Route`, `Query.Table` dan `Query`; masing-masing
  dibuka dengan keputusannya sendiri.
- **`Query` di pustaka dan dialek pihak ketiga** (D137, D140), termasuk
  MySQL. T415 hanya meninjau.
- **Associated types,** dan tipe insert `Query.Table` sebagai associated
  type (D179 poin 3); `dyn` dan specialization (reference §8).
- **Makro yang menulis ulang kode sumber, dan refleksi saat jalan:**
  ditolak (reference §8, D150), bukan ditunda.
- **`Validate`:** mengubah nilai (trim, koersi; D154 poin 6) dan tipe
  dengan syarat di bahasanya.
- **`Env.load`:** array, record bersarang dan varian dari environment
  (D156 poin 3), dan semua error baca sekaligus (butuh intrinsik
  `Fields.tryBuildAll` dan arah baca kedua di `Json.Codec`; D156).
- **Test:** menyetir browser sungguhan (D188 tingkat 3), dan test `Ui`
  (M8, T305a).
- **Kontrak:** generator untuk bahasa selain TypeScript, klien Hex
  dari dokumen OpenAPI pihak lain, dan status per tipe error
  (`@status(404)`; D330 memakai 422 untuk semuanya).
- **Replikasi:** pemilihan penulis otomatis (Raft), lebih dari satu
  penulis, replikasi untuk `Sqlite` (SQLite C) dan Postgres, dan Turso
  Cloud. Dari D334: tulis dari replica yang diteruskan ke penulis di
  lapisan database, mode sinkron (commit menunggu satu replica),
  `Turso.promote` pada replica yang sedang jalan, dan middleware `Http`
  yang membawa posisi di cookie.
- **Array record datar** (D364): record yang semua field-nya skalar,
  paling banyak 4 word, disimpan datar di array. Sesudah v0.1; v0.1
  keluar dengan D280 (record di array sebagai pointer).
- **Platform:** Windows (D113).
- **Tidak diusulkan masuk di D322:** sisa `Html.Css` (variabel CSS
  bertipe, properti yang masih lewat `unsafe`, elemen `svg` di selector,
  `hex html-to-hex` untuk pseudo-class; WEB4, WEB7, WEB10), memecah
  `hex-runtime` per modul supaya binary mengecil ("Belum di M6"), usulan
  stdlib D135 (email, job dan cron, cache, CSV, `Decimal`), dan seluruh
  folder ikut di binary untuk `Http.static` (D326 (b)).
- **WASM dan playground:** tidak di M7 (D313). Backend wasm tetap T311
  di draf M8.
- **Rilis publik:** binary `hex` untuk diunduh, installer, dan host
  situs (D251, DOC15). Rencananya `docs/plan-release.md` (draf; D315):
  hanya v0.1, sesudah penerimaan M7 (T436), tanpa binary pratinjau. F7b
  menerbitkan ekstensi tanpa menunggunya (D314), jadi sampai v0.1 LSP
  dari ekstensi hanya untuk yang mem-build `hex` dari sumber.
- **Editor lain:** JetBrains, Emacs, Sublime Text, dan debugger (DAP).
- **Rencana terpisah:** coverage (`docs/plan-coverage.md`), aturan
  produk yang diperiksa mesin (`docs/plan-formal.md`), dan dokumentasi
  hex.sh (`docs/plan-learn.md`).
- **M8:** UI lintas-target (`docs/plan-m8.md`, draf).
