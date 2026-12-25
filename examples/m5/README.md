# Contoh M5: `links`

Aplikasi penerimaan M5 (T146): satu halaman berisi tautan yang disimpan,
dengan form untuk menambah tautan. Ia memakai:

- halaman `Html` dengan `Htmx` bertipe untuk htmx 4, dari paket
  `hex-dot-sh/htmx` yang terkunci di `hex.lock` (route dan target
  ditulis sekali, untuk halaman dan router), dengan form yang terlipat
  lewat `details` HTML tanpa skrip, dirender lewat `Http.html`, dengan
  form yang dibaca `Http.Request.formData`. htmx 4 juga men-swap jawaban
  4xx dan 5xx, jadi error-nya HTML (`Html.text`, teks pengunjung
  di-escape) yang dikirim `Htmx.status` ke `#error`, dan jawaban yang
  berhasil mengosongkannya lewat `<hx-partial>` (`Htmx.partial`)
  (`src/pages.hex`, `src/app.hex`);
- `Http.serve` lewat TLS dengan HTTP/2 (`src/main.hex`);
- driver bawaan `Sqlite` dan `Postgres` (sejak T226, tanpa baris di
  `hex.toml`): `Sqlite.connect` untuk aplikasinya, `Postgres.connect` di
  test yang memakai Docker (`src/store.hex`, `src/store.test.hex`);
- `Http.fetch` ke halaman yang ditautkan untuk membaca judulnya, dengan
  `Http.withMock` di test (`src/titles.hex`);
- `Http.Cookie` untuk sesi: cookie bertanda tangan (`setSigned` dan
  `getSigned`, HMAC-SHA256 dengan kunci dari `LINKS_COOKIE_KEY`, atau
  kunci acak untuk tiap jalannya server kalau variabelnya tidak ada),
  `HttpOnly`, `Secure` dan `SameSite=Strict`, yang kedaluwarsanya dicek
  server (`src/app.hex`), dan `Url` untuk membaca tautan;
- test dengan `bench` dan `fuzz`, dan `hex prof`;
- stdlib dengan nama JS dan Node: `Map`, `Array.toSorted`, `Date`.

## Menjalankan

Contoh ini tidak punya dependency, jadi tidak ada `[dependencies]` dan
`hex.lock`. Di `links/`:

```bash
hex build && ./links report
hex build --release && ./links report
```

`./links report` menyimpan tiga tautan di database dalam memori dan
mencetak:

```text
example.com: An example
hex.sh: Blog, Overview
Some("https://example.com/a%20path?q=1#top")
session=1795078800.ann.twHTKIktOIuvPxEZYKIlxT_pNQew9ii0Q39-J-xBAhI; Max-Age=3600; Path=/; HttpOnly; SameSite=Lax
Some("ann")
None
None
```

Empat baris terakhir: header `set-cookie` dari `Http.Cookie.setSigned`, lalu
isinya dibaca kembali: yang masih berlaku, yang sudah lewat waktunya, dan
yang diperiksa dengan kunci lain.

Server-nya, lewat TLS dan HTTP/2 kalau `LINKS_TLS` menunjuk folder yang
berisi `server.pem` dan `server-key.pem`. Cookie sesi ditandatangani dengan
kunci di `LINKS_COOKIE_KEY` (32 byte atau lebih; beberapa kunci dipisah
koma, yang pertama menandatangani dan semuanya memeriksa, untuk mengganti
kunci):

```bash
LINKS_TLS=../../../crates/hex-cli/tests/tls ./links 8443
```

Tautan disimpan di `links.db` (atau di database yang ditunjuk
`LINKS_DB`, misalnya `postgres://...`).

Test, benchmark, fuzz dan profil:

```bash
hex test
hex test -bench .
hex test -fuzz fuzzATitleComesBack -fuzztime 10s
hex prof -- report
```

`testPostgres` jalan kalau `HEX_TEST_POSTGRES` berisi URL sebuah server
PostgreSQL, seperti yang dijalankan `scripts/postgres.sh` di Docker;
tanpa itu ia lolos tanpa melakukan apa-apa.

SQLite sendiri ada di runtime yang dikirim bersama `hex`, jadi build
tidak butuh toolchain Rust.
