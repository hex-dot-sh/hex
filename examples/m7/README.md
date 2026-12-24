# Contoh M7: Patungan, buku pengeluaran bersama

Aplikasi penerimaan M7 (T436): sebuah buku pengeluaran bersama
("patungan"). Setiap pengeluaran punya judul, jumlah dalam sen, siapa
yang membayar, dan jenisnya. Bukunya bisa ditambah lewat halaman htmx
atau JSON, diekspor sebagai CSV, dan dibaca dari replica.

## Susunan: satu workspace

Ketiga paket dibuat dengan `hex new` (`hex new --lib contract`, `hex new
api`, `hex new client`). `hex.toml` di folder ini adalah root workspace
dengan tiga member:

- `contract`: yang dipakai kedua sisi.
  - Tipe pengeluaran dan input-nya (`src/expense.hex`). Input-nya
    diperiksa dengan aturan `Validate` (`@nonEmpty`, `@maxLength`,
    `@min`, `@max`, `@minLength`, `@pattern`); aturan yang sama masuk ke
    skema OpenAPI lewat `Http.Schema`.
  - Route bertipe (`@deriving(Http.Route)`, `src/routes.hex`).
  - Kontrak JSON-nya (`@deriving(Http.Contract)`, `src/api.hex`): daftar
    pengeluaran, dan pengeluaran baru yang dijawab 422 dengan kesalahan
    `Validate`-nya.
  - Satu derive buatan sendiri, ditulis dalam Hex (`src/csv.hex`): trait
    `Csv.Row` untuk record, yang membuat baris CSV dari field-field-nya
    lewat trait `Csv.Cell`, dengan header dari nama field atau dari
    atribut `@column` buatan sendiri. `Cell` punya derive juga, untuk
    variant tanpa isi (nama konstruktornya).
- `api`: server-nya.
  - Pengaturan dibaca dari environment dengan `Env.load` ke record
    `Config.t` yang diperiksa `Validate` (`src/config.hex`). Pengaturan
    yang hilang atau salah menghentikan program sebelum ia melayani
    apa pun.
  - Database Turso (`src/store.hex`), lewat paket
    `github.com/hex-dot-sh/turso-replica`, yang di-build dari sumber dan
    butuh Rust; build pertamanya beberapa menit. Skemanya satu template string
    beberapa baris. Satu server bisa menjadi penulis, dan server lain
    menjadi replica-nya. Replica menjawab halaman baca dan menolak
    tulisan dengan 503.
  - Halaman htmx dengan form yang dibaca sebagai record
    (`Http.Request.formAs`) dan diperiksa `Validate`. Field yang salah
    ditandai `aria-invalid` dan pesannya ditulis di sampingnya
    (`src/pages.hex`, `src/app.hex`).
  - Route yang memakai dua aturan konstruktor baru (D331): `Export`
    tanpa nama modulnya karena tipenya sudah diketahui, dan `Home({})`
    untuk record yang semua field-nya opsional.
  - `/api/totals` menjawab array langsung lewat `Http.json`, dan
    `/export.csv` menjawab CSV dari derive `Csv.Row`.
  - Halaman "About" memuat teks `about.txt` saat compile
    (`Fs.embedText`).
- `client`: program yang memanggil server lewat klien bertipe dari
  kontrak (`Http.client`).

## Menjalankan

Dari folder ini, `hex build` mem-build setiap member yang berupa program
(`api` dan `client`):

```bash
hex build
hex build --release
```

Server-nya, di `api/`, dengan database SQLite dalam memori:

```bash
PORT=8080 BOOK_DB=sqlite::memory: ./api
```

Lalu buka `http://localhost:8080/`. Server menulis `serving on 8080`.

Pengaturannya:

- `PORT`: port server (1 sampai 65535).
- `BOOK_DB`: URL database, misalnya `sqlite::memory:` atau
  `file:book.db`.
- `BOOK_ROLE`: `writer` atau `replica`, untuk buku yang direplikasi.
- `BOOK_PEER`: alamat yang didengar penulis, dan yang diikuti replica.
- `BOOK_TOKEN`: rahasia yang sama di kedua sisi, paling sedikit delapan
  karakter.

Satu penulis dan satu replica:

```bash
PORT=8080 BOOK_DB=file:writer.db BOOK_ROLE=writer \
  BOOK_PEER=127.0.0.1:7400 BOOK_TOKEN=a-shared-secret ./api
PORT=8081 BOOK_DB=file:replica.db BOOK_ROLE=replica \
  BOOK_PEER=127.0.0.1:7400 BOOK_TOKEN=a-shared-secret ./api
```

Halaman `http://localhost:8081/` menampilkan buku yang sama, tanpa form,
dengan catatan "This copy only reads; add expenses at the writer."

Kliennya, di `client/`, dengan alamat server sebagai argumen. Ia menambah
dua pengeluaran; yang kedua ditolak `Validate` di server. Lalu ia membaca
bukunya:

```bash
./client http://localhost:8080
```

```text
added #1 Bus to Bandung: 9000 by citra (Travel)
refused: $.title must not be empty; $.amount must be at least 1
#1 Bus to Bandung: 9000 by citra (Travel)
```

## OpenAPI dan TypeScript

`api/openapi.json` dan `api/client.ts` ditulis `hex api` dari kontraknya.
Jalankan dari folder ini, sesudah kontraknya diubah:

```bash
hex api openapi -p api -o api/openapi.json
hex api ts -p api -o api/client.ts
```

Dokumen OpenAPI yang sama dijaga test `testTheOpenapiDocument` di
`api/src/app.test.hex`, lewat `Test.golden`
(`api/src/testdata/openapi.golden`, ditulis ulang dengan `hex test
-update`).

## Test

Dari folder ini, untuk setiap member:

```bash
hex test
```

`contract/src/expense.test.hex` menguji aturan `Validate` dan CSV dari
derive `Csv.Row`. Hasil CSV yang diharapkan ditulis sebagai template
string beberapa baris.

`api/src/app.test.hex` menguji halaman seperti pengunjung melihatnya,
dengan `PageTest`, di atas SQLite dalam memori:

- menambah pengeluaran lewat form;
- form yang menandai setiap field yang salah, lalu diperbaiki;
- replica yang hanya membaca;
- halaman "About".

Test e2e `m7_acceptance` (`crates/hex-cli/tests/e2e.rs`) menyalin folder
ini dan mem-build-nya dengan kedua backend. Ia menjalankan penulis dan
replica-nya, lalu membandingkan keluaran `./client` dengan teks di atas.
Ia juga membaca halaman replica, menjalankan `hex test`, dan memeriksa
bahwa `hex api` menulis `openapi.json` dan `client.ts` yang sama dengan
yang ada di sini.
