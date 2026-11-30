# Situs dokumentasi Hex: `docs`

Paket Hex yang menjadi situs dokumentasi Hex (`docs/plan-docs.md`, D210):
referensi bahasa dari `docs/spec/*.md` (DOC8) dan, nanti, referensi stdlib
dari doc comment (DOC9, sekarang halaman sementara). Alamatnya:

| Alamat | Route |
| --- | --- |
| `/` | `Routes.Home` |
| `/overview` | `Routes.Overview` (pengantar `overview.md` dan daftar babnya) |
| `/overview/:chapter` | `Routes.OverviewChapter({chapter})` (satu `##`) |
| `/reference` | `Routes.Reference` |
| `/reference/:chapter` | `Routes.ReferenceChapter({chapter})` |
| `/stdlib` | `Routes.Stdlib` (prosa `stdlib.md`) |
| `/stdlib/:chapter` | `Routes.StdlibChapter({chapter})` |
| `/std` | `Routes.StdIndex` (daftar modul, sementara) |
| `/std/:name` | `Routes.Std({name})` (satu modul, sementara) |

`:chapter` adalah `Markdown.slug` dari judul `##`-nya (`## 8. Traits` menjadi
`/reference/8-traits`); tidak ada daftar bab yang ditulis tangan. Dua judul
yang memberi alamat sama di satu file menghentikan build dan server dengan
pesan yang menyebut keduanya. Semua tautan di kode lewat `Http.href(Routes....)`;
`src/app.hex` menjawab semua route dengan satu `switch`, dipakai `serve` dan
`--build`.

## Cara halaman dibuat

- `src/spec.hex` membaca `overview.md`, `reference.md` dan `stdlib.md` dari
  `--spec-dir`, mem-parse-nya dengan `Markdown.parse`, dan memecahnya di
  judul `##`: satu bab per `##`, dan satu "buku" per file. Yang di atas `##`
  pertama (judul `#` dan pengantarnya) menjadi halaman buku itu (`/reference`),
  yang juga mendaftar babnya.
- `src/pages.hex` menggambar setiap blok dengan `Markdown.toHtml`, kecuali
  blok kode: itu digambar sendiri, dengan `Highlight.forLanguage` untuk
  `hex`, `hex ignore` dan `rescript`, dan polos untuk yang lain. Judul turun
  satu tingkat (`##` menjadi `h1`, `###` menjadi `h2`). Daftar isi di kolom
  samping adalah `###` bab itu, dengan tautan `#id` dari `Heading.id`.
- **Saat dilayani**, file dibaca dan di-parse di setiap request, jadi
  perubahan pada spec terlihat dengan memuat ulang halaman, tanpa build.
  **Saat build**, tiap file dibaca sekali (`Spec.loadAll`) dan router
  memakai buku yang sudah terbaca.
- `public/` dilayani `Http.static` saat `serve`; build menyalinnya. Path
  tanpa file di `public/` diteruskan ke route bertipe.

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

Dua flag lagi menunjuk sumber isi (`--doc-json` belum dibaca halamannya;
itu DOC9):

```bash
./docs --spec-dir ../spec --doc-json target/doc/doc.json
```

Bawaannya benar kalau dijalankan dari `docs/site/`. File spec yang hilang
memberi error yang menyebut path-nya dan `--spec-dir`. `Http.prerender`
tidak menghapus isi `outDir`; hapus dulu kalau ingin build bersih.

## Test

```bash
hex doc --json                            # menulis target/doc/doc.json
hex test                                  # Http.test, Fs.withMemory, spec, pewarna
cargo test -p hex-cli --test docs_site    # build dengan kedua backend
```

`hex test` membaca dua hal dari luar `src/`: `../spec/*.md` dan
`target/doc/doc.json` (`hex doc --json`); kalau salah satunya tidak ada,
test gagal dengan path-nya, tidak dilewati. Test e2e menyiapkan keduanya
di salinan paket.

## Pewarna kode

`src/highlight.hex` (DOC10) memecah kode Hex menjadi token yang
gabungannya persis sumbernya; `Highlight.forLanguage(language, code)`
memberi `<span class="tok-...">` untuk pagar `hex`, `hex ignore` dan
`rescript`, dan teks polos untuk yang lain. Warnanya di `public/style.css`.
Halaman bab memakainya sejak DOC8.
