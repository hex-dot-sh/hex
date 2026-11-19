# Contoh M5: `links`

Aplikasi penerimaan M5 (T146): satu halaman berisi tautan yang disimpan,
dengan form untuk menambah tautan. Ia memakai:

- halaman `Html` dengan `Htmx` bertipe (route dan target ditulis sekali,
  untuk halaman dan router) dan state `Alpine` bertipe, dirender lewat
  `Http.html`, dengan form yang dibaca `Http.Request.formData`
  (`src/pages.hex`, `src/app.hex`);
- `Http.serve` lewat TLS dengan HTTP/2 (`src/main.hex`);
- `hex/sqlite` dan `hex/postgres` dari registry lewat `hex add`: SQLite
  untuk aplikasinya, PostgreSQL di test yang memakai Docker
  (`src/store.hex`, `src/store_test.hex`);
- `Http.fetch` ke halaman yang ditautkan untuk membaca judulnya, dengan
  `Http.withMock` di test (`src/titles.hex`);
- `Crypto` untuk token sesi (HMAC-SHA256, dibandingkan dengan
  `Crypto.equal`), `Bytes` untuk base64url, dan `Url` untuk membaca
  tautan (`src/session.hex`);
- test dengan `bench` dan `fuzz`, dan `hex prof`;
- stdlib dengan nama JS dan Node: `Map`, `Array.toSorted`, `Date`.

## Menjalankan

Bagian `[dependencies]` di `links/hex.toml` dan seluruh `hex.lock`
ditulis oleh `hex add hex/sqlite` lalu `hex add hex/postgres`, dari
registry di `packages/registry`. Lalu, di `links/`:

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
MTc5NTA3ODgwMDAwMC5hbm4.D6ZqTqoNIBe8bAD7R82dtdr3c6S2869g4vIkjWCqey4
Some({user: "ann", expires: 1795078800000})
None
None
```

Tiga baris terakhir: token sesi yang masih berlaku, yang sudah lewat
waktunya, dan yang ditandatangani dengan kunci lain.

Server-nya, lewat TLS dan HTTP/2 kalau `LINKS_TLS` menunjuk folder yang
berisi `server.pem` dan `server-key.pem`:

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

Driver SQLite adalah crate native: tanpa binary jadi untuk platformnya
di arsip paket, ia di-build dari sumber dan butuh toolchain Rust
(`cargo`).
