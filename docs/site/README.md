# Situs dokumentasi Hex: `docs`

Paket Hex yang akan menjadi situs dokumentasi Hex (`docs/plan-docs.md`,
D210): referensi bahasa dari `docs/spec/*.md` dan referensi stdlib dari
doc comment. Sekarang ini baru kerangka (DOC7): router bertipe, layout,
`public/style.css`, dan halaman berisi teks sementara; isinya masuk di
DOC8 (bahasa) dan DOC9 (stdlib). Alamatnya:

| Alamat | Route |
| --- | --- |
| `/` | `Routes.Home` |
| `/overview` | `Routes.Overview` |
| `/reference/:chapter` | `Routes.Reference({chapter})` |
| `/stdlib/:chapter` | `Routes.Stdlib({chapter})` (prosa `stdlib.md`) |
| `/std` | `Routes.StdIndex` (daftar modul) |
| `/std/:name` | `Routes.Std({name})` (satu modul) |

Semua tautan di kode lewat `Http.href(Routes....)`; `src/app.hex` menjawab
semua route dengan satu `switch`, dipakai `serve` dan `--build`.

## Menjalankan

Pakai `hex` yang terpasang (`scripts/install.sh`); `hex` di PATH biasa
bisa program lain.

```bash
export PATH="$HOME/.hex/bin:$PATH"
cd docs/site
hex build
./docs                      # server di :8080
./docs --port 3000
./docs --build              # menulis dist/
./docs --build --out-dir www
```

Dua flag lagi menunjuk sumber isi; belum dibaca halamannya, tetapi sudah
dibaca `main`:

```bash
./docs --spec-dir ../spec --doc-json target/doc/doc.json
```

Bawaannya benar kalau dijalankan dari `docs/site/`. `Http.prerender` tidak
menghapus isi `outDir`; hapus dulu kalau ingin build bersih. Server
memberi file `public/` lewat `src/public.hex` sampai ada `Http.static`
(T216).

## Test

```bash
hex test                                  # Http.test dan Fs.withMemory
cargo test -p hex-cli --test docs_site    # build dengan kedua backend
```
