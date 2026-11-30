# Situs dokumentasi Hex: `docs`

Paket Hex yang menjadi situs dokumentasi Hex (`docs/plan-docs.md`, D210):
referensi bahasa dari `docs/spec/*.md` (DOC8) dan referensi stdlib dari
`target/doc/doc.json`, yang ditulis `hex doc --json` (DOC9). Alamatnya:

| Alamat | Route |
| --- | --- |
| `/` | `Routes.Home` |
| `/overview` | `Routes.Overview` (pengantar `overview.md` dan daftar babnya) |
| `/overview/:chapter` | `Routes.OverviewChapter({chapter})` (satu `##`) |
| `/reference` | `Routes.Reference` |
| `/reference/:chapter` | `Routes.ReferenceChapter({chapter})` |
| `/stdlib` | `Routes.Stdlib` (prosa `stdlib.md`) |
| `/stdlib/:chapter` | `Routes.StdlibChapter({chapter})` |
| `/std` | `Routes.StdIndex` (daftar modul: inti, bawaan, file test) |
| `/std/:name` | `Routes.Std({name})` (satu modul, `#item` untuk itemnya) |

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
- `src/api.hex` membaca `doc.json` dengan `@deriving(Json)` (`Api.load`):
  hanya grup `std` yang tampil (modul paket situs sendiri diabaikan), `version`
  selain 1 ditolak, dan file yang hilang memberi pesan dengan path-nya dan
  `hex doc --json`. Server membacanya di tiap request (sekitar 7 md untuk
  800 KB), build sekali. `Pages.std` menggambar satu modul: dokumennya, lalu
  tiap item dengan `id` = namanya (satu tipe dan satu nilai bernama sama:
  tipenya mendapat nama itu, yang lain `nama-2`), signature dengan tautan dari
  `links` (rentang byte, `String.slice`), dan doc-nya; judul di dalam doc
  (`## Examples`) turun jadi `h3` tanpa id.
- `src/autolink.hex` mengubah nama di dalam backtick yang ada di `doc.json`
  (`Option`, `Array.map`, `Attr.Standard.id`) menjadi tautan, di halaman modul
  dan di halaman bahasa; bukan di blok kode, bukan di judul, bukan di dalam
  tautan, dan bukan `Ok`, `Error`, `Some`, `None` yang berdiri sendiri (itu
  konstruktor).
- `src/speclinks.hex` (DOC11) menulis ulang tautan di dalam teks spec yang
  menunjuk file spec lain: `[..](reference.md)` menjadi `/reference`,
  `reference.md#8-traits` menjadi alamat bab yang memuat id itu (dengan `#id`
  kalau id itu bukan judul babnya), dan `#id` yang judulnya ada di bab lain
  dari file yang sama juga. Tautan ke file `.md` lain, atau ke id yang tidak
  ada, menghentikan build dan server dengan satu pesan yang mendaftar semuanya.
  `Spec.loadAll` membaca apa adanya; `Speclinks.loadAll` dan
  `Speclinks.reader` yang dipakai situs.
- `src/linkcheck.hex` (DOC11) mengecek tautan setiap halaman **sebelum apa pun
  ditulis**: `Site.build` meminta tiap halaman dari router, memindai teks
  HTML-nya (`Html.t` buram, jadi pohonnya tidak bisa dijalani; teks yang ditulis
  `Html.toString` teratur, jadi pemindainya membaca tag, bukan mencari string)
  dan mencocokkan setiap `href` dan `src` dengan halaman dan file `public/`
  yang akan ditulis, dan setiap `#id` dengan id di halaman tujuannya. Tautan
  ke luar (`https:`, `mailto:`) hanya dihitung. Tautan rusak, tautan relatif,
  alamat kosong, dan `id` ganda di satu halaman menghentikan build dengan
  halaman asal, teks dan tujuan tiap tautan (50 pertama, lalu jumlah sisanya).
  Yang ditulis ke disk adalah teks yang sama yang dicek. Sesudah build, satu
  baris: `99 pages; 8807 links inside the site checked, 0 outside`. `serve`
  tidak mengecek. Celahnya: `Html.raw` tidak terbaca pemindai; situs tidak
  memakainya (dan `Markdown.toHtml` hanya memakainya dengan `~allowHtml`).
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

Dua flag menunjuk sumber isi; `hex doc --json` harus sudah dijalankan di
`docs/site/` (atau `--doc-json` menunjuk file lain), karena build dan halaman
membacanya:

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
