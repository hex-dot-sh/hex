# Rencana M6: bertipe dari SQL sampai HTML

**Status: disetujui (Damaera, 2026-11-20); sedang dikerjakan, mulai
dari T154 dan T219.** Ditulis 2026-11-14, saat M5 masih berjalan. Cakupan dipilih 2026-11-14: island WASM (D101), SQL bertipe
(D102), dan sisa stdlib yang belum masuk M5. **Diubah 2026-11-20 (D133):**
island WASM dibatalkan dan `Alpine` dihapus; gantinya `Htmx` bertipe untuk
htmx 4 dengan ekstensi resminya (D134). Usulan U1–U12 diputuskan
hari itu juga sebagai D105–D108. Sesudahnya ditambah routing bertipe
(D109), workspace (D110) dan dependency git (D111). D102 diputuskan
hari itu juga. **Diputuskan 2026-11-20:** D25, D114, D134, sisa D109 dan
D110, dan D139–D140; tidak ada keputusan yang masih terbuka. **Ditambah 2026-11-20 (D136):** std
dipecah menjadi inti dan modul bawaan `hex/...` (fase F0b); sintaks
`import` dari D136 dibatalkan hari itu juga oleh D138, jadi modul bawaan
tetap dipakai dengan namanya. **Ditinjau 2026-11-20:**
apa yang seharusnya di compiler dan apa yang di `hex/...`; hasilnya
rincian (j)–(n) di D136 dan D137, diputuskan hari itu juga, dan catatan
"Dari review" di tugas yang terkena. Rencana M5 ada di
`docs/plan-m5.md`.

Sumber:

- `CLAUDE.md` dan `docs/roadmap.md` (M6);
- stdlib §2 (lapisan `core` tanpa runtime), §3 (`Iter`), §4 (`Path`,
  `Process`, `Fs` dengan handle), §5 (HTML pages, tabel tingkat
  interaktivitas), §6 (`Toml`, `Regex`, `Compress`, `Sql`), §7
  (`Test.golden`, `Test.serial`, `-cover`, override) dan §9;
- reference §8 (Deriving, `Iterable`) dan §13 (Programs and packages);
- overview (`hex dev` me-reload browser; Non-goals: mode tanpa runtime);
- D25 (`Fs.open`), D86–D87 (driver `Sql`), D88 (target), D92 (`Date`),
  D95 (`Sql` seperti Turso), D101 (diganti D133), D102 (SQL bertipe),
  D104 (`Http.Body`), D133 dan D134 (htmx 4, tanpa Alpine dan island),
  D136 (std inti dan modul bawaan), D138 (tanpa `import`), D139 (paket
  dari sub-folder repo git dan dari repo git di mesin ini, `hex add`
  untuk git, dan `[workspace.dependencies]`), D140 (database dipilih di
  kode: `Postgres.connect`, `Sql.t<'d>`, skema dan migration; tanpa
  `[sql]` dan `[db]` di `hex.toml`).

## Titik awal (perkiraan, saat M5 selesai)

Bagian ini ditulis sebelum M5 selesai. Isinya diperiksa ulang saat
rencana disetujui.

- **Web:** `Html`, `Attr`, `Htmx` (htmx 2) dan `Alpine` bertipe (T128,
  D101, D104), `Http.html` dengan streaming dan form (T129), TLS, HTTP/2,
  dan `Http.fetch`. `Html.t` hanya untuk server; tidak ada kode yang jalan
  di browser selain htmx.
- **Database:** `Sql` seperti Turso dengan `@deriving(sql)` (T131–T133),
  `hex/sqlite` dan `hex/postgres` (T134–T135). Query ditulis sebagai
  string SQL.
- **Codegen:** Cranelift untuk debug dan LLVM 19 untuk `--release`, dengan
  `--target` untuk macOS dan Linux (T141; Windows ditunda, D113).
- **Runtime:** satu crate `hex-runtime` dengan `std`, `mio`, `mimalloc`,
  `ring`, `rustls` dan `h2`.
- **Stdlib:** belum ada `Path`, `Process`, `Toml`, `Regex`, `Compress`,
  `Iter`, `Fs.openFile` dengan handle file (D25), atau zona
  waktu bernama di `Date`. Trait `Iterable` sudah ada (prelude).
  Semua 44 modul ada datar di `lib/std/` dan dipakai dengan nama tanpa
  import; paket dari registry juga lewat nama global (D73).
- **Test:** belum ada `Test.golden`, `Test.serial`, `hex test -cover`,
  `hex test ./sub/...`, `Time.withFixed`, `Env.withVars` atau
  `Log.collect`.
- **Paket:** dependency `path` dan versi dari registry statis (D72),
  cache per versi di `~/.hex/cache`, satu `hex.lock` per paket, dan
  ketergantungan melingkar adalah error. Belum ada workspace, perintah
  dari root, LSP lintas paket, atau dependency git.
- **Tooling:** `hex dev` me-restart program, tetapi belum me-reload
  browser.

## Kapan M6 selesai

M6 selesai kalau:

- **std inti dan modul bawaan (D136, D138):** `lib/core` dan `lib/hex`
  terpisah dan dijaga test; modul `hex/...` (termasuk `hex/postgres` dan
  `hex/sqlite`, tanpa `[dependencies]`) dipakai dengan namanya; tipe
  error modul bawaan keluar dari prelude; dan file test bernama
  `.test.hex`, di semua kode repo, spec dan README;
- **web (D133, D134):**
  - `Alpine` sudah tidak ada di stdlib, `hex html-to-hex`, spec, README
    dan contoh;
  - `Htmx` bertipe menargetkan htmx 4, dengan ekstensi resmi yang dipilih
    D134;
  - server melayani htmx 4 (D135): cookie bertanda tangan, body streaming
    dan SSE, WebSocket, form dengan field file, JSON yang didekode ke
    tipe, file statis, dan middleware dasar;
- **SQL bertipe (D102):**
  - tabel ditulis sebagai record dengan `@deriving(table)`, dan query
    sebagai rangkaian `Query.*` yang diterjemahkan ke SQL saat build;
  - database dibuka dengan `Postgres.connect` atau `Sqlite.connect`, dan
    dialek query diketahui dari tipenya saat build (D140);
  - migration dibuat oleh `hex db generate` dari skema yang ditulis di
    kode, dan bisa dijalankan program sendiri dengan `Query.migrate`;
  - Postgres dan SQLite sama-sama didukung, juga di satu program;
- **tata letak data (D132):** benchmark array record ada di suite, dan
  array record datar dikerjakan atau diputuskan tidak dikerjakan dengan
  angka itu sebagai dasarnya (T229, T230);
- **sisa stdlib:** `Path`, `Process`, `Toml`, `Regex`, `Compress`,
  `Iter`, `Fs.openFile` dengan `File`, dan zona waktu bernama;
- **sisa test:** `Test.golden`, `Test.serial`, `-cover`, `./sub/...`,
  dan override `Time`, `Env` dan `Log`;
- **`hex dev`** me-reload browser setelah setiap perubahan, termasuk
  perubahan halaman;
- **paket:** workspace dengan satu `hex.lock` di root, perintah dari
  root, `target/` bersama dan LSP lintas member (D110), dan dependency
  dari git (D111);
- **penerimaan:**
  - aplikasi contoh `examples/m6/` jalan persis seperti ditulis (T186),
    dengan kedua backend, di macOS dan Linux;
  - penerimaan M1–M5 tetap lolos, dan penjaga regresi (T81) tidak
    menemukan regresi.

Penomoran tugas melanjutkan M5 (T154 dan seterusnya). Kalau M5 masih
menambah tugas saat rencana ini disetujui, nomor di sini digeser dulu.
Seperti di M5, nomor tidak diubah saat rencana ditambah, jadi urutannya
mengikuti fase, bukan nomor: T191–T192 ada di F0, T219–T227 di F0b,
T193 di F2, T228 di F6, T229–T230 di F5, T231 di F0b, T232 di F4, dan fase
paket (T187–T190) ada sebelum penutup (T185–T186).

## Cara kerja

Sama dengan M5, ditambah:

- **Bertipe di server.** Query dan halaman ditulis dalam Hex. Atribut
  htmx menerima route dan id target sebagai nilai, dan tidak ada string
  SQL untuk query yang tercakup `Query`. Jalan keluarnya
  (`Htmx.Live.unchecked`, `Sql.execute`) tetap ada
  dan terlihat waktu review.
- **Satu sumber untuk htmx 4.** Kosakata `Htmx` mengikuti
  `four.htmx.org` untuk versi yang dikunci (D134), bukan dokumentasi
  `htmx.org` yang masih 2.x.
- **Nama dari JS dan Node** untuk modul stdlib baru (D92, D94), kecuali
  ada alasan tertulis: `Path` seperti `path`, `Regex` seperti `RegExp`.
- **Dokumentasi ikut di tugas yang sama.** Setelah T191 dan T192, setiap
  item `pub` baru di stdlib datang dengan `/** */` dan contohnya, di tugas
  yang membuatnya. Test T192 menjaganya.

## Keputusan

Sudah diputuskan (lihat `docs/decisions.md`):

| Keputusan | Isi | Tugas |
| --- | --- | --- |
| D136, D138 | Std inti (§3 ditambah `Error`, `Console`, `Json`, `Task`, `Shared`, `Channel`) di `lib/core`, sisanya modul bawaan `hex/...` di `lib/hex`, termasuk `hex/postgres` dan `hex/sqlite`; modul bawaan dipakai dengan namanya, tanpa `import` (D138 menggantikan D136 poin 2), dan paket pihak ketiga dengan nama dari `hex.toml` (D73, `as`); file test `.test.hex` dengan `Test`, `Bench`, `Fuzz` hanya di file test; `fsError`, `flagError`, `httpError` keluar dari prelude (k); `hex/query` dan `Http.Reply` (m); test penjaga lapisan (n). Nama yang sama: paket sendiri, lalu `hex.toml`, lalu bawaan, dengan `[modules]` untuk memberi nama lain ke modul bawaan (D138 a); driver yang di-link tidak lagi dari `[sql] drivers` (D138 b digantikan D140) | T219–T227 (T221 batal) |
| D137 | Penerjemah `Query` ke SQL tetap di compiler dan saat build (D102), sebagai modul sendiri di atas lapisan refleksi D112, dengan setiap dialek di belakang satu antarmuka; pindah ke `hex/query` ditinjau di M7 | T179–T183 |
| D140 | Database dipilih di kode: `Postgres.connect` dan `Sqlite.connect`, `Sql.connect` dihapus; `Sql.t<'d>` dengan `Postgres.t` dan `Sqlite.t`, dan dialek `Query` dari tipe itu saat build; skema di kode (`Postgres.schema("nama", [...])`), `migrations/<nama>/` per paket, `Query.migrate` dengan migration di dalam binary, seed sebagai kode biasa; `[sql]` dan `[db]` hilang dari `hex.toml` (menggantikan D87, D138 b, dan bagian dialek D102) | T219, T222, T223, T226, T179–T184, T228 |
| D25 | `Fs.openFile`, bukan `Fs.open`: `open` tetap kata kunci | T154, T160 |
| D114 | Contoh di `## Examples` dijalankan `hex test` (ekspresi `bool` harus `true`), juga untuk paket pengguna; hanya melihat item `pub`; pagar `hex ignore` dilewati | T192 |
| D134 | `Htmx` untuk htmx 4: `Htmx.Live` dengan kosakata kecil bertipe dan `unchecked`; semua ekstensi inti termasuk `hx-ws`; `htmx.js` terserah pengguna (file sendiri di `public/` atau CDN; salinan bawaan dibatalkan D191), tanpa kunci di `hex.toml`; `public/` lewat `Http.static`, layout fungsi biasa | T210, T211, T244, T245, T216 |
| D144, D145 | Urutan nama modul: paket sendiri, `hex.toml`, bawaan, lalu inti, tanpa error. Nama modul adalah nama file dengan huruf pertama dibesarkan; folder tidak ikut (menggantikan D14), nama unik per paket, `testdata/` bukan modul | T222, T231 |
| D153 | `@deriving(table)` berdiri sendiri: tidak menyertakan dan tidak mensyaratkan `@deriving(sql)` | T179 |
| D149 | Komponen bergaya Elm di server lewat htmx, cara Livewire: `init`, `update`, `view`; `model` ikut di halaman bertanda tangan; state client lewat `Htmx.Live`, terpisah lewat tipe; tanpa state di server | T232 |
| D102 | SQL bertipe: `@deriving(table)` dengan atribut `@table.*`, `Query` yang diterjemahkan ke SQL saat build, migration lewat `hex db`; tipe insert `userInsert`; `Date.t` di SQLite sebagai teks ISO UTC; collation per byte (`collate "C"`) | F6 |
| D103 | Doc comment `/** */`, dan deskripsi serta contoh seperti ReScript di setiap item `pub` stdlib | T191–T192 |
| D135 | Server untuk htmx 4: cookie bertanda tangan, body streaming dan SSE, WebSocket server di `std` (`Http.WebSocket`), form dengan field file, JSON bertipe, file statis dan `Mime`, middleware dasar; tanpa helper session, form ke record, dan usulan stdlib lain | T212–T218 |
| D133 | `Alpine` dihapus; island WASM dibatalkan (menggantikan D101, D105, D106; `Http.live` tetap dihapus); `Htmx` bertipe menargetkan htmx 4 dengan ekstensi resminya | T209–T211 |
| D107 | `Compress` seperti `zlib` Node termasuk brotli (`flate2`, `brotli`); `Regex` di atas crate `regex`; `Toml` di `std` lewat crate `toml`, menggantikan parser `hex.toml` (D45); zona waktu seperti Go (database sistem, atau data tanam lewat `hex.toml`) | T157–T159, T165 |
| D108 | `Path` seperti `node:path`; `Process.run` dan `spawn` seperti `child_process.spawn`, tanpa shell; `Regex` seperti `RegExp` | T155, T157, T161 |
| D109, D143 | Route bertipe dengan pattern matching: route sebagai variant dengan `@deriving(Http.Route)`, parameter dari path dan query, path dicek saat compile, `switch` yang lengkap; dipakai `Http.routes`, `Http.href` dan `Htmx.request` lewat trait `Http.Route`. Tanpa kontrak jawaban: `Reply`, `Http.Call`, `Http.client` dan `Api.Client` tidak dibuat, dan kontrak dibahas di M7 (D143). `Http.Route` M5 (route sebagai nilai) dihapus, route string `Http.get` tetap. Atribut memakai `@Http.Route.*` (D151) | T172, T210 |
| D110 | Workspace: `[workspace] members`, `{ workspace = true }`, satu `hex.lock` di root, perintah dari root dengan `-p`, `target/` bersama, LSP lintas member; siklus tetap error | T187–T189 |
| D111 | Dependency git seperti Cargo: `{ git, tag \| rev \| branch }`, sha commit dan sha256 di lock, arsip lewat `curl` atau perintah `git`; tidak bisa di-publish ke registry | T190 |
| D139 | Paket dari git: `dir` untuk sub-folder repo; kunci di `[dependencies]` adalah nama paket; `git` boleh folder di mesin ini; salah satu dari `tag`, `rev`, `branch` wajib, dan `branch` hanya pindah lewat `hex update`; `hex add --git` dan bentuk pendek `host/path@ref`; `[workspace.dependencies]` | T187, T190 |
| D112 | Deriving buatan pengguna di M7; di M6, `@deriving(Http.Route)` dan `@deriving(table)` ditulis di atas lapisan refleksi internal, tanpa API baru untuk pengguna | T172, T179 |
| D123 | SSG lewat `Http.prerender(app, ~paths, ~outDir)` dengan router yang sama untuk serve dan build; `Fs.mkdir`, `readDir`, `copy`, `remove`, `readBytes`, `writeBytes` seperti Node | T204a, T204, T205 |
| D98, D99 | `Channel.receive` dibuka; `Channel.trySend` memberi `result<unit, channelError>` dengan `Full \| Closed`, tanpa menunggu; `send` tidak berubah | T193 |

Tidak ada keputusan yang masih terbuka (2026-11-20). D141 gugur oleh
D143; D142 diputuskan (tidak ada `hex check`); D144 diputuskan (nama
sendiri menang, juga atas modul inti), dengan pesannya di T231. Yang
ditanyakan
di dalam tugasnya sendiri: crate atau data zona waktu (T165), letak
SQLite (T226), dan percobaan penerjemahan `Query` per dialek (T180).

## Arsitektur M6

```
hex-runtime
  scheduler, io, http, tls, crypto seperti M5
  process   Process.run dan spawn, pipe, sinyal; Unix (D113)
  fs        File (D25)
  regex, compress, toml, tz
lib/core    modul global (D136): prelude, angka, Math, Char, String, Bytes,
            Option, Result, Array, Map, Set, Iter, Error, Console, Json,
            Task, Shared, Channel
  iter
lib/hex     modul bawaan hex/<nama>, dipakai dengan namanya (D138)
  postgres, sqlite   driver bawaan, dari packages/ (T226): connect,
            t = Sql.t<dialect>, schema (D140)
  path, process, toml, regex, compress
  htmx      Htmx untuk htmx 4 dan ekstensinya (D133, D134); tanpa Alpine
  http      ditambah Http.routes, Http.href dan trait Http.Route
            (D109, D143)
  query     Query.* (D102), path hex/query (D136 m)
hex-types
  stdlib    tabel modul global dan modul hex/..., masing-masing dengan path
  resolve   urutan nama: paket sendiri, hex.toml, bawaan; [modules]
            (D138 rincian a)
  route     @deriving(route): parse, Client, href; cek path (D109)
  deriving  @deriving(table), tipe insert
  reflect   lapisan refleksi internal (D112): field, atribut, varian,
            payload, dan lambda sebagai pohon ekspresi
  query     lambda Query menjadi pohon tanpa dialek saat cek tipe, modul
            sendiri di atas reflect; satu antarmuka per dialek (D137);
            skema (D140)
hex-codegen
  cover     instrumentasi untuk -cover
  query     teks SQL per dialek saat generik dijadikan konkret, lewat
            antarmuka dialek; migration ditaruh di binary (D140)
hex-cli
  dev       reload browser lewat SSE
  db        hex db generate, migrate, push; skema dibaca dari kode,
            migrations/<nama>/ per paket (D140)
  test      -cover, -update, ./sub/...
  workspace [workspace], lock di root, -p, target/ bersama (D110)
  git       dependency git, cache git, hex update (D111)
  fetch     hex fetch dan hex cache clean (D110)
```

## Tugas

### F0. Keputusan dan dokumentasi stdlib

Fase ini dikerjakan pertama. Semua kode M6 sesudahnya langsung memakai
`/** */`, dan modul baru datang dengan dokumentasinya (lihat "Cara
kerja").

- [x] **T154: Spec M6.** Spec diperbarui untuk D25, D102, D107–D114, D133–D135
  dan D139–D140:
  - reference: `@deriving(table)` dan atribut `@table.*`,
    `@deriving(route)`;
  - stdlib §5 (tabel tingkat interaktivitas tanpa Alpine dan island,
    `Htmx` untuk htmx 4, route bertipe, D109 dan D143), §6 (`Query`,
    `Compress` dengan brotli) dan §4 (`Path`, `Process`);
  - overview: `hex db`.

  Tidak ada kode di tugas ini.

  Catatan hasil (2026-11-20), dikerjakan bersama T219:
  - **stdlib:** §2 (lapisan), §4 (`Fs.openFile`, `Path`, `Process`,
    zona waktu bernama dan `[build] tzdata`), §5 (cookie, streaming dan
    SSE, WebSocket, form dan JSON, file statis, middleware,
    `Http.prerender`; bagian baru "Typed routes"; halaman HTML untuk
    htmx 4 tanpa Alpine dan island), §6 (`Regex`, `Compress`, `Toml`;
    bagian baru "Databases": `Sql.t<'d>`, `@deriving(table)`, `Query`,
    skema dan migration), §7 (`.test.hex`, contoh di doc comment,
    `Process.withMock`), §8 (modul yang menyusul) dan §9.
  - **reference:** §8 (`@deriving(table)` dan `@deriving(route)`), §9
    (urutan nama modul, tanpa `import`), §13 (isi `hex.toml`,
    dependency git, workspace, perintah paket) dan dua baris di §14.
  - **overview:** `hex db`, `hex add` dengan git, dan paragraf stdlib.
  - **Test korpus:** blok stdlib §4 kembali di-parse (`Fs.openFile`).
    Dua blok yang memakai `@route.*` pada konstruktor dilewati sampai
    T172, karena parser belum mengenal atribut di sana.
  - **Yang muncul saat menulis:** bentuk pemanggilan route (D141),
    yang lalu gugur oleh D143: route tidak lagi membawa kontrak, dan
    stdlib §5 serta reference §8 ditulis ulang menurut D143 hari itu
    juga. `hex check` dari D110 tidak ditulis di spec, dicatat sebagai
    D142.
  - **Yang belum masuk spec:** doc comment `/** */` (D103, T191) dan
    `Channel.trySend` (T193) ditulis di tugasnya sendiri.
- [x] **T191: Doc comment `/** */`** (D103):
  - `/** */` menempel ke item berikutnya, termasuk di atas decorator,
    dan `/***` di awal file adalah dokumen modul;
  - `///` kembali menjadi komentar biasa, di mana pun, seperti di JS
    (D103, diubah 2026-11-20: tanpa error untuk `///` di atas item);
    `/* */` tetap boleh bersarang;
  - baris di dalam `/** */` boleh diawali `*` seperti JSDoc;
  - `hex fmt`, hover dan `hex doc` menampilkan teksnya tanpa `/**` dan
    `*/`, termasuk contoh di bawah `## Examples`;
  - reference §1 diperbarui;
  - semua `///` di `lib/std`, `examples/`, `packages/`, `bench/` dan test
    diubah otomatis, termasuk yang ditulis selama sisa M5.

  Test: snapshot lexer dan parser, `///` di atas item yang tidak menjadi
  dokumentasi, `hex fmt` yang stabil, dan hover serta `hex doc` dengan
  contoh.

  Catatan hasil (2026-11-20):
  - **Lexer:** `/** */` adalah doc comment dan `/*** */` dokumen modul;
    `/**/`, `/***/` dan empat bintang atau lebih tetap komentar blok.
    `///` komentar baris biasa.
  - **Parser:** doc adalah satu komentar `/** */` tepat di atas item,
    juga di atas decorator. `/*** */` sebelum token pertama file masuk
    ke `SourceModule.doc`. Peringatan untuk `/** */` yang tidak diikuti
    item, dan untuk `/*** */` yang bukan di awal file.
  - **Teks doc** dibaca satu fungsi, `hex_syntax::doc_text`, dipakai
    hover dan `hex doc`: penanda dibuang, indentasi bersama dibuang, dan
    `*` di awal tiap baris (gaya JSDoc) dibuang.
  - **`hex fmt`:** doc comment beberapa baris ikut indentasi item di
    bawahnya; baris di dalamnya mempertahankan indentasi relatifnya.
  - **`hex doc`:** dokumen modul tampil di bawah nama modul.
  - **Migrasi:** 467 komentar di 37 file `.hex` (`lib/std`, `examples`,
    `packages`) diubah oleh skrip sekali pakai. Satu diubah tangan,
    karena teksnya berisi `*/*` (`Http.fetch`).
  - **Tidak dikerjakan di sini:** hover pada nama modul, yang belum ada
    untuk modul dari file lain; dokumen modulnya ikut di T224.
- [x] **T192: Deskripsi dan contoh untuk setiap item `pub` di `lib/std`**
  (D103):
  - bentuknya seperti stdlib ReScript: baris pertama menyebut
    pemanggilan dalam backtick, lalu apa yang dilakukannya, tautan ke JS
    atau Node kalau perilakunya sama, lalu `## Examples` dengan pagar
    `hex`, ditulis dari luar modul dan dicek dengan `==`;
  - mencakup semua modul yang ada setelah M5 (sekitar 544 item di 38 file
    pada 2026-11-14, ditambah modul sisa M5);
  - dikerjakan per modul, dan boleh dibagi ke beberapa sesi;
  - satu test di repo gagal kalau ada item `pub` di `lib/std` tanpa
    `/** */` atau tanpa `## Examples`;
  - apakah contoh-contoh ini dijalankan `hex test` mengikuti D114, yang
    diputuskan sebelum tugas ini dimulai;
  - dikerjakan sesudah F0b, jadi file-nya sudah di `lib/core/` dan
    `lib/hex/`.

  Catatan hasil, bagian pertama (2026-11-21): mekanismenya. Isi per
  modul belum; tugas ini tetap terbuka.
  - **`hex test` menjalankan contoh di doc comment** (D114). Tiap pagar
    `hex` di bawah `## Examples`, di `/** */` item `pub` atau di `/***
    */` modul, menjadi satu test bernama itemnya (`Store.add`,
    `Store.add#2`). Baris `a == b` yang salah menampilkan kedua nilai,
    baris `bool` lain menampilkan "is false", keduanya dengan letak
    barisnya di komentar. Error compile juga menunjuk baris di komentar.
    Contoh hanya melihat item `pub`; `hex ignore` dilewati; `hex build`
    tidak meng-compile contoh.
  - **Cara kerjanya:** tiap modul yang punya contoh dimuat sekali lagi
    sebagai modul tersendiri pada posisi teks yang sama, jadi letak
    error tidak perlu dipetakan, dan aturan `pub` yang biasa berlaku.
  - **Contoh `lib/` dijalankan di repo ini** lewat flag tersembunyi
    `hex test -std`, dari satu test e2e; proyek pengguna tidak
    menjalankannya.
  - **Test penjaga** `every_pub_item_of_the_library_is_documented`
    (`crates/hex-types/tests/library_docs.rs`), dengan daftar modul
    yang belum selesai. Modul yang sudah lengkap tetapi masih di daftar
    membuat test gagal.
  - **Aturan (dipertegas Damaera, 2026-11-21, dicatat di D103):** contoh
    wajib untuk `pub let`; tipe, modul dan trait cukup deskripsi.
    Aturannya ada di satu fungsi, `missing()`.
  - **Selesai (2026-11-22):** semua modul di `lib/core` dan `lib/hex`
    punya deskripsi untuk setiap item `pub`, dan contoh untuk setiap
    `pub let`: 846 contoh dijalankan `hex test -std` (templat angka sekali
    per modul angka; `Date` juga dicoba di TZ Jakarta dan New York). Daftar
    modul yang belum selesai di test penjaga dihapus, jadi item `pub` baru
    di stdlib langsung harus punya doc dan contoh.
  - **Contoh `hex ignore`:** yang butuh jaringan, server, sertifikat atau
    soket (`Net`, `Tls`, `Dgram`, `Dns`, `Postgres`, `Http.serve`), yang
    hanya mencetak (`Console`, `Log`), atau yang menyebut `Test`, `Bench`
    dan `Flag.parse`. `Sqlite` dan `Http.fetch` dijalankan sungguhan
    (basis data di memori, dan `Http.withMock`).
  - **Perubahan penunjang:** `fill` templat angka hanya membaca kata huruf
    kecil sesudah `#` sebagai penanda (`## Examples` adalah judul), dan
    tiap templat punya `{M}` (nama modul) serta `{2}`, `{3}`, `{7}` (angka
    kecil dengan akhiran tipe) untuk contoh; snapshot dan nomor baris di
    test mengikuti doc baru.
  - **Batasan:** contoh tidak bisa memakai `?`; `Test`, `Bench` dan
    `Fuzz` tidak bisa disebut di contoh, jadi contoh `Test.hex` memakai
    `hex ignore`; hanya baris di
    tingkat atas pagar yang dicek; contoh di templat angka akan jalan
    sekali per modul angka.
  - `cargo test` penuh hijau (2026-11-22), `clippy` dan `fmt` bersih.
    Tugas ini tidak menyentuh codegen atau runtime, jadi `bench/check.sh`
    dan cek Linux per tugas tidak dijalankan; cek Linux penuh ikut di
    akhir fase.

### F0b. Std inti dan modul bawaan (D136, D138)

Fase ini dikerjakan sesudah T191 dan sebelum T192, F1 dan F2. Modul baru
dari F1 dan F2 (`Path`, `Regex`, `Toml`, `Compress`, `Process`, `Mime`)
langsung dibuat di `lib/hex/`.

D138 (2026-11-20) menggantikan sintaks `import` dari D136: modul bawaan
tetap dipakai dengan namanya, seperti di M5, jadi fase ini tidak lagi
menyentuh lexer dan parser, dan tidak ada migrasi import. T221 batal dan
nomornya tidak dipakai lagi; T222–T225 mengecil.

Fase ini tidak menyentuh codegen atau runtime, kecuali T226 kalau SQLite
masuk ke `hex-runtime` (D136 poin 7). `bench/check.sh --stats-only` dan
cek Linux hanya diperlukan di T226.

- [x] **T219: Spec D136 dan D138.** Tidak ada kode di tugas ini.
  - stdlib §1 dan §2 (lapisan: inti, modul bawaan `hex/...` yang dipakai
    dengan namanya, paket pihak ketiga), §7 (`.test.hex`, `Test`, `Bench`
    dan `Fuzz` hanya di file test), §8 (paket resmi menjadi bawaan), dan
    kolom path di setiap tabel modul §3–§7;
  - reference §9 (urutan nama modul: paket sendiri, `hex.toml`, bawaan)
    dan §13 (`hex.toml`: `as` tetap, `[modules]`; tanpa `[sql]` dan
    `[db]`, D140; test di `.test.hex`); reference §1
    tidak berubah, karena tidak ada kata kunci baru;
  - stdlib §6 dan §8 menurut D140: `Sql.t<'d>`, `Postgres.connect` dan
    `Sqlite.connect` menggantikan `Sql.connect`, skema, `Query.migrate`
    dan folder `migrations/`;
  - D86 ditandai digantikan oleh D136 di arsipnya; D73 tetap berlaku.

  Bisa digabung dengan T154 kalau keduanya dikerjakan di hari yang sama.

  Catatan hasil (2026-11-20): dikerjakan bersama T154; rinciannya di
  sana. Tabel modul di stdlib §4–§6 punya kolom path (inti di §3 tidak punya
  path), D86
  ditandai digantikan D136, dan reference §14 mendapat baris "Imports"
  dan "Database choice".
- [x] **T220: `lib/std` dipecah menjadi `lib/core` dan `lib/hex`** (D136
  rincian g), tanpa perubahan perilaku:
  - file dipindah dengan `git mv`;
  - `hex-types/src/stdlib.rs`: tabel modul inti dan tabel modul `hex/...`
    dengan path-nya (`"hex/http"`), `is_source`, `root`, dan
    `template_instance`;
  - rujukan ke `lib/std` di `hex-lsp`, `hex-cli` (`native.rs`, `hex doc`),
    `hex-codegen`, komentar `hex-runtime`, dan test;
  - `fsError`, `flagError` dan `httpError` pindah dari `prelude.hex` ke
    `Fs`, `Flag` dan `Http` (D136 k), dengan nama lamanya tetap terlihat
    global sampai T225;
  - satu test repo yang gagal kalau file di `lib/core` menyebut modul
    `lib/hex` (D136 n).

  Test: `cargo test` penuh tanpa snapshot yang berubah, kecuali path file
  di pesan error.

  Catatan hasil (2026-11-20):
  - **File:** 18 ke `lib/core` (prelude, templat `integer` dan `float`,
    `math`, `char`, `string`, `bytes`, `option`, `result`, `array`,
    `map`, `set`, `error`, `console`, `json`, `task`, `shared`,
    `channel`) dan 24 ke `lib/hex`, semuanya dengan `git mv`. `Test`,
    `Bench` dan `Fuzz` ada di `lib/hex`.
  - **`stdlib.rs`:** tabel `CORE` dan `BUILT_IN`; `stdlib::path("Http")`
    memberi `hex/http` dan `None` untuk modul inti; `is_core`;
    `is_source` mengenal dua folder, dan file bawaan hanya dikenal di
    foldernya sendiri.
  - **Nama file di pesan** menjadi `core/array.hex` dan `hex/http.hex`
    (dulu `std/...`). Snapshot yang memuatnya berubah hanya di situ.
    `hex doc` tetap mengelompokkan semuanya di bawah `std`.
  - **Test penjaga** (D136 n): `the_core_names_no_built_in_module` di
    `stdlib.rs`. Pengecualiannya prelude, yang menyebut `Net`, `Tls`, `Bytes`, `Url`, `Sqlite`, `Sql`, `Postgres` dan `Http`
    lewat `httpError`; test itu gagal juga kalau pengecualian itu sudah
    tidak diperlukan.
  - **Tidak dikerjakan di sini: pemindahan `fsError`, `flagError` dan
    `httpError`.** Supaya nama lamanya tetap terlihat global, resolver
    butuh alias sementara yang dibuang lagi di T225. Pemindahannya
    digeser ke T225, bersama migrasi kode yang memakainya, jadi tugas
    ini murni pemindahan file.
  - `cargo test` penuh: satu test e2e gagal karena kode test-nya masih
    mencari awalan `std/` saat membuang nomor baris; sesudah dibetulkan
    lolos di debug dan `--release`.
- [x] **T222: Urutan nama modul dan `[modules]`** (D138 rincian a):
  - nama modul dicari di paket sendiri, lalu `hex.toml`, lalu modul
    bawaan; modul sendiri atau dependency yang bernama sama dengan modul
    bawaan menutupnya tanpa error;
  - `[modules] HexHttp = "hex/http"` memberi nama lain ke modul bawaan,
    termasuk tipe (`HexHttp.Request.t`), submodul dan `open`;
  - pengecekan fungsi khusus (`is_stdlib`, misalnya `Sql.rows`) dan kode
    yang ditulis compiler (`@deriving(sql)`, `@deriving(flags)`,
    `Postgres.schema`) mengenali modul bawaan lewat identitas, jadi tetap benar
    saat namanya tertutup atau diganti;
  - error: path `hex/...` yang tidak ada (dengan "did you mean"), nama di
    `[modules]` yang sama dengan modul sendiri, modul inti atau nama
    lain di `hex.toml`.

  Test: snapshot error per kasus; e2e dengan `src/http.hex` milik sendiri
  di samping `hex/http` yang diberi nama lain; `@deriving(sql)` di
  program yang menutup nama `Sql`.

  Catatan hasil (2026-11-20):
  - **Urutan:** nama dari `hex.toml` paket itu (dependency, lalu
    `[modules]`), modul paket sendiri, lalu modul bawaan. Bentrok antara
    nama `hex.toml` dan modul sendiri tetap error, jadi urutan keduanya
    tidak pernah menentukan.
  - **Dependency boleh bernama seperti modul bawaan** (`Http`), dan
    mengambil nama itu di paket yang mendeklarasikannya. Yang tetap
    error hanya nama modul inti dan `Iter`. Nama modul bawaan yang belum
    ada (`Path`, `Regex`, `Toml`) sekarang bebas dipakai dependency.
  - **`[modules]`** berlaku per paket, untuk nilai, tipe, submodul dan
    `open`. Sembilan error-nya punya snapshot; path yang hampir benar
    mendapat "did you mean".
  - **Identitas:** modul bawaan dikenali dari file definisinya, bukan
    dari nama di kode. `@deriving(json)`, `@deriving(sql)`, pemuatan
    `Test`, `Error`, `Fuzz` dan driver SQL memakai `stdlib_module`.
    Dua tempat yang hanya membandingkan nama diperbaiki: `Flag.parse` di
    checker, dan pencarian `Json`, `Sql` serta `Map` di codegen.
  - **`mounts`** sekarang memberi `Mounts { deps, built_in }`, supaya
    `[modules]` sampai ke loader juga untuk paket tanpa dependency.
    Language server meneruskannya, dan completion mengenal nama baru.
  - **Batasan yang diketahui:**
    - tipe dari modul yang diberi nama lain dicetak dengan nama aslinya
      di pesan error (`HexHttp.Response.t` tampil sebagai
      `Http.response`), juga kalau program punya `Http` sendiri;
    - `hex doc` belum diubah: modul bawaan yang tertutup bisa tanpa
      halaman, dan dua halaman bisa sama-sama bernama `Http` (T224);
    - di dalam file sebuah dependency yang dipasang sebagai `Http`,
      nama `Http` berarti modul bawaan.
  - **D144 (diputuskan sesudah tugas ini):** file sendiri yang bernama
    seperti modul inti (`src/array.hex`) menutup modul inti, seperti
    sebelum tugas ini. Pesan yang menjelaskannya dan test-nya ada di
    T231.
  - `cargo test` penuh: 771 lolos. `bench/check.sh --stats-only` tanpa
    regresi.
- [x] **T231: Nama modul dari nama file, tanpa folder** (D145, D144),
  sesudah T222 dan sebelum T223:
  - **Loader:** daftar semua file `.hex` di bawah `src/`, dibuat sekali,
    tanpa folder `testdata/` dan tanpa file test. Nama modul adalah nama
    file dengan huruf pertama dibesarkan; `module_name` dan
    `module_file` (yang mengubah `snake_case`) diganti daftar itu.
    Berlaku di `DirLoader`, `PackageLoader`, loader di memori untuk
    test, dan language server.
  - **Error baru:**
    - dua file yang memberi nama modul yang sama, menunjuk keduanya;
    - `Net.Http` saat `Http` ada di folder `net/`: "folder bukan bagian
      nama modul", dengan saran `Http`.
  - **Pesan D144:** "tidak ditemukan" pada modul milik paket yang
    menutup modul bawaan atau inti menyebut hal itu, dan untuk modul
    bawaan menyarankan `[modules]`. Test yang menegaskan urutan D144,
    termasuk file sendiri yang bernama seperti modul inti.
  - **Alat lain:** `hex test` (mencari file test dan modul yang
    diujinya), `hex doc`, `hex fmt`, dan completion nama modul.
  - **Migrasi:** file dengan `_` di `examples/`, `packages/`, `bench/`
    dan test diganti nama menurut konvensi (`HttpClient.hex`); modul
    yang sekarang lewat folder diratakan; file `lib/core` dan `lib/hex`
    menjadi huruf besar (`Array.hex`, `Http.hex`), jadi nama di pesan
    menjadi `core/Array.hex`.
  - **Spec:** reference §9 dan §13, stdlib §7.

  Test: snapshot kedua error; satu program yang file-nya dipindah ke
  folder lain tanpa mengubah kode; `http_client.hex` menjadi
  `Http_client`; file `.hex` di `testdata/` tidak menjadi modul;
  dependency tetap di bawah nama paketnya. `cargo test` penuh.

  Catatan hasil (2026-11-20):
  - **Loader:** `Modules`, daftar per paket dari nama modul ke file,
    dibuat sekali dengan menelusuri `src/`. `module_name` hanya
    membesarkan huruf pertama; `module_file` dan pencarian lewat path
    dihapus. Yang dilewati: `testdata`, folder tersembunyi, `target`,
    `node_modules`, dan folder yang punya `hex.toml` sendiri.
  - **Error:** dua file dengan satu nama modul (menunjuk keduanya);
    `Net.Http` saat `Http` ada di folder `net/`, dengan perbaikan cepat;
    dan pesan D144 pada "has no value" kalau modul milik paket menutup
    modul bawaan (saran `[modules]`) atau inti (saran ganti nama file).
    Tambahan di luar teks tugas: `HttpClient` saat file-nya
    `http_client.hex` menyebut bahwa modulnya `Http_client`.
  - **Alat:** `hex test`, `hex doc` dan language server memakai daftar
    yang sama; completion mengenal modul di dalam folder.
  - **Spec:** reference §9 dan §13, stdlib §7.
  - **Migrasi:** tidak ada file sungguhan yang perlu diganti nama; di
    `examples/`, `packages/` dan `bench/` tidak ada file dengan `_` dan
    tidak ada modul lewat folder. Beberapa fixture test disesuaikan.
  - **Digeser ke T225:** file `lib/core` dan `lib/hex` menjadi huruf
    besar. Itu rename murni yang mengubah banyak snapshot.
  - **Batasan yang diketahui:**
    - dua file bernama sama yang tidak disebut kode mana pun tidak
      dilaporkan `hex build`; `hex test` dan `hex doc` selalu menolak;
    - file tanpa `hex.toml` membuat seluruh foldernya ditelusuri pada
      tiap build, jadi `hex run ~/x.hex` menelusuri folder home;
    - pesan D144 hanya untuk file, bukan untuk `module Array = {...}`
      bersarang atau kalau yang menutup adalah file utama;
    - language server menelusuri ulang file paket pada tiap pengecekan.
  - `cargo test` penuh (sub-agen): 778 lolos dan 1 gagal karena snapshot
    yang ditulis sebelum satu pesan diubah; sesudah dibetulkan file
    test itu lolos (54). Suite penuh tidak diulang sesudah itu.
- [x] **T226: `hex/postgres` dan `hex/sqlite` bawaan** (D136 poin 1 dan
  7, D140 rincian 1–4; menggantikan D86 dan D87), sebelum T223 (D146):
  - letak SQLite diputuskan dulu (D136 poin 7): ukuran binary hello world
    dan `examples/m5` diukur dengan dan tanpa SQLite di-link;
  - `packages/postgres/src` pindah ke `lib/hex/postgres/`, dan
    `packages/sqlite` (Hex dan crate native-nya) ke `lib/hex/sqlite/`
    ditambah runtime atau library jadi sesuai keputusan itu;
  - `Sql.t` menjadi `Sql.t<'d>`; setiap driver punya tipe tanda
    `dialect`, `t = Sql.t<dialect>`, dan `connect` di akar modulnya
    (`Postgres.connect`, `Sqlite.connect`). Diperiksa dulu bahwa modul
    bawaan bisa punya nilai di akarnya di samping sub-modulnya;
  - `Sql.connect` dan modul penerus yang dibuat `hex build` (D87)
    dihapus. Memakai `Sql.connect` atau `Postgres.Driver.connect` adalah
    error yang menyarankan `Postgres.connect`;
  - driver ikut di-link kalau modulnya terjangkau dari `main`. Ukuran
    binary program yang hanya memakai Postgres diukur sebelum dan
    sesudah;
  - kode repo yang menulis `Sql.t` atau `Sql.connect` dimigrasi:
    `lib/`, `examples/m5`, `bench/` dan test;
  - `packages/postgres`, `packages/sqlite` dan arsipnya di
    `packages/registry` dihapus; `examples/m5/links/hex.toml` tanpa
    `[dependencies]` untuk keduanya;
  - build silang (T141, `--target`) membawa SQLite untuk target itu.

  Test: test driver yang ada (SQLite di memori, Postgres di Docker)
  tanpa `[dependencies]`; Postgres dan SQLite di satu program; snapshot
  error untuk `Sql.connect`, dan untuk fungsi satu driver yang diberi
  database driver lain; ukuran binary yang tidak memakai SQLite tidak
  naik. Kalau runtime berubah: `bench/check.sh --stats-only` dan Linux
  arm64 `--quick`.

  Catatan hasil (2026-11-20):
  - **Letak SQLite (D147): di `hex-runtime`.** `rusqlite` 0.42 dengan
    SQLite bawaan menjadi dependency runtime. `sqlite.rs` adalah crate
    native yang lama, dipindah dengan `git mv` dan tetap ditulis dengan
    `hex-ffi` (`#[export(blocking)]`), jadi runtime sekarang bergantung
    pada `hex-ffi`. Simbolnya `hex_export_hex_runtime_sqlite*`; deklarasi
    tanpa isi di `Sqlite.Native` dipetakan ke sana lewat tabel `RUNTIME`
    codegen, dan pemanggilannya menanyakan `hex_native_failed`, seperti
    crate `[native]`.
  - **Bentuk file (D147): satu file per driver.** `lib/hex/sqlite.hex`
    dan `lib/hex/postgres.hex` (1.063 baris; `Scram`, `Wire`, `Named`,
    `Config` dan `Connection` menjadi modul bersarang yang tidak `pub`).
    Nilai di akar modul bawaan di samping modul bersarangnya jalan tanpa
    perubahan compiler.
  - **`Sql.t<'d>`:** parameter yang hanya menjadi tanda diterima apa
    adanya. Tipe tandanya `pub opaque type dialect = Dialect`, dan `t =
    Sql.t<dialect>` di tiap driver.
  - **Yang dihapus:** `Sql.connect`, `schemeOf`, `noDriver` dan
    konstruktor `NoDriver` di `sql.hex`; `sql_drivers` di loader dan
    resolver, `check_sql_drivers` di checker, dan fungsi `Sql.connect(drivers)`
    yang ditulis codegen (modul penerus D87). `[sql] schemes` masih dibaca
    parser dan diabaikan sampai T223.
  - **Error baru** (snapshot `the_driver_opens_the_database`):
    `Sql.connect` (saran `Postgres.connect` atau `Sqlite.connect`),
    `Postgres.Driver` dan `Sqlite.Driver` (dengan perbaikan cepat yang
    membuang `.Driver`), `Sql.t` tanpa dialek, dan fungsi untuk
    `Postgres.t` yang diberi `Sqlite.t` ("expected
    `Sql.t<Postgres.dialect>`, found `Sql.t<Sqlite.dialect>`").
  - **Migrasi:** `examples/m5/links` tanpa `[dependencies]`, `[registry]`
    dan `hex.lock` (`Store.prepare` generik, aplikasinya `Sqlite.t`),
    `bench/db` (driver dipilih di `main`, `run` dikompilasi sekali per
    driver), dan test. `packages/` dihapus seluruhnya.
  - **Test:** yang hilang `sql_connect_finds_drivers_by_scheme` dan dua
    test "driver dari registry"; crate native dari registry tetap diuji
    test lain (`a_registry_package_carries_its_native_crate`,
    `native_crates_from_a_registry_build_locked`). Yang baru: driver
    pihak ketiga dengan dialeknya sendiri di samping `Sqlite`
    (`a_third_party_driver_has_its_own_dialect`), dan
    `only_a_program_that_names_sqlite_holds_it`.
  - **Ukuran binary** (build tanpa `--release`, runtime `--release`;
    "sebelum" memakai paket lama sebagai dependency `path`):

    | program | macOS arm64 | `--target aarch64-linux` |
    |---|---|---|
    | hello | 867.368 → 867.592 byte | 9.254.760 → 7.644.752 |
    | hanya Postgres | 3.012.960 → 3.012.544 | 11.464.672 → 9.850.520 |
    | hanya SQLite | 3.900.080 → 2.840.272 | 35.736.000 → 9.615.088 |

    - Program yang tidak menyebut `Sqlite` tidak membawa SQLite; 224
      byte di hello macOS datang dari runtime, asalnya tidak dicari.
    - Program SQLite mengecil karena tidak lagi membawa `staticlib`
      kedua dengan pustaka standar Rust-nya sendiri.
    - **Linux:** `scripts/zig-cc` sekarang memberi `-g0`. Tanpa itu `zig
      cc` memberi C info debug, dan linker menyimpan info debug kode yang
      dibuangnya, jadi setiap binary membawa 7,3 MB DWARF SQLite (hello
      16,6 MB). Angka Linux di tabel turun juga karena C lain (`ring`)
      ikut tanpa info debug. Tanpa bagian `.debug_*`, hello Linux
      1.163.256 → 1.183.336 byte.
    - Arsip runtime: macOS 28,6 → 31,5 MB, aarch64-linux 40,9 → 41,8 MB.
  - **Dibersihkan dari disk:** `target/hex-sqlite` (1,5 GB) dan
    `packages/sqlite/native/target` (680 MB), hasil build lama yang tidak
    dipakai lagi.
  - **Batasan yang diketahui:**
    - binary Linux hasil `--target` masih membawa sekitar 6,5 MB info
      debug dari musl dan pustaka standar Rust (hello 7,6 MB, 1,2 MB
      tanpanya). Itu sudah begitu sebelum tugas ini. **Dikerjakan
      sesudahnya (D148, 2026-11-21):** link Linux memakai
      `--strip-debug`. Hasil `--target aarch64-linux`: hello 7.644.752 →
      772.752 byte, hanya Postgres 9,85 → 2,46 MB, hanya SQLite 9,62 →
      2,52 MB; ketiganya jalan di Docker. `zig cc` membuang tabel simbol
      juga, jadi binary `--target` tanpa nama fungsi; link dengan `cc` di
      Linux sendiri tetap bersimbol (`a_program_carries_no_debug_info`).
      `cargo test` penuh di macOS 783 lolos; Linux arm64 `--quick` 782
      lolos, termasuk test itu dan `hex_prof_shows_the_hot_function_first`;
    - `sql_schemes` di manifest dan `Dep` tinggal tanpa pembaca, sampai
      T223;
    - pesan driver Postgres masih menyebut dirinya `hex/postgres`.
  - **Verifikasi (macOS):** `cargo test` penuh 781 lolos dan 1 gagal
    (`formatting_twice_changes_nothing`: dua deklarasi di `sqlite.hex`
    lebih dari 80 kolom); sesudah dibetulkan, test itu dan test SQLite
    lolos, dan suite penuh tidak diulang. `scripts/postgres.sh` (server
    PostgreSQL 17 di Docker) lolos. `bench/check.sh --stats-only` tanpa
    regresi. A/B kecepatan `bench/db` tidak dijalankan: kode SQLite-nya
    sama, hanya pindah crate.
  - **Linux arm64 `--quick`** (Docker): lolos, 781 test, termasuk
    `only_a_program_that_names_sqlite_holds_it` pada binary yang di-link
    `cc` di Linux. Percobaan pertama berhenti sebelum test jalan: linker
    dimatikan karena kehabisan memori saat beberapa binary test di-link
    bersamaan (`ld terminated with signal 9`); dengan
    `CARGO_BUILD_JOBS=2` lolos. Ukuran binary Linux yang di-link di
    mesinnya sendiri tidak diukur. Build silang penuh (`scripts/cross.sh`)
    dan x86-64 menunggu akhir fase.
- [x] **T223: Scope `hex/` tertutup** (D136 poin 1), sesudah T226
  (D146): sebelum T226 driver dan `examples/m5` masih memakai paket
  `hex/...` dan `[sql] schemes`, jadi tugas ini akan merusak build:
  - `hex.toml` yang mendaftarkan `hex/...` di `[dependencies]` adalah
    error yang menyebut bahwa modul itu bawaan;
  - `hex publish` dan registry menolak semua nama di scope `hex/`;
  - nama dependency tetap seperti D73 (segmen terakhir, atau `as`);
  - `[sql]` dan `[db]` di `hex.toml` adalah error yang menyarankan bentuk
    di kode (D140 rincian 4); `sql_schemes` dihapus dari parser, bersama
    sisa `sql_drivers` di loader, resolver, checker dan codegen kalau
    T226 belum membuangnya.

  Test: `crates/hex-cli/tests/package.rs` dengan paket uji di luar scope
  `hex/`, dan snapshot error.

  Catatan hasil (2026-11-21):
  - **`[dependencies]`:** kunci di scope `hex/` adalah error pada
    kuncinya, apa pun nilainya. Modul bawaan: "is built into the
    compiler", hapus barisnya dan pakai namanya. Bukan modul bawaan:
    scope itu milik compiler, dengan "did you mean" atau saran scope
    sendiri. `hex/array` mendapat pesan modul inti.
  - **`[sql]` dan `[db]`:** satu error di judul bagiannya, yang
    mengarahkan ke `Postgres.connect(url)` dan `Sqlite.connect(url)`.
    `sql_schemes` dibuang dari parser dan loader; `sql_drivers` sudah
    hilang sejak T226.
  - **Registry:** `hex publish --name hex/...` dan `hex add hex/...`
    ditolak sebelum registry dibuka, dan index serta arsip di scope
    `hex/` tidak dibaca, juga lewat dependency paket lain. Scope
    dicocokkan tanpa membedakan huruf besar dan kecil.
  - **Perbaikan di luar teks tugas:** `hex publish` mencetak pesan
    kosong untuk `hex.toml` yang salah, karena mengambil label, bukan
    pesannya.
  - **Batasan:** error `hex publish` masih satu baris tanpa penunjuk
    baris; `hex/mysql` disarankan menjadi `hex/sql`, yang terdekat
    menurut ejaan tetapi bukan yang dimaksud.
  - `cargo test` penuh: 787 lolos. Codegen dan runtime tidak tersentuh.
- [x] **T227: File test `.test.hex`** (D136 poin 6):
  - `hex test` mencari `*.test.hex`, dan nama modulnya diambil dari
    bagian sebelum `.test` (`store.test.hex` menguji `Store`, dengan
    akses ke item privat);
  - `_test.hex` menjadi error yang menyarankan nama barunya;
  - `Test`, `Bench` dan `Fuzz` terlihat hanya di file `.test.hex`; di
    file lain memakainya adalah error "`Test` is only available in
    `.test.hex` files";
  - `hex build` tetap tidak menyertakan file test; LSP, `hex fmt`, `hex
    doc` (fungsi `example`), `-cover` dan `-run` mengikuti nama baru;
  - file test di repo diganti nama dengan `git mv` di tugas ini, bukan
    di T225 (D146): enam file di `examples/m4`, `examples/m5` dan
    `examples/todo-api`, ditambah fixture di test Rust. Kalau ditunda,
    `hex test` pada contoh (test e2e M4 dan M5) gagal sampai T225.

  Test: snapshot error untuk `_test.hex` dan untuk `Test` di file biasa;
  `hex test` menemukan test, bench, fuzz dan example di `.test.hex`; test
  di file test melihat item privat modulnya.

  Catatan hasil (2026-11-21):
  - **Nama:** `X.test.hex` adalah test untuk `X`, menurut aturan nama
    modul D145, di folder mana pun. Enam file di `examples/` diganti
    nama dengan `git mv`, dan semua fixture di test Rust ikut.
  - **`x_test.hex`** bukan modul dan bukan file test. `hex test` dan
    `hex doc` menolaknya dengan saran nama baru; `hex build`
    melewatinya seperti file test, dan menyebut `X_test` di kode memberi
    "cannot find module" dengan saran yang sama.
  - **`Test`, `Bench` dan `Fuzz`** hanya ada di file test: di file lain
    error "`Test` is only available in `.test.hex` files". Yang dicek
    modul hasil pencarian, bukan nama yang ditulis, jadi `Test.hex`
    milik paket bukan error dan alias `[modules]` ke modul itu error.
    Completion hanya menawarkannya di file test.
  - **Perubahan perilaku:** `Test.equal` di program biasa dulu
    ter-build dan panic saat jalan; sekarang tidak ter-build.
  - **Batasan:** file bernama lama di dalam dependency tidak
    dilaporkan; language server masih memeriksa file test sebagai
    program sendiri (nama privat modulnya tampak tidak ditemukan,
    seperti sebelum tugas ini); `[modules]` masih menerima `hex/test`.
  - `cargo test` penuh (sub-agen): 796 lolos dan 1 gagal karena snapshot
    miliknya sendiri yang usang sesudah satu teks bantuan diubah;
    sesudah dibetulkan file test itu lolos. `-cover` belum ada, jadi
    tidak ada yang disesuaikan.
- [x] **T224: Tooling untuk modul bawaan** (D138):
  - LSP: hover pada nama modul menampilkan asalnya (`hex/http`, paket
    sendiri, atau dependency) dan dokumen modulnya (`/*** */` di awal
    file, yang sejak T191 sudah ada di `SourceModule.doc` dan dipakai
    `hex doc`), go-to-definition ke file di `lib/hex/`, dan completion
    nama modul bawaan;
  - `hex doc`: halaman modul bawaan menampilkan path-nya.

  Test: test LSP untuk hover dan completion; snapshot `hex doc`.

  Catatan hasil (2026-11-21):
  - **Nama modul dicatat sendiri** di `Resolution.module_uses`, dengan
    asalnya (`ModuleOrigin`: modul paket dengan file-nya, dependency,
    modul bawaan dengan path-nya, modul inti, modul file test, modul
    bersarang). `Resolution.uses` tidak berubah, jadi "find references"
    dan rename untuk nilai dan tipe tetap seperti sebelumnya.
  - **Hover** pada nama modul menampilkan asal itu dan dokumen modulnya
    (`/*** */`, atau `/** */` untuk modul bersarang). **Go to
    definition** membuka file-nya, juga file `lib/` milik compiler.
  - **Completion** menawarkan modul yang benar-benar ada, dengan
    asalnya sebagai keterangan, dan tidak menawarkan modul bawaan yang
    namanya tertutup. Nama modul yang belum dibuat (`Toml`, `Path`,
    `Regex`, `Iter`) tidak lagi ditawarkan.
  - **`hex doc`:** halaman modul bawaan menampilkan path-nya, modul inti
    disebut modul inti, modul yang tertutup tetap punya halaman, dan di
    index modul bawaan yang tertutup ditulis dengan path-nya saja.
  - **`Test`, `Bench`, `Fuzz` tidak punya path:** `[modules]` dan
    `[dependencies]` menolak `hex/test`, `hex/bench` dan `hex/fuzz`.
  - **Batasan:** belum ada file `lib/` yang punya `/*** */`, jadi hover
    modul bawaan belum menampilkan dokumen (T192); references dan
    rename pada nama modul belum ada; tipe di tanda tangan masih
    dicetak dengan nama asli modulnya (batasan T222).
  - `cargo test` penuh (sub-agen): 804 lolos.
- [x] **T225: Migrasi dan penutupan:**
  - `fsError`, `flagError` dan `httpError` pindah dari `prelude.hex` ke
    `Fs`, `Flag` dan `Http` (D136 k; digeser dari T220), dan nama global
    lamanya serta konstruktornya hilang; pola yang memakainya di kode
    repo dimigrasi dengan alat sekali pakai yang memakai resolver
    (`Fs.NotFound(_)`, atau `open`). Pengecualian prelude di test
    penjaga lapisan (T220) dihapus;
  - file `lib/core` dan `lib/hex` menjadi huruf besar menurut konvensi
    D145 (`Array.hex`, `Http.hex`; digeser dari T231), dengan nama di
    pesan menjadi `core/Array.hex`. Path di `include_str!` harus sama
    persis hurufnya, karena Linux membedakannya;
  - file tanpa `hex.toml` tidak boleh membuat seluruh foldernya
    ditelusuri tanpa batas (batasan T231);
  - README dan contoh di `CLAUDE.md` diperbarui.

  Test: `cargo test` penuh; snapshot codegen (`hex-codegen/tests`) tidak
  berubah selain path; `examples/m1`, `todo-api`, `m4` dan `m5` jalan
  dengan kedua backend; `bench/` ter-build.

  Catatan hasil, bagian pertama (2026-11-21): tipe error.
  - `fsError`, `flagError` (dengan `impl Show`-nya) dan `httpError`
    pindah ke `lib/hex/fs.hex`, `flag.hex` dan `http.hex`. Prelude
    tidak lagi menyebut modul apa pun, dan pengecualian di test penjaga
    lapisan dihapus.
  - Nama lama tanpa modul memberi "cannot find type" atau "cannot find
    constructor" dengan letak barunya dan perbaikan cepat, memakai nama
    yang dipakai file itu untuk modul bawaannya (`HexFs.NotFound` kalau
    diberi nama lain di `[modules]`).
  - Compiler, codegen dan runtime tidak perlu diubah: tidak ada yang
    mencari tipe ini lewat nama. Hanya `httpError` dibuang dari daftar
    tipe prelude di resolver.
  - Migrasi: `lib/hex/tls.hex`, `examples/todo-api`, `bench/update`,
    test, dan delapan baris di spec. Tanpa alat sekali pakai, karena
    pemakaiannya sedikit.
  - Efek samping: prelude tidak lagi memuat `Net`, `Tls`, `Fs` dan
    lainnya untuk setiap program.
  - Batasan: konstruktor milik pengguna yang salah ketik dan kebetulan
    bernama `NotFound`, `Other` atau `Help` mendapat petunjuk "pindah
    ke `Fs`" alih-alih saran ejaan.
  - `cargo test` penuh: 808 lolos. `bench/check.sh --stats-only` tanpa
    regresi.
  Catatan hasil, bagian kedua (2026-11-21): nama file, penelusuran
  folder dan README.
  - **41 file `lib/` diganti nama** dengan `git mv` lewat nama
    sementara: 15 di `lib/core` dan 26 di `lib/hex` (`Array.hex`,
    `Http.hex`). `prelude.hex` dan dua templat (`integer.hex`,
    `float.hex`) tetap huruf kecil, karena bukan modul yang disebut
    program. Nama di pesan menjadi `core/Array.hex`.
  - **Path modul bawaan** (`hex/http`) tidak lagi diturunkan dari nama
    file, yang akan menjadikannya `hex/Http`; sekarang `hex/` ditambah
    nama modul dengan huruf kecil.
  - **Huruf persis:** satu test baru membandingkan isi folder dengan
    tabel modul huruf demi huruf, jadi salah huruf ketahuan juga di
    macOS. Pemeriksaan sekali pakai: 81 penyebutan path `lib/...` di
    `crates/`, semuanya cocok dengan `git ls-files`.
  - **File tanpa `hex.toml`** hanya melihat file `.hex` di sampingnya.
    Modul yang ada di folder di bawahnya memberi "cannot find module"
    dengan saran memindahkan file atau membuat paket. `hex build
    src/main.hex` di dalam paket tetap menelusuri `src/`. `hex dev`
    untuk file lepas ikut dibatasi, karena watcher-nya menelusuri
    seluruh folder tiap 200 ms. Aturan ini ditambahkan ke reference §9.
  - **README:** satu paragraf tentang modul, satu kalimat tentang
    database, nama tiga tipe error, dan status plan M6.
  - `cargo test` penuh: 814 lolos. `bench/check.sh --stats-only` tanpa
    regresi. Linux arm64 `--quick` pada commit `c2d6bbf`: lolos, 813
    test, jadi path `lib/` sama persis hurufnya di sistem file yang
    membedakannya.

### F1. Stdlib murni

**Selesai; cek penuh akhir fase lolos (2026-11-22):** `bench/check.sh`
penuh di macOS tanpa regresi, Linux penuh di arm64, dan Linux x86-64
(diemulasi) dengan satu perbaikan untuk `Process` dan satu sifat emulator
yang dicatat (lihat "Cek akhir fase F1" di `docs/bench/m6.md`).

- [x] **T155: `Path`** (stdlib §4, D108): fungsi murni seperti Node
  `path`, dengan aturan POSIX (Windows ditunda, D113). Test: tabel
  kasus dibandingkan dengan Node (`path.posix` dan `path.win32`).
  Catatan hasil (2026-11-22):
  - **`lib/hex/Path.hex`**, ditulis dalam Hex: `sep`, `isAbsolute`,
    `normalize`, `join`, `resolve`, `relative`, `dirname`, `basename`
    (`~suffix`), `extname` dan `parse` (tipe `Path.parsed`), semuanya
    dengan deskripsi dan contoh. `join` dan `resolve` menerima array,
    karena Hex tanpa argumen variadik. `format` dan `delimiter` tidak
    ada: spec tidak menyebutnya.
  - **D155:** `resolve` dan `relative` membaca `Env.cwd()`, fungsi baru
    (`hex_env_cwd`; `/` kalau direktorinya sudah dihapus). Fungsi lain
    murni.
  - **Test:** 582 kasus dibandingkan dengan `path.posix` Node 24
    (`tests/path_cases.gen.js` menulisnya, hasilnya persis sama), dan
    satu test untuk `Env.cwd`. Hanya `path.posix`: `path.win32` ikut
    Windows (D113). Yang dilewati karena Node sendiri aneh:
    `basename` dengan `~suffix` untuk path yang hanya `/` atau suffix
    sepanjang path, dan `parse("/..")` (Node memberi ekstensi `.`).
- [x] **T156: `Iter`** (stdlib §3, reference §8):
  - Iterator malas atas array, `Map`, `Set`, range dan `Channel`:
    `map`, `filter`, `take`, `skip`, `takeWhile`, `flatMap`, `zip`,
    `enumerate`, `reduce`, `find`, `some`, `every` dan `toArray`.
  - Rangkaian yang terlihat utuh difusi menjadi satu loop saat compile,
    tanpa objek iterator di heap.
  - Dari review: tanpa pass fusi khusus. Sejak T200 closure yang dibuat
    di pemanggil ditaruh di tempat panggilannya, dan sejak T202 `None`
    tidak dialokasikan, jadi `Iter` ditulis sebagai Hex biasa di
    `lib/core` dan diukur dengan `HEX_STATS`. Pola yang tidak lebur
    diperbaiki di inliner umum (`inline.rs`), bukan dengan aturan untuk
    `Iter`. `Some(int)` masih satu objek (T202), jadi bentuk iterator
    yang memberi `option<int>` per langkah bergantung pada escape
    analysis; bentuk yang mendorong nilai ke sebuah fungsi tidak.
  - Test: hasilnya sama dengan versi `Array`, dan statistik alokasi
    (`HEX_STATS`) nol untuk rangkaian yang difusi.
  - Bench di suite: `Iter` dibandingkan dengan loop tangan.
  Catatan hasil (2026-11-22):
  - **Bentuk (D157):** `Iter.t<'a>` adalah fungsi `opaque` yang
    mendorong elemennya ke sebuah `body` sampai `body` menjawab `false`.
    Sumber: `fromArray`, `fromMap`, `fromSet`, `range`, `fromChannel`;
    tahap: `map`, `filter`, `take`, `skip`, `takeWhile`, `flatMap`,
    `zip` (sisi kanan array), `enumerate`; ujung: `forEach`, `reduce`,
    `find`, `some`, `every`, `toArray`, dan `for x in it` (lewat
    `Iterable`, mengalokasikan array). `forEach` di luar daftar tugas,
    ditambah lewat D157.
  - **Tanpa tanda baru di compiler:** analisis closure sudah menganggap
    panggilan ke nilai yang didefinisikan di file stdlib berjalan saat
    itu juga. Checker: nilai bertipe alias `opaque` atas fungsi bisa
    dipanggil di file tipenya sendiri. Closure untuk tahap (`map`,
    `filter`, `takeWhile`, `flatMap`) ditandai `@stores` dan mendapat
    pesan error sendiri kalau mengubah `let mut`.
  - **Inliner umum** (`inline.rs`), berlaku untuk semua kode `--release`:
    kedalaman 8 menjadi 16 (rangkaian tiga tahap sudah melewati 8), dan
    langkah baru `unbox`: objek tanpa isi objek yang hanya dibaca dan
    ditulis per field di satu fungsi (kotak `let mut`, tuple
    `enumerate` dan `zip`, record sementara) menjadi variabel biasa.
  - **Ukuran:** rangkaian lima tahap atas 2 juta angka x 200 putaran:
    0,39 s, sama dengan loop tangan (0,39 s); tanpa alokasi dan tanpa
    hitungan referensi per elemen. Bench `bench/iter/hex/chain.hex`
    masuk `bench/suite.sh` (baris waktu saja).
  - **Yang tidak lebur:** `flatMap` dengan sumber dalam yang sama
    jenisnya dengan sumber luar (`range` di dalam `range`): satu closure
    per elemen luar, karena inliner tidak menaruh sebuah fungsi di dalam
    dirinya sendiri (D30, D46). `fromMap` dan `fromSet` membuat satu
    array saat dijalankan.
  - **Test:** setiap fungsi di samping versi `Array`, kemalasan, sumber
    lain dan `for` (`iter_gives_what_array_gives`); alokasi dan hitungan
    referensi 100.000 elemen sama dengan 10 elemen di `--release`
    (`release_fuses_an_iter_chain_into_one_loop`); snapshot pesan error.
  - `cargo test` penuh lolos. `bench/check.sh --stats-only` tanpa
    perubahan. A/B terhadap HEAD: trees 1427 lawan 1443 ms, JSON 162
    lawan 165 ms, ukuran binary sama.
- [x] **T157: `Regex`** (stdlib §6, D107, D108, D158): seperti `RegExp`, di atas
  crate `regex`. Pola yang tidak bisa dijalankan dengan semantik RE2
  (backreference, lookaround) memberi `Error` yang menyebut alasannya.
  Test: tabel kasus dibandingkan dengan Node, grup bernama, dan input
  besar yang tetap linear.

  Catatan hasil (2026-11-22):
  - **API (D158):** `Regex.make(pattern, ~ignoreCase=?, ~multiline=?,
    ~dotAll=?)`, lalu `test` dan `exec` (regex dulu), dan `match`,
    `matchAll`, `replace`, `replaceAll` dan `split` (teks dulu). Tanpa
    `g` dan `u`; `match` adalah record `{text, index, captures,
    groups}` dengan offset byte.
  - **Runtime** (`hex-runtime/src/regex.rs`, ditulis dengan `hex-ffi`):
    pola JS (sintaks `u`) diterjemahkan ke sintaks crate `regex`, setiap
    karakter ditulis ter-escape; `.`, `\d`, `\w`, `\s`, `\b`, kelas,
    `^`/`$` dengan `multiline` dan modifier `(?ims-ims:` mengikuti JS.
    Loop `exec`, teks pengganti `$`, dan `split` ditulis seperti di spec
    JS. Nilai compile adalah `#[opaque]`, dilepas bersama `Regex.t`
    terakhir.
  - **`hex-ffi`:** parameter `&str` sekarang dipinjam, tidak disalin
    (`hex_ffi::str_of`), supaya `Regex.test` pada input besar tidak
    menyalin teksnya setiap kali.
  - **Test:** 135 pola dibandingkan dengan Node 24 (`regex_like_node`,
    ditulis oleh `tests/regex_cases.gen.js`): setiap fungsi, grup
    bernama, Unicode, flag, match kosong, dan 39 pola yang ditolak.
    Beda yang disengaja (grup di dalam pengulangan, akhir baris dengan
    `multiline`) di unit test `differences_from_js` dan D158. Input
    200.000 karakter dengan pola yang eksponensial di Node selesai
    seketika (`regex_stays_linear_on_big_input`).
- [x] **T158: `Toml`** (stdlib §6, D107, D159): `Toml.parse` dan `stringify`
  dengan nilai `Toml.t`, seperti `Json.t`, dan pembacaan `hex.toml`
  lewat modul yang sama. Test: suite resmi `toml-test` untuk kasus valid
  dan tidak valid, dan semua `hex.toml` contoh tetap terbaca sama.

  Catatan hasil (2026-11-22):
  - **Lingkup (D159):** modul `Toml` saja. Parser `manifest.rs` tetap
    sampai T187, yang menulis ulang manifest (pesan error dengan span
    tidak bisa datang dari crate `toml`); T187 membaca `hex.toml` lewat
    `Toml`.
  - **Runtime** (`hex-runtime/src/toml.rs`, ditulis dengan `hex-ffi`,
    crate `toml` 1.2 untuk TOML 1.1 dengan urutan kunci): nilai lewat
    batas sebagai array datar `Item` (`Table(n)` lalu `n` pasang `Key`
    dan nilai, `Array(n)` lalu `n` nilai); `lib/hex/Toml.hex` menyusun
    dan menuliskannya. `bool` tidak lewat `hex-ffi`, jadi `Bool(int)`.
  - **API (D159, usulan):** `parse`, `stringify`, `message`, pembuat
    (`string`, `int`, `float`, `bool`, `datetime`, `array`, `table`) dan
    pembaca (`get`, `asString`, `asInt`, `asFloat`, `asBool`,
    `asDatetime`, `asArray`, `asTable`). Tanggal dan jam menyimpan
    teksnya; detik yang hilang ditulis `:00`.
  - **Test:** suite `toml-test` 1.1 lewat crate `toml-test-data` (dev):
    218 valid dibandingkan dengan JSON-nya dan 494 invalid ditolak, dalam
    satu program (`toml_passes_the_official_suite`); semua 8 `hex.toml`
    di `examples/` dan `bench/` sama dengan hasil compiler
    (`toml_reads_every_example_manifest_as_the_compiler_does`); tulis
    dan baca kembali, `NotATable`, `DuplicateKey` dan pesan error
    (`toml_writes_and_reads_back`); 5 unit test runtime.
- [x] **T159: `Compress`** (stdlib §6, D107, D160): seperti `zlib` di Node,
  yaitu gzip, deflate, deflate mentah dan brotli, untuk `Bytes` dan untuk
  body streaming `Http`. `Http.serve` memakai brotli atau gzip kalau
  klien menerimanya (`~compress`). Test: round-trip, kecocokan dengan
  `zlib` di Node, dan body streaming yang dikompres.

  Catatan hasil (2026-11-22):
  - **Runtime** (`hex-runtime/src/compress.rs`, ditulis dengan `hex-ffi`,
    `flate2` 1.1 di atas `miniz_oxide` dan `brotli` 9): setiap format
    adalah stream (`#[opaque]` dengan `Mutex`), dengan sync flush dan
    akhir. Bingkai gzip ditulis dan dibaca sendiri, supaya header, member
    berurutan dan byte nol sesudahnya sama dengan zlib di Node.
  - **API (D160, usulan):** delapan fungsi `Bytes` dari D107 dengan
    `~level`, `~quality` dan `~maxOutputLength`; `createGzip` dan
    lainnya memberi `Compress.Compressor.t` (`write`, `flush`, `end`) atau
    `Compress.Decompressor.t` (`write`, `end`, memberi `result`);
    `compressError = InvalidData | UnexpectedEnd | TooLarge`.
  - **`Http.serve(app, ~compress=true)`:** brotli (kualitas 4) atau gzip
    (level 6) menurut `accept-encoding` dan `q`; teks, JSON, JavaScript,
    XML, SVG dan wasm, minimal 1 KB atau halaman; `vary`, tanpa
    `content-length`, `etag` jadi lemah. Halaman `Http.html` dikompres
    per bagian dengan sync flush, jadi tetap distream. `Http.test` tidak
    mengompres.
  - **Test:** 111 kasus dari Node 24 (`compress_like_node`, ditulis oleh
    `tests/compress_cases.gen.js`): setiap format dan level, data
    terpotong, member kedua, sampah dan nol sesudah akhir, data rusak, dan
    `maxOutputLength`, utuh dan per 7 byte; 75 hasil kompresi Hex dibaca
    kembali, juga dengan flush per 1000 byte, dan dibaca Node kalau `node`
    ada. Satu beda yang diketahui (deflate mentah yang rusak, D160).
    `http_serve_compresses_what_the_client_takes` membaca halaman brotli
    chunk demi chunk (chunk pertama sudah terbaca), gzip menurut `q`,
    `*`, `identity`, jawaban kecil, `image/png`, `no-transform`,
    `content-encoding` yang sudah ada, `etag` dan `HEAD`. 6 unit test
    runtime.

### F2. Sistem dan test

**Selesai; cek penuh akhir fase lolos (2026-11-24):** Linux penuh di
arm64, Linux x86-64 (diemulasi) dengan satu sifat emulator yang sudah
dicatat di F1, dan `bench/check.sh` penuh di macOS tanpa regresi (lihat
"Cek akhir fase F2" di `docs/bench/m6.md`).

- [x] **T160: `Fs.openFile` dan `File`** (stdlib §4, D25): handle file
  dengan mode, `read`, `write`, `seek` dan `sync`. Handle ditutup saat
  referensi terakhirnya lepas (stdlib §1, prinsip 3). Blok stdlib §4 masuk lagi ke test korpus T18. Test: append dari
  banyak task, dan tidak ada fd yang bocor.

  Catatan hasil (2026-11-22):
  - **Runtime** (`hex-runtime/src/file.rs`, ditulis dengan `hex-ffi`):
    handle `#[opaque]` dengan kunci; file di disk ditutup oleh `Drop`
    `std::fs::File` saat nilai Hex terakhir lepas. Setiap panggilan disk
    adalah blocking call (T66) yang memegang kunci handle, jadi satu
    `write` tidak pernah tercampur dengan tulisan task lain.
  - **API (D161, usulan):** `File` adalah modul bawaan `hex/file`;
    handle-nya `Fs.file` (opaque), karena `Fs` dan `File` tidak boleh
    saling memakai, dan `File.t` adalah nama lainnya. `Fs.mode = Read |
    Write | Append | ReadWrite` (flag `r`, `w`, `a`, `r+` di Node,
    bawaan `Read`); `File.read(f, n)` memberi `bytes`, `write` (teks) dan
    `writeBytes`, `seek(f, offset, ~from=File.Start)` memberi posisi baru,
    `sync` adalah `fsync`. Error `Fs.fsError`; `Show` memberi
    `File("path")`. Stdlib §4 menyebut mode, `seek` dan `hex/file`.
  - **`Fs.withMemory`** ikut: `openFile` di dalamnya membuka file memori
    dengan mode yang sama. File memori kini disimpan sebagai byte, jadi
    `readText` pada byte yang bukan UTF-8 memberi `Other`, seperti di
    disk.
  - **Parser:** `Fs.open(...)` menyarankan `Fs.openFile(path)`, dan
    keyword lain setelah `.` mendapat penjelasan (snapshot
    `common_errors`). D25 selesai dan pindah ke `docs/decisions/m1.md`.
    Blok stdlib §4 sudah di-parse test korpus sejak T154; baris
    `Fs.openFile` dan `File.write`-nya kini juga dikompilasi dan dijalankan
    di `files_through_handles`.
  - **Test:** `files_through_handles` (setiap mode, `seek` dari ketiga
    titik, error dengan path, file memori), `appends_from_many_tasks`
    (8 task × 400 baris ke satu handle bersama, dan 8 task dengan handle
    sendiri: tidak ada baris yang hilang, terpotong atau tercampur, dan
    urutan per task tetap), `file_handles_close_when_dropped` (program
    dengan `ulimit -n 64` membuka file ribuan kali: di loop, di record,
    di task, di task yang panic, dan yang gagal; memegang 100 sekaligus
    ditolak, jadi batasnya benar-benar berlaku). 13 contoh doc baru di
    `Fs` dan `File`, dan 2 unit test runtime.
    `bench/check.sh --stats-only` tanpa perubahan; `scripts/linux.sh
    --quick` lolos di Linux arm64.
- [x] **T161: `Process`** (stdlib §4, D108): `run` dan `spawn` dengan
  pipe, kode keluar, sinyal, `processError`, dan pengganti
  `Process.withMock` untuk test (prinsip 2). Hanya Unix (D113).
  Test: pipe dua arah, proses yang dibunuh, dan program yang tidak ada.

  Catatan hasil (2026-11-22):
  - **Runtime** (`hex-runtime/src/process.rs`, dengan `hex-ffi`): child
    dimulai lewat `std::process::Command`, tanpa shell: pipe-nya
    close-on-exec, `exec` yang gagal kembali sebagai error (`NotFound`,
    `PermissionDenied`), dan child mulai tanpa sinyal yang diblok dan
    dengan `SIGPIPE` bawaan, walaupun runtime mengabaikan `SIGPIPE`. Ujung
    pipe milik program non-blocking dan terdaftar di reactor, jadi task
    yang menunggu parkir tanpa memegang worker; `wait` menulis input dan
    membaca stdout dan stderr dalam satu loop yang menunggu mana yang
    siap lebih dulu. Setiap child punya thread kecil yang menunggunya
    dengan `waitid(WNOWAIT)` lalu me-reap-nya di bawah kunci child, jadi
    child selalu di-wait (juga kalau handle lepas atau task-nya panic) dan
    `kill` tidak pernah mengenai pid yang sudah dipakai proses lain.
    Status dibaca dengan `WIFSIGNALED`/`WTERMSIG`, dan sinyal diberi nama,
    bukan nomor. Fitur `os-ext` dari `mio` dinyalakan (tanpa dependency
    baru).
  - **API (D163, usulan):** `run(cmd, args, ~cwd=?, ~env=?, ~stdin="")`
    memberi `output` (`stdout`, `stderr`, `status: option<int>`, `signal:
    option<string>`, seperti `spawnSync`); kode selain 0 atau sinyal
    adalah `Failed(output)`, supaya `?.stdout` di contoh §4 berhenti saat
    gagal. `processError = NotFound | PermissionDenied | Failed | Other`.
    Task yang dibatalkan di dalam `run` membunuh prosesnya (`SIGKILL`).
    `spawn` memberi `Process.child` dengan `pid`, `write`, `writeBytes`,
    `end`, `read`, `readStderr`, `kill(~signal=SIGTERM)` (varian
    `Process.signal`, memberi `bool`) dan `wait` (menutup stdin, membaca
    sisanya, memberi hasil seperti `run`). `~env` mengganti seluruh
    environment, seperti Node. `withMock(programs, f)` dengan
    `Process.output(stdout, ~stderr=?, ~status=?)` memberi `('a,
    array<call>)`; program yang tidak ada di mock adalah `NotFound`.
    Stdlib §4 dapat satu baris, dan tabel §7 menyebut log proses.
  - **Test:** `processes_through_pipes` (baris stdlib §4 dengan `git`
    di-mock, 1 MiB lewat `cat` dua arah, stdout dan stderr yang penuh
    bersamaan, `cat` baris demi baris 200 kali, `~cwd` dan `~env`, `yes |
    head -1` tanpa pesan `EPIPE`, tidak ada fd program, file atau socket,
    yang terbuka di child, 40 task bersamaan),
    `processes_killed_and_missing` (`SIGTERM` bawaan, `SIGKILL`,
    `SIGUSR1` yang nomornya berbeda di macOS dan Linux, proses yang
    menangani `SIGTERM` lalu keluar 0, program dan path yang tidak ada,
    folder dan file biasa sebagai program, `~cwd` yang tidak ada,
    `Task.timeout` yang membunuh dan me-reap prosesnya),
    `processes_are_reaped_and_close_their_pipes` (`ulimit -n 64`: ratusan
    proses yang di-drop tanpa `wait`, di task yang panic, dan yang gagal;
    `kill -0` tidak menemukan zombie) dan `process_mocks_stay_in_their_task`
    (dua test paralel dengan jawaban berbeda untuk program yang sama,
    `Task.both` di dalam mock, `Failed`, `spawn` di mock, dan `NotFound`
    di luar). 17 contoh doc di `Process` dan 5 unit test runtime.
    `bench/check.sh --stats-only` tanpa perubahan; `scripts/linux.sh
    --quick` lolos di Linux arm64 (dengan `CARGO_BUILD_JOBS=2`).
  - **Sesudah cek akhir fase F1** (2026-11-22): child dimulai dengan
    `fork` dan `exec`, bukan `posix_spawn` (D163), karena di Linux x86-64
    yang diemulasi Docker program yang tidak ada tidak menjadi
    `NotFound`. Lihat "Cek akhir fase F1" di `docs/bench/m6.md`.
- [x] **T204a: `Fs.readBytes` dan `Fs.writeBytes`** (stdlib §4, D123),
  dipisah dari T204 dan dikerjakan lebih dulu atas permintaan Damaera
  (2026-11-22), supaya gambar dan data biner lain bisa ditulis dalam satu
  panggilan.

  Catatan hasil (2026-11-22):
  - **Runtime** (`hex-runtime/src/fs.rs`, dengan `hex-ffi`): blocking
    call seperti `readText`, error lewat `Failure` yang sama dengan
    `File` (T160). Di `Fs.withMemory` dibaca dan ditulis ke file memori,
    yang sejak T160 menyimpan byte.
  - **API:** `Fs.readBytes(path): result<bytes, fsError>` dan
    `Fs.writeBytes(path, b): result<unit, fsError>`, seperti
    `fs.readFile` tanpa encoding dan `fs.writeFile` dengan `Buffer`.
  - **Test:** `files_as_bytes` (byte bukan UTF-8 yang ditolak
    `readText`, error dengan path, file memori yang dikembalikan dengan
    U+FFFD), 1 unit test runtime, dan 2 contoh doc.
    `bench/check.sh --stats-only` tanpa perubahan; `scripts/linux.sh
    --quick` lolos di Linux arm64.
- [x] **T204: `Fs` direktori** (stdlib §4, D123): `Fs.mkdir(path,
  ~recursive=?)`, `Fs.readDir` (entry dengan `name`, `path`, `isDir`),
  `Fs.copy` (rekursif untuk folder, seperti `fs.cp`) dan `Fs.remove(path,
  ~recursive=?)`; `Fs.readBytes` dan `Fs.writeBytes` sudah di T204a.
  Semuanya ikut `Fs.withMemory`. Contoh `Fs.readDir` dan `Fs.remove` di
  stdlib §4 masuk ke test korpus T18. Test: folder bersarang, copy
  rekursif, error per path, dan memori yang sama dengan disk.

  Catatan hasil (2026-11-22):
  - **Runtime** (`hex-runtime/src/dir.rs`, dengan `hex-ffi`): setiap
    panggilan satu blocking call. `remove` dan `copy` berjalan sendiri di
    pohon folder, bukan lewat `remove_dir_all`, supaya error membawa
    path entry yang gagal; `Failure` kini punya `path` untuk itu, juga di
    `File` (D162).
  - **Rincian (D162, usulan):** `readDir` diurutkan menurut nama seperti
    `os.ReadDir` di Go, `path` lewat `Path.join`, symlink bukan folder;
    `mkdir`, `remove` dan `copy` seperti `fs.mkdir`, `fs.rm` tanpa
    `force` dan `fs.cp` dengan `recursive` dan `force`; menyalin folder
    ke dalam dirinya sendiri adalah error. Nama tetap seperti D123
    (Damaera, 2026-11-22: `mkdir`, `readDir`, `copy`, `remove`, sama
    dengan Deno).
  - **`Fs.withMemory`** kini punya folder: yang dibuat `mkdir`, dan yang
    punya file atau folder di bawahnya. Path di memori dirapikan (`./`,
    `/` berganda dan di akhir), juga untuk `readText`, `writeText` dan
    `openFile`.
  - **Test:** `folders_on_disk_and_in_memory` (27 langkah lewat folder
    bersarang, dijalankan di disk dan di memori dengan hasil yang sama
    persis, snapshot; folder yang tidak bisa dibaca menggagalkan `copy`
    dengan `PermissionDenied` pada folder itu), `spec_cleanup_runs_in_memory`
    (loop stdlib §4 dan test `Cleanup` stdlib §7 apa adanya), 2 unit test
    runtime dan 5 contoh doc. Blok §4 sudah di-parse test korpus T18.
    `bench/check.sh --stats-only` tanpa perubahan; `scripts/linux.sh
    --quick` lolos di Linux arm64.
- [x] **T205: `Http.prerender`** (D123, sesudah T155 dan T204): router
  yang sama dengan `Http.serve` dirender ke folder. Setiap path dipanggil
  seperti `Http.test`: `/` menjadi `index.html`, `/about` menjadi
  `about/index.html`, path berekstensi ditulis apa adanya. Status selain
  200 adalah error yang menunjuk path-nya. Contoh `examples/site/`:
  halaman, posts dinamis dari daftar path, dan aset dari `public/`, dengan
  `serve` dan `build` dipilih lewat `Flag`. Test: snapshot isi `dist/`,
  route yang gagal, dan path dinamis.

  Catatan hasil (2026-11-22):
  - **Hex saja** (`lib/hex/Http.hex`): tanpa perubahan runtime atau
    codegen. `prerender` memanggil `test` (jadi lewat middleware, panic
    menjadi 500), lalu `Fs.mkdir(~recursive=true)` dan `Fs.writeBytes`,
    jadi ikut `Fs.withMemory`. Nama file dihitung dengan `Path`.
  - **API (D164, usulan):** `Http.prerender(app, ~paths, ~outDir)` memberi
    `result<unit, Http.prerenderError>`: `InvalidPath`, `BadStatus`,
    `SameFile` dan `Write`, masing-masing dengan path-nya dan kalimat
    yang menyarankan perbaikan. Segmen didekode persen; `..`, `//`, `?`,
    `#` dan `%2F` ditolak sebelum router dipanggil; redirect adalah error;
    dua path untuk satu file adalah error; ditulis satu per satu dan
    berhenti di error pertama, `outDir` tidak dibersihkan. Stdlib §5 dapat
    satu baris.
  - **`examples/site/`:** beranda, `/about`, `/posts`, `/posts/:slug` dari
    `Posts.all` (daftar path dari `Posts.paths`), `/feed.xml`, dan
    `public/style.css`. `main` memilih `site` (server, `--port`) atau
    `site --build [--out-dir dist]` lewat `Flag`; build memanggil
    `Http.prerender` lalu `Fs.copy("public", outDir)`. Server memberi file
    `public/` lewat route kecil (`Public.serve`) sampai ada `Http.static`
    (T216).
  - **Test:** 1 contoh doc; `prerender_paths_and_errors` (16 build di
    memori: path dinamis dengan `%20`, `/v1.2` dan `/feed.xml`, trailing
    slash, dua path satu file, 301, 500, 405, 404, path tanpa `/`, `?`,
    `//`, `..`, `%2e%2e`, `%2F`, `%zz`, daftar kosong, `outDir` yang
    bentrok dengan file, dan berhenti di route yang gagal; snapshot) dan
    `site_example_builds_and_serves` (build dengan kedua backend, snapshot
    isi folder hasil, build kedua tidak mengubah apa-apa, isi tiap file
    sama dengan jawaban server untuk path-nya, 404 untuk slug yang tidak
    ada dan untuk `/..%2f`, dan `hex test` contoh: 4 test).
- [x] **T162: Override `Time`, `Env` dan `Log`** (stdlib §7):
  `Time.withFixed` (jam beku dan `sleep` yang dimajukan tangan),
  `Env.withVars` dan `Log.collect`. Override berlaku per task, seperti
  `Fs.withMemory`. Test: test paralel tidak saling melihat override.

  Catatan hasil (2026-11-22):
  - **Runtime:** ketiganya konteks scope seperti `Process.withMock`, lewat
    satu pembantu baru `scope::Overrides`: menjalankan closure dengan
    konteks, dan menghitung override yang sedang berjalan supaya kode di
    luar test tidak berjalan naik scope setiap kali membaca jam, env atau
    log. Jam beku (`clock.rs`) dipakai `hex_time_wall` dan
    `hex_time_mono`, jadi `Time.now`, `Time.since`, `Date.make`,
    `Date.now` dan cap waktu `Log` ikut beku. `Task.sleep` di dalamnya
    memajukan jam beku lalu memberi giliran (tidak memblok worker, tidak
    menunggu waktu nyata); `Task.timeout` menaruh alarmnya di jam beku,
    dan sleep yang melewati alarm itu berhenti di sana. `Env.get` hanya
    melihat variabel `withVars`. `Log` dan entri yang ditulis runtime
    sendiri (panic handler HTTP) disimpan, tidak ditulis ke stderr.
    Override dilepas juga saat `f` panic atau dibatalkan.
  - **API (D165, usulan):** `Time.withFixed(t, f)`, `Time.advance(d)`
    (panic di luar `withFixed` dan untuk durasi negatif),
    `Time.fromDate(d)`; `Env.withVars(vars, f)` mengganti, bukan
    menambah; `Log.collect(f)` memberi `('a, array<Log.entry>)` dengan
    `Log.entry = {level, msg, fields}`. Task yang dimulai di dalam `f`
    mewarisi override. Pertanyaan terbesar untuk Damaera: sleep di jam
    beku memajukan jam sendiri (usulan B) atau menunggu `Time.advance`
    (A). Tabel override stdlib §7 diperjelas.
  - **Test:** `time_env_and_log_overrides_stay_in_their_task` (dua test
    paralel dengan jam, variabel dan collector berbeda, masing-masing
    ditahan di dalam override dengan proses `sleep` sungguhan dan
    `Task.both` di dalamnya, ditambah test di luar override yang melihat
    jam dan env asli; `Task.timeout` di jam beku; `Time.advance` terlihat
    task anak; entri runtime dari `Http.test` tertangkap; override
    dilepas setelah panic; `advance` di luar `withFixed`), 1 unit test
    runtime (alarm jam beku berurutan, alarm yang dihentikan, sleep yang
    berhenti di alarm, saturasi) dan 6 contoh doc. `bench/check.sh
    --stats-only` tanpa perubahan; `scripts/linux.sh --quick` lolos di
    Linux arm64 (dengan `CARGO_BUILD_JOBS=2`).
- [x] **T163: `Test.golden`, `Test.serial`, `./sub/...`** (stdlib §7):
  - file golden di `testdata/`, ditulis ulang dengan `hex test
    -update`;
  - `Test.serial()` menahan test lain yang juga serial;
  - `hex test ./net/...` menjalankan satu subtree.

  Test: snapshot keluaran untuk golden yang cocok, berbeda, dan hilang.

  Catatan hasil (2026-11-23):
  - **Golden:** `Test.golden(name, output)` membaca
    `testdata/<name>.golden` di folder file test yang memanggilnya
    (diturunkan dari tempat panggilan, seperti folder korpus fuzz) dan
    membandingkan byte demi byte. Yang berbeda atau hilang menggagalkan
    test tapi test jalan terus; pesannya menyebut tempat panggilan, file
    golden, nomor baris pertama yang berbeda dengan baris `got` dan
    `want`, dan menyarankan `hex test -update`. Nama kosong, absolut,
    dengan `..` atau `\` ditolak dengan pesan. `-update` menulis golden
    yang berbeda atau hilang (folder juga), tidak menyentuh yang sama,
    dan mencetak `updated <path>` sebelum baris paket.
  - **Serial:** `Test.serial()` mengambil kunci global dengan antrean
    FIFO dan serah-terima langsung, menunggu tanpa memblok worker, dan
    melepasnya saat test (bukan subtest) selesai; memanggilnya dua kali
    atau di subtest aman. Test yang tidak serial jalan terus. Lepas juga
    saat panic atau dibatalkan, dan untuk benchmark dan input fuzz.
  - **Subtree:** `hex test ./net/...`, `./src/net/...` atau `net/...`
    menjalankan modul yang file test (atau file sumber, untuk contoh doc)
    ada di `src/net` dan di bawahnya; `./net` hanya yang di folder itu;
    `./...` semuanya; beberapa pola boleh. `...` tanpa kecocokan memberi
    peringatan dan status 0; jalur tanpa `...` yang bukan folder adalah
    kesalahan pemakaian (status 2).
  - **API (D166, usulan):** `Test.golden: (string, string) => unit`,
    `Test.serial: () => unit`, flag `-update`, dan argumen folder. Yang
    ditanyakan ke Damaera: letak `testdata/<name>.golden` dengan akhiran
    `.golden`; serial hanya menahan test serial lain (bukan semua);
    pola relatif ke akar paket dengan `src/` boleh dihilangkan.
  - **Test:** snapshot `test_golden_matches_differs_and_is_missing`
    (cocok, berbeda di tengah, lebih panjang, akhir baris, hilang, nama
    di luar `testdata/`), `test_update_writes_the_golden_files` (menulis,
    folder baru, yang sama tak disentuh, `-run`),
    `test_serial_tests_do_not_overlap` (empat test serial dengan file
    penanda dan tidur sungguhan, satu dua kali, satu di subtest, plus
    test bebas), `hex_test_runs_one_subtree` (dengan dua snapshot
    pesan), dan 2 unit test runtime (`golden_path`,
    `first_difference`). Contoh doc `hex ignore` untuk `golden` dan
    `serial`. `cargo test` penuh lolos; `bench/check.sh --stats-only`
    tanpa perubahan; `scripts/linux.sh --quick` lolos di Linux arm64
    (dengan `CARGO_BUILD_JOBS=2`).
- [x] **T164: `hex test -cover`** (stdlib §7): instrumentasi per blok di
  kedua backend, laporan per file dan per fungsi, dan profil dalam format
  Go (`-coverprofile`). Test: snapshot laporan untuk paket kecil dengan
  cabang yang tidak dijalankan. Cover tidak boleh mengubah hasil test.

  Catatan hasil (2026-11-23):
  - **Blok:** `hex_codegen::cover` mencari blok dari pohon sintaks file
    yang diukur sebelum lowering, seperti `cmd/cover` Go: badan fungsi
    dan closure dipotong setelah tiap pernyataan yang bercabang atau bisa
    keluar lebih awal (`?`, `return`, `panic`, ...), tiap cabang (`if`,
    `else`, kasus `switch`, badan loop, `else` dari `let ... else`)
    adalah badan sendiri, dan span berhenti di awal cabang pertama (`{`).
    Yang diukur: modul paket di `src/` yang dimuat test, bukan file
    `.test.hex`, stdlib, dependensi, kode hasil generate, atau contoh doc
    comment; nilai top-level hanya closure-nya. Fungsi yang tak pernah
    dipanggil (juga generik yang tak diinstansiasi) tetap terhitung 0%.
  - **Instrumentasi:** sekali di IR Hex, jadi kedua backend sama:
    `Stmt::Cover(i)` di awal tiap blok (lowering menandai pernyataan
    atau badan dengan span blok itu; span, bukan pointer, karena AST
    closure generik disalin), `Value::CoverCounters`, dan
    `Program::cover`. Cranelift dan LLVM membuat array `u32` lokal
    `hx_cover`; `set` membaca lalu menulis 1 hanya kalau masih 0,
    `count`/`atomic` menambah atomik (`monotonic` di LLVM). `hex_main`
    program test memberi alamat array dan deskripsi blok (string) ke
    runtime (`hex_test_cover`) sebelum nilai top-level dihitung.
    Inlining `--release` (T200) menyalin counter bersama badan, jadi
    hitungan tetap per eksekusi; T203 tidak terpengaruh.
  - **Laporan:** runtime (`hex_runtime::cover`) mencetak, sebelum baris
    paket, satu baris per fungsi (`src/shapes.hex:8:  describe  80.0%`,
    seperti `go tool cover -func`), satu baris `(file)` per file, dan
    `total: (statements)`, lalu baris paket diberi akhiran
    `coverage: 66.7% of statements`. `-coverprofile` menulis profil Go
    (`mode: set`, `src/shapes.hex:9.3,10.19 2 1`, kolom byte).
  - **Flag (D167, usulan):** `-cover`, `-covermode set|count|atomic`,
    `-coverprofile <file>` (juga dengan `=`); keduanya menyalakan
    `-cover`. Build ber-cover memakai cache sendiri
    (`target/cache/<paket>-test-cover`). `hex test` tetap Cranelift; flag
    tersembunyi `-release` (seperti `-std`) membangun program test dengan
    LLVM untuk test compiler. Yang ditanyakan ke Damaera: definisi blok
    ala Go, modul yang tidak dimuat test tidak dilaporkan, `count` sama
    dengan `atomic`, dan `--release` untuk `hex test` di luar spec.
  - **Test:** snapshot `test_cover_reports_functions_files_and_a_profile`
    (laporan dan profil untuk paket dengan cabang `switch`, `else`,
    `let ... else`, `continue`, `else if`, closure top-level dan fungsi
    tak terpanggil; span dicek terhadap teks sumber; hasil `-release`
    sama persis; `count` menghitung putaran),
    `test_cover_counts_tasks_on_every_thread` (32 task × 50.000 panggilan
    dengan `atomic` tepat 1.600.000 di kedua backend),
    `test_cover_keeps_what_the_tests_do` (gagal, panic, contoh dan status
    sama dengan tanpa `-cover`), `test_cover_flags`, unit test pembagian
    blok (`cover::tests`) dan laporan runtime. `cargo test` penuh
    lolos (juga putaran `--release`-nya); `bench/check.sh --stats-only`
    tanpa perubahan; build tanpa `-cover` tidak berubah: 28 binary (14
    contoh dan program bench, debug dan `--release`) sama byte demi byte
    dengan `hex` sebelum T164 pada runtime yang sama, dan build debug
    100.000 baris sama cepat (median 5141 ms lama, 5116 ms baru);
    `scripts/linux.sh --quick` lolos di Linux arm64 (dengan
    `CARGO_BUILD_JOBS=2`).
- [x] **T235: `hex test -std -cover` mengukur stdlib** (D168, usulan): dengan `-std`, modul `lib/core`
  dan `lib/hex` yang dimuat program contoh ikut diukur, dengan laporan
  per fungsi dan per modul seperti paket biasa. Contoh doc comment
  tetap tidak diukur, hanya pemicunya; `hex test -cover` untuk paket
  pengguna tidak berubah. Test: snapshot laporan `-std -cover` untuk
  satu modul kecil (fungsi yang tidak dijalankan contoh tampil 0%),
  `-covermode` dan `-coverprofile` ikut berlaku, hasil test sama dengan
  tanpa `-cover`, dan build tanpa `-cover` sama byte demi byte. Angka
  pertama per modul dicatat di catatan hasil. Mengubah pemilihan berkas
  di `hex_codegen::cover`, `hex test -std` dan satu kalimat di stdlib §7.

  Catatan hasil (2026-11-24):
  - **Perubahan:** hanya `measured` di `crates/hex-cli/src/test.rs`:
    dengan `-std` yang diukur adalah file stdlib (`stdlib_files`), bukan
    paket; selebihnya (blok, counter, laporan, profil, mode) dari T164.
    Baris laporan memakai nama modul (`hex/Url.hex:1280:`,
    `core/Json.hex:...`), bukan path `lib/`.
  - **Test:** `test_std_cover_measures_the_standard_library` (hasil sama
    dengan tanpa `-cover`, baris `coverage:`, profil `mode: count`,
    paket tidak ikut, dan `-cover` tanpa `-std` tetap tanpa stdlib).
  - **Angka pertama** (967 contoh, 48 modul): total 57.2%. Terendah:
    `Bench`, `Dgram`, `Dns`, `Flag`, `Postgres` 0%; `Tls` 2.3%; `Net`
    3.6%; `Test` 18.8%; `Json` 22.4%; `Sql` 35.4%; `Sqlite` 53.1%;
    `Http` 55.8%. Yang 0% umumnya modul yang contohnya tidak bisa jalan
    tanpa jaringan atau database, jadi cakupannya datang dari test Rust.
  - **Cek:** `cargo fmt`, clippy dan `cargo test` penuh lolos (905, 2
    dilewati) sesudah T193 dan T165 di-commit; contoh `Channel.receive`
    yang tadinya gagal (perubahan T193 yang belum di-commit) kini lolos.
    `bench/check.sh --stats-only` tidak perlu: codegen dan runtime tidak
    tersentuh, hanya pemilihan berkas di CLI.
- [x] **T165: Zona waktu bernama di `Date`** (stdlib §9, D107):
  `Date.toLocaleString(~timeZone)` dan getter dengan zona, seperti
  `Intl`. Datanya dari database zona sistem; dengan `[build] tzdata =
  true` di `hex.toml`, data tanam ikut di binary sebagai cadangan
  (D107). Tanpa kunci itu ukuran binary tidak berubah, dan zona bernama
  di mesin tanpa database memberi `Error` yang menyarankannya. Crate
  atau data hasil generate dari IANA ditanyakan sebelum mulai. Test: dibandingkan dengan Node
  untuk beberapa zona dan peralihan DST.

  Catatan hasil (2026-11-24):
  - **API (D170, usulan):** `Date.zone(name)` memberi
    `result<Date.zone, Date.zoneError>`; getter waktu lokal
    (`getFullYear` sampai `getMilliseconds`, `getDay`,
    `getTimezoneOffset`) menerima `~timeZone: Date.zone` yang opsional;
    `Date.toLocaleString(d, ~timeZone=?)` menerima nama dan memberi
    `result<string, zoneError>` dalam format `en-US` Node 24
    (`3/7/2024, 5:20:30 PM`). `zoneError = UnknownZone(string) |
    NoDatabase(string)`, dengan `Date.message` dan `Show`; pesan
    `NoDatabase` menyarankan `tzdata = true` di bawah `[build]`. Nama
    seperti `Intl`: IANA dalam huruf apa pun, `UTC`/`GMT`, offset
    `±HH:MM`.
  - **Runtime:** `date.rs` mencari `TZDIR` (atau `/usr/share/zoneinfo`,
    `/share/zoneinfo`, `/etc/zoneinfo`), lalu salinan tanam, dan
    menyimpan zona yang ditemukan per proses; `TZ` untuk waktu lokal
    lewat jalur yang sama. Fungsi `hex-ffi` `zoneLoad`, `zoneName`,
    `zoneOffset`. Data dari `jiff-tzdb` 1.0.0 (tzdata 2026f, 207 KB
    TZif, dependency tanpa dependency lain).
  - **Linking:** runtime tetap satu staticlib. Hanya
    `hex_tzdata_install` yang menyebut `jiff_tzdb::get`; dengan kunci,
    `Program::embed_tzdata` (IR, sesudah lowering, sama untuk Cranelift
    dan LLVM) membuat `hex_main` memanggilnya lebih dulu. Tanpa kunci,
    `-dead_strip`/`--gc-sections` membuang datanya. Kunci dibaca parser
    `hex.toml` (`[build]`, `Parsed::tzdata`, dibawa `Mounts::tzdata` ke
    `hex build`, `dev`, `prof` dan `test`).
  - **Ukuran (macOS arm64):** program dengan zona tanpa kunci 954.960
    byte (`--release`) dan 955.776 (Cranelift), sama byte demi byte
    dengan `tzdata = false`; dengan kunci 1.203.648 dan 1.204.480
    (+248.688 dan +248.704). Hello world sama dengan runtime HEAD
    (867.544 lawan 868.728; selisihnya path di pesan panic build HEAD
    di folder lain). Program yang memakai `Date` lokal saja bertambah
    23.616 byte (931.288 menjadi 954.904): kode pencarian zona, karena
    `TZ` kini dicari lewat jalur yang sama; tanpa data zona.
  - **Test:** fixture `tests/zone_cases.gen.js` (Node 24.14, tz 2025c)
    menulis 220 kasus di 22 zona: setiap peralihan offset 2024 (menit
    sebelum, milidetik terakhir, saat peralihan, +30 dan +60 menit, jadi
    jam yang hilang dan yang terulang), Lord Howe, Chatham, Kathmandu,
    Apia 2011, offset dan nama huruf kecil; e2e `named_zones_match_node`
    cocok semua dengan database sistem dan dengan salinan tanam (`TZDIR`
    ke folder kosong). E2e tanpa database: tanpa kunci `UTC` dan offset
    tetap jalan dan nama memberi `Error` (snapshot pesan), juga di
    `hex test`; dengan kunci program dan test-nya lolos. E2e ukuran
    binary (sama persis tanpa kunci, tanpa tabel nama zona; +150–600 KB
    dengan kunci). Unit test runtime (offset, nama yang ditolak, tanpa
    database, `TZDIR`, huruf), snapshot error `[build]` di
    `tests/package.rs`, contoh doc `Date` di `hex test -std`.
  - **Verifikasi:** `cargo fmt`, `clippy` bersih; `cargo test` penuh
    1101 lolos, 2 gagal: `net_dns_and_dgram_like_node` di putaran
    `--release` (`connect EINVAL`, jaringan; lolos saat diulang sendiri,
    bersama test zona dengan `--release`) dan test pembungkus putaran itu.
    `bench/check.sh --stats-only` tanpa regresi.
    `CARGO_BUILD_JOBS=2 scripts/linux.sh --quick` di Linux arm64 lolos
    (904 test, termasuk ketiga e2e zona: `--gc-sections` juga membuang
    datanya).
- [x] **T193: `Channel.receive` dan `Channel.trySend`** (reference §12,
  D98, D99):
  - `receive` yang sudah dipakai `for x in rx` dibuka menjadi `pub`;
  - `trySend` memberi `result<unit, channelError>` dengan
    `channelError = Full | Closed`, lewat fungsi runtime baru yang tidak
    pernah menunggu;
  - tabel reference §12 dan doc comment dengan contoh ditambah.

  Test: request-reply dengan `Task.timeout`, pubsub dengan subscriber
  yang lambat dan yang sudah lepas, dan channel yang tertutup sekaligus
  penuh (hasilnya `Closed`). Karena menyentuh runtime, `bench/check.sh`
  dijalankan.

  Catatan hasil (2026-11-24):
  - **API:** `pub let receive: receiver<'a> => option<'a>` adalah fungsi
    yang sama yang dipanggil `for x in rx` (lowering memanggil
    `Channel.receive`), jadi perilakunya sama persis: sisa nilai dulu,
    lalu `None`; task yang dibatalkan berhenti di sana tanpa mengambil
    nilai. `pub type channelError = Full | Closed` dan
    `pub let trySend: (sender<'a>, 'a) => result<unit, channelError>`
    di atas fungsi bawaan `offer`. Konstruktornya ditulis
    `Channel.Full` dan `Channel.Closed`, seperti `Fs.Other` (D169).
  - **Runtime:** `hex_channel_try_send_object`, `_word` dan `_float`
    memberi 0 (masuk), 1 (penuh) atau 2 (tertutup), memeriksa
    `receivers == 0` sebelum tempat, seperti `send` (D99). Tidak pernah
    memarkir task; hanya mengunci state channel sebentar, seperti jalur
    cepat `send`. Versi objek mengambil alih referensinya
    (`TAKES_OVER_LAST`, seperti `send`, T96) dan melepasnya kalau
    ditolak, dengan state tidak terkunci (drop nilainya bisa melepas
    ujung channel yang sama). Sebelum memindahkan nilai keluar dari
    arena dan menandainya shared, ia melihat dulu: nilai yang ditolak
    tidak disalin dan tidak menjadi shared. Jalur `send` dan `take` tidak
    berubah.
  - **Test:** unit test runtime (penuh, ada tempat lagi, tertutup,
    tertutup sekaligus penuh; referensi yang ditolak dilepas), test
    `tests/channel.rs` dengan penerima yang menunggu dan dibangunkan
    `trySend`, dan stress 8 task × 20.000 `trySend` objek ke channel 8
    tempat sementara 2 penerima mengambil 30.000 lalu lepas (setiap
    nilai sampai sekali, sesudah `Closed` tidak ada `Ok` lagi, semua
    objek dilepas). E2e `channel_receive_and_try_send` (kedua backend,
    1 worker dan semua, `HEX_LEAK_CHECK`): request-reply dengan
    `Task.timeout` dan balasan terlambat yang dibuang, pubsub dengan
    subscriber lambat (`Full`) dan yang lepas (`Closed`, dihapus), dan
    channel tertutup sekaligus penuh (`Closed`). Contoh doc `receive`
    dan `trySend` jalan di `hex test -std`; contoh reference §12
    dikompilasi dan dijalankan.
  - **Keputusan (D169, usulan):** `trySend` tidak memeriksa pembatalan;
    sender yang diparkir tidak didahulukan atas `trySend` (seperti
    `try_send` Rust, bukan Go); konstruktor ditulis dengan nama modul.
    Channel tanpa buffer tidak ada (`bounded(0)` panic, D57), jadi
    pertanyaan `trySend` ke channel tanpa buffer tidak muncul.
  - **Cek:** `cargo fmt`, `cargo clippy` bersih; `cargo test` penuh
    hijau (896 test); `bench/check.sh --stats-only` tanpa regresi
    (`json` dan `trees` sama persis). Tidak ada benchmark yang memakai
    `Channel`, dan jalur `send`/`take` tidak berubah, jadi A/B tidak
    dijalankan. `HEX_STATS` pada program e2e: `allocated=85 freed=85`
    dengan 1 worker dan semua. `scripts/linux.sh --quick` lolos di Linux
    arm64 (`CARGO_BUILD_JOBS=2`).

### F3. Web: htmx 4 tanpa Alpine (D133, D134)

**Selesai; cek penuh akhir fase lolos (2026-11-27):** Linux penuh di
arm64, Linux x86-64 (diemulasi) dengan sifat emulator yang sama dengan F1,
F2 dan F6, dan `bench/check.sh` penuh di macOS tanpa regresi setelah A/B
langsung; baseline tidak diubah (lihat "Cek akhir fase F3" di
`docs/bench/m6.md`). Helper `reloads` di test `hex dev` (T178) kini
mencoba lagi read yang kembali tanpa data sampai batas waktunya.

T166–T177 (backend wasm, island, build wasm, ukuran dan test browser)
dibatalkan oleh D133 dan nomornya tidak dipakai lagi.

- [x] **T209: Hapus `Alpine`** (D133): modul `Alpine` (`state`, `declare`,
  `data`, `toggle`, `set`, `show`, `model`, `text`, `class`, `cloak`,
  `unchecked`) dan tipe `Alpine.var` di `hex-types`, konversi `x-*` di
  `hex html-to-hex` (atribut `x-*` menjadi atribut biasa), stdlib §5,
  README, `examples/m5/links`, dan test serta snapshot yang
  memakainya (e2e, `check.rs`, `html_to_hex`). Mengubah perilaku `hex
  html-to-hex`, jadi snapshot-nya diperbarui di tugas yang sama. Test:
  `cargo test` penuh, dan `examples/m5` jalan dengan kedua backend.

  Catatan hasil (2026-11-24):
  - **Dihapus:** `lib/hex/Alpine.hex` (dan `Alpine.var`, yang hanya ada di
    sana), barisnya di `stdlib.rs` dan `STDLIB_MODULES`. Stdlib §5 dan
    spec tidak menyebut `Alpine` lagi sejak T154. `Attr` tidak berubah
    selain komentar: nama atribut dengan `:` dan `@` tetap sah, karena
    htmx (`hx-on:click`) dan pustaka lain memakainya.
  - **`hex html-to-hex`:** `x-*`, `@event` dan `:nama` bukan kasus
    khusus lagi; tiap atribut menjadi `Attr.custom(nama, nilai)`, atau
    `Attr.flag(nama, true)` tanpa nilai. Variabel `let ... = Alpine.state`
    di awal keluaran hilang, dan `ident`, `js_name` dan `literal` ikut.
  - **`examples/m5/links`:** form yang terlipat memakai
    `<details><summary>Add a link</summary>` HTML, tanpa skrip dan tanpa
    `alpinejs`; perilakunya sama (terlipat sampai diminta). Keluaran yang
    diuji (`<h1>0 links</h1>`, `hx-post="/links"`, laporan `report`)
    tidak berubah; README contoh dan README utama disesuaikan.
  - **Test:** `html_htmx_and_alpine_are_typed` menjadi
    `html_and_htmx_are_typed` (snapshot baru: `Htmx.target("list")`
    ditolak). `html_pages_render_and_escape` memakai `Attr.custom` untuk
    atribut `x-*` dan `@`, dua `panics` untuk `Alpine` dihapus.
    `html-to-hex.html` tetap berisi `x-*`, sekarang sebagai bukti bahwa
    atribut itu lewat apa adanya. Snapshot berubah: `check__html_and_htmx_are_typed`
    (baru), `e2e__html_pages_render_and_escape`,
    `e2e__html_to_hex_turns_snippets_into_code` dan
    `e2e__html_to_hex_rendered`.
  - **Cek:** `cargo fmt`, `cargo clippy --workspace --all-targets` bersih;
    `cargo test --workspace` hijau (905 test); `m5_acceptance_links`
    lolos dengan Cranelift dan dengan `HEX_E2E_RELEASE=1` (LLVM).
    Runtime dan codegen tidak tersentuh, jadi bench dan cek Linux tidak
    dijalankan.
- [x] **T210: `Htmx` untuk htmx 4** (D133, D134; rincian D191):
  - periksa dulu apa yang `Htmx` M5 (T128) sudah punya, dibandingkan
    dengan `four.htmx.org`;
  - atribut inti: `hx-action`, `hx-method`, `hx-query`, `hx-status`,
    `hx-validate`, `hx-config`, `hx-sync`, `hx-include` (karena `hx-get`
    tidak lagi menyertakan form), pewarisan eksplisit (`:inherited`),
    `hx-swap` dengan gaya baru (`innerMorph`, `outerMorph`, `delete`) dan
    `<hx-partial>`;
  - header: `HX-Source` dan `HX-Target` (menggantikan `HX-Trigger`),
    `HX-Request-Type`, dan respons `HX-Trigger`, `HX-Retarget`,
    `HX-Reswap`, `HX-Reselect`; `HX-Trigger-After-*` tidak ada;
  - respons 4xx dan 5xx ikut di-swap secara bawaan, jadi `Http.html`
    dan contohnya diperiksa.

  Test: snapshot render atribut, error tipe untuk target dan route yang
  salah, dan `examples/m5` yang naik ke htmx 4.

  Dari review: `hex html-to-hex` (`html_to_hex.rs`) menyimpan kosakata
  `Html`, `Attr` dan `Htmx` untuk kedua kalinya, dalam Rust. Tugas ini
  menambah satu test yang membandingkan tabel konverter dengan item
  `pub` di `lib/hex/attr.hex` dan `htmx.hex`, supaya keduanya tidak
  berpisah saat naik ke htmx 4.

  Catatan hasil (2026-11-26):
  - **Sumber:** htmx 4.0.2, `four.htmx.org` dibaca 2026-11-26 (halaman
    referensi lewat `llms.txt`), dan `htmx.js` 4.0.2 untuk HCON,
    `hx-status`, `hx-sync`, pewarisan dan `HX-Trigger`. Yang M5 punya
    (`request`, `target`, `trigger`, `indicator`, `select`, `confirm`,
    `vals`, `headers`, `pushUrl`, `boost`, `swapOob`) tetap berlaku.
  - **`lib/hex/Htmx.hex`:** `version`, `action` dan `method` dari route,
    swap `TextContent`, `InnerMorph`, `OuterMorph`, `OuterSync`,
    `include_` (`include` kata kunci), `sync`, `validate`, `config`,
    `status` (`hx-status:<pola>`, nilai HCON), `inherited` dan `append`
    (`:inherited`, `:append`), `partial` (`<hx-partial>`),
    `Htmx.Request` (`isHtmx`, `kind`, `source`, `target`, `boosted`,
    `currentUrl`, `historyRestore`) dan `Htmx.Response` (`trigger`,
    `retarget`, `reswap`, `reselect`). Semua dengan doc dan contoh yang
    dijalankan `hex test -std`. Tidak ada `HX-Trigger-After-*`.
  - **Error di-swap:** `examples/m5/links` menjawab error dengan
    `Http.html(Html.text(...))` (sebelumnya `Http.text` dengan teks
    pengunjung, yang di htmx 4 akan masuk ke halaman sebagai HTML),
    mengirimnya ke `#error` lewat `Htmx.status("4xx"/"5xx", ...)`, dan
    mengosongkannya lewat `Htmx.partial` saat berhasil; htmx 4.0.2 dari
    jsDelivr dengan `integrity`. Stdlib §5 menulis aturannya.
  - **`hex html-to-hex`:** kosakata htmx dalam tabel, htmx 4 dikenali
    (`:inherited`, `:append`, `hx-sync`, `hx-include`, `hx-validate`,
    swap baru dan nama pendeknya, `<hx-partial>`), dan test
    `tables_follow_the_library` membandingkan tabelnya dengan item `pub`
    `Html.hex`, `Attr.hex` dan `Htmx.hex` ke dua arah. Ia menemukan
    `<area>` (ditulis `area(...)`, yang tidak ada; sekarang `Html.node`),
    dan `draggable`, `contenteditable`, `spellcheck` dan `Attr.span` yang
    belum dikonversi.
  - **Error tipe:** bantuan untuk nilai yang bukan route tidak lagi
    menyarankan `impl Http.Route for string`: "`@deriving(Http.Route)`
    goes above a type of your own", dan untuk konstruktor tanpa payload
    "give it its payload".
  - **Test:** `check__html_and_htmx_are_typed` (string, tipe tanpa
    derive dan konstruktor tanpa payload sebagai route; string sebagai
    target untuk `partial`, `status`, `sync` dan `retarget`), e2e baru
    `htmx_4_attributes_and_headers` (render tiap atribut, header request
    dan respons, panic), snapshot `html_to_hex` dengan potongan htmx 4,
    dan test `examples/m5/links` untuk error yang di-escape dan
    `<hx-partial>`.
  - **Belum, ditanyakan di D191:** `hx-query` (route tanpa `QUERY`),
    salinan `htmx.js` bawaan dan `Htmx.script()` (usulan: T216), nama
    `include_`, `push`/`replace` di `hx-status` (salah baca di 4.0.2),
    header respons lain, dan selector CSS biasa di `target`.
    **Diputuskan (2026-11-26):** `hx-query` dan `Htmx.script()` (CDN,
    tanpa salinan bawaan) di T243; `include_` tetap; sisanya ditunda.
  - **Cek:** `cargo fmt`, `cargo clippy --workspace --all-targets` bersih;
    `cargo test --workspace` hijau (997 test, 2026-11-26, macOS);
    `m5_acceptance_links`, `htmx_4_attributes_and_headers` dan
    `html_pages_render_and_escape` lolos juga dengan `HEX_E2E_RELEASE=1`
    (LLVM). Runtime dan codegen tidak tersentuh (stdlib Hex, checker,
    `hex-cli`), jadi bench dan cek Linux tidak dijalankan.
- [x] **T243: `hx-query` dan `Htmx.script()`** (D191 (a), (b)), sesudah
  T210:
  - `@Http.Route.query` untuk route bertipe, method `QUERY` di router
    (route bertipe dan string), dan `Htmx.request` serta `Htmx.method`
    menulis `hx-query`/`QUERY` untuk route seperti itu; `Http.test` bisa
    mengirim request `QUERY` (nama pembuat request-nya ditentukan di
    tugas ini; kalau `Http.Request.query` bentrok dengan arti query
    string, catat di `docs/decisions.md` dan tanya);
  - `Htmx.script()`: `Html.t` berupa tag `script` ke jsDelivr untuk
    `Htmx.version` (4.0.2), dengan `integrity` dan
    `crossorigin="anonymous"`, hash-nya dari file yang dipakai
    `examples/m5/links`; tidak ada salinan `htmx.js` di repo atau di
    binary. Ekstensi T211 mendapat tag mereka sendiri di T211.

  Test: snapshot render `hx-query` dan `Htmx.script()`, router yang
  menjawab `QUERY` (dan 405 untuk method lain pada path yang sama),
  error tipe untuk `Htmx.request` dengan nilai yang bukan route, dan
  `examples/m5/links` memakai `Htmx.script()`.

  Catatan hasil (2026-11-26):
  - **`QUERY`:** `@Http.Route.query` (atau `@query` di dalam tipenya)
    jadi atribut keenam `Http.Route` (`route.rs`), `Http.query(r,
    pattern, handler)` menambah route string, dan `Http.Request.query(target,
    ~body=?, ~headers=?)` mengirim request `QUERY` ke `Http.test`.
    Router mengurus `QUERY` seperti method lain: 405 dengan `allow` untuk
    method lain di path yang sama (route bertipe maupun string), dan
    `Htmx.request` menulis `hx-query`, `Htmx.method` menulis `query`.
    Server asli (`curl -X QUERY`) menjawabnya tanpa perubahan runtime.
  - **Nama pembuat request:** `Http.Request.query`, mengikuti `get`,
    `post`, `patch` dan `delete` yang dinamai dari method-nya. Tidak
    bentrok: `Http.Request` belum punya fungsi yang membaca query string
    (itu lewat parameter route bertipe), jadi tidak perlu D193; doc-nya
    menyebut bahwa ia bukan pembaca query string.
  - **`Htmx.script()`:** `<script src="https://cdn.jsdelivr.net/npm/
    htmx.org@4.0.2" integrity=... crossorigin="anonymous" defer>` dengan
    hash yang sama dengan yang dipakai `examples/m5/links` (kini
    memanggil `Htmx.script()`, dan test-nya memeriksa tag-nya ada di
    halaman). Tidak ada salinan `htmx.js` di repo atau binary. `hex
    html-to-hex` memasukkan `script` ke `HTMX_NOT_CONVERTED` (tag utuh,
    bukan atribut).
  - **Test:** `check__query_routes_are_routes` (atribut baru, route
    ganda, ejaan salah, `Htmx.request` dengan string), e2e
    `query_routes_and_htmx_script` (render `hx-query` dan `hx-method`,
    route dibaca kembali, `QUERY` ke route string dan bertipe, 405 dan
    `allow`, `Htmx.script()`), dan `examples/m5/links`. Spec stdlib §5 dan
    reference §8 menyebut `QUERY` dan `Htmx.script()`.
  - **Cek:** `cargo fmt`, `cargo clippy --workspace --all-targets` bersih;
    `cargo test --workspace` hijau (999 test, 2026-11-26, macOS), termasuk
    contoh doc `Http.query`, `Http.Request.query` dan `Htmx.script` lewat
    test contoh stdlib. Runtime dan codegen tidak tersentuh (stdlib Hex,
    checker, `hex-cli`), jadi `bench/check.sh --stats-only` dan cek Linux
    tidak dijalankan.
- [x] **T211: Ekstensi htmx 4** (D134; rincian D193): kosakata bertipe untuk ekstensi
  yang dipilih D134, tiap ekstensi satu modul kecil di bawah `Htmx`
  (misalnya `Htmx.Sse`, `Htmx.Multipart`, `Htmx.Preload`,
  `Htmx.HistoryCache`, `Htmx.Head`, `Htmx.Targets`, `Htmx.Download`,
  `Htmx.Pending`, dan `Htmx.Live` menurut D134), dengan sisi servernya
  di atas streaming `Http.html` (T129) untuk SSE dan multipart. `hx-ws`
  menunggu T214. Test: snapshot render,
  contoh SSE dan multipart dengan `Http.test`, dan `examples/m6`.

  Catatan hasil (2026-11-27):
  - **Sumber:** htmx 4.0.2, `four.htmx.org` dibaca 2026-11-27 (`llms.txt`,
    `docs.md`, dan halaman tiap ekstensi dalam Markdown), dan file
    `dist/ext/*.js` 4.0.2 dari jsDelivr untuk cara `hx-preload` membaca
    nilainya, selector `hx-pending`, `hx-history`, `HX-Download` dan
    modifier `upsert`. Dua hal di dokumentasi tidak cocok dengan kode:
    header `HX-Preloaded` tidak dikirim `hx-preload.js` 4.0.2 (jadi tidak
    ada pembacanya), dan halaman `hx-multipart` memasang file dari GitHub
    padahal paket npm punya `dist/ext/hx-multipart.min.js`.
  - **Modul di `lib/hex/Htmx.hex`:** tiap ekstensi punya `script()`, tag
    `script` ke `dist/ext/<nama>.min.js` di jsDelivr dengan `integrity`
    (sha384 dari file 4.0.2), `crossorigin` dan `defer`, sesudah
    `Htmx.script()`; tanpa salinan di repo atau binary (D191 (b)).
    `Htmx.Sse` dan `Htmx.Multipart` (`connect(route)` untuk route `GET`,
    `close(event)`), `Htmx.Preload.on(~event, ~timeout)` (tanpa `~event`
    pilihan htmx: mousedown dan touchstart), `Htmx.HistoryCache.exclude`,
    `Htmx.Head.merge`, `append` dan `reEval`, `Htmx.Targets.all(target)`,
    `Htmx.Pending.show(id)`, dan swap `Upsert` (D191 poin 2) dan `Download`
    di `Htmx.swap`, dengan `Htmx.Upsert.script()`,
    `Htmx.Download.script()` dan `Htmx.Download.file(res, route)`
    (`HX-Download`). `Htmx.Live` baru `script()` dan `unchecked(expr)`
    (`hx-live`). Route yang bukan `GET`, id yang tidak bisa jadi selector
    dan nama event dengan spasi atau koma panic saat render.
  - **`hex html-to-hex`:** `hx-sse:close`, `hx-multipart:close`,
    `hx-preload`, `hx-targets`, `hx-pending`, `hx-history`, `hx-head`,
    `hx-live` dan swap `upsert`/`download` dikonversi; `connect` (route)
    tetap `Attr.custom`. Test `tables_follow_the_library` kini juga
    membandingkan fungsi modul ekstensi dan konstruktor
    `Htmx.Preload.event` ke dua arah.
  - **Belum, ditanyakan di D193:** (a) sisi server SSE dan multipart: T129
    hanya merender `Html.t` yang sudah jadi, jadi event dari waktu ke
    waktu butuh `Body.Stream` dan `Http.sse(ch)` milik T213 (usulan:
    sisi server, `Last-Event-ID`/`HX-Last-Part-ID` dan contoh `Http.test`
    SSE dan multipart pindah ke T213); (b) bentuk kosakata bertipe
    `Htmx.Live` (`class`, `text`, `hidden`, `toggle`, `take`), dengan
    usulan konkret; (c) ekstensi di luar D134 (`hx-ptag`, `hx-prompt`,
    `hx-browser-indicator`, `hx-csp`); (d) konfigurasi `sse.*`,
    `multipart.*` dan `<meta name="htmx-config">`; (e) modifier `upsert`;
    (f) selector biasa untuk `hx-targets`. Karena (a), `examples/m6`
    belum dibuat: contoh SSE dan multipart menunggu sisi servernya, dan
    contoh htmx penuh adalah T218.
    **Diputuskan (2026-11-27), semua sesuai usulan:** (a) sisi server ke
    T213; (b) dan (f) di T244; (c) `hx-csp` ditinjau di T217, `hx-ptag`
    dan `hx-prompt` kalau T218 membutuhkannya; (d) dan (e) ditunda.
  - **Test:** e2e baru `htmx_4_extensions` (tag tiap ekstensi, render tiap
    atribut, `Upsert`/`Download` di `swap`, `status`, `partial` dan
    `reswap`, `HX-Download` lewat `Http.test`, dan panic), snapshot
    `html_to_hex` dengan potongan ekstensi, dan contoh doc tiap fungsi
    lewat `hex test -std`.
  - **Cek:** `cargo fmt`, `cargo clippy --workspace --all-targets` bersih;
    `cargo test --workspace` hijau (1000 test, 2026-11-27, macOS), termasuk
    contoh doc modul ekstensi lewat `hex test -std`. Runtime dan codegen
    tidak tersentuh (stdlib Hex dan `hex-cli`), jadi `bench/check.sh
    --stats-only` dan cek Linux tidak dijalankan.
- [x] **T244: `Htmx.Live` bertipe dan `Selector(string)`** (D193 (b),
  (f)), sesudah T211:
  - `Htmx.Live`: `type state = Class(string) | Aria(string) |
    Data(string)` untuk elemen itu sendiri dan `at(target, state)` untuk
    elemen lain (`q('#id')`, `q('closest li')`; `Find` tidak ada di
    `q()`); `type cond = Is(state) | Not(cond) | Equals(state, Json.t)`;
    binding `class(name, cond)` (`:.name`), `hidden(cond)` (`:hidden`) dan
    `text(state)` (`:text`); aksi `toggle(~on, state, ~values=?)` dan
    `take(~on, state, ~among=?)` sebagai `hx-on:<event>`. Teks di dalam
    ekspresi ditulis sebagai string JS lewat `Json.print`, jadi isi dari
    pengguna tidak bisa keluar dari string. `unchecked` tetap.
  - `Htmx.target` mendapat `Selector(string)` (selector CSS biasa,
    misalnya `.alert-box`), yang berlaku di semua tempat `Htmx.target`
    dipakai (`target`, `indicator`, `include_`, `sync`, `partial`,
    `status`, `retarget`, `Targets.all`).
  - `hex html-to-hex` mengonversi ekspresi `hx-live` yang cocok dengan
    kosakata ini, dan selector biasa di atribut target; yang lain tetap
    `unchecked` atau `Attr.custom`. Spec stdlib §5 menyebut bentuknya.

  Test: snapshot render tiap binding, aksi dan `at`, string dengan kutip
  dan `</script>` yang tetap di dalam string JS, `Selector` di tiap
  atribut, `tables_follow_the_library` ke dua arah, dan contoh doc.

  Catatan hasil (2026-11-27):
  - **Sumber:** htmx 4.0.2, dibaca 2026-11-27: halaman ekstensi hx-live
    (`four.htmx.org/extensions/hx-live.md`), `hx-on.md`, dan
    `dist/ext/hx-live.js` dari jsDelivr (nama `data.*`, `aria.*`,
    `class.*`, `q()`, `toggle` dan `take`, dan cara bindingnya ditulis).
    Satu hal tidak cocok dengan D193 (b): `q()` memang tidak punya `find
    <selector>`, tetapi `q('.x in this')` mencari keturunan elemen sendiri;
    dicatat sebagai D194 (a), terbuka, dan `At(Find(_), _)` panic sampai
    diputuskan. **Diputuskan (2026-11-27):** pilihan T244 diterima, tetapi
    semua string selector CSS diganti selector bertipe, `Selector(string)`
    dibatalkan, dan `Find` di `at` ditulis `q("... in this")`, di T245.
  - **`Htmx.Live`:** `type rec state = Class | Aria | Data | At(target,
    state)` (`at(t, s)` membangun `At`), `type rec cond = Is | Not |
    Equals(state, Json.t)`; binding `class(name, cond)` (`:.name`),
    `hidden(cond)` (`:hidden`) dan `text(state)` (`:text`); aksi
    `toggle(~on, state, ~values=?)` dan `take(~on, state, ~among=?)` sebagai
    `hx-on:<event>` (`~on` adalah `Htmx.trigger`; `Every` panic, `Event`
    huruf kecil), juga di elemen lain lewat `q("...").`. Semua teks di
    ekspresi lewat `Json.print`; kutip, backslash, `</script>`, backtick
    dan `${` tetap di dalam string. Pilihan yang D193 tidak sebut ada di
    D194: `class.contains("n")` untuk kelas, `Is(Data)` berarti atribut ada
    dan bukan `false` (`data.n` polos salah untuk `data-n=""`, yang ditulis
    `toggle` dan `take`), nama `Aria`/`Data`/kelas binding huruf kecil
    (HTML mengecilkan nama atribut), `~values` dua atau lebih sebagai satu
    array, `~among` selector CSS (hx-live tidak menerima `q(...)` di
    situ). `unchecked` dan `script` tetap.
  - **`Htmx.Selector(string)`:** selector CSS biasa di `Htmx.target`, jadi
    di `target`, `indicator`, `include_`, `sync`, `status`, `partial`,
    `Response.retarget` dan `Targets.all`. Panic kalau kosong, ada baris
    baru, atau diawali kata yang dibaca htmx sendiri (`this`, `closest`,
    `find`, `findAll`, `next`, `previous`, `window`, `document`, `host`).
  - **`hex html-to-hex`:** `:text`, `:hidden`, `:.kelas` (juga `hx-live:`)
    dan `hx-on:<event>="toggle(...)"`/`take(...)` yang berbentuk seperti
    tulisan `Htmx.Live` menjadi `Htmx.Live` (parser kecil di
    `html_to_hex/live.rs`); `data.n` polos, `:class`, beberapa statement
    dan `hx-on` lain tetap `Attr.custom`, `hx-live` tetap `unchecked`.
    Selector CSS biasa di atribut target menjadi `Htmx.Selector`; kata htmx
    tanpa konstruktor (`next` sendirian, `window`) tetap `Attr.custom`.
    `tables_follow_the_library` kini juga membandingkan konstruktor
    `Live.state`, `Live.cond` dan `target` (dengan `Selector`), fungsi
    `Live`, dan daftar kata selector dengan `selectorWords` di `Htmx.hex`.
  - **Test:** e2e baru `htmx_live_and_selectors` (tiap binding, aksi dan
    `at`, string berbahaya, `Selector` di tiap atribut dan header, dan 26
    panic), tiga test unit `html_to_hex` (`Htmx.Live` dibaca balik,
    ekspresi lain tetap, selector), potongan `<nav>` di snapshot
    `html_to_hex`, dan contoh doc tiap fungsi `Htmx.Live` lewat
    `hex test -std`. Spec stdlib §5 dan keputusan D194 diperbarui.
  - **Cek:** `cargo fmt`, `cargo clippy --workspace --all-targets` bersih;
    `cargo test --workspace` hijau (1004 test, 2026-11-27, macOS).
    Runtime dan codegen tidak tersentuh (stdlib Hex dan `hex-cli`), jadi
    `bench/check.sh --stats-only` dan cek Linux tidak dijalankan.
- [x] **T245: Selector CSS bertipe di `Htmx`** (D194, D195), sesudah T244:
  - satu tipe selector bertipe (elemen, kelas, id, atribut dengan atau
    tanpa nilai, gabungan, keturunan, anak langsung, daftar dengan
    koma) yang dirender dengan escape CSS yang benar; bentuk persisnya
    (nama modul, elemen sebagai tipe bertipe atau nama yang dicek)
    dicatat di `docs/decisions.md` dan ditanyakan sebelum dikerjakan
    kalau tidak jelas dari D194;
  - tipe itu menggantikan string di `Closest`, `Find`, `Next`, `Previous`,
    `select`, `~select` di `partial` dan `status`, `Response.reselect`,
    `Targets.all` dan `Live.take(~among)`; `Selector(string)` dihapus, dan
    menunjuk elemen dengan selector lewat tipe baru;
  - `at(Find(s), state)` ditulis `q("s in this")`, jadi semua
    konstruktor `Htmx.target` berlaku di `at`; panic `At(Find(_), _)`
    dihapus;
  - pemakai di `lib/`, `examples/` (`examples/m5/links`), test, contoh
    doc dan spec §5 dipindah ke bentuk baru;
  - `hex html-to-hex` membaca selector CSS di atribut htmx menjadi tipe
    itu, dan yang tidak bisa (pseudo-class, selector rumit) tetap
    `Attr.custom`.

  Test: snapshot render tiap bentuk selector dan escape-nya, error tipe
  untuk string di tempat selector, `at(Find(...))`, snapshot
  `html_to_hex`, `tables_follow_the_library`, dan contoh doc.

  Catatan hasil (2026-11-27):
  - **Sumber:** D194, dan D195 yang ditanyakan lalu diputuskan Damaera
    (2026-11-27): selector bertipe di `Htmx.Css`, elemen sebagai variant
    tag HTML yang datar (`Htmx.Css.Form`), pseudo-class nanti, `Matches`
    menggantikan `Selector`. Dibaca 2026-11-27: `dist/htmx.js`,
    `dist/ext/hx-live.js` dan `dist/ext/hx-targets.js` 4.0.2 dari jsDelivr
    (`#findAllExt` memotong target di koma lewat `HCON.split`, `hx-sync`
    di titik dua terakhir, `q()` di `" in "` terakhir), yang menentukan
    escape-nya.
  - **`Htmx.Css`:** `type rec t` dengan `Class`, `Id`, `Attribute`,
    `AttributeIs`, `And`, `Descendant`, `Child`, `Any`, `Custom` (custom
    element, wajib berisi `-`) dan satu konstruktor untuk tiap elemen yang
    punya fungsi di `Html.hex` (99). Nama ditulis dengan escape
    heksadesimal CSS (`md:flex` menjadi `.md\3a flex`), jadi tidak ada
    koma, titik dua, kutip atau `" in "` dari sebuah nama; `Any` di dalam
    gabungan, kombinator, atau sesudah kata htmx ditulis `:is(...)`.
    Kelas atau id berspasi (pesannya menyarankan `And`), nama kosong,
    custom element yang salah, dan `And([])`/`Any([])` panic saat render.
  - **Pemakai:** `Htmx.target` kini `Closest`, `Find`, `Next`, `Previous`
    dan `Matches` atas `Css.t`; `select`, `status(~select)`,
    `Response.reselect` dan `Live.take(~among)` menerima `Css.t`.
    `Selector(string)`, `selectorWords` dan `plainSelector` dihapus.
    `at(Find(s), state)` ditulis `q("s in this")`, dan panic-nya hilang.
    Contoh doc, spec stdlib §5 (bagian baru "Typed selectors") dan test
    dipindah; `examples/m5/links` hanya memakai `Id`, jadi tidak berubah.
  - **Error tipe:** checker mencatat literal string, dan string di tempat
    `Htmx.Css.t` atau `Htmx.target` mendapat bantuan dengan bentuk
    bertipe dari literal itu (`write Htmx.Css.Form` untuk `"form"`,
    `Htmx.Closest(Htmx.Css.Li)` untuk `"closest li"`), atau cara
    membangunnya kalau tidak terbaca. Pembaca selector-nya
    `hex_types::css`, dipakai juga oleh `hex html-to-hex`.
  - **`hex html-to-hex`:** selector di atribut target, `hx-select`,
    `q(...)` (juga `"... in this"` sebagai `Find`) dan `take(..., among)`
    menjadi `Htmx.Css`, termasuk escape CSS yang ditulis `Htmx.Css`
    sendiri; pseudo-class, `*`, `+`, `~` dan operator atribut lain tetap
    `Attr.custom`. `tables_follow_the_library` kini juga mencocokkan
    konstruktor `Css.t` dengan daftar elemen `Html.hex` dan
    `hex_types::css`.
  - **Test:** e2e baru `htmx_css_selectors` (tiap bentuk, escape, di tiap
    tempat htmx dan hx-live, dan panic), `htmx_live_and_selectors` dan
    `htmx_4_*` dipindah (dengan `at(Find(...))`), snapshot check baru
    `htmx_selectors_are_typed`, tiga test unit `hex_types::css`, test unit
    `html_to_hex` untuk selector, baris baru di snapshot `html_to_hex`,
    dan contoh doc lewat `hex test -std` (58 contoh `Htmx`).
  - **Cek:** `cargo fmt`, `cargo clippy --workspace --all-targets` bersih;
    `cargo test --workspace` hijau (1009 test, 2026-11-27, macOS);
    `examples/m5/links` jalan seperti README dengan `hex build` dan
    `hex build --release`. Runtime dan codegen tidak tersentuh (stdlib Hex,
    checker dan `hex-cli`), jadi `bench/check.sh --stats-only` dan cek
    Linux tidak dijalankan.
- [x] **T236: Ejaan derive dan atribut yang di-resolve** (D151, D152),
  sebelum T172 dan T179:
  - `@deriving` menerima nama yang di-resolve seperti nama lain (paket
    sendiri, `hex.toml`, bawaan; D144): trait, atau modul yang
    mendeklarasikan derive-nya. Daftar `"from" | "flags" | "json" |
    "sql"` di `check.rs` dan pemuatan diam-diam `Json`/`Sql` di
    `resolve.rs` dihapus; modulnya dimuat karena namanya disebut (D138).
  - Empat derive lama: `from` → `From`, `json` → `Json`, `sql` → `Sql`,
    `flags` → `Flag`. Atributnya ikut nama derive dan di-resolve:
    `@json.*` → `@Json.*`, `@sql.*` → `@Sql.*`, `@flag.*` → `@Flag.*`.
  - Ejaan lama adalah error yang menyarankan ejaan baru (snapshot).
  - Aturan D152: daftar tanpa urutan, derive dicek sendiri-sendiri,
    nama ganda error, derive bersama `impl` tangan error, atribut tanpa
    derive pemiliknya error, dan derive tidak menyalakan derive lain.
  - Diganti di spec (reference §8: tabel Deriving, contohnya, dan
    sketsa derive buatan pengguna menurut D150; stdlib §4 `Flag`, §5,
    §6), `lib/`, `examples/m1`–`m5`, `bench/`, README dan snapshot.
    Contoh tetap jalan persis seperti ditulis dengan kedua backend.

  Test: snapshot error untuk ejaan lama, nama yang tidak ada, atribut
  tanpa derive, derive ganda dan derive bersama `impl` tangan;
  `cargo test` penuh; `examples/m1`, `todo-api`, `m4` dan `m5` dengan
  kedua backend.

  Catatan hasil (2026-11-24):
  - **Resolusi:** resolver me-resolve tiap nama di `@deriving(...)` dan
    namespace tiap atribut bertitik yang diawali huruf besar (`@Json.key`
    menjadi `Json`) di Ns modul, seperti nama modul lain: scope dulu
    (trait `From` di prelude), lalu paket sendiri, `hex.toml` dan bawaan.
    Hasilnya di `Resolution::derive_uses` dan `attribute_uses`; modul
    dimuat karena namanya disebut. Compiler mengenali derive dari
    definisi hasil resolve (`Resolution::derive_of`: trait `From` dan
    modul `Json`, `Sql`, `Flag` milik stdlib), jadi `[modules]` berlaku
    (`@deriving(HexSql)`, `@HexSql.column`). Daftar string di
    `check.rs`, `derives_json`/`derives_sql`/`derives_flags`/
    `derives_from` dan pemuatan diam-diam `Json`/`Sql` di `resolve.rs`
    hilang. Skema atribut per derive (nama dan tempat) ada di
    `Derive::attributes`; derive membaca atributnya lewat
    `Resolution::attribute`, bukan teks.
  - **Parser:** segmen dekorator boleh huruf besar (`@Json.key`, nanti
    `@Http.Route.get`).
  - **Aturan D152:** derive dicek sendiri-sendiri tanpa urutan; nama
    ganda (juga di dua baris `@deriving`), `@deriving(From)` bersama
    `impl From<...>` tangan, atribut tanpa derive pemiliknya, atribut di
    tempat yang salah (`@Json.key` di tipe), dan nilai yang bentrok
    dengan `toJson`/`userToSql` turunan adalah error. Tidak ada derive
    yang menyalakan derive lain.
  - **Error baru** (snapshot `check__derive_spellings_before_d151`,
    `check__derive_names_are_resolved`, `check__derives_on_one_type`,
    `check__derived_function_names_clash`,
    `modules__a_file_of_the_package_hides_a_derive`): ejaan lama ("unknown
    derive `json`", "now written `Json`"; "`@json.key` belongs to no
    derive here", "write `@Json.key`, with `@deriving(Json)`"), "cannot
    find derive `Jsn`" dengan saran, "`Describe` is not a derive",
    "`Json` is derived twice", "`From` is both derived and implemented by
    hand", "`@Json.key` goes on a field", dan nama bukan derive di
    `@deriving` atau `@deriving` di luar tipe.
  - **LSP:** go-to-definition dan hover pada nama derive dan namespace
    atribut lewat resolusi biasa (test `ide`); completion di
    `@deriving(` belum.
  - **Diganti** (di luar `crates/`): spec 23 nama derive dan 18 atribut,
    `lib/` 11 dan 5, `examples/`, `bench/`, README dan CLAUDE.md 16.
    Reference §8 mendapat paragraf resolusi dan aturan D152, dan sketsa
    D150. `@deriving(route)`, `@deriving(table)`, `@route.*` dan
    `@table.*` tetap untuk T172 dan T179. Test paket
    `deriving_uses_the_built_in_modules_whatever_their_names` sekarang
    menulis `@deriving(HexSql)` dan memeriksa bahwa `@deriving(Sql)`
    di paket dengan `src/sql.hex` sendiri adalah error.
  - **Rincian diusulkan:** D171 (`Flag`, bentuk error, umur ejaan lama,
    `From` bersama `impl` mana pun, bentrok nama, pesan dengan nama
    bawaan).
  - **Cek:** `cargo fmt`, `cargo clippy` dan `cargo test` penuh lolos
    (2026-11-24, macOS), termasuk e2e `examples/m1`, `todo-api`, `m4` dan
    `m5` dengan Cranelift dan `--release` (LLVM); `examples/site` ter-build.
    Codegen hanya berubah di komentar dan runtime tidak tersentuh, jadi
    `bench/check.sh --stats-only` dan cek Linux tidak dijalankan.
- [x] **T172: Route bertipe** (D109, D143; ejaan D151):
  - **`@deriving(Http.Route)`**, dengan atribut `@Http.Route.get`,
    `@Http.Route.post` dan seterusnya (D151; sesudah T236):
    - atribut method dan path pada konstruktor (parser belum mengenal
      atribut di sana);
    - payload: satu record parameter, dari path dan query, atau tidak
      ada;
    - path dicek saat compile, dan route yang bentrok adalah error.
  - **Trait `Http.Route`** diisi derive: membaca request menjadi route,
    dan method serta path sebuah route. Diperiksa dulu apakah trait bisa
    membawa itu (fungsi tanpa `self`, trait di dalam modul); kalau
    tidak, derive menulis `parse`, `href` dan `request` sebagai fungsi
    di modulnya, dan itu ditanyakan dulu.
  - **Pemakaian:** `Http.routes(handle)` dengan handler satu `switch`
    yang mengembalikan response biasa, dan `Http.href(route)` untuk
    link. `Htmx.request(route)` di T210.
  - **Tanpa kontrak (D143):** `Http.Reply`, `Http.Call`, `Http.client`
    dan `Api.Client` tidak dibuat. Kontrak dibahas di M7.
  - **`Http.Route` M5 dihapus** (`Route.post`, `Http.on`, `Route.path`):
    route string (`Http.get("/users/:id", ...)`) tetap untuk yang
    sederhana. `examples/m5/links` dimigrasi.
  - Derive ini ditulis di atas lapisan refleksi internal (D112), yang
    dibuat di tugas ini atau di T179, mana yang lebih dulu, dengan lima
    syarat D150 poin 5: bentuk tipe sebagai data polos, skema atribut
    per derive, error lewat lapisan itu, hasil berupa `impl` trait, dan
    kemampuan tingkat 2–4 terpisah.
  - Dari review: hanya lewat lapisan refleksi itu, tanpa aturan route di
    checker atau codegen di luarnya, supaya di M7 bisa pindah ke
    `lib/hex` tanpa ditulis ulang.
  - Dua blok spec yang dilewati test korpus (`@route.*` pada
    konstruktor) masuk lagi.

  Test:
  - snapshot error untuk `:param` tanpa field, tipe parameter yang tidak
    bisa diurai, dan route yang bentrok;
  - route yang belum punya cabang `switch` adalah error;
  - route yang sama dipakai router, `Http.href` dan `Htmx.request`;
  - request dengan parameter yang tidak terbaca tidak cocok dengan route
    itu, dan `Http.test` untuk tiap route.

  Catatan hasil (2026-11-24):
  - **Trait:** trait di modul file dengan operasi tanpa `self` di
    argumen ternyata bisa dipakai, jadi jalan cadangan tidak dipakai.
    `Http.Route` punya `parse: request => option<self>`, `method` dan
    `href`. `@deriving(Http.Route)` memberi `impl` sungguhan: operasinya
    `routeParse`, `routeMethod` dan `routeHref` di `lib/hex/Http.hex`,
    generik di tipe route, yang membaca tabel yang derive hitung saat
    compile (`routeTable`). `Http.routes(handle)`, `Http.href(route)` dan
    `Htmx.request(route)` memakai trait itu.
  - **Lapisan refleksi** (`hex-types/src/reflect.rs`, `reflect/route.rs`,
    `check/reflect.rs`, `hex-codegen/src/lower/reflect.rs`), dengan lima
    syarat D150 poin 5:
    - bentuk tipe data polos (`Shape`);
    - skema atribut dengan tipe argumen (`AttrSchema`, juga untuk empat
      derive lama, tanpa argumen);
    - laporan di tempat bentuk (`At`, `Report`);
    - hasil `Derived` yang dicatat sebagai `impl`;
    - `Capability::Compute` terpisah dari `NewTypes` dan `ReadLambdas`.
    Aturan route hanya ada di `reflect/route.rs` dan `Http.hex`. Codegen
    hanya menurunkan nilai yang dihitung (`Const`) dan membaca serta
    menulis nilai per konstruktor dan field sebagai teks (`TextForm`).
  - **Parser:** atribut sebelum konstruktor, juga yang pertama tanpa `|`.
    `hex fmt` menaruh konstruktor beratribut di baris sendiri. Resolver
    dan checker memperlakukannya seperti atribut field (`Place::Constructor`).
  - **Runtime:** `hex_http_query` (query string request), untuk field
    query.
  - **Dihapus:** `Http.Route` M5 (`Route.get`/`post`/`patch`/`delete`,
    `Route.method`, `Route.pattern`, `Route.path`) dan `Http.on`.
    `Htmx.request` tidak lagi punya `~params`, dan `hex html-to-hex`
    menulis `hx-get` dan lainnya sebagai `Attr.custom`.
    `examples/m5/links` mendapat `src/routes.hex` (`Home`, `AddLink`) dan
    satu `switch` di `App.routes`.
  - **Spec:** reference §8 dan stdlib §5 memakai `@deriving(Http.Route)`
    dan `@Http.Route.*`, dengan rincian parameter, bentrok dan router.
    Dua blok korpus yang dilewati sekarang di-parse. Pesan "Hex derives
    ..." menyebut `Http.Route`, dan "does not implement `Http.Route`"
    menyarankan `@deriving(Http.Route)`.
  - **Test:**
    - snapshot `check__typed_routes_have_their_types`,
      `check__typed_routes_check_their_paths` (`:param` tanpa field, tipe
      yang tidak terbaca, bentrok, path, opsional di path, tanpa route,
      dua route, tuple, argumen bukan literal) dan
      `check__typed_routes_are_a_variant_with_routes` (bukan varian,
      generik, tempat atribut, `impl` tangan, cabang `switch` yang
      kurang, tipe tanpa derive);
    - parser `traits__decorators_on_constructors` dan formatter
      `routes_keep_a_line_each`;
    - e2e `typed_routes_answer_link_and_refuse`: `Http.test` untuk tiap
      route, `href`/`Htmx.request`/`parse` bolak-balik, parameter yang
      tidak terbaca, statis sebelum parameter, route string lebih dulu,
      404, 405 dan error handler;
    - test paket `[modules]` memakai `@deriving(HexHttp.Route)`;
    - unit test urutan tabel dan laporan di `reflect/route.rs`;
    - contoh doc ditulis `hex ignore`, karena contoh tidak bisa
      mendeklarasikan tipe.
  - **Rincian diusulkan:** D176 (trait, lapisan, bentrok, parameter,
    path, `href`, router, dan yang perlu jawaban: `Http.Request.t`,
    `put`/`head` untuk `Http.test`, tabel per panggilan). D177 adalah
    usulan Damaera saat T172: atribut tanpa namespace di tipe yang punya
    derive-nya.
  - **Cek** (2026-11-24, macOS):
    - `cargo fmt`, `cargo clippy` dan `cargo test` penuh lolos;
    - e2e `examples/m1`, `todo-api`, `m4` dan `m5` serta route bertipe
      lolos dengan `--release` (LLVM);
    - `bench/check.sh --stats-only` tanpa regresi;
    - cek Linux arm64 `--quick` (Docker, `CARGO_BUILD_JOBS=2`) lolos,
      karena runtime tersentuh.
- [x] **T238: Atribut derive tanpa namespace** (D177 opsi b), sebelum
  T179: di tipe, konstruktor dan field sebuah tipe dengan `@deriving(X)`,
  atribut tanpa titik (`@get("/")`, `@key("id")`) dicari di skema derive
  yang ditulis tipe itu. Satu yang cocok menjadi atribut derive itu;
  lebih dari satu (`case` milik `Json` dan `Sql`) adalah error yang
  menyebut kedua nama lengkap. Derive tidak boleh memberi atribut bernama
  seperti dekorator bahasa (`@deriving`, `@noShow`, `@noEq`, `@stores`,
  `@onTask`, dan seterusnya). Bentuk lengkap (`@Http.Route.get`) tetap
  sah. Mengubah reference §8 (paragraf atribut), `check.rs`
  (`derive_attribute`), `resolve.rs` (resolusi namespace) dan skema
  atribut di `reflect.rs`. Test: snapshot untuk atribut pendek yang
  cocok, yang ambigu, yang tidak dimiliki derive mana pun, dan dekorator
  bahasa yang tetap menang; contoh spec boleh memakai bentuk pendek di
  tempat yang jelas.

  Catatan hasil (2026-11-25):
  - **Resolver:** `derive_names` mencari atribut tanpa titik di skema
    derive yang ditulis tipe itu (`Resolution::short_owners`). Kalau
    tepat satu derive punya nama itu, atributnya dicatat di
    `attribute_uses` seperti bentuk lengkap. Jadi `Json`, `Sql`, `Flag`
    dan lapisan refleksi (`Http.Route`) membacanya tanpa perubahan
    (`Resolution::attribute`). Berlaku di tipe, konstruktor dan field,
    termasuk field record payload konstruktor. Pencocokan menurut nama
    saja; tempat dan argumen dicek sesudah pemiliknya ditemukan.
  - **Dekorator bahasa:** `LANGUAGE_DECORATORS` di `reflect.rs`:
    `deriving`, `noShow`, `noEq`, `inout`, `givesBack`, `stores`,
    `onTask`. Dekorator ini tidak pernah dicari di derive. Skema tiap
    derive dicek dengan `const` assert (`language_name_in`), jadi derive
    yang memberi atribut bernama seperti dekorator bahasa membuat compiler
    gagal di-build.
  - **Checker:** `derive_attribute` menangani bentuk pendek dengan tiga
    kasus: satu pemilik (cek tempat bersama bentuk lengkap,
    `attribute_place`), ambigu (menyebut `@Json.case` atau `@Sql.case`,
    dengan label di tiap nama derive), dan tanpa pemilik (menyebut derive
    yang punya atribut itu, atau nama terdekat).
  - **LSP:** hover pada `@key` menulis "attribute `@Json.key` of
    `@deriving(Json)`", dan go-to-definition menuju modul atau trait
    derive-nya (`Resolution::short_attributes`). Completion atribut belum
    ada.
  - **Spec:** reference §8 punya paragraf bentuk pendek, dan error
    ambigunya masuk daftar error. Contoh `Http.Route` di §8 memakai
    `@get`; contoh `Json`, `Sql`, `table` dan stdlib §5 tetap memakai
    bentuk lengkap.
  - **Test:**
    - snapshot `check__short_derive_attributes` (route, `Json`, `Sql`,
      `Flag`, payload konstruktor, campuran);
    - snapshot `check__short_derive_attributes_errors` (ambigu, derive
      yang tidak ditulis, tanpa derive, salah ketik, tempat, argumen
      `@get`, item bukan tipe);
    - snapshot `check__language_decorators_win`;
    - unit test skema di `reflect.rs`;
    - IDE `definition_and_hover_of_a_short_attribute`;
    - e2e `short_derive_attributes_run`: `Http.test` pada route `@get`
      dan `@post`, `href`, kunci JSON, kolom SQL, flag;
    - test paket `[modules]`: `@short` di bawah `@deriving(HexFlag)`.
  - **Rincian diusulkan:** D178 (tempat, pencocokan menurut nama,
    dekorator bahasa, bentuk error, nama derive di pesan, LSP, spec).
  - **Cek** (2026-11-25, macOS): `cargo fmt`, `cargo clippy` dan
    `cargo test` penuh lolos, termasuk e2e (dengan contoh `m1`,
    `todo-api`, `m4` dan `m5`) yang diulang dengan `--release` (LLVM).
    Codegen dan runtime tidak tersentuh, jadi bench dan cek Linux tidak
    dijalankan.
- [x] **T178: `hex dev` me-reload browser** (overview, D196):
  - endpoint SSE, disuntikkan ke halaman `Http.html`;
  - setelah rebuild, browser reload;

  Test: e2e perubahan teks, dan waktu rebuild dicatat.

  Catatan hasil (2026-11-27):
  - **Sumber:** overview (tabel perintah), reference ("Development reload":
    tanpa hot code swapping), stdlib §5 (Tooling), dan D196, yang
    ditanyakan lalu diputuskan Damaera (2026-11-27) sesuai usulan.
  - **Endpoint:** `hex dev` sendiri melayani event stream (`Reload` di
    `crates/hex-cli/src/dev.rs`, `std`, satu thread per koneksi) di port
    acak `127.0.0.1`, hidup selama `hex dev` jalan, jadi koneksi halaman
    bertahan selama program di-rebuild dan di-restart. Program tidak punya
    endpoint apa pun: build biasa, `--release` dan `hex test` tidak berubah,
    dan runtime Rust tidak disentuh (tidak ada SSE atau API publik yang
    mendahului T213).
  - **Penanda:** `hex dev` menaruh `HEX_DEV_RELOAD=http://127.0.0.1:PORT/
    events?build=N` di lingkungan program yang ia jalankan (`N` naik tiap
    program dijalankan). `Http.reply`, jalan `Http.serve` dan bukan
    `Http.test`, membacanya lewat `Env.get`; tanpa variabel itu tidak ada
    yang disuntikkan.
  - **Skrip:** satu `<script>` inline kecil, tanpa htmx dan tanpa
    dependency, yang ditulis `Http.devScript`: `EventSource` ke alamat itu
    (ditulis sebagai string JavaScript oleh `Json.print`, jadi tidak bisa
    menutup skrip); pada `reload` ia menunggu sampai alamat halamannya
    menjawab lagi (`fetch` HEAD tiap 150 ms; jawaban apa pun berarti
    server hidup), lalu `location.reload()`. Disuntikkan di pohon: `Html.
    inBody` (baru, `pub(package)`) menaruhnya sebagai anak terakhir `body`
    bila isi respons elemen `html` yang punya `body`, jadi persis sebelum
    `</body>`, aman untuk streaming dan kompresi. Fragmen (balasan htmx)
    tidak disentuh.
  - **Protokol:** koneksi ke `/events?build=N` yang `N`-nya bukan nomor
    program sekarang (halaman program lama yang menyambung terlambat)
    langsung dikirimi `reload`; yang lain ditahan dan dikirimi `reload`
    tiap program baru dijalankan. Build yang gagal tidak mengirim apa pun.
    Jalan lain selain `/events` dijawab 404. `hex dev` mencetak `hex dev:
    built in N ms` tiap build berhasil.
  - **Waktu (macOS arm64, Cranelift, program server kecil):** build
    pertama 1,2–1,3 s; rebuild sesudah save ±0,7 s (674–686 ms, tiga kali
    ukur); dari save sampai `reload` terkirim ±1,0 s (996 ms), termasuk
    satu putaran polling yang tenang (200 ms) dan jalannya program.
  - **Batas:** browser harus di mesin yang sama dengan `hex dev` (port
    hanya di `127.0.0.1`); HTTP/2 dan TLS tidak berubah, karena skripnya
    ada di halaman, tetapi `http://127.0.0.1` dari halaman `https` boleh
    di browser. `Http.test` dan program tanpa `Http.serve` tidak terkena.

  Test (hex-cli `tests/dev.rs`): `pages_reload_after_a_rebuild` (skrip ada
  sebelum `</body>` dan alamatnya `build=1`; fragmen tanpa skrip; stream
  diam sampai save, lalu `reload`; halaman baru berisi teks baru dan
  `build=2`; halaman lama yang menyambung terlambat langsung `reload`;
  `/other` 404; waktu build dicatat) dan
  `programs_not_run_by_hex_dev_have_no_script` (`hex build` dan `--release`
  tanpa skrip; dengan variabel diset tangan skripnya ada dan `</script>`
  di alamat tidak menutupnya).

  **Cek** (2026-11-27, macOS): `cargo fmt`, `cargo clippy --workspace
  --all-targets` dan `cargo test --workspace` penuh lolos (1011 test,
  termasuk e2e yang diulang dengan `--release`), dan halaman diuji di
  browser sungguhan (teks diubah di file, halaman reload sendiri).
  Runtime Rust dan codegen tidak tersentuh (hanya `lib/hex` dan
  `hex-cli`), jadi `bench/check.sh --stats-only` dan `scripts/linux.sh
  --quick` tidak dijalankan.


### F4. Server web untuk htmx (D135)

Yang M5 sudah punya (diperiksa 2026-11-20): `Http.json`, `Request.json`,
`formData` untuk `urlencoded` dan field teks `multipart`, body streaming
untuk `Html`, dan `Middleware.logger`. Yang di bawah ini belum ada.

- [x] **T212: `Http.Cookie`** (D135): baca header `cookie` jadi peta,
  `Http.Cookie.set(res, name, value, ~maxAge, ~path, ~domain, ~sameSite,
  ~secure, ~httpOnly)` dan `delete`, dengan bawaan aman (`HttpOnly`,
  `SameSite=Lax`). Cookie bertanda tangan lewat `Crypto` (HMAC) dengan
  kunci dari `Env`, yang menolak nilai yang diubah. `examples/m5/links`
  memakainya menggantikan kode tangan. Test: snapshot header
  `set-cookie`, nilai yang dirusak, kunci yang diganti, dan beberapa
  cookie dalam satu respons.

  Catatan hasil (2026-11-28):
  - **Sumber:** D135 (b) dan D197, yang ditanyakan lalu diputuskan
    Damaera (2026-11-28), semuanya sesuai usulan: kunci buram dengan
    `keyFromEnv` dan rotasi, nilai `exp.nilai.tanda` dengan konteks,
    `getSigned` memberi `option`, `sameSite = Lax | Strict | CrossSite`,
    panic untuk kesalahan pemrogram. Dibaca 2026-11-28: spec stdlib §5,
    `lib/hex/Http.hex`, `Crypto.hex` (`hmacSha256`, `equal` waktu
    konstan), `Env.hex`, `Url.hex` (`encodeURIComponent`) dan
    `examples/m5/links`.
  - **`Http.Cookie`** (di `lib/hex/Http.hex`, tanpa menyentuh runtime):
    `all` (peta, nilai di-decode, yang pertama menang, kutip dibuka) dan
    `get`; `set`, `setSigned` dan `delete` mengembalikan `response` dengan
    satu `set-cookie` per cookie (nama, path dan domain yang sama
    mengganti header yang lebih dulu); `getSigned` memberi `option` dan
    `None` untuk cookie yang hilang, diubah, kunci lain, nama lain atau
    kedaluwarsa. Nilai ditulis dengan `Url.encodeURIComponent`, jadi tidak
    pernah salah; `~maxAge` bertipe `Duration` (detik penuh, lewat
    `Duration.nanoseconds`).
  - **Kunci:** `key(secret, ~previous=[])` (32 byte atau lebih, kalau
    tidak `Error(WeakKey)`) dan `keyFromEnv(~name="HEX_COOKIE_KEY")`
    (`Error(MissingKey)` kalau kosong; beberapa kunci dipisah koma, yang
    pertama menandatangani dan semuanya memeriksa). Untuk T217 dan T232:
    `sign(key, ~context, text)` dan `unsign` memberi `text.mac` (HMAC-SHA-256
    atas konteks, newline dan teks, base64url, dibandingkan dengan
    `Crypto.equal`; hanya satu ejaan tanda yang diterima) dengan konteks
    sendiri (`cookie/<nama>` untuk cookie, `component/...` nanti).
  - **Tambahan kecil dari D197:** `delete` menerima `~secure` (nama
    `__Host-` dan `__Secure-` tidak bisa dihapus tanpanya), dan
    `setSigned` serta `getSigned` menerima `~now` (milidetik, untuk test).
  - **`examples/m5/links`:** `home` memanggil `Http.Cookie.setSigned(...,
    "session", "guest", ~maxAge=12 jam, ~sameSite=Strict, ~secure=true)`
    dan `addLink` `getSigned`; kunci dari `LINKS_COOKIE_KEY`, atau acak
    untuk tiap jalannya server kalau tidak ada. `Session` dan testnya
    dihapus (kedaluwarsanya kini di tanda tangan cookie), `report` dan
    README memakai `setSigned`/`getSigned`, dan `app.test.hex` menguji
    cookie yang diubah.
  - **Hasil:** `hex test` di `links` 7 test; `./links report` sama persis
    dengan Cranelift dan `--release` (LLVM). Test e2e baru `http_cookies`
    (snapshot header, nilai yang dirusak, kunci yang diganti, kunci lama
    diterima, kedaluwarsa, cookie dipindah ke nama lain, beberapa cookie
    dalam satu respons, semua panic) dan contoh doc tiap fungsi lewat
    `hex test -std`. Runtime Rust dan codegen tidak tersentuh, jadi
    `bench/check.sh --stats-only` dan `scripts/linux.sh --quick` tidak
    dijalankan.
- [x] **T213: Body streaming dan SSE** (D135, D134, sesudah T193):
  - `Body.Stream(Channel<bytes>)` untuk body apa pun, dengan `Http.stream(
    ~status, ~headers, ch)`; `Body.Html` tetap;
  - `Http.sse(ch: Channel<Http.Sse.event>)` dengan `event`, `data`
    (beberapa baris), `id`, `retry`, dan komentar sebagai keepalive;
  - `Last-Event-ID` dibaca dari request, supaya reconnect `hx-sse`
    bisa melanjutkan; untuk `hx-multipart`, `HX-Part-ID` per part dan
    `HX-Last-Part-ID` saat menyambung lagi (D193 (a));
  - klien yang putus menutup channel, dan task pengirimnya berhenti
    lewat `Task.timeout` atau `Channel.trySend` yang memberi `Closed`;
  - `multipart/mixed` untuk `hx-multipart` memakai mekanisme yang sama.

  Sisi server SSE dan multipart untuk `Htmx.Sse` dan `Htmx.Multipart`
  (T211) ada di sini, bukan di T211 (D193 (a)).

  Test: `Http.test` membaca potongan SSE dan part multipart (dengan
  halaman `Htmx.Sse.connect` dan `Htmx.Multipart.connect`), klien yang
  putus di tengah, keepalive, dan 1000 koneksi SSE bersamaan dengan memori yang tidak
  tumbuh. Karena menyentuh runtime (`conns`, `http/hex`), `bench/check.sh`
  dijalankan.

  Catatan hasil (2026-11-28):
  - **Sumber:** D135, D193 (a) dan D199, yang ditanyakan lalu diputuskan
    Damaera (2026-11-28), semuanya sesuai usulan. Dibaca 2026-11-28: spec
    stdlib §5, `lib/hex/Http.hex`, `Channel.hex` dan `Task.hex` (T193),
    `crates/hex-runtime/src/http/` (`Stream` dan `Chunks` dari T129, juga
    HTTP/2), `scope.rs`, dan `hx-sse.js` serta `hx-multipart.js` htmx 4.0.2
    dari npm (yang dikirim kembali saat menyambung, header per part).
  - **Task pengisi (D199 (a)):** handler tidak bisa memulai task yang
    hidup lebih lama darinya, jadi `Http.stream(ch, ~status, ~headers,
    ~feed)`, `Http.sse(ch, ~feed, ~keepAlive)` dan `Http.multipart(ch,
    ~feed)` menerima `~feed` (`@onTask(feed)`, jadi closure-nya tidak
    boleh mengubah `let mut`): server menjalankannya di task sendiri
    selama jawaban ditulis dan membatalkannya begitu jawaban selesai
    (channel habis, klien pergi, shutdown), di titik tunggu berikutnya.
    Tanpa `~feed`, pengirimnya pubsub di `main`, yang melupakan subscriber
    saat `trySend` memberi `Closed`.
  - **`Body.Stream(Http.Body.stream)`:** tipe buram dengan receiver byte
    dan feed, masing-masing di sel `Shared` yang diambil oleh task yang
    menjalankannya. Kalau respons tetap memegang feed, sender yang
    ditangkap closure-nya membuat channel tidak pernah habis. Sesudah
    semua feed berhenti, sel dikosongkan, juga sel feed yang task-nya
    dibatalkan sebelum mulai: tanpa itu, feed yang panic membatalkan
    saudaranya sebelum mulai, dan pembacanya menunggu selamanya (race
    yang muncul sekali dari belasan jalan test, kini 80 jalan dengan 1, 2
    dan 8 worker tanpa macet).
  - **Membaca (`readStream`):** satu jalan untuk server dan test. Part
    dibaca di task sendiri tanpa arena (arena request hidup selama
    request, yang untuk stream bisa berjam-jam), dan feed jalan di
    `Task.isolate` + `Task.scope` bersama task penghenti yang panic dengan
    pesan internal saat jawaban selesai, sehingga feed dibatalkan. Feed
    yang panic membuat pembaca panic dengan pesannya: di server requestnya
    tercatat "request panicked" dan koneksinya diputus tanpa chunk akhir,
    di test `Http.Sse.events` dan yang lain panic.
  - **`Http.serve`:** kepala ditulis segera (sebelum part pertama, jadi
    `EventSource` sudah terbuka), lalu tiap part lewat `streamWrite` (T129:
    chunked di HTTP/1.1, frame DATA di HTTP/2); part yang gagal ditulis
    berarti klien pergi. `HEAD` hanya kepala, tanpa menjalankan feed;
    HTTP/1.0 menerima stream utuh dengan `content-length` sesudah habis.
    Stream tidak pernah dikompresi (`compressible` memberi `false`).
  - **SSE:** `Http.Sse.event = {event, data, id, retry}`, `message`,
    `html`, `lastEventId(req)` dan `events(res, ~count)`. Task pipa di
    dalam `Http.sse` mengubah event jadi byte (`event:`, `id:`, `retry:`
    dalam ms, satu `data:` per baris untuk `\n`, `\r\n` dan `\r`), dan
    `Task.timeout(~keepAlive)` di sekitar `Channel.receive` mengirim
    `: keepalive` (bawaan 15 detik). Header `text/event-stream`,
    `cache-control: no-cache`, `x-accel-buffering: no`. Nama event atau id
    dengan baris baru, id dengan NUL dan `retry` negatif panic, di
    `message`/`html` dan juga saat dikirim (record bisa dibuat langsung).
  - **Multipart:** part adalah `Http.response` (status tidak dikirim), jadi
    `Htmx.Response.retarget` dan yang lain berlaku per part;
    `Http.Multipart.part(res, ~id)` menulis `HX-Part-ID`, `lastPartId(req)`
    membaca `HX-Last-Part-ID`, dan `parts(res, ~count)` mengurai (dengan
    atau tanpa `content-length`). `multipart/mixed; boundary=hex-<24 hex>`
    dari `Crypto.randomBytes`, `content-length` per part, `--boundary--` di
    akhir; header part dengan baris baru panic. `multipart/parallel`
    tidak.
  - **`Http.Response.parts(res, ~count)`:** potongan byte apa adanya,
    keepalive juga; body yang utuh adalah satu part.
  - **Runtime:** server HTTP kini mengabaikan SIGPIPE di `bind`, seperti
    `Net`, klien `Http` dan `Process` sejak lama. Tanpanya, menulis ke
    klien yang sudah menutup koneksi menghentikan seluruh server tanpa
    pesan: dulu jarang (jawaban kecil terkirim sebelum klien pergi),
    dengan stream terjadi tiap kali klien pergi. Tidak ada perubahan lain
    di runtime atau codegen.
  - **Test:** e2e `http_streams_events_and_parts` (snapshot lewat
    `Http.test`: halaman `Htmx.Sse.connect`/`Htmx.Multipart.connect`,
    event dan part, byte di kabel, `Last-Event-ID` dan `HX-Last-Part-ID`,
    keepalive, klien yang pergi dan feed yang berhenti, penerbit yang
    mendapat `Closed`, feed yang panic, semua panic),
    `server_sent_events_over_the_wire` (server sungguhan: kepala sebelum
    event, chunked, `Last-Event-ID`, klien yang pergi, keepalive, pubsub
    3 lalu 1 lalu 0 subscriber, `HEAD`, HTTP/1.0, multipart), dan
    `a_thousand_event_streams` (1000 stream SSE bersamaan, tiga putaran;
    RSS server sesudah tiap putaran 38,8, 40,9 dan 41,8 MB; 8 putaran dicoba sekali dan
    mendatar di sekitar 43,8 MB; `HEX_LEAK_CHECK` bersih); test checker
    `stream_feeds_run_on_a_task` (snapshot error untuk `~feed` yang
    mengubah `let mut`); contoh doc tiap fungsi publik baru lewat `hex test
    -std`.
  - **Verifikasi:** `bench/check.sh --stats-only` tanpa regresi. A/B
    langsung `bench/http` (`--release`, 64 koneksi, 5 detik, lima kali
    bergantian, median; mesin tidak sepi, load 5): plaintext 171.420
    (HEAD) lawan 172.462 req/s, JSON 170.664 lawan 171.948 req/s, di
    dalam derau. `scripts/linux.sh --quick` di arm64 lolos (1016 test,
    dengan `CARGO_BUILD_JOBS=2` dan volume bersama); langkah `docker
    build` macet di `load metadata` Docker Hub, jadi dijalankan dengan
    salinan skrip yang memakai image `hex-linux:arm64` lokal (dibuat
    2026-11-27, sesudah perubahan terakhir Dockerfile). `cargo test
    --workspace` penuh di macOS lolos (1017 test).
  - **Belum:** shutdown memperlakukan stream yang masih terbuka seperti
    request lain: menunggu masa tenggang 10 detik, lalu membatalkannya
    dengan log ERROR "request cancelled". Sesuai spec sekarang, tetapi
    stream bisa saja diakhiri di awal shutdown supaya klien segera
    menyambung ke proses baru; belum diputuskan. SSE lewat HTTP/2
    memakai jalur `Stream` yang sama tetapi tidak diuji lewat jaringan.
- [x] **T214: Server WebSocket** (D135): `Http.WebSocket.upgrade(req,
  handler)` di dalam `Http.serve` (HTTP/1.1; HTTP/2 tidak mendukung
  upgrade), dengan `conn` yang punya `receive` dan `send` untuk teks dan
  byte, `ping` dan `pong` otomatis, `close(code)`, batas ukuran pesan,
  dan pesan fragmen. Tiap koneksi satu `Task`, dan `Channel` untuk
  siaran antar koneksi (pubsub dari T193). Bentuk pesan `hx-ws` (JSON
  `{content, target, swap, select}`) punya pembantu bertipe. Handshake
  lewat `crypto` (SHA-1 dan base64). Test: percakapan echo dengan klien
  uji, `Origin` yang ditolak, pesan besar, dan koneksi yang diputus
  tiba-tiba. Hasilnya diuji dengan Autobahn (subset) di Docker.

  Catatan hasil (2026-11-28):
  - **Sumber:** D135 dan D200, yang ditanyakan lalu diputuskan Damaera
    (2026-11-28), semuanya sesuai usulan: (b) sama-asal bawaan, (f) SHA-1
    di runtime tanpa `Crypto.sha1` publik. Dibaca 2026-11-28: spec stdlib
    §5, `lib/hex/Http.hex` (`Http.stream`/`~feed` dari T213),
    `crates/hex-runtime/src/http/` dan `conns.rs`, `Channel`/`Task`
    (T193), `hx-ws.js` dan `htmx.js` htmx 4.0.2 dari npm (bentuk pesan
    masuk dan keluar, cara `target` dibaca, kode tutup yang membuat htmx
    menyambung lagi), dan RFC 6455.
  - **`Http.WebSocket`** (di `lib/hex/Http.hex`): `message = Text |
    Bytes`, `upgrade(req, handler, ~origins, ~maxMessage)` (101 dengan
    `sec-websocket-accept`; 400 untuk yang bukan handshake, 426 dengan
    `sec-websocket-version: 13` untuk versi lain, 403 untuk `Origin`
    asing; `@onTask(1)`, jadi handler tidak boleh mengubah `let mut`),
    `receive` (`option`), `send` (dibuang sesudah koneksi berakhir, D49),
    `close(~code, ~reason)` (kode dan alasan yang salah panic), dan untuk
    test `request(path, ~origin, ~headers)` serta `talk(res, peer)`
    (klien di memori: dua channel dengan sender di sel `Shared`, yang
    dikosongkan saat satu ujung selesai atau pesan melewati
    `~maxMessage`). Satu penyimpangan kecil dari teks D200: jawaban `101`
    membawa `Body.Upgrade(Http.Body.upgrade)`, bukan
    `Http.WebSocket.session`, karena tipe di `Body` tidak bisa menyebut
    modul yang ditulis lebih bawah di file yang sama (seperti
    `Body.stream`).
  - **Server:** `reply` menulis 101 lewat `wsAccept`, lalu `wsRun`
    menjalankan handler dan task pembaca dengan `Task.both`, di task
    tanpa arena (seperti `readStream` T213). Pembaca mengisi antrean 16
    pesan; sesudah handler selesai, sisa antrean dibaca dan dibuang
    sampai tutup dari klien, supaya pembaca tidak pernah tertahan. Handler
    yang panic tercatat sebagai "websocket panicked" (method, path, panic)
    dan ditutup dengan 1011. Lewat HTTP/1.0 atau HTTP/2 (`upgradable()`
    salah) jawabannya 400 "a WebSocket needs HTTP/1.1".
  - **Runtime** (`hex-runtime/src/http/websocket.rs`, baru): codec frame
    (mask, panjang 7/16/64 bit, bit RSV dan opcode cadangan, kontrol
    pendek dan tidak terfragmen), penyambungan fragmen dengan UTF-8 yang
    dicek per fragmen, kode tutup (yang diterima 1000–1003, 1007–1014,
    3000–4999), gerbang tulis yang sadar task (satu penulis, yang lain
    parkir dan bisa dibatalkan), ping sesudah 30 detik sepi dan putus
    sesudah 60 detik, tutup yang menunggu balasan 5 detik, dan koneksi
    yang digagalkan (1002, 1007, 1009) membaca dan membuang sisa kiriman
    klien sebentar supaya frame tutupnya tidak hilang oleh RST.
    `Stream::upgrade` (hanya `Chunks`, HTTP/1.1) menulis 101, menyalin
    descriptor (`F_DUPFD_CLOEXEC`), mencabut descriptor lama dari reactor
    (`reactor::deregister_source`), dan memindahkan state TLS serta byte
    yang sudah dibaca; `request()` lalu menutup koneksi HTTP tanpa
    menyentuh socket. Shutdown mengirim 1001 ke tiap WebSocket server itu
    (`websocket::Open`). `reason(426)` kini "Upgrade Required".
    `sec-websocket-accept` dengan `ring` (SHA-1) dan base64 `codec`.
  - **`Htmx.Ws`** (di `lib/hex/Htmx.hex`): `script()` (sha384 dari
    `hx-ws.min.js` 4.0.2), `connect(route)` (route `GET`), `send()`,
    `message(page, ~target, ~swap, ~select)` (JSON `{content, target,
    swap, select}` dengan `targetText`, `swapText` dan `Css.alone`), dan
    `read(message)` memberi `{values, headers}`. `Json.t` tidak punya
    pembaca di luar `Json`, jadi `read` memotong objek JSON yang sudah
    dicek `Json.parse` dengan pemindai kecil di `Htmx.hex` (nama dan isi
    header di-decode, nilai dibaca lagi dengan `Json.parse`), tanpa API
    `Json` baru. `html-to-hex` menulis `hx-ws:send` sebagai
    `Htmx.Ws.send()`; `hx-ws:connect` tetap `Attr.custom` seperti
    `hx-sse:connect`.
  - **Test:** e2e `http_websockets` (snapshot: halaman, handshake dengan
    kunci RFC 6455, semua penolakan dan yang diterima, echo dan pesan
    100 KB lewat `talk`, pesan melewati batas, pertukaran `hx-ws`,
    `Htmx.Ws.read`, semua panic), `websockets_over_the_wire` (server
    sungguhan dengan klien uji Rust: echo teks, byte, fragmen dengan ping
    di tengah, pesan 1,5 MB dalam tiga fragmen, tutup dari klien, `Origin`
    asing/sendiri/`~origins`, 400, 426, HTTP/1.0, 1009, 1002, 1007, klien
    yang putus tiba-tiba, ruang obrolan dua klien lewat `Channel`, handler
    yang panic (1011 dan log), tutup 4001, shutdown dengan 1001;
    `HEX_LEAK_CHECK` bersih), `websockets_over_tls` (wss: echo, ping,
    tutup), test checker `websocket_handlers_run_on_a_task` (snapshot
    error untuk handler dan peer yang mengubah `let mut`), unit test codec
    di `websocket.rs`, dan contoh doc tiap fungsi publik baru lewat `hex
    test -std` (10). Test lewat jaringan diulang 15 kali dengan 1, 2 dan
    8 worker tanpa gagal.
  - **Autobahn** (`scripts/autobahn.sh`, baru, dengan
    `scripts/autobahn/echo.hex` dan `fuzzingclient.json`; image
    `crossbario/autobahn-testsuite`): bagian 1–7, 9 dan 10 (12 dan 13
    adalah `permessage-deflate`, yang tidak ditawarkan). `scripts/autobahn.sh
    --linux` (server echo di image `hex-linux:arm64` dengan volume
    bersama, satu jaringan Docker dengan Autobahn): 301 kasus dalam satu
    jalan, 289 OK, 9 NON-STRICT (3.2, 3.3, 4.1.3, 4.1.4, 4.2.3, 4.2.4,
    5.15, 6.4.3, 6.4.4), 3 INFORMATIONAL (7.1.6, 7.13.1, 7.13.2), tidak ada
    yang FAILED. Server di macOS lewat `host.docker.internal` memberi hasil
    yang sama untuk kasus yang sempat jalan, tapi dua kali jalannya
    berhenti di koneksi yang tidak tersambung dari image x86-64 yang
    diemulasi (6.22.22, lalu 6.21.4), sementara server tetap melayani;
    12.000 handshake bersamaan dari klien lokal tidak pernah macet. Karena
    itu `--linux` yang dipakai.
  - **Verifikasi:** `bench/check.sh --stats-only` tanpa regresi. A/B
    langsung `bench/http` (`--release`, 64 koneksi, 5 detik dengan 2
    detik pemanasan, lima kali bergantian, median; HEAD dibangun di
    salinan `git archive` dengan target sendiri, dan dijalankan sesudah
    `cargo test` sesi lain selesai): plaintext 148.449 (HEAD) lawan
    148.501 req/s, JSON 149.990 lawan 148.488 req/s, di dalam derau
    (sebaran tiap sisi sekitar 5%); binary `bench-hex` 58 KB lebih besar,
    karena `reply` kini menyebut jalur WebSocket. `scripts/linux.sh
    --quick` di arm64 lolos (1026 test, dengan `CARGO_BUILD_JOBS=2` dan
    volume bersama). `cargo test --workspace` penuh di macOS lolos (1027
    test); `cargo fmt` dan `cargo clippy --workspace --all-targets`
    bersih.
  - **Belum:** perilaku NON-STRICT di atas (pesan yang sudah diterima
    sebelum frame salah tidak di-echo lagi, karena pembaca di latar
    menggagalkan koneksi lebih dulu; UTF-8 salah dalam satu frame yang
    datang sepotong-sepotong baru ketahuan saat frame utuh), tanpa
    `permessage-deflate`, subprotocol dan WebSocket lewat HTTP/2. Task
    penerus dalam pola siaran tidak berhenti sendiri: handler mengeluarkan
    sender-nya dari daftar saat `receive` memberi `None` (seperti di
    test), dan spec §5 menuliskannya.
  - **Sesudahnya (2026-11-29):** tiap WebSocket ternyata memegang dua
    descriptor (salinan `F_DUPFD_CLOEXEC`), sementara batas koneksi D120
    menghitung satu; kini descriptor itu sendiri diserahkan
    (`Conn::taken`), dan `websockets_over_the_wire` memeriksanya.
    `bench/ws/run.sh` (baru) membandingkan Hex dengan Go, Rust, Node dan
    Bun untuk echo, 10.000 koneksi diam dan siaran ke 1.000 anggota; angka
    dan sebabnya di `docs/bench/m6.md` ("WebSocket"). Hex 8% di bawah Go
    untuk echo, setara untuk siaran, dan memakai sekitar 134 KB per
    koneksi (Go 26, Node 7, Bun 2).
  - **Memori (2026-11-29):** diukur dengan footprint (RSS di macOS tidak
    menghitung halaman terkompres), satu WebSocket diam memakai 186,9 KB;
    kini 56,3 KB (Linux arm64 40,3 KB). Buffer baca 16 KB satu per thread,
    bukan di stack task; tiga task, bukan empat (handler di `Task.isolate`
    langsung di task koneksi); header task di ujung wilayahnya, sehingga
    task yang tidak dalam memegang satu halaman (untuk semua task); dan
    sesi jalan sesudah arena request dibebaskan (`hex_http_later`).
    Instruksi sama dengan sebelumnya (A/B kedua backend dalam ±0,7%),
    echo dan room setara; rinciannya di `docs/bench/m6.md` ("Memori per
    WebSocket"). Go 26, Rust 131, Node 7, Bun 1 KB.
- [x] **T215: Form dan JSON lengkap** (D135, D205, D206, D207):
  - `Http.Request.formData` mengembalikan juga field file dari
    `multipart/form-data`: nama, `filename`, `contentType`, dan
    isinya, dengan batas ukuran dan jumlah (`~maxBytes`), dan body yang
    besar ditulis ke file sementara lewat `Fs`;
  - `Http.Request.jsonAs<'a>(req)` untuk `'a` dengan `@deriving(json)`,
    dengan error yang menunjuk field yang salah, dan `Http.json` yang
    menerima nilai `@deriving(json)`;
  - `Content-Type` yang tidak cocok memberi 415, dan body terlalu besar
    memberi 413;
  - decode form ke record ditunda (D135).

  Test: snapshot error per field, upload satu dan banyak file, file
  melewati batas, dan `hx-encoding="multipart/form-data"` serta
  `json-enc` dari htmx dalam satu halaman contoh.

  Selesai (2026-11-29):
  - **Body multipart dibaca saat diminta (D206):** `parse::head`
    menandai body `multipart/form-data` HTTP/1.1 sebagai `streamed` dan
    tidak memakai batas 1 MB untuknya; `request` di `mod.rs` tidak
    membacanya sebelum handler, dan `Chunks` (HTTP/1.1) serta `Chunks`
    `h2.rs` (stream yang belum berakhir) memberi potongannya lewat
    `Stream::read_body` (`BodyStop::TimedOut`/`Closed`), dengan
    `100 Continue` dikirim saat pertama dibaca, waktu body 30 detik sejak
    itu, dan window HTTP/2 dilepas sebanyak yang dibaca. Sisa yang tidak
    dibaca handler dibaca dan dibuang sampai 1 MB (`Chunks::drain`); lebih
    dari itu, atau klien yang masih menunggu `100 Continue`, menutup
    koneksi. Body lain tetap dibaca lebih dulu sampai 1 MB, dan HTTP/1.0
    juga.
  - **Parser bertahap:** `http/form.rs` ditulis ulang: `Multipart`
    diberi potongan dan memberi `Event` (`Part`, `Data`, `End`, `Done`),
    paling banyak 1000 part dan kepala part 16 KB, nama file tanpa folder
    dari klien, part tanpa nama field dilewati. `hex.rs` membungkusnya
    sebagai pembaca form untuk Hex (`formOpen`, `formNext`, ...), dari
    body di memori (`Http.test`) atau dari koneksi, dan menyimpan file
    sementara serta status penolakan di request.
  - **`Form` (D205):** `Form.file = {name, filename, contentType, size,
    contents}` dengan `contents` opaque; `getFile`, `getAllFiles`,
    `files`, `bytes`, `text`, `saveTo` (menyalin), `makeFile`,
    `appendFile` dan `append`; `has` melihat file juga. `formData(req,
    ~maxBytes=10 MB, ~maxFiles=10)`: file sampai 64 KB di memori, lebih
    besar ditulis selagi datang ke `TMPDIR` (atau `/tmp`) sebagai
    `hex-upload-<32 hex>` lewat `Fs.openPrivate` (`pub(package)`, mode
    runtime baru `PRIVATE`: file baru 0600, gagal kalau sudah ada), dan
    dihapus `Http.serve`/`Http.test` sesudah jawaban ditulis. Field teks
    bersama paling besar 1 MB. `Http.Request.post`, `patch` dan `query`
    menerima `~form` (multipart dengan boundary acak kalau ada file,
    urlencoded kalau tidak). `rawNew` menerima `bytes`.
  - **Error dan status:** varian baru `UnsupportedMediaType(string)`,
    `TooManyFiles(int)` dan `JsonBody(Json.decodeError)`; `formData`
    untuk content-type lain kini `UnsupportedMediaType`, bukan
    `InvalidForm`. Router tanpa `~onError` menjawab penolakan 413/415
    sendiri (dicatat `WARN`), dan `Http.errorStatus(e)` memberi status
    tiap error. `Request.bytes`, `text` dan `json` membaca body multipart
    utuh sampai 1 MB, dan panic untuk yang lebih besar atau yang sudah
    dibaca `formData`.
  - **JSON (D207):** trait `Json.Codec` (`toJson`, `fromJson`) di
    `lib/core/Json.hex`, dengan `impl` untuk `Json.t`; `@deriving(Json)`
    mendaftarkan `impl`-nya di `check/json.rs` (`json_impl_heads`,
    anggotanya fungsi turunan yang sudah ada, jadi codegen tidak
    berubah). `Http.Request.jsonAs(req, ~maxBytes=1 MB)` untuk
    `application/json` dan `application/*+json`; `Http.json` menerima
    `Json.Codec` apa pun.
  - **htmx:** htmx 4.0.2 tidak punya `json-enc`; halaman contoh menulis
    JSON di `htmx:before:request` (di `htmx:config:request` body masih
    akan diubah htmx menjadi `URLSearchParams`). Halaman yang sama
    (`hx-encoding="multipart/form-data"` dan form JSON) dicoba di browser
    dengan htmx 4.0.2 dari CDN: upload dua file dan JSON, juga error per
    field (`expected bool at $.rush`).
  - **Test:** e2e `forms_and_json_in_http_test` (snapshot: error per
    field, `Http.json` dari tipe turunan, upload satu dan banyak file
    lewat `~form` di folder memori dengan file sementara yang ada selama
    handler dan hilang sesudahnya, `~maxFiles`, `~maxBytes`, 413/415 dan
    log tanpa `~onError`), `forms_and_json_over_the_wire` (halaman contoh
    di snapshot; upload 3 MB sesudah `100 Continue`, tiga file chunked,
    `saveTo`, batas, 415, form rusak, `bytes` di atas 1 MB, body yang
    tidak dibaca dan koneksi berikutnya, JSON dengan error per field;
    `TMPDIR` kosong di akhir), `forms_are_read_as_the_handler_asks`
    (HTTP/2), unit test parser di `form.rs` (potongan 1 sampai 1000 byte),
    `private_files_are_new_and_their_owners_only`, dan contoh doc tiap
    fungsi baru. `html_pages_stream_and_forms_read` dan
    `html_and_forms_in_http_test` mengikuti 415.
  - **Verifikasi:** `cargo test --workspace` penuh di macOS: 1272 lolos dan
    3 gagal, lalu diperbaiki atau diulang: daftar konstruktor `httpError`
    di `resolve.rs` (`MOVED_ERRORS`) ditambah tiga varian baru, dan
    `fetch_over_https` (server "never listened" dalam 30 detik, di kedua
    mode, saat load average sekitar 30 dari sesi lain) lolos sendiri di
    debug dan `HEX_E2E_RELEASE`, lalu seluruh e2e diulang: 224 lolos.
    `hex test -std`: 1049 contoh lolos. `cargo fmt` dan `cargo clippy
    --workspace --all-targets` bersih. `bench/check.sh --stats-only` tanpa
    regresi. A/B langsung `bench/http` (`--release`, 64 koneksi, 5 detik
    dengan 2 detik pemanasan, bergantian, median; HEAD dibangun dari
    `git archive` dengan target sendiri), di mesin yang sibuk (load average
    sekitar 35): JSON 84.933 (HEAD) lawan 84.650 req/s dalam lima putaran;
    plaintext 104.175 lawan 85.114 dalam lima putaran, lalu 70.860 lawan
    75.679 dalam delapan putaran dengan urutan dibalik; sebaran tiap sisi
    40.000–112.000, jadi tidak ada beda yang terukur. Di jalur itu yang
    bertambah hanya pemeriksaan `content-type` di `parse::head`, `drain`
    tanpa body tertunda, dan satu panggilan `temps` per request.
    `scripts/linux.sh --quick` di arm64 lolos (1050 test, `CARGO_BUILD_JOBS=2`,
    volume bersama); `docker build` macet di `load metadata` (Docker Hub),
    jadi dijalankan salinan skrip dengan image lokal `hex-linux:arm64`
    (2026-11-28, lebih baru dari `linux.Dockerfile`), seperti T213. Program
    `Http.test` contoh (`--release`, LLVM) memberi keluaran yang sama dengan
    Cranelift.
  - **Belum:** form ke record (D135), `Http.fetch` dengan form berisi
    file, multipart lewat HTTP/1.0, dan `Htmx` tanpa atribut bertipe
    untuk `hx-encoding` (dipakai `Attr.custom`).
- [x] **T216: File statis dan `Mime`** (D135, D222–D224): `Http.static(dir, ~prefix,
  ~cacheControl)` dengan `ETag` dan `If-None-Match`, `Last-Modified`,
  `Range` untuk satu rentang, `Content-Type` dari modul `Mime`
  (`Mime.fromPath` dan `Mime.extension`, tabel kecil bawaan), brotli
  atau gzip yang sudah dikompres lebih dulu (T159), dan penolakan
  `..` serta symlink keluar. Tidak melayani salinan `htmx.js` bawaan
  (dibatalkan D191). Test: snapshot header, rentang, 304, dan path berbahaya.

  Dikerjakan (2026-11-29; D222–D224 diputuskan Damaera, semua usulan):
  - **`Http.static(r, dir, ~prefix="/", ~cacheControl="no-cache")`**
    (`lib/hex/Http.hex`): dicoba sebelum route untuk `GET`/`HEAD`
    (`router.statics`, field baru) dan jatuh ke route kalau berkas
    tidak ada, jadi `~prefix="/"` dan route `/:name` jalan bersama
    (catatan DOC7 di bawah); beberapa folder menurut urutan, prefix
    sama atau tanpa `/` panic. ETag kuat `"<ukuran hex>-<mtime ms
    hex>"` (+`-br`/`-gz`), `Last-Modified`, `If-None-Match` (lemah,
    daftar, `*`) lalu `If-Modified-Since`, satu `Range` (`a-b`, `a-`,
    `-n`; 206, 416 dengan `Content-Range: bytes */n`; banyak rentang,
    unit lain dan header rusak: 200 penuh), `If-Range` (tag kuat atau
    tanggal), `Accept-Ranges`. `index.html` untuk folder tanpa
    pengalihan. Segmen berawal titik, kosong, atau berisi `/`, `\`,
    NUL, U+FFFD, dan berkas yang `realPath`-nya di luar `realPath(dir)`
    (symlink, loop) ditolak: tanpa 403, request jalan ke route (404).
    Varian `.br`/`.gz` selama tidak lebih tua dari berkas aslinya,
    menurut bobot `Accept-Encoding` (`encodingWeights`, dipecah dari
    `wantedEncoding`), dan `Vary: Accept-Encoding` untuk berkas yang
    punya varian. `compressible` menolak 206.
  - **Berkas besar:** sampai 1 MB dibaca utuh; di atasnya, dan setiap
    `HEAD`, lewat `Http.stream` dari `Fs.openFile` + `File.seek`/`read`
    64 KB. Agar panjangnya diketahui, runtime kini memakai
    `content-length` yang diberikan handler pada stream (HTTP/1.1:
    tanpa chunk, dan koneksi ditutup kalau isinya lain panjang; HTTP/2:
    header-nya dikirim), dan `HEAD` ke stream membawa panjang itu.
    `reason` menambah 206 dan 416.
  - **`Fs`:** `Fs.stat` (ukuran, mtime ms, folder atau bukan) dan
    `Fs.realPath`, `pub(package)` (D223 (b)), dua fungsi Rust di
    `dir.rs` (`fs_stat`, `fs_real_path`); di `Fs.withMemory` mtime 0
    dan tanpa symlink.
  - **`Mime`** (`lib/hex/Mime.hex`, terdaftar di `stdlib.rs` dan
    `resolve.rs`): `fromPath` dan `extension` memberi `option<string>`,
    tabel 38 baris; `Http.static` menambah `charset=utf-8` untuk teks,
    JSON dan XML.
  - **Test:** e2e `static_files_in_http_test` (snapshot: header, 304
    dari tag dan tanggal, tiap bentuk `Range`, `If-Range`, pilihan
    varian, folder, 15 path berbahaya, prefix, berkas 1,5 MB, panic,
    `Mime`), `static_files_over_the_wire` (disk, `~compress=true`:
    tanggal dari mtime, varian lama tidak dikirim, symlink keluar,
    folder keluar dan loop tidak dilayani, berkas 3 MB dengan panjang
    diketahui dan permintaan berikutnya di koneksi yang sama, rentang
    di tengah, `HEAD`), doc example `Http.static`, `Mime.fromPath`,
    `Mime.extension`.
  - **Belum:** `Http.Request.head` untuk `Http.test` (T237; `HEAD`
    hanya diuji lewat soket), `multipart/byteranges`, daftar isi folder,
    dan `Cache-Control` per berkas.

  Catatan dari situs dokumentasi (DOC7, 2026-11-29): route string
  menang atas route bertipe, jadi route `/:name` untuk file statis
  menjawab `/overview` dengan 404 sebelum route bertipe dicoba. Paket
  `docs/site/` mengakalinya dengan satu route per file. `Http.static`
  dengan `~prefix="/"` perlu meneruskan ke route lain kalau file-nya
  tidak ada, dan itu perlu test.
- [x] **T237: `Http.Request.put` dan `head`** (D176): pembuat request
  untuk `Http.test` seperti `Http.Request.get`, `post`, `patch` dan
  `delete`, supaya route `PUT` dan jawaban `HEAD` bisa dicoba. Test:
  `Http.test` untuk route bertipe `@Http.Route.put`, route string `PUT`,
  dan `HEAD` yang menjawab dengan route `GET` tanpa body; contoh doc.

  Dikerjakan (2026-11-29, D235 (h)): route string `Http.put` belum ada,
  jadi ditambahkan bersama `Http.Request.put(target, ~body, ~form,
  ~headers)` dan `Http.Request.head(target, ~headers)`; `Http.test`
  memberi jawaban `HEAD` dengan status dan header route `GET` dan body
  kosong, seperti server. `Http.Request.options` (D236 (d)) ditambahkan
  di T217. Test: e2e `put_and_head_in_http_test` (snapshot: route
  bertipe `PUT` dengan body dan form, route string `PUT`, `HEAD` ke route
  bertipe, route string, berkas `Http.static` dengan `content-length`,
  405 dan 404, `Http.put` dua kali panic) dan contoh doc `Http.put`,
  `Request.put`, `Request.head`.
- [x] **T217: Middleware dasar** (D135): `Middleware.recover` (panic di
  handler menjadi 500 tanpa mematikan server, dan tercatat di `Log`),
  `requestId`, `cors`, `csrf` (token dalam cookie dari T212, dicek di
  `POST`, `PUT`, `PATCH` dan `DELETE`, dan `Origin` harus cocok), dan `rateLimit` (per kunci, di memori).
  Kalau header CSP ditambah di sini, ekstensi `hx-csp` (nonce, dan
  `hx-live` tanpa `unsafe-eval`) ditinjau bersamanya (D193 (c)).
  Test: `Http.test` per middleware, urutan beberapa middleware, dan
  CSRF yang menolak form tanpa token.

  Catatan dari situs dokumentasi (D213, diputuskan Damaera 2026-11-29):
  `Http.notFound(r, handler)`, jawaban untuk request yang tidak cocok
  dengan route mana pun, lewat middleware seperti route lain, dan
  `~notFound="404.html"` di `Http.prerender` yang menulis jawaban itu.
  Belum punya nomor tugas: ditambahkan di fase ini, di sini atau sebagai
  tugas sendiri, dengan stdlib §5 ditulis di tugas yang sama.

  Dikerjakan (2026-11-29, D235–D239; `Http.notFound` di tugas ini):
  - **Bentuk (D235):** `logger`, `recover` dan `requestId` adalah nilai
    middleware; `cors`, `csrf` dan `rateLimit` fungsi yang memberinya.
    `request` mendapat field tersembunyi `locals`; handler membaca
    `Http.Request.id(req)` (`option`) dan `Http.Request.csrfToken(req)`
    (panic tanpa `csrf`). `recover` menjalankan sisanya di
    `Task.isolate`, jadi middleware di luarnya melihat 500 itu; `logger`
    dan `recover` mencatat `id` kalau `requestId` lebih luar. Static
    sudah di dalam `route`, jadi ikut dibungkus middleware; tidak ada
    header CSP, jadi `hx-csp` (D193 (c)) tidak ditinjau.
  - **`cors` (D236):** `~origins` wajib (`["*"]` untuk semua), preflight
    dijawab 204 di middleware, header yang diminta dipantulkan kalau
    `~headers` kosong, `Vary` digabung dengan yang sudah ada.
  - **`csrf` (D237):** signed double-submit cookie (`csrf`, HttpOnly,
    Lax), token di-mask tiap panggilan (64 byte base64url, 86
    karakter), `Origin` sama-asal atau `~origins` (`null` ditolak),
    token dari header atau field urlencoded; multipart lewat header;
    403 dengan `WARN csrf refused` dan alasannya.
  - **`rateLimit` (D238):** `~key` wajib, jendela tetap sejak middleware
    dibuat, `ratelimit-*` dan 429 dengan `retry-after`, 100.000 kunci
    per jendela lalu 429.
  - **`notFound` (D239):** `Http.notFound(r, handler)` di router
    (field `notFound`), lewat middleware dan `~onError`; `Http.prerender(...,
    ~notFound="404.html")` meminta `GET /404.html` ke router tanpa route
    dan static; varian baru `prerenderError.NotFoundStatus`.
  - **Test:** e2e `middleware_in_http_test` (snapshot: `recover` di dua
    urutan dan tanpa, `requestId` dengan id yang diterima dan ditolak,
    urutan tiga middleware, `cors` biasa/preflight/asal lain/`*`/
    credentials/panic, `csrf` lewat form, header, token kedua, token
    diubah, tanpa cookie, kunci lain, tiap method, `QUERY`, asal
    sendiri/terdaftar/lain/`null`, multipart dengan dan tanpa header,
    nama cookie, `rateLimit` dengan header dan jendela berikutnya,
    `notFound` sesudah static, `HEAD`, `POST`, 405, `~onError`, redirect,
    panic, dan `prerender ~notFound` dengan semua error-nya);
    `middleware_over_the_wire` (server sungguhan: upload multipart 300 KB
    lewat `csrf` di task `Task.isolate` milik `recover`, panic lalu
    request berikutnya di koneksi yang sama, 300 kunci `rateLimit` dua
    putaran dengan hitungan yang bertahan, preflight, `notFound`, cek
    leak); contoh doc tiap fungsi baru.
  - **Verifikasi:** `cargo test --workspace` penuh di macOS: 1099 lolos (e2e
    248), sesudah snapshot hover `Http.Middleware` di `hex-types` (`ide`)
    mengikuti doc barunya; `hex test -std`: contoh doc `Http` lolos; tiga
    test e2e baru juga dengan `HEX_E2E_RELEASE` (LLVM). `cargo fmt` dan
    `cargo clippy --workspace --all-targets` bersih. Runtime dan codegen
    tidak tersentuh (hanya `lib/hex/Http.hex`), jadi `bench/check.sh
    --stats-only`, A/B HTTP dan cek Linux tidak dijalankan;
    `each_request_allocates_in_an_arena` lolos dengan field `locals` baru.
  - **Belum:** alamat klien (`Http.Request.remoteAddress`) sebagai kunci
    bawaan `rateLimit`, token CSRF di form multipart tanpa JavaScript,
    header CSP dan `hx-csp`, dan `Http.Request.method`/`path` publik
    (handler `notFound` belum bisa membaca path-nya).
- [x] **T233: Server tanpa encoder kalau `~compress` bawaan** (D160
  opsi b): compiler mengkhususkan `Http.serve` saat `~compress`
  dibiarkan pada nilai bawaannya (argumen bawaan yang konstan), jadi
  jalur kompresi tidak tercapai dan linker membuang encoder brotli dan
  deflate. Sintaks spec tidak berubah. Test: ukuran binary server kecil
  `--release` kembali ke sekitar angka sebelum T159 (2,58 MB di macOS
  arm64), dan server dengan `~compress=true` tetap mengompres.

  Dikerjakan (2026-12-01, D266): bukan khusus `Http.serve` tetapi aturan
  umum di lowering: panggilan langsung yang membiarkan parameter berlabel
  `: bool=true|false` kosong memakai instance yang tidak punya parameter
  itu (`Lowerer::instance_omitting`; nama `Http.serve<...>[compress]`),
  dan di badannya namanya adalah literalnya, dihitung di tiap pemakaian
  (`Builder::lazy`, jadi closure `respond` tidak menangkapnya). LLVM
  membuang cabang kompresi dan linker membuang encoder. Lima belas
  parameter di stdlib seperti itu (lihat D266); `~compress=false` yang
  ditulis tidak ikut. Server satu route, `--release`, macOS arm64:
  4.092.168 → 2.881.976 byte; dengan `~compress=true` 4.091.848 (sama);
  tidak ada simbol `brotli`, `miniz` atau `flate` di yang pertama. Angka
  2,58 MB tidak tercapai lagi: sisa 0,3 MB-nya bukan encoder (D266).
  Test: e2e `http_serve_without_compress_is_plain` (tanpa argumen,
  `~compress=false` dan `true`: yang pertama dan kedua tidak mengompres,
  yang ketiga ya) dan `a_server_without_compress_has_no_encoders`
  (build `--release` dengan LLVM: binary tanpa `~compress` lebih kecil
  dari yang dengan `~compress=true` paling sedikit 800 KB; di runtime
  debug selisihnya 2,9 MB). `bench/check.sh --stats-only` tidak
  berubah. A/B HTTP tidak dijalankan: jalur request hanya kehilangan satu
  cabang.
- [x] **T234: `Http.fetch` membuka gzip, deflate dan brotli** (D160):
  seperti fetch di JS (undici), `Http.fetch` mengirim `accept-encoding:
  gzip, deflate, br` kalau pemanggil tidak menulisnya, dan membuka body
  sesuai `content-encoding` (juga saat distream), memakai `Compress`.
  Body yang rusak adalah error `fetch`. Test: server lokal yang menjawab
  dengan setiap pengodean, `accept-encoding` milik pemanggil yang
  dihormati, dan body rusak.

  Dikerjakan (2026-12-01, rincian di D265): runtime menambah
  `accept-encoding: gzip, deflate, br` di HTTP/1.1 dan HTTP/2 kalau
  pemanggil tidak menulisnya (`ACCEPT_ENCODING` di `client.rs`; tidak
  masuk `sent` milik `Http.withMock`), dan `Http.fetch` membuka body
  jawaban akhir dengan `Compress` (`opened` di `Http.hex`; hanya kalau
  pemanggil tidak menulis `accept-encoding`; header jawaban tetap).
  Test: e2e `fetch_opens_gzip_deflate_and_brotli` (gzip, `x-gzip`,
  deflate zlib dan mentah, brotli, dua pengodean, `identity`, `zstd`
  yang tidak dibuka, body kosong, body rusak dan terpotong, header
  pemanggil, `HEAD`) dan tes runtime `requests_are_written_with_their_
  length`. Tidak ada body stream di sisi klien (`fetch` memberi
  `Body.Full`), jadi "juga saat distream" belum punya apa-apa untuk
  diuji. Program yang memakai `fetch` membawa dekompresor (+0,30 MB).
- [x] **T218: Contoh `examples/m6/htmx`** (D133–D135): halaman dengan
  pencarian (`hx-preload`), aliran SSE untuk progres, obrolan lewat
  WebSocket (`hx-ws`), upload dengan form multipart, login dengan cookie
  bertanda tangan dan CSRF, dan file statis. Semua dijalankan dengan
  kedua backend dan diuji dengan `Http.test`, dan e2e HTTP lokal untuk
  SSE dan WebSocket.
  - **Isi:** paket `examples/m6/htmx` (README di `examples/m6/`): route
    bertipe, login dengan form biasa (`303`, cookie `session` bertanda
    tangan), `Http.Middleware.logger`/`requestId`/`recover`/`csrf`
    (token di field `_csrf`, dan di header `x-csrf-token` lewat
    `Htmx.inherited(Htmx.headers(...))` di `body` untuk htmx),
    `Http.static("public", ~prefix="/assets")`, `Http.notFound`;
    pencarian dengan `Htmx.Preload.on(~event=Mouseover)`; upload
    multipart (`formData(~maxBytes=1 MB, ~maxFiles=1)`) yang menjawab
    dengan `Htmx.Sse.connect` ke progres sepuluh langkah (`Http.sse`,
    id tiap langkah, lanjut dari `Last-Event-ID`, ditutup event `done`);
    obrolan `Http.WebSocket.upgrade` dengan hub di `Shared` (channel per
    halaman, `trySend` supaya halaman lambat tidak menahan yang lain,
    sepuluh pesan terakhir untuk halaman baru), pesan dibaca
    `Htmx.Ws.read` ke record `@deriving(Json)` dan dikirim sebagai
    `Htmx.Ws.message`.
  - **Test:** `hex test` di folder contoh (8 test: login dan CSRF,
    static dan 404, pencarian, upload dan SSE, obrolan dengan dua
    `Http.WebSocket.talk` bersarang, log dengan id, dan langkah serta
    store); e2e `m6_htmx_example`: salinan contoh di-build dengan kedua
    backend (Cranelift, dan LLVM lewat
    `every_test_passes_with_release_builds`), server sungguhan dengan
    `HEX_LEAK_CHECK`, semua bagian lewat HTTP mentah, SSE sampai `done`
    dan lagi dengan `last-event-id: 9`, dua klien WebSocket bertopeng
    (401 tanpa sesi, 403 dari origin lain), lalu `hex test`.
  - **Perbaikan kecil:** B14 (`logger` dan id, lihat di bawah); contoh
    doc `Http.href` (`hex ignore`) menulis `Search({q: None})`, yang
    ditolak checker, sekarang `Search({q: ?None})`; `Served` di
    `e2e.rs` membaca stdout dan stderr server di thread selama server
    jalan: baris log yang lebih panjang (dengan id) memenuhi pipe 64 KB
    di `middleware_over_the_wire` (600 request), dan server menunggu
    pipe itu sampai timeout baca 60 detik.
  - **D260** (`Search({})` dibaca sebagai `unit`), diputuskan sesuai
    usulan: checker menyarankan `{q: ?None}` di tempat record yang semua
    field-nya opsional, dan menyebut field yang wajib untuk record lain
    (`empty_record_help`, snapshot `an_empty_block_is_no_record`);
    reference §7 mendapat satu kalimat. `cargo test -p hex-types` hijau.
  - **Cek:** `cargo fmt`, `cargo clippy --workspace --all-targets` bersih;
    `cargo test --workspace` hijau (1115 test, 2026-12-01, macOS),
    termasuk `m6_htmx_example` dengan kedua backend; e2e itu juga
    dijalankan sendiri dengan `HEX_E2E_RELEASE=1`. Dicoba di browser
    (htmx 4.0.2 dari jsDelivr): login, pencarian dengan preload (satu
    request `/notes/4` untuk hover lalu klik), obrolan, dan upload
    dengan progres SSE sampai `done` tanpa sambung ulang. Runtime dan
    codegen tidak tersentuh (stdlib Hex, test, dokumen), jadi `bench/check.sh
    --stats-only` dan cek Linux tidak dijalankan. Tidak dites: Linux,
    TLS/HTTP/2 untuk contoh ini, upload di atas 64 KB lewat browser
    (file sementara diuji di T215).

- [x] **T232: Komponen bergaya Elm lewat htmx** (D149), sesudah T172,
  T210, T211, T244, T245 dan T212:
  - **Dua percobaan dulu,** sebelum kode lain: state `hx-live` bertahan
    saat elemennya di-morph oleh jawaban server; dan bentuk fungsi
    generik komponen dengan `toJson` dan `fromJson` milik `model` dan
    `msg`. Kalau salah satunya tidak jalan, berhenti dan tanya.
  - `init`, `update` dan `view` ditulis pengguna; `on(msg)` menjadi
    atribut htmx; jawaban ditukar dengan swap morph.
  - `model` ikut di halaman, bertanda tangan HMAC dengan kunci T212;
    nilai yang diubah ditolak dengan 400.
  - Interaksi diantre per komponen (`hx-sync`).
  - State client lewat `Htmx.Live` (T211, T244, T245), terpisah lewat tipe.
  - Spec stdlib §5 ditulis di tugas ini, sesudah percobaannya lolos.

  Test: `Http.test` untuk satu putaran `msg`, `model` yang dirusak,
  dua `msg` berurutan, komponen di dalam komponen, dan satu halaman
  contoh di `examples/m6/htmx` (T218).

  Selesai 2026-12-01. Percobaan: state `hx-live` hilang saat di-morph
  (htmx 4 menyalin semua atribut jawaban), kecuali atribut yang diawali
  `morphIgnore`; fungsi generik jalan lewat `Json.Codec` (D207). Juga
  ditemukan: htmx 4 mengumpulkan isi permintaan sebelum antrean
  `hx-sync`, jadi klik yang diantre membawa `model` lama. Keputusan
  D270–D273 (Damaera, 2026-12-01), dan D172 butir 5 menjadi (b).
  `Htmx.Component` (`make`, `name`, `render`, `mount`, `config`) dan
  `Htmx.Live.var` dengan state `Var(name)` (`data-live-*`) di
  `lib/hex/Htmx.hex`; `model` di `data-model` akar, bertanda tangan
  untuk konteks `component/<name>`; `on(msg)` adalah `hx-post` ke
  `/_component/<name>/<msg>`; akar memasang target, `innerMorph`,
  `hx-sync` `queue all`, `hx-morph-skip` dan satu
  `hx-on:htmx:before:request` tetap yang memasukkan `model` saat
  permintaan berangkat. Contoh: `examples/m6/htmx/src/poll.hex`
  (halaman `/poll`, penghitung di dalam polling), empat test
  `Http.test` baru, dan e2e `m6_htmx_example` memberi satu suara dan
  menolak `model` yang dirusak. Dicek di browser (htmx 4.0.2 dari
  jsDelivr): tiga klik cepat menghitung tiga, bantuan yang dibuka tetap
  terbuka sesudah suara, dan penghitung di dalam tetap sesudah polling
  dijawab. Runtime dan codegen tidak tersentuh, jadi `bench/check.sh
  --stats-only` dan cek Linux tidak dijalankan. Tidak dites: Linux,
  LLVM untuk contoh ini (hanya lewat e2e rilis bila dijalankan), dan
  `msg` dari isi form (hanya klik dengan `msg` yang diketahui saat
  render).

### F4b. CSS bertipe untuk halaman `Html` (D274)

Ditambahkan 2026-12-01 atas keputusan Damaera (D274 (h): M6, sesudah
F4). `Html.Css` untuk halaman yang digambar browser; style `Ui` (M8,
T303) tetap terpisah, tetapi memakai ulang tipe nilainya.

- [x] **T257: `Html.Css`** (D274), di `lib/hex/Html.hex`:
  - **Cek dulu, sebelum kode lain:** record dengan sekitar 80 field
    opsional: ukuran nilainya, waktu compile program yang menulis
    beberapa ratus record seperti itu (B5, D241), dan pesan error untuk
    field yang salah eja (harus menyebut nama field yang mirip). Kalau
    salah satunya buruk, berhenti dan tanya.
  - `Html.Css.t` sebagai record dengan field opsional, ditulis
    `{display: Display.Flex, padding: Px(8)}`; `Html.Css.empty` untuk CSS kosong
    (D260).
  - `Html.css(t)` menulis `style="..."` (D275: `Attr` tidak bisa
    memakai `Html`); `Html.Css.rule(selector, t)` dengan selector
    `Html.Css.Selector.t`, yang pindah dari `Htmx.Css` (D194, D195);
    `Htmx.Css` menjadi `include Html.Css.Selector` (D275), dan
    `Html.Css.sheet(rules)` sebagai tag `style` atau teks file `.css`
    yang dilayani route.
  - Nilai bertipe: tipe tertutup untuk properti yang nilainya tertutup,
    satu submodul per tipe (`Display.Flex`, `Align.Center`; D276),
    panjang (`Px`, `Rem`, `Em`, `Percent`, `Vw`, `Vh`, `Zero`, `Auto`),
    warna (`Hex` yang diperiksa, `Rgb`, `Rgba`, `Var`), dan
    `Html.Css.unsafe(name, value)` yang menyaring `;`, `}` dan `<`.
  - Sekitar 80 properti yang paling sering; pseudo-class dan media query
    di luar v1 (D274 (e1)).
  - Fungsi pendek untuk selector di `Htmx.Css` (D274, tambahan (a)),
    disambung dengan `->`, supaya `.show-active li.done` tidak perlu
    ditulis sebagai pohon constructor: `dot`, `hash`, `attr`, `attrIs`,
    `with`, `descendant`, `child`, `or` (D277).
  - Spec stdlib §5 ditulis di tugas ini.

  Test: snapshot CSS untuk inline dan stylesheet, nilai yang ditolak,
  `unsafe` yang disaring, pesan error field salah eja, dan contoh
  `examples/m6/htmx` yang memakai satu aturan antar elemen (hx-live).

  Selesai 2026-12-01. Cek awal: record 80 field sekitar 0,7 KB per nilai;
  compile linear (compiler release, 300 literal: 0,33 s Cranelift, 2,57 s
  LLVM; 1000 literal: 0,86 s dan 8,88 s); field salah eja mendapat "did
  you mean". Siklus modul dan constructor yang harus unik memberi D275
  (`Html.Css.Selector`, `Htmx.Css` meng-`include`-nya, `Html.css`), D276
  (submodul per tipe tertutup) dan D277 (fungsi pendek selector). 85
  properti. `type_path` di `resolve.rs` kini menulis semua modul
  bersarang (`Html.Css.Selector.t`, dulu `Html.Selector.t`). Test:
  `html_css_inline_and_sheets` (e2e, kedua backend), `html_css_is_typed`
  (hex-types), `m6_htmx_example` kedua backend, `cargo test` penuh
  (`fetch_like_whatwg` gagal sekali di suite penuh, lolos sendiri).
  Runtime dan codegen tidak tersentuh, jadi tanpa bench dan cek Linux.
  Tidak dites: Linux; browser sungguhan untuk aturan hx-live (hanya teks
  halaman); pesan error masih menyebut `t`, bukan `Html.Css.t` (D275,
  dicatat saja).

### F5. Tata letak data: array record datar (D132)

Terbawa dari M5 (T202, D132) dan masuk M6 atas keputusan Damaera
(2026-11-20). Nomor fase F5 dulu milik build wasm, yang dibatalkan
D133. Fase ini menyentuh codegen dan runtime secara luas, jadi tidak
dikerjakan sejajar dengan tugas lain yang menyentuh `hex-runtime` atau
`hex-codegen`, dan ditutup dengan cek akhir fase (suite benchmark penuh
di mesin yang tenang, Linux penuh di arm64 dan x86-64).

- [x] **T229: Benchmark array record** (D132): belum ada benchmark di
  suite yang menyimpan record di array, jadi hasil T230 tidak akan
  terlihat. Program Hex dengan pembandingnya di Rust (`Vec<struct>`)
  dan Go (`[]struct`): membangun array record, membaca satu field dari
  semua elemen, mengubah satu field di tempat, `map` dan `filter`,
  mengurutkan menurut satu field, dan array record yang berisi string.
  Dicatat: waktu, instruksi, dan `HEX_STATS` (alokasi dan byte per
  elemen). Masuk suite dan penjaganya (`bench/check.sh`), dengan
  baseline di tiga platform. Tidak mengubah compiler atau runtime.

  Selesai (2026-12-01): `bench/records` (Hex, Rust `Vec<struct>`, Go
  `[]struct`), satu program dengan enam bagian, checksum sama di ketiga
  bahasa. Suite mencatat `records.<bagian>.{hex,rust,go}.ms` dan
  `HEX_STATS` per bagian (100.000 record, dua putaran, juga di
  `--stats-only`), lalu alokasi dan byte per record di ringkasannya;
  `bench/records/run.sh` menambah instruksi dan memori puncak untuk A/B.
  Baseline: macOS arm64 penuh dan stats (baris lama tidak berubah; baris
  waktu records ditambahkan dari satu run bagian itu saja), Linux arm64
  dan x86-64 stats. Angka (Hex/Go, waktu): build 1,7, read 2,0, update
  8,6, `map`+`filter` 5,3, sort 2,6, string 8,3; record 64 byte per elemen
  (datar 32). Tabel lengkapnya di D280.
- [x] **T230: Array record datar** (D132, overview "Data layout"),
  sesudah T229:
  - **Keputusan dulu,** seperti T201 dan T202: tata letaknya ditulis
    sebagai keputusan dengan angka T229, dan ditanyakan sebelum kode.
    Yang harus dijawab di sana: keterangan per elemen (field mana yang
    dihitung) sebagai ganti satu flag; record mana yang layak datar
    (ukuran, field `mut`, record generik, record di dalam record);
    apa yang terjadi saat satu elemen dibaca sebagai nilai (objek baru,
    kecuali hanya field-nya yang dibaca); dan apakah `array<option<T>>`
    serta tuple ikut.
  - **Yang ikut berubah:** semua fungsi array di runtime, salinan
    keluar arena, `Shared`, `hex-ffi`, codec JSON dan SQL, pola
    `[x, ...rest]`, dan copy-on-write per elemen.
  - **Boleh berhenti.** Kalau angka T229 atau percobaan pertama
    menunjukkan hasilnya kecil dibanding perubahan itu, tugas ini
    berhenti di keputusannya dan kalimat di overview diganti.

  Test: semua test array yang ada tetap lolos tanpa diubah; test baru
  untuk elemen yang dibaca sebagai nilai lalu disimpan, array di dalam
  `Shared` dan arena, dan `hex-ffi`. `bench/check.sh --stats-only`, A/B
  pada benchmark T229 dan binary trees, dan Linux arm64 `--quick`.

  Berhenti di keputusan (D280, Damaera, 2026-12-01), tanpa kode. Angka
  T229 (instruksi per record; Hex, Go): build 360, 148; read 11, 7,9;
  update 148, 17; `map`+`filter` 479, 55; sort 4.390, 711. Record datar
  yang ditiru dengan `array<int>` tidak menolong read (11 → 16) dan
  sort, dan update (148 → 78) sebagian besar biaya tulis dan
  `inc`/`dec`; jadi yang dikejar adalah biaya per akses: T248, T258,
  T259. Kalimat overview "Data layout" diganti. Benchmark tetap di
  suite.

### F5b. Performa, dari pengukuran mikro (2026-11-28)

Ditambahkan 2026-11-28 atas permintaan Damaera, dari survei sekitar 95
program ukur kecil terhadap Go dan Node (sebagian Rust). Sumber dan
hasil mentahnya ada di `bench/micro/` (lihat README di sana).

- **Cara ukur:** instruksi (`/usr/bin/time -l`, terkecil dari dua run)
  dan hitungan `HEX_STATS`, compiler a995cab, `--release`, macOS arm64,
  di mesin yang sibuk; rasio sudah dikurangi biaya hello world tiap
  bahasa. Linux, HTTP ujung ke ujung dan database tidak diukur.
- **Kepastian:** biaya per operasi terukur. Sebabnya dibaca dari kode
  dan disassembly, belum diuji A/B. Setiap "perkiraan" di bawah adalah
  taksiran; tugasnya dimulai dengan A/B kecil yang membuktikannya.
- **Yang sudah baik (0,7–1,5x Go), jadi tidak dikejar:** loop integer
  dan float (cek overflow 18%), variant dan pattern matching, generik,
  `sort`, membaca array, interpolasi dan `join`, `Map` berkunci string.
- **Urutan usulan:** T248 sebelum T230, karena menyentuh kode array yang
  sama dan lebih murah; T249 sebelum T253, karena `Map` paling banyak
  mendapat untung darinya; T250 sebelum T251.
- Setiap tugas: A/B instruksi pada program `bench/micro` yang disebut,
  `bench/check.sh --stats-only`, dan Linux arm64 `--quick`; suite
  benchmark penuh di akhir fase.

- [x] **T248: Tulis ke array dan `push` tanpa panggilan runtime.**
  - **Terukur:** `xs[i] = v` 55 instruksi (baca 3,5), `push` 85,
    `ps[i].y = v` 106, `g[y][x] = v` 159. `arr/index` 2,8x Go,
    `arr/grid` 8,9x, `cow/arrRec` 8,8x, `cow/closure` 13x, `arr/concat`
    13x, `arr/slice` 7,6x, `arr/chain` 3,0x.
  - **Sebab:** `make_array_unique` (`lower/arrays.rs`) mengeluarkan
    `hex_array_is_unique` sebagai panggilan runtime; backend LLVM hanya
    meng-inline `hex_is_unique`. Panggilan itu lalu mencari task yang
    berjalan untuk tanda arena. `push` menambah `hex_array_push_slot`.
    `Array.slice`, `concat`, `map` dan `filter` di `lib/core/Array.hex`
    adalah loop `push`.
  - **Usulan:** cek unik array di-inline seperti `is_unique`; jalur
    cepat `push` (`len < cap`) di-inline; cek diangkat keluar dari loop
    yang hanya menulis variabel yang sama; `slice` dan `concat` menjadi
    `memcpy` di runtime.
  - **Perkiraan:** tulis 55 → sekitar 8, `push` 85 → sekitar 12.
  - **Catatan hasil (2026-12-02, macOS arm64, Apple M3 Pro, mesin
    sibuk; tanpa keputusan baru):** sebabnya terbukti dengan A/B pertama:
    cek unik array yang di-inline saja menurunkan `xs[i] = v` 65,8 →
    20,8 instruksi per putaran (`bench/micro/diag`, loop kosong 9,6).
    Yang berubah:
    - **Cek unik array inline** di kedua backend (`unique` di
      `backend.rs`, `is_unique` di `llvm.rs`): pemilik buffer dibaca
      dulu (slice tidak pernah unik), lalu jalan yang sama dengan
      `hex_is_unique`: hitungan 1 dan tanda arena dari header task;
      runtime hanya dipanggil untuk objek shared berhitungan 1.
      `hex_runtime::array` membuka `CAP` dan `OWNER`.
    - **`push` inline** selama `len < cap`; `hex_array_push_slot`
      hanya untuk menumbuhkan buffer.
    - **Cek sekali per loop** (`crates/hex-codegen/src/unique.rs`,
      `--release`, sesudah T203): kalau setiap pemakaian variabel array
      di loop hanya cek unik itu sendiri, baca panjang atau elemen,
      simpan atau lepas elemen, `push`/`unshift`/`pop`/`shift`, ceknya
      dijalankan di bawah flag yang di-set sesudah cek pertama, sekali
      setiap kali loop dimulai. Loop yang tidak pernah sampai ke cek
      tetap tidak menyalin. Array yang juga dibaca dengan cara lain
      (diberikan ke fungsi, di-`push` ke array lain, ditangkap closure,
      diset ulang) tetap dicek tiap putaran. LLVM lalu memisahkan loop
      atas flag itu: `push` dengan ruang tersisa menjadi 11 instruksi.
    - **`slice` dan `concat`** memanggil `hex_array_copy_range` dan
      `hex_array_concat` (satu `memcpy` per bagian, `inc` per objek),
      lewat deklarasi tanpa badan `copyRange` dan `joined` di
      `lib/core/Array.hex`; ukuran elemen dari compiler, seperti
      `withCapacity`.

    Per operasi (`diag`, `per.sh`, n = 10 juta), sebelum → sesudah:
    `xs[i] = v` 65,8 → 13,8; baca+tulis 68,8 → 15,9; `push` 93,6 →
    26,8 (termasuk menumbuhkan buffer); `ps[i].y = v` 107,8 → 56,8;
    `g[y][x] = v` 162,9 → 65,9; baca 12,7 → 12,6. Program
    `bench/micro` (`m.sh`, terkecil dari dua run, juta instruksi; rasio
    terhadap Go yang diukur ulang hari ini, keduanya dikurangi hello
    world: Hex 28,9, Go 18,1):

    | Program | Sebelum | Sesudah | Rasio Go sebelum → sesudah |
    | --- | ---: | ---: | --- |
    | `arr/index` | 4.793,0 | 1.974,8 | 2,9x → 1,2x |
    | `arr/grid` | 3.248,6 | 1.220,7 | 9,2x → 3,4x |
    | `arr/concat` | 3.469,5 | 160,6 | 14x → 0,5x |
    | `arr/slice` | 18.000,4 | 1.630,8 | 7,8x → 0,7x |
    | `arr/chain` | 3.408,0 | 1.104,4 | 2,8x → 0,9x |
    | `arr/push` | 871,3 | 204,6 | 2,2x → 0,5x |
    | `cow/arrRec` | 3.087,1 | 2.026,5 | 9,0x → 5,9x |
    | `cow/closure` | 2.787,3 | 1.906,4 | 14x → 9,3x |

    Hitungan `HEX_STATS` semua program itu sama persis, dan
    `bench/check.sh --stats-only` tidak berubah sama sekali (tidak ada
    `--update`). Sisa `cow/arrRec` adalah `inc`/`dec` elemen record
    (T258); sisa `cow/closure` adalah array di dalam box closure, yang
    dibaca dari field box di setiap putaran, jadi ceknya tetap per
    putaran (sekarang inline). Snapshot IR rilis
    `a_release_build_drops_the_bounds_checks_that_cannot_fail` dan
    `a_release_build_puts_closures_where_they_are_called` berubah karena
    ceknya kini di bawah flag. Test baru: e2e
    `arrays_change_in_place_only_when_unique` (dua nama, slice, loop di
    dalam loop, loop yang tidak jalan, arena, `Shared`, dua task,
    `slice`/`concat`; `HEX_LEAK_CHECK`), IR
    `a_release_build_makes_an_array_unique_once_per_loop`, dan unit
    runtime `copy_range_and_concat_copy_in_one_step`. `cargo test`
    penuh: satu kegagalan, `constant_values_are_computed_once_in_a_release_build`
    (T261), yang lolos sendiri di debug dan release: delapan task yang
    berebut menghitung nilai sekali mengalokasi 55–119 objek (16 per
    task), sebelum dan sesudah T248, sedangkan batasnya 100. Linux arm64
    `--quick` lolos (1.148 test). Sesudah merge, batas test itu menjadi
    1.000 (delapan task paling banyak sekitar 128 objek lebih; tanpa
    disimpan sekitar 640.000 lebih).
- [x] **T249: Nilai kecil yang dikembalikan fungsi tanpa alokasi**
  (lanjutan D132).
  - **Terukur:** fungsi yang tidak di-inline dan mengembalikan `(int,
    int)`, record dua field, `Some(int)` atau `Ok(int)` mengalokasi
    sekali per panggilan. `lang/results` (tiga `?` berturut) 6,2x Go
    dengan 3 alokasi per iterasi; `map/counter` 9,5x dengan 4 alokasi;
    `Int.parse`, `Map.get`, `Array.indexOf` dan `Channel.receive` satu
    alokasi per panggilan.
  - **Sebab:** `Some` dari angka, `Ok(x)` dan tuple adalah objek saat
    melewati `return`; analisis yang menaruhnya di stack hanya berlaku
    di dalam satu fungsi.
  - **Usulan:** agregat kecil dikembalikan lewat register atau slot
    stack pemanggil; `option<skalar>` dan `result` sebagai tag dan isi.
    **Keputusan dulu,** seperti T201 dan T202: tata letaknya ditulis
    dan ditanyakan sebelum kode.
  - **Catatan hasil (2026-12-02, macOS arm64, Apple M3 Pro; keputusan
    D309 (a), kedua build, paling banyak 4 slot ditambah tag):** diukur
    dulu tanpa kode: satu objek heap sekitar 170 instruksi per
    panggilan, dan objek di stack (T86) pun masih 105–125 (`hex_dec`,
    landing pad), jadi slot stack pemanggil hanya memberi sepertiga
    untungnya.

    Yang berubah (`crates/hex-codegen`):
    - **`parts.rs` (baru):** fungsi Hex yang mengembalikan konstruktor
      dengan paling banyak 4 slot field mendapat salinan `"<nama>
      (parts)"` yang mengembalikan tag dan field sebagai nilai.
      Pemanggil yang hanya membaca tag dan field (`switch`, `?`, `let
      ... else`, destrukturisasi) memanggil salinan itu; yang menyimpan,
      menampilkan atau meneruskan nilainya tetap memanggil fungsi asli.
      Konstruktor di dalam fungsi yang hanya dibaca dengan cara yang
      sama menjadi variabel. Panggilan ekor di antara salinan tetap
      panggilan ekor (tata letaknya disatukan). Fungsi yang alamatnya
      diambil, yang `export`, yang hanya dipanggil dari `export`
      (`main`) dan runtime tidak berubah.
    - **`ir.rs`:** `Function::parts`, `results v..` dan `part i of v`;
      `rc.rs` dan `inline.rs` mengenalnya seperti definisi dan pemakaian
      biasa. **`backend.rs`** memakai banyak nilai kembali Cranelift,
      **`llvm.rs`** struct yang dikembalikan di register.
    - **`llvm.rs`:** LLVM 19 (dead argument elimination) membuang bagian
      yang tidak dibaca pemanggil dari fungsi internal yang berakhir
      dengan `musttail` struct, lalu gagal mengompilasinya (`site/web
      --release`, `Date.utc`); fungsi dengan bagian dan panggilan ekor
      didaftarkan di `llvm.compiler.used`.

    `bench/micro` (juta instruksi, `--release`, terkecil dari dua run;
    Go dari `results.txt`):

    | Program | Sebelum | Sesudah | Go | Alokasi sebelum → sesudah |
    | --- | ---: | ---: | ---: | --- |
    | `lang results` 20 jt | 11.681,7 | 1.409,1 | 1.907,1 | 60 jt → 3 |
    | `lang options` 20 jt | 1.585,6 | 425,3 | 420,1 | 4 → 3 |
    | `map counter` 5 jt | 5.827,4 | 2.946,1 | 662,6 | 20 jt → 5 jt |
    | `map intLookup` 1 jt | 2.988,6 | 1.685,3 | 1.240,7 | 9 jt → 1 jt |
    | `map intHas` 1 jt | 2.352,1 | 1.537,2 | | 6 jt → 1 jt |
    | `map intDelete` 1 jt | 1.235,3 | 977,1 | 809,6 | 2 jt → 1 jt |
    | `map strLookup` 500 rb | 2.379,3 | 1.505,6 | 1.501,1 | 6,5 jt → 1 jt |
    | `map strCounter` 5 jt | 6.218,6 | 3.832,1 | | 20 jt → 5 jt |
    | `map setAdd` 1 jt | 1.298,1 | 977,6 | | 3 jt → 1 jt |

    `lang results` sekarang 0,74x Go (6,1x sebelumnya), `options` 1,0x.
    `interp`, `rewrite`, `closureCall`, `partial`, `generic`, `fib`,
    `collatz`, `wide`, `intInsert` dan `iterate` tidak berubah (±0,1%)
    atau sedikit turun. `bench/check.sh --stats-only` tanpa regresi
    (hanya hitungan yang turun; baseline diperbarui). Sisa `map counter`
    adalah `ensure`, hash dan entri (T253).

    Test: e2e baru `small_returned_values_come_back_without_objects`
    (tuple, record, varian, `option<int>`, `result` lewat `?` dan `let
    ... else`, generik, closure, rekursi ekor sejuta dalam, task; debug
    dan `--release` sama, `HEX_LEAK_CHECK` bersih), snapshot IR
    `a_release_build_returns_small_values_without_objects`, test LLVM
    `a_tail_call_that_returns_parts_compiles`; tujuh snapshot IR lama
    berubah ke salinan. Versi cache compile tidak naik (kuncinya CLIF).
    `cargo test` penuh lolos di macOS; Linux arm64 `--quick` lolos
    (1.159 test).
- [x] **T250: Stack task didaur ulang.**
  - **Terukur:** satu spawn dan join 102 ribu instruksi dan 5 syscall,
    25x Go; `Task.both` 195 ribu, 27x; `Task.map` atas sejuta item 31x.
    78% sampel ada di pemetaan stack (`munmap`, page fault pertama,
    `mprotect`, `mmap`).
  - **Sebab:** `Stack::new` (`task.rs`) memetakan 4 MB, membuang dua
    potongan dan memasang halaman penjaga untuk setiap task; tidak ada
    yang dipakai ulang. HTTP/2 membuat satu task per request, HTTP/1
    per koneksi. `Sql.transaction` juga membuat satu task per transaksi
    (`Task.isolate`, 99 ribu instruksi): itu sisa selisih Turso lewat Hex
    dengan Rust langsung (T247, tambahan 2026-11-29).
  - **Usulan:** daftar stack bebas per worker.
  - **Catatan hasil (2026-11-29, macOS arm64, Apple M3 Pro; keputusan
    D208; di atas tata letak stack 44308d2, header di akhir region):**
    `Stack::new` (`task.rs`) mengambil region stack task yang sudah
    selesai sebelum memetakan yang baru, dan `Drop` menyimpannya: setiap
    thread sampai 8 stack (`KEPT_HERE`) apa adanya, tanpa syscall dan
    tanpa page fault baru; sesudah itu daftar bersama sampai 64
    (`KEPT_SHARED`), untuk worker yang task-nya selesai di worker lain
    (yang menerima koneksi, misalnya). Stack yang masuk daftar bersama
    diganti halaman baru dari lantainya sampai 64 KB terakhir region
    (`KEPT_TOP`, satu `mmap` `MAP_FIXED`; halaman header dan puncak stack
    tetap), jadi stack yang pernah dalam tidak menahan memori; sisanya
    di-`munmap` seperti dulu. Penjaga di bawah lantai tidak disentuh, dan
    header ditulis ulang untuk setiap task (`failure`, `scope`, `arena`
    dan `entry` dari task sebelumnya tidak terbawa); isi stack lama
    tidak terbaca karena kode Hex tidak membaca slot yang belum ditulis.
    Instruksi per operasi (`time -l`, terkecil dari 3, dikurangi run
    dengan n = 0), sebelum → sesudah, dengan satu worker
    (`HEX_WORKERS=1`, angka yang stabil) dan dengan 8 worker:

    | Program | 1 worker | 8 worker |
    | --- | --- | --- |
    | spawn+join (`conc2 one`) | 50.819 → 6.815 | 90.198 → 56.847 |
    | `Task.both` (`conc2 both`) | 99.591 → 11.276 | 162.692 → 97.133 |
    | `Task.map`, per item (`conc taskMap`) | 49.870 → 48.427 | 66.314 → 23.332 |
    | `Task.isolate(() => i)` | 51.280 → 7.366 | 88.599 → 44.487 |

    Dengan 8 worker hitungannya bergantung pada beban mesin, karena
    worker lain dibangunkan dan tidur lagi: pada mesin yang lebih tenang,
    sebelum tata letak 44308d2, spawn+join 97.458 → 26.119, `Task.both`
    193.973 → 32.659, `Task.isolate` 95.471 → 37.837, `Task.map` 82.257 →
    30.700; binary yang sama memberi 26 ribu lalu 61 ribu pada dua waktu
    berbeda. Sisa itu adalah membangunkan worker lewat antrian global dan
    mutex `sleep`: T251. `Task.map` atas 1.000 item menjalankan 1.000
    task sekaligus, lebih dari yang disimpan, jadi dengan satu worker
    sebagian besar stacknya masih dipetakan baru; Damaera memilih batas
    kecil ini (D208 (a)) daripada menahan 32-48 MB sesudah ledakan task.
    `bench/db/write.sh` (`hex-write`, sebelum dan sesudah bergiliran,
    median 3 x 3 s), instruksi per transaksi dengan satu worker: `Sqlite`
    `insert` 281.172 → 240.631, `update` 294.419 → 249.565; `Turso`
    (MVCC) `insert` 347.710 → 302.335, `update` 390.077 → 348.368.
    Transaksi per detik dengan satu worker: `Sqlite` `insert` 27.201 →
    31.477, `update` 27.140 → 30.882; `Turso` `insert` 24.266 → 28.782,
    `update` 21.870 → 25.606. Dengan 8 worker `Turso` `insert` 56.992 →
    60.159 dan `update` 53.932 → 57.377; `Sqlite` (satu penulis, `fsync`
    tiap transaksi) berayun 14-36 ribu per run, median 5 run sama dalam
    noise. Instruksi per transaksi dengan 8 worker turun 37-53 ribu di
    keempatnya.
    Test: `a_finished_tasks_stack_is_used_again_with_a_fresh_header`,
    `kept_stacks_are_bounded`, dan `overflow_hits_the_guard_page` kini
    juga pada stack yang disimpan thread itu dan yang dari daftar
    bersama (`tests/task.rs`); e2e `stacks_of_finished_tasks_are_used_again`
    (400 `Task.isolate` yang selesai, panic, dan stack overflow, 20
    `Task.timeout` yang dibatalkan, dan `Task.map` yang pindah worker,
    kedua backend, 1 dan semua worker, cek bocor). `cargo test
    --workspace --no-fail-fast` lolos (1.058 test, e2e `--release`
    termasuk; satu run sebelumnya gagal sekali di `fetch_like_whatwg` di
    bawah beban, yang lolos sendiri dan di run penuh berikutnya); `cargo
    clippy` bersih; `bench/check.sh --stats-only` tanpa regresi; Linux
    arm64 `--quick` lolos (1.057 test).
- [x] **T251: Membangunkan task tanpa antrian global, dan kunci
  `Shared` yang tidak selalu serah-terima.**
  - **Terukur:** `conc/pingPong` 9,4x Go (14x waktu), `conc/sharedRec`
    42x; 66% sampel di `__psynch_mutexwait`.
  - **Sebab:** `Waker::wake` selalu lewat `sched::requeue` ke antrian
    global, dan `queued_one` mengambil mutex `sleep` global lalu
    memberi sinyal. Kunci `Shared` adalah serah-terima FIFO murni:
    setiap update yang berebut parkir dan mengalokasi guard serta
    `Arc<Waiter>`.
  - **Usulan:** task yang dibangunkan oleh worker masuk deque lokal
    worker itu (satu slot LIFO, seperti `runnext` di Go); `Shared.update`
    mencoba sebentar sebelum mengantre. D130 (worker tidak berputar saat
    menganggur) tetap.
  - **Ikut di sini:** `Shared.update(t => t + f(i))` pada `int` memakai
    jalur kunci (634 instruksi), sedangkan `t => t + w` atomik (125).
  - **Catatan hasil (2026-12-03; D321, diusulkan dan diterima Damaera;
    macOS arm64 M3 Pro 11 inti, `--release`, instruksi terkecil dari 3
    run, load 4–8; "sebelum" dibangun dari `HEAD` sebelum tugas ini):**
    - **Scheduler (D321 (a1), (b1)):** task yang dibangunkan oleh worker
      masuk slot `next` worker itu (`sched.rs`, thread-local `NEXT`) dan
      dijalankan sebelum deque-nya; isi lama slot ke deque sendiri.
      Mengisi slot tidak membangunkan worker lain; paling banyak 61 task
      berturut-turut dari slot; sebelum panggilan blocking (D130) dan saat
      worker diganti cadangan, slot dikosongkan. Yang dibangunkan thread
      lain (reactor, timer) tetap ke injector.
    - **Kunci `Shared` (D321 (c1), (d1)):** word atomik `LOCKED`/`QUEUED`
      di sel; tanpa rebutan satu CAS, tanpa mutex. Yang berebut berputar
      sampai 300 `spin_loop` (tidak dengan satu worker), lalu mengantre.
      Melepas kunci membebaskannya dan membangunkan penunggu pertama, yang
      berputar lagi lalu kembali ke depan antrean; penunggu yang sudah
      1 ms diserahi kunci langsung. Berputar juga sesudah dibangunkan
      ternyata perlu: tanpanya `sharedMap` (critical section panjang)
      4,9 → 6,3 s, dengannya 3,7 s.
    - **(e3), (e4):** `n => n + e` atomik kalau `e` tidak memanggil fungsi
      (`call_free` di `lower.rs`; `e` dihitung sebelum penjumlahan).
      Pembatalan dicek di dalam `hex_shared_lock`, jadi stdlib memanggil
      satu `holds` alih-alih `reentered` dan `cancelled`; `cancelled()`
      tidak lagi menyalin `Arc` scope. Guard tetap memegang referensi ke
      sel: `update` bisa menerima referensi terakhir sebagai `owned` dan
      melepasnya sesudah `get` (test `m2_acceptance_no_leaks...` crash
      saat referensi itu dicoba dihapus). Doc `Shared.update` dan
      reference §12 menyebut giliran tanpa urutan tetap dan bentuk `e`.
    - **Angka** (8 worker kecuali disebut; Go dari `bench/micro/conc`):

      | Program | sebelum | sesudah | Go |
      | --- | --- | --- | --- |
      | `pingPong` 1 juta | 58–65 G, 6,1–6,8 s | 4,1 G, 0,28 s | 3,6 G, 0,23 s |
      | `sharedRec` 4 juta | 122–125 G, 13,0 s | 12,5 G, 0,97–1,27 s | 1,7 G, 0,45 s |
      | `spawn` 200 ribu | 24,4–24,9 G, 2,1 s | 7,6–8,0 G, 0,7 s | 0,6 G, 0,04 s |
      | `pipe` 5 juta | 2,9 G, 0,18 s | 2,0 G, 0,09 s | 2,6 G, 0,15 s |
      | `taskMap` 200 ribu | 7,4 G, 0,65 s | 7,1–7,8 G, 0,65 s | 0,6 G, 0,03 s |
      | `sharedMap` 2 juta | 55 G, 4,8 s | 38 G, 3,7 s | 2,0 G, 0,30 s |
      | `sharedMapParts` 2 juta | 10,8 G, 0,57 s | 6,2 G, 0,20 s | |
      | `sharedWork` 400 ribu | 27 G, 2,4 s | 12,5 G, 0,50 s | |
      | `fanout` 400 ribu | 18 G, 1,19 s | 17 G, 1,05 s | |

      `sharedInt`, `sharedOne`, `sharedRead` dan `work8` sama. Dengan
      satu worker: `pingPong` 4,37 → 4,13 G, `sharedRec` 5,15 → 4,30 G,
      `spawn` dan `taskMap` sama. Uji kelaparan (`fair.hex` D321: putaran
      ping-pong yang sudah lewat saat task ketiga selesai, dari 300 ribu):
      1 worker 0 → 3.068, semua worker 1.129 → 25.944. Jalur kunci per
      update, satu task: `t => t + work(i)` 631 → 428 instruksi, record
      1.143 → 940; `t => t + xs[i] * 2` kini atomik (36).
    - **A/B lain:** `bench/micro/cow` sama dalam instruksi di semua mode.
      `bench/http` (plaintext dan json, 1/4/64/256 koneksi, dua putaran
      bergantian) dalam ±3%, CPU sama. `bench/ws` (tiga putaran): echo
      149–173 → 166–176 ribu pesan/s, p50 0,35–0,39 → 0,31–0,32 ms (64
      koneksi) dan 1,24–1,27 → 1,09–1,16 ms (256), tetapi p99 1,0–1,1 →
      1,3–1,6 ms (64) dan 5,4–6,4 → 7,8–9,4 ms (256): task di slot
      menunggu worker-nya alih-alih diambil worker yang menganggur
      (D321 (a1)). Fan-out room 264–296 → 257–287 ribu/s, p99 4,5–5,3 →
      3,7–5,5 ms.
    - Test: e2e `woken_tasks_and_the_shared_lock` (ping-pong dengan task
      ketiga yang tidak kelaparan, 16 task pada satu record, `int` lewat
      kunci dan `SharedMap`, `panic` di `f` saat berebut, pembatalan saat
      menunggu kunci, penjumlahan atomik tanpa panggilan; semua worker
      dan satu, kedua backend, cek bocor); unit
      `the_lock_goes_to_a_task_that_waited_long` (aturan 1 ms); snapshot
      `shared_additions_without_calls`. `bench/check.sh --stats-only`
      tanpa regresi. `cargo test --workspace` di macOS: 1.208 lolos, 0
      gagal (termasuk ulangan `--release`). Linux arm64 `--quick`
      (`CARGO_BUILD_JOBS=2 RUST_TEST_THREADS=4`): 1.205 lolos, contoh
      T56 lolos; `a_remote_repository_is_read_with_git` (T190) gagal di
      Docker seperti biasa dan dilewati.
    - `a_thousand_event_streams` (T213) gagal di Linux arm64 saat test
      lain berjalan bersamaan (2 dari 3; sendirian lolos): memori sesudah
      putaran ketiga 20% + 4 MB di atas putaran pertama. Bukan kebocoran:
      dengan beban CPU yang sama, enam putaran naik ke 52–55 MB baik dengan
      maupun tanpa slot; dengan slot putaran pertama lebih rendah (33
      lawan 40 MB), karena lebih sedikit thread yang sudah menyentuh
      allocator. Test sekarang enam putaran dan membandingkan putaran
      keenam dengan yang ketiga.
- [x] **T252: `Map.update`, dan tulis ke map di dalam `Shared` tanpa
  menyalin seluruhnya.**
  - **Terukur:** group-by (`get`, `push`, `set`) kuadratik: 200 ribu
    item ke 100 kunci 43x Go, 199.900 salinan array (`cow/mapOfArrays`).
    `Shared.modify(Map.set)` 4,2 ribu instruksi pada 10 entri, 142 ribu
    pada 1.000, 1,4 juta pada 10.000; delapan task pada map 1.000 entri
    210x Go.
  - **Sebab:** map masih memegang array saat `push`, jadi tiap `push`
    menyalin; salinan map di `Shared` adalah seluruh `slots` dan
    `entries`.
  - **Usulan:** `Map.update(m, key, f)` yang mengubah nilainya di
    tempat (nama dan bentuknya mengikuti D92; **ditanyakan dulu,**
    karena JS tidak punya padanannya). Untuk `Shared`: entri
    dipotong-potong supaya satu tulis menyalin satu potong, atau tipe
    map bersama; ini juga keputusan.
  - **Catatan hasil (2026-12-03; keputusan D319 dan D320, diusulkan dan
    diterima Damaera; macOS arm64 M3 Pro, `--release`, instruksi terkecil
    dari dua atau tiga run, termasuk biaya mulai Hex sekitar 29 juta):**
    - **`Map.update(m, key, default, f): 'v` (D319):** `@inout(0)` seperti
      `set`; compiler memanggil `updated` di `lib/core/Map.hex`, yang
      mengembalikan map dan nilai baru (`result_map` di
      `lower/collections.rs`, yang juga dipakai `delete`). Satu pencarian;
      selama `f` berjalan slotnya berisi `blank()` (T263), jadi
      `(mut xs) => { xs->Array.push(x); xs }` mengubah array di tempat.
      Fungsi privat `update` (untuk `set`) menjadi `put`.
      `cow/mapOfArrays` 200 ribu: `get`/`push`/`set` 1.371 M, 0,53 s;
      `Map.update` 173 M, 0,02 s; Go 59 M. Salinan (`HEX_PROF`) pada
      20 ribu item: 19.990 lawan 0. Sisa alokasi satu per item adalah
      closure yang menangkap `i`. `map/counter` dengan `update` sekitar
      10% lebih sedikit instruksi (1.756 → 1.577 M): pencarian kedua
      murah karena sudah di cache, jadi itu bukan sebab utama `counter`
      2x Go.
    - **`SharedMap` (D320):** modul baru di `lib/core`, 64 potongan
      menurut bit 32–37 hash kunci, masing-masing `Shared.t<Map.t>`:
      `make`, `get`, `has`, `set`, `update`, `delete`, `size`, `entries`,
      `forEach`; Show `<SharedMap>`. Instruksi per tulis (kunci yang
      ada, satu task), `Shared.t<Map.t>` lawan `SharedMap`:

      | Entri | `int` | `string` |
      | ---: | ---: | ---: |
      | 10 | 2.960 / 3.176 | 5.155 / 3.946 |
      | 1.000 | 7.628 / 3.156 | 160.200 / 6.300 |
      | 10.000 | 43.478 / 3.068 | 1.563.865 / 28.430 |
      | 100.000 | 420.707 / 10.873 | 15.578.075 / 80.908 |

      Delapan task, map 1.000 entri (`conc/sharedMapParts` lawan
      `conc/sharedMap`, 2 juta tulis): 47.046 M dan 7,79 s menjadi
      9.663 M dan 0,78 s; Go 820 M dan 0,16 s. Sisanya menunggu saat dua
      task mengenai potongan yang sama (T251).
    - Angka di rencana dari sebelum T263; sesudahnya `Shared.modify`
      pada map `int` 10.000 entri sudah 43 ribu instruksi, bukan 1,4
      juta, tetapi nilai objek masih sekitar 155 instruksi per entri
      (`inc` atomik, `hex_share` per elemen, `dec` atomik). Menurunkan
      biaya itu di runtime adalah D320 (d), bukan bagian T252.
    - A/B `bench/micro` `map`, `cow`, `conc` (kode yang sudah ada):
      semuanya dalam ±1%. `bench/check.sh --stats-only` tanpa regresi.
      Runtime tidak berubah, jadi tanpa cek Linux.
    - Test: `map_update_changes_the_value_in_place`,
      `map_update_groups_without_copying` (salinan dihitung lewat
      `HEX_PROF`) dan `shared_map_takes_changes_from_many_tasks`, kedua
      backend dengan cek kebocoran; contoh doc `Map.update` dan
      `SharedMap`. Spec: `docs/spec/stdlib.md` dan reference §12.
- [x] **T253: Faktor tetap `Map` dan `Set` berkunci angka,** sesudah
  T249.
  - **Terukur:** sisip 2,5x Go, cari 3,0x, hapus 2,4x, iterasi
    `Map.entries` 3,5x; memori 109 MB terhadap 47 MB untuk sejuta entri.
  - **Sebab** (`lib/core/Map.hex`): tiap entri objek sendiri di balik
    `array<option<entry>>`; `locate` mengembalikan tuple; `hash % n`
    adalah pembagian; `Map.entries` membuat tuple per entri.
  - **Usulan:** masker pangkat dua; iterasi tanpa membangun `entries`;
    entri datar (bersama T230).
  - **Catatan hasil (2026-12-03, macOS arm64, Apple M3 Pro, mesin
    sibuk; instruksi terkecil dari tiga run, termasuk biaya mulai Hex
    sekitar 29 juta):** dua usulan pertama dikerjakan; entri datar
    menunggu D316, karena T230 berhenti di D280. Hanya `lib/core/Map.hex`
    dan `Set.hex` yang berubah; perilaku dan urutan sama. Sebab yang
    tertulis terbukti sebagian: `%` hanya beberapa instruksi, dan
    `locate` sudah kembali lewat register sejak T249. Waktu `locate`
    sebagian besar cache miss: setiap slot terisi yang dilewati probe
    membaca `entries[at]` lalu objek entrinya. Yang berubah:
    - **Slot:** panjang `slots` selalu pangkat dua, indeks pertama dan
      langkah probe memakai `Int.bitAnd`. Slot terisi menyimpan indeks
      entri di 40 bit bawah dan bit hash di atasnya, jadi probe hanya
      membaca entri kalau bit itu sama (waktu `intLookup` 0,62 → 0,28
      detik, `strLookup` 0,74 → 0,36). Loop probe tanpa penghitung
      langkah: `ensure` menjaga selalu ada slot kosong. `get` dan `has`
      memakai `find`, yang tidak melacak tombstone.
    - **`rehash`:** saat tumbuh tanpa lubang hanya `slots` yang dibangun
      lagi; `entries` disalin hanya kalau ada entri yang dihapus. `slots`
      lama dilepas sebelum yang baru dibuat. Itu menghapus hampir semua
      `inc` (`intInsert` 2.936.022 → 2) dan 19 MB memori puncak.
    - **Iterasi:** `keys`, `values`, `entries`, `forEach`, `same` dan
      `hashOf` berjalan langsung di `entries`, tanpa array `live`;
      `Set.forEach` lewat `Map.forEach`.

    | Program (jt instruksi) | Sebelum | Sesudah | Go | Memori |
    | --- | ---: | ---: | ---: | --- |
    | `intInsert` 1 jt | 868 | 692 | 635 | 109 → 90 MB (Go 47) |
    | `intLookup` 1 jt | 1.728 | 1.408 | 1.241 | |
    | `intHas` 1 jt | 1.660 | 1.382 | 1.214 | |
    | `intDelete` 1 jt | 1.003 | 882 | 810 | 105 → 86 MB |
    | `counter` 5 jt | 2.950 | 2.885 | 663 | |
    | `iterate` 1 jt | 4.644 | 3.797 | 1.858 | |
    | `forEach` 1 jt | 1.850 | 917 | 1.865 | 153 → 90 MB |
    | `setAdd` 1 jt | 997 | 759 | 720 | 109 → 90 MB |
    | `strInsert` 500 rb | 903 | 740 | 1.173 | 87 → 78 MB |
    | `strLookup` 500 rb | 1.602 | 1.382 | 1.501 | |
    | `strCounter` 5 jt | 3.881 | 3.434 | 987 | |
    | `setStr` 500 rb | 1.131 | 834 | 1.112 | |

    Sisa `counter` adalah entri baru tiap `Map.set`, juga pada kunci
    yang sudah ada (alokasi dan `dec` sekitar 40% waktunya); `iterate`
    tetap satu tuple per entri per `Map.entries`. Prototipe kunci, nilai
    dan hash di tiga array (D316) memberi `intInsert` 465 dan 47 MB,
    `counter` 1.587, tanpa alokasi per entri. `hex_hash_i64` tetap
    panggilan runtime (sekitar 6% waktu `counter`). `bench/check.sh
    --stats-only` tanpa perubahan (suite tidak memakai `Map` di jalan
    yang diukur).

    Test: e2e baru `hash_map_edges_keep_insertion_order` (hapus lalu
    sisip lagi, kunci negatif dan `Int.minValue`/`maxValue`, tumbuh
    sampai 5.000 kunci dengan bit bawah sama, tombstone lalu lubang,
    iterasi map berlubang, `Set` dengan semua itu; debug dan `--release`
    sama, `HEX_LEAK_CHECK` bersih, hasilnya dicocokkan dengan urutan
    `dict` Python yang sama dengan `Map` JS).

    Ditutup tanpa entri datar: D316 (Damaera, 2026-12-03) memilih tiga
    array dengan intrinsik privat, sebagai T263.
- [x] **T263: Entri `Map` di tiga array** (D316), sesudah T253.
  - **Terukur** (prototipe D316, modul biasa): `intInsert` 692 → 465
    juta instruksi dan 90 → 47 MB, `counter` 2.885 → 1.587, tanpa
    alokasi per entri; `Map.set` pada kunci yang ada tidak lagi
    membuat entri baru.
  - **Bentuk:** `Map.t` memegang `slots`, `keys: array<'k>`,
    `values: array<'v>` dan `codes: array<int>` (hash tiap entri, `-1`
    untuk yang dihapus). `Map.hex` tidak pernah membaca kunci atau nilai
    dengan `codes[i] < 0`.
  - **Intrinsik privat** `vacate(array, i)` di `Map.hex` (deklarasi
    tanpa badan): men-drop elemen `i` dan menulis nilai kosong
    (`BARE_NONE` untuk elemen objek, nol untuk angka), jadi `delete`
    men-drop kunci dan nilai saat itu juga, seperti sebelumnya.
  - **Audit:** setiap jalan yang menelusuri isi array menurut tipe
    elemennya (salinan copy-on-write, drop, salinan keluar arena,
    `Shared`, `hex-ffi`) harus melewati nilai kosong di array yang
    elemennya bukan `option`.

  Test: drop saat `delete` (pengirim `Channel` terakhir, `HEX_LEAK_CHECK`),
  map dengan entri terhapus di dalam `Shared`, di arena handler dan
  dikirim lewat channel, kunci string pendek dan panjang, nilai record;
  test map T253 tetap lolos. `bench/check.sh --stats-only`, A/B
  `bench/micro/map`, dan Linux arm64 `--quick` kalau runtime tersentuh.

  - **Catatan hasil (2026-12-03, macOS arm64, Apple M3 Pro, mesin
    sibuk; instruksi terkecil dari tiga run):** dibuat seperti D316.
    Intrinsiknya menjadi `blank(): 'a` (deklarasi tanpa badan di
    `Map.hex`, lowering di `intrinsics.rs`), bukan `vacate(array, i)`:
    nilai kosong (`BARE_NONE` untuk objek, nol untuk yang lain) ditulis
    dengan `map.keys[i] = blank()` biasa, jadi copy-on-write dan `dec`
    elemen lama memakai jalan tulis elemen yang sudah ada, dan kedua
    backend tidak perlu kode baru. Audit: penelusur runtime (`inc`,
    `dec`, drop array, salinan keluar arena, `hex_share`) sudah
    memeriksa `is_inline` per elemen, karena array `option` objek sudah
    berisi `BARE_NONE`; Eq, Ord, Hash, Show dan Json `Map` lewat fungsi
    `Map.hex`; `hex-ffi` tidak memakai `Map`. Runtime tidak berubah.
    Yang lain:
    - `Map.set` pada kunci yang ada menulis nilai dan kuncinya di
      tempat, tanpa entri baru (kuncinya tetap ditulis, jadi `0.0`
      menggantikan `-0.0` seperti sebelumnya).
    - `keys` dan `values` tanpa lubang mengembalikan array-nya sendiri,
      dibagi sampai salah satunya berubah.
    - `rehash` memakai `codes`, tanpa menghitung hash lagi; `hashOf`
      juga.

    | Program (jt instruksi) | T253 | T263 | Go | Memori T253 → T263 |
    | --- | ---: | ---: | ---: | --- |
    | `intInsert` 1 jt | 700 | 471 | 635 | 90 → 47 MB (Go 47) |
    | `intLookup` 1 jt | 1.424 | 1.154 | 1.241 | 90 → 47 MB |
    | `intHas` 1 jt | 1.270 | 1.010 | 1.214 | |
    | `intDelete` 1 jt | 801 | 583 | 810 | 86 → 47 MB (Go 49) |
    | `counter` 5 jt | 2.859 | 1.705 | 663 | |
    | `iterate` 1 jt | 3.511 | 3.425 | 1.858 | 146 → 134 MB |
    | `forEach` 1 jt | 867 | 757 | 1.865 | |
    | `setAdd` 1 jt | 746 | 480 | 720 | 90 → 44 MB |
    | `strInsert` 500 rb | 739 | 576 | 1.173 | 78 → 73 MB |
    | `strLookup` 500 rb | 1.251 | 1.059 | 1.501 | |
    | `strCounter` 5 jt | 3.419 | 2.191 | 987 | |
    | `setStr` 500 rb | 828 | 645 | 1.112 | 78 → 65 MB |

    Alokasi: `intInsert` 1.000.045 → 49, `counter` 5.000.024 → 28,
    `setAdd` 1.000.043 → 48. Sisa `counter` (2,6x Go) adalah dua cari
    per putaran (`get` lalu `set`), pemeriksaan unik pada tulis elemen,
    dan `hex_hash_i64` sebagai panggilan; `iterate` adalah satu tuple
    per entri dari `Map.entries`. `bench/check.sh --stats-only` tanpa
    perubahan. Linux tidak dijalankan: runtime tidak berubah, dan
    lowering-nya hanya konstanta.

    Test: e2e baru `hash_map_removed_entries_are_dropped_at_once`
    (pengirim `Channel` terakhir yang dihapus dari map menutup channel
    saat itu juga; map berlubang dengan kunci string pendek dan panjang
    dan nilai record, disalin lalu diubah, Eq dan Hash, di dalam
    `Shared`, dari `Arena.scope`, dikirim dari task lain; `Set` string
    berlubang); debug dan `--release` sama, `HEX_LEAK_CHECK` bersih.
    Test map T253 lolos tanpa diubah.
- [x] **T254: Empat fungsi runtime.**
  - `Int.toString`: 1.866 instruksi, 4,4x Go. `hex_int_format`
    (`num.rs`) membagi `u128` per digit. Usulan: jalur 64-bit dengan
    buffer di stack.
  - `Int.parse`: 652 instruksi dan 1 alokasi, 4,4x Go. Teksnya dibaca
    dua kali (`parsesAs`, lalu `parsedAs`). Usulan: satu panggilan
    runtime.
  - `String.indexOf` dalam 1 KB: 4,5x Go. `str::find` tanpa SIMD.
    Usulan: `memchr::memmem` (`memchr` sudah ada di `Cargo.lock`).
  - `String.slice`: 3,2x Node. Dua panggilan runtime dan satu alokasi.
  - **Catatan hasil (2026-12-02, macOS arm64, Apple M3 Pro, mesin
    sibuk; tanpa keputusan baru):** semua sebab yang tertulis terbukti,
    kecuali bahwa `String.slice` dan `Int.parse` sebagian besar biayanya
    bukan di yang tertulis. Yang berubah:
    - **`Int.toString`** (`hex_int_format`): jalur `u64` dengan buffer di
      stack (129 byte), dua digit sekali jalan untuk basis 10; `u128`
      hanya untuk nilai di atas `u64::MAX`. Teksnya sama persis.
    - **`Int.parse`:** satu panggilan `hex_int_parse` untuk tipe sampai 64
      bit (nilai sebagai bit `i128`, atau `i128::MIN` untuk teks yang
      bukan angka), dipanggil dari deklarasi tanpa badan `parseOf` di
      `lib/core/integer.hex`; lowering (`integer_parse`) membangun
      `Some`/`None`. Tipe 128 bit tetap `hex_int_parses` lalu
      `hex_int_parsed`. Penjumlahan digit di `u64` (tanpa cek untuk
      sampai 19 digit basis 10). `parsesAs` dan `parsedAs` tinggal
      sebagai intrinsik untuk pembacaan bertipe (`reflect.rs`).
    - **`String.indexOf`:** `memchr::memmem::find` untuk bagian yang
      lebih dari satu byte (`memchr` sudah dependency runtime sejak T260;
      tidak ada dependency baru). Hasilnya sama dengan `str::find`:
      pertama, kosong di 0, byte offset.
    - **`String.slice`:** satu panggilan. `hex_string_slice` memeriksa dan
      menyalin sekaligus, dan untuk potongan yang memotong karakter
      mengembalikan `BARE_NONE` (nilai yang bukan string dan diabaikan
      penghitungan, seperti `None` dari `option<string>`); lowering
      mengetesnya dengan `Value::Bare` dan memanggil
      `hex_string_slice_message` hanya untuk panic (pesan dan lokasi
      sama). `hex_string_slice_ok` dihapus.

    Instruksi per operasi (`bench/micro/str`, `per.sh`, selisih dua
    ukuran, `--release`), sebelum → sesudah: `Int.toString` 1.903 → 440
    (4,3x lebih sedikit; `m.sh` 9.678 → 2.260 juta); `Int.parse` 646 →
    342 (6.491 → 3.447 juta); `String.indexOf` dalam 1 KB 3.510 → 1.094
    (3.540 → 1.122 juta; Go 793); `String.slice` 403 → 351 (2.045 →
    1.781 juta; potongan sampai 7 byte tanpa alokasi 177 → 123).
    `HEX_STATS` semua program sama persis, dan `bench/check.sh
    --stats-only` tidak berubah (tidak ada `--update`).

    **Sisanya bukan di fungsinya:** satu objek string (alokasi lalu
    `dec`) makan sekitar 250 instruksi (`slice` 351 dengan alokasi, 123
    tanpa), dan `Int.parse` masih membuat satu objek `Some` per hasil
    (`option<int>` tidak punya bentuk tanpa objek); keduanya di luar
    T254 (biaya alokator; representasi `option<int>`, yang jadi
    keputusan sendiri). `String.slice` tidak bisa menyamai Node tanpa potongan yang
    berbagi buffer, yang mengubah representasi string.

    Test baru: unit runtime `the_fast_formatting_writes_what_the_plain_one_does`
    dan `the_fast_parsing_reads_what_the_plain_one_does` (dibandingkan
    dengan versi lama, `u128` per digit), `small_integer_types_parse_in_one_call`,
    `slices_and_searches_agree_with_the_plain_functions` (indeks negatif,
    di luar batas, kosong, multibyte, 7 dan 8 byte, 1 KB), dan e2e
    `integer_text_and_substrings_at_their_edges` (kedua backend).
    `cargo test --workspace` lolos (e2e 263, termasuk run release),
    `cargo fmt`, `cargo clippy` bersih.
- [x] **T255: `@deriving(Json)` tanpa kerja per field yang sia-sia.**
  - **Terukur** (dokumen 642 KB): decode 109 juta instruksi dan 198
    ribu alokasi, setara `encoding/json` Go dan 3,4x Node; encode 2,2x
    Go. Pembacaan bertipe mengalokasi sekitar 98 ribu objek untuk hasil
    yang sekitar 10 ribu.
  - **Sebab** (`lib/core/Json.hex`): `fieldAt` membangun path error
    untuk tiap field walaupun sukses; `lookup` mencari tiap kunci secara
    linear; tiap `Ok` adalah objek (T249).
  - **Usulan:** path dibangun hanya saat error; satu lintasan atas
    field objek. Membaca dan menulis tanpa pohon `Json.t` adalah langkah
    sesudahnya, dengan keputusan sendiri.
  - **Catatan hasil (2026-12-03, macOS arm64, `--release`; tanpa
    keputusan baru, perilaku sama persis):**
    - **Path:** pembaca (`readJson`) tidak lagi menerima path. Errornya
      membawa path relatif terhadap JSON yang dibacanya (`.id`, `[2].id`,
      kosong untuk JSON itu sendiri), dan pembaca di sekelilingnya (field,
      elemen array, payload varian) menaruh langkahnya di depan hanya saat
      error lewat (`Json.inside`); `fromJson` menaruh `$`. Pembacaan yang
      sukses tidak membangun string path sama sekali. Pembaca yang masih
      diberi path (closure untuk `Flag.run` dan `Fuzz.register`) dibungkus
      `readJsonAt`, yang menaruh path itu di depan error. Teks error, urutan
      error (field pertama menurut urutan record, bukan urutan dokumen),
      dan path tidak berubah; tidak ada snapshot atau test lama yang
      diubah.
    - **Field:** field wajib dipanggil langsung (`Value::Call` ke pembaca
      tipenya, tanpa closure per field) sesudah `Json.find`. `find` memeriksa
      anggota di posisi yang diharapkan lebih dulu (`cursor`: field
      berikutnya biasanya ada tepat sesudah yang terakhir dibaca) dan baru
      mencari linear dari awal bila tidak cocok. Anggota yang cocok di
      posisi `cursor` adalah anggota pertama dengan nama itu selama semua
      field sebelumnya ditemukan di posisinya (checker menolak dua field
      dengan satu kunci JSON), jadi hasilnya sama dengan `lookup` lama,
      termasuk untuk kunci ganda yang dibuat dengan `Json.object` (yang
      pertama menang; `Json.parse` sudah menyisakan yang terakhir) dan
      kunci tambahan, tertukar, atau hilang di antaranya. Field `?` dan
      `@Json.default` tetap lewat closure (`maybeIn`, `defaultIn`).
    - **Terukur** (`bench/micro/json`, 1.000 order, 50 putaran, kerja
      pembacaan bertipe saja = `decode` dikurangi `parse`), sebelum →
      sesudah: instruksi 1.589 → 445 juta (3,6x lebih sedikit; per order
      31,8 ribu → 8,9 ribu); alokasi 2,55 → 0,50 juta (51 → 10 per order,
      sisanya record dan array hasil); `inc` 2,36 → 1,70 juta, `dec` 10,10
      → 7,38 juta. `decode` utuh 4.774 → 3.620 juta instruksi (`both`
      7.146 → 5.978 juta; `encode` tidak berubah). Sisa `decode` ada di
      `Json.parse`: 3.175 juta dari 3.620 (88%), jadi `decode` masih
      sekitar 1,9x Node (1.866 juta) walau pembacaan bertipenya sendiri
      sudah sekitar seperlima.
    - **Test baru:** `json_decode_errors_name_the_same_paths` (e2e, kedua
      backend lewat run release suite): decode sukses dengan urutan
      record, terbalik, kunci tambahan di antaranya, tanpa field `?` dan
      default; error di record bersarang, elemen array, `option`, payload
      varian (satu, dua, dan record sebaris), tag salah, kunci hilang;
      beberapa error sekaligus (yang dilaporkan field pertama record);
      rekursi lewat `array` dan `option`; kunci ganda lewat `Json.object`.
      Hasilnya dicocokkan satu per satu dengan perilaku `lookup` dan
      `child` lama. `json_deriving_round_trip`, `forms_and_json_*`,
      `flags_*`, `hex_test_fuzzes_targets` dan `sql_rows_read_into_derived_records`
      lolos tanpa diubah. `bench/check.sh --stats-only` tanpa selisih
      (benchmark JSON di sana hanya parse dan print). `cargo test
      --workspace`, `cargo fmt`, `cargo clippy` bersih.
- [x] **T256: Literal array konstan sebagai data statis** (D241, sisa
  B5): `--release` (LLVM) makan sekitar 2 ms per elemen literal (4.000
  int: 9 detik), linear. Literal yang semua elemennya konstan ditulis
  sebagai tabel di data statis dan disalin ke array baru, di kedua
  backend. Test: waktu compile `--release` literal 4.000 int dalam
  hitungan detik, isi dan RC array yang sama dengan sekarang, dan
  `bench/check.sh --stats-only` tanpa selisih.
  - **Catatan hasil (2026-12-03, macOS arm64, Apple M3 Pro):** profil
    (`sample`) build `--release` 4.000 int: hampir semua waktu di
    machine scheduler LLVM (`ScheduleDAGInstrs::buildSchedGraph`,
    `addChainDependencies` dengan alias query, dan `MacroFusion`) pada
    satu blok dasar berisi satu store per elemen; lowering dan pass Hex
    tidak terlihat. Literal dengan lebih dari 64 elemen yang semuanya
    konstan tanpa objek baru (literal angka dari semua ukuran, angka
    negatif, `bool`, `char`, string, konstruktor tanpa isi, `None` dari
    D132) kini menjadi `Program::tables` (data read-only `hx_table<N>`)
    dan satu `hex_array_from(tabel, len, size, objects)`, yang membuat
    array baru (`hex_array_new` yang sama) lalu menyalin byte-nya. String
    sampai 7 byte disimpan sebagai nilainya (D131), yang lebih panjang
    sebagai alamat objek statisnya (relokasi), seperti yang disimpan satu
    per satu sebelumnya; konstruktor tanpa isi dan `None` sudah bukan
    objek (D132). Jadi isi, RC dan copy-on-write tidak berubah, dan tidak
    ada keputusan baru: tiap evaluasi tetap memberi array baru yang unik.
    Tuple (objek baru tiap kali) dan literal sampai 64 elemen tetap
    seperti dulu (IR sama). Pass `once` (T261) menghitung
    `hex_array_from` dengan tabel sebagai konstan, seperti
    `hex_array_new` dengan store konstan. Waktu build (`hex` release,
    sebelum → sesudah): `--release` 100 int 0,12 → 0,10 s, 1.000 int
    1,55 → 0,09 s, 4.000 int 7,83 → 0,11 s, 20.000 int 46,5 → 0,16 s;
    debug (Cranelift) sudah cepat dan tetap: 4.000 int 0,13 → 0,11 s,
    20.000 0,28 → 0,21 s. Program uji dengan sembilan jenis elemen dan
    loop: keluaran dan `HEX_STATS` sama persis dengan sebelumnya di kedua
    backend. Test: snapshot IR `long_literals_of_constants_are_tables`
    (tabel untuk int, string dan konstruktor; 64 elemen dan tuple tidak),
    e2e `a_long_literal_of_constants_is_a_new_array_each_time` (semua
    jenis elemen, literal di loop dan di fungsi yang dipanggil berulang,
    array diubah dan di-`push` tanpa mengubah salinan lain,
    `HEX_LEAK_CHECK`) dan `a_long_literal_of_constants_builds_in_seconds`
    (20.000 int di bawah 20 detik; sebelumnya 46 detik di `--release`),
    keduanya di kedua backend. `bench/check.sh --stats-only` tanpa
    selisih. Runtime: `hex_array_from` baru di `array.rs`. `cargo test
    --workspace` di macOS lolos (1.202). Linux arm64 `--quick` (Docker):
    semua lolos kecuali `git::tests::a_remote_repository_is_read_with_git`
    (T190), yang gagal di worktree mana pun di Docker karena file `.git`
    worktree menunjuk path macOS (`fatal: not a git repository`), bukan
    karena T256; sisa test `hex-types` sesudahnya dijalankan tersendiri
    dan lolos.
- [x] **T258: Field elemen array dibaca dan diubah tanpa `inc`/`dec`
  elemennya** (D280, D308), sesudah T248 karena menyentuh jalan tulis yang
  sama.
  - **Terukur (T229, `bench/records`):** `update` (`xs[i].y = (xs[i].y +
    xs[i].x) % 1000`) 148 instruksi per record (Rust 7,9, Go 17), waktu
    8,6x Go, dengan 2 `inc` dan 2 `dec` record per elemen per putaran
    (`records.update.hex.inc` 400.000 untuk 100.000 record × 2). `sort`
    63 `inc`/`dec` per record (`records.sort.hex.inc` 12.615.056).
    `Array.find` pada record (2 inc/dec per elemen, "di bawah garis")
    sebabnya sama.
  - **Usulan:** `xs[i].f` yang hanya dibaca meminjam elemen tanpa
    `inc`/`dec`; `xs[i].f = v` menulis ke record sesudah cek unik array
    dan record, tanpa memegang hitungan tambahan; argumen record ke
    closure yang tidak menyimpannya dipinjam.
  - **Target:** `records.update.hex.inc` 0 (dari 400.000) dan
    `records.sort.hex.inc` turun paling sedikit 90%; bersama T248,
    `update` paling lambat 3x Go (sekarang 8,6x).
  - **Test:** semua test array dan copy-on-write yang ada lolos tanpa
    diubah; test baru: record yang juga dipegang di luar array (`let p =
    xs[i]`, lalu `xs[i].y = 1`: `p.y` tetap), field elemen dibaca lalu
    array diubah, elemen dibaca sebagai nilai lalu disimpan, array di
    dalam `Shared` dan arena; `HEX_LEAK_CHECK` bersih. A/B instruksi
    dengan `bench/records/run.sh` (bagian update dan sort),
    `bench/check.sh --stats-only` (turunnya hitungan dicatat dengan
    `--update`), Linux arm64 `--quick`.
  - **Catatan hasil (2026-12-02, macOS arm64, Apple M3 Pro, mesin
    sibuk; keputusan D308):** sebabnya terbukti dari IR `--release`
    sebelum kode diubah, dan berbeda sedikit dari dugaan:
    - **Baca:** `xs[i].y` diberi `reset` oleh reuse (T84), karena
      sesudahnya ada konstruktor salinan record (cabang copy-on-write
      yang menyalin); `reset` mengubah variabel itu, jadi R17 tidak bisa
      meminjamkannya. `xs[i].x`, yang tidak di-`reset`, sudah `peek`.
    - **Tulis:** jalan copy-on-write mengambil record dari array dengan
      `element` (+1) lalu `dec xs[i]` (−1).
    - **`sort`:** 63 `inc` per record = 3 per perbandingan (closure dan
      dua elemen yang diberikan ke `call closure`, sekitar 15,7
      perbandingan per record) + 1 per record per pass dari `push` di
      `toSorted` (17 pass). Peminjaman saja hanya bisa menghapus bagian
      pertama, jadi targetnya menjadi sekitar 70–75% (D308 (d)).

    Yang berubah (`crates/hex-codegen`):
    - **`rc.rs`, reuse:** nilai yang dibaca dari field atau elemen
      objek yang masih hidup di tempat nilai itu mati, atau dari rantai
      bacaan seperti `st.items[k]`, tidak di-`reset`: induknya
      memegangnya, jadi ia tidak pernah unik. R17 lalu meminjamkannya.
    - **`rc.rs`, `take_over_parts`:** sesudah penghitungan, `p = element
      a[i]` yang langsung diikuti `dec a[i]` (juga field dan `dec`
      field) menjadi `p = peek a[i]`: `p` mengambil alih referensi slot,
      yang memang kosong sampai bagian itu dikembalikan.
    - **`inline.rs`:** parameter kode closure disimpulkan seolah
      dipanggil menurut nama (`Modes::infer_as_called`): kode closure
      yang di-inline membaca argumen yang hanya dibacanya di tempat,
      bukan salinan yang dihitung (`find`, `filter`, `map`).
    - **`inline.rs`, `Specs` (D308 (a), `--release`):** fungsi yang
      terlalu besar untuk di-inline (sampai 1.024 pernyataan), yang
      memanggil parameter closure-nya dan diberi closure yang dibuat di
      pemanggil, dipanggil dalam salinan untuk kode closure itu; di
      salinan, closure dipanggil menurut nama lewat salinan kodenya,
      yang tidak pernah dipanggil lewat alamat, sehingga parameternya
      disimpulkan dipinjam (T82). Satu salinan per (fungsi, parameter,
      kode).

    `bench/records/run.sh` (juta instruksi, terkecil dari dua run;
    per record per putaran dikurangi satu build, dalam kurung):

    | Bagian | Sebelum | Sesudah | Go |
    | --- | ---: | ---: | ---: |
    | update × 200 | 1.999,1 (98) | 640,9 (30,6) | 356,1 (17,1) |
    | sort × 20 | 6.401,5 (3.186) | 3.154,1 (1.562) | 1.450,6 (718) |
    | `map` lalu `filter` × 100 | 3.832,2 | 3.226,0 | 513,6 |
    | string × 100 | 3.755,5 | 3.360,8 | 1.759,4 |

    Waktu `update` 97,8 → 43,5 ms (Go 18,6; 2,3x Go, termasuk build,
    target 3x), `sort` 310 → 195 ms (Go 164). Hitungan `HEX_STATS`
    (dicatat dengan `--update`): `records.update.hex.inc` 400.000 → 0,
    `records.sort.hex.inc` 12.615.056 → 3.400.004 (−73%; sisanya `push`
    per pass, ke T259), `records.mapfilter.hex.inc` 600.005 → 200.005,
    `records.strings.hex.inc` 400.002 → 200.002; yang lain sama.
    `bench/micro` (juta instruksi, sebelum → sesudah): `cow/arrRec`
    2.027,6 → 685,9 (rasio Go 5,9x → 1,9x, keduanya dikurangi hello
    world), `cow/nested` 3.286,5 → 1.287,2, `cow/nestedPush` 3.416,2 →
    2.072,7, `cow/closure` 1.906,6 → 1.399,1, `arr/grid` 1.220,5 →
    840,4, `arr/find` 5.005,8 → 4.008,0, `arr/sortInt` 1.741,3 → 976,1
    (`inc` 18,7 juta → 0: closure tidak lagi dihitung per perbandingan),
    `arr/sortRec` 2.291,3 → 1.301,0, `arr/sortStr` 1.435,0 → 957,5;
    program `arr` lain sama. Test baru: e2e
    `element_fields_are_read_and_changed_without_counting` (record yang
    juga dipegang di luar array, field dibaca lalu array diubah, elemen
    disimpan sebagai nilai, record di record, arena, `Shared`, dua task;
    `HEX_LEAK_CHECK`) dan IR
    `a_release_build_reads_and_changes_element_fields_without_counting`
    (`update` tanpa `inc`/`reset`, `find` yang di-inline, salinan
    `toSorted`). Tiga snapshot IR debug berubah hanya `field` + `dec` →
    `peek`. `cargo test` penuh lolos kecuali tiga test yang membangun
    crate native dan gagal karena DNS `index.crates.io`; ketiganya lolos
    saat diulang. Linux arm64 `--quick` lolos (1.151 test).
- [x] **T259: Biaya panggilan pembanding `Array.sort`** (D280, D318).
  - **Terukur (T229):** sort 100.000 record menurut satu field 4.390
    instruksi per record (Go 711, Rust 280), sekitar 250 instruksi per
    perbandingan (Go sekitar 42); waktu 2,6x Go, 10,8x Rust. Survei di
    atas menilai `sort` sudah baik, tetapi itu untuk `int`; untuk record
    selisihnya ada di panggilan pembanding, bukan di tata letak.
  - **Sebab:** belum diukur per bagian; tugas dimulai dengan A/B kecil
    yang memisahkan panggilan closure lewat pointer dari runtime,
    `inc`/`dec` argumennya (bagian T258), dan `compare` generik di
    dalamnya.
  - **Sesudah T258 (2026-12-02, D308):** di `--release` pembanding
    dipanggil menurut nama dalam salinan `toSorted`, dengan closure dan
    kedua elemennya dipinjam. `records.sort.hex.inc` 12.615.056 →
    3.400.004; `sort` × 20 6.401,5 → 3.154,1 juta instruksi (1.562 per
    record per putaran, Go 718), 310 → 195 ms (Go 164, 1,2x);
    `arr/sortInt` 1.741,3 → 976,1. Sisa `inc`/`dec` adalah satu per
    record per pass dari `into->push(from[i])` di `toSorted` (17 pass
    untuk 100.000 record), milik algoritmenya (D308 (d)).
  - **Target:** `records.sort` paling lambat 1,5x Go (sekarang 2,6x),
    tanpa memperlambat `arr/sortInt` di `bench/micro`.
  - **Test:** test `sort` dan `toSorted` yang ada lolos tanpa diubah
    (urutan stabil, pembanding yang terbalik); test baru: `panic` di
    pembanding hanya menghentikan task-nya dan array tidak rusak,
    pembanding yang menangkap variabel `mut`, array di dalam `Shared`.
    A/B dengan `bench/records/run.sh` (bagian sort) dan `bench/micro`,
    `bench/check.sh --stats-only`, Linux arm64 `--quick`.
  - **Sebab, per bagian** (2026-12-03, A/B dengan salinan `toSorted`
    sebagai fungsi pengguna, 100.000 record × 20, angkanya di D318): dari
    3.154 M instruksi, panggilan pembanding sekitar 9%, `compare` generik
    0; yang besar adalah `push` ke array baru setiap pass dengan alokasi
    dan pelepasannya (sekitar 450 M), jumlah pass (17), dan `inc`/`dec`
    elemen (sekitar 380 M).
  - **Yang diubah (D318 (a), hanya `lib/core/Array.hex`):** `toSorted`
    mengurutkan potongan 8 elemen dengan insertion sort (elemen hanya
    maju melewati yang lebih besar sungguhan, jadi tetap stabil), lalu
    menggabung potongan berpasangan dari satu buffer ke buffer lain,
    ditulis per indeks; kedua buffer bertukar setiap pass, jadi seluruh
    sort memakai dua array. Perbandingan, urutan hasil dan kestabilan
    sama; `xs` tidak pernah berubah (salinan-saat-tulis), juga kalau
    pembanding panic di tengah pass.
  - **Angka** (`--release`, macOS arm64; `bench/records/run.sh` bagian
    sort, compiler sebelum dan sesudah; `bench/micro/arr` lewat `m.sh`):

    | | sebelum | sesudah | Go |
    |---|---:|---:|---:|
    | `sort × 20`, ms | 185,6 | 141,4 | 163,5 |
    | `sort × 20`, juta instruksi | 3.167,3 | 2.469,6 | 1.446,5 |
    | per record per putaran | 1.584 | 1.235 | 723 |
    | `records.sort.hex.inc` / `dec` | 3.400.004 / 3.500.042 | 3.541.312 / 3.641.320 | |
    | `records.sort.hex.allocated` | 100.036 | 100.006 | |
    | `arr/sortInt` 1.000.000, juta instruksi / ms | 976,3 / 111,5 | 940,6 / 107,9 | |
    | `arr/sortInPlace` 1.000.000, juta instruksi | 976,2 | 940,5 | |
    | `arr/sortStr` 300.000, juta instruksi | 959,9 | 847,2 | |
    | `arr/sortRec` 500.000, juta instruksi | 1.312,4 | 1.105,7 | |

  - **Target:** menurut waktu **tercapai**: `records.sort` 0,86x Go
    (sebelumnya 1,13x di run yang sama; 2,6x saat T229). Menurut
    instruksi **belum**: 1,71x Go, bukan 1,5x. `arr/sortInt` tidak
    melambat (−3,7% instruksi, −3% waktu). `inc`/`dec` naik 4% (satu
    pasang per elemen yang ditulis ke buffer, dulu `push` lalu pelepasan
    array lama); baseline stats darwin-arm64 diperbarui untuk itu,
    baseline Linux (masih sebelum T258) menunggu cek penuh akhir fase.
    Sisa selisih instruksi adalah `inc`/`dec` satu per elemen per pass:
    hanya D318 (c) (sort indeks untuk elemen yang dihitung, lewat
    intrinsik) atau (d) (memindah tanpa hitungan, IR baru) yang
    menghapusnya; keduanya tidak dijadikan tugas sekarang.
  - **Test:** test `sort`/`toSorted` yang ada lolos tanpa diubah (yang
    ada hampir semua 8 elemen atau kurang, jadi hanya insertion sort).
    Baru, e2e `sort_is_stable_and_a_panic_in_its_comparator_changes_nothing`
    (kedua backend, HEX_LEAK_CHECK): panjang 0–70, 127–129, 1.000 dan
    4.097 dengan banyak kunci sama, dicocokkan dengan sort stabil biasa,
    naik dan turun, juga hasil yang diurutkan lagi; panic di pembanding
    di potongan insertion dan di pass merge, pada array yang dipegang di
    luar task dan yang milik task sendiri; `Shared.modify` yang
    pembandingnya panic meninggalkan nilai lama, lalu `sort` di dalam
    `Shared`; pembanding yang membaca dan mengubah variabel `let mut`.
- [x] **T260: `Html.css`, `safeUrl` dan escape lebih cepat** (library
  dan satu fungsi runtime, tanpa compiler). Diukur sesi perencana
  2026-12-01: halaman dengan head, nav, hero, 50 baris dari array record
  dan footer makan
  4,57 M instruksi dan 6.299 alokasi per render, sekitar 98% biaya satu
  request halaman (`Http` plaintext sekitar 90 k).
  - **Yang diubah:**
    - `Css.declarations` mendorong hanya field yang ada, satu `switch`
      per field, tanpa array ~85 `option` dan tanpa fungsi sebagai nilai
      (fungsi bernama yang dipakai sebagai nilai menjadi closure baru di
      setiap panggilan: 44 alokasi per `Html.css`).
    - `Hex`, `Var` dan nama atribut (`Attr.custom`) diperiksa per byte
      lewat `Bytes`, tanpa array karakter; `Html.css` memakai
      `Attr.style`.
    - `safeUrl` hanya membaca bagian sebelum `:` pertama, dan hanya kalau
      bagian itu 8 byte atau lebih (`vbscript`).
    - `attributeText`, `Css.inline` dan `Css.sheet` menumbuhkan satu
      string di tempatnya, tanpa array dan `join`.
    - Runtime: `String.indexOf`/`includes` dengan jarum satu byte memakai
      `memchr` (sudah ada lewat `regex`), tanpa persiapan pencarian
      substring. Escape tetap tiga sampai lima `includes`: satu lintasan
      di Hex butuh akses byte pada string, yang belum ada.
  - **Angka** (`--release`, macOS arm64, instruksi per putaran dari
    selisih dua jumlah putaran; `bench/micro/html2/per.sh`):

    | mode | sebelum | sesudah |
    |---|---|---|
    | halaman, semua saat jalan | 4,40 M, 6.131 alokasi | 1,99 M, 4.127 |
    | halaman, bagian konstan sekali | 2,41 M, 3.283 | 1,31 M, 2.533 |
    | `Html.css` (4 field) | 33,2 k, 47 | 11,0 k, 25 |
    | `Attr.href` | 8,7 k, 5 | 0,44 k, 0 |
    | `Html.Css.sheet`, 30 aturan | 1,05 M, 1.526 | 0,45 M, 702 |
    | `<div class="row"></div>` | 6,9 k, 13 | 5,4 k, 11 |

  - Keluaran sama byte per byte: snapshot `Html`, `Html.Css`, `Attr`, e2e
    htmx dan `docs_site` tidak diubah, dan program ukurnya mencetak hal
    yang sama dengan compiler lama. Test baru `html_attribute_checks_read_bytes`
    (e2e): skema dengan tab dan CR, `vbscript:`, `:` sesudah 8 byte, nama
    atribut, `Hex` dan `Var` di luar ASCII, dengan keluaran dan panic
    yang dicocokkan dengan library sebelum T260.
- [x] **T261: `Html`/`Html.Css` yang konstan dihitung sekali** (D295
  opsi (C), sesudah T260). Di build `--release`, panggilan fungsi murni
  dengan argumen konstan (literal, constructor, array literal, dan
  panggilan murni lain dari konstan) dihitung saat pertama kali dicapai
  dan disimpan di slot runtime sebagai nilai immortal; panic tetap panic
  saat jalan, di tempat yang sama. Pass `crates/hex-codegen/src/once.rs`
  sebelum inlining; slot `hex_once_*` di `crates/hex-runtime/src/once.rs`.
  - **Angka** (`bench/micro/html2/per.sh`, per putaran):

    | mode | sesudah T260 | sesudah T261 |
    |---|---|---|
    | halaman, semua saat jalan | 1,99 M, 4.127 alokasi | 1,34 M, 2.462 |
    | halaman, bagian konstan sekali | 1,31 M, 2.533 | 1,29 M, 2.377 |
    | `Html.Css.sheet`, 30 aturan dari `flatMap` | 0,45 M | 0,45 M |

    `Html.css` dengan record literal di fungsi render: 11 k instruksi dan
    25 alokasi menjadi sekitar 0,4 k tanpa alokasi. Panggilan yang ditulis
    langsung di `main` tidak disimpan (`main` jalan sekali), jadi mode
    `css`, `cssattr` dan `href` program ukur tidak berubah.
  - **Batas:** `main` dan fungsi lain yang dimulai runtime tidak diubah,
    dan nilai yang mencapai lebih dari 1.024 objek tidak disimpan (slotnya
    mencatat itu, dan panggilannya dihitung setiap kali seperti dulu):
    tanpa itu, `make(20)` di test RC menjadi sejuta objek immortal.

  - **Test:** e2e `constant_values_are_computed_once_in_a_release_build`
    (keluaran sama dengan build debug, delapan task yang alokasinya tidak
    tumbuh dengan jumlah putaran, nilai pertama dari `Arena.scope`,
    panic konstan sama dua kali dan di `main` dengan status 101), IR
    `a_release_build_computes_a_constant_pure_call_once` (argumen
    variabel, fungsi yang menulis ke konsol, dan hasil `int` tidak
    berubah), dan test runtime slot. `bench/check.sh --stats-only` tanpa
    selisih. `arena_scope_frees_in_one_step` sekarang memeriksa `freed +
    immortal == allocated`: di build `--release` `build(2)` dan `build(1)`
    di dalam closure disimpan.
  - **Belum:** error compile untuk panic konstan (D295 (A)), dan
    `toString` pohon konstan (masih dihitung tiap render).
- **Di bawah garis, tanpa tugas:** panggilan closure (1 inc/dec per
  panggilan; tiga closure bersarang 5,1x Go), `Array.find` pada record
  (2 inc/dec per elemen), `Html.toString` (2,8x Go), `while` (4,6
  instruksi lebih per iterasi daripada `for`), dan start program (29
  juta instruksi; Go 18 juta).
- **Dari survei yang sama, bukan performa:**
  - `docs/spec/overview.md` ("Data layout") menulis `Map` dan `Set`
    sebagai B-tree; reference §7 dan kodenya tabel hash berurutan
    sisip. Belum dibetulkan; perlu dipastikan mana yang dimaksud.
  - Baris yang diawali `-` menyambung baris sebelumnya (`while ... { }`
    lalu `-1`); reference §3 hanya menjanjikan sebaliknya untuk `|`.

### F6. SQL bertipe (D102)

**Selesai; cek penuh akhir fase lolos (2026-11-26):** Linux penuh di
arm64, Linux x86-64 (diemulasi) dengan sifat emulator yang sama dengan F1
dan F2, dan `bench/check.sh` penuh di macOS tanpa regresi; baseline macOS
mendapat baris `Query` dan `Iter` (lihat "Cek akhir fase F6" di
`docs/bench/m6.md`). Selisih `Query` di SQLite diterima (T184).

Dari review (D137): penerjemah `Query` ke SQL tetap di compiler dan
SQL tetap dibuat saat build, tetapi sebagai modul sendiri
(`hex-types/src/query`) yang hanya memakai lapisan refleksi D112. Tidak
ada pengetahuan SQL di checker atau codegen di luarnya. Setiap dialek
ada di belakang satu antarmuka: tipe kolom, kutipan nama, bentuk
`returning`, dan DDL untuk T183. T179 membuat lapisan refleksi dan
antarmuka dialek itu; T180–T183 hanya memakainya. Test tambahan: satu
dialek tiruan di test, untuk membuktikan dialek baru tidak menyentuh
penerjemah.

Dari D140: dialek tidak lagi dipilih saat jalan atau dari `hex.toml`.
Yang menjalankan query menerima `Sql.t<'d>`, jadi dialeknya diketahui
saat generik dijadikan konkret di `hex-codegen`. Penerjemahan menjadi
dua langkah: pohon tanpa dialek saat cek tipe, lalu teks SQL per dialek
lewat antarmuka dialek. Ini belum dibuktikan, jadi T180 dimulai dengan
percobaannya. Tabel dikelompokkan dalam skema yang ditulis di kode
(T183), dan program bisa menjalankan migration sendiri (T228). F6
dikerjakan sesudah T226, karena memakai `Sql.t<'d>`.

- [x] **T179: `@deriving(Query.Table)`** (D102; ejaan D151, sesudah
  T236): nilai `Query.table<'a>`, atribut `@Query.Table.*` (biasanya
  pendek, `@primary`, D177), tipe kolom per dialek, tipe insert, dan
  `@references`. Lapisan refleksi memenuhi lima syarat D150 poin 5.
  Varian dengan data dan record bersarang adalah error. Ditulis di atas
  lapisan refleksi internal (D112): field, atribut, varian dan tipe
  payload, untuk dibuka ke pengguna di M7. Berdiri sendiri (D153):
  `Query` membaca dan menulis baris lewat aturan kolom `Query.Table`,
  tanpa `@deriving(Sql)`; `userToSql` dan `Sql.rows` hanya ada kalau
  `@deriving(Sql)` juga ditulis. Test: snapshot DDL untuk Postgres dan
  SQLite, snapshot error, dan satu tabel dengan `Date.t` yang hanya
  menulis `@deriving(Query.Table)`.

  Catatan hasil (2026-11-25):
  - **Nama:** `Query.Table`, yaitu trait `Table` di `lib/hex/Query.hex`
    (`hex/query`), seperti `Http.Route`. Menurut D151 dan D171, derive
    dinamai dengan trait atau modul yang mendeklarasikannya. `Table`
    saja butuh modul atau trait prelude yang tidak ada di spec, dan
    `lib/core` tidak boleh menyebut `hex/query`. Ejaan lama
    `@deriving(table)` dan `@table.*` menyebut ejaan baru.
  - **Hasil:** `impl Query.Table` (operasi `table`, yaitu
    `Query.tableOf`, dengan nilai yang dihitung saat compile: nama dan
    kolom). Di samping tipe ada dua nama baru: nilai tabel (`users`,
    `Query.table<user>`) dan tipe insert (`userInsert`, atau `insert`
    untuk `type t`). Field yang bisa diisi database (nullable, `@uuid`,
    `@default`) opsional di tipe insert.
  - **Lapisan refleksi** (tingkat 3, `Capability::NewTypes`):
    - `Deriver::new_names` dipanggil resolver sebelum cek tipe, dan
      `Derived::types` memberi field tipe baru;
    - checker mencatat `Checked::tables`, `derived_types` dan
      `derived_values`, dan codegen menurunkan nilai baru ke nilai yang
      dihitung;
    - argumen atribut baru: `ArgKind::Literal` (`@default(Active)`) dan
      `ArgKind::Type` (`@references(user)`, di-resolve seperti tipe,
      dengan bentuk tipe sasarannya);
    - bentuk tipe baru: `TypeShape::Date`, `Variant`, `Record` dan
      `Unknown`.
  - **`hex-types/src/query`** (D137): `table.rs` berisi derive dan
    deskripsi tabel tanpa dialek. `dialect.rs` berisi trait `Dialect`
    (kutipan, tipe kolom, isi otomatis, check, literal, `returning`),
    Postgres dan SQLite, dan `create_table` yang ditulis sekali. Dialek
    tiruan di test hanya mengisi trait itu.
  - **Spec:** reference §8 (tabel Deriving, paragraf dan contoh dengan
    atribut pendek) dan stdlib §6 (tabel modul, contoh, Tables, Columns,
    Inserting).
  - **Test:**
    - unit test di `query/table.rs` dan `query/dialect.rs` (dialek
      tiruan);
    - snapshot `query__postgres_ddl` dan `query__sqlite_ddl` (semua
      atribut, enum, referensi ke diri sendiri, `bytes`, `Date.t`);
    - snapshot `query__the_reference_example_checks`: contoh reference §8
      dibaca dari spec, dicek tipenya, dan ditulis DDL-nya;
    - snapshot `check__tables_have_their_names_and_types`,
      `check__table_errors` dan
      `check__table_names_clash_and_old_spellings`;
    - e2e `a_table_with_a_date_needs_only_its_derive`.

    DDL kedua dialek juga dijalankan di SQLite 3.51 dan Postgres 17
    (Docker): UUID dibuat, default terisi, dan `maxLength` menolak.
  - **Rincian diusulkan:** D179 (nama, tingkat 3, nama tabel dan kolom,
    tipe kolom per dialek, tipe insert, atribut, `@references`). Yang
    perlu jawaban: auto-increment, `@default` untuk `Date.t`,
    `~onDelete`, dan tabel `type t`.
  - **Cek** (2026-11-25, macOS): `cargo fmt`, `cargo clippy` dan
    `cargo test` penuh lolos (935 test), termasuk e2e (dengan contoh
    `m1`, `todo-api`, `m4` dan `m5`) yang diulang dengan `--release`
    (LLVM). Codegen tersentuh (nilai yang dihitung untuk
    `Query.tableOf` dan nilai turunan), jadi `bench/check.sh
    --stats-only` dijalankan dengan `target/release/hex` baru: tidak ada
    regresi. Runtime tidak tersentuh, jadi cek Linux tidak perlu.
- [x] **T180: `Query` dan penerjemahan lambda** (D102, D140 rincian 5):
  - Lebih dulu, percobaan kecil: satu `Query.filter` yang dijalankan
    lewat `Postgres.t`, `Sqlite.t` dan fungsi generik `Sql.t<'d>`
    memberi teks SQL yang benar per dialek, juga dari cache compile
    (D69). Kalau tidak jalan, berhenti dan tanya sebelum sisanya.
  - Lambda menjadi pohon tanpa dialek saat cek tipe; teks SQL ditulis
    per dialek yang dipakai program untuk menjalankan query.
  - Fungsi: `filter`, `sortBy`, `take`, `skip`, `map`, `first`,
    `count` dan `exists`.
  - Ekspresi yang bisa diterjemahkan sesuai D102; variabel luar menjadi
    parameter.
  - Ekspresi yang tidak bisa diterjemahkan memberi error yang menunjuk
    ekspresinya; kalau hanya satu dialek yang tidak bisa, error-nya
    menyebut dialek itu.
  - Semantik Hex dijaga: `option ==` dan `nulls last`.

  Test: snapshot SQL per dialek, snapshot error, dan hasil yang sama
  dengan versi `Array` untuk data acak (sekalian memakai `-fuzz` T138).

  Catatan hasil (2026-11-25):
  - **Percobaan awal lolos.** Satu `Query.filter` yang dijalankan lewat
    `Postgres.t`, `Sqlite.t` dan fungsi generik `(db: Sql.t<'d>)` memberi
    `where "age" >= $1::bigint` dan `where "age" >= ?1`. Hasilnya tetap
    benar saat dibangun ulang dari cache: lambda yang diubah, atau
    literal sepanjang yang lama, memberi SQL baru, dan versi awal memberi
    binary yang sama persis.
  - **Dua langkah** (D140 rincian 5):
    - saat cek tipe, setiap rangkaian `Query.*` dibaca menjadi query
      tanpa dialek (`query/tree.rs`) dan dicatat di `Checked::queries`;
    - nilai `query<'a>` saat jalan berisi nomor query dan parameternya;
    - `Query.sqlOf(db, nomor, first)` menjadi satu fungsi per dialek,
      dipilih dari tipe `db` sesudah monomorphization. Isinya ditulis
      sesudah semua fungsi diturunkan, dengan teks setiap query dari
      `query/sql.rs` lewat trait `Dialect`;
    - lambda tidak pernah diturunkan.
  - **Lapisan refleksi** (tingkat 4, `reflect/lambda.rs`,
    `Capability::ReadLambdas`): sebuah `Reader` menyebut modul dan
    fungsinya. Checker (`check/lambdas.rs`) memberinya setiap panggilan
    terluar sebagai pohon polos, dan mengubah laporannya menjadi
    diagnostik di ekspresinya. Aturan `Query` ada di `query/lambdas.rs`.
    Codegen (`lower/query.rs`) hanya membangun nilai query, memilih
    fungsi dialek, dan membaca baris menurut posisi.
  - **Fungsi:**
    - `filter`, `sortBy` (dengan `Query.Asc` atau `Query.Desc`), `take`,
      `skip` dan `map` membangun query;
    - `count` dan `exists` membangun query satu baris;
    - `Query.all` dan `Query.first` menjalankannya. Keduanya dibuat
      minimal untuk test; sisanya di T182.
    - `table<'a>` adalah `query<'a>`, dan nilai tabel adalah query semua
      barisnya.
  - **Contoh:** `people->Query.sortBy(p => p.name, Query.Asc)->Query.take(n)
    ->Query.filter(p => p.age > 1)` menjadi, untuk Postgres:

    ```sql
    select "id", ... from (select "id", ..., "name" as "order.0"
      from "people" order by "name" collate "C"
      limit greatest($1::bigint, 0)) as "q1"
    where "age" > 1 order by "order.0" collate "C"
    ```

    SQLite menulis query yang sama dengan `?1`, `max(...)` dan tanpa
    `collate`.
  - **Yang tidak bisa diterjemahkan** menjadi error di ekspresinya, yang
    menyuruh memanggilnya sesudah `Query.all`. Termasuk di sini:
    - fungsi selain `String.startsWith`, `endsWith`, `includes`,
      `toLowerCase`, `Option.isSome` dan `isNone`;
    - `if`, `switch`, blok, array dan `%` untuk float;
    - lambda yang tidak ditulis di panggilannya, dan arah urut dari
      variabel;
    - nilai luar yang bukan tipe kolom;
    - query dari nilai, dan `Query.find`, yang menunggu T181;
    - `Query.f` yang dipakai sebagai nilai.

    Yang tidak bisa ditulis oleh satu dialek menjadi error saat build
    yang menyebut dialek itu, dibuktikan dengan dialek tiruan. `Query`
    pada database tanpa dialek adalah error di pemanggilannya.
  - **Rincian diusulkan:** D180 (bentuk saat jalan, dialek yang ditulis,
    rangkaian, parameter, urutan `option`, varian dan string,
    aritmetika, eksekusi minimal). Yang perlu jawaban: urutan `None`
    (Hex menaruhnya paling awal, padahal plan menulis `nulls last`),
    `Query.Desc` di contoh spec, `first`/`count`/`exists`, dan
    `toLowerCase` di luar ASCII.
  - **Test:**
    - `query__queries_per_dialect` (snapshot SQL Postgres dan SQLite);
    - `query__first_has_one_row`, `query__query_errors` dan
      `query__an_error_of_one_dialect_names_it` (dialek tiruan);
    - `check__tables_have_their_names_and_types`, yang sekarang
      menampilkan `Query.query<user>`;
    - e2e `queries_are_written_for_the_dialect_of_the_database`
      (percobaan awal, juga dari cache) dan
      `a_query_needs_a_database_with_a_dialect`;
    - `queries_give_what_arrays_give`: `hex test -fuzz` 1000 kali di
      SQLite atas `tests/query_cases/people.hex`, berisi filter dengan
      option, varian, string dengan karakter `like`, urutan, `take` dan
      `skip` sebelum filter, `map`, `count`, `exists` dan `first`. Bug
      yang sengaja disuntik ke versi `Array` ditemukan dalam 3–59
      input;
    - `postgres_queries_give_what_arrays_give`: query yang sama di
      PostgreSQL 17 atas 200 set baris, lewat `scripts/postgres.sh`.
  - **Cek** (2026-11-25, macOS):
    - `cargo fmt`, `cargo clippy` dan `cargo test` penuh lolos (941
      test), termasuk e2e (dengan contoh `m1`, `todo-api`, `m4` dan `m5`)
      yang diulang dengan `--release` (LLVM);
    - dua test server e2e gagal sekali karena lingkungan (port sudah
      dipakai, dan `EINVAL` alih-alih `ECONNREFUSED`), lalu lolos saat
      diulang dengan kedua backend;
    - test Postgres lolos di PostgreSQL 17 (Docker);
    - codegen tersentuh, jadi `bench/check.sh --stats-only` dijalankan
      dengan `target/release/hex` baru: tidak ada regresi;
    - runtime tidak tersentuh, jadi cek Linux tidak perlu.
- [x] **T181: Join dan query dinamis** (D102):
  - `Query.find` di dalam `map` menjadi `left join` (atau `inner join`
    untuk referensi yang wajib);
  - kondisi selain primary/unique adalah error;
  - query yang disusun bersyarat dirakit saat jalan dari potongan yang
    sudah dikompilasi.

  Test: snapshot SQL, dan jumlah query yang dijalankan (tanpa N+1).

  Catatan hasil (2026-11-25; rinciannya diusulkan di D183):
  - **Join.** `Query.find(table, f)` hanya di lambda `map`, dengan `f`
    satu `==` antara primary key atau kolom `@unique` yang tidak opsional
    dan nilai dari baris `map`, dari luar, atau literal. Tipenya
    `option<'a>`, seperti contoh stdlib §6. SQL-nya `inner join` kalau
    kolom wajib yang `@references` ke key itu dibandingkan, selain itu
    `left join` (juga ke tabel yang sama). Dengan join, setiap kolom
    ditulis dengan nama tabelnya; select tanpa join tidak berubah.
  - Baris yang ditemukan dibaca menurut posisi: key-nya dulu (NULL berarti
    `None`), lalu kolomnya. Ia dipakai utuh: field-nya, `==` dan
    `sortBy` atasnya adalah error yang menyuruh membacanya sesudah
    `Query.all`.
  - **Query dari nilai.** Rangkaian boleh dimulai dari query yang dihitung
    program (`let mut q` yang diubah `if` atau `switch`, parameter, atau
    `(if c { users } else { ... })->Query.take(3)`). Lapisan
    refleksi memberi node `Built` dengan layout baris dari tipenya. Query
    itu menjadi subquery yang kolomnya dinamai path daun barisnya, dengan
    `"#order"` (`row_number()` menurut urutannya), jadi urutannya tetap.
  - `query<'a>` mendapat `queryInner`: nomor dan parameter query
    dasarnya. Setiap query punya teks keempat (`sqlOf` mode 3) dengan
    lubang untuk nomor parameter dan untuk query di dalamnya, hanya kalau
    program punya query dari nilai. `Query.textOf` merakitnya saat jalan;
    query yang ditulis dari tabelnya tetap satu konstanta. Query tulis
    sebagai dasar memberi `Error(Sql.Decode(...))` saat jalan.
  - **Untuk T240:** subquery (`From::Select`, `From::Value`), select di
    dalam dengan kolom bernama path (`Writer::inner`) dan join siap
    dipakai; T240 cukup menambah ekspresi `in (select ...)`.
  - **Pertanyaan di D183:** tipe `find` untuk referensi wajib (`option`
    seperti spec, atau `'a` seperti D102), dan key `@unique` opsional
    (error, atau `=` yang tidak cocok dengan `None`).
  - **Test:**
    - `query__joins_per_dialect`, `query__the_stdlib_example_checks` (contoh
      stdlib §6, sekarang `inner join`), `query__queries_built_on_values`
      (dengan teks di dalam query lain) dan `query__join_errors`;
      `query__query_errors` menunjukkan query sebagai nilai di lambda;
    - e2e `queries_join_and_are_built_while_running`
      (`query_cases/joins.hex` di SQLite): join wajib, opsional, ke tabel
      yang sama dan lewat kolom unik, `Date.t` di baris yang ditemukan,
      halaman dari `if` dan `switch`, `count`, `exists` dan `first` atas
      query dari nilai, `if` di dalam rangkaian, `Cascade` dan `SetNull`,
      dan query tulis sebagai
      dasar. Database yang menghitung statement-nya menunjukkan satu
      statement per query (tanpa N+1);
    - `postgres_and_sqlite_join_the_same_rows`: program yang sama di
      PostgreSQL 17 dan SQLite dengan baris yang sama, lewat
      `scripts/postgres.sh`.
  - **Cek:** `cargo fmt`, `cargo clippy` bersih; `cargo test` penuh 1163
    lolos (e2e juga dengan `--release`); `scripts/postgres.sh` dengan
    PostgreSQL 17 lolos; `bench/check.sh --stats-only` tanpa regresi;
    Linux arm64 `--quick` lolos.
- [x] **T239: Atribut `Query.Table` dari D179**, sebelum T182:
  - `type t` dengan `@deriving(Query.Table)` tanpa `@name` adalah error
    yang menyarankan `@name("...")` dengan nama dari modulnya; tipe lain
    tetap bernama seperti tipenya dalam snake case;
  - `@autoIncrement` pada `@primary` bertipe `int`: diisi database
    (`generated always as identity` di Postgres, `integer primary key`
    di SQLite) dan opsional di tipe insert;
  - `@defaultNow` pada field `Date.t`: `default now()` di Postgres dan
    `default CURRENT_TIMESTAMP` di SQLite, opsional di tipe insert;
  - `@onDelete(Cascade | SetNull | Restrict)` di samping `@references`,
    ditulis ke DDL; `SetNull` hanya untuk field nullable.
  
  Atribut baru masuk skema `Query.Table` di lapisan refleksi (bentuk
  pendek dan lengkap, D177 dan D178), dan reference §8 diperbarui. Test:
  snapshot DDL kedua dialek, snapshot error (`type t` tanpa `@name`,
  `@autoIncrement` di luar `int` primary, `@defaultNow` di luar
  `Date.t`, `SetNull` di field wajib), dan tipe insert yang memuat field
  opsional baru.

  Catatan hasil (2026-11-25; rinciannya diusulkan di D181):
  - Bantuan untuk `type t` tanpa `@name` memakai nama modul terdalam
    dalam snake case (`orderLines.hex` memberi `@name("order_lines")`).
  - `@autoIncrement` di SQLite adalah `integer not null primary key`,
    DDL yang sama dengan `int` primary biasa, karena SQLite selalu
    mengisi id baris.
  - `@defaultNow` di SQLite ditulis dengan `strftime` dalam format
    `Date.toISOString`, bukan `CURRENT_TIMESTAMP`, supaya sama dengan
    `Date.t` yang ditulis program (D102).
  - `@onDelete` memakai jenis argumen baru di lapisan refleksi
    (`ArgKind::Constructor`). Ia juga error tanpa `@references`, dan
    dengan aksi selain ketiganya.
  - DDL dicoba di SQLite 3.51 dan Postgres 17.12: penomoran, waktu,
    `set null`, `cascade` dan `restrict`.
  - Postgres menolak id yang diberi ke kolom `generated always`, padahal
    tipe insert membolehkannya. Ini diputuskan untuk T182 (D181
    pertanyaan (a)).
- [x] **T182: `insert`, `update`, `delete` dan eksekusi** (D102):
  `Query.all`, `first` dan `run` di atas `Sql.execute` (D95), dengan
  `returning`, di dalam `Sql.transaction`. Ketiganya menerima
  `Sql.t<'d>`, dan dialeknya dari tipe itu (D140 rincian 5); database
  driver pihak ketiga adalah error build di pemanggilannya. Dari D181:
  field `@autoIncrement` tidak ada di tipe insert (id selalu diberi
  database, sesuai `generated always`), dan `Sqlite.connect` menyalakan
  `pragma foreign_keys = on` supaya `@references` dan `@onDelete`
  berlaku seperti di Postgres. Test: CRUD
  yang sama di `hex/sqlite` dan `hex/postgres` (Docker), satu query yang
  dijalankan di keduanya dalam satu program, dan snapshot error untuk
  database tanpa dialek.

  Catatan hasil (2026-11-25; rinciannya diusulkan di D182):
  - `insert(table, row)`, `update(q, f)` dan `delete(q)` adalah pembuat
    query, terakhir di rangkaian. Checker memberi baris `insert` tipe
    insert tabelnya. `update` dan `delete` hanya sesudah `filter` pada
    tabel.
  - Baris insert adalah satu nilai, dan setiap field-nya parameter
    (lapisan refleksi: `Taken`, nilai atau field menurut path). Kolom
    yang diisi database ditulis `coalesce($n, default)`, jadi `None`
    berarti default dan satu teks SQL cukup.
  - Lambda `update` membaca `{...u, f: v}`, `_ => row` dan `f: ?opt`.
    Kolom `@autoIncrement` tidak boleh berubah.
  - Setiap tulisan memberi kembali barisnya (`returning`); `Query.run`
    memberi banyak baris yang ditulis (0 untuk select), lewat teks tanpa
    `returning`. `count` dan `exists` tetap pembuat query, dijalankan
    dengan `Query.first` (D180 (c)).
  - `Date.t` dikirim sebagai teks ISO, dan dibaca dari Postgres sebagai
    milidetik (`extract(epoch ...)`) dan dari SQLite sebagai teks ISO.
  - D181: field `@autoIncrement` keluar dari tipe insert, dan setiap
    koneksi SQLite menyalakan `pragma foreign_keys = on`.
  - **Test:** `query__writes_per_dialect` dan `query__write_errors`
    (snapshot SQL dan error), `check__tables_fill_in_numbers_and_times`
    (id tidak ada di tipe insert), `foreign_keys_hold` di runtime, e2e
    `queries_write_rows` (CRUD di SQLite: isi otomatis, transaksi,
    `Cascade`, `SetNull`, error unik dan foreign key, `Date.t`) dan
    `a_query_needs_a_database_with_a_dialect` (snapshot, juga `run`,
    tulisan dan fungsi generik), dan
    `postgres_and_sqlite_write_the_same_rows` (satu program menjalankan
    CRUD yang sama di PostgreSQL 17 dan SQLite, dengan baris yang sama,
    lewat `scripts/postgres.sh`).
  - **Cek** (2026-11-25, macOS):
    - `cargo fmt`, `cargo clippy` dan `cargo test` penuh lolos (951
      test), termasuk e2e yang diulang dengan `--release` (LLVM);
    - `scripts/postgres.sh` lolos di PostgreSQL 17 (empat test, termasuk
      CRUD di PostgreSQL dan SQLite dalam satu program);
    - `bench/check.sh --stats-only`: tidak ada regresi. A/B benchmark
      `db` tidak dijalankan: loop berwaktunya satu `select` lewat
      `Sql.execute` atas tabel tanpa foreign key, dan `pragma` hanya
      jalan sekali per koneksi;
    - runtime tersentuh: `scripts/linux.sh --quick` di Linux arm64 lolos
      (`CARGO_BUILD_JOBS=2`).
- [x] **T240: `update` dan `delete` sesudah `sortBy` atau `take`**
  (D182 (b)), sesudah T181: rangkaian seperti
  `users->Query.sortBy(u => u.createdAt)->Query.take(100)->Query.delete`
  ditulis `where <primary key> in (select <primary key> ... order by ...
  limit ...)` di kedua dialek, memakai subquery dari T181. Tabel tanpa
  primary key tetap error di `update` atau `delete` itu, dengan bantuan
  yang menyarankan `@primary`. Test: snapshot SQL kedua dialek, snapshot
  error, dan baris yang sama terhapus di SQLite dan Postgres.

  Catatan hasil (2026-11-26; rinciannya diusulkan di D184):
  - Sebelum `update` dan `delete` boleh `filter`, `sortBy`, `take` dan
    `skip` pada tabel, dalam urutan apa pun. Dengan `take` atau `skip`,
    seluruh rangkaian menjadi subquery `"id" in (select "id" ...)`, yang
    ditulis writer select biasa (pohon query mendapat `Expr::In`), jadi
    `None` dulu dan string menurut byte tetap berlaku. `filter` sesudah
    `take` memakai subquery T180 di dalamnya.
  - `sortBy` tanpa `take` dan `skip` tidak memilih baris, jadi dibuang;
    tulisan itu sama dengan T182.
  - Tabel tanpa `@primary` adalah error di `update` atau `delete` sesudah
    `take` atau `skip`. `map` dan query dari nilai tetap error, dengan
    pesan baru yang menyebut keempat fungsi.
  - `returning` dan `Query.run` tidak berubah. Baris yang diberi kembali
    datang dalam urutan database (D184 pertanyaan (a)).
  - **Test:**
    - `query__limited_writes_per_dialect` (snapshot SQL kedua dialek,
      juga `run`) dan `query__limited_write_errors`; `query__write_errors`
      dan `query__join_errors` mengikuti pesan baru;
    - e2e `queries_write_limited_rows` (`query_cases/limited.hex` di
      SQLite): string menurut byte, `None` dulu dan terakhir, `filter`
      sebelum dan sesudah `take`, `skip` dari luar, `Query.first` dan
      `run`, transaksi yang dibatalkan, dan key UUID;
    - `postgres_and_sqlite_write_the_same_limited_rows`: program yang
      sama di PostgreSQL 17 dan SQLite dengan baris yang sama, lewat
      `scripts/postgres.sh`.
  - **Cek** (2026-11-26, macOS): `cargo fmt`, `cargo clippy` bersih;
    `cargo test` penuh lolos (961 test); `scripts/postgres.sh` dengan
    PostgreSQL 17 lolos. Codegen dan runtime tidak tersentuh (hanya
    `hex-types`, test dan dokumentasi `lib/hex/Query.hex`), jadi
    `bench/check.sh --stats-only` dan cek Linux tidak perlu.
- [x] **T241: Index dan key gabungan di `Query.Table`** (D184 (b),
  D185), sebelum T183:
  - `@index` di field: `create index "<tabel>_<kolom>_idx" on "<tabel>"
    ("<kolom>")`, sesudah `create table` di kedua dialek;
  - di tipe, `@index(["userId", "createdAt"])` dan `@unique(["tenantId",
    "email"])` dengan nama field Hex (dipetakan ke kolomnya); nama field
    yang tidak ada, nama ganda, dan kolom opsional di unique gabungan
    adalah error di argumennya;
  - nama index bawaan `<tabel>_<kolom>_<kolom>_idx`, dan program boleh
    menulis namanya sendiri (bentuknya diusulkan di sini, karena atribut
    belum punya argumen bernama);
  - `update` dan `delete` sesudah `take` atau `skip` memakai `@primary`,
    lalu satu `@unique` yang tidak opsional, lalu unique gabungan (`where
    ("a", "b") in (select "a", "b" ...)`); tabel tanpa ketiganya tetap
    error, dan bantuannya menyebut ketiganya;
  - stdlib §6 dan reference §8 menulis atribut baru, dan bahwa urutan
    baris yang diberi kembali oleh tulisan tidak tentu (D184 (a)).

  Atribut baru masuk skema `Query.Table` dalam bentuk pendek dan lengkap
  (D177, D178). Test: snapshot DDL kedua dialek, snapshot error, dan baris
  yang sama terhapus lewat key `@unique` dan key gabungan di SQLite dan
  Postgres 17. Peringatan untuk kolom `@references` tanpa index masuk
  `hex db generate` di T183 (D185 (c)).

  Catatan hasil (2026-11-26; rinciannya diusulkan di D187):
  - Nama ditulis sebagai argumen terakhir: `@index("nama")` di field,
    `@index([...], "nama")` dan `@unique([...], "nama")` di tipe. Tanpa
    itu `<tabel>_<kolom>_idx`, atau `_key` untuk `@unique([...])`, dengan
    nama kolom. Nama lebih dari 63 byte (batas Postgres), nama kosong, dan
    dua nama sama di satu tabel adalah error.
  - Lapisan refleksi mendapat argumen terakhir yang boleh tidak ditulis
    (`AttrSchema::optional`), array string (`ArgKind::Strings`), span
    tiap elemennya (`At::Item`), dan satu nama atribut di dua tempat
    (`@unique` di field dan di tipe).
  - DDL: `create index` sesudah `create table`, dan `@unique([...])`
    sebagai `constraint "<nama>" unique (...)` di dalam `create table`, di
    kedua dialek. `dialect::create_index` publik untuk T183.
  - Bentuk tipe butuh dua field atau lebih; field yang tidak ada (dengan
    nama terdekat, atau field dari nama kolomnya), field dua kali, dan
    field opsional di `@unique([...])` adalah error di elemennya; `@index`
    di field `@primary` atau `@unique` adalah error.
  - `update` dan `delete` sesudah `take` atau `skip` memakai `@primary`,
    lalu field `@unique` pertama yang tidak opsional, lalu `@unique([...])`
    pertama, ditulis `("a", "b") in (select "a", "b" ...)`. Tabel tanpa
    ketiganya: "needs a key", dengan bantuan yang menyebut ketiganya.
  - Pertanyaan D187 (a): SQLite tidak bisa menambah constraint tabel tanpa
    membangun ulang tabel, jadi `create unique index` mungkin lebih cocok
    untuk migration T183.
  - **Test:**
    - `query__index_ddl` (DDL kedua dialek: index field bernama dan tidak,
      index dan unique gabungan, nama sendiri, bentuk lengkap, `@column`),
      `query__the_reference_example_checks` (contoh reference §8 memakai
      `@index`), dan `a_new_dialect_is_the_trait_alone`;
    - `check__table_index_errors_of_d185` (snapshot error);
    - `query__writes_by_other_keys_per_dialect` (SQL key `@unique` dan key
      gabungan) dan `query__limited_write_errors` (pesan baru, juga tabel
      dengan `@unique` opsional saja);
    - e2e `queries_write_rows_by_other_keys` (`query_cases/keys.hex` di
      SQLite, dengan DDL dari derive: key `@unique`, key gabungan, `filter`
      sebelum dan sesudah `take`, `skip`, `run`, dan baris dengan key sama
      yang ditolak), dan `postgres_and_sqlite_write_the_same_rows_by_other_keys`
      (program yang sama di PostgreSQL 17 dan SQLite, lewat
      `scripts/postgres.sh`).
  - **Cek** (2026-11-26, macOS): `cargo fmt`, `cargo clippy` bersih;
    `cargo test` penuh lolos (966 test); `scripts/postgres.sh` dengan
    PostgreSQL 17 lolos; DDL snapshot dijalankan di SQLite 3.51 dan
    PostgreSQL 17.12. Codegen dan runtime tidak tersentuh (hanya
    `hex-types`, test, dokumentasi `lib/hex/Query.hex` dan
    `scripts/postgres.sh`), jadi `bench/check.sh --stats-only` dan cek
    Linux tidak perlu.
- [x] **T183: Skema dan `hex db`** (D102, D140 rincian 6, 7 dan 11):
  - `Postgres.schema("nama", [tabel, ...])` dan `Sqlite.schema` memberi
    `Query.schema<'d>`. Skema harus `let` di tingkat modul, dengan nama
    literal dan daftar tabel yang ditulis langsung; nama unik per paket;
  - `migrations/<nama>/` di root paket yang menulis skemanya: file
    bernomor dan `snapshot.json`;
  - `hex db generate [nama]` membandingkan dengan snapshot yang
    di-commit dan menulis migration. Rename ditanyakan, atau ditulis
    lewat `--rename old=new`. Perubahan yang membuang data butuh
    konfirmasi. Tabel yang tidak ada di skema mana pun memberi
    peringatan. `--check` keluar bukan nol kalau ada skema yang berubah
    tanpa migration;
  - `hex db migrate [nama] --url <url>` mencatat riwayat di tabel,
    sebagai `<paket>/<nama>`, dan `hex db push [nama] --url <url>` untuk
    development. URL juga dari `DATABASE_URL`; skema URL yang tidak
    cocok dengan dialek skemanya adalah error;
  - di workspace (sesudah T188): dari root untuk semua member, `-p
    <member>` untuk satu, dan nama yang ada di dua paket meminta `-p`.
    **Belum dikerjakan:** T188 belum ada, jadi poin ini (dan test skema di
    root dan di member) menyusul sesudah T188.
  - referensi melingkar antartabel dalam satu file (D186): `@references`
    melihat tabel di bawahnya dalam file yang sama, setiap lingkaran
    punya field opsional, foreign key yang melingkar ditambahkan dengan
    `alter table` sesudah `create table` di Postgres, dan dibuang lebih
    dulu sebelum `drop table`;
  - `@unique([...])` menjadi `create unique index` sesudah `create table`
    (D187 (a)), supaya migration SQLite bisa menambah dan membuangnya
    tanpa membangun ulang tabel.

  Test: snapshot migration untuk tambah, hapus dan ubah kolom, rename,
  index, dan `migrate` yang dijalankan dua kali; dua skema Postgres di
  satu paket dengan dua folder; skema di root dan di member; snapshot
  error untuk skema yang bukan `let` tingkat modul, nama ganda, dan URL
  dengan dialek lain.

  Catatan hasil (2026-11-26; rinciannya diusulkan di D189, dengan empat
  pertanyaan):
  - **Skema:** `Query.schema<'d>` (`opaque`), `Postgres.schema` dan
    `Sqlite.schema`; panggilannya dicek di `check/schema.rs`: nilai utuh
    `let` tingkat modul, nama literal (huruf kecil, angka, `-`, `_`) yang
    sekali per paket, dan daftar tabel yang ditulis, tiap elemen dicek
    sendiri. Tabel dua kali, dua tabel bernama sama, dan nama index ganda
    di satu skema (D187 poin 2) adalah error. `Checked::schemas`.
  - **D186:** resolver menamai tipe `@references` sesudah item terakhir
    daftarnya; checker mendeklarasikan tabel di bawahnya lebih awal.
    Lingkaran referensi wajib tanpa field opsional adalah error di
    lingkarannya; referensi ke diri sendiri tetap boleh.
  - **D187 (a):** `@unique([...])` sekarang `create unique index` sesudah
    `create table`, di kedua dialek (`dialect::create_unique_index`).
  - **Migration** (`query/migrate.rs`): `Snapshot` per dialek, `unmatched`
    (tempat rename bisa bersembunyi), `diff` dengan `Renames`, `losses`,
    `warnings`, dan `write`. Postgres mengubah kolom di tempat, me-rename
    constraint bersama tabel atau kolomnya, dan menambah foreign key
    lingkaran sesudah `create table`; SQLite membangun ulang tabel kalau
    perlu, dengan foreign key dicek sebelum commit. Trait `Dialect` mendapat
    `alters_columns` dan `needs_referenced_table`.
  - **`hex db`** (`hex-cli/src/db.rs`): `generate` (dengan `--check`,
    `--rename`, dan `--allow-loss` yang baru; tanpa terminal tidak ada yang
    diandaikan), `migrate` (tabel `hex_migrations`, `<paket>/<nama>`, satu
    transaksi per file) dan `push` (tabel `hex_push`). Database dicapai
    lewat program Hex kecil yang ditulis dan dibangun di `target/db/`,
    dengan driver `hex/postgres` dan `hex/sqlite`; tidak ada dependency
    baru (`serde_json` sudah ada lewat `hex-lsp`). Peringatan untuk tabel
    di luar skema dan kolom `@references` tanpa index (D185 (c)).
  - **Test:**
    - `migrate__*` di `hex-types` (snapshot migration kedua dialek: skema
      pertama, tambah/hapus/ubah kolom, kolom yang tidak butuh bangun
      ulang, rename tabel dan kolom dengan dan tanpa `Renames`, index, dan
      lingkaran yang dibuat lalu dibuang), dan unit test `migrate`;
    - `check__schema_errors_of_t183` dan `check__reference_cycles_of_d186`
      (snapshot error: bukan `let` tingkat modul, nama ganda dan salah,
      daftar yang tidak ditulis, tabel dan index ganda, lingkaran tanpa
      field opsional, tabel di bawah dan variant di antaranya);
    - `hex-cli/tests/db.rs`: tiga versi skema dengan lingkaran berisi
      baris di SQLite (`migrate` dua kali, `--check`, penolakan tanpa
      terminal, rename dan `--allow-loss`, program yang membaca hasilnya
      lewat `Query`, lingkaran dibuang, lalu `push` dua kali), snapshot
      error URL dengan dialek lain dan nama skema, snapshot error skema
      lewat `hex db`, dua skema Postgres dengan dua folder dan
      `snapshot.json`-nya, dan yang sama di PostgreSQL 17 lewat
      `scripts/postgres.sh` (`postgres_migrations_run`, dan dua skema di
      satu database dengan riwayat terpisah);
    - unit test `db` (pertanyaan di terminal, opsi, label file).
    - SQL snapshot `migrate__*` juga dijalankan di SQLite 3.51 dan
      PostgreSQL 17 pada tabel berisi baris (kolom wajib tanpa default
      gagal seperti diperingatkan).
  - **Cek** (2026-11-26, macOS): `cargo fmt`, `cargo clippy` bersih;
    `cargo test` penuh lolos (985 test); `scripts/postgres.sh` dengan
    PostgreSQL 17 lolos, termasuk `tests/db.rs`. Codegen dan runtime tidak
    tersentuh (`hex-types`, `hex-cli`, `lib/hex`, test dan dokumentasi),
    jadi `bench/check.sh --stats-only` dan cek Linux tidak perlu.
- [x] **T242: Sisa D189** (sesudah T183, sebelum T228):
  - `@references` ke tabelnya sendiri dengan field wajib adalah error di
    field-nya, dengan bantuan menulisnya opsional (`parent?: int`), sama
    seperti lingkaran tanpa field opsional (D186);
  - nama constraint buatan (unique, foreign key, check, primary key) yang
    lebih dari 63 byte adalah error di derive, seperti nama index;
  - `hex db generate --name <label>` memberi label file migration
    (`0003_<label>.sql`); label yang tidak valid adalah error yang
    menyebut huruf yang boleh.

  Test: snapshot error untuk kedua error baru, dan snapshot nama file
  dengan dan tanpa `--name`. Stdlib §6 menyebut `--name` dan aturan
  referensi ke diri sendiri.

  Catatan hasil (2026-11-26, macOS):
  - **Referensi ke diri sendiri** (`query/table.rs`, `reference`): field
    wajib (bukan `?` dan bukan `option`) dengan `@references` ke tipenya
    sendiri adalah error di field-nya, dengan label di `@references`
    dan bantuan `parentId?: int`; kata-katanya mengikuti error lingkaran
    D186. Ada di derive, bukan di `check/schema.rs`, karena derive sudah
    tahu bahwa targetnya tabel itu sendiri dan tidak perlu dua tabel.
  - **Nama constraint** (`constraint_names`): `<tabel>_pkey`,
    `<tabel>_<kolom>_key`, `_fkey` dan `_check` (kolom variant) lebih dari
    63 byte adalah error di field-nya, dengan bantuan `@name` atau
    `@column` (cukup `@name` untuk primary key). Hanya constraint yang
    benar-benar dibuat Postgres bernama: `@maxLength` di Postgres
    adalah `varchar(n)`, bukan check, dan di SQLite constraint tidak
    bernama, jadi tidak dihitung. Batasnya berlaku untuk kedua dialek,
    seperti nama index.
  - **`--name <label>`** (`hex-cli/src/db.rs`): huruf kecil, angka, `-` dan
    `_` seperti nama skema; label lain, label kosong, `--name` untuk
    `migrate`/`push`, dan `--name` bersama `--check` adalah kesalahan
    baris perintah (status 2) yang menyebut huruf yang boleh. **Keputusan
    kecil (tidak dibahas di D189):** kalau satu perintah menulis file
    untuk beberapa skema, tiap file memakai label itu di foldernya
    sendiri (nomornya terpisah per skema, jadi tidak ada tabrakan);
    skema tanpa perubahan tidak menulis apa pun. Alternatif yang ditolak:
    error kalau lebih dari satu skema berubah, yang memaksa
    `hex db generate <skema> --name` satu per satu tanpa ada yang dicegah.
    Label yang diberikan juga menggantikan `init` pada file pertama.
  - **Test:** `check__self_references_and_long_constraint_names_of_d189`
    (snapshot error: referensi wajib, `option` boleh, tiap jenis
    constraint, dan `@column` yang memendekkan); `db__name_labels_the_
    migration_file` (nama file tanpa dan dengan `--name`, dua skema dalam
    satu proses, `--name=...` dan `--name ...`);
    `db__a_label_that_is_not_one_is_an_error` (label salah, kosong,
    tanpa nilai, dengan `--check`, untuk `migrate`) dan unit test `db`;
    `mentor` di `reference_cycles_of_d186` jadi opsional. Snapshot usage
    `db__urls_of_another_dialect_and_names` ikut berubah. Stdlib §6 dan
    reference §8 menyebut aturan baru.
  - **Cek:** `cargo fmt`, `cargo clippy --all-targets` bersih; `cargo test
    --workspace` penuh lolos (989 test, 2 diabaikan seperti sebelumnya).
    Codegen dan runtime tidak tersentuh, jadi `bench/check.sh
    --stats-only` dan cek Linux tidak perlu.
- [x] **T228: `Query.migrate`** (D140 rincian 8–10), sesudah T183:
  - `Query.migrate(db, schema)` bertipe `(Sql.t<'d>, Query.schema<'d>)
    => result<unit, Sql.sqlError>`;
  - `hex build` menaruh isi `migrations/<nama>/` di binary sebagai
    bagian dari nilai skema, juga untuk skema milik paket dependency.
    Tidak ada cara umum menanam file yang ditambahkan;
  - menjalankan migration yang belum tercatat, berurutan, masing-masing
    di dalam transaksi, dengan tabel riwayat yang sama dengan `hex db
    migrate`;
  - dua proses yang menjalankannya bersamaan tidak menjalankan satu
    migration dua kali; caranya per dialek diputuskan di tugas ini;
  - riwayat yang memuat migration yang tidak ada di binary adalah
    `Error` yang menyebutnya.

  Test: database baru dimigrasi dan diisi seed dari kode (pola satu
  database per client, Postgres di Docker dan SQLite di memori);
  dijalankan dua kali; dua task bersamaan; skema Postgres dengan
  `Sqlite.t` adalah error tipe; binary yang dibangun ulang sesudah
  migration baru menjalankannya. Runtime tersentuh: `bench/check.sh
  --stats-only` dan Linux arm64 `--quick`.

  Catatan hasil (2026-11-26, macOS; rinciannya diusulkan di D190):
  - **Migration di binary** (`hex-cli/src/migrations.rs`): sesudah cek
    tipe, `hex build`, `hex test`, `hex dev` dan `hex prof` mengisi tiap
    `SchemaInfo` dengan `<paket>/<nama>` dan file `migrations/<nama>/`
    dari paket yang menulis skemanya (milik sendiri, atau dependency lewat
    nama modul mount-nya). Codegen (`lower/query.rs`, `schema_value`)
    membangun nilai `Query.schema<'d>` langsung di panggilan
    `Postgres.schema`/`Sqlite.schema` dengan teks file sebagai konstanta.
    Cache D69 tidak perlu diubah: kode menyebut konstanta lewat simbol, dan
    isinya ditulis ulang setiap build. `hex dev` mengawasi `.sql` di
    `migrations/`. `hex db` memakai pembaca file yang sama.
  - **`Query.migrate`** (`lib/hex/Query.hex`): satu transaksi per
    migration, di dalamnya kunci, tabel riwayat, cek `hex_push`, riwayat
    dibaca ulang, lalu migration pertama yang belum tercatat bersama
    barisnya. Kunci: `pg_advisory_xact_lock` di Postgres, `BEGIN IMMEDIATE`
    di SQLite. Error milik hex memakai kode `HEX_MIGRATION`.
  - **SQLite tanpa foreign key selama migration:** field opsional
    `Sql.t.beginMigration?`, di SQLite runtime `sqlite_begin_migration`
    (foreign key mati di koneksi transaksi, `foreign_key_check` sebelum
    commit, nyala lagi sesudahnya). Pelari `hex db` memakainya juga, jadi
    celah pool T183 (pragma di koneksi lain) tertutup.
  - **`hex db migrate` diubah:** setiap bagian yang mengubah tabel
    memakai kunci yang sama; tiap file membaca riwayat lagi di bawah kunci
    dan dilewati (`<file>: another run applied it`) kalau pihak lain sudah
    menjalankannya.
  - **Test:** `check__a_schema_migrates_a_database_of_its_dialect`
    (snapshot: skema Postgres dengan `Sqlite.t`, dengan bantuan);
    `a_program_migrates_sqlite_databases` dan
    `a_program_migrates_postgres_databases` (`tests/db.rs`: database
    baru per client dibuat, dimigrasi dua kali dan diisi seed dari kode,
    di memori dan di file atau lewat database kontrol Postgres; enam task
    sekaligus; dua proses sekaligus; `hex db migrate` lebih dulu lalu
    program, dan sebaliknya; binary yang dibangun ulang sesudah migration
    baru; riwayat lebih baru adalah error yang menyebut namanya; semua
    dengan `HEX_LEAK_CHECK`); `a_dependency_brings_its_migrations`
    (skema paket dependency dan skema bernama sama milik program, juga
    lewat `hex test`); unit test runtime
    `a_migration_builds_a_referenced_table_again` dan `dev`
    `migrations_of_a_package_are_seen`. Tanpa kunci Postgres, test enam
    task gagal (`pg_type_typname_nsp_index`).
  - **Cek:** `cargo fmt`, `cargo clippy --workspace --all-targets` bersih;
    `cargo test --workspace` penuh lolos (995 test, 2 diabaikan seperti
    sebelumnya); `scripts/postgres.sh` dengan PostgreSQL 17 lolos,
    termasuk semua `tests/db.rs`; `bench/check.sh --stats-only` tanpa
    regresi; Linux arm64 `scripts/linux.sh --quick` (CARGO_BUILD_JOBS=2)
    lolos.
- [x] **T184: Bench `Query`**: single dan multiple query dari T136 ditulis
  ulang dengan `Query`. Selisihnya dengan `Sql.execute` harus di bawah
  2%, karena SQL-nya konstanta. Hasilnya masuk suite dan penjaganya.
  - **Catatan hasil (2026-11-26):** `bench/db/hex-query/` adalah program
    `bench/db/hex` dengan `Query.first(world->Query.filter(w => w.id ==
    id))` sebagai ganti string `Sql.execute`; tabel, id, worker dan
    pembacaan hasil sama. `bench/db/run.sh` menjalankan keduanya (baris
    `Hex Query`, nama `db.<engine>.<test>.8.hexq.rps`), dengan ronde
    bergantian antar bahasa supaya beban mesin mengenai keduanya sama;
    `RAW=<file>` menyimpan tiap sampel. `bench/suite.sh` mencetak baris
    `Query` terhadap `Sql.execute`, dan `compare` menilai `hexq` sebagai
    rasio terhadap `hex` (bukan terhadap Go), jadi penjaga memeriksa
    rasio itu dengan toleransi 5% yang sama.
  - **Hasil:** Postgres di bawah 2% (+1,5% dan −0,2%, median 11 ronde,
    dalam sebaran mesin yang ±10%; satu query Postgres 90 µs CPU, jadi
    selisih mikrodetik tak terlihat). **SQLite tidak: 2,8–3,0% lebih
    lambat** (satu query SQLite hanya 2 µs CPU dengan satu worker). Sebabnya
    bukan SQL (teksnya konstanta, dan `limit 1` tidak terukur): hasil
    hitungan instruksi satu worker menunjukkan `Query` membuat sekitar 10
    objek lebih banyak per query (30 alokasi lawan 19; 26 sesudah
    perbaikan di bawah): nilai query
    (record, array argumen), pasangan `(teks, argumen)` dari `textOf`,
    `Result` per sel dari `cellAt`, array baris, record hasil. Pembacaan
    tulisan tangan yang sama (`Sql.execute` dengan `switch` per sel)
    gratis (+0,1%), jadi biayanya di jalur `Query`, bukan di decode.
  - **Perbaikan kecil di sini:** `Query.execute` (privat) tidak membuat
    pasangan untuk query tanpa query di dalamnya (−2 alokasi), dan
    `cellAt` mengembalikan nilai langsung, `Null` kalau selnya tak ada
    (select-nya ditulis compiler, jadi sel selalu ada), tanpa `Result`
    per sel (−2 per baris dua kolom). Satu worker SQLite: +9,1% menjadi
    +6,5% instruksi per query; 8 worker: sekitar −3%.
  - **Yang belum:** di bawah 2% untuk SQLite butuh membuang sisa 7 objek
    itu (nilai query dibuat di tempat pemanggilan, `Result` per kolom
    dari pembaca, array baris yang hanya dibaca `first`). Itu perubahan
    desain lowering `Query`, bukan perbaikan kecil; usulannya di
    `docs/bench/m6.md` (Cek T184). Baris baseline macOS belum ditambahkan
    karena mesin tidak tenang (browser, VM Docker lain); `bench/check.sh
    --update` di cek akhir F6 yang tenang mencatatnya.
  - **Diterima (Damaera, 2026-11-26):** selisih SQLite 2,8–3,0% diterima
    untuk M6; desain ulang lowering di atas tidak dijadwalkan. Kalau nanti
    dikerjakan, ia jadi tugas tersendiri dengan A/B di mesin tenang.
  - **Cek:** `cargo fmt`, `cargo clippy --workspace --all-targets` bersih;
    `cargo test --workspace --no-fail-fast`: 1200 lolos, 2 dilewati, dan 3
    gagal yang tidak menyentuh `Query` (`fetch_like_whatwg`,
    `net_dns_and_dgram_like_node` dan `every_test_passes_with_release_builds`,
    yang mengulang keduanya: sambungan ke port lokal yang tertutup memberi
    `EINVAL`, bukan `ECONNREFUSED`, di mesin ini); satu test lain,
    `a_version_is_fetched_from_the_local_registry`, gagal sekali di run
    pertama (checksum tarball dua kali `publish` beda saat detiknya
    berganti) dan lolos sendirian; `bench/check.sh --stats-only` tanpa
    regresi; Linux arm64 `scripts/linux.sh --quick` (CARGO_BUILD_JOBS=2)
    lolos.

### F6b. Turso sebagai engine SQLite kedua (D198)

Ditambahkan 2026-11-28 atas permintaan Damaera: Turso (tulis ulang SQLite
dalam Rust) masuk sebagai modul bawaan `hex/turso` di samping `Sqlite`,
walaupun masih beta, karena tulis bersamaannya (MVCC, `BEGIN
CONCURRENT`). `Sqlite` tetap SQLite C. Replikasi (satu master, replica
baca) bukan bagian fase ini; lihat "Belum di M6".

- [x] **T246: Percobaan dan rincian `hex/turso`** (D198), sebelum kode,
  seperti T201 dan T226:
  - **Versi dan fitur crate `turso`:** saat ditulis yang terbaru
    0.9.0-pre.6 (pra-rilis). Dipilih antara rilis stabil terakhir dan
    pra-rilis. Fitur bawaannya `mimalloc`, `fts` dan `simd`; `mimalloc`
    diperiksa terhadap allocator runtime sendiri (T90), dan `sync`
    (tokio, hyper) tidak dinyalakan.
  - **Ukuran:** hello world dan program `Sqlite` dengan dan tanpa crate
    itu di `hex-runtime`, di macOS dan `--target aarch64-linux`; arsip
    runtime dan waktu build runtime. Program yang tidak menyebut `Turso`
    tidak boleh membawanya (cara ukur D147).
  - **Io:** apakah panggilannya dijalankan di pool blocking seperti
    `Sqlite` (`#[export(blocking)]`), atau bisa di scheduler Hex karena
    API-nya tidak memblokir.
  - **Tulis bersamaan:** cara menyalakan MVCC, `BEGIN CONCURRENT`, dan
    bentuk error konflik; percobaan kecil N task menulis satu file.
  - **Yang belum ada di Turso:** program test `Sqlite` yang ada
    (`sqlite_driver_runs_statements`) dijalankan terhadap Turso, dan
    selisihnya didaftar.
  - Hasilnya ditulis sebagai rincian D198 (versi, io, bentuk konflik di
    `Sql`, pembantu yang mengulang transaksi atau tidak, `Query`), dan
    ditanyakan sebelum T247.

  Tidak ada kode yang di-commit selain percobaan yang dibuang lagi.

  Catatan hasil (2026-11-28, macOS arm64 dan `--target aarch64-linux`;
  angka, bentuk konflik dan pilihan P1–P8 di D198, "Hasil percobaan T246"):
  - crate: `turso` 0.8.4 (stabil) dan 0.9.0-pre.6 berperilaku sama untuk
    yang dipakai Hex; 172 crate baru, unduhan 17,4 MB, build runtime dingin
    89 s (macOS) dan 82 s (aarch64-linux); dipilih 0.8.4 tanpa fitur
    (`mimalloc`, `fts`, `simd`, `sync` mati);
  - ukuran: kode `Turso` tidak ikut program yang tidak memakainya
    (`.text` sama; macOS +1,4 KB di hello), tetapi tabel pengecualian
    di Linux ikut: hello 835.344 menjadi 1.471.888 byte (+637 KB), program
    `Sqlite` 2.632.416 menjadi 3.268.320; `libhex_runtime.a` +34,8 MB
    (macOS) dan +52,1 MB (aarch64-linux). Diterima (P8); sebabnya
    `.gcc_except_table` dari objek `turso_core` yang ditarik generik runtime;
  - io: `poll` selesai seketika (io bawaan memanggil `pread`, `pwrite` dan
    `fsync` langsung), jadi `#[export(blocking)]` dengan `block_on`;
  - tulis bersamaan: `PRAGMA journal_mode = 'mvcc'` dan `BEGIN
    CONCURRENT`; konflik tulis gagal seketika sebagai `Error("Write-write
    conflict")` (varian umum, dikenali lewat teksnya) dan membatalkan
    transaksinya, snapshot basi sebagai `BusySnapshot`; 8 dan 32 thread
    menulis satu file tanpa error, 6 sampai 20 kali lebih cepat daripada
    WAL (400 sampai 1.600 transaksi `insert`); pernyataan tunggal tanpa transaksi menunggu lewat `busy_timeout`
    dan tidak pernah bentrok;
  - test `Sqlite` terhadap Turso: sama kecuali argumen kurang (tidak ada
    `parameters_count` di crate `turso`: placeholder dihitung driver) dan
    kode `SQLITE_CANTOPEN` (turunkan dari `IoError`); kode error
    lanjutan dari teks pesan; `WITHOUT ROWID` dan `VACUUM` eksperimental;
    `foreign_keys`, `foreign_key_check`, trigger, `STRICT`, `RETURNING`
    jalan; `:memory:` dipakai bersama semua koneksi;
  - replikasi (bukan fase ini; di M7, D312): io bisa diganti
    (`with_io_impl`), mode MVCC punya log
    logis per transaksi (`.db-log`), CDC lewat `turso_cdc`, dan `turso::sync`
    butuh server `tursodb --sync-server` di luar crates.io; semuanya di D198;
  - keputusan (Damaera, 2026-11-28): semua seperti usulan kecuali P4: MVCC
    bawaan dengan `~mvcc=false` untuk WAL.

  Tidak ada kode yang di-commit selain percobaan yang dibuang lagi.
- [x] **T247: `hex/turso`** (D198, rincian T246: P1–P8 di D198), sesudah
  T246:
  - `crates/hex-runtime`: dependency `turso = { version = "=0.8.4",
    default-features = false }` dan `turso.rs` dengan `#[export(blocking)]`
    (`block_on` kecil dengan waker yang membangunkan thread; io bawaan
    selesai di dalam `poll`), kumpulan koneksi dan `busy_timeout` 5 s,
    `foreign_keys` menyala per koneksi (D181); hanya crate `turso`, bukan
    `turso_sdk_kit`; placeholder dihitung sendiri (`?`, `?N`, `:n`, `@n`,
    `$n`, tanpa isi tanda kutip dan komentar) untuk `SQLITE_RANGE`;
    kode error lanjutan (`SQLITE_CONSTRAINT_UNIQUE`, `_NOTNULL`,
    `_FOREIGNKEY`, `_CHECK`, `SQLITE_CANTOPEN` dari `IoError`) diturunkan
    dari kategori dan teks `turso::Error`;
  - `lib/hex/Turso.hex`: `dialect`, `t = Sql.t<dialect>`,
    `Turso.connect(url, ~mvcc=true)`; URL seperti `Sqlite`, nilai dan
    error seperti `Sqlite`; MVCC (`PRAGMA journal_mode = 'mvcc'`) bawaan,
    `begin` = `BEGIN CONCURRENT`, dan `~mvcc=false` untuk mode WAL
    (`begin` = `BEGIN IMMEDIATE` dengan antrean penulis dan `WRITE_WAIT`
    seperti `Sqlite`); `beginMigration` seperti `Sqlite`
    (`foreign_keys = OFF`, `PRAGMA foreign_key_check` sebelum commit);
  - konflik: `Sql.Database({code: "SQLITE_BUSY_SNAPSHOT", message})`
    untuk `Error("Write-write conflict")` (dikenali lewat teksnya, dikunci
    satu test) dan `BusySnapshot`; driver mengingat transaksi yang
    dibatalkan mesin, dan `finish` mengembalikan konflik itu walau
    `f` memberi `Error`;
  - `Sql.isConflict(e)` (`SQLITE_BUSY_SNAPSHOT`, `40001`, `40P01`) dan
    `Sql.transaction(db, f, ~retries=0)`: konflik mengulang `f` di
    transaksi baru sampai `retries` kali dengan tidur pendek yang
    membesar; `f` bisa jalan beberapa kali (dokumen);
  - `Query` mengenal `Turso.dialect` dengan SQL dialek SQLite
    (`db.dialect` = `"sqlite"`), dan `Turso.schema` di samping
    `Sqlite.schema` (D140 rincian 6): `hex-codegen/src/lower/query.rs`,
    `hex-types/src/check/schema.rs`, `resolve.rs`, `stdlib.rs`,
    `hex-cli/src/db.rs`;
  - kodenya di `hex-runtime`, di-link hanya kalau `Turso` disebut (kodenya
    dibuang linker; tabel pengecualian di Linux tetap ikut, +0,6 MB, D198
    P8: ditulis di dokumen);
  - spec: stdlib §6 (tabel modul, bagian Databases, tanda
    eksperimental, mode MVCC dan file yang tidak terbaca `sqlite3`) dan
    reference §14.

  Test: test driver `Sqlite` yang berlaku (`sqlite_driver_runs_statements`
  dan yang lain di `crates/hex-cli/tests/db.rs`), terhadap Turso, di
  mode MVCC dan WAL; N task menulis bersamaan tanpa saling menunggu (8
  dan 32 task, `BEGIN CONCURRENT`, tanpa error); konflik: dua transaksi
  mengubah satu baris, kode `SQLITE_BUSY_SNAPSHOT`, `Sql.isConflict`, dan
  `~retries` pada penghitung 8 task kali 100 (hasil 800); pernyataan
  tunggal yang bersaing menunggu; argumen kurang; `Query` pada `Turso.t`;
  `Turso` dan `Sqlite` di satu program; binary tanpa `Turso` tidak
  membawa kodenya. `bench/check.sh --stats-only`, A/B tulis di `bench/db`
  (yang sekarang hanya `SELECT`) dengan `Sqlite` dan `Turso`, dan Linux
  arm64 `--quick`. Ukuran hello dan program `Sqlite` diukur lagi
  (D198: hello Linux 1.471.888 byte).

  Catatan hasil (2026-11-28, macOS arm64; keputusan baru D201 dan D202):
  - **Driver** `crates/hex-runtime/src/turso.rs` (crate `turso` =0.8.4
    tanpa fitur bawaan): `#[export(blocking)]` dengan `block_on` kecil
    (`Pending` dipoll lagi: `Statement::step` sudah menjalankan io-nya);
    nilai, jawaban dan error memakai tipe `sqlite.rs`. Placeholder
    dihitung sendiri seperti SQLite menomorinya (`?`, `?N`, `:a`, `@a`,
    `$a`; tanda kutip dan komentar dilewati), jadi argumen kurang tetap
    `SQLITE_RANGE`; argumen bernama yang tidak dipakai dibuang. Kode
    lanjutan dari teks (`_UNIQUE`, `_NOTNULL`, `_FOREIGNKEY`, `_CHECK`;
    kunci primer `integer` tetap `_UNIQUE`, SQLite memberi `_PRIMARYKEY`),
    awalan "Parse error: " dibuang supaya pesannya sama dengan SQLite,
    `IoError` saat membuka menjadi `SQLITE_CANTOPEN`.
  - **Koneksi:** tiap panggilan meminjam koneksi yang menganggur atau
    membuka yang baru, dan paling banyak 8 disimpan. Tidak ada batas yang
    ditunggu: dengan batas 8 seperti `Sqlite`, 32 task yang tidur di dalam
    transaksi macet, karena semua worker (dan 16 cadangan) menunggu
    koneksi di dalam panggilan blocking sementara task pemegang koneksi
    butuh worker. Mode WAL tetap punya antrean penulis dan `WRITE_WAIT`
    seperti `Sqlite` (batas yang sama berlaku di sana).
  - **MVCC:** `begin` = `BEGIN CONCURRENT`; transaksi yang mendapat
    konflik (`SQLITE_BUSY_SNAPSHOT`, juga saat `COMMIT`) diingat, statement
    sesudahnya ditolak dengan konflik itu, dan `finish` memberikannya.
    Dicoba: `BEGIN IMMEDIATE` (`beginMigration`) di mode MVCC saling
    menunggu dengan migration lain tetapi tidak menahan `BEGIN CONCURRENT`
    (dicatat di D201; stdlib §6).
  - **Race di turso 0.8.4** (ditemukan di cek Linux): dua koneksi yang
    memulai transaksi pertama database baru bersamaan bisa sama-sama
    membuat page 1, dan yang kedua panic (`! self.db_initialized()` di
    `Pager::allocate_page1`: `maybe_allocate_page1` memeriksa lalu
    mengunci). Enam task yang me-migrate database `:memory:` baru
    memicunya di Linux, tidak di macOS. `turso_open` kini menjalankan
    `BEGIN IMMEDIATE; COMMIT` di koneksi pertama sebelum ada koneksi lain;
    unit test `a_new_database_written_at_once` (8 thread, 1.000 database
    baru) panic di Linux tanpa itu dan lolos dengannya.
  - **`Sql.isConflict`** dan **`Sql.transaction(db, f, ~retries=0)`**
    (tidur 1, 2, 4 ... sampai 50 ms); driver Postgres juga mengingat
    `40001`/`40P01` (D201 (c)).
  - **Compiler:** `Turso.dialect` menulis SQL SQLite
    (`hex-codegen/src/lower/query.rs`), `SchemaDialect::Turso` dan
    `Turso.schema` (`check/schema.rs`), `Turso.Driver` (`resolve.rs`),
    `hex/Turso.hex` (`stdlib.rs`), sembilan simbol di `intrinsics.rs`.
  - **`hex db`** (D201): URL `sqlite:`/`file:`, runner Turso di
    `target/db/turso/`, mode dari file (`app.db-log` atau byte 18 = 255:
    MVCC; file baru: MVCC) lewat `HEX_DB_MVCC`; `snapshot.json` memakai
    `"dialect": "sqlite"`.
  - **Satu program per file** (D202, ditemukan di sini): Turso 0.8.4
    mengunci file per proses di kedua mode; program kedua mendapat
    `Sql.Connection("cannot open ...: another program has it open; Turso
    lets one program open a file at a time")`.
  - **Test:** `turso_driver_runs_statements` (program
    `sqlite_driver_runs_statements` terhadap Turso, MVCC dan WAL, keluaran
    sama persis; header file 255 dan 2); `turso_transactions_write_at_once`
    (8 dan 32 task dengan transaksi terbuka bersamaan tanpa error,
    konflik dua transaksi, penghitung 8 x 100 = 800 dengan `~retries`,
    WAL bergiliran, URL dengan `?cache=shared` ditolak);
    `turso_and_sqlite_write_the_same_rows` (keempat kasus `query_cases`
    di `Turso` dan `Sqlite` dalam satu program);
    `only_a_program_that_names_turso_holds_it`;
    `postgres_conflicts_run_again` (dengan `HEX_TEST_POSTGRES`);
    `migrations_run_on_turso` dan `a_program_migrates_turso_databases`
    di `tests/db.rs`; unit test driver (`a_conflict_is_told_by_its_text`
    mengunci teks konflik, placeholder, konflik mengakhiri transaksi,
    foreign key); snapshot `turso_is_a_driver_of_its_own`; contoh doc
    `Turso.connect`, `Sql.isConflict` dan `Sql.transaction(~retries)`.
    Snapshot `names_in_scope` (ada `Turso`) dan
    `a_table_of_type_t_names_itself` (`Sql.hex` kini memuat `core/Math`)
    diterima.
  - **Ukuran** (byte; runtime `--release`; D198 di kurung):
    `libhex_runtime.a` macOS 73.999.912 (73.921.184), aarch64-linux
    104.284.384 (104.242.192); hello macOS 869.528 debug dan 851.912
    `--release` (869.488, 851.856), aarch64-linux 1.472.720 (1.471.888);
    program `Sqlite` macOS 2.906.072 dan 2.904.936 (2.906.400,
    2.905.184), aarch64-linux 3.267.040 (3.268.320); program `Turso`
    yang sama: macOS 19.378.104 dan 19.377.064, aarch64-linux
    15.562.832.
  - **A/B tulis** (`bench/db/write.sh` baru dengan `bench/db/hex-write`,
    tanpa Docker; satu file, transaksi per tulisan, median 3 putaran x
    3 s, mesin tidak tenang, load 7 sampai 10; transaksi per detik):
    8 worker, `insert`: `Sqlite` (WAL) 16.973, `Turso` WAL 20.500,
    `Turso` MVCC 44.528; `update` (baca lalu tulis satu dari 10.000
    baris, `~retries`): 21.165, 14.583 dan 37.216. Satu worker,
    `insert`: 12.513, 13.017 dan 18.928; `update`: 21.739, 14.644 dan
    16.800. MVCC memakai CPU jauh lebih banyak (8 worker: 6 s user dan
    12 s sys lawan 0,4 dan 1,9 untuk `Sqlite`) dan RSS sampai 129 MB
    (`Sqlite` 11 MB). Kedua engine `synchronous` FULL. Catatan sampingan:
    `Sqlite.connect` membiarkan jurnal `delete` bawaan SQLite; dengan itu
    `insert` 8 worker hanya 4.964.
  - **Cek:** `cargo fmt`, `cargo clippy --workspace --all-targets`
    bersih; `cargo test --workspace --no-fail-fast`: 1029 lolos, 2
    dilewati, dan 2 snapshot yang berubah karena tugas ini (lihat di atas)
    diterima lalu lolos; `scripts/postgres.sh` (PostgreSQL 17) lolos
    semua, termasuk `postgres_conflicts_run_again` dan `tests/db.rs`;
    `bench/check.sh --stats-only` tanpa regresi; Linux arm64
    `scripts/linux.sh --quick` (`CARGO_BUILD_JOBS=2`) lolos: 1031 lolos,
    2 dilewati. Dua run pertama gagal karena hal yang kini diperbaiki: (1)
    volume target bersama memakai `hex-types` hasil build checkout T214
    (mtime sumber worktree ini lebih tua), jadi sumber di-`touch` dulu,
    dan sesudahnya crate workspace di volume dibersihkan (`cargo clean
    -p`) supaya run berikutnya membangun dari sumbernya sendiri; (2)
    `only_a_program_that_names_sqlite_holds_it` mencari "SQLite format 3",
    yang ada juga di data Turso yang ikut program debug di Linux (D198
    P8): kini mencari "automatic index on" (khas SQLite C); (3) race di
    atas.

  Tambahan (2026-11-29, Turso lewat Hex dibanding Rust langsung): beban
  `bench/db/hex-write` yang sama ditulis di Rust atas crate `turso`
  (satu koneksi per thread, argumen positional), bergantian per putaran,
  median 3 x 3 s. MVCC dengan 8 worker: Hex 54.201 transaksi `insert`/s,
  Rust 68.523 (79%), CPU hampir sama; `update` 76%; satu worker 67-78%.
  WAL dengan 8 worker tidak sebanding: Rust memakai `busy_timeout` saja
  dan menghabiskan sekitar 10 core berputar, Hex mengantre dengan
  sekitar 1 core. Instruksi per transaksi (satu worker, `time -l`): Hex
  360 ribu untuk `insert` dan 420 ribu untuk `update`, Rust 240 dan 264
  ribu. Driver kini mengikat argumen positional sebagai positional
  (sebelumnya lewat nama `?N`), memakai satu waker per thread, dan
  menjalankan statement tanpa kolom dengan `execute`, tanpa `Rows`: Hex
  menjadi 323 dan 373 ribu (-10%); throughput tidak berubah di luar
  noise. Sisa selisih sekitar 83 ribu instruksi adalah `Task.isolate` di
  `Sql.transaction`, yang membuat satu task per transaksi: 99 ribu
  instruksi per panggilan, diukur sendiri. Itu urusan T250 (stack task
  didaur ulang), dan berlaku juga untuk `Sqlite` dan `Postgres`. Cek:
  unit test `turso` (macOS dan Linux arm64), test `package` (`turso`,
  `sqlite`) dan `tests/db.rs` lolos, `cargo clippy` bersih,
  `bench/check.sh --stats-only` tanpa regresi.

### F7. Paket (D110, D111, D139)

- [x] **T187: Manifest dan lock workspace** (D110):
  - `[workspace] members` di `hex.toml` root, dan root boleh juga paket;
  - dependency antar-member dengan `{ workspace = true }`;
  - satu `hex.lock` di root, dengan satu resolusi dan satu versi per
    paket di seluruh workspace;
  - `hex add` di dalam member menulis ke `hex.toml` member itu dan ke
    lock di root;
  - `[workspace.dependencies]` di root (D139 e): `{ workspace =
    true }` di member mengambil member bernama itu atau baris bernama
    itu di sana, boleh dengan `as`; nama yang ada di keduanya adalah
    error di root.

  Ketergantungan melingkar tetap error, dengan saran memakai paket
  kontrak. Test: snapshot error untuk member yang tidak ada, siklus,
  versi yang bentrok, `{ workspace = true }` yang tidak ada di mana pun,
  dan nama yang ada di member dan di `[workspace.dependencies]`; lock
  yang sama dari direktori mana pun.

  Catatan hasil (2026-12-01):
  - **Parser:** `manifest.rs` ditambah, tidak ditulis ulang lewat `Toml`
    (D286). `[workspace]` dengan `members` (array string, boleh beberapa
    baris), `[workspace.dependencies]` (baris yang sama dengan
    `[dependencies]`) dan `{ workspace = true }`, boleh dengan `as`.
    Root tanpa `[package]` boleh. Aturan tepi di D287 (diusulkan, dibuat
    seperti itu): anggota dicari dari `hex.toml` terdekat di atas folder
    yang menyebutnya di `members`; `{ workspace = true }` memakai nama
    paket; satu resolusi untuk semua anggota; `[registry]` hanya di root.
  - **Lock:** `mounts` mencari workspace-nya, mengumpulkan kebutuhan
    versi semua anggota (root dulu, lalu urutan `members`), dan menulis
    `hex.lock` di root, jadi isinya sama dari folder mana pun. `hex add`
    di anggota menulis `hex.toml` anggota itu, memakai `[registry]` root.
    `hex publish` menolak `{ workspace = true }` sampai T189.
  - **Siklus:** bantuan error siklus kini menyarankan paket kontrak.
  - **Test:** `crates/hex-cli/tests/workspace.rs` (11): anggota yang tidak
    ada, siklus, versi bentrok, nama tidak ada di mana pun (dan paket
    tanpa workspace), nama di anggota dan di `[workspace.dependencies]`,
    manifest salah, `[registry]` di anggota (semua snapshot); anggota dan
    baris workspace dipakai (dibangun dan dijalankan), lock sama dari
    `api` maupun `web` dan tidak ada lock di anggota, `hex add` di
    anggota, root yang juga paket. Satu snapshot lama berubah
    (`unknown_section_and_field`: daftar section memuat `[workspace]`).
  - **Cek:** `cargo test --workspace`: semua lolos kecuali
    `test_std_cover_measures_the_standard_library`, yang gagal di putaran
    penuh dan lolos sendiri (dijalankan bersama sesi lain); `cargo fmt`
    dan `cargo clippy --workspace --all-targets` bersih. Codegen dan
    runtime tidak tersentuh. Tidak dites: registry `url` dalam workspace
    (hanya `path`), LSP (T188).
- [x] **T188: Perintah dari root dan `target/` bersama** (D110):
  - `hex build`, `test` dan `fmt` untuk semua member, atau
    `-p <member>` (D142: tidak ada `hex check`);
  - satu `target/` di root, jadi cache compile dan monomorphization
    (D69) dipakai ulang antar-member;
  - LSP membuka workspace sebagai satu kesatuan: go-to-definition,
    referensi dan rename lintas member.

  Test: member bersama hanya di-compile sekali, dan rename di LSP
  mengubah pemakaian di member lain.

  Catatan hasil (2026-12-01; keputusan di D291, diusulkan dan dibuat
  seperti itu):
  - **Perintah:** `hex build`, `test` dan `fmt` menerima `-p <member>`
    (nama paket), dan dari root tanpa `-p` jalan untuk semua anggota
    (`fmt`: seluruh pohon). Perintah pindah ke folder anggota, jadi
    binary ada di sana. Perpustakaan dilewati oleh `hex build` dari root;
    `hex test` kini jalan di paket tanpa `src/main.hex`. Modul baru
    `crates/hex-cli/src/workspace.rs`; `find_workspace` kini juga
    menemukan root yang bukan paket.
  - **Cache bersama:** `target/cache/workspace` di root, dipakai semua
    anggota `hex build`. Build beberapa anggota memakai satu `Cache` di
    memori; `-p` sendirian membuang fungsi khusus anggota lain dari file
    itu (batas `Cache::save`; perbaikannya di `hex-codegen/cache.rs`
    tidak dikerjakan, lihat D291 (b)). Crate `[native]`, `hex db`,
    `publish`, `doc`, `dev` dan `prof` tetap memakai `target/` di folder
    anggota.
  - **LSP:** file dibuka bersama semua anggota workspace-nya
    (`workspace_files`); definisi dan rename lintas anggota.
  - **Test:** `workspace.rs` kini 14: perintah dari root (build semua,
    `-p`, nama tak dikenal dan perpustakaan, test, fmt),
    `a_member_shared_by_two_is_compiled_once` (anggota kedua meng-compile
    kurang dari separuh fungsi anggota pertama, build kedua nol, lewat
    `HEX_BUILD_STATS`); satu test LSP
    (`a_workspace_is_one_program_for_the_editor`).
- [x] **T262: Cache compile workspace menyimpan entri lama** (D291 (b),
  D310): `Cache::save` (`hex-codegen/src/cache.rs`) hanya menyimpan fungsi
  yang dipakai build terakhir, jadi `hex build -p web` membuang fungsi
  khusus `api` dari `target/cache/workspace` dan `api` berikutnya
  meng-compile-nya lagi. Kini:
  - `Cache::save_keeping(path, limit)` menyimpan juga yang tidak dipakai,
    sebanyak muat dalam `limit` byte (`UNUSED_LIMIT` = 32 MiB); yang
    dipakai atau di-compile build ini selalu disimpan. Urutan di file
    adalah terbaru dulu (yang dipakai atau baru, urut kunci, lalu sisanya
    dalam urutan lama), dan yang tidak muat dibuang dari belakang, jadi
    yang paling lama tidak dipakai pergi dulu. Format `HEXCACH1` tetap.
    Build yang hanya kena cache dan tidak membuang apa-apa tidak menulis
    ulang file.
  - Hanya cache bersama workspace (`finish_shared` di `build.rs`) memakai
    `save_keeping`; paket tunggal tetap `Cache::save` (hanya yang dipakai),
    jadi ukuran dan waktu muatnya tidak berubah.
  - **Test:** enam unit test di `cache.rs` (entri lama tersimpan, yang
    terlama dibuang di batas, yang dipakai tetap walau melewati batas,
    ukuran file tidak melewati batas + build ini lewat 40 build, build
    yang hanya kena cache tidak menulis, blob yang diganti tidak ganda)
    dan `members_built_by_turns_compile_nothing_again` di `workspace.rs`
    (`-p web`, `api`, `web`, `api` meng-compile nol fungsi lewat
    `HEX_BUILD_STATS`, lalu `hex build` biasa nol dan file cache sama
    besar; tanpa perbaikan `-p api` meng-compile 1 fungsi lagi).
- [x] **T189: `hex publish` di workspace, `hex fetch` dan `hex cache
  clean`** (D110):
  - `{ workspace = true }` diganti dengan versi member saat terbit;
  - terbit ditolak kalau member yang dipakai belum terbit;
  - `hex fetch` mengunduh semua yang dicatat `hex.lock` (registry dan
    git) tanpa membangun, dari root untuk semua member; `--locked` gagal
    kalau lock harus berubah;
  - `hex cache clean` menghapus seluruh `~/.hex/cache` dan mencetak
    berapa yang dihapus;
  - paket yang belum terunduh saat build tanpa jaringan memberi error
    yang menyarankan `hex fetch`. Tidak ada `--offline`.

  Test: arsip hasil publish tidak berisi `workspace = true`; build tanpa
  jaringan setelah `hex fetch`; `--locked` dengan lock yang usang; build
  sesudah `hex cache clean` mengunduh lagi.

  Catatan hasil (2026-12-02; keputusan D300–D303, diusulkan dan diterima
  Damaera sebelum dikerjakan):
  - **Publish:** `{ workspace = true }` ditulis ke arsip sebagai teks
    versi (D300): member menjadi `x.y` dari `[package].version`-nya dan
    hanya kalau registry `--registry` punya `<nama>/index.toml` dengan
    versi itu (isi tidak dibandingkan); baris `[workspace.dependencies]`
    disalin apa adanya, dan yang berupa `path` ditolak. `as` ikut
    (`{ version = "1.0", as = "B" }`), komentar di akhir baris tetap.
    `hex.toml` di arsip diganti lewat folder sementara
    `<registry>/<paket>/<versi>.stage`; `hex.toml` di folder paket tidak
    berubah. Tidak ada publish massal.
  - **`hex fetch [--locked]`** (`crates/hex-cli/src/fetch.rs`,
    `manifest::mounts_for_fetch`): dari mana pun di workspace jalan
    untuk semua anggota (D301); di luar workspace untuk paket itu, dan
    tanpa `hex.toml` adalah error. `--locked` gagal sebelum mengunduh
    atau menulis kalau lock tidak ada atau sidik jari `hex.toml` berbeda.
    Cetakan: `downloaded <id> <versi>` per paket, lalu `fetched N
    packages (M were already in the cache)`, atau `nothing to fetch`.
    `registry::fetch` mencatat unduhan di `take_downloads` untuk cetakan.
    Git menunggu T190.
  - **`hex cache clean`** (D302): menghapus `HEX_CACHE` atau
    `~/.hex/cache`, menolak jalur non-absolut, `/` dan `$HOME`; mencetak
    `removed N packages (size) from <jalur>` atau `the cache is empty`.
  - **Error tanpa jaringan** (D303): lock cocok dengan `hex.toml`,
    cache kurang, registry tidak terbaca: "`base` 1.2.0 is not
    downloaded, and the registry cannot be reached", dengan baris
    dependency-nya dan saran `hex fetch`. `registry::cached` (editor)
    juga menyebut `hex fetch`. Tidak ada `--offline`.
  - **Test** (`workspace.rs`, 7 baru): publish (refusal, arsip tanpa
    `workspace`, index, build dari arsip), build setelah fetch dengan
    registry hilang, `--locked` tanpa lock dan dengan lock usang,
    build sesudah `cache clean` (dan error "not downloaded"), penjaga
    jalur dan usage error, fetch tanpa paket; 7 snapshot baru.
  - **Tidak dites:** git (T190); `hex fetch` dengan registry `path` yang
    folder-nya hilang (tetap "cannot find registry", D303 (d1)); `hex
    cache clean` bersamaan dengan build.
- [x] **T190: Dependency git** (D111, D139, D317):
  - `{ git, tag | rev | branch }` dan `as`; salah satu dari `tag`, `rev`
    atau `branch` wajib ditulis (D139 g);
  - `git` boleh folder di mesin ini, relatif terhadap `hex.toml`
    (D139 g): yang dibaca commit-nya lewat perintah `git`, bukan isi
    folder, dan `branch` hanya pindah lewat `hex update`;
  - `dir` untuk paket di sub-folder repo (D139 a): relatif terhadap root
    repo, tanpa `..`; `path` dan `{ workspace = true }` milik paket itu
    dibaca dari commit yang sama, dan `path` yang keluar dari repo
    adalah error;
  - kunci di `[dependencies]` adalah nama paket di `hex.toml`-nya, dan
    nama modul diambil dari kunci itu atau `as`, bukan dari URL
    (D139 b);
  - `hex.lock` mencatat sha commit, sha256 isinya dan `dir`;
  - arsip per commit lewat `curl` untuk GitHub, GitLab dan Codeberg,
    dan perintah `git` untuk host lain dan repo privat;
  - cache di `~/.hex/cache/git/`, sekali per commit untuk seluruh repo;
  - `hex update` untuk `branch` (D139 d);
  - publish ditolak untuk paket dengan dependency git;
  - `hex add --git <url>` dengan `--tag`, `--rev` atau `--branch`,
    ditambah `--dir` dan `--as`; dan bentuk pendek `hex add
    github.com/ana/hex-slugify@v1.2.0`, dengan tag semver tertinggi
    kalau `@<ref>` tidak ditulis (D139 c).

  Test: repo git lokal (`file://`) tanpa jaringan, tag yang dipindah
  memberi error checksum, dan paket native dari git dibuild dari sumber.
  Untuk D139: paket di sub-folder, member dari repo yang berupa
  workspace, dua paket dari satu repo dengan satu unduhan, dan snapshot
  error untuk `dir` tanpa `hex.toml`, kunci yang bukan nama paket, satu
  paket pada dua commit, dan `hex add` ke repo tanpa tag semver. Untuk
  repo lokal: branch yang bukan branch yang sedang di-checkout,
  perubahan yang belum di-commit tidak terbaca, commit baru baru
  terpakai sesudah `hex update`, dan snapshot error untuk dependency
  `git` tanpa `tag`, `rev` maupun `branch`, dan untuk commit di lock
  yang tidak ada di repo itu.

  Catatan hasil (2026-12-03; keputusan D317, diusulkan dan diterima
  Damaera sebelum dikerjakan):
  - **Manifest:** `DepSource::Git` (`manifest.rs`; `git`, `tag | rev |
    branch`, `dir`, `as`). `rev` harus sha penuh; `git` yang berupa folder
    dibaca relatif terhadap `hex.toml` (atau root workspace untuk baris
    `[workspace.dependencies]`). Tujuh error baru menunjuk barisnya
    (tanpa ref, dua ref, `rev` pendek, `dir` keluar repo, `dir` tanpa
    `hex.toml`, kunci bukan nama paket, dua commit).
  - **Lock:** tabel `[[git]]` (`name`, `git`, `dir`, ref, `commit`,
    `checksum`); checksum adalah sha256 daftar file (`.hex-files`),
    bukan arsip, jadi `curl` dan `git archive` sama. Baris yang sudah
    ada di lock memakai commit-nya walau `hex.toml` berubah, sehingga
    `branch` hanya pindah lewat `hex update`.
  - **Resolusi** (`git.rs`, `manifest/git_pass.rs`): sebelum versi
    registry dipecahkan, satu lintasan memilih dan mengunduh commit
    (`git ls-remote` atau `git rev-parse`), membaca manifest paket dari
    commit yang sama (path di dalam repo, `{ workspace = true }` dari
    workspace repo itu, dependency git URL dan versi registry), dan
    memberi hasilnya ke walk. Tag yang dipindah hanya terlihat saat commit
    harus diunduh; lock yang cocok dan cache yang lengkap tidak menyentuh
    jaringan. Mode editor tidak mengunduh dan tidak memilih.
  - **Unduhan:** `curl` ke arsip GitHub, GitLab, Codeberg; gagal berarti
    `git` (`init --bare`, `fetch --depth 1 <sha>`, `archive`); folder dan
    `file://` lewat `git -C <folder> archive`. Cache
    `~/.hex/cache/git/<host>/<path>/@<sha>` dan `git/local/@<sha>`.
    Symlink dibuang. `hex fetch` mencetak satu baris per commit;
    `hex cache clean` menghitung repo git terpisah.
  - **Perintah:** `hex update` (semua `branch`, satu resolusi untuk
    seluruh workspace; `updated <nama> <lama> -> <baru>`), `hex add
    --git <url> [--tag|--rev|--branch] [--dir] [--as]` dan `hex add
    host/path[@ref]`; `hex publish` menolak dependency git; spec
    (`reference.md`, `overview.md`, `stdlib.md`) kehilangan penanda "not
    built yet" untuk git dan `hex update`.
  - **Test** (`tests/git.rs`, 15 test, 22 snapshot; unit di `git.rs` dan
    `add.rs`): tag, branch yang bukan yang di-checkout, perubahan belum
    di-commit, tag dipindah, checksum, sub-folder, dua paket satu unduhan,
    repo yang workspace, native dari sumber, path yang keluar repo,
    publish, `hex add`, `hex update`, editor. Jalur jaringan (curl ke
    host, `git` ke URL) diuji tanpa jaringan: bentuk URL arsip sebagai
    fungsi murni, `file://` lewat `curl`, dan `git fetch` dari alamat
    yang berupa folder tetapi diperlakukan sebagai remote.
  - **Tidak dites:** unduhan sungguhan dari GitHub/GitLab/Codeberg,
    kredensial (`ssh`, credential helper), dan jatuhnya `curl` ke `git`
    untuk repo privat (butuh jaringan); `sha` pendek untuk `rev` tidak
    didukung (D317).


### F8. Penutup

- [x] **T185: Dokumentasi.** Bagian htmx 4, `Query`, routing bertipe
  dan workspace di `README.md`. Dokumentasi stdlib sudah dijaga sejak
  T192, jadi di sini hanya diperiksa bahwa `hex doc` untuk semua modul
  baru terbaca utuh.
  - **README:** lima butir baru di "Yang ada sekarang": Web (M6) (htmx 4
    dan ekstensinya, `Htmx.Live`, `Htmx.Component`, `Html.Css`, cookie,
    SSE, WebSocket, multipart, `Http.static`, middleware), Route bertipe
    (`@deriving(Http.Route)`, `Http.href`, `Htmx.request`), SQL bertipe
    (`Query.Table`, `Query`, join, skema, `hex db`, `Query.migrate`,
    database dipilih di kode, D140), Workspace dan paket (anggota, satu
    `hex.lock` dan `target/` di root, dependency git), dan Stdlib serta
    Tooling M6. Kalimat "Yang belum ada" tidak lagi menyebut yang sudah
    dibangun (SQL bertipe, `Path`, `Process`, `Toml`, `Regex`, `Compress`,
    `Iter`) dan menyebut island WASM dibatalkan (D133); daftar dokumen
    menyebut M1–M8. Baris Status dan angka benchmark tetap untuk T186.
  - **`hex doc`:** diperiksa lewat `hex doc --json` dan halaman HTML di
    `target/doc/std/` untuk `Path`, `Iter`, `Regex`, `Toml`, `Compress`,
    `File`, `Process`, `Mime`, `Markdown`, `SharedMap`, `Query`, `Turso`,
    `Postgres`, `Sqlite`, `Htmx`, `Http`, `Html` (dan `Attr`, `Fs`,
    `Date`, `Form`, `Test`): setiap item `pub` punya doc dan contoh (kecuali
    anggota trait, yang contohnya opsional), tidak ada fence yang
    terpotong, penanda template atau baris lebih dari 80 kolom.
  - **Satu temuan, di `hex doc` bukan di `lib/`:** item yang masuk lewat
    `include` (90 atribut `Html` dari `Attr.Standard`, dan selector
    `Htmx.Css` dari `Html.Css.Selector`) tampil tanpa doc, karena
    komentarnya dicari di file halaman, bukan di file yang
    mendeklarasikannya. `render_members` di `doc.rs` kini membacanya dari
    file item itu; perilaku bahasa tidak berubah. Test: pengecekan `Html.href`
    di `hex_doc_json_writes_one_file_with_the_modules_of_the_html`.
  - Komentar tingkat modul (`/** */` di atas file) tidak ada di modul
    stdlib yang diperiksa; T192 hanya meminta item `pub`, jadi tidak ditambah.
- [x] **T186: Penerimaan M6.** Aplikasi contoh `examples/m6/` jalan
  persis seperti ditulis, dengan kedua backend di macOS dan Linux.
  Aplikasi itu memakai:
  - tabel dengan `@deriving(Query.Table)`, query `Query` dengan join, dan
    migration dari `hex db generate`, di SQLite dan Postgres;
  - halaman `Html` dengan htmx 4 dan ekstensinya (T218): pencarian
    dengan `hx-preload`, aliran SSE, obrolan WebSocket, upload multipart,
    dan login dengan cookie bertanda tangan, yang memanggil route
    bertipe lewat `Http.href` dan `Htmx.request`;
  - `Toml` untuk konfigurasi, `Path`, `Regex` untuk validasi, dan
    `Process` di satu perintah admin;
  - respons gzip lewat `Compress`;
  - test dengan `Test.golden`, `Time.withFixed` dan `-cover`;
  - susunan workspace: `contract` (route `@deriving(Http.Route)` dan tipe
    bersama), `api` dan `web`, dengan satu `hex.lock` di root, dan satu
    dependency git dari repo lokal di test.

  Suite dan penjaganya lolos, dan
  `README.md`, `docs/roadmap.md` serta bagian milestone di `CLAUDE.md`
  diperbarui.
  - **Aplikasi:** catatan yang bisa dicari dan ditambah, upload, obrolan
    dan JSON untuk program lain, dalam workspace tiga member.
    - `contract`: `Routes` (route bertipe, dipindah dari contoh T218)
      dan `Note` (bentuk JSON catatan).
    - `api` (pustaka): tabel `users` dan `notes` (`@references`,
      `@index`, `@unique`, `@maxLength`, `@defaultNow`), satu skema
      per driver, migration-nya di `migrations/notes/` dan
      `migrations/notes-pg/`, query atas `Sql.t<'d>` (pencarian dengan
      penulis lewat `Query.find`, `insert`, `count`), catatan pertama
      lewat `Query.insert`, dan `/api/notes` yang dikompres gzip kalau
      `accept-encoding` menerimanya.
    - `web` (program satu-satunya): contoh htmx T218 yang kini membaca
      dari database; `web.toml` lewat `Toml` dan `Path`, nama login
      diperiksa `Regex` dan ditulis sebagai user, form catatan baru,
      upload disimpan di folder dan nomornya lanjut sesudah restart,
      `web backup` lewat `tar` sistem (`Process.run`), dan `web report`
      yang mencetak teks di README.
  - **Tafsiran:**
    - contoh `examples/m6/htmx/` menjadi member `web`, dan test e2e
      `m6_htmx_example` digabung ke `m6_acceptance`;
    - contoh yang dikirim tidak punya dependency di luar member-nya,
      jadi tidak ada `hex.lock` di repo; test menambah dependency git
      dari repo lokal (`hex add --git ../slug --tag v0.1.0`) ke
      salinannya, lalu memeriksa bahwa satu `hex.lock` ditulis di root;
    - `/api/notes` menjawab objek `{notes: [...]}`, karena array tidak
      mengimplementasikan `Json.Codec` dan `Http.json` memerlukannya.
  - **Test:** contract 1, api 3 (termasuk `testPostgres`), web 21
    (`Test.golden` untuk halaman ruang, `Time.withFixed` untuk sesi dua
    belas jam, `Process.withMock`, `Fs.withMemory`); `hex test -cover`
    dari root. `m6_acceptance` (`crates/hex-cli/tests/e2e.rs`): `hex db
    generate --check`, build dari root, `./web report` sama dengan
    README, server sungguhan (login, pencarian, catatan baru, JSON gzip
    yang dibuka `flate2`, upload, SSE, obrolan, poll, log), restart tanpa
    seed ulang, backup, `hex test -cover`, lalu dependency git dan
    `hex.lock`. `scripts/postgres.sh` menjalankan `m6_acceptance` juga.
  - **Cek:** `m6_acceptance` lolos dengan Cranelift dan LLVM
    (`HEX_E2E_RELEASE=1`) di macOS dan Linux arm64 (`--quick`). Postgres
    diperiksa di container sendiri: `testPostgres` lolos, dan server di
    atas Postgres melayani pencarian dan `/api/notes` dengan seed sekali.
    Tidak ada bug compiler, runtime atau stdlib yang ditemukan; codegen
    dan runtime tidak tersentuh.
  - **Cek akhir fase (2026-12-04, commit `e5b5ffa`):** lolos; lihat di
    bawah dan "Cek akhir fase M6" di `docs/bench/m6.md`.

**Selesai; cek penuh akhir fase lolos (2026-12-04):** satu cek untuk F4b,
F5, F5b, F6b, F7 dan F8, pada commit `e5b5ffa` dari klon bersih.
`cargo test` penuh di macOS (1213 lolos) dan Postgres (21, termasuk
`m6_acceptance`); Linux penuh di arm64; Linux x86-64 (diemulasi) dengan
sifat emulator yang sama dengan F1–F4, dan `a_thousand_event_streams`
serta `websockets_over_the_wire` yang sekali gagal di bawah beban emulasi
dan lolos 3 dari 3 kali sendirian; dan `bench/check.sh` penuh di macOS
tanpa regresi setelah A/B langsung (`records.read` dan `iter.chain`,
compiler T229 dan sekarang sama). Baseline tidak diubah; hitungan
`records.*` di baseline stats Linux masih dari sebelum T258/T259. Angka
akhir M6 terhadap Go dan Rust ada di `docs/bench/m6.md`.

### Perbaikan di luar fase

Bug yang ditemukan di luar tugas rencana; nomornya melanjutkan R17 dari M5.

- [x] **R18: closure yang mengubah `let mut` lolos lewat stdlib**
  (reference §5, D10). Ditemukan 2026-11-28 dengan sekitar 330 program
  uji kecil terhadap pengecekan tipe.
  - **Bug:** `Array.push`, `Array.unshift`, `Map.set`, `Channel.send` dan
    `Shared.make` menerima closure yang mengubah variabel `let mut`,
    padahal mereka menyimpannya. Closure itu bisa keluar dari fungsi
    pemilik variabelnya, atau dikirim ke task lain dan mengubah
    variabelnya dari sana. Fungsi buatan pengguna yang meneruskan
    parameternya ke salah satu fungsi itu juga dianggap tidak menyimpan.
  - **Sebab:** `escape.rs` menandai stdlib dengan tangan, dan parameter
    yang tidak ditandai dianggap menjalankan closure di tempat.
  - **Perbaikan:** parameter stdlib yang bertipe variabel tipe saja
    (`'a`) menerima apa pun sebagai nilai, jadi closure yang diberikan
    kepadanya dianggap disimpan (`Resolution::value_params`, dibaca dari
    tipe deklarasinya). Parameter bertipe `array<'a>` atau `string`
    tidak bisa diberi closure, jadi tidak ikut; daftar "disimpan" untuk
    `hex doc` tidak berubah.
  - **Tanda yang kurang**, dari memeriksa 60 fungsi stdlib berparameter
    fungsi yang tidak bertanda: `Net.serve` dan `Tls.serve`
    (`@onTask(0)`, handler-nya jalan di task per koneksi) dan
    `Sql.Pool.make` (`@stores(0)`). Sisanya memang menjalankan closure
    di tempat.
- [x] **R19: `Array.sort` segfault kalau comparator mengubah array yang
  sama** (reference §5).
  - **Bug:** `xs->Array.sort((a, b) => { xs->Array.push(0); ... })`
    membuat SIGSEGV; `pop` dan `sort` di dalam comparator juga. `xs = []`
    di dalam comparator ditimpa hasil sort, dan satu objek bocor.
  - **Sebab:** `sort` diturunkan menjadi `toSorted` atas nilai variabel
    itu, yang dipinjam selama panggilan; comparator yang mengubah
    variabelnya mengubah atau membebaskan array yang sedang dibaca.
  - **Perbaikan:** aturan saat compile, bukan di runtime. Selama fungsi
    stdlib `@inout` bekerja pada sebuah variabel, closure yang
    dijalankannya tidak boleh mengubah variabel itu (boleh membacanya,
    dan boleh mengubah variabel lain): "`xs` cannot be changed while
    `Array.sort` is changing it". `Array.sort` satu-satunya fungsi
    `@inout` yang menerima closure. Variabel diukur dari akarnya, jadi
    `st.items->Array.sort(...)` juga menolak `st.count = ...` di dalam
    comparator.

  Test kedua perbaikan: snapshot
  `closures_the_stdlib_keeps_or_runs_while_it_changes_a_variable`
  (`hex-types`), dengan bagian yang tetap diizinkan. Spec: reference §5.
  `cargo fmt` dan `cargo clippy --all-targets` bersih. `cargo test
  --no-fail-fast`: 1009 lolos dan 4 gagal (`tls_clients_check_certificates`
  dan tiga test `package.rs`), karena sesi lain sedang mengubah
  `lib/hex/Http.hex` di checkout yang sama saat suite berjalan (error
  parse di file itu); keempatnya lolos saat diulang sendiri. Tidak ada
  snapshot lama yang berubah. Perubahannya hanya di pengecekan tipe dan
  tanda di stdlib, jadi guard benchmark dan cek Linux tidak dijalankan.
- [x] **R20: tail call di sebelah kanan `||` dan `&&`** (reference §4
  dan §5), dari pencarian yang sama.
  - **Bug:** contoh `isEven`/`isOdd` di reference §4 sendiri
    (`n == 0 || isOdd(n - 1)`) kena stack overflow pada n = 5.000.001 di
    build tanpa `--release`. Dengan `--release` lolos, karena LLVM
    menjadikannya tail call sendiri.
  - **Sebab:** `tail()` di `lower.rs` hanya mengenal `if`, `switch` dan
    blok, jadi panggilan di kanan `||` dan `&&` diturunkan sebagai
    panggilan biasa yang hasilnya lalu dikembalikan.
  - **Perbaikan:** di posisi tail, `a || b` diturunkan sebagai `if a {
    true } else { b }` dan `a && b` sebagai `if a { b } else { false }`,
    dengan `b` di posisi tail. Dikerjakan di worktree kedua
    (`claude/r20-tail-calls`), sejajar dengan T213 dan T246.

  Test: `tail_calls_on_the_right_of_or_and_and` (e2e, sepuluh juta
  panggilan, juga `&&` berisi `||`). `cargo fmt` dan `cargo clippy --all-targets`
  bersih. `cargo test --no-fail-fast` di worktree: 1013 lolos dan 1
  gagal, `tls_clients_check_certificates`, yang lolos saat dijalankan
  sendiri dan juga gagal sekali di suite penuh R18 (goyah di bawah
  beban, belum ditelusuri). `bench/check.sh --stats-only` tanpa regresi.
  Linux arm64 `--quick` (CARGO_BUILD_JOBS=2): 1013 lolos; percobaan
  pertama gagal sebelum mulai karena dua build image Docker bertabrakan
  dengan cek Linux sesi lain (`unable to lease content`).
- [x] **R21: `Shared.update` di dalam `update` cell yang sama macet**
  (reference §12). Diputuskan Damaera 2026-11-28: panic dengan pesan.
  - **Bug:** `update` atau `modify` sebuah cell di dalam `update` atau
    `modify` cell yang sama menunggu kuncinya sendiri selamanya.
  - **Perbaikan:** kunci cell mencatat pemegangnya (task, atau thread di
    luar scheduler). `hex_shared_lock` yang menemukan task-nya sendiri
    sebagai pemegang tidak menunggu; stdlib lalu menanyakan
    `hex_shared_reentered` dan panic dari kode Hex, supaya panic-nya
    lewat jalur biasa: `Task.isolate` menangkapnya, dan guard luar
    melepas kuncinya. Pesannya: "Shared.update is already running on
    this value in this task: ...". Cell lain di dalam sebuah update, dan
    banyak task pada satu cell, tidak berubah.

  Test: `shared_update_inside_its_own_update_panics` (e2e).
- [x] **R22: item `pub` yang tipenya menyebut tipe privat** (reference
  §9). Diputuskan Damaera 2026-11-28: error di deklarasi.
  - **Bug:** fungsi `pub` yang mengembalikan tipe yang tidak `pub`
    membuat file lain bisa membaca field-nya dan membuat nilai baru
    dengan spread; hanya menyebut nama tipenya yang ditolak.
  - **Perbaikan:** `Checker::exposed`, sesudah tiap file dicek: fungsi,
    nilai atau tipe yang terlihat di luar filenya (`pub` atau
    `pub(package)`, dihitung bersama modul di sekelilingnya) tidak boleh
    bertipe, berfield atau berisi tipe yang terlihat lebih sempit. Tipe
    hasil inferensi ikut dicek. `pub opaque` menyembunyikan isinya, jadi
    boleh; `main` dikecualikan, karena hanya dipanggil runtime dan tipe
    error-nya wajar privat.
  - **Batasan:** tipe `pub` di dalam modul yang privat masih dianggap
    `pub`.

  Test: snapshot `an_item_seen_outside_its_file_names_no_private_type`
  (`hex-types`). Stdlib tidak melanggar aturan ini di satu tempat pun.

  Verifikasi R21 dan R22: `cargo fmt` dan `cargo clippy --all-targets`
  bersih. `cargo test --no-fail-fast` di worktree: 1019 lolos, 1 gagal,
  yaitu snapshot IR `shared_additions_and_modify`, yang memang berubah
  (panggilan `Shared.again()` sesudah `lock`) dan diterima.
  `bench/check.sh --stats-only` tanpa regresi. Linux arm64
  (CARGO_BUILD_JOBS=2): 1019 lolos pada run tanpa `--release` ulang.
  Sebelum itu cek `--quick` berhenti di `http_streams_events_and_parts`
  (T213), yang goyah di Linux juga tanpa perubahan ini: gagal 2 dari 4
  kali sendirian pada `main`, di baris "the feed stopped".
- [x] **R23: alokasi raksasa di sistem yang overcommit (sisa B6, D332
  menunggu konfirmasi).** Dicek ulang 2026-12-04 dengan `hex` dari
  5689dad, debug dan `--release`: B1–B3 sudah tidak terjadi (perbaikan
  2026-11-28, D203 dan D204; program laporan dan bentuk tambahannya
  memberi hasil yang benar), dan B6 berakhir di D214 (A), bukan di
  `Task.isolate`. Yang masih terjadi:
  - **Bug:** `"a"->String.padStart(100000000000000, "x")` (100 TB),
    `"abcdefgh"->String.repeat(1000000000000)` (8 TB) dan
    `Array.make(10000000000000, 0)` tidak berakhir dengan `panic: out of
    memory`, tetapi menulis sampai sistem membunuh prosesnya (macOS: RSS
    naik sekitar 65 MB per detik di ruang virtual 98 TB).
  - **Sebab:** mimalloc meminta blok raksasa dengan `MAP_NORESERVE` di
    sistem yang overcommit (macOS, dan Linux dengan `overcommit_memory`
    0 atau 1), jadi alokasinya tidak gagal; halamannya baru dibuat saat
    ditulis. Batas 2^61 karakter di `repeat`/`padStart` hanya mencegah
    overflow ukuran.
  - **Perbaikan:** `alloc::refuse_past_memory` (`hex-runtime`): satu
    alokasi yang lebih besar dari memori fisik
    (`sysconf(_SC_PHYS_PAGES)` kali ukuran halaman, dibaca sekali) adalah
    `out of memory`, seperti D214. Dicek di tempat ukurannya bisa datang
    dari angka program: `alloc::buffer` (array, `bytes`), string yang
    diberi ukuran sebelum ditulis (`string::new_uninit`: `repeat`,
    `padStart`/`padEnd`) dan blok besar arena. Tidak di `alloc::object`:
    di sana cek pertama tampak menambah 0,5 sampai 0,9% instruksi `trees`
    (A/B release, depth 18, median lima run di mesin yang sibuk), jadi
    dipindah; jalur objek kini sama dengan sebelumnya. Di bawah 1 GiB hanya satu perbandingan dengan
    konstanta.
  - **Ditinjau, tidak diubah:** `Array.make(Int.maxValue, ())` (elemen
    tanpa ukuran, `push` 2^63 kali) butuh batas panjang array, keputusan
    yang belum dibuat (catatan di D332). Laporan B6 mengharapkan `true` dari
    `Task.isolate` untuk `padStart(100000000000000, "x")`; itu (B) atau
    (C) di D214, yang tidak dipilih.
  - **Test:** e2e `pads_too_long_panic_and_sizes_too_big_are_out_of_memory`
    mendapat empat kasus (100 TB `padStart`, 8 TB `repeat`, `Array.make`
    80 TB, `Bytes.alloc` 100 TB: status 101, `panic: out of memory`);
    `the_bounds_of_a_for_are_read_once` mendapat batas berupa parameter
    `mut` dan counter yang melewati batas baru;
    `operands_are_read_left_to_right` mendapat guard yang menulis lalu
    gagal (kedua backend); unit
    `the_machines_memory_is_known_and_below_it_is_allowed`.

  Verifikasi: `cargo fmt` dan `cargo clippy --all-targets` bersih.
  `cargo test --no-fail-fast` di worktree: 1222 lolos, 0 gagal (dengan cek
  di `alloc::object`; sesudah dipindah, test runtime dan
  `pads_too_long_...` dijalankan ulang di kedua backend dan lolos).
  `bench/check.sh --stats-only` tanpa regresi, sebelum dan sesudah
  dipindah. Linux arm64 `--quick` (CARGO_BUILD_JOBS=2, dari salinan tanpa
  `.git`): 1220 lolos, 0 gagal. Dari worktree, `hex-types`
  `a_remote_repository_is_read_with_git` gagal di container karena
  `.git` worktree menunjuk ke path macOS; bukan perubahan ini.
- [x] **R27: server HTTP menukar isi request antar koneksi** (runtime).
  Ditemukan 2026-12-23 dari jsonstore, saat banyak klien dijawab di saat
  yang sama. (R24 sampai R26 dipakai di `docs/plan-m7.md`.)
  - **Bug:** dengan lebih dari satu worker, sebagian kecil request
    menerima body atau jawaban milik koneksi lain, 400 atau 405 untuk
    request yang benar, atau 408 sesudah 30 detik. Server echo dengan 8
    sampai 32 klien di Mac 11 core: 17 dari 67 ribu request, 4 di
    antaranya isi yang tertukar. Dengan `HEX_WORKERS=1`: 0 dari 84 ribu.
    Hanya di runtime yang dioptimasi.
  - **Sebab:** sejak 44308d2 socket dibaca ke penampung 16 KB milik
    thread (`with_read_buffer`). `Conn::fill` membaca, menunggu, lalu
    membaca lagi di satu loop. Fungsinya ter-inline, dan alamat
    penampung diambil sekali sebelum loop (satu panggilan TLV di kode
    mesinnya). Sesudah menunggu, task bisa jalan di thread lain, tetapi
    tetap memakai penampung thread lama bersama task lain di sana.
  - **Perbaikan:** `with_read_buffer` tidak di-inline, seperti
    `task::running` dan `sched::push_local`. Klien HTTP dan WebSocket
    memakai fungsi yang sama, jadi ikut benar.
  - **Ditinjau:** semua `thread_local!` di `hex-runtime`. Satu lagi
    melanggar aturan yang sama: status `Channel.receive`
    (`channel::take`). Di kode mesin sekarang alamatnya diambil di tiap
    jalan keluar, jadi belum salah; ia dipindah ke `set_status` yang tidak
    di-inline, seperti di `websocket.rs`. Hitungan `stats` bisa jatuh ke
    thread lain, tetapi atomik.
  - **Test:** `requests_at_once_keep_their_own_bodies`
    (`crates/hex-runtime/tests/http.rs`): 32 klien dijawab serentak dan
    mencocokkan isinya. Gagal seketika tanpa perbaikan, tetapi hanya
    dengan `cargo test --release -p hex-runtime --test http`; tanpa
    optimasi tidak ada yang ter-inline.

  Verifikasi: `cargo fmt` dan `cargo clippy --workspace --all-targets`
  bersih. Test baru gagal tanpa perbaikan dan lolos 8 dari 8 kali
  dengannya. `cargo test --release -p hex-runtime`: 292 lolos. Server echo
  yang sama: 0 salah dari 60 ribu request. `bench/check.sh --stats-only`
  tanpa regresi. `cargo test --workspace --no-fail-fast` di mesin yang
  sangat sibuk (load 30 sampai 99): enam test gagal, dan karena dua di
  antaranya gagal di run release, `every_test_passes_with_release_builds`
  ikut gagal. Sendirian, lima dari enam lolos (`forms_and_json_over_the_wire`
  juga dengan `HEX_E2E_RELEASE=1`).
  - `compile_time_grows_with_the_size_of_the_program` tetap gagal
    sendirian: build-nya 94 detik di load itu. Compiler tidak diubah;
    perlu diulang di mesin yang tenang.
  - `release_install_rejects_a_bad_checksum_and_keeps_the_old_one` goyah
    tanpa hubungan dengan ini: gagal dua kali, lalu lolos 12 dari 12.
    Kemungkinan karena di macOS koneksi dari `accept` mewarisi mode
    nonblocking listener-nya, jadi server kecil di test itu bisa membaca
    request kosong dan menjawab 404.
  - **Belum:** cek Linux arm64 `--quick`, dan A/B `bench/http`.
- [x] **R28: `hex build` menautkan pustaka crate lain** (`[native]`, D74).
  Ditemukan 2026-12-24.
  - **Bug:** kalau crate native sebuah paket bergantung pada crate yang
    juga menghasilkan `staticlib`, misalnya crate native paket lain,
    semua fungsi paket itu hilang saat linking ("Undefined symbols").
  - **Sebab:** `staticlib_path` mengambil `.a` pertama dari keluaran cargo.
    Cargo melaporkan crate menurut urutan selesai, jadi dependensi lebih
    dulu, dan crate yang diminta selalu terakhir.
  - **Perbaikan:** ambil `.a` yang terakhir.
  - **Test:** unit `staticlib_path_is_of_the_crate_not_of_a_dependency`, dan
    `a_native_crate_links_itself_not_the_native_crate_it_depends_on`
    (`crates/hex-cli/tests/package.rs`), yang membangun dua kali supaya
    pustaka yang sudah jadi ikut dicoba. Keduanya gagal tanpa perbaikan.

  Verifikasi: `cargo fmt --check` dan `cargo clippy --workspace
  --all-targets` bersih. `cargo test --workspace --no-fail-fast` di Mac
  yang sangat sibuk (load 60 sampai 110): 1405 lolos, 3 gagal.
  `processes_killed_and_missing` dan
  `test_std_cover_measures_the_standard_library` lolos sendirian, debug dan
  release; yang ketiga, `every_test_passes_with_release_builds`, hanya
  gagal karena yang pertama itu. Linux belum dijalankan.
- [x] **Ditinjau dan tidak diubah, dari pencarian yang sama:**
  - **`impl Ord` sendiri tanpa `impl Eq`** (`a <= b` dan `a >= b` benar,
    `a == b` salah): itu D78, yang sengaja mengizinkan `impl Ord` saja
    untuk mengurutkan menurut nama. Aturan ketat sempat ditulis, lalu
    dibatalkan (Damaera, 2026-11-28: tetap D78), karena
    `Array.toSorted(compare)` ikut menjadi error. Akibatnya sekarang
    tertulis di reference §8.
  - **`result` yang dibuang:** bukan bug. Sudah error sejak D11
    ("unused `result`"); program uji saya memakai `Int.parse`, yang
    mengembalikan `option`.
  - **`Some(())` dicetak `Some()`:** sengaja, seperti `Ok()` ditulis di
    kode (`derive.rs`).
- [ ] **Belum ditelusuri:** `tls_clients_check_certificates` gagal di
  suite penuh dan lolos sendirian (tiga kali pada 2026-11-28).
  Kemungkinan sama dengan catatan F6: sambungan ke port lokal yang
  tertutup memberi `EINVAL`, bukan `ECONNREFUSED`, di mesin ini.
- [ ] **Belum ditelusuri:** `http_streams_events_and_parts` (T213)
  goyah di Linux arm64: "a client that goes away: the feed stopped"
  kadang `false`.
- [ ] **Belum ditelusuri:** `Process.wait` tidak kembali (cek akhir F4,
  2026-12-01, Linux x86-64 diemulasi, di bawah beban suite penuh). Contoh
  doc `Process.end` (`wc -c`) menunggu lebih dari 30 menit: proses test
  masih memegang ujung tulis stdin `wc` (fd 61, sesudah `end`), dan
  sesudah `wc` dihentikan, ia dan `echo`/`true` dari contoh lain tetap
  zombie, tidak di-reap; tidak ada thread `watch` yang terlihat di
  proses itu. Contoh stdlib lolos 3 kali sendirian dan di ulangan
  `--release`. Juga terlihat: satu `app` dari test `hex dev` hidup
  yatim sampai container berhenti.

- [x] **Ditemukan di putaran kedua (2026-11-28); semuanya sudah
  diperbaiki** (B1–B11, 2026-11-28 dan 2026-11-29; sisa B6 di R23).
  Sekitar 620 program uji pada build a995cab, debug dan `--release`,
  di area yang belum tersentuh putaran pertama. Tidak ada segfault,
  kebocoran atau bug keamanan memori. Tujuh yang pertama dijalankan
  ulang dan terbukti; B4 dan B5 dari laporan saja.
  - **B1–B3, satu akar: variabel `let mut` dibaca terlambat** (hasil
    salah, kedua build). `ExprKind::Var` di `lower.rs` memberi VarId
    variabelnya sendiri, bukan salinan nilainya; hanya `let b = a` yang
    dikhususkan.
    - **B1:** `let y = { x }` lalu `x = 5` membuat `y` ikut 5; begitu
      juga array (`ys` ikut berubah sesudah `xs->Array.push`). Melanggar
      "`let` tidak pernah berubah" (§4).
    - **B2:** `for i in 0 to hi` membaca `hi` tiap putaran. Kalau badan
      loop mengubah `hi`: debug berhenti terlalu cepat, `--release`
      berputar tanpa henti.
    - **B3:** operan dibaca sesudah operan berikutnya jalan: `pair(x, {
      x = 5; x })` memberi `(5, 5)`, `y + { y = 10; y }` memberi 20;
      juga guard `switch` dan `xs[i] = { i = 2; 5 }`.
    - [x] **Selesai (2026-11-28; D203, D204 menunggu konfirmasi).**
      Pembacaan `let mut` yang tidak di dalam box memberi salinan `t =
      x` (`read_mut`), dan `lower/copies.rs` membuang salinan yang tidak
      perlu sebelum inlining dan penghitungan: aliran maju di IR
      terstruktur mencari pembacaan `t` sesudah sebuah pernyataan yang
      mungkin menulis `x`; salinan lain diganti `x` dan nomor variabel
      dirapatkan lagi. IR program contoh dan benchmark (`examples/`,
      `bench/`, termasuk stdlib) sama persis dengan sebelumnya, kecuali
      urutan baru `xs[i] = v`: tempat (indeks) dihitung sebelum nilai,
      juga untuk fungsi in-place seperti `Array.push` (D203). Batas
      `for` jadi salinan yang tetap (D204). Test e2e
      `a_let_keeps_what_a_let_mut_held`,
      `the_bounds_of_a_for_are_read_once`,
      `operands_are_read_left_to_right` dan
      `kept_reads_of_let_mut_objects_count_their_references` (kedua
      backend, cek kebocoran), dan test unit di `copies.rs`.
  - **B6: `String.padStart`/`padEnd` dengan panjang raksasa
    menghentikan seluruh proses** (`memory allocation ... failed`,
    SIGABRT), bukan panic "out of memory" yang ditangkap `Task.isolate`
    seperti `Array.make` dan `String.repeat`. `hex_string_pad`
    (`string.rs`) mengumpulkan ke `String` Rust. Terkait:
    `Array.make(Int.maxValue, ())` macet.
    - [x] **Selesai (2026-11-29; D214 diputuskan (A), Damaera 2026-11-29).**
      `hex_string_pad` menghitung ukuran hasil dulu (`pad` utuh sekian
      kali, lalu potongannya, dengan `checked_*`) dan menulisnya ke satu
      string (`build`). `padStart`/`padEnd` panic "pad length N makes a
      string too long" di atas 2^61 karakter (kalau `pad` tidak kosong),
      seperti `String.repeat`, jadi `Task.isolate` menangkapnya. Ukuran
      di bawah itu yang tidak bisa dialokasikan menjadi `panic: out of
      memory` dengan status 101, seperti `Array.make(2^60, "x")`, bukan
      lagi SIGABRT (134). Ternyata OOM dari runtime belum pernah bisa
      ditangkap `Task.isolate`, juga untuk `Array.make`; itu D214.
    - **Akar yang sama, ikut diperbaiki:** `String.replaceAll` dengan
      pengganti yang lebih panjang dari polanya (hasilnya bisa jauh
      lebih besar dari input) tumbuh dengan `try_reserve`; pengganti yang
      tidak lebih panjang tetap lewat `str::replace`, yang hasilnya tidak
      lebih besar dari input dan punya jalur cepat untuk satu byte.
      `Crypto.randomBytes(n)` dan `pbkdf2Sha256(~length)` membuat `bytes`
      dulu (mimalloc) dan mengisinya di tempat, bukan `vec![0; n]`.
    - **Ditinjau, tidak diubah:** `replace`, `toUpperCase`/`toLowerCase`,
      `split`, `Array.join`, base64/hex: ukurannya kelipatan kecil dari
      input yang sudah ada di memori. Sisa: `Regex.replace`/`replaceAll`
      (`regex.rs`) masih membangun `String` Rust, dengan pengganti
      `$1`, jadi hasil raksasa masih abort; perbaikannya sama dengan
      `replaceAll` (`try_reserve`).
    - **`Array.make(Int.maxValue, ())` bukan akar yang sama.** Elemen
      `unit` berukuran nol, jadi `withCapacity` tidak butuh memori dan
      `make` menjalankan `push` 2^63 kali; 10^8 kali sudah sekitar 1
      detik. Tidak macet di runtime: `Task.timeout` menghentikannya. JS
      menolak panjang array di atas 2^32 − 1 (RangeError); batas seperti
      itu perlu keputusan sendiri, belum dibuat.
    - **Kecepatan** (A/B release, instruksi): `replaceAll("-", "+")` 2
      juta kali 1.804M → 1.807M; escape HTML (`&` dan `<`) 1 juta kali
      5.473M → 4.920M (ruang untuk satu pengganti sejak awal);
      `padStart(2, "0")` 2 juta kali 731M → 474M; `padEnd(40, "-=")`
      8.532M → 2.186M.
    - **Test:** e2e
      `pads_too_long_panic_and_sizes_too_big_are_out_of_memory` (kedua
      backend), unit
      `pads_and_replacements_are_sized_before_they_are_written` dan
      `random_bytes_and_keys_are_made_where_they_are_filled`.
  - **B4: compiler kena stack overflow pada rantai datar yang panjang**
    (`1 + 1 + ...` 2.000 suku di biner debug, `else if` 1.600): parser
    membatasi kedalaman bersarang (`MAX_DEPTH`), tetapi rantai kiri
    dibangun berulang dan pass sesudahnya rekursif.
    - [x] **Selesai (2026-11-29; D240 menunggu konfirmasi).** Perintah
      `hex` jalan di thread dengan stack 1 GiB (`main.rs`; dicoba lagi
      dengan 256 dan 64 MiB kalau thread tidak bisa dibuat), jadi semua
      pass, `hex fmt` dan `hex lsp` ikut tanpa diubah. Diukur di build
      debug: sekitar 4 KB stack per suku `+` dan 8 KB per `else if`,
      jadi sekitar 250.000 dan 130.000 suku muat. 10.000 suku `+` dan 10.000
      `else if` build dan jalan (juga 50.000 suku `+`, 23 detik di
      backend). Tidak ada batas panjang rantai; (B) di D240 menambahnya.
      Test e2e `long_flat_chains_build_and_run` (kedua backend: `+`,
      `else if`, `||`, `&&`, `->`).
  - **B5: waktu compile tumbuh lebih cepat dari linear:** literal array
    4.000 int 15 detik; `switch` 500 lengan int 18 detik, 1.000 lengan
    lebih dari 60 detik; `switch` 400 string 10 detik.
    - [x] **Selesai (2026-11-29; D241).** Profil (`sample`) menunjuk
      `rc.rs`: hidup-matinya variabel dihitung ulang di bawah tiap
      tingkat rantai `else if` (yang juga `switch`), oleh setiap pass yang
      jalan di blok, dan literal array menahan semua elemennya hidup
      sekaligus. `Flow::of` menghitung satu blok dan blok di dalamnya
      sekali, dan `insert_block`, `reuse_block`, `each_after` dan
      `in_loops` (`escape.rs`) membacanya; literal dengan lebih dari 64
      elemen dibangun dengan arraynya dulu (konstanta dibuat di tempat
      disimpan, yang lain didorong satu per satu). Build debug `hex`,
      sebelum dan sesudah: `switch` 500 lengan 12,3 s → 0,7 s, 1.000
      lengan lebih dari 60 s → 1,2 s; `switch` 400 string 7,2 s → 0,6 s;
      array 4.000 int 13,2 s → 0,7 s; array 1.000 hasil panggilan 45 s →
      0,7 s (2.000: 222 s → 1,5 s); `else if` 1.600 21,6 s → 0,7 s. Build
      release `hex` (`switch` 1.000 lengan): 7,4 s → 0,3 s. `--release`
      (LLVM): array 4.000 int tetap 7 sampai 9 s (linear, sekitar 2 ms
      per elemen), tidak diubah. IR dan kode contoh dan benchmark sama
      persis dengan HEAD (44 berkas hasil build dibandingkan byte per
      byte); `bench/check.sh --stats-only` tanpa selisih. Waktu
      CPU, mesin yang sibuk. Test unit
      `an_else_if_chain_is_looked_at_a_few_times_not_once_per_level`
      (hitungan pekerjaan, bukan waktu), e2e
      `compile_time_grows_with_the_size_of_the_program` dan
      `a_long_literal_released_what_it_had_made_when_an_element_panics`
      (kedua backend). Tidak diubah (D241): LLVM sekitar 2 ms per elemen
      literal (linear), Cranelift untuk satu fungsi dengan puluhan ribu
      pernyataan, dan himpunan hidup yang besar di luar literal.
  - **B7: trait berparameter tipe:** method yang tidak menyebut
    parameternya tidak bisa dipanggil (`trait Sized<'a>` dengan `size:
    self => int`: "mismatched types").
    - [x] **Selesai (2026-11-29).** `Subst::generalize` hanya mengambil
      variabel dari tipe operasinya, jadi `'a` yang hanya disebut trait
      yang dideklarasikan untuk `self` (`self: Sized<'a>`) tetap satu
      variabel kaku untuk semua pemakaian, dan `impl Sized<string>` tidak
      cocok dengannya. Kini variabel di argumen trait yang dideklarasikan
      ikut digeneralisasi, jadi tiap pemakaian mendapat `'a` baru yang
      ditentukan `impl` tipe nilainya. Ini juga berlaku untuk `where 'a:
      Sized` dan batas yang disimpulkan. Monomorphization tidak perlu
      diubah: impl dipilih dari tipe `self`. Saran di error "does not
      implement" menulis `impl Sized<...> for string` untuk trait
      berparameter. Test `trait_parameters_only_an_impl_decides`
      (checker) dan e2e `trait_parameters_an_impl_decides_run` (kedua
      backend: impl biasa, generik `box<'t>`, `array<int>`, trait dua
      parameter, `where`, batas yang disimpulkan, operasi sebagai nilai).
  - **B8: `for` atas `Map` dan `Set` ditolak,** padahal reference §6
    dan §8 menyebut map bisa di-iterasi. `Map.entries` jalan.
    - [x] **Selesai (2026-11-29).** `lib/core/Map.hex` dan `Set.hex`
      punya `impl Iterable` (D77): `Map` memberi pasangan `(key, value)`
      dan `Set` nilainya, dalam urutan sisip, seperti JS `for...of` dan
      `Iter.fromMap`/`fromSet` (D92, D157); checker dan lowering tidak
      perlu jalur baru. Seperti array, koleksinya dijalani sebagaimana
      saat loop mulai, jadi badan yang mengubah `let mut m` tidak
      mengubah putarannya; kalimatnya masuk reference §6. Test
      `for_over_maps_and_sets` (checker) dan e2e
      `for_walks_maps_and_sets` (kedua backend, map dan set kosong,
      badan yang menambah dan menghapus kunci, `break`, `continue`).
  - **B9: `@deriving(Json)` menolak semua tipe angka selain `int` dan
    `float`,** padahal tabel reference §8 menyebut angka lain dan
    `i128`/`u128` sebagai string.
    - [x] **Selesai (2026-11-29; D209).** Checker menerima semua tipe
      angka; lowering memanggil writer dan reader per tipe di
      `core/Json.hex` (`u8`, `u8Text`, `u8At`, `u8TextAt`, ...). Yang muat
      di `int` menjadi `Integer`; `u64` di atas `Int.maxValue` lewat kasus
      tersembunyi `Unsigned(u64)` di `node`, yang juga dibuat `Json.parse`
      (di Hex dan di runtime, `visit_u64`) sebagai ganti `float`, jadi
      `u64` bolak-balik tepat; `i128`/`u128` string; `f32` dengan teks
      terpendeknya (dua nilai, +-7.038531e-26, yang tidak kembali lewat
      `float` ditulis tepat; dicek untuk semua `f32`). Error decode:
      `WrongType` dengan rentang dan angkanya (`expected u8 (0 to 255) at
      $.age, found 300`). `@Json.string` untuk semua angka,
      `@Json.default` dengan literal berakhiran (`0u8`; `300u8` mendapat
      error rentang literal). Test `json_numbers` dan
      `json_deriving_errors` (checker), e2e `json_numbers_of_every_type`
      (kedua backend: batas min/max, `Json.Codec`, setiap error), test
      runtime untuk `Unsigned`. Program yang memakai `Json` kini memuat
      modul `I8`–`U128` dan `F32`.
  - **B10: `hex fmt` menolak file dengan komentar di dalam `${ }`**
    ("formatting would lose a comment").
    - [x] **Selesai (2026-11-29; D242 menunggu konfirmasi).** Teks antara
      dua ekspresi template disalin apa adanya dengan komentarnya, tetapi
      komentar itu tetap tercatat belum ditulis dan keluar lagi di tempat
      lain. Kini komentar yang disalin diambil dari yang belum ditulis;
      `/* ... */` di samping ekspresi tetap di tempatnya dengan satu
      spasi (`${x /* c */}`, `${/* d */ x}`), dan ekspresi yang memuat
      komentar di dalamnya disalin apa adanya, karena tata letaknya akan
      memecah baris. Snapshot `comments_inside_a_template_stay`.
  - **B11, kecil:** pesan panic `Int.shiftLeft(1, 64)` berbunyi "a int"
    dan "64 - 1" yang tidak dihitung; fungsi generik lokal beranotasi
    (`let id = (x: 'a): 'a => x` di dalam fungsi) tidak bisa dipakai.
    - [x] **Pesan shift selesai (2026-11-29).** Template
      `lib/core/integer.hex` punya `{an}` ("an" untuk tipe bertanda, "a"
      untuk `u8`–`u128`) dan `{last}` (lebar dikurangi satu), jadi
      `shiftLeft`/`shiftRight` semua tipe bilangan bulat panic "cannot
      shift an int by 64 places; use 0 to 63". Snapshot e2e di
      `integer_modules_for_every_width` (`Int`, `I8`, `U8`, `U128`, kedua
      backend).
    - [x] **Fungsi generik lokal beranotasi selesai (2026-11-29; D220
      diputuskan (A), Damaera 2026-11-29).** `let` lokal tanpa anotasi
      sudah generik (D21 butir 8); yang beranotasi gagal karena resolver
      membuat `'a` milik seluruh binding tingkat atas (D5). Kini variabel
      yang pertama disebut di anotasi `let` lokal (atau `let rec`) milik
      `let` itu (`Resolution::local_type_vars`), keluar dari cakupan
      sesudahnya, dan checker membuatnya pada level `let`-nya, jadi
      `generalize` mengambilnya. Nama yang sudah disebut anotasi luar
      tetap milik luar. Kalimatnya masuk reference §5. Seperti `let` lokal
      tanpa anotasi, fungsi generik lokal yang memakai `let mut` masih
      ditolak ("cannot be compiled yet"). Test
      `local_lets_are_generic_in_their_own_type_variables` (checker) dan
      e2e `annotated_local_functions_are_generic` (kedua backend: `where`,
      `let rec`, variabel luar di samping variabel sendiri, nama yang
      dipakai ulang, operasi sebagai nilai).
  - **Pertanyaan yang spec belum jawab** (tidak dihitung bug):
    `Some(None)` dan NaN di JSON, cara meneruskan `option` ke argumen
    `=?`, tipe fungsi berlabel, backtick dan `${` literal di dalam
    template, `String.slice` di tengah karakter (D344: `None`;
    `unsafeSlice` panic), kunci yang
    diganti `Map.set`, `Task.timeout` dengan `~ms=0`, dan deadlock
    channel yang macet diam-diam.

- [ ] **Ditemukan saat membuat situs dokumentasi (DOC7 di
  `docs/plan-docs.md`, 2026-11-29), belum diperbaiki.** Dicoba ulang
  dengan `hex` dari commit b00764a.
  - **B12: record satu field tidak bisa ditulis singkat.** `{name, age}`
    dibaca sebagai record dengan field singkat, tetapi `{name}` dibaca
    sebagai blok berisi `name`. Jadi `let a: r = {name}` gagal dengan
    "expected `r`, found `string`", dan `Std({name})` dengan "expected
    `Std`, found `string`" (yang juga menyebut konstruktor sebagai
    tipe). Di pattern, `{name}` jalan. Reference §7 tidak menyebut field
    singkat sama sekali, jadi ada dua hal: keputusan (apakah field
    singkat masuk spec, dan apa arti `{name}`), dan paling sedikit pesan
    error yang menyarankan `{name: name}` kalau blok berisi satu nama
    ditemukan di tempat record dengan field itu diharapkan.
    Diputuskan (D248, Damaera 2026-11-30): `{name}` tetap blok, seperti
    ReScript; reference §7 ditulis di DOC17. Yang tersisa di sini hanya
    pesan error itu.
  - **B13: `hex test` mencetak `Console.log` dari test yang lolos**
    (D245 (b), Damaera 2026-11-30). `hex help test` berkata "Only
    failures are printed", tetapi hanya `example...` yang keluarannya
    ditangkap (`crates/hex-runtime/src/test.rs`). Yang diputuskan:
    keluaran tiap test ditangkap dan dicetak hanya kalau test-nya gagal
    atau dengan `-v`, seperti `go test`. Stdlib §7 ditulis di DOC17.
    Catatan: test pewarna di `docs/site/` membaca angka dari keluaran
    test yang lolos (`docs_site_builds`), jadi test itu perlu `-v`
    sesudah ini.
  - **B14: `logger` tidak mencatat id request dalam urutan yang
    disarankan** (D247 (b), Damaera 2026-11-30). Stdlib §5 menyarankan
    `logger`, `requestId`, ..., dan dengan urutan itu `logger` di luar
    `requestId`. Yang diputuskan: urutan tetap, dan `logger` membaca id
    yang dibuat `requestId` di dalamnya (dari header jawaban
    `x-request-id`). **Diperbaiki di T218** (contohnya memakai urutan
    itu): `logger` mengambil id dari `x-request-id` jawaban kalau
    request-nya belum punya; doc `logger` dan stdlib §5 ("not built
    yet" dihapus) ikut; e2e `middleware_in_http_test` memeriksa baris
    `INFO` juga, dan `middleware_over_the_wire` menunggu `id=wire-1` di
    baris `msg=request`.
  - **B15: `Attr.safeUrl` bisa dilewati dengan karakter kontrol di
    depan alamat** (temuan DOC18, 2026-11-30). `safeUrl`
    (`lib/hex/Attr.hex`) memakai `String.trim` lalu membuang tab, LF dan
    CR sebelum mencari `javascript:`. Browser membuang semua karakter
    kontrol C0 dan spasi di depan alamat (parser URL WHATWG), dan
    `String.trim` tidak membuang karakter kontrol. Jadi
    `Attr.href("\u{1}javascript:alert(1)")` ditulis apa adanya (dicoba
    dengan `hex` 67bfe10), dan browser menjalankannya sebagai
    `javascript:` (`new URL` di Node memberi `javascript:`). Yang
    diperlukan: sebelum membandingkan, buang karakter sampai spasi di
    depan, seperti `blocked` di `lib/hex/Markdown.hex`, dengan test
    untuk `\u{1}`, `\u{0}` dan spasi di depan dan untuk tab di dalam
    skema. Daftar skemanya tetap (D250 (A), Damaera 2026-11-30:
    `Attr` dan `Markdown.toHtml` sengaja berbeda). Sekalian: doc comment
    `Markdown.toHtml` (`lib/hex/Markdown.hex`) dan komentar `safe_url`
    di `crates/hex-cli/src/doc.rs` masih berkata "as `Attr.href` does";
    diganti seperti kalimat stdlib §6. Sesudahnya `scripts/install.sh`.
    **Diperbaiki (2026-12-02):** `safeUrl` membuang dulu byte sampai
    dan termasuk spasi (U+0000–U+0020) di depan bagian sebelum `:`,
    baru `trimStart`, huruf kecil dan pembuangan tab/LF/CR; pembuangan
    di depan hanya memperpendek, jadi cek `colon < 8` tidak bergeser
    (karakter kontrol di depan hanya membuat posisi `:` lebih besar).
    Daftar skema tetap (D250 (A), dipindah ke `decisions/m5.md`). Doc
    `Markdown.toHtml` dan komentar `safe_url` di `doc.rs` kini memakai
    kalimat stdlib §6 (nilainya sama dengan `Attr.href`, daftarnya
    lebih panjang). Test: e2e `attr_safe_url_drops_leading_controls`
    (`\u{1}`, `\u{0}`, `\u{1f}`, spasi, campuran karakter kontrol,
    `vbscript:`, tab/LF/CR di dalam skema, alamat biasa tidak berubah,
    dan `src`/`action`) dan contoh doc `Attr.href`;
    `html_attribute_checks_read_bytes` (T260) tetap lolos.

- [x] **P-256, verifikasi RSA dan modul `Jwt`** (stdlib §6, D370).
  Fitur, bukan bug; dikerjakan di luar fase atas keputusan Damaera
  (2026-12-23), untuk port signin. `Crypto.P256`, `Crypto.Rsa` dan
  `lib/hex/Jwt.hex`, tanpa crate baru. Test: e2e `jwt_like_node` (token
  dan kunci dari Node, dan token yang harus ditolak), unit
  `p256_and_rsa_verify_what_openssl_signed`, snapshot
  `jwt_and_p256_signatures`.

## Urutan dan ketergantungan

- **Mulai setelah M5.** F6 butuh `Sql`, driver, dan `Date` (T131–T135,
  T153). F3 butuh `--target` (T141).
- **F0 dulu.** T191 selesai sebelum tugas lain di M6, karena menyentuh
  lexer, `hex fmt` dan LSP, dan semua kode sesudahnya memakai `/** */`.
  T192 boleh berjalan sejajar dengan F1–F3, asalkan modul yang sedang
  diubah tugas lain tidak didokumentasikan bersamaan.
- **F0b sesudah T191,** dan sebelum T192, F1, F2, F6 dan F7. Urutannya
  T219, T220, T222, T231, lalu T226, T223, T227 dan T224 satu per satu
  (semuanya menyentuh resolver atau loader), dan T225 terakhir. T223
  sesudah T226 (D146): ia menolak paket `hex/...` dan `[sql]`, yang
  dipakai driver sampai T226 selesai. F6 (SQL
  bertipe) menunggu
  T226, karena `Query` dibangun di atas driver bawaan.
- **F1, F2 dan F3 bisa jalan sejajar.** F1 dan F2 hanya menyentuh
  `lib/std` dan modul runtime masing-masing.
- **F3:** T209 (hapus `Alpine`) boleh langsung sesudah T154. T211
  menunggu T129 (streaming `Http.html`, M5) dan T210, T244 menunggu
  T211, dan T245 menunggu T244. T210 memakai route
  dari T172, karena `Http.Route` dihapus (D109). T178 (`hex dev`)
  tidak bergantung pada yang lain di F3.
- **F4:** T212 dulu, karena T217 (CSRF) memakai cookie. T213 menunggu
  T193 (`Channel.trySend`) dan T159 (brotli) untuk T216. T214 memakai
  `Crypto` dan `Channel` dan boleh sejajar dengan T213, tapi keduanya
  menyentuh `hex-runtime/src/http` dan `conns.rs`, jadi jangan bersamaan.
  T215 menyentuh `http/form.rs` dan T160 (`Fs.openFile`) untuk file
  sementara. T218 terakhir.
- **F5 (T229, T230)** paling akhir sebelum F8: T230 mengubah codec JSON
  dan SQL serta fungsi array, jadi lebih aman sesudah F1, F4 dan F6
  selesai memakainya. T229 boleh kapan saja sesudah T220.
- **F6 tidak bergantung pada F3,** dan bisa dimulai sejajar setelah
  T154 dan T226 (`Sql.t<'d>`, D140). Aturan workspace di T183 menunggu
  T188.
- **F7 tidak bergantung pada fase lain,** kecuali T158: `Toml`
  menggantikan parser `hex.toml` (D107), jadi T158 selesai sebelum T187.
  T188 menyentuh LSP dan cache compile, jadi jangan dikerjakan sejajar
  dengan tugas lain yang menyentuh `hex-lsp` atau `cache.rs`.
- Risiko terbesar ada di T180 (penerjemahan lambda), dan di T210–T211
  karena sumbernya htmx 4 yang baru dirilis (4.0.2, 2026-11-18) dan
  dokumentasinya masih bergeser. T180 dikerjakan lebih dulu di
  fasenya.

## Belum di M6

- **Island dan wasm:** dibatalkan (D133), bukan ditunda. Ditinjau lagi
  hanya kalau ada kebutuhan nyata yang tidak tertutup htmx 4 dengan
  `hx-live`.
- **htmx:** ekstensi komunitas di luar D134, dan klien WebSocket
  (`hex/websocket`, bawaan menurut D136).
- **Usulan stdlib di luar M6 (D135):** hashing password
  (argon2), email SMTP, job dan cron, cache dengan TTL, metrics dan
  tracing, CSV, `Decimal`, Markdown, sanitasi HTML, OpenAPI dari route
  bertipe, penyimpanan objek S3. Migrasi database sudah ada (T183).
- **SQL:** MySQL (`hex/mysql`), `Query.filter` satu ke banyak di dalam
  `map` (D102), dan `lateral` join.
- **Replikasi di atas Turso (D198):** satu penulis dan beberapa replica
  baca, seperti LiteFS, dengan pustaka Turso dipakai langsung di setiap
  node. Semula dicatat "diarahkan ke M8" (2026-11-28); itu keliru,
  karena M8 sudah punya draf dengan isi lain (UI lintas-target).
  Dibetulkan 2026-12-02 menjadi "sesudah M7, milestone belum
  ditentukan", lalu diputuskan hari itu juga: fase di M7 (D312,
  `docs/plan-m7.md`). `turso::sync` dan pencatatan perubahan (CDC)
  Turso diperiksa di T246 (D198, "Catatan T246 untuk replikasi"): io bisa
  diganti lewat `with_io_impl`, log logis `.db-log` di mode MVCC, CDC
  per koneksi ke `turso_cdc`, dan `turso::sync` butuh server
  `tursodb --sync-server` yang tidak ada di crates.io.
- **Platform:** Windows, x86-64 dan arm64 (D113).
- **Setelah v0.1:** WebSocket, HTTP/3, `select`, `dyn`, associated
  types, dan mode embedded (overview, Non-goals).
- **M7** (`docs/plan-m7.md`, draf; D311): deriving buatan pengguna, di
  atas lapisan refleksi internal dari T172 dan T179 (D112).
- **Runtime per modul `hex/...`:** binary tidak mengecil karena D136;
  memecah `hex-runtime` dengan feature flag (tanpa `rustls`, `h2` dan
  `ring` untuk program yang tidak memakai `hex/http`, `hex/tls` atau
  `hex/crypto`) adalah keputusan terpisah, setelah M6.
- **Destructuring modul** (`let {exec} = Sql`): tidak di M6.
- **`import` di bahasa:** dibatalkan (D138), bukan ditunda.
