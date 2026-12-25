# Contoh M6: catatan, file dan obrolan

Aplikasi penerimaan M6 (T186): satu halaman "ruang" untuk pengunjung yang
sudah masuk, berisi catatan yang disimpan di database dan bisa dicari dan
ditambah, file yang diunggah, obrolan, dan catatan yang sama sebagai JSON
untuk program lain. Halaman htmx-nya berasal dari contoh T218.

## Susunan: satu workspace

`hex.toml` di folder ini adalah root workspace (D110) dengan tiga member:

- `contract`: yang dipakai kedua sisi. Route bertipe
  (`@deriving(Http.Route)`, `src/routes.hex`), ditulis sekali untuk
  router, tautan (`Http.href`) dan atribut htmx (`Htmx.request`,
  `Htmx.Sse.connect`, `Htmx.Ws.connect`); dan bentuk JSON catatan
  (`@deriving(Json)`, `src/note.hex`) yang ditulis API dan dibaca
  kliennya.
- `api`: database dan JSON-nya, sebagai pustaka.
  - Tabel `users` dan `notes` sebagai record dengan
    `@deriving(Query.Table)` (`src/tables.hex`), dan satu skema untuk
    tiap driver: `Sqlite.schema` dan `Postgres.schema` dengan tabel yang
    sama (`src/schemas.hex`). Migration-nya ditulis `hex db generate` di
    `migrations/notes/` dan `migrations/notes-pg/`.
  - Query `Query` atas `Sql.t<'d>`, jadi satu fungsi untuk SQLite dan
    Postgres: pencarian dengan `filter`, `sortBy` dan `map` yang
    mengambil penulis tiap catatan lewat `Query.find` (join, dalam satu
    statement), `Query.insert`, dan `count` (`src/store.hex`); catatan
    pertama lewat `Query.insert` juga, bukan migration (`src/seed.hex`).
  - Jawaban `/api/notes`: JSON yang dikompres dengan gzip lewat
    `Compress.gzip` kalau `accept-encoding` klien menerimanya
    (`src/feed.hex`).
- `web`: server-nya, program satu-satunya.
  - Pengaturan dibaca dari `web.toml` dengan `Toml`; folder upload
    di-resolve terhadap folder file itu dengan `Path`
    (`src/config.hex`).
  - Login dengan form biasa yang menjawab `303` dan cookie sesi bertanda
    tangan (`Http.Cookie.setSigned`, kunci dari `WEB_COOKIE_KEY`, atau
    kunci acak untuk tiap jalannya server), nama yang diperiksa dengan
    `Regex`, dan `Http.Middleware.csrf` (`src/app.hex`).
  - Pencarian saat mengetik dengan tautan yang dimuat lebih dulu
    (`Htmx.Preload.on(~event=Mouseover)`), dan form untuk menambah
    catatan (`src/pages.hex`).
  - Upload lewat form multipart, yang disimpan di folder upload dan
    progresnya dikirim sebagai server-sent events (`Http.sse`,
    `Htmx.Sse.connect`, lanjut dari `Last-Event-ID`).
  - Obrolan lewat WebSocket (`Http.WebSocket.upgrade`, `Htmx.Ws`,
    `src/chat.hex`), komponen bergaya Elm (`Htmx.Component`,
    `src/poll.hex`), file statis dari `public/`, dan halaman untuk alamat
    yang tidak ada.
  - Satu perintah admin: `web backup` memasukkan file upload ke arsip
    dengan `tar` sistem lewat `Process.run` (`src/admin.hex`).

`Htmx` adalah paket `hex-dot-sh/htmx` (`hex add
github.com/hex-dot-sh/htmx` di `web`). htmx.js dan ekstensinya dimuat
dari jsDelivr dengan hash-nya
(`Htmx.script`, `Htmx.Preload.script`, `Htmx.Sse.script`,
`Htmx.Ws.script`, `Htmx.Live.script`).

Paket htmx adalah satu-satunya dependency di luar member-nya. Dependency
dari registry atau git (`hex add` di member) menulis satu `hex.lock` di
root, untuk semua member.

## Menjalankan

Dari folder ini, `hex build` mem-build setiap member yang berupa program
(di sini `web`), dengan cache compile bersama di `target/` root:

```bash
hex build
hex build --release
```

Di `web/`, `./web report` menulis catatan di database SQLite dalam
memori, mencarinya, dan meminta JSON-nya lewat router seperti klien yang
menerima gzip:

```bash
./web report
```

```text
9 notes, then one of ann's
/notes/4 WebSockets, by hex
/notes/10 Hello, by ann
GET /api/notes?q=socket: 200 gzip
4 WebSockets (hex, 2026-12-04T09:00:00.000Z)
10 Hello (ann, 2026-12-04T09:00:00.000Z)
```

Server-nya, dengan pengaturan `web.toml` (port 8080, database
`sqlite:web.db`, upload di `uploads/`), atau file lain yang diberikan:

```bash
./web
./web other.toml
```

Database SQLite atau Postgres dipilih dari URL-nya
(`postgres://user:password@host/name`); server menjalankan migration
skema driver itu dengan `Query.migrate` saat mulai, dan menulis catatan
pertama ke database yang masih kosong. Lalu buka `http://localhost:8080/`.
Server menulis `listening on :8080`, lalu satu baris log untuk tiap
request, dengan id-nya. File `public/` dibaca dari folder kerja, jadi
jalankan dari `web/`.

- `WEB_COOKIE_KEY`: kunci yang menandatangani cookie sesi dan CSRF (32
  byte atau lebih; beberapa kunci dipisah koma, yang pertama
  menandatangani dan semuanya memeriksa).
- Server ini melayani HTTP biasa, jadi cookie-nya tanpa `Secure`; di
  belakang TLS, beri `~secure=true` ke `Http.Cookie.setSigned` dan
  `Http.Middleware.csrf`.

Cadangan file upload, sebagai arsip tar dengan gzip:

```bash
./web backup uploads.tar.gz
```

## Migration

Di `api/`, sesudah tabel diubah:

```bash
hex db generate
hex db generate --check
```

`--check` gagal kalau skema berubah tanpa migration baru. Database yang
sudah ada bisa dimigrasi dari luar program juga:

```bash
hex db migrate notes --url sqlite:../web/web.db
```

## Test

Dari folder ini, untuk setiap member:

```bash
hex test
hex test -cover
```

Test memakai `Http.test` untuk setiap bagian, tanpa socket; SQLite dalam
memori; `Test.golden` untuk halaman ruang (`web/src/testdata/room.golden`,
ditulis ulang dengan `hex test -update`); `Time.withFixed` untuk sesi yang
berakhir sesudah dua belas jam; `Process.withMock` untuk `tar`; dan
`Fs.withMemory` untuk file yang disimpan. `testPostgres` di
`api/src/store.test.hex` jalan kalau `HEX_TEST_POSTGRES` berisi URL
sebuah server PostgreSQL, seperti yang dijalankan `scripts/postgres.sh`
di Docker; ia membuat database `m6_notes` sendiri di server itu.

`web/src/main.test.hex` menguji aplikasi seperti pengunjung melihatnya,
dengan `PageTest` (D333): masuk dan keluar, mencari dan menambah
catatan, poll dengan penghitung di dalamnya, dan unggahan. Halaman
dibaca sebagai pohon, form dan htmx diikuti seperti di browser, semuanya
lewat `Http.test` tanpa browser.

Test e2e `m6_acceptance` (`crates/hex-cli/tests/e2e.rs`) menyalin folder
ini, mem-build-nya dengan kedua backend, membandingkan `./web report`
dengan teks di atas, menjalankan server-nya dan mencoba setiap bagian
lewat HTTP sungguhan, membuat cadangan, menjalankan `hex test -cover`,
dan menambah satu dependency git dari repo lokal ke `web`.
