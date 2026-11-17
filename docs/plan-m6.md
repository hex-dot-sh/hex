# Rencana M6: bertipe dari SQL sampai HTML

**Status: draf, belum disetujui** (ditulis 2026-11-14, saat M5 masih
berjalan). Cakupan dipilih 2026-11-14: island WASM (D101), SQL bertipe
(D102), dan sisa stdlib yang belum masuk M5. Usulan U1–U12 diputuskan
hari itu juga sebagai D105–D108. Sesudahnya ditambah routing bertipe
(D109), workspace (D110) dan dependency git (D111). D102 diputuskan
hari itu juga. D25 masih terbuka. Rencana M5 ada di `docs/plan-m5.md`.

Sumber:

- `CLAUDE.md` dan `docs/roadmap.md` (M6);
- stdlib §2 (lapisan `core` tanpa runtime), §3 (`Iter`), §4 (`Path`,
  `Process`, `Fs` dengan handle), §5 (HTML pages, tabel tingkat
  interaktivitas), §6 (`Toml`, `Regex`, `Compress`, `Sql`), §7
  (`Test.golden`, `Test.serial`, `-cover`, override) dan §9;
- reference §8 (Deriving, `Iterable`) dan §13 (Programs and packages);
- overview (`hex dev` me-reload browser; Non-goals: mode tanpa runtime);
- D25 (`Fs.open`), D86–D87 (driver `Sql`), D88 (target), D92 (`Date`),
  D95 (`Sql` seperti Turso), D101 (island WASM), D102 (SQL bertipe),
  D104 (`Http.Body`).

## Titik awal (perkiraan, saat M5 selesai)

Bagian ini ditulis sebelum M5 selesai. Isinya diperiksa ulang saat
rencana disetujui.

- **Web:** `Html`, `Attr`, `Htmx` dan `Alpine` bertipe (T128, D101,
  D104), `Http.html` dengan streaming dan form (T129), TLS, HTTP/2, dan
  `Http.fetch`. `Html.t` hanya untuk server; belum ada event, vdom, atau
  kode yang jalan di browser.
- **Database:** `Sql` seperti Turso dengan `@deriving(sql)` (T131–T133),
  `hex/sqlite` dan `hex/postgres` (T134–T135). Query ditulis sebagai
  string SQL.
- **Codegen:** Cranelift untuk debug dan LLVM 19 untuk `--release`, dengan
  `--target` untuk macOS dan Linux (T141; Windows ditunda, D113). Keluaran
  LLVM menganggap ada runtime penuh:
  - stack task dicek di awal setiap fungsi (D46), dan budget dihitung
    mundur (D30);
  - panic lewat unwinder sistem (D68);
  - `hex_code_table` dan frame pointer dipakai untuk profil (D22, T139).
  
  Belum ada target `wasm32`.
- **Runtime:** satu crate `hex-runtime` dengan `std`, `mio`, `mimalloc`,
  `ring`, `rustls` dan `h2`. Objek, string, array, angka, `Show` dan
  `Json` ada di crate itu juga, jadi belum bisa dipakai tanpa sistem
  operasi.
- **Stdlib:** belum ada `Path`, `Process`, `Toml`, `Regex`, `Compress`,
  `Iter`, `Fs.open` dengan handle file (D25 masih terbuka), atau zona
  waktu bernama di `Date`. Trait `Iterable` sudah ada (prelude).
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

- **island:**
  - island yang ditulis dalam Hex (`Island.make`, D105), dengan `init`, `update` dan
    `view` seperti Elm, dikompilasi ke WebAssembly lewat LLVM;
  - props dicek di kedua sisi;
  - halaman dirender di server lalu di-hydrate di browser;
  - satu modul wasm per app;
- **ukuran:** app contoh di bawah 50 KB gzip, dan ukurannya dijaga
  penjaga regresi seperti suite benchmark;
- **SQL bertipe (D102):**
  - tabel ditulis sebagai record dengan `@deriving(table)`, dan query
    sebagai rangkaian `Query.*` yang diterjemahkan ke SQL saat build;
  - migration dibuat oleh `hex db generate`;
  - Postgres dan SQLite sama-sama didukung;
- **sisa stdlib:** `Path`, `Process`, `Toml`, `Regex`, `Compress`,
  `Iter`, `Fs.open` dengan `File`, dan zona waktu bernama;
- **sisa test:** `Test.golden`, `Test.serial`, `-cover`, `./sub/...`,
  dan override `Time`, `Env` dan `Log`;
- **`hex dev`** me-reload browser setelah setiap perubahan, termasuk
  perubahan island;
- **paket:** workspace dengan satu `hex.lock` di root, perintah dari
  root, `target/` bersama dan LSP lintas member (D110), dan dependency
  dari git (D111);
- **penerimaan:**
  - aplikasi contoh `examples/m6/` jalan persis seperti ditulis (T186),
    dengan kedua backend untuk server, di macOS dan Linux;
  - island-nya diuji di browser sungguhan;
  - penerimaan M1–M5 tetap lolos, dan penjaga regresi (T81) tidak
    menemukan regresi.

Penomoran tugas melanjutkan M5 (T154 dan seterusnya). Kalau M5 masih
menambah tugas saat rencana ini disetujui, nomor di sini digeser dulu.
Seperti di M5, nomor tidak diubah saat rencana ditambah, jadi urutannya
mengikuti fase, bukan nomor: T191–T192 ada di F0, T193 di F2, dan fase
paket (T187–T190) ada sebelum penutup (T185–T186).

## Cara kerja

Sama dengan M5, ditambah:

- **Satu bahasa di kedua sisi.** Island, query dan halaman ditulis dalam
  Hex. Tidak ada string JS di atribut (sudah di D101), dan tidak ada
  string SQL untuk query yang tercakup `Query`. Jalan keluarnya
  (`Alpine.unchecked`, `Sql.execute`) tetap ada dan terlihat waktu
  review.
- **Bagian bersama tidak boleh melambat.** Pemecahan runtime (T167)
  menyentuh objek, string dan angka yang dipakai server, jadi tugas itu
  wajib lolos penjaga T81 di macOS dan Linux sebelum commit.
- **Ukuran adalah fitur.** Setiap tugas F4–F5 mencatat ukuran wasm
  contoh (raw, gzip, brotli) di pesan commit. Bench ukuran (T176) masuk
  suite.
- **Test di browser sungguhan** jalan di Docker (Chromium headless),
  seperti PostgreSQL di M5. Logika island (`update`, `view`) tetap diuji
  dengan `hex test` biasa di host, tanpa browser.
- **Nama dari JS dan Node** untuk modul stdlib baru (D92, D94), kecuali
  ada alasan tertulis: `Path` seperti `path`, `Regex` seperti `RegExp`.
- **Dokumentasi ikut di tugas yang sama.** Setelah T191 dan T192, setiap
  item `pub` baru di stdlib datang dengan `/** */` dan contohnya, di tugas
  yang membuatnya. Test T192 menjaganya.

## Keputusan

Sudah diputuskan (lihat `docs/decisions.md`):

| Keputusan | Isi | Tugas |
| --- | --- | --- |
| D102 | SQL bertipe: `@deriving(table)` dengan atribut `@table.*`, `Query` yang diterjemahkan ke SQL saat build, migration lewat `hex db`; tipe insert `userInsert`; `Date.t` di SQLite sebagai teks ISO UTC; collation per byte (`collate "C"`) | F6 |
| D103 | Doc comment `/** */`, dan deskripsi serta contoh seperti ReScript di setiap item `pub` stdlib | T191–T192 |
| D101 | Island ditulis dalam Hex dan dikompilasi ke WASM lewat LLVM; satu modul wasm per app; di bawah 50 KB gzip; `Http.live` dihapus | F3–F5 |
| D105 | `Html.node<'msg>` dengan `Html.t = node<unit>`; island sebagai nilai `@client let x = Island.make(~init, ~update, ~view)`, beberapa per file; `Island.mount`; panggilan ke server lewat `Cmd.call` dengan route bertipe (bentuknya di D109); kode island hanya memakai `core`, `Json`, `Html`, `Attr`, `Events`, `Cmd`, `Island`, `Time`, `Date` dan `Log`, dicek dari fungsi yang dicapainya | T169–T174 |
| D106 | Panic menjadi trap untuk semua island; `tail-call` wajib; `hex-runtime-core` (`no_std`) dengan `ryu` dan parser float/JSON sendiri; aset ditanam di binary, path bawaan `/_hex/` dan bisa diubah di `hex.toml`; island selalu lewat LLVM (`-O1` dengan cache untuk debug); test dengan `Island.test`, `wasmi` dan Chromium di Docker | T166–T168, T175–T178 |
| D107 | `Compress` seperti `zlib` Node termasuk brotli (`flate2`, `brotli`); `Regex` di atas crate `regex`; `Toml` di `std` lewat crate `toml`, menggantikan parser `hex.toml` (D45); zona waktu seperti Go (database sistem, atau data tanam lewat `hex.toml`) | T157–T159, T165 |
| D108 | `Path` seperti `node:path`; `Process.run` dan `spawn` seperti `child_process.spawn`, tanpa shell; `Regex` seperti `RegExp` | T155, T157, T161 |
| D109 | Routing bertipe dengan pattern matching: route sebagai variant dengan `@deriving(route)` dan `Reply.t<'a>`; `Api.parse`, `Api.Client.*` dan `Api.href`; menggantikan `Http.Route.json` di D105. Atribut memakai `@route.*` (D102); tiga pertanyaan lain (nasib `Http.Route` M5, error bertipe, `hex api`) diputuskan sebelum T172 | T172 |
| D110 | Workspace: `[workspace] members`, `{ workspace = true }`, satu `hex.lock` di root, perintah dari root dengan `-p`, `target/` bersama, LSP lintas member; siklus tetap error | T187–T189 |
| D111 | Dependency git seperti Cargo: `{ git, tag \| rev \| branch }`, sha commit dan sha256 di lock, arsip lewat `curl` atau perintah `git`; tidak bisa di-publish ke registry | T190 |
| D112 | Deriving buatan pengguna di M7; di M6, `@deriving(route)` dan `@deriving(table)` ditulis di atas lapisan refleksi internal, tanpa API baru untuk pengguna | T172, T179 |
| D123 | SSG lewat `Http.prerender(app, ~paths, ~outDir)` dengan router yang sama untuk serve dan build; `Fs.mkdir`, `readDir`, `copy`, `remove`, `readBytes`, `writeBytes` seperti Node | T204, T205 |
| D98, D99 | `Channel.receive` dibuka; `Channel.trySend` memberi `result<unit, channelError>` dengan `Full \| Closed`, tanpa menunggu; `send` tidak berubah | T193 |

Masih terbuka, diputuskan sebelum tugas yang memakainya:

| Keputusan | Isi | Tugas |
| --- | --- | --- |
| D25 | Nama `Fs.open` (`open` adalah kata kunci) | T160 |
| D114 | Apakah contoh di doc comment dijalankan `hex test`, seperti doctest | T192 |

## Arsitektur M6

```
hex-runtime-core (baru, no_std)
  object, rc, string, array, map, set, num, show, hash, json
  fmt       format dan parse float lewat ryu, tanpa core::fmt (D106)
hex-runtime
  memakai hex-runtime-core; scheduler, io, http, tls, crypto seperti M5
  process   Process.run dan spawn, pipe, sinyal; Unix (D113)
  fs        File (D25)
  regex, compress, toml, tz
hex-runtime-wasm (baru, no_std, wasm32)
  alloc     size-class
  dom       jembatan DOM lewat import, vdom, diff, keyed list, hydrate
  cmd       Cmd.call lewat fetch milik browser, Cmd.after
  glue.js   ditanam di hex-cli
lib/std
  path, process, toml, regex, compress, iter
  html      Html.node<'msg>, Html.t = node<unit> (D105)
  events, cmd, island (D105)
  reply     Reply.t<'a>, Http.routes, Http.client, Http.Call (D109)
  query     Query.* (D102)
hex-types
  client    Island.make: tanda tangan, batas kode island (D105)
  route     @deriving(route): parse, Client, href; cek path (D109)
  deriving  @deriving(table), tipe insert
  query     penerjemahan lambda Query ke ekspresi SQL
hex-codegen
  wasm      target wasm32 di LLVM: tanpa cek stack, budget, unwind,
            dan tabel kode; tail-call (D106)
  cover     instrumentasi untuk -cover
hex-cli
  build     app.wasm ditanam di binary (D106)
  dev       reload browser lewat SSE
  db        hex db generate, migrate, push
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

- [ ] **T154: Spec M6.** Spec diperbarui untuk D102 dan D105–D113,
  setelah D25 diputuskan:
  - reference: `@client`, `@deriving(table)` dan atribut `@table.*`,
    `@deriving(route)`;
  - stdlib §5 (island, `Events`, `Cmd`, `Island`, routing dengan
    `Reply`, D109), §6 (`Query`, `Compress` dengan brotli) dan §4
    (`Path`, `Process`);
  - overview: `hex db`, dan wasm di urutan langkah compiler.

  Tidak ada kode di tugas ini.
- [ ] **T191: Doc comment `/** */`** (D103):
  - `/** */` menempel ke item berikutnya, termasuk di atas decorator,
    dan `/***` di awal file adalah dokumen modul;
  - `///` kembali menjadi komentar biasa, dan `///` langsung di atas item
    adalah error yang menyarankan `/** */`;
  - `hex fmt`, hover dan `hex doc` menampilkan teksnya tanpa `/**` dan
    `*/`, termasuk contoh di bawah `## Examples`;
  - reference §1 diperbarui;
  - semua `///` di `lib/std`, `examples/`, `packages/`, `bench/` dan test
    diubah otomatis, termasuk yang ditulis selama sisa M5.

  Test: snapshot lexer dan parser, snapshot error untuk `///`, `hex fmt`
  yang stabil, dan hover serta `hex doc` dengan contoh.
- [ ] **T192: Deskripsi dan contoh untuk setiap item `pub` di `lib/std`**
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
    diputuskan sebelum tugas ini dimulai.

### F1. Stdlib murni

- [ ] **T155: `Path`** (stdlib §4, D108): fungsi murni seperti Node
  `path`, dengan aturan POSIX (Windows ditunda, D113). Test: tabel
  kasus dibandingkan dengan Node (`path.posix` dan `path.win32`).
- [ ] **T156: `Iter`** (stdlib §3, reference §8):
  - Iterator malas atas array, `Map`, `Set`, range dan `Channel`:
    `map`, `filter`, `take`, `skip`, `takeWhile`, `flatMap`, `zip`,
    `enumerate`, `reduce`, `find`, `some`, `every` dan `toArray`.
  - Rangkaian yang terlihat utuh difusi menjadi satu loop saat compile,
    tanpa objek iterator di heap.
  - Test: hasilnya sama dengan versi `Array`, dan statistik alokasi
    (`HEX_STATS`) nol untuk rangkaian yang difusi.
  - Bench di suite: `Iter` dibandingkan dengan loop tangan.
- [ ] **T157: `Regex`** (stdlib §6, D107, D108): seperti `RegExp`, di atas
  crate `regex`. Pola yang tidak bisa dijalankan dengan semantik RE2
  (backreference, lookaround) memberi `Error` yang menyebut alasannya.
  Test: tabel kasus dibandingkan dengan Node, grup bernama, dan input
  besar yang tetap linear.
- [ ] **T158: `Toml`** (stdlib §6, D107): `Toml.parse` dan `stringify`
  dengan nilai `Toml.t`, seperti `Json.t`, dan pembacaan `hex.toml`
  lewat modul yang sama. Test: suite resmi `toml-test` untuk kasus valid
  dan tidak valid, dan semua `hex.toml` contoh tetap terbaca sama.
- [ ] **T159: `Compress`** (stdlib §6, D107): seperti `zlib` di Node,
  yaitu gzip, deflate, deflate mentah dan brotli, untuk `Bytes` dan untuk
  body streaming `Http`. `Http.serve` memakai brotli atau gzip kalau
  klien menerimanya (`~compress`). Test: round-trip, kecocokan dengan
  `zlib` di Node, dan body streaming yang dikompres.

### F2. Sistem dan test

- [ ] **T160: `Fs.open` dan `File`** (stdlib §4, D25): handle file
  dengan mode, `read`, `write`, `seek` dan `sync`. Handle ditutup saat
  referensi terakhirnya lepas (stdlib §1, prinsip 3). Namanya mengikuti
  D25. Blok stdlib §4 masuk lagi ke test korpus T18. Test: append dari
  banyak task, dan tidak ada fd yang bocor.
- [ ] **T161: `Process`** (stdlib §4, D108): `run` dan `spawn` dengan
  pipe, kode keluar, sinyal, `processError`, dan pengganti
  `Process.withMock` untuk test (prinsip 2). Hanya Unix (D113).
  Test: pipe dua arah, proses yang dibunuh, dan program yang tidak ada.
- [ ] **T204: `Fs` direktori dan byte** (stdlib §4, D123): `Fs.mkdir(path,
  ~recursive=?)`, `Fs.readDir` (entry dengan `name`, `path`, `isDir`),
  `Fs.copy` (rekursif untuk folder, seperti `fs.cp`), `Fs.remove(path,
  ~recursive=?)`, `Fs.readBytes` dan `Fs.writeBytes` dengan `Bytes`.
  Semuanya ikut `Fs.withMemory`. Contoh `Fs.readDir` dan `Fs.remove` di
  stdlib §4 masuk ke test korpus T18. Test: folder bersarang, copy
  rekursif, error per path, dan memori yang sama dengan disk.
- [ ] **T205: `Http.prerender`** (D123, sesudah T155 dan T204): router
  yang sama dengan `Http.serve` dirender ke folder. Setiap path dipanggil
  seperti `Http.test`: `/` menjadi `index.html`, `/about` menjadi
  `about/index.html`, path berekstensi ditulis apa adanya. Status selain
  200 adalah error yang menunjuk path-nya. Contoh `examples/site/`:
  halaman, posts dinamis dari daftar path, dan aset dari `public/`, dengan
  `serve` dan `build` dipilih lewat `Flag`. Test: snapshot isi `dist/`,
  route yang gagal, dan path dinamis.
- [ ] **T162: Override `Time`, `Env` dan `Log`** (stdlib §7):
  `Time.withFixed` (jam beku dan `sleep` yang dimajukan tangan),
  `Env.withVars` dan `Log.collect`. Override berlaku per task, seperti
  `Fs.withMemory`. Test: test paralel tidak saling melihat override.
- [ ] **T163: `Test.golden`, `Test.serial`, `./sub/...`** (stdlib §7):
  - file golden di `testdata/`, ditulis ulang dengan `hex test
    -update`;
  - `Test.serial()` menahan test lain yang juga serial;
  - `hex test ./net/...` menjalankan satu subtree.

  Test: snapshot keluaran untuk golden yang cocok, berbeda, dan hilang.
- [ ] **T164: `hex test -cover`** (stdlib §7): instrumentasi per blok di
  kedua backend, laporan per file dan per fungsi, dan profil dalam format
  Go (`-coverprofile`). Test: snapshot laporan untuk paket kecil dengan
  cabang yang tidak dijalankan. Cover tidak boleh mengubah hasil test.
- [ ] **T165: Zona waktu bernama di `Date`** (stdlib §9, D107):
  `Date.toLocaleString(~timeZone)` dan getter dengan zona, seperti
  `Intl`. Datanya dari database zona sistem, atau data tanam lewat
  `hex.toml`. Crate atau data hasil
  generate dari IANA ditanyakan sebelum mulai. Test: dibandingkan dengan Node
  untuk beberapa zona dan peralihan DST.
- [ ] **T193: `Channel.receive` dan `Channel.trySend`** (reference §12,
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

### F3. Backend wasm

- [ ] **T166: Target `wasm32` di LLVM** (D101, D106):
  - Target `wasm32` hanya untuk kode island.
  - Tanpa cek stack, budget, `invoke` dan unwind; panic menjadi
    `unreachable` sesudah pesannya dikirim ke glue.
  - Tail-call wajib.
  - Fungsi yang diekspor dan diimpor memakai konvensi C; fungsi Hex
    memakai `tailcc`.

  Test: program kecil (rekursi ekor sedalam satu juta, closure,
  `Map`, panic) dijalankan di `wasmi`.
- [ ] **T167: `hex-runtime-core`** (D106): objek, RC, string, array,
  `Map`/`Set`, angka, `Show`, hash dan JSON dipindah ke crate `no_std`.
  `hex-runtime` memakainya tanpa mengubah perilaku. Format dan parse
  float lewat `ryu` dan parser sendiri, tanpa `core::fmt`. Test: suite lengkap, `examples/` dengan
  kedua backend, dan penjaga T81 di macOS dan Linux. Statistik suite tidak
  boleh regresi.
- [ ] **T168: `hex-runtime-wasm`** (D106): allocator size-class, panic,
  dan jembatan import/export ke glue JS. Test: alokasi dan pelepasan
  berulang tanpa pertumbuhan memori di `wasmi`, dan ukuran modul kosong
  dicatat.

### F4. Island

- [ ] **T169: `Html.node<'msg>` dan `Events`** (D105): elemen dan `Attr`
  menjadi generik, dengan `Html.t = Html.node<unit>`. `Events` hanya
  boleh di kode island. Render server untuk `node` apa pun. Kode M5 yang
  memakai `Html.t` tidak berubah. Test: snapshot render, error
  `Events` di modul server, dan `examples/m5` tanpa perubahan.
- [ ] **T170: `Island.make` dan batas kode island** (D105):
  - `@client let x = Island.make(~init, ~update, ~view)` memberi
    `Island.t<'props>`;
  - checker memeriksa tanda tangan ketiga fungsi dan `@deriving(json)`
    pada props;
  - semua fungsi yang dicapai island hanya boleh memakai modul yang
    diizinkan D105. `Time`, `Date` dan `Log` di wasm memakai API
    browser.

  LSP menampilkan error yang sama. Test: snapshot error untuk tanda
  tangan yang salah, props tanpa `@deriving(json)`, `Sql` dua panggilan
  jauhnya, dan file yang berisi island serta kode server sekaligus.
- [ ] **T171: vdom, diff dan DOM** (D106): vdom dan diff di
  `hex-runtime-wasm`, keyed list (`Attr.key`), event yang menjadi
  `msg`, dan antrean `update` satu per satu. Test: diff dibandingkan
  dengan DOM palsu di `wasmi`, dan e2e Counter serta Todo di Chromium
  (T177).
- [ ] **T172: Route bertipe dan `Cmd`** (D105, D109):
  - **`@deriving(route)`:**
    - atribut method dan path pada konstruktor;
    - payload: parameter dari path dan query, body JSON, lalu
      `Reply.t<'res>`;
    - path dicek saat compile, dan route yang bentrok adalah error.
  - **Server:** `Api.parse` dan `Http.routes(parse, handle)`.
    `Reply.json`, `Reply.html` dan `Reply.with` memberi `Reply.sent` yang
    opaque.
  - **Klien:** `Api.Client.<route>` memberi `Http.Call.t<'res>`, yang
    dijalankan lewat `Http.client(url)` di server, atau lewat `Cmd.call`
    di island (`fetch` milik browser lewat glue, dan `Http.test` di
    `Island.test`).
  - **Link:** `Api.href(route)` untuk link dan htmx.
  - **`Cmd`:** `none`, `batch`, `after` dan `call`.
  - Tiga pertanyaan terbuka D109 diputuskan sebelum mulai.
  - Derive ini ditulis di atas lapisan refleksi internal (D112), yang
    dibuat di tugas ini atau di T179, mana yang lebih dulu.

  Test:
  - snapshot error untuk `:param` tanpa field, tipe parameter yang tidak
    bisa diurai, route yang bentrok, dan cabang yang tidak menjawab lewat
    `Reply`;
  - route yang belum punya cabang `switch` adalah error;
  - route yang sama dipakai router, klien server, island dan `href`;
  - error non-2xx, dan `Http.withMock` di `Island.test`.
- [ ] **T173: SSR, `Island.mount` dan hydrate** (D105, D106):
  `Island.mount(island, props)`, penanda island (path modul dan nama nilai),
  props dalam JSON yang di-escape, dan hydrate yang memakai DOM yang ada
  tanpa render ulang. Kalau DOM tidak cocok, subtree diganti, dengan
  peringatan di build debug. Test: e2e halaman dengan dua island dan
  props berbeda, dan tidak ada flash saat hydrate.
- [ ] **T174: `Island.test`** (D106): `init` dan `update` dijalankan untuk
  daftar `msg`, lalu model dan view terakhirnya diberikan, di host.
  Test: test island ditulis seperti test biasa dan jalan paralel.

### F5. Build, dev dan ukuran

- [ ] **T175: `hex build` dengan island** (D106):
  - semua island dalam paket dan dependency-nya menjadi satu
    `app.wasm`;
  - `wasm-opt` tidak wajib; kalau ada di `PATH`, dipakai di
    `--release`;
  - wasm dan glue ditanam di binary, dengan gzip dan brotli dari T159,
    dan dilayani di `/_hex/` atau path dari `[web] assets` di
    `hex.toml`.

  Test: binary tanpa file lain melayani halaman dengan island, dan hash
  berubah hanya kalau isinya berubah.
- [ ] **T176: Bench ukuran** (D101): Counter, Todo dan island
  `examples/m6` di suite (raw, gzip, brotli), dengan penjaga yang gagal
  kalau ukuran naik lebih dari 5% atau melewati 50 KB gzip. Angkanya
  dibandingkan dengan prototipe D101.
- [ ] **T177: Test browser** (D106): image Docker dengan Chromium
  headless dan runner kecil yang membuka halaman dan menjalankan langkah,
  dipakai test e2e T171–T175. Test dilewati dengan pesan jelas kalau
  Docker tidak ada.
- [ ] **T178: `hex dev` me-reload browser** (overview):
  - endpoint SSE di build debug, disuntikkan ke halaman `Http.html`;
  - setelah rebuild, browser reload;
  - island dibuild ulang lewat LLVM `-O1` dengan cache (D106).

  Test: e2e perubahan teks dan perubahan island, dan waktu rebuild
  dicatat.

### F6. SQL bertipe (D102)

- [ ] **T179: `@deriving(table)`** (D102): nilai `Query.table<'a>`,
  atribut `@table.*`, tipe kolom per dialek, tipe insert, dan
  `@table.references`. Varian dengan data dan record bersarang adalah
  error. Ditulis di atas lapisan refleksi internal (D112): field,
  atribut, varian dan tipe payload, untuk dibuka ke pengguna di M7.
  Test: snapshot DDL untuk Postgres dan SQLite, dan snapshot error.
- [ ] **T180: `Query` dan penerjemahan lambda** (D102):
  - Fungsi: `filter`, `sortBy`, `take`, `skip`, `map`, `first`,
    `count` dan `exists`.
  - Ekspresi yang bisa diterjemahkan sesuai D102; variabel luar menjadi
    parameter.
  - Ekspresi yang tidak bisa diterjemahkan memberi error yang menunjuk
    ekspresinya.
  - Semantik Hex dijaga: `option ==` dan `nulls last`.

  Test: snapshot SQL per dialek, snapshot error, dan hasil yang sama
  dengan versi `Array` untuk data acak (sekalian memakai `-fuzz` T138).
- [ ] **T181: Join dan query dinamis** (D102):
  - `Query.find` di dalam `map` menjadi `left join` (atau `inner join`
    untuk referensi yang wajib);
  - kondisi selain primary/unique adalah error;
  - query yang disusun bersyarat dirakit saat jalan dari potongan yang
    sudah dikompilasi.

  Test: snapshot SQL, dan jumlah query yang dijalankan (tanpa N+1).
- [ ] **T182: `insert`, `update`, `delete` dan eksekusi** (D102):
  `Query.all`, `first` dan `run` di atas `Sql.execute` (D95), dengan
  `returning`, di dalam `Sql.transaction`. Dialek dipilih dari driver
  saat jalan, dan daftar dialek ada di `[db] dialects`. Test: CRUD yang
  sama di `hex/sqlite` dan `hex/postgres` (Docker).
- [ ] **T183: `hex db`** (D102): `generate` membandingkan dengan
  snapshot yang di-commit dan menulis migration. Rename ditanyakan, atau
  ditulis lewat `--rename old=new`. Perubahan yang membuang data butuh
  konfirmasi. `migrate` mencatat riwayat di tabel, dan `push` untuk
  development. Test: snapshot migration untuk tambah, hapus dan ubah
  kolom, rename, index, dan `migrate` yang dijalankan dua kali.
- [ ] **T184: Bench `Query`**: single dan multiple query dari T136 ditulis
  ulang dengan `Query`. Selisihnya dengan `Sql.execute` harus di bawah
  2%, karena SQL-nya konstanta. Hasilnya masuk suite dan penjaganya.

### F7. Paket (D110, D111)

- [ ] **T187: Manifest dan lock workspace** (D110):
  - `[workspace] members` di `hex.toml` root, dan root boleh juga paket;
  - dependency antar-member dengan `{ workspace = true }`;
  - satu `hex.lock` di root, dengan satu resolusi dan satu versi per
    paket di seluruh workspace;
  - `hex add` di dalam member menulis ke `hex.toml` member itu dan ke
    lock di root.

  Ketergantungan melingkar tetap error, dengan saran memakai paket
  kontrak. `[workspace.dependencies]` diputuskan sebelum mulai. Test:
  snapshot error untuk member yang tidak ada, siklus, dan versi yang
  bentrok; lock yang sama dari direktori mana pun.
- [ ] **T188: Perintah dari root dan `target/` bersama** (D110):
  - `hex build`, `test`, `fmt` dan `check` untuk semua member, atau
    `-p <member>`;
  - satu `target/` di root, jadi cache compile dan monomorphization
    (D69) dipakai ulang antar-member;
  - LSP membuka workspace sebagai satu kesatuan: go-to-definition,
    referensi dan rename lintas member.

  Test: member bersama hanya di-compile sekali, dan rename di LSP
  mengubah pemakaian di member lain.
- [ ] **T189: `hex publish` di workspace, `hex fetch` dan `hex cache
  clean`** (D110):
  - `{ workspace = true }` diganti dengan versi member saat terbit;
  - terbit ditolak kalau member yang dipakai belum terbit;
  - bentuk persis `hex fetch` (unduh lebih dulu, untuk build offline) dan
    `hex cache clean` diputuskan sebelum mulai.

  Test: arsip hasil publish tidak berisi `workspace = true`, dan build
  offline setelah `hex fetch`.
- [ ] **T190: Dependency git** (D111):
  - `{ git, tag | rev | branch }` dan `as`;
  - `hex.lock` mencatat sha commit dan sha256 isinya;
  - arsip per commit lewat `curl` untuk GitHub, GitLab dan Codeberg,
    dan perintah `git` untuk host lain dan repo privat;
  - cache di `~/.hex/cache/git/`;
  - `hex update` untuk `branch`;
  - publish ditolak untuk paket dengan dependency git;
  - bentuk `hex add` untuk git, dan apakah `branch` diizinkan,
    diputuskan sebelum mulai.

  Test: repo git lokal (`file://`) tanpa jaringan, tag yang dipindah
  memberi error checksum, dan paket native dari git dibuild dari sumber.

### F8. Penutup

- [ ] **T185: Dokumentasi.** Bagian island, `Query`, routing bertipe
  dan workspace di `README.md`. Dokumentasi stdlib sudah dijaga sejak
  T192, jadi di sini hanya diperiksa bahwa `hex doc` untuk semua modul
  baru terbaca utuh.
- [ ] **T186: Penerimaan M6.** Aplikasi contoh `examples/m6/` jalan
  persis seperti ditulis: server dengan kedua backend di macOS dan Linux,
  dan island-nya di Chromium. Aplikasi itu memakai:
  - tabel dengan `@deriving(table)`, query `Query` dengan join, dan
    migration dari `hex db generate`, di SQLite dan Postgres;
  - halaman `Html` dengan htmx, dan dua island (misalnya keranjang dan
    pencarian) yang memanggil route bertipe lewat `Cmd.call`;
  - `Toml` untuk konfigurasi, `Path`, `Regex` untuk validasi, dan
    `Process` di satu perintah admin;
  - respons gzip lewat `Compress`;
  - test dengan `Island.test`, `Test.golden`, `Time.withFixed` dan
    `-cover`, dan satu test e2e di browser;
  - susunan workspace: `contract` (route `@deriving(route)` dan tipe
    bersama), `api` dan `web`, dengan satu `hex.lock` di root, dan satu
    dependency git dari repo lokal di test.

  Suite dan penjaganya lolos, ukuran wasm di bawah 50 KB gzip, dan
  `README.md`, `docs/roadmap.md` serta bagian milestone di `CLAUDE.md`
  diperbarui.

## Urutan dan ketergantungan

- **Mulai setelah M5.** F6 butuh `Sql`, driver, dan `Date` (T131–T135,
  T153). F3 butuh `--target` (T141).
- **F0 dulu.** T191 selesai sebelum tugas lain di M6, karena menyentuh
  lexer, `hex fmt` dan LSP, dan semua kode sesudahnya memakai `/** */`.
  T192 boleh berjalan sejajar dengan F1–F3, asalkan modul yang sedang
  diubah tugas lain tidak didokumentasikan bersamaan.
- **F1, F2 dan F3 bisa jalan sejajar.** F1 dan F2 hanya menyentuh
  `lib/std` dan modul runtime masing-masing. Sebaiknya T167 (pemecahan
  runtime) dikerjakan saat tidak ada tugas lain yang menyentuh
  `hex-runtime`.
- **F4 butuh F3.** F5 butuh F4 dan T159 (gzip).
- **F6 tidak bergantung pada F3–F5,** dan bisa dimulai sejajar setelah
  T154.
- **F7 tidak bergantung pada fase lain,** kecuali T158: `Toml`
  menggantikan parser `hex.toml` (D107), jadi T158 selesai sebelum T187.
  T188 menyentuh LSP dan cache compile, jadi jangan dikerjakan sejajar
  dengan tugas lain yang menyentuh `hex-lsp` atau `cache.rs`.
- Risiko terbesar ada di T166–T167 (backend dan pemecahan runtime) dan
  T180 (penerjemahan lambda). Dua tugas itu dikerjakan lebih dulu di
  fasenya.

## Belum di M6

- **Island:** `Sub` (timer dan event window), island per modul wasm,
  unwinding wasm (D106), SSR streaming untuk island, dan island yang
  ditulis di paket yang dipasang dengan `hex add` tetapi dibuild terpisah.
- **SQL:** MySQL (`hex/mysql`), `Query.filter` satu ke banyak di dalam
  `map` (D102), dan `lateral` join.
- **Platform:** Windows, x86-64 dan arm64 (D113).
- **Setelah v0.1:** WebSocket, HTTP/3, `select`, `dyn`, associated
  types, dan mode embedded (overview, Non-goals).
- **M7:** deriving buatan pengguna, di atas lapisan refleksi internal
  dari T172 dan T179 (D112).
