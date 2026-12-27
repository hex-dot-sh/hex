# Situs hex.sh: `web`

Paket Hex yang menjadi situs hex.sh (`docs/plan-web.md`, D288): landing
page, `/install`, halaman design system (`/design`), dan situs dokumentasi
Hex (`docs/plan-docs.md`, D210; dulu `docs/site`, pindah ke sini di WEB5).
Semua halaman memakai design system Aurelle dari paket `site/aurelle`
(D290, D369), dependency `path`.

Selain `src/` dan `public/`, paket ini punya `content/` (prosa sebagai
Markdown: `install.md`, dan folder `learn/`, `project/` dan `guides/`) dan `samples/` (program yang tampil di landing page;
test situs membandingkan teksnya dengan halaman, dan `docs_site_builds`
mem-build masing-masing). Dokumentasinya:
referensi bahasa dari `docs/spec/*.md` (DOC8) dan referensi stdlib dari
`target/doc/doc.json`, yang ditulis `hex doc --json` (DOC9). Alamatnya:

| Alamat | Route |
| --- | --- |
| `/` | `Routes.Home` (landing page, `src/landing.hex`; WEB11) |
| `/install` | `Routes.Install` (Markdown `content/install.md`, digambar seperti halaman bab; WEB12) |
| `/install.sh` | berkas `public/install.sh`: `curl -fsSL https://hex.sh/install.sh \| sh` (D353) |
| `/docs` | `Routes.Docs` (pusat dokumentasi: Learn, Language dan Library masing-masing dengan satu kalimat dan tautannya; dulu `/`, D288 (b); LRN3) |
| `/design` | `Routes.Design` (semua komponen design system Aurelle, `src/design.hex`; WEB9; tautannya di footer) |
| `/play` | `Routes.Play` (program kosong yang bisa dijalankan; D352) |
| `POST /run` | `Routes.Run` (membangun dan menjalankan program yang dikirim editor; hanya saat situs dilayani, bukan di hasil prerender; D352) |
| `/health` | "ok", untuk cek hidup dari host; tidak membaca file (`Site.healthPath`) |
| `/aurelle.css` | `Routes.Stylesheet` (stylesheet Aurelle dan warna pewarna situs, ditulis `Html.Css`, `src/stylesheet.hex`; file seperti `search.json`, bukan halaman) |
| `/learn` | `Routes.Learn` (tour: daftar pelajaran dan tautan ke proyek; LRN1) |
| `/learn/:lesson` | `Routes.Lesson({lesson})` (satu file `content/learn/NN-slug.md`) |
| `/learn/project` | `Routes.Project` (daftar langkah proyek) |
| `/learn/project/:step` | `Routes.ProjectStep({step})` (satu file `content/project/NN-slug.md`) |
| `/guides` | `Routes.Guides` (daftar panduan; D351) |
| `/guides/:area` | `Routes.Guide({area})` (satu file `content/guides/slug.md`) |
| `/overview` | `Routes.Overview` (pengantar `overview.md` dan daftar babnya) |
| `/overview/:chapter` | `Routes.OverviewChapter({chapter})` (satu `##`) |
| `/reference` | `Routes.Reference` |
| `/reference/:chapter` | `Routes.ReferenceChapter({chapter})` |
| `/stdlib` | `Routes.Stdlib` (prosa `stdlib.md`) |
| `/stdlib/:chapter` | `Routes.StdlibChapter({chapter})` |
| `/std` | `Routes.StdIndex` (daftar modul: inti, bawaan, file test) |
| `/std/all` | `Routes.StdAll` (semua item menurut abjad, untuk yang tanpa JavaScript; DOC12) |
| `/std/:name` | `Routes.Std({name})` (satu modul, `#item` untuk itemnya) |
| `/search.json` | `Routes.SearchJson` (indeks pencarian; bukan halaman HTML; DOC12) |
| selain itu | `Http.notFound`: halaman "Not found" ber-layout situs, status 404 (DOC14) |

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
  `links` (rentang byte, `String.slice`: `option`, `None` di tengah karakter), dan doc-nya; judul di dalam doc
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

## Pelajaran, langkah dan panduan

`src/content.hex` (LRN1, D304, D305 (a)) membaca tiga folder `content/`
(relatif terhadap folder situs, seperti `content/install.md`):

| Folder | Nama file | Urutan | Alamat |
| --- | --- | --- | --- |
| `content/learn/` | `NN-slug.md`, atau `NN-bagian/NN-slug.md` | angka `NN` (sebagai angka: 10 sesudah 2); folder bagian dulu | `/learn/slug` |
| `content/project/` | `NN-slug.md` | angka `NN` | `/learn/project/slug` |
| `content/guides/` | `slug.md` | nama file | `/guides/slug` |

Judul halaman adalah `#` pertama di file, dan daftar isi di kolom samping
adalah `##`-nya (jadi `##` menjadi `h2`; judul tidak turun, beda dengan bab
spec). File selain `.md` dan subfolder diabaikan. Yang menghentikan build dan
server, dengan pesan yang menyebut file dan cara menulisnya: nama tanpa angka
(tour dan proyek), slug kosong atau yang bukan alamat (huruf besar, spasi),
pelajaran yang bernama `project` (itu alamat proyek), file tanpa `#`, folder
yang tidak ada, dan dua file dengan slug yang sama (keduanya disebut).
Isinya digambar seperti bab spec (`Pages.content`, kode berwarna, nama di
backtick menjadi tautan ke perpustakaan), dengan tautan sebelumnya dan
berikutnya (`Pages.contentPager`; pelajaran pertama kembali ke `/learn`).
Kolom samping tiap bagian mendaftar halamannya. Tour boleh dibagi menjadi
bagian (D351): folder `NN-bagian/` berisi `index.md` (`#`-nya adalah nama
bagian) dan pelajarannya; alamat pelajaran tetap `/learn/slug`. Nama bagian
menjadi judul kecil di kolom samping (`Layout.page ~parts`) dan `h2` di
`/learn`, dengan daftar bernomor yang lanjut (`start`). Kalau ada folder
bagian, setiap pelajaran harus di dalam satu (file lepas adalah error), dan
folder tanpa `index.md` juga error. Proyek dan panduan tidak punya bagian.
`/guides` membuka panduan (`Pages.guides`) dan ditaut dari `/docs`: enam
panduan per area pustaka (`web`, `data`, `system`, `concurrency`, `testing`,
`security`; LRN16), urut nama file. Daftar itu, kolom samping sebuah panduan
area, dan tautan sebelum/sesudahnya hanya memuat panduan area
(`Pages.areaGuides`); panduan `from-` tidak ikut. Panduan
yang slug-nya berawalan `from-` (`from-javascript.md`) adalah halaman untuk
pembaca bahasa lain, dan `/learn` menaut setiap yang ada (D354). Semua yang
di bawah Learn punya satu kolom samping (`Pages.learnSide`): "Start here"
(panduan `from-`), keenam bagian tour, lalu "Project" dengan langkahnya;
panduan `from-` ditandai Learn di header. Library juga punya kolom samping
di `/std` dan tiap modul (`stdSide`: All modules, Guides, lalu modul per
asal). Di ponsel kolom samping adalah satu baris yang membuka daftarnya
(kotak centang, tanpa skrip), "On this page" hanya di layar lebar, dan
header tidak menempel. Editor Run adalah `textarea` di atas kode berwarna
yang sama; `play.js` mewarnai ulang saat diketik dengan aturan
`Highlight.tokens`. Tour punya
enam bagian: `01-basics`, `02-functions-and-flow`, `03-data`,
`04-collections`, `05-bigger-code` dan `06-at-the-same-time`. Build membaca
semuanya sekali (`Content.loadAll`) dan server di tiap request.

**Contoh yang dicek** (LRN2, D305 (b), (d)): test e2e `learn_examples`
(`crates/hex-cli/tests/learn_examples.rs`) mengambil setiap pagar dengan label
`hex` di semua file `content/`, mem-build-nya dengan `hex build` dan
menjalankannya (20 detik paling lama, status harus 0); keluarannya harus
sama dengan pagar berikutnya kalau itu `text` (spasi dan baris kosong di
ujung diabaikan). Pagar `hex ignore` tidak dijalankan dan harus didahului
satu kalimat (alasannya); `hex file=<path>` (juga `toml file=`, `sql file=`)
adalah file proyek, dicek oleh `learn_project` (di bawah); label lain yang
berawalan `hex` (salah ketik) ditolak. Pagar `hex run=<id> file=<path>`
(dan `toml run=<id> file=<path>`) adalah satu file dari paket yang di-build
bersama; pagar `text` berikutnya adalah keluarannya. `check=<id>` di tempat
`run=<id>` adalah paket yang sama bagi test, tetapi halaman menampilkannya
tanpa Run, dan boleh berisi pagar `rust` (D356, pelajaran `rust`). Di langkah proyek, di atas editor setiap file ada satu baris yang
menyebut apa yang berubah dari langkah sebelumnya ("New file", "Changed:
lines 9-15"; `src/changes.hex`, D355). Yang berawalan `error:`
harus gagal build dengan teks itu; yang punya `.test.hex` harus lolos
`hex test` (waktu di ringkasan boleh beda). Gagalnya menyebut `file:baris (```label)`, dan untuk keluaran yang
beda, kedua teksnya. Di halaman, program itu adalah editor dengan tombol Run
(`Play.editor`, `public/play.js`, `POST /run`). Keterangan "Checked when the site is built"
(`Pages.checkedLabel`) tetap pada yang test ini build. Bab spec memakai
`rescript` dan tidak dijalankan. Ekspresi di dokumen modul dibungkus program
saat Run. Contoh yang butuh lebih dari itu ada di `content/run.txt` (di
bawah). Test dijalankan dengan
`cargo test -p hex-cli --test learn_examples` (Cranelift). Dengan
`HEX_LEARN_RELEASE=1` di depannya, setiap build memakai `--release` dan
setiap `hex test` memakai `-release` (LLVM; LRN17).

**Setiap Run harus jalan** (D372). Contoh yang bukan program utuh ditulis di
`content/run.txt` (`src/examples.hex` membacanya; bentuknya dijelaskan di
atas file itu): sebagai potongan, yang tampil tanpa Run, atau dengan nama
yang kurang, yang dikirim sebagai `setup.hex` (`open Setup`) dan disebut di
bawah editornya. `src/runall.test.hex` menekan semua tombol: program yang
gagal hanya boleh kalau pesannya ada di halaman itu. Ia jalan lewat
`cargo test -p hex-cli --test docs_run`, atau di `site/web` dengan
`HEX_RUN_PAGES=some` (semua halaman selain pustaka, ditambah contoh pustaka
yang tidak dijalankan `hex test`) atau `all`, dan `HEX=<path ke hex>`.
Entri yang bloknya sudah tidak ada menggagalkan `hex test`.

**Proyek** (LRN9, D305 (c)): `content/project/NN-slug.md` menulis paket
`examples/learn-notes/` dengan pagar `<bahasa> file=<path>`; satu file yang
berubah ditulis ulang utuh di langkah yang mengubahnya. Test `learn_project`
(di file yang sama) merakit paket tiap langkah dari pagar sampai langkah itu
(pagar yang lebih akhir menggantikan yang awal), menjalankan `hex build`,
`hex test` kalau ada file `.test.hex`, dan program untuk tiap pagar
` ```text run ` (keluarannya harus sama), lalu mencocokkan paket langkah
terakhir dengan folder `examples/learn-notes/`, file demi file
(`migrations/notes/snapshot.json` dan `README.md` tidak ditampilkan; folder
dicek dengan `hex db generate --check`). Di halaman, pagar file diberi path
di atasnya (`div.file`), diwarnai kalau Hex, dan diberi keterangan "Checked
when the site is built" (`Pages.projectFile`).

Isi folder-folder itu: tour dan proyek sudah ditulis (LRN5 sampai LRN11);
satu panduan masih menyebut dirinya "placeholder" dan diganti LRN16.

## Pencarian

`src/search.hex` (DOC12, D210 (c)) menulis `search.json`: satu entri untuk
tiap item `pub` stdlib, tiap modul, tiap pelajaran, langkah dan panduan (dan
`##`-nya), tiap bab `##` spec dan tiap `###` di
dalamnya. Semua modul di `doc.json` ikut: satu yang `hidden` (modul stdlib yang
tertutup modul paket situs bernama sama) menghentikan build dan server, lihat
"Halaman 404 dan modul `hidden`". Bentuknya (JSON dari
`@deriving(Json)`, `null` untuk yang tidak ada):

```json
{"kind":"item","name":"router","parent":"Http","itemKind":"let",
 "signature":"let router: (~onError?: 'e => Http.response) => Http.router<'e>",
 "summary":"router(~onError=?) returns a new router with no routes.",
 "url":"/std/Http#router-2"}
```

`kind` adalah `item`, `module`, `chapter`, `lesson`, `guide` atau
`section`; `lesson` adalah halaman tour atau proyek (`parent` "Learn" atau
"Project") dan `guide` halaman panduan (`parent` "Guides"; `Search.ofContent`);
`parent` adalah modulnya (item), buku (bab) atau babnya (section); `url` dibuat dari id item
(`Pages.itemIds`, jadi tipe dan nilai bernama sama punya dua alamat), bukan
dari namanya. Build mengecek setiap `url` seperti mengecek tautan (halaman
ada, `#id` ada di halaman itu; `Linkcheck.checkAll`), menghitungnya di
"links inside the site", dan baru menulis `dist/search.json`. Server
menjawabnya di `/search.json`.

- `public/search.js`: JavaScript polos, tanpa dependency. Kotak cari ada di
  header setiap halaman (`Frame`); `search.js` dimuat dengan `<script src>`
  (tidak ada skrip atau handler di dalam HTML), mengambil `/search.json`
  saat kotak pertama dipakai, dan menulis hasil dengan `textContent`.
  Nama persis atau berawalan didahulukan, lalu yang memuat, lalu yang cocok
  di signature atau kalimat pertama; `Modul.nama` juga dicari. Panah, Enter
  (hasil pertama), Esc, dan `/` untuk ke kotak.
- `public/play.js`: tombol Run. Mengirim textarea di kelompok yang sama ke
  `POST /run` dan menulis stdout serta stderr dengan `textContent`.
  Program server (yang memanggil `Http.serve`) dijalankan di port kosong,
  ditanya `GET /`, dan dihentikan; yang tampil adalah jawabannya (D372).
- Tanpa JavaScript, form kotak itu (`GET /std/all?q=...`) membuka
  `/std/all`, daftar semua item menurut abjad (`src/listing.hex`), yang juga
  ditaut dari `/std`. Dengan skrip, `?q=` di alamat itu diisikan kembali ke
  kotak.

## Menjalankan

Satu perintah menulis situs dari checkout yang bersih, dengan `hex`
yang terpasang (`scripts/install.sh`, lalu `~/.hex/bin` di depan PATH, atau
`HEX=/jalan/ke/hex`); `hex` di PATH biasa bisa program lain, dan skrip menolak
yang bukan toolchain Hex:

```bash
scripts/docs.sh                 # menulis site/web/dist/
scripts/docs.sh /jalan/ke/www   # menulis folder itu
```

Skrip menjalankan `hex doc --json`, `hex build` dan `./web --build` di
`site/web/`, tidak mem-build apa pun dari Rust, dan mencetak dua baris
dari build:

```text
wrote /jalan/ke/dist/
104 pages; 12728 links inside the site checked, 313 outside
```

Folder keluaran dikosongkan lebih dulu, karena build hanya menambah file
(`Http.prerender` tidak menghapus apa pun), dan hanya kalau kosong, belum ada,
atau berisi situs yang ditulisnya sendiri (ada `index.html` dan
`search.json`); folder lain tidak disentuh. `site/web/dist` dan binary
`site/web/web` ada di `.gitignore`. Dari salinan bersih (tanpa `target/`)
sekitar 2 detik, dan sekitar 1 detik sesudahnya.

Dengan tangan, dari `site/web/`:

```bash
export PATH="$HOME/.hex/bin:$PATH"
cd site/web
hex doc --json              # menulis target/doc/doc.json
hex build
./web                       # server di :8080
./web --port 3000
./web --build              # menulis dist/
./web --build --out-dir www
```

Dua flag menunjuk sumber isi; `hex doc --json` harus sudah dijalankan di
`site/web/` (atau `--doc-json` menunjuk file lain), karena build dan halaman
membacanya:

```bash
./web --spec-dir ../../docs/spec --doc-json target/doc/doc.json
```

Bawaannya benar kalau dijalankan dari `site/web/`. File spec yang hilang
memberi error yang menyebut path-nya dan `--spec-dir`. Server membaca spec
dan `doc.json` di setiap request, jadi sebuah perubahan terlihat dengan
memuat ulang halaman, tanpa build.

## Di server: tanpa Run, atau Run di mesin lain

`src/service.hex` membaca variabel `RUN_URL` (D352, DEP1):

| `RUN_URL` | Artinya |
| --- | --- |
| tidak diatur | server ini menjawab `POST /run` sendiri |
| `off` | tidak ada Run: tanpa tombol, tanpa `play.js`, tanpa tautan ke Play; `/run` menjawab 404 dan `/play` berkata belum bisa |
| `https://run.hex.sh/run` | tombolnya ada, dan `play.js` mengirim ke alamat itu (`data-run` di tag-nya); `/run` di sini 404 |

Nilai lain ditolak saat mulai. `web --only-run` adalah server Run itu: hanya
`POST /run` dan `/health`, dan browser hanya mengizinkan halaman dari
`RUN_ORIGIN` (bawaan `https://hex.sh`; CORS). Isolasi dan batas lajunya belum
ada (DEP3, DEP10), jadi jangan dibuka ke umum.

`web --preload` membaca spec, `doc.json` dan `content/` sekali saat mulai.
Dipakai di server: tanpa itu, dua puluh permintaan sekaligus menghabiskan
memori mesin 256 MB. `/search.json` dan `/aurelle.css` juga dibuat sekali
saat itu (`src/prepared.hex`, D374): dikirim dalam brotli atau gzip, dengan
`etag`, dan browser yang sudah punya mendapat 304.

Image container halamannya (statis, `FROM scratch`, sekitar 3 MB
terkompresi, tanpa compiler) dibuat dan dicek dengan:

```bash
scripts/runtimes.sh target/release x86_64-linux   # sekali; butuh zig
scripts/site-image.sh                             # image hex-site
scripts/site-image-check.sh hex-site              # dibandingkan dengan ./web
```

## Menerbitkan (D375)

hex.sh adalah berkas statis di Cloudflare: hasil `web --build` dengan
`RUN_URL=off`, ditambah `site/cloudflare/_headers`.

```bash
scripts/site-deploy.sh --serve     # emulator Cloudflare di port 8787
scripts/site-deploy.sh --publish   # terbit; butuh `npx wrangler login`
scripts/site-check.py https://hex.sh   # yang terbit sama dengan build
```

## Isi `dist/`

Satu folder statis, 107 file, sekitar 2,9 MB (2,4 MB-nya HTML). Yang ke luar
hanya rustup di `/install`; hurufnya huruf sistem (D369):

| File | Isi |
| --- | --- |
| `index.html` | `/` |
| `docs/index.html` | `/docs` |
| `install/index.html` | `/install` |
| `install.sh` | isi `public/`, skrip pemasangan (`curl -fsSL https://hex.sh/install.sh \| sh`) |
| `design/index.html` | `/design` |
| `overview/`, `reference/`, `stdlib/` | `index.html` buku itu, dan `<bab>/index.html` untuk tiap `##` |
| `std/` | `index.html` (daftar modul), `all/index.html` (semua item) dan `<Modul>/index.html` untuk tiap modul |
| `search.json` | indeks pencarian (394 KB; 64 KB dengan gzip) |
| `search.js` | isi `public/`, disalin ke akar |
| `play/index.html` | `/play` |
| `play.js` | isi `public/`, disalin ke akar |
| `aurelle.css` | stylesheet yang ditulis program (`Stylesheet`, dengan `Html.Css`) |
| `404.html` | halaman "Not found" ber-layout, yang dicari host statis untuk alamat yang tidak ada |

Alamat di dalam halaman dan di `search.json` mulai dari akar (`/std/Http`),
jadi `dist/` harus dilayani dari akar sebuah host, bukan dari sub-path
(DOC15).

## Halaman 404 dan modul `hidden`

- `Http.notFound` di `src/app.hex` menjawab alamat yang tidak cocok dengan
  route mana pun, dan alamat bab atau modul yang tidak ada, dengan
  `Pages.notFound()` dan status 404. Server memakainya untuk alamat apa pun
  di luar `public/` dan route. Build merender halamannya sebagai jawaban
  untuk `/404.html` (alamat yang tidak dipakai route), mengecek
  tautannya dengan halaman lain sebelum menulis apa pun (itu satu dari 104
  halaman di baris ringkasan, dan kotak cari serta `search.js` ikut dicek),
  lalu `Http.prerender(..., ~notFound="404.html")` menulis teks yang sudah
  dicek itu.
- `doc.json` yang memuat modul stdlib yang `hidden` ditolak (`Api.parse`,
  jadi build dan server sama-sama), dengan pesan yang menyebut modulnya.
  Situs ini adalah referensi stdlib: halaman dan pencarian tidak boleh
  berbeda. Sekarang tidak ada modul seperti itu.

## Test

```bash
hex doc --json                            # menulis target/doc/doc.json
hex test                                  # Http.test, Fs.withMemory, spec, pewarna, pencarian
cargo test -p hex-cli --test docs_site    # build dengan kedua backend
```

`docs_site_builds` menulis situs di salinan paket dengan Cranelift (dan dengan
LLVM, `--release`, kalau `hex-cli` dibangun dengan feature `llvm`, bawaannya),
memeriksa daftar file (snapshot, `404.html` di dalamnya), baris ringkasan,
bahwa build kedua tidak mengubah satu byte pun dan kedua backend menulis file
yang sama, bahwa server sungguhan (`web --port`) menjawab isi setiap file
dengan byte yang sama untuk alamatnya dan alamat yang tidak ada dengan
`404.html` dan status 404, bahwa modul `hidden` dan tautan rusak menghentikan
build tanpa menulis apa pun, dan menjalankan `hex test` paket itu.

`hex test` membaca dua hal dari luar `src/`: `../../docs/spec/*.md` dan
`target/doc/doc.json` (`hex doc --json`); kalau salah satunya tidak ada,
test gagal dengan path-nya, tidak dilewati. Test e2e menyiapkan keduanya
di salinan paket.

## Pewarna kode

`src/highlight.hex` (DOC10) memecah kode Hex menjadi token yang
gabungannya persis sumbernya; `Highlight.forLanguage(language, code)`
memberi `<span class="tok-...">` untuk pagar `hex`, `hex ignore` dan
`rescript`, dan teks polos untuk yang lain. Warnanya diberikan
`Stylesheet` lewat `Aurelle.Code.tokens`.

## Tampilan

Semua halaman memakai design system Aurelle (`site/aurelle`, D290):
`src/frame.hex` adalah bingkai setiap halaman (`head` dengan
`/aurelle.css`, header dengan tautan (Learn, Language, Library, Play; D304 (a), D352) dan kotak cari, `main`, footer; Docs serta Design ada di footer), dan
`src/layout.hex` adalah grid dokumentasi di dalamnya (kolom samping, "On
this page", isi sebagai `Aurelle.Prose`). Aturan khusus dokumentasi (grid,
kotak cari dan hasilnya, pager, daftar modul, item) ada di
`src/stylesheet.hex`, ditulis dengan `Html.Css`; tidak ada file CSS yang
ditulis tangan (`public/style.css` dihapus di WEB10). `Layout.sectionOf` menandai satu tautan header menurut alamat halaman: `/learn` Learn; `/overview` dan `/reference` Language; `/std`, `/stdlib` dan `/guides` Library; `/play` Play; halaman lain (`/docs`, `/install`, `/design`) tidak menandai apa pun. Di layar ponsel
header membungkus dan kotak cari mendapat barisnya sendiri.
Halaman bab memakainya sejak DOC8.

## Skrip dan metadata halaman

- `public/page.js` ada di semua halaman: tombol Copy, dan menu samping yang
  menggulir ke halaman yang terbuka.
- `Play.samples` adalah contoh di `/play` (`samples/*.hex`); Share menaruh
  program di `#code=` pada alamat, yang tidak dikirim ke server.
- `Frame.page` menulis deskripsi, `canonical` dan kartu pratinjau
  (`public/card.png`); `/sitemap.xml` memuat semua halaman.
- `Codes` membuang kode keputusan (`(D330)`) dari spec dan doc library saat
  halaman dibuat. Testnya gagal kalau ada bentuk kode yang belum dikenal.
