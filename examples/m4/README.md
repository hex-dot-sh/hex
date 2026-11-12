# Contoh M4: `shelf`

Paket penerimaan M4 (T116). Ia memakai:

- trait buatan sendiri (`Describe`), dengan `impl` generik dan `where`
  untuk `Shelf.t<'a>`, dan `impl Eq` yang menggantikan perbandingan
  struktural (`src/shelf.hex`);
- `impl Iterable` untuk koleksinya sendiri, jadi `for book in shelf`
  berjalan;
- satu dependency dari registry lokal (`registry/`), ditambah lewat
  `hex add`, dengan `hex.lock`;
- crate native (`native/`) dengan `#[export]`, `#[export(blocking)]` dan
  `#[opaque]`;
- `hex test` dengan fungsi `example`;
- `hex doc`.

## Menjalankan

`registry/` sudah berisi `tally` 1.0.0, diterbitkan dari `tally/`:

```bash
cd tally && hex publish --registry ../registry
```

Di `shelf/`, bagian `[dependencies]` di `hex.toml` dan seluruh `hex.lock`
ditulis oleh `hex add tally`, dijalankan sebelum bagian itu ada. Lalu:

```bash
cd shelf
hex build && ./shelf
hex build --release && ./shelf
hex test
hex doc
```

`./shelf` mencetak:

```text
Dune (412 pages), Emma (474 pages)
2 books, 886 pages
true
Some(1)
None
DUNE x3
```

Crate native butuh toolchain Rust (`cargo`), karena paket dengan kode
native di-build dari sumber di M4 (D74).
