# Rencana dokumentasi: situs Hex yang dibuat dengan Hex

**Status: disetujui (Damaera, 2026-11-29); syarat di "Kapan selesai"
terpenuhi 2026-12-01 (DOC14, penerimaan). Yang tersisa bukan syarat
selesai: DOC15 (host) ditunda sampai rilis publik bahasa (D251), DOC16
(playground, D215) menunggu keputusan dan bergantung pada host, DOC19
dan DOC20 perbaikan kecil. Gelombang
0 (DOC0, DOC2), 1 (DOC5, DOC7) dan 2 (DOC3, DOC10) selesai hari itu,
gelombang 3 (DOC4, DOC6), 4 (DOC8, DOC13), 5 (DOC9, DOC17) 6 (DOC11,
DOC18) dan 7 (DOC12) pada 2026-11-30, dan gelombang 8 (DOC14) pada
2026-12-01.** Cakupan dan keputusannya dipilih hari itu
juga (D192, D210, D211; DOC1 selesai). Rencana ini terpisah dari
milestone:
ia tidak menambah syarat selesai M6 atau M7, tugasnya berawalan `DOC`
supaya tidak bertabrakan dengan deret `T...`, dan boleh dikerjakan
sejajar dengan milestone yang sedang berjalan. Rencana milestone ada di
`docs/plan-m6.md`.

**Catatan (2026-12-01, D288, WEB5):** paket situs pindah dari
`docs/site` ke `site/web` dan bernama `web` (binary `./web`); spec dibaca
dari `../../docs/spec`. Rencana situs hex.sh selanjutnya ada di
`docs/plan-web.md`. Teks di bawah ini riwayat dan tetap menyebut
`docs/site`.

Gagasannya: dokumentasi Hex dibuat oleh program Hex. Satu paket Hex
membaca spec (Markdown) dan dokumentasi stdlib (doc comment), merendernya
dengan `Html`, dan menulis situs statis lewat `Http.prerender`. Router
yang sama melayaninya saat menulis, dengan `hex dev`.

Sumber:

- `CLAUDE.md` (spec adalah sumber kebenaran; fitur baru lewat keputusan);
- `docs/spec/overview.md`, `reference.md` dan `stdlib.md`: isi referensi
  bahasa, dan reference §1 (doc comment adalah Markdown);
- `lib/core/*.hex` dan `lib/hex/*.hex`: doc comment setiap item `pub`
  (T191, T192, D103, D114);
- `crates/hex-cli/src/doc.rs`: `hex doc`;
- `examples/site/`: contoh situs dari satu router (T205, D123, D164);
- D192 (`Markdown`), D210 (cakupan rencana ini) dan D211
  (`hex doc --json`).

## Titik awal (diperiksa 2026-11-29, dengan `hex` dari working tree)

Jawaban singkat untuk "sudah bisa bikin docs Hex dari Hex?": **kerangkanya
sudah, isinya belum.** Situs statis dengan route bertipe bisa dibuat hari
ini; yang belum ada adalah pembaca Markdown, dan semua isi (spec dan doc
comment) adalah Markdown.

Yang sudah ada:

| Bahan | Bukti |
| --- | --- |
| Situs statis dari satu router | `Http.prerender` (T205) dan `examples/site/`. Program percobaan di luar repo (tiga file, sekitar 60 baris) menulis `index.html`, `spec/overview/index.html` dan `spec/reference/index.html` |
| Tautan antarhalaman yang dicek saat compile | route bertipe (T172): `@deriving(Http.Route)`, `Http.routes` dengan `switch` yang lengkap, dan `Http.href(Routes.Spec({name: "overview"}))` memberi `/spec/overview` |
| Membaca sumber dari disk | `Fs.readText`, `Fs.readDir`, `Fs.copy`, `Fs.mkdir` (T204), `Path` (T155) |
| Menulis sambil melihat hasilnya | `hex dev` me-reload browser (T178, D196) |
| Dokumentasi stdlib | setiap item `pub` punya `/** */`, dan setiap `pub let` punya contoh; 846 contoh dijalankan `hex test -std` (T192, D114), dijaga test `every_pub_item_of_the_library_is_documented` |
| Referensi API sebagai HTML | `hex doc` menulis 61 halaman std ke `target/doc/std/`, dengan signature yang bertautan ke tipenya |
| JSON bertipe | `@deriving(Json)` dan `Json.parse`, untuk membaca keluaran `hex doc --json` |

Yang belum ada, dan di mana ia dikerjakan:

| Celah | Keadaan | Di rencana ini |
| --- | --- | --- |
| Membaca Markdown | tidak ada modul; program percobaan hanya bisa menaruh file spec di dalam `<pre>`. D192 memutuskan modul `Markdown` (pulldown-cmark), dulu "setelah M6" | DOC2–DOC4 (D192, dimajukan D210) |
| `hex doc` menampilkan Markdown mentah | doc comment di-escape ke `<div class="doc">` dengan `white-space: pre-wrap`: backtick, `## Examples` dan pagar kode tampil apa adanya (`doc.rs`, `page_html`) | DOC6 (D211 (e)) |
| Data `hex doc` untuk program | hanya HTML; `Page` dan `DocItem` di `doc.rs` belum punya penulis lain | DOC5 (D211) |
| Sorot sintaks | hanya grammar TextMate untuk editor (`editors/vscode/syntaxes/hex.tmLanguage.json`) | DOC10 (D210 (b)) |
| Pencarian | tidak ada | DOC12 (D210 (c)) |
| Tautan di dalam teks | route bertipe hanya menjaga tautan yang ditulis di kode; tautan dan `#anchor` di dalam Markdown, dan parameter `string` seperti nama bab, tidak dicek | DOC11 |
| File statis saat melayani | `Http.static` dan `Mime` belum selesai (T216, M6). Tidak perlu untuk build statis; untuk `serve`, `examples/site/src/public.hex` memakai route kecil | DOC7 memakai cara `examples/site` sampai T216 |
| Contoh di spec sebagai test | blok `rescript` di spec hanya di-parse (`crates/hex-syntax/tests/corpus.rs`); tidak dicek tipenya dan tidak dijalankan. Contoh doc comment sudah dijalankan | tidak termasuk (lihat akhir) |
| Spec yang bertentangan | overview ("Data layout") menulis `Map` dan `Set` sebagai B-tree; reference §7 dan stdlib §3 tabel hash berurutan sisip (dicatat di `docs/plan-m6.md`, F5b) | DOC13 |

Yang patut diketahui tetapi tidak menghalangi: `Html.toString` sekitar
2,8x Go dan `Array.slice`/`concat` lambat (F5b di `docs/plan-m6.md`);
untuk seratusan halaman statis itu tidak terasa. Dari bug di "Perbaikan
di luar fase" rencana M6 yang bisa mengenai kode situs, B1–B3 selesai,
dan B8 (`for` atas `Map`) serta B9 selesai di working tree tetapi belum
di-commit hari ini. Yang masih terbuka: B10 (`hex fmt` menolak komentar
di dalam `${ }`), dan B4 serta B5 (rantai datar dan literal array yang
sangat panjang memberatkan compiler), yang hanya terasa kalau isi ditulis
sebagai kode `Html` yang besar; rencana ini tidak melakukannya.

## Kapan selesai

Rencana ini selesai kalau:

- **`Markdown`** ada sebagai modul bawaan, dengan spec, doc comment dan
  contohnya (D192);
- **`hex doc --json`** menulis data yang sama dengan halaman HTML-nya
  (D211);
- **situs** adalah satu paket Hex di repo ini, dan satu perintah menulis
  `dist/` dari checkout bersih, berisi:
  - referensi bahasa: setiap bab `##` dari `overview.md`, `reference.md`
    dan `stdlib.md`, dirender dari file itu sendiri, tanpa salinan;
  - referensi stdlib: satu halaman per modul `lib/core` dan `lib/hex`,
    dengan setiap item `pub`, signature-nya, deskripsi dan contohnya;
- kode Hex di halaman **disorot**, setiap tautan di dalam situs **dicek
  saat build** (build gagal dan menyebut halaman serta tujuannya), dan
  situs bisa **dicari**;
- router yang sama melayani situs untuk `hex dev`;
- satu test e2e di repo menjaganya: build dengan kedua backend di macOS
  dan Linux, dan build kedua tidak mengubah satu byte pun.

Host dan deploy tidak termasuk syarat selesai (D210 poin 5); DOC15
menunggu keputusannya.

## Cara kerja

Aturan `CLAUDE.md` berlaku, ditambah:

- **Spec satu salinan.** Situs membaca `docs/spec/*.md` saat build.
  Tidak ada isi spec yang disalin ke kode situs. Kalau halaman tampak
  salah karena spec-nya, yang dibetulkan spec (lewat keputusan kalau
  maknanya berubah), bukan situs.
- **Dogfooding yang jujur.** Situs ditulis dengan apa yang dipakai
  pengguna: `Html`, route bertipe, `Http.prerender`, `Json`, `Fs`. Kalau
  ada yang kurang di bahasa atau stdlib, itu dicatat di
  `docs/decisions.md` dan ditanyakan; tidak ditambal diam-diam di stdlib
  dan tidak diakali di situs tanpa catatan. Bug yang ditemukan dicatat di
  "Perbaikan di luar fase" milestone yang berjalan.
- **Yang menyentuh compiler, runtime atau stdlib** (DOC3–DOC6) mengikuti
  aturan verifikasi milestone: test yang tersentuh selama bekerja,
  `cargo test` penuh sekali sebelum commit, dan untuk DOC3 (runtime)
  `bench/check.sh --stats-only` serta cek Linux arm64 `--quick`.
  `lib/*.hex` tertanam di `hex`, jadi `hex-cli` dibangun ulang sebelum
  mencoba.
- **Yang hanya menyentuh paket situs** (DOC7–DOC12) memakai `hex` yang
  terpasang di `~/.hex/bin` (DOC0), bukan `target/debug/hex`: `hex
  build`, `hex test` (`Http.test`, `Fs.withMemory`) dan `hex dev` di
  paket itu tidak mem-build apa pun dari Rust. Sesi mencocokkan
  `~/.hex/bin/VERSION` dengan commit yang dibutuhkannya lebih dulu.
  Hanya test e2e situs yang lewat `cargo`; `cargo test` penuh cukup
  sekali per tugas.
- **Checkout bersama.** Sesi milestone bekerja di repo yang sama: commit
  hanya path sendiri, dan DOC3 (yang menambah crate dan menyentuh
  `hex-runtime`) tidak dikerjakan bersamaan dengan tugas runtime lain.

## Siapa yang mengerjakan

Diminta Damaera (2026-11-29): rencananya dulu, lalu pengerjaannya di
sesi baru atau subagent dengan model yang lebih murah, bukan semuanya
dengan Fable.

- **Satu tugas, satu sesi baru,** paling banyak dua sekaligus menurut
  gelombang di "Urutan dan ketergantungan" (checkout bersama, dan
  worktree memenuhi disk). Sesi itu memakai model di tabel di bawah,
  menulis catatan hasil di bawah tugasnya, dan commit path-nya sendiri.
- **Subagent** hanya untuk pencarian dan pembacaan di dalam satu sesi
  (model termurah), bukan untuk menulis kode tugas.
- **Model termahal hanya untuk merancang:** rencana ini, keputusan, dan
  tinjauan akhir sebuah tugas dari diff dan catatan hasilnya. Ia tidak
  mengulang pekerjaannya.
- **Hex bahasa baru:** tidak ada model yang pernah melihatnya, dan model
  yang lebih murah lebih sering salah menebak sintaks atau stdlib. Yang
  menahannya: brief menunjuk contoh yang sudah jalan untuk ditiru,
  compiler dan test menjadi gerbang, dan sesi berhenti lalu bertanya
  kalau spec tidak menjawab. Tugas naik satu tingkat model kalau dua kali
  gagal di gerbang yang sama.

| Tugas | Model | Alasan | Yang ditiru |
| --- | --- | --- | --- |
| DOC0 | Sonnet | satu skrip pendek dan satu build | `scripts/linux.sh`, README ("Mulai") |
| DOC2 | Opus | bentuk `Markdown.t` sulit diubah sesudah dipakai | stdlib §6 (`Toml`, `Regex`), D192 |
| DOC3 | Opus | runtime Rust, nilai Hex bersarang dari Rust, risiko terbesar | `Toml` dan `Regex` di `lib/hex` dan `hex-runtime` |
| DOC4 | Sonnet | Hex di atas variant yang sudah ada; gerbangnya contoh CommonMark | `lib/hex/Html.hex` |
| DOC5 | Sonnet | penulis kedua di atas data yang sudah terkumpul | `page_html` di `doc.rs`, test `hex_doc_writes_pages_for_the_package_deps_and_std` |
| DOC6 | Sonnet | kecil, di satu file | `doc.rs` |
| DOC7 | Sonnet | menyalin susunan yang sudah jalan | `examples/site/` dan test e2e-nya |
| DOC8 | Sonnet | sesudah DOC4 dan DOC7 ada | `examples/site/src/pages.hex` |
| DOC9 | Sonnet | sesudah DOC5 ada; bentuk JSON-nya sudah tetap | contoh `@deriving(Json)` di `lib/core/Json.hex` |
| DOC10 | Sonnet | tokenizer kecil dengan test sifat (teks utuh) | reference §1, `hex.tmLanguage.json` |
| DOC11 | Sonnet | menjalani pohon yang sudah ada | `Http.prerender` di `lib/hex/Http.hex` |
| DOC12 | Sonnet | indeks JSON dan satu skrip kecil | DOC9 |
| DOC13 | Opus | menilai pertentangan di spec, bukan menulis kode | `docs/decisions.md` |
| DOC14 | Sonnet | merangkai yang sudah ada | `site_example_builds_and_serves` |

Brief untuk sesi baru cukup pendek, karena tugasnya sudah tertulis di
sini:

```text
Kerjakan DOC<n> dari docs/plan-docs.md, dan hanya itu. Baca dulu
CLAUDE.md, bagian "Cara kerja" rencana itu, tugasnya, keputusan yang
disebutnya di docs/decisions.md, dan file di kolom "Yang ditiru".
Selesai berarti: test yang disebut tugasnya ada dan lolos, cargo test
penuh sekali, cargo fmt dan clippy bersih, catatan hasil ditulis di
bawah tugasnya, kotaknya dicentang, dan path milikmu di-commit dengan
`git commit -- <path>` (sesi lain bekerja di checkout yang sama, dan
commit tanpa path ikut membawa apa pun yang sudah mereka stage). Kalau spec
atau keputusan tidak menjawab sesuatu, catat di docs/decisions.md
(pertanyaan, opsi, usulan) dan berhenti untuk bertanya.
```

## Keputusan

Cakupannya (Damaera, 2026-11-29; lihat `docs/decisions.md`):

| Keputusan | Isi | Tugas |
| --- | --- | --- |
| D210 (1) | Isi situs: referensi bahasa (overview, reference) dan referensi stdlib (stdlib.md dan doc comment). Tanpa panduan dan halaman contoh | DOC8, DOC9 |
| D210 (2), D192 | Sumbernya Markdown yang ada, dirender modul bawaan `Markdown` (pulldown-cmark, CommonMark + GFM, `Markdown.parse` dan `Markdown.toHtml`), yang dimajukan dari "setelah M6" | DOC2–DOC4 |
| D210 (3), D211 | `hex doc --json`, dan situs merender datanya di Hex | DOC5, DOC9 |
| D210 (4) | Situs berbahasa Inggris | semua |
| D210 (5) | Host diputuskan nanti; rencana berhenti di `dist/` | DOC15 |

Rinciannya, dijawab di DOC1 (Damaera, 2026-11-29, semua sesuai usulan):

| Keputusan | Isi | Tugas |
| --- | --- | --- |
| D192 (a) | `Markdown.t` adalah variant terbuka, dibuat dari event pulldown-cmark; konstruktornya ditulis di spec lebih dulu | DOC2, DOC3 |
| D192 (b) | HTML mentah di-escape; lolos hanya dengan `~allowHtml=true` | DOC4 |
| D192 (c) | `Markdown.toHtml` memberi id judul cara GitHub, dan `Markdown.slug` dibuka | DOC4, DOC8 |
| D211 (a)–(d) | `hex doc --json` menulis `target/doc/doc.json` saja; `signature` sebagai teks dengan `links` berupa rentang; `version: 1`, boleh berubah sebelum v0.1; modul yang sama dengan HTML | DOC5 |
| D211 (e) | HTML `hex doc` ikut merender Markdown, di Rust | DOC6 |
| D210 (a) | Paket situs di `docs/site/` | DOC7 |
| D210 (b) | Pewarna sintaks kecil yang ditulis di Hex di paket situs, tanpa JavaScript | DOC10 |
| D210 (c) | `search.json` dari build dan satu skrip kecil di `public/`; halaman indeks untuk yang tanpa JavaScript | DOC12 |
| D210 (d) | Bagian spec yang sementara (reference §14, stdlib §9) tampil apa adanya | DOC8, DOC13 |

D212, bentuk `Markdown.t` yang ditulis DOC2 di stdlib §6, diputuskan
Damaera sesuai usulan (2026-11-29): dua variant `block` dan `inline`
dengan `t = array<block>`, hanya autolink CommonMark, dan tujuan
berbahaya dikosongkan tanpa `~allowHtml`. DOC3 dan DOC4 mengikuti spec
itu.

D225 (`tight`), D243 (rincian `toHtml`) dan D244–D249 (hasil pembacaan
ulang spec, DOC13) diputuskan Damaera pada 2026-11-30, semuanya sesuai
usulan; DOC17 menuliskannya ke spec dan DOC18 mengubah kodenya.

Masih terbuka: D210 (e), host, yang ditunda Damaera sampai DOC15; dan
D215, contoh yang bisa dijalankan pembaca (DOC16), yang diputuskan
bersama host.

## Arsitektur

```text
docs/spec/*.md ──────────────┐
                             ├─ Markdown.parse ─ Markdown.t ─┐
lib/**/*.hex ─ hex doc --json ┘   (doc tiap item)            │
               target/doc/doc.json ─ @deriving(Json) ────────┤
                                                             ▼
                              docs/site/ (paket Hex):  halaman Html.t
                              route bertipe ─ Http.router ─┬─ Http.serve     (hex dev)
                                                           └─ Http.prerender ─ dist/
```

- **`Markdown`** (`lib/hex/Markdown.hex`, runtime Rust di belakangnya,
  seperti `Toml` dan `Regex`): `parse` memberi `Markdown.t`, `toHtml`
  memberi `Html.t`. Situs menjalani `Markdown.t` sendiri untuk tiga hal:
  memecah satu file menjadi halaman per bab, mengganti render blok kode
  dengan pewarnanya, dan mengumpulkan judul serta tautan.
- **`hex doc --json`** memakai pengumpul yang sama dengan penulis HTML di
  `doc.rs`; hanya penulisnya yang baru.
- **Paket situs** (`docs/site/`, D210 (a)), dengan susunan
  `examples/site/`: `routes.hex` (route bertipe), `pages.hex` dan
  `layout.hex` (`Html`), `spec.hex` (membaca dan memecah spec),
  `api.hex` (membaca `doc.json`), `highlight.hex`, `links.hex`,
  `search.hex`, `main.hex` (`Flag`: `serve` atau `--build`), dan
  `public/` untuk CSS dan skrip pencarian.
- **Alamat** (ditetapkan DOC7 sebagai konstruktor `Routes.t`): `/`
  (beranda), `/overview`, `/reference/<bab>`, `/stdlib/<bab>` (prosa
  `stdlib.md`), `/std` (daftar modul) dan `/std/<Modul>` dengan
  `#item`.

## Tugas

### F0. Keputusan

- [x] **DOC1: Rincian yang terbuka dijawab.** D192 (a)–(c), D211
  (a)–(e) dan D210 (a)–(d), sekali tanya dengan usulannya. Tidak ada
  kode. Cek: status ketiga entri di `docs/decisions.md` dan tabel di
  atas diperbarui; tugas yang bentuknya berubah karena jawabannya
  (terutama DOC3 dan DOC4 kalau `Markdown.t` opaque) ditulis ulang di
  sini.

  Catatan hasil (2026-11-29): dua belas pertanyaan, semuanya dijawab
  Damaera sesuai usulan, jadi tidak ada tugas yang ditulis ulang. D192
  dan D211 kini "diputuskan"; di D210 hanya (e), host, yang masih
  ditunda. Tidak ada kode dan tidak ada test yang dijalankan.

- [x] **DOC0: `hex` terpasang di mesin ini** (diminta Damaera,
  2026-11-29, supaya tugas situs tidak mem-build dari Rust terus):
  - `scripts/install.sh` menjalankan `cargo build --release` untuk `hex`
    dan runtime-nya, lalu menyalin `hex` dan `libhex_runtime.a` ke
    `~/.hex/bin/` (folder yang sama dengan `~/.hex/cache` di reference
    §13), lewat nama sementara lalu `mv`, supaya sesi yang sedang memakai
    `hex` tidak mendapat file setengah tersalin;
  - **harus bersih** (pilihan Damaera): skrip menolak kalau `crates/`,
    `lib/`, `Cargo.toml` atau `Cargo.lock` punya perubahan yang belum
    di-commit, dan menyebut file-nya. Commit dan tanggalnya ditulis ke
    `~/.hex/bin/VERSION`, karena `hex --version` hanya berkata
    `hex 0.0.1`;
  - **`~/.hex/bin` di depan PATH** (pilihan Damaera). Skrip tidak
    mengubah shell config: ia mencetak baris `export PATH=...` untuk
    `~/.zshrc`, dan memperingatkan kalau `hex` di PATH bukan yang baru
    dipasang;
  - `README.md` ("Mulai") mendapat tiga baris.

  Yang ditemukan saat memeriksa (2026-11-29):
  - `hex` di PATH sekarang program lain: paket npm kanban yang dipasang
    lewat bun (`~/.bun/bin/hex`), dan `~/.bun/bin` ada di depan
    `~/.local/bin`. Ia tidak dihapus; `~/.hex/bin` menutupinya.
  - Symlink tidak cukup: `hex` mencari `libhex_runtime.a` di samping
    `current_exe()`, yang di macOS adalah letak symlink-nya (dicoba:
    "cannot find `libhex_runtime.a`"). Jadi kedua file disalin.
  - Stdlib tertanam di `hex`, jadi yang terpasang adalah potret satu
    commit. Sesudah tugas yang mengubah `lib/` atau `crates/` dan
    dibutuhkan situs (DOC3–DOC6), skrip dijalankan lagi.
  - Paket `[native]` mencari `hex-ffi` lewat path repo yang tertanam saat
    build, jadi hanya jalan selama repo ini ada di tempatnya.

  Cek, dari folder di luar repo dengan `~/.hex/bin` di depan PATH:
  `hex build` dan `hex build --release` untuk satu program kecil, dan
  `hex build`, `hex test` serta `hex doc` di salinan `examples/site/`;
  skrip menolak pohon yang kotor; `VERSION` cocok dengan `git rev-parse
  HEAD`. Tidak termasuk: installer untuk mesin lain, `hex --version`
  dengan commit (perubahan compiler, diusulkan terpisah), dan Linux.

  Catatan hasil (2026-11-29, sesi Sonnet; commit `5327195`):
  - **Terpasang** di `~/.hex/bin` dari commit `55f0f0c`: pohon bersih
    saat itu, build inkremental 36 detik. `VERSION` berisi `commit <sha>`
    dan `date <UTC>`.
  - **Skrip** seperti di atas, ditambah dua hal: pohon dan HEAD diperiksa
    lagi sesudah build, dan tidak ada yang dipasang kalau berubah selama
    build; dan `HEX_INSTALL_DIR` menimpa tujuan, untuk mencoba skripnya.
    Build-nya `cargo build --release -p hex-cli -p hex-runtime`. Runtime
    disalin sebelum `hex`.
  - **Dicek:** penolakan di klon sekali pakai dengan dua file diubah
    (exit 1, kedua file disebut, tujuan tidak dibuat); dari luar repo
    dengan `~/.hex/bin` di depan PATH: `hex build` dan `hex build
    --release` untuk `examples/m1/hello.hex`, lalu `hex build`, `hex test`
    (4 test) dan `hex doc` di salinan `examples/site/`. Sesi perencana
    mengulang satu build paket kecil dengan `hex` terpasang, dan
    memastikan `crates/`, `lib/` dan `Cargo.*` tidak berubah antara
    `55f0f0c` dan commit DOC2.
  - **Belum:** baris PATH di `~/.zshrc` (milik Damaera; `hex` yang diketik
    masih paket bun sampai itu ditambah, jadi sesi memanggil
    `~/.hex/bin/hex` atau mengatur PATH sendiri). Tidak dicoba: paket
    `[native]`, Linux, dan memasang ulang selagi `hex` dipakai proses
    lain.

### F1. Modul `Markdown` (D192)

- [x] **DOC2: Spec `Markdown`.** Stdlib §6 mendapat `Markdown` (tabel
  modul, dan satu bagian pendek: `parse`, konstruktor `Markdown.t` untuk
  setiap blok dan inline, `toHtml` dengan `~allowHtml`, `slug`, dialek,
  dan id judul), §8 dan `docs/roadmap.md` ("Setelahnya") disesuaikan.
  Tidak ada kode. Cek: test korpus spec tetap lolos.

  Catatan hasil (2026-11-29): stdlib §6 mendapat baris `Markdown`
  (`hex/markdown`) di tabel modul dan bagian "Markdown" sesudah
  "Command-line flags": `Markdown.parse`, tipe `Markdown.t` (dua variant
  `block` dan `inline`, record `item`, `cell`, `align`, dan
  `t = array<block>`), dialek, isi tiap blok dan inline, `toHtml` dengan
  `~allowHtml`, aturan id judul dan `Markdown.slug`. §8 tidak menyebut
  Markdown, jadi tidak diubah. `docs/roadmap.md` ("Setelahnya"): rencana
  docs tidak lagi "draf", dan baris `Markdown` menyebut spec-nya. Bentuk
  `Markdown.t` dicocokkan dengan pulldown-cmark 0.13.6 (versi terbaru di
  docs.rs hari itu): setiap `Event` dan `Tag` dari ekstensi yang dipilih
  D192 punya tempat (`TaskListMarker` menjadi `checked` di item,
  `List(Option<u64>)` menjadi `start`, `Table(Vec<Alignment>)` menjadi
  `align`, `TableHead` menjadi `head`, `FootnoteReference` dan
  `FootnoteDefinition` menjadi simpul sendiri, `Html`/`InlineHtml`
  menjadi `HtmlBlock`/`InlineHtml`); yang di luar D192 (math, metadata,
  definition list, sub/superscript, wikilink, alert `ENABLE_GFM`, heading
  attributes) disebut tidak dibaca. Nama dibandingkan dengan mdast
  (`heading.depth`, `list.start`/`spread`, `listItem.checked`,
  `code.lang`/`meta`, `table.align`, `delete`, `footnoteDefinition`),
  dari ingatan, tidak diambil dari situsnya. Ditemukan: pulldown-cmark
  tidak punya autolink GFM (URL tanpa `< >`); spec menulisnya sebagai
  tidak dibaca dan menanyakannya (D212 (h)). Sepuluh pilihan rancangan
  yang tidak dijawab D192 ditulis di spec sesuai usulan dan ditanyakan
  sebagai D212 di bawah. Test: `cargo test -p hex-syntax --test corpus`
  lolos (2 test). Tidak ada kode.
  Commit `32641b0`. Diperiksa sesi perencana: diff hanya menyentuh
  `docs/spec/stdlib.md` dan `docs/roadmap.md`, dan test korpus lolos
  saat dijalankan ulang.
- [x] **DOC3: `Markdown.parse` dan `Markdown.t`** (sesudah DOC2):
  - crate `pulldown-cmark` di `hex-runtime` (disetujui D192 poin 2),
    dengan ekstensi GFM dari D192 poin 3; program yang tidak memanggil
    `Markdown` tidak membawanya;
  - `lib/hex/Markdown.hex`: `Markdown.t` sebagai variant terbuka (D192
    (a)), dengan konstruktor yang ditulis spec di DOC2, dibuat dari
    event pulldown-cmark;
  - `parse` tidak gagal: setiap teks adalah Markdown yang sah.

  Test: snapshot `Markdown.t` untuk satu dokumen per jenis blok dan
  inline; ketiga file spec di-parse dan jumlah judul, tabel dan blok
  kodenya cocok dengan hitungan `grep`; teks kosong, sangat panjang dan
  bersarang dalam; kedua backend dan cek kebocoran; ukuran binary
  program tanpa `Markdown` tidak berubah; doc comment dan contoh untuk
  setiap item `pub` (test penjaga T192).

  Catatan hasil (2026-11-29): crate `pulldown-cmark` 0.13.6 di
  `hex-runtime` tanpa fitur bawaan (tanpa `html`, `getopts` dan binary-nya;
  hanya `unicase` yang ikut masuk `Cargo.lock`), dengan tabel,
  strikethrough, task list dan footnote (`ENABLE_FOOTNOTES`, gaya GFM).
  `crates/hex-runtime/src/markdown.rs` membaca event-nya dan memberi larik
  `step` datar; `lib/hex/Markdown.hex` berisi tipe `align`, `block`,
  `inline`, `item`, `cell`, `t` persis seperti stdlib §6, `parse` yang
  melipat `step` menjadi pohon dengan tumpukan sendiri, dan `slug`.
  Didaftarkan di `hex-types/src/stdlib.rs` (modul bawaan) dan
  `hex-codegen/src/lower/intrinsics.rs` (`parseRaw`, `slugRaw`). Program
  tanpa `Markdown` sama persis ukurannya (853.624 byte, `--release` dengan
  runtime release). Test: 8 unit test di `markdown.rs`, 5 test e2e
  `markdown_*` (Cranelift dan `HEX_E2E_RELEASE=1`), 3 contoh doc.
  `cargo test` penuh, fmt, clippy, `bench/check.sh --stats-only` (tanpa
  regresi) dan cek Linux arm64 `--quick` lolos; satu test di luar tugas
  ini (`websockets_over_tls`, hanya di putaran release) gagal sekali di
  run penuh dan lolos saat dijalankan ulang sendirian. Commit `6143ea5`.
  - **Cara menyeberang:** datar, seperti `Toml`. Rust berjalan lurus di
    atas event dan memberi larik `step` (24 kasus, lewat `hex-ffi`, tanpa
    `unsafe`); `Markdown.hex` melipatnya menjadi pohon dengan tumpukan di
    larik. Jadi tidak ada rekursi sedalam dokumen: `>` 100.000 kali dan
    daftar 3.000 tingkat terbaca tanpa overflow.
  - **Yang dikerjakan Rust:** teks bersebelahan digabung, teks item
    daftar rapat dibungkus `Paragraph` lagi, `checked`, `mailto:`, `lang`
    dari `info`, `alt` gambar sebagai teks polos, dan id judul.
  - **`Markdown.slug` ikut di sini,** bukan di DOC4, karena id judul
    dihitung saat `parse` (D212 (g)).
  - **Angka:** ketiga file spec dan README cocok dengan penghitung baris
    di test (overview 16 judul, 4 tabel, 4 blok kode; reference 20, 14,
    30; stdlib 18, 10, 17); 2,9 MB di-parse dalam sekitar 0,25 detik
    (build debug); `hello` tanpa `Markdown` tetap 853.624 byte, dan
    program yang memanggil `Markdown.parse` 1.287.944 byte, jadi sekitar
    434 KB hanya di program yang memakainya.
  - **Tidak dites:** kecocokan dengan test spec CommonMark dan GFM (itu
    DOC4, lewat `toHtml`); `slug` terhadap `github-slugger` hanya lewat
    contoh; Linux amd64 (akhir fase).
  - **Satu pertanyaan, D225:** `tight` untuk daftar yang itemnya tanpa
    teks langsung. Tidak mengubah HTML, jadi tidak menahan DOC4.
  - Diperiksa sesi perencana: test `markdown_*` dan unit test runtime
    diulang, lalu `hex` dipasang ulang.
- [x] **DOC4: `Markdown.toHtml`** (sesudah DOC3): `Markdown.t` menjadi
  `Html.t`, ditulis di Hex di atas variant-nya, jadi pengguna bisa
  menulis render sendiri untuk satu jenis blok dan memakai yang bawaan
  untuk sisanya. HTML mentah menurut D192 (b), id judul menurut D192
  (c).

  Test: contoh dari spec CommonMark dan tabel GFM dibandingkan dengan
  `Html.toString(toHtml(parse(x)))` sesudah dinormalkan, dan yang tidak
  cocok didaftar satu per satu dengan alasannya; teks dengan `<script>`
  tetap ter-escape; id judul yang kembar; contoh doc.

  Catatan hasil (2026-11-30, sesi Sonnet; commit `e89dbb4`):
  - **`Markdown.toHtml(doc, ~allowHtml=false)`** di akhir
    `lib/hex/Markdown.hex`, ditulis di Hex, tanpa perubahan runtime,
    `Cargo.*` atau snapshot lain.
  - **Kecocokan:** 691 dari 692 contoh di suite `pulldown-cmark` 0.13.6:
    652 dari 652 CommonMark, tabel GFM 8 dari 9, coretan 3 dari 3, task
    list 2 dari 2, footnote 26 dari 26 (dibandingkan isinya, karena
    bentuk kita cara GitHub, bukan cara pulldown-cmark). Contohnya
    dibaca dari sumber crate di registry cargo lewat `cargo metadata
    --offline`: tidak ada yang diunduh atau disalin ke repo.
  - **Satu ketidakcocokan,** di `crates/hex-cli/tests/markdown_html.mismatches`:
    tabel tanpa baris tidak mendapat `<tbody>` kosong, seperti spec GFM.
    Test gagal untuk ketidakcocokan di luar daftar, dan untuk entri
    daftar yang ternyata cocok.
  - **Normalisasi** sebelum membandingkan ditulis di komentar test, dan
    satu test menjaga agar ia tidak terlalu longgar.
  - **Test lain** di `crates/hex-cli/tests/markdown_html.rs`: HTML mentah
    dan tujuan berbahaya (13 teks, dengan dan tanpa `~allowHtml`), id
    judul kembar, kotak centang, perataan tabel, footnote (urutan, dua
    referensi, yang tidak dirujuk), dokumen buatan tangan, dua snapshot
    dokumen "setiap jenis", dan contoh di spec §6 yang di-compile. Kedua
    backend, dengan cek kebocoran. `cargo test --workspace` lolos.
  - **Contoh di spec §6 tidak bisa di-compile apa adanya:** ia menulis
    `Heading(...)` tanpa `Markdown.`. Dibetulkan sesi perencana dengan
    `open Markdown` di contoh itu.
  - **Tujuh rincian yang tidak dijawab spec** dipilih yang terdekat
    dengan renderer rujukan, dan dicatat sebagai D243.
  - **Tidak dites:** Linux, dokumen besar (waktu `toHtml` untuk 2,9 MB
    belum diukur), dan kedalaman di atas sekitar 1.800 blok bersarang
    (D243 (g)).

### F2. `hex doc --json` (D211)

- [x] **DOC5: `hex doc --json`.** Penulis kedua di
  `crates/hex-cli/src/doc.rs` di atas `pages()`: letak dan isi menurut
  D211 (a)–(d). Overview ("Tools") mendapat satu baris, dan
  `hex help doc` menyebut bentuknya.

  Test: snapshot `doc.json` untuk paket kecil dengan dependency (paket
  yang dipakai test `hex doc` sekarang); JSON-nya dibaca kembali oleh
  program Hex dengan `@deriving(Json)`; jumlah modul dan item sama dengan
  halaman HTML; snapshot HTML yang ada tidak berubah; argumen yang tidak
  dikenal tetap error dengan usage.

  Catatan hasil (2026-11-29, sesi Sonnet; commit `9221bec`):
  - **`hex doc --json`** menulis `target/doc/doc.json` dan tidak menulis
    HTML. Datanya dari `pages()` yang sama dengan HTML. `linkify`
    dipecah: `link_spans` menghitung rentang untuk keduanya. Penulis
    JSON kecil ditulis di `doc.rs` tanpa crate baru, supaya urutan kunci
    tetap seperti D211.
  - **Bentuknya:** `{"version": 1, "package", "modules"}`; tiap modul
    `group`, `module`, `origin`, `hidden`, `doc`, `examples`, `items`;
    tiap item `name`, `kind`, `signature`, `links`, `doc`, `examples`.
    Kunci selalu ada; yang kosong `null` atau `[]`.
  - **Rincian yang tidak dijawab D211** (dipilih sesi itu, tidak
    mengubah bentuk file): `origin` adalah `null` atau `{"kind":
    "builtin" | "core" | "tests", "path"}`; `links` berisi `start`,
    `end`, `group`, `module`, `item`, dengan `start` dan `end` dalam
    **byte**, persis yang dipakai `String.slice` (D344: `option`); `--json` tidak
    membersihkan `target/doc/`, sedangkan `hex doc` biasa menghapus
    `doc.json`.
  - **Untuk DOC9:** kunci `module` dan `end` dibaca di Hex dengan
    `@Json.key("module") moduleName` dan `@Json.key("end") stop`
    (sebagai nama field polos belum dicoba). `doc` tiap item masih
    memuat `## Examples` dari komentarnya; `examples` hanya berisi
    contoh dari file `.test.hex`, dan hanya untuk paket sendiri. Paket
    kecil ditambah std: 65 modul, 1.453 item, 1.427 tautan, sekitar 800
    KB.
  - **Test:** snapshot paket dan dependency utuh, dan satu modul std
    (`Env`); setiap tautan memotong `Modul.item` dari signature-nya dan
    menunjuk item yang ada; jumlah modul dan item sama dengan halaman
    HTML (65 dan 65); program Hex dengan `@deriving(Json)` membaca file
    itu dan angkanya cocok dengan hitungan di Rust; argumen lain tetap
    usage error; snapshot HTML lama tidak berubah. `cargo test
    --workspace`: 1.074 lolos; fmt dan clippy bersih. Sesi perencana
    mengulang kelima test `hex_doc*` dan `docs_site_builds`: lolos.
  - **Tidak dites:** gagal tulis ke `target/doc`, dan signature dengan
    karakter di luar ASCII (tidak ada di stdlib).
  - **`hex` dipasang ulang** sesudahnya (`scripts/install.sh`, commit
    `ee7a088`, 40 detik), dan `hex doc --json` dicoba dengan `hex`
    terpasang di satu paket kecil di luar repo.
- [x] **DOC6: `hex doc` merender Markdown** (D211 (e); sesudah DOC3,
  tidak menahan situs): doc comment di halaman HTML dirender dengan
  `pulldown-cmark` dari Rust, dengan HTML mentah di-escape; contoh di
  bawah `## Examples` menjadi `<pre>`. Menutup syarat T185 bahwa
  `hex doc` "terbaca utuh". Test: snapshot halaman dengan kode sebaris,
  daftar, tabel dan contoh; doc comment berisi `<b>` tetap ter-escape.

  Catatan hasil (2026-11-30, sesi Sonnet; commit `300ec6d`):
  - **Penulis HTML kecil** di `doc.rs` di atas event `pulldown-cmark`
    (tanpa fitur `html`, jadi tanpa crate baru dan tanpa penyatuan fitur
    dengan runtime), dengan dialek yang sama dengan modul `Markdown`.
    `Cargo.lock` hanya bertambah satu baris.
  - **Pilihan:** judul di dalam doc turun dua tingkat (`## Examples`
    menjadi `h4`) dan tanpa `id`; HTML mentah tampil sebagai teks;
    tujuan berbahaya dikosongkan seperti `Markdown.toHtml`; footnote
    ditulis di tempatnya.
  - **Ukuran:** `hello` dengan `--release` 852.680 byte sebelum dan
    sesudah, sama byte demi byte.
  - **Test:** `hex_doc_renders_doc_comments_as_markdown` dengan snapshot,
    dan `hex doc --json` dari paket yang sama tetap Markdown mentah. Tiga
    snapshot HTML lama berubah hanya di `STYLE` dan isi `<div
    class="doc">`. `cargo test --workspace`: 1.105 lolos.
  - **Halaman std sungguhan:** 65 halaman, 1.388 blok doc; pemindaian
    tidak menemukan Markdown mentah yang tersisa, dan `Array.html`
    dilihat di browser (mode terang).
  - **Tidak dikerjakan:** tautan otomatis dari `Modul.item` di dalam teks
    doc (hanya signature yang bertautan), dan mode gelap.

### F3. Kerangka dan isi situs

- [x] **DOC7: Paket situs** (D210 (a); tidak menunggu F1 dan F2):
  - `docs/site/` dengan `hex.toml`, `Routes.t` dengan
    `@deriving(Http.Route)`, layout (navigasi, daftar isi di samping,
    `lang="en"`), `public/style.css`, dan `main` yang memilih `serve`
    atau `--build [--out-dir dist]` lewat `Flag`, seperti
    `examples/site/`;
  - letak spec dan `doc.json` lewat flag, dengan bawaan yang benar kalau
    dijalankan dari `docs/site/`;
  - halaman berisi teks sementara; isi masuk di DOC8 dan DOC9;
  - file `public/` dilayani route kecil seperti `examples/site`, diganti
    `Http.static` saat T216 selesai.

  Test: `Http.test` untuk setiap konstruktor `Routes.t` dan untuk 404;
  build di `Fs.withMemory` dengan snapshot daftar file; test e2e
  `docs_site_builds` di file sendiri, `crates/hex-cli/tests/docs_site.rs`
  (kedua backend).

  Catatan hasil (2026-11-29, sesi Sonnet; commit `f4497e4`):
  - **Paket `docs` di `docs/site/`:** `routes.hex`, `toc.hex`,
    `layout.hex`, `pages.hex`, `app.hex`, `public.hex`, `site.hex`,
    `options.hex` (`@deriving(Flag)`), `sources.hex`, `main.hex`,
    `public/style.css` dan `README.md`. `.gitignore` mendapat
    `/docs/site/docs` dan `/docs/site/dist`.
  - **`Routes.t` seperti usulan:** `Home` (`/`), `Overview`
    (`/overview`), `Reference({chapter})`, `Stdlib({chapter})`,
    `StdIndex` (`/std`) dan `Std({name})`. Alamat tanpa garis miring
    penutup; di disk tetap `overview/index.html`.
  - **Untuk DOC8 dan DOC9:** daftar bab dan modul masih sementara di
    `src/toc.hex`, dan `App.paths()` dibuat darinya; yang tidak ada di
    daftar menjawab 404 di dalam kerangka. `App.routes(sources)` sudah
    menerima `Sources.t` (`specDir`, `docJson`) tetapi belum
    memakainya. Navigasi atas menaut ke bab pertama `Toc` dan panik
    kalau daftarnya kosong. `Layout.page(~title, ~side, children)`:
    daftar isi `###` belum ada, tempatnya di `aside` yang sama.
  - **`public/` satu route per file,** dibaca saat router dibuat, bukan
    `/:name` seperti `examples/site`: route string menang atas route
    bertipe, jadi `/:name` akan menjawab `/overview` dengan 404. File
    yang ditambah saat server jalan baru muncul sesudah restart.
  - **Test:** `hex test` di paket, 9 test (tiap konstruktor, alamat
    `Http.href`, kerangka, 404 dan 405, build di `Fs.withMemory` dengan
    11 file, halaman build sama dengan yang dilayani, route `public/`
    di samping route bertipe, flag); `cargo test -p hex-cli --test
    docs_site` dengan kedua backend, build kedua tanpa perubahan byte.
    Sesi perencana mengulang `hex test` dengan `hex` terpasang (9
    lolos); test e2e-nya diulang sesudah DOC5 selesai.
  - **Tidak dites:** `serve` lewat soket sungguhan, tampilan CSS di
    browser, dan Linux.
  - Tiga temuan tentang bahasa dan stdlib ada di "Temuan dogfooding".
- [x] **DOC8: Halaman referensi bahasa** (sesudah DOC4 dan DOC7; D210
  (d)): `overview.md`, `reference.md` dan `stdlib.md` dibaca saat build
  dan saat dilayani, dipecah menjadi satu halaman per judul `##`, dengan
  daftar isi dari `###`, tautan bab sebelum dan sesudah, dan id judul
  dari D192 (c). Nama bab di alamat dihitung dari judulnya. Tabel boleh
  digulir ke samping di layar sempit.


  Ditambah 2026-11-29: T216 (`Http.static` dan `Mime`) selesai di M6
  (`6bf203a`), jadi di tugas ini `src/public.hex` (satu route per file)
  diganti `Http.static`, dan pewarna dari DOC10 dipasang ke blok kode.
  Test: setiap `##` dari ketiga file punya halaman (dibandingkan dengan
  daftar judul yang dibaca langsung dari file); dua judul yang memberi
  alamat sama adalah error build yang menyebut keduanya; snapshot satu
  bab pendek; file spec yang hilang memberi error yang menyebut path-nya
  dan flag untuk mengubahnya.
  Catatan hasil (2026-11-30, sesi Sonnet; commit `54513a6`):
  - **38 halaman dari spec:** overview 8 bab, reference 14, stdlib 9,
    masing-masing ditambah satu halaman buku (`/overview`, `/reference`,
    `/stdlib`) untuk judul `#`, pengantarnya dan daftar babnya.
  - **`Routes.t` berubah:** `Overview`, `Reference` dan `Stdlib` kini
    halaman buku tanpa parameter; babnya `OverviewChapter({chapter})`,
    `ReferenceChapter({chapter})` dan `StdlibChapter({chapter})`.
    `StdIndex` dan `Std({name})` tidak berubah.
  - **Alamat bab** adalah `Markdown.slug` judulnya (`/reference/8-traits`),
    bukan `Heading.id`: id unik per file, jadi dua `##` kembar tidak akan
    pernah terdeteksi lewat id. Id tetap dipakai untuk `id` di HTML dan
    daftar isi.
  - **`src/spec.hex`:** `Spec.reader(dir)` membaca dan mem-parse di tiap
    request (server: perubahan spec terlihat sesudah reload), dan build
    membaca tiap file sekali lalu berhenti sebelum menulis apa pun kalau
    ada file hilang atau dua judul beralamat sama.
  - **Blok kode** tingkat atas digambar sendiri dengan
    `Highlight.forLanguage`; sisanya lewat `Markdown.toHtml`. Judul turun
    satu tingkat (`##` menjadi `h1`). Blok kode di dalam daftar atau
    kutipan tampil polos; spec tidak punya satu pun.
  - **`Http.static`** menggantikan `src/public.hex`, yang dihapus.
  - **Test:** `hex test` di paket kini 29 test, termasuk setiap `##` dari
    ketiga file sungguhan terhadap pemindai baris, dua file golden, dan
    error-nya. `docs_site_builds` men-snapshot 38 nama bab sungguhan,
    jadi ia gagal kalau sebuah `##` di spec diganti nama: itu disengaja,
    snapshot-nya diperbarui bersama spec.
  - **Diperiksa sesi perencana:** `hex test` (29 lolos) dan `--build`
    (39 file) dengan `hex` terpasang; `/reference/8-traits` dibuka di
    browser dari server sungguhan: navigasi, daftar bab, kode berwarna,
    tabel dan daftar tampil benar (mode gelap, lebar 800).
  - **Untuk DOC9:** `Toc.modules()` dan `Pages.std` masih sementara;
    `Pages.content(blocks)` dan `Pages.codeBlock` bisa dipakai untuk doc
    comment (`## Examples` harus turun tingkat); `Layout.page` menerima
    `~here` dan `~contents`.
  - **Untuk DOC11:** spec tidak punya satu pun tautan Markdown, jadi yang
    dicek hanya `href` buatan situs: route, `#id`, dan `/style.css`
    (file `public/`, bukan route).
  - **Tidak dites:** Linux, dan browser selain panel aplikasi.
- [x] **DOC9: Halaman referensi stdlib** (sesudah DOC4, DOC5 dan DOC7):
  `doc.json` dibaca dengan `@deriving(Json)`; `/std/` mendaftar modul
  dalam dua kelompok (inti, dan bawaan `hex/...` dengan path-nya); tiap
  modul satu halaman dengan dokumen modulnya, lalu setiap item:
  signature bertautan ke tipe yang disebutnya, deskripsi dari Markdown,
  dan contohnya. Nama `Modul.item` di dalam backtick yang ada di
  `doc.json` menjadi tautan, juga di halaman referensi bahasa.

  Test: jumlah halaman modul dan jumlah item sama dengan `doc.json`;
  setiap tautan signature menunjuk id yang ada; `doc.json` dengan
  `version` lain ditolak dengan pesan yang menyarankan `hex doc --json`
  ulang; snapshot satu modul kecil (`Option`).

### F4. Sorot, tautan, pencarian

- [x] **DOC10: Sorot sintaks Hex** (D210 (b); sesudah DOC7):
  `highlight.hex` memecah kode menjadi komentar (termasuk `/* */`
  bersarang), string dan template dengan `${ }`, angka dengan
  akhirannya, kata kunci (reference §1), nama berhuruf besar, dan
  sisanya; keluarannya `<span>` berkelas, warnanya di CSS. Dipakai untuk
  pagar `hex`, `hex ignore` dan `rescript`; bahasa lain tampil polos.

  Test: snapshot token untuk satu contoh yang memuat setiap jenis;
  untuk setiap blok kode di spec dan setiap contoh di `doc.json`,
  gabungan teks tokennya sama persis dengan sumbernya; kode yang tidak
  lengkap (string tidak ditutup) tidak membuat build gagal.

  Catatan hasil (2026-11-29, sesi Sonnet; commit `2f3463b`):
  - **`docs/site/src/highlight.hex`:** `Highlight.tokens(code)` memberi
    `{kind, text}`, `Highlight.toHtml(code)` memberi `<span
    class="tok-...">`, dan `Highlight.forLanguage(language, code)`
    menyorot `hex`, `hex ignore` dan `rescript`, yang lain polos. Tanpa
    `<pre>`: pembungkusnya urusan DOC8 dan DOC9. Belum dipasang ke
    halaman.
  - **Jenis token:** `Comment`, `DocComment`, `StringLit`, `TemplateLit`,
    `Interp` (`${` dan `}`; isinya kode lagi), `CharLit`, `Number`,
    `Keyword` (29 kata reference §1), `UpperName`, dan dua yang tidak
    diminta rencana: `TypeVar` (`'a`, supaya beda dari char) dan
    `Attribute` (`@deriving`). Tipe bawaan tidak diwarnai. Warna sebagai
    variabel CSS, terang dan gelap, kontrasnya dihitung, tidak dilihat.
  - **Test:** `hex test` di paket kini 19 test. Teks utuh untuk 41 blok
    `rescript` di spec (overview 4, reference 23, stdlib 14) dan 1.218
    blok `hex` di doc comment `doc.json`; test gagal kalau tidak ada blok
    atau kalau hampir tidak ada token berwarna. `docs_site_builds`
    sekarang menyalin spec, menjalankan `hex doc --json` lalu `hex test`,
    dan memeriksa bahwa kedua pemeriksaan itu benar-benar jalan.
  - **Akibatnya:** `hex test` di `docs/site/` butuh `hex doc --json`
    lebih dulu, dan gagal dengan pesan yang menyebut path-nya kalau
    belum.
  - **Tidak dites:** warna di browser, dan halaman dengan kode tersorot
    (belum ada).
  Catatan hasil (2026-11-30, sesi Sonnet; commit `640bfeb`):
  - **`/std` dan 63 halaman modul** dari `doc.json`: 1.470 item, 1.481
    tautan signature, dan 645 tautan dari nama di dalam backtick (237 di
    halaman modul, 408 di halaman bahasa). Build kini menulis 100 file
    dalam sekitar 0,15 detik.
  - **`src/api.hex`** membaca `doc.json` dengan `@deriving(Json)`, hanya
    grup `std`; `version` lain atau file hilang menghentikan build dengan
    pesan yang menyebut `hex doc --json`. Server membaca file itu di tiap
    request: 7 ms untuk 856 KB, satu halaman 8 sampai 19 ms.
  - **Akibatnya:** halaman bahasa ikut membutuhkan `doc.json` (untuk
    tautan dari backtick), jadi `hex doc --json` wajib sebelum build.
  - **Id item** adalah namanya. Sebelas modul punya tipe dan nilai
    bernama sama (`Http.router`, `Regex.match`, ...) dan `Html` punya
    tujuh nilai ganda; yang kedua mendapat `nama-2`. Tautan selalu
    menunjuk nama polos, yaitu tipenya.
  - **Tidak ditautkan:** `Ok`, `Error`, `Some` dan `None` yang berdiri
    sendiri (`Error` juga nama modul, tetapi di teks hampir selalu
    konstruktor), isi blok kode, dan judul.
  - **Test:** `hex test` di paket kini 47 test, dengan `doc.json` kecil
    buatan, dua file golden, dan file sungguhan (halaman per modul, id
    per item, teks signature sama dengan file, setiap tautan ke `/std/`
    menunjuk halaman dan id yang ada). `docs_site_builds` men-snapshot 63
    halaman modul.
  - **Diperiksa sesi perencana:** `hex test` (47 lolos), build (100 file)
    dan `docs_site_builds` diulang sesudah spec dibetulkan DOC17;
    `/std` dan `/std/Option` dibuka di browser dari server sungguhan.
  - **Untuk DOC11 dan DOC12:** alamat item `Links.item(modul, nama)`, id
    dari `Pages.itemIds`; `search.json` harus memakai id, bukan nama.
    Setiap halaman modul menaut ke 62 modul lain di kolom samping.
  - **Tidak dites:** Linux, lebar ponsel, mode terang.
- [x] **DOC11: Tautan dicek saat build** (sesudah DOC8 dan DOC9):
  - tautan relatif ke file spec lain di dalam teks spec
    (`[Language reference](reference.md)` di overview, D249 (d)) ditulis
    ulang ke alamat halamannya; sampai itu dibuat, dua tautan di
    `/overview/overview` menunjuk file `.md`;
  - tautan yang ditulis di kode situs selalu lewat `Http.href`;
  - saat build, setiap `href` di dalam situs (dari Markdown, dari
    signature, dari daftar isi) dicocokkan dengan daftar halaman dan id
    yang benar-benar ditulis; yang tidak ada menghentikan build dengan
    pesan yang menyebut halaman asal, teks tautan dan tujuannya;
  - tautan ke luar tidak diambil, hanya didaftar.

  Test: paket uji dengan satu tautan halaman yang salah dan satu
  `#anchor` yang salah, snapshot pesannya; situs sungguhan lolos.
  Catatan hasil (2026-11-30, sesi Sonnet; commit `9b3d24f`):
  - **Situs sungguhan lolos:** 99 halaman, 8.807 tautan di dalam situs
    dicek, 0 ke luar, 0 rusak, 0 id ganda. Build mencetaknya sebagai
    baris kedua sesudah `wrote dist/`.
  - **`src/linkcheck.hex`:** `Site.build` merender semua halaman,
    mengecek setiap `href` dan `src` terhadap halaman yang akan ditulis,
    file `public/` dan `id` di halaman tujuan, dan baru menulis kalau
    semuanya cocok. Yang ditulis adalah teks yang sudah dicek, jadi tidak
    ada render kedua. Semua tautan rusak dilaporkan sekaligus (50
    pertama), dengan halaman asal, teks dan tujuan. Alamat relatif,
    alamat kosong, `about:invalid` dan id ganda juga dihitung rusak.
  - **`src/speclinks.hex`:** tautan `.md` di spec ditulis ulang ke
    alamat halaman, juga `#id` yang judulnya di bab lain dari file yang
    sama; file `.md` lain atau id yang tidak ada adalah error build. Dua
    tautan di `/overview/overview` kini `/reference` dan `/stdlib`.
  - **`Html.t` tidak bisa dijalani dari luar stdlib** (tipe opaque), jadi
    pengecek memindai teks hasil `Html.toString`, yang teratur karena
    semua teks dan nilai di-escape. Situs tidak memakai `Html.raw`.
  - **Waktu build:** 0,14 detik menjadi 0,20 detik.
  - **Test:** `hex test` di paket kini 63 test (pemindai, pengecek, situs
    kecil dengan lima tautan rusak dan file golden pesannya, situs
    sungguhan). `docs_site_builds` memeriksa baris ringkas dan dua build
    yang harus gagal. Sepuluh mutasi dicoba di salinan paket; semuanya
    tertangkap.
  - **Diperiksa sesi perencana:** `hex test` (63 lolos) dan build diulang
    dengan `hex` terpasang; salinan spec dengan satu tautan ke id yang
    tidak ada menghentikan build dengan pesan yang menyebut file, bab,
    teks dan tujuannya, tanpa menulis folder keluaran. Tautan spec dicek
    lebih dulu, jadi tautan halaman yang rusak di spec yang sama baru
    dilaporkan sesudah yang pertama dibetulkan.
  - **Tidak dites:** Linux, dan server dengan spec yang tautannya rusak.
  - **Untuk DOC12 dan DOC14:** `Site.build` kini memberi
    `result<Linkcheck.summary, Error.t>`; test e2e mengharapkan tepat dua
    baris stdout; `404.html` harus ikut dirender dan dicek.
- [x] **DOC12: Pencarian** (D210 (c); sesudah DOC8 dan DOC9): build
  menulis `search.json` dengan `Json` (modul, item, signature, kalimat
  pertama deskripsi, judul bab dengan alamatnya), dan satu skrip di
  `public/` mencarinya di browser. Tanpa JavaScript, `/std/all/`
  mendaftar semua item menurut abjad.

  Test: `search.json` punya satu entri per item `pub` dan per judul;
  setiap alamat di dalamnya lolos pengecekan DOC11; snapshot untuk paket
  uji kecil. Skripnya dicoba dengan tangan di browser, dan itu dicatat
  di catatan hasil.
  Catatan hasil (2026-11-30, sesi Sonnet; commit `1237814`, perbaikan
  sesudah tinjauan `0a00c78`):
  - **Yang dibuat:** `search.hex` (`Search.entries`: satu entri per item
    `pub`, per modul, per bab `##` dan per `###` di dalam bab),
    `Routes.SearchJson` (`/search.json`, ditulis build dan dijawab
    server dari fungsi yang sama), `public/search.js` (JavaScript polos,
    8,9 KB, tanpa dependency), kotak cari di header setiap halaman, dan
    `listing.hex` untuk `/std/all` (1.470 item menurut abjad, per huruf,
    ditaut dari `/std`). Tanpa JavaScript, form kotak cari membuka
    `/std/all?q=...`.
  - **Bentuk `search.json`:** array objek `{kind, name, parent,
    itemKind, signature, summary, url}`; `kind` adalah `item`, `module`,
    `chapter` atau `section`; yang tidak ada ditulis `null`; ringkasan
    dipotong di 160 karakter. 1.584 entri (1.470 item, 63 modul, 31 bab,
    20 section), 374 KB (60 KB dengan gzip). Alamat item memakai id dari
    `Pages.itemIds`: `Http.router` punya `#router` (tipe) dan `#router-2`
    (nilai).
  - **Skrip:** memuat `search.json` saat kotak pertama dipakai; hasil
    ditulis dengan `textContent`; hanya alamat yang berawal `/` yang
    diikuti; panah, Enter, Esc, dan `/` untuk fokus. Tidak ada skrip
    atau handler inline di HTML.
  - **Pengecekan tautan:** `Linkcheck.checkAll(pages, files, extra)`
    mencocokkan setiap alamat `search.json` seperti tautan. Build
    mencetak `100 pages; 11997 links inside the site checked, 0
    outside` (sebelumnya 99 dan 8.810), tetap dua baris.
  - **Test:** 83 di paket (63 sebelumnya), di `searchindex.test.hex`:
    jumlah entri dihitung ulang dari `doc.json` dan spec dengan pemindai
    sendiri, alamat unik, golden untuk paket kecil, dan beberapa mutasi
    dicoba dan tertangkap. `docs_site_builds` memeriksa hal yang sama
    dari file hasil. `cargo test` penuh `--no-fail-fast` lolos di sesi
    itu; run pertamanya berhenti di `package.rs` karena
    `index.crates.io` tidak terjangkau dari sandbox.
  - **Ditemukan saat tinjauan (sesi perencana), dibetulkan di
    `0a00c78`:** kalau `search.json` gagal dimuat, skrip memintanya
    ulang tanpa henti selama isi kotak tidak berubah (dengan `fetch`
    yang dibuat selalu gagal: 6,4 juta panggilan dalam 1,5 detik).
    Sekarang satu ketikan satu permintaan, dan pesan gagalnya langsung
    tampil. Penjaganya hanya test teks atas `search.js`; repo tidak
    punya runner JavaScript, jadi peringkat hasil dan perilaku skrip
    hanya dicoba dengan tangan.
  - **Diperiksa sesi perencana:** kedua diff dibaca; `hex test` (83) dan
    build dengan `hex` terpasang (c37c2e5); setiap alamat `search.json`
    dicocokkan dengan halaman dan `id` di `dist/` oleh skrip terpisah (0
    yang salah); di browser dari server sungguhan: `router` memberi
    kedua `Http.router`, `/std/all` memuat 1.470 item, dan percobaan
    gagal-muat diulang sesudah perbaikan (dua ketikan dua permintaan,
    lalu hasil muncul begitu `fetch` kembali). `docs_site_builds` tidak
    saya ulang; sesi itu menjalankannya sesudah perbaikan.
  - **Bukan selisih:** catatan sesi bahwa `None` tercetak `null`
    bertentangan dengan `Json.hex` keliru. Reference §8: field
    `option<...>` dikirim `null`; hanya field opsional (`x?: t`) yang
    kuncinya dibuang.
  - **Untuk DOC14:** `Api.make` tidak menyaring modul `hidden` (modul
    stdlib yang tertutup modul situs bernama sama), sedangkan
    `Search` menyaringnya, jadi modul seperti itu akan punya halaman
    tanpa entri pencarian. Sekarang tidak ada satu pun. Aturannya
    ditulis di DOC14. Alamat memakai akar (`/search.json`), jadi host di
    sub-path tidak didukung; itu urusan DOC15.
  - **Tidak dites:** Linux, backend LLVM, mode terang, pembaca layar,
    dan browser dengan JavaScript sungguh-sungguh dimatikan.

### F5. Penutup

- [x] **DOC13: Spec dibaca ulang sebelum terbit.** Ketiga file dibaca
  sebagai halaman yang sudah jadi. Setiap pertentangan dicatat sebagai
  keputusan (pertanyaan, opsi, usulan) dan ditanyakan; yang sudah
  diketahui: `Map` dan `Set` di overview ("Data layout", B-tree) lawan
  reference §7 dan stdlib §3 (tabel hash berurutan sisip). Salah ketik
  dan tautan dibetulkan langsung di spec. Cek: daftar temuan di catatan
  hasil, masing-masing dengan nomor keputusan atau commit-nya.
  Catatan hasil (2026-11-30, sesi Opus; commit `32d7f7f`):
  - **28 temuan:** 7 pertentangan, 11 kalimat basi atau berbeda dari
    kode, 6 catatan kerja yang akan tampil ke umum, 3 temuan dogfooding
    yang ditandai untuknya, dan 1 salah ketik. Rujukan silang ("section
    N", "above", "below": 61 kemunculan) semuanya benar.
  - **Dibetulkan langsung:** hanya judul stdlib §3 (`Core modules`).
    Semua yang mengubah makna menjadi enam keputusan, D244–D249, diurutkan
    dari yang paling menyesatkan pembaca.
  - **Yang paling berat:** contoh `Cleanup.test.hex` di stdlib §7 ditolak
    compiler (D245); overview menyebut B-tree, io_uring, benchmark di CI
    dan `#[hex::export]`, yang semuanya berbeda dari kode (D244); dan
    reference §13 menulis perintah yang belum ada: git, workspace,
    `hex update`, `hex fetch` (D246).
  - **Dicek dan bersih:** daftar kata kunci reference §1 sama dengan
    lexer; jumlah kolom setiap tabel; fitur yang dibatalkan tidak disebut
    sebagai fitur; modul di "Modules that come later" memang belum ada.
  - Daftar temuan lengkap dengan nomor baris ada di catatan sesi
    (`doc13.md` di folder catatan bersama); isinya sudah masuk D244–D249.
  - **Belum:** keenam keputusan itu menunggu Damaera, dan perubahan spec
    yang mengikutinya belum ditulis (DOC17).
- [x] **DOC14: Penerimaan.** Satu perintah (`scripts/docs.sh`, dengan
  `hex` dari PATH atau dari `HEX`: `hex doc --json` di paket situs,
  `hex build`, lalu `--build`) menulis `dist/` dari checkout bersih. Build
  juga menulis `404.html` dari halaman "Not found" situs, dengan `Fs`
  sendiri (D213 (a)). Sejak 2026-11-30 `Http.notFound` ada di M6 (D239,
  `470d220`); kalau `Http.prerender` di sana bisa menulis jawaban itu,
  DOC14 memakainya sebagai ganti `Fs`. Test e2e: kedua backend di macOS dan
  Linux; snapshot daftar file; build kedua tidak mengubah satu byte pun;
  isi tiap file sama dengan jawaban server untuk alamatnya. `README.md`
  paket situs, satu baris di `README.md` repo, dan `docs/roadmap.md`
  diperbarui.
  - Dari DOC12: situs ini adalah referensi stdlib, jadi tidak boleh ada
    modul stdlib yang `hidden` di `doc.json` (tertutup modul situs
    bernama sama). Build berhenti dengan pesan yang menyebut modulnya
    kalau ada, dan saringan `hidden` di `Search` dihapus, supaya
    halaman dan pencarian tidak bisa berbeda. `404.html` memakai layout
    yang sama, jadi kotak cari dan `search.js` ikut dicek di sana.
  Catatan hasil (2026-12-01, sesi Sonnet; commit `021a9d6`):
  - **`scripts/docs.sh [folder]`:** memakai `hex` dari `HEX` atau PATH
    dan menolak yang bukan toolchain Hex (paket npm bernama sama ditolak
    dengan pesan). Di `docs/site/` ia menjalankan `hex doc --json`, `hex
    build`, lalu `./docs --build`; tidak mem-build apa pun dari Rust.
    Folder bawaan `docs/site/dist` (sudah di `.gitignore`). Folder
    keluaran dikosongkan dulu, tetapi hanya kalau kosong, belum ada,
    atau berisi situs yang ditulisnya sendiri; folder lain dan folder
    yang memuat checkout ditolak. Sekitar 2 detik.
  - **404:** `Http.notFound` di router situs menjawab alamat yang tidak
    ada dengan halaman "Not found" ber-layout (status 404), dan build
    menulisnya ke `404.html` lewat `Http.prerender(...,
    ~notFound="404.html")`, sesudah tautannya dicek bersama halaman
    lain. Ini menggantikan cara `Fs` di D213 (a).
  - **Modul `hidden`:** `Api.parse` menolak `doc.json` yang menandai
    modul stdlib `hidden`, dengan pesan yang menyebut modulnya; karena
    di `Api.parse`, server pun menolak, bukan hanya build. Saringan di
    `Search` dihapus.
  - **Hasil build:** `101 pages; 12005 links inside the site checked, 0
    outside`; `dist/` berisi 104 file, 2,5 MB (101 halaman,
    `search.json`, `search.js`, `style.css`).
  - **Test e2e `docs_site_builds`,** tambahan: server sungguhan di port
    bebas menjawab setiap file hasil build dengan byte dan
    `content-type` yang sama, enam alamat yang tidak ada dijawab 404
    dengan isi `404.html`, dan `doc.json` dengan modul `hidden`
    menghentikan build tanpa menulis apa pun. Yang sudah ada tetap:
    snapshot daftar file, build kedua tidak mengubah satu byte, kedua
    backend menulis file yang sama.
  - **Dites sesi itu:** `hex test` (84); `docs_site` di macOS dengan
    Cranelift saja dan dengan LLVM, dan di Linux arm64 (Docker, kedua
    backend); `cargo test --no-fail-fast` penuh 1.114 lolos; fmt dan
    clippy bersih; halaman 404 dan kotak carinya di browser.
  - **Diperiksa sesi perencana:** diff dan skrip dibaca;
    `scripts/docs.sh` dua kali ke dua folder dengan `hex` terpasang
    (c37c2e5), `diff -r` kosong; tiga penolakan skrip dicoba (PATH yang
    hanya memuat paket npm, folder `.`, folder `docs`); `hex test` (84);
    `docs_site_builds` di macOS dengan kedua backend, diulang karena
    sesi itu memformat ulang test-nya sesudah run macOS terakhirnya;
    server sungguhan ditanya dengan `curl`: empat alamat yang tidak ada
    memberi 404 dengan isi yang sama byte demi byte dengan `404.html`,
    dan `/std/Http` serta `/search.json` sama dengan file di `dist/`;
    `hex dev -- --port` di `docs/site/` melayani situs yang sama (syarat
    kelima di "Kapan selesai", yang belum pernah dicatat dicoba).
  - **Tidak dites:** Linux x86-64; `scripts/docs.sh` sendiri di Linux
    (hanya test e2e yang jalan di sana); `404.html` dari host statis
    sungguhan; browser dengan JavaScript dimatikan, mode terang, ponsel.
    "Checkout bersih" dicoba dengan salinan `docs/` dan `scripts/` tanpa
    hasil build, bukan `git clone`.
  - **Perlu diketahui:** kalau build gagal (tautan rusak), `dist/` lama
    sudah dihapus dan tidak ada situs yang tersisa; itu disengaja supaya
    situs basi tidak terlihat seperti hasil build. `hex dev` menyisipkan
    skrip reload inline ke halaman; itu hanya ada saat `hex dev`, bukan
    di `dist/`.
  - **Untuk DOC15 (host):** `dist/` statis murni; host harus menyajikan
    `index.html` untuk alamat folder dan `404.html` dengan status 404.
    Semua alamat dari akar, jadi sub-path (`user.github.io/hex/`) tidak
    jalan tanpa pekerjaan baru. `search.json` 374 KB (60 KB gzip), jadi
    host sebaiknya mengompres. CI perlu `hex` terpasang
    (`scripts/install.sh` butuh Rust dan LLVM 19), lalu
    `scripts/docs.sh`.
- [ ] **DOC15: Host dan deploy** (D210 (e), D251; ditunda sampai rilis
  publik bahasa). Dikerjakan sebagai REL17 di `docs/plan-release.md`
  (draf, D315), yang juga bertanya apakah deploy pindah ke CI.
  Diputuskan Damaera 2026-12-01: situs belum di-host dan tidak
  diunggah sebelum rilis; saat rilis alamatnya `hex.sh`, dan
  deploy-nya satu skrip dari mesin ini (`scripts/docs.sh`, lalu unggah).
  Yang dikerjakan saat itu:
  - memilih vendor host statis dengan mencoba `dist/` sungguhan di sana:
    alamat tanpa `/` di akhir (redirect atau tidak), `404.html` dengan
    status 404, kompresi `search.json`; ditanyakan dulu, bersama
    `hex.sh` sendiri atau `docs.hex.sh`;
  - `scripts/docs-deploy.sh`: memanggil `scripts/docs.sh`, lalu
    mengunggah; menolak kalau checkout kotor, seperti
    `scripts/install.sh`;
  - akun, login dan DNS dilakukan Damaera;
  - satu cek sesudah unggah: beberapa alamat diminta dari host dan
    dibandingkan dengan `dist/` (halaman, `search.json`, alamat yang
    tidak ada).
  Catatan untuk host dari DOC14 ada di catatan hasilnya di atas.

- [x] **DOC17: Spec dibetulkan menurut D244–D249, D225 dan D243**
  (diputuskan Damaera 2026-11-30, semuanya sesuai usulan; sebelum
  DOC14): perubahan teks di ketiga file spec dan `docs/spec/README.md`,
  satu commit per keputusan, dengan test korpus, dan snapshot serta file
  golden `docs/site/` kalau sebuah judul `##` atau bab yang di-snapshot
  berubah. Yang butuh kode bukan bagian tugas ini: B12 (pesan error
  `{name}`), B13 (`hex test` menangkap keluaran) dan B14 (`logger`
  membaca id) ada di "Perbaikan di luar fase" rencana M6, dan DOC18 di
  bawah.
  Catatan hasil (2026-11-30, sesi Opus; sepuluh commit, hanya
  `docs/spec/` dan satu snapshot):
  - **Per keputusan:** D244 `5c74d2b`, D246 `4c2ea58`, D247 `d6eea09`,
    D248 `f96582e`, D245 `09423bb` dan `f9e9ca8`, D249 `909a90d` dan
    `b086e08`, D225 `293edba`, D243 `5c01884`. Test korpus lolos sebelum
    tiap commit.
  - **Penanda `(not built yet)`** di 18 tempat, cari dengan `grep -n "not
    built yet" docs/spec/*.md`. Yang menghapusnya: T187–T190 (git,
    workspace, `hex update`, `hex fetch`, `hex cache clean`), T230 (array
    record datar), B13 (keluaran `hex test`), B14 (`logger` membaca id).
    Tiga penanda belum punya tugas: laporan siklus `Shared` di debug
    build, sifat closure di `hex doc`, dan log JSON.
  - **Satu nama untuk atribut native:** `#[export]` dengan `use
    hex_ffi::export`, karena generator binding hanya mengenali bentuk
    itu.
  - **D245 (a) dikoreksi di tengah jalan:** sesi ini menemukan bahwa
    compiler menerima nama modul sendiri di file test (T77), jadi
    premis keputusannya keliru. Sesi perencana mencobanya, Damaera
    memilih spec mengikuti compiler, dan `f9e9ca8` menulisnya.
  - **Dua judul bab diganti** (`b086e08`, atas jawaban Damaera):
    "Open questions" dan "14. Design choices"; snapshot `docs_site`
    ikut. Judul `##` lain tidak berubah.
  - **Tautan relatif** ditulis di overview (`reference.md`, `stdlib.md`);
    DOC11 menulis ulangnya ke alamat halaman.
  - **Kecelakaan yang dibetulkan sendiri:** commit pertama D246 ikut
    membawa penghapusan `docs/site/src/toc.hex` yang sudah di-stage sesi
    DOC9; commit itu di-amend tanpa file tersebut. Sejak itu brief
    meminta `git commit -- <path>`.
  - **Temuan baru, belum ditindak:** "run before every commit" untuk
    suite benchmark lebih longgar dari praktik (stats-only per tugas,
    penuh di akhir fase); sisa kata "persistent maps" di tabel performa
    overview; D92 masih di `docs/decisions.md`, belum diarsipkan.
  - Diperiksa sesi perencana: diff kedua commit lanjutan dibaca, aturan
    file test dan file biasa dicoba dengan `hex` terpasang, dan
    `hex test` serta build situs lolos dengan spec baru.

- [x] **DOC18: Tujuan berbahaya menjadi `about:invalid`** (D243 (f);
  kecil, sesudah DOC17 menulis kalimatnya): `Markdown.toHtml` dan penulis
  HTML `hex doc` memakai kebijakan yang sama dengan `Attr.href`, sebagai
  ganti `href` kosong. Test `markdown_html` dan `hex_doc*` disesuaikan,
  lalu `scripts/install.sh`.
  - Selesai 2026-11-30 (c37c2e5; sesi Sonnet). `destination` di
    `lib/hex/Markdown.hex` dan `safe_url` di `crates/hex-cli/src/doc.rs`
    mengembalikan `about:invalid`; dengan `~allowHtml=true` tujuan tetap
    lolos apa adanya. Doc comment dan contoh `toHtml` ikut, test-nya
    berganti nama (`..._invalidates_dangerous_urls`), dan satu baris
    snapshot `hex_doc_renders_doc_comments_as_markdown` berubah. Suite
    CommonMark/GFM tetap 691 dari 692. `cargo test` penuh 1114 lolos
    (sesi itu), fmt dan clippy bersih.
  - Ditemukan: hasilnya sekarang sama, tetapi daftar skemanya tidak.
    `Attr.safeUrl` hanya menolak `javascript:` dan `vbscript:`;
    `toHtml` dan `hex doc` juga menolak `file:` dan `data:` selain empat
    jenis gambar. Jadi kalimat stdlib §6 "as `Attr.href` does" benar
    untuk nilainya saja. Ditanyakan sebagai D250; diputuskan (A),
    tetap berbeda dengan sengaja (Damaera, 2026-11-30), dan stdlib §5
    dan §6 ditulis sesi perencana hari itu.
  - Ditemukan saat memeriksa (sesi perencana): `Attr.safeUrl` bisa
    dilewati. `Attr.href("\u{1}javascript:alert(1)")` ditulis apa
    adanya, sedangkan browser membuang karakter kontrol dan spasi di
    depan alamat (parser URL WHATWG; dicoba dengan `new URL` di Node:
    `javascript:`). `toHtml` tidak kena, karena membuang semua karakter
    sampai spasi sebelum membandingkan. Dicatat sebagai B15 di rencana
    M6.
  - Diperiksa sesi perencana: diff dibaca; `markdown_html` (9) dan
    `e2e hex_doc` (6) dijalankan ulang; `hex` dipasang ulang dari
    c37c2e5; di `docs/site/` `hex doc --json`, `hex test` (63) dan build
    lolos dengan `hex` baru (99 halaman, 8.808 tautan; satu lebih banyak
    karena doc `toHtml` kini menyebut `Attr.href`); tujuh alamat dicoba
    lewat `Attr.href` dan `Markdown.toHtml` dengan program kecil.

- [ ] **DOC19: Id unik untuk item bernama sama di `hex doc`** (temuan
  DOC9; kecil): `doc.rs` menghitung id tiap item sekali (nama polos
  untuk tipe, `nama-2` untuk yang kedua) dan memakainya di HTML;
  `doc.json` mendapat field `id`, supaya situs tidak menghitungnya
  sendiri. Mengubah bentuk `doc.json` (D211 (b)), jadi `version` naik
  atau field-nya opsional: ditanyakan dulu.
- [ ] **DOC20: Dokumen modul untuk setiap modul stdlib** (pindah ke
  `docs/plan-learn.md` sebagai LRN13, D307, 2026-12-02; temuan DOC9):
  61 dari 63 modul tidak punya `/*** */`; komentar `//` di kepala file
  sudah berisi penjelasannya dan tinggal dijadikan dokumen modul. Menyentuh
  setiap file `lib/`, jadi dikerjakan saat sesi M6 tidak sedang mengubah
  `lib/`, dan test penjaga T192 diperluas supaya modul wajib punya
  dokumen.

### F6. Sesudah penerimaan: contoh yang bisa dijalankan (D215, terbuka)

Bukan syarat selesai rencana ini. Diminta Damaera (2026-11-29): Rust dan
Go punya contoh yang bisa dijalankan dari dokumentasinya, lewat server
playground.

- [ ] **DOC16: Playground** (tidak dulu, D313, 2026-12-02: LRN4 batal;
  semula diganti D306 dan `docs/plan-learn.md`, LRN4
  dan sesudah T311, 2026-12-02; D215; sesudah DOC14, dan bersama DOC15
  karena bergantung pada host): keputusan dulu (tanda saja, server
  ber-sandbox, atau tidak), lalu tugasnya ditulis di sini. Kalau server:
  endpoint di Hex yang mem-build dan menjalankan contoh di dalam
  sandbox, tombol "Run" di tiap contoh, dan batas waktu, memori serta
  jaringan dengan test-nya.

## Temuan dogfooding

Yang ditemukan tentang bahasa, stdlib dan alat saat membuat situs. Tiap
temuan dicatat di tempat yang mengurusnya; di sini hanya daftarnya.

| Dari | Temuan | Dicatat di |
| --- | --- | --- |
| DOC0 | `hex --version` hanya `hex 0.0.1`, tanpa commit; `hex` yang di-symlink tidak menemukan runtime-nya | DOC0 (diakali dengan `VERSION` dan salinan); belum diusulkan sebagai perubahan |
| DOC2 | pulldown-cmark tidak punya autolink GFM | D212 (h), diputuskan |
| DOC7 | record satu field tidak bisa ditulis singkat: `{name, age}` adalah record, tetapi `{name}` adalah blok, dan pesannya ("expected `Std`, found `string`") tidak menyarankan `{name: name}`; spec tidak menyebut field singkat sama sekali | B12 di `docs/plan-m6.md` ("Perbaikan di luar fase"); D248 |
| DOC7 | tidak ada halaman 404 sendiri: router menjawab teks `not found`, dan `Http.prerender` hanya menulis jawaban 200, jadi tidak bisa menulis `404.html` | D213 (diputuskan): situs menulis `404.html` sendiri di DOC14; `Http.notFound` untuk M6, catatan di T217 |
| DOC3 | pulldown-cmark tidak memberi tanda daftar rapat, jadi `tight` dihitung dari ada tidaknya paragraf di item | D225 (diputuskan: dibiarkan) |
| DOC3 | `hex-ffi` tidak menyeberangkan `bool`, dan `open` tidak bisa menjadi nama field (kata kunci; pesannya jelas) | catatan DOC3; tidak perlu tindakan |
| DOC4 | konstruktor modul lain tidak terlihat tanpa `open` atau awalan, juga saat tipe yang di-`switch` sudah diketahui (contoh di stdlib §6 gagal karenanya) | contoh di spec dibetulkan; sama dengan `Routes.Home` di DOC7; tidak diusulkan sebagai perubahan |
| DOC4 | `Attr.href` mengubah `javascript:` menjadi `about:invalid`, sedangkan stdlib §6 meminta `href` kosong di `Markdown.toHtml`: dua kebijakan untuk hal yang sama | D243 (f) |
| DOC4 | `toHtml` merekursi per blok bersarang: sekitar 1.800 tingkat jalan, 2.000 berakhir dengan panic stack overflow yang bersih | D243 (g) |
| DOC8 | closure yang ditulis langsung sebagai argumen boleh mengubah `let mut` di luarnya | sesuai reference §5 (fungsi yang tidak menyimpan closure-nya); bukan celah |
| DOC8 | template string tidak boleh melintasi baris, dan tidak ada `+` untuk string; pesannya jelas | di sini; tidak perlu tindakan |
| DOC11 | `Html.t` opaque dan tidak punya cara membacanya dari luar stdlib, jadi alat di atas `Html` (pengecek tautan, test struktur) harus merender lalu memindai teks | di sini; diusulkan ke M6 sebagai fungsi baca (`Html.links` atau penjalan pohon); kini D324 (terbuka), draf M7, T445 |
| DOC11 | test sebuah modul yang dipakai `Site` tidak bisa memanggil `Site`, karena file test adalah modul yang sama (siklus); jalan keluarnya modul test tanpa file sumber | di sini; sesuai D245 (a), tidak perlu tindakan |
| DOC9 | hanya `Option` dan `Result` yang punya dokumen modul `/*** */`; 61 modul lain memakai `//` di kepala file, jadi `/std` hampir tanpa deskripsi modul | DOC20 |
| DOC9 | satu nama untuk dua item (tipe dan nilai) memberi `id` ganda di halaman HTML `hex doc`, dan `doc.json` tidak membedakannya | DOC19 |
| DOC9 | file test bernama `time.test.hex` adalah modul `Time` paket itu, jadi `Time.now()` di dalamnya ditolak dengan "cannot find value `now`", tanpa menyebut sebabnya | di sini; pesan error diusulkan ke M6 bersama B12 |
| DOC10 | file `.test.hex` adalah modul yang sama dengan file yang dites, sedangkan contoh di doc comment ditulis seperti dari luar. Catatan DOC10 bahwa `Highlight.tokens` ditolak di file test ternyata keliru: yang ditolak hanya `open Highlight` (dicoba sesi perencana, 2026-11-30) | D245 (a), dikoreksi |
| DOC10 | pembantu yang mengubah `let mut` di luar dirinya tidak bisa menjadi closure bernama (reference §5), jadi tokenizer ditulis sebagai fungsi murni; sesuai spec, ongkosnya terasa | di sini; tidak perlu tindakan |
| DOC10 | `hex test` mencetak `Console.log` dari test yang lolos, tanpa `-v`, padahal `hex help test` berkata hanya kegagalan yang dicetak | D245 (b) |
| DOC7 | route string `/:name` menang atas route bertipe, jadi cara `examples/site/src/public.hex` tidak bisa dipakai di samping route bertipe | catatan di T216 (`Http.static`), `docs/plan-m6.md` |
| DOC12 | `array<t>` tidak bisa langsung menjadi JSON walau `t` punya `@deriving(Json)`: ditulis `Json.array(xs, tToJson)`; dan konstruktor `Json.t` privat, jadi test membaca array dengan membungkusnya dalam objek | catatan DOC12; kini D323 (terbuka), draf M7, T444 |
| DOC12 | repo tidak punya cara menjalankan test JavaScript, jadi `search.js` hanya dijaga test teks dan dicoba dengan tangan (bug muat-ulang lolos sampai tinjauan) | di sini; tidak diusulkan (satu skrip) |
| DOC18 | `Attr.href` dan `Markdown.toHtml` menolak daftar skema yang berbeda (`file:` dan `data:` lolos di `Attr`) | D250 (diputuskan: tetap berbeda; spec menyebut keduanya) |
| DOC18 | `Attr.safeUrl` bisa dilewati dengan karakter kontrol di depan alamat: `"\u{1}javascript:..."` ditulis apa adanya, dan browser membacanya sebagai `javascript:` | B15, `docs/plan-m6.md` |

## Urutan dan ketergantungan

- **DOC1 selesai,** jadi tidak ada tugas yang masih menunggu keputusan
  selain DOC15.
- **DOC0 dulu,** sebelum tugas yang menyentuh paket situs (DOC7–DOC12
  dan DOC14).
- **DOC7 boleh langsung sesudah DOC0,** sejajar dengan F1 dan F2: semua
  yang dipakainya sudah ada (T172, T178, T204, T205).
- **F1 berurutan:** DOC2, DOC3, DOC4. DOC3 menambah crate dan menyentuh
  `hex-runtime` serta `Cargo.lock`, jadi tidak bersamaan dengan tugas
  runtime milestone.
- **DOC5 tidak bergantung pada F1.** DOC6 menunggu DOC3 (crate-nya), dan
  tidak ditunggu siapa pun.
- **DOC8** menunggu DOC4 dan DOC7; **DOC9** menunggu DOC4, DOC5 dan
  DOC7. Keduanya menyentuh layout yang sama, jadi satu per satu.
- **F4** sesudah isi ada: DOC10 bisa mulai sesudah DOC7 dan dipasang
  sesudah DOC8; DOC11 dan DOC12 sesudah DOC8 dan DOC9.
- **Yang bisa sejajar** (ditanyakan Damaera, 2026-11-29). Menurut
  ketergantungan ada tiga jalur di awal: `Markdown` (DOC2, DOC3, DOC4),
  `hex doc` (DOC5, lalu DOC6) dan paket situs (DOC7). Yang membatasi
  bukan ketergantungan, melainkan checkout: sesi M6 sudah menulis di
  sini, `cargo` mengunci `target/`, `lib/` tertanam di `hex` (file yang
  setengah jadi menggagalkan test sesi lain), dan worktree paling banyak
  satu karena disk. Jadi paling banyak **dua sesi DOC sekaligus,** dan
  hanya kalau path-nya tidak beririsan:

  | Gelombang | Sejajar | Catatan |
  | --- | --- | --- |
  | 0 | DOC0 dan DOC2 | DOC2 hanya menyentuh spec, tanpa build |
  | 1 | DOC5 dan DOC7 | `hex-cli` lawan `docs/site/`; DOC7 memakai `hex` terpasang |
  | 2 | DOC3 dan DOC10 | DOC3 menambah crate (`Cargo.lock`, `hex-runtime`, `lib/`); DOC10 hanya `highlight.hex` dan test-nya, dengan `hex` terpasang |
  | 3 | DOC4 dan DOC6 | `lib/hex/Markdown.hex` lawan `doc.rs`; sesudahnya `scripts/install.sh` lagi |
  | 4 | DOC8 dan DOC13 | DOC13 hanya membaca dan menyentuh spec |
  | 5 | DOC9 dan DOC17 | DOC9 menyentuh layout yang sama dengan DOC8; DOC17 hanya menyentuh `docs/spec/`, lalu DOC18 |
  | 6 | DOC11 dan DOC18 | DOC12 memakai pengecekan DOC11; DOC18 kecil, di `lib/` dan `hex-cli`, lalu `scripts/install.sh` |
  | 7 | DOC12 | hanya paket situs dan test e2e-nya |
  | 8 | DOC14 | paket situs, `scripts/docs.sh`, test e2e, README dan roadmap |

  Dengan `hex` terpasang (DOC0), sesi yang hanya menyentuh paket situs
  tidak terkena `lib/` yang sedang diubah sesi lain: ia memakai potret
  commit terakhir yang dipasang, dan hanya test e2e-nya yang lewat
  `cargo`.

  Supaya gelombang 1 dan 2 tidak bertemu di satu file, test e2e situs
  (DOC7, DOC14) ditulis di file sendiri,
  `crates/hex-cli/tests/docs_site.rs`, bukan di `e2e.rs` yang juga
  disentuh DOC5 dan sesi M6. Catatan hasil ditulis dengan alat Edit di
  bawah tugas masing-masing. Kalau dua sesi berjalan sekaligus, mereka
  tidak menyunting `docs/plan-docs.md` dan `docs/decisions.md`: catatan
  hasil dan usulan keputusan ditulis ke folder catatan bersama, dan sesi
  perencana memindahkannya.
- **Dari M6:** tidak ada tugas M6 yang ditunggu. T216 (`Http.static`)
  menggantikan route `public/` kalau sudah selesai. T185 (dokumentasi di
  penutup M6) terbantu DOC6.
- **Risiko terbesar** ada di DOC3: memetakan event pulldown-cmark ke
  nilai Hex bersarang, dan bentuk `Markdown.t` yang nanti sulit diubah.
  Sesudah itu DOC4, yang kecocokannya dengan CommonMark bergantung pada
  render yang ditulis sendiri.

## Tidak termasuk

- **Panduan, tutorial dan halaman contoh** (tidak dipilih di D210 poin
  1). Kalau nanti diinginkan: tulisannya Markdown di `docs/`, dan
  alurnya sama dengan DOC8.
- **Terjemahan Indonesia** (D210 poin 4).
- **Host, domain dan deploy** sampai D210 (e) dijawab.
- **Dokumentasi berversi** dan blog. Playground bukan syarat selesai;
  ia dicatat sebagai D215 dan DOC16, sesudah penerimaan.
- **Dokumentasi paket pihak ketiga** di situs ini; `hex doc` tetap
  jalannya, dan DOC6 memperbaikinya.
- **Mengecek tipe atau menjalankan blok kode di spec.** Sekarang hanya
  di-parse (`corpus.rs`). Ini celah yang nyata untuk halaman referensi
  bahasa, tetapi menyentuh cara spec ditulis (blok yang sengaja tidak
  lengkap), jadi butuh keputusan sendiri.
- **Mengubah isi spec** di luar DOC13.
- **`Http.static` dan `Mime`** (T216, M6) dan perbaikan performa
  `Html.toString` (F5b, M6): tetap di rencana M6.
