# Status Hex

Yang sudah ada di Hex per milestone, dan cara kerjanya dari checkout.
Pengantar untuk pembaca baru ada di `README.md` (bahasa Inggris).

Status: **M7 (deriving buatan pengguna) selesai di macOS dan Linux**
(aarch64 dan x86-64; T436 dan cek akhir fase, 2026-12-23), seperti
M1–M6. `examples/m1/`, `examples/todo-api/`, `examples/m4/`,
`examples/m5/`, `examples/m6/` dan `examples/m7/` jalan persis seperti ditulis dengan
kedua backend: Cranelift untuk build biasa, LLVM 19 untuk `--release`.
`examples/m7/` adalah buku pengeluaran bersama: tipe, route, kontrak dan
derive CSV buatan sendiri di satu paket, server dengan penulis dan
replica Turso, dan klien bertipe.
`examples/m6/` adalah workspace dengan tiga member (`contract`, `api`
dan `web`): halaman htmx 4 dengan pencarian yang memuat lebih dulu,
progres upload lewat SSE, obrolan lewat WebSocket, upload multipart dan
login dengan cookie bertanda tangan, memanggil route bertipe lewat
`Http.href` dan `Htmx.request`, di atas catatan yang disimpan lewat
`Query` di SQLite atau PostgreSQL dengan migration dari
`hex db generate`; ditambah JSON dengan gzip lewat `Compress`,
pengaturan dari `Toml`, validasi dengan `Regex`, dan satu perintah admin
lewat `Process`. Semuanya tanpa objek yang bocor, juga setelah panic dan
pembatalan. Linux diuji lewat Docker (`scripts/linux.sh`).

Angka akhir M6 (`docs/bench/m6.md`, Apple M3 Pro):

- **Binary trees:** 0,50× waktu Rust dengan malloc sistem; 1,53× Rust
  dengan mimalloc.
- **JSON parse dan print:** 1,52× Rust (2,05× dengan mimalloc).
- **Build debug proyek 100.000 baris:** 1,72× Go dari awal, dan 0,77×
  Go setelah satu modul berubah.
- **HTTP:** plaintext dan JSON 1,00–1,01× throughput Go di 64 koneksi,
  0,94–0,95× di 256.
- **Database:** PostgreSQL 0,92–0,94× Go, SQLite 0,91–0,92×, juga lewat
  `Query`.

Angka akhir M5 ada di `docs/bench/m5.md`. Angka M7 baru diukur per tugas
(`docs/bench/m7.md`); tabel akhirnya menunggu mesin yang tenang.
Berikutnya rilis publik v0.1 (`docs/plan-release.md`) dan M8
(`docs/plan-m8.md`, masih draf).

Yang ada sekarang:
- **Bahasa (M1):** sintaks reference §1–9, type checker dengan inferensi,
  record, variant, `switch` exhaustive, `option`/`result`, `?`, `return`,
  `let mut` dengan copy-on-write, closure, argumen berlabel dan opsional,
  partial application, modul (dipakai dengan namanya, tanpa `import`)
  dan `pub`, serta trait bawaan Eq, Ord, Hash, Show dan Num.
  `@deriving(Json, From, Flag)`.
- **Trait (M4):** `trait` dan `impl` buatan pengguna, juga untuk tipe
  generik dengan `where`; panggilan lewat nama trait (`p->Describe.describe`)
  yang menjadi panggilan langsung. `impl` untuk trait bawaan menggantikan
  versi strukturalnya: Eq, Ord, Hash, Show, Num untuk operator, Iterable
  untuk `for`, dan From untuk `?`. `@noShow` mencetak tipe sebagai
  `<hidden>`, juga di dalam tipe lain. `@noEq` menghapus Eq, Ord dan Hash.
- **Paket (M4):** dependency `path` dan versi dari registry (direktori
  lokal atau HTTPS) di `hex.toml`, `hex add`, `hex publish`, resolusi
  versi yang kompatibel dengan `hex.lock`, dan cache unduhan yang dicek
  checksum-nya per file. Setiap paket hanya melihat dependency-nya
  sendiri.
- **Kode native (M4):** crate Rust di `[native]` dengan `#[export]`,
  `#[export(blocking)]`, `#[record]`, `#[variant]` dan `#[opaque]`
  (`hex-ffi`); `hex build` mem-build-nya lewat `cargo` dan menulis
  `src/native.hex`. Panic Rust menjadi panic Hex.
- **Runtime (M2):** green thread dengan stack 1 MB dan guard page,
  scheduler M:N, io lewat `mio`, reference count atomik hanya untuk nilai
  yang dibagi, unwinding saat panic, dan pembatalan.
- **Concurrency:** `Task` (`both`, `map`, `scope`/`spawn`, `timeout`,
  `sleep`, `isolate`), `Shared` dan `Channel`.
- **Server:** HTTP/1.1 di atas `httparse`, dengan framing ketat, batas
  ukuran dan waktu, dan shutdown rapi. Router dengan `:param`,
  middleware, `~onError`, `Http.json`, `Http.test`.
- **Stdlib:** `Int`, `Float`, `String`, `Array`, `Option`, `Result`,
  `Error`, `Console`, `Fs` (dengan `withMemory`), `Map`, `Set`,
  `Json`, `Flag`, `Log`, `Time`, `Duration`, `Env`, `Test`.
  Tipe error ada di modulnya: `Fs.fsError`, `Flag.flagError` dan
  `Http.httpError`.
- **Performa (M3):**
  - Reference counting: borrow inference, drop khusus, reuse (Perceus),
    dan perubahan di tempat untuk nilai yang tidak dibagi lagi.
  - Memori: escape analysis ke stack, arena per request dan
    `Arena.scope`, nilai global abadi, dan alokator mimalloc.
  - Scheduler work-stealing.
  - `--release` lewat LLVM 19.
  - Cache monomorphization di `target/cache/`.
  - Suite benchmark dengan penjaga regresi (`bench/check.sh`).
- **Tooling:** `hex build` (`--release` dengan LLVM), `hex dev`, `hex
  test` (termasuk contoh `example` yang dicocokkan dengan `// Output:`),
  `hex doc` (HTML di `target/doc/`), `hex fmt`, `hex add`, `hex
  publish`, dan `hex lsp` untuk editor: hover, definisi, referensi,
  outline, format, completion, signature help, rename lintas file dan
  paket, workspace symbol, quick fix, dan inlay hint. Komentar `///`
  menempel ke item di bawahnya, tetap ada setelah `hex fmt`, dan tampil
  di hover.

- **Web (M5):** halaman `Html` dengan `Attr` dan `Htmx` bertipe (untuk
  htmx 4 sejak T210, paket sendiri sejak D387; `Alpine` dihapus di M6, D133), `Http.html` yang
  streaming, form; klien
  `Http.fetch` seperti
  `fetch` web, dengan `Http.withMock`; TLS (`Tls`) dan HTTP/2 untuk
  server dan klien; `Net`, `Dns`, `Dgram`, `Url`, `Bytes` seperti Node
  dan web.
- **Data dan keamanan (M5):** `Sql` seperti klien Turso, dengan driver
  bawaan `Sqlite` dan `Postgres` (`Sqlite.connect`, `Postgres.connect`); `Crypto` (hash, HMAC,
  PBKDF2, AES-GCM, Ed25519, P-256, verifikasi RSA) dan `Jwt`; stdlib primitif dengan nama JS, `Map`,
  `Set` dan `Date`; `Flag` lengkap.
- **Tooling (M5):** `hex test -bench` dan `-fuzz`, `hex prof`,
  `hex build --target` antar macOS dan Linux, dan binary jadi per target
  untuk paket native.

- **Web (M6):** `Htmx` (paket `hex-dot-sh/htmx` sejak D387, bukan modul
  bawaan lagi) untuk htmx 4 dengan route dan target sebagai nilai
  (`Htmx.request(Routes.AddTodo)`, `Htmx.target(Htmx.Id("list"))`), selector
  CSS bertipe (`Htmx.Css`), dan ekstensinya sebagai modul kecil: `Sse`,
  `Multipart`, `Ws`, `Preload`, `HistoryCache`, `Head`, `Targets`,
  `Pending`, `Upsert` dan `Download`; `Htmx.Live` untuk `hx-live`, dan
  `Htmx.Component` untuk komponen bergaya Elm yang `update` dan `view`-nya
  jalan di server. `Html.Css` menulis CSS bertipe. Server: `Http.Cookie`
  bertanda tangan, body streaming dan SSE (`Http.sse`), WebSocket
  (`Http.WebSocket.upgrade`), form multipart dengan file, `Http.static`
  dengan `Mime`, `Http.prerender`, dan middleware dasar (`recover`,
  `csrf`). `hex dev` me-reload browser, dan `hex html-to-hex` mengubah
  potongan HTML jadi kode Hex. `Alpine` dihapus (D133).
- **Route bertipe (M6):** route ditulis sekali sebagai konstruktor variant
  dengan `@deriving(Http.Route)` (`@Http.Route.get("/users/:id")
  User({id: int})`). Router (`Http.routes`) memakai `switch` yang
  exhaustive, jadi route tanpa cabang tidak compile; tautan
  (`Http.href(Routes.User({id: 3}))`) dan atribut htmx (`Htmx.request`)
  memakai konstruktor yang sama, jadi path tidak pernah ditulis dua kali.
  Parameter bertipe: `:id` dibaca dari path, field lain dari query string,
  dan `QUERY` adalah method seperti yang lain. Jawaban route belum menjadi
  bagian tipenya (D143).
- **SQL bertipe (M6):** record dengan `@deriving(Query.Table)` adalah tabel
  (`@name`, `@primary`, `@uuid`, `@references`, `@unique`, index), dan
  query ditulis dengan `Query.filter`, `sortBy`, `take`, `map`, `find`,
  `count`, `insert`, `update` dan `delete` di atasnya. Lambda-nya dicek
  tipenya seperti biasa lalu diterjemahkan ke SQL saat build, untuk
  dialek database yang dipakai; join datang dari `Query.find` di dalam
  `Query.map`, dan variabel dari luar lambda menjadi parameter, tidak
  pernah teks SQL. Skema adalah daftar tabel di kode
  (`Postgres.schema("tenant", [projects, tasks])`); `hex db generate`
  menulis migration bernomor di `migrations/<nama>/`, `hex db migrate` dan
  `hex db push` menjalankannya, dan `Query.migrate(db, schema)` melakukan
  hal yang sama dari program. Database dipilih di kode, bukan di
  `hex.toml`: `Postgres.connect` atau `Sqlite.connect` (`Sql.t<'d>` untuk
  fungsi yang menerima keduanya). Turso adalah paket sendiri (D371).
- **Workspace dan paket (M6):** `[workspace] members` di `hex.toml` root
  memuat beberapa paket dalam satu repositori, dengan satu `hex.lock` dan
  satu `target/` bersama di root; `{ workspace = true }` mengambil anggota
  atau baris `[workspace.dependencies]`. `hex build`, `hex test` dan `hex
  fmt` jalan untuk semua anggota dari root, atau satu dengan `-p`. Dependency
  git (`{ git = "...", tag = "..." }` atau `hex add github.com/...@v1`)
  mengunci satu commit beserta checksum isinya di `hex.lock`; `hex update`
  menggerakkan `branch`, `hex fetch` mengunduh semuanya lebih dulu, dan
  `hex cache clean` mengosongkan cache.
- **Stdlib (M6):** `Path` (aturan POSIX), `Iter`, `Regex`, `Toml`,
  `Compress` (gzip, deflate, brotli; `Http.fetch` membukanya), `Fs.openFile`
  dengan `File`, direktori di `Fs`, `Process` (`run` dan `spawn`, tanpa
  shell), `Markdown`, `SharedMap` dan `Map.update`, zona waktu bernama di
  `Date`, serta override `Time`, `Env` dan `Log` untuk test.
- **Tooling (M6):** `Test.golden` dan `Test.serial`, file test `.test.hex`,
  `hex test -cover` (dan `-std -cover` untuk stdlib), dan modul bawaan
  `hex/...` yang dipakai dengan namanya.

- **Deriving buatan pengguna (M7):** `derive Trait for record` dan
  `derive Trait for variant` ditulis dalam Hex di modul trait-nya, lalu
  `@deriving(Trait)` pada tipe memintanya. Isinya dicek sekali dengan
  tipe field abstrak (`'field` hanya memakai trait yang disebut
  `where`), lalu diurai per field saat tipe konkret dipakai, jadi
  secepat kode tulisan tangan dan tidak ada refleksi saat program jalan.
  Intrinsiknya ada di `Fields` dan `Constructors` (`Fields.map`,
  `Fields.fold`, `Fields.build`, `Constructors.match`), dan atribut field
  (`@Validate.min(1)`, juga dengan argumen berlabel) dibaca oleh derive.
  `Json`, `Validate` dan `Http.Schema` di stdlib adalah derive yang
  ditulis dengan cara yang sama di `lib/`; `Json.Codec` juga ada untuk
  `string`, angka, `bool`, `array`, `option` dan `Map.t<string, 'a>`.
- **Validasi dan konfigurasi (M7):** `@deriving(Validate)` menulis aturan
  dari atribut field (`min`, `max`, `minLength`, `maxLength`, `nonEmpty`,
  `pattern`, `email`, `url`, `oneOf`, dan `@nested` untuk nilai
  bersarang), dan `Validate.check(value)`
  memberi nilainya atau semua aturan yang dilanggar, bukan hanya yang
  pertama; `Validate.errors` bisa dijawab sebagai 422. `Env.load()` membaca
  variabel environment ke record bertipe (`DATABASE_URL` menjadi
  `databaseUrl`), lalu menjalankan `Validate.check`; `Env.withVars`
  mengaturnya di test.
- **Kontrak route (M7):** record dengan `@deriving(Http.Contract)` menulis
  jawaban setiap route sebagai tipe. Server memasang handler-nya lewat
  `Http.contract(router, handlers)` (handler yang hilang atau salah tipe
  tidak compile), dan layanan lain memanggilnya lewat
  `Http.client(baseUrl)` dengan fungsi bertipe per route. `hex api openapi`
  menulis dokumen OpenAPI 3.1, dan `hex api ts` klien TypeScript, dari
  kontrak yang sama (`Http.Schema`).
- **Test tingkat halaman (M7):** `PageTest` menguji halaman utuh tanpa
  browser, seperti test Phoenix: `PageTest.visit`, `fill`, `click`, `expect`
  dan `within` dengan pemilih berdasarkan peran, label dan teks, dan
  permintaan htmx (`hx-get`, `hx-post`, target, swap) ikut dijalankan.
  Sesi adalah nilai biasa, jadi satu langkah bisa dilanjutkan dua kali.
- **Replikasi (M7, eksperimental, paket `turso`):** `Turso.connect(url,
  ~replication=Turso.Writer({...}))` membuat penulis, dan
  `Turso.Replica({writer, token})` replica yang mengikuti transaksinya dan
  menjawab baca dari file sendiri. `Turso.position` dan
  `Turso.waitFor` untuk membaca tulisan sendiri di replica,
  `Turso.replication` untuk statusnya, dan `Query.migrate` di replica
  menunggu migration dari penulis.
- **Bahasa dan alat kecil (M7):** `{}` adalah record yang semua field-nya
  opsional di tempat yang mengharapkannya (`Search({})`); dua tipe di satu
  modul boleh punya konstruktor bernama sama, dipilih dari tipe yang
  diharapkan; template string boleh lebih dari satu baris;
  `Fs.embedText` dan `Fs.embedBytes` memuat isi file saat build; `hex new`
  dan `hex init` membuat paket yang langsung lolos `hex build` dan `hex
  test`.
- **Performa (M7):** build debug paralel; `Task.isolate` jalan di task
  pemanggil; alokasi Rust di runtime lewat mimalloc.

Yang belum ada: Windows (ditunda) dan `Ui` lintas-target (M8). Island WASM dibatalkan (D133): halaman adalah HTML
lewat kabel.

## Mulai
```bash
cargo build
cargo test
```

`cargo build` membuat `target/debug/hex` dan, di sebelahnya, runtime
`libhex_runtime.a` yang dicari `hex build`. Untuk mem-build dan link
program, `hex build` memanggil `cc`, jadi perlu C compiler. `--release`
butuh LLVM 19 (di macOS: `brew install llvm@19`; lokasinya diatur di
`.cargo/config.toml`). `hex` tanpa LLVM bisa dibangun dengan
`cargo build -p hex-cli --no-default-features`.

`scripts/install.sh` (dari checkout yang bersih) mem-build `--release` dan
memasang `hex` dan runtime-nya ke `~/.hex/bin`, commit-nya di `VERSION`;
taruh baris `export PATH` yang dicetaknya di `~/.zshrc`.
`scripts/docs.sh` menulis situs hex.sh beserta dokumentasinya (dibuat
dengan Hex) ke `site/web/dist/` dengan `hex` terpasang itu; caranya di
`site/web/README.md`.

```bash
./target/debug/hex build examples/m1/hello.hex   # menulis ./hello
./hello
./target/debug/hex dev examples/m1/fib.hex        # build ulang setiap kali disimpan
./target/debug/hex fmt examples/                  # format di tempat
./target/debug/hex lsp                            # language server, untuk editor
./target/debug/hex help                           # semua perintah
```

Modul dipakai dengan namanya, tanpa `import`. Nama modul adalah nama
file dengan huruf pertama dibesarkan, dan folder tidak ikut:
`src/web/HttpClient.hex` adalah `HttpClient`. Nama dicari di paket
sendiri, lalu di `hex.toml`, lalu di modul bawaan `hex/...` (`Http`,
`Fs`, `Sql`), lalu di modul inti (`Array`, `String`). File tanpa
`hex.toml` hanya melihat file `.hex` di sebelahnya, bukan yang di folder
di bawahnya. File test bernama `X.test.hex`. Stdlib ditulis dalam Hex
di `lib/core` (modul inti) dan `lib/hex` (modul bawaan).

Paket (direktori dengan `hex.toml`, program di `src/main.hex`).
Database dibuka di kode dengan `Postgres.connect` atau `Sqlite.connect`;
`hex.toml` tidak punya `[sql]`.
Dependency `path` menjadi modul: `left = { path = "../left" }` dipakai
sebagai `Left`, dan hanya item `pub` yang terlihat. `hex publish
--registry <dir>` menulis paket ke registry lokal; `"greet" = "1.0.0"`
dengan `[registry]` mengunduh versi itu. `"2.3"` memilih rilis
kompatibel terbaru sebelum `3.0.0`, dan `hex.lock` mengunci versi
persis beserta checksum-nya. `hex add greet` menulis syarat itu ke
`hex.toml` tanpa mengubah baris lain, lalu memperbarui `hex.lock`.
`#[export]` di crate `hex-ffi` menyalin `String`, `Vec`, `Option`,
`Result`, dan angka ke nilai Hex; `resize_image` menjadi `resizeImage`.
`#[export(blocking)]` menjalankan fungsi di pool thread dan memarkir
task, jadi scheduler tidak tertahan. Panic Rust di batas menjadi panic
Hex yang bisa ditangkap `Task.isolate`.
`[native] crate = "native"` membuat `hex build` mengompilasi crate itu
dan menulis `src/native.hex`. `#[record]`, `#[variant]`, dan `#[opaque]`
menjadi tipe Hex; `Drop` pada tipe opaque berjalan saat pegangan
terakhir dilepas.

```bash
cd examples/todo-api
../../target/debug/hex dev -- --port 8080   # build, jalankan, ulangi setiap kali disimpan
../../target/debug/hex test                 # semua fungsi test... di src/*.test.hex
```

Dengan `HEX_LEAK_CHECK=1`, program melaporkan objek yang tidak pernah
dilepas dan keluar dengan status 1.

## Editor

Semua editor memakai `hex lsp` sebagai language server: diagnostik,
hover, definisi, format, completion, rename dan quick fix. Yang berbeda
hanya pewarnaannya.

- **VS Code, Cursor, VSCodium dan Windsurf:** ekstensi di `editors/vscode`
  (grammar TextMate dan klien `hex lsp`). Belum ada di Marketplace dan
  Open VSX (T439), jadi pasang dari `.vsix`:

  ```bash
  scripts/vscode-package.sh                                  # menulis target/vscode/hex-0.1.0.vsix
  code --install-extension target/vscode/hex-0.1.0.vsix      # atau: cursor --install-extension ...
  ```

  Ekstensi mencari `hex` di setting `hex.serverPath`, lalu
  `~/.hex/bin/hex`, lalu `PATH`. Tanpa `hex`, pewarnaan tetap jalan.
- **Zed, Neovim dan Helix:** pewarnaan dari grammar tree-sitter
  (`editors/tree-sitter-hex`) dan `hex lsp`. Belum ada di daftar ekstensi
  editornya, jadi dipasang dari checkout: ekstensi dev Zed di
  `editors/zed`, folder runtimepath Neovim di `editors/neovim` (sesudah
  `editors/neovim/build.sh`), dan tabel `languages.toml` serta query
  Helix di `editors/helix`. Caranya di README masing-masing.

Cara mengerjakan dukungan editor ada di `editors/README.md`.

## Dokumen
- `docs/spec/`        spec bahasa (sumber kebenaran)
- `docs/roadmap.md`   milestone M1–M8
- `docs/plan-m1.md`   daftar tugas M1 (dibuat oleh Claude Code)
- `docs/plan-m2.md`   daftar tugas M2
- `docs/plan-m3.md`   daftar tugas M3
- `docs/plan-m4.md`   daftar tugas M4
- `docs/plan-m5.md`   daftar tugas M5
- `docs/plan-m6.md`   daftar tugas M6
- `docs/plan-m7.md`   daftar tugas M7
- `docs/plan-release.md` rencana rilis publik v0.1
- `docs/bench/m2.md`  benchmark pertama, Hex lawan Go
- `docs/bench/m3.md`  suite benchmark M3, angka akhir dan usulan target
- `docs/bench/m4.md`  perubahan angka selama M4
- `docs/bench/m5.md`  angka selama M5 dan F12, dan angka akhir M5
- `docs/bench/m6.md`  angka selama M6
- `docs/bench/m7.md`  angka selama M7
- `docs/decisions.md` keputusan dan pertanyaan yang muncul saat membangun
  yang masih terbuka atau belum selesai dibuat; yang sudah dibuat
  diarsipkan per milestone di `docs/decisions/`
- `PROMPTS.md`        prompt awal untuk Claude Code
