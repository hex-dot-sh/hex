# Keputusan dan pertanyaan

Dicatat saat membangun compiler. File ini hanya berisi keputusan yang
masih terbuka, atau sudah diputuskan tetapi belum selesai dibuat. Format
setiap entri:

## [tanggal] Judul singkat
- **Konteks:** bagian spec mana, dan apa yang ambigu
- **Opsi:** A, B, ...
- **Usulan:** opsi yang disarankan dan alasannya
- **Status:** terbuka / diputuskan (oleh siapa)

Entri baru ditambahkan di akhir file ini, dengan nomor berikutnya. Setelah
semua tugas yang memakai suatu keputusan selesai, entrinya dipindah apa
adanya ke arsip milestone-nya di `docs/decisions/`, menurut nomor:

| Arsip | Nomor |
| --- | --- |
| `docs/decisions/m1.md` | D1–D37 |
| `docs/decisions/m2.md` | D38–D59 |
| `docs/decisions/m3.md` | D60–D69 |
| `docs/decisions/m4.md` | D70–D82 |
| `docs/decisions/m5.md` | D83–D310 |
| `docs/decisions/m7.md` | D311 dan seterusnya |

Nomor tidak pernah berubah, jadi rujukan seperti "D47" tetap berlaku;
cari nomornya di file ini dulu, lalu di arsip.

Masih di sini (2026-11-14):

| Keputusan | Status | Yang belum |
| --- | --- | --- |
| D86 | diputuskan | T134–T135 |
| D87 | diputuskan | T133 |
| D88 | diputuskan | T141 (Windows ditunda, D113) |
| D89 | diputuskan | T145 |
| D91 | diputuskan | T138 |
| D92 | diputuskan | T153 (`Date`) |
| D95 | diputuskan | T131–T135 (`Sql`) |
| D98 | diputuskan | T193 selesai (`Channel.receive`); diarsip bersama D169 |
| D99 | diputuskan | T193 selesai (`Channel.trySend`); diarsip bersama D169 |
| D101 | diputuskan | M5: T146; M6: island (F3–F5) |
| D102 | diputuskan | M5: T131–T132 (dialek, aturan kolom); M6: F6 |
| D103 | diputuskan | M6: T191 (sintaks), T192 (isi stdlib) |
| D105 | diputuskan | M6: T154, T169–T174 |
| D106 | diputuskan | M6: T166–T168, T175–T178 |
| D107 | diputuskan | M6: T157–T159, T165 |
| D108 | diputuskan | M6: T155, T157, T161 |
| D109 | diputuskan | M6: T172 (menggantikan U3 di D105); tiga pertanyaan masih terbuka |
| D110 | diputuskan | M6: T187–T189 |
| D113 | diputuskan | M5: T142–T144 ditunda; M6: `Path`, `Process`, zona waktu tanpa Windows |
| D114 | terbuka | M6: sebelum T192 |
| D115 | diputuskan | T131–T132 (`Sql`, `@deriving(sql)`) |
| D116 | diputuskan | T133–T135 (`Driver.connect`) |
| D117 | diputuskan | T134 (`hex-ffi` untuk crate dari registry) |
| D118 | diputuskan | T135 (koneksi untuk transaksi `hex/postgres`) |
| D124 | diputuskan | T138 (bentuk korpus fuzz) |
| D130 | (b) dan (c) diputuskan | selesai: T206 dan T207 |
| D131 | diputuskan | T201 selesai; tipe string di IR ditinjau lagi di T202 |
| D132 | diputuskan | T202 (bagian 1 dan 2); array record datar: M6 |
| D136 | diputuskan; poin 2 dan sebagian rinciannya digantikan D138 | M6: F0b (T219–T227) |
| D137 | diputuskan | M6: T180–T183 (`Query` di compiler, terpisah; T179 selesai: `hex-types/src/query` dan antarmuka dialek) |
| D138 | diputuskan | M6: F0b (modul dengan nama, tanpa `import`) |
| D151 | diputuskan | T236 selesai (ejaan `@deriving(Json)` dan `@Json.key` untuk derive lama); T172 dan T179 (`Query.Table`) lahir dengan ejaan baru |
| D152 | diputuskan | aturan beberapa derive pada satu tipe; diterapkan di T236, T172 dan T179; poin 5 dilonggarkan D329 untuk membaca atribut derive lain |
| D153 | diputuskan | `@deriving(Query.Table)` berdiri sendiri (T179 selesai) |
| D155 | diputuskan | `Path.resolve` dan `Path.relative` membaca `Env.cwd` (T155) |
| D157 | diputuskan | `Iter` bentuk push, `Iter.t` opaque, stdlib dipercaya menjalankan closure saat itu juga (T156) |
| D158 | diputuskan | bentuk API `Regex` (T157) |
| D159 | diputuskan | `hex.toml` tetap dibaca parser compiler sampai T187 (T158 selesai) |
| D160 | diputuskan | T233 dan T234 selesai (D266, D265); bisa diarsipkan setelah itu |
| D161 | diputuskan | bentuk API `File` dan `Fs.openFile` (T160 selesai) |
| D162 | diputuskan | rincian `Fs` direktori (T204 selesai) |
| D163 | diputuskan | bentuk API `Process` (T161 selesai) |
| D164 | diputuskan | bentuk `Http.prerender` (T205 selesai) |
| D165 | diputuskan | override `Time`, `Env`, `Log` (T162 selesai) |
| D166 | diputuskan | `Test.golden`, `Test.serial`, `./sub/...` (T163 selesai) |
| D167 | diputuskan | `hex test -cover` (T164 selesai) |
| D168 | diputuskan | `hex test -std -cover` (T235 selesai) |
| D169 | diputuskan | rincian `Channel.receive` dan `Channel.trySend` (T193 selesai) |
| D170 | diputuskan | zona waktu bernama di `Date` (T165 selesai) |
| D171 | diputuskan | rincian T236 (derive yang di-resolve; T236 selesai) |
| D172 | sebagian diputuskan | UI lintas-target dengan primitif bergaya React Native (M8): elemen, renderer desktop (gambar sendiri), style (cara RN, tema sebagai record) dan transisi diputuskan; hubungan dengan D149 diputuskan (b), dibiarkan berbeda (2026-12-01); web interaktif, HTML semantik dan urutan target terbuka |
| D176 | diputuskan | rincian T172 (T172 selesai); T237 menambah `Http.Request.put` dan `head` |
| D177 | diputuskan | atribut derive tanpa namespace (`@get`), opsi (b) (T238 selesai) |
| D178 | diputuskan | rincian T238 (atribut pendek; T238 selesai) |
| D179 | diputuskan | rincian `Query.Table` (T179 selesai); T239: `@name` wajib untuk `type t`, `@autoIncrement`, `@defaultNow`, `@onDelete` |
| D180 | diputuskan | rincian `Query` dan lambda (T180 selesai); `count`/`exists` tetap pembuat query (T182, D182) |
| D181 | diputuskan | rincian T239 (atribut `Query.Table` dari D179); field `@autoIncrement` keluar dari tipe insert dan `pragma foreign_keys` di T182 (selesai) |
| D182 | diputuskan | rincian T182 (`insert`, `update`, `delete`, `run`, `Date.t`); tanpa `Query.one` dulu, `update`/`delete` sesudah `take` di T240 |
| D183 | diputuskan | rincian T181 (join lewat `Query.find`, query dari nilai); `find` memberi `option<'a>`, key `@unique` opsional error |
| D184 | diputuskan | rincian T240 (`update` dan `delete` sesudah `sortBy`, `take` dan `skip`); urutan tidak tentu, key `@unique` di T241 |
| D185 | diputuskan | `@index` dan `@unique`/`@index` atas beberapa kolom di `Query.Table`, tanpa index otomatis; T241 sebelum T183 |
| D186 | diputuskan | referensi melingkar antartabel di `@references`: boleh dalam satu file, dengan satu sisi opsional (T183 selesai) |
| D187 | diputuskan | rincian T241 (index, unique gabungan, key `update`/`delete` lain dari `@primary`); `@unique([...])` menjadi `create unique index` (T183 selesai) |
| D188 | diputuskan | pustaka test tingkat halaman: web cara Phoenix di M7 (D311), `Ui` di M8 (T305a); bentuk API dan kosakata bersama: D333 |
| D189 | diputuskan | rincian skema dan `hex db` (T183): `snapshot.json`, rename dan data yang hilang tanpa terminal (`--allow-loss`), riwayat, `push`, pelari Hex; T183 dan T242 selesai |
| D190 | diputuskan | rincian `Query.migrate` (T228): migration di nilai skema, kunci per dialek, `Sql.t.beginMigration`, error `HEX_MIGRATION`; T228 selesai |
| D191 | diputuskan | rincian `Htmx` untuk htmx 4 (T210 dan T243 selesai): `hx-query` dan `Htmx.script()` (CDN, tanpa salinan bawaan); `include_`; (d)–(f) sesuai usulan |
| D192 | diputuskan | modul `Markdown`: pulldown-cmark, CommonMark + GFM; dimajukan ke rencana docs (D210, DOC2–DOC4), tidak lagi menunggu M6; `Markdown.t` variant terbuka, HTML mentah di-escape kecuali `~allowHtml=true`, id judul cara GitHub dengan `Markdown.slug`; DOC2–DOC4 belum dikerjakan |
| D193 | diputuskan | rincian ekstensi htmx 4 (T211 selesai): sisi server SSE/multipart di T213; `Htmx.Live` bertipe dan `Selector(string)` di T244; (c)–(e) sesuai usulan |
| D194 | diputuskan | rincian `Htmx.Live` (T244 selesai): pilihan T244 diterima; selector CSS bertipe menggantikan semua string selector di `Htmx` (`Selector(string)` dari D193 (f) dibatalkan), dan `Find` di `at` lewat `q("... in this")`, di T245 |
| D195 | diputuskan | bentuk selector CSS bertipe di `Htmx` (T245 selesai): `Htmx.Css.t` (tag HTML sebagai variant datar seperti `Css.Form`, `Custom`, `Class`, `Id`, `Attribute`, `AttributeIs`, `And`, `Descendant`, `Child`, `Any`), pseudo-class nanti, `Matches` menggantikan `Selector`, escape heksadesimal |
| D196 | diputuskan | rincian `hex dev` me-reload browser (T178 selesai): `hex dev` melayani SSE di port acak 127.0.0.1 dan memberi alamatnya lewat `HEX_DEV_RELOAD`; skrip disuntikkan di pohon `Html.t` sebagai anak terakhir `body` oleh `Http.reply`; runtime Rust tidak disentuh |
| D197 | diputuskan | bentuk `Http.Cookie` (T212 selesai): `Http.Cookie.key` dan `keyFromEnv` (`HEX_COOKIE_KEY`, koma = rotasi), nilai bertanda tangan `exp.nilai.tanda` dengan konteks, `sign` dan `unsign` publik, `getSigned` memberi `option`, `sameSite = Lax | Strict | CrossSite`, panic untuk kesalahan pemrogram |
| D198 | diputuskan | `hex/turso` di samping `Sqlite` untuk tulis bersamaan (MVCC, `BEGIN CONCURRENT`); rincian T246 selesai: turso 0.8.4 tanpa fitur, io blocking, `~mvcc=false` untuk WAL, konflik `SQLITE_BUSY_SNAPSHOT` dan `Sql.isConflict`, `~retries`; T247 selesai (tambahan D201, D202); replikasi di M7 (D312), bentuknya D334, yang mengubah P2: driver ke `turso_core` (T432) |
| D199 | diputuskan | bentuk body streaming, `Http.sse` dan multipart (T213 selesai): `~feed` opsional yang dijalankan dan dibatalkan server, `Body.Stream(Http.Body.stream)`, event SSE sebagai record, part multipart sebagai `response`, pembaca `~count` di `Http.test`; semua sesuai usulan |
| D200 | diputuskan | bentuk server WebSocket `Http.WebSocket` dan `Htmx.Ws` (T214 selesai): `upgrade` dengan `~origins` (sama-asal bawaan) dan `~maxMessage`, `receive` memberi `option`, `send` dibuang sesudah berakhir, pembaca di latar dengan ping, `talk` di memori untuk test, `Htmx.Ws.message`/`read`, SHA-1 di runtime; semua sesuai usulan |
| D201 | diputuskan | rincian `hex/turso` yang tidak dijawab D198 (T247): `hex db` membuka file Turso dengan modenya sendiri (file baru MVCC), URL seperti SQLite, kunci `snapshot.json` `"sqlite"`; driver Postgres juga mengingat konflik untuk `~retries`; semua sesuai usulan |
| D202 | diputuskan | `hex/turso`: satu program per file Turso di kedua mode (Turso 0.8.4 mengunci file per proses), dengan error yang jelas; sesuai usulan (a) |
| D203 | diputuskan | urutan evaluasi kiri ke kanan, nilai `let mut` diambil saat dibaca, indeks `place` sebelum `value` (B1 dan B3 selesai), di reference §3; sesuai usulan (a) |
| D204 | diputuskan | batas `for` dibaca sekali, sebelum putaran pertama (B2 selesai), di reference §6; sesuai usulan (a) |
| D205 | diputuskan | field file di `Form` (T215 selesai): `Form.file` dengan `contents` opaque, `~maxBytes=10 MB`/`~maxFiles=10`, 64 KB di memori, file sementara 0600 di `TMPDIR` dihapus sesudah jawaban, `~form` untuk `Http.test`; sesuai usulan |
| D206 | diputuskan | body multipart dibaca saat `formData` meminta (T215 selesai), sisa sampai 1 MB dibuang; 413/415 tanpa `~onError` dan `Http.errorStatus`; sesuai usulan |
| D207 | diputuskan | trait `Json.Codec` dari `@deriving(Json)` (T215 selesai), `jsonAs`/`Http.json`, error `JsonBody`; htmx 4 tanpa `json-enc`: halaman menulis JSON di `htmx:before:request`; sesuai usulan |
| D209 | diputuskan | JSON untuk semua tipe angka (B9 selesai): `u64` di atas `Int.maxValue` lewat kasus tersembunyi `Json.t`, error `WrongType` dengan rentang dan angkanya, `f32` dengan teks terpendek, `@Json.string` untuk semua angka dan `@Json.default` dengan literal berakhiran; di reference §8; sesuai usulan |
| D210 | diputuskan | situs dokumentasi Hex dibuat dengan Hex (`docs/plan-docs.md`): referensi bahasa dan stdlib, Markdown lewat modul `Markdown` (D192), `hex doc --json` (D211), berbahasa Inggris; paket di `docs/site/`, pewarna sintaks ditulis di Hex, `search.json` dengan skrip kecil, bagian spec yang sementara tampil apa adanya; host (e) ditunda; DOC1 selesai, DOC2–DOC15 belum |
| D211 | diputuskan | `hex doc --json`: `target/doc/doc.json` saja, signature sebagai teks dengan rentang tautan, `version: 1` dan boleh berubah sebelum v0.1, modul yang sama dengan HTML; HTML `hex doc` ikut merender Markdown (DOC6); DOC5 dan DOC6 belum dikerjakan |
| D212 | diputuskan | bentuk `Markdown.t` (DOC2 selesai, DOC3 dan DOC4 belum): dua variant `block`/`inline` dan `t = array<block>`, `tight` di list, tanpa posisi, footnote di tempatnya dan dikumpulkan `toHtml`, definisi tautan tidak disimpan, `SoftBreak`, id judul saat `parse`, autolink GFM tidak dibaca, URL berbahaya dikosongkan tanpa `~allowHtml`; spec ditulis sesuai usulan |
| D213 | diputuskan | halaman 404 sendiri (temuan DOC7): situs docs menulis `404.html` lewat `Http.notFound` dan `~notFound`, bukan `Fs` (DOC14, 4fa8926, selesai); `Http.notFound(r, handler)` dan `~notFound` di `Http.prerender` selesai di T217 (D239), stdlib §5 ditulis |
| D214 | diputuskan | kehabisan memori mengakhiri program (`panic: out of memory`, status 101), seperti Go; fungsi stdlib menolak panjang mustahil dengan panic yang bisa ditangkap (B6 selesai); sesuai usulan (A) |
| D215 | terbuka | contoh di situs dokumentasi yang bisa dijalankan pembaca (playground): server ber-sandbox, WASM di browser, atau hanya tanda "dijalankan saat build"; diputuskan bersama host (D210 (e)), tidak menahan DOC mana pun |
| D220 | diputuskan | variabel tipe yang pertama disebut di anotasi `let` lokal milik `let` itu dan generik bersamanya; yang sudah disebut anotasi luar tetap milik luar (B11 selesai); sesuai usulan (A) |
| D222 | diputuskan | bentuk `Http.static` (T216): static dicoba sebelum route dan jatuh ke route kalau berkas tidak ada, `~cacheControl` bawaan, bentuk ETag, folder dan `index.html`, dotfile, 404 untuk semua yang ditolak, `If-Range`, varian `.br`/`.gz` |
| D223 | diputuskan | metadata berkas untuk `Http.static` (T216): `Fs.stat` dan `Fs.realPath` publik atau `pub(package)`, perilaku di `Fs.withMemory`, symlink keluar |
| D224 | diputuskan | modul `Mime` (T216): `option<string>` untuk jenis yang tidak dikenal, tabel bawaan, charset ditambah `Http.static`, letak `lib/hex/Mime.hex` |
| D225 | diputuskan | `tight` di `Markdown.List` untuk daftar yang itemnya tanpa teks langsung (temuan DOC3): pulldown-cmark tidak memberi tandanya; usul: dibiarkan dan spec menyebutnya; HTML tidak berubah; sesuai usulan (Damaera, 2026-11-30); belum: satu kalimat di stdlib §6 (DOC17) |
| D235 | diputuskan | bentuk middleware bawaan (T217 dan T237 selesai): nilai atau fungsi, field tersembunyi `locals` dengan `Http.Request.id` dan `csrfToken`, `recover` lewat `Task.isolate`, `requestId` dari `x-request-id` atau UUID, urutan yang disarankan, static ikut dibungkus, tanpa CSP; `Http.put`, `Http.Request.put`/`head` (T237) |
| D236 | diputuskan | `Http.Middleware.cors` (T217 selesai), `Http.Request.options`: `~origins` wajib, preflight dijawab 204, header dipantulkan bawaan, `*` dengan credentials panic |
| D237 | diputuskan | `Http.Middleware.csrf` (T217 selesai): signed double-submit cookie, token di-mask, `Origin` sama-asal atau `~origins`, token dari header atau field urlencoded (multipart lewat header), 403 |
| D238 | diputuskan | `Http.Middleware.rateLimit` (T217 selesai): `~key` wajib, jendela tetap di memori, header `RateLimit-*`, 429 dengan `Retry-After`, 100.000 kunci per jendela lalu gagal tertutup |
| D239 | diputuskan | `Http.notFound` dan `~notFound` di `Http.prerender` (T217 selesai, D213 (b)); `NotFoundStatus`: status dari handler, 405 tetap, prerender meminta lewat router tanpa route, harus 404 |
| D240 | diputuskan | rantai datar yang panjang (B4): perintah `hex` jalan di thread berstack 1 GiB (256 lalu 64 MiB kalau gagal); tanpa batas panjang rantai di parser; sesuai usulan (A) |
| D242 | diputuskan | `hex fmt` dan komentar di dalam `${ }` (B10): komentar di samping ekspresi tetap di tempatnya, ekspresi berkomentar disalin apa adanya |
| D243 | diputuskan | rincian `Markdown.toHtml` yang tidak dijawab stdlib §6 (DOC4): blok HTML ter-escape di dalam `<p>`, id footnote `fn-`/`fnref-`, referensi tanpa definisi sebagai teks, tabel tanpa baris tanpa `<tbody>`, tanpa kelas task list, `href` kosong lawan `about:invalid` milik `Attr.href`, dan kedalaman rekursi; dibuat sesuai usulan; sesuai usulan (Damaera, 2026-11-30); belum: (f) `about:invalid` di `toHtml` dan `hex doc` (DOC18); kalimat di stdlib §6 (DOC17) |
| D244 | diputuskan | kalimat spec yang tidak benar tentang keadaan sekarang (DOC13): `Map`/`Set` B-tree, `#[hex::export]`, io_uring, benchmark di CI, laporan siklus `Shared`, `hex doc` dan sifat closure; usul: spec dibetulkan; sesuai usulan (Damaera, 2026-11-30); belum: spec dibetulkan (DOC17) |
| D245 | diputuskan | nama modul di file test lawan contoh doc comment (contoh `Cleanup.test.hex` di stdlib §7 ditolak compiler), dan `hex test` yang mencetak `Console.log` dari test yang lolos; usul: spec ditulis, keluaran ditangkap; sesuai usulan (Damaera, 2026-11-30); belum: spec (DOC17); `hex test` menangkap keluaran (B13 di rencana M6) |
| D246 | diputuskan | fitur di spec yang belum dibuat (git, workspace, `hex update`/`fetch`, array record datar, log JSON) dan perintah yang belum di spec (`hex publish`, `-v`); usul: penanda "not built yet" di spec; sesuai usulan (Damaera, 2026-11-30); belum: penanda di spec (DOC17) |
| D247 | diputuskan | pertentangan kecil antarbagian spec (DOC13): target kecepatan compile, urutan `logger`/`requestId`, tempat pencarian nama modul, `pub(package)`, `Query.Table` di tabel trait; sesuai usulan (Damaera, 2026-11-30); belum: spec (DOC17); `logger` membaca id sudah dibuat (B14, T218) |
| D248 | diputuskan | field singkat di record: `{name}` adalah blok (B12), dan spec memakai field singkat tanpa mendefinisikannya; usul: tetap blok seperti ReScript, ditulis di reference §7, pesan error menyarankan `{name: name}`; sesuai usulan (Damaera, 2026-11-30); belum: reference §7 (DOC17); pesan error (B12 di rencana M6) |
| D249 | diputuskan | catatan kerja di spec yang terbit (D210 (d)): kotak centang dan pertanyaan yang sudah dijawab di overview, "provisional" di reference §14, kata "tab", nomor keputusan di teks, baris tanggal; sesuai usulan (Damaera, 2026-11-30); belum: spec (DOC17) |
| D251 | diputuskan | host dan deploy situs dokumentasi (D210 (e), DOC15): belum di-host; terbit bersama rilis publik bahasa, di `hex.sh`, dengan satu skrip dari mesin ini (Damaera, 2026-12-01; (a) dan (d) berbeda dari usulan); belum: vendor host, dipilih saat rilis |
| D260 | diputuskan | route dengan record yang semua field-nya opsional (`Search({q?: string})`) tanpa parameter: `Search({})` dibaca sebagai `unit`, jadi ditulis `Search({q: ?None})` (T218); sesuai usulan (Damaera, 2026-12-01): tetap, pesan error menyarankan `?None`, kalimat di reference §7; konstruktor tanpa record dibahas di M7; diubah D331: di M7 `{}` adalah record di tempat yang mengharapkan record dengan semua field opsional (T429) |
| D265 | diputuskan | `Http.fetch` membuka gzip, deflate dan brotli: rincian (T234 selesai) |
| D266 | diputuskan | panggilan tanpa argumen bawaan `bool` memakai instance tanpa parameter itu (T233 selesai); lima belas parameter di stdlib ikut |
| D267 | diputuskan | `Formal`: aturan produk yang diperiksa habis di dunia kecil, dengan pemeriksa gaya TLC di stdlib (`docs/plan-formal.md`, disetujui 2026-12-04); sesuai usulan kecuali (h): kemurnian `step` tidak dijaga (Damaera, 2026-12-01); tambahan (k) sampai (o) dari contoh-mail sesuai usulan (Damaera, 2026-12-04); (p), keluaran `verify` yang lolos: selalu tampil, dan (u): hanya awalan `verify`, tanpa `rule` dan `reach`, dan (v): larangan `_` ditandai pada tipe dengan `@noWildcard`, (w): `~status` dan `~title` di `Formal.verify` untuk `hex verify`, dan (x): arti dari doc comment menyusul bersama FV8, dan (y): `~views` di `Formal.verify` untuk reducer akar (Damaera, 2026-12-04), dan (z): sebuah tampilan hanya menggambar perpindahannya sendiri (Damaera, 2026-12-05), dan (aa) sampai (ac): `Formal.sample` mengembalikan `report` yang sama dan tidak menyimpan jejak, dan satu skill `hex-formal` dengan rujukannya di `skills/hex-formal/` (Damaera, 2026-12-05), dan (ad) sampai (ag) dari sketsa penyambungan: dunia model `pub` di file test, `restore` dengan gerbang yang wajib, fungsi gerbang `Formal.follow` di stdlib, dan efek yang membawa sasarannya (Damaera, 2026-12-07); (q) sampai (t), pemain yang bisa diklik, sesuai usulan (Damaera, 2026-12-04); FV2 sampai FV7, FV9, FV10, FV12, FV13, FV14 (a), (b), FV15, FV17 sampai FV20, dan dari F6 FV22, FV23, FV25 sampai FV27, FV27b dan FV29 selesai (2026-12-09; sketsanya sekarang `examples/formal/`); FV8 selesai 2026-12-09 ((ah), (ai): derive `Values` di modul inti); FV16 selesai 2026-12-09 ((aj) sampai (am): aturan yang selesai dilewati, `~symmetry`, modul inti `Symmetry`, tingkat lebar di 4 task; sidik jari ditunda); FV14 selesai 2026-12-10 kecuali (d) ((an) sampai (ap): diagram urutan tidak dikerjakan, nilai bagian aturan dan coverage sebagai panduan di skill); FV13b, FV14 (d) dan FV24 selesai 2026-12-10 ((ao), (aq): doc comment konstruktor, `c.doc`, modul inti `Doc`, arti status, aksi dan error di `Formal`); FV28 (halaman statis) menyusul kalau diminta |
| D268 | diputuskan | file test tidak bisa membaca field tipe `opaque` milik modulnya, padahal stdlib §7 berkata file test melihat item privat modulnya (ditemukan di `sketch/order/`); (A), compiler diubah supaya boleh (Damaera, 2026-12-01); selesai di FV9 (2026-12-04) untuk field, record dan pola; belum: alias `opaque` di file test, dan `hex lsp` yang masih memeriksa file test sendirian |
| D270 | diputuskan | state `hx-live` hilang saat elemennya di-morph (percobaan pertama T232 gagal apa adanya); (A): state client komponen hanya `data-live-*` dengan `morphIgnore` (Damaera, 2026-12-01) |
| D271 | diputuskan | bentuk API komponen T232: nama modul, nilai komponen, tanda tangan `update`, pemasangan ke router, CSRF |
| D272 | diputuskan | letak `model` di halaman (antrean htmx 4 membawa `model` lama), kunci yang berganti, `model` lama dikirim ulang (T232) |
| D273 | diputuskan | komponen di dalam komponen: berdiri sendiri atau dimiliki komponen luar (T232) |
| D274 | diputuskan | CSS bertipe untuk halaman `Html` (`Html.Css`) sebagai record besar dengan field opsional, inline dan aturan stylesheet, terpisah dari `Style` milik `Ui` (D172); sesuai usulan (Damaera, 2026-12-01); T257 di F4b M6 |
| D275 | diputuskan | letak `Html.Css`: `Html.Css.rule` dengan `Htmx.Css.t` dan `Attr.css(Html.Css.t)` membuat modul saling memakai; (A): selector pindah ke `Html.Css.Selector`, `Htmx.Css` meng-`include`-nya, inline `Html.css` (Damaera, 2026-12-01; T257) |
| D276 | diputuskan | constructor harus unik per modul, kata kunci CSS berulang (`None`, `Auto`, `Center`); (A): satu submodul per tipe tertutup (`Display.Flex`), teks bebas `string` yang disaring (Damaera, 2026-12-01; T257) |
| D277 | diputuskan | nama fungsi pendek selector: `dot`, `hash`, `attr`, `attrIs`, `with`, `descendant`, `child`, `or`; sesuai usulan (Damaera, 2026-12-01; T257) |
| D280 | diputuskan | array record datar (T230, D132): (B) berhenti di keputusan, kalimat overview diganti; biaya per akses dikejar di T248, T258, T259 (Damaera, 2026-12-01) |
| D286 | diputuskan | parser `hex.toml` di Rust (`manifest.rs`) diperluas untuk workspace, tidak ditulis ulang lewat `Toml` (T187) |
| D287 | diputuskan | aturan workspace: siapa anggota, root dengan `[package]`, `{ workspace = true }` memakai nama paket, satu resolusi, `[registry]` hanya di root (T187) |
| D291 | diputuskan | perintah dari root workspace: binary di folder anggota, perpustakaan dilewati, satu cache compile `target/cache/workspace`, LSP satu workspace; batas cache jadi T262 (T188) |
| D295 | diputuskan | `Html`/`Html.Css` konstan (T261): (C) dihitung sekali saat jalan, panic tetap saat jalan; (A) bisa dibangun di atasnya nanti (Damaera, 2026-12-01) |
| D300 | diputuskan | `hex publish` di workspace: versi pengganti `{ workspace = true }` (rentang atau persis), baris `[workspace.dependencies]`, arti "member sudah terbit" (T189) |
| D301 | diputuskan | `hex fetch`: dari folder anggota, di luar workspace, apa yang membuat `--locked` gagal, apa yang diunduh, cetakannya (T189) |
| D302 | diputuskan | `hex cache clean`: `HEX_CACHE`, penjaga jalur, cetakan, cache yang tidak ada (T189) |
| D303 | diputuskan | build tanpa jaringan dengan paket yang belum terunduh: kapan dan bagaimana error yang menyarankan `hex fetch` (T189) |
| D310 | diputuskan | cache compile workspace menyimpan entri lama (T262, D291 (b)): batas ukuran, siapa yang membuang, dan apakah paket tunggal ikut; sesuai usulan (Damaera, 2026-12-02), dibuat di T262 |
| D313 | diputuskan | WASM untuk playground: tidak ada playground dulu, tanpa tugas (Damaera, 2026-12-02); bentuk, cakupan dan letak tidak dijawab; parser dan type checker di wasm terukur 0,45 MB brotli, tetapi belum ada yang menjalankan program; `/play` dan tautan Play ikut dibuang (LRN4 batal, LRN3 tanpa Play; D304 dan D306 (a) diubah). Dibuka lagi D352 (2026-12-13): playground ada |
| D314 | diputuskan | dukungan editor diterbitkan: fase di M7 (F7b, T437–T442); Marketplace VS Code, Open VSX, tree-sitter (Zed, Neovim, Helix) dan Linguist; terbit begitu siap, tidak menunggu rilis publik (Damaera, 2026-12-02); `hex lsp` tetap bagian `hex`; belum: T439 dan pengajuan T441, pindah ke rencana rilis saat repo dibuka (D369) |
| D315 | diputuskan | rilis publik (`docs/plan-release.md`, draf): hanya v0.1, sesudah M7, tanpa pratinjau; repo dibuka di GitHub, binary dari CI di GitHub Releases; skrip install, Homebrew tap dan `hex upgrade`; registry statis di hex.sh yang hanya diisi dari repo ini (Damaera, 2026-12-02); nama dan domain dijawab D353; belum: pemilik dan waktu repo dibuka, host situs, notarisasi, libc Linux |
| D328 | terbuka | `Ui` yang digerakkan server di desktop dan mobile: bentuk `Htmx.Component` dengan pohon `Ui`, klien tipis sebagai pengganti port compiler ke mobile; syarat penjaga pintu di plan-m8 (M8) |
| D332 | menunggu konfirmasi | satu alokasi yang lebih besar dari memori fisik mesin adalah `out of memory` (D214), juga di sistem yang overcommit; sudah dibuat di R23 (sisa B6) |
| D340 | diputuskan | Damaera 2026-12-11, semua sesuai usulan; `Formal` sesudah pemakai nyata pertama (F7 `docs/plan-formal.md`): perubahan nyata di contoh `order`, run hijau tanpa keluaran test, `~expect`, `~neverAccepted`, `~column`, aturan langkah diterima sebagai pola di skill; `~x=?v` dan run setiap keadaan ditunda |
| D342 | diputuskan | Damaera 2026-12-12, semua sesuai usulan; model desain Hex yang diperiksa `Formal` (`docs/plan-model.md`): `models/<nama>/`, gerbang e2e di `cargo test`, kepala file runtime menyebut modelnya, bug dari model menjadi tugas `MD`, model replikasi (MD4) sebelum T432 |
| D343 | diputuskan | Damaera 2026-12-12; `a[i]` mengembalikan `option`; `Array.unsafeGet` dan `a[i] = v` panic |
| D344 | diputuskan | Damaera 2026-12-12; `String.slice` dan `Array.with` mengembalikan `option`, yang panic adalah `unsafeSlice` dan `unsafeWith`; `Bytes.unsafeGet` panic; `checkedPow`, `checkedAbs`, `checkedShiftLeft`, `checkedShiftRight` |
| D351 | diputuskan | Damaera 2026-12-12, sesuai usulan; Learn (LRN1): bagian tour = subfolder `NN-bagian/` dengan `index.md` (nama dari `#`), halaman `/guides` membuka panduan, `/guides` di bawah Library di header |
| D352 | diputuskan | playground ada (Damaera, 2026-12-13; mengubah D313): (a1) layanan Run memanggil `hex`, (b1) program, error compile, paket, dan ekspresi doc, (c1) tugas di rencana Learn; `Http.serve` di-build dan tidak dijalankan |
| D353 | diputuskan | nama tetap Hex, domain `hex.sh` dimiliki; pemasangan `curl -fsSL https://hex.sh/install.sh \| sh` (Damaera, 2026-12-13). Menutup pertanyaan nama di overview dan sisa "apakah domain dimiliki" di D251 dan D315 |
| D354 | diputuskan | Damaera 2026-12-16, sesuai usulan; Learn: pembaca dianggap sudah bisa satu bahasa (tanpa jalur dari nol); urutan tour mengikuti tour Gleam (dasar, fungsi dan alur, data, koleksi), bukan lagi manual ReScript; halaman `from-<bahasa>` di `content/guides/` (JS/TS dulu, Rust dan Go menyusul) ditaut dari `/learn` |
| D355 | diputuskan | LRN25: langkah proyek menandai baris yang berubah, padahal sejak D352 file langkah adalah editor Run (`textarea`), yang barisnya tidak bisa disorot. Usulan: (a) satu baris keterangan di atas editor ("New file" atau "New: lines 12-18"), dihitung renderer dari versi langkah sebelumnya |
| D356 | diputuskan | pagar `check=<id>` (LRN26): paket yang di-build `learn_examples` seperti `run=<id>`, tetapi ditampilkan tanpa tombol Run, dan boleh berisi pagar `rust`. Untuk pelajaran kode Rust: Run tidak mem-build crate Rust (menjalankan cargo dari halaman web). Menunggu konfirmasi Damaera |
| D357 | diputuskan | Damaera 2026-12-11, semua sesuai usulan; rincian `~expect`, `~neverAccepted`, `~column` (FV35–FV37, D340) |
| D358 | diputuskan | Damaera 2026-12-11; pemain: pohon langkah yang bisa diklik, judul app dari nama paket, peta tingkat tinggi lewat `~screen` (FV42–FV44) |
| D359 | diputuskan | Damaera 2026-12-11, (C); run yang diberi `~expect` tidak memeriksa aksi yang tidak pernah diterima (FV35, FV36, D357 (b1)) |
| D362 | diputuskan | Damaera 2026-12-19, sesuai usulan; replica Turso di mesin yang autosuspend (simulasi platform, D349 (c), D350): replica tanpa file mencoba writer 30 s sebelum `Error`; writer diam 3 s dianggap pergi (dulu 10 s); `waitFor` yang tertinggal dengan writer diam 2 s langsung menyambung ulang; usulan sudah dipakai |
| D363 | diputuskan, 2026-12-18 | replica Turso yang belum siap: `connect` menunggu sampai replica menyusul writer (dalam batas 30 s D362); replica berfile yang writer-nya tidak terjangkau tetap dibuka dengan datanya, tidak siap; `Turso.status` mendapat `ready` untuk health check; writer mengirim `At` begitu replica menyusul |
| D364 | diputuskan | Damaera 2026-12-20, sesuai usulan; array record datar ditinjau ulang sesudah T452 dan T453 (T454, D280): `map` + `filter` masih 3,9× instruksi Go; datar terbatas (record yang hanya berisi skalar, paling banyak 4 word) sesudah v0.1, v0.1 keluar dengan D280 |
| D369 | diputuskan, 2026-12-23 | tampilan situs: hitam, putih dan abu-abu tanpa aksen emas, sintaks kode tetap berwarna, huruf sistem (serif untuk judul, sans untuk teks, mono untuk kode), komponen datar; mengganti (d) dan tampilan D290 |
| D370 | diputuskan | Damaera 2026-12-23, sesuai usulan; `Crypto.P256`, `Crypto.Rsa` dan modul `Jwt` dibuat; dibutuhkan port signin (contoh-auth D37) |
| D371 | diputuskan dan dibuat | Damaera 2026-12-23, sesuai usulan; Turso keluar dari stdlib menjadi paket GitHub `turso` (usulan nama repo `hex-dot-sh/turso-replica`), dibuktikan dulu sebagai paket lokal; tipenya memakai dialek `Sqlite`, `hex db` untuk Turso dilepas, TLS penulis menerima PEM; mengubah letak di D198, D201 dan D334 |
| D372 | diputuskan, 2026-12-23 | setiap tombol Run harus jalan: contoh yang memakai nama dari luar mendapatkannya dari modul `Setup`, potongan program di pustaka tampil tanpa Run, program server dijalankan, ditanya `/`, lalu dihentikan; test `docs_run` menekan semua tombol (mengubah D352) |
| D373 | diputuskan | Damaera 2026-12-23, sesuai usulan, dibuat; tipe record yang ditebak dari nama field: hanya tipe yang bisa ditulis di file itu yang menjadi calon, dan tipe file itu sendiri didahulukan |
| D374 | diputuskan, 2026-12-23 | `web --preload` menyiapkan `search.json` dan `aurelle.css` sekali saat mulai, terkompresi (brotli, gzip), dengan `etag`; dulu dibuat di setiap permintaan, dan sepuluh sekaligus menghabiskan memori 256 MB |
| D375 | diputuskan, 2026-12-23 | hex.sh: halaman statis (`dist/`) di Cloudflare, Run di Fly.io, arsip pemasangan di Cloudflare R2, halaman terbit sebelum `install.sh` bekerja; mengubah D361 (a), (b), (e), (f) |
| D376 | diputuskan, 2026-12-23 | LLVM di x86-64: hasil fungsi yang tidak muat di tiga register bilangan bulat dibawa register XMM, supaya `musttail` tetap sah (perbaikan D309) |
| D377 | diputuskan, 2026-12-24 | pemegang hak cipta di berkas lisensi "The Hex Authors"; pratinjau pertama bernama `0.1.0-pre.1` (REL6, D361 (g)) |
| D379 | diputuskan dan dibuat | Damaera 2026-12-24: simbol yang bentrok disembunyikan; di Linux `hex` menjadikan `rust_eh_personality` di arsip crate `[native]` simbol lemah (`weak`) sebelum linking, dengan crate `object`, tanpa `objcopy`; paket yang dibuild dengan versi Rust lain dari runtime bisa di-link |
| D380 | diputuskan | Damaera 2026-12-23, sesuai usulan, dibuat; stdout yang bukan terminal ditulis paling lama 100 ms sesudah `Console.log`, supaya log server terlihat dan tidak hilang saat program dihentikan |
| D381 | diputuskan, 2026-12-24 | replica Turso di mesin yang di-suspend: replica yang tertinggal melewati simpanan writer mengambil salinan baru sendiri, tanpa restart (mengubah D334 (e)); `ready` ditanyakan ke writer setiap kali, karena jam replica ikut berhenti saat suspend (mengubah D363) |
| D382 | diputuskan | Damaera 2026-12-23, sesuai usulan; modul yang bernama sama dengan paketnya adalah paket itu sendiri: `Turso.connect`, bukan `Turso.Turso.connect`; menjawab pertanyaan terbuka stdlib §9 (nomor D372 dipakai branch `learn`) |
| D384 | diputuskan, 2026-12-24 | `hex` di Linux dibangun dengan glibc 2.31 (Debian 11), satu arsip per arsitektur; Alpine belum didukung (REL3) |
| D386 | dibuat, 2026-12-25 | `hex-ffi` punya versi sendiri (`0.0.1`), bukan versi Hex, supaya paket native yang sudah terbit tetap bisa di-build; arsip rilis dan `install.sh` membawanya (perbaikan D117) |
| D387 | diputuskan dan dibuat | Damaera 2026-12-24 dan 2026-12-25: `Htmx` keluar dari stdlib menjadi paket GitHub `hex-dot-sh/htmx`, sebelum `0.1.0-pre.2`; `Duration.toMilliseconds`, `Attr.toPair` dan `Html.Css.Selector.toString` menjadi publik; `PageTest.trigger` memakai `PageTest.event` |
| D388 | diputuskan dan dibuat | Damaera 2026-12-25: `hex html-to-hex` dihapus |
| D390 | diputuskan; belum dibuat (sesudah v0.1) | target WASM untuk paket `Ui`, sesudah v0.1 (mengubah bagian WASM di D389); event browser lewat closure di `#[export]`; rencana dan draf spec di `docs/plan-wasm.md` |
| D391 | diputuskan dan dibuat | Damaera 2026-12-25: tidak ada lagi yang memakai paket `turso` di repo Hex; `examples/m7` memakai `Sqlite` bawaan |
| D397 | diputuskan dan dibuat | Damaera 2026-12-27: benchmark dijalankan di CI (mengubah D61); waktu di macOS hanya dilaporkan |
| D398 | diputuskan; target dibuat, `Process` belum | Damaera 2026-12-27: Windows hanya sebagai target `hex build --target x86_64-windows`, compiler tetap di macOS dan Linux (mengubah D113); target dan CI yang menjalankan `.exe` di Windows dibuat sekarang |
| D401 | dibuat, 2026-12-27 | kunci SQLite di macOS dan Linux mencoba lagi beberapa mikrodetik sebelum tidur |
| D403 | diputuskan dan dibuat | Damaera 2026-12-27: `[build] windows-console = false` di `hex.toml` membuat program Windows tanpa jendela konsol (melengkapi D398) |
| D404 | diputuskan dan dibuat | Damaera 2026-12-27: attestation GitHub menyertai SHA-256 arsip rilis, hanya untuk tag; workflow-nya sudah dibuat (REL9) |
| D407 | diputuskan dan dibuat | Damaera 2026-12-28: runtime Windows ikut di setiap arsip rilis (REL14); target lain belum diputuskan |
| D408 | diputuskan; skripnya dibuat, belum terbit | Damaera 2026-12-28: penerbit ekstensi VS Code `hex-dot-sh`; id `hex-dot-sh.hex-lang`, nama tampilan "Hex Language" (REL21) |
| D422 | dibuat, menunggu tinjauan | `unsafe` runtime hanya di modul inti; fungsi yang dipanggil kode Hex ditulis aman dengan `#[abi]` |
| D423 | dibuat, menunggu tinjauan | Hitungan referensi setiap fungsi diperiksa sekali lagi oleh modul terpisah; pemeriksaan batas yang dihapus bisa ditahan |
| D424 | dibuat, menunggu tinjauan | Pemeriksa kedua untuk sisa aturan tipe: closure yang mengubah variabel, trait bawaan, `switch`, anotasi, dan pasangan yang tidak ditulis tipe |
| D425 | dibuat, menunggu tinjauan | kode antar-task di runtime dijalankan `loom` dalam setiap urutan thread (`scripts/loom.py`, `loom.yml`) |
| D426 | dibuat, menunggu tinjauan | Aturan inti Hex ditulis dan dibuktikan di Lean (`proof/`): tipe, closure, dan hitungan referensi |
| D427 | dibuat, menunggu tinjauan | Nilai top-level yang mungkin membaca nilai yang belum dihitung adalah error, bukan diurutkan ulang (melengkapi D15) |
| D428 | dibuat, menunggu tinjauan | Fungsi yang butuh lebih dari 64 KB stack mengakhiri program dengan pesan, bukan hanya task-nya (melengkapi D46) |
| D429 | dibuat, menunggu tinjauan | Library Rust yang butuh banyak stack berjalan di stack worker; transaksi SQLite antre sebagai task, paling lama 30 detik; batas kedalaman regex dan TOML; siklus lewat `Channel` disebut di spec |
| D430 | dibuat, menunggu tinjauan | Statement yang meninggalkan transaksi terbuka, atau mengakhiri transaksi dari dalam, adalah `Error` (SQLite dan Postgres) |
| D431 | dibuat, menunggu tinjauan | Server berhenti saat task-nya dibatalkan; cek yang gagal menghentikan task di sampingnya |
| D432 | dibuat, menunggu tinjauan | Batas `Http.fetch` dan driver Postgres terhadap server yang diam atau jahat |

---

## [2026-11-13] D86. Driver database `hex/postgres` dan `hex/sqlite` (M5)
- **Konteks:** stdlib §8: driver adalah paket resmi yang di-install dengan
  `hex add`; `hex/sqlite` "with SQLite bundled". Registry layanan hex.sh
  belum ada (D72).
- **Opsi `hex/postgres`:**
  - (a) **Ditulis dalam Hex** di atas `Net` dan `Tls`: protokol wire v3,
    autentikasi SCRAM-SHA-256 lewat `Crypto`. Tidak memblokir, jadi satu
    worker melayani banyak koneksi.
  - (b) Crate Rust `postgres` lewat `#[export(blocking)]`: lebih cepat
    dibuat, tetapi setiap query memakan satu thread pool blocking.
- **Opsi `hex/sqlite`:** lewat jembatan Rust (crate `rusqlite` dengan fitur
  `bundled`, `#[export(blocking)]`); tidak ada pilihan lain yang wajar.
- **Letak paket:** `packages/postgres` dan `packages/sqlite` di repo ini,
  diterbitkan ke `packages/registry/` dengan `hex publish` (D72).
- **Usulan:** postgres (a), sqlite lewat `rusqlite`, paket di
  `packages/`.
- **Keputusan:** `hex/postgres` ditulis dalam Hex di atas `Net` dan `Tls`; `hex/sqlite`
  lewat `rusqlite` dengan SQLite bawaan; paket di `packages/`, diterbitkan
  ke `packages/registry/`.
- **Status:** diputuskan (Damaera, 2026-11-13). **Digantikan D136
  (2026-11-20):** kedua driver menjadi modul bawaan compiler, bukan paket

## [2026-11-13] D87. Cara `Sql.connect` menemukan driver (M5)
- **Konteks:** stdlib §6 memakai `Sql.connect(Env.get("DATABASE_URL")...)`:
  satu antarmuka, driver dari paket lain. Hex tidak punya trait object
  (`dyn`) atau registry global yang bisa diubah saat jalan.
- **Opsi:**
  - (a) **Dipilih saat build:** paket driver menulis `[sql] schemes =
    ["postgres", "postgresql"]` di `hex.toml`, dan `hex build` membuat
    modul yang meneruskan `Sql.connect(url)` ke driver dependency yang
    skema URL-nya cocok. `Sql.t` adalah record fungsi milik driver. Skema
    tanpa driver adalah error yang menyebut paketnya (`hex add
    hex/postgres`).
  - (b) Driver eksplisit: `Postgres.connect(url)` memberi `Sql.t`;
    `Sql.connect` dihapus dari spec.
  - (c) Keduanya: (b) selalu ada, (a) untuk `Sql.connect`.
- **Usulan:** (c). Contoh spec tetap jalan, dan tes bisa memakai driver
  secara langsung.
- **Keputusan:** (c) driver bisa dipanggil langsung, dan `Sql.connect(url)` diteruskan
  saat build lewat `[sql] schemes`.
- **Status:** diputuskan (Damaera, 2026-11-13). **Digantikan D140
  (2026-11-20):** `Sql.connect` dan `[sql] schemes` dihapus; driver
  dipanggil dengan namanya

## [2026-11-13] D88. Cross-compile dan Windows (M5)
- **Konteks:** overview: `hex build --target` untuk build silang; v1
  menargetkan Linux, macOS dan Windows di x86-64 dan arm64. Runtime saat
  ini hanya Unix: stack lewat `mmap`, signal, dan pergantian konteks
  dengan assembly System V/AAPCS. Program di-link dengan `cc` milik host.
- **Opsi linker dan pustaka C:**
  - (a) **`zig cc`** sebagai linker dan pustaka C untuk semua target (libc
    Linux, mingw untuk Windows, SDK macOS dari host). Satu alat luar yang
    harus terpasang untuk build silang; build untuk host tetap `cc`.
  - (b) Toolchain tiap target dipasang sendiri (clang dengan sysroot).
- **Opsi Windows:**
  - (c) **x86-64 lewat ABI mingw (`x86_64-pc-windows-gnu`) di M5**: port
    runtime (stack `VirtualAlloc`, pergantian konteks Windows x64, Ctrl+C
    sebagai pengganti SIGTERM, path), diuji dengan Wine di Docker seperti
    D47. Windows arm64 menyusul.
  - (d) Windows ditunda setelah M5; M5 hanya silang macOS dan Linux.
- **Linux:** binary silang ke Linux memakai musl dan di-link statis, jadi
  jalan di distro mana pun; build di Linux untuk Linux tetap glibc.
- **Runtime per target:** `libhex_runtime.a` di-build untuk setiap target
  (`rustup target add` saat pengembangan) dan ikut di distribusi `hex`.
- **Usulan:** (a) dan (c).
- **Keputusan:** (a) `zig cc` untuk build silang dan (c) Windows x86-64 (mingw) di M5,
  diuji dengan Wine; Linux silang statis dengan musl; Windows arm64
  menyusul.
- **Diubah 2026-11-14 oleh D113:** Windows ditunda di semua milestone,
  jadi bagian (c) tidak berlaku lagi; yang tersisa adalah opsi (d). Bagian
  (a) dan Linux silang dengan musl tetap.
- **Status:** diputuskan (Damaera, 2026-11-13)

## [2026-11-13] D89. Binary jadi untuk paket native (M5, dari D74)
- **Konteks:** reference §13: paket dengan kode native dikirim dengan
  binary jadi per platform, seperti napi-rs, supaya pengguna tidak butuh
  toolchain Rust. D74 menundanya ke M5 bersama cross-compile.
- **Opsi:**
  - (a) **Di arsip paket:** `hex publish --native-targets ...` mem-build
    crate native untuk setiap target (cargo dengan linker D88) dan
    menyimpan `native/prebuilt/<target>/lib.a` plus `src/native.hex` di
    arsip. Pemakai memakai yang cocok dengan targetnya (dicek checksum-nya
    seperti file lain, R2), dan mem-build dari sumber kalau tidak ada.
  - (b) Arsip terpisah per target di registry.
- **Usulan:** (a): satu arsip, satu checksum.
- **Keputusan:** (a) binary jadi per target di dalam arsip paket.
- **Status:** diputuskan (Damaera, 2026-11-13)

## [2026-11-13] D91. Fuzz di `hex test -fuzz` (M5)
- **Konteks:** stdlib §7: fungsi `fuzz...` dengan parameter bertipe, input
  dibangkitkan dari tipe parameternya, input yang gagal disimpan di
  `testdata/fuzz/` dan dijalankan ulang sebagai test biasa.
- **Opsi:**
  - (a) **Berbasis generator dengan shrinking** (seperti QuickCheck): nilai
    acak dari tipe (record, variant, array, string, angka), diperkecil saat
    gagal. Tanpa instrumentasi.
  - (b) Dipandu coverage (seperti libFuzzer): butuh instrumentasi di
    codegen, untuk kedua backend.
- **Usulan:** (a) di M5; (b) bisa menyusul tanpa mengubah API.
- **Keputusan:** (a) berbasis generator dengan shrinking.
- **Status:** diputuskan (Damaera, 2026-11-13)

## [2026-11-13] D92. Stdlib primitif yang familiar untuk orang JS
- **Konteks:** stdlib §3 hanya mendaftar isi modul primitif secara garis
  besar, dan yang ada sekarang adalah set minimal M1 dari D12 plus `Bytes`
  (D90). Arah yang diminta: orang yang datang dari JavaScript harus
  langsung merasa di rumah. Stdlib §1 prinsip 5 sekarang berbunyi "nama
  mengikuti ReScript Core"; ReScript Core sendiri kebanyakan memakai nama
  JS, jadi perubahannya lebih ke penegasan daripada pembalikan. Celah yang
  ada sekarang:
  - `I8`…`I128`, `U8`…`U128`, `F32`, `Char`, `Math` dan `Date` belum ada.
    Reference §2 memakai `I32.fromInt(n)`.
  - Reference §3 menjanjikan operasi bit sebagai fungsi library, tetapi
    belum ada tempatnya. `Encoding` (T118) dan `Crypto` (T121) akan
    membutuhkannya.
  - stdlib §3 menaruh `sqrt` di `Math`, sedangkan reference §10, overview
    dan `examples/m1/shapes.hex` memakai `Float.sqrt` dan `Float.pi`.
  - overview memakai `Array.sum`, yang ditunda di D12.

- **Pertanyaan 0: prinsip nama.**
  - (a) **Nama dan perilaku mengikuti JS** (`Math.floor`,
    `String.padStart`, `Array.findLast`, `Date.getFullYear`), ditulis
    data-first: `xs.at(-1)` di JS menjadi `xs->Array.at(-1)`. Ada empat
    pengecualian, dan pesan error compiler menunjukkan padanannya:
    - Yang di JS mengembalikan `undefined`, `null`, `-1` atau
      `NaN`/`Invalid Date` mengembalikan `option`.
    - Yang di JS melempar exception mengembalikan `result`, atau `panic`
      untuk pelanggaran kontrak.
    - Satu tipe angka JS dipecah ke `Int`, `Float` dan modul lebar tetap.
    - Callback tidak menerima indeks sebagai argumen kedua, karena fungsi
      Hex tidak bisa dipanggil dengan argumen kurang (reference §5).
      Penggantinya varian `...WithIndex` dan `Array.entries`.
  - (b) Tetap ReScript Core apa adanya.
  - Kalau (a): stdlib §1 prinsip 5 diubah menjadi "names and behaviour
    follow JavaScript; where JS returns undefined, null, -1 or throws, Hex
    returns option or result".
  - **Usulan:** (a).

- **Pertanyaan 1: integer dan float berlebar tetap.**
  - (a) **Satu modul per tipe** (`I8`…`I128`, `U8`…`U128`, `F32`) dengan
    nama yang sama dengan `Int` atau `Float`, dari satu template di
    `lib/std/` yang dibangkitkan compiler untuk setiap lebar.
  - (b) Satu modul generik lewat trait `Num` (mengubah reference §8).
  - **Usulan:** (a).

- **Pertanyaan 2: `Math`.**
  - (a) **Seperti JS:** semua fungsi float ada di `Math` (`Math.sqrt`,
    `Math.floor`, `Math.pi`). `Float.sqrt` dan `Float.pi` dihapus, lalu
    reference §8 dan §10, overview, `examples/m1/shapes.hex` serta test
    yang memakainya diperbarui. Konstanta ditulis huruf kecil (`Math.pi`,
    bukan `Math.PI`), karena nama nilai harus huruf kecil (reference §1).
  - (b) Fungsi float tetap di `Float`, `Math` hanya `min`/`max`/`clamp`.
  - **Usulan:** (a): ini yang pertama dicari orang JS.

- **Pertanyaan 3: angka ke teks.**
  - (a) **Seperti JS:** `Int.toString(n, ~radix=?)`, `Float.toString`,
    `Float.toFixed(x, digits)`, `Float.toPrecision(x, digits)`,
    `Float.toExponential(x, ~digits=?)`. Teksnya sama dengan `Show`, jadi
    `${n}` tetap jalan.
  - (b) Hanya `Show` ditambah format radix/presisi.
  - **Usulan:** (a).

- **Pertanyaan 4: array yang berubah di tempat.** Di JS, `sort`,
  `reverse`, `fill`, `push`, `pop`, `shift` dan `unshift` mengubah array;
  `toSorted`, `toReversed` dan `with` (ES2023) mengembalikan array baru.
  - (a) **Persis JS:** fungsi yang di JS mengubah array, di Hex mengubah
    variabel `let mut` pemanggil lewat mekanisme `Array.push` (D9).
    Memanggilnya pada `let` biasa adalah error yang menyarankan `let mut`
    atau `toSorted`. `Array.sort` sekarang (mengembalikan array baru)
    menjadi `Array.toSorted`, dan contoh di reference §8 diperbarui.
  - (b) Semua mengembalikan array baru (seperti sekarang), dengan nama JS
    yang tidak mengubah (`toSorted`, `toReversed`).
  - **Usulan:** (a).

- **Pertanyaan 5: comparator `sort`.**
  - (a) **Seperti JS, comparator wajib:**
    `xs->Array.toSorted((a, b) => a - b)`, dan urutan bawaan ditulis
    `xs->Array.toSorted(compare)` dengan `compare` dari prelude.
    `sortBy` dihapus. Tanpa comparator, JS mengurutkan sebagai string,
    perilaku yang memang tidak ingin ditiru. `a - b` hanya untuk `int`;
    untuk float dipakai `compare`.
  - (b) Dua nama: `toSorted(xs)` lewat `Ord` dan `toSortedBy(xs, cmp)`.
  - **Usulan:** (a).

- **Pertanyaan 6: indeks negatif dan rentang.**
  - (a) **Seperti JS:** `at` dan `slice` menerima indeks negatif (dihitung
    dari belakang), dan `slice` memotong rentang yang keluar batas tanpa
    panic. `String.slice` tetap panic kalau batasnya jatuh di tengah
    karakter (offset byte, D13). Ini mengubah D12, yang memutuskan panic
    di luar batas. D344 mengubah yang ini: `String.slice` mengembalikan
    `option` (`None` di tengah karakter) dan `String.unsafeSlice` yang
    panic.
  - (b) Tetap panic di luar batas, tanpa indeks negatif.
  - **Usulan:** (a).

- **Pertanyaan 7: operasi bit.** JS memakai operator (`&`, `|`, `^`, `~`,
  `<<`, `>>`, `>>>`).
  - (a) **Fungsi di setiap modul integer:** `bitAnd`, `bitOr`, `bitXor`,
    `bitNot`, `shiftLeft`, `shiftRight` (aritmetik untuk tipe bertanda,
    logis untuk tanpa tanda). Ini sesuai reference §3.
  - (b) Operator JS kecuali `|`, yang sudah dipakai untuk pattern. Ini
    mengubah reference §3, dan hasilnya tetap setengah familiar.
  - **Usulan:** (a).

- **Pertanyaan 8: `Date`.** Spec sekarang hanya punya `Time` dan
  `Duration` gaya Go (stdlib §4). `Time` adalah satu momen dengan jam
  monotonic, dan belum punya tanggal, kalender atau zona.
  - (a) **Modul `Date` dengan nama dan perilaku `Date` JS:**
    - `Date.now()` memberi milidetik (`int`), dan `Date.make()` memberi
      momen sekarang.
    - Getter: `getFullYear`, `getMonth` (0–11, sama seperti JS supaya kode
      hasil port berperilaku sama), `getDate`, `getDay`, `getHours`, …,
      ditambah varian `getUTC…`.
    - Setter mengubah variabel `let mut`, seperti Pertanyaan 4.
    - Kalau tidak ada zona yang disebut, yang dipakai zona lokal dan UTC,
      seperti JS.
    - `Time` dan `Duration` tetap untuk mengukur waktu dan log.
  - (b) Gaya Temporal (JS baru): `Instant`, `PlainDate`, `PlainDateTime`,
    `ZonedDateTime`, bulan 1–12, immutable, dan zona eksplisit. Lebih
    bersih, tetapi lebih sedikit orang JS yang sudah memakainya.
  - (c) Tanpa `Date`: `Time` diperluas dengan field kalender, seperti Go.
  - Waktu lokal butuh membaca database zona waktu sistem, dan Rust std
    tidak punya ini. Jadi perlu crate kecil (mis. `tz-rs`) atau parser
    TZif sendiri (CLAUDE.md: dependency besar ditanyakan dulu).
  - **Usulan:** (a) di `std` (butuh runtime), dengan zona selain lokal dan
    UTC menyusul.

- **Pertanyaan 9: `Array.sum`.** JS tidak punya; orang JS memakai `reduce`.
  - (a) `zero` di trait `Num`, lalu `Array.sum` generik (cocok dengan
    overview).
  - (b) **Per tipe:** `Int.sum`, `Float.sum` (penjumlahan teliti, seperti
    `Math.sumPrecise` di ES2026); overview diubah.
  - (c) Tidak ada; pakai `reduce` seperti di JS.
  - **Usulan:** (b).

- **Pertanyaan 10: `Object`.** Di JS, object dipakai untuk dua hal:
  sebagai struct dan sebagai kamus.
  - **Sebagai struct**, padanannya record, dan yang paling sering dipakai
    sudah sama dengan JS. Tidak ada modul `Object` untuk peran ini:
    - `{...u, id: 99}` (reference §7) menggantikan spread dan
      `Object.assign`.
    - Field opsional (`age?`) dan destructuring `{name, age}` di pattern
      sudah ada.
    - `Object.freeze` dan `structuredClone` tidak perlu, karena data
      immutable dan copy-on-write.
    - `Object.is` digantikan `==` (SameValueZero, §8) dan
      `Float.ieeeEqual`.
    - `Object.keys`/`entries` atas record butuh refleksi, yang baru
      datang setelah v0.1 (reference §8, custom deriving). Sampai saat
      itu, pakai `@deriving(json)` atau fungsi biasa.
  - **Sebagai kamus** (`counts[k] = ...`, `Object.entries`, `key in obj`,
    `delete obj[k]`), padanan JS modern-nya adalah `Map`. `HashMap` Hex
    sudah menyimpan urutan sisip seperti `Map` JS, tetapi namanya
    berbeda:
    - (a) **Hanya `Map` dan `Set` seperti JS:** `HashMap` → `Map` dan
      `HashSet` → `Set`, dengan API `Map`/`Set` JS. Koleksi terurut yang
      persisten (`Map`/`Set` sekarang; `Set` belum dibuat) dan `List`
      dihapus dari `core` (stdlib §3, reference §7). Untuk urutan kunci
      ditulis `m->Map.keys->Array.toSorted(compare)`. Kalau nanti
      dibutuhkan, keduanya bisa menjadi paket resmi.
      - Yang hilang: snapshot murah. Dengan copy-on-write, tulisan
        pertama ke `Map` yang masih dipegang nama lain menyalin seluruh
        isinya (O(n)), sedangkan map persisten hanya O(log n).
      - Pemakai `Map` terurut sekarang: `lib/std/fs.hex` (pengganti `Fs`
        untuk test, stdlib §7), contoh di stdlib §7, overview dan
        reference §8, serta beberapa test.
    - (b) Seperti Rust (hash ditambah terurut, `HashMap` + `BTreeMap`):
      `HashMap` → `Map`, `HashSet` → `Set`, dan yang terurut menjadi
      `SortedMap`/`SortedSet`.
    - (c) Nama modul tetap, hanya nama fungsinya mengikuti JS (`has`,
      `delete`, `size`, `entries`, `forEach`).
  - Pesan error untuk `Object.keys(x)` menunjuk ke `Map.keys` atau ke
    record.
  - **Usulan:** (a).

- **Pertanyaan 11: tuple.** JS tidak punya tuple; ia memakai array
  (`[k, v]` dari `Object.entries`, `const [a, b] = useState()`). Hex punya
  `(a, b)`, dengan destructuring `let (a, b) = ...` dan pattern tuple
  (reference §4, §6).
  - (a) **Tanpa modul `Tuple`:** destructuring sudah sepadan dengan
    `const [a, b] = ...`. Fungsi yang di JS memberi pasangan array
    (`entries`, `zip`, `Map.entries`) memberi tuple. Pesan error untuk
    `let [a, b] = pair` dan `pair[0]` pada tuple menyarankan
    `let (a, b) = pair`.
  - (b) Akses posisi `pair.0`, `pair.1` (seperti Rust dan Swift). Ini
    sintaks baru, jadi mengubah reference.
  - (c) Fungsi `Tuple.first`, `Tuple.second` untuk pipe.
  - **Ambigu di spec, perlu diputuskan sekalian:** reference §6 hanya
    menunjukkan `for x in ...` dengan satu nama. JS menulis
    `for (const [k, v] of m.entries())` dan `([k, v]) => ...`. Usulannya:
    `for (k, v) in m->Map.entries` dan parameter lambda boleh berupa
    pattern tuple (`((k, v)) => ...`), karena tanpa itu tuple terasa
    canggung dipakai.
  - **Usulan:** (a), ditambah pattern tuple di `for` dan parameter
    lambda.

- **Daftar yang diusulkan** (mengikuti usulan di atas; ✓ = sudah ada;
  "bukan JS" = tambahan Hex yang dijanjikan spec atau tidak punya padanan
  JS):
  - **Prelude:** `compare` ✓, `hash` ✓; tidak berubah.
  - **`Int`** (dan `I8`…`I128`, `U8`…`U128` lewat template; `T` adalah
    tipe modulnya). JS: `Number`.
    - Konstanta: `maxValue`, `minValue`.
    - Teks:
      - `parse(s, ~radix=?) -> option<T>` (✓ tanpa radix). Ketat, tidak
        seperti `parseInt` JS: `"42px"` memberi `None`.
      - `toString(n, ~radix=?)`.
    - Aritmetika:
      - `abs`.
      - `pow(n, exp)` untuk `n ** exp` (panic saat overflow).
      - `sum`.
      - Bukan JS: `checkedAdd` ✓, `checkedSub`, `checkedMul`,
        `checkedDiv`, semuanya `-> option<T>`. Versi wrapping tetap
        operator `+%`, `-%` dan `*%`.
    - Bit: `bitAnd`, `bitOr`, `bitXor`, `bitNot`, `shiftLeft`,
      `shiftRight`. Geser di luar `0..lebar-1` → panic.
    - Konversi (reference §2: widening total, narrowing `option`):
      - `Int.toFloat` ✓.
      - Setiap modul lebar tetap punya `toInt` dan `fromInt`. Arah yang
        selalu muat mengembalikan nilai langsung, arah yang bisa tidak muat
        mengembalikan `option` (`I32.fromInt: int => option<i32>`,
        `U64.toInt: u64 => option<int>`).
  - **`Float`** (dan `F32` lewat template). JS: `Number`.
    - Konstanta: `nan` ✓, `infinity`, `epsilon`.
    - Pemeriksaan: `isNaN` ✓, `isFinite`, `isInteger`; bukan JS:
      `ieeeEqual` ✓.
    - Teks:
      - `parse` ✓.
      - `toString`, `toFixed`, `toPrecision`, `toExponential`.
    - Konversi:
      - `toInt -> option<int>`: dipotong ke arah nol, `None` untuk NaN, tak
        hingga, atau di luar batas `int`.
      - `F32.toFloat` dan `F32.fromFloat`.
    - `sum`.
  - **`Math`** (JS: `Math`):
    - Konstanta: `pi`, `e`.
    - Pembulatan: `floor`, `ceil`, `round` (setengah ke arah +∞, persis
      JS: `round(-2.5) = -2`), `trunc`.
    - Lainnya: `abs`, `sign`, `sqrt`, `cbrt`, `pow`, `exp`, `log`,
      `log2`, `log10`, `sin`, `cos`, `tan`, `asin`, `acos`, `atan`,
      `atan2`, `hypot`. Semuanya untuk `float`; untuk `int` ada `Int.abs`
      dan `Int.pow`, dan error tipenya menyarankan keduanya.
    - `min` dan `max: ('a, 'a) => 'a where 'a: Ord`. Hanya dua argumen,
      karena Hex tidak punya spread.
    - Bukan JS: `clamp(x, low, high)`.
    - `Math.random` tidak ada di `core`: angka acak ada di `Crypto`
      (T121, dengan `Crypto.withSeed` untuk test). Pesan error untuk
      `Math.random` menunjuk ke sana.
  - **`Char`** (bukan JS; JS tidak punya tipe karakter):
    - `codePoint(c) -> int`, `fromCodePoint(n) -> option<char>` (seperti
      `codePointAt` dan `String.fromCodePoint`).
    - `toUpperCase`, `toLowerCase`: satu-ke-satu saja.
    - Kategori: `isLetter`, `isDigit` (ASCII 0–9), `isNumeric` (Unicode),
      `isAlphanumeric`, `isWhitespace`, `isUpperCase`, `isLowerCase`,
      `isControl`, `isAscii`.
    - Semua dari `char` milik Rust di runtime.
  - **`String`** (JS: `String`; offset dalam byte, D13, bukan UTF-16 seperti
    JS):
    - `length` ✓ (byte), `chars` ✓ (`[...s]`).
    - `slice` ✓ (aturan Pertanyaan 6), `split` ✓.
    - `trim` ✓, `trimStart`, `trimEnd`.
    - `startsWith` ✓, `endsWith` ✓, `includes`,
      `indexOf -> option<int>`, `lastIndexOf -> option<int>`.
    - `replace`, `replaceAll`, `toUpperCase`, `toLowerCase` (Unicode
      penuh), `repeat`.
    - `padStart`, `padEnd`: panjang target dalam karakter.
    - `fromCodePoint -> option<string>`.
    - Tidak ada `at`/`charAt` (reference §2: tidak ada indeks integer),
      tidak ada `concat` (pakai interpolasi), `localeCompare`,
      `normalize` dan regex.
    - "UTF-8 validation" di stdlib §3 dipenuhi oleh `Bytes.toString`
      (D90).
  - **`Array`** (JS: `Array`):
    - Membuat:
      - `make(n, v)` ✓ (`new Array(n).fill(v)`).
      - `fromInitializer(~length, f)` (`Array.from({length}, f)`).
    - Membaca:
      - `length` ✓, `get` ✓ (reference §7), `at` (negatif dari belakang),
        `entries -> array<(int, 'a)>`.
    - Mengubah `let mut` (D9): `push` ✓, `pop`/`shift -> option<'a>`,
      `unshift`, `sort(xs, cmp)`, `reverse`, `fill`.
    - Mengembalikan baru:
      - `toSorted(xs, cmp)` (pengganti `sort` ✓ dan `sortBy` ✓),
        `toReversed`, `with(xs, i, v)` (D344: `option`; `unsafeWith` panic).
      - `concat` ✓, `slice`, `flat`, `flatMap`, `join` ✓.
    - Menelusuri: `map` ✓, `filter` ✓, `forEach` ✓,
      `reduce(xs, init, f)` ✓, `reduceRight`, `mapWithIndex`,
      `forEachWithIndex`.
      - Urutan argumen `reduce` mengikuti data-first, berbeda dengan
        `reduce(f, init)` di JS.
    - Mencari: `find` ✓, `findIndex`, `findLast`, `findLastIndex`,
      `indexOf`, `lastIndexOf`, `includes`, `some`, `every`.
      - `find…` dan `indexOf` mengembalikan `option`.
      - `includes` memakai SameValueZero, sama dengan JS dan dengan `==`
        di Hex (§8).
    - Bukan JS (stdlib §3): `zip`, `chunk`, `filterMap`.
  - **`Option`, `Result`** (bukan JS; padanan JS-nya `??` dan `?.`):
    - `Option`: `map` ✓, `flatMap` ✓, `getOr` ✓ (`??`), `okOr` ✓,
      ditambah `isSome`, `isNone`, `forEach`, `filter`, `orElse`.
    - `Result`: `map` ✓, `flatMap` ✓, `mapError` ✓, `getOr` ✓, `all` ✓,
      ditambah `isOk`, `isError`, `forEach`.
  - **`Date`** (std, Pertanyaan 8 (a); JS: `Date`):
    - Membuat:
      - `now() -> int` (ms), `make()` (sekarang).
      - `fromTime(ms)` (`new Date(ms)`).
      - `fromString(s) -> option<t>`: hanya ISO 8601; JS memberi
        `Invalid Date`.
      - `local(~year, ~month, ~date=1, ~hours=0, ~minutes=0, ~seconds=0,
        ~milliseconds=0)` (`new Date(y, m, ...)`) dan `utc(...)` dengan
        label yang sama (`Date.UTC`). Namanya tidak `make`, karena Hex
        tidak punya overloading dan `make()` sudah berarti "sekarang".
    - Membaca:
      - `getTime`, `getFullYear`, `getMonth`, `getDate`, `getDay`,
        `getHours`, `getMinutes`, `getSeconds`, `getMilliseconds`.
      - Varian `getUTC…` untuk semua di atas.
      - `getTimezoneOffset`.
    - Mengubah `let mut` (D9): `setTime`, `setFullYear`, `setMonth`,
      `setDate`, `setHours`, `setMinutes`, `setSeconds`,
      `setMilliseconds`, dan varian `setUTC…`. Nilai yang lewat batas
      dinormalkan seperti JS: `setDate(32)` pindah ke bulan berikutnya,
      jadi `d->Date.setDate(Date.getDate(d) + 1)` menambah satu hari.
    - Teks:
      - `toISOString` (UTC, milidetik); `Show` memakai bentuk yang sama.
      - Tidak ada `toLocale…` (tanpa `Intl`).
    - Eq, Ord dan Hash menurut waktunya. Selisih ditulis
      `Date.getTime(a) - Date.getTime(b)`.
    - `Time.toDate(t)` menghubungkan keduanya.
  - **`Map`** (Pertanyaan 10 (a); sekarang `HashMap`; JS: `Map`). Urutan
    sisip; kunci butuh `Hash` dan `Eq`.
    - Membuat: `make()` ✓ (`new Map()`), `fromEntries(array<('k, 'v)>)`
      (sekarang `fromArray` ✓).
    - Membaca: `get -> option<'v>` ✓, `has`, `size` (sekarang
      `length` ✓), `keys` ✓, `values` ✓, `entries`, `forEach`.
    - Mengubah `let mut` (D9): `set` ✓, `delete -> bool` (sekarang
      `remove` ✓), `clear`.
  - **`Set`** (sekarang `HashSet`; JS: `Set`):
    - `make()` ✓, `fromArray` ✓, `add` ✓, `has` ✓, `delete` (sekarang
      `remove` ✓), `clear`, `size` (sekarang `length` ✓), `values`
      (sekarang `toArray` ✓), `forEach`.
    - Seperti ES2025: `union`, `intersection`, `difference`,
      `isSubsetOf`.
  - **Dihapus dari `core`:** `Map`/`Set` terurut yang sekarang, dan `List`.
  - **`Bool`, `unit`:** tidak ada modul.
  - **Tidak ada modul `Object` dan `Tuple`** (Pertanyaan 10 dan 11).
  - **Di luar draf ini:** `Iter` dan `Bytes`, lewat keputusan terpisah
    dengan prinsip yang sama.

- **Usulan:** (a) untuk Pertanyaan 0–8, 10 dan 11, dan (b) untuk
  Pertanyaan 9, dengan daftar di atas. Kalau disetujui:
  - stdlib §1, §3 dan §4, reference §2, §7, §8 dan §10, overview, contoh
    dan test yang memakai `Float.sqrt`, `Float.pi`, `Array.sort`,
    `sortBy`, `HashMap`, `HashSet`, `Map` serta `Set` diperbarui; reference
    §6 menambah pattern tuple di `for` dan parameter lambda.
  - Pekerjaannya masuk `docs/plan-m5.md` sebagai tugas baru: template
    lebar tetap dan bit, `Math`/`Float`/`Char`, `String`, `Array`,
    `Option`/`Result`, `Map`/`Set`, pattern tuple, `Date`.
- **Keputusan:** semua usulan: (a) untuk Pertanyaan 0–8, 10 dan 11, (b)
  untuk Pertanyaan 9, dengan daftar di atas. Hanya `Map` dan `Set` seperti
  JS; `Map`/`Set` terurut dan `List` dihapus dari `core`.
- **Status:** diputuskan (Damaera, 2026-11-13)

## [2026-11-14] D95. Sisa M5 mengikuti Node (`Crypto`, `Tls`, `Http.fetch`, `Sql`)
- **Konteks:** D94 menyamakan F1 dengan Node. Saat rencana M5 ditulis
  ulang, empat modul M5 lain ternyata juga punya padanan di Node atau web:
  - `node:crypto` untuk `Crypto`;
  - `node:tls` untuk `Tls`;
  - WHATWG `fetch` untuk `Http.fetch`;
  - `node:sqlite` dan `pg` untuk `Sql`.
  Modul lain tetap sesuai spec, karena tidak punya padanan langsung atau
  memang sengaja mengikuti Go: `Html`, `Attr`, `Htmx`, `Bench`, fuzz,
  `Flag` dan `hex prof` (stdlib §7: testing mengikuti Go). Prinsip D94
  tetap berlaku: tanpa callback atau event, error bertipe, dan `option`
  atau `result` sebagai ganti `null` atau throw.

- **Pertanyaan 1: `Crypto`.**
  - (a) **Nama Node:**
    - **Hash:** `Crypto.hash(Sha256, data) -> bytes`, seperti
      `crypto.hash`. Untuk data yang datang bertahap,
      `Crypto.createHash(Sha256)` dipakai dengan `let mut`: `update`
      mengubah di tempat, lalu `digest`. Algoritma ditulis sebagai variant
      (`Sha256 | Sha512`), bukan string.
    - **HMAC:** `Crypto.createHmac(Sha256, key)` dengan `update` dan
      `digest`, plus `Crypto.hmac(Sha256, key, data)` sekali jalan.
    - **Random:** `randomBytes(n)`, `randomInt(min, max)`, `randomUUID()`.
    - **Perbandingan:** `timingSafeEqual(a, b) -> bool`. Panjang yang
      berbeda memberi `false`, tidak melempar error seperti di Node.
    - **`pbkdf2`:** `pbkdf2(password, salt, ~iterations, ~keylen,
      ~digest)`, dibutuhkan SCRAM di `hex/postgres`. Belum ada di
      stdlib §6, jadi ditambahkan.
    - **AES-GCM:** `createCipheriv` + `getAuthTag` di Node mudah salah
      pakai. Gantinya bentuk sekali jalan:
      - `Crypto.createSecretKey(bytes)`;
      - `Crypto.encrypt(key, data, ~additionalData=?)` membuat IV acak
        dan mengembalikan IV, ciphertext dan tag dalam satu `bytes`;
      - `Crypto.decrypt(...) -> result<bytes, cryptoError>`.
    - **Ed25519:** `generateKeyPair(Ed25519)` memberi
      `{publicKey, privateKey}`; `sign(data, privateKey)`;
      `verify(data, publicKey, signature) -> bool`; dan
      `createPrivateKey`/`createPublicKey` dari PEM (`result`).
    - **Test:** `Crypto.withSeed` tetap seperti di spec.
  - (b) Nama pendek sendiri (`Crypto.sha256(b)`, `Crypto.hmacSha256`).
  - **Usulan:** (a).

- **Pertanyaan 2: `Tls`.** Bagian yang sama untuk kedua opsi:
  - **Klien:** `Tls.connect(~host, ~port, ~servername=?, ~ca=?,
    ~alpnProtocols=?, ~socket=?)` memberi `Tls.Socket`, dengan `read`,
    `write` dan `end` seperti `Net.Socket`, plus `alpnProtocol` dan
    `getPeerCertificate`. `~socket` meng-upgrade `Net.Socket` yang sudah
    terbuka, seperti `tls.connect({socket})`; Postgres membutuhkannya.
  - **Server:**
    - `Tls.createSecureContext(~key, ~cert, ~ca=?)` dari teks PEM;
    - `Tls.fromFiles(cert, key)` tetap ada sebagai singkatan (contoh di
      stdlib §5);
    - `Tls.serve(handler, ~port, ~context)`, seperti `tls.createServer`;
    - `Http.serve(app, ~port, ~tls)`.
  Yang dipilih di sini hanya cara mematikan verifikasi sertifikat:
  - (a) **Nama Node, `~rejectUnauthorized=false`,** dan peringatan
    dicetak sekali ke stderr, seperti Node untuk
    `NODE_TLS_REJECT_UNAUTHORIZED=0`.
  - (b) Nama yang jelas berbahaya (`~dangerouslySkipVerification=true`),
    sesuai aturan "Keamanan lebih dulu" di rencana M5.
  - **Usulan:** (a). Orang Node langsung mengenalinya, dan peringatannya
    tetap terlihat.

- **Pertanyaan 3: `Http.fetch`.**
  - (a) **WHATWG `fetch`:**
    - `Http.fetch(url, ~method=?, ~headers=?, ~body=?, ~redirect=?,
      ~timeout=?) -> result<Http.Response.t, httpError>`.
    - Status 4xx/5xx tetap `Ok`, dicek lewat `ok`, seperti JS. `Error`
      hanya untuk kegagalan jaringan, TLS, timeout atau redirect.
    - **`Http.Response`:** `status`, `ok`, `statusText`, `url`,
      `redirected` dan `headers`, dibaca dengan `Http.Headers.get ->
      option` (tidak peka huruf besar-kecil), `has` dan `entries`. Body
      dibaca dengan `text`, `json` dan `bytes`.
    - **`~headers`:** array pasangan, bentuk yang juga diterima JS.
    - **`~body`:** `Text(string) | Bytes(bytes) | Json(Json.t) |
      Form(Url.SearchParams.t)`. Content-type diisi seperti JS (`Json`
      memakai `application/json`).
    - **`~redirect`:** `Follow | Manual | Error`, dengan batas 20.
    - **Pembatalan:** lewat pembatalan task, dan `~timeout` menggantikan
      `AbortSignal.timeout`.
  - (b) Seperti rencana lama: `Http.Response.header`, `text`, `bytes`,
    `json`, dengan nama sendiri.
  - **Usulan:** (a).

- **Pertanyaan 4: `Sql`.**
  - (a) **Nama dari `node:sqlite` dan `pg`:**
    - `Sql.query(db, sql, params) -> result<array<'row>, sqlError>`,
      seperti `pool.query` di pg;
    - `Sql.get -> result<option<'row>, sqlError>`, baris pertama;
    - `Sql.run` memberi `{changes, lastInsertRowid: option<int>}`;
    - `Sql.exec(db, sql)` untuk banyak statement tanpa parameter;
    - `Sql.prepare` memberi statement dengan `query`, `get` dan `run`
      yang sama;
    - `Sql.transaction(db, f)`, seperti better-sqlite3.
    - Placeholder mengikuti driver (`?` di SQLite, `$1` di Postgres),
      seperti library Node, tanpa ditulis ulang.
    - Bentuk parameter dan aturan `@deriving(sql)` tetap diputuskan di
      T131 dan T132.
  - (b) Hanya `Sql.query` dan `Sql.exec` seperti spec sekarang.
  - **Usulan:** (a).
- **Keputusan:**
  - **`Crypto`:** (b), nama pendek sendiri:
    - `sha256`, `sha512`, `hmacSha256`, `hmacSha512`, dan
      `pbkdf2Sha256(password, salt, ~iterations, ~length)`, semuanya
      dari `bytes` ke `bytes`, sekali jalan, tanpa bentuk bertahap di M5;
    - `randomBytes(n)`, `randomInt(min, max)`, `uuid()`;
    - `equal(a, b)`, perbandingan constant-time; panjang yang berbeda
      memberi `false`;
    - AES-256-GCM: `generateKey()` dan `key(bytes) -> result`, lalu
      `seal(key, data, ~additionalData=?)`, yang menaruh IV acak di
      depan, dan `open(key, sealed) -> result<bytes, cryptoError>`;
    - Ed25519: `ed25519KeyPair()`, `ed25519PrivateKey(bytes)` dan
      `ed25519PublicKey(bytes)` (`result`), `sign(privateKey, data)`,
      dan `verify(publicKey, data, signature) -> bool`;
    - `withSeed` tetap.
  - **`Tls`:** (a), `~rejectUnauthorized=false` dengan peringatan sekali
    di stderr.
  - **`Http.fetch`:** (a), WHATWG `fetch`.
  - **`Sql`:** bukan (a) atau (b), melainkan gaya Turso
    (`@libsql/client`):
    - `Sql.execute(db, sql, args) -> result<Sql.resultSet, sqlError>`,
      dengan `ResultSet` berisi `columns`, `rowsAffected` dan
      `lastInsertRowid: option<int>`;
    - `Sql.rows(rs) -> result<array<'row>, sqlError>` memetakan baris
      ke record lewat `@deriving(sql)`;
    - `Sql.executeMultiple(db, sql)` untuk banyak statement tanpa
      argumen;
    - `Sql.batch(db, statements)` menjalankan beberapa statement dalam
      satu transaksi;
    - `Sql.transaction(db, tx => ...)` di-rollback saat `Error` atau
      panic.
    Argumen ditulis `[Sql.Int(id), Sql.Text(name)]`. Placeholder
    mengikuti driver.
- **Status:** diputuskan (Damaera, 2026-11-14)

## [2026-11-14] D98. Menerima satu nilai dari `Channel`
- **Konteks:** reference §12 hanya memberi `Channel.bounded`, `send` dan
  `for x in rx`. Tidak ada cara menerima satu nilai saja, padahal pola
  request-reply (seperti `GenServer.call` di Elixir) butuh itu: task
  mengirim pesan berisi channel balasan, lalu menunggu satu jawaban.
  Sekarang hanya bisa ditulis dengan `for v in reply { ...; break }`.
  `Shared.modify` cukup untuk state, tetapi tidak untuk actor yang
  melakukan io (misalnya satu koneksi ke perangkat). `lib/std/channel.hex`
  sudah punya `receive: receiver<'a> => option<'a>` yang dipakai `for`,
  tetapi tidak `pub`. `select` dan `bounded(0)` dijadwalkan setelah v0.1
  (D57, plan-m5).
- **Opsi:**
  - (a) **`pub let receive: receiver<'a> => option<'a>`.** Menunggu nilai
    berikutnya; `None` kalau semua sender sudah dilepas. Pasangan `send`,
    seperti `v, ok := <-ch` di Go. Batas waktu lewat
    `Task.timeout(~ms, () => rx->Channel.receive)`, tanpa API baru.
  - (b) Seperti (a), ditambah `tryReceive: receiver<'a> => option<'a>`
    yang tidak menunggu. Tetapi `None` jadi punya dua arti (kosong atau
    sudah berakhir), dan polling mendorong loop sibuk.
  - (c) Tidak ditambah sekarang; tunggu `select` setelah v0.1.
- **Contoh (a):**
  ```rescript
  type msg = Add(int) | Get(Channel.sender<int>)

  let counter = (inbox: Channel.receiver<msg>) => {
    let mut n = 0
    for m in inbox {
      switch m {
      | Add(k) => n = n + k
      | Get(reply) => reply->Channel.send(n)
      }
    }
  }

  let get = (tx: Channel.sender<msg>): option<int> => {
    let (reply, answer) = Channel.bounded(1)
    tx->Channel.send(Get(reply))
    answer->Channel.receive
  }
  ```
- **Usulan:** (a). Fungsinya sudah ada di stdlib, hanya dibuka; namanya
  pasangan `send`; dan (b) maupun `select` bisa ditambah nanti tanpa
  merusak kode lama.
- **Keputusan:** (a), di M6 (`docs/plan-m6.md`, T193). `receive` yang
  sudah ada dibuka apa adanya, termasuk perilakunya saat task dibatalkan.
  Batas waktu lewat `Task.timeout`, yang memberi
  `result<option<'a>, taskError>`: `receive` yang sedang menunggu
  dibatalkan tanpa kehilangan nilai, dan balasan yang datang terlambat
  dibuang karena receiver-nya sudah dilepas (D49).
- **Status:** diputuskan (Damaera, 2026-11-15)

## [2026-11-14] D99. Mengirim ke `Channel` tanpa menunggu
- **Konteks:** pubsub dibangun dari `Shared` berisi sender per subscriber,
  dan `publish` mengirim ke setiap sender. `Channel.send` menunggu selama
  channel penuh (reference §12), jadi satu subscriber yang lambat menahan
  `publish` dan semua subscriber lain. Pubsub biasanya membuang pesan
  untuk subscriber yang tertinggal, atau memutusnya. Selain itu, sender
  milik subscriber yang receiver-nya sudah dilepas tetap ada di daftar:
  `send` membuang nilainya tanpa memberi tahu (D49), dan tidak ada cara
  mengetahui channel sudah ditutup. Runtime sudah membedakan kedua
  keadaan itu di `send` (`hex-runtime/src/channel.rs`: `receivers == 0`
  dan `items.len() < room`). Terkait D98 (`receive`).
- **Opsi:**
  - (a) **`trySend: (sender<'a>, 'a) => result<unit, sendError>`** dengan
    `type sendError = Full | Closed`. Tidak pernah menunggu. `Full`:
    antrean penuh, nilainya tidak dikirim. `Closed`: semua receiver sudah
    dilepas, jadi publisher bisa menghapus subscriber itu dari daftar.
    Seperti `try_send` di crossbeam dan Tokio.
  - (b) `trySend` yang memberi `bool` (terkirim atau tidak). Lebih kecil,
    tetapi penuh dan tertutup tidak bisa dibedakan, jadi masalah sender
    yang tertinggal di daftar tetap ada.
  - (c) Aturan saat penuh dipilih ketika channel dibuat:
    `Channel.bounded(n, ~whenFull=Wait | DropNewest | DropOldest)`. `send`
    tetap satu, tetapi perilakunya tersembunyi di tempat channel dibuat,
    dan `Closed` tetap tidak terlihat.
  - (d) Channel broadcast bawaan (`Channel.broadcast(n)`, seperti
    `tokio::sync::broadcast`, dengan receiver yang tertinggal melewatkan
    pesan). Pubsub jadi satu baris, tetapi API-nya jauh lebih besar.
  - (e) Tidak ditambah sekarang; tunggu `select` dengan cabang default
    setelah v0.1.
- **Contoh (a):**
  ```rescript
  pub let publish = (ps: t<'a>, msg: 'a) => {
    let state = ps->Shared.get
    for (id, tx) in state.subs->Map.entries {
      switch tx->Channel.trySend(msg) {
      | Ok() => ()
      | Error(Full) => Log.warn(`subscriber ${id} is behind; message dropped`)
      | Error(Closed) => unsubscribe(ps, id)
      }
    }
  }
  ```
- **Usulan:** (a). Menutup kedua masalah sekaligus, runtime sudah punya
  kedua keadaan itu, dan `send` yang menunggu tetap sama. (c) atau (d)
  bisa ditambah di atasnya nanti tanpa merusak kode lama.
- **Keputusan:** (a), di M6 (`docs/plan-m6.md`, T193), dengan rincian
  ini:
  - tipenya `pub type channelError = Full | Closed` di modul `Channel`,
    mengikuti nama error lain di stdlib (`taskError`, `fsError`), bukan
    `sendError`;
  - nilai yang tidak terkirim tidak dikembalikan di dalam error, berbeda
    dengan `TrySendError<T>` di Rust: nilainya dibagi dan immutable, jadi
    pemanggil masih memegangnya;
  - kalau channel sudah tertutup dan juga penuh, hasilnya `Closed`, sama
    dengan urutan pemeriksaan di `send`;
  - `send` tidak berubah: tetap menunggu, dan tetap membuang nilai tanpa
    memberi tahu kalau channel sudah tertutup (D49).
- **Status:** diputuskan (Damaera, 2026-11-15)

## [2026-11-14] D101. Web interaktif: htmx dan Alpine bertipe di M5, island WASM di M6, tanpa `Http.live`
- **Catatan 2026-11-20:** bagian Alpine (dihapus di M6) dan island WASM
  (dibatalkan) digantikan D133; `Http.live` tetap dihapus.
- **Konteks:** stdlib §5 memberi tiga tingkat interaktivitas: HTML over
  the wire (htmx atau Alpine, v0.1), `Http.live` (setelah v0.1), dan
  island yang ditulis di ReScript atau TypeScript. Tujuannya app web yang
  bertipe dari SQL sampai HTML dan ditulis dalam Hex saja. Ada tiga
  masalah:
  - ekspresi Alpine adalah string JS di atribut (`x-on:click="open =
    !open"`), jadi compiler tidak mengeceknya;
  - `Http.live` paling berat di server: satu WebSocket dan satu state per
    pengunjung, reconnect, dan satu perjalanan jaringan untuk setiap klik;
  - island di ReScript atau TypeScript berarti bahasa kedua, dan props
    di batasnya dicek dengan tangan.
- **Eksperimen ukuran WASM (2026-11-14):** Hex belum punya backend wasm,
  jadi dibuat prototipe di Rust `no_std` yang meniru keluaran Hex:
  reference counting tanpa GC, monomorphization, panic menghentikan
  island, allocator size-class sendiri, vdom dengan diff dan keyed list,
  jembatan DOM lewat import, dan `Json.parse` untuk props. Dua island
  (Counter, dan Todo dengan keyed list, input dan filter) dicoba di
  browser dan jalan. Prototipe tidak masuk repo. Hasil
  (`wasm32-unknown-unknown`, `opt-level = "z"`, LTO, tanpa `wasm-opt`):

  | Build | raw | gzip | brotli |
  | --- | --- | --- | --- |
  | Counter | 14,5 KB | 6,6 KB | 6,0 KB |
  | Todo | 20,7 KB | 9,2 KB | 8,3 KB |
  | Counter + Todo, satu modul | 26,9 KB | 10,3 KB | 9,1 KB |
  | Sama, plus satu `Float.toString` lewat `core::fmt` | 63,6 KB | 32,7 KB | 29,7 KB |
  | Glue JS | 1,8 KB | 0,9 KB | |

  - Sebagian besar ukuran adalah bagian bersama (allocator, vdom, JSON);
    island tambahan hanya beberapa KB. Satu modul wasm per app lebih
    hemat daripada satu modul per island.
  - Format float lewat `core::fmt` menambah sekitar 36 KB. Runtime island
    harus punya format dan parse float sendiri yang kecil, tanpa
    `core::fmt`.
  - Belum diukur: keluaran compiler Hex yang sebenarnya (`tailcc` dan
    `musttail` butuh proposal tail-call wasm), `wasm-opt`, dan hydration
    dari HTML hasil SSR. Tidak diharapkan mengubah kesimpulan.
  - Cranelift tidak menghasilkan wasm; island dibuild lewat LLVM 19.
- **Opsi:**
  - (a) M5: htmx dan Alpine, keduanya bertipe lewat Hex. M6: island yang
    ditulis dalam Hex dan dikompilasi ke WASM. `Http.live` dihapus.
  - (b) Seperti spec sekarang: `Http.live` setelah v0.1, island di
    ReScript atau TypeScript.
  - (c) Island WASM langsung di M5.
- **Usulan:** (a). Ukurannya jauh di bawah batas 50 KB gzip, tetapi
  backend wasm dan runtime-lite adalah pekerjaan besar yang tidak perlu
  menahan M5.
- **Rincian (a):**
  - **M5 (T128):** `Html`, `Attr`, `Htmx`, ditambah modul `Alpine`
    bertipe. Pengguna tidak menulis ekspresi JS: `Alpine.state(v)` memberi
    `Alpine.var<'a>`, dan atribut dibuat dari kosakata kecil yang bertipe
    (misalnya `toggle` untuk `var<bool>`, `model` untuk `var<string>`,
    `show`, `set`, `class`). Yang tidak tercakup ditulis lewat
    `Alpine.unchecked(expr)`, yang namanya terlihat waktu review. `Htmx`
    menerima route dan id target sebagai nilai, bukan string bebas. Daftar
    persisnya ditulis di T128.
  - **M6:** island WASM. Modul `@client` dengan `init`, `update` dan
    `view` seperti Elm; props bertipe yang dicek di kedua sisi; panggilan
    ke server lewat `Cmd` (Hex tanpa async/await); modul `@client` tidak
    boleh memakai `Sql`, `Fs`, `Net` dan `Task` (error dari compiler);
    SSR lalu hydrate; satu modul wasm per app. Target ukuran app biasa di
    bawah 50 KB gzip, dijaga dengan bench ukuran.
  - **`Http.live` dihapus** dari spec dan roadmap. WebSocket tetap ada
    sebagai fitur sendiri setelah v0.1.
- **Yang harus diubah:** stdlib §5 (tabel tingkat interaktivitas, contoh
  live view, dan pertanyaan `Http.live` di §9), roadmap (M6 dan
  "Setelahnya"), serta plan-m5 (T128 ditambah `Alpine`, dan daftar
  "Setelah v0.1").
- **Keputusan:** (a), sesuai rincian di atas.
- **Status:** diputuskan (Damaera, 2026-11-14)

## [2026-11-14] D102. SQL bertipe yang ditulis dalam Hex: `@deriving(table)` dan `Query`
- **Konteks:** tujuannya app web yang bertipe dari SQL sampai HTML (D101).
  `Sql` di M5 mengikuti klien Turso (D95): `Sql.execute` menerima string
  SQL, dan baris dibaca lewat `@deriving(sql)`. Jadi nama kolom, tipe
  parameter dan nullability tidak dicek compiler. Yang diinginkan: schema
  dan query ditulis sebagai Hex biasa, lalu saat build menjadi string SQL.
  Migration tidak ditulis tangan; yang diubah hanya definisi tabel,
  seperti Drizzle.
- **Opsi:**
  - (a) String SQL yang dicek saat build terhadap database, seperti
    `query!` di sqlx. Butuh database saat build, atau cache.
  - (b) File `.sql` menjadi modul bertipe, seperti sqlc. Schema tetap
    ditulis sebagai migration SQL.
  - (c) Bahasa query sendiri, seperti EdgeQL atau PRQL.
  - (d) **Schema dan query ditulis dalam Hex.** Tabel adalah record dengan
    `@deriving(table)`. Query memakai fungsi koleksi `Query.*` dengan
    lambda biasa, dan compiler menerjemahkan rangkaiannya ke SQL saat
    build, seperti LINQ di C# dan Quill di Scala. Migration dibuat oleh
    generator dari perubahan tabel, seperti `drizzle-kit generate`.
- **Usulan:** (d). Satu bahasa dari schema sampai eksekusi; tipe hasil,
  nullability dan join diketahui compiler tanpa database saat build;
  bukan makro buatan pengguna, tetapi derive bawaan, sejalan dengan
  reference "Deriving".
- **Contoh (d):**
  ```rescript
  type status = Active | Deleted

  @deriving(table)
  @table.name("users")
  type user = {
    @table.primary @table.uuid id: string,
    @table.maxLength(12) name?: string,
    status?: status,
  }

  @deriving(table)
  @table.name("orders")
  type order = {
    @table.primary @table.uuid id: string,
    @table.references(user) userId: string,
    total: int,
    createdAt: Date.t,
  }

  type orderRow = {id: string, total: int, user: option<user>}

  let recentOrders = (~userId: string) =>
    orders
    ->Query.filter(o => o.userId == userId)
    ->Query.sortBy(o => o.createdAt, Desc)
    ->Query.take(20)
    ->Query.map(o => {
      id: o.id,
      total: o.total,
      user: users->Query.find(u => u.id == o.userId),
    })

  let list = db->Query.all(recentOrders(~userId))?   // result<array<orderRow>, Sql.error>
  ```
  menjadi, untuk Postgres:
  ```sql
  select o.id, o.total, u.id, u.name, u.status
  from orders o left join users u on u.id = o.user_id
  where o.user_id = $1 order by o.created_at desc limit 20
  ```
- **Rincian (d):**
  - **Tabel.** `@deriving(table)` membuat nilai tabel bertipe
    `Query.table<user>`, bernama sama dengan `@table.name` (`users`);
    tanpa `@table.name`, nama tabel dan nilainya sama dengan nama tipe,
    tanpa menebak bentuk jamak. Record itu sendiri adalah tipe baris.
    Atribut field memakai namespace, seperti `@json.*`:
    `@table.primary`, `@table.uuid`, `@table.default(v)`,
    `@table.unique`, `@table.maxLength(n)`, `@table.column(name)` dan
    `@table.references(t)` (dengan `~onDelete`). Field opsional (`name?`)
    adalah kolom nullable dan dibaca sebagai `option`.
  - **Tipe kolom.** `int` menjadi `bigint` (SQLite `integer`), `float`
    `double precision` (`real`), `string` `text` (`varchar(n)` dengan
    `maxLength`; di SQLite `check (length(..) <= n)`), `bool` `boolean`
    (`integer`), `bytes` `bytea` (`blob`), `Date.t` `timestamptz`.
    Varian tanpa data disimpan sebagai teks nama konstruktornya dengan
    `check`. Varian yang membawa data dan record bersarang adalah error
    di v1.
  - **Insert.** Bentuk insert berbeda dari bentuk baris: field dengan
    `@table.uuid`, `@table.default` atau `?` boleh tidak diisi. Derive
    membuat tipe insert sendiri, dipakai oleh `Query.insert(users, {name:
    "Ana"})`, yang mengembalikan baris lengkap (`returning`).
  - **Query.** `Query.filter`, `sortBy` (`Asc`, `Desc`), `take`, `skip`,
    `map`, `find`, `first`, `count`, `exists`, `insert`, `update` dan
    `delete`. Nilai `query<'a>` tidak menjalankan apa pun; yang
    menjalankan adalah `db->Query.all`, `Query.first` dan `Query.run`,
    yang memakai `Sql.execute` dari M5 di bawahnya dan memberi `result<_,
    Sql.error>`.
  - **Penerjemahan lambda.** Lambda di `Query.*` dicek tipenya seperti
    biasa (LSP dan pesan error tetap jalan), lalu diterjemahkan, tidak
    dijalankan. Yang bisa diterjemahkan: akses field, `==`, `!=`, `<`,
    `<=`, `>`, `>=`, `&&`, `||`, `!`, aritmetika, literal, dan fungsi
    yang dikenal (`String.startsWith`, `endsWith` dan `includes` menjadi
    `like` dengan escape; `String.toLowerCase` menjadi `lower`;
    `Option.isNone` dan `isSome` menjadi `is null`). Variabel dari luar
    lambda menjadi parameter, tidak pernah disambung ke string. Yang lain
    adalah error yang menunjuk ekspresinya, misalnya: "`formatPrice`
    tidak bisa dijalankan di database; panggil setelah `Query.all`".
  - **Semantik Hex dijaga.** `==` pada `option` menjadi `is not distinct
    from`, dan `None` diurutkan paling akhir (`nulls last`), seperti
    urutan Hex.
  - **Statis dan dinamis.** Kalau seluruh rangkaian terlihat di satu
    fungsi, SQL-nya konstanta yang dibuat saat build. Kalau query
    disusun bersyarat (`if` lalu `Query.filter`), SQL dirakit saat jalan
    dari potongan yang sudah dikompilasi; tetap bertipe dan tetap
    memakai parameter.
  - **Join eksplisit.** Tidak ada navigasi ajaib seperti `o.user.name`.
    `Query.find` di dalam `map` menjadi `left join` dan memberi
    `option<'a>`. Di v1 kondisinya harus `==` terhadap kolom primary atau
    unique; yang lain adalah error, karena butuh `lateral` yang tidak ada
    di SQLite. Kalau kolomnya tidak opsional dan punya
    `@table.references`, database menjamin barisnya ada, jadi hasilnya
    `inner join` dan bertipe `'a`. `Query.filter` di dalam `map` (satu ke
    banyak) dijalankan sebagai query kedua dengan `in (...)`, tanpa N+1;
    ini menyusul setelah v1.
  - **Migration.** Hanya definisi tabel yang diubah. `hex db generate`
    membandingkan tabel dengan snapshot yang di-commit dan menulis file
    migration baru; `hex db migrate` menjalankannya dengan tabel riwayat;
    `hex db push` langsung menyamakan database untuk development. Rename
    tidak bisa dibedakan dari hapus lalu tambah, jadi generator bertanya,
    dan `--rename old=new` untuk CI. Perubahan yang membuang data butuh
    konfirmasi. File migration boleh diubah tangan untuk mengisi data.
  - **Dialek.** Postgres dan SQLite di v1, MySQL menyusul. SQL dibuat
    untuk dialek yang ditulis di `hex.toml` (`[db] dialects`), dan
    dipilih saat jalan dari driver `Sql.t` (D87).
  - **Jalan keluar.** `Sql.execute` dengan `@deriving(sql)` tetap ada
    untuk query yang belum tercakup.
- **Pertanyaan terbuka:**
  - nama tipe insert yang dibuat derive;
  - `@table.*` atau atribut pendek (`@primary`);
  - penyimpanan `Date.t` di SQLite (teks ISO atau angka milidetik);
  - collation untuk perbandingan dan urutan `string`;
  - milestone: ukurannya setara satu milestone, sesudah M5 (M6 bersama
    island, atau sesudahnya). **Dijawab:** M6, bersama island dan sisa
    stdlib (Damaera, 2026-11-14; `docs/plan-m6.md`, F6).
- **Keputusan:** (d), sesuai rincian di atas, dengan jawaban ini:
  - **Atribut** memakai namespace: `@table.primary`, `@table.uuid`,
    `@table.references` dan seterusnya, seperti `@json.*`. Aturan yang
    sama berlaku untuk route di D109 (`@route.get`).
  - **Tipe insert** diberi akhiran: `type user` membuat `userInsert`, dan
    `type t` di modul `User` membuat `insert`.
  - **`Date.t` di SQLite** disimpan sebagai teks ISO 8601 UTC dengan
    milidetik (`"2026-11-14T10:00:00.000Z"`), seperti `Date.toISOString`.
    Di Postgres `timestamptz`.
  - **Collation per byte, seperti Hex.** Kolom string dibuat dengan
    `collate "C"` di Postgres (SQLite memakai `BINARY`), jadi
    perbandingan dan urutan `Query` sama dengan `Array.toSorted` dan
    index tetap terpakai. Urutan menurut bahasa nanti lewat
    `@table.collate(...)` per kolom, setelah v1.
  - **Dampak ke M5:**
    - `Sql.t` (T131) memberi tahu dialeknya, sebagai
      `Sql.dialect(db): Sql.dialect`, supaya `Query` di M6 bisa memilih
      SQL yang tepat;
    - `@deriving(sql)` (T132) memakai aturan kolom yang sama dengan
      `@deriving(table)`: tipe dasar, `option` sebagai `null`, `Date.t`
      seperti di atas, dan varian tanpa data sebagai teks nama
      konstruktornya.
- **Yang harus diubah:** reference "Deriving" (`@deriving(table)` dan
  atribut `@table.*`), stdlib §6 (`Query` di atas `Sql`), overview
  (perintah `hex db`), dan roadmap. Spec belum diperbarui (T154).
- **Status:** diputuskan (Damaera, 2026-11-14). **Sebagian digantikan
  D140 (2026-11-20):** `[db] dialects` dan pilihan dialek saat jalan
  tidak ada lagi (dialek dari tipe database, `Sql.t<'d>`); tabel
  dikelompokkan dalam skema di kode, dengan `migrations/<nama>/` dan
  `Query.migrate`

## [2026-11-14] D103. Doc comment `/** */`, dan contoh di setiap item stdlib
- **Konteks:** reference §1 menjadikan `///` doc comment yang menempel ke
  item berikutnya. Bentuknya menyalin Rust, sedangkan sintaks Hex mengikuti
  ReScript. `///` dan `//` hanya beda satu karakter, dan paragraf harus
  mengulang penanda di setiap baris. ReScript dan JavaScript memakai blok
  `/** */`. Stdlib ReScript (`packages/@rescript/runtime/Stdlib_Array.resi`)
  menaruh deskripsi dan contoh di dalam komentar itu: baris pertama
  menyebut pemanggilan dalam backtick, lalu kalimat apa yang fungsi itu
  lakukan, lalu `## Examples` dengan kode berpagar. Contoh ditulis dari
  luar modul (`someArray->Array.length == 2`). Dokumen modul di awal file
  memakai `/***`.
- **Opsi:**
  - (a) **`/** */` menggantikan `///`.** `///` kembali menjadi komentar
    baris biasa, sama seperti `//`. `/* */` tetap komentar blok yang boleh
    bersarang dan bukan dokumentasi. Doc menempel ke item berikutnya,
    termasuk di atas decorator, seperti `///` sekarang. Teksnya boleh
    beberapa baris tanpa mengulang penanda. `///` yang ditulis langsung di
    atas item memberi error yang menyarankan `/** */`, supaya dokumentasi
    tidak hilang diam-diam. Hover dan `hex doc` menampilkan teksnya tanpa
    `/**` dan `*/`, termasuk contohnya.
  - (b) Tetap `///`.
- **Bentuk stdlib, seperti ReScript:** setiap item `pub` di `lib/std`
  wajib punya `/** */` dengan deskripsi dan contoh. Helper privat tidak
  wajib. Baris pertama menyebut pemanggilan dalam backtick. Kalau
  perilakunya sama dengan JS atau Node, boleh ada tautan. Contoh duduk di
  bawah `## Examples`, dalam pagar bertanda `hex`, ditulis dari luar modul
  dan dicek dengan `==`. Dokumen modul di awal file memakai `/***`.
  Contoh di komentar ini untuk hover dan `hex doc`; ia tidak menggantikan
  fungsi `example` yang dijalankan `hex test`.
- **Contoh:**
  ````hex
  /**
  `length(xs)` returns how many elements `xs` has.

  ## Examples

  ```hex
  ["hi", "hello"]->Array.length == 2
  ```
  */
  pub let length: array<'a> => int
  ````
- **Keputusan:** (a), dan setiap item `pub` di `lib/std` wajib deskripsi
  serta contoh seperti di atas.
- **Yang harus diubah:** reference §1; lexer, parser, `hex fmt`, hover dan
  `hex doc`; komentar `///` yang sudah ada, mulai dari `lib/std`. Spec
  belum diperbarui.
- **Jadwal (2026-11-14):** dikerjakan di awal M6: sintaks di T191, isi
  untuk semua item `pub` di `lib/std` di T192 (`docs/plan-m6.md`, F0).
  Sisa M5 masih memakai `///`, yang diubah otomatis di T191.
- **Diubah (Damaera, 2026-11-20), sebelum T191:** komentar mengikuti JS.
  `///` adalah `//` yang diikuti `/`, jadi komentar biasa di mana pun:
  error "`///` langsung di atas item" dari opsi (a) tidak dibuat.
  `/* */` tetap boleh bersarang, seperti ReScript. Teks di dalam
  `/** */` boleh ditulis dengan `*` di awal tiap baris, seperti JSDoc,
  atau tanpa itu, seperti ReScript; hover dan `hex doc` membuang
  penandanya.
- **Dipertegas (Damaera, 2026-11-21), saat T192:** contoh wajib untuk
  nilai dan fungsi (`pub let`). Tipe, modul dan trait cukup deskripsi;
  contoh di sana boleh ada. Test penjaga di
  `crates/hex-types/tests/library_docs.rs` memakai aturan ini.
- **Status:** diputuskan (Damaera, 2026-11-14)

## [2026-11-14] D105. Island: tipe tampilan, bentuk, panggilan ke server dan batasnya (M6, U1–U4)
- **Konteks:** D101 memutuskan island ditulis dalam Hex dan dikompilasi ke
  WASM di M6, tetapi spec hanya punya satu baris (stdlib §5, "Islands").
  Ada empat hal yang perlu diputuskan sebelum T169–T174 (`docs/plan-m6.md`,
  usulan U1–U4):
  - view island butuh event yang membawa pesan, sedangkan `Html.t` di
    server tidak punya event, dan Hex tidak punya tipe `never`;
  - bentuk island dan cara memasangnya di halaman;
  - cara island memanggil server;
  - modul apa saja yang boleh dipakai kode island.
- **Opsi:**
  - U1: (a) satu tipe `Html.node<'msg>` dengan `Html.t = Html.node<unit>`,
    atau (b) modul `View` terpisah.
  - U2: (a) satu file per island, dengan `@client` di awal file, atau (b)
    island sebagai nilai `Island.make`, jadi satu file boleh punya
    beberapa island.
  - U3: (a) `Cmd.fetch` dengan `Json.t`, atau (b) route bertipe yang
    dipakai bersama oleh router dan island.
  - U4: (a) hanya `core`, `Json`, `Html`, `Attr`, `Events`, `Cmd` dan
    `Island`, atau (b) seperti (a), ditambah `Time`, `Date` dan `Log`
    lewat API browser.
- **Keputusan:**
  - **U1 (a).** Fungsi elemen dan `Attr` menjadi generik dalam `'msg`, dan
    `Html.t` adalah alias `Html.node<unit>`, jadi kode M5 tidak berubah.
    `Events` (`onClick(msg)`, `onInput(s => msg)`, ...) hanya boleh di
    kode island. Render di server bekerja untuk `node` apa pun, dan event
    diabaikan saat SSR.
  - **U2 (b).** Island adalah nilai:
    `@client let counter = Island.make(~init, ~update, ~view)`, dengan
    `init: 'props => ('model, Cmd.t<'msg>)`, `update: ('model, 'msg) =>
    ('model, Cmd.t<'msg>)` dan `view: 'model => Html.node<'msg>`.
    Hasilnya `Island.t<'props>`, dan `'props` wajib `@deriving(json)`.
    Satu file boleh punya beberapa island. Di server,
    `Island.mount(Widgets.counter, {start: 3})` memberi `Html.t`: hasil
    SSR, penanda island, dan props dalam JSON. Nama island di penanda
    adalah path modul dan nama nilainya.
  - **U3 (b).** `Http.Route.json<'req, 'res>("/api/cart")` adalah nilai
    yang dipakai router (`Http.onJson(route, (req: 'req) => result<'res,
    _>)`) dan island (`Cmd.call(route, body, r => msg)`, dengan `r:
    result<'res, Cmd.callError>`). Kedua tipe wajib `@deriving(json)`.
    `Cmd` di v1: `none`, `batch`, `call` dan `after(duration, msg)`.
    `Sub` menyusul setelah M6.
    Bagian ini diganti oleh D109: route sebagai variant dengan
    `@deriving(route)` dan `Reply.t<'a>`, dipanggil lewat `Cmd.call` dan
    `Api.Client.*`.
  - **U4 (b).** Kode island hanya boleh memakai `core` (stdlib §2),
    `Json`, `Html`, `Attr`, `Events`, `Cmd`, `Island`, `Time`, `Date`
    dan `Log`.
    - `Time` dan `Date` memakai jam browser (`Date.now`,
      `performance.now`), dan zona lokal browser.
    - `Log` menulis ke `console`.
    - Batas ini dicek dari semua fungsi yang dicapai `init`, `update` dan
      `view` setiap island, bukan per file. Jadi satu file boleh berisi
      island dan kode server.
    - Pemakaian modul lain (`Sql`, `Fs`, `Net`, `Process`, `Task`,
      `Shared`, `Channel`, `Crypto`, ...) adalah error. Error itu
      menunjuk pemanggilnya dan rantai panggilan dari island.
- **Yang harus diubah:** stdlib §5 (island, `Events`, `Cmd`, `Island`,
  `Http.Route.json`), reference (atribut `@client`). Spec belum
  diperbarui (T154).
- **Status:** diputuskan (Damaera, 2026-11-14)

## [2026-11-14] D106. Island: wasm, runtime, build dan test (M6, U5–U10)
- **Konteks:** backend LLVM menganggap ada runtime penuh. Ia mengecek
  stack dan budget di setiap fungsi (D30, D46), unwind lewat sistem
  (D68), dan memakai tabel kode (D22). `hex-runtime` memakai `std`, `mio`
  dan `mimalloc`. Eksperimen D101 menunjukkan format float lewat
  `core::fmt` menambah sekitar 36 KB. Usulan U5–U10 di
  `docs/plan-m6.md`.
- **Keputusan:**
  - **U5, panic.** Panic di island menjadi trap wasm. Semua island di
    halaman berhenti, glue menulis pesannya ke console, dan HTML hasil
    SSR tetap terlihat tetapi tidak interaktif. Tidak ada landing pad.
    Unwinding lewat exception-handling wasm ditinjau lagi setelah M6.
  - **U6, fitur wasm.** `tail-call` wajib, karena `musttail` adalah aturan
    bahasa (Chrome 112, Firefox 121, Safari 18.2). Juga dipakai:
    `bulk-memory`, `sign-ext`, `nontrapping-fptoint` dan
    `mutable-globals`, tanpa SIMD dan threads. Browser yang lebih tua
    menampilkan HTML hasil SSR tanpa hydrate, dan glue mencatatnya di
    console.
  - **U7, runtime.**
    - Crate baru `hex-runtime-core` (`no_std`) berisi objek dan RC,
      string, array, `Map`/`Set`, angka, `Show`, hash dan JSON, dan
      dipakai `hex-runtime` serta `hex-runtime-wasm`.
    - Float diformat dengan crate `ryu` dan di-parse dengan parser
      sendiri, tanpa `core::fmt`.
    - Di wasm, JSON di-parse dengan parser `no_std` sendiri. Server tetap
      memakai `sonic-rs` (D76).
    - `hex-runtime-wasm` menambahkan allocator size-class, jembatan DOM,
      vdom dengan diff dan keyed list, dan `Cmd`.
  - **U8, aset.** `hex build` menghasilkan satu `app.wasm` dan glue JS,
    yang ditanam di binary server dalam versi raw dan terkompresi. Path-
    nya bawaannya `/_hex/`, dan bisa diubah di `hex.toml` (misalnya
    `[web] assets = "/static/hex"`, untuk app di belakang proxy dengan
    prefix). Nama file memakai hash isi, dengan cache permanen.
    `Island.mount` menulis tag `<script>` sekali per halaman.
  - **U9, build debug.** Cranelift tidak menghasilkan wasm, jadi island
    selalu dibuild lewat LLVM: `-O1` dengan cache monomorphization per
    modul (D69) untuk build debug dan `hex dev`, dan `-Oz` untuk
    `--release`. Batas ukuran hanya dicek di `--release`. Target rebuild
    satu island kurang dari 1 detik.
  - **U10, test.**
    - `update` dan `view` diuji dengan `hex test` di host.
    - `Island.test(island, props, msgs)` memberi model dan view
      terakhir, dengan `Cmd.call` yang lewat `Http.test` dan
      `Http.withMock`.
    - Backend wasm diuji dengan `wasmi` sebagai dev-dependency.
    - Test end-to-end jalan di Chromium headless di Docker, dan dilewati
      dengan pesan jelas kalau Docker tidak ada.
- **Dependency baru:** `ryu` (runtime), `wasmi` (dev-dependency).
- **Status:** diputuskan (Damaera, 2026-11-14)

## [2026-11-14] D107. Dependency dan cakupan `Compress`, `Regex`, `Toml` dan zona waktu (M6, U11)
- **Konteks:** stdlib §6 meminta `Compress` (gzip dan deflate), `Regex`
  (semantik RE2, linear) dan `Toml`, dan stdlib §9 menanyakan zona waktu
  bernama. Padanannya di Node:
  - `zlib` (gzip, deflate, deflateRaw, brotli; zstd eksperimental);
  - `RegExp` di V8, yang memakai backtracking;
  - tidak ada TOML bawaan (Bun punya `Bun.TOML.parse`, Deno punya
    `@std/toml`);
  - ICU yang ditanam untuk `Intl` dan `timeZone`.

  Go membaca database zona sistem, dan data tanamnya opsional
  (`time/tzdata`, sekitar 450 KB).
- **Keputusan:**
  - **`Compress`** seperti `zlib` di Node, termasuk brotli: `gzip`,
    `gunzip`, `deflate`, `inflate`, `deflateRaw`, `inflateRaw`,
    `brotliCompress` dan `brotliDecompress`, untuk `Bytes` dan untuk body
    streaming. Implementasinya `flate2` (backend `miniz_oxide`, Rust
    murni) dan crate `brotli` (Rust murni). Aset island (D106) disimpan
    dalam gzip dan brotli. Ini mengubah stdlib §6 ("gzip and deflate").
  - **`Regex`** di atas crate `regex`. Pola dengan backreference atau
    lookaround memberi `Error` yang menyebut alasannya. Namanya mengikuti
    D108.
  - **`Toml`** tetap di `std`, dengan nama seperti Deno dan `JSON`:
    `Toml.parse`, `Toml.stringify` dan nilai `Toml.t`. Implementasinya
    crate `toml`, yang juga menggantikan parser `hex.toml` sendiri (D45).
  - **Zona waktu bernama** seperti Go. Di Unix, database zona sistem
    dibaca. Data tanam bisa dipilih lewat `hex.toml`. (Data tanam
    otomatis untuk Windows ditunda bersama Windows, D113.) Binary yang tidak memakai
    zona bernama tidak bertambah besar. API-nya seperti `Intl`:
    `~timeZone` di `toLocaleString` dan getter dengan zona.
- **Dependency baru:** `regex`, `flate2`, `brotli`, `toml`, dan data zona
  (crate atau hasil generate dari IANA tzdata; ditanyakan di T165).
- **Data zona tanam (Damaera, 2026-11-20):** diminta lewat `[build]
  tzdata = true` di `hex.toml`, dan tetap di M6. Database zona sistem
  dipakai lebih dulu dan data tanam menjadi cadangan, seperti Go. Tanpa
  kunci itu binary tidak bertambah besar, dan zona bernama di mesin
  tanpa database memberi `Error` yang menyarankan kunci ini.
- **Status:** diputuskan (Damaera, 2026-11-14)

## [2026-11-14] D108. Nama `Path`, `Process` dan `Regex` (M6, U12)
- **Konteks:** plan-m5 menunda pertanyaan apakah `Fs`, `Path` dan
  `Process` mengikuti nama Node. Prinsip 5 stdlib dan D92/D94 mengikuti
  JS dan Node.
- **Keputusan:**
  - **`Path`** seperti `node:path`: `join`, `resolve`, `dirname`,
    `basename`, `extname`, `normalize`, `relative`, `isAbsolute`, `parse`
    dan `sep`, dengan aturan POSIX. Aturan Windows ditunda bersama
    Windows (D113).
  - **`Process`**:
    - `Process.run(cmd, args)` sesuai spec, ditambah `Process.spawn`
      dengan pipe;
    - opsinya mengikuti `child_process.spawn` (`~cwd`, `~env`,
      `~stdin`);
    - tidak ada `exec` lewat shell;
    - error lewat `processError`, dan `Process.withMock` untuk test.
  - **`Regex`** seperti `RegExp`: `Regex.make(pattern, ~flags)` memberi
    `result`, lalu `test`, `exec`, `String.match`, `matchAll`,
    `replaceRegex` dan `split`, dengan flag `g`, `i`, `m`, `s` dan `u`.
    Grup bernama ada di hasil `exec`.
- **Status:** diputuskan (Damaera, 2026-11-14)

## [2026-11-14] D109. Routing bertipe dengan pattern matching: `@deriving(route)` dan `Reply.t<'a>`
- **Konteks:** yang diinginkan adalah routing HTTP yang bertipe sampai ke
  kliennya, seperti Elysia (Eden Treaty) dan Hono (`hc<typeof app>`),
  tetapi ditulis dengan pattern matching.
  - Hono dan Elysia membaca tipe dari implementasi server. Path seperti
    `/users/:id` diurai di level tipe, dan route dikumpulkan di tipe
    `app`. Hex tidak punya string di level tipe, `typeof`, atau tipe
    struktural, jadi cara itu tidak bisa ditiru.
  - Kalau semua route ditangani dengan satu `switch`, semua cabangnya
    mengembalikan tipe yang sama. Padahal klien butuh tipe respons per
    route. Biasanya ini butuh GADT, yang tidak ada di Hex.
  - Yang sudah ada: `Http.get("/users/:id", ...)` dengan parameter
    string (stdlib §5), `Http.Route.post` untuk htmx (M5, T128),
    `Http.Route.json<'req, 'res>` dengan `Http.onJson` dan `Cmd.call`
    (D105, U3), dan pattern array `[first, ...rest]` (reference §6).
- **Opsi:**
  - (a) **Endpoint sebagai nilai**, seperti ts-rest: setiap route adalah
    nilai `Http.Endpoint.t<'params, 'body, 'res>`, dan setiap handler
    didaftarkan sendiri. Bertipe, tetapi tanpa `switch` dan tanpa cek
    bahwa semua route punya handler.
  - (b) **Route sebagai variant, dengan `@deriving(route)` dan
    `Reply.t<'a>`.** Tipe respons dibawa payload konstruktor, jadi
    dispatch tetap satu `switch` dan setiap cabang tetap bertipe.
  - (c) **Hanya pattern matching pada path**: `switch (req.method,
    req.path) { | (Get, ["users", id]) => ... }`. Ini sudah bisa ditulis,
    tetapi kliennya tidak bertipe.
- **Usulan:** (b), dengan (c) tetap ada sebagai jalan keluar untuk route
  yang tidak butuh klien bertipe.
- **Contoh (b):**
  ```rescript
  // api.hex: kontrak yang dipakai server, island dan klien Hex lain
  @deriving(json) type user = {id: int, name: string}
  @deriving(json) type newUser = {name: string}

  @deriving(route)
  type api =
    | @route.get("/users/:id") GetUser({id: int}, Reply.t<user>)
    | @route.get("/users") ListUsers({q?: string}, Reply.t<array<user>>)
    | @route.post("/users") CreateUser(newUser, Reply.t<user>)

  // server
  let handle = (req, route: api) =>
    switch route {
    | GetUser({id}, reply) =>
      reply->Reply.json(store->Store.find(id)->Option.okOr(NotFound)?)
    | ListUsers({q}, reply) => reply->Reply.json(store->Store.search(q))
    | CreateUser(body, reply) => reply->Reply.json(store->Store.add(body))
    }

  Http.router()->Http.routes(Api.parse, handle)

  // klien Hex
  let u = Http.client(url)->Api.Client.getUser({id: 3})?   // result<user, Http.callError>

  // island (D105)
  | Load(id) => (m, Cmd.call(Api.Client.getUser({id}), r => Loaded(r)))

  // link dan htmx
  a([href(Api.href(GetUser({id: 3}, _)))], [text("Ana")])
  ```
- **Rincian (b):**
  - **Bentuk konstruktor.**
    - Payload pertama adalah record untuk parameter: field yang namanya
      ada di path (`:id`) diambil dari path, dan sisanya dari query
      string. Tanpa parameter, payload ini tidak ditulis.
    - Untuk `@route.post`, `@route.put` dan `@route.patch`, payload
      berikutnya adalah body
      JSON (`@deriving(json)`).
    - Payload terakhir selalu `Reply.t<'res>`.
  - **Cek saat compile.**
    - Path adalah literal.
    - Setiap `:nama` harus ada sebagai field record parameter, dengan
      tipe yang bisa diurai dari teks: `int`, `string`, angka lain, dan
      varian tanpa data.
    - Dua route yang bisa cocok dengan request yang sama adalah error,
      kecuali urutannya jelas.
    - Error menunjuk literal path-nya.
  - **`Reply.t<'a>`.** Handler mengembalikan `result<Reply.sent,
    httpError>`. `Reply.sent` adalah tipe opaque yang hanya dibuat oleh
    `Reply.json`, `Reply.html` (untuk `Reply.t<Html.t>`) dan `Reply.with`
    (status dan header). Jadi setiap cabang wajib menjawab lewat reply
    yang tipenya cocok. Error tetap lewat `?` dan `~onError` seperti
    sekarang.
  - **Exhaustive.** Karena dispatch adalah `switch`, route yang belum
    punya cabang adalah error compiler. Hono dan Elysia tidak punya cek
    ini.
  - **Yang dibuat derive:**
    - `Api.parse(req): option<api>` untuk dispatch;
    - `Api.Client.<route>(params, body?)` yang memberi `Http.Call.t<'res>`,
      untuk dijalankan lewat `Http.client(url)` di server atau
      `Cmd.call` di island (D105);
    - `Api.href(route)` untuk link dan htmx, dengan reply diisi `_`.
  - **Klien di luar Hex.** Generate OpenAPI 3.1 atau klien TypeScript dari
    tipe route (`hex api openapi`, `hex api ts`) bisa ditambahkan
    setelah intinya ada.
- **Pertanyaan terbuka:**
  - **Dijawab 2026-11-14 (D102):** atribut memakai namespace,
    `@route.get`. Pertanyaan aslinya: nama derive dan atributnya
    (`@deriving(route)` dengan `@get`, atau
    `@route.get`, seperti `@json.*` dan `@table.*`);
  - apakah `Http.Route.post` dari M5 (htmx) dan `Http.get("/users/:id",
    ...)` diganti oleh ini, atau tetap ada untuk route kecil;
  - error bertipe per route (misalnya `Reply.t<user, notFound>`, dengan
    `'err` yang `@deriving(json)`), atau cukup status HTTP di
    `Http.callError`;
  - apakah `hex api openapi` dan `hex api ts` masuk M6.
- **Keputusan:** (b), dengan (c) tetap ada sebagai jalan keluar.
  Pertanyaan pertama dijawab oleh D102 (`@route.*`); tiga sisanya
  diputuskan sebelum T172 dimulai.
- **Tiga sisanya (Damaera, 2026-11-20):**
  - **Cara lama.** Route string (`Http.get("/users/:id", handler)`)
    tetap, untuk yang paling sederhana. `Http.Route` dari M5 (route
    sebagai nilai: `Route.post`, `Http.on`, `Route.path`) dihapus dan
    digantikan `@deriving(route)`, supaya tidak ada tiga cara.
    `examples/m5/links` dan `Htmx` (T210) dimigrasi.
  - **Error.** Cukup status HTTP: klien mendapat `Http.callError`
    berisi status dan body. Tidak ada tipe error per route di v1.
  - **`hex api openapi` dan `hex api ts`** tidak masuk M6; ditinjau
    sesudah lapisan refleksi dibuka di M7 (D112).
- **Yang harus diubah:** reference "Deriving" (`@deriving(route)`), stdlib
  §5 (routing, `Reply`, `Http.client`, `Http.Call`), dan D105 (U3
  diganti). Spec belum diperbarui (T154).
- **Status:** diputuskan (Damaera, 2026-11-14). **Sebagian digantikan
  D143 (2026-11-20):** route tidak lagi membawa kontrak jawabannya.
  `Reply.t<'a>`, `Api.Client`, `Http.Call` dan `Http.client` tidak
  dibuat di M6; route sebagai varian, cek path dan `switch` yang
  lengkap tetap

## [2026-11-14] D110. Workspace untuk monorepo
- **Konteks:** yang diinginkan adalah satu repo dengan beberapa paket
  (misalnya `api/`, `web/` dan `contract/`), masing-masing dengan
  `hex.toml`, yang saling memakai seperti workspace di Bun dan pnpm.
  - Yang sudah ada: dependency `path` (`api = { path = "../api" }`,
    D72), dan setiap paket hanya melihat dependency-nya sendiri (D80).
  - Ketergantungan melingkar (`web` ke `api` dan `api` ke `web`) adalah
    error, seperti di Cargo, Go dan pnpm.
  - Yang belum ada:
    - setiap paket punya `hex.lock` sendiri, jadi versi dependency bisa
      berbeda antar-paket;
    - belum ada perintah yang jalan dari root untuk semua paket;
    - cache compile ada per binary (`target/cache/`, D69), jadi paket
      bersama di-compile ulang untuk setiap member;
    - LSP hanya memahami satu paket;
    - `hex publish` tidak mengganti dependency `path` dengan versi.
  - Paket dari registry sudah disimpan sekali per versi di
    `~/.hex/cache` dan dibaca langsung oleh compiler. Hex tidak punya
    `node_modules`, jadi tidak butuh store dan link seperti pnpm untuk
    berhemat ruang.
- **Opsi:**
  - (a) **Workspace seperti Cargo dan Bun:** `[workspace] members` di
    `hex.toml` root.
  - (b) Tetap dependency `path`, ditambah perintah `hex` yang mencari
    semua `hex.toml` di bawah direktori.
  - (c) Tanpa workspace; monorepo memakai `path` saja.
- **Usulan:** (a).
  ```toml
  # hex.toml di root
  [workspace]
  members = ["api", "web", "contract"]

  # web/hex.toml
  [dependencies]
  contract = { workspace = true }   # seperti "workspace:*" di pnpm
  slugify = "1.2"
  ```
  (Contoh dibetulkan 2026-11-20: semula `"hex/postgres" = "2.3"`, yang
  sejak D136 dan D138 tidak ditulis di `[dependencies]`.)
- **Rincian (a):**
  - **Satu `hex.lock` di root.** Resolusi dilakukan sekali untuk semua
    member, dan satu versi per paket berlaku di seluruh workspace.
  - **Dependency antar-member** ditulis `{ workspace = true }` dan
    dimuat dari direktori member. `path` tetap boleh.
  - **Dependency melingkar tetap error.** Pesan error-nya menyarankan
    memindahkan tipe bersama ke paket kontrak. Untuk API, kontraknya
    adalah route `@deriving(route)` dan tipe `@deriving(json)` (D109),
    yang dipakai `api` untuk handler dan `web` untuk `Contract.Client.*`.
  - **Perintah dari root:** `hex build`, `hex test` dan `hex fmt` (bukan
    `hex check`, yang tidak ada; D142) jalan untuk semua member, atau untuk satu member dengan `-p
    web`. `hex add` di dalam member menulis ke `hex.toml` member itu dan
    ke lock di root.
  - **Satu `target/` di root**, jadi cache compile dan monomorphization
    untuk member bersama dipakai ulang.
  - **LSP** membuka workspace sebagai satu kesatuan: go-to-definition,
    referensi dan rename menjangkau semua member.
  - **`hex publish`** mengganti `{ workspace = true }` dengan versi member
    itu, dan menolak kalau member itu belum diterbitkan.
  - **Root boleh juga paket** (punya `[package]`), seperti di Cargo.
- **Pertanyaan terbuka:**
  - milestone: M6 (cocok dengan D109, karena kontrak dipakai bersama) atau
    sesudahnya;
  - apakah `[workspace.dependencies]` untuk versi bersama ditambahkan,
    seperti di Cargo;
  - perintah untuk membersihkan cache (`hex cache clean`) dan mengunduh
    lebih dulu (`hex fetch`, untuk build offline).
- **Keputusan:** (a), di M6 (`docs/plan-m6.md`, T187–T189). Dua
  pertanyaan lainnya (`[workspace.dependencies]`, `hex cache clean` dan
  `hex fetch`) diputuskan sebelum T187. `[workspace.dependencies]`
  diputuskan di D139 (e): ada. **`hex fetch` dan `hex cache clean`
  diputuskan (Damaera, 2026-11-20):**
  - `hex fetch` mengunduh semua yang dicatat `hex.lock` (registry dan
    git) ke cache, tanpa membangun apa pun; di workspace dari root untuk
    semua member. Kalau lock tidak ada atau tidak cocok dengan
    `hex.toml`, resolusi dijalankan dan lock ditulis, seperti `hex
    build`. `hex fetch --locked` gagal kalau lock harus berubah, untuk
    CI.
  - `hex cache clean` menghapus seluruh `~/.hex/cache` dan mencetak
    berapa yang dihapus. Tidak ada pembersihan sebagian, dan `target/`
    tidak disentuh.
  - Tidak ada `--offline` di `hex build`: sesudah `hex fetch`, build
    tidak menghubungi jaringan dengan sendirinya (R15), dan paket yang
    belum terunduh memberi error yang menyarankan `hex fetch`.
- **Yang harus diubah:** reference §13 (workspace) dan overview (`hex`
  dengan `-p`). Spec belum diperbarui (T154).
- **Status:** diputuskan (Damaera, 2026-11-14)

## [2026-11-14] D113. Windows ditunda di semua milestone
- **Konteks:** overview menargetkan Linux, macOS dan Windows untuk v1, dan
  D88 memasukkan Windows x86-64 (mingw, diuji dengan Wine) ke M5
  (T142–T144, dan binary silang di T146). Dari keputusan M6 ada juga
  aturan Windows di `Path` dan `Process` (D108), dan data zona tanam untuk
  Windows (D107). Port Windows besar: stack dan pergantian konteks
  sendiri, IOCP, sinyal yang berbeda, COFF dan unwinding di kedua
  backend, dan semua test lewat Wine.
- **Keputusan:** untuk sekarang hanya macOS dan Linux, di arm64 dan
  x86-64, di semua milestone.
  - **M5:**
    - T141 (build silang macOS dan Linux, `zig cc`, musl) tetap.
    - T142 (lapisan platform, yang gunanya menyiapkan Windows), T143 dan
      T144 ditunda, dengan nomor tetap.
    - T145 dan T146 hanya untuk target macOS dan Linux.
  - **M6:**
    - `Path` hanya memakai aturan POSIX (D108);
    - `Process` hanya untuk Unix;
    - zona waktu hanya dari database sistem, atau data tanam lewat
      `hex.toml` (D107).
  - Windows (x86-64 dan arm64) kembali sebagai milestone atau fase
    sendiri, dengan keputusan baru.
- **Yang harus diubah:** overview ("v1 targets Linux, macOS and
  Windows"), roadmap M5, `CLAUDE.md` (milestone M5), `docs/plan-m5.md` dan
  `docs/plan-m6.md`.
- **Status:** diputuskan (Damaera, 2026-11-14)

## [2026-11-14] D114. Apakah contoh di doc comment dijalankan `hex test`
- **Konteks:** D103 mewajibkan contoh di bawah `## Examples` untuk setiap
  item `pub` di `lib/std`, dan menyebutnya hanya untuk hover dan `hex
  doc`, tanpa menggantikan fungsi `example` yang dijalankan `hex test`
  (stdlib §7). Setelah T192 akan ada lebih dari 600 contoh. Kalau tidak
  dijalankan, contoh yang salah atau basi tidak ketahuan saat API
  berubah. Contohnya sudah ditulis sebagai ekspresi `... == nilai`.
- **Opsi:**
  - (a) **Dijalankan, seperti doctest di Rust.** Setiap pagar `hex` di
    `## Examples` milik item `pub` menjadi test: setiap baris yang berupa
    ekspresi `bool` harus `true`, dan kegagalan menunjuk baris di doc
    comment. Berlaku untuk `lib/std` dan untuk paket pengguna. Pagar
    `hex ignore` dilewati, untuk contoh yang butuh jaringan atau file.
  - (b) Hanya di-type-check, tidak dijalankan.
  - (c) Tidak dicek, sesuai D103 sekarang.
- **Usulan:** (a). Contoh di dokumentasi adalah hal pertama yang disalin
  orang, jadi harus benar. Fungsi `example` dengan `// Output:` tetap
  ada untuk contoh yang mencetak.
- **Yang harus diubah:** stdlib §7 (tabel prefix dan paragraf
  dokumentasi) dan D103.
- **Keputusan (Damaera, 2026-11-20):** (a), dijalankan. Dua rincian
  yang ikut diputuskan:
  - berlaku untuk paket pengguna juga: `hex test` menjalankan contoh di
    doc comment paket itu; contoh `lib/std` dijalankan di test repo
    compiler, bukan di setiap proyek;
  - contoh hanya melihat item `pub`, seperti kode dari luar modul
    (seperti doctest Rust), dan semua contoh satu paket di-compile ke
    satu binary test.
- **Status:** diputuskan (Damaera, 2026-11-20)

## [2026-11-15] D115. Bentuk `Sql` dan `@deriving(sql)` (T131–T132)
- **Konteks:** D95 memberi `Sql` bentuk klien Turso (`execute`,
  `executeMultiple`, `batch`, `transaction`, `rows`), dengan argumen
  `[Sql.Int(id), Sql.Text(name)]`; bentuk persis nilai, error, dan aturan
  `@deriving(sql)` diputuskan di T131 dan T132. D102 (M6) nanti memakai
  `Sql.execute` di bawah `Query`, dan perlu tahu dialek driver.
- **Pertanyaan 1: nilai kolom dan argumen.**
  - (a) **Satu tipe `Sql.value = Null | Int(int) | Float(float) |
    Text(string) | Blob(bytes) | Bool(bool)`** untuk argumen dan isi
    baris, seperti `InValue`/`Value` Turso. `Date.t` ditambah setelah
    `Date` ada (F9).
  - (b) Tanpa `Bool`: boolean ditulis `Int(0/1)` seperti SQLite.
  - **Usulan:** (a); driver SQLite menyimpan `Bool` sebagai 0/1.
- **Pertanyaan 2: error.**
  - (a) **`Sql.sqlError = Connection(string) | Database({code: string,
    message: string}) | Decode(string) | NoDriver(string)`**, dengan `code`
    dari database (`SQLITE_CONSTRAINT_UNIQUE`, SQLSTATE `23505`), seperti
    `LibsqlError.code` di Turso; namanya mengikuti `Net.netError` dan
    `Tls.tlsError`.
  - (b) Satu record `{code, message}` untuk semuanya.
  - **Usulan:** (a). D102 menulis `Sql.error`; disamakan ke
    `Sql.sqlError`.
- **Pertanyaan 3: nama kolom di `@deriving(sql)`.**
  - (a) **Nama field apa adanya, dengan `@sql.case("snake_case")` untuk
    seluruh tipe dan `@sql.column(name)` per field**, seperti
    `@json.case` dan `@json.key`; `option` dan field opsional menerima
    `NULL`; kolom yang hilang atau bertipe lain memberi `Decode` yang
    menyebut kolomnya. Varian tanpa payload disimpan sebagai teks nama
    konstruktornya, seperti JSON. Tipe lain (record bersarang, varian
    dengan payload, fungsi) adalah error compile.
  - (b) snake_case otomatis.
  - **Usulan:** (a).
- **Pertanyaan 4: argumen dari record.**
  - (a) **`toSql(record)` memberi argumen bernama `array<(string,
    Sql.value)>`, dipakai dengan `Sql.execute(db, sql, args, ~named=?)`
    untuk placeholder `:name`**; driver Postgres menulis ulang `:name`
    menjadi `$n`. Seperti `args` berbentuk objek di Turso.
  - (b) `toSql(record)` memberi argumen urut menurut field
    (`array<Sql.value>`), tanpa nama.
  - **Usulan:** (a).
- **Keputusan:** semua usulan diterima: (a) `Sql.value` dengan `Bool`;
  (a) `Sql.sqlError` sebagai varian; (a) nama kolom seperti `@json`,
  dengan `@sql.case` dan `@sql.column`; (a) `toSql` memberi argumen
  bernama untuk `~named`.
- **Status:** diputuskan (Damaera, 2026-11-15)

## [2026-11-15] D116. Di modul mana `connect` sebuah driver (T133)
- **Konteks:** D87 meneruskan `Sql.connect(url)` ke dependency dengan
  `[sql] schemes`, dan driver juga bisa dipanggil langsung. Tetapi paket
  Hex selalu berupa direktori modul (`Right.Answer`, T103): tidak ada file
  akar, jadi `Postgres.connect(url)` tidak bisa ada, dan D87 tidak
  menyebut modul mana yang punya `connect`.
- **Opsi:**
  - (a) **`[sql] module = "Client"` wajib di samping `schemes`:** modul
    itu (`src/client.hex`) punya `pub let connect: string =>
    result<Sql.t, Sql.sqlError>`. Dipanggil langsung sebagai
    `Postgres.Client.connect(url)`.
  - (b) Nama tetap tanpa field: `src/driver.hex`, jadi
    `Postgres.Driver.connect(url)`.
  - (c) Paket boleh punya modul akar (`src/lib.hex` menjadi `Postgres`
    sendiri), jadi `Postgres.connect(url)`. Ini mengubah cara paket
    dipasang (T103) untuk semua paket.
- **Usulan:** (b). Tanpa konfigurasi tambahan, dan namanya sama di semua
  driver.
- **Keputusan:** (b): `connect` ada di `src/driver.hex` paket driver,
  dipanggil langsung sebagai `Postgres.Driver.connect(url)`.
- **Status:** diputuskan (Damaera, 2026-11-15). Untuk driver bawaan
  digantikan D140 (2026-11-20): `Postgres.connect` dan `Sqlite.connect`;
  driver pihak ketiga tetap `X.Driver.connect`

## [2026-11-15] D117. Bagaimana crate `[native]` dari registry menemukan `hex-ffi` (T134)
- **Konteks:** T134 menerbitkan `hex/sqlite` (crate Rust lewat
  `rusqlite`) ke `packages/registry`. Crate `[native]` bergantung pada
  `hex-ffi`, yang tidak ada di crates.io. Selama ini `Cargo.toml`-nya
  menulis `hex-ffi = { path = ... }`: jalur relatif di repo
  (`examples/m4/shelf`) atau jalur absolut (test). Setelah `hex publish`,
  arsipnya dibuka di cache pengguna, dan jalur itu tidak lagi menunjuk ke
  `hex-ffi`. Akibatnya `hex add hex/sqlite` gagal dibangun. Binary jadi
  per platform (T145) akan menghindari `cargo` sama sekali, tetapi T145
  datang setelah T134 dan tetap butuh cara membangun dari sumber.
- **Opsi:**
  - (a) **`hex build` memberi `hex-ffi` lewat `[patch]`:** crate menulis
    versinya, `hex-ffi = "0.0.1"`, tanpa jalur. `hex build` menjalankan
    cargo dengan `--config 'patch.crates-io.hex-ffi.path="..."'`;
    `hex-ffi-macros` ikut lewat jalur milik `hex-ffi` sendiri. Jalur itu
    dari `HEX_FFI_DIR`, dari `hex-ffi/` di samping binary `hex` (seperti
    `libhex_runtime.a`), atau dari sumber compiler saat dijalankan dari
    repo. Crate dengan `path` tetap jalan seperti sekarang.
  - (b) `hex publish` menyalin `hex-ffi` dan `hex-ffi-macros` ke dalam
    arsip dan menulis ulang jalurnya. Arsip lebih besar, dan setiap paket
    membawa salinan sendiri yang bisa berbeda versi dari compiler.
  - (c) T134 hanya sebagai dependency `path` di repo; penerbitan ke
    registry menunggu T145.
- **Usulan:** (a). Satu `hex-ffi` yang sesuai dengan compiler yang
  dipakai, dan T145 tinggal menambah binary jadi di atasnya.
- **Keputusan:** (a). `hex build` menambah `--config
  'patch.crates-io.hex-ffi.path="..."'` hanya untuk crate yang menulis
  `hex-ffi` tanpa `path`. Jalurnya diambil dari `HEX_FFI_DIR`, lalu dari
  `hex-ffi/` di samping `hex`, lalu dari sumber compiler.
- **Status:** diputuskan (Damaera, 2026-11-15)

## [2026-11-15] D118. Koneksi transaksi di `hex/postgres` dan `Sql.Pool` (T135)
- **Konteks:** `hex/postgres` (T135) memakai `Sql.Pool` (T131), yang
  hanya punya `make` dan `use(pool, c => ...)`: koneksi dipinjam selama
  fungsi berjalan, lalu dikembalikan. Transaksi di `Sql.t` berbentuk
  `begin()` yang memberi database dan `finish`, dan `Sql.transaction`
  memanggil `finish` belakangan. Jadi koneksinya harus tetap dipegang
  antara `begin` dan `finish`, sedangkan `use` tidak bisa melakukannya.
  Task juga tidak bisa dibiarkan jalan di luar `Task.scope` untuk
  memegangnya.
- **Opsi:**
  - (a) **`Sql.Pool` mendapat pinjaman terbuka, seperti node-postgres**
    (`pool.connect()` lalu `client.release(err)`):
    `Sql.Pool.connect(pool): result<'c, sqlError>` dan
    `Sql.Pool.release(pool, c, ~broken: bool=?)`. `broken` membuang
    koneksi itu. `use` ditulis di atas keduanya.
  - (b) Setiap transaksi membuka koneksi baru di luar pool. Tidak ada API
    baru, tetapi setiap transaksi membayar TCP, TLS, dan SCRAM (ribuan
    iterasi PBKDF2).
  - (c) Driver membuat pool sendiri dan tidak memakai `Sql.Pool`.
- **Usulan:** (a). Satu pool untuk query biasa dan transaksi, dan driver
  lain (`hex/mysql`) bisa memakai hal yang sama.
- **Keputusan:** (a): `Sql.Pool.connect` dan `Sql.Pool.release(~broken)`,
  dengan `use` di atas keduanya.
- **Status:** diputuskan (Damaera, 2026-11-15)

## [2026-11-15] D119. `Cargo.lock` di arsip paket `[native]`
- **Konteks:** sejak R2 (plan-m4) arsip paket native dibuat tanpa
  `Cargo.lock`, dan `hex build` menjalankan `cargo` tanpa `--locked`.
  `hex.lock` mengunci sha256 arsipnya, tetapi dependency Rust di dalam
  crate (mis. `rusqlite` dan `libsqlite3-sys` di `hex/sqlite`) dipilih
  ulang oleh cargo di setiap mesin, dari versi terbaru yang cocok di
  crates.io. Jadi dua build dari `hex.lock` yang sama bisa memakai kode
  Rust yang berbeda, dan versi baru sebuah crate di crates.io masuk diam-
  diam (risiko rantai pasok). Binary jadi per platform (D89) belum ada.
- **Opsi:**
  - (a) **`hex publish` menyertakan `Cargo.lock` crate native**, dan
    menolak paket native tanpa `Cargo.lock` (saran: jalankan `hex build`
    sekali, yang membuatnya). Crate dari registry dibuild dengan
    `cargo --locked`; crate paket sendiri dan paket `path` tidak, supaya
    menambah dependency di `Cargo.toml` tetap jalan. Arsip lama tanpa
    `Cargo.lock`:
    - (a1) error yang jelas: paket itu harus diterbitkan ulang dengan
      versi baru;
    - (a2) dibuild tanpa `--locked` seperti sekarang, dengan peringatan.
  - (b) Tetap seperti sekarang sampai binary jadi (D89) ada.
- **Catatan:** dengan `--locked`, `Cargo.lock` paket juga mengunci
  dependency `hex-ffi` (yang diberikan `hex build` lewat `[patch]`). Kalau
  `hex-ffi` versi compiler berikutnya menambah dependency, build
  `--locked` paket lama gagal sampai paket itu terbit ulang. `hex/sqlite`
  0.1.0 di `packages/registry` dibuat tanpa `Cargo.lock`, jadi dengan
  (a1) ia harus diterbitkan ulang (0.1.1, atau 0.1.0 diganti karena belum
  pernah dirilis).
- **Usulan:** (a) dengan (a2): sumber yang dikunci untuk semua paket
  baru, tanpa memecah arsip yang sudah ada; peringatannya menyebut paket
  dan menyarankan versi baru. `hex/sqlite` diterbitkan ulang sebagai
  0.1.1 dengan `Cargo.lock`.
- **Keputusan:** (a) dengan (a2). `hex publish` menyertakan `Cargo.lock`
  dan menolak paket native tanpa itu; crate dari registry dibuild dengan
  `cargo --locked`; arsip lama tanpa `Cargo.lock` dibuild tanpa
  `--locked` dengan peringatan. `hex/sqlite` diterbitkan ulang sebagai
  0.1.1 dengan `Cargo.lock`. Dikerjakan di R14.
- **Status:** diputuskan (Damaera, 2026-11-15)

## [2026-11-15] D120. Batas koneksi server dan batas waktu koneksi baru
- **Konteks:** D48.5 dan D59 memberi batas per request (header 10 detik,
  body 30 detik, idle 60 detik, menulis 30 detik), tetapi tidak membatasi
  jumlah koneksi. Review menemukan: koneksi idle ditahan 60 detik, dan
  handshake TLS `Http.serve` juga berjalan di bawah batas idle 60 detik.
  Penyerang bisa membuka koneksi sampai file descriptor habis; `accept`
  yang gagal hanya tidur 10 ms lalu mencoba lagi, dan semua klien lain
  ikut ditolak. Node (`server.maxConnections` = Infinity) dan Go tidak
  punya batas bawaan; Node memberi `headersTimeout` 60 detik sejak koneksi
  dibuka, dan `tls.Server` `handshakeTimeout` 120 detik. `Tls.serve`
  (T122) sudah memakai 10 detik untuk handshake.
- **Pertanyaan 1: batas koneksi `Http.serve`.**
  - (a) **Dari batas file descriptor:** paling banyak `RLIMIT_NOFILE`
    (soft) dikurangi cadangan (10%, paling sedikit 64) koneksi terbuka per
    proses. Saat penuh, server berhenti `accept` (koneksi menunggu di
    backlog kernel) sampai ada yang tertutup, dan koneksi idle paling lama
    ditutup lebih dulu untuk memberi tempat. Tanpa API baru.
  - (b) Angka tetap, misalnya 10 000, tanpa API baru.
  - (c) Tanpa batas, seperti Node dan Go; hanya `accept` yang gagal karena
    EMFILE menunggu sampai ada koneksi yang tertutup, bukan 10 ms.
- **Pertanyaan 2: batas waktu koneksi baru.**
  - (a) **Handshake TLS dan head request pertama di koneksi baru harus
    selesai dalam batas header (10 detik)**, bukan batas idle 60 detik.
    Idle 60 detik tetap berlaku di antara request keep-alive. Untuk HTTP/2,
    handshake dan stream pertama dalam 10 detik.
  - (b) Hanya handshake TLS dalam 10 detik, seperti `Tls.serve`; request
    pertama tetap boleh menunggu 60 detik.
  - (c) Tetap seperti sekarang.
- **Pertanyaan 3: `Net.serve` dan `Tls.serve`.** Handler pengguna yang
  memegang socket, jadi batas waktunya urusan handler (`setTimeout`).
  - (a) **Batas koneksi yang sama dengan Pertanyaan 1**, dan `accept`
    yang gagal karena EMFILE menunggu koneksi tertutup.
  - (b) Tanpa batas, seperti `net.Server` Node.
- **Usulan:** (a) untuk ketiganya. Satu klien tidak bisa lagi menghabiskan
  descriptor milik semua klien lain, dan tidak ada nilai baru yang perlu
  diatur pengguna. Dicatat di stdlib §5 bagian Server.
- **Keputusan:** (a) untuk ketiganya: batas dari `RLIMIT_NOFILE` dikurangi
  cadangan, berhenti `accept` saat penuh dan menutup koneksi idle
  terlama; handshake TLS dan head request pertama dalam batas header
  (10 detik); `Net.serve` dan `Tls.serve` memakai batas yang sama.
  Dikerjakan di R10.
- **Status:** diputuskan (Damaera, 2026-11-15)

## [2026-11-15] D121. Batas bawaan klien `Http.fetch`
- **Konteks:** D95 membuat `Http.fetch` seperti WHATWG `fetch`, dengan
  `~timeout` yang opsional. Tanpa `~timeout`, `http.hex` memberi
  `Duration.seconds(0)`: tanpa batas waktu sama sekali. Body jawaban
  dibaca utuh ke memori tanpa batas ukuran (content-length, sampai koneksi
  ditutup, chunked, dan HTTP/2). Server yang tidak pernah menjawab, atau
  yang mengirim body tanpa akhir, menahan task selamanya atau menghabiskan
  memori. WHATWG `fetch` tidak punya batas bawaan; `fetch` Node (undici)
  memberi `headersTimeout` 300 detik (sampai head jawaban) dan
  `bodyTimeout` 300 detik (jeda terlama di antara potongan body); Go
  `http.Client` tanpa batas. Tidak ada yang membatasi ukuran body, tetapi
  di sana body bisa dibaca sebagai stream; di Hex body selalu utuh di
  memori. (Rangkaian jawaban 1xx yang tak berakhir dibatasi tanpa
  keputusan ini, karena itu urusan dalam.)
- **Pertanyaan 1: batas waktu tanpa `~timeout`.**
  - (a) **Seperti undici:** head jawaban dalam 300 detik sejak request
    terkirim, dan paling lama 300 detik tanpa data selama body dibaca;
    habis waktunya memberi `Error(TimedOut)`. `~timeout` tetap batas total
    seperti sekarang.
  - (b) Tanpa batas, seperti WHATWG `fetch` (sekarang).
  - (c) Batas total bawaan, misalnya 30 detik.
- **Pertanyaan 2: ukuran body jawaban.**
  - (a) **Batas tetap tanpa API baru, misalnya 64 MB;** jawaban yang lebih
    besar memberi `Error(InvalidResponse("the answer's body is larger
    than 64 MB"))`. Body yang lebih besar menunggu body stream.
  - (b) Tanpa batas, seperti `fetch` (sekarang): memori dibatasi oleh
    URL yang dipilih pemanggil.
  - (c) Pilihan baru `~maxBodySize`; butuh perubahan spec.
- **Usulan:** (a) untuk keduanya. Perilaku Node untuk waktu; untuk ukuran,
  batas yang cukup besar untuk API dan unduhan biasa, sampai ada body
  stream.
- **Keputusan:** (a) untuk keduanya: head jawaban dalam 300 detik dan
  jeda body paling lama 300 detik, seperti undici; body paling besar
  64 MB, lebih dari itu `Error(InvalidResponse(...))`. Dikerjakan di R11.
- **Status:** diputuskan (Damaera, 2026-11-15)

## [2026-11-15] D122. Posisi F12 (performa) di M5, dan jalan runtime ke LLVM
- **Konteks:** F12 di `docs/plan-m5.md` (T194–T203) mengerjakan biaya
  yang belum disentuh M3, lalu butir Performance plan yang belum ada.
  Biaya itu: `inc`/`dec` selalu memanggil runtime, counter atomik global
  `LIVE`, budget di setiap putaran loop, dan `default<O2>` tanpa atribut.
  Target di overview (D62) sudah tercapai untuk binary trees dan JSON,
  belum untuk HTTP JSON (setidaknya Go). Backend memakai LLVM 19 (D60),
  sedangkan rustc di mesin ini memakai LLVM 23. Jadi bitcode runtime
  Rust tidak bisa ikut LTO dengan kode Hex.
- **Pertanyaan 1: posisi F12 terhadap T146.**
  - (a) **F12 sesudah F11. T146 menunggu T194–T199 saja**: tugas murah
    yang mengejar target HTTP. T200–T203 (inlining, data layout, eliminasi
    cek) pindah ke M6 kalau bagian lain M5 sudah selesai.
  - (b) Semua F12 menjadi syarat T146.
  - (c) Seluruh F12 pindah ke M6.
- **Pertanyaan 2: bagaimana jalur panas runtime sampai ke LLVM.**
  - (a) **Jalur panas ditulis sebagai IR di codegen**, seperti `inc`/`dec`
    di T196. Sisanya tetap panggilan. Tata letak dibagi lewat konstanta
    `hex_runtime::object`.
  - (b) Backend naik ke versi LLVM yang sama dengan rustc, lalu runtime
    ikut LTO. Setiap upgrade Rust memaksa upgrade LLVM di Docker dan
    `inkwell`.
  - (c) Runtime yang panas ditulis ulang di C dan dikompilasi dengan clang
    yang cocok. Bertentangan dengan "runtime ditulis di Rust".
- **Pertanyaan 3: target di overview.**
  - (a) **Tetap.** T194 melaporkan dua pembanding Rust (biasa dan
    mimalloc). Target baru diusulkan dari angka sesudah F12, seperti D62.
  - (b) Diubah sekarang menjadi "tidak lebih lambat dari Rust dengan
    mimalloc" untuk binary trees dan "dalam 1,5×" untuk JSON.
- **Usulan:** (a) untuk ketiganya.
- **Keputusan:** (a) untuk ketiganya.
  - F12 dikerjakan sesudah F11. T146 menunggu T194–T199 saja; T200–T203
    boleh pindah ke M6 kalau bagian lain M5 sudah selesai.
  - Jalur panas runtime ditulis sebagai IR di codegen (T196, T199), dan
    backend tetap memakai LLVM 19.
  - Target di overview tetap. Target baru diusulkan dari angka sesudah
    F12.
- **Status:** diputuskan (Damaera, 2026-11-15)

## [2026-11-15] D123. Build halaman statis (SSG) seperti `next build`
- **Konteks:** Damaera ingin Hex bisa mem-build situs statis seperti
  Next.js SSG. Spec belum menyebut SSG. stdlib §5 hanya membahas halaman
  yang dirender server, dan §4 menyebut `Fs` untuk "directories" (contoh
  `Fs.readDir` dan `Fs.remove`). Yang sudah ada:
  - `Html.t` dan `Html.toString` (T128), dan router `Http` dengan
    `Http.test(app, req)` yang memanggil handler tanpa socket;
  - `Fs` baru punya `readText`, `writeText` dan `withMemory`.
    `writeText` tidak membuat folder induk. Belum ada `readDir`, `mkdir`,
    `copy`, `remove`, atau baca/tulis byte (untuk gambar dan font).

  Jadi hari ini SSG sudah bisa ditulis tangan
  (`Http.test(app, Http.Request.get(p))->Http.Response.text` lalu
  `Fs.writeText`), tetapi hanya untuk file datar di folder yang sudah ada.
- **Pertanyaan 1: bentuknya.**
  - (a) **`Http.prerender(app, ~paths, ~outDir)` di stdlib.** Router yang
    sama dipakai untuk `Http.serve` dan untuk build. Setiap path dipanggil
    seperti `Http.test`, lalu body-nya ditulis ke `outDir`: `/` menjadi
    `index.html`, `/about` menjadi `about/index.html`, path berekstensi
    (`/feed.xml`) ditulis apa adanya. Halaman dinamis (`/posts/:slug`)
    diberikan lewat daftar path, seperti `generateStaticParams`. Status
    selain 200 adalah error yang menunjuk path-nya. Satu program bisa
    `serve` dan `build`, dipilih lewat `Flag`.
  - (b) Perintah `hex export` yang menjalankan program dalam mode khusus
    dan mengikuti link dari `/`. Butuh kontrak baru antara CLI dan
    program, dan path yang tidak ditautkan terlewat.
  - (c) Tanpa API baru: hanya `Fs` dilengkapi, dan cara menulis SSG
    ditunjukkan di contoh.
- **Pertanyaan 2: `Fs` yang dibutuhkan** (wajib untuk (a) dan (c)).
  Nama mengikuti contoh di spec §4 dan arti Node (D92):
  `Fs.mkdir(path, ~recursive=?)`, `Fs.readDir` (memberi `entry` dengan
  `name`, `path`, `isDir`), `Fs.copy` (rekursif untuk folder, seperti
  `fs.cp`), `Fs.remove(path, ~recursive=?)`, `Fs.readBytes` dan
  `Fs.writeBytes` dengan `Bytes`. Semuanya ikut `Fs.withMemory`.
- **Pertanyaan 3: kapan.**
  - (a) **M5, dua tugas di F5 (Halaman HTML)**: `Fs` direktori dan byte,
    lalu `Http.prerender` dengan contoh `examples/site/` (halaman, posts
    dinamis, aset dari `public/`).
  - (b) M6, bersama `Path` (T155) dan `Fs.open` (T160).
- **Di luar cakupan:** Markdown (kalau perlu, paket `hex/markdown`, bukan
  stdlib), ISR atau revalidate, optimasi gambar, dan reload browser di
  `hex dev` (sudah di M6).
- **Usulan:** (a) untuk pertanyaan 1 dan 3, dan daftar `Fs` di atas.
  `prerender` tipis di atas `Http.test` yang sudah teruji, dan halaman
  tidak perlu ditulis dua kali untuk server dan situs statis.
- **Keputusan:** (a) untuk pertanyaan 1 dan daftar `Fs` di pertanyaan 2;
  (b) untuk pertanyaan 3.
  - `Http.prerender(app, ~paths, ~outDir)` memakai router yang sama
    dengan `Http.serve`.
  - Dikerjakan di M6, sesudah `Path` (T155): T204 (`Fs` direktori dan
    byte) dan T205 (`Http.prerender` dan `examples/site/`).
- **Status:** diputuskan (Damaera, 2026-11-15), belum dibuat

## [2026-11-15] D124. Bentuk korpus `testdata/fuzz/` dan tipe yang bisa di-fuzz (T138)
- **Konteks:** stdlib §7: input yang membuat target `fuzz...` gagal
  disimpan di `testdata/fuzz/` dan dijalankan ulang sebagai test biasa.
  Spec tidak menyebut bentuk filenya. Go memakai satu file per input, di
  `testdata/fuzz/FuzzName/<hash>`, berisi `go test fuzz v1` lalu satu
  literal Go per argumen. Generator dibuat compiler dari tipe parameter
  (D91), jadi pembacanya bisa dibuat dengan cara yang sama.
- **Opsi bentuk file** (satu file per input, di
  `testdata/fuzz/fuzzName/<hash>`, seperti Go):
  - (a) **JSON:** satu baris `hex fuzz v1`, lalu satu nilai JSON per
    argumen, dengan aturan `@deriving(json)` (record sebagai objek, varian
    sebagai `{"tag": ...}`, `bytes` sebagai base64). Mudah dibaca dan
    diedit tangan, dan dibaca ulang dengan kode yang sudah ada.
  - (b) **Literal Hex,** seperti `Show` (`{id: 1, name: "a"}`): paling mirip
    Go, tetapi compiler harus bisa mem-parse ulang nilai, termasuk float,
    escape dan varian.
- **Tipe yang bisa di-fuzz:** angka, `bool`, `char`, `string`, `bytes`,
  `array`, `option`, `result`, tuple, serta record dan varian dari tipe
  itu, diturunkan otomatis seperti `Eq` dan `Show`. Fungsi, `Shared`,
  `Channel`, tipe `opaque` dan `Map` adalah error compile yang menunjuk
  parameternya.
- **Lama jalan:** `-fuzz` berjalan sampai dihentikan atau sampai input
  pertama yang gagal, seperti Go. `-fuzztime 10s` atau `-fuzztime 1000x`
  membatasinya.
- **Usulan:** (a) JSON; tipe dan lama jalan seperti di atas.
- **Keputusan:** (a) JSON, dengan tipe dan lama jalan seperti di atas.
- **Status:** diputuskan (Damaera, 2026-11-15)

## [2026-11-15] D125. Bentuk `hex prof`: cara sampling dan keluarannya (T139)
- **Konteks:** overview: `hex prof` adalah "profiler in pprof format" yang
  juga melaporkan alokasi heap yang tidak terduga dan salinan
  copy-on-write yang besar. Plan T139: sampler di runtime, stack Hex lewat
  frame pointer (kedua backend sudah menyimpannya), dan format keluaran
  diputuskan di tugas ini. macOS tidak punya timer per thread
  (`timer_create`), Linux punya.
- **Usulan cara pakai:** `hex prof [--release] [-o <file>] [<file.hex>]
  [-- argumen...]` membangun program seperti `hex build` (binary di
  `target/prof/`), menjalankannya sampai selesai, lalu:
  - menulis `hex.pprof` (atau `-o`): protobuf `profile.proto` tanpa gzip,
    yang dibaca `go tool pprof`, speedscope dan Pyroscope;
  - mencetak ringkasan teks: fungsi Hex terpanas (self dan total, dalam
    persen sampel), tempat alokasi heap terbanyak, dan salinan
    copy-on-write terbesar per tempat, masing-masing 10 teratas.
- **Usulan sampling:** sama di macOS dan Linux. Satu thread sampler
  membangunkan diri 1000 kali per detik (`HEX_PROF_HZ` mengubahnya) dan
  mengirim `SIGPROF` (`pthread_kill`) ke setiap worker yang sedang
  menjalankan task. Handler-nya membaca pc dan frame pointer, berjalan di
  rantai frame pointer di dalam stack task itu (maksimal 64 frame), dan
  menaruh hasilnya di buffer milik worker tanpa alokasi. Jadi yang diukur
  adalah waktu task berjalan, bukan waktu worker tidur. Frame runtime
  dibebankan ke fungsi Hex yang memanggilnya di ringkasan; di file pprof
  frame runtime tetap ada dengan nama simbolnya.
- **Alokasi:** seperti Go, satu sampel per rata-rata 512 KiB yang
  dialokasikan di heap, dengan stack-nya. Escape analysis belum ada, jadi
  untuk sekarang semua alokasi heap dilaporkan per tempat; nanti yang
  sudah ditaruh di stack tidak muncul lagi.
- **Salinan:** setiap salinan `array` dan `bytes` karena copy-on-write
  dicatat dengan ukuran dan stack-nya. Salinan record terjadi di kode yang
  dikompilasi, ukurannya tetap dan kecil, jadi tidak dicatat.
- **Nama fungsi:** CLI membaca tabel simbol binary (crate `object`, yang
  sudah ada di dependency tree lewat Cranelift) dan memetakan simbol
  fungsi Hex kembali ke nama Hex-nya (`fib`, `Array.map<int>`).
- **Opsi lain:** (b) timer CPU per thread (`timer_create` di Linux,
  `setitimer` untuk seluruh proses di macOS): mengukur waktu CPU, tetapi
  perilakunya beda per OS dan `setitimer` di macOS tidak membagi sampel
  dengan adil antar thread.
- **Keputusan:** seperti usulan.
- **Status:** diputuskan (Damaera, 2026-11-15)

## [2026-11-15] D126. Sisa `Flag` setelah subset D39 (T140)
- **Konteks:** spec hanya menyebut "command-line parsing into a record via
  `@deriving(flags)`" (stdlib §6) dan contoh `--port 8080 --verbose`. D39
  membuat subsetnya di M2: field `int`, `float`, `bool`, `string` dan
  `option`, bentuk `--name value` dan `--name=value`, `--`, dan
  `~defaults`. Plan T140: sisanya diputuskan di tugas ini. Yang belum ada
  sekarang:
  - `--help` adalah `UnknownFlag("--help")`;
  - error tampil apa adanya, seperti `error: UnknownFlag("--prot")`;
  - belum ada nama pendek, ganti nama, flag berulang, argumen posisi,
    atau pilihan dari varian.
- **Usulan isi** (mengikuti Go `flag` dan derive `clap`, yang dibuat
  compiler dari record):
  1. **Bantuan:** `-h` dan `--help` memberi `Error(Help(text))`, sebuah
     kasus baru di `flagError`. `text` dibuat dari record: baris usage,
     lalu satu baris per flag dengan nama, tipe, default dari
     `~defaults`, dan teks dari `@flag.help("...")`. Kalau `main`
     mengembalikan error yang akarnya `Help`, programnya mencetak teks
     itu ke stdout dan keluar dengan 0, seperti Go, bukan
     `error: ...` dan 1.
  2. **Pesan error yang jelas:** `Show` untuk `flagError` jadi kalimat,
     seperti `unknown flag --prot; did you mean --port?` atau
     `--port needs an int, not "abc"`, lalu
     `run with --help to see the flags`.
  3. **Atribut field:** `@flag.short("p")` untuk `-p 8080` dan
     `-p=8080` (tanpa gabungan `-abc`), `@flag.name("listen")` untuk
     mengganti nama, dan `@flag.help("...")`.
  4. **`bool`:** `--no-verbose` juga ada, untuk mematikan default `true`.
  5. **Berulang:** field `array<int|float|string>`, seperti
     `--tag a --tag b`. Defaultnya `[]` kalau `~defaults` tidak
     memberinya.
  6. **Argumen posisi:** satu field `@flag.rest files: array<string>`
     mengumpulkan argumen yang bukan flag. Tanpa field itu, argumen
     seperti itu tetap `UnexpectedArgument`.
  7. **Pilihan:** field bertipe varian tanpa payload (`type level = Debug
     | Info`) dibaca dari `--level debug`, dengan nama kasus dalam
     kebab-case. Error-nya menyebut pilihan yang ada.
- **Tidak termasuk (nanti, kalau perlu):** subcommand, gabungan `-abc`,
  nilai dari variabel lingkungan, angka lebar tetap (`i32`) dan
  `duration`.
- **Opsi lain:** (b) hanya 1–3 (bantuan, pesan, atribut), sisanya
  ditunda.
- **Keputusan:** usulan, ketujuhnya; `main` yang mengembalikan `Help`
  mencetak teksnya ke stdout dan keluar dengan 0.
- **Status:** diputuskan (Damaera, 2026-11-15)

## [2026-11-16] D127. Rincian `hex build --target` (T141)
- **Konteks:** D88 memutuskan `zig cc` untuk link silang, Linux silang
  statis dengan musl, dan runtime per target; Windows ditunda (D113).
  Yang belum diputuskan:
  - nama target di baris perintah;
  - letak runtime per target;
  - arah Linux → macOS, yang butuh SDK Apple (framework `Security` dan
    `CoreFoundation` dipakai runtime untuk sertifikat TLS);
  - apa arti `--target` yang sama dengan host di Linux.
  Di mesin ini `zig` dan target Rust selain `aarch64-apple-darwin` belum
  terpasang.
- **Usulan:**
  1. **Nama:** `x86_64-linux`, `aarch64-linux`, `x86_64-macos`,
     `aarch64-macos`, dengan `arm64` sebagai nama lain `aarch64` (seperti
     `zig`). Target yang tidak dikenal: error yang menyebut keempatnya.
  2. **Runtime:** `runtimes/<target>/libhex_runtime.a` di samping `hex`,
     atau `HEX_RUNTIME_DIR`. `scripts/runtimes.sh` membangun keempatnya:
     `cargo build --target`, dengan `zig cc` sebagai compiler C untuk
     musl (mimalloc, ring).
  3. **Link:**
     - Target dengan OS yang sama dengan host memakai `cc` host (macOS:
       `-arch x86_64`).
     - Linux dari mana pun memakai `zig cc -target <arch>-linux-musl`,
       statis.
     - macOS dari Linux butuh `SDKROOT` yang menunjuk ke MacOSX.sdk;
       tanpanya, error yang jelas. Arah ini tidak diuji di M5, karena SDK
       tidak boleh dibagikan.
  4. **`--target` di Linux:** selalu musl statis, juga kalau sama dengan
     arsitektur host. Tanpa `--target` tetap glibc host.
  5. **Codegen:** Cranelift dengan fitur `x86` dan `arm64`; LLVM sudah
     punya semua target. Paket `[native]` di-build dengan
     `cargo --target` dan `zig cc` yang sama.
- **Perlu dipasang:** `brew install zig`, dan `rustup target add
  x86_64-apple-darwin aarch64-unknown-linux-musl
  x86_64-unknown-linux-musl`. Image Docker Linux juga mendapat `zig`.
- **Keputusan:** usulan 1–5, dan alat-alatnya boleh dipasang.
- **Status:** diputuskan (Damaera, 2026-11-16)

## [2026-11-16] D128. Rincian binary jadi untuk paket native (T145)
- **Konteks:** D89 memutuskan binary jadi per target di dalam arsip paket,
  dibuat oleh `hex publish --native-targets`, dan dipakai tanpa toolchain
  Rust. Binding `src/native.hex` dibuat `hex` sendiri dari sumber crate,
  jadi tidak butuh `cargo`; hanya library statis crate itu yang butuh.
  Yang belum diputuskan:
  - **ABI Linux:** build Linux tanpa `--target` memakai glibc host,
    sedangkan `--target *-linux` memakai musl statis (D127). Library Rust
    yang dibuat untuk musl tidak bisa di-link ke program glibc, dan
    sebaliknya.
  - **Ukuran:** library statis sqlite di debug 29–90 MB; di release tanpa
    debuginfo jauh lebih kecil, tetapi tetap beberapa MB per target. Arsip
    di `packages/registry/` ikut di-commit ke git.
  - **Kapan dipakai:** apakah binary jadi menang atas `cargo` yang
    terpasang, dan bagaimana kalau versi `hex` yang membuatnya berbeda.
- **Usulan:**
  1. **Target:** `--native-targets all` (atau daftar dengan koma) membuat
     enam: keempat target `--target` (Linux musl), ditambah
     `x86_64-linux-gnu` dan `aarch64-linux-gnu` untuk build Linux biasa.
     glibc dibuat oleh `zig cc` untuk glibc 2.28, supaya jalan di distro
     lama juga. Perlu `rustup target add` dua target gnu.
  2. **Bentuk:** `native/prebuilt/<target>/lib.a` (release, tanpa
     debuginfo), ditambah `native/prebuilt/hex.toml` yang mencatat versi
     `hex` dan targetnya. Semuanya ikut checksum arsip dan pemeriksaan
     file seperti yang lain.
  3. **Pemakaian:**
     - Kalau ada binary jadi untuk target build dan versi `hex` cocok,
       itu yang dipakai, juga kalau `cargo` terpasang (seperti napi-rs).
     - Kalau tidak ada, dibangun dari sumber dengan `cargo`.
     - Tanpa keduanya: error yang menyebut target yang tersedia dan cara
       memasang Rust.
     - Paket di path (yang sedang dikembangkan) tetap dari sumber, kecuali
       ia punya `native/prebuilt/` sendiri.
  4. **Registry di repo:** `hex/sqlite` di `packages/registry/` tetap tanpa
     binary jadi, supaya git tidak membengkak. Test memakai crate native
     kecil tanpa C, di registry sementara.
- **Keputusan:** usulan 1–4.
- **Status:** diputuskan (Damaera, 2026-11-16)

## [2026-11-16] D129. Sumber zona waktu lokal untuk `Date` (T153)
- **Konteks:** `Date` (stdlib §4, D92) mengikuti JS: waktu lokal dan UTC,
  `getTimezoneOffset`, dan setter yang menormalkan nilai. Zona lokal
  dibaca dari `TZ` atau zona sistem (`/etc/localtime`, file TZif). Plan
  T153 meminta pilihan crate atau parser sendiri ditanyakan dulu. Zona
  bernama selain lokal dan UTC tetap pertanyaan terbuka di spec (stdlib
  §10), jadi tidak termasuk di sini. Belum ada crate waktu di dependency
  tree.
- **Opsi:**
  - (a) **Crate `tz-rs`:** kecil, tanpa dependency, Rust murni. Ia membaca
    TZif v1–v3 dan aturan POSIX `TZ` (`EST5EDT,M3.2.0,M11.1.0`), termasuk
    footer TZif untuk tahun setelah transisi terakhir. Dipakai di runtime.
  - (b) **Parser TZif sendiri** di runtime: sekitar 400 baris dengan
    aturan POSIX. Tanpa dependency, tetapi semua kasus tepinya ditulis dan
    diuji sendiri.
- **Usulan:** (a) `tz-rs`. Isi lainnya mengikuti plan:
  - `Date` disimpan sebagai milidetik sejak epoch;
  - setter mengubah `let mut` lewat D9;
  - test dibandingkan dengan Node 24 untuk beberapa nilai `TZ`.
- **Keputusan:** (a) `tz-rs`, dengan isi lainnya seperti usulan.
- **Status:** diputuskan (Damaera, 2026-11-16)

## [2026-11-18] D130. Pool blocking: worker yang berputar, dan panggilan `#[export(blocking)]` yang pendek
- **Konteks:** reference §13 berkata `#[export(blocking)]` "runs a long
  call on a separate thread pool and parks the Hex task, so the scheduler
  never stalls". `hex/sqlite` memakainya untuk setiap query, dan query
  sqlite lokal hanya beberapa mikrodetik: tiap query pindah ke pool dan
  kembali. Di `docs/bench/m5.md` sqlite Hex 0,28× Go.
  - Commit 3f25563 membawa prototipe yang belum diuji waktu itu: antrean
    pool tanpa kunci, dan worker serta thread pool yang berputar mencari
    kerja 50 µs sebelum tidur (`blocking.rs`, `sched.rs`). Overflow
    penghitungnya diperbaiki di c09c3e7, dan cek penuh lolos.
  - Angka (macOS arm64, 11 inti, 8 worker, 3 detik, mesin sedang sibuk
    oleh container lain, jadi kasar; tiap pasangan diukur bergantian):

    | sqlite `single` | query/detik | CPU user + sys |
    |---|---|---|
    | tanpa berputar (antrean lama atau baru) | 100–124 ribu | 11–25 s |
    | berputar (sekarang) | 110–260 ribu | 23–27 s |
    | panggilan dijalankan langsung di worker (percobaan) | 290 ribu | 19–20 s |
    | Go | 660–710 ribu | 17–18 s |

    | HTTP `/plaintext` | tanpa berputar | berputar (sekarang) |
    |---|---|---|
    | 1 koneksi | 25 ribu req/s, CPU user 1,1 s | 27–30 ribu, 3,8–4,1 s |
    | 4 koneksi | 63 ribu, 3,7 s | 53–56 ribu, 16–18 s |
    | 8 koneksi | 83–86 ribu, 6 s | 83–88 ribu, 17 s |
    | 64 koneksi | 130–147 ribu, 8–10 s | 136 ribu, 10 s |

  - Jadi berputar menggandakan sqlite, tetapi server HTTP dengan beban
    ringan memakai CPU 3–4,5 kali lebih banyak, dan 13% lebih lambat di 4
    koneksi. Antrean tanpa kunci saja tidak mengubah angka.
  - Tanpa pindah thread pun sqlite baru 0,42× Go. Profilnya (8 worker,
    24 detik-thread): `hex_dec`/`hex_alloc`/`hex_alloc_heap` 17% (objek
    dan penghitung atomik yang dipakai bersama; T195 dan T196), mutex WAL
    milik sqlite 12% (Go juga kena), dan mutex pool koneksi di driver
    (`lend`, `give_back`) 5%.
- **Opsi:**
  - (a) **Biarkan berputar.** sqlite 0,28× Go; biaya CPU di atas tetap.
  - (b) **Cabut berputar, simpan antrean tanpa kunci.** HTTP kembali
    seperti sebelum prototipe; sqlite kembali ke ±0,15× Go sampai (c)
    atau (d) dikerjakan. `docs/bench/m5.md` dan baseline sqlite diukur
    ulang.
  - (c) **Jalankan di worker, dengan penjaga** (seperti Go untuk cgo):
    panggilan `blocking` jalan di thread worker itu sendiri; thread
    penjaga melihat worker yang tertahan lebih dari ±50 µs dan
    membangunkan worker cadangan untuk mengambil antreannya. Scheduler
    tetap tidak macet; yang berubah hanya kalimat "on a separate thread
    pool" di reference §13. Perubahan runtime yang cukup besar (worker
    cadangan, jumlah worker yang berubah-ubah), jadi tugas sendiri.
  - (d) **Tanpa mengubah spec:** T195 dan T196 dulu (sudah di plan), lalu
    pool koneksi `hex/sqlite` tanpa satu mutex bersama; ukur lagi.
- **Usulan:** (b) sekarang, lalu (d), lalu (c) sebagai tugas baru di F12
  sesudah T196 kalau sqlite masih jauh dari Go. Alasannya: server HTTP
  adalah pemakaian utama, dan CPU 3–4,5 kali pada beban ringan lebih
  mahal daripada sqlite 2 kali lebih cepat; (c) memberi sqlite lebih
  banyak daripada berputar tanpa biaya itu.
- **Keputusan:** (b), dikerjakan sebagai T206. (d) berjalan lewat T195
  dan T196 yang sudah di plan. (c) belum diputuskan: ditanyakan lagi
  dengan angka sesudah T196, karena mengubah kalimat di reference §13.
- **Hasil (b)** (macOS arm64, mesin lebih tenang): HTTP kembali seperti
  sebelum prototipe (4 koneksi: 83 ribu req/s dengan CPU user 3,6 s,
  dari 66 ribu dan 19,5 s); Postgres 21,2 → 24,9 ribu query/detik;
  sqlite 250 → 157 ribu query/detik (0,16× Go).
- **Angka sesudah T196 dan sampai akhir M5** (2026-11-19, mesin tenang,
  `docs/bench/m5.md`): sqlite 139–140 ribu query/detik, Go 862–874 ribu:
  0,16× Go. T195 dan T196 tidak mengubahnya. Dari (d) yang tersisa
  adalah pool koneksi `hex/sqlite` tanpa satu mutex bersama; (c) masih
  menunggu keputusan, dan sudah ditanyakan lagi hari ini.
- **Keputusan (c)** (Damaera, 2026-11-19): dikerjakan, sebagai T207.
  Panggilan blocking jalan di stack thread worker yang menjalankan
  task-nya; thread penjaga mengganti worker yang tertahan lama dengan
  worker cadangan. Kalimat di reference §13 diganti.
- **Hasil (c)** (macOS arm64, 8 worker): sqlite 140 → 612 ribu
  query/detik (0,16 → 0,70× Go); Postgres tidak berubah.
- **Status:** (b) dan (c) diputuskan (Damaera, 2026-11-19)

## [2026-11-19] D131. Tata letak string pendek (T201)
- **Konteks:** overview, Data layout: "Strings up to 15 bytes are stored
  inline, with no allocation." T201 meminta tata letaknya diputuskan
  sekali, bersama kapasitas untuk append di tempat (R17), sebelum
  dikerjakan. Sekarang setiap string adalah objek: header 24 byte,
  panjang 8 byte, lalu byte-nya; nilai string adalah satu pointer
  (8 byte). String 5 byte memakai 40 byte di heap, satu alokasi dan satu
  hitungan referensi.
- **Yang diukur** (penghitung sementara di runtime, macOS arm64):
  | Program | Alokasi | String baru | ≤ 7 byte | 8–15 byte | Lebih panjang |
  |---|---|---|---|---|---|
  | JSON 5.000 record × 20 | 4.600.092 | 1.600.024 | 1.400.001 (30% alokasi) | 100.002 (2%) | 100.021 |
  | Record update, 1.000 request | 88 per request (arena) | 19 per request | 14 | 0 | 5 |

  Hampir semuanya kunci objek dan nilai pendek di pohon `Json` (`id`,
  `name`, `tags`, `"a"`, `"Jakarta"`). Generator benchmark memakai kunci
  pendek; di data nyata kunci 8–15 byte (`created_at`, `description`)
  lebih sering daripada di sini. Decoder `@deriving(json)` tidak
  mengalokasikan kunci sama sekali.
- **Opsi:**
  - (a) **Nilai 16 byte, seperti spec:** sampai 15 byte di dalam nilai;
    yang lebih panjang pointer dan panjang. Menghapus 33% alokasi
    benchmark JSON.
    - Setiap tempat string menjadi dua kali lebar: field record, elemen
      `array<string>`, kunci `Map`, parameter.
    - Yang ikut berubah: tipe baru di IR, kedua backend, hitungan
      referensi, ABI semua fungsi runtime yang menerima atau memberi
      string (ratusan), `hex-ffi`, pohon `Json`, `Channel` dan `Shared`
      berisi string. Ini perombakan terbesar sejak M3.
  - (b) **Nilai tetap 8 byte, dengan tanda di pointer:** objek selalu
    rata 8 byte, jadi bit terendah pointer selalu 0. Bit terendah 1
    berarti string inline: byte pertama memuat tanda dan panjang (0–7),
    tujuh byte sisanya isi string. Menghapus 30% alokasi benchmark JSON
    (93% dari string pendeknya).
    - Lebar nilai, ABI runtime dan `hex-ffi` tidak berubah.
    - Yang berubah: jalur hitungan (`inc`, `dec`, cek unik, shared,
      arena) melewati nilai bertanda, dan pembaca byte string di runtime
      membaca dari nilainya.
    - `==` dua string inline menjadi satu perbandingan kata; `""` dan
      literal sampai 7 byte menjadi konstanta tanpa objek.
    - Kalimat di overview berubah dari 15 menjadi 7 byte.
  - (c) **Tidak sekarang:** T201 pindah ke M6 (D122 mengizinkan) dan
    diputuskan bersama rencana M6.
- **Kapasitas (R17), untuk (a) dan (b):** tetap seperti sekarang, yaitu
  sisa `size` objek di luar teksnya. String inline tidak punya
  kapasitas: append yang hasilnya masih muat tetap inline, yang tidak
  muat membuat objek dengan ruang lebih seperti sekarang. Tidak ada
  field kapasitas baru.
- **Usulan:** (b).
  - Hampir semua hasil (a) pada kedua benchmark, dengan perubahan yang
    jauh lebih kecil dan tanpa melebarkan record dan array.
  - Langkah pertama T201 mengukur biaya cek tanda di `inc`/`dec` pada
    binary trees, yang tidak memakai string. Kalau lebih dari 1%, cek
    itu hanya dipasang untuk nilai bertipe string (tipe sendiri di IR).
  - (b) tidak menutup (a): kalau data nyata menunjukkan string 8–15
    byte penting, lebar nilai bisa diputuskan lagi nanti.
- **Keputusan:** (b), sesuai usulan. Kalimat di overview, Data layout,
  diganti: 15 byte menjadi 7 byte, di dalam nilainya.
- **Hasil** (T201, macOS arm64): JSON 4.600.092 → 3.200.091 alokasi,
  waktu −11%. Cek tanda di `inc`/`dec` untuk semua objek: binary trees
  +0,7% instruksi, +1,3% di penjaga, +4% siklus pada A/B depth 16.
- **Cek hanya untuk nilai bertipe string:** tidak dikerjakan sekarang
  (Damaera, 2026-11-19). Cek tanda tetap untuk semua objek; biayanya
  pada binary trees diterima. Tipe string sendiri di IR (226 tempat di
  codegen) ditinjau lagi saat T202, yang juga mengubah tipe nilai.
- **Status:** diputuskan (Damaera, 2026-11-19)

## [2026-11-19] D132. Tata letak `option`, konstruktor tanpa isi dan array record (T202)
- **Konteks:** overview, Data layout: "Arrays of records store the
  records flat and unboxed, not as pointers" dan "`option` of a pointer
  uses the null value and takes no extra space". T202 meminta tata
  letaknya diputuskan dulu, dan tata letak sekarang dicek dulu.
- **Tata letak sekarang** (diukur dengan `HEX_STATS`, seribu nilai
  masing-masing):
  - Setiap konstruktor adalah objek, juga yang tanpa isi: `None`,
    `Leaf`, `Ok()` masing-masing satu alokasi 32 byte.
  - `Some(x)` satu objek 40 byte, apa pun `x`.
  - Record di dalam array adalah pointer ke objeknya (48 byte untuk dua
    `int`).
- **Yang diukur** (penghitung sementara di runtime, macOS arm64):
  | Program | Alokasi | Objek tanpa isi (32 byte) | Objek satu isi (40 byte) |
  |---|---|---|---|
  | Binary trees depth 16 | 30.059.195 | 15.073.281 (50%): `Leaf` | 2 |
  | JSON 5.000 record × 20 | 3.200.091 | 100.002 (3%): `Null` | 1.500.045 (47%): simpul `Json` |

  Tidak ada benchmark di suite yang menyimpan record di array, jadi
  bagian (3) di bawah tidak akan terlihat di angka yang ada.
- **Tiga bagian, dari yang paling kecil:**
  1. **Konstruktor tanpa isi menjadi nilai, bukan objek.** Memakai
     nilai bertanda dari T201: bit terendah 1, byte terendah `0x11`
     (string pendek tidak pernah memakainya), tag di atasnya. Tidak ada
     alokasi dan tidak ada hitungan; `inc`/`dec` sudah melewatinya.
     Membaca tag mendapat satu tes bit. Binary trees kehilangan separuh
     alokasinya.
  2. **`option<T>` tanpa objek kalau `T` disimpan sebagai objek:**
     `Some(x)` adalah `x` sendiri, `None` nilai bertanda dengan byte
     terendah `0x21` dan kedalaman di atasnya, supaya `Some(None)` dan
     `Some(Leaf)` tetap berbeda dari `None`. Bukan nol seperti kalimat
     di overview: kode hasil kompilasi tidak lagi mengetes null (T201),
     dan nol tidak bisa membedakan `option` bersarang. `Some` dari
     angka (`option<int>`) tetap objek; `None`-nya ikut bagian 1.
  3. **Array record datar.** Elemen menyimpan field record langsung.
     Ini yang terbesar: array butuh keterangan per elemen (field mana
     yang dihitung) sebagai ganti satu flag; semua fungsi array di
     runtime, salinan keluar arena, `Shared`, `hex-ffi`, codec JSON dan
     SQL ikut berubah; membaca satu elemen sebagai nilai butuh objek
     baru kecuali hanya field-nya yang dibaca.
- **Opsi:**
  - (a) Bagian 1 dan 2 sekarang sebagai T202; bagian 3 menjadi tugas
    sendiri di M6, dengan benchmark array record dibuat lebih dulu.
  - (b) Ketiganya sekarang.
  - (c) Bagian 1 saja.
  - (d) Semuanya pindah ke M6 (D122 mengizinkan).
- **Tipe string sendiri di IR (D131):** ditinjau di sini seperti
  diminta. Bagian 1 dan 2 menambah nilai bukan-objek lain, yang semuanya
  dilewati tes bit yang sama, jadi tipe itu tetap tidak dibutuhkan.
- **Usulan:** (a). Bagian 1 memberi hasil terbesar yang terukur dengan
  perubahan yang terpusat (konstruktor dan pembacaan tag di kedua
  backend, pembuat dan pembaca varian di runtime dan `hex-ffi`).
  Bagian 3 lebih besar dari T201 dan belum punya angka; memutuskannya
  tanpa benchmark berarti menebak.
- **Keputusan:** (a). Bagian 1 dan 2 dikerjakan sebagai T202; array
  record datar menjadi tugas sendiri di M6, dengan benchmark array
  record dibuat lebih dulu.
- **Hasil** (T202, macOS arm64): bagian 1: binary trees depth 18
  137,0 → 68,3 juta alokasi, instruksi −41%. Bagian 2: benchmark
  `option<record>` 2.296.884 → 46.884 alokasi, instruksi −42%. Kalimat
  di overview disesuaikan: `None` adalah nilai yang tidak dimiliki
  pointer mana pun, bukan nol.
- **Array record datar masuk M6 (Damaera, 2026-11-20):** fase F5 di
  `docs/plan-m6.md`, T229 (benchmark lebih dulu) dan T230 (tata letak
  diputuskan dengan angka itu, lalu dikerjakan atau dihentikan).
- **Status:** diputuskan (Damaera, 2026-11-19)

## [2026-11-20] D133. M6 berfokus ke htmx 4 dan ekstensinya: `Alpine` dihapus, island WASM dibatalkan
- **Konteks:** D101 memilih htmx dan Alpine di M5 dan island WASM di M6,
  karena Hex tidak punya jalan lain untuk state di sisi klien tanpa string
  JS. htmx 4 (4.0.2, 2026-11-18; dokumentasi di `four.htmx.org`, dibaca
  2026-11-20) menambah `hx-live`, ekstensi untuk state dan binding di DOM
  (`:class`, `:text`, `:hidden`, `hx-live="..."`, `data-*` sebagai state)
  tanpa round-trip ke server, dan memindahkan SSE, WebSocket, multipart
  streaming, preload, riwayat dan merge `<head>` ke ekstensi resmi.
  Dokumentasi di `htmx.org` masih menulis 2.x.
- **Dua pertanyaan Damaera:** apakah Alpine masih perlu, dan apakah
  island masih perlu kalau htmx dengan ekstensinya cukup.
- **Keputusan:**
  - **`Alpine` dihapus di M6** (T209): modul `Alpine`, konversi `x-*` di
    `hex html-to-hex`, test dan snapshot-nya, stdlib §5, README dan
    `examples/m5/links`. Atribut `x-*` yang tidak dikenal tetap lewat
    jalan keluar `Attr` biasa.
  - **Island WASM dibatalkan**, bukan ditunda: F3 (backend wasm), F4
    (island) dan F5 (build wasm, ukuran, test browser) keluar dari M6.
    Tugas T166–T177 dibatalkan; nomornya tidak dipakai lagi. T178 (`hex dev`
    me-reload browser) tetap.
    `hex-runtime-core` (T167) ikut batal, karena alasannya hanya wasm.
    Ditinjau lagi hanya kalau ada kebutuhan nyata yang tidak tertutup
    htmx 4.
  - **`Htmx` bertipe menargetkan htmx 4**, bersama ekstensi resminya
    (T210–T211).
  - D101 (bagian Alpine dan M6), D105 dan D106 digantikan oleh keputusan
    ini. `Http.live` tetap dihapus. D109 tetap, tanpa `Cmd` dan tanpa
    pemanggil island; `Api.Client` hanya untuk `Http.client` di server
    dan `Api.href` untuk link dan htmx.
- **Yang harus diubah:** plan-m6 (sudah, 2026-11-20), roadmap (sudah), lalu
  di T154: stdlib §5 (tabel tingkat interaktivitas), reference
  (`@client` tidak jadi ditambah), overview (wasm di urutan langkah
  compiler tidak jadi ditambah).
- **Yang belum diputuskan:** lihat D134.
- **Status:** diputuskan (Damaera, 2026-11-20)

## [2026-11-20] D134. Bentuk `Htmx` bertipe untuk htmx 4, ekstensi, dan `hx-live` (T210–T211)
- **Konteks:** tujuan "bertipe dari SQL sampai HTML" menolak string JS di
  atribut (D101). `hx-live` justru berisi ekspresi JS sebagai string
  (`:class="open && 'active'"`, `hx-live="..."`), dan dievaluasi lewat
  `new Function()` (jadi butuh `hx-csp` kalau CSP ketat). htmx 4 juga
  mengubah banyak hal dari 2.x: `hx-get` tidak lagi menyertakan form
  (`hx-include="closest form"`), pewarisan atribut harus eksplisit
  (`:inherited`), `hx-sse:*` dan `hx-ws:*` menggantikan `sse-*` dan
  `ws-*`, header `HX-Source` dan `HX-Target` menggantikan `HX-Trigger`,
  `HX-Trigger-After-*` dihapus, respons 4xx dan 5xx ikut di-swap, dan
  ada atribut baru (`hx-action`, `hx-method`, `hx-query`, `hx-status`,
  `hx-validate`, `hx-config`, `hx-pending`, `<hx-partial>`).
- **Opsi `hx-live`:**
  - (a) Hanya jalan keluar yang terlihat: `Htmx.Live.unchecked(expr)`,
    seperti `Alpine.unchecked` dulu; tanpa kosakata bertipe.
  - (b) Kosakata kecil bertipe atas `data-*`, `aria-*` dan class
    (`Htmx.Live.class`, `text`, `hidden`, `toggle`, `take`), yang
    diterjemahkan ke ekspresi saat render, ditambah jalan keluar (a).
  - (c) Tidak ada dukungan `hx-live` di stdlib; pengguna menulis atribut
    mentah lewat `Attr`.
- **Opsi ekstensi:** semua ekstensi inti (`hx-sse`, `hx-ws`,
  `hx-multipart`, `hx-preload`, `hx-history-cache`, `hx-head`,
  `hx-targets`, `hx-download`, `hx-pending`, `hx-alpine-compat` tidak
  perlu) atau hanya yang punya sisi server di Hex. `hx-ws` butuh server
  WebSocket, yang masih "setelah v0.1"; `hx-sse` dan `hx-multipart` bisa
  di atas streaming `Http.html` (T129).
- **Pertanyaan lain:** bagaimana `htmx.js` dan ekstensinya dilayani
  (ditanam di binary seperti aset D106, atau dari CDN), dan versi mana
  yang dikunci.
- **Usulan:** (b) untuk `hx-live`, karena memberi tipe untuk kasus yang
  paling umum dan tetap memperlihatkan jalan keluarnya waktu review;
  ekstensi: semua yang bisa dilayani tanpa WebSocket (`hx-sse`,
  `hx-multipart`, `hx-preload`, `hx-history-cache`, `hx-head`,
  `hx-targets`, `hx-download`, `hx-pending`); `htmx.js` v4 dan
  ekstensinya ditanam di binary dengan versi dikunci di `hex.toml`.
- **Keputusan (Damaera, 2026-11-20):**
  - **`hx-live`: (b).** Kosakata kecil bertipe (`Htmx.Live.class`,
    `text`, `hidden`, `toggle`, `take`) ditambah jalan keluar
    `Htmx.Live.unchecked(expr)`.
  - **Ekstensi: semua ekstensi inti,** termasuk `hx-ws`, karena server
    WebSocket masuk M6 lewat D135: `hx-sse`, `hx-ws`, `hx-multipart`,
    `hx-preload`, `hx-history-cache`, `hx-head`, `hx-targets`,
    `hx-download` dan `hx-pending`. `hx-alpine-compat` tidak.
  - **`htmx.js`: terserah pengguna** (Damaera: "mungkin terserah
    user?"), dengan tiga cara:
    - salinan bawaan yang ikut rilis compiler, dilayani lewat satu
      baris di router dan `Htmx.script()` di layout; hanya masuk ke
      binary kalau dipakai. Bentuk persisnya di T210;
    - file sendiri di `public/` dengan tag `<script>` yang ditulis
      sendiri;
    - CDN, dengan tag `<script>` yang ditulis sendiri.

    `Htmx` punya konstanta versi htmx yang ditargetkannya. Tidak ada
    kunci versi di `hex.toml` (berbeda dari usulan di atas).
  - **Folder `public/`** dilayani lewat `Http.static` (T216) yang
    ditulis di router, bukan otomatis. **Layout** adalah fungsi Hex
    biasa yang mengembalikan `Html.t`; JS dan CSS sendiri adalah file di
    `public/` yang disebut di sana. Tidak ada halaman layout khusus.
- **Status:** diputuskan (Damaera, 2026-11-20)

## [2026-11-20] D135. Server web untuk htmx 4: SSE, WebSocket, form, JSON dan cookie di `Http` (T212–T218)
- **Konteks:** htmx 4 dengan ekstensinya (D133, D134) hanya berguna kalau
  server Hex bisa melayaninya. Diperiksa di kode dan `lib/std/http.hex`
  (2026-11-20), M5 sudah punya:
  - JSON: `Http.json`, `Http.Request.json`, `Response.json`;
  - form: `Http.Request.formData` untuk `urlencoded` dan **field teks**
    `multipart/form-data`; field file sengaja dilewati ("with a later
    task", `http/form.rs`);
  - body streaming hanya untuk `Html` (`Body.Html`, T129);
  - satu middleware (`Http.Middleware.logger`), `Http.use`, dan header
    `set-cookie` yang dipisah per nilai di `Http.Headers.entries`.
  Belum ada: API cookie (`examples/m5/links` membaca dan menandatangani
  cookie dengan tangan), body streaming untuk selain `Html`, SSE, server
  WebSocket, field file di `formData`, file statis dan `Mime`, dan
  middleware lain (CORS, CSRF, rate limit, request id, recover).
  Spec (`stdlib.md` §8) menaruh WebSocket sebagai paket resmi
  `hex/websocket`, dan §9 menanyakan apakah ia masuk `std`; roadmap
  menaruhnya "setelahnya".
- **Permintaan Damaera (2026-11-20):** server harus punya SSE, WebSocket,
  form dan JSON, sekurang-kurangnya untuk melayani htmx, dan mungkin
  cookie.
- **Keputusan:** masuk M6 sebagai tugas T212–T218 di `docs/plan-m6.md`:
  cookie (dengan cookie bertanda tangan), body streaming dan SSE, server
  WebSocket, form dengan field file dan JSON yang didekode ke tipe,
  file statis dengan `Mime`, dan middleware dasar. WebSocket tidak lagi
  "setelah v0.1" untuk sisi server.
- **Masih terbuka:**
  - (a) WebSocket di `std` (`Http.WebSocket`), atau tetap paket
    `hex/websocket` yang dibuat di M6. Usulan: `std` untuk server, karena
    `hx-ws` butuh upgrade di dalam `Http.serve`; klien WebSocket tetap
    paket.
  - (b) Helper session di atas cookie bertanda tangan (`Http.Session`
    dengan penyimpanan di memori, `Shared<Map>`) atau hanya cookie.
    Usulan: hanya cookie bertanda tangan di M6; session mengikuti kalau
    contohnya memerlukannya.
  - (c) Form ke record lewat `@deriving(from)` atau hanya `Form.t`.
  - (d) Usulan tambahan dari tinjauan stdlib (hashing password argon2,
    email SMTP, job dan cron, cache dengan TTL, metrics, CSV, Decimal,
    Markdown, OpenAPI dari route bertipe, S3): tidak masuk M6 kecuali
    Damaera memilihnya. Migrasi database sudah ada di T183 (`hex db`).
- **Usulan:** (a) `std` untuk server, (b) hanya cookie, (c) `Form.t` dulu
  dan decode ke record ditunda, (d) semuanya setelah M6, kecuali hashing
  password dan job/cron yang ditinjau sebelum penerimaan T186.
- **Keputusan (Damaera, 2026-11-20):** sesuai usulan. (a) server
  WebSocket di `std` sebagai `Http.WebSocket`, klien tetap paket
  `hex/websocket`; spec §8 dan §9 diubah di T154. (b) hanya cookie
  bertanda tangan. (c) `Form.t` dulu, decode ke record ditunda. (d)
  usulan tambahan di luar M6, kecuali hashing password dan job/cron yang
  ditinjau sebelum penerimaan T186.
- **Status:** diputuskan (Damaera, 2026-11-20)

## [2026-11-20] D136. Std inti tanpa import, modul lain lewat `module X = import "hex/..."`
- **Konteks:** stdlib §2 membagi pustaka menjadi `core` (tanpa runtime)
  dan `std` (butuh runtime), tetapi keduanya dipakai dengan nama tanpa
  import ("Modules in `core` and `std` are used by name"). Di kode tidak
  ada pemisahan sama sekali: 44 file datar di `lib/std/`, ditanam lewat
  `include_str!` di `hex-types/src/stdlib.rs` dan dikenali resolver dari
  nama modul pertama (`resolve.rs`). Paket dari registry juga dipakai
  lewat nama global dari `hex.toml` (D73: segmen terakhir, `as` untuk
  bentrokan; D80: tiap paket hanya melihat dependency-nya sendiri).
  Bahasa belum punya `import`, dan `module X = Y` hanya ada dalam bentuk
  `module X = { ... }`. Damaera (2026-11-20): std seharusnya hanya inti
  (array, string, ...), sedangkan `Http`, `Html`, `Crypto` dan
  sejenisnya dipanggil seperti di Node dan Bun, dan cara memanggil modul
  luar juga boleh diubah.
- **Keputusan (Damaera, 2026-11-20):**
  1. **Nama:** semua modul `hex/...` dikirim bersama compiler, seperti
     `bun:sqlite` dan `Bun.sql` di Bun: `hex/http`, `hex/fs`, dan juga
     driver `hex/postgres` dan `hex/sqlite`, yang sebelumnya paket
     registry (D86). Tidak perlu baris di `hex.toml`, dan `hex.toml` yang
     mendaftarkan `hex/...` sebagai dependency adalah error. Registry
     menolak semua nama di scope `hex/`, jadi `hex.toml` hanya untuk
     paket pihak ketiga, dependency `path` dan git. Paket resmi yang
     datang nanti (`hex/websocket` untuk klien, `hex/mysql`) juga
     bawaan. Gantinya, perbaikan driver ikut rilis compiler. `hex:http`
     ditolak karena memberi dua bentuk nama.
  2. **Sintaks:** `module Http = import "hex/http"`, wajib di setiap file
     yang memakainya, dan berlaku juga untuk paket dari registry
     (`module Pg = import "hex/postgres"`). `import` menjadi kata kunci.
     Nama di kiri dipilih penulis, jadi `as` di `hex.toml` (D73) tidak
     diperlukan lagi. Belum ada destructuring modul (`let {exec} = Sql`
     tetap error, karena modul bukan nilai); yang sudah jalan adalah
     `let exec = Sql.exec` dan `open Sql`.
  3. **`Sql`** menjadi `hex/sql`. Compiler mengenal scheme driver bawaan
     (`postgres://`, `postgresql://`, `sqlite:`) tanpa `hex.toml`, jadi
     `Sql.connect(url)` jalan tanpa meng-import driver-nya. Driver tetap
     bisa dipanggil langsung lewat import (`module Pg = import
     "hex/postgres"`, D87 (c)). `[sql] schemes` di `hex.toml` tetap untuk
     driver pihak ketiga.
  4. **Global, tanpa import:** prelude dan traitnya, `Int`, `Float` dan
     modul angka lebar tetap, `Math`, `Char`, `String`, `Bytes`,
     `Option`, `Result`, `Array`, `Map`, `Set`, `Iter`, ditambah empat yang
     dipakai bahasa itu sendiri: `Error` (`main` dan `?`), `Console`,
     `Json` (`@deriving(json)`), dan `Task`, `Shared`, `Channel`
     (reference §12). Semua modul lain lewat import, satu modul satu path
     dengan nama file-nya: `hex/fs`, `hex/path`, `hex/env`,
     `hex/process`, `hex/time`, `hex/duration`, `hex/date`, `hex/log`,
     `hex/net`, `hex/dns`, `hex/dgram`, `hex/http`, `hex/tls`, `hex/url`,
     `hex/form`, `hex/html`, `hex/attr`, `hex/htmx`, `hex/crypto`,
     `hex/sql`, `hex/postgres`, `hex/sqlite`, `hex/flag`, `hex/regex`,
     `hex/toml`, `hex/compress`, `hex/arena`, `hex/mime`. Modul di dalam
     modul tetap di bawahnya (`Http.Middleware`, `Http.WebSocket`).
     `Http` tetap lewat import walaupun bawaan, seperti `net/http` di Go
     dan `node:http` di Node.
  5. **Migrasi langsung,** tanpa masa transisi untuk pengguna: semua kode
     di `examples/`, `packages/`, `bench/` dan test pindah di fase yang
     sama. Belum ada pengguna di luar repo ini.
  6. **File test bernama `.test.hex`,** seperti Bun, Jest dan Vitest,
     menggantikan `_test.hex` (stdlib §7). `store.test.hex` menguji
     `Store` dan melihat item privatnya, seperti sekarang. Di file test,
     `Test`, `Bench` dan `Fuzz` tersedia tanpa import, seperti `bun
     test`. Di file lain ketiganya tidak terlihat sama sekali, dan
     memakainya adalah error yang menyebut file `.test.hex`. Tidak ada
     path `hex/test`, dan tidak ada `assertEqual` di prelude. Modul lain
     yang dipakai test (`Http.withMock`, `Fs.withMemory`) tetap
     di-import.
  7. **SQLite di dalam compiler:** dependency `rusqlite` dengan SQLite
     bawaan disetujui bersama poin 1. Letaknya (di `hex-runtime`, atau
     library jadi yang dikirim bersama `hex` dan di-link hanya kalau
     `hex/sqlite` di-import) diputuskan sebelum T226, setelah ukuran
     binary tanpa SQLite diukur.
- **Rincian yang diusulkan** (diputuskan sebelum T221 kalau ada yang
  ditolak):
  - (a) **Arti "murni" di poin 4** adalah daftar `core` di stdlib §3,
    bukan semua modul tanpa io. `Path`, `Url`, `Duration`, `Regex`,
    `Toml` dan `Html` adalah modul bawaan `hex/...`, walaupun murni
    (semula "tetap lewat import"; diganti mengikuti D138).
  - (b) **Letak import:** hanya di tingkat atas file, sebelum item lain,
    seperti Go. Import di dalam `module X = { ... }` atau di tengah file
    adalah error yang menyarankan memindahkannya ke atas. `hex fmt` tidak
    mengurutkannya.
  - (c) **Path:** `hex/<nama>` untuk modul bawaan; selain itu, kunci di
    `[dependencies]` paket yang meng-import (`"acme/widget"`, nama
    dependency `path`, member workspace D110 dan dependency git D111).
    Submodul diakses lewat aliasnya (`Pg.Pool`), tanpa path seperti
    `"hex/postgres/pool"`. D80 tetap: path dicari di `hex.toml` paket yang
    meng-import.
  - (d) **Modul paket sendiri tidak berubah:** `src/store.hex` tetap
    `Store`, seperti sekarang (reference §9).
  - (e) **Error dan peringatan:**
    - nama modul yang ada di `hex/...` tetapi tidak di-import: error
      "`Http` is not imported", dengan saran baris importnya, dan code
      action yang menambahkannya (memperluas D82);
    - path yang tidak dikenal: error dengan saran "did you mean";
    - path dependency yang tidak ada di `hex.toml`: error dengan saran
      `hex add`;
    - nama alias yang bentrok dengan modul lokal, modul global, atau alias
      lain di file yang sama: error yang menyarankan nama lain;
    - path yang sama di-import dua kali di satu file: error;
    - import yang tidak dipakai: peringatan.
  - (f) **Di dalam pustaka bawaan,** file `lib/` saling melihat tanpa
    import (`http.hex` memakai `Url` dan `Tls` langsung), seperti
    sekarang. Kode yang ditulis compiler (`@deriving(sql)`,
    `@deriving(flags)`, modul driver D87) memanggil modul bawaan langsung
    tanpa import di file pengguna.
  - (g) **Letak file:** `lib/std/` dipecah menjadi `lib/core/` (global)
    dan `lib/hex/` (modul bawaan, dipakai dengan namanya), sesuai
    path-nya.
  - (h) **Spec:** contoh yang berupa file utuh menulis importnya; potongan
    pendek boleh tanpa import. Test korpus hanya mem-parse blok spec,
    jadi tidak terpengaruh.
  - (i) **`hex html-to-hex`** menulis `module Html = import "hex/html"`
    dan `open Html` di atas hasilnya kalau diminta menulis file utuh.
- **Rincian tambahan dari review 2026-11-20,** diputuskan Damaera hari
  itu juga: usulan di setiap butir diterima ((j) A, (k) A, (l) A, (m),
  (n)). Review itu melihat arah sebaliknya dari poin 4: pengetahuan
  pustaka yang ada di compiler dan prelude. Karena (l), kalimat di poin
  3 menjadi: `Sql.connect(url)` jalan tanpa memanggil driver lewat
  namanya, asalkan driver untuk scheme itu di-import sekali di program.
  - (j) **Deriving milik modulnya.** `Json` global karena
    `@deriving(json)`, tetapi `@deriving(sql)` dan `@deriving(flags)`
    ditulis di compiler dengan cara yang sama (`lower/sql.rs`,
    `lower/flags.rs`), sedangkan `Sql` dan `Flag` lewat import; M6
    menambah `@deriving(table)` (`Query`) dan `@deriving(route)`
    (`Http`).
    - Opsi A: `@deriving(sql)`, `flags`, `table` dan `route` hanya sah di
      file yang meng-import modulnya (`hex/sql`, `hex/flag`,
      `hex/query`, `hex/http`); tanpa itu error yang menyarankan baris
      import-nya. `@deriving(json)`, `from` dan trait bawaan tanpa import.
    - Opsi B: deriving boleh tanpa import; hanya pemakaian nama modulnya
      yang butuh import (rincian f seperti tertulis).
    - Usulan: A, supaya ketergantungan sebuah file terlihat di file itu,
      dan pemecahan runtime per modul nanti bisa membacanya.
  - (k) **Tipe error modul import di prelude.** `prelude.hex`
    mendefinisikan `fsError`, `flagError` dan `httpError`, dan
    `httpError` memuat `Net.netError` dan `Tls.tlsError`. Jadi
    `NotFound`, `Bind`, `Io`, `InvalidJson` adalah nama global di setiap
    file, dan inti bergantung pada `Net` dan `Tls`.
    - Opsi A: pindah ke modulnya (`Fs.fsError`, `Flag.flagError`,
      `Http.httpError`); konstruktornya lewat alias (`Fs.NotFound(_)`)
      atau `open`. `taskError` tetap di prelude, karena `Task` inti.
    - Opsi B: tetap di prelude, sebagai pengecualian yang dicatat.
    - Usulan: A. Ini mengubah pola seperti `| Error(NotFound(_))` di
      kode pengguna, jadi ikut migrasi T225.
  - (l) **Driver yang di-link** (masukan untuk poin 7). `Sql.connect(url)`
    baru tahu scheme-nya saat jalan, jadi kalau compiler mengenal semua
    scheme bawaan tanpa syarat (poin 3), setiap program yang memakai
    `hex/sql` membawa SQLite juga; dead-strip tidak bisa membuangnya.
    Sekarang binary hanya membawa yang dipakai: binary trees 866 KB,
    server HTTP 2,6 MB, dari `libhex_runtime.a` 28,6 MB.
    - Opsi A: driver bawaan di-link hanya kalau `hex/sqlite` atau
      `hex/postgres` di-import di suatu file program; scheme yang
      driver-nya tidak di-import memberi error yang menyebut baris
      import-nya (saat build kalau URL-nya literal, selain itu saat
      `Sql.connect`).
    - Opsi B: seperti poin 3, semua driver bawaan selalu ikut.
    - Usulan: A. Poin 3 berubah satu kalimat: `Sql.connect` tetap tidak
      memanggil driver lewat namanya, tetapi driver-nya harus di-import
      sekali di program.
  - (m) **Path yang belum ada di poin 4.** Bagian arsitektur
    `docs/plan-m6.md` menaruh `reply` dan `query` di `lib/hex`. Usulan:
    `hex/query` untuk `Query` (D102), dan `Reply` di bawah `Http`
    (`Http.Reply`, seperti `Http.Middleware`), tanpa path sendiri.
  - (n) **Penjaga lapisan.** Rincian (f) membiarkan semua file `lib/`
    saling melihat, jadi tidak ada yang menjaga inti tetap inti. Usulan:
    satu test repo yang gagal kalau file di `lib/core` menyebut modul
    `lib/hex`. Sekarang hanya prelude yang melanggarnya, lewat (k).
- **Bukan bagian keputusan ini:** binary tidak mengecil karena pemisahan
  ini. Compiler sudah hanya memuat modul std yang disebut program, dan
  `hex-runtime` tetap satu crate yang membawa `ring`, `rustls` dan `h2`.
  Memecah runtime dengan feature flag per modul `hex/...` adalah
  keputusan terpisah, setelah M6.
- **Yang harus diubah:** stdlib §1 (prinsip), §2 (lapisan: tanpa
  lapisan paket resmi yang terpisah), §7 (`.test.hex`, `Test` tanpa
  import), §8 (paket resmi menjadi bawaan), dan setiap tabel modul dengan
  path-nya; reference §1 (kata kunci `import`), §9 (modul) dan §13
  (paket, tanpa `as`, test di `.test.hex`); overview. D73 (nama dari
  `hex.toml` dan `as`) digantikan poin 2; D86 (letak driver di
  `packages/` dan registry) digantikan poin 1; D87 (b) dan (c) tetap,
  (a) hanya untuk driver pihak ketiga. Rencana: fase F0b di
  `docs/plan-m6.md` (T219–T227).
- **Status:** diputuskan (Damaera, 2026-11-20), termasuk driver bawaan
  dan `.test.hex` (poin 1, 3, 6, 7), dan rincian (j)–(n). **Sebagian
  digantikan D138 (2026-11-20):** poin 2 (sintaks `import`), kata "lewat
  import" di poin 4, dan rincian (b), (e), (f), (i) dan (j) tidak berlaku
  lagi; (c), (h) dan (l) berubah; sisanya tetap. Rincian (a), (d) dan (g)
  diputuskan seperti tertulis (Damaera, 2026-11-20), dengan kata "lewat
  import" diganti mengikuti D138.
  **Poin 3 digantikan D140 (2026-11-20):** `Sql.connect` dihapus, dan
  compiler tidak mengenal skema URL.

## [2026-11-20] D137. Di mana penerjemah `Query` ke SQL berada (F6)
- **Konteks:** D102 memutuskan `Query.*` dengan lambda yang
  "diterjemahkan ke SQL saat build". Rencana M6 menaruh penerjemahnya di
  `hex-types` (`query`: lambda ke ekspresi SQL), tipe kolom dan DDL per
  dialek di `@deriving(table)`, dan migration di `hex-cli` (`hex db`).
  Akibatnya compiler tahu dialek Postgres dan SQLite, daftar dialek ada
  di `[db] dialects`, dan dialek ketiga (`hex/mysql`) butuh rilis
  compiler. Ini muncul di review D136 (2026-11-20): pengetahuan sebuah
  pustaka masuk ke compiler, sedangkan D112 sudah merencanakan lapisan
  refleksi internal untuk `@deriving(table)` dan `@deriving(route)`.
- **Opsi:**
  - (a) **Seperti rencana:** semuanya di compiler. SQL adalah konstanta
    di binary, dan ekspresi yang tidak bisa diterjemahkan adalah error
    build.
  - (b) **Kutipan di compiler, terjemahan di pustaka:** compiler hanya
    mengubah lambda yang diberikan ke `Query.*` menjadi pohon ekspresi
    bertipe, lewat lapisan refleksi D112; `hex/query`, ditulis dalam
    Hex, menerjemahkannya ke SQL per dialek, sekali per tempat query
    saat program mulai. Compiler tidak tahu SQL sama sekali, dan dialek
    baru adalah pustaka. Harganya: SQL bukan konstanta build; error yang
    bergantung dialek muncul saat start, bukan saat build; T184 (selisih
    di bawah 2%) bergantung pada cache per tempat query. Ini mengubah
    D102.
  - (c) **Tetap di compiler, tetapi terpisah:** penerjemah menjadi modul
    sendiri yang hanya memakai lapisan refleksi, dan setiap dialek ada
    di belakang satu antarmuka (tipe kolom, kutipan nama, bentuk
    `returning`, DDL). Sifat D102 tetap. Pindah ke pustaka ditinjau di
    M7, saat deriving buatan pengguna (D112) dibuka.
- **Usulan:** (c). D102 sudah diputuskan dan T184 bergantung pada SQL
  yang konstan; (b) baru layak dinilai sesudah lapisan refleksi ada dan
  terpakai oleh dua deriving. (c) menjaga jalan ke (b) tetap terbuka
  tanpa menulis ulang.
- **Keputusan:** (c), sesuai usulan. Penerjemah `Query` tetap di
  compiler dan SQL tetap dibuat saat build (D102), sebagai modul sendiri
  yang hanya memakai lapisan refleksi D112, dengan setiap dialek di
  belakang satu antarmuka. Pindah ke `hex/query` ditinjau di M7.
- **Status:** diputuskan (Damaera, 2026-11-20). D140 (5) menambah satu
  hal: teks SQL per dialek ditulis saat generik dijadikan konkret, jadi
  antarmuka dialek dipanggil juga dari `hex-codegen`

## [2026-11-20] D138. Modul di luar inti dipakai dengan namanya, tanpa `import` (menggantikan D136 poin 2)
- **Konteks:** D136 poin 2 mewajibkan `module X = import "hex/..."` di
  setiap file. Saat ditinjau lagi, Damaera menanyakan pengulangan baris
  itu di banyak file dan alias (`hex/http` sebagai `HexHttp` kalau ada
  `acme/http`), lalu: Hex sudah memuat modul secara otomatis, jadi
  `import` di bahasa bisa membingungkan; bukankah lebih baik terpusat di
  `hex.toml`? Keberatannya berdasar: modul paket sendiri sudah otomatis
  (`src/store.hex` adalah `Store`, reference §9), jadi `import` per file
  memberi dua cara untuk hal yang sama. Belum ada kode F0b yang ditulis.
- **Pembanding:** OCaml dan ReScript tidak punya `import` di kode:
  `Stdlib` selalu ada, pustaka lain didaftar di berkas build (`dune`,
  `rescript.json`), termasuk `unix` dan `str` yang bawaan. Rust sejak
  2018: dependency di `Cargo.toml`, namanya terlihat di seluruh crate.
  Go dan Node: import per file.
- **Opsi:**
  - (A) **Terpusat, bawaan otomatis:** tanpa sintaks `import`. Modul
    bawaan dipakai dengan nama bakunya (`Http`, `Sql`) tanpa ditulis di
    mana pun; `hex.toml` hanya untuk paket pihak ketiga dan nama lain.
  - (B) **Terpusat, wajib didaftar,** seperti OCaml: setiap modul di luar
    inti, termasuk bawaan, didaftar di `hex.toml` sebelum bisa dipakai.
    `hex.toml` jadi manifes lengkap dan soal driver SQL selesai sendiri,
    tetapi program satu file tanpa `hex.toml` tidak bisa memakai `Http`,
    dan test repo yang membangun program satu file perlu `hex.toml`.
  - (C) **Import per file** (D136 poin 2), ditutup tooling yang menambah
    dan membuang import otomatis.
- **Keputusan (Damaera, 2026-11-20):** (A), "simple".
  1. **Tidak ada `import`.** `import` tidak menjadi kata kunci, dan
     `module X = import "..."` tidak ada. Nama modul dicari seperti di
     M5: modul paket sendiri, nama dari `hex.toml`, lalu modul bawaan.
  2. **Modul bawaan** (`hex/http`, `hex/sql`, `hex/fs`, dan seterusnya,
     D136 poin 1 dan 4) terlihat dengan nama bakunya di setiap file,
     tanpa `hex.toml`. Path `hex/<nama>` tetap ada sebagai nama resminya:
     di dokumentasi, di letak file (`lib/hex/`), dan di `hex.toml` saat
     diberi nama lain.
  3. **Paket pihak ketiga** terlihat dengan nama dari `hex.toml` seperti
     D73 (segmen terakhir, atau `as`), yang berlaku lagi. D80 tetap:
     tiap paket hanya melihat dependency-nya sendiri.
  4. **Yang tetap dari D136:** semua `hex/...` dan driver bawaan
     compiler, registry menolak scope `hex/` (poin 1); daftar modul inti
     (poin 4), sekarang sebagai pemisahan di repo dan dokumentasi
     (`lib/core` dan `lib/hex`, rincian g dan n), bukan sebagai aturan
     siapa yang perlu ditulis; `.test.hex` dengan `Test`, `Bench`, `Fuzz`
     hanya di file test (poin 6); SQLite (poin 7); tipe error keluar
     dari prelude (k); `Query` dan `Http.Reply` (m).
  5. **Yang gugur dari D136:** poin 2; rincian (b) letak import, (e)
     error "not imported" dan import ganda, (f), (i) baris import dari
     `hex html-to-hex`, dan (j) deriving yang butuh import. Rincian (h):
     contoh di spec tetap tanpa baris import.
- **Rincian,** diputuskan Damaera 2026-11-20 sesuai usulan:
  - (a) **Siapa yang menang kalau nama sama:** modul paket sendiri, lalu
    nama dari `hex.toml`, lalu modul bawaan, tanpa error. Dengan urutan
    ini modul bawaan baru di rilis compiler berikutnya tidak pernah
    merusak program yang sudah punya nama itu. Modul bawaan yang
    tertutup tetap bisa dipakai lewat nama lain:
    `[modules] HexHttp = "hex/http"` di `hex.toml`. `[modules]` hanya
    untuk modul bawaan; paket pihak ketiga memakai `as` (D73). Nama
    modul inti (`Array`, `Json`) tidak bisa ditutup, seperti sekarang.
  - (b) **Driver SQL yang di-link** (menggantikan D136 l): `Sql.connect`
    baru tahu scheme-nya saat jalan, dan tanpa import tidak ada lagi
    tanda "driver ini dipakai" di kode. Usulan: `[sql] drivers =
    ["hex/sqlite"]` di `hex.toml`; tanpa itu hanya `hex/postgres` (yang
    ditulis dalam Hex) yang ikut. Scheme yang driver-nya tidak ikut
    memberi error yang menyebut baris itu. Driver yang dipanggil
    langsung dengan namanya (`Sqlite.open`) ikut tanpa perlu didaftar.
- **Yang tidak didapat:** "std hanya inti" tidak terlihat di kode
  pengguna; `Http` tetap bisa dipakai tanpa menulis apa pun. Binary
  tetap hanya membawa yang dipakai (fungsi yang terjangkau dari `main`,
  dan dead-strip untuk runtime).
- **Yang harus diubah:** spec seperti D136 minus sintaks import
  (reference §1 dan §9 tidak mendapat `import`; §13 tetap dengan `as`,
  ditambah `[modules]` dan `[sql] drivers`);
  `docs/plan-m6.md` fase F0b: T221 batal, T222–T225 mengecil.
- **Status:** diputuskan (Damaera, 2026-11-20), termasuk rincian (a)
  dan (b). **Rincian (b) digantikan D140 (2026-11-20):** `[sql] drivers`
  tidak ada; driver ikut kalau modulnya dipakai program

## [2026-11-20] D140. Database dipilih di kode: `Postgres.connect` dan `Sqlite.connect`, `Sql.t<'d>`, skema dan migration; tanpa `[sql]` dan `[db]` di `hex.toml`
- **Konteks:** saat isi `hex.toml` didaftar, ada tiga kunci untuk
  database:
  - `[sql] drivers` (D138 b): driver bawaan mana yang di-link;
  - `[db] dialects` (D102): dialek mana yang dibuatkan SQL oleh `Query`;
  - `[sql] schemes` (D87 a): skema URL milik driver pihak ketiga.

  Dua yang pertama hampir selalu berisi hal yang sama. Damaera: dialek
  lebih baik di kode, supaya pengguna bebas memakai SQLite, Postgres,
  atau keduanya di satu program; bentuknya `Sql.Postgres` dan
  `Sql.Sqlite`, atau `Postgres.Sql` dan `Sqlite.Sql`?

  Akar ketiganya satu: `Sql.connect(url)` baru tahu skemanya saat jalan
  (D87), jadi compiler tidak bisa membaca dari kode driver mana yang
  dipakai, dan jawabannya ditaruh di `hex.toml`.
- **Opsi nama:**
  - (a) **Modul driver di atas sendiri:** `Postgres.connect(url)`,
    `Sqlite.connect(url)`. Fitur khusus driver ada di modulnya.
  - (b) Di dalam `Sql`: `Sql.Postgres.connect(url)`. Mengetik `Sql.`
    menampilkan driver yang ada, tetapi driver pihak ketiga tidak bisa
    masuk ke `Sql`, dan fitur khusus driver bercampur di sana.
  - (c) `Postgres.Sql.connect(url)`: paling panjang, dan `.Sql` tidak
    menambah arti.
- **Dipilih (Damaera, 2026-11-20):** (a).
- **Rincian** (diusulkan, lalu diputuskan; lihat Keputusan):
  1. **Bentuk dan tipe.** Satu tipe `Sql.t<'d>`, dengan `'d` sebagai tanda
     dialeknya. Setiap driver punya tipe tanda `dialect` dan `t =
     Sql.t<dialect>`; `connect` bertipe `string => result<t,
     Sql.sqlError>`.
     ```rescript
     let db = Postgres.connect(url)?                  // Postgres.t
     let cache = Sqlite.connect("sqlite:cache.db")?   // Sqlite.t, di program yang sama
     let users = db->Query.all(activeUsers)?
     let findUser = (db: Sql.t<'d>, id: string) => ...   // untuk driver apa pun
     ```
     - Damaera menanyakan `Postgres.Sql.t` yang "extend" `Sql.t`. Hex
       tidak punya subtype, jadi hubungan itu ditulis sebagai parameter
       tipe; namanya `Postgres.t`. Parameter yang hanya menjadi tanda
       sudah dipakai di stdlib (`Alpine.var<'a>`).
     - `Sql` (`execute`, `transaction`, `sqlError`) dan `Query` menerima
       `Sql.t<'d>` apa pun. Fungsi khusus satu driver menerima tipe
       driver itu saja, jadi tidak bisa dipanggil dengan database lain.
     - Isi `Sql.t` saat jalan tidak berubah (record fungsi milik driver,
       D87); parameternya hanya ada di tipe.
     - Satu variabel tidak bisa berisi "Postgres atau SQLite". Program
       yang memilih saat jalan menulis fungsi generik yang dipanggil
       dari dua cabang, atau varian `Pg(Postgres.t) | Lite(Sqlite.t)`.
     - Ini menggantikan `Postgres.Driver.connect` (D116 b) untuk driver
       bawaan.
     - **Driver pihak ketiga tetap `Mysql.Driver.connect(url)`,** karena
       paket tidak punya modul akar (D116). Jadi bawaan dan pihak ketiga
       berbeda satu segmen. Opsi lain: bawaan tetap memakai `.Driver`
       supaya sama; atau paket boleh punya modul akar (D116 c), yang
       mengubah cara semua paket dipasang dan layak keputusan sendiri.
     - T226 memeriksa bahwa modul bawaan bisa punya nilai di akarnya di
       samping sub-modulnya (`Postgres.Config`).
  2. **Driver yang di-link** (menggantikan D138 b): driver ikut kalau
     modulnya terjangkau dari `main`, seperti fungsi lain. Program yang
     hanya menyebut `Postgres` tidak membawa SQLite. `[sql] drivers`
     tidak ada. Letak SQLite (D136 poin 7) tetap diputuskan sebelum
     T226.
  3. **`Sql.connect`** tidak bisa lagi memilih driver sendiri.
     - (i) Dihapus. Program yang membaca `DATABASE_URL` untuk SQLite di
       dev dan Postgres di produksi menulis `switch` sendiri.
     - (ii) **Daftar driver ditulis di kode:**
       ```rescript
       let db = Sql.connect(url, ~drivers=[Postgres.driver, Sqlite.driver])?
       ```
       `Sql.driver` adalah record `{schemes: array<string>, connect:
       string => result<Sql.t, Sql.sqlError>}`, dan setiap driver punya
       nilai `driver`. `~drivers` wajib. Skema yang tidak ada di daftar
       memberi `Error` yang menyebut skema itu dan skema yang terdaftar.
       Ini kode Hex biasa di `hex/sql`: modul penerus yang dibuat `hex
       build` (D87 a) tidak diperlukan lagi.
     - Usulan: (ii), karena pola `DATABASE_URL` umum.
     - **Diputuskan (Damaera, 2026-11-20): (i), `Sql.connect` dihapus.**
       `Sql.driver` dan nilai `driver` di (ii) tidak dibuat.
  4. **`[sql] schemes` tidak ada lagi** (menggantikan D87 a): tanpa
     `Sql.connect` tidak ada yang membaca skema. `[sql]` atau `[db]` di
     `hex.toml` menjadi error yang menyarankan bentuk di kode, supaya
     tidak diam-diam diabaikan.
  5. **Dialek `Query`** (menggantikan `[db] dialects` di D102). Yang
     menjalankan query (`Query.all`, `first`, `run`, `migrate`) menerima
     `Sql.t<'d>`, jadi dialeknya diketahui saat build di setiap
     pemanggilan, sesudah generik dijadikan konkret (di `hex-codegen`).
     - SQL dibuat untuk dialek yang dipakai program untuk menjalankan
       query. Tidak ada daftar di `hex.toml`, dan tidak ada pilihan
       dialek saat jalan.
     - Nilai `query<'a>` tetap tanpa dialek: satu query bisa dijalankan
       di dua database.
     - Penerjemahan jadi dua langkah: saat cek tipe, lambda diubah
       menjadi pohon tanpa dialek (error yang tidak bergantung dialek
       muncul di sini); teks SQL per dialek ditulis saat generik
       dijadikan konkret, lewat antarmuka dialek D137. Ini mengubah satu
       kalimat D137: antarmuka itu dipanggil juga dari `hex-codegen`.
     - Ekspresi yang tidak bisa ditulis untuk dialek yang dipakai adalah
       error build yang menyebut dialeknya.
     - `Query` dengan database driver pihak ketiga adalah error build di
       pemanggilannya. Dialek dari pustaka ditinjau di M7 (D137).
     - **Belum dibuktikan.** T180 dimulai dengan percobaan kecil bahwa
       dua langkah ini jalan bersama cache compile (D69), sebelum
       sisanya ditulis.
  6. **Skema ditulis di kode.** Satu skema adalah daftar tabel satu
     database, dengan dialeknya:
     ```rescript
     // src/tenant.hex
     @deriving(table) type project = {...}
     @deriving(table) type task = {...}

     pub let schema = Postgres.schema("tenant", [projects, tasks])
     ```
     - `Postgres.schema` dan `Sqlite.schema` memberi `Query.schema<'d>`
       dengan dialek driver-nya.
     - Skema harus `let` di tingkat modul, dengan nama berupa literal
       dan daftar tabel yang ditulis langsung. Selain itu error build,
       karena `hex db` dan `hex build` membacanya tanpa menjalankan
       program.
     - Nama skema unik di satu paket (huruf kecil, angka, `-` dan `_`),
       dan menjadi nama folder migration-nya.
     - Satu program boleh punya beberapa skema, juga beberapa dengan
       dialek yang sama (control plane dan database per client). Tabel
       yang sama untuk dua dialek ditulis sebagai dua skema.
     - `hex db generate` memberi peringatan untuk tabel yang tidak ada
       di skema mana pun.
     - Driver pihak ketiga belum punya `schema`, sampai dialek dari
       pustaka ada (M7).
  7. **Folder migration dan `hex db`.**
     ```
     migrations/
       control/   0001_init.sql  0002_add_plan.sql  snapshot.json
       tenant/    0001_init.sql                     snapshot.json
     ```
     - `migrations/<nama>/` ada di root paket dan di-commit.
     - `hex db generate [nama]` untuk semua skema paket atau satu skema.
       Aturan D102 tetap: dibandingkan dengan snapshot, rename
       ditanyakan atau `--rename`, perubahan yang membuang data butuh
       konfirmasi, file boleh diubah tangan.
     - `hex db generate --check` keluar dengan status bukan nol kalau
       ada skema yang berubah tanpa migration, untuk CI.
     - `hex db migrate [nama] --url <url>` dan `hex db push [nama] --url
       <url>`. `[nama]` boleh ditinggal kalau paket punya satu skema.
       URL juga dibaca dari `DATABASE_URL`, dan tidak pernah ditulis di
       `hex.toml`. Skema URL yang tidak cocok dengan dialek skemanya
       adalah error.
     - Di workspace: `-p <member>` (D110).
  8. **`Query.migrate(db, schema)`** bertipe `(Sql.t<'d>,
     Query.schema<'d>) => result<unit, Sql.sqlError>`, untuk database
     yang baru ada saat program jalan.
     ```rescript
     let onboard = (control: Postgres.t, name: string) => {
       let url = createDatabase(control, name)?   // SQL milik program
       let db = Postgres.connect(url)?
       db->Query.migrate(Tenant.schema)?
       db->Tenant.seed?
     }
     ```
     - `hex build` menaruh isi `migrations/<nama>/` di binary sebagai
       bagian dari nilai skema. Ini pekerjaan baru: sekarang belum ada
       cara menanam file pengguna, dan yang ditambah hanya untuk ini.
     - Yang dijalankan adalah migration yang belum tercatat di tabel
       riwayat, berurutan, masing-masing di dalam transaksi. Sama dengan
       `hex db migrate`, dan aman dijalankan berulang.
     - Dua proses yang menjalankannya bersamaan tidak boleh menjalankan
       satu migration dua kali. Caranya per dialek ditentukan di T183.
     - Riwayat yang memuat migration yang tidak ada di binary (database
       lebih baru dari program) adalah `Error` yang menyebutnya.
     - Database client yang sudah ada dimigrasi oleh kode program saat
       versi baru jalan (daftar client dibaca dari control plane, lalu
       `Query.migrate` satu per satu). `hex db` tidak tahu daftar itu.
  9. **Seed** adalah kode Hex biasa; tidak ada `hex db seed`.
     - Data yang wajib ada di setiap database (role, pengaturan bawaan)
       ditulis di file migration (D102), jadi ikut ke database baru.
     - Data contoh atau data awal per client adalah fungsi yang memakai
       `Query.insert`, dipanggil sesudah `Query.migrate` atau dari
       sub-perintah program.
  10. **Satu paket per database** tetap bisa dan tidak wajib: paket itu
      berisi tabel, skema, `migrations/` dan seed-nya, dan dipakai
      beberapa aplikasi di satu workspace (D110). `migrations/` milik
      paket dependency dibaca dari paket itu saat build.
  11. **Skema di beberapa tempat dalam satu workspace** (Damaera: skema
      di root monorepo dan skema di dalam member, dua lokasi, bagaimana
      aturannya?). Aturannya satu: **skema milik paket yang
      menuliskannya, dan foldernya di paket itu.**
      ```
      hex.toml               # [workspace], dan [package] kalau root juga paket
      src/shared.hex         # Postgres.schema("shared", ...)
      migrations/shared/     # milik paket root
      api/
        src/tenant.hex       # Postgres.schema("tenant", ...)
        migrations/tenant/   # milik member api
      ```
      - Skema di `src/` root hanya ada kalau root juga paket (D110).
        Root yang hanya `[workspace]` tidak punya skema, dan
        `migrations/` di sana tidak dibaca.
      - Tidak ada folder migration bersama: skema member tidak pernah
        ditulis ke `migrations/` root, dan sebaliknya.
      - Nama skema unik per paket, bukan per workspace. Dua paket boleh
        sama-sama punya `main`; itu dua skema dengan dua folder.
      - `hex db generate` dari root berjalan untuk semua member, seperti
        `hex build`; `-p <member>`, atau dijalankan di dalam member,
        untuk satu paket. `hex db migrate <nama>` dari root dengan nama
        yang ada di dua paket adalah error yang meminta `-p`.
      - Skema boleh memuat tabel dari paket dependency (`[Auth.users,
        orders]`); migration untuk tabel itu ada di paket yang menulis
        skemanya.
      - Beberapa skema boleh dijalankan di satu database (skema milik
        paket `auth` dan skema milik aplikasi). Tabel riwayat mencatat
        skema sebagai `<paket>/<nama>`, jadi riwayatnya tidak bercampur.
- **Harganya:**
  - `Sql.connect(url)` dengan satu argumen, yang dipakai contoh stdlib
    §6, hilang; contoh dan `examples/m5` berubah satu baris.
  - nama driver bawaan dan pihak ketiga berbeda satu segmen (1).
  - fungsi yang menerima database menulis `Postgres.t` atau
    `Sql.t<'d>`, bukan `Sql.t` (1).
- **Yang digantikan:** D87 (a) dan (c); D116 (b) untuk driver bawaan;
  bagian `[db] dialects` dan pilihan dialek saat jalan di D102; satu
  kalimat D137 (5); D136 poin 3; D138 (b).
- **Yang harus diubah:** stdlib §6 dan §8, reference §13 (`hex.toml`
  tanpa `[sql]` dan `[db]`, folder `migrations/`); `docs/plan-m6.md`
  T219, T223, T226 dan T179–T184.
- **Keputusan (Damaera, 2026-11-20):** nama (a); `Sql.connect` dihapus
  (3 i); rincian 1, 2 dan 4–11 sesuai usulan. Di rincian 1, driver
  pihak ketiga tetap `X.Driver.connect`; modul akar untuk paket tidak
  diputuskan di sini.
- **Status:** diputuskan (Damaera, 2026-11-20). Spec diperbarui di T219
  dan T154 (stdlib §6, reference §8 dan §13). Yang belum dibuktikan dan dicoba lebih dulu: dua langkah
  penerjemahan di (5), di awal T180

## [2026-11-20] D141. Bentuk pemanggilan route bertipe: `Http.call` dan `Htmx.request` (T172, T210)
- **Konteks:** muncul saat menulis spec (T154). D109 tidak konsisten soal
  cara klien memanggil route:
  - contohnya menulis `Http.client(url)->Api.Client.getUser({id: 3})?`,
    jadi `getUser` menerima klien dan langsung memberi hasil;
  - rinciannya menulis `Api.Client.<route>(params, body?)` memberi nilai
    `Http.Call.t<'res>` "untuk dijalankan lewat `Http.client(url)`",
    tanpa menyebut fungsi yang menjalankannya.

  Selain itu `Http.Route` dihapus (D109, 2026-11-20), padahal
  `Htmx.request` sekarang menerima `Http.Route.t`. D133 hanya bilang
  `Htmx` menerima route sebagai nilai.
- **Opsi:**
  - (a) **Panggilan adalah nilai.** `Api.Client.getUser({id: 3})` memberi
    `Http.Call.t<user>`. `Http.call(client, call)` mengirimnya dari
    program Hex, dan `Htmx.request(call)` menerima `Http.Call.t<Html.t>`,
    jadi hanya route yang menjawab HTML yang cocok untuk htmx. Satu
    bentuk untuk dua pemakai.
  - (b) Seperti contoh D109: `Api.Client.getUser(client, {id: 3})`
    langsung memberi `result`. `Htmx` lalu butuh fungsi derive lain
    (misalnya `Api.request(route)`) untuk method dan path-nya.
- **Usulan:** (a). Spec ditulis menurut (a) di T154 (stdlib §5,
  reference §8); kalau (b) yang dipilih, dua tempat itu diganti.
- **Status:** gugur (2026-11-20): D143 memisahkan kontrak dari route,
  jadi tidak ada lagi panggilan bertipe yang perlu diberi bentuk di M6

## [2026-11-20] D142. `hex check` disebut D110, tetapi perintahnya tidak ada
- **Konteks:** muncul saat menulis spec (T154). D110 dan T188 menulis
  "`hex build`, `hex test`, `hex fmt` dan `hex check` jalan untuk semua
  member". Perintah `hex` yang ada: `add`, `build`, `fmt`,
  `html-to-hex`, `dev`, `test`, `prof`, `doc`, `publish`, `lsp`. Tabel
  perintah di overview juga tidak memuat `check`.
- **Opsi:**
  - (a) `hex check` tidak ada; D110 dan T188 dibetulkan menjadi tiga
    perintah.
  - (b) `hex check` ditambahkan: cek tipe tanpa membangun binary, untuk
    CI dan editor tanpa LSP. Perintah baru di luar spec.
- **Usulan:** (a). Spec (reference §13) ditulis tanpa `hex check`.
- **Keputusan (Damaera, 2026-11-20):** (a), tanpa `hex check`. D110 dan
  T188 dibaca sebagai tiga perintah: `hex build`, `hex test` dan `hex
  fmt`.
- **Status:** diputuskan (Damaera, 2026-11-20)

## [2026-11-20] D143. Route tanpa kontrak di M6; kontrak ke M7 (menggantikan sebagian D109)
- **Konteks:** saat D141 dibahas, bentuk `Api.Client.addTodo()` dan
  `Api.call(AddTodo(_))` sama-sama membingungkan. Damaera: route-nya
  ikut membawa kontrak jawaban, mungkin itu masalahnya; bagaimana kalau
  route sendiri dan kontrak sendiri? Benar: di D109 setiap konstruktor
  membawa `Reply.t<'res>`, dan dari situ datang lubang `_`, modul
  `Client`, `Http.Call` dan D141. Kontrak dirancang terutama untuk
  island WASM, yang sudah dibatalkan (D133); pemakai yang tersisa hanya
  layanan Hex yang memanggil layanan Hex lain.
- **Dua hal yang dipisah:**
  - **Route:** method, path dan parameter. Dipakai router, link dan
    htmx.
  - **Kontrak:** tipe body yang masuk dan tipe jawaban yang keluar.
    Dipakai klien bertipe, dan nanti generator OpenAPI dan TypeScript.
- **Keputusan (Damaera, 2026-11-20):** M6 hanya route; kontrak ke M7,
  dibahas lagi di sana ("gimana caranya biar routing terpisah, tapi
  tetap safe").
  ```rescript
  @deriving(route)
  type t =
    | @route.get("/") Home
    | @route.get("/users/:id") User({id: int})
    | @route.post("/todos") AddTodo
  ```
  - **Konstruktor** membawa satu record parameter, atau tidak membawa
    apa-apa. Field yang namanya ada di path dibaca dari path, sisanya
    dari query string (seperti D109).
  - **Handler** adalah satu `switch` yang mengembalikan response biasa
    (`Http.html`, `Http.json`), seperti handler route string. Body
    dibaca dengan `Http.Request.formData` atau `jsonAs` (T215).
  - **Yang tetap dijaga:** path ditulis sekali; parameter bertipe; cek
    path saat compile dan route yang bentrok (D109); route tanpa cabang
    `switch` adalah error; link dan htmx tidak bisa menunjuk route yang
    tidak ada.
  - **Yang tidak dijaga di M6:** tipe jawaban per route, dan klien
    bertipe untuk program lain. Layanan Hex yang memanggil layanan Hex
    lain memakai `Http.fetch` dengan tipe `@deriving(json)` dari paket
    bersama, dan path dari route.
  - **Pemakaian:** konstruktornya dipakai langsung, tanpa nama buatan
    derive: `Http.routes(handle)`, `Http.href(Routes.User({id: 3}))`,
    `Htmx.request(Routes.AddTodo)`. Usulan pelaksanaan: derive mengisi
    satu trait, `Http.Route` (membaca request menjadi route, dan method
    serta path sebuah route). T172 memeriksa dulu apakah trait bisa
    membawa itu; kalau tidak, derive menulis fungsi di modulnya
    (`parse`, `href`, `request`), dan itu ditanyakan dulu.
- **Yang tidak dibuat di M6:** `Http.Reply` (D136 m), `Http.Call`,
  `Http.callError`, `Http.client`, `Api.Client`. D141 gugur.
- **Untuk M7:** kontrak dirancang bersama generator OpenAPI dan
  TypeScript (yang sudah ditunda ke sana, D109) dan lapisan refleksi
  (D112). Syaratnya dari Damaera: route tetap terpisah dari kontrak,
  tetapi tetap aman.
- **Yang harus diubah:** stdlib §5 dan reference §8 (sudah, bersama
  keputusan ini), `docs/plan-m6.md` T172, `docs/roadmap.md`.
- **Status:** diputuskan (Damaera, 2026-11-20)

## [2026-11-20] D144. Modul sendiri yang bernama seperti modul inti (T222)
- **Konteks:** D138 (a) menulis "nama modul inti (`Array`, `Json`) tidak
  bisa ditutup, seperti sekarang". Saat T222 dimulai, keadaan sekarang
  ternyata lain (dicoba dengan `hex` debug, 2026-11-20):
  - **file sendiri:** `src/array.hex` menjadi modul `Array` paket itu dan
    menutup modul inti tanpa error. `[1, 2]->Array.length` lalu gagal
    dengan "`Array` has no value `length`", yang tidak menyebut
    sebabnya;
  - **dependency:** paket yang nama modulnya sama dengan modul stdlib
    mana pun adalah error di `hex.toml`, dengan saran `as`.

  Nama yang terkena: `Array`, `String`, `Bytes`, `Char`, `Math`,
  `Option`, `Result`, `Map`, `Set`, `Error`, `Console`, `Json`, `Task`,
  `Shared`, `Channel`, modul angka (`Int`, `Float`, `I8` dan
  seterusnya), dan nanti `Iter`. Beberapa di antaranya nama yang wajar
  untuk file aplikasi: `task.hex`, `error.hex`, `result.hex`.
- **Opsi:**
  - (a) **Error, seperti D138 tertulis.** `src/task.hex` di akar paket
    adalah error yang menyarankan nama lain atau folder
    (`src/model/task.hex` adalah `Model.Task`). Aman dan terang, tetapi
    sekitar 30 nama file tidak bisa dipakai di akar, dan modul inti baru
    di rilis berikutnya bisa merusak program yang sudah punya nama itu.
  - (b) **Satu aturan untuk semua: nama sendiri selalu menang.** File
    sendiri menutup modul inti di paket itu, seperti sekarang, dan
    seperti modul bawaan (D138 a). Ditambah satu perbaikan: error "tidak
    ditemukan" pada modul yang menutup modul inti atau bawaan menyebut
    hal itu ("`Array` here is `src/array.hex`, which hides the core
    module `Array`"). Kode buatan compiler (`@deriving(json)`, `?`)
    tetap memakai modul inti lewat identitas (T222). Modul inti yang
    tertutup tidak bisa dijangkau dari paket itu, karena tidak punya
    path untuk `[modules]`.
  - (c) Seperti (b), dan dependency yang bernama seperti modul inti juga
    diizinkan (sekarang error).
- **Usulan:** (b). Aturannya satu dan tidak pernah merusak program saat
  compiler bertambah modul; pesan error-nya yang dibuat menjelaskan.
  Dependency yang bernama seperti modul inti tetap error dengan saran
  `as`, karena nama paket orang lain bukan pilihan penulis program.
- **Keputusan (Damaera, 2026-11-20):** (b), "setuju tentang urutan
  module". Urutannya satu: modul paket sendiri, nama dari `hex.toml`,
  modul bawaan, lalu modul inti; yang di atas menutup yang di bawah
  tanpa error. Dependency yang bernama seperti modul inti tetap error
  dengan saran `as`.
- **Yang masih dikerjakan:** pesan "tidak ditemukan" yang menyebut
  bahwa modul itu menutup modul inti atau bawaan, dengan test yang
  menegaskan perilakunya. D138 (a) dibaca dengan urutan ini.
- **Status:** diputuskan (Damaera, 2026-11-20)

## [2026-11-20] D145. Nama modul dari nama file saja: folder tidak ikut, dan huruf pertama dibesarkan (menggantikan D14)
- **Konteks:** sekarang nama modul diturunkan dari path dengan mengubah
  bentuknya (D14): `http_client.hex` adalah `HttpClient`, dan
  `src/net/http.hex` adalah `Net.Http`. Yang ditulis di kode tidak sama
  dengan yang ada di disk. Damaera, saat membahas urutan modul (D144):
  nama file seharusnya nama modul; folder tidak perlu ikut, supaya
  memindahkan file antar-folder tidak mengubah kode; dan huruf besar
  cukup sebagai konvensi, dengan aturan aslinya membesarkan huruf
  pertama saja, seperti OCaml.
- **Pembanding:** ReScript dan OCaml (dune dengan `include_subdirs
  unqualified`) persis begini: folder hanya untuk merapikan, dan modul
  adalah nama file dengan huruf pertama besar. Elm dan Haskell memakai
  folder sebagai bagian nama dan memaksa huruf besar. Usulan sebelumnya
  di percakapan ini (file dipaksa PascalCase, folder tetap bagian nama)
  tidak dipilih.
- **Keputusan (Damaera, 2026-11-20):**
  1. **Folder tidak ikut ke nama modul.** `src/net/Http.hex` adalah
     `Http`, bukan `Net.Http`. Modul bersarang tetap ada lewat `module
     X = { ... }` di dalam file.
  2. **Nama modul adalah nama file tanpa `.hex`, dengan huruf pertama
     dibesarkan,** dan tidak diubah selain itu:
     | File | Modul |
     |---|---|
     | `Http.hex`, `http.hex` | `Http` |
     | `HttpClient.hex`, `httpClient.hex` | `HttpClient` |
     | `http_client.hex` | `Http_client` |
  3. **Konvensinya huruf besar** (`HttpClient.hex`), tidak dipaksa.
  4. **Nama modul unik di satu paket.** Dua file yang memberi nama modul
     yang sama (`admin/Users.hex` dan `api/Users.hex`, atau `Http.hex`
     dan `http.hex`) adalah error yang menunjuk keduanya.
  5. **Folder `testdata/` tidak dibaca sebagai modul.**
  6. **Dependency tetap di bawah nama paketnya:** `Slugify.Text`,
     `Postgres.Driver`.
  7. **File test** mengikuti nama modulnya: `HttpClient.test.hex`
     menguji `HttpClient` (T227).
- **Yang diterima bersama keputusan ini:**
  - nama yang lebih spesifik saat dua folder punya file bernama sama
    (`AdminUsers.hex`), seperti di ReScript;
  - menutup modul bawaan atau inti tanpa sengaja jadi lebih mudah:
    `src/db/sql.hex` dulu `Db.Sql`, sekarang `Sql`. Karena nama sendiri
    menang tanpa error (D144), pesan yang menjelaskannya menjadi wajib,
    dan dikerjakan di tugas yang sama;
  - `http_client.hex` berganti arti dari `HttpClient` menjadi
    `Http_client`; file satu kata (`store.hex`, `main.hex`) tidak
    berubah;
  - loader membaca seluruh `src/` sekali untuk membuat daftar file,
    karena folder tidak lagi menunjukkan letak modul.
- **Yang digantikan:** D14 (folder sebagai bagian nama modul, dan
  pengubahan `snake_case` menjadi `PascalCase`); urutan "file, lalu
  folder" di D29 tidak punya arti lagi untuk folder.
- **Yang harus diubah:** reference §9 dan §13, stdlib §7 (nama file
  test); `docs/plan-m6.md` T231.
- **Status:** diputuskan (Damaera, 2026-11-20)

## [2026-11-20] D146. T223 tidak bisa dikerjakan sebelum T226 (urutan F0b)
- **Konteks:** `docs/plan-m6.md` mengurutkan T223 (scope `hex/` tertutup)
  sebelum T226 (`hex/postgres` dan `hex/sqlite` menjadi bawaan). Saat
  T223 mau dimulai, tiga isinya ternyata menolak hal yang masih dipakai
  repo sampai T226 selesai:
  - **`"hex/..."` di `[dependencies]` menjadi error "modul itu bawaan".**
    `hex/postgres` dan `hex/sqlite` belum bawaan (`lib/hex` belum punya
    keduanya); `examples/m5/links/hex.toml`, test e2e-nya
    (`hex add hex/sqlite`, `hex add hex/postgres`) dan `bench/db/run.sh`
    masih mengambilnya dari `packages/registry/hex/`.
  - **`[sql]` menjadi error dan `sql_schemes` dihapus.**
    `packages/postgres/hex.toml` dan `packages/sqlite/hex.toml` memakai
    `[sql] schemes`, dan `Sql.connect` memilih driver dari situ (D87)
    lewat loader, resolver, checker dan codegen. `Sql.connect` baru
    dihapus di T226 (D140 rincian 3).
  - **`hex publish` menolak scope `hex/`:** tidak merusak apa pun, tetapi
    arsip `packages/registry/hex/` tetap dibaca sampai T226.

  Jadi T223 seperti tertulis membuat `cargo test` gagal dan
  `examples/m5` tidak ter-build sampai T226 selesai. Sebaliknya, T226
  tidak membutuhkan apa pun dari T223.
- **Opsi:**
  - (a) **Urutan ditukar:** T226 dulu, lalu T223 tanpa perubahan isi.
    Sesudah T226 tidak ada lagi yang memakai `[sql]` atau paket
    `hex/...`, jadi T223 tinggal pembersihan kecil dan tidak ada keadaan
    antara yang rusak. Tugas berikutnya menjadi T226, yang besar,
    menyentuh runtime, dan dimulai dengan mengukur letak SQLite (D136
    poin 7).
  - (b) **T223 dipecah:** sekarang hanya yang tidak bergantung pada
    T226 (`hex publish` menolak `hex/`, `[db]` menjadi error, paket uji
    di `package.rs` pindah ke scope lain); error `"hex/..."` di
    `[dependencies]`, error `[sql]` dan penghapusan `sql_schemes` masuk
    ke T226. Dua tugas lalu menyentuh hal yang sama, dan `[db]` ditolak
    sementara `[sql]` masih diterima.
  - (c) T223 dan T226 dikerjakan sebagai satu tugas.
- **Usulan:** (a).
- **Dipilih (Damaera, 2026-11-20):** (a). `docs/plan-m6.md` diubah: T223
  pindah ke sesudah T226, di daftar F0b dan di "Urutan dan
  ketergantungan".
- **T227 dan T225 punya bentuk yang sama:** T227 menjadikan `_test.hex`
  error, sedangkan file test di repo baru diganti nama di T225. Ada
  enam file (`examples/m4`, `examples/m5`, `examples/todo-api`), dan
  test e2e M4 dan M5 menjalankan `hex test` padanya. Menukar urutan
  tidak menolong, karena `.test.hex` baru dikenal sesudah T227; jadi
  penggantian nama dipindah dari T225 ke T227 (Damaera, 2026-11-20).
- **Status:** diputuskan (Damaera, 2026-11-20)

## [2026-11-20] D147. Letak SQLite (D136 poin 7) dan bentuk file driver bawaan (T226)
- **Konteks:** D136 poin 7 meminta letak SQLite diputuskan sebelum T226,
  dengan ukuran binary yang tidak memakai SQLite sebagai dasarnya.
  - (a) **Di `hex-runtime`:** `rusqlite` (SQLite bawaan) menjadi
    dependency runtime; `libhex_runtime.a` selalu membawanya, dan linker
    membuang yang tidak dipakai (`-dead_strip`, `--gc-sections`, T97).
  - (b) **Library sendiri** (`libhex_sqlite.a` per target, dikirim di
    samping `hex`), di-link hanya kalau `hex/sqlite` terjangkau dari
    `main`.
- **Pengukuran** (2026-11-20, runtime `--release` dibangun dua kali:
  apa adanya, dan dengan `rusqlite` 0.42 ditambah satu fungsi `extern
  "C"` yang membuka database, menyiapkan dan menjalankan query; program
  `examples/m1/hello.hex`):

  | | tanpa SQLite | SQLite di runtime |
  |---|---|---|
  | hello, macOS arm64, debug | 867.368 byte | 867.352 byte |
  | hello, macOS arm64, `--release` | 849.704 | 849.688 |
  | hello, `--target aarch64-linux`, tanpa info debug | 1.163.256 | 1.170.528 (+7 KB) |
  | hello, `--target aarch64-linux`, seperti di-link sekarang | 9.254.760 | 16.605.504 (+7,35 MB) |
  | `libhex_runtime.a`, macOS | 28,6 MB | 31,5 MB |
  | `libhex_runtime.a`, aarch64-linux | 40,9 MB | 57,5 MB |
  | waktu `hex build` hello | 0,10 s | 0,10 s |

  - Kode SQLite yang tidak dipakai dibuang linker di kedua sistem: di
    binary Linux tidak ada simbol `sqlite3_*` atau fungsi percobaannya.
  - **Selisih 7,35 MB di Linux seluruhnya info debug** (DWARF) dari C
    SQLite, yang tidak dibuang `--gc-sections`. Binary Linux hasil
    `--target` memang membawa info debug: dari 9,25 MB hello, 7,97 MB
    adalah bagian `.debug_*` (terutama musl dan C yang dibangun `zig
    cc`). Itu sudah begitu sebelum tugas ini, dan bukan bagian T226.
  - Belum diukur: Linux yang di-link `cc` di mesinnya sendiri (Docker);
    diukur di cek Linux tugas ini.
- **Yang membedakan keduanya selain ukuran:**
  - (a) tidak butuh aturan link baru; build silang (`--target`)
    membawa SQLite dengan sendirinya, karena ada di runtime target itu;
    program yang memakai SQLite tidak membawa salinan kedua pustaka
    standar Rust (sekarang crate native-nya `staticlib` sendiri).
    Harganya: build runtime mengompilasi `sqlite3.c` (sekali, lalu
    di-cache), dan arsip runtime bertambah 2,8 MB per target.
  - (b) menjaga runtime tetap seperti sekarang, tetapi butuh satu
    library lagi per target di samping `hex` dan di `runtimes/<target>/`,
    serta aturan "link kalau modulnya terjangkau" di `hex build`, `hex
    test` dan `hex dev`.
- **Usulan:** (a), dengan C SQLite dibangun tanpa info debug supaya
  binary Linux yang tidak memakainya tidak naik (dicek dengan ukuran
  sebelum dan sesudah).
- **Dipilih (Damaera, 2026-11-20):** (a), SQLite di `hex-runtime`.
  Ditanyakan dulu apakah SQLite ikut ke build yang tidak memakainya:
  tidak, menurut tabel di atas.
- **Bentuk file** (rencana menulis `lib/hex/postgres/` dan
  `lib/hex/sqlite/`): modul bawaan sekarang selalu satu file
  (`stdlib.rs`, satu `include_str!` per modul), dan sejak D145 modul
  adalah file.
  - (i) **Satu file per driver:** `lib/hex/postgres.hex` (sekitar 1.150
    baris; `Config`, `Wire`, `Scram`, `Named` dan `Connection` menjadi
    modul bersarang yang tidak `pub`) dan `lib/hex/sqlite.hex`.
    `connect` ada di akar file, di samping modul bersarangnya, seperti
    `Http.serve` di samping `Http.Middleware`.
  - (ii) Folder berisi beberapa file per modul bawaan: butuh konsep
    baru di loader (file pembantu yang hanya terlihat dari modul
    bawaannya).
  - **Usulan:** (i).
  - **Dipilih (Damaera, 2026-11-20):** (i), satu file per driver.
- **Status:** diputuskan (Damaera, 2026-11-20); dikerjakan di T226, dengan `-g0` di
  `scripts/zig-cc` untuk info debug C di Linux

## [2026-11-21] D148. Info debug di binary Linux
- **Konteks:** ditemukan saat T226. Program Hex untuk Linux membawa info
  debug (DWARF) dari pustaka C dan pustaka standar Rust di runtime:
  hello hasil `--target aarch64-linux` 7,6 MB, dan 1,2 MB tanpa bagian
  `.debug_*`. Linker menyimpannya juga untuk kode yang dibuang
  `--gc-sections`. Hex sendiri tidak menulis info debug, dan `hex prof`
  membaca tabel simbol, bukan DWARF. Di macOS info debug tidak pernah
  disalin ke program.
- **Yang ditemukan saat mengerjakan:** `zig cc` (linker untuk `--target`)
  hanya punya satu macam strip. `-Wl,--strip-debug`, `-Wl,-S` dan
  `-Wl,--strip-all` memberi hasil yang sama: tanpa info debug dan tanpa
  tabel simbol (zig 0.17.1). `-g0` tidak menolong, karena musl dibangun
  zig sendiri.
- **Opsi:**
  - (a) `--strip-debug` di semua link Linux; di jalur zig tabel simbol
    ikut hilang. Hello `--target` 0,77 MB.
  - (b) hex membuang bagian `.debug_*` sendiri sesudah link (crate
    `object`, fitur `build`), simbol tetap di semua jalur; hello sekitar
    1,2 MB. Lebih banyak kode dan risiko.
  - (c) `--strip-debug` hanya untuk link dengan `cc` di Linux; binary
    `--target` tetap 7,6 MB.
- **Dipilih (Damaera, 2026-11-21):** (a).
- **Akibatnya:**
  - binary hasil `--target` untuk Linux tidak punya nama fungsi untuk
    `perf` atau `gdb`. Pesan panic Hex tidak memakai simbol;
  - binary yang di-link di Linux sendiri (`cc`) tetap bersimbol, jadi
    `hex prof` di Linux tidak berubah;
  - kalau nanti dibutuhkan simbol di binary `--target`, jalannya opsi
    (b).
- **Status:** diputuskan (Damaera, 2026-11-21); dikerjakan sesudah T226

## [2026-11-21] D149. Komponen bergaya Elm di server, dirender lewat htmx (cara Livewire)
- **Konteks:** island WASM dibatalkan (D133), dan D101 menolak live view
  yang state-nya dipegang server (satu WebSocket dan memori per
  pengunjung). Damaera menanyakan apakah model state seperti Elm atau
  Phoenix LiveView, yang dulu dirancang untuk island, bisa dipakai
  untuk merender htmx dan `hx-live`.
- **Opsi:**
  - (A) **State ikut di halaman**, seperti Laravel Livewire: `model`
    dikirim balik pada tiap interaksi, bertanda tangan. Server tanpa
    state, transport request htmx biasa.
  - (B) State di satu task per pengunjung lewat `hx-ws`, seperti
    LiveView. Server bisa mendorong pembaruan, tetapi ini yang ditolak
    D101.
- **Keputusan (Damaera, 2026-11-21):** (A).
  ```rescript
  @deriving(json) type model = {count: int}
  @deriving(json) type msg = Increment | Decrement | Reset

  let init = (): model => {count: 0}
  let update = (m: model, msg: msg): model =>
    switch msg {
    | Increment => {count: m.count + 1}
    | Decrement => {count: m.count - 1}
    | Reset => init()
    }
  let view = (m: model, on: msg => Attr.t) =>
    div([], [
      button([on(Decrement)], [text("-")]),
      span([], [text(`${m.count}`)]),
      button([on(Increment)], [text("+")]),
    ])
  ```
  - **Jalannya:** `on(msg)` dirender menjadi atribut htmx. Server
    menjalankan `update` lalu `view`, dan htmx menukar hasilnya dengan
    swap morph. `update` jalan di server, jadi boleh memanggil database
    langsung; tidak ada `Cmd`.
  - **State server dan state client dibedakan tipe.** State server
    adalah field `model` dan hanya berubah lewat `msg` (`on` hanya
    menerima `msg`). State client dideklarasikan di `view` lewat
    `Htmx.Live` (`Htmx.Live.var<'a>`), hanya diterima fungsi
    `Htmx.Live.*`, dan tidak pernah sampai ke server. Server ke client
    hanya sebagai nilai awal; client ke server hanya lewat `msg`.
  - **Keamanan:** `model` di halaman ditandatangani dengan HMAC (kunci
    yang sama dengan cookie bertanda tangan, T212) dan nilai yang
    diubah ditolak. State yang berisi rahasia tidak boleh ditaruh di
    `model`; enkripsi tidak dibuat di v1.
- **Batas yang diterima:** tiap interaksi satu round trip; `model`
  harus kecil dan `@deriving(json)`; dua klik cepat diantre per
  komponen (`hx-sync`); tidak ada yang jalan offline.
- **Yang harus dibuktikan sebelum kode** (di awal tugasnya):
  - state `hx-live` bertahan saat elemennya di-morph oleh jawaban
    server (htmx 4 masih baru);
  - fungsi generik komponen butuh `toJson` dan `fromJson` dari `model`
    dan `msg`, yang sekarang fungsi biasa, bukan trait: dioper terang,
    atau menunggu lapisan refleksi (D112).

  Kalau salah satunya tidak jalan, tugasnya berhenti dan bertanya.
- **Bukan bagian keputusan ini:** cara (B). Bisa ditinjau di atas
  `Http.WebSocket` (T214) kalau ada kebutuhan dorongan dari server.
- **Yang harus diubah:** stdlib §5 (ditulis di tugasnya, sesudah dua
  hal di atas terbukti); `docs/plan-m6.md` T232.
- **Status:** diputuskan (Damaera, 2026-11-21). Rinciannya untuk T232:
  D270 (state client hanya `data-live-*`), D271 (`Htmx.Component`), D272
  (letak `model`, antrean, kunci) dan D273 (komponen di dalam komponen).
  Bentuknya sengaja dibiarkan berbeda dari `Ui` M8 (D172 butir 5, (b)):
  `view` di sini mengembalikan `Html.t` dan `update` jalan di server
  tanpa `Cmd`, karena efeknya (database) langsung di handler dan satu
  round trip per `msg`; `Ui` M8 jalan di client dan butuh `Cmd`.

## [2026-11-21] D151. Derive dinamai dengan nama yang di-resolve: `@deriving(Json)`
- **Konteks:** dengan D150, derive buatan pengguna ditulis
  `@deriving(Encode)`: nama trait, huruf besar. Derive bawaan ditulis
  huruf kecil (`@deriving(json)`), dan daftarnya tertulis keras di
  compiler (`check.rs`: `"from" | "flags" | "json" | "sql"`;
  `resolve.rs` memuat modul `Json` dan `Sql` diam-diam). Dua ejaan untuk
  hal yang sama.
- **Opsi:**
  - (a) **Nama yang di-resolve, untuk semua:** `@deriving(Json)`,
    `@deriving(From)`, `@deriving(Http.Route)`.
  - (b) String: `@deriving("json")`.
  - (c) Tetap dua ejaan: huruf kecil untuk bawaan, nama untuk pengguna.
- **Usulan:** (a).
  - Satu aturan: nama di `@deriving` di-resolve seperti nama lain (paket
    sendiri, `hex.toml`, bawaan; D144). Derive bawaan tidak istimewa.
  - Tidak ada daftar nama di compiler, dan modulnya dimuat karena
    namanya disebut, sama seperti D138.
  - Go-to-definition, rename dan saran salah ketik bekerja seperti untuk
    nama biasa. String (b) kehilangan semuanya, dan dua paket bisa
    mengklaim string yang sama.
  - Pemetaan:

    | Sekarang | Jadi | Menunjuk ke |
    | --- | --- | --- |
    | `from` | `From` | trait `From<'a>` di prelude |
    | `json` | `Json` | modul `Json` |
    | `sql` | `Sql` | modul `Sql` (`hex/sql`) |
    | `flags` | `Flag` | modul `Flag` (`hex/flag`) |
    | `route` | `Http.Route` | trait yang diisi derive itu (§8) |
    | `table` | `Table` atau `Query.Table` | ditentukan di T179 |
- **Rincian yang ikut harus diputuskan:**
  1. **Nama itu menunjuk apa.** `From` dan `Http.Route` adalah trait;
     `Json` adalah modul yang memberi dua arah. Usulan: trait, atau
     modul yang mendeklarasikan derive-nya. Kalau hanya trait, pemakai
     menulis `@deriving(Json.Encode, Json.Decode)`.
  2. **Namespace atribut** (`@json.key`, `@sql.column`, `@table.*`,
     `@route.get`; sekitar 60 pemakaian di spec, `lib/` dan contoh).
     Usulan: tetap huruf kecil, dan derive mendeklarasikan namespace-nya
     lewat skema atribut (D150 poin 5). Kalau ikut nama derive, jadinya
     `@Json.key` dan `@Http.Route.get`, yang panjang.
  3. **Waktu.** `route` dan `table` belum dibuat, jadi bisa lahir dengan
     ejaan baru di T172 dan T179. Empat yang lama diganti di spec,
     `lib/`, `examples/m1`–`m5` dan snapshot: mekanis, tetapi mengubah
     contoh yang sekarang jalan persis seperti ditulis. Ejaan lama
     menjadi error yang menyarankan ejaan baru.
- **Yang harus diubah kalau diputuskan:** reference §8 (tabel Deriving
  dan contohnya), stdlib (§4 `Flag`, §5, §6), `docs/plan-m6.md` T172 dan
  T179, dan satu tugas baru untuk mengganti empat derive lama.
- **Status:** diputuskan (Damaera, 2026-11-24): (a), nama yang di-resolve
  untuk semua derive. Rincian 1: nama menunjuk trait, atau modul yang
  mendeklarasikan derive-nya (`@deriving(Json)` memberi dua arah). Rincian
  2, berbeda dari usulan: **namespace atribut ikut nama derive**, jadi
  `@Json.key`, `@Sql.column`, `@Flag.name`, `@Http.Route.get` dan
  `@Table.*` (atau nama yang dipilih T179), di-resolve seperti nama lain.
  Rincian 3: `Http.Route` dan `Table` lahir dengan ejaan baru di T172 dan
  T179; empat derive lama dan atributnya diganti di T236, dan ejaan lama
  menjadi error yang menyarankan ejaan baru.

## [2026-11-21] D152. Beberapa derive pada satu tipe
- **Konteks:** `@deriving(from, json)` sudah ada (reference §8), dan
  checker memeriksa argumennya satu per satu. Begitu derive bisa datang
  dari paket mana pun (D150), aturan untuk beberapa derive pada satu tipe
  harus tertulis: urutan, bentrok, dan ketergantungan.
- **Usulan:**
  1. **Daftar tanpa urutan.** `@deriving(Json, Sql)` sama dengan
     `@deriving(Sql, Json)` dan dengan dua baris `@deriving` terpisah.
     Bisa dijamin karena derive hanya membaca bentuk tipe dan
     menghasilkan `impl`; tidak ada derive yang mengubah tipe atau
     melihat hasil derive lain.
  2. **Tiap derive dicek sendiri.** Kalau satu gagal, yang lain tetap
     jadi, dan error hanya menyebut derive yang gagal.
  3. **Nama yang sama dua kali** adalah error, menunjuk yang kedua.
  4. **`@deriving(X)` bersama `impl X` buatan tangan** adalah error;
     sarannya menghapus derive-nya.
  5. **Atribut:** tiap derive hanya membaca namespace-nya sendiri. Dua
     derive pada satu tipe dengan namespace yang sama adalah error.
     Atribut yang namespace-nya tidak dimiliki derive mana pun pada tipe
     itu juga error, supaya `@json.key` tanpa `@deriving(Json)` tidak
     diabaikan diam-diam.
  6. **Nama yang dihasilkan:** dengan `impl` trait, dua derive hanya
     bentrok kalau mengisi trait yang sama, dan itu tertangkap aturan
     koherensi biasa. Selama derive lama masih menulis fungsi bernama
     (`toJson`, `userToSql`), bentrok nama dilaporkan sebagai error.
  7. **Ketergantungan:** derive boleh mensyaratkan trait lain lewat
     `where` biasa. Kalau belum ada, error-nya menyarankan derive yang
     kurang. Tidak ada derive yang menyalakan derive lain diam-diam:
     yang tertulis di tipe adalah semua yang terjadi.
  8. **Tipe generik:** tiap derive menambah syaratnya sendiri pada
     parameter tipe. `page<'a>` dengan `@deriving(Json, Sql)` punya
     `Json` kalau `'a` punya `Json`, terpisah dari `Sql`.
- **Opsi lain untuk poin 7:** derive boleh menyertakan derive lain
  (`Table` menyalakan `Sql`). Lebih pendek ditulis, tetapi yang terjadi
  pada tipe tidak lagi terbaca dari anotasinya. Kasus nyatanya: D153.
- **Yang harus diubah kalau diputuskan:** reference §8 (bagian
  Deriving); test snapshot untuk tiap error di atas.
- **Status:** diputuskan (Damaera, 2026-11-24): usulan disetujui, termasuk
  poin 7: derive tidak menyalakan derive lain; yang kurang menjadi error
  dengan saran. **Poin 5 dilonggarkan D329 (Damaera, 2026-12-04):** derive
  buatan pengguna boleh membaca atribut derive lain yang `pub`
  (`f.attrs.Json.key`); aturan menulis atribut tidak berubah.

## [2026-11-21] D153. Apakah `@deriving(table)` menyertakan `@deriving(sql)` (T179)
- **Konteks:** reference §8 bilang field sebuah tabel memuat "what a
  column of `@deriving(sql)` holds, or a `Date.t`", dan D102 bilang
  baris dibaca lewat `@deriving(sql)`. Tetapi semua contoh di reference
  §8 dan stdlib §6 hanya menulis `@deriving(table)`. Spec tidak bilang
  apakah `table` menyertakan `sql`, mensyaratkannya, atau berdiri
  sendiri. Selain itu `table` menerima `Date.t` dan `sql` tidak, jadi
  tabel dengan kolom tanggal tidak bisa menurunkan `sql` yang sekarang.
- **Opsi:**
  - (a) `table` mensyaratkan `sql`, ditulis terang:
    `@deriving(sql, table)`. Sesuai D152 poin 7, tetapi semua contoh
    spec berubah, dan `sql` harus menerima `Date.t` lebih dulu.
  - (b) `table` menyertakan `sql` diam-diam. Contoh spec tetap, tetapi
    `userToSql` dan `Sql.rows` muncul tanpa tertulis, dan `sql` tetap
    harus menerima `Date.t`.
  - (c) **`table` berdiri sendiri:** `Query` membaca dan menulis baris
    lewat aturan kolom `table` sendiri (yang memakai aturan kolom yang
    sama di lapisan refleksi). `userToSql` dan `Sql.rows` hanya ada
    kalau `@deriving(sql)` juga ditulis.
- **Usulan:** (c). Contoh spec jalan seperti ditulis, tidak ada yang
  muncul diam-diam (D152 poin 7), dan `Date.t` tidak memaksa perubahan
  di `sql`. Kalimat D102 "baris dibaca lewat `@deriving(sql)`" diartikan
  sebagai aturan kolom yang sama, bukan derive yang sama. Pertanyaan
  sampingan: apakah `sql` juga sebaiknya menerima `Date.t`, supaya satu
  record bisa menurunkan keduanya.
- **Keputusan:** (c). `@deriving(table)` berdiri sendiri. Pertanyaan
  sampingan tentang `Date.t` di `sql` tidak ikut diputuskan.
- **Yang diubah:** reference §8 (satu kalimat di bagian `table`);
  `docs/plan-m6.md` T179 dan tabel keputusannya.
- **Status:** diputuskan (Damaera, 2026-11-21); dikerjakan di T179

## [2026-11-22] D155. `Path.resolve` dan `Path.relative`: dari mana direktori kerjanya
- **Konteks:** stdlib §4 menyebut `Path` "pure" dan memuat `resolve` dan
  `relative`. Di Node keduanya memanggil `process.cwd()` kalau hasilnya
  belum mutlak. Spec juga menyebut `Env` memuat "working directory",
  tapi `lib/hex/Env.hex` baru punya `Env.get`; tidak ada `Env.cwd`, dan
  tidak ada tugas M6 yang menambahkannya.
- **Opsi:**
  - (a) **`~cwd` opsional, bawaannya string kosong dilarang:** `resolve`
    dan `relative` menerima `~cwd: string` yang wajib mutlak; tanpa
    `~cwd`, hasil yang tidak mutlak adalah `Error`. Tetap murni, tapi
    beda dari Node.
  - (b) **Tambah `Env.cwd: () => string`** (sesuai kalimat spec) dan
    `Path.resolve` memanggilnya. Sama persis dengan Node, tapi `Path`
    tidak lagi murni, dan `Env.cwd` perlu primitif runtime baru.
  - (c) `resolve` dan `relative` ada dua bentuk: murni dengan `~cwd`
    wajib (`Path.resolveFrom(cwd, parts)`), dan yang memakai `Env.cwd`
    sebagai pembungkus tipis.
- **Usulan:** (b) untuk `resolve` dan `relative` (nama dan perilaku
  Node, D92), dengan `Env.cwd` ditambah di tugas ini; fungsi lain
  (`join`, `normalize`, `dirname`, ...) tetap murni, ditulis dalam Hex.
  Baris "pure" di stdlib §4 diubah jadi "pure, except `resolve` and
  `relative`, which read the working directory".
- **Yang harus diubah kalau diputuskan:** stdlib §4 (baris `Path`),
  `lib/hex/Env.hex` (dan runtime) untuk (b) atau (c); `docs/plan-m6.md`
  T155.
- **Status:** diputuskan (Damaera, 2026-11-22): opsi (b); dikerjakan di T155

## [2026-11-22] D157. Bentuk `Iter`: state di closure, dan `zip`
- **Konteks:** T156 meminta `Iter` malas dan difusi menjadi satu loop,
  ditulis sebagai Hex biasa tanpa pass fusi khusus (review T156). Bentuk
  yang cocok dengan itu adalah *push*: `Iter.t<'a>` adalah fungsi yang
  menerima `body: 'a => bool` (false berarti berhenti) dan mengembalikan
  apakah ia selesai. `map` dan `filter` hanya membungkus `body`; sumber
  adalah loop. Dicoba 2026-11-22 (`type iter<'a> = ('a => bool) => bool`,
  `fromArray`, `map`, `take`, `toArray`): `map` jalan, tapi `take`
  (penghitung) dan `toArray` (penampung) ditolak:
  ```
  error: cannot tell whether `it` runs this closure on the spot
     = help: only a closure passed straight to a function that runs it on
       the spot, such as `Array.forEach`, may change `seen`; Hex knows this
       only for a function declared as `let name = (...) => ...`
  ```
  Penyebabnya reference §5: closure boleh mengubah `let mut` hanya kalau
  fungsi yang menerimanya diketahui menjalankannya saat itu juga, dan itu
  diketahui hanya untuk fungsi yang dideklarasikan dengan `let name =`,
  bukan untuk nilai fungsi seperti `it`. Jadi `take`, `skip`, `enumerate`,
  `takeWhile` dan semua konsumen yang mengumpulkan (`toArray`, `reduce`)
  tidak bisa ditulis dalam bentuk ini tanpa perubahan.
- **Opsi** (ditinjau ulang 2026-11-22: Damaera menilai tanda "on the
  spot" yang ditulis pengguna terasa asing):
  - (a) **Tanda internal stdlib, tanpa sintaks baru.** `Iter.t` adalah
    tipe `opaque`, jadi hanya `lib/core/Iter.hex` yang bisa membuat dan
    memanggil nilainya. Analisis closure (`escape.rs`) sudah menandai
    stdlib dengan tangan (`@stores`, `@onTask`, tabel `LATER_MODULES`);
    ditambah satu tanda internal bahwa nilai `Iter.t` menjalankan
    argumennya saat itu juga. Pengguna tidak melihat apa pun yang baru:
    closure untuk `Iter.forEach`, `reduce`, `find` boleh mengubah
    `let mut` seperti di `Array.forEach`; closure untuk `map` dan
    `filter` tidak boleh, karena baru jalan nanti (malas). Reference §5
    tidak berubah. Batasannya: pengguna tidak bisa menulis iterator
    *push* berstate sendiri, sama seperti sekarang.
  - (b) **Mesin state, bentuk *pull* murni:** `Iter.t<'a, 's> = {state:
    's, next: 's => step<'a, 's>}` dengan `step = Done | Skip('s) |
    Yield('a, 's)` (stream fusion). Tanpa mutasi dan tanpa perubahan
    compiler; `zip` dua iterator jalan wajar. Harganya: tipe state
    terlihat (`Iter.t<int, (int, array<int>)>` kalau ditulis sebagai
    tipe hasil fungsi), dan alokasi nol bergantung pada optimizer
    menghapus `Yield(a, s)` dan tuple state di setiap langkah, yang
    menurut catatan review T156 belum terjamin.
  - (c) **Tanda yang ditulis pengguna pada tipe fungsi** (`@onSpot`;
    usulan pertama). Aturan baru di reference §5 untuk satu modul;
    ditarik sebagai usulan.
  - (d) **Iterator berindeks** `{len, at}`: murni dan sederhana, tapi
    `filter`, `takeWhile`, `flatMap` dan `Channel` tidak bisa.
  - (e) **Sel yang bisa diubah** per tahap: satu objek heap per tahap,
    jadi alokasi nol tidak tercapai.
- **Usulan:** (a). Memenuhi semua isi T156 tanpa konsep baru bagi
  pengguna; perubahannya kecil dan di tempat yang memang sudah menandai
  stdlib. (b) pilihan kedua kalau tidak mau ada hak khusus stdlib.
- **Pertanyaan yang tersisa (bisa diputuskan bersama):**
  - `zip` pada bentuk *push* tidak bisa menarik dari dua iterator
    sekaligus. Usulan: `Iter.zip(it, xs: array<'b>)`, seperti
    `Array.zip`; sisi kanan sebuah array.
  - Nama sumber: `Iter.fromArray`, `Iter.fromMap` (pasangan kunci dan
    nilai, urutan penyisipan), `Iter.fromSet`, `Iter.range(a, b)`
    (inklusif, seperti `a to b`), `Iter.fromChannel`.
  - Apakah `Iter.t` juga `Iterable`, supaya `for x in it` jalan. Usulan:
    ya, dengan `toArray` (mengalokasikan array); loop tanpa alokasi
    memakai `Iter.forEach`, yang ikut ditambahkan.
- **Yang harus diubah kalau diputuskan:** reference §5 (aturan baru) dan
  checker (`hex-types`) untuk (a); stdlib §3 (daftar fungsi `Iter`);
  `docs/plan-m6.md` T156.
- **Status:** diputuskan (Damaera, 2026-11-22): opsi (a), dan ketiga
  usulan di "Pertanyaan yang tersisa"; dikerjakan di T156. Saat
  dikerjakan ternyata tanda baru tidak perlu: analisis closure sudah
  menganggap panggilan ke nilai yang didefinisikan di file stdlib
  berjalan saat itu juga, jadi `escape.rs` hanya mendapat pesan error
  untuk tahap `Iter`. Yang diubah di checker: nilai bertipe alias
  `opaque` atas fungsi bisa dipanggil di file tipenya sendiri.

## [2026-11-22] D158. Bentuk API `Regex`: flag bertipe, tanpa `g` dan `u`, dan letak `match`
- **Konteks:** stdlib §6 dan D108 menulis `Regex.make(pattern, ~flags)`
  dengan flag `g`, `i`, `m`, `s`, `u`, lalu `test`, `exec`,
  `String.match`, `matchAll`, `replaceRegex` dan `split`. Saat T157
  mulai dikerjakan, tiga hal tidak bisa ditulis apa adanya:
  - **Letak.** `String` ada di `lib/core`, yang tidak boleh menyebut
    modul `hex/...` (D136), jadi `String.match` dan kawan-kawannya tidak
    bisa memakai `Regex.t`. ReScript bisa (`String.replaceRegExp`) karena
    `RegExp` bawaan JS.
  - **`g`.** `exec` dengan `g` di JS maju lewat `lastIndex`, state yang
    berubah; nilai Hex immutable. `String.match` di JS memberi tipe yang
    berbeda dengan dan tanpa `g`, dan tipe Hex tidak bisa begitu.
  - **Flag sebagai string** (`~flags="gi"`) tidak bertipe: salah ketik
    (`"gx"`) dan flag ganda baru ketahuan saat program jalan.
  Go dan Rust (RE2, linear) memakai fungsi terpisah untuk satu dan semua
  match (`FindString`/`FindAllString`, `find`/`find_iter`,
  `replace`/`replace_all`), bukan flag.
- **Opsi flag:** (a) argumen berlabel per flag; (b) array variant
  `~flags=[Regex.IgnoreCase]`, yang bisa berisi duplikat dan urutannya
  tidak berarti; (c) record opsi, yang harus ditulis lengkap karena
  record tidak punya nilai bawaan.
- **Keputusan:**
  - **`Regex.make(pattern, ~ignoreCase=?, ~multiline=?, ~dotAll=?)`**
    memberi `result<Regex.t, regexError>`. Nama labelnya nama properti
    `RegExp` di JS. Flag juga bisa ditulis untuk sebagian pola
    (`(?i:...)`, ES2025).
  - **Tanpa `g`:** satu atau semua dipilih lewat fungsi. `exec` dan
    `match` memberi match pertama (`option<match>`), `matchAll` semua
    (`array<match>`), `replace` mengganti yang pertama dan `replaceAll`
    semuanya, seperti `String.replace` dan `String.replaceAll`. Tidak ada
    `lastIndex`.
  - **Tanpa `u`:** string Hex UTF-8, jadi pencocokan selalu per karakter
    (code point), seperti JS dengan `u`. Sintaks polanya juga sintaks
    JS dengan `u`, yang ketat: `{`, `}` dan `]` yang lepas, dan escape
    yang tidak dikenal (`\a`), adalah error.
  - **Letak dan urutan argumen** mengikuti penerima di JS: `test` dan
    `exec` mengambil regex dulu (`re->Regex.test(s)`, seperti
    `re.test(s)`); `match`, `matchAll`, `replace`, `replaceAll` dan
    `split` mengambil teks dulu (`s->Regex.replace(re, "x")`, seperti
    `s.replace(re, "x")`). Semuanya di modul `Regex`.
  - **`match`** adalah record `{text, index, captures, groups}`: `index`
    offset byte, seperti `String.indexOf` (D13); `captures` berisi
    `option<string>` per grup, `None` untuk grup yang tidak ikut;
    `groups` adalah `Map.t<string, string>` berisi grup bernama yang
    ikut.
  - **Teks pengganti** membaca `$&`, `` $` ``, `$'`, `$$`, `$1`–`$99` dan
    `$<name>` seperti JS (D93 menunda pola ini sampai `Regex`).
  - **`split`** seperti JS: grup ikut di hasilnya, dan grup yang tidak
    ikut menjadi `""`.
  - **Error:** `regexError = InvalidPattern(string) | Unsupported(string)`,
    dengan `message` dan `Show`. `Unsupported` untuk yang tidak bisa
    linear (backreference, lookahead, lookbehind) dan pola yang terlalu
    besar; pesannya menyebut posisi dan alasannya.
  - **Beda dengan JS yang tersisa:** dengan `multiline`, `^` dan `$`
    melihat `\n`, `\r` dan `\r\n` sebagai akhir baris; JS juga melihat
    U+2028 dan U+2029, dan sebuah baris kosong di antara `\r` dan `\n`.
    Grup di dalam pengulangan menyimpan tangkapan terakhirnya; JS
    mengosongkannya di setiap putaran dan membuang putaran yang tidak
    mencocokkan apa pun (`(?:(a)|b)+` pada `"ab"`: Hex `Some("a")`, JS
    `undefined`). Grup bernama tidak boleh dobel.
- **Yang diubah:** stdlib §6 (baris `Regex`), D108 tetap untuk nama
  modul; dikerjakan di T157.
- **Status:** diputuskan (Damaera, 2026-11-22): opsi (a), tanpa `g` dan
  `u`, dan letak di `Regex` dengan urutan penerima JS.

## [2026-11-22] D159. Bentuk API `Toml`, dan parser `hex.toml` sampai T187
- **Konteks:** stdlib §6 menulis "`Toml.parse`, `Toml.stringify` and a
  `Toml.t` value, as `Json`; also reads `hex.toml`", dan D107 menulis
  bahwa crate `toml` "menggantikan parser `hex.toml` sendiri (D45)".
  Saat T158 mulai, dua hal tidak jelas:
  - **Bentuk `Toml.t`.** `Json.t` opaque tanpa pembaca; isinya dibaca
    lewat `@deriving(json)`. `@deriving(toml)` tidak ada di spec, jadi
    `Toml.t` yang sama persis tidak bisa dibaca sama sekali di Hex.
  - **`hex.toml`.** `manifest.rs` (2.000 baris) bukan hanya mengurai TOML:
    ia memberi pesan error dengan span untuk setiap kesalahan manifest
    (snapshot test), dan `hex-types` tidak punya dependency. Crate `toml`
    memberi span error sintaks saja.
- **Keputusan lingkup (Damaera, 2026-11-22):** T158 hanya menambah modul
  `Toml`; parser `manifest.rs` tetap dan diganti di T187, saat manifest
  ditulis ulang untuk workspace (D110). Yang diuji di T158: setiap
  `hex.toml` di `examples/` dan `bench/` dibaca `Toml` sama dengan yang
  dibaca compiler (nama, versi, dependency, modul). `toml-test-data`
  masuk sebagai dev-dependency (data uji saja), `toml` di `hex-runtime`.
- **Usulan bentuk API** (belum disetujui):
  - `Toml.t` opaque seperti `Json.t`, dengan pembuat `string`, `int`,
    `float`, `bool`, `datetime`, `array(xs, f)` dan `table(pairs)`, dan
    pembaca `get(t, key)`, `asString`, `asInt`, `asFloat`, `asBool`,
    `asDatetime`, `asArray` dan `asTable`, semuanya `option`. Integer
    bukan float, seperti di TOML.
  - **Tanggal dan jam** adalah `datetime = OffsetDateTime(string) |
    LocalDateTime(string) | LocalDate(string) | LocalTime(string)`, berisi
    teksnya, karena `Date` (D94) tidak punya tanggal tanpa zona. Detik
    yang boleh hilang di TOML 1.1 (`07:32`) ditulis `07:32:00`.
    `Toml.datetime(text)` memberi `result<t, string>`.
  - **`parse`** memberi `result<t, parseError>` dengan `{line, column,
    message}` (kolom dalam karakter, dari 1), `message` dan `Show`.
  - **`stringify`** memberi `result<string, stringifyError>`; akarnya
    harus tabel (`NotATable`) dan kunci ganda dalam satu tabel adalah
    `DuplicateKey(key)`. Urutan kunci dipertahankan (`preserve_order`).
    `Show` dari `t` adalah dokumennya untuk tabel, dan nilai seperti
    yang ditulis setelah `=` untuk yang lain.
  - **Versi TOML:** 1.1, yang dibaca crate `toml` 1.2; suite resmi
    `toml-test` untuk 1.1 (218 valid, 494 invalid) lolos semuanya.
  - Tanpa `@deriving(toml)`: di luar spec; bisa jadi tugas sendiri
    kalau dibutuhkan (`hex.toml` di T187 dibaca lewat `get`).
- **Yang diubah:** stdlib §6 (baris `Toml`); dikerjakan di T158.
- **Status:** lingkup diputuskan (Damaera, 2026-11-22); bentuk API
  diputuskan (Damaera, 2026-11-23): usulan disetujui apa adanya. Parser
  `hex.toml` diganti di T187.

## [2026-11-22] D160. Bentuk API `Compress`, dan apa yang dikompres `Http.serve(~compress)`
- **Konteks:** stdlib §6 dan D107 menulis "seperti `zlib` di Node":
  `gzip`, `gunzip`, `deflate`, `inflate`, `deflateRaw`, `inflateRaw`,
  `brotliCompress` dan `brotliDecompress`, "untuk `Bytes` dan untuk body
  streaming", di atas `flate2` (`miniz_oxide`) dan `brotli`. Stdlib §5
  menulis `Http.serve(app, ~compress=true)` "answers with brotli or gzip
  when the client takes it". Tidak tertulis: bentuk stream (Node memakai
  objek `Transform`), opsi apa yang ikut, error apa, dan jawaban mana yang
  dikompres server.
- **Usulan** (dikerjakan di T159, menunggu persetujuan):
  - **`Bytes`:** delapan nama dari D107, seperti `zlib.gzipSync` dan
    lainnya. Kompres memberi `bytes`; dekompres memberi
    `result<bytes, compressError>`.
  - **Opsi:** `~level` untuk gzip dan deflate (-1 sampai 9, bawaan 6,
    seperti zlib), `~quality` untuk brotli (0 sampai 11, bawaan 11 seperti
    Node), dan `~maxOutputLength` untuk dekompres (seperti Node: lebih dari
    itu memberi `TooLarge`). Nilai di luar rentang membuat panic dengan
    rentangnya, seperti `RangeError` di Node dan seperti `Crypto`.
    Parameter brotli lain (`lgwin`, mode, `sizeHint`) dan `unzip` tidak
    ikut.
  - **Error:** `compressError = InvalidData(string) | UnexpectedEnd |
    TooLarge(int)`, yaitu `Z_DATA_ERROR`, `Z_BUF_ERROR` dan
    `ERR_BUFFER_TOO_LARGE` di Node, dengan `message` dan `Show`.
  - **Stream:** `createGzip(~level=?)`, `createDeflate`,
    `createDeflateRaw`, `createBrotliCompress(~quality=?)` memberi
    `Compress.Compressor.t`; `createGunzip(~maxOutputLength=?)`,
    `createInflate`, `createInflateRaw`, `createBrotliDecompress` memberi
    `Compress.Decompressor.t`. Fungsinya di submodul, karena namanya sama
    dengan tipe hasil yang berbeda: `Compressor.write(c, chunk): bytes`
    (yang sudah siap, bisa kosong), `Compressor.flush(c): bytes` (sync
    flush: semua yang ditulis bisa dibaca sekarang) dan
    `Compressor.end(c): bytes`; `Decompressor.write(d, chunk)` dan
    `Decompressor.end(d)` memberi `result`. Stream adalah handle seperti
    file: salinannya menulis ke stream yang sama. Menulis sesudah `end`
    membuat panic (Node memberi error `write after end`).
  - **Yang dibaca seperti zlib di Node:** gzip membaca member demi member,
    dan byte nol sesudah satu member mengakhiri data; deflate dan brotli
    mengabaikan apa yang menyusul akhirnya. Header gzip seperti zlib: tanpa
    nama dan waktu, byte OS zlib (3, atau 19 di macOS). Bingkai gzip
    ditulis dan dibaca sendiri di `compress.rs`, karena backend Rust
    `flate2` tidak punya `new_gzip`.
  - **Beda yang diketahui:** `miniz_oxide` tidak menolak back reference
    ke sebelum awal data (zlib: "invalid distance too far back"); data
    seperti itu terbaca sebagai nol. Untuk gzip dan deflate checksum
    menangkapnya; deflate mentah tidak punya checksum. Diuji sebagai satu
    kasus yang dikecualikan di `compress_like_node`.
  - **`Http.serve(app, ~compress=true)`** (bawaan `false`):
    - pengodean dari `accept-encoding` dengan nilai `q`: brotli atau gzip
      (juga `x-gzip`), yang `q`-nya lebih tinggi, brotli kalau sama; `*`
      berlaku untuk keduanya; `q=0` menolak;
    - yang dikompres: status 200 ke atas selain 204 dan 304, tanpa
      `content-encoding`, tanpa `cache-control: no-transform`,
      `content-type` teks (`text/*`, `application/json`,
      `application/javascript`, `application/xml`, `application/wasm`,
      `+json`, `+xml`), dan untuk body penuh minimal 1024 byte (ambang
      `compression` di Express); halaman `Http.html` selalu;
    - jawaban yang bisa dikompres mendapat `vary: Accept-Encoding`, juga
      kalau klien tidak menerimanya; yang dikompres kehilangan
      `content-length` dan `etag` kuatnya menjadi lemah (`W/`), seperti
      nginx;
    - brotli kualitas 4 dan gzip level 6, yang biasa dipakai untuk
      jawaban yang dikompres saat dikirim;
    - halaman yang distream dikompres per bagian (sekitar 16 KB) dengan
      sync flush, jadi browser tetap mulai menggambar sebelum halaman
      selesai;
    - `Http.test` tidak mengompres. `Body.Stream` dari T213 nanti
      memakai jalur yang sama dengan halaman.
  - **Pertanyaan terbuka (ukuran binary):** `Http.serve` selalu bisa
    sampai ke jalur kompresi, jadi setiap server membawa encoder brotli
    dan deflate, juga tanpa `~compress`: server kecil `--release` di
    macOS arm64 dari 2,58 MB menjadi 3,81 MB (+1,23 MB). Program yang
    memakai kompresi apa pun +1,18 MB; dekompresi saja +0,30 MB. Opsi:
    - (a) terima;
    - (b) compiler mengkhususkan `serve` saat `~compress` dibiarkan pada
      nilai bawaannya (argumen bawaan yang konstan), jadi jalurnya tidak
      tercapai dan linker membuangnya; sintaks spec tetap; tugas
      compiler sendiri;
    - (c) `~compress` menerima nilai dari modul `Compress` (misalnya
      `~compress=Compress.http`), jadi hanya program yang menyebutnya yang
      membawa encoder; mengubah baris stdlib §5.
    Usulan: (a) di T159, lalu (b) sebagai tugas terpisah.
  - **Pertanyaan terbuka:** `Http.fetch` di JS (undici) mengirim
    `accept-encoding` dan membuka gzip, deflate dan brotli sendiri; Hex
    belum. Usulan: tugas kecil terpisah, tidak di T159.
- **Dependency baru:** `flate2` dan `brotli` di `hex-runtime` (disetujui
  di D107), dan sebagai dev-dependency `hex-cli` untuk membaca jawaban
  server di test.
- **Yang diubah:** stdlib §5 (baris middleware) dan §6 (baris
  `Compress`); dikerjakan di T159.
- **Status:** diputuskan (Damaera, 2026-11-23): usulan disetujui. Ukuran
  binary: (a) sekarang, (b) sebagai tugas compiler T233. `Http.fetch` yang
  membuka gzip, deflate dan brotli sendiri menjadi tugas T234.

## [2026-11-22] D161. Bentuk API `File`: di mana modulnya, mode, `read`, `write` dan `seek`
- **Konteks:** stdlib §4 (sesudah D25) hanya menulis
  `Fs.openFile("app.log", ~mode=Fs.Append)`, `log->File.write("started\n")?`
  dan "A `File` has `read`, `write`, `seek` and `sync`, and closes when
  its last reference drops". Tidak tertulis: di modul mana `File` tinggal
  (tabel §4 tidak punya baris `File`), mode apa saja selain `Append`,
  bentuk `read` dan `seek` (JS tidak punya `seek`: Node memberi posisi ke
  setiap `read` dan `write`), apakah `write` menerima `Bytes`, dan apakah
  `Fs.withMemory` (prinsip 2) ikut.
- **Usulan** (dikerjakan di T160, menunggu persetujuan):
  - **Modul:** `File` adalah modul bawaan `hex/file`, seperti contoh §4
    menulisnya. Tipe handle-nya `Fs.file` (opaque), dan `File.t` adalah
    nama lainnya: file tidak boleh saling memakai (`Fs.openFile` memberi
    handle, dan `File` memberi `Fs.fsError`), jadi handle dan pemanggilan
    runtime ada di `Fs`, dan `File` membungkusnya dengan dokumentasi.
    Alternatif: submodul `Fs.File`, dengan contoh §4 menjadi
    `log->Fs.File.write(...)`.
  - **Mode:** `Fs.mode = Read | Write | Append | ReadWrite`, yaitu flag
    `'r'`, `'w'`, `'a'` dan `'r+'` di Node; bawaannya `Read`, seperti
    Node. `Write` membuat atau mengosongkan file, `Append` membuat file
    dan setiap tulisan pergi ke akhirnya (`O_APPEND`), `Read` dan
    `ReadWrite` meminta file yang sudah ada. Izin file baru `0o666`
    dikurangi umask, seperti Node. Yang tidak ikut: `'w+'`, `'a+'`,
    `'x'` (buat hanya kalau belum ada) dan `mode` izin; bisa ditambah
    nanti tanpa merusak kode.
  - **`File.read(f, n)`** memberi `result<bytes, fsError>`: sampai `n`
    byte dari posisi sekarang, lebih sedikit hanya di akhir file, dan
    `Bytes` kosong di akhir. `Bytes`, karena potongan `n` byte bisa
    membelah karakter UTF-8. `n` negatif membuat panic, seperti
    `RangeError` di Node.
  - **`File.write(f, text)`** (seperti contoh §4) dan
    **`File.writeBytes(f, b)`** menulis semuanya dan memberi
    `result<unit, fsError>`. Satu tulisan dijalankan utuh di bawah kunci
    handle, jadi task yang memakai handle yang sama tidak pernah
    mencampur tulisannya.
  - **`File.seek(f, offset, ~from=File.Start)`** dengan
    `File.seekFrom = Start | Current | End`, seperti `Seek` di Go dan
    `SeekFrom` di Rust; memberi posisi baru dari awal file,
    `result<int, fsError>`. Posisi negatif adalah `Other` dari sistem.
  - **`File.sync(f)`**: `fsync`, seperti `filehandle.sync()` di Node,
    `result<unit, fsError>`.
  - **Error:** `Fs.fsError`. `Other` memuat path dan uraian sistem,
    misalnya menulis ke file yang dibuka `Read` ("Bad file descriptor").
  - **Handle:** salinan memakai file terbuka yang sama (seperti
    `Compress.Compressor.t`), dan bisa dipakai beberapa task. File
    ditutup saat referensi terakhir lepas; error saat menutup tidak
    terlihat, jadi yang perlu tahu memanggil `sync` dulu. Tidak ada
    `close`. `Show` memberi `File("app.log")`.
  - **`Fs.withMemory`:** `openFile` di dalamnya memakai file memori,
    dengan mode yang sama; `sync` tidak melakukan apa-apa. File memori
    kini disimpan sebagai byte: `readText` pada byte yang bukan UTF-8
    memberi `Other`, seperti di disk, dan peta yang dikembalikan
    `withMemory` menulisnya dengan U+FFFD.
- **Yang diubah:** stdlib §4: baris tabel `Fs` menyebut `File`, dan satu
  baris untuk mode dan `seek`; dikerjakan di T160.
- **Status:** diputuskan (Damaera, 2026-11-23): usulan disetujui; `File`
  modul bawaan sendiri, bukan `Fs.File`.

## [2026-11-22] D162. Rincian `Fs` direktori: urutan, folder memori, `remove` dan `copy`
- **Konteks:** D123 memutuskan `Fs.mkdir(path, ~recursive=?)`,
  `Fs.readDir` (entry dengan `name`, `path`, `isDir`), `Fs.copy`
  (rekursif untuk folder, seperti `fs.cp`) dan `Fs.remove(path,
  ~recursive=?)`, semuanya ikut `Fs.withMemory`. Tidak tertulis: urutan
  `readDir`, bagaimana file memori (peta path ke teks) punya folder, apa
  yang dilakukan `remove` dan `copy` di kasus pinggir, dan path mana yang
  dibawa error dari dalam pohon folder.
- **Usulan** (dikerjakan di T204, menunggu persetujuan):
  - **`readDir`** diurutkan menurut nama (byte), seperti `os.ReadDir` di
    Go: urutan Node mengikuti sistem file, dan test butuh urutan tetap.
    `path` adalah `Path.join([dir, name])`. `isDir` seperti
    `Dirent.isDirectory()` di Node: symlink ke folder bukan folder.
    Nama yang bukan UTF-8 ditulis dengan U+FFFD.
  - **`mkdir`** seperti Node: tanpa `~recursive`, folder induk harus ada
    dan folder yang sudah ada adalah error (`Other`, "File exists"); dengan
    `~recursive=true` folder induk dibuat dan folder yang sudah ada
    bukan error.
  - **`remove`** seperti `fs.rm` tanpa `force`: path yang tidak ada adalah
    `NotFound`; folder tanpa `~recursive` adalah error (`Other`, "Is a
    directory"), juga folder kosong; symlink dihapus, bukan isinya.
  - **`copy(source, destination)`** seperti `fs.cp` dengan `recursive`
    dan `force` bawaannya: file yang sudah ada ditimpa, folder digabung,
    folder induk tujuan dibuat, symlink disalin sebagai symlink. Menyalin
    folder ke dalam dirinya sendiri adalah error ("Invalid argument"),
    seperti Node.
  - **Error dari dalam pohon** membawa path entry yang gagal, bukan path
    yang diberikan: `NotFound` dan `PermissionDenied` memegang path itu,
    `Other` menyebutnya di depan uraian.
  - **Folder di `Fs.withMemory`:** sebuah folder ada kalau dibuat dengan
    `mkdir` atau ada file atau folder di bawahnya; akar (`"."`, `""` dan
    `"/"`) selalu ada. Folder kosong tidak muncul di peta yang
    dikembalikan `withMemory`, karena peta itu hanya memuat file.
    `writeText` dan `writeBytes` di memori tetap tidak meminta folder
    induk, seperti sebelumnya. Path di memori dirapikan tanpa melihat
    disk: `./` dan `/` berganda dibuang, juga `/` di akhir.
- **Status:** diputuskan (Damaera, 2026-11-23): usulan disetujui apa
  adanya.

## [2026-11-22] D163. Bentuk API `Process`: hasil, error, sinyal, pipe dan `withMock`
- **Konteks:** stdlib §4 dan D108 hanya menyebut `Process.run(cmd, args)`,
  `Process.spawn` dengan pipe, "exit codes and signals", opsi seperti
  `child_process.spawn` (`~cwd`, `~env`, `~stdin`), tanpa shell, error
  `Process.processError`, dan `Process.withMock(programs, f)` dengan
  "canned output and exit codes per program" (§7). Contoh §4 menulis
  `Process.run("git", ["rev-parse", "HEAD"])?.stdout`. Tidak tertulis:
  bentuk hasil `run`, apakah kode keluar selain 0 adalah error, bentuk
  sinyal, fungsi apa saja yang dimiliki proses dari `spawn`, apa arti
  `~stdin` dan `~env`, apa yang terjadi pada proses yang handle-nya lepas
  atau task-nya dibatalkan, dan apa yang diberikan `withMock`.
- **Usulan** (dikerjakan di T161, menunggu persetujuan):
  - **Hasil:** `Process.output = {stdout, stderr, status: option<int>,
    signal: option<string>}`, seperti hasil `spawnSync` di Node dengan
    `null` menjadi `None` (D92). `stdout` dan `stderr` adalah teks; byte
    yang bukan UTF-8 menjadi U+FFFD, seperti Node dengan `encoding`.
    Tidak dipangkas (Node juga tidak), jadi `git rev-parse` memberi
    `"abc\n"`.
  - **Error:** `processError = NotFound(string) | PermissionDenied(string)
    | Failed(output) | Other(string)`. `NotFound` dan `PermissionDenied`
    memegang nama program (Node: `spawn git ENOENT`, `EACCES`). **Kode
    keluar selain 0, atau proses yang diakhiri sinyal, adalah
    `Failed(output)`**, seperti `execFileSync` di Node (yang melempar,
    D92) dan `cmd.Output()` di Go: tanpa itu `?.stdout` di contoh §4
    diam-diam memberi teks kosong saat `git` gagal. Kode yang menerima
    kode lain (`grep` memberi 1) mencocokkan `Error(Failed(o))`, yang
    memegang seluruh output. `Other` memuat program dan uraiannya:
    `~cwd` yang tidak ada diperiksa lebih dulu, supaya tidak dilaporkan
    sebagai program yang tidak ada (sistem memberi `ENOENT` untuk
    keduanya).
    Alternatif: `run` selalu `Ok` dengan `status`, seperti `spawnSync`.
  - **Sinyal:** di hasil, nama seperti Node (`Some("SIGKILL")`), sama di
    macOS dan Linux walaupun nomornya berbeda (`SIGUSR1`: 30 dan 10).
    `kill(c, ~signal=?)` menerima varian bertipe `Process.signal`
    (`SIGTERM`, bawaannya seperti Node, `SIGKILL`, `SIGINT`, `SIGHUP`,
    `SIGQUIT`, `SIGUSR1`, `SIGUSR2`, `SIGSTOP`, `SIGCONT`, `SIGTSTP`,
    `SIGALRM`, `SIGPIPE`, `SIGABRT`, `SIGWINCH`), seperti flag bertipe di
    `Regex` (D158), dan `Show`-nya adalah nama yang sama. Memberi `bool`
    seperti `subprocess.kill()`: `false` kalau proses sudah selesai.
    Alternatif: string seperti Node, dengan panic untuk nama yang salah.
  - **`run(cmd, args, ~cwd=?, ~env=?, ~stdin="")`:** `~stdin` adalah teks
    yang ditulis ke proses (`input` di `execFileSync`), lalu stdin
    ditutup. Input ditulis sambil stdout dan stderr dibaca, jadi input
    besar tidak membuat keduanya saling menunggu. **Saat task dibatalkan**
    (misalnya oleh `Task.timeout`), proses dibunuh dengan `SIGKILL`,
    seperti `exec.CommandContext` di Go, karena tidak ada yang bisa
    memakainya lagi.
  - **`spawn(cmd, args, ~cwd=?, ~env=?)`** memberi `Process.child`
    (opaque; `Show` memberi `Process("cat")`), dengan:
    `pid`, `write` dan `writeBytes` (ke stdin, menunggu saat pipe penuh;
    stdin yang sudah tertutup adalah `Other` dengan `EPIPE`), `end`
    (menutup stdin, seperti `stdin.end()`), `read` dan `readStderr`
    (sampai 64 KiB, `None` di akhir, seperti `Net.Socket.read`), `kill`,
    dan `wait`. **`wait` menutup stdin dulu**, membaca sisa stdout dan
    stderr bersamaan, lalu menunggu proses selesai, dan memberi hasil
    seperti `run` (termasuk `Failed`); yang sudah diambil `read` tidak
    ada di hasilnya. Menutup stdin dulu mencegah `wait` menunggu
    selamanya pada program seperti `cat` (Python `communicate()` juga
    begitu). Dua task yang membaca pipe yang sama bersamaan: yang kedua
    mendapat `Other` (`EBUSY`), seperti socket `Net`.
  - **`~env`** mengganti seluruh environment, seperti `env` di Node:
    variabel yang tidak disebut tidak ikut, dan program dicari di `PATH`
    dari `~env`. Karena belum ada `Env.all` (D156), yang ingin menambah
    satu variabel menyalin `PATH` dan lainnya dengan `Env.get`.
    Alternatif: `~env` menambah ke environment yang diwarisi (seperti
    `Command::env` di Rust).
  - **Handle yang lepas:** proses tidak dibunuh (Node juga tidak), tetapi
    selalu di-wait oleh thread runtime miliknya, jadi tidak ada zombie,
    juga kalau task pemegangnya panic. Pipe ditutup bersama referensi
    terakhir.
  - **`withMock(programs, f)`:** `programs` adalah `array<(string,
    output)>` seperti `Http.withMock`, dengan pembantu
    `Process.output(stdout, ~stderr="", ~status=0)`. Kuncinya nama program
    persis seperti ditulis. Memberi `('a, array<call>)`, dengan `call =
    {program, args, stdin}` (yang ditulis ke stdin), seperti log
    `Http.withMock`. **Program yang tidak ada di mock adalah
    `NotFound`**, seperti di mesin tanpa program itu, bukan panic seperti
    URL tanpa jawaban di `Http.withMock`, supaya kode untuk program yang
    tidak terpasang bisa diuji. Proses mock sudah selesai: `kill` memberi
    `false`, `pid` memberi 0, dan `read` memberi seluruh output sekaligus.
  - **Cara memulai proses** (ditambahkan sesudah cek akhir fase F1,
    2026-11-22): child dimulai dengan `fork` dan `exec`, bukan
    `posix_spawn` dari glibc, seperti libuv di Node. Di bawah emulasi
    x86-64 (container amd64 di Mac arm64, yang sering dipakai untuk
    develop), `posix_spawn` tidak bisa melihat `exec` yang gagal:
    program yang tidak ada malah berjalan lalu keluar dengan 127, dan
    `NotFound` hilang. Program Rust biasa dengan `Command` kena hal yang
    sama, jadi ini bukan kesalahan Hex. Harganya: `fork` sedikit lebih
    mahal daripada `posix_spawn` untuk proses yang memorinya besar.
  - **Di macOS dengan `posix_spawn`** (perbaikan, 2026-12-26): `fork`
    menjalankan handler pustaka sistem di child, dan child mati dengan
    `SIGKILL` sebelum programnya jalan kalau saat itu thread lain sedang
    memakai pustaka itu untuk pertama kali. Program C tanpa Hex
    menunjukkannya juga (44 dari 1500 child mati, nol dengan
    `posix_spawn`). Alasan memakai `fork` di atas hanya berlaku di Linux.
    Nama program di `PATH` dari `~env`, dan path relatif dengan `~cwd`,
    dicari runtime sendiri, karena std memakai `fork` untuk keduanya.
- **Yang diubah:** stdlib §4: satu baris tentang `run`, `Failed`, sinyal
  dan `wait`; §7: `withMock` memberi juga daftar proses yang dijalankan.
  Dikerjakan di T161.
- **Status:** diputuskan (Damaera, 2026-11-23): usulan disetujui; kode
  keluar selain 0 adalah `Failed`, sinyal varian bertipe, `~env`
  mengganti, child dimulai dengan `fork` dan `exec`.

## [2026-11-22] D164. Bentuk `Http.prerender`: error, nama file dan urutan tulis
- **Konteks:** D123 memutuskan `Http.prerender(app, ~paths, ~outDir)`:
  setiap path dipanggil seperti `Http.test`, `/` menjadi `index.html`,
  `/about` menjadi `about/index.html`, path berekstensi ditulis apa
  adanya, dan status selain 200 adalah error yang menunjuk path-nya.
  Tidak tertulis: tipe hasil dan error, path yang tidak bisa menjadi nama
  file (`..`, `?`, `%2F`), dua path yang jatuh di file yang sama, apa
  yang terjadi pada `outDir` yang sudah berisi, apa yang sudah ditulis
  saat satu route gagal, dan siapa yang menyalin `public/`.
- **Usulan** (dikerjakan di T205, menunggu persetujuan):
  - **Hasil:** `result<unit, Http.prerenderError>` dengan `InvalidPath
    {path, reason}`, `BadStatus {path, status}`, `SameFile {path, other,
    file}` dan `Write {path, file, error: Fs.fsError}`. Setiap error
    menyebut path-nya, dan `Show`-nya satu kalimat yang menyarankan
    perbaikan (untuk 404: tambahkan route atau keluarkan path dari
    `~paths`). Dipakai dengan `Error.context(...)?` seperti error stdlib
    lain.
  - **Nama file:** path dipotong di `/`, setiap segmen didekode persen
    seperti yang dilakukan host statis sebelum mencari file
    (`/docs/a%20b` menjadi `docs/a b/index.html`). `/` dan nama tanpa
    ekstensi menjadi folder dengan `index.html` (`/about/` sama dengan
    `/about`); nama terakhir yang punya ekstensi menurut `Path.extname`
    ditulis apa adanya (`/feed.xml`, `/v1.2`). Path yang diakhiri `/`
    selalu folder.
  - **Path yang ditolak sebelum router dipanggil** (`InvalidPath`): tidak
    diawali `/`, memuat `?` atau `#` (query bukan bagian nama file),
    segmen kosong (`//`), segmen `.` atau `..`, escape persen yang rusak,
    dan segmen yang setelah didekode memuat `/` (`%2F`). Alasannya
    keamanan: `~outDir` tidak boleh dilewati.
  - **Status:** hanya 200 yang ditulis. Redirect (3xx) juga error, tidak
    diikuti: halaman yang dialihkan tidak punya isi untuk ditulis, dan
    host statis punya cara sendiri untuk redirect. Alternatif: ikuti
    redirect dan tulis tujuannya.
  - **Dua path, satu file** (`/about` dan `/about/`, atau `/about` dan
    `/about/index.html`) adalah `SameFile`, bukan yang terakhir menang,
    karena hampir pasti salah ketik atau daftar yang dibuat dua kali.
  - **Urutan tulis:** satu path demi satu; berhenti di error pertama.
    File yang sudah ditulis tetap ada, dan isi `outDir` yang lama tidak
    dihapus: yang ingin build bersih memanggil `Fs.remove(outDir,
    ~recursive=true)` lebih dulu. Alternatif: menyimpan semua halaman di
    memori dan menulis hanya kalau semuanya 200 (tidak ada hasil
    setengah jadi, tetapi seluruh situs ada di memori), atau menghapus
    `outDir` lebih dulu (berbahaya kalau `outDir` salah).
  - **Request:** `GET` tanpa header lewat middleware, persis `Http.test`;
    tidak dikompres. Halaman `Http.html` dirender ke teks.
  - **`public/`** tidak ditangani `prerender`: program menyalinnya
    dengan `Fs.copy("public", outDir)` setelahnya, dan server melayaninya
    dengan route (`Http.static`, T216, belum ada, jadi contoh
    `examples/site/` menulis route kecil `Public.serve`).
- **Yang diubah:** stdlib §5: satu baris tentang `Http.prerender`.
  Dikerjakan di T205.
- **Status:** diputuskan (Damaera, 2026-11-23): usulan disetujui; redirect
  adalah error, dan halaman ditulis satu per satu sampai error pertama.

## [2026-11-22] D165. Override `Time`, `Env` dan `Log`: jam beku, `sleep`, warisan dan isi
- **Konteks:** stdlib §7 menyebut `Time.withFixed(t, f)` ("frozen time
  that tests advance by hand", menggantikan jam dan sleep),
  `Env.withVars(vars, f)` ("a fixed set of variables") dan
  `Log.collect(f)` ("the result plus every log line"); plan T162 menulis
  "`sleep` yang dimajukan tangan". Tidak tertulis: dengan apa tes
  memajukan jam, apa yang terjadi pada `Task.sleep` dan `Task.timeout`
  saat jam beku, apakah task anak mewarisi override, apakah
  `Env.withVars` mengganti atau menambah, apa yang ditangkap
  `Log.collect`, dan bagaimana tes memilih saat tertentu.
- **Opsi untuk `sleep` di bawah jam beku** (pertanyaan terbesar):
  - **A. Menunggu jam:** `Task.sleep(~ms)` memarkir task sampai
    `Time.advance` membawa jam beku melewati tenggatnya. Paling dekat
    dengan kalimat plan, tetapi `Time.withFixed(t, () => retry(op))`
    yang tidur di task-nya sendiri menggantung selamanya (tidak ada yang
    memajukan jam), dan task anak yang belum sampai di `sleep` saat tes
    memanggil `advance` mendapat tenggat dari jam yang sudah maju (balapan
    yang di Go diatasi `clockwork.BlockUntil` atau `synctest.Wait`, yaitu
    API tambahan atau pelacakan task yang terblok di scheduler).
  - **B. Sleep memajukan jam:** `Task.sleep(~ms)` tidak menunggu; jam
    beku maju ke `saat sleep dipanggil + ms` (kalau belum di sana), lalu
    task memberi giliran ke task lain seperti sleep sungguhan. Tidak
    pernah menggantung dan hasilnya sama setiap kali; dua task yang tidur
    bersamaan memajukan jam ke tenggat yang paling jauh, bukan jumlahnya.
    Ini "auto-advance" seperti `tokio::time::pause` dan `synctest`, dalam
    bentuk yang paling sederhana.
  - **C. Campuran:** task yang memanggil `withFixed` memakai B, task
    anak memakai A.
- **Usulan** (dikerjakan di T162, menunggu persetujuan):
  - **Sleep: B.** Jam tetap beku terhadap waktu nyata; tes memajukannya
    dengan `Time.advance(d)`, dan sleep di dalam override membiarkan
    waktunya lewat seketika. Sleep tidak memblok worker dan tidak
    menunggu waktu nyata.
  - **`Task.timeout` di dalam override** memakai jam beku: tenggatnya
    tercapai saat jam beku melewatinya (lewat `advance` atau sleep),
    tidak pernah oleh waktu nyata. Sleep yang melewati tenggat timeout
    yang membungkusnya berhenti di tenggat itu, jadi
    `Task.timeout(~ms=10, () => Task.sleep(~ms=2000))` tetap
    `Error(Timeout)`, seketika, dan jam berhenti di +10 ms. Tunggu jaringan
    (`Http.fetch`, `Net`) tetap memakai waktu nyata.
  - **API `Time`:** `Time.withFixed(t: Time.t, f: () => 'a): 'a`;
    `Time.advance(d: Duration.t)` memajukan jam beku task ini (panic di
    luar `withFixed`, dan untuk durasi negatif: jam monoton tidak mundur);
    dan `Time.fromDate(d: Date.t): Time.t`, kebalikan `Time.toDate`, supaya
    tes bisa membekukan saat tertentu (`2026-01-01T00:00:00Z`). Jam monoton
    `fromDate` ditaruh relatif ke `Time.now()`, jadi perbandingan dengan
    waktu lain tetap urut kronologis. Di dalam override, `Time.now`,
    `Time.since`, `Date.make`, `Date.now` dan cap waktu `Log` membaca jam
    beku.
  - **`Env.withVars(vars: array<(string, string)>, f: () => 'a): 'a`
    mengganti:** di dalamnya hanya `vars` yang terlihat oleh `Env.get`
    (yang terakhir menang untuk nama yang sama). `Env.cwd` tidak berubah.
    Proses yang dijalankan `Process` tetap mendapat environment asli
    kecuali `~env` diberikan. (Pertanyaan apakah anak proses juga
    mendapat `vars` dijawab "tidak" saat D165 diputuskan.)
  - **`Log.collect(f: () => 'a): ('a, array<Log.entry>)`** dengan
    `Log.entry = {level: string, msg: string, fields: array<(string,
    string)>}`: level seperti di teksnya (`"INFO"`, `"WARN"`, `"ERROR"`),
    tanpa waktu, supaya tes bisa membandingkannya langsung. Entri yang
    ditangkap tidak ditulis ke stderr. Entri yang ditulis runtime sendiri
    (misalnya panic handler HTTP, T74) ikut ditangkap. Alternatif: memberi
    baris teks seperti yang ditulis ke stderr.
  - **Warisan:** seperti `Fs.withMemory`, override berlaku untuk `f` dan
    task yang dimulai di dalamnya (`Task.scope`, `Task.both`,
    `Task.map`, `Task.timeout`); task lain tidak melihatnya. Override yang
    bersarang: yang paling dalam berlaku. Override dilepas juga saat `f`
    panic atau task-nya dibatalkan.
- **Yang diubah:** stdlib §7: tiga baris tabel override diperjelas
  (`Time.advance`, `Log.entry`, dan bahwa sleep membiarkan waktunya
  lewat). Dikerjakan di T162.
- **Status:** diputuskan (Damaera, 2026-11-23): usulan disetujui; sleep
  memakai B, `Log.collect` memberi entri terstruktur, dan proses yang
  dijalankan `Process` di dalam `Env.withVars` tetap mendapat environment
  asli (kecuali `~env` diberikan), jadi `PATH` tidak hilang.

## [2026-11-23] D166. `Test.golden`, `Test.serial` dan `hex test ./sub/...`: letak file, yang hilang, diff, `-update`, serial dan subtree
- **Konteks:** stdlib §7 hanya berkata: folder `testdata/` di samping
  test berisi masukan dan file golden, `Test.golden(name, output)`
  membandingkan dan `hex test -update` menulis ulangnya; test yang
  menyentuh sumber daya nyata bersama memanggil `Test.serial()`; dan
  `hex test ./net/...` menjalankan satu subtree. Tidak dikatakan: letak
  dan nama file golden, nasib golden yang hilang, bentuk diff, apakah
  `-update` membuat file baru, serial ditahan terhadap siapa, dan arti
  pola path. T163 mengikuti `go test` sedekat mungkin.
- **Usulan** (dikerjakan di T163, menunggu persetujuan):
  - **Letak:** `testdata/<name>.golden` di folder file test yang
    memanggil `Test.golden` (`src/testdata/report.golden` untuk
    `src/Report.test.hex`), relatif ke direktori paket tempat `hex test`
    jalan. Akhiran `.golden` menjaga namanya terpisah dari masukan dan
    dari `testdata/fuzz/`. `name` boleh memuat `/` untuk subfolder; nama
    kosong, absolut, atau dengan `..` menggagalkan test dengan pesan yang
    jelas.
  - **Perbandingan:** byte demi byte, tanpa normalisasi (golden yang
    dibaca editor yang menambah baris akhir ketahuan, dan `-update`
    memperbaikinya). `Test.golden(name, output: string)`: `output`
    string, jadi pemanggil memilih bentuknya (`Json.stringify`, `Show`).
  - **Berbeda:** test gagal tapi jalan terus (seperti `Test.error`).
    Pesannya menunjuk tempat panggilan, file golden, nomor baris
    pertama yang berbeda, baris yang didapat dan yang diharapkan, dan
    menyarankan `hex test -update`.
  - **Hilang:** gagal, pesan menyebut path file yang dicari dan
    menyarankan `hex test -update` (di `go`, golden yang hilang juga
    gagal tanpa `-update`).
  - **`-update`:** menulis (dan membuat folder dan file baru) tiap
    golden yang berbeda atau hilang dan test-nya lulus; yang sama tidak
    disentuh. Satu baris `updated <path>` dicetak untuk tiap file yang
    ditulis, sebelum baris paket. Dengan `-run`, hanya test yang jalan
    yang menulis. Dua `Test.golden` dengan nama yang sama dan keluaran
    berbeda di satu jalan: yang terakhir menang (sama seperti `go`).
  - **Serial:** `Test.serial()` mengambil kunci global dan menahannya
    sampai test (termasuk subtest-nya) selesai; test serial lain
    menunggu di kunci itu tanpa memblok worker, dan memanggilnya dua kali
    tidak berbuat apa-apa. Test yang tidak serial tetap jalan bersamaan
    dengan test serial. Alternatif: menunggu semua test lain dulu (ala
    `t.Parallel` di Go, yang membalik defaultnya); ditolak karena
    menghilangkan paralelisme untuk satu test saja. Di luar test, panic
    seperti pemeriksaan lain.
  - **Subtree:** pola relatif ke akar paket (direktori `hex.toml`, seperti
    `go test` ke direktori modul), dan `src/` boleh dihilangkan karena
    semua test ada di sana: `./net/...` dan `./src/net/...` sama.
    `./...` berarti semuanya (bawaan); `./net` tanpa `...` hanya file
    langsung di folder itu; boleh beberapa pola. Satu modul jalan kalau
    salah satu file-nya (file test, atau file sumber untuk contoh di doc
    comment) ada di subtree. `...` yang tidak cocok dengan apa pun
    memberi peringatan `matched no test files` dan status 0 (seperti
    `go`); jalur tanpa `...` yang bukan folder adalah kesalahan pemakaian.
- **Yang diubah:** stdlib §7 (baris Fixtures dan Serial diperjelas, dan
  `-update` masuk daftar perintah). Dikerjakan di T163.
- **Status:** diputuskan (Damaera, 2026-11-24): usulan disetujui apa
  adanya.

## [2026-11-23] D167. `hex test -cover`: apa yang dihitung, berkas yang diukur, laporan, flag dan `--release`
- **Konteks:** stdlib §7 hanya menulis `hex test -cover  # coverage
  report`; plan T164 meminta instrumentasi per blok di kedua backend,
  laporan per file dan per fungsi, dan profil format Go
  (`-coverprofile`). Tidak dikatakan: apa itu blok, berkas mana yang
  diukur, bentuk laporan, flag dan mode, keamanan counter di banyak
  task, dan apakah `--release` ikut. T164 mengikuti `go test -cover`
  sedekat mungkin.
- **Usulan** (dikerjakan di T164, menunggu persetujuan):
  - **Blok:** seperti `cmd/cover` Go. Yang diukur hanya badan fungsi
    dan closure. Badan `{ ... }` dipotong menjadi blok setelah tiap
    pernyataan yang bercabang (`if`, `switch`, loop, `let ... else`,
    closure, blok bersarang) atau yang bisa keluar lebih awal (`?`,
    `return`, `break`, `continue`, panggilan `panic`), karena yang
    sesudahnya belum tentu jalan. Tiap cabang adalah badan sendiri:
    `if`/`else`, kasus `switch`, badan loop, `else` dari `let ... else`;
    badan yang bukan blok (`| None => 0`, `x => x + 1`, `if` sesudah
    `else`) adalah satu pernyataan. Jumlah pernyataan blok = jumlah
    pernyataannya (`open` tidak dihitung). Span blok dari awal pernyataan
    pertama sampai akhir yang terakhir, atau sampai awal cabang pertama di
    dalamnya (`{` dari `if`, loop dan `switch`, badan closure), seperti
    Go menggambarnya. Persentase = pernyataan di blok yang jalan / semua
    pernyataan. `&&`/`||` tidak dipotong (Go juga tidak). Alternatif:
    satu counter per cabang IR (lebih halus, tapi angkanya tidak bisa
    dibandingkan dengan Go dan berubah kalau lowering berubah).
  - **Berkas yang diukur:** modul paket sendiri di `src/` yang dimuat
    program test, kecuali file `.test.hex`. Tidak diukur: stdlib (`hex/`
    dan inti), dependensi dari `hex.toml`, kode hasil generate
    (`@deriving`, fungsi drop, pembungkus), dan contoh di doc comment
    (D114, itu test). Nilai top-level hanya diukur closure di dalamnya
    (Go juga tidak menghitung inisialisasi variabel paket). Fungsi generik
    yang tidak pernah diinstansiasi tetap terhitung (0%), karena blok
    dicari dari pohon sintaks sebelum lowering, bukan dari yang
    di-lower. Modul paket yang tidak dimuat test sama sekali tidak
    muncul. Alternatif: semua `.hex` di `src/` (yang tidak dimuat jadi
    0%), seperti paket Go yang tanpa test; ditunda karena perlu mem-parse
    file yang tidak ikut build, dan dengan `./sub/...` (D166) harus
    diputuskan subtree mana yang dihitung.
  - **Laporan:** sebelum baris paket, satu baris per fungsi yang punya
    pernyataan, seperti `go tool cover -func` (`src/shapes.hex:8:
    describe  80.0%`, nama di dalam modul bersarang `Inner.sign`, impl
    `Show[t].show`), satu baris `(file)` per file, lalu `total:
    (statements)`; kolom dirapikan dengan spasi. Baris paket diberi
    akhiran `coverage: 66.7% of statements` sesudah waktu, seperti Go
    (`coverage: [no statements]` kalau tidak ada). Fungsi tanpa
    pernyataan tidak dicantumkan (Go mencetak 0.0%).
  - **Flag:** `-cover`; `-covermode set|count|atomic` (bawaan `set`);
    `-coverprofile <file>`; keduanya juga dengan `=` (`-coverprofile=c.out`)
    seperti Go, dan keduanya menyalakan `-cover`. Profil ditulis relatif
    ke direktori paket; gagal menulis memberi pesan dan status 1.
  - **Profil:** format Go: `mode: set`, lalu `file:l1.c1,l2.c2 n count`
    per blok, `file` path relatif ke paket (`src/shapes.hex`, bukan
    import path Go), kolom dalam byte dan akhir eksklusif seperti Go,
    supaya `go tool cover -func` dan alat lain bisa membacanya.
  - **Banyak task:** counter `u32` per blok, satu array untuk program.
    `set`: dibaca dulu dan ditulis 1 hanya kalau masih 0, sehingga task
    di thread lain tidak menulis cache line yang sama terus-menerus.
    `count` dan `atomic` sama-sama tambah atomik (test Hex selalu jalan
    paralel, jadi `count` Go yang tidak atomik akan kehilangan hitungan);
    profil mencatat nama mode yang diminta.
  - **Instrumentasi:** sekali, di IR Hex: `Stmt::Cover(i)` di awal tiap
    blok, `Value::CoverCounters` untuk alamat array, dan `hex_main`
    program test memberi alamat dan deskripsi blok ke runtime
    (`hex_test_cover`) sebelum nilai top-level dihitung. Cranelift dan
    LLVM hanya menerjemahkan dua bentuk itu. Inlining `--release` (T200)
    menyalin counter bersama badan fungsi, jadi hitungan tetap per
    eksekusi; penghapusan cek batas (T203) tidak terpengaruh. Tanpa
    `-cover` IR tidak berubah, dan binary tidak berubah byte demi byte.
  - **`--release`:** spec tidak memberi `hex test` flag `--release`, jadi
    `hex test -cover` membangun dengan Cranelift seperti `hex test`
    biasa. Jalur LLVM tetap ada dan diuji lewat flag tersembunyi
    `-release` (seperti `-std`, hanya untuk test compiler sendiri), yang
    menghasilkan laporan dan profil yang sama. Kalau `hex test --release`
    nanti masuk spec, cover ikut tanpa kerja tambahan.
- **Yang diubah:** stdlib §7 (butir Coverage, dan `-coverprofile` di
  daftar perintah). Dikerjakan di T164.
- **Status:** diputuskan (Damaera, 2026-11-24): usulan disetujui apa
  adanya.

## [2026-11-24] D168. Coverage stdlib: `hex test -std -cover`
- **Konteks:** D167 mengecualikan stdlib (`lib/core`, `lib/hex`) dari
  `-cover`. Stdlib tidak punya file `.test.hex`; ujinya hanya contoh di
  doc comment (D114, 967 contoh lewat `hex test -std`) dan test Rust di
  `crates/`. Akibatnya `hex test -std -cover` lolos tetapi melaporkan
  `coverage: [no statements]`, jadi tidak ada angka coverage untuk
  stdlib. Spec stdlib §7 tidak membahasnya.
- **Opsi:**
  1. `-std -cover` mengukur modul stdlib: yang diukur modul `lib/` yang
     dimuat program contoh, laporan per modul seperti paket biasa
     (`lib/core/Json.hex:12:  parse  80.0%`), tanpa menghitung contoh
     doc comment itu sendiri. Hanya berlaku dengan `-std` (flag
     tersembunyi untuk test compiler); `hex test -cover` pada paket
     pengguna tetap tidak mengukur stdlib. Kerjanya: pilihan berkas yang
     diukur di `hex_codegen::cover` menerima modul stdlib saat `-std`.
  2. Tulis file `.test.hex` untuk modul stdlib penting di paket
     terpisah dan ukur dengan `-cover` biasa. Tidak mengubah compiler,
     tetapi sumber stdlib harus disalin atau dimuat sebagai modul paket,
     jadi angkanya tidak mengikuti stdlib yang sebenarnya.
- **Usulan:** opsi 1. Mode `set` bawaan; `-covermode` dan
  `-coverprofile` ikut berlaku. Fungsi yang tidak dijalankan contoh
  terhitung 0%, jadi laporan menunjukkan modul mana yang contohnya
  kurang. Tidak ada perubahan pada build tanpa `-cover`.
- **Yang diubah:** `hex_codegen::cover` (pemilihan berkas), `hex test
  -std`, dan satu kalimat di stdlib §7. Belum dikerjakan; tugasnya
  T235 sudah ditulis di `docs/plan-m6.md`, dikerjakan nanti.
- **Status:** diputuskan (Damaera, 2026-11-24): usulan disetujui apa
  adanya.

## [2026-11-24] D169. Rincian `Channel.receive` dan `Channel.trySend`
- **Konteks:** D98 dan D99 sudah memutuskan bentuk keduanya (`receive`
  dibuka apa adanya; `trySend` memberi `result<unit, channelError>`,
  `Closed` menang atas `Full`). Waktu T193 dikerjakan, tiga rincian
  tidak disebut di sana. Yang sudah jelas dari kode: `receive` pada
  channel yang tertutup tetapi masih berisi memberi sisa nilainya dulu,
  lalu `None` (seperti `v, ok := <-ch` di Go dan `recv` di Rust); dan
  pertanyaan `trySend` ke channel tanpa buffer tidak muncul, karena
  `Channel.bounded(0)` panic (channel tanpa buffer ditunda, D57).
- **Pertanyaan 1:** apakah `trySend` memeriksa pembatalan task?
  - (a) **Tidak.** `trySend` tidak pernah menunggu, jadi bukan titik
    suspensi (reference §12: pembatalan berlaku di io dan titik
    suspensi). Seperti `select` dengan `default` di Go dan `try_send` di
    Rust.
  - (b) Ya: task yang sudah dibatalkan berhenti di `trySend`.
- **Pertanyaan 2:** sender yang sedang menunggu tempat (`send` yang
  diparkir) didahulukan atas `trySend`?
  - (a) **Tidak.** `trySend` yang menemukan tempat langsung memakainya,
    sama dengan jalur cepat `send` sekarang dan dengan `try_send` di
    crossbeam (Rust std). Sender yang dibangunkan mencoba lagi. Hanya
    terlihat di jendela kecil antara penerima mengambil nilai dan sender
    yang dibangunkan berjalan.
  - (b) Ya, seperti Go: penerima memindahkan nilai sender yang menunggu
    ke antrean saat mengambil, jadi `trySend` melihat `Full` selama ada
    sender yang menunggu. Mengubah jalur `send` dan `take` yang sudah
    ada, dan perlu benchmark.
- **Pertanyaan 3:** konstruktor `channelError` ditulis bagaimana?
  Contoh D99 menulis `Error(Full)` dan `Error(Closed)` tanpa nama modul,
  tetapi itu tidak bisa dikompilasi: konstruktor tipe di modul lain
  ditulis dengan nama modulnya, seperti `Fs.Other`.
  - (a) **`Error(Channel.Full)` dan `Error(Channel.Closed)`**, seperti
    tipe error modul lain (`fsError`, `processError`). `Show` tetap
    mencetak `Error(Full)`.
  - (b) `channelError` pindah ke prelude seperti `taskError`, sehingga
    `Full` dan `Closed` terlihat di setiap file. Dua nama umum jadi
    global.
- **Usulan:** 1a, 2a, 3a, seperti yang dikerjakan di T193. Reference
  §12 dan doc comment memakai `Channel.Full` dan `Channel.Closed`.
- **Status:** diputuskan (Damaera, 2026-11-24): usulan disetujui apa
  adanya.

## [2026-11-24] D170. Rincian zona waktu bernama di `Date` (T165)
- **Konteks:** stdlib §4 dan D107 meminta `toLocaleString(~timeZone)` dan
  "getter dengan zona" seperti `Intl`, dengan data dari database zona
  sistem dan `[build] tzdata = true` sebagai cadangan. Yang tidak
  disebut: bagaimana getter menerima zona, bentuk error, nama yang
  diterima, urutan pencarian, format `toLocaleString`, versi data, dan
  kunci di dependency. Data tanam dari `jiff-tzdb` sudah diputuskan
  Damaera (2026-11-24).
- **Pertanyaan 1:** bagaimana getter menerima zona?
  - (a) **Nilai zona yang dimuat sekali:** `Date.zone(name)` memberi
    `result<Date.zone, Date.zoneError>`, seperti `new
    Intl.DateTimeFormat(..., {timeZone})` yang melempar sekali di awal
    dan `time.LoadLocation` di Go. Getter waktu lokal (`getFullYear`,
    `getMonth`, `getDate`, `getDay`, `getHours`, `getMinutes`,
    `getSeconds`, `getMilliseconds`, `getTimezoneOffset`) mendapat
    `~timeZone: Date.zone` yang opsional dan tetap memberi `int`.
    `toLocaleString(~timeZone="Asia/Jakarta")` tetap menerima string,
    seperti contoh spec, dan memberi `result<string, zoneError>`, juga
    tanpa `~timeZone` (waktu lokal, selalu `Ok`). Setter dan
    `Date.local` tidak menerima zona (tidak diminta). Akibatnya getter
    tidak lagi bisa dipakai langsung sebagai fungsi satu argumen:
    `Array.map(Date.getHours)` menjadi `Array.map(Date.getHours(_))`,
    dan pesan compiler sudah menyarankannya.
  - (b) Semua dengan string: getter dengan `~timeZone: string` harus
    memberi `result<int, zoneError>`, jadi tidak bisa menjadi getter yang
    sama tanpa merusak `Date.getHours(d) == 10`; perlu nama baru.
  - (c) `Date.zone` di semua tempat, juga `toLocaleString(~timeZone=z)`:
    seragam, tetapi contoh di stdlib §4 berubah.
- **Pertanyaan 2:** bentuk error? `Date.zoneError = UnknownZone(string)
  | NoDatabase(string)`, dengan `Date.message` dan `Show` (JS melempar
  `RangeError: Invalid time zone specified`). `NoDatabase` hanya kalau
  tidak satu pun folder yang dicari berisi database (tandanya file `UTC`
  atau `Etc/UTC`) dan binary tidak membawa salinan; pesannya menyarankan
  memasang database atau menulis `tzdata = true` di bawah `[build]`.
  Selain itu `UnknownZone`, dengan contoh nama dan offset yang benar.
- **Pertanyaan 3:** nama apa yang diterima? Seperti `Intl` di Node 24:
  - nama IANA dalam huruf apa pun (`asia/jakarta` menjadi
    `Asia/Jakarta`), termasuk alias lama yang ada di database
    (`US/Eastern`, `EST5EDT`, `Etc/GMT+5`);
  - `UTC`, `GMT`, `Etc/UTC` dan `Etc/GMT` tanpa database, dan offset
    `±HH:MM`, `±HHMM` atau `±HH` sampai 23:59 (`+0700` menjadi
    `+07:00`, `-00:00` menjadi `+00:00`);
  - ditolak: `Factory`, `posixrules`, `localtime`, `posix/...`,
    `right/...`, dan nama dengan bagian kosong, `.` atau `..`, jadi
    tidak ada nama yang keluar dari folder database.

  Bedanya dengan Node: nama zona ditulis seperti di database yang
  dibaca (`US/Eastern` tetap `US/Eastern`, Node menulis
  `America/New_York`). Ini hanya terlihat lewat `Show` dari `Date.zone`.
- **Pertanyaan 4:** urutan pencarian? `TZDIR` saja kalau di-set, seperti
  glibc (Go memakai `ZONEINFO` lalu folder sistem); kalau tidak,
  `/usr/share/zoneinfo`, `/share/zoneinfo` dan `/etc/zoneinfo`, seperti
  `tz-rs`; lalu salinan di binary. Zona yang ditemukan disimpan selama
  proses berjalan. Waktu lokal dari `TZ=Asia/Jakarta` dicari dengan urutan
  yang sama, jadi berlaku juga di container `scratch` dengan `tzdata =
  true`, seperti Go; aturan POSIX (`EST5EDT,M3.2.0,M11.1.0`) tetap
  dibaca `tz-rs`.
- **Pertanyaan 5:** format `toLocaleString`? Seperti Node 24 dengan
  locale bawaan `en-US`: `3/7/2024, 5:20:30 PM`, dengan spasi biasa
  sebelum `AM`/`PM` (Node 24 tidak memakai U+202F dari ICU). Tahun 0 dan
  sebelumnya ditulis sebagai tahun sebelum Masehi tanpa era (tahun -5
  menjadi `6`), seperti Node. Tanpa parameter locale dan opsi `Intl`
  lainnya, yang tidak ada di spec.
- **Pertanyaan 6:** apakah versi data dilaporkan? `jiff-tzdb` 1.0.0
  membawa tzdata 2026f; Node 24.14 membawa 2025c, dan database sistem
  punya versinya sendiri. Opsinya: (a) **tidak dilaporkan di T165**; (b)
  `Date.tzVersion()` seperti `process.versions.tz`; (c) di `hex
  version`.
- **Pertanyaan 7:** `[build] tzdata` milik siapa? Hanya `hex.toml` paket
  program yang dibaca, seperti profil Cargo; kunci di dependency
  diabaikan. Kunci itu berlaku untuk setiap build paketnya: `hex build`,
  `hex dev`, `hex prof` dan `hex test`.
- **Cara data tanam di-link:** runtime tetap satu staticlib, berisi
  `jiff-tzdb`. Hanya `hex_tzdata_install` yang menyebut datanya, dan
  hanya `hex_main` program yang dibangun dengan kunci itu yang memanggilnya,
  sebelum yang lain (`Program::embed_tzdata` di IR sesudah lowering, sama
  untuk Cranelift dan LLVM). Tanpa kunci, `-dead_strip` dan
  `--gc-sections` membuang datanya, seperti modul runtime lain yang tidak
  dipakai.
- **Usulan:** 1a, bentuk error di 2, nama di 3, urutan di 4, format di 5,
  6a, dan 7 seperti di atas, seperti yang dikerjakan di T165.
- **Status:** diputuskan (Damaera, 2026-11-24): usulan disetujui apa
  adanya.

## [2026-11-24] D171. Rincian derive yang di-resolve (T236)
- **Konteks:** D151 dan D152 menetapkan arah: nama di `@deriving(...)` dan
  namespace atribut di-resolve seperti nama lain, empat derive lama
  diganti ejaannya, dan aturan beberapa derive pada satu tipe. Beberapa
  rincian tidak disebut, dan T236 mengerjakannya seperti di bawah.
- **1. `Flag` atau `Flags`.** `Flag`, seperti tabel D151: derive dinamai
  dengan modul yang mendeklarasikannya (`hex/flag`), dan atributnya
  `@Flag.name`, `@Flag.short`, `@Flag.help`, `@Flag.rest`. `Flags` butuh
  modul atau trait baru yang tidak ada di spec.
- **2. Bagaimana modul "mendeklarasikan" derive.** Sampai M7 belum ada
  sintaksnya (D150). Compiler mengenali derive dari definisi hasil
  resolve, bukan dari teks yang ditulis: trait `From` di prelude, dan
  modul file `Json`, `Sql` dan `Flag` milik stdlib (`Derive` di
  `resolve.rs`). Akibatnya `[modules]` berlaku (`HexSql = "hex/sql"`
  lalu `@deriving(HexSql)` dan `@HexSql.column`), dan modul paket
  bernama `Sql` tidak mendeklarasikan derive. Skema atribut per derive
  (nama dan tempat: tipe atau field) juga ada di sana (D150 poin 5);
  argumen tiap atribut tetap dicek oleh derive-nya.
- **3. Bentuk error nama yang bukan derive:**
  - tidak ditemukan: "cannot find derive `Jsn`", saran nama terdekat
    di antara `From`, `Json`, `Sql`, `Flag` dan trait yang terlihat;
  - trait tanpa derive: "`Describe` is not a derive", saran menulis
    `impl`; derive buatan pengguna datang di M7;
  - modul tanpa derive: "`Http` is not a derive"; kalau itu modul paket
    yang menutupi modul bawaan dengan nama yang sama, sarannya mengganti
    nama file (`Json`, modul inti) atau memberi nama lewat `[modules]`;
  - `Eq`, `Ord`, `Hash`, `Show` (juga huruf kecil): "needs no deriving",
    seperti sebelumnya;
  - bukan nama (`@deriving("Json")`), `@deriving` tanpa nama, dan
    `@deriving` di luar tipe: error. Sebelumnya diabaikan diam-diam.
- **4. Ejaan lama.** `json`, `from`, `sql`, `flags` di `@deriving` dan
  `@json.*`, `@sql.*`, `@flag.*` menjadi error yang menyebut ejaan baru
  ("now written `Json`"). Usulan: dipertahankan sampai v0.1 dirilis, lalu
  menjadi error "unknown derive" biasa. `@route.*` dan `@table.*` belum
  punya derive, jadi "unknown attribute"; spec tetap menulis
  `@deriving(route)` dan `@deriving(table)` sampai T172 dan T179.
- **5. `@deriving(From)` bersama `impl From<...>` tangan.** D152 poin 4
  diterapkan apa adanya: `impl From<x> for t` mana pun untuk tipe dengan
  `@deriving(From)` adalah error, juga kalau `x` tidak dibungkus
  konstruktor mana pun (sebelumnya hanya konversi yang sama yang error).
  Tipe yang butuh satu konversi tambahan menulis semuanya dengan `impl`.
  Opsi lain: hanya error kalau pasangan tipenya sama, seperti sebelumnya.
  Usulan: apa adanya, karena "yang tertulis di tipe adalah semua yang
  terjadi" (D152 poin 7).
- **6. Bentrok nama fungsi derive (D152 poin 6).** Nilai di scope yang
  sama (top level file atau `module`) dengan nama `toJson`, `userToSql`
  dan seterusnya adalah error, baik ditulis sebelum tipe (error di nama
  derive) maupun sesudahnya (error di nama nilai). Nilai di dalam fungsi
  boleh menutupinya seperti biasa. Sebelumnya `let toJson` sesudah tipe
  menutupi fungsi turunan diam-diam.
- **7. Pesan yang menyebut derive** ("add `@deriving(Flag)` above `type
  plain`") memakai nama bawaan, juga di paket yang menamainya `HexFlag`.
  Usulan: dibiarkan; lapisan refleksi T172/T179 bisa memakai nama yang
  ditulis.
- **8. LSP.** Go-to-definition dan hover pada nama derive dan namespace
  atribut bekerja lewat resolusi biasa (`module_uses`, `uses`). Completion
  di dalam `@deriving(` belum ada.
- **Usulan:** semua seperti di atas, seperti yang dikerjakan di T236.
- **Status:** diputuskan (Damaera, 2026-11-24): usulan disetujui apa
  adanya.

## [2026-11-24] D172. UI lintas-target dengan primitif bergaya React Native (M8)
- **Diubah D389 (2026-12-25):** `Ui` menjadi paket, bukan M8.
- **Konteks:** Damaera ingin Hex punya UI yang bisa dikompilasi ke native
  desktop, mobile dan web dari satu pohon, dengan style bergaya Tailwind
  dan state bergaya Elm. Spec belum menyebut GUI, desktop atau mobile.
  Yang sudah ada: `hex/html` dan `Attr` (pohon DOM bertipe, M5), komponen
  bergaya Elm di server lewat htmx (D149, T232), dan `hex-ffi` untuk
  jembatan Rust milik pengguna (D74). Yang membatasi: tidak ada FFI ke C,
  island WASM dibatalkan (D133), Windows ditunda (D113), dan M7 sudah
  dipakai untuk deriving buatan pengguna (D112). Karena itu ini M8,
  sesudah M7, dan tidak menyentuh M6.
- **Catatan 2026-11-24 (arah berubah):** usulan pertama meniru
  react-strict-dom (RSD): subset DOM (`div`, `span`, `p`, `img`, `input`,
  `button`, `a`, `h1`–`h6`) dan subset CSS, digambar sendiri. Sesudah
  ditinjau, Damaera memilih mempersempit elemen menjadi primitif bergaya
  React Native (RN). Alasannya:
  - RSD tidak menggambar apa pun: di web ia DOM biasa, di native ia
    memetakan elemen ke widget lewat RN. Usulan pertama memakai API RSD
    dengan strategi Flutter.
  - Nama DOM menjanjikan block dan inline, yang butuh mode layout di luar
    flexbox. Primitif RN punya satu mode (flexbox, arah kolom), dan teks
    hanya boleh di dalam `Text`.
  - Primitifnya lebih sedikit dan sudah mencakup wadah scroll dan daftar
    tervirtualisasi, yang tidak ada di daftar elemen pertama.
  - Set ini terbukti portabel: react-native-web, react-native-windows dan
    react-native-macos. Tiap target tetap proyek renderer sendiri, dan
    Linux tidak punya yang resmi; ini bukti bentuk, bukan bukti murah.
  - Tidak rancu dengan `Html`: `Html` untuk halaman di server, modul baru
    untuk app.
- **Bentuk umum:** satu pohon `Ui.t<'msg>` (nama sementara, menggantikan
  `Strict`) yang terpisah dari renderer, dengan model
  `model`/`update`/`view` di atas data immutable, dan style sebagai nilai
  bertipe.
- **Sudah diputuskan (Damaera, 2026-11-24):**
  - **Elemen:** primitif bergaya RN, bukan subset DOM: `View`, `Text`,
    `Image`, `TextInput`, `ScrollView`, `Pressable`, `Link`, dan satu
    daftar tervirtualisasi. Elemen form lain (checkbox, pilihan, teks
    banyak baris) dan nama persisnya dirinci di T302.
  - **Modul terpisah dari `Html`** (dulu butir 3). Ini mengikuti pilihan
    elemen: `Html` tidak bisa dipersempit menjadi `View` dan `Text`.
  - **Bukan WebView** (butir 1(c) ditolak). Renderer desktop dan mobile
    tidak membawa mesin browser.
  - **Desktop digambar sendiri** (butir 1(a)): satu renderer untuk macOS
    dan Linux. Tumpukannya (layout, gambar, mesin teks) dipilih lewat
    benchmark dan dicatat di D174. Untuk mobile, pilihan antara (a) dan
    (d) dibuat di D175.
  - **Style cara RN, dan bisa diberi tema** (butir 2). Style adalah
    daftar properti bertipe dengan nilai biasa (angka, warna), bukan
    token yang dicari renderer; yang terakhir menang. Tema adalah record
    biasa milik pengguna yang dioper ke `view` (cara (ii)), dan style
    yang bergantung pada tema adalah fungsi dari record itu. Tidak ada
    padanan `StyleSheet.create`: `let` di tingkat atas sudah nilai
    immutable yang dibuat sekali, dan pemeriksaannya dilakukan compiler.
  - **Transisi masuk M8, animasi lain tidak.** Transisi adalah properti
    style: kalau nilai properti berubah di simpul yang sama, renderer
    menghaluskannya selama durasi tertentu. Hanya untuk opacity,
    transform (geser, skala, putar) dan warna; properti layout tidak,
    supaya layout tidak dihitung ulang tiap frame. Karena itu `transform`
    ikut masuk ke daftar properti style.
    - Alasan: renderer sudah memegang state per simpul dan punya jam
      frame sendiri (inersia scroll, kedip kursor), jadi `model` tidak
      tersentuh. Di web ini `transition` CSS biasa, yang jalan tanpa JS
      dan tetap jalan kalau `update` di server (butir 3(b)).
    - Dijaga dari awal: tahap gambar terpisah dari tahap layout di
      renderer, dan setelan "kurangi gerakan" dihormati (media query di
      web, setelan sistem di native).
    - Di luar M8: animasi masuk dan keluar (elemen yang dibuang harus
      ditahan dulu), animasi layout, keyframe umum, pegas, dan animasi
      yang digerakkan gestur.
    - Ikut sebagai usulan, dirinci di T302: indikator loading sebagai
      primitif (supaya spinner tidak butuh keyframe), dan `Sub` per frame
      sebagai jalan keluar yang menjalankan `update` dan `view` tiap
      frame.
- **Yang masih terbuka:**
- **1. Renderer desktop dan mobile.**
  - (a) Gambar sendiri (seperti Flutter dan GPUI): konsisten
    antar-target; teks, IME, seleksi, scroll dan aksesibilitas jadi
    tanggungan kita di tiap platform. Ukuran biayanya: Blitz (Dioxus)
    memakai taffy, parley, vello, accesskit dan winit, dan masih alpha
    sesudah sekitar dua tahun.
  - (b) Widget platform (seperti RN): tiap primitif punya padanan
    (`TextInput`, `ScrollView`), dan terasa native. Butuh jembatan per
    platform, ditulis di Rust di runtime, dan perilakunya berbeda
    antar-platform.
  - (c) **Ditolak (Damaera, 2026-11-24).** WebView sistem dulu (seperti
    Dioxus dan Tauri): binary Hex menjalankan `update` dan `view` secara
    native dan mengirim beda pohon ke WebView. Teks, IME dan
    aksesibilitas datang dari platform, tetapi app membawa mesin JS.
  - (d) Campuran: gambar sendiri di desktop, dan di mobile widget
    platform hanya untuk `TextInput` dan `ScrollView`, tempat menggambar
    sendiri paling mahal. Bagian mobile diputuskan di D175.
  - Catatan untuk (a) di desktop: winit memberi event IME (teks
    sementara dan teks jadi) di macOS dan Linux, dan parley punya editor
    teks yang menerimanya. Linux tidak punya target widget bergaya RN,
    jadi (b) di desktop berarti dua jembatan (AppKit dan GTK) dengan
    perilaku berbeda, sedangkan (a) satu renderer untuk keduanya.
- **2. Style.** **Diputuskan (Damaera, 2026-11-24):** (a) dengan nilai
  biasa, dan tema cara (ii). Opsi dan alasannya tetap ditulis di bawah.
  - Alasan: yang sulit dari tema cara (i) bukan build step. Build
    Tailwind hanya memindai string kelas; di sini style adalah nilai,
    renderer native membacanya langsung, dan `Ui.toHtml` menulis CSS
    untuk style yang ada di pohonnya saat render. Yang sulit adalah
    token bertipe buatan pengguna: tiap token butuh identitas saat
    compile (nama variabel CSS, kunci di tema), dan tanpa macro itu
    berarti set token bawaan yang tetap atau derive buatan pengguna
    (M7). Dengan cara (ii) tema type-safe dengan sendirinya, dan record
    yang kurang satu field ditolak compiler.
  - Harga yang diterima: ganti tema membangun ulang seluruh pohon,
    `lazy` harus ikut memegang tema, dan di web mode gelap tidak bisa
    mengikuti setelan sistem tanpa server tahu lebih dulu (misalnya
    lewat cookie).
  - Yang ikut sebagai usulan dan dirinci di T302: varian `hover`,
    `focus`, `pressed` dan `disabled` sebagai bagian dari style (model
    Elm tidak punya state lokal, jadi renderer yang memegangnya); skala
    bawaan (jarak, palet warna) sebagai konstanta biasa yang opsional;
    nama pendek atau panjang (`p(4)` atau `padding(16)`); dan breakpoint,
    yang di web butuh media query karena server tidak tahu lebar layar.
  - (a) Daftar atom bertipe di atas skala token (jarak, warna,
    tipografi), dengan aturan "yang terakhir menang", dan CSS atomik di
    web. Properti awal mengikuti daftar style RN: flexbox, ukuran, jarak,
    warna, tipografi dasar, border dan radius. Varian ada sejak awal:
    `hover`, `focus`, `pressed`, `disabled` dan breakpoint. Tanpa varian,
    hover tiap tombol harus masuk ke `model`.
  - (b) Record `Style.t` dengan field opsional (draf pertama), tanpa
    varian. Satu record per simpul besar, dan ini bukan gaya Tailwind.
  - (c) String kelas Tailwind yang dibaca compiler. Bertentangan dengan
    penolakan string bebas di atribut (D101).
  - **Tema** (syarat dari Damaera). Dua cara:
    - (i) Atom menyebut token, bukan nilai jadi (`bg(Surface)`, bukan
      warna tertentu), dan nilainya dicari renderer dari tema yang
      berlaku. Di web token menjadi variabel CSS dan tema menjadi satu
      kelas yang mengisinya; di native renderer membacanya saat
      menggambar. Ganti tema tidak membangun ulang pohon dan tidak
      mematahkan `lazy`. Tema bisa dipasang pada sebagian pohon
      (misalnya bilah samping gelap). Mode gelap menjadi tema, bukan
      varian, dan di web bisa mengikuti `prefers-color-scheme` tanpa JS.
    - (ii) Tema dioper sebagai argumen ke `view`, dan atom membawa nilai
      jadi. Tanpa mekanisme baru, tetapi ganti tema membangun ulang
      seluruh pohon, `lazy` harus ikut memegang tema, dan di web tiap
      tema menghasilkan kelas atomik yang berbeda.
    - Yang ikut dirinci di T302: token mana yang bawaan (warna menurut
      peran, satuan jarak, radius, keluarga dan ukuran huruf), dan cara
      pengguna menambah token sendiri dengan tetap bertipe (token
      sebagai nilai, bukan nama berupa string).
- **3. Web interaktif.** Harus dijawab bersama entri ini, bukan di tengah
  M8: kalau jawabannya (c), web bukan target app. Rinciannya menjadi D173.
  - (a) wasm di browser: menghidupkan backend yang dibatalkan D133,
    dengan angka ukuran D101.
  - (b) `update` jalan di server lewat mekanisme D149: tanpa wasm, satu
    round trip per event, `model` dan `msg` harus `@deriving(Json)`, dan
    `TextInput` tidak bisa mengirim tiap ketukan.
  - (c) Web hanya statis: `Ui` di web sebatas ekspor HTML, dan app
    interaktif di web tetap ditulis dengan `Html` dan `Htmx`.
- **4. HTML semantik di web.** Keluaran cara react-native-web adalah
  tumpukan `div`, padahal SSR adalah kekuatan Hex.
  - (a) Atribut `role` bertipe menentukan tag di web (`Text` dengan peran
    judul menjadi `h1`, `Pressable` menjadi `button`), dan `Link` menjadi
    `a href` sungguhan.
  - (b) Selalu `div` dan `span` dengan atribut ARIA.
- **5. Hubungan dengan D149** (mendesak: T232 ada di M6). D149 memakai
  `view(m, on)` yang mengembalikan `Html`, tanpa `Cmd`; M8 memakai
  `Ui.t<'msg>` dengan `Cmd`. Tanpa penyelarasan, stdlib punya dua
  arsitektur Elm dengan bentuk berbeda.
  - (a) Samakan bentuk program sebelum T232 dikerjakan: handler sebagai
    nilai pesan, dan `init`, `update`, `view` dengan tanda tangan yang
    sama sejauh bisa.
  - (b) Biarkan berbeda, dan catat alasannya di kedua tempat.
  - **Diputuskan (Damaera, 2026-12-01): (b).** T232 tidak menunggu M8.
    Alasannya: komponen D149 jalan di server, jadi `update` boleh
    memanggil database langsung dan tidak perlu `Cmd`, dan `view`
    memberi `Html.t` yang dikirim lewat htmx; `Ui.t<'msg>` M8 jalan di
    client, tempat efek harus lewat `Cmd`. Yang sama: `msg` adalah nilai,
    bukan closure (`on(msg)`). Dicatat juga di D149.
- **6. Urutan target.**
  - (a) Web, desktop, lalu mobile (mobile boleh ditunda seperti Windows,
    D113).
  - (b) Desktop dulu.
- **Catatan desain dari tinjauan** (masuk ke T301–T302):
  - Handler berupa nilai pesan, bukan closure, supaya pohon bisa
    dibandingkan dan diserialkan.
  - `view` selalu membuat pohon baru. Copy-on-write membuat `model` murah
    dibandingkan, bukan pohonnya, jadi perlu `lazy` eksplisit.
  - Renderer menyimpan state per simpul (posisi scroll, kursor, komposisi
    IME, fokus) di luar `model`.
  - `Sub` untuk waktu dan ukuran jendela, di samping `Cmd`.
  - Di web, layout dihitung browser. Layout sendiri dites terhadap
    browser, dan metrik font tetap berbeda. Nilai bawaan mengikuti
    react-native-web supaya keduanya cocok.
- **Toolkit desktop** bukan keputusan di sini. iced, egui dan Slint
  membawa pohon, layout dan state sendiri, jadi bukan kandidat renderer
  untuk pohon `Ui`. Untuk 1(a) kandidatnya tumpukan gambar (vello atau
  skia, parley atau cosmic-text, taffy, winit, accesskit) atau Blitz
  utuh. Pilihannya lewat benchmark di `bench/` pada fase desktop: daftar
  10k sampai 100k baris dengan virtualisasi, dan satu field berubah di
  model besar sampai frame berikutnya.
- **Usulan untuk yang terbuka:** 3(b) dulu, dan (a) ditinjau kalau round
  trip terbukti mengganggu (usulan paling lemah di sini, butuh jawaban
  Damaera); 4(a); 5(a); 6(a). Draf rencana ada di `docs/plan-m8.md`
  (belum disetujui).
- **Status:** sebagian diputuskan (Damaera, 2026-11-24: elemen bergaya
  RN, modul terpisah dari `Html`, bukan WebView, desktop digambar
  sendiri, style cara RN dengan tema sebagai record, transisi masuk M8);
  butir 5 diputuskan (b) (Damaera, 2026-12-01); butir 3, 4 dan 6
  terbuka, dan bagian mobile dari butir 1 pindah ke D175.

## [2026-11-24] D176. Rincian route bertipe dan lapisan refleksi (T172)
- **Konteks:** T172 membuat `@deriving(Http.Route)` (D109, D143, ejaan
  D151) di atas lapisan refleksi internal (D112, D150). Spec menulis
  arahnya; rincian di bawah tidak disebut, dan T172 mengerjakannya
  seperti ini.
- **1. Trait, bukan fungsi di modul.** Diperiksa sebelum mulai: trait di
  modul file (`Http.Route` di `lib/hex/Http.hex`) dengan operasi yang
  hanya memberi `self` (`let parse: request => option<self>`) bisa
  dipanggil dari fungsi generik `where 'r: Http.Route`. Jalan cadangan
  (`parse`, `href`, `request` di modul tipe) tidak dipakai. Operasinya
  `parse`, `method` dan `href`. Hasil derive adalah `impl` itu sungguhan:
  operasinya fungsi generik di `Http.hex` (`routeParse`, `routeMethod`,
  `routeHref`) yang monomorphization tulis untuk tipe route, dan yang
  membaca tabel yang derive hitung saat compile.
- **2. Lapisan refleksi** (`hex-types/src/reflect.rs`, checker
  `check/reflect.rs`, codegen `lower/reflect.rs`), lima syarat D150
  poin 5:
  - bentuk tipe sebagai data polos (`Shape`, `Constructor`, `Field`,
    `TypeShape`, `Attr` dengan `Value`), tanpa `DefId`, span atau AST;
  - skema atribut per derive (`AttrSchema`: nama, tempat, tipe
    argumen). Lapisan memeriksa argumen literalnya; derive membaca
    nilai. Derive lama tetap memeriksa argumennya sendiri (`args: None`);
  - derive melapor di tempat bentuk (`At`: tipe, konstruktor, field,
    atribut, argumen) dengan label dan saran (`Report`); lapisan mencari
    span-nya;
  - hasilnya `Derived`: operasi trait dan fungsi modul trait yang
    mengisinya, dicatat sebagai `impl` biasa (`Checked::impls`);
  - kemampuan tingkat 2–4 (`Capability::Compute`, `NewTypes`,
    `ReadLambdas`) diminta derive. `Http.Route` meminta `Compute`: nilai
    yang dihitung (`Const`) diberikan ke program lewat fungsi modul trait
    (`Http.routeTable`), dan tanpa kemampuan itu nilai tersebut ditolak.
  Aturan route hanya ada di `reflect/route.rs` dan `Http.hex`. Checker dan
  codegen hanya tahu operasi umum: membangun bentuk, mencatat `impl`,
  menurunkan nilai yang dihitung, dan membaca serta menulis nilai per
  konstruktor dan field sebagai teks (`TextForm`, tingkat 1 yang
  dikhususkan ke teks). Derive lama belum dipindah (D112). `Table`
  (T179) bisa memakai lapisan yang sama, dengan `NewTypes` dan
  `ReadLambdas` yang masih kosong.
- **3. Bentrok:** method sama dan segmen sama, apa pun nama dan tipe
  parameternya. Segmen statis di samping parameter (`/users/me` dan
  `/users/:id`) bukan bentrok: yang statis diambil dulu, seperti route
  string. Urutan itu dihitung saat compile: segmen lebih sedikit dulu,
  lalu per segmen statis sebelum parameter, lalu urutan tulis.
- **4. Parameter:**
  - tipenya semua angka (`int`, `i8`–`u128`, `float`, `f32`), `string`,
    atau varian tanpa payload (nama konstruktornya persis); `bool` tidak
    disebut spec, jadi tidak;
  - field path tidak boleh opsional;
  - field query yang opsional (`q?: string`, atau bertipe `option`)
    menjadi `None` kalau tidak ada, dan field wajib yang tidak ada membuat
    request tidak cocok;
  - nilai yang tidak terbaca membuat request tidak cocok, juga untuk
    field opsional;
  - parameter query lain diabaikan;
  - payload hanya record inline; record bernama (`User(params)`) dan
    tuple adalah error.
- **5. Path:** diawali `/`; tanpa segmen kosong (`//`, atau `/` di
  akhir); tanpa `?`, `#`, `%` atau spasi. Segmen statis dibandingkan
  dengan segmen request yang sudah di-decode. Tipe route generik adalah
  error.
- **6. `Http.href`:** parameter path di-encode `encodeURIComponent`, query
  `application/x-www-form-urlencoded` (spasi menjadi `+`) menurut urutan
  field, dan field opsional `None` dilewati. Angka ditulis seperti
  `${n}`.
- **7. Router:** route string dicoba dulu, lalu route bertipe menurut
  urutan `Http.routes`. 404 kalau tidak ada yang cocok; 405 dengan
  `allow` gabungan kalau cocok dengan method lain (route bertipe diperiksa
  dengan `parse` untuk lima method). `HEAD` menjawab dengan route `GET`.
- **8. Yang ikut berubah:**
  - `Htmx.request(route)` sekarang menerima route bertipe (tanpa
    `~params`), karena `Http.Route.t` hilang; sisa htmx 4 di T210;
  - `hex html-to-hex` menulis `hx-get` dan lainnya sebagai
    `Attr.custom`, karena konstruktor route tidak diketahui dari
    potongan HTML;
  - pesan "does not implement `Http.Route`" menyarankan
    `@deriving(Http.Route)` (D152 poin 7);
  - atribut derive yang salah tidak menghentikan derive, dan laporan
    derive di tempat yang sama tidak diulang.
- **Yang perlu jawaban Damaera:**
  - spec stdlib §5 menulis `req: Http.Request.t`, padahal tipenya
    `Http.request` (tidak diubah di T172);
  - `@Http.Route.put` ada, tetapi `Http.put` dan `Http.Request.put` tidak
    (begitu juga `Http.Request.head`), jadi route `PUT` tidak bisa dicoba
    dengan `Http.test`. Usulan: tambahkan `Http.Request.put` dan `head`.
  - Tabel route dibangun ulang di tiap panggilan (`parse`, `href`). Benar,
    tetapi ada alokasi per request. Usulan: konstanta statis di codegen,
    kalau benchmark menunjukkan perlu.
- **Usulan:** semua seperti di atas, seperti yang dikerjakan di T172.
- **Status:** diputuskan (Damaera, 2026-11-24): usulan disetujui. Spec
  stdlib §5 diperbaiki menjadi `req: Http.request` (tipe di kode tidak
  berubah). `Http.Request.put` dan `Http.Request.head` ditambah di T237.
  Tabel route menjadi konstanta statis hanya kalau benchmark menunjukkan
  perlu.

## [2026-11-24] D177. Atribut tanpa namespace pada tipe yang punya derive-nya (usulan Damaera)
- **Konteks:** muncul saat T172. D151 menetapkan atribut ikut nama derive:
  `@Http.Route.get("/users/:id")`, `@Json.key("id")`. Damaera bertanya
  apakah di dalam tipe dengan `@deriving(X)` atribut X bisa terbuka
  otomatis (`@get`, `@key`), dengan nama lengkap (`@ModuleA.get`) untuk
  memilih kalau dua derive punya atribut bernama sama.
- **Bentuknya:** pada tipe, konstruktor dan field-nya, atribut tanpa titik
  dicari di skema derive yang tipe itu tulis. Satu yang cocok menjadi
  atribut derive itu, dan lebih dari satu adalah error yang menyarankan
  nama lengkap. Nama lengkap tetap sah.
- **Yang perlu diputuskan:**
  - **Bentrok yang sudah ada:** `case` dimiliki `Json` dan `Sql`, jadi
    tipe dengan `@deriving(Json, Sql)` tetap menulis `@Json.case` dan
    `@Sql.case`.
  - **Dekorator bahasa** (`@deriving`, `@noShow`, `@noEq`, `@stores`,
    `@onTask`, dan seterusnya) bernama tanpa titik juga. Opsi:
    - (a) dekorator bahasa didahulukan;
    - (b) derive tidak boleh memberi atribut bernama seperti dekorator
      bahasa.
  - **Ketahanan:** derive yang kelak menambah atribut bisa membuat `@x` di
    kode lama menjadi ambigu, seperti glob import.
  - **Keterbacaan:** `@get("/")` di atas konstruktor jelas, tetapi `@key`
    di field tidak lagi menyebut derive pemiliknya.
- **Usulan:** (b), dengan bentuk lengkap tetap sah. Error ambigu menyebut
  kedua nama lengkap. Dikerjakan sebagai tugas sendiri sesudah T172 dan
  sebelum T179, supaya `Table` lahir dengan aturan ini.
- **Yang harus diubah kalau diputuskan:** reference §8 (paragraf
  atribut), `check.rs` (`derive_attribute`), `resolve.rs` (resolusi
  namespace), dan test snapshot T236.
- **Status:** diputuskan (Damaera, 2026-11-24): opsi (b). Atribut tanpa
  titik dicari di skema derive yang ditulis tipe itu; lebih dari satu yang
  cocok adalah error yang menyebut nama lengkapnya; derive tidak boleh
  memberi atribut bernama seperti dekorator bahasa; bentuk lengkap tetap
  sah. Dikerjakan di T238, sebelum T179.

## [2026-11-25] D178. Rincian atribut tanpa namespace (T238)
- **Konteks:** D177 (opsi b) menetapkan arahnya: atribut tanpa titik pada
  tipe dengan derive dicari di skema derive yang ditulis tipe itu, yang
  ambigu adalah error, derive tidak boleh memberi atribut bernama seperti
  dekorator bahasa, dan bentuk lengkap tetap sah. Rincian di bawah tidak
  disebut, dan T238 mengerjakannya seperti ini.
- **1. Tempat berlakunya.** Tipe, konstruktor, dan field, termasuk field
  record payload konstruktor (`Signed({@key("who") user: string})`),
  seperti bentuk lengkap sejak T236. Di item lain (`let`, fungsi) atribut
  pendek tetap "unknown attribute".
- **2. Dicocokkan menurut nama saja, bukan tempat.** `@x` dicari di semua
  atribut derive tipe itu, apa pun tempatnya. Kalau `A` punya `x` untuk
  field dan `B` punya `x` untuk tipe, `@x` di field tetap ambigu. Sesudah
  pemiliknya ditemukan, tempat dan argumennya dicek seperti bentuk lengkap
  ("`@key` goes on a field"). Opsi lain: saring dulu menurut tempat, jadi
  `@x` di field menjadi milik `A`. Usulan: menurut nama saja, karena
  aturannya bisa dibaca tanpa tahu tempat tiap atribut, dan menambah
  atribut di tempat lain tidak diam-diam mengubah arti kode lama.
- **3. Dekorator bahasa** yang dilindungi (`LANGUAGE_DECORATORS` di
  `reflect.rs`): `deriving`, `noShow`, `noEq` (dekorator program), dan
  `inout`, `givesBack`, `stores`, `onTask` (penanda deklarasi stdlib,
  `stdlib.rs`). Keempat yang terakhir tidak sah di kode pengguna, tetapi
  tetap dilindungi supaya satu nama tidak punya dua arti. Cek dilakukan
  pada skema tiap derive dengan `const` assert, jadi compiler tidak bisa
  di-build kalau ada derive yang melanggar. Derive buatan pengguna (M7)
  mendapat cek yang sama sebagai error di deklarasi derive-nya. Dekorator
  bahasa di tempat yang salah tetap mendapat error-nya sendiri
  (`@noEq` di field: "belongs on a type"), bukan dicari di derive.
- **4. Bentuk error:**
  - ambigu: "`@case` belongs to more than one derive here", label "`Json`
    and `Sql` each have it", label kedua di tiap nama derive, saran
    "write `@Json.case` or `@Sql.case`";
  - dimiliki derive yang tidak ditulis tipe itu: "`@column` belongs to no
    derive here", saran menambah `@deriving(Sql)` (dua pemilik: keduanya
    disebut);
  - tidak dimiliki derive mana pun: "unknown attribute `@kye`", dengan
    nama terdekat di antara atribut derive tipe itu ("did you mean
    `@key`?"), atau daftar atributnya, atau saran umum kalau tipe tanpa
    derive.
- **5. Nama derive di pesan.** Pesan ambigu menyebut derive seperti
  ditulis di `@deriving` (`HexSql` lewat `[modules]`). Saran "add
  `@deriving(Sql)`" memakai nama bawaan, seperti D171 poin 7. Pesan
  argumen dari derive lama (`Json`, `Sql`, `Flag`) tetap menyebut bentuk
  lengkap ("`@Json.key` needs ..."), juga untuk `@key`. Derive di lapisan
  refleksi (`Http.Route`) memakai nama yang ditulis ("`@get` takes a
  string"). Usulan: dibiarkan sampai derive lama pindah ke lapisan
  refleksi (D112).
- **6. LSP.** Hover pada `@key` menulis "attribute `@Json.key` of
  `@deriving(Json)`", dengan dokumentasi derive-nya. Go-to-definition
  menuju modul atau trait derive itu, seperti `Json` di `@Json.key`
  (`Resolution::short_attributes`). Completion atribut belum ada.
- **7. Spec.** Reference §8: paragraf atribut menjelaskan bentuk pendek,
  dan contoh `Http.Route` memakai `@get`. Contoh `Json`, `Sql`, `table`
  dan stdlib §5 tetap memakai bentuk lengkap, supaya keduanya terlihat.
- **Usulan:** semua seperti di atas, seperti yang dikerjakan di T238.
- **Status:** diputuskan (Damaera, 2026-11-25): usulan disetujui apa
  adanya.

## [2026-11-25] D179. Rincian `@deriving(Query.Table)` (T179)
- **Konteks:** T179 membuat derive tabel (D102, D153) di atas lapisan
  refleksi T172 (D150), dengan ejaan D151 dan atribut pendek D177. Spec
  dan D102 menulis arahnya. Rincian di bawah tidak disebut, dan T179
  mengerjakannya seperti ini.
- **1. Nama derive: `Query.Table`,** yaitu trait `Table` di modul `Query`
  (`hex/query`, `lib/hex/Query.hex`), seperti `Http.Route`.
  - Menurut D151 dan D171, derive dinamai dengan trait-nya, atau dengan
    modul yang mendeklarasikannya. `Table` saja butuh modul `hex/table`,
    yang tidak ada di spec, atau trait di prelude. Trait di prelude tidak
    bisa, karena `lib/core` tidak boleh menyebut `hex/query`, tempat
    `Query.table<'a>`.
  - Atributnya `@Query.Table.primary` dan seterusnya, biasanya ditulis
    pendek (`@primary`, D177).
  - Ejaan lama `@deriving(table)` dan `@table.*` menjadi error yang
    menyebut ejaan baru, seperti derive lain (D171 poin 4).
- **2. Hasil derive:** `impl Query.Table` dengan satu operasi, `table: ()
  => table<self>`.
  - Operasi itu adalah fungsi `Query.tableOf`. Nilainya dihitung saat
    compile (tingkat 2): nama tabel dan nama kolomnya.
  - `Query.table<'a>` adalah tipe opaque (`{name, columns}`). Fungsi untuk
    membacanya belum ada, karena tidak ada di spec; T180–T182 menambah
    yang dibutuhkan.
- **3. Tingkat 3 (`Capability::NewTypes`): nama baru di modul tipe.**
  - Resolver bertanya ke derive sebelum cek tipe (`Deriver::new_names`,
    dengan nama tipe dan argumen literal atributnya), lalu mendeklarasikan
    nama itu dengan visibilitas tipe. Untuk `Query.Table`: nilai `users`
    dan tipe `userInsert`.
  - Sesudah derive jalan, checker memberi nilai itu tipe
    `Query.table<user>`, dan tipe baru itu field-nya (`Derived::types`:
    field mana, dan opsional atau tidak). Codegen menurunkan nilai itu ke
    nilai yang dihitung, seperti `tableOf`.
  - Nama yang bentrok adalah error, seperti fungsi derive lama (D152 poin
    6): nilai bernama sama di atas tipe, atau tipe bernama sama di bawah.
  - Di M7, tipe insert bisa menjadi associated type (overview: masih
    terbuka); nilai tabel tetap ada.
- **4. Nama tabel, kolom dan nilai.**
  - Kolom bernama seperti field-nya dalam snake case: `userId` menjadi
    `user_id`, sesuai SQL contoh D102. `@column(name)` menggantinya.
  - Tabel tanpa `@name` bernama seperti tipenya, juga dalam snake case:
    `type orderItem` menjadi tabel `order_item`, dengan nilai `orderItem`.
    Spec menulis "like the type"; snake case dipilih supaya sama dengan
    kolom.
  - `@name` juga menamai nilainya, jadi harus bisa menjadi nama nilai:
    huruf kecil atau `_` di depan, lalu huruf, angka dan `_`, dan bukan
    kata kunci.
  - `type t` tanpa `@name` menjadi tabel `t` dengan nilai `t`, seperti
    spec apa adanya. Opsi lain: `@name` wajib untuk `type t`, atau nama
    modulnya dipakai.
  - DDL selalu mengutip nama, karena `user` dan `order` adalah kata kunci
    SQL.
- **5. Tipe kolom per dialek:**

  | Hex | Postgres | SQLite |
  | --- | --- | --- |
  | `int` | `bigint` | `integer` |
  | `float` | `double precision` | `real` |
  | `string` | `text collate "C"`, `varchar(n) collate "C"` dengan `@maxLength` | `text`, dan `check (length(..) <= n)` |
  | `string` dengan `@uuid` | `uuid default gen_random_uuid()` | `text`, dengan default UUID v4 dari `randomblob` |
  | `bool` | `boolean` | `integer` |
  | `bytes` | `bytea` | `blob` |
  | `Date.t` | `timestamptz` | `text` (ISO 8601 UTC) |
  | varian tanpa data | `text collate "C"` dengan `check (.. in (...))` | `text` dengan check yang sama |

  - Hanya `int` dan `float`. `i32`, `f32` dan angka lain adalah error,
    seperti di `@deriving(Sql)`.
  - Kolom yang tidak opsional ditulis `not null`, juga primary key,
    karena SQLite membolehkan NULL di primary key yang bukan `integer`.
  - Kolom yang mereferensikan kolom `uuid` juga bertipe `uuid`.
  - `bool` di SQLite tanpa check, seperti D102.
  - Tabel `STRICT` di SQLite (butuh 3.37) tidak dipakai. Opsi: memakainya,
    supaya SQLite menolak nilai bertipe lain.
  - DDL kedua dialek sudah dicoba di SQLite 3.51 dan Postgres 17.
- **6. Tipe insert.**
  - Sebuah field opsional di tipe insert kalau field itu nullable (`?`
    atau `option`), punya `@uuid`, atau punya `@default`. Field
    `option<T>` ditulis `x?: T`.
  - Tipe insert tidak pernah ditebak dari nama field sebuah literal
    record. Literal hanya menjadi tipe insert kalau tipenya sudah
    diketahui, misalnya dari anotasi atau parameter `Query.insert`.
    Tanpa aturan ini, literal `user` yang lengkap menjadi ambigu.
  - **Pertanyaan:** belum ada auto-increment. `@primary id: int` wajib
    diisi saat insert, karena spec tidak punya atributnya. Opsi:
    - atribut baru, misalnya `@Query.Table.identity`;
    - `int` primary tanpa `@default` diisi database (`generated always
      as identity`, `integer primary key` di SQLite);
    - tetap seperti sekarang.
- **7. Atribut.**
  - `@primary`: satu per tabel (primary key gabungan belum ada), dan
    tidak di field opsional.
  - `@uuid`: hanya di `string`, dan tidak bersama `@default`.
  - `@maxLength(n)`: hanya di `string`, dengan n dari 1 sampai 10485760
    (batas `varchar` Postgres). Default yang lebih panjang dari n adalah
    error.
  - `@default(v)`: literal bertipe field, atau konstruktor varian field
    itu. Tidak di field opsional, dan tidak untuk `bytes`, `Date.t` atau
    UUID.
  - **Pertanyaan:** `@default` untuk `Date.t` ("sekarang", `now()`)
    sering dipakai, tetapi spec tidak punya bentuk untuknya.
  - Atribut yang sama dua kali di satu field adalah error. Begitu juga
    `@column("")`, dan dua field dengan kolom yang sama.
  - `@default` milik `Json` dan `Query.Table`, dan `@column` milik `Sql`
    dan `Query.Table`. Tipe dengan kedua derive menulis bentuk lengkap
    (D178 poin 2).
- **8. `@references(t)`.**
  - Argumennya nama tipe, yang di-resolve seperti tipe (go-to-definition
    ikut jalan).
  - Tipe itu harus punya `@deriving(Query.Table)`, tepat satu `@primary`,
    dan key bertipe sama dengan field-nya.
  - Tipe itu harus dideklarasikan di atas, atau di file lain yang
    dipakai, karena resolver belum mengenal tipe sebelum deklarasinya.
    Referensi ke tabelnya sendiri boleh. Akibatnya tidak ada referensi
    melingkar antartabel, dan urutan `create table` di T183 sederhana.
  - Tipe yang tidak ada: "cannot find type". Bukan tabel: "is not a
    table". Tanpa primary key, atau tipe key berbeda: error di argumen
    atau di field.
  - **Pertanyaan:** `~onDelete` disebut di D102, tetapi tidak di spec,
    dan parser belum bisa membaca argumen berlabel di atribut. Tidak
    dibuat di T179. Opsi: argumen berlabel di dekorator, atau atribut
    sendiri (`@onDelete(Cascade)`).
- **9. Lapisan refleksi** (D150 poin 5) diperluas:
  - jenis argumen `ArgKind::Literal` dan `ArgKind::Type`, dengan
    `Value::Float`, `Value::Name` dan `Value::Type(TypeRef)`. `Target`
    adalah tipe itu sendiri, bentuk tipe lain dengan derive yang sama
    (satu tingkat), atau tipe tanpa derive itu;
  - bentuk tipe `TypeShape::Date`, `Variant` (varian dengan data),
    `Record` dan `Unknown` (tipe yang sudah dilaporkan salah, tanpa
    laporan baru);
  - `AttrSchema::example` untuk pesan;
  - `Derived::types` dan `Derived::table`.

  `hex-types/src/query/` adalah modul sendiri (D137):
  - `query/table.rs` berisi derive dan deskripsi tabel tanpa dialek;
  - `query/dialect.rs` berisi trait `Dialect`: kutipan nama, tipe kolom,
    isi otomatis, check, literal dan `returning`. DDL ditulis sekali di
    `create_table`. Dialek tiruan di test membuktikan bahwa dialek baru
    hanya mengisi trait itu.

  Checker dan codegen tidak tahu SQL. Checker mencatat tabel di
  `Checked::tables`, tipe baru di `derived_types`, dan nilai baru di
  `derived_values`.
- **Usulan:** semua seperti di atas, seperti yang dikerjakan di T179. Yang
  perlu jawaban Damaera ada di poin 4 (tabel `type t`, snake case untuk
  nama tabel), 6 (auto-increment), 7 (`@default` untuk `Date.t`) dan 8
  (`~onDelete`).
- **Status:** diputuskan (Damaera, 2026-11-25): usulan disetujui, dengan
  jawaban untuk empat pertanyaannya: `type t` tanpa `@name` adalah error
  yang menyarankan `@name` (nama tabel adalah kontrak dengan database,
  jadi tidak diturunkan dari nama file); auto-increment ditulis
  `@autoIncrement` pada `@primary` bertipe `int`; nilai bawaan "sekarang"
  untuk `Date.t` ditulis `@defaultNow`; dan `@onDelete(Cascade | SetNull |
  Restrict)` menjadi atribut sendiri di samping `@references`. Keempatnya
  dikerjakan di T239, sebelum T182.

## [2026-11-25] D180. Rincian penerjemahan lambda `Query` (T180)
- **Konteks:** T180 menerjemahkan lambda `Query.*` ke SQL (D102), dalam
  dua langkah D140 rincian 5, sebagai kemampuan tingkat 4 lapisan
  refleksi (D150 poin 4) dan di modul `hex-types/src/query` (D137).
  Percobaan awal plan lolos: satu `Query.filter` lewat `Postgres.t`,
  `Sqlite.t` dan fungsi generik `Sql.t<'d>` memberi teks per dialek,
  juga dari cache compile (D69). Rincian di bawah tidak disebut spec,
  plan atau D102, dan T180 mengerjakannya seperti ini.
- **1. Tingkat 4** (`reflect/lambda.rs`, `Capability::ReadLambdas`):
  sebuah `Reader` menyebut modul dan fungsinya (`Query`: `filter`,
  `sortBy`, `take`, `skip`, `map`, `count`, `exists`, `find`). Sesudah
  cek tipe, checker memberi setiap panggilan terluar sebagai pohon
  polos (`Node`: parameter lambda, field, literal, operator, panggilan
  dengan nama dan tanda stdlib, record menurut urutan deklarasi, nilai
  turunan seperti `users`, dan `Outer`), tanpa AST, `DefId` atau span.
  Laporan ditulis di `NodeId`, lalu checker mencari span-nya.
- **2. Bentuk saat jalan.** `query<'a>` adalah `{queryNumber, queryArgs}`:
  nomor query di `Checked::queries` dan nilai parameternya
  (`Sql.value`). `Query.sqlOf(db, nomor, first)` menjadi satu fungsi per
  dialek, dipilih dari tipe `db` sesudah monomorphization. Isinya
  (pencarian biner atas nomor, lalu konstanta string) ditulis sesudah
  semua fungsi diturunkan. Lambda tidak pernah diturunkan.
  - Tabel juga query: `type table<'a> = query<'a>`, dan nilai tabel
    adalah query semua barisnya. Karena itu tipenya tampil sebagai
    `Query.query<user>`, dan operasi trait ditulis `table: () =>
    query<self>` (D179 poin 2 menulis `table<self>`). Nilai `{name,
    columns}` dari T179 hilang.
  - Nama field `queryNumber` dan `queryArgs` dipilih karena record
    literal mencari tipenya lewat nama field, juga field tipe `opaque`
    di modul lain. Dengan nama `id`, literal `{id: ..., older: ...}`
    di program dikira `query`.
- **3. Dialek yang ditulis.** Setiap query ditulis untuk setiap dialek
  yang dipakai program untuk menjalankan query, bukan hanya dialek yang
  benar-benar menjalankan query itu. Melacak query mana yang sampai ke
  database mana butuh analisis aliran data. Akibatnya, ekspresi yang
  tidak bisa ditulis untuk SQLite menjadi error di program yang juga
  menjalankan query lain di SQLite, walaupun query itu sendiri hanya
  untuk Postgres. Sekarang belum ada ekspresi seperti itu: semua yang
  diterjemahkan bisa ditulis untuk kedua dialek. Error yang hanya untuk
  satu dialek dibuktikan dengan dialek tiruan di test.
- **4. Rangkaian.** Yang dibaca adalah rangkaian yang ditulis dari
  tabelnya dalam satu ekspresi, termasuk di fungsi yang mengembalikannya.
  Query dari nilai (variabel, parameter, hasil fungsi) yang diteruskan
  lagi adalah error yang menyebut T181. `Query.find`, dan `Query.*` di
  dalam lambda, juga menunggu T181. `count` dan `exists` harus terakhir.
  - `filter` atau `sortBy` sesudah `take` atau `skip` membungkus select
    sebelumnya sebagai subquery. Subquery itu mengeluarkan kunci urutnya
    sebagai kolom, supaya select luar tetap terurut sama.
  - `map` disubstitusikan ke lambda sesudahnya, jadi `filter` sesudah
    `map` membaca ekspresi yang ditulis `map`.
  - Beberapa `sortBy`: yang terakhir mengurut lebih dulu, seperti
    `Array.toSorted` yang stabil dan dipanggil berurutan.
  - `take` dan `skip` dengan angka negatif berarti 0. Literal dihitung
    saat compile; parameter lewat `greatest`/`max`. SQLite menulis
    `limit -1 offset n`.
- **5. Parameter.** Setiap bagian lambda yang tidak menyebut parameter
  lambda dan bukan literal (`userId`, `who.id`, `3 * 4`, `Some(n)`)
  dihitung program sekali, di tempat query dibuat, lalu dikirim sebagai
  parameter. Jadi bukan hanya variabel. Literal, termasuk angka negatif
  dan `Some(literal)`, ditulis di SQL. Postgres menulis tipe setiap
  parameter (`$1::bigint`), karena tidak bisa menebaknya di `$1 is
  null`. String yang dibandingkan dengan kolom UUID menjadi `::uuid`.
- **6. Urutan dan perbandingan `option`.** Di Hex, `compare(None,
  Some(1)) == -1`, jadi `None` terurut paling awal. D102 dan plan
  menulis "`None` paling akhir (`nulls last`), seperti urutan Hex", dan
  ini bertentangan. T180 mengikuti urutan Hex, karena prinsipnya
  "semantik Hex dijaga" dan test membandingkan dengan `Array.toSorted`:
  `asc nulls first` dan `desc nulls last`. `<`, `<=`, `>` dan `>=` pada
  `option` juga menganggap `None` paling kecil, dan hasilnya tidak
  pernah NULL, supaya `!` memberi hasil yang sama dengan Hex. `==` pada
  `option` ditulis `is not distinct from` (SQLite `is`).
- **7. Varian dan string.** Varian tanpa data dibandingkan dan diurut
  menurut urutan konstruktornya (`case ... when 'Mid' then 1 end`),
  bukan menurut teks namanya.
  - String diurut per byte (`collate "C"` di Postgres).
  - Untuk `startsWith`, `endsWith` dan `includes`, Postgres memakai
    `like ... escape '\'` kalau polanya literal, supaya index terpakai.
    Kalau polanya parameter, Postgres memakai `starts_with`, `right` dan
    `strpos`.
  - SQLite memakai `substr` dan `instr`, karena `like` di SQLite tidak
    membedakan huruf besar dan kecil ASCII.
  - Kolom UUID diubah ke teks dulu di Postgres.
- **8. Aritmetika:** `+`, `-`, `*`, `/` dan `%` untuk `int`; `+`, `-`, `*`
  dan `/` untuk `float`. `%` untuk float adalah error di semua dialek.
  Pembagian dengan nol dan overflow membuat Hex panic. Di Postgres
  hasilnya error database, dan di SQLite NULL atau `real`. Ini dicatat,
  tidak dicegah.
- **9. Eksekusi minimal.** `Query.all` dan `Query.first` dibuat di T180
  (di atas `Sql.execute`), karena test perlu menjalankan query. Baris
  dibaca menurut posisi: kolom query adalah daun tipe baris, berurutan.
  `Query.first` memakai `limit 1`, atau membungkus query yang sudah
  punya `limit`. `Query` pada database tanpa dialek adalah error build
  di pemanggilannya. Yang lain (`run`, `insert`, `update`, `delete`,
  `returning`, transaksi) tetap di T182. Parameter dan kolom `Date.t`
  menjadi error "comes with T182".
- **Pertanyaan:**
  - **(a) Urutan `None`** (poin 6): ikuti Hex (`None` paling awal,
    dikerjakan), atau `nulls last` seperti D102? Kalau `nulls last`,
    `Query` berbeda dari `Array.toSorted(compare)`.
  - **(b) `Asc` dan `Desc`** ada di `type direction = Asc | Desc` di
    `Query`. Hex tidak mencari konstruktor menurut tipe yang diharapkan,
    jadi contoh stdlib §6 (`Query.sortBy(o => o.createdAt, Desc)`) tidak
    lolos cek. Program menulis `Query.Desc`. Opsi:
    - (i) contoh di spec ditulis `Query.Desc` (usulan);
    - (ii) konstruktor di argumen dicari menurut tipe parameternya, yang
      merupakan perubahan bahasa;
    - (iii) `direction` dipindah ke `lib/core`.
  - **(c) `first`** disebut dua kali di stdlib §6, sebagai pembuat query
    dan sebagai yang menjalankan query. T180 membuatnya hanya sebagai
    yang menjalankan: `(Sql.t<'d>, query<'a>) => result<option<'a>,
    Sql.sqlError>`. `count` dan `exists` dibuat sebagai pembuat query
    (`query<int>` dan `query<bool>`, satu baris), seperti tertulis.
    Akibatnya, menghitung baris ditulis `db->Query.first(q->Query.count)`,
    yang memberi `option<int>` (selalu `Some`). Opsi: biarkan; atau
    `count` dan `exists` menjadi yang menjalankan query (`(db, q) =>
    result<int, _>`), yang mengubah kalimat spec.
  - **(d) `String.toLowerCase`** menjadi `lower`. Di Postgres dengan
    `collate "C"` dan di SQLite, `lower` hanya mengubah huruf ASCII,
    sedangkan Hex mengubah semua huruf Unicode. Opsi: dicatat di spec,
    atau error.
- **Usulan:** semua seperti di atas, seperti yang dikerjakan di T180;
  (a) urutan Hex, (b) (i), (c) biarkan sampai T182, (d) dicatat di spec.
- **Status:** diputuskan (Damaera, 2026-11-25): usulan disetujui: (a)
  urutan Hex, `None` paling awal; (b) contoh spec ditulis `Query.Desc`;
  (c) `count` dan `exists` tetap pembuat query sampai T182; (d) beda
  `lower` untuk huruf bukan ASCII dicatat di stdlib §6.

## [2026-11-25] D181. Rincian atribut `Query.Table` dari D179 (T239)
- **Konteks:** D179 memutuskan empat hal untuk T239: `@name` wajib untuk
  `type t`, `@autoIncrement`, `@defaultNow` dan `@onDelete(Cascade |
  SetNull | Restrict)`. Rincian di bawah tidak disebut D179, dan T239
  mengerjakannya seperti ini.
- **1. `type t` tanpa `@name`** adalah error di nama tipe. Bantuannya
  menyarankan `@name("...")` dengan nama modul terdalam dalam snake
  case, tanpa bentuk jamak: `orderLines.hex` memberi `order_lines`, dan
  `module Post` di dalam file memberi `post`. Di file utama tidak ada
  nama modul, jadi bantuannya menulis `@name("...")`. Tipe lain tetap
  bernama seperti tipenya dalam snake case.
  - Nama yang tidak ada atau salah tidak menghentikan derive. Nilai
    tabel dan tipe insert tetap dibuat dengan nama tipe, jadi
    pemakaiannya tidak menambah error lain.
- **2. `@autoIncrement`.**
  - Hanya di field `int` yang juga `@primary`, dan tidak bersama
    `@default`. Field itu opsional di tipe insert.
  - Postgres menulis `bigint not null primary key generated always as
    identity`.
  - SQLite menulis `integer not null primary key`. Ini DDL yang sama
    dengan `@primary id: int` tanpa `@autoIncrement`, karena kolom
    `integer primary key` adalah id baris, yang selalu diisi SQLite
    kalau baris tidak memberinya (juga dengan `not null`, dan dengan
    NULL eksplisit; dicoba di SQLite 3.51). Kata kunci `autoincrement`
    tidak dipakai. Akibatnya SQLite bisa memakai lagi id terbesar
    sesudah barisnya dihapus, sedangkan Postgres tidak pernah. Opsi:
    menulis `autoincrement`, yang butuh tabel `sqlite_sequence` dan
    sedikit lebih lambat.
  - Di lapisan dialek, ini method `Dialect::identity` (klausa sesudah
    `primary key`, `None` kalau key `int` sudah diisi database).
- **3. `@defaultNow`.**
  - Hanya di field `Date.t` yang wajib, dan tidak bersama `@default`.
    Field opsional dengan `@defaultNow` adalah error seperti `@default`
    (D179 poin 7), karena tidak jelas apakah yang dikosongkan berarti
    NULL atau sekarang. `@default(...)` di `Date.t` sekarang menyarankan
    `@defaultNow`.
  - Postgres menulis `default now()`, yaitu waktu awal transaksi: baris
    yang dimasukkan dalam satu transaksi mendapat waktu yang sama.
  - SQLite menulis `default (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))`,
    bukan `default CURRENT_TIMESTAMP` seperti di plan. `Date.t` disimpan
    sebagai teks ISO 8601 UTC dengan milidetik, seperti
    `Date.toISOString` (D102, stdlib §6): `2026-11-25T10:00:00.000Z`.
    `CURRENT_TIMESTAMP` memberi `2026-11-25 10:00:00`, tanpa `T`, `Z`
    dan milidetik. Waktu itu terurut sebelum detik yang sama yang ditulis
    program (spasi lebih kecil dari `T`), dan `Query` membandingkan teks
    per byte.
- **4. `@onDelete`.**
  - Argumennya nama bergaya konstruktor (`Cascade`), yang dibaca derive
    dan tidak di-resolve. Tidak ada tipe untuknya di `Query`. Lapisan
    refleksi mendapat jenis argumen baru, `ArgKind::Constructor`
    (`Value::Name`). String (`"cascade"`) dan nama bertitik
    (`Query.Cascade`) adalah error di lapisan. Nama lain (`Delete`)
    adalah error di argumen yang menyebut ketiga pilihan.
  - `@onDelete` tanpa `@references` di field yang sama adalah error.
    `SetNull` di field wajib adalah error di argumennya.
  - Tanpa `@onDelete`, berlaku aturan database sendiri (`no action`).
  - Ditulis `on delete cascade`, `on delete set null` atau `on delete
    restrict` sesudah `references`. Bentuknya sama di kedua dialek, jadi
    ditulis sekali di `create_table`, bukan lewat trait.
  - SQLite hanya menjalankan foreign key dengan `pragma foreign_keys =
    on` di setiap koneksi. Runtime `hex/sqlite` belum menyalakannya,
    jadi `@references` dan `@onDelete` belum berlaku di SQLite. Opsi:
    `Sqlite.connect` menyalakannya di T182.
- **5. Lapisan refleksi dan deskripsi tabel.**
  - `Shape::module`: nama modul terdalam tipe itu (kosong di file
    utama), untuk bantuan poin 1.
  - `Column::generated` menjadi `Option<Generated>` (`Uuid`, `Identity`,
    `Now`). `Reference::on_delete` berisi `Option<OnDelete>`.
  - Atribut baru masuk skema `Query.Table` dalam bentuk pendek dan
    lengkap (`@Query.Table.autoIncrement`, D177 dan D178).
- **6. Dicoba** di SQLite 3.51 dan Postgres 17.12, dengan DDL dari
  snapshot: id bernomor, waktu sekarang, `set null`, `cascade`, dan
  `restrict` yang menolak delete.
- **Pertanyaan:**
  - **(a) Id yang diberi saat insert.** `generated always` menolak id
    yang diberi: Postgres 17 menulis "cannot insert a non-DEFAULT value
    into column". Tetapi tipe insert membolehkan `id` (opsional, seperti
    plan), dan SQLite menerimanya. Opsi:
    - (i) T182 menulis `overriding system value` kalau id diberi. Urutan
      identity di Postgres tidak maju, jadi insert berikutnya tanpa id
      bisa bentrok;
    - (ii) `generated by default as identity`, dengan masalah urutan yang
      sama;
    - (iii) field `@autoIncrement` tidak ada di tipe insert, jadi id
      tidak pernah diberi, sesuai arti `always`.
  - **(b) `@defaultNow` di SQLite:** `strftime` dengan format
    `Date.toISOString` (dikerjakan, poin 3), atau `CURRENT_TIMESTAMP`
    seperti di plan, yang membuat T182 membaca dua format?
  - **(c) `autoincrement` di SQLite** (poin 2): biarkan, atau tulis
    supaya id tidak dipakai lagi, seperti Postgres?
  - **(d) `pragma foreign_keys`** (poin 4): dinyalakan oleh
    `Sqlite.connect` di T182?
- **Usulan:** semua seperti di atas, seperti yang dikerjakan di T239;
  (a) (iii), dikerjakan di T182 bersama insert; (b) `strftime`; (c)
  biarkan, dan dicatat di stdlib §6; (d) ya, di T182.
- **Status:** diputuskan (Damaera, 2026-11-25): usulan disetujui: (a)
  (iii), field `@autoIncrement` tidak ada di tipe insert, dikerjakan di
  T182; (b) `strftime` dalam format `Date.toISOString`; (c) tanpa
  `autoincrement`, dicatat di stdlib §6; (d) `Sqlite.connect`
  menyalakan `pragma foreign_keys = on` di T182. Stdlib §6 dan reference
  §8 sudah ditulis begitu.

## [2026-11-25] D182. Rincian penulisan dan eksekusi `Query` (T182)
- **Konteks:** T182 membuat `insert`, `update` dan `delete`, dan
  menjalankan query dengan `Query.all`, `first` dan `run` di atas
  `Sql.execute` (D95, D102, D140 rincian 5), juga di dalam
  `Sql.transaction`. Dari D181 dikerjakan juga: field `@autoIncrement`
  tidak ada di tipe insert, dan `Sqlite.connect` menyalakan `pragma
  foreign_keys = on`. Stdlib §6 menyebut ketiga pembuat query dan ketiga
  yang menjalankan, tetapi tidak tipe dan bentuknya. Rincian di bawah
  tidak disebut spec, D102 atau D180, dan T182 mengerjakannya seperti
  ini.
- **1. Tipe.**
  - `insert: (table<'a>, 'r) => query<'a>`. Parameter tidak bisa menyebut
    "tipe insert dari `'a`", jadi checker memberi argumen kedua tipe
    insert tabelnya (`userInsert`) sebagai petunjuk dan mengeceknya.
    Dengan begitu `Query.insert(users, {email})` adalah literal tipe
    insert, sesuai D179 poin 6, dan baris bertipe lain adalah error tipe
    biasa. Di M7, tipe insert bisa menjadi associated type (D179 poin
    3).
  - `update: (query<'a>, 'a => 'a) => query<'a>` dan `delete: query<'a>
    => query<'a>`.
  - Ketiganya pembuat query, seperti tertulis di spec. Ketiganya harus
    terakhir di rangkaian; yang menyambungnya adalah error yang menyuruh
    menjalankannya lebih dulu. `update` dan `delete` hanya boleh sesudah
    `Query.filter` pada tabel. `sortBy`, `take`, `skip` atau `map`
    sebelumnya adalah error, karena SQLite dan Postgres tidak punya
    `delete ... limit` yang sama.
- **2. Baris yang di-insert** adalah satu nilai, yang dihitung program
  sekali di tempat query dibuat. Setiap field tipe insert menjadi satu
  parameter. Lapisan refleksi mendapat `Taken`: parameter adalah nilai
  sebuah node `Outer`, atau field-nya menurut path (`row.email`).
  - Kolom yang diisi database (`@uuid`, `@default`, `@defaultNow`)
    ditulis `coalesce($n, <default>)`, jadi `None` berarti default-nya,
    dan satu teks SQL cukup untuk semua baris. Opsi lain: satu teks per
    kombinasi field yang diberi, atau kata kunci `default`, yang tidak
    bisa dipakai di dalam ekspresi.
  - Kolom `@autoIncrement` tidak ditulis sama sekali (D181 (a)).
- **3. Lambda `update`** dibaca seperti lambda `filter`, dengan tambahan:
  - `{...u, name: "Bo"}`: field yang tidak ditulis diambil dari record
    sesudah `...`. Kalau record itu nilai dari luar, field-nya menjadi
    parameter dengan path;
  - `_ => row` mengganti semua kolom dengan field `row`;
  - field opsional yang diberi `option` (`seenAt: ?None`).
  
  Kolom yang nilainya kolom itu sendiri tidak ditulis di `set`. Update
  yang tidak mengubah kolom apa pun adalah error. Mengubah kolom
  `@autoIncrement` juga error, karena Postgres menolaknya (`generated
  always`); bantuannya menyarankan `r => {...row, id: r.id}`.
- **4. `returning`.** Setiap tulisan memberi kembali baris yang ditulis,
  sebagai baris tabelnya. Jadi `Query.all` memberi semua baris itu, dan
  `Query.first` memberi baris pertama (insert: `Some(baris)`).
  - `Query.sqlOf(db, nomor, mode)` sekarang punya tiga teks: untuk `all`
    (0), `first` (1) dan `run` (2). Untuk select, `run` sama dengan
    `all`; untuk tulisan, `run` tanpa `returning`.
- **5. `Query.run(db, q): result<int, Sql.sqlError>`** memberi banyaknya
  baris yang ditulis query (`rowsAffected`), dan 0 untuk query yang
  hanya membaca. Kedua driver memang memberi 0 untuk select. Baris tidak
  diberi kembali.
- **6. `count` dan `exists` (D180 (c)).** Spec menyebutnya pembuat query,
  jadi tetap begitu, dan dijalankan dengan `Query.first`:
  `db->Query.first(q->Query.count)` memberi `Some(n)`. Stdlib §6 sekarang
  menulisnya.
- **7. `Date.t`.**
  - Sebagai parameter: teks ISO 8601 UTC dengan milidetik
    (`Date.toISOString`), sama dengan yang disimpan SQLite (D102).
    Postgres membacanya sebagai `$n::timestamptz`.
  - Saat dibaca: Postgres menulis kolom `Date.t` di select terluar dan
    di `returning` sebagai `floor(extract(epoch from kolom) *
    1000)::bigint`, yaitu milidetik sejak 1970. Hasilnya tidak bergantung
    pada `TimeZone` dan `DateStyle` sesi, dan mikrodetik dari `now()`
    dibulatkan ke bawah seperti `Date.t`. SQLite memberi teksnya, dibaca
    dengan `Date.fromString`. Keduanya lewat `Query.dateAt` dan
    `Query.ofDate`, dan antarmuka dialek mendapat `read_date`.
  - Error "comes with T182" untuk parameter dan kolom `Date.t` hilang.
- **8. Foreign key di SQLite.** `pragma foreign_keys = on` dijalankan di
  setiap koneksi yang dibuka runtime, di samping `busy_timeout`.
- **9. Database tanpa dialek.** `Query.run` juga error di pemanggilannya,
  seperti `all` dan `first` (D180 poin 9). Di fungsi generik, error
  menunjuk pemanggilan di fungsi itu, sekali, untuk instance dengan
  database tanpa dialek.
- **Pertanyaan:**
  - **(a) Satu baris pasti.** `Query.first` atas `count`, `exists` dan
    `insert` selalu `Some`, jadi program menulis `switch` atau `let ...
    else` yang cabang `None`-nya tidak pernah jalan. Opsi:
    - (i) biarkan (dikerjakan);
    - (ii) tambah `Query.one(db, q): result<'a, Sql.sqlError>` untuk query
      yang memberi tepat satu baris, dengan `Decode` kalau tidak ada; ini
      menambah nama di luar spec;
    - (iii) `count` dan `exists` menjadi yang menjalankan query, dan
      kalimat spec diubah.
  - **(b) `update` dan `delete` sesudah `take` atau `sortBy`** (misalnya
    menghapus 100 baris tertua) bisa ditulis `where <key> in (select
    ...)`. Opsi: sesudah T181, atau tidak.
- **Usulan:** semua seperti di atas, seperti yang dikerjakan di T182; (a)
  (i) sampai ada program yang membutuhkan (ii); (b) sesudah T181.
- **Status:** diputuskan (Damaera, 2026-11-25): usulan disetujui: (a)
  (i), `count`, `exists` dan `insert` tetap dijalankan dengan
  `Query.first`, dan `Query.one` ditinjau lagi kalau ada program yang
  membutuhkannya; (b) `update` dan `delete` sesudah `sortBy` atau `take`
  menjadi T240, sesudah T181.

## [2026-11-25] D183. Rincian join dan query dinamis `Query` (T181)
- **Konteks:** T181 membuat `Query.find` di dalam `map` menjadi join, dan
  query yang disusun bersyarat dirakit saat jalan dari potongan yang sudah
  dikompilasi (D102, plan). Rincian di bawah tidak disebut spec, D102 atau
  D180, dan T181 mengerjakannya seperti ini.
- **1. Tipe `find`:** `(table<'a>, 'a => bool) => option<'a>`, selalu
  `option`, seperti contoh stdlib §6 (`user: option<user>`).
  - D102 menulis bahwa referensi yang wajib memberi `inner join` dan
    bertipe `'a`. Contoh spec memberi `option<user>` untuk `userId` yang
    wajib, dengan SQL `left join`.
  - T181 mengikuti spec untuk tipenya, dan plan untuk SQL-nya: `inner
    join` kalau kolom baris `map` wajib dan `@references` ke key yang
    dibandingkan, selain itu `left join`. Untuk referensi wajib hasilnya
    sama, karena database menjamin barisnya ada, jadi selalu `Some`.
  - SQL contoh di stdlib §6 diubah menjadi `inner join`.
- **2. Kondisi.** Lambda `find` harus satu `==` antara satu kolom tabel
  itu dan nilai yang tidak menyebut tabel itu: kolom baris `map`, nilai
  dari luar, atau literal.
  - Kolomnya primary key atau `@unique`, jadi paling banyak satu baris
    cocok. Kolom lain adalah error di lambda, yang menyarankan key, atau
    query lain dengan `Query.filter`.
  - Kolom `@unique` yang opsional juga error: banyak baris boleh NULL, dan
    Hex menganggap `None == None`, jadi `=` biasa akan berbeda dari Hex.
  - `&&` dengan kondisi lain adalah error. Kondisi tambahan di join tidak
    ada di v1.
  - Referensi opsional ditulis `Some(c.id) == o.couponId`, karena
    tipenya. Di `on` ditulis `=` biasa, jadi `None` tidak cocok dengan baris
    mana pun, sama dengan Hex (`Some(x) != None`).
- **3. Di mana `find` boleh.** Hanya di lambda `map`, sebagai nilai
  sebuah field, isi tuple, atau seluruh baris. Di `filter`, di `sortBy`,
  sebagai awal rangkaian, atau pada query yang bukan tabel, ia error.
  - Baris yang ditemukan dipakai utuh. Membaca field-nya, membandingkannya
    (`r.user != None`) atau mengurut menurutnya di lambda sesudahnya adalah
    error ("may be missing"): field itu dibaca sesudah `Query.all`. `map`
    sesudahnya boleh meneruskannya utuh.
- **4. SQL.**
  - Setiap `find` menambah join ke select `map` itu, dengan alias `j1`,
    `j2` dan seterusnya. Dengan join, setiap kolom ditulis dengan nama
    tabelnya (`"orders"."user_id"`), juga di self-join. Select tanpa join
    ditulis seperti T180, jadi snapshot T180 dan T182 tidak berubah.
  - Baris yang ditemukan dibaca menurut posisi. Kolom pertamanya adalah
    key-nya (NULL berarti `None`), lalu kolom-kolom barisnya. Jadi key
    ditulis dua kali.
  - `filter` sesudah `take` membungkus select beserta join-nya sebagai
    subquery, seperti di T180.
- **5. Query dari nilai.** Rangkaian boleh dimulai dari query yang
  dihitung program: variabel, parameter, `let mut q` yang diubah di `if`
  dan `switch`, atau ekspresi seperti `(if c { users } else {
  users->Query.filter(...) })->Query.take(3)`, yang rangkaian di dalamnya
  dibaca sendiri-sendiri.
  - Lapisan refleksi memberi node `Built` dengan layout tipe barisnya
    (`Layout`: record dan tuple dibuka sampai daunnya), dan reader
    menyebutnya di `Read::source`.
  - Query itu menjadi subquery `(...) as "q1"`. Kolomnya dinamai path daun
    barisnya: `total`, `user.email`, dan `user?` untuk ada tidaknya baris
    `find`. Kolom tambahan `"#order"` berisi `row_number() over (order by
    ...)` menurut urutannya, atau 0 kalau tidak terurut. Select luar
    mengurut menurut kuncinya sendiri, lalu `"#order"`, jadi urutan dalam
    tetap berlaku, seperti `Array.toSorted` yang stabil.
  - Kolom UUID ditulis sebagai teks di subquery itu, karena bagi program
    tipenya `string`. Join dari kolom itu ke key UUID ditulis dengan
    `::uuid` di Postgres.
- **6. Bentuk saat jalan dan perakitan.**
  - `query<'a>` mendapat field ketiga, `queryInner: array<frame>`: nomor
    dan parameter query yang menjadi dasarnya, dari yang terdekat. Query
    yang ditulis dari tabelnya memiliki `queryInner` kosong dan tetap
    memakai satu teks konstanta, seperti sebelumnya.
  - Setiap query mendapat teks keempat (`Query.sqlOf` mode 3), sebagai
    select di dalam query lain. Di teks itu, nomor parameter ditulis
    sebagai lubang `\u{2}n\u{3}`. Query dari nilai punya lubang `\u{1}`
    untuk teks query di dalamnya. Teks mode 3 hanya ditulis kalau program
    punya query dari nilai.
  - `Query.textOf` (ditulis dalam Hex) merakitnya saat jalan. `\u{1}`
    diganti dengan teks query di dalamnya, dan nomor setiap lubang dengan
    nomor sesudah parameter query di luarnya. Parameter disambung menurut
    urutan yang sama. Tidak ada SQL yang dibuat dari string program:
    literal string yang memuat `\u{1}` sampai `\u{3}` menjadi parameter.
  - Query yang menulis baris tidak punya teks mode 3. Query yang dibangun
    di atasnya memberi `Error(Sql.Decode(...))` saat dijalankan, karena
    tipenya sama. `update` dan `delete` atas query dari nilai adalah error
    build.
- **7. Untuk T240.** T240 menulis `where <primary key> in (select ...
  order by ... limit ...)`. Ia bisa memakai subquery yang sudah ada
  (`From::Select`, `From::Value`), select di dalam dengan kolom bernama
  path (`Writer::inner`), dan join. T240 cukup menambah satu ekspresi `in
  (select ...)` di pohon query dan menulisnya lewat writer yang sama.
- **8. Tanpa N+1.** Satu `Query.all` adalah satu statement, berapa pun
  join dan langkah dinamisnya. Test menghitung statement lewat database
  yang membungkus `execute`.
- **Pertanyaan:**
  - **(a) Tipe `find` untuk referensi wajib:** `option<'a>` seperti contoh
    spec (dikerjakan), atau `'a` seperti D102? Dengan `'a`, checker
    memberi tipe hasil menurut isi lambdanya, dan contoh spec menjadi
    `user: user`.
  - **(b) `find` dengan kolom `@unique` opsional:** error (dikerjakan), atau
    `=` biasa yang tidak pernah cocok dengan `None`, yang berbeda dari Hex?
- **Usulan:** semua seperti di atas, seperti yang dikerjakan di T181; (a)
  `option<'a>` sesuai spec, dan bagian D102 tentang tipe `'a` dianggap
  digantikan; (b) error.
- **Status:** diputuskan (Damaera, 2026-11-26): usulan disetujui: (a)
  `find` memberi `option<'a>` juga untuk referensi wajib, seperti contoh
  spec, dan bagian D102 tentang tipe `'a` digantikan; (b) `find` dengan
  kolom `@unique` opsional tetap error.

## [2026-11-26] D184. Rincian `update` dan `delete` sesudah `sortBy`, `take` dan `skip` (T240)
- **Konteks:** D182 (b) membuat T240: `update` dan `delete` sesudah
  `sortBy` atau `take`, misalnya menghapus 100 baris tertua, ditulis
  `where <primary key> in (select ...)`. Plan dan D183 poin 7 menyebut
  bentuk SQL-nya. Rincian di bawah tidak disebut spec, D182 atau D183,
  dan T240 mengerjakannya seperti ini.
- **1. Yang boleh sebelum `update` dan `delete`:** `filter`, `sortBy`,
  `take` dan `skip` pada tabel, dalam urutan apa pun, juga `filter`
  sesudah `take` (subquery T180).
  - `map` tetap error (D182 poin 1): lambda `update` dan baris `returning`
    adalah baris tabel, bukan baris yang dibuat `map`.
  - Query dari nilai tetap error (D183 poin 6), juga kalau `take` atau
    `filter` ditulis sesudahnya: tabelnya tidak diketahui saat build.
  - Pesan error-nya sekarang "writes the rows of a table that a query
    chooses", dengan label `mapped` atau `a value`, dan bantuannya
    menyebut keempat fungsi itu.
- **2. SQL.** Kalau rangkaian punya `take` atau `skip` di mana pun, setiap
  bagiannya masuk ke subquery: `update "t" set ... where "id" in (select
  "id" from "t" where ... order by ... limit ... offset ...)`, dan `delete`
  sama. Subquery ditulis oleh writer yang sama dengan select biasa, jadi
  urutan Hex tetap: `None` dulu (`nulls first`, atau `nulls last` untuk
  `Desc`) dan string menurut byte (`collate "C"` di Postgres). Key
  `@uuid` di Postgres tetap `uuid` di kedua sisi.
  - Parameter subquery bernomor lebih dulu, lalu parameter `set`, seperti
    filter di T182.
  - Tanpa `take` dan `skip`, `sortBy` tidak memilih baris, jadi ia dibuang,
    dan tulisan sama dengan T182. Snapshot T182 tidak berubah.
- **3. Tabel tanpa primary key.** `update` atau `delete` sesudah `take` atau
  `skip` pada tabel tanpa `@primary` adalah error di rangkaian itu, yang
  menyarankan `@primary`, atau memilih baris dengan `Query.filter` saja.
  Dengan filter dan `sortBy` saja, tabel itu tetap boleh. Kolom `@unique`
  tidak dipakai sebagai ganti primary key (pertanyaan (b)).
- **4. `returning` dan `Query.run`** tidak berubah: tulisan memberi kembali
  baris tabelnya, dan `run` memberi banyak baris yang ditulis. Urutan
  baris yang diberi kembali adalah urutan database, bukan urutan
  `sortBy`: Postgres dan SQLite tidak menjanjikan urutan `returning`.
  Test e2e mengurutkannya sesudah `Query.all` (pertanyaan (a)).
- **5. Dua statement bersamaan.** Subquery dan tulisan adalah satu
  statement, tanpa `for update`, yang tidak ada di SQLite. Di Postgres,
  dua statement seperti itu yang berjalan bersamaan bisa memilih baris
  yang sama, dan yang kedua lalu menulis lebih sedikit baris. Ini sama
  dengan SQL yang ditulis tangan dalam bentuk yang sama.
- **Pertanyaan:**
  - **(a) Urutan baris yang diberi kembali** oleh tulisan sesudah
    `sortBy`: biarkan urutan database (dikerjakan) dan tulis di stdlib §6
    bahwa urutannya tidak tentu, atau urutkan seperti `sortBy`? Yang kedua
    butuh `with w as (update ... returning ...) select ... order by` di
    Postgres, dan SQLite tidak punya tulisan di dalam `with`.
  - **(b) Key yang dipakai untuk menemukan baris** `update` dan `delete`
    sesudah `take` atau `skip` (pertanyaan Damaera: bagaimana dengan unique
    atas beberapa kolom?). Hex sekarang tidak punya unique atau primary key
    atas beberapa kolom: `@unique` dan `@primary` hanya di satu field
    (`Place::Field` di `query/table.rs`), dan satu `@primary` per tabel
    (D179). Jadi T240 tidak punya key seperti itu untuk dipakai. Opsi:
    - (i) hanya `@primary`, seperti T240 sekarang; tabel tanpa itu error
      (dikerjakan);
    - (ii) kalau tidak ada primary key, terima juga satu kolom `@unique`
      yang tidak opsional, seperti `Query.find` (D183 poin 2);
    - (iii) key atas beberapa kolom menunggu atribut tingkat tabel seperti
      `@unique(["tenantId", "email"])`. Atribut itu tidak ada di spec, jadi
      butuh keputusannya sendiri, bersama index (D185). SQL-nya
      nanti `where ("a", "b") in (select "a", "b" ... limit ...)`, yang
      jalan di Postgres dan SQLite 3.15 ke atas. Semua kolomnya harus tidak
      opsional: NULL di dalam tuple tidak pernah cocok dengan `in`,
      sedangkan Hex menganggap `None == None` (alasan yang sama dengan D183
      (b)).
    
    Tidak diusulkan: `rowid` SQLite atau `ctid` Postgres sebagai ganti key.
    Keduanya berbeda per dialek, `ctid` berubah kalau baris diubah
    bersamaan, dan tabel `WITHOUT ROWID` tidak punya `rowid`.
- **Usulan:** semua seperti di atas, seperti yang dikerjakan di T240; (a)
  urutan database, dan kalimatnya ditambahkan ke stdlib §6; (b) (i) untuk
  T240, karena bantuannya cukup menyuruh menulis `@primary`; (iii)
  diputuskan di D185, dan T240 memakainya kalau unique atas beberapa kolom
  ada.
- **Status:** diputuskan (Damaera, 2026-11-26): (a) seperti usulan:
  urutan database, dan stdlib §6 menulis bahwa urutan baris yang diberi
  kembali tidak tentu. (b) bukan (i) saja: kalau tabel tidak punya
  `@primary`, `update` dan `delete` sesudah `take` atau `skip` memakai
  satu kolom `@unique` yang tidak opsional, seperti `Query.find` (D183
  poin 2), lalu unique atas beberapa kolom dari D185 yang semua kolomnya
  tidak opsional (`where ("a", "b") in (select ...)`). Urutannya:
  `@primary`, lalu `@unique` satu kolom, lalu unique gabungan; tabel
  tanpa ketiganya tetap error. Dikerjakan di T241.

## [2026-11-26] D185. Index dan unique gabungan di `Query.Table` (sebelum T183)
- **Konteks:** stdlib §6 menyebut atribut `@name`, `@primary`, `@uuid`,
  `@autoIncrement`, `@default`, `@defaultNow`, `@unique`, `@maxLength`,
  `@column`, `@references` dan `@onDelete`. Tidak ada atribut index, dan
  `query/table.rs` juga tidak punya.
  - Yang ada hanya index otomatis: Postgres dan SQLite membuat index
    untuk `primary key` dan `unique` sendiri.
  - Keduanya tidak membuat index untuk kolom foreign key. Jadi kolom
    `@references` (join `Query.find`, `@onDelete(Cascade)`) dibaca
    seluruhnya.
  - Padahal daftar test T183 memuat snapshot migration untuk "index",
    tanpa cara menulisnya di skema.
  - D184 pertanyaan (b) (iii): `update` dan `delete` sesudah `take` atau
    `skip` bisa memakai unique atas beberapa kolom, kalau ada.
- **Opsi:**
  - **(a)** `@index` pada satu field, ditulis `create index
    "<tabel>_<kolom>_idx" on "<tabel>" ("<kolom>")`;
  - **(b)** di tingkat tipe, `@index(["userId", "createdAt"])` atas
    beberapa kolom, dengan bentuk yang sama dengan `@unique(["tenantId",
    "email"])` atas beberapa kolom (pertanyaan unique gabungan dari D184
    (b) (iii) pindah ke sini);
  - **(c)** index untuk setiap kolom `@references` dibuat otomatis, atau
    hanya peringatan di `hex db generate`.
- **Usulan:** (a) dan (b) dalam satu keputusan sebelum T183, supaya test
  "index" di T183 punya sesuatu untuk diuji; (c) tanpa index otomatis, jadi
  program hanya mendapat index yang ditulisnya, paling banyak dengan
  peringatan.
- **Pertanyaan untuk Damaera:** (a), (b) dan (c) disetujui seperti usulan?
  Nama index `<tabel>_<kolom>_idx`, atau ditulis program?
- **Status:** diputuskan (Damaera, 2026-11-26): (a) dan (b) seperti
  usulan: `@index` di field, dan `@index([...])` serta `@unique([...])`
  di tipe, dengan nama field Hex; semua kolom unique gabungan harus tidak
  opsional. (c) tanpa index otomatis untuk `@references`; `hex db
  generate` (T183) memberi peringatan untuk kolom `@references` tanpa
  index. Nama index dibuat `<tabel>_<kolom>_idx` (kolom digabung dengan
  `_`), dan program boleh menulis namanya sendiri; bentuk argumen nama itu
  diusulkan di T241, karena atribut belum punya argumen bernama.
  Dikerjakan di T241, sebelum T183.

## [2026-11-26] D186. Referensi melingkar antartabel (sebelum T183)
- **Konteks:** D179 poin 8 mensyaratkan tipe di `@references(t)` sudah
  dideklarasikan di atas, atau di file lain yang dipakai, karena resolver
  belum mengenal tipe sebelum deklarasinya. Referensi ke tabelnya sendiri
  boleh (`@references(comment) parent?: int`). Akibatnya dua tabel yang
  saling mereferensi, misalnya `user.teamId` ke `team` dan `team.ownerId`
  ke `user`, tidak bisa ditulis, dan `create table` cukup diurutkan
  menurut deklarasi. Damaera menanyakannya (2026-11-26). Sekarang
  jalannya: satu arah saja sebagai `@references`, atau tabel ketiga yang
  mereferensi keduanya.
- **Yang dibutuhkan kalau didukung:**
  - resolver mengenal tipe tabel yang dideklarasikan di bawah dalam file
    yang sama (dan antarmodul, kalau modul boleh saling memakai);
  - DDL: Postgres membuat tabel lebih dulu, lalu menambahkan foreign key
    yang melingkar dengan `alter table ... add foreign key`. SQLite tidak
    punya perintah itu, tetapi tidak memeriksa tabel tujuan saat `create
    table`, jadi urutan biasa cukup;
  - migration (T183): urutan `create`/`drop` dan `alter` untuk lingkaran,
    dan `drop table` yang melepas foreign key lebih dulu;
  - satu sisi lingkaran harus opsional (atau `deferrable initially
    deferred` di Postgres), supaya baris pertama bisa di-insert.
- **Opsi:**
  - **(a)** tetap seperti D179: tidak ada lingkaran, dan error untuk tipe
    di bawah menyarankan arah satu saja atau tabel ketiga;
  - **(b)** lingkaran dalam satu file, dengan syarat satu sisi opsional;
    T183 menulis foreign key yang melingkar sesudah `create table`;
  - **(c)** seperti (b), juga antarfile.
- **Usulan:** belum ada; diputuskan sebelum T183, karena urutan DDL dan
  migration diatur di sana.
- **Status:** diputuskan (Damaera, 2026-11-26): (b). Dua tabel dalam satu
  file boleh saling mereferensi: `@references` melihat tipe tabel yang
  dideklarasikan di bawahnya dalam file yang sama, dan setiap lingkaran
  harus punya paling sedikit satu field opsional (error di lingkarannya
  kalau tidak). Antarfile tetap tidak. Postgres menambahkan foreign key
  yang melingkar dengan `alter table ... add foreign key` sesudah kedua
  `create table`; SQLite menulisnya di `create table` biasa. Migration
  membuang foreign key itu lebih dulu sebelum `drop table`. Dikerjakan
  di T183.

## [2026-11-26] D187. Rincian index dan key gabungan di `Query.Table` (T241)
- **Konteks:** D185 memutuskan `@index` di field, `@index([...])` dan
  `@unique([...])` di tipe dengan nama field Hex, nama index
  `<tabel>_<kolom>_idx` yang boleh ditulis program, dan tanpa index
  otomatis untuk `@references`. D184 (b) memutuskan key `update` dan
  `delete` sesudah `take` atau `skip`: `@primary`, lalu satu `@unique`
  yang tidak opsional, lalu unique gabungan. Rincian di bawah tidak
  disebut keduanya, dan T241 mengerjakannya seperti ini.
- **1. Bentuk nama: argumen posisi terakhir,** karena atribut belum punya
  argumen bernama: `@index("users_by_email")` di field, `@index(["userId",
  "createdAt"], "recent")` dan `@unique(["tenantId", "email"], "...")` di
  tipe. Tanpa argumen itu, namanya dibuat.
  - Lapisan refleksi mendapat `AttrSchema::optional` (berapa argumen
    terakhir yang boleh tidak ditulis), `ArgKind::Strings` (array literal
    string, `Value::Strings`) dan `At::Item` (span tiap elemen array, jadi
    error menunjuk nama field yang salah).
  - Satu nama atribut boleh ada di dua tempat dengan argumennya sendiri:
    `@unique` di field tanpa argumen, dan `@unique([...])` di tipe. Checker
    mencari skema menurut nama dan tempat. Bentuk lengkap
    (`@Query.Table.index`) dan pendek sama-sama sah (D177, D178).
- **2. Nama yang dibuat:** `<tabel>_<kolom>_idx` dan
  `<tabel>_<kolom>_<kolom>_idx`, dengan nama kolom (jadi `@column` ikut),
  dan `<tabel>_<kolom>_<kolom>_key` untuk `@unique([...])`, seperti nama
  yang Postgres beri sendiri untuk constraint unique.
  - Nama lebih dari 63 byte adalah error, karena Postgres memotongnya
    tanpa error (hanya NOTICE), sehingga dua nama bisa menjadi satu.
    Bantuannya menyarankan menulis nama sendiri. Nama kosong juga error.
  - Dua index atau unique gabungan bernama sama di satu tabel adalah error
    di yang kedua. Di Postgres keduanya berbagi nama, karena unique
    gabungan adalah index bernama itu.
  - Nama index unik per skema, bukan per tabel, di kedua database. Derive
    berjalan per tipe, jadi nama yang sama di dua tabel tidak terlihat di
    sini. T183 mengeceknya di skema.
- **3. DDL.**
  - `@index` menjadi `create index "<nama>" on "<tabel>" ("a", "b");`
    sesudah `create table`: index field menurut urutan field, lalu index
    tipe menurut urutan ditulis.
  - `@unique([...])` menjadi `constraint "<nama>" unique ("a", "b")` di
    akhir `create table`, seperti usulan Damaera. Namanya ditulis supaya
    T183 bisa membuangnya di Postgres. SQLite mengabaikan nama itu (index-
    nya `sqlite_autoindex_<tabel>_N`).
  - `dialect::create_table` memberi DDL tabel beserta index-nya, dan
    `dialect::create_index` publik untuk migration T183. Sintaksnya sama di
    kedua dialek, jadi trait `Dialect` tidak berubah.
  - Dicoba di SQLite 3.51 dan Postgres 17.12: semua DDL snapshot jalan,
    index-nya ada, dan baris kedua dengan key gabungan yang sama ditolak.
- **4. Aturan atribut.**
  - Bentuk tipe butuh dua field atau lebih. Satu field adalah error yang
    menyarankan atribut di field itu, dan daftar kosong juga error. Jadi
    setiap index punya satu cara ditulis.
  - Nama field yang tidak ada adalah error di elemen itu, dengan nama
    terdekat. Nama kolom (`"user_id"`) mendapat bantuan yang menyebut
    field-nya (`userId`). Field yang disebut dua kali adalah error di yang
    kedua.
  - Field opsional di `@unique([...])` adalah error (D185). Di
    `@index([...])` boleh.
  - `@index` di field `@primary` atau `@unique` adalah error ("is indexed
    already"), karena database sudah membuat index-nya. Index gabungan yang
    dimulai dari kolom seperti itu tetap boleh.
- **5. Key `update` dan `delete` sesudah `take` atau `skip`** (D184 (b)):
  `@primary`; kalau tidak ada, field `@unique` pertama yang tidak opsional
  menurut urutan field (yang opsional dilewati, D183 (b)); kalau tidak ada,
  `@unique([...])` pertama menurut urutan ditulis.
  - Key gabungan ditulis `("a", "b") in (select "a", "b" ... limit ...)`:
    `Expr::In` sekarang punya beberapa nilai, dan baris subquery-nya tuple.
    Ini jalan di Postgres dan SQLite (3.15 ke atas).
  - Tabel tanpa ketiganya tetap error, sekarang "needs a key", dengan
    label dan bantuan yang menyebut ketiganya.
- **6. Yang tidak berubah:** tipe insert, dan peringatan untuk kolom
  `@references` tanpa index, yang tetap di `hex db generate` (T183, D185
  (c)).
- **Pertanyaan:**
  - **(a) `@unique([...])` sebagai constraint tabel atau `create unique
    index`.** SQLite tidak bisa menambah atau membuang constraint tabel
    tanpa membangun ulang tabelnya (`alter table` tidak punya `add
    constraint`). Jadi kalau T183 menambah `@unique([...])` ke tabel yang
    sudah ada, migration SQLite harus menyalin seluruh tabel. `create
    unique index "<nama>" on ...` bisa ditambah dan dibuang dengan `drop
    index` di kedua dialek, dan di Postgres menjaga hal yang sama
    (termasuk sebagai tujuan foreign key dan `on conflict`). Opsi:
    - (i) constraint di `create table`, seperti usulan Damaera
      (dikerjakan);
    - (ii) `create unique index` sesudah `create table`, seperti `@index`.
      Yang berubah hanya `create_table`, dan snapshot DDL.
- **Usulan:** semua seperti di atas, seperti yang dikerjakan di T241; (a)
  (ii), diputuskan sebelum T183 karena migration ditulis di sana.
- **Status:** diputuskan (Damaera, 2026-11-26): usulan disetujui; (a)
  (ii), `@unique([...])` ditulis `create unique index` sesudah `create
  table`, seperti `@index`, supaya migration SQLite tidak membangun ulang
  tabel. Perubahan `create_table` dan snapshot DDL-nya dikerjakan di
  T183.

## [2026-11-26] D188. Pustaka test tingkat halaman untuk web (cara Phoenix) dan untuk `Ui`
- **Konteks:** muncul saat meninjau rencana M8 (D172). Yang ada sekarang
  untuk test web: `Http.test(app, request)` (request masuk, response
  keluar, di dalam proses), `Http.withMock` dan `Test.golden`. Tidak ada
  cara mencari elemen di HTML hasil selain membandingkan string, dan
  tidak ada penyetir browser; test browser ada di tugas wasm (T166–T177)
  yang dibatalkan D133. `Ui` (M8) butuh hal yang sama untuk pohonnya.
- **Tiga tingkat yang ditimbang:**
  - (1) Test tingkat halaman atau pohon, di dalam proses, tanpa browser
    dan tanpa jendela: cari elemen, klik, isi, periksa.
  - (2) Sama, ditambah layout dan gambar tanpa jendela (hanya `Ui`): hit
    test sungguhan, dan tangkapan layar dari renderer CPU lewat
    `Test.golden`.
  - (3) Menyetir browser atau jendela sungguhan. Setara membuat
    Playwright.
- **Keputusan (Damaera, 2026-11-26):**
  - **Web: tingkat (1), mirip test Phoenix** (`Phoenix.ConnTest`,
    `LiveViewTest`, `PhoenixTest`). Satu nilai sesi dialirkan dengan
    `->`: buka halaman, klik link atau tombol, isi form, kirim, ikuti
    redirect, lalu periksa isinya. Aksi pada elemen htmx membaca
    atributnya (route, target, swap), memanggil `Http.test`, dan menukar
    potongan hasilnya ke halaman. Milestone: M7, masih sementara (M7
    belum punya rencana).
  - **`Ui`: tingkat (1) dan (2), di M8.** `App.test` menjalankan `init`,
    `update` dan `view` tanpa jendela; test mencari elemen di pohon,
    mengirim aksi, dan memeriksa hasilnya. Satu test berlaku untuk web,
    desktop dan mobile, karena ia bekerja pada pohon, bukan pada
    renderer. Tingkat (2) menyusul bersama renderer desktop.
  - **Tingkat (3) tidak dibuat sekarang.** Kalau nanti perlu: klien
    WebDriver tipis dalam Hex (`Http.fetch` dan `Json` sudah ada), dengan
    `chromedriver` atau `safaridriver` sebagai program luar. Sampai itu
    ada, alat luar seperti Playwright bisa dipakai pada server Hex mana
    pun.
- **Sketsa** (bukan bentuk akhir; nama diputuskan di tugasnya):
  ```rescript
  Http.Test.visit(app, "/todos")
  ->Http.Test.fillIn(ByLabel("Judul"), "beli susu")
  ->Http.Test.click(ByRole(Button, "Simpan"))
  ->Http.Test.assertHas(ByText("beli susu"))
  ```
- **Yang tidak tertangkap di tingkat (1) untuk web:** perilaku JS htmx
  yang sebenarnya, CSS, dan state `hx-live`.
- **Usulan yang belum dijawab:**
  - Satu kosakata pencarian dan aksi untuk keduanya (menurut `role`,
    label dan teks; klik, isi, tekan), supaya stdlib tidak punya dua
    pustaka test dengan bentuk berbeda. Web datang lebih dulu, jadi ia
    yang menetapkan kosakata, dan test `Ui` mengikutinya.
  - Phoenix mencari dengan selector CSS dan teks. Usulan: `role`, label
    dan teks dulu; selector CSS (string bebas) hanya kalau terbukti
    perlu.
  - T232 (M6) tetap mengetes dirinya dengan `Http.test` seperti di
    rencananya; pustaka ini tidak menahannya.
- **Yang harus diubah:** roadmap (M7 dan M8) dan `docs/plan-m8.md` (T305a,
  T317, T322), keduanya sudah; spec stdlib ditulis di tugasnya.
- **Status:** arahnya diputuskan (Damaera, 2026-11-26); bentuk API di
  tugasnya masing-masing.

## [2026-11-26] D189. Rincian skema dan `hex db` (T183)
- **Konteks:** D140 rincian 6, 7 dan 11 serta D102 menetapkan skema di kode,
  `migrations/<nama>/` dengan `snapshot.json`, `hex db generate`, `migrate`
  dan `push`, rename yang ditanyakan atau `--rename`, dan perubahan yang
  membuang data yang butuh konfirmasi. D186 dan D187 (a) masuk T183. Yang
  tidak disebut: bentuk `snapshot.json`, apa yang terjadi tanpa terminal,
  tabel riwayat, cara `push` tahu isi database, cara `hex db` mencapai
  database, dan perubahan kolom di SQLite. T183 mengerjakannya seperti di
  bawah.
- **Rincian (dikerjakan):**
  1. **Skema di checker.** `Query.schema<'d>` adalah `opaque` (`{schemaName}`),
     dibuat lewat `Query.schemaOf` yang `pub(package)`; `Postgres.schema`
     dan `Sqlite.schema` adalah fungsi Hex biasa. Panggilannya dicek
     khusus: harus seluruh nilai `let` di tingkat modul (juga modul
     bersarang), nama berupa literal dari huruf kecil, angka, `-` dan `_`,
     dan daftar tabel berupa array literal yang tidak kosong. Tiap
     elemennya dicek sendiri, karena tipe barisnya berbeda; array-nya
     bertipe array dari tabel pertama, dan `query<'a>` tidak menyimpan
     `'a`, jadi isinya sama di codegen (dijalankan di Cranelift dan LLVM).
     Tabel yang disebut dua kali, dua tabel bernama sama, dan dua index
     bernama sama di satu skema (D187 poin 2) adalah error, begitu juga
     nama skema yang dipakai dua kali di satu paket. `Checked::schemas`
     mencatat nama, dialek, tabel dan paketnya.
  2. **D186.** Resolver menamai tipe di argumen `@references` sesudah item
     terakhir daftar item-nya, jadi tabel di bawahnya terlihat; checker
     mendeklarasikan tipe itu lebih awal saat derive membacanya (dan sekali
     lagi di tempatnya, dengan laporannya). Lingkaran dicari di antara
     referensi yang wajib saja: lingkaran tanpa field opsional adalah error
     di lingkarannya, dengan bantuan yang menyebut field-nya. Tabel yang
     mereferensi dirinya sendiri bukan lingkaran antartabel dan tetap boleh
     (D179), juga kalau field-nya wajib.
  3. **`snapshot.json`:** JSON dengan `hexSnapshot: 1`, `schema`,
     `dialect` (`postgres` atau `sqlite`) dan `tables`; tiap kolom dengan
     `type`, `default` dan `checks` sebagai teks SQL dialeknya, `nullable`,
     `primary`, `identity`, `unique` dan `references`, dan tiap index dengan
     `columns` dan `unique`. Jadi dua snapshot satu dialek dibandingkan
     sebagai teks, dan migration ditulis dari snapshot saja. Snapshot dialek
     lain dari skemanya adalah error (skema tidak berganti dialek; tulis
     skema bernama lain).
  4. **File migration:** `NNNN_<label>.sql`, nomor sesudah file terakhir;
     label `init` untuk yang pertama, selain itu perubahan pertama
     (`add_users_bio`, `rename_users`, `drop_teams`) dengan `_and_more`
     kalau ada lebih. Baris pertama file adalah komentar yang menyebut
     skema dan bahwa file boleh diubah tangan.
  5. **Rename:** di terminal ditanyakan per pasangan (`Is the table
     `posts` renamed to `articles`? [y/N]`), lalu per kolom. `--rename
     users=accounts` untuk tabel dan `--rename users.email=users.mail` untuk
     kolom, dengan nama di database. **Tanpa terminal tidak ada rename yang
     diandaikan.**
  6. **Yang membuang data:** tabel atau kolom yang dibuang, dan kolom yang
     tipenya berubah, kecuali `varchar` yang lebih panjang atau menjadi
     `text`. Di terminal ditanyakan; `--allow-loss users` atau `--allow-loss
     users.age` (flag baru) menerimanya. **Tanpa terminal, yang tidak
     diterima membuat perintah gagal tanpa menulis apa pun,** dengan pesan
     yang menyebut `--allow-loss` untuk tiap item dan `--rename` kalau ada
     tabel atau kolom yang mungkin di-rename. Kolom wajib baru tanpa default
     hanya peringatan (gagal kalau tabelnya berisi baris).
  7. **DDL migration.** Urutan: rename tabel, rename kolom, index, buang
     kolom, buang tabel, buat tabel (yang direferensi lebih dulu), tambah
     kolom, ubah kolom, lalu foreign key yang ditunda dan index baru.
     - Postgres mengubah kolom di tempat (`alter column ... type ... using`,
       `set/drop not null`, `set/drop default`, identity) dan memberi
       constraint nama seperti nama inline-nya (`<tabel>_pkey`,
       `<tabel>_<kolom>_key`, `_fkey`, `_check`); rename tabel atau kolom
       ikut me-rename constraint-nya, dan index yang hanya berganti nama
       di-rename dengan `alter index`. Foreign key lingkaran ditambahkan
       sesudah semua `create table`, dan referensi di antara tabel yang
       dibuang bersama dibuang lebih dulu (D186).
     - SQLite menambah dan membuang kolom biasa di tempat; selain itu
       tabelnya dibangun ulang (`__hex_new_<tabel>`, salin baris, buang,
       rename, index lagi). Pelari migration mematikan `foreign_keys`
       selama transaksi dan menjalankan `pragma foreign_key_check` sebelum
       commit, seperti dokumentasi SQLite. Referensi lingkaran tetap di
       `create table` (D186).
  8. **Riwayat:** tabel `hex_migrations` (`schema`, `name`, `applied_at`,
     primary key `(schema, name)`), dengan skema sebagai `<paket>/<nama>`.
     Tiap file dijalankan dalam transaksinya sendiri bersama baris
     riwayatnya, berurutan. File yang tercatat tetapi tidak ada di folder
     adalah error yang menyebutnya; file belum tercatat yang bernomor
     sebelum file tercatat terakhir juga error.
  9. **`push`:** isi database dibaca dari tabel `hex_push` (`schema`,
     `snapshot`) yang ditulis push terakhir; kalau tidak ada, dari
     `snapshot.json` bila database sudah menjalankan semua migration, atau
     kosong bila belum menjalankan apa pun. Database lain (sebagian
     migration) adalah error. Rename dan data yang hilang ditanyakan seperti
     di `generate`. `migrate` menolak database yang pernah di-push.
  10. **Cara mencapai database:** `hex db` menulis program Hex kecil
      (pelari) di `target/db/<dialek>/`, membangunnya sekali per dialek
      (dibangun lagi kalau sumbernya atau `hex`-nya berubah), dan
      menjalankannya dengan URL di environment, supaya tidak terlihat di
      `ps`. Driver yang dipakai adalah `hex/postgres` dan `hex/sqlite`, jadi
      tidak ada klien database di Rust dan tidak ada dependency baru.
      `serde_json` pindah dari dev-dependency ke dependency `hex-cli`; ia
      sudah ada di pohon lewat `hex-lsp`.
  11. **URL:** `postgres://` dan `postgresql://` untuk Postgres, `sqlite:`
      dan `file:` untuk SQLite. Skema lain atau dialek lain adalah error yang
      hanya menyebut skema URL, tidak pernah URL utuh.
  12. **Yang tidak dikerjakan:** dua proses `hex db migrate` bersamaan
      tidak dicegah dengan kunci (itu T228); primary key riwayat membuat
      yang kedua gagal dan di-rollback. Workspace (`-p <member>`) menunggu
      T188.
- **Pertanyaan:**
  - **(a)** Tanpa terminal, perubahan yang membuang data gagal kecuali
    diterima per item dengan `--allow-loss`. Nama flag itu, dan apakah perlu
    satu flag untuk semuanya (`--yes`)?
  - **(b)** Referensi wajib ke tabelnya sendiri tetap boleh (baris pertama
    hanya bisa mereferensi dirinya). Jadikan error seperti lingkaran?
  - **(c)** Nama constraint Postgres yang lebih dari 63 byte dipotong
    Postgres dengan caranya sendiri, jadi migration yang membuang atau
    me-rename constraint itu tidak menemukannya. Usulan: error di derive,
    seperti nama index (D187 poin 2), atau nama constraint ditulis di
    snapshot.
  - **(d)** Label file dibuat otomatis. Perlu `--name` untuk label sendiri?
- **Status:** diputuskan (Damaera, 2026-11-26): rincian 1–9 seperti
  yang dikerjakan di T183. (a) hanya per item: `--allow-loss
  <tabel>[.kolom]`, boleh diulang, tanpa flag untuk semuanya. (b)
  referensi ke tabelnya sendiri harus opsional, seperti lingkaran (D186);
  field wajib adalah error dengan bantuan `parent?: int`. (c) nama
  constraint buatan yang lebih dari 63 byte adalah error di derive,
  seperti nama index (D187 poin 2), dengan bantuan memendekkan nama
  tabel atau kolom. (d) `hex db generate --name <label>` memberi label
  file sendiri, dengan huruf yang sama dengan nama skema; tanpa itu label
  dibuat otomatis. (b)–(d) dikerjakan di T242 (2026-11-26), sebelum T228.

## [2026-11-26] D190. Rincian `Query.migrate` (T228)
- **Konteks:** D140 rincian 8 dan 10 menetapkan `Query.migrate(db,
  schema)` dengan migration di dalam binary, tabel riwayat yang sama
  dengan `hex db migrate` (D189 poin 8), dan bahwa dua proses yang
  menjalankannya bersamaan tidak menjalankan satu migration dua kali,
  dengan cara per dialek yang diputuskan di T228 (D189 poin 12). Yang tidak
  disebut: bagaimana file masuk ke nilai skema, kunci yang dipakai,
  `foreign_keys` SQLite di koneksi yang dipinjam pool, dan bentuk error.
- **Rincian (dikerjakan):**
  1. **Migration di nilai skema.** `Query.schema<'d>` menjadi
     `{schemaName, schemaKey, schemaMigrations: array<(string,
     string)>}`. `hex build`, `hex test` (dan `hex dev` dan `hex prof` lewat
     build yang sama) mengisi `SchemaInfo::key` dan `migrations` sesudah
     cek tipe: file `migrations/<nama>/NNNN_*.sql` dari paket yang menulis
     skemanya, milik program sendiri atau paket dependency (dicari lewat
     nama modul mount-nya; nama paketnya dari `hex.toml` paket itu).
     Codegen membangun nilai skema langsung di panggilan
     `Postgres.schema(...)`/`Sqlite.schema(...)` (span-nya dicatat
     checker), dengan teks tiap file sebagai konstanta string; daftar
     tabelnya tidak dihitung saat jalan. File yang dibangun dengan namanya
     di dalam `src/` sebuah paket memakai paket itu; file yang tidak di
     paket mana pun tidak punya migration sendiri.
  2. **Cache build (D69).** Kode fungsi di cache menyebut konstantanya
     lewat simbol, dan isi konstanta ditulis ulang setiap build, jadi
     file baru atau yang berubah masuk ke binary berikutnya tanpa
     mengubah cache. `hex dev` kini juga mengawasi `.sql` di
     `migrations/` paketnya dan dependency-nya.
  3. **Satu langkah per migration.** `Query.migrate` membuka transaksi per
     migration; di dalamnya: kunci (poin 4), `create table if not exists
     "hex_migrations"`, cek `hex_push`, riwayat dibaca, lalu migration
     pertama yang belum tercatat dijalankan bersama baris riwayatnya.
     Riwayat dibaca di dalam transaksi dan di bawah kunci, jadi migration
     yang dijalankan program lain selama menunggu tidak dijalankan lagi.
     Aturan `hex db migrate` sama: riwayat yang memuat nama yang tidak ada
     di binary, dan file belum tercatat yang bernomor sebelum yang
     tercatat terakhir, adalah error.
  4. **Kunci per dialek.**
     - Postgres: `select pg_advisory_xact_lock(7522551103845132146)` (angka
       dari teks `hex_migr`) di awal setiap transaksi itu: satu kunci per
       database, dilepas saat commit atau rollback. Juga melindungi
       `create table if not exists` yang bersamaan, yang di Postgres bisa
       gagal dengan `pg_type_typname_nsp_index` (terlihat di test tanpa
       kunci). Ditolak: `lock table "hex_migrations"`, karena tabelnya
       belum tentu ada sebelum dikunci.
     - SQLite: `begin` sudah `BEGIN IMMEDIATE` dan giliran menulis di
       runtime, jadi tidak ada penulis lain, juga dari proses lain. Proses
       kedua menunggu `busy_timeout` (5 detik); migration yang lebih lama
       dari itu membuatnya gagal dengan `SQLITE_BUSY`, tidak pernah
       menjalankan dua kali.
  5. **`foreign_keys` di SQLite.** `pragma foreign_keys = off` tidak
     berlaku di dalam transaksi, dan pool SQLite bisa meminjamkan koneksi
     lain untuk `begin` daripada untuk pragma sebelumnya (pelari T183
     punya celah ini). Jadi `Sql.t` mendapat field opsional
     `beginMigration?` (driver pihak ketiga boleh tidak menulisnya); di
     SQLite runtime `sqlite_begin_migration` mematikan foreign key di
     koneksi transaksi sebelum `BEGIN IMMEDIATE`, menjalankan `pragma
     foreign_key_check` sebelum commit (gagal: rollback,
     `SQLITE_CONSTRAINT_FOREIGNKEY` dengan tabel dan baris), dan
     menyalakannya lagi sesudahnya. Postgres tidak menulisnya dan memakai
     `begin`. `Sql.transaction` sekarang `transactionWith(db.begin, f)`.
  6. **`hex db migrate` ikut** (murah): pelari memakai `beginMigration`
     dan kunci Postgres untuk setiap bagian yang mengubah tabel (juga
     `push` dan pembuatan tabel riwayat), dan tiap file dikirim sebagai
     bagian `migrate` yang membaca riwayat lagi di bawah kunci; file yang
     sudah dijalankan pihak lain dilewati dengan pesan
     `<file>: another run applied it`.
  7. **Error.** Semua `Sql.Database` dengan kode `HEX_MIGRATION`: skema
     tanpa migration di binary (menyarankan `hex db generate <nama>`),
     database yang pernah di-push, riwayat lebih baru dari program
     (``the database ran `0009_x` of `saas/tenant`, which this program does
     not have; it is newer than this program``, kalimat `hex db migrate`),
     dan urutan. Migration yang gagal memakai error database-nya, dengan
     pesan yang diawali nama migration dan skemanya. Kegagalan commit
     (foreign key SQLite) diteruskan apa adanya.
  8. **Error tipe.** Skema Postgres dengan `Sqlite.t` adalah `mismatched
     types` biasa, dengan bantuan yang menyebut `Postgres.connect` atau
     `Sqlite.schema`.
- **Pertanyaan:**
  - **(a)** Kode `HEX_MIGRATION` di `Sql.Database` untuk error milik hex,
    atau varian baru di `Sql.sqlError` (mengubah semua `switch` pengguna)?
    Usulan: kode itu.
  - **(b)** `beginMigration?` adalah field publik `Sql.t`. Usulan: biarkan,
    didokumentasikan untuk penulis driver.
  - **(c)** Proses kedua di SQLite gagal dengan `SQLITE_BUSY` kalau
    migration pertama lebih dari 5 detik. Perlu `Query.migrate` mencoba
    lagi? Usulan: tidak sekarang.
- **Status:** diputuskan (Damaera, 2026-11-26): seperti yang dikerjakan
  di T228; (a) kode `HEX_MIGRATION` di `Sql.Database`, tanpa varian baru;
  (b) `beginMigration?` tetap publik dan didokumentasikan di stdlib §6
  untuk penulis driver; (c) `Query.migrate` tidak mencoba lagi untuk
  sekarang, dan stdlib §6 menulis error busy SQLite sesudah 5 detik.

## [2026-11-26] D191. Rincian `Htmx` untuk htmx 4 (T210)
- **Konteks:** D133 dan D134 menetapkan `Htmx` bertipe untuk htmx 4, dan
  T210 menyebut atribut inti, header dan swap error. Bentuk tiap fungsi
  tidak disebut. Sumber yang dibaca (2026-11-26): `four.htmx.org` untuk
  htmx 4.0.2 (halaman referensi dalam Markdown lewat `llms.txt`: atribut,
  header, `<hx-partial>`, `implicitInheritance`, `noSwap`, dan `docs`), dan
  `htmx.js` 4.0.2 dari jsDelivr untuk hal yang tidak ditulis dokumentasi:
  pembacaan HCON, `hx-status`, `hx-sync`, `:inherited`/`:append` dan
  `HX-Trigger`. Halaman `hcon-guide` yang dirujuk dokumentasi belum ada
  (404).
- **Yang ditemukan, dibandingkan dengan `Htmx` M5 (T128):** `request`,
  `target`, `trigger`, `indicator`, `select`, `confirm`, `vals`,
  `headers`, `pushUrl` dan `swapOob` tetap berlaku di htmx 4. Bedanya:
  - pewarisan eksplisit, jadi `boost(true)` di `body` hanya berlaku untuk
    `body` sendiri;
  - swap baru (`textContent`, `innerMorph`, `outerMorph`, `outerSync`)
    dan nama pendek (`before`, `prepend`, `append`, `after`);
  - `HX-Target` di request kini `tag#id`, bukan id;
  - jawaban 4xx dan 5xx ikut di-swap, jadi error `Http.text` yang memuat
    teks pengunjung (seperti `examples/m5/links`) menjadi HTML yang
    disisipkan ke halaman.
- **Rincian (dikerjakan):**
  1. **Atribut baru:** `version` (`"4.0.2"`); `action(route)` dan
     `method(route)` (`hx-action`, `hx-method`), keduanya dari route,
     supaya tidak ada path atau method sebagai string; `include_(target)`
     (`include` adalah kata kunci, seperti `type_`); `sync(target,
     strategy)` dengan `Drop`, `Abort`, `Replace`, `QueueFirst`,
     `QueueLast`, `QueueAll`; `validate(bool)`; `config(~timeout,
     ~credentials, ~cache, ~redirect, ~referrer, ~integrity, ~validate)`
     dengan `Http.Redirect.t` yang sudah ada; `status(pattern, ~swap,
     ~target, ~select, ~transition)` menjadi `hx-status:<pattern>`.
  2. **`swap`** mendapat `TextContent`, `InnerMorph`, `OuterMorph` dan
     `OuterSync`. `upsert` butuh ekstensi, jadi masuk T211.
  3. **Pola `hx-status`** ditulis seperti htmx (`"422"`, `"50x"`,
     `"5xx"`) dan dicek saat render (panic untuk pola lain, seperti `Id`
     yang tidak sah), bukan varian.
  4. **Nilai `hx-config` dan `hx-status`** ditulis dalam HCON seperti di
     dokumentasi (`target:#errors swap:none`), dengan kutip tunggal
     kalau nilainya berisi spasi atau koma (`target:'closest tr'`), kutip
     ganda kalau ia memuat kutip tunggal, dan panic kalau memuat keduanya.
     JSON juga dibaca htmx, tapi tidak dipakai karena sulit dibaca di
     halaman.
  5. **Pewarisan:** `inherited(a)` dan `append(a)` mengganti nama atribut
     htmx (`hx-confirm:inherited`, `hx-vals:append`,
     `hx-indicator:inherited:append`), lewat `Attr.parts`
     (`pub(package)`). Panic untuk atribut yang bukan `hx-*`, yang sudah
     diwariskan, atau `Attr.none`. Tidak dicek atribut mana yang dibaca
     htmx lewat pewarisan (`hx-get`, `hx-trigger` dan `hx-validate`
     tidak), karena daftarnya ada di kode htmx dan masih bisa bergeser.
  6. **`partial(target, ~swap=?, children)`** memberi `Html.t`
     `<hx-partial hx-target=... hx-swap=...>`.
  7. **Header request** di `Htmx.Request`: `isHtmx`, `kind` (`Partial`,
     `Full`), `source` dan `target` sebagai `{tag, id: option<string>}`
     (id dibuka dengan `Url.decodeURI`, karena htmx menulisnya dengan
     `encodeURI`), `boosted`, `currentUrl` dan `historyRestore`.
  8. **Header respons** di `Htmx.Response`, tiap fungsi mengambil dan
     memberi `Http.response`: `trigger(res, event, ~detail=?)` (event
     dijumlahkan: `a, b` tanpa detail, objek JSON begitu salah satunya
     punya detail, dengan `{}` untuk yang tidak), `retarget`, `reswap`
     dan `reselect`.
  9. **`hex html-to-hex`:** kosakata htmx-nya pindah ke tabel (`SWAPS`,
     `TRIGGERS`, `TARGET_WORDS`, `SYNCS`, `HTMX_TARGETS`, `HTMX_FLAGS`,
     `HTMX_STRINGS`, `HTMX_NOT_CONVERTED`), dan test
     `tables_follow_the_library` membandingkan tabel itu, dan tabel
     elemen dan atribut, dengan item `pub` di `Html.hex`, `Attr.hex` dan
     `Htmx.hex` ke dua arah. Test itu menemukan empat celah lama:
     `<area>` ditulis `area(...)` padahal `Html` tidak punya `area`
     (sekarang `Html.node`), dan `draggable`, `contenteditable`,
     `spellcheck` dan `Attr.span` tidak dikonversi.
  10. **Error tipe:** nilai yang bukan route untuk `request`, `action`
      atau `method` memakai error trait biasa. Bantuannya diperbaiki:
      untuk tipe yang tidak bisa di-derive (`string`) "`@deriving(...)`
      goes above a type of your own", dan untuk konstruktor tanpa
      payload "if this is a constructor, give it its payload". Sebelumnya
      ia menyarankan `impl Http.Route for string`.
  11. **`examples/m5/links`:** htmx 4.0.2 dari jsDelivr dengan
      `integrity`; error-nya `Http.html(Html.text(...))`, dikirim
      `Htmx.status("4xx"/"5xx", ~target=error)` ke `#error`; link yang
      tersimpan dijawab bersama `Htmx.partial(error, [])` yang
      mengosongkan error sebelumnya.
- **Pertanyaan:**
  - **(a) `hx-query`.** Route bertipe hanya punya `get`, `post`, `put`,
    `patch` dan `delete`, jadi `hx-query` tidak bisa dibuat dari route.
    `Htmx.request` sudah menulis `hx-<method>`, jadi cukup menambah
    `@Http.Route.query` (dan method `QUERY` di router). Usulan: tidak di
    M6 kecuali ada contoh yang membutuhkannya.
  - **(b) Salinan `htmx.js` bawaan dan `Htmx.script()`** (D134: "bentuk
    persisnya di T210"). Ini butuh file htmx 4.0.2 (sekitar 104 KB tanpa
    minify) di repo dan jalur di router yang ditulis T216
    (`Http.static`). Usulan: dikerjakan di T216, dengan file
    `htmx.min.js` 4.0.2 dari npm dan hash-nya dicatat; T210 hanya
    menambah `Htmx.version`.
  - **(c) Nama `include_`.** `include` adalah kata kunci. Opsi:
    `include_` (seperti `type_`, `for_`), `includes`, atau `send`.
    Usulan: `include_`.
  - **(d) `push` dan `replace` di `hx-status`.** Di 4.0.2, HCON membaca
    `push:true` sebagai boolean `true`, dan `#resolveHistoryAction` hanya
    mengubah teks `"true"` menjadi path, jadi `push:true` dari
    `hx-status` tidak bekerja seperti di dokumentasi. Usulan: tidak
    ditawarkan sampai htmx memperbaikinya.
  - **(e) Header respons lain** (`HX-Location`, `HX-Redirect`,
    `HX-Refresh`, `HX-Push-Url`, `HX-Replace-Url`) tidak disebut T210.
    Usulan: ditambah dengan route bertipe (`Http.href`) kalau T218 atau
    T232 membutuhkannya.
  - **(f) Selector CSS biasa.** `target` hanya punya `This`, `Id`,
    `Closest`, `Find`, `Next` dan `Previous` (M5); htmx 4 juga menerima
    selector biasa (`[name='email']`, `.row`), `body`, `findAll`, dan
    `next`/`previous` tanpa selector. Usulan: tetap, dan `Selector(string)`
    ditambah kalau contoh membutuhkannya.
- **Keputusan (Damaera, 2026-11-26):**
  - (a) `hx-query` **masuk M6**, bukan usulan: `@Http.Route.query`,
    method `QUERY` di router, dan `Htmx.request` menulis `hx-query`, di
    tugas baru T243.
  - (b) **Tanpa salinan `htmx.js` bawaan** (mengganti bagian D134 tentang
    salinan yang ikut compiler): `htmx.js` berasal dari CDN atau file
    pengguna sendiri. `Htmx.script()` menulis tag `script` ke CDN untuk
    `Htmx.version`, dengan `integrity` dan `crossorigin`, juga di T243.
    T216 tidak melayani `htmx.js`, dan `hex build` tidak membawa
    salinannya.
  - (c) `include_`, sesuai usulan.
  - (d)–(f) sesuai usulan: `push`/`replace` di `hx-status` tidak
    ditawarkan sampai htmx memperbaikinya; header respons lain ditambah
    dengan route bertipe kalau T218 atau T232 membutuhkannya; `target`
    tetap, `Selector(string)` ditambah kalau contoh membutuhkannya.
- **Status:** diputuskan (Damaera, 2026-11-26); T210 dan T243 selesai

## [2026-11-26] D192. Modul `Markdown`
- **Konteks:** Damaera (2026-11-26): Markdown sekarang dipakai di mana-mana
  (dokumentasi, blog, keluaran model bahasa), jadi Hex perlu modul
  `Markdown`. Sebelumnya Markdown di luar cakupan: D123 menyebut paket
  `hex/markdown` kalau perlu, dan D135 (d) menaruhnya setelah M6 bersama
  usulan stdlib lain (CSV, `Decimal`, sanitasi HTML, dan lainnya). Sejak
  D136, `hex/...` adalah modul bawaan di `lib/hex`, jadi `Markdown` menjadi
  modul bawaan seperti `Toml` dan `Regex`.
- **Diputuskan (Damaera, 2026-11-26):**
  1. **Kapan:** setelah M6, bukan tugas di M6 (D135 (d) tetap). Dicatat di
     roadmap bagian "Setelahnya".
  2. **Implementasi:** runtime Rust di belakang modul Hex, seperti `Regex`
     dan `Toml`, di atas crate `pulldown-cmark` (MIT, lolos tes spec
     CommonMark). Program yang tidak memanggilnya tidak membawanya.
  3. **Dialek:** CommonMark ditambah ekstensi GFM: tabel, coretan, task
     list, autolink dan footnote.
  4. **Ada tipe `Markdown.t`:** teks di-parse sekali menjadi
     `Markdown.t`, lalu dipakai untuk render, misalnya
     `Markdown.parse(text): Markdown.t` (tidak gagal, karena setiap teks
     adalah Markdown yang sah) dan `Markdown.toHtml(doc): Html.t`.
- **Pertanyaan yang masih terbuka:**
  - **(a) Bentuk `Markdown.t`.** Opaque seperti `Json.t` dan `Toml.t`
    (dibaca lewat fungsi), atau variant terbuka (`Heading(int,
    array<inline>)`, `Paragraph(...)`, `Code(lang, text)`, ...) yang bisa
    di-`switch` untuk render sendiri. Usulan: variant terbuka, dibuat dari
    event pulldown-cmark, supaya pengguna bisa mengganti render satu jenis
    blok (misalnya kelas untuk blok kode) tanpa menulis parser.
  - **(b) HTML mentah di dalam Markdown.** Usulan: di-escape secara bawaan,
    dan lolos apa adanya hanya dengan `~allowHtml=true` untuk teks
    tepercaya; sanitasi HTML tetap usulan terpisah (D135 (d)).
- **Diubah (Damaera, 2026-11-29, D210):** modul ini dimajukan. Ia
  dikerjakan sebagai tugas rencana dokumentasi (`docs/plan-docs.md`,
  DOC2–DOC4), dengan situs dokumentasi sebagai pemakai pertamanya, dan
  tidak lagi menunggu M6 selesai (poin 1 diganti). Ia tetap bukan tugas
  M6 (D135 (d)). Poin 2–4 tidak berubah.
- **Yang dibutuhkan situs dari (a) dan (b)** (diperiksa 2026-11-29):
  - blok kode dengan nama bahasanya, untuk disorot sendiri (D210 (b));
    judul, untuk daftar isi, id dan pemecahan satu file menjadi halaman
    per bab; tautan, untuk dicek saat build. Ketiganya butuh isi
    `Markdown.t` yang bisa dibaca, jadi mendukung usulan (a): variant
    terbuka;
  - tabel GFM: ketiga file spec punya 303 baris tabel;
  - spec dan doc comment `lib/` tidak berisi HTML mentah, tautan,
    footnote atau task list, jadi usulan (b) (di-escape) cukup.
- **Pertanyaan baru:**
  - **(c) Id judul.** Situs butuh `id` di setiap judul untuk tautan
    `#...`. Opsi: (A) `Markdown.toHtml` memberi id cara GitHub (huruf
    kecil, spasi menjadi `-`, yang kembar diberi `-1`, `-2`); (B)
    `toHtml` tidak memberi id, dan pengguna menulis render judulnya
    sendiri dari variant; (C) `~headingIds=true` yang bawaannya mati.
    Usulan: (A), karena tautan ke judul hampir selalu dibutuhkan, dan
    `Markdown.slug(text)` dibuka supaya daftar isi memakai id yang sama.
- **Keputusan (Damaera, 2026-11-29, DOC1):** semua sesuai usulan:
  - **(a)** `Markdown.t` adalah variant terbuka, dibuat dari event
    pulldown-cmark. Nama dan isi tiap konstruktornya ditulis di spec di
    DOC2, sebelum kodenya.
  - **(b)** HTML mentah di-escape secara bawaan, dan lolos apa adanya
    hanya dengan `~allowHtml=true`.
  - **(c)** `Markdown.toHtml` memberi id cara GitHub di setiap judul
    (opsi A), dan `Markdown.slug(text)` dibuka.
- **Status:** diputuskan (Damaera, 2026-11-26 dan 2026-11-29); DOC2–DOC4
  belum dikerjakan

## [2026-11-27] D193. Rincian ekstensi htmx 4 (T211)
- **Konteks:** D134 memilih ekstensi inti untuk `Htmx` (`hx-sse`, `hx-ws`,
  `hx-multipart`, `hx-preload`, `hx-history-cache`, `hx-head`,
  `hx-targets`, `hx-download`, `hx-pending`) dan `hx-live` dengan
  kosakata kecil bertipe, dan D191 poin 2 menaruh swap `upsert` di T211.
  Bentuk tiap fungsi tidak disebut. Sumber yang dibaca (2026-11-27):
  `four.htmx.org` untuk htmx 4.0.2 (`llms.txt`, `docs.md` bagian
  "Streaming HTML" dan "Extensions", dan halaman tiap ekstensi dalam
  Markdown), dan file `dist/ext/*.js` 4.0.2 dari jsDelivr untuk hal yang
  tidak ditulis dokumentasi: cara `hx-preload` membaca nilainya, selector
  `hx-pending`, `hx-history="false"`, `HX-Download`, dan modifier
  `upsert`.
- **Yang ditemukan:**
  - Daftar ekstensi htmx 4.0.2 kini 17: yang dipilih D134, ditambah
    `hx-upsert`, `hx-browser-indicator`, `hx-prompt`, `hx-ptag`, `hx-csp`,
    `htmx-2-compat` dan `hx-alpine-compat`.
  - Di htmx 4, SSE dan multipart bukan lagi koneksi terpisah: jawaban
    `text/event-stream` atau `multipart/mixed` untuk request htmx biasa
    di-swap per event/part, dan `hx-sse:connect`/`hx-multipart:connect`
    membuka GET yang tetap terbuka. Event tanpa nama di-swap; event bernama
    menjadi event DOM. `Last-Event-ID` dan `HX-Last-Part-ID` dikirim saat
    menyambung lagi.
  - Dokumentasi `hx-preload` menyebut header `HX-Preloaded: true`, tapi
    `hx-preload.js` 4.0.2 tidak mengirimnya; jadi tidak ada
    `Htmx.Preload` untuk membacanya. `hx-preload` tanpa nilai (mousedown
    dan touchstart) berbeda dari `hx-preload="mousedown"` (tanpa
    touchstart).
  - `hx-pending` dibaca dengan `document.querySelector`, jadi hanya selector
    CSS biasa (`#id`), bukan selector htmx (`closest ...`).
  - Halaman `hx-multipart` memasang file dari GitHub (`gh/...@four`), tapi
    paket npm 4.0.2 punya `dist/ext/hx-multipart.min.js` seperti ekstensi
    lain; yang dipakai yang npm.
- **Rincian (dikerjakan di T211):**
  1. **Tag script:** tiap modul ekstensi punya `script()`, tag `script`
     ke `https://cdn.jsdelivr.net/npm/htmx.org@4.0.2/dist/ext/<nama>.min.js`
     dengan `integrity` (sha384 dari file yang dibaca), `crossorigin` dan
     `defer`, diletakkan sesudah `Htmx.script()` (skrip `defer` jalan
     berurutan), seperti T243. Tidak ada salinan di repo atau binary.
  2. **`Htmx.Sse` dan `Htmx.Multipart`:** `connect(route)`
     (`hx-sse:connect`, `hx-multipart:connect`; panic untuk route yang bukan
     `GET`, karena koneksinya selalu GET) dan `close(event)`.
  3. **`Htmx.Preload.on(~event=?, ~timeout=?)`** dengan `Mousedown`,
     `Mouseover`, `Focus` dan `Event(string)`; tanpa `~event` ia menulis
     `hx-preload` tanpa nilai (pilihan htmx: mousedown dan touchstart).
  4. **`Htmx.HistoryCache.exclude()`** (`hx-history="false"`).
  5. **`Htmx.Head.merge()`, `append()`, `reEval()`** (`hx-head`).
  6. **`Htmx.Targets.all(t)`** (`hx-targets`) dengan `Htmx.target`.
  7. **`Htmx.Pending.show(id)`** (`hx-pending="#id"`), dengan id yang
     dicek seperti `Htmx.Id`.
  8. **Swap ekstensi masuk `Htmx.swap`:** `Upsert` (D191 poin 2) dan
     `Download`, supaya keduanya juga jalan di `partial`, `status` dan
     `Response.reswap`; tag script-nya di `Htmx.Upsert.script()` dan
     `Htmx.Download.script()`. `Htmx.Download.file(res, route)` menulis
     `HX-Download` (route `GET`).
  9. **`Htmx.Live.script()` dan `Htmx.Live.unchecked(expr)`** (`hx-live`).
- **Pertanyaan:**
  - **(a) Sisi server SSE dan multipart.** Plan T211 menulis "di atas
    streaming `Http.html` (T129)", tapi T129 hanya merender `Html.t` yang
    sudah jadi per potongan 16 KB; event yang datang dari waktu ke waktu
    butuh `Body.Stream` dan `Http.sse(ch)` milik T213 (spec §5 sudah
    menulis `Http.sse(ch)` dengan `event`, `data`, `id`, `retry`), dan T213
    juga menyebut `multipart/mixed` untuk `hx-multipart`. Opsi:
    - (A) sisi server dan contoh `Http.test` untuk SSE dan multipart pindah
      ke T213 (termasuk membaca `Last-Event-ID` dan `HX-Last-Part-ID`, dan
      `HX-Part-ID` per part); T211 hanya kosakata halaman;
    - (B) T211 mengerjakan bagian streaming T213 sekarang (menyentuh
      runtime `http`);
    - (C) T211 menambah bentuk terbatas (semua event diketahui di awal,
      body `text/event-stream` atau `multipart/mixed` biasa), dan T213
      menambah versi `Channel`-nya.
    Usulan: (A), karena bentuk server sudah ditulis di spec dan T213, dan
    (C) akan memberi dua API untuk satu hal.
  - **(b) Bentuk kosakata bertipe `Htmx.Live`** (D134: `class`, `text`,
    `hidden`, `toggle`, `take`). hx-live membaca ekspresi JS: binding
    `:<attr>` dan `:.<class>`, state `data.*` (JSON, dicari ke atas),
    `aria.*` (bertipe menurut WAI-ARIA), `class.*`, elemen lain lewat
    `q('closest .x')`, dan aksi `toggle(name, values...)` dan
    `take(name, scope)` yang dijalankan dari `hx-on:<event>`. Usulan:
    - `type state = Class(string) | Aria(string) | Data(string)` untuk
      elemen itu sendiri, dan `at(target, state)` untuk elemen lain
      (`q('#id')`, `q('closest li')`; `Find` tidak ada di `q()`);
    - `type cond = Is(state) | Not(cond) | Equals(state, Json.t)`;
    - binding: `class(name, cond)` menjadi `:.name="..."`, `hidden(cond)`
      menjadi `:hidden="..."`, `text(state)` menjadi `:text="..."`;
    - aksi: `toggle(~on: Htmx.trigger, state, ~values=?)` dan `take(~on,
      state, ~among=?)` menjadi `hx-on:<event>="toggle('.active')"`;
    - teks di dalam ekspresi ditulis sebagai string JS lewat `Json.print`,
      jadi isi yang datang dari pengguna tidak bisa keluar dari string.
    Pertanyaannya: setuju dengan bentuk ini (T232 memakainya), atau ada
    yang kurang/lebih?
  - **(c) Ekstensi yang tidak disebut D134:** `hx-ptag` (tag versi per
    elemen untuk polling, header `HX-PTag`, jawaban 304), `hx-prompt`
    (`hx-prompt`, header `HX-Prompt`), `hx-browser-indicator` dan `hx-csp`
    (`hx-nonce`, Trusted Types, safe eval untuk `hx-live` di bawah CSP
    ketat). Usulan: tidak di T211; `hx-ptag` dan `hx-prompt` ditambah
    kalau T218 membutuhkannya, dan `hx-csp` ditinjau bersama `hx-live`
    dan header CSP (T217) karena hx-live butuh `unsafe-eval` tanpanya.
    `htmx-2-compat` dan `hx-alpine-compat` tidak.
  - **(d) Konfigurasi ekstensi.** `sse.*` dan `multipart.*` dibaca dari
    `hx-config`, yang sudah ditulis `Htmx.config` (satu atribut per
    elemen, jadi dua fungsi akan bertabrakan); `preload`, `historyCache`
    dan `live` hanya dari `<meta name="htmx-config">` (JSON). Usulan:
    tidak di T211; kalau dibutuhkan, `Htmx.config` mendapat `~sse` dan
    `~multipart`, dan satu `Htmx.meta(...)` bertipe untuk konfigurasi
    halaman.
  - **(e) Modifier `upsert`** (`sort`, `sort:desc`, `key:<attr>`,
    `prepend`). `Upsert` sekarang tanpa modifier, seperti swap lain
    (modifier swap umum juga belum ada). Usulan: ditambah kalau contoh
    membutuhkannya.
  - **(f) Selector biasa untuk `hx-targets`.** Kegunaan utamanya selector
    kelas (`hx-targets=".alert-box"`), yang tidak bisa ditulis dengan
    `Htmx.target` (D191 (f): `Selector(string)` ditambah kalau contoh
    membutuhkannya). Opsi: `Selector(string)` di `Htmx.target` (berlaku juga
    untuk `target`, `indicator`, `include_`), atau `Targets.all` menerima
    string seperti `Htmx.select`. Usulan: `Selector(string)` di
    `Htmx.target`, karena `hx-targets` adalah kasus yang ditunggu D191 (f).
    Sampai diputuskan, `Targets.all` menerima `Htmx.target`.
- **Keputusan (Damaera, 2026-11-27):** semua sesuai usulan.
  - (a) **(A):** sisi server SSE dan multipart pindah ke T213: `Http.sse(ch)`
    dan `multipart/mixed` di atas `Body.Stream`, membaca `Last-Event-ID`
    dan `HX-Last-Part-ID`, `HX-Part-ID` per part, dan contoh `Http.test`
    untuk keduanya. T211 hanya kosakata halaman. Tidak ada bentuk
    terbatas lebih dulu.
  - (b) Bentuk `Htmx.Live` seperti usulan: `state` (`Class`, `Aria`,
    `Data`) dan `at(target, state)`, `cond` (`Is`, `Not`, `Equals`),
    binding `class`, `hidden` dan `text`, aksi `toggle` dan `take` lewat
    `hx-on:<event>`, dan teks di dalam ekspresi lewat `Json.print`.
    Dikerjakan di tugas baru T244, sebelum T232 yang memakainya.
  - (c) Ekstensi di luar D134 tidak di T211: `hx-ptag` dan `hx-prompt`
    ditambah kalau T218 membutuhkannya; `hx-csp` ditinjau di T217 bersama
    header CSP, karena `hx-live` butuh `unsafe-eval` tanpanya.
    `hx-browser-indicator`, `htmx-2-compat` dan `hx-alpine-compat` tidak.
  - (d) Konfigurasi ekstensi ditunda; kalau dibutuhkan, `Htmx.config`
    mendapat `~sse` dan `~multipart`, dan satu `Htmx.meta(...)` bertipe
    untuk `<meta name="htmx-config">`.
  - (e) Modifier `upsert` ditambah kalau contoh membutuhkannya.
  - (f) `Selector(string)` ditambah ke `Htmx.target` (berlaku juga untuk
    `target`, `indicator`, `include_` dan `Targets.all`); ini kasus yang
    ditunggu D191 (f). Dikerjakan di T244.
- **Status:** diputuskan (Damaera, 2026-11-27); T211 selesai, (a) di T213,
  (b) dan (f) di T244

## [2026-11-27] D194. Rincian `Htmx.Live` bertipe dan `Selector` (T244)
- **Konteks:** D193 (b) memberi bentuk `Htmx.Live` dan (f) `Selector(string)`;
  T244 mengerjakannya. Sumber yang dibaca (2026-11-27): halaman ekstensi
  hx-live htmx 4.0.2 (`four.htmx.org/extensions/hx-live.md`), `hx-on.md`,
  dan `dist/ext/hx-live.js` 4.0.2 dari jsDelivr.
- **Yang ditemukan:**
  - D193 (b) menulis bahwa `Find` tidak ada di `q()`. Yang tidak ada
    memang `find <selector>`, tetapi `q('.foo in this')` (dokumentasi:
    "restrict to the current element", dan di `hx-live.js` konteksnya
    `this`) mencari keturunan elemen sendiri, yaitu yang dilakukan `Find`.
    Bentuk lain di `q()` (`closest`, `next`, `previous`, selector CSS)
    cocok dengan `Closest`, `Next`, `Previous` dan `Selector`.
  - `data.x` dibaca dari atribut dan JSON-nya, jadi atribut yang ada tapi
    kosong (`data-open=""`, yang ditulis `toggle` dan `take` tanpa nilai)
    terbaca `""`, yang falsy. `Is(Data(n))` yang ditulis `data.n` akan
    salah untuk atribut seperti itu.
  - Nama atribut diubah HTML menjadi huruf kecil, jadi `:.Active` mengikat
    kelas `active`, `hx-on:toolbarOpen` mendengar `toolbaropen`, dan
    `data.myKey` membaca `data-my-key` sedangkan `toggle('data-myKey')`
    menulis `data-mykey`.
  - `hx-on:load`, `revealed` dan `intersect` jalan di bentuk sederhana
    (`hx-on:<event>`), `every` hanya di bentuk panjang (`hx-on="every 1s
    -> ..."`).
  - `take(name, scope)` memakai `scope` string sebagai selector CSS untuk
    `document.querySelectorAll`; `q('...')` sebagai `scope` tidak berfungsi
    (proxy, bukan elemen).
- **Dikerjakan di T244 (D193 tidak menyebutnya):**
  1. `state` punya konstruktor keempat `At(target, state)`, dan `at(t, s)`
     membangunnya; `At(This, s)` sama dengan `s`, `At` di dalam `At` dan
     `At(Find(_), _)` panic saat render.
  2. `Is(Class(n))` menjadi `class.contains("n")` (bukan `class.n`, yang
     bertabrakan dengan `toggle`, `length` dan anggota `DOMTokenList`
     lain), `Is(Aria(n))` menjadi `aria.n`, dan `Is(Data(n))` menjadi
     `(data.n ?? false) !== false`: atribut ada dan bukan `false`. `Not`
     dan `Equals` (`===`) dari situ.
  3. Nama `Aria` dan `Data`, dan kelas di `class(name, cond)`, huruf kecil,
     angka, `-` dan `_`; yang lain panic saat render. Nama kelas untuk
     `Class(n)` boleh huruf besar tetapi tanpa spasi dan tanpa titik awal.
  4. `~on` memakai `Htmx.trigger`: `Click`, `Submit`, `Change`, `Input`,
     `Load`, `Revealed`, `Intersect` dan `Event(nama)` (huruf kecil, angka,
     `:`, `-`, `_`, `.`); `Every` panic.
  5. `toggle(~values)` perlu dua nilai atau lebih (teks, ditulis sebagai
     satu array JS, jadi `|` di dalam nilai aman); `take(~among)` adalah
     string selector CSS (`plainSelector`, tidak kosong dan tanpa kata
     htmx), bukan `Htmx.target`.
  6. `Selector(string)` panic kalau kosong, ada baris baru, atau diawali
     kata yang dibaca htmx sendiri (`this`, `closest`, `find`, `findAll`,
     `next`, `previous`, `window`, `document`, `host`), yang punya
     konstruktor sendiri; `body` boleh (selector CSS yang juga kata htmx).
  7. `hex html-to-hex` mengubah `:text`, `:hidden`, `:.kelas` (juga
     `hx-live:`) dan `hx-on:<event>="toggle(...)"`/`take(...)` hanya kalau
     ekspresinya bentuk yang ditulis `Htmx.Live`; yang lain tetap
     `Attr.custom`. Selector CSS biasa di atribut target menjadi
     `Htmx.Selector`.
- **Pertanyaan:**
  - **(a) `Find` lewat `q("... in this")`.** Sekarang `Find` panic saat
    render, sesuai D193. Opsi: (A) tetap panic; (B) `at(Find(s), state)`
    ditulis `q("s in this")`, sehingga semua konstruktor `Htmx.target`
    berlaku di `at`. Usulan: (B), karena maknanya sama dengan `Find` di
    atribut htmx dan tidak menambah API; pengecualiannya selector yang
    berisi " in " (regex `^(.+)\s+in\s+(.+)$` memotongnya), yang tetap
    panic.
- **Keputusan (Damaera, 2026-11-27):**
  - Pilihan 1–7 yang diambil T244 diterima, kecuali bagian yang memakai
    string selector (5 dan 6), yang diganti poin berikut.
  - (a) **Sistem tipenya harus ketat: tidak ada string selector CSS.**
    Bukan (A) atau (B), tetapi lebih jauh: semua string selector CSS di
    `Htmx` diganti satu tipe selector bertipe (elemen, kelas, id, atribut,
    gabungan, keturunan, daftar; bentuk persisnya diusulkan T245). Ini
    berlaku untuk `Closest`, `Find`, `Next`, `Previous`, `select`,
    `~select` di `partial` dan `status`, `Response.reselect`,
    `Targets.all` dan `Live.take(~among)`. `Selector(string)` dari D193
    (f) dibatalkan; menunjuk elemen dengan selector tetap bisa, tapi
    lewat tipe itu. Nama (id, kelas, `Aria`, `Data`) tetap teks yang
    dicek, karena ia nama, bukan selector.
  - Karena selector bertipe tidak bisa berisi " in ", `at(Find(s), state)`
    ditulis `q("s in this")` tanpa pengecualian (usulan (B)), dan semua
    konstruktor `Htmx.target` berlaku di `at`.
  - Dikerjakan di tugas baru T245, sebelum T232.
- **Status:** diputuskan (Damaera, 2026-11-27); T244 selesai, selector
  bertipe dan `Find` di `at` di T245

## [2026-11-27] D195. Bentuk selector CSS bertipe di `Htmx` (T245)
- **Konteks:** D194 memutuskan bahwa `Htmx` tidak menerima selector CSS
  sebagai string: satu tipe selector bertipe menggantikan string di
  `Closest`, `Find`, `Next`, `Previous`, `select`, `~select` di `status`,
  `Response.reselect`, `Targets.all` dan `Live.take(~among)`, dan
  `Selector(string)` dibatalkan. Bentuk persisnya diusulkan T245. (`partial`
  tidak punya `~select`; ia hanya menerima `target`, jadi ikut berubah
  lewat `target`.)
- **Yang dibaca (2026-11-27):** `dist/htmx.js`, `dist/ext/hx-live.js` dan
  `dist/ext/hx-targets.js` 4.0.2 dari jsDelivr.
  - Nilai target (`hx-target`, `hx-include`, `hx-indicator`, `hx-targets`
    lewat `htmx.findAll`, `HX-Retarget`) dibaca `#findAllExt`: dipotong di
    koma tingkat atas (`HCON.split`, yang tidak membaca escape CSS, jadi
    `.a\,b` ikut terpotong), lalu tiap bagian dicek apakah diawali
    `closest `, `find `, `findAll `, `next `, `previous `, atau sama
    dengan `this`, `body`, `document`, `window`, `host`; sisanya digabung
    lagi dengan koma untuk `querySelectorAll`. Jadi `closest a, b` berarti
    `closest a` ditambah semua `b` di halaman.
  - `hx-sync` memotong selector-nya di titik dua terakhir.
  - `hx-select`, `HX-Reselect`, `select` di `hx-status` dan `take(name,
    scope)` di hx-live memakai `querySelectorAll` langsung: selector CSS
    biasa, tanpa kata htmx.
  - `q()` hx-live mencocokkan `^(.+)\s+in\s+(.+)$` lebih dulu (rakus, jadi
    `" in "` terakhir yang dipakai), lalu `^(next|previous|closest|first|
    last)\s+(.+)$`; `" in "` di dalam selector setelah `closest` akan
    salah baca.
- **Pertanyaan dan opsi:**
  - **(a) Tempat dan bentuk tipe.**
    - (A) Modul `Htmx.Css` dengan variant `Htmx.Css.t` (konstruktor publik,
      bisa di-`switch`, punya Eq, seperti `Htmx.target` dan
      `Htmx.Live.state`).
    - (B) Modul bawaan baru `Css` (`lib/hex/Css.hex`), dengan variant yang
      sama: lebih pendek (`Htmx.Closest(Css.Tag("li"))`) dan bisa dipakai
      di luar htmx (misalnya test halaman D188), tetapi menambah modul di
      spec stdlib §2, dan modul `Css` milik pengguna menutupnya (D144).
    - (C) Tipe `opaque` dengan fungsi pembangun (`Css.tag("li")`,
      `Css.inside(a, b)`): nama dicek saat dibangun, tetapi tidak bisa di-
      `switch`, dan `hex html-to-hex` serta pesan error menulis panggilan
      fungsi, bukan nilai.
  - **(b) Konstruktor** (berlaku untuk (A) dan (B)):
    ```hex
    pub type rec t =
      | Tag(string)                  // li, my-card
      | Class(string)                // .alert
      | Id(string)                   // #main
      | Attribute(string)            // [disabled]
      | AttributeIs(string, string)  // [name="csrf"]
      | And(array<t>)                // form.search: semuanya sekaligus
      | Descendant(t, t)             // nav a: urutan seperti CSS
      | Child(t, t)                  // ul > li
      | Any(array<t>)                // .a, #b: salah satunya
    ```
    `Attr` tidak dipakai sebagai nama konstruktor karena bertabrakan
    dengan modul `Attr`.
  - **(c) Elemen.** (A) Nama yang dicek, `Tag(string)`: huruf, lalu huruf,
    angka dan `-`, seperti `Html.node`; yang lain panic saat render. (B)
    Variant tag HTML (`Css.Li`, `Css.Form`, ... dan `Custom(string)`):
    sekitar 110 konstruktor yang terpisah dari daftar fungsi di
    `Html.hex` (di sana elemen adalah fungsi, bukan tipe), dan tetap perlu
    `Custom` untuk custom element. D194 menyebut nama tetap teks yang
    dicek.
  - **(d) Pseudo-class** (`:checked`, `:not(...)`, `:first-child`). (A)
    Tidak sekarang: D194 tidak menyebutnya, plan T245 membiarkannya
    `Attr.custom` di `hex html-to-hex`, dan bisa ditambah lewat keputusan
    baru kalau T232 memerlukannya. (B) Sebagian kecil sekarang (`Not(t)`,
    `Checked`, `Disabled`, `FirstChild`, `LastChild`).
  - **(e) Pengganti `Selector(string)` di `Htmx.target`.** (A)
    `Matches(Css.t)`: semua elemen yang cocok di halaman (htmx memakai yang
    pertama untuk `hx-target`, semua untuk `hx-targets`). (B) `All(Css.t)`.
    (C) `Query(Css.t)`. Nama `Css` tidak bisa karena sama dengan modulnya.
    `Id(string)` tetap ada sebagai jalan pendek untuk `Matches(Css.Id(_))`.
- **Usulan:** (a) A, (b) seperti di atas, (c) A, (d) A, (e) A. Lalu:
  - **Render dan escape.** Kelas, id, nama atribut dan nilai atribut tidak
    boleh kosong (nilai atribut boleh), dan kelas serta id tanpa spasi
    (HTML memisah kelas dengan spasi); selain itu semua karakter boleh dan
    di-escape: huruf ASCII, angka, `-`, `_` dan karakter non-ASCII ditulis
    apa adanya, karakter lain menjadi escape heksadesimal CSS (`:` menjadi
    `\3a`, spasi di nilai atribut `\20`), dengan spasi penutup hanya bila
    karakter berikutnya digit heksadesimal atau escape-nya di akhir nama;
    angka di awal nama (atau `-` lalu angka) juga di-escape, seperti
    `CSS.escape`. Escape heksadesimal dipilih, bukan `\:`, karena htmx
    memotong target di koma dan `hx-sync` di titik dua tanpa membaca
    escape: hasilnya tidak pernah berisi koma, titik dua, kutip, kurung
    atau `" in "` di luar yang ditulis struktur selector sendiri. Nilai
    atribut ditulis dalam kutip ganda (`[name="csrf"]`). Jadi kelas
    Tailwind bisa: `md:flex` menjadi `.md\3a flex` dan `w-1/2` menjadi
    `.w-1\2f 2`.
  - **Gabungan.** `And` menulis `Tag`-nya lebih dulu (`form.search`), dan
    `Any` di tingkat atas `a, b`. Di dalam `And`, `Descendant`, `Child`,
    dan setelah `closest`, `find`, `next`, `previous`, sebuah `Any` (dan
    di `And` sebuah `Descendant` atau `Child`) ditulis `:is(...)`, karena
    htmx memotong target di koma tingkat atas dan CSS tidak punya
    gabungan lain; `HCON.split` tidak memotong di dalam kurung. `And([])`
    dan `Any([])` panic saat render.
  - **Di `q()` hx-live** semua bentuk masuk lewat `Json.print`, jadi `\`
    escape tertulis `\\` di string JS. `at(Find(s), st)` ditulis
    `q("s in this")` (D194), `Matches(s)` ditulis `q("s")`, `Closest`,
    `Next` dan `Previous` dengan kata htmx-nya; karena escape tidak
    menghasilkan `" in "`, bacaan `q()` tetap benar. Satu-satunya jalan
    `" in "` adalah elemen bernama `in` di dalam `Descendant`, yang
    ditulis `\69n` (bukan elemen HTML, tapi tetap benar).
  - **Error tipe.** Checker memberi bantuan saat sebuah `string` diberikan
    di tempat `Htmx.Css.t` atau `Htmx.target`: "Htmx takes no CSS selector
    as a string (D194)", dengan bentuk bertipe dari string itu kalau ia
    literal yang bisa dibaca (misalnya `Htmx.Css.Tag("form")` untuk
    `"form"`). Pembaca selector kecil itu ada di `hex-types` dan dipakai
    juga oleh `hex html-to-hex`, jadi keduanya membaca selector dengan cara
    yang sama.
  - **`hex html-to-hex`** menulis selector CSS di `hx-target`,
    `hx-indicator`, `hx-include`, `hx-targets`, `hx-sync`, `hx-select` dan
    `take(..., among)` sebagai `Htmx.Css`; selector yang tidak bisa dibaca
    (pseudo-class, `*`, `~`, `+`, `[a^=b]`, escape) tetap `Attr.custom`.
- **Contoh sebelum dan sesudah:**
  ```hex
  // sebelum (T244)
  Htmx.include_(Htmx.Closest("form"))
  Htmx.Targets.all(Htmx.Selector(".alert"))
  Htmx.select(".row")
  Htmx.status("4xx", ~target=Htmx.Closest("li"), ~select=".error")
  Htmx.sync(Htmx.Selector("form.search"), Htmx.Abort)
  Htmx.Response.reselect(res, "#main")
  Htmx.Live.take(~on=Htmx.Click, active, ~among=".tab")
  Htmx.Live.at(Htmx.Find(".count"), Htmx.Live.Data("n"))  // panic

  // sesudah (usulan)
  Htmx.include_(Htmx.Closest(Htmx.Css.Tag("form")))        // closest form
  Htmx.Targets.all(Htmx.Matches(Htmx.Css.Class("alert")))   // .alert
  Htmx.select(Htmx.Css.Class("row"))                        // .row
  Htmx.status(
    "4xx",
    ~target=Htmx.Closest(Htmx.Css.Tag("li")),
    ~select=Htmx.Css.Class("error"),
  )
  let search = Htmx.Css.And([Htmx.Css.Tag("form"), Htmx.Css.Class("search")])
  Htmx.sync(Htmx.Matches(search), Htmx.Abort)               // form.search:abort
  Htmx.Response.reselect(res, Htmx.Css.Id("main"))          // #main
  Htmx.Live.take(~on=Htmx.Click, active, ~among=Htmx.Css.Class("tab"))
  Htmx.Live.at(Htmx.Find(Htmx.Css.Class("count")), Htmx.Live.Data("n"))
  // :text="q(\".count in this\").data.n"

  // dengan `open Htmx`
  include_(Closest(Css.Tag("form")))
  let csrf = Css.Any([Css.AttributeIs("name", "csrf"), Css.Id("token")])
  include_(Matches(csrf))                                   // [name="csrf"], #token
  target(Matches(Css.Child(Css.Class("alert"), Css.Tag("p"))))  // .alert > p
  Targets.all(Find(Css.Descendant(Css.Tag("nav"), Css.Tag("a"))))  // find nav a
  ```
- **Keputusan (Damaera, 2026-11-27):**
  - Selector bertipe, bukan string bebas, di modul `Htmx.Css` (opsi (a) A).
    Damaera bertanya mana yang lebih baik; jawabannya bertipe: salah ketik
    di string baru ketahuan di browser, dan escape (koma, titik dua,
    `" in "`) harus diingat pengguna. Jalan keluar untuk selector yang
    tidak tercakup tetap `Attr.custom`.
  - Elemen sebagai variant tag HTML (opsi (c) B), **datar** di `Css.t`:
    `Htmx.Css.Form`, `Htmx.Css.Li`, bukan `Tag(string)` atau
    `Tag(Css.Form)`. Daftarnya adalah elemen yang punya fungsi di
    `Html.hex`, ditambah `Custom(name)` untuk custom element (namanya wajib
    berisi `-`, seperti aturan HTML); sebuah test mencocokkan daftar itu
    dengan `Html.hex` ke dua arah. Konstruktor bernama sama dengan modul
    (`Form`, `Option`, `Map`, `Html`) sudah dicoba dan tidak bentrok.
    Karena tidak ada tag bernama `in`, catatan `\69n` di usulan gugur.
  - Pseudo-class bertipe, tetapi tidak di T245 (opsi (d) A): ditambah
    lewat keputusan baru kalau T232 membutuhkannya.
  - `Matches(Css.t)` menggantikan `Selector(string)` (opsi (e) A).
  - Sisanya sesuai usulan: konstruktor (b) tanpa `Tag(string)`, escape
    heksadesimal, `:is(...)` untuk gabungan, `q("s in this")`, bantuan di
    error tipe, dan `hex html-to-hex`.
- **Dikerjakan di T245 (2026-11-27):** sesuai keputusan di atas. Satu
  tambahan kecil dari usulan: `hex html-to-hex` (lewat `hex_types::css`)
  juga membaca escape CSS, jadi selector yang ditulis `Htmx.Css` sendiri
  (`.md\3a flex`) terbaca balik; pseudo-class, `*`, `+`, `~` dan operator
  atribut lain tetap `Attr.custom`.
- **Status:** diputuskan (Damaera, 2026-11-27); T245 selesai

## [2026-11-27] D196. Rincian `hex dev` me-reload browser (T178)
- **Konteks:** overview.md: `hex dev` membangun ulang dengan Cranelift dan
  me-restart program di setiap save, state di memori mulai baru, dan
  "browser pages served by the program reload automatically"; reference.md:
  tanpa hot code swapping. Plan T178: endpoint SSE di build debug,
  disuntikkan ke halaman `Http.html`, browser reload setelah rebuild.
  Spec tidak menyebut cara program tahu ia dijalankan `hex dev`, di mana
  endpoint hidup, atau bentuk skripnya. Yang ada sekarang (dibaca
  2026-11-27):
  - `hex dev` (`crates/hex-cli/src/dev.rs`) memantau file, lalu
    `restart()`: membunuh anak proses, membangun dengan `Opt::None`
    (Cranelift) dan menjalankan binary-nya. Ia sendiri tidak pernah
    berhenti di antara rebuild.
  - `Http.html(page)` hanya menaruh `Body.Html(page)` (`Html.t`, sebuah
    pohon) di respons; `Http.reply` (satu-satunya jalan `Http.serve`;
    `Http.test` tidak lewat sini) merendernya ke koneksi bagian demi
    bagian (±16 KB, dipotong di mana saja, jadi `</body>` bisa terbelah
    antarbagian) dan dikompres kalau `~compress`.
  - Runtime sudah membaca beberapa variabel lingkungan di semua build
    (`HEX_STATS`, `HEX_PROF`, `HEX_LEAK_CHECK`); build `--release`
    memakai runtime yang sama dan tidak punya penanda sendiri.
  - Server HTTP runtime menahan satu task hijau per koneksi; tidak ada
    jalan bagi program untuk menahan koneksi tanpa akhir selain
    `Body.Stream`, yang menunggu T213.
- **Pertanyaan dan opsi:**
  - **(a) Bagaimana program tahu.**
    - (A) Variabel lingkungan yang diset `hex dev` pada program yang ia
      jalankan (`HEX_DEV_RELOAD=<url>`), dibaca `Http.hex` lewat `Env.get`.
      Tanpa variabel itu (build biasa, `--release`, `hex test`, dijalankan
      dengan tangan) tidak ada yang disuntikkan. Sesuai kebiasaan
      `HEX_STATS` dan `HEX_PROF`.
    - (B) Penanda saat build: `hex dev` memberi flag ke compiler yang
      menaruh konstanta di binary. Binary `hex dev` berbeda dari `hex
      build`, flag harus lewat build cache dan kedua backend, dan binary
      itu tidak bisa dijalankan dengan tangan tanpa skrip.
  - **(b) Di mana endpoint SSE hidup.**
    - (A) Di `hex dev` sendiri, server kecil dengan `std` (thread per
      koneksi) di port acak pada `127.0.0.1`, yang diberikan ke program
      lewat variabel (a). Koneksi SSE bertahan selama rebuild karena `hex
      dev` tidak berhenti. Program tidak punya endpoint sama sekali, jadi
      tidak ada yang bisa bocor ke build lain, dan runtime tidak disentuh
      (tidak ada SSE yang mendahului T213). Kirim `Access-Control-Allow-
      Origin: *` karena port-nya lain dari halaman. Kekurangannya: `hex
      dev` mengirim "reload" saat program baru **dijalankan**, bukan saat
      program sudah mendengarkan; skrip menutupnya dengan menunggu
      sampai halaman yang sama menjawab (`fetch` HEAD dengan jeda 150 ms;
      jawaban apa pun, termasuk 404 atau 405, berarti server hidup)
      sebelum `location.reload()`. Tidak jalan bila browser ada di mesin
      lain dari `hex dev` (container, VM): port loopback tidak terlihat;
      bisa ditambah nanti.
    - (B) Di program, di jalur runtime server (mis. `/__hex/dev`), yang
      menahan koneksi dan mengirim id build. Program di-restart tiap
      rebuild, jadi koneksi putus dan `EventSource` menyambung lagi; skrip
      reload kalau id-nya lain. Tepat waktunya (hanya tersambung bila
      program sudah mendengarkan) dan sama port-nya dengan halaman, tetapi
      butuh tulisan baru di server runtime (menahan koneksi tanpa akhir
      lewat task hijau, keepalive, menutupnya saat shutdown agar tidak
      menunda 10 detik, tidak ada di HTTP/2), memakai Cranelift dan LLVM
      sama-sama, dan mendahului T213; endpoint ada di semua binary yang
      dikirim, hanya dimatikan oleh variabel.
  - **(c) Bentuk skrip dan jalur.** Skrip inline kecil, tanpa htmx dan tanpa
    dependency. Dengan (b) A:
    ```html
    <script>(()=>{const u="http://127.0.0.1:PORT/events?build=ID";
    const go=()=>fetch(location.href,{method:"HEAD",cache:"no-store"})
    .then(()=>location.reload(),()=>setTimeout(go,150));
    new EventSource(u).onmessage=e=>{if(e.data==="reload")go()}})()</script>
    ```
    `hex dev` memberi tiap build nomor (`ID`, naik tiap program dijalankan)
    lewat variabel; saat satu koneksi datang dengan `build` yang bukan
    nomor sekarang (halaman dari program lama yang tersambung lambat),
    `hex dev` langsung mengirim `reload`; kalau sama, koneksi ditahan dan
    `reload` dikirim ke semuanya tiap program baru dijalankan. Tidak ada
    `reload` saat build gagal; yang berikutnya yang berhasil mengirimnya.
  - **(d) Tempat penyuntikan.**
    - (A) Di pohon `Html.t` dalam `Http.reply`: kalau isi respons adalah
      elemen `html` yang punya anak `body`, skrip menjadi anak terakhir
      `body`. Persis sebelum `</body>`, aman untuk streaming dan
      kompresi (tidak ada pencarian teks), dan fragmen (balasan htmx,
      `Http.html(Html.div(...))`) tidak disentuh, sebagaimana mestinya.
      Halaman `html` tanpa `body` tidak mendapat skrip. `Http.test` tidak
      pernah menyuntikkan.
    - (B) Di aliran teks, mencari `</body>` di bagian, atau menambahkan
      skrip setelah akhir halaman: bisa salah di fragmen dan bagian yang
      memotong tag.
- **Usulan:** (a) A, (b) A, (c) seperti di atas, (d) A. Tanpa API publik
  baru dan tanpa perubahan runtime Rust; `--release` tidak punya endpoint
  karena tidak ada endpoint di program mana pun, dan tidak menyuntikkan
  karena variabelnya tidak ada kecuali `hex dev` yang menaruhnya (binary
  `--release` yang dijalankan dengan variabel itu diset dengan tangan
  akan menyuntikkan; ini pilihan sengaja, bukan jalan masuk dari luar).
  Test: e2e `hex dev` pada contoh `Http.serve` kecil (skrip ada, ubah teks,
  `events` memberi `reload`, halaman baru berisi teks baru), build biasa
  dan `--release` tanpa variabel tanpa skrip, `Http.test` tanpa skrip,
  fragmen tanpa skrip; waktu rebuild dicatat di plan.
- **Keputusan (Damaera, 2026-11-27):** sesuai usulan: (a) A, (b) A,
  (c) seperti di atas, (d) A. Endpoint di `hex dev` lewat
  `HEX_DEV_RELOAD`, skrip di pohon `Html.t`.
- **Dikerjakan di T178 (2026-11-27):** sesuai keputusan di atas.
  Tambahan kecil dari usulan: `hex dev` mencetak `hex dev: built in N ms`
  tiap build berhasil (dipakai test untuk mencatat waktu rebuild), dan
  tanpa port bebas ia tetap berjalan tanpa reload, dengan satu baris
  peringatan. Pemeriksaan di browser sungguhan (panel browser Claude,
  `localhost` ke `127.0.0.1` lintas origin) lolos.
- **Status:** diputuskan (Damaera, 2026-11-27); T178 selesai

## [2026-11-27] D197. Bentuk `Http.Cookie` dan cookie bertanda tangan (T212)
- **Konteks:** D135 (b) memutuskan hanya cookie bertanda tangan, tanpa helper
  session. Spec `stdlib.md` §5 hanya berkata: `Http.Cookie` membaca cookie
  request dan memasangnya di respons (`Http.Cookie.set(res, name, value,
  ~maxAge, ~path, ~sameSite, ...)`, `Http.Cookie.delete`), `HttpOnly` dan
  `SameSite=Lax` kalau tidak diminta lain; cookie bertanda tangan membawa
  HMAC dengan kunci dari lingkungan, dan nilai yang berubah ditolak. Plan
  T212 menambahkan `~domain`, `~secure`, `~httpOnly`. Yang tidak dijawab:
  - Yang ada di kode (diperiksa 2026-11-27): `response` adalah record dan
    `headers` buram dengan `set-cookie` yang tetap satu per nilai di
    `Headers.entries`; `Crypto.hmacSha256`, `Crypto.equal` (waktu
    konstan), `Bytes.toBase64(~alphabet=Base64Url, ~omitPadding=true)`,
    `Url.encodeURIComponent` dan `decodeURIComponent`, `Env.get` dan
    `Env.withVars` (untuk test), `Duration`.
  - `examples/m5/links` sekarang membaca cookie dengan `String.split` dan
    menandatangani token dengan `Session` buatan sendiri (nilai + waktu
    kedaluwarsa + HMAC), dengan kunci acak per proses (`Crypto.randomBytes`).
  - T217 (CSRF) dan T232 (`model` komponen) memakai kunci yang sama, jadi
    kunci dan tanda tangannya harus bisa dipakai tanpa cookie.
- **Yang perlu diputuskan:**
  - **(a) Kunci, `Env`, dan kunci lama.**
    - (A) Tipe buram `Http.Cookie.key`. `Http.Cookie.key(secret: bytes,
      ~previous: array<bytes>=[]): result<key, cookieError>` (kunci kurang
      dari 32 byte adalah `Error(WeakKey)`), dan `Http.Cookie.keyFromEnv(
      ~name="HEX_COOKIE_KEY"): result<key, cookieError>`: teks variabel
      dibaca sebagai byte UTF-8; boleh beberapa kunci dipisah koma, yang
      pertama menandatangani dan semuanya memeriksa (rotasi: kunci baru di
      depan, yang lama di belakang, dibuang kalau cookie lama sudah
      kedaluwarsa). Variabel tidak ada adalah `Error(MissingKey(name))`;
      program yang memakai `?` di `main` berhenti saat start dengan pesan
      yang menyebut nama variabelnya, sedangkan test memakai `key(...)`
      atau `Env.withVars`.
    - (B) Sama, tetapi `keyFromEnv` panic saat variabel tidak ada atau
      lemah (gagal di start, tanpa `?`), dan tanpa rotasi: satu kunci.
    - (C) Tanpa tipe kunci: setiap fungsi menerima `~key: bytes` dan
      pemanggil membaca `Env` sendiri (seperti `Session` di links);
      paling sedikit kode, tetapi tiap pemakai (T217, T232) menulis
      ulang pemeriksaan panjang dan rotasi.
  - **(b) Format nilai bertanda tangan.**
    - (A) `exp.nilai.tanda`: `nilai` di-encode seperti cookie biasa (tanpa
      `;`, spasi, koma; titik boleh), `tanda` adalah HMAC-SHA-256 base64url
      tanpa padding atas `konteks`, newline dan `exp.nilai`, dengan konteks
      `cookie/<nama>` (cookie yang dipindah ke nama lain ditolak). `exp`
      adalah detik Unix kedaluwarsa dari `~maxAge`, atau kosong bila tidak
      ada `~maxAge`. Cookie yang lewat `exp` ditolak di server, bukan
      hanya oleh browser (`getSigned(~now=?)` untuk test), jadi cookie
      lama yang dicuri tidak berlaku selamanya. Ini yang dulu dikerjakan
      `Session`, sehingga `Session` di links dihapus.
    - (B) `nilai.tanda` saja, tanpa kedaluwarsa di dalamnya (hanya
      `Max-Age` di browser); aplikasi yang butuh kedaluwarsa menaruhnya di
      nilainya, dan `Session` di links tetap.
    - Untuk T217 dan T232: `Http.Cookie.sign(key, ~context, text): string`
      dan `unsign(key, ~context, text): option<string>` publik (konteks
      lain, mis. `component/<nama>`, supaya tanda satu pemakaian tidak
      berlaku di yang lain), dan `getSigned` serta `setSigned` dibuat
      dari keduanya.
  - **(c) Nama dan tipe fungsi** (gaya JS, D92: yang di JS `undefined`
    menjadi `option`):
    - (A) `Http.Cookie.all(req): Map<string, string>` (nilai di-decode,
      nama yang sama: yang pertama), `get(req, name): option<string>`,
      `getSigned(req, key, name): option<string>` (hilang, diubah,
      kunci lain, atau kedaluwarsa semuanya `None`; tidak ada alasan yang
      bocor), `set(res, name, value, ~maxAge=?, ~path="/", ~domain=?,
      ~sameSite=Lax, ~secure=false, ~httpOnly=true): response` (nilai
      lewat `Url.encodeURIComponent`, seperti paket `cookie`), `setSigned(
      res, key, name, value, ...sama)` dan `delete(res, name, ~path="/",
      ~domain=?): response` (`Max-Age=0` dan `Expires` di masa lalu).
      `~maxAge` bertipe `Duration.t` (di JS: detik di `cookie`, milidetik
      di Express). Memasang nama, path dan domain yang sama dua kali di
      satu respons mengganti header yang lebih dulu; nama beda
      ditambahkan, satu header `set-cookie` untuk tiap cookie.
    - (B) Sama, tetapi `getSigned` memberi `result<string, cookieError>`
      dengan `Missing`, `BadSignature`, `Expired`, supaya log bisa
      membedakan.
  - **(d) `~sameSite` dan validasi.**
    - (A) `type sameSite = Lax | Strict | CrossSite` (`CrossSite` untuk
      `SameSite=None`; `None` bentrok dengan `option`). Kesalahan
      pemrogram adalah panic, seperti nama di `Htmx`: nama bukan token
      RFC 6265, `CrossSite` tanpa `~secure=true`, awalan `__Host-` tanpa
      `~secure=true`, `Path=/` dan tanpa `~domain` (juga `__Secure-`
      tanpa `~secure`), `~maxAge` negatif, `;`, koma, spasi atau
      karakter kontrol di `~path` dan `~domain`. Nilai tidak pernah salah
      karena di-encode. `~secure` bawaannya `false` (spec: hanya
      `HttpOnly` dan `SameSite=Lax` yang bawaan; `Secure` di HTTP biasa
      membuat browser membuang cookie-nya); contoh dan T218 menyalakannya.
    - (B) Sama, tetapi `~secure=true` bawaannya (Chrome dan Firefox
      menerimanya di `localhost`, Safari tidak), dan kembaliannya
      `result<response, cookieError>` bukan panic.
- **Usulan:** (a) A, (b) A, (c) A, (d) A. Contoh `links` memakai `keyFromEnv`
  lewat `LINKS_COOKIE_KEY` (nama dipilih contohnya), dan jatuh ke kunci
  acak per proses kalau variabelnya tidak ada, seperti sekarang. Tidak ada
  perubahan runtime Rust, jadi `bench/check.sh` dan `scripts/linux.sh`
  tidak dijalankan. Test: snapshot header `set-cookie`, nilai yang
  dirusak, kunci yang diganti, kunci lama masih diterima, kedaluwarsa,
  cookie dipindah ke nama lain, beberapa cookie dalam satu respons,
  semua panic validasi, dan contoh doc tiap fungsi.
- **Keputusan (Damaera, 2026-11-28):** sesuai usulan: (a) A, (b) A, (c) A, (d) A.
- **Dikerjakan di T212 (2026-11-28):** sesuai keputusan. Tambahan kecil:
  `delete` menerima `~secure` (nama `__Host-` dan `__Secure-` tidak bisa
  dihapus tanpanya), `setSigned` dan `getSigned` menerima `~now` untuk test,
  `sign` panic bila konteksnya berisi newline (supaya konteks dan teks
  tidak bisa digeser), dan `Duration.nanoseconds` (`pub(package)`) dipakai
  untuk `~maxAge`. `Crypto.equal` sudah waktu-konstan, jadi dipakai langsung.
- **Status:** diputuskan (Damaera, 2026-11-28)

## [2026-11-28] D198. Turso sebagai engine SQLite kedua, untuk tulis bersamaan
- **Konteks:** Turso (tulis ulang SQLite dalam Rust, crate `turso`) punya
  tulis bersamaan lewat MVCC dan `BEGIN CONCURRENT`. Statusnya preview
  atau beta (Turso Cloud: early preview sejak 2026-08-03). `Sqlite` di
  Hex memakai SQLite C lewat `rusqlite` (D147), yang hanya punya satu
  penulis: di Hex penulis mengantre, tidak gagal. Tulis bersamaan tidak
  bisa dinyalakan di SQLite C; mengambilnya berarti memakai engine Turso.
- **Diputuskan (Damaera, 2026-11-28):** Turso masuk walaupun masih beta.
  Tujuan sesudahnya: database yang direplikasi, satu master dan beberapa
  replica baca, seperti rqlite atau dqlite tetapi di atas Turso.
- **Yang masih terbuka, bentuk masuknya:**
  - (a) **Modul bawaan baru `hex/turso`,** di samping `Sqlite`:
    `Turso.connect(url)`, `Turso.t = Sql.t<Turso.dialect>`. `Sqlite`
    tetap SQLite C. Sesuai D136 (driver resmi adalah bawaan) dan D140
    (driver dipilih di kode). Crate `turso` menjadi dependency
    `hex-runtime`, jadi ukuran binary yang tidak memakainya diukur dulu,
    seperti D147.
  - (b) Engine di bawah `Sqlite` diganti Turso. Semua program SQLite
    lalu berjalan di engine beta, dengan fitur SQLite yang belum ada di
    sana.
  - (c) Paket di luar compiler, lewat `[native]` dan `hex-ffi`
    (`Turso.Driver.connect`). Versinya bebas dari rilis compiler, tetapi
    scope `hex/` sudah tertutup (D136) dan `packages/` sudah dihapus
    (T226), jadi belum ada tempat resminya.
  - **Usulan:** (a), ditandai eksperimental di dokumennya.
  - **Dipilih (Damaera, 2026-11-28):** (a), modul `hex/turso`.
    Tugasnya T246 (percobaan dan rincian) dan T247 di fase F6b
    `docs/plan-m6.md`.
- **Yang diputuskan di T246, sebelum kode:**
  - konflik: transaksi bersamaan yang mengubah data yang sama membuat
    salah satunya gagal dan harus diulang. Bentuknya di `Sql` (kode di
    `Sql.Database`, atau konstruktor `sqlError` baru) dan apakah ada
    pembantu yang mengulang (`~retries`);
  - dialek `Query` (F6, sudah selesai): SQL-nya sama dengan SQLite,
    tipe tandanya berbeda, jadi `Query` harus mengenal `Turso.dialect`;
  - io: API Turso tidak memblokir, jadi mungkin bisa berjalan di
    scheduler Hex tanpa pool blocking. Diperiksa di tugasnya;
  - kapan: tugas sendiri dengan nomor baru di `docs/plan-m6.md`;
    urutannya terhadap F4 yang sedang berjalan ditanyakan.
- **Hasil percobaan T246 (2026-11-28):** macOS arm64. Program kecil di luar
  repo yang memakai crate `turso`, dan satu `turso.rs` sementara di
  `hex-runtime` yang dibuang lagi; tidak ada kode yang di-commit.
  - **Versi.** Rilis stabil terakhir 0.8.4, pra-rilis terakhir 0.9.0-pre.6
    (keduanya 2026-11-20; 0.8.3 diunduh 226 ribu kali, 0.9.0-pre.2 tiga
    ribu). Yang dipakai Hex berperilaku sama di keduanya: MVCC, `BEGIN
    CONCURRENT`, bentuk error dan hasil test di bawah. Bedanya: 0.9
    menaruh `sync` di balik fitur (0.8.4 selalu menyertakan
    `turso_sync_sdk_kit`), menambah fitur `simd` dan crate `turso_sqlite`,
    dan `Params::Named` memakai `Cow<'static, str>` (0.8.4: `String`).
  - **Fitur.** Bawaan 0.8.4: `mimalloc` dan `fts`; 0.9 menambah `simd`.
    `mimalloc` menjadikan mimalloc allocator global seluruh runtime;
    runtime sudah memakai mimalloc untuk objek Hex lewat `libmimalloc-sys`
    (T90) dan Rust-nya sendiri memakai allocator sistem; fitur itu tidak
    mengubah ukuran. `fts` (tantivy): +18,7 MB arsip macOS dan +222 KB di
    tiap binary Linux. `simd` (simsimd, fungsi jarak vektor): +0,2 MB
    arsip. `sync` (tokio, hyper, rustls) tidak dinyalakan.
  - **Ukuran** (byte; runtime `--release`, `CARGO_BUILD_JOBS=4`; program
    `examples/m1/hello.hex` dan satu program yang hanya membuka
    `Sqlite.connect("sqlite::memory:")` dan menjalankan `select 1`;
    "minimal" adalah `default-features = false`; program tidak
    menyebut `Turso`, jadi semua angka Turso adalah harga yang dibawa
    program yang tidak memakainya):

    | | tanpa Turso | 0.8.4 minimal | 0.9.0-pre.6 minimal | 0.9.0-pre.6 bawaan |
    |---|---|---|---|---|
    | hello, macOS, debug | 868.128 | 869.488 | 872.384 | 870.832 |
    | hello, macOS, `--release` | 850.464 | 851.856 | 854.752 | 853.184 |
    | hello, `--target aarch64-linux` | 835.344 | 1.471.888 | 1.562.576 | 1.784.720 |
    | program `Sqlite`, macOS, debug | 2.903.488 | 2.906.400 | 2.909.280 | 2.907.936 |
    | program `Sqlite`, macOS, `--release` | 2.902.288 | 2.905.184 | 2.908.096 | 2.906.736 |
    | program `Sqlite`, aarch64-linux | 2.632.416 | 3.268.320 | 3.359.072 | 3.581.024 |
    | `libhex_runtime.a`, macOS | 39.096.088 | 73.921.184 | 77.648.216 | 96.611.688 |
    | `libhex_runtime.a`, aarch64-linux | 52.161.946 | 104.242.192 | 110.092.280 | 136.235.024 |
    | build runtime macOS, dingin | | 89 s | 116 s | 167 s |
    | build runtime aarch64-linux, dingin | 44 s | 82 s | 99 s | 158 s |

    Sesudah build pertama crate-nya tersimpan: 20 s untuk runtime saja.
    Unduhan: 172 crate baru di `Cargo.lock` (213 menjadi 385), 17,4 MB
    (`turso_core` sendiri 2,8 MB; `fts` menambah tantivy, sekitar 3 MB).
  - **Yang dibawa program yang tidak memakai Turso.** Kodenya tidak:
    `.text` hello Linux 465.220 byte tanpa Turso dan 465.572 dengannya,
    dan di macOS hanya naik 1,4 sampai 4 KB (`-dead_strip`). Kenaikan di
    Linux seluruhnya `.gcc_except_table` (213 KB menjadi 935 KB): data
    tabel pengecualian yang tidak pernah dijalankan. Sebabnya, sejauh yang
    terlihat: `hex-runtime` satu codegen unit (T83) memakai instansiasi
    generik (`RawVec::grow_one`, `Arc::drop_slow`) yang ada di objek
    `turso_core`, linker mengambil objek itu, dan tiap objek punya satu
    section tabel pengecualian yang tidak bisa dipotong `--gc-sections`.
    Driver di crate sendiri (`hex-turso`) mencobanya: +610 KB, bukan +727
    KB, jadi bukan obat.
  - **Io.** API crate `turso` memakai `Future`, tetapi io bawaannya
    (`UnixIO`, juga di Linux; `io_uring` hanya lewat
    `Builder::with_io(IoBackend::IoUring)`) membaca, menulis dan `fsync`
    langsung di dalam `poll`: 205 panggilan (setup dan 200 `insert`) tidak
    sekali pun mengembalikan `Pending`. Jadi panggilannya memblokir
    thread-nya selama io, seperti `rusqlite`, dan scheduler Hex tidak
    punya apa-apa untuk ditunggu. `#[export(blocking)]` dengan `block_on`
    kecil (waker yang membangunkan thread) menjalankan semuanya.
  - **Tulis bersamaan.** `PRAGMA journal_mode = 'mvcc'` (tidak ada flag di
    `Builder`); tersimpan di header file, `connect` berikutnya langsung
    MVCC, dan `PRAGMA journal_mode = 'wal'` mengembalikannya tanpa
    kehilangan baris. Transaksi bersamaan: `BEGIN CONCURRENT`
    (`turso::transaction::TransactionBehavior::Concurrent`). Mode bawaan
    adalah WAL.
    - 8 thread kali 50 transaksi `insert` pada satu tabel: 400 dari 400
      berhasil tanpa satu error, 4,6 sampai 10 ms dengan `BEGIN
      CONCURRENT`, 59 sampai 107 ms dengan `BEGIN` di mode WAL
      (`busy_timeout` 10 s); 32 thread: 13,6 ms dan 185 ms.
    - Konflik ketahuan saat menulis, bukan saat commit: `UPDATE` pada baris
      yang diubah transaksi lain (belum commit, atau commit sesudah
      snapshot kita) gagal seketika dengan `turso::Error::Error("Write-write
      conflict")`, varian umum yang hanya bisa dikenali lewat teksnya.
      Mesinnya membatalkan transaksinya sendiri: `COMMIT` dan `ROLLBACK`
      sesudahnya menjawab "no transaction is active". Snapshot yang basi
      saat commit datang sebagai `Error::BusySnapshot` (juga untuk
      `CommitDependencyAborted`). `insert` ke baris berbeda tidak
      pernah bentrok.
    - Penghitung 8 thread kali 100 kenaikan pada satu baris, tiap kali satu
      transaksi `BEGIN CONCURRENT` yang diulang saat konflik: hasil 800
      tepat, 4.804 pengulangan, 53 ms.
    - `BEGIN` biasa di mode MVCC dan penulis kedua, tanpa `busy_timeout`:
      `Error::Busy("database is locked")` seketika. Pernyataan tunggal di luar transaksi (autocommit)
      pada 8 thread yang mengubah baris yang sama: tanpa `busy_timeout`
      688 dari 800 gagal dengan `Busy`; dengan `busy_timeout` 5 s semua 800
      berhasil, bergiliran. Pernyataan tunggal tidak pernah memberi konflik.
    - Pembaca tetap melihat snapshot-nya sesudah transaksi lain commit.
      DDL di dalam `BEGIN CONCURRENT` jalan.
  - **Test `Sqlite` terhadap Turso.** `lib/hex/Sqlite.hex` tidak diubah;
    `sqlite.rs` diganti sementara dengan driver Turso yang memakai ekspor
    dan tipe yang sama (kumpulan koneksi sederhana, `busy_timeout` 5 s,
    `foreign_keys = ON`). `sqlite_driver_runs_statements` (CRUD, nama
    argumen, kode error, `batch`, `transaction`, delapan task menulis satu
    file, 400 baris) sama dengan keluaran yang dituju kecuali dua baris, di
    mode WAL dan MVCC:
    - argumen kurang: `select ?` tanpa argumen mengembalikan `NULL`, bukan
      `SQLITE_RANGE`. `turso::Statement` tidak punya `parameters_count`;
      `turso_sdk_kit::rsapi::TursoStatement` punya;
    - file di folder yang tidak ada: pesannya "I/O error (open): entity not
      found" tanpa `SQLITE_CANTOPEN` (`Error::IoError(kind, op)`; kodenya
      bisa diturunkan dari `kind`).
    Selisih lain yang ditemukan: kode error hanya kategori
    (`Constraint`, `Error`, `Busy`, ...), tanpa kode lanjutan; driver
    menurunkan `SQLITE_CONSTRAINT_UNIQUE`, `_NOTNULL`, `_FOREIGNKEY`,
    `_CHECK` dari teks pesannya. `WITHOUT ROWID` dan `VACUUM` menjawab
    "experimental" kecuali dinyalakan lewat `Builder::experimental_*`;
    `PRAGMA foreign_keys` mati di awal seperti SQLite, dan kalau
    dinyalakan, `references`, `on delete cascade`, dan `PRAGMA
    foreign_key_check` bekerja (migration `beginMigration` bisa dibuat);
    trigger, `STRICT`, view, `ALTER TABLE ADD COLUMN`, index,
    `RETURNING`, JSON jalan (`sqlite_version()` 3.50.4). `:memory:`
    dipakai bersama semua koneksi satu `Database` (di SQLite C tiap
    koneksi database sendiri), jadi tidak perlu batas satu koneksi. File
    mode WAL terbaca `sqlite3` 3.51; file mode MVCC tidak ("file is not a
    database"). Tidak diuji: Linux (`scripts/linux.sh`) dan test lain
    `Sqlite` di `crates/hex-cli/tests/db.rs`; itu bagian T247.
  - **Yang diajukan:**
    - (P1) **Versi dan fitur.** (a) 0.8.4, `=0.8.4`, `default-features =
      false`; (b) 0.9.0-pre.6, sama; (c) 0.9.0-pre.6 dengan fitur
      bawaan. **Usulan:** (a): rilis bertanda stabil dan yang dipakai
      banyak orang, 90 KB lebih kecil di hello Linux dan 3,7 MB di
      arsip, tanpa `simd`; naik ke 0.9 nanti hanya mengganti satu nomor
      dan satu baris `Params::Named`.
    - (P2) **Crate yang dipakai driver.** (a) `turso` (API yang didukung
      Turso), dengan penghitung placeholder sendiri (`?`, `?N`, `:n`,
      `@n`, `$n`; tanda kutip dan komentar dilewati) untuk
      `SQLITE_RANGE`; (b) `turso_sdk_kit::rsapi` langsung: tanpa
      `Future` dan `block_on`, ada `parameters_count`, tetapi lapisan
      yang dimaksudkan untuk binding bahasa lain dan lebih sedikit
      dokumentasinya. **Usulan:** (a).
    - (P3) **Io.** (a) `#[export(blocking)]` dan `block_on` kecil, seperti
      `Sqlite`; (b) di scheduler Hex dengan `IO` buatan sendiri lewat
      `Builder::with_io_impl` (pekerjaan besar, untuk fase replikasi di
      M7, D312, kalau replikasi memerlukannya). **Usulan:** (a).
    - (P4) **Mode.** (a) `Turso.connect(url)` menyalakan MVCC; `begin` =
      `BEGIN CONCURRENT`; pernyataan di luar transaksi menunggu lewat
      `busy_timeout` 5 s; (b) seperti (a) dengan `~mvcc=false` untuk mode
      WAL (file terbaca `sqlite3`; `begin` = `BEGIN IMMEDIATE` dan
      perlu antrean penulis seperti `Sqlite`); (c) MVCC hanya kalau
      diminta. **Usulan:** (a): tanpa MVCC `Turso` tidak punya alasan ada,
      dan satu mode berarti satu perilaku untuk diuji; file lama mode WAL
      beralih ke MVCC (bisa dikembalikan dengan pragma, tetapi tidak
      terbaca `sqlite3` selama MVCC), dan itu ditulis di dokumennya.
    - (P5) **Bentuk konflik di `Sql`.** (a) tanpa konstruktor baru:
      `Sql.Database({code: "SQLITE_BUSY_SNAPSHOT", message})` untuk
      konflik tulis dan snapshot basi, ditambah `Sql.isConflict(e):
      bool` (juga `40001` dan `40P01` Postgres); (b) konstruktor baru
      `Sql.Conflict(string)`. **Usulan:** (a): (b) membuat setiap
      `switch` atas `sqlError` di program pengguna tidak lengkap, dan
      `isConflict` sekaligus memberi Postgres pembantu yang sama.
      Pengenalan konflik tulis memakai teks "Write-write conflict" (varian
      umum di crate); satu test menguncinya, supaya pembaruan crate yang
      mengubah teksnya gagal di test.
    - (P6) **Pengulangan.** (a) `Sql.transaction(db, f, ~retries=0)`: kalau
      transaksi berakhir dengan konflik, `f` dijalankan lagi di transaksi
      baru, paling banyak `retries` kali, dengan tidur pendek yang
      membesar; supaya terlihat walau `f` memberi `Error` (mesin sudah
      membatalkan transaksinya), `finish` di driver Turso mengembalikan
      konflik itu, dan `transaction` memberi `Error(Database(...))`
      terluar; `f` bisa jalan beberapa kali, jadi efek di luar transaksi
      tidak ikut diulang; (b) fungsi terpisah (`Sql.retry`), `transaction`
      tidak berubah; (c) tanpa pembantu, dokumen menunjukkan
      lingkarannya. **Usulan:** (a), bawaan 0: tanpa `~retries`
      perilaku hari ini tidak berubah.
    - (P7) **`Query` dan dialek.** (a) `Turso.dialect` sendiri
      (`Turso.t = Sql.t<dialect>`), `db.dialect` tetap `"sqlite"` supaya
      SQL yang dibuat sama, dan `Turso.schema` di samping
      `Sqlite.schema`; compiler mengenalinya di tempat yang sekarang
      menyebut `Sqlite` (`hex-codegen/src/lower/query.rs`,
      `hex-types/src/check/schema.rs`, `resolve.rs`, `stdlib.rs`,
      `hex-cli/src/db.rs`); (b) `Turso.t = Sqlite.t`: tidak ada yang
      diubah di compiler, tetapi `Sqlite.schema` dan `Query.migrate` tidak
      membedakan keduanya. **Usulan:** (a), seperti catatan D198.
    - (P8) **Ukuran di Linux.** (a) diterima: +0,6 sampai 0,7 MB di tiap
      binary Linux, termasuk yang tidak menyebut `Turso` (hello 0,84 menjadi
      1,47 MB), dan tidak ada di macOS; ditulis di dokumen; (b) `Turso`
      di pustaka statis sendiri yang di-link hanya kalau terjangkau (D147
      (b)): aturan link baru di `hex build`, `hex test` dan `hex dev`;
      (c) diterima dulu, dan di T247 dicoba satu jam mengecilkannya
      (misalnya codegen unit `turso_core` lebih banyak) sebelum memilih
      (b). **Usulan:** (a): isinya data yang tidak pernah dijalankan,
      dan (b) tambahan besar untuk 0,6 MB.
  - **Dipilih (Damaera, 2026-11-28):** P1 (a), P2 (a), P3 (a), P5 (a), P6
    (a), P7 (a) dan P8 (a), semuanya seperti usulan. **P4: (b)**, bukan
    usulan (a): MVCC bawaan, dan `Turso.connect(url, ~mvcc=false)` untuk
    mode WAL. Akibatnya untuk T247:
    - `connect` menerima `~mvcc` (bawaan `true`); di mode WAL file
      terbaca `sqlite3` dan `begin` = `BEGIN IMMEDIATE`, dengan antrean
      penulis dan `WRITE_WAIT` seperti `Sqlite` (di WAL, `busy_timeout`
      memberi 59 sampai 185 ms untuk 400 sampai 1.600 transaksi, tetapi
      pernyataan menunggu dengan polling; antrean memberi urutan dan batas
      waktu yang sama dengan `Sqlite`);
    - konflik (P5, P6) hanya muncul di mode MVCC; di mode WAL `begin`
      menunggu, tidak gagal, dan `~retries` tidak berbuat apa-apa;
    - tes dua mode: test driver `Sqlite` yang berlaku dijalankan
      terhadap keduanya;
    - `Sql.isConflict` dan `~retries` ada di `Sql` (bukan di `Turso`),
      dan dipakai juga oleh Postgres (`40001`, `40P01`).
- **Replikasi** (satu master, replica baca) bukan bagian keputusan ini
  dan belum punya tugas. Pada 2026-11-28 dicatat "diarahkan ke M8
  (mungkin)"; catatan itu keliru, karena M8 sudah punya draf dengan isi
  lain (UI lintas-target, `docs/plan-m8.md`). Dibetulkan 2026-12-02:
  sesudah M7, milestone belum ditentukan; lalu diputuskan hari itu juga
  (D312): fase di M7 (`docs/plan-m7.md`).
  Modul `hex/turso` sendiri tetap di M6 (F6b). Catatan awalnya:
  - satu master dengan replica baca adalah replikasi primary-replica
    (seperti streaming replication Postgres, LiteFS, embedded replica
    libSQL), bukan Raft seperti rqlite dan dqlite. Raft memberi
    pemilihan master otomatis dan tulis yang baru sah sesudah mayoritas
    menyimpannya; primary-replica jauh lebih sederhana;
  - log replikasi tetap satu urutan, jadi tulis bersamaan menolong di
    master saat banyak transaksi terbuka sekaligus, bukan menaikkan
    batas commit per detik;
  - Turso punya `turso::sync` dan pencatatan perubahan (CDC); keduanya
    diperiksa dulu sebelum menulis replikasi sendiri.
  - **Bentuk yang dituju (Damaera, 2026-11-28):** seperti LiteFS, di
    atas Turso. Satu node menulis, banyak replica baca, dan setiap node
    tetap memakai pustaka Turso langsung untuk query: baca dijawab dari
    file lokal, tanpa lewat jaringan. Ini model embedded replica.
  - Yang mengikuti dari bentuk itu, untuk diputuskan nanti:
    - letak replikasinya: di bawah pustaka (lapisan io atau WAL Turso,
      tanpa FUSE seperti LiteFS), atau di sampingnya (perubahan baris
      lewat CDC yang diterapkan replica);
    - tulis dari node replica: ditolak, atau diteruskan ke penulis;
    - "baca tulisanku sendiri": replica menunggu sampai posisi log
      tertentu sebelum menjawab;
    - siapa yang menjadi penulis, dan cara menggantinya.
  - T246 mencatat yang relevan saat memeriksa crate-nya: lapisan io yang
    bisa diganti, apa yang ada di disk dalam mode MVCC, CDC, dan apakah
    `turso::sync` bisa dipakai tanpa Turso Cloud.
  - **Catatan T246 untuk replikasi** (0.9.0-pre.6; 0.8.4 sama dalam hal
    ini; semula berjudul "untuk M8"):
    - **Lapisan io yang bisa diganti.** `Builder::with_io_impl(Arc<dyn
      turso_core::IO>)` menerima io buatan sendiri (`IO` dan `File`:
      `open_file`, `step`, `pwrite`, `sync`, ...), `Builder::with_io`
      memilih `IoBackend::{Default, Memory, Syscall, IoUring, IOCP,
      Other(nama vfs)}`; `experimental_multiprocess_wal` untuk beberapa
      proses pada satu file (file mode WAL punya `.db-shm` 32 KB). Jadi replikasi di bawah pustaka
      (membungkus io, tanpa FUSE seperti LiteFS) tersedia lewat API
      publik; yang terlihat dari bungkus itu adalah penulisan page dan
      `fsync`, bukan transaksi.
    - **Di disk dalam mode MVCC.** Tiga file: `app.db` (b-tree, berubah
      hanya saat checkpoint), `app.db-log` (log logis) dan `app.db-wal`
      (0 byte). `app.db-log` berisi header 56 byte lalu satu frame untuk
      tiap transaksi yang commit: header 24 byte (magic, ukuran,
      jumlah operasi, `commit_ts`), operasi tingkat baris, trailer, dengan
      CRC dan pilihan enkripsi; checkpoint menyalin ke `app.db` lalu
      memotongnya menjadi 0 (ambang bawaan 4.120.000 byte,
      `DEFAULT_LOG_CHECKPOINT_THRESHOLD`); saat dibuka lagi, isinya
      dimainkan ulang. Satuan di log itu adalah baris per transaksi, bukan
      page, jadi lebih dekat ke yang dikirim master ke replica;
      `mvcc/portable_logical.rs` menyandikannya ulang untuk sync
      (tanpa tabel `sqlite_*`, `__turso_internal_*`, `turso_sync_*`
      dan `turso_cdc`).
    - **CDC.** `PRAGMA capture_data_changes_conn('full')` (juga `id`,
      `before`, `after`), per koneksi, menulis ke tabel `turso_cdc`: `change_id`,
      `change_time`, `change_txn_id`, `change_type` (1 insert, 0 update, -1
      delete, 2 commit), `table_name`, `id`, `before`, `after`, `updates`
      (rekaman biner). Dicoba: `insert`, `update`, `delete` masing-masing
      satu baris, ditambah baris commit. Hanya koneksi yang menyalakannya
      yang tercatat, jadi semua koneksi penulis harus menyalakannya.
    - **`turso::sync`.** Fitur `sync` (hyper, tokio, rustls); klien untuk
      protokol HTTP (`/pull-updates`, push) dengan `remote_url` yang boleh
      kosong (dibaca dari metadata). Tidak terikat Turso Cloud di kodenya:
      test-nya menjalankan server lokal `tursodb --sync-server <alamat>
      [--sync-dir <folder>]` dari CLI Turso, yang bukan crate di crates.io
      (tidak ada di `cargo search`). Jadi tanpa Cloud bisa, tetapi
      dengan server yang harus dijalankan dan dibawa sendiri, klien yang
      menarik tokio dan hyper (yang dihindari runtime), dan model tarik/dorong
      ke satu hub, bukan master yang mendorong log ke replica.
- **Status:** diputuskan (Damaera, 2026-11-28): modul `hex/turso`;
  rinciannya (P1–P8: versi 0.8.4 tanpa fitur, crate `turso`, io blocking,
  MVCC bawaan dengan `~mvcc=false`, konflik sebagai
  `SQLITE_BUSY_SNAPSHOT` dan `Sql.isConflict`, `Sql.transaction(~retries)`,
  `Turso.dialect`, ukuran Linux diterima) diputuskan di T246 (selesai);
  dikerjakan di T247 (selesai 2026-11-28; tambahan D201 dan D202).
  P2 (a) diubah D334 (b) (2026-12-05): untuk replikasi driver memakai
  `turso_core` langsung (T432)

## [2026-11-28] D199. Body streaming, `Http.sse` dan multipart (T213)
- **Konteks:** stdlib §5 menulis `Http.stream(~status, ~headers, ch)` yang
  menjawab dengan isi `Channel<bytes>`, `Http.sse(ch)` dengan event
  (`event`, `data`, `id`, `retry`) dan komentar sebagai keepalive,
  `Last-Event-ID` dari request, dan "when the client goes away the channel
  closes, and the task that feeds it stops"; body adalah `Full(bytes)`,
  `Html(Html.t)` atau `Stream(channel)`. Plan T213 menambah `HX-Part-ID`
  per part dan `HX-Last-Part-ID` untuk `hx-multipart` (D193 (a)), dan
  `Http.test` yang membaca potongan SSE dan part multipart. Yang tidak
  dijawab spec dan plan:
  - **Task pengisi.** Concurrency Hex terstruktur: task dari
    `Task.scope` selesai sebelum scope-nya kembali, dan tidak ada task
    lepas. Handler mengembalikan `response`, lalu server menulisnya; jadi
    handler tidak bisa memulai task yang mengisi channel selama jawaban
    ditulis. Yang sudah bisa hanya pubsub: task penerbit dimulai di
    `main` di sekitar `Http.serve`, handler mendaftarkan `sender` baru ke
    penerbit (`Shared`), dan penerbit melupakannya saat `trySend` memberi
    `Closed`. Stream per request (progres satu pekerjaan, hasil query
    yang dikirim sedikit-sedikit) tidak bisa ditulis.
  - **Bentuk event SSE dan part multipart**, dan nama pembaca
    `Last-Event-ID`/`HX-Last-Part-ID`.
  - **`Http.test`:** jawaban stream baru jalan kalau ada yang membaca, dan
    stream SSE biasanya tidak pernah selesai, jadi `Http.Response.text`
    saja tidak cukup untuk test.
- **Yang dibaca:** `hx-sse.js` dan `hx-multipart.js` htmx 4.0.2 (npm,
  `dist/ext`). `hx-sse` mengirim `Last-Event-ID` saat menyambung lagi,
  menerima `retry` (ms) sebagai jeda sambung, men-swap event tanpa nama
  dan menjadikan event bernama event DOM (`hx:release` dan
  `hx-sse:close`). `hx-multipart` membaca `multipart/mixed` (berurutan)
  dan `multipart/parallel`; tiap part punya header sendiri: `HX-Part-ID`
  (dicatat sebagai `lastPartId` sesudah part itu di-swap, dikirim lagi
  sebagai `HX-Last-Part-ID`), `HX-Target`, `HX-Swap`, `HX-Select`,
  `HX-Retarget`, `HX-Reswap`, `HX-Reselect`, dan header `HX-*` lain
  sebagai aksi (`HX-Trigger`, `HX-Refresh`, ...). Parser-nya menerima part
  dengan atau tanpa `Content-Length`.
- **Pertanyaan dan opsi:**
  - **(a) Task pengisi per request.**
    - (A) `Http.stream(rx, ~status, ~headers, ~feed=?)` dan
      `Http.sse(rx, ~feed=?, ~keepAlive=?)`: `rx` adalah
      `Channel.receiver` seperti spec; `~feed: () => unit` (opsional)
      dijalankan server di task sendiri, di samping penulisan jawaban,
      dan dibatalkan saat jawaban selesai (klien putus, channel habis,
      shutdown), jadi berhenti di titik tunggu berikutnya (`send`,
      `receive`, `sleep`). Tanpa `~feed`, pengirimnya ada di tempat lain
      (pubsub), yang berhenti mengirim saat `trySend` memberi `Closed`;
    - (B) bentuk callback, seperti `streamSSE` Hono: `Http.sse(tx => ...)`,
      server membuat channel dan menjalankan fungsinya; pubsub
      mendaftarkan `tx` dari dalam fungsi itu. Spec diubah;
    - (C) hanya `receiver` seperti spec sekarang; stream per request
      menunggu task lepas atau `Http.Request.spawn` di tugas lain.
    Usulan: (A). Bentuk spec tetap, pubsub dan stream per request
    sama-sama bisa, dan pembatalan task pengisi diurus server.
    Akibatnya `Body.Stream` membawa receiver dan `~feed`-nya:
    `Body.Stream(Http.Body.stream)`, tipe opaque, bukan `Channel` telanjang.
  - **(b) Event SSE.** Usulan: `Http.Sse.event` adalah record `{event:
    option<string>, data: string, id: option<string>, retry:
    option<Duration.t>}`, dibuat dengan `Http.Sse.message(data, ~event=?,
    ~id=?, ~retry=?)` atau `Http.Sse.html(page, ~event=?, ~id=?)` (yang
    di-swap htmx). `data` dengan beberapa baris (`\n`, `\r\n`, `\r`)
    ditulis sebagai beberapa baris `data:`. Nama event atau id dengan
    baris baru, dan id dengan NUL, panic (akan memotong event, atau
    diabaikan browser). Keepalive: komentar `:` tiap `~keepAlive`
    (default 15 detik) saat tidak ada event; klien yang putus ketahuan
    pada tulisan berikutnya, event atau keepalive. Header `content-type:
    text/event-stream`, `cache-control: no-cache` dan
    `x-accel-buffering: no`; stream tidak dikompresi.
    `Http.Sse.lastEventId(req): option<string>`.
  - **(c) Multipart.** Usulan: `Http.multipart(rx, ~feed=?)` dengan
    `rx: Channel.receiver<response>`: tiap part adalah `Http.response`
    (status diabaikan; header dan body-nya, `Http.html` untuk HTML),
    jadi `Htmx.Response.retarget`, `reswap`, `trigger` dan seterusnya
    berlaku juga per part. `Http.Multipart.part(res, ~id)` menulis
    `HX-Part-ID`; `Http.Multipart.lastPartId(req)` membaca
    `HX-Last-Part-ID`. `multipart/mixed` dengan boundary acak, tiap part
    dengan `Content-Length`. `multipart/parallel` tidak sekarang.
  - **(d) Membaca di `Http.test`.** Usulan:
    `Http.Response.parts(res, ~count)` memberi potongan byte apa adanya
    (termasuk komentar keepalive), `Http.Sse.events(res, ~count)` event
    yang sudah diurai, dan `Http.Multipart.parts(res, ~count)` part
    sebagai `response`. Ketiganya menjalankan `~feed`, membaca sampai
    `count` atau sampai stream habis, lalu memutus seperti klien yang
    pergi (channel ditutup, `~feed` dibatalkan). `Http.Response.bytes`
    dan `text` membaca sampai habis, jadi tidak selesai untuk stream yang
    tidak berakhir. Jawaban untuk `HEAD` hanya kepala, tanpa menjalankan
    `~feed`.
- **Keputusan (Damaera, 2026-11-28):** (a)–(d) sesuai usulan.
- **Status:** diputuskan (Damaera, 2026-11-28)

## [2026-11-28] D200. Server WebSocket `Http.WebSocket` dan `Htmx.Ws` (T214)
- **Konteks:** stdlib §5: "`Http.WebSocket.upgrade(req, handler)` in a
  route turns the connection into a WebSocket (HTTP/1.1). The handler gets
  a connection with `receive`, `send` for text and bytes, and
  `close(code)`; pings are answered for it. Each connection is a task, and
  a `Channel` carries what one connection says to the others." Plan T214
  menambah batas ukuran pesan, pesan fragmen, pembantu bertipe untuk
  pesan `hx-ws` (JSON `{content, target, swap, select}`, target bertipe
  menurut D194), handshake lewat crypto (SHA-1 dan base64), `Origin` yang
  ditolak, dan test dengan klien uji dan Autobahn. §5 juga menulis
  "`Htmx.Ws` comes with the WebSocket server". Bentuk tiap fungsi, apa
  yang terjadi saat koneksi berakhir, kebijakan `Origin`, cara mengujinya
  di `Http.test`, dan SHA-1 tidak disebut.
- **Yang dibaca (2026-11-28):** `hx-ws.js` dan `htmx.js` htmx 4.0.2 (npm,
  `dist`). `hx-ws:connect="/url"` membuka socket saat `load` (atau
  `hx-trigger`), `hx-ws:send` mengirim JSON `{...nilai form dan hx-vals,
  headers: {HX-Request, HX-Source, HX-Target, HX-Current-URL, ...}}` (nilai
  ganda menjadi array, `hx-vals` tetap bertipe JSON). Pesan masuk berupa
  teks: JSON dengan `content` di-swap (dengan `target`, `swap`, `select`
  dari JSON atau dari atribut elemen `connect`), JSON tanpa `content` hanya
  menjadi event, dan teks yang bukan JSON di-swap utuh sebagai HTML.
  `target` dibaca seperti `hx-target` (selector htmx, relatif ke elemen
  `connect`), `select` dengan `querySelectorAll`. htmx menyambung lagi
  hanya untuk kode tutup 1001, 1005, 1006, 1011–1014, dan menutup dengan
  1000 saat halaman ditinggalkan. RFC 6455 dan contoh server lain
  (Gorilla, `ws` Node, Bun) untuk handshake, `Origin`, batas dan ping.
- **Pertanyaan dan usulan:**
  - **(a) Bentuk koneksi.** Usulan:
    - `Http.WebSocket.message = Text(string) | Bytes(bytes)`;
    - `Http.WebSocket.upgrade(req, handler, ~origins=?, ~maxMessage=?)`
      memberi `response`: 101 dengan `upgrade`, `connection` dan
      `sec-websocket-accept` untuk handshake yang benar; 400 untuk request
      yang bukan handshake (bukan `GET`, tanpa `upgrade: websocket`,
      `connection: upgrade` atau kunci 16 byte), 426 dengan
      `sec-websocket-version: 13` untuk versi lain, 403 untuk `Origin` yang
      ditolak (b). `handler: conn => unit` jalan di task koneksi itu,
      tanpa arena request (sesi bisa berjam-jam), sesudah 101 terkirim;
    - `receive(conn): option<message>` memberi pesan berikutnya, utuh
      (fragmen sudah disambung), atau `None` sekali koneksi berakhir:
      klien menutup, koneksi putus, `close` sudah dipanggil, pesan
      melewati batas, atau server shutdown;
    - `send(conn, message): unit`; sesudah koneksi berakhir pesan dibuang,
      seperti `Channel.send` tanpa penerima (D49): yang berakhir dilihat
      dari `receive`. Beberapa task boleh mengirim ke satu koneksi; tiap
      pesan terkirim utuh;
    - `close(conn, ~code=1000, ~reason="")` mengirim frame tutup dan
      menunggu balasan klien sebentar (5 detik); kode di luar 1000–1003,
      1007–1014 dan 3000–4999, atau alasan lebih dari 123 byte, panic.
      Handler yang kembali menutup dengan 1000; handler yang panic tercatat
      di `Log` ("websocket panicked") dan menutup dengan 1011.
  - **(b) `Origin`** (pembajakan WebSocket lintas situs: browser mengirim
    cookie ke socket dari halaman mana pun). Opsi:
    - (A) bawaan sama-asal: tanpa `Origin` (klien bukan browser) diterima;
      dengan `Origin`, diterima kalau host dan port-nya sama dengan `Host`
      request, seperti `CheckOrigin` bawaan Gorilla. `~origins=["https://
      app.example.com"]` menerima asal itu juga (persis, tanpa wildcard);
    - (B) semua asal diterima kecuali `~origins` diberi (cara `ws` Node);
    - (C) `~origins` wajib.
    Usulan: (A), aman tanpa konfigurasi dan tetap jalan untuk klien
    non-browser.
  - **(c) Pembacaan di latar, ping dan batas.** Usulan:
    - server selalu membaca frame di task kecil di samping handler, juga
      saat handler tidak memanggil `receive`: ping dibalas pong, tutup
      dibalas, dan pesan menunggu di antrean 16 pesan (penuh = berhenti
      membaca, jadi TCP yang menahan klien);
    - sesudah 30 detik tanpa frame dari klien server mengirim ping, dan
      sesudah 60 detik tanpa frame sama sekali koneksi dianggap putus
      (`receive` memberi `None`); tetap, belum bisa diatur;
    - `~maxMessage` bawaan 1 MB, seperti body request (D48): pesan atau
      frame yang lebih besar ditutup dengan 1009; teks yang bukan UTF-8
      dengan 1007; pelanggaran protokol (frame tanpa mask, opcode tak
      dikenal, kontrol terfragmen) dengan 1002;
    - shutdown server mengirim 1001 ke tiap koneksi (htmx menyambung lagi
      ke proses baru), `receive` memberi `None`, lalu handler punya masa
      tenggang yang sama (10 detik) sebelum dibatalkan;
    - belum ada: `permessage-deflate`, subprotocol
      (`Sec-WebSocket-Protocol` diabaikan), WebSocket lewat HTTP/2 (RFC
      8441). Request HTTP/2 tidak membawa `upgrade`, jadi mendapat 400.
  - **(d) Jawaban dan test.** `Http.Body.t` mendapat varian keempat
    `Upgrade(Http.WebSocket.session)` (opaque; `Http.Response.text` dan
    `bytes` memberi kosong), bukan menumpang di `Stream`. Untuk test:
    `Http.WebSocket.request(path, ~origin=?, ~headers=?)` membuat request
    handshake untuk `Http.test`, dan `Http.WebSocket.talk(res, peer)`
    menjalankan handler melawan klien di memori: `peer: conn => 'a` jalan
    di task ini dengan `send`, `receive` dan `close` yang sama; begitu
    `peer` kembali koneksi ditutup (1000), handler mendapat `None`, dan
    `talk` memberi hasil `peer` sesudah handler selesai. Handler yang
    panic membuat `talk` panic dengan pesannya, seperti
    `Http.Sse.events`; jawaban yang bukan 101 juga panic.
  - **(e) `Htmx.Ws`.** Usulan:
    - halaman: `Htmx.Ws.script()`, `connect(route)` (`hx-ws:connect`,
      panic untuk route yang bukan `GET`) dan `send()` (`hx-ws:send`,
      pemicunya lewat `Htmx.trigger` seperti biasa);
    - server: `Htmx.Ws.message(page, ~target=?, ~swap=?, ~select=?):
      Http.WebSocket.message` memberi `Text` JSON `{content, target, swap,
      select}` (field yang tidak diberi tidak ditulis), dengan
      `Htmx.target`, `Htmx.swap` dan `Htmx.Css.t` yang ditulis seperti
      atributnya;
    - pesan dari halaman: `Htmx.Ws.read(message): option<Htmx.Ws.incoming>`
      dengan `incoming = {values: array<(string, Json.t)>, headers:
      Http.headers}` (`None` untuk `Bytes` atau teks yang bukan objek JSON).
  - **(f) SHA-1 untuk handshake.** Opsi:
    - (A) runtime menghitung `sec-websocket-accept` dengan SHA-1 dari
      `ring` (crate yang sama dengan `Crypto`) dan base64; `Crypto` tidak
      mendapat `sha1` publik, karena SHA-1 hanya untuk protokol lama;
    - (B) `Crypto.sha1` publik (seperti Node), dan `Http.WebSocket`
      memakainya dengan `Bytes.toBase64`.
    Usulan: (A).
- **Keputusan (Damaera, 2026-11-28):** (a)–(f) sesuai usulan: (b) (A)
  sama-asal bawaan, (f) (A) SHA-1 di runtime tanpa `Crypto.sha1` publik.
- **Status:** diputuskan (Damaera, 2026-11-28); T214 selesai. Satu
  penyimpangan nama: jawaban `101` membawa `Body.Upgrade(Http.Body.upgrade)`,
  bukan `Http.WebSocket.session`, karena `Body` ditulis di atas
  `Http.WebSocket` dan tidak bisa menyebutnya (seperti `Body.stream`).

## [2026-11-28] D201. `hex db` untuk `Turso.schema`, dan `~retries` di Postgres (T247)
- **Konteks:** T247 menambah `Turso.schema` di samping `Sqlite.schema`
  (D198 P7), dan test `hex db` di `crates/hex-cli/tests/db.rs` dijalankan
  terhadap Turso. D198 tidak menjawab tiga hal:
  - **(a) URL dan mode file di `hex db`.** Runner `hex db` dibangun per
    dialek di `target/db/<dialek>/` dan membuka database dengan
    `DRIVER.connect(url)`. `Turso.connect(url)` menyalakan MVCC, jadi
    `hex db migrate` mengubah file mode WAL (program dengan
    `~mvcc=false`) menjadi MVCC, yang tidak terbaca `sqlite3` sampai
    program membuka dengan `~mvcc=false` lagi. Mode file terbaca dari
    header (byte 18 dan 19: 2 untuk WAL, 255 untuk MVCC; dicoba di T247).
    - (1) URL seperti SQLite (`sqlite:`, `file:`); runner Turso di
      `target/db/turso/`; `hex db` membaca header dan membuka file dengan
      modenya sendiri, file baru dengan MVCC seperti `Turso.connect`
      (lewat variabel lingkungan ke runner, tanpa API publik baru);
    - (2) sama, tetapi runner selalu `Turso.connect(url)` (file menjadi
      MVCC);
    - (3) flag `--wal` di `hex db`, dan tanpa itu MVCC.
    - **Usulan:** (1).
  - **(b) Kunci `dialect` di `snapshot.json`.** SQL-nya sama dengan SQLite
    (`db.dialect` = `"sqlite"`, D198 P7). (1) `"sqlite"`: skema yang
    berpindah dari `Sqlite.schema` ke `Turso.schema` memakai migration dan
    snapshot yang sama; (2) `"turso"`: berpindah berarti skema bernama
    baru, seperti antara Postgres dan SQLite. **Usulan:** (1).
  - **(c) `~retries` di Postgres.** `Sql.transaction(db, f, ~retries)`
    hanya melihat konflik di `Error` terluar. Driver Turso mengingat
    konflik dan `finish` mengembalikannya (D198 P6), tetapi driver
    Postgres tidak: konflik `40001` atau `40P01` yang diterima `f` di
    tengah transaksi menjadi `Error` milik `f` (tipe `'e`), dan tidak
    diulang. (1) driver Postgres juga mengingatnya (beberapa baris di
    `lib/hex/Postgres.hex`: `finish` memberi konflik itu), jadi
    `~retries` sama di kedua driver; test-nya hanya jalan dengan
    `HEX_TEST_POSTGRES`; (2) di Postgres hanya konflik saat `COMMIT` yang
    diulang, dan dokumen mengatakannya. **Usulan:** (1).
- **Catatan percobaan T247** (bukan pertanyaan): di mode MVCC, `BEGIN
  IMMEDIATE` (dipakai `beginMigration`) saling menunggu dengan `BEGIN
  IMMEDIATE` lain lewat `busy_timeout`, tetapi tidak menahan transaksi
  `BEGIN CONCURRENT`: yang commit selama migration berjalan bisa gagal
  dengan konflik, juga saat `COMMIT` (bukan hanya saat menulis), dan
  diulang oleh `~retries`.
- **Dipilih (Damaera, 2026-11-28):** (a) (1), (b) (1) dan (c) (1), semuanya
  seperti usulan.
- **Status:** diputuskan (Damaera, 2026-11-28); T247 selesai

## [2026-11-28] D202. Satu proses per file Turso (T247)
- **Konteks:** ditemukan di T247, tidak dicoba di T246. Turso 0.8.4
  mengunci file database untuk proses yang membukanya: program kedua
  (atau `hex db migrate` saat program berjalan) gagal dengan "Locking
  error: Failed locking file '...'. File is locked by another process",
  di mode MVCC dan WAL. Di dalam satu proses, beberapa `Turso.connect`
  ke satu file berjalan. `Builder::experimental_multiprocess_wal(true)`
  membolehkan beberapa proses, hanya di mode WAL ("MVCC does not support
  multiprocess access"). `Sqlite` (SQLite C) membolehkan beberapa proses.
  Test T228 `clients` (dua program me-migrate satu database bersamaan)
  dan dokumen D190 ("programs, tasks and `hex db migrate` running at
  once") menganggap beberapa proses.
- **Opsi:**
  - (a) Satu program per file Turso, di kedua mode. Error-nya jelas:
    `Sql.Connection("cannot open app.db: another program has it open;
    Turso lets one program open a file at a time")`; dokumen `Turso` dan
    `Query.migrate` mengatakannya; test `clients` untuk Turso tanpa
    bagian "dua program bersamaan".
  - (b) Seperti (a) di mode MVCC, dan mode WAL menyalakan
    `experimental_multiprocess_wal` supaya beberapa program berbagi satu
    file seperti SQLite. Fitur eksperimental di engine beta; berpindah
    mode file (MVCC ke WAL) dengan flag itu perlu dicoba dulu.
  - (c) Tunda: `Turso` tetap seperti sekarang (pesan error crate apa
    adanya) dan dicatat untuk nanti.
- **Usulan:** (a): satu perilaku untuk kedua mode, tanpa flag
  eksperimental lagi di atas engine beta; WAL dengan banyak proses bisa
  ditambah nanti kalau dibutuhkan, dan `Sqlite` tetap ada untuk itu.
- **Dipilih (Damaera, 2026-11-28):** (a), seperti usulan.
- **Status:** diputuskan (Damaera, 2026-11-28); T247 selesai

## [2026-11-28] D203. Urutan evaluasi, dan kapan `let mut` dibaca (B1, B3)
- **Konteks:** reference §3 dan §4 tidak menyebut urutan evaluasi
  operan, argumen, field, elemen dan bagian `a[i] = v`; §4 hanya bilang
  "`let` tidak pernah berubah". Putaran kedua pencarian bug (B1, B3,
  `docs/plan-m6.md`) menemukan bahwa pembacaan variabel `let mut` adalah
  variabelnya sendiri, bukan nilainya: `let y = { x }` lalu `x = 5`
  membuat `y` 5, `pair(x, { x = 5; x })` memberi `(5, 5)`, `y + { y =
  10; y }` memberi 20. Dan `xs[i] = { i = 2; 5 }` menghitung nilai dulu,
  baru indeksnya, sehingga menulis `xs[2]`.
- **Opsi:**
  - (a) Kiri ke kanan, dan nilai operan diambil saat operan itu
    dievaluasi (seperti JavaScript dan ReScript ke JS): argumen
    panggilan (dengan nilai sebelum `->` sebagai argumen pertama),
    kedua sisi operator, tuple, field record menurut urutan tulisan,
    elemen array, bagian template, guard sesudah pola. Untuk `place =
    value`: indeks (dan field) di `place` dulu, lalu `value`, lalu
    tulis; variabel di akar `place` adalah yang ditulis, dengan nilainya
    saat ditulis. Fungsi in-place (`xs[i]->Array.push(v)`) sama: tempat
    adalah argumen pertama, jadi indeksnya dihitung sebelum `v`.
  - (b) Seperti (a), tetapi `place = value` menghitung `value` dulu
    (seperti sebelumnya, dan seperti OCaml untuk `a.(i) <- v` dalam
    praktik).
  - (c) Urutan tidak ditentukan (seperti OCaml dan C); hanya B1 yang
    diperbaiki.
- **Usulan:** (a): satu aturan yang mudah dijelaskan, cocok dengan nama
  dan perilaku JS yang dipakai stdlib (D92), dan program tidak berubah
  arti antara debug dan `--release`. Biayanya kecil: salinan hanya
  tersisa di tempat yang memang ditulis sebelum nilainya dipakai
  (`lower/copies.rs`); program lain menghasilkan IR yang sama persis
  dengan sebelumnya. Kalimat untuk reference §3: "Operands, arguments,
  fields and elements are evaluated left to right, and a variable read
  gives its value at that point. In `place = value`, the indexes in
  `place` are evaluated before `value`."
- **Dipilih (Damaera, 2026-11-29):** (a), seperti usulan; kalimatnya
  masuk reference §3.
- **Status:** diputuskan (Damaera, 2026-11-29); B1 dan B3 selesai

## [2026-11-28] D204. Batas `for` dibaca sekali (B2)
- **Konteks:** reference §6 (`for i in 0 to 9`) tidak bilang kapan
  batasnya dievaluasi. Komentar `range_loop` di lowering bilang "the
  bounds are read once", tetapi batas yang berupa variabel `let mut`
  dibaca lagi setiap putaran: badan loop yang menaikkan `hi` membuat
  build debug berhenti terlalu cepat dan `--release` tidak pernah
  berhenti (B2).
- **Opsi:**
  - (a) Kedua batas dievaluasi sekali, sebelum putaran pertama (seperti
    OCaml dan ReScript, yang menyimpan batas di variabel sendiri);
    mengubah variabel batas di badan loop tidak mengubah jumlah putaran.
  - (b) Batas akhir dievaluasi setiap putaran (seperti `for` C/JS
    dengan kondisi).
- **Usulan:** (a): sesuai komentar lowering dan T197 (loop dipotong
  menjadi chunk dengan batas yang tetap), dan jumlah putaran loop `for`
  diketahui saat loop mulai. Kalimat untuk reference §6: "The bounds of
  `for i in a to b` are evaluated once, before the first round."
- **Dipilih (Damaera, 2026-11-29):** (a), seperti usulan; kalimatnya
  masuk reference §6.
- **Status:** diputuskan (Damaera, 2026-11-29); B2 selesai

## [2026-11-28] D205. Field file di `Form`: tipenya, batasnya, file sementara, dan request untuk test (T215)
- **Konteks:** stdlib §5 ("Forms and JSON"): `formData` memberi field
  teks dan, dari `multipart/form-data`, file (nama, `filename`,
  `contentType`, isi) sampai `~maxBytes`. Plan T215 menambah batas ukuran
  dan jumlah, dan body besar yang ditulis ke file sementara lewat `Fs`
  (T160 `Fs.openFile`). Sekarang `Form.t` adalah `Fields(array<(string,
  string)>)`, hanya teks; `http/form.rs` melewati part yang punya
  `filename`. `Fs` dan `Env` tidak punya direktori sementara, `Fs` tidak
  punya `rename`, dan `Http.Request.post` hanya menerima body `string`
  (tidak bisa membawa file biner ke `Http.test`). Bentuk API-nya tidak
  ditulis spec.
- **(a) Tipe file.**
  - (A) Record `Form.file = {name: string, filename: string,
    contentType: string, size: int, contents: Form.contents}`, dengan
    `contents` opaque (di memori atau di file sementara). Dibaca dengan
    `Form.bytes(file)` dan `Form.text(file)` (`result<_, Fs.fsError>`),
    dipindah ke tempat tetap dengan `Form.saveTo(file, path)`. Di form:
    `Form.file(f, name)` (`option`, yang pertama), `Form.files(f, name)`
    dan `Form.allFiles(f)`. `get`, `getAll`, `entries`, `keys` dan
    `values` tetap hanya field teks, jadi kode yang ada tidak berubah.
  - (B) Seperti `FormData` JS: `get` memberi `option<Form.value>` dengan
    `value = Text(string) | File(file)`. Semua pemakai `Form.get` berubah.
  - (C) File selalu di disk: `{name, filename, contentType, size,
    path}`, dibaca pengguna dengan `Fs`.
  - **Usulan:** (A).
- **(b) Batas.** `formData(req, ~maxBytes=10 MB, ~maxFiles=10)`:
  `~maxBytes` untuk seluruh body (urlencoded atau multipart), `~maxFiles`
  untuk jumlah part file. Tetap (bukan argumen): paling banyak 1000 part
  (seperti Go), kepala satu part paling besar 16 KB, dan field teks
  bersama-sama paling besar 1 MB (disimpan di memori). Melewati ukuran
  memberi `Error(BodyTooLarge(batas))`, melewati jumlah file
  `Error(TooManyFiles(batas))` (varian baru); keduanya 413 (D206 (b)).
  - **Usulan:** seperti itu.
- **(c) Memori atau file sementara.** File sampai 64 KB tetap di memori;
  yang lebih besar ditulis ke file sementara selagi dibaca, lewat
  `Fs.openFile` dan `File.writeBytes`, jadi di bawah `Fs.withMemory`
  (test) ia masuk folder memori. `Form.bytes` dan `Form.text` membaca
  keduanya sama.
  - **Usulan:** seperti itu (64 KB, sama untuk HTTP/1.1, HTTP/2 dan
    `Http.test`).
- **(d) Letak dan nama.** `Env.get("TMPDIR")`, atau `/tmp` kalau tidak
  ada, file `hex-upload-<32 hex acak dari Crypto.randomBytes>`.
  - **Usulan:** seperti itu.
- **(e) Kapan dihapus.**
  - (A) Server menghapus file sementara milik request sesudah handler
    kembali dan jawabannya selesai ditulis (`Http.serve`, `Http.test`),
    seperti `MultipartForm.RemoveAll` Go dan PHP. File yang mau disimpan
    dipindah dengan `Form.saveTo` di dalam handler (`Fs.copy` lalu
    `Fs.remove`, karena tidak ada `rename`). `~feed` dari `Http.stream`
    yang membaca upload sesudah handler kembali sudah tidak menemukannya:
    dokumen mengatakannya.
  - (B) Dihapus saat `Form.t` terakhir dilepas (reference counting).
    Butuh destruktor untuk nilai Hex, yang belum ada.
  - (C) Tidak dihapus otomatis; tugas pengguna.
  - **Usulan:** (A). Proses yang mati di tengah meninggalkan file di
    folder sementara, seperti Go.
- **(f) Request dengan file untuk `Http.test`.** `Form.appendFile(f,
  name, contents: bytes, ~filename, ~contentType="application/octet-stream")`
  (seperti `formData.append(name, blob, filename)` JS) dan
  `Form.append(f, name, value)`, lalu `Http.Request.post(target,
  ~form=f)` (juga `patch` dan `query`): body `multipart/form-data` dengan
  boundary acak kalau form punya file, `application/x-www-form-urlencoded`
  kalau tidak, dan `content-type`-nya kalau `~headers` tidak memberinya.
  `~body` dan `~form` bersama-sama panic.
  - **Usulan:** seperti itu. `Http.fetch(~body=Form(...))` tetap
    `Url.searchParams`; form dengan file untuk klien nanti.
- **Keputusan (Damaera, 2026-11-28):** semua sesuai usulan.
- **Catatan T215:** pembaca file di form bernama `Form.getFile`,
  `Form.getAllFiles` dan `Form.files` (seperti `get`/`getAll`), karena
  `Form.file` sudah nama tipenya; `Form.makeFile` membuat file di memori
  untuk `appendFile`. `Form.saveTo` menyalin (`Fs.copy`, atau
  `Fs.writeBytes` untuk file di memori) dan tidak menghapus: file
  sementaranya dihapus server bersama yang lain sesudah jawaban, jadi
  hasilnya sama dengan (e)(A). File sementara dibuat dengan mode baru
  `Fs.openPrivate` (`pub(package)`): 0600, dan gagal kalau namanya sudah
  ada.
- **Status:** diputuskan (Damaera, 2026-11-28); T215 selesai

## [2026-11-28] D206. Membaca body yang besar, dan bagaimana 413 dan 415 sampai ke klien (T215)
- **Konteks:** server membaca seluruh body sebelum handler jalan, dengan
  batas 1 MB yang tetap (`Limits::default()`, tidak bisa diatur dari Hex),
  di HTTP/1.1 (`mod.rs`) dan HTTP/2 (`h2.rs`); body di atas 1 MB dijawab
  413 tanpa memanggil handler. Jadi `~maxBytes` di atas 1 MB, dan file
  sementara, hanya ada artinya kalau body dibaca selagi handler jalan.
  Error handler tanpa `~onError` dicatat dan menjadi 500, dan `'e`
  generik, jadi router tidak bisa tahu bahwa error itu `httpError` dari
  body. Spec: "A body of the wrong content type is answered with 415, one
  too large with 413."
- **(a) Cara membaca.**
  - (A) Body `multipart/form-data` tidak dibaca lebih dulu: handler
    jalan, dan `formData` membacanya potong demi potong dari koneksi
    (HTTP/1.1 dari socket di task koneksi, lewat `Stream` seperti T213 dan
    T214; HTTP/2 dari stream-nya, window dilepas sebanyak yang dibaca)
    sampai `~maxBytes`, file besar langsung ke file sementara. Parser
    multipart di `form.rs` menjadi bertahap (diberi potongan, memberi
    kejadian). Body lain tetap dibaca lebih dulu sampai 1 MB seperti
    sekarang, jadi jalur plaintext dan JSON tidak berubah. `Expect:
    100-continue` untuk multipart dijawab saat `formData` mulai membaca.
    Sisa body multipart yang tidak dibaca handler dibuang sesudah
    jawaban: dibaca dan dibuang sampai 1 MB, lebih dari itu koneksi
    ditutup (`connection: close`; HTTP/2: `RST_STREAM`). `Request.bytes`,
    `text` dan `json` pada body multipart yang belum dibaca membacanya
    utuh sampai 1 MB; yang lebih besar panic dengan pesan yang menyuruh
    memakai `formData` (route upload yang membaca body mentah adalah
    kesalahan pemrogram).
  - (B) Semua body dibaca saat diminta, seperti Node, Go dan Bun:
    `bytes`, `text` dan `json` juga diberi `~maxBytes` dan memberi
    `result`. Lebih rapi, tetapi mengubah API yang ada dan jalur request
    yang diukur benchmark.
  - (C) Tetap dibaca lebih dulu, dengan `Http.serve(~maxBody=1 MB)` yang
    bisa dinaikkan (untuk semua route); body di atas 1 MB ditulis runtime
    Rust ke file sementara selagi dibaca (bukan lewat `Fs`), dan
    `formData` membaca part dari file itu. `~maxBytes` hanya bisa
    menurunkan batas server. Lebih kecil, tetapi setiap route menerima
    body sebesar itu begitu satu route menerima upload.
  - (D) Semua tetap di memori dengan batas 1 MB; tanpa file sementara
    (plan diubah).
  - **Usulan:** (A).
- **(b) 413 dan 415 ke klien.** Varian baru `UnsupportedMediaType(string)`
  (content-type yang datang). `formData` untuk content-type yang bukan
  form memberi itu, bukan lagi `InvalidForm` (perubahan kecil).
  - (A) Request mengingat penolakan body: `formData` atau `jsonAs` yang
    gagal karena ukuran, jumlah file atau content-type mencatatnya di
    request. Kalau handler lalu memberi `Error` dan router tidak punya
    `~onError`, jawabannya 413 atau 415 (teks polos seperti penolakan
    server lain, dan dicatat di log sebagai `warn`, bukan 500). Dengan
    `~onError` pengguna memetakan sendiri, dibantu
    `Http.errorStatus(e: httpError): int` (400 untuk `InvalidJson`,
    `InvalidForm` dan error decode JSON; 413 untuk `BodyTooLarge` dan
    `TooManyFiles`; 415 untuk `UnsupportedMediaType`; 500 lainnya).
  - (B) Hanya `Http.errorStatus`; tanpa `~onError` tetap 500, dan spec
    diubah.
  - (C) `formData` dan `jsonAs` tidak memberi `Error` untuk ukuran dan
    content-type: handler dihentikan dan server menjawab 413 atau 415
    langsung, seperti `Plug.Parsers` Phoenix. Handler tidak bisa menulis
    pesan HTML sendiri untuk htmx ("file terlalu besar").
  - **Usulan:** (A).
- **Keputusan (Damaera, 2026-11-28):** semua sesuai usulan.
- **Status:** diputuskan (Damaera, 2026-11-28); T215 selesai

## [2026-11-28] D207. `jsonAs` dan `Http.json` untuk tipe `@deriving(Json)`, dan `json-enc` di htmx 4 (T215)
- **Konteks:** `@deriving(Json)` memberi fungsi modul `toJson` dan
  `fromJson` (`createFromJson` untuk tipe lain), bukan trait, jadi fungsi
  generik `jsonAs<'a>(req)` tidak bisa menemukan `fromJson` milik `'a`.
  Hex tidak punya argumen tipe eksplisit di panggilan, jadi `'a` datang
  dari anotasi. `Http.json` sekarang menerima `Json.t`. `Json.decodeError`
  sudah membawa path (`$.items[2].id`). htmx 4.0.2 tidak punya ekstensi
  `json-enc` (`dist/ext` di npm: compat, alpine, indicator, csp, download,
  head, history-cache, live, multipart, pending, preload, prompt, ptag,
  sse, targets, upsert, ws); `htmx-ext-json-enc` 2.0.3 memakai API htmx 2
  (`defineExtension`, `encodeParameters`, xhr) dan tidak jalan di htmx 4.
  htmx 4 memicu `htmx:config:request` dengan `ctx.request.body`
  (`FormData`) dan `ctx.request.headers` sebelum `fetch`, jadi mengirim
  JSON cukup beberapa baris di event itu. htmx 4 memakai
  `multipart/form-data` kalau `hx-encoding` atau `enctype` form-nya
  begitu, dan urlencoded kalau tidak.
- **(a) Cara menemukan decoder.**
  - (A) Trait `Json.Codec = { let toJson: self => Json.t; let fromJson:
    Json.t => result<self, Json.decodeError> }`, yang diimplementasikan
    `@deriving(Json)` untuk tiap tipenya (fungsi modul yang ada tetap),
    dan `impl Json.Codec for Json.t` (identitas). `Http.Request.jsonAs(req,
    ~maxBytes=1 MB): result<'a, httpError> where 'a: Json.Codec`, dipakai
    `let todo: Todo.t = req->Http.Request.jsonAs?`; `Http.json(value: 'a,
    ~status) where 'a: Json.Codec`, jadi `Http.json(Json.int(1))` tetap
    jalan dan `Http.json(todo)` juga. Butuh perubahan di `hex-types`
    (impl dari derive `Json`, seperti `derived_impl_heads` untuk lapisan
    refleksi), dan mungkin sedikit di codegen.
  - (B) Fungsinya diberikan: `Http.Request.jsonAs(req, Todo.fromJson)`;
    `Http.json` tetap `Json.t` (`Http.json(Todo.toJson(todo))`). Tanpa
    compiler, tetapi `<'a>` dari plan hilang dan `Http.json` tidak
    berubah.
  - **Usulan:** (A).
- **(b) Error `jsonAs`.** `Error(JsonBody(Json.decodeError))` (varian
  baru), terstruktur, jadi handler bisa menunjuk field di form; Show-nya
  teks `Json` (`missing field "title" at $`). Sintaks yang salah juga
  lewat varian ini (`Syntax`). `UnsupportedMediaType(contentType)` kalau
  content-type bukan `application/json` atau `application/*+json` (juga
  kalau tidak ada), `BodyTooLarge` di atas `~maxBytes`. `Request.json`
  tetap `InvalidJson(string)`. Status (D206 (b)): 400.
  - **Usulan:** seperti itu.
- **(c) `json-enc` di halaman contoh.**
  - (A) Halaman contoh menulis skripnya sendiri (event
    `htmx:config:request` untuk form ber-atribut `data-json`:
    `JSON.stringify(Object.fromEntries(body))` dan `Content-Type:
    application/json`) dengan `Html.script` mentah; tanpa API baru.
  - (B) Modul kecil `Htmx.JsonEnc` (`script()` dan atribut `form()`),
    seperti `Htmx.Ws`. API baru di luar spec.
  - (C) `htmx-2-compat` dengan `htmx-ext-json-enc`: tidak jalan (dicek).
  - **Usulan:** (A) untuk T215; (B) dicatat sebagai kemungkinan.
- **Keputusan (Damaera, 2026-11-28):** semua sesuai usulan.
- **Catatan T215:** opsi (c)(A) menyebut `htmx:config:request`, tetapi
  htmx 4.0.2 mengubah body form yang bukan multipart menjadi
  `URLSearchParams` sesudah event itu, jadi JSON yang ditulis di sana
  hilang (dicoba di browser). Halaman contoh menulisnya di
  `htmx:before:request`, tepat sebelum `fetch`.
- **Status:** diputuskan (Damaera, 2026-11-28); T215 selesai

## [2026-11-29] D209. JSON untuk tipe angka selain `int` dan `float` (B9)
- **Konteks:** tabel reference §8: "`int`, `float` and other numbers:
  number; `i128` and `u128` as strings; NaN and infinity as `null`".
  `Json.t` menyimpan bilangan bulat sebagai `Integer(int)` (64 bit
  bertanda), dan bilangan bulat yang tidak muat `int` dibaca sebagai
  `float` (D48, juga `visit_u64` di runtime). `i8`–`i64` dan `u8`–`u32`
  muat di `int`, jadi tepat. `u64` di atas `Int.maxValue` (2^63 - 1)
  tidak: spec tidak bilang bagaimana.
- **(a) `u64` di atas 2^63 - 1, opsi:**
  - (A) **`Json.t` mendapat kasus tersembunyi** untuk bilangan bulat
    2^63 sampai 2^64 - 1. `Json.parse` (di Hex dan di runtime) membuatnya
    sebagai ganti `float`, `Json.print` menulis angkanya, reader `float`
    menerimanya sebagai float. `Json.t` opaque, jadi tidak ada API publik
    yang berubah; `u64` bolak-balik tepat (seperti `serde_json`, yang
    punya `u64` sendiri).
  - (B) Ditulis sebagai `float`: `U64.maxValue` menjadi
    `18446744073709552000`, yang di luar rentang `u64` saat dibaca;
    tidak bolak-balik.
  - (C) `u64` selalu string, seperti `i128`; bertentangan dengan tabel.
  - **Usulan:** (A).
- **(b) Error decode untuk angka di luar rentang atau pecahan.**
  `decodeError` tidak punya varian untuk itu.
  - (A) `WrongType` dengan rentangnya di `expected` dan angkanya di
    `found`: `expected u8 (0 to 255) at $.age, found 300`, dan `found
    1.5` untuk pecahan; bukan angka tetap `found string`. `i128`/`u128`
    dari string yang bukan angka: `expected an i128 in a string at $.id,
    found string`, seperti `@Json.string` sekarang.
  - (B) Varian baru `OutOfRange({path, expected, found})`: API publik
    berubah, `switch` pengguna atas `decodeError` tidak lengkap lagi.
  - **Usulan:** (A).
- **(c) `f32`.** Ditulis sebagai teks terpendek `f32`-nya (`0.1f32`
  menjadi `0.1`, bukan `0.10000000149011612`), NaN dan tak hingga
  `null` seperti `float`. Angka di luar rentang `f32` (`1e39`): (A)
  error seperti (b) (`expected f32 at $.x, found 1e39`), atau (B)
  menjadi tak hingga seperti `as f32` di Rust.
  - **Usulan:** (A).
- **(d) Atribut.** `@Json.string` untuk semua angka (di `i128`/`u128`
  tidak mengubah apa pun), dan `@Json.default` menerima literal tipe
  field dengan akhirannya (`@Json.default(0u8)`), karena literal tanpa
  akhiran adalah `int` (§2).
  - **Usulan:** seperti itu.
- **Keputusan (Damaera, 2026-11-29):** semua sesuai usulan: (a)(A),
  (b)(A), (c)(A) dan (d).
- **Status:** diputuskan (Damaera, 2026-11-29); B9 selesai

## [2026-11-29] D210. Situs dokumentasi Hex, dibuat dengan Hex (`docs/plan-docs.md`)
- **Konteks:** Damaera (2026-11-29): "ini kita sudah bisa bikin docs hex,
  dari hex ga ya? bikin plan docs, terpisah dari milestone?" Yang diperiksa
  hari itu, dengan `hex` dari working tree:
  - **Sudah bisa:** situs statis dari satu router. Program percobaan di
    luar repo (tiga file, sekitar 60 baris) menulis tiga halaman lewat
    `Http.prerender` (T205), dengan route bertipe (`@deriving(Http.Route)`
    dan `Http.href`, T172) dan isi yang dibaca dari `docs/spec/*.md` dengan
    `Fs.readText`. `hex dev` me-reload browser (T178). Doc comment
    stdlib lengkap dan contohnya dijalankan (T192, D114: 846 contoh).
  - **Belum bisa:** Markdown. Spec dan doc comment semuanya Markdown
    (reference §1), dan tidak ada yang membacanya: program percobaan hanya
    bisa menaruh file spec di dalam `<pre>`, dan `hex doc` menampilkan
    doc comment mentah, dengan backtick dan pagar kodenya
    (`crates/hex-cli/src/doc.rs`, `.doc { white-space: pre-wrap }`).
  - **Belum ada juga:** keluaran `hex doc` yang bisa dibaca program (hanya
    HTML, D211); sorot sintaks di luar editor
    (`editors/vscode/syntaxes/hex.tmLanguage.json`); pencarian; pengecekan
    tautan di dalam teks; `Http.static` dan `Mime` (T216, belum selesai;
    hanya perlu untuk melayani, bukan untuk build statis); dan blok kode
    di spec hanya di-parse (`crates/hex-syntax/tests/corpus.rs`), tidak
    dicek tipenya atau dijalankan.
- **Diputuskan (Damaera, 2026-11-29),** lewat lima pertanyaan dengan
  usulan:
  1. **Isi:** referensi bahasa (`docs/spec/overview.md` dan
     `reference.md`) dan referensi stdlib (`docs/spec/stdlib.md` dan doc
     comment `lib/core` serta `lib/hex`). Panduan atau tutorial dan
     halaman contoh tidak dipilih, jadi tidak ada di rencana ini.
  2. **Sumber:** Markdown yang ada, dirender oleh modul bawaan `Markdown`,
     yang dimajukan dari "setelah M6" (D192 diubah). Spec tetap satu
     salinan dan tetap sumber kebenaran; situs hanya menampilkannya.
  3. **`hex doc`:** flag baru `hex doc --json`, dan situs merender datanya
     di Hex dengan layout-nya sendiri (D211).
  4. **Bahasa situs:** Inggris, seperti semua sumbernya.
  5. **Host:** diputuskan nanti. Rencana berhenti di folder `dist/` yang
     bisa dilayani host statis mana pun.
  6. Rencananya terpisah dari milestone, dengan tugas berawalan `DOC`.
- **Masih terbuka** (usulannya dipakai di draf rencana sampai dijawab):
  - **(a) Letak paket situs.** Opsi: (A) `docs/site/`, di samping
    `docs/spec/` yang dibacanya; (B) `site/` di root repo; (C)
    `examples/docs/`, di samping `examples/site/`. Usulan: (A). Ia bukan
    contoh untuk pengguna, dan isinya milik `docs/`.
  - **(b) Sorot sintaks.** Opsi: (A) pewarna kecil yang ditulis di Hex di
    paket situs (komentar, string, angka, kata kunci, nama berhuruf
    besar), keluarannya `<span class="...">`, tanpa JavaScript; (B) token
    dari lexer compiler lewat `hex doc --json`, yang hanya menjangkau
    contoh di doc comment, bukan blok di spec; (C) pustaka JavaScript di
    browser dengan grammar TextMate yang sudah ada; (D) tanpa sorot.
    Usulan: (A): statis, satu jalur untuk blok spec (`rescript`) dan
    contoh (`hex`), dan tidak menambah apa pun ke stdlib. Blok `rust`,
    `toml` dan `sql` tampil polos.
  - **(c) Pencarian.** Opsi: (A) build menulis `search.json` (nama modul,
    item, signature, kalimat pertama, judul bab) dan satu skrip kecil
    tulisan tangan di `public/` mencarinya di browser; (B) alat luar
    seperti Pagefind; (C) tanpa pencarian. Usulan: (A), di fase terakhir;
    situs tetap utuh tanpa JavaScript lewat halaman indeks semua item.
  - **(d) Bagian spec yang sementara.** Reference §14 ("Provisional
    decisions"), stdlib §9 ("Open questions") dan baris nama di overview
    ("Keep both, or adjust?") adalah catatan kerja. Opsi: (A) tampil apa
    adanya; (B) disembunyikan lewat daftar bab di paket situs. Usulan:
    (A), supaya situs tidak punya daftar pengecualian terhadap spec.
  - **(e) Host** (ditunda Damaera): host statis, atau binary situs
    sendiri dengan `Http.serve` (butuh T216 dan TLS atau proxy).
- **Keputusan (Damaera, 2026-11-29, DOC1):** (a)–(d) sesuai usulan:
  - **(a)** paket situs di `docs/site/`;
  - **(b)** pewarna kecil yang ditulis di Hex di paket situs, tanpa
    JavaScript; blok `rust`, `toml` dan `sql` tampil polos;
  - **(c)** `search.json` dari build dan satu skrip kecil tulisan tangan
    di `public/`, di fase terakhir, dengan halaman indeks semua item
    untuk yang tanpa JavaScript;
  - **(d)** bagian spec yang sementara tampil apa adanya; yang tidak
    pantas tampil dibetulkan di spec-nya (DOC13).
- **Status:** diputuskan (Damaera, 2026-11-29: 1–6 dan (a)–(d)); (e)
  diputuskan di D251 (2026-12-01): belum di-host, terbit bersama rilis
  bahasa. DOC0–DOC14 selesai 2026-12-01; DOC15 menunggu rilis

## [2026-11-29] D211. `hex doc --json`
- **Konteks:** overview ("Tools") hanya berkata `hex doc` adalah
  "Documentation generated from pub items and doc comments". Sekarang ia
  menulis satu halaman HTML per modul ke `target/doc/` (paket ini,
  dependency-nya dan `std`: 61 halaman std), dengan signature yang
  bertautan, doc comment sebagai teks mentah, dan contoh `example...` dari
  file test. D210 poin 3 memilih flag `--json` supaya situs dokumentasi
  merender data yang sama di Hex. Data itu sudah terkumpul di satu tempat
  (`Page` dan `DocItem` di `crates/hex-cli/src/doc.rs`); yang belum ada
  hanya penulisnya. Bentuknya tidak disebut spec.
- **Pertanyaan dan usulan:**
  - **(a) Ke mana ditulis.** (A) `target/doc/doc.json`, satu file, dan
    HTML tidak ditulis saat `--json`; (B) ke stdout. Usulan: (A),
    seperti `hex doc` biasa yang mencetak `wrote target/doc/index.html`.
  - **(b) Isinya.** Usulan: `{"version": 1, "package": ..., "modules":
    [...]}`. Tiap modul: `group` (nama paket, nama dependency, atau
    `std`), `module`, `origin` (`core`, `builtin` dengan `path` seperti
    `hex/http`, `tests`, atau tidak ada), `hidden`, `doc`, `examples` dan
    `items`. Tiap item: `name` (juga anchor-nya), `kind` (`let`, `type`,
    `trait`, `module`), `signature` sebagai teks, `links` (rentang di
    dalam signature dengan modul dan item yang ditunjuknya, yaitu yang
    sekarang dihitung `linkify`), `doc` (Markdown, tanpa penanda `/**`)
    dan `examples`. Item di dalam trait dan modul bersarang ditulis
    seperti di HTML sekarang.
  - **(c) Stabilitas.** (A) dijanjikan ke pengguna dan ditulis di spec;
    (B) satu baris di overview dan bentuknya di `hex help doc`, dengan
    `version`, dan boleh berubah sebelum v0.1. Usulan: (B).
  - **(d) Modul yang ditulis.** Sama dengan HTML: paket ini, dependency
    dan `std`. Situs memakai grup `std` saja. `hex doc` tetap butuh
    `hex.toml`; paket situs sendiri memenuhinya.
  - **(e) Markdown di HTML `hex doc`.** Sesudah `pulldown-cmark` masuk
    lewat D192, `hex doc` biasa bisa merender doc comment dengannya, di
    Rust. Opsi: (A) ya, sebagai tugas kecil tersendiri (DOC6) yang tidak
    menghalangi situs; (B) tidak, `hex doc` dibiarkan sampai ada
    kebutuhan. Usulan: (A): T185 meminta `hex doc` "terbaca utuh", dan
    paket pengguna tidak punya situs sendiri.
- **Keputusan (Damaera, 2026-11-29, DOC1):** semua sesuai usulan:
  - **(a)** `target/doc/doc.json`, satu file; HTML tidak ditulis saat
    `--json`;
  - **(b)** isi seperti usulan: `signature` sebagai teks dengan `links`
    berupa rentang, bukan tipe sebagai pohon JSON;
  - **(c)** (B): satu baris di overview, bentuknya di `hex help doc`,
    `version: 1`, boleh berubah sebelum v0.1;
  - **(d)** modul yang sama dengan HTML, tanpa flag pemilih;
  - **(e)** (A): HTML `hex doc` ikut merender Markdown, sebagai DOC6.
- **Status:** diputuskan (Damaera, 2026-11-29); DOC5 dan DOC6 belum
  dikerjakan

## [2026-11-29] D212. Bentuk `Markdown.t` (DOC2)
- **Konteks:** D192 (a) memutuskan `Markdown.t` adalah variant terbuka
  (bisa di-`switch`), dibuat dari event pulldown-cmark, dengan nama dan isi
  konstruktornya ditulis di spec di DOC2. Bentuk ini sulit diubah sesudah
  dipakai, jadi DOC2 menulis usulan di stdlib §6 ("Markdown") dan setiap
  pilihan yang tidak dijawab D192 ditanyakan di sini. Yang dibaca
  (2026-11-29): dokumentasi pulldown-cmark 0.13.6 di docs.rs (`Event`:
  13 varian; `Tag`: 23 varian; `CodeBlockKind`, `LinkType`, `Alignment`,
  `BlockQuoteKind`, `Options`; `Parser::reference_definitions` dan
  `into_offset_iter`), dan mdast sebagai pembanding nama. Yang dibutuhkan
  situs (D192, "Yang dibutuhkan situs"): blok kode dengan bahasa dan info
  string, judul dengan tingkat dan id, tautan dan gambar dengan tujuan dan
  judul, tabel dengan perataan, daftar bernomor dengan angka awal, task
  list, footnote, HTML mentah sebagai simpul sendiri. Usulan yang ditulis
  di spec:

  ```rescript
  type align = Left | Center | Right
  type rec block =
    | Paragraph(array<inline>)
    | Heading({level: int, id: string, children: array<inline>})
    | BlockQuote(array<block>)
    | List({start: option<int>, tight: bool, items: array<item>})
    | CodeBlock({lang: option<string>, info: string, text: string})
    | Table({align: array<option<align>>, head: array<cell>, rows: array<array<cell>>})
    | FootnoteDefinition({label: string, children: array<block>})
    | HtmlBlock(string)
    | Rule
  and inline =
    | Text(string) | Code(string)
    | Emphasis(array<inline>) | Strong(array<inline>) | Strikethrough(array<inline>)
    | Link({url: string, title: option<string>, children: array<inline>})
    | Image({url: string, title: option<string>, alt: string})
    | FootnoteReference(string) | InlineHtml(string) | SoftBreak | HardBreak
  and item = {checked: option<bool>, children: array<block>}
  and cell = array<inline>
  type t = array<block>
  ```

- **Pertanyaan:**
  - **(a) Satu tipe atau dua, dan apa `t`.** Opsi: (A) dua variant,
    `block` dan `inline`, dan `t = array<block>`: judul tidak bisa berisi
    paragraf, `switch` atas blok tidak perlu cabang inline, dan sepotong
    dokumen (satu bab, satu blok `[b]`) adalah dokumen juga, jadi
    `toHtml` jalan untuknya; (B) satu variant `t` untuk semuanya, seperti
    `Html.t` dan mdast, dengan `Document(array<t>)`: lebih sedikit tipe,
    tetapi bentuk yang salah (paragraf di dalam tautan) bisa dibuat dan
    setiap `switch` butuh `_`; (C) dua variant dan `t` sebuah record
    `{blocks: array<block>}`, yang memberi tempat untuk definisi tautan
    atau footnote nanti, tetapi bab yang dipotong harus dibungkus lagi.
    D192 (a) menyebut "`Markdown.t` variant terbuka"; di (A) `t` adalah
    nama untuk array, dan variant-nya `block` dan `inline`, keduanya
    terbuka. Usulan: (A).
  - **(b) Daftar rapat dan longgar.** pulldown-cmark tidak memberi tanda
    rapat; di daftar rapat teks item datang tanpa `Paragraph`. Opsi: (A)
    `tight: bool` di `List`, dan teks item selalu `Paragraph` (seperti
    `spread` di mdast; CommonMark menentukan longgar per daftar); (B)
    seperti event-nya: blok baru `Plain(array<inline>)` untuk teks item
    rapat, seperti pandoc; (C) tanpa tanda, selalu longgar (HTML-nya
    berbeda dari CommonMark). Usulan: (A).
  - **(c) Posisi di sumber.** pulldown-cmark memberinya lewat
    `into_offset_iter`. Opsi: (A) tidak ada sekarang; nanti bisa jadi
    field opsional (`line?: int`) yang tidak perlu ditulis kode yang
    membuat blok, jadi tidak memecah apa pun; (B) `line` di setiap blok
    sekarang (pesan DOC11 bisa menyebut baris, tetapi blok buatan tangan
    harus mengisinya); (C) fungsi kedua yang memberi posisi. Usulan: (A);
    pesan DOC11 menyebut halaman, teks tautan dan tujuannya, tanpa baris.
  - **(d) Footnote.** Opsi: (A) definisi sebagai blok
    `FootnoteDefinition` di tempat ditulis dan referensi sebagai inline
    `FootnoteReference(label)`, seperti event dan mdast; `toHtml`
    mengumpulkannya di akhir cara GitHub (bernomor menurut referensi
    pertama, dengan tautan balik, yang tidak dirujuk dibuang); (B)
    `parse` memindahkan definisi ke field record `t` (butuh (a)(C)); (C)
    seperti (A), tetapi `toHtml` merendernya di tempat, seperti
    `push_html` pulldown-cmark. Usulan: (A). Akibatnya: merender blok
    satu per satu (`toHtml([b])`) kehilangan penomoran; spec
    menyebutnya.
  - **(e) Definisi tautan** (`[hex]: https://hex.sh`). pulldown-cmark
    tidak memberi event untuknya, hanya `reference_definitions()`. Opsi:
    (A) tidak disimpan: tautan yang memakainya sudah membawa `url` dan
    `title`; (B) blok `Definition({label, url, title})` seperti mdast,
    supaya definisi yang tidak terpakai bisa dicek; (C) field record di
    `t`. Usulan: (A).
  - **(f) Soft break.** Opsi: (A) simpul `SoftBreak`, `toHtml` menulis
    baris baru (seperti event-nya; render sendiri bisa memilih spasi atau
    `<br>`); (B) digabung ke `Text` sebagai `"\n"`, seperti mdast; (C)
    digabung sebagai spasi. Usulan: (A).
  - **(g) Kapan id judul dihitung.** D192 (c): `toHtml` memberi id cara
    GitHub. Opsi: (A) `parse` menghitungnya untuk seluruh teks dan
    menyimpannya di `Heading.id`; `toHtml` menulisnya. Bab yang dipotong
    memakai id yang sama dengan file utuhnya (sama dengan tampilan GitHub
    atas file itu), dan daftar isi serta pengecek tautan membacanya
    langsung; (B) `toHtml` menghitungnya per panggilan, `Heading` tanpa
    `id`: unik hanya di dalam satu panggilan, jadi render per blok bisa
    kembar. Usulan: (A). Blok buatan tangan menulis `id` sendiri
    (kosong berarti tanpa atribut `id`).
  - **(h) Autolink GFM tanpa `< >`.** D192 poin 3 memilih "autolink"
    dari GFM, tetapi pulldown-cmark 0.13.6 tidak punya ekstensi autolink
    GFM (tidak ada flag `ENABLE_*` untuknya): `www.hex.sh` dan
    `https://hex.sh` tanpa `< >` tetap teks; autolink CommonMark
    (`<https://hex.sh>`) jalan. Opsi: (A) hanya autolink CommonMark, dan
    spec menyebutnya (ketiga file spec tidak punya URL telanjang di luar
    blok kode); (B) DOC3 mencari URL di event `Text` sendiri menurut
    aturan GFM (`www.`, `http(s)://`, email; tanda baca di ujung), dengan
    test dari spec GFM; (C) crate lain (comrak), yang mengubah D192 poin
    2. Usulan: (A), dan (B) jadi usulan terpisah kalau dibutuhkan.
  - **(i) URL berbahaya tanpa `~allowHtml`.** Meng-escape HTML mentah
    (D192 (b)) belum membuat teks tak tepercaya aman:
    `[x](javascript:alert(1))` tetap tautan yang menjalankan skrip. Opsi:
    (A) tanpa `~allowHtml`, tujuan `javascript:`, `vbscript:`, `file:`
    dan `data:` selain gambar PNG, GIF, JPEG dan WebP menjadi `href` atau
    `src` kosong, seperti mode aman cmark-gfm; dengan `~allowHtml=true`
    lolos apa adanya; (B) tidak disaring, dan spec memperingatkan; (C)
    selalu disaring. Usulan: (A). `Markdown.t` sendiri tetap memuat
    tujuan aslinya.
  - **(j) Rincian kecil** (usulan seperti di spec): `lang` dan `title`
    sebagai `option<string>`, bukan `""` (pulldown-cmark memberi `""`
    untuk judul yang tidak ada); `info` utuh di samping `lang`; `alt`
    gambar sebagai teks polos, bukan `array<inline>` (seperti mdast; HTML
    hanya memakai teksnya); perataan kolom `option<align>`, karena
    `Alignment::None` bertabrakan dengan `None` milik `option`; `checked`
    di record `item`, bukan event sendiri; nama `BlockQuote`, `CodeBlock`,
    `HtmlBlock`/`InlineHtml` dan `Rule` mengikuti pulldown-cmark, dan
    tidak ada nama yang sama di `block` dan `inline`; penanda daftar
    (`-`, `*`, `.`, `)`) tidak disimpan karena pulldown-cmark tidak
    memberinya; sel tabel di HTML memakai atribut `align`, seperti
    keluaran spec GFM, bukan `style`.
- **Usulan:** (a)(A), (b)(A), (c)(A), (d)(A), (e)(A), (f)(A), (g)(A),
  (h)(A), (i)(A), dan (j) seperti di spec. Spec stdlib §6 sudah ditulis
  dengan usulan ini; kalau ada yang dijawab lain, bagian itu dan
  contohnya diubah sebelum DOC3.
- **Keputusan (Damaera, 2026-11-29):** semua sesuai usulan: (a)(A) dua
  variant dan `t = array<block>`; (h)(A) hanya autolink CommonMark, jadi
  "autolink" di D192 poin 3 berarti `<https://hex.sh>`, dan autolink GFM
  tidak dibaca; (i)(A) tujuan berbahaya dikosongkan tanpa `~allowHtml`;
  dan (b)–(g) serta (j) seperti di spec. Stdlib §6 tidak perlu diubah.
- **Status:** diputuskan (Damaera, 2026-11-29); DOC2 selesai, DOC3 dan
  DOC4 belum dikerjakan

## [2026-11-29] D213. Halaman 404 sendiri, di server dan di `Http.prerender` (temuan DOC7)
- **Konteks:** ditemukan saat membuat paket situs dokumentasi
  (`docs/site/`, DOC7 di `docs/plan-docs.md`). Stdlib §5 tidak menyebut
  apa jawaban router untuk alamat yang tidak cocok dengan route mana pun.
  Sekarang `Http.router` menjawab 404 dengan teks polos `not found`, dan
  tidak ada cara menggantinya (`Http.notFound` atau route cadangan tidak
  ada). Handler route bertipe bisa menjawab 404 dengan halamannya sendiri
  (`Http.html(page, ~status=404)`), tetapi hanya untuk alamat yang cocok
  dengan sebuah route, misalnya `/std/TidakAda`. `Http.prerender`
  menolak jawaban selain 200 (`BadStatus`, D164), jadi tidak bisa menulis
  `404.html`, file yang dicari host statis untuk alamat yang tidak ada.
- **Opsi:**
  - (a) Tidak ada perubahan stdlib. Program yang butuh `404.html`
    menulisnya sendiri sesudah `Http.prerender`:
    `Fs.writeText(Path.join([outDir, "404.html"]),
    Html.toString(Pages.notFound()))`. Server tetap menjawab teks polos
    untuk alamat di luar route.
  - (b) `Http.notFound(r, handler)` di router: jawaban untuk request yang
    tidak cocok dengan route mana pun, lewat middleware seperti route
    lain. `Http.prerender` mendapat `~notFound="404.html"` yang menulis
    jawaban itu (status 404 diterima hanya di sana).
  - (c) Hanya di `Http.prerender`: `~notFound: option<Html.t>`, tanpa
    mengubah router.
- **Usulan:** (a) untuk situs dokumentasi sekarang (masuk DOC14, tanpa
  menunggu apa pun), dan (b) sebagai usulan untuk fase server web M6, di
  dekat T217 (middleware), karena server sungguhan juga butuh halaman 404
  di dalam layout-nya. (c) menambah API yang hanya menjawab separuhnya.
- **Keputusan (Damaera, 2026-11-29):** sesuai usulan. (a) untuk situs
  dokumentasi sekarang: build menulis `404.html` sendiri (DOC14). (b)
  untuk M6: `Http.notFound(r, handler)` di router dan `~notFound` di
  `Http.prerender`, di fase server web dekat T217. Nomor tugasnya
  diberikan di rencana M6 oleh sesi yang mengerjakan fase itu, dan
  stdlib §5 ditulis di tugas itu; catatannya ada di bawah T217.
- **Status:** diputuskan (Damaera, 2026-11-29); (a) menunggu DOC14, (b)
  dikerjakan di T217 (rinciannya D239); (a) selesai di DOC14
  (4fa8926, 2026-12-01): karena (b) sudah ada saat itu, `404.html`
  ditulis lewat `Http.notFound` dan `Http.prerender(~notFound=...)`,
  bukan dengan `Fs` sendiri

## [2026-11-29] D214. Kehabisan memori: seluruh program, atau task-nya saja (B6)
- **Konteks:** spec tidak menyebut kehabisan memori. Reference §11
  bilang bug membuat task-nya panic, dan `Task.isolate` mengubah panic
  menjadi `Error`. Tetapi runtime memanggil `panic_message("out of
  memory")`, yang menulis pesan lalu keluar dengan status 101 dari mana
  pun, juga di dalam `Task.isolate`: `Array.make(2^60, "x")`,
  `Bytes.alloc`, string besar (R7). Yang tertangkap hanya cek di Hex
  sebelum alokasi: `String.repeat`, dan sejak B6 `padStart`/`padEnd`,
  panic "makes a string too long" untuk hasil di atas 2^61 karakter, yang
  tidak bisa diberi ukuran. Ukuran yang bisa dihitung tetapi tidak bisa
  dialokasikan (`"é"->String.padEnd(2^61, "é")`,
  `Crypto.randomBytes(Int.maxValue)`) mengakhiri program. B6 mengganti
  abort (SIGABRT, status 134) dengan jalur itu; tugas B6 mengira OOM
  runtime sudah bisa ditangkap `Task.isolate`, padahal belum di mana pun.
- **Opsi:**
  - (A) Seperti sekarang: kehabisan memori mengakhiri program dengan
    `panic: out of memory` dan status 101, seperti `fatal error: out of
    memory` di Go dan abort di Rust. Fungsi stdlib yang menerima panjang
    memeriksa di Hex panjang yang mustahil (di atas 2^61 karakter), dan
    itu panic biasa yang bisa ditangkap.
  - (B) Kehabisan memori hanya menghentikan task-nya: alokasi di runtime
    mencatat panic (`panic::record`), dan kode hasil compile memeriksa
    dan unwind sesudah setiap panggilan runtime yang mengalokasikan.
    Perubahan codegen di kedua backend, satu cek lagi sesudah tiap
    alokasi di jalur cepat, dan unwind sendiri bisa butuh memori saat
    memori habis.
  - (C) Di antara keduanya: hanya fungsi stdlib dengan panjang dari
    pengguna (`Array.make`, `Array.withCapacity`, `Bytes.alloc`,
    `String.repeat`, `padStart`/`padEnd`, `Crypto.randomBytes`,
    `Crypto.pbkdf2Sha256`) yang mencoba alokasi dan, kalau gagal, memberi
    panic yang bisa ditangkap (runtime memberi null, Hex memanggil
    `panic`). Alokasi lain tetap seperti (A).
- **Usulan:** (A) untuk sekarang, dan (C) kalau muncul kebutuhan nyata.
  Panjang yang datang dari klien sebaiknya dibatasi oleh programnya
  sendiri, seperti `~maxBytes` di `Http`.
- **Catatan nomor:** ditulis sebagai D211 di branch B6, bersamaan dengan
  D211 `hex doc --json` di `main`; dinomori ulang D214 saat merge.
- **Keputusan (Damaera, 2026-11-29):** (A), sesuai usulan.
- **Status:** diputuskan (Damaera, 2026-11-29); B6 selesai

## [2026-11-29] D215. Contoh yang bisa dijalankan dari situs dokumentasi (playground)
- **Konteks:** Damaera (2026-11-29): "enaknya docs nya bisa di run". Rust
  dan Go punya ini: contoh di dokumentasi std Rust membuka Rust
  Playground, dan fungsi `Example` di pkg.go.dev bisa diedit dan
  dijalankan; keduanya mengompilasi di server yang di-sandbox, bukan di
  browser. Elixir tidak: HexDocs statis, contohnya dijalankan sebagai
  doctest, dan sebagian panduan dibuka di Livebook milik pembaca. (Ini
  dari pengetahuan sesi perencana, tidak dicek ulang ke situsnya hari
  itu.) Hex sekarang setara Elixir: contoh di doc comment dijalankan
  `hex test` (D114), tetapi tidak dari halaman. Rencana dokumentasi
  menaruh playground di "Tidak termasuk", dan situsnya statis (D210 poin
  5).
- **Opsi:**
  - (a) **Tanda saja:** tiap contoh yang dijalankan `hex test` diberi
    tanda di halaman ("checked when the docs are built"); yang berpagar
    `hex ignore` tidak. Tanpa server, masuk DOC9.
  - (b) **Server playground:** endpoint yang menerima kode, menjalankan
    `hex build` lalu binary-nya, dan mengembalikan keluaran serta pesan
    error. Servernya bisa ditulis di Hex (`Http.serve`, `Process.run`).
    Yang berat adalah sandbox untuk kode sembarang dari internet:
    isolasi (container atau VM kecil), batas waktu, memori, proses dan
    jaringan, serta batas permintaan per alamat. Situs tidak lagi statis
    murni, jadi bergantung pada host (D210 (e)). Tombol "Run" di tiap
    contoh, dan hasilnya tampil di bawahnya.
  - (c) **Di browser lewat WASM:** compiler dan program jalan di
    browser. Hex tidak punya jalurnya: island WASM dibatalkan (D133), dan
    compiler sendiri harus bisa jalan di browser. Jauh lebih besar dari
    seluruh rencana dokumentasi.
  - (d) **Tautan keluar:** tombol yang menyalin contoh sebagai satu file
    siap `hex build`, tanpa menjalankannya.
- **Pertanyaan di dalam (b),** kalau dipilih: sandbox apa dan di mesin
  siapa; apakah contoh boleh memakai `Fs`, `Net` dan `Process`; berapa
  batasnya; dan apakah modul bawaan yang butuh layanan (`Postgres`)
  dimatikan.
- **Usulan:** (a) sekarang, karena benar dan murah; (b) sebagai fase
  lanjutan sesudah DOC14, diputuskan bersama host di DOC15; (c) tidak.
- **Status:** diputuskan lewat D306 (Damaera, 2026-12-02): (a) sekarang,
  (c) sesudah WASM (M8, T311); (b) dan (d) tidak sekarang.

## [2026-11-29] D220. Variabel tipe di anotasi `let` lokal (B11)
- **Konteks:** B11: fungsi generik lokal beranotasi tidak bisa dipakai.
  ```rescript
  let outer = (x: 'a): ('a, int) => {
    let h = (z: 'b): 'b => z
    (x, h(1) + String.length(h("ab")))
  }
  ```
  memberi "expected `'b`, found `int`". Generalisasi `let` lokal sendiri
  sudah jalan: D21 butir 8 menggeneralisasi setiap `let` yang nilainya
  fungsi, konstruktor atau literal, tanpa membedakan tingkat atas dan
  lokal, jadi `let id = x => x` di dalam fungsi bisa dipakai untuk `int`
  dan `string` sekaligus. Yang menahan adalah cakupan variabel di
  anotasi: D5 (A) berbunyi "`'a` berlaku untuk seluruh binding `let`",
  dan resolver membacanya sebagai binding tingkat atas
  (`TypeVars::Implicit`, satu per item, `resolve.rs`). Jadi `'b` milik
  `outer`, kaku sepanjang `outer`, dan tidak pernah digeneralisasi
  bersama `h`. Akibatnya `'b` yang hanya muncul di anotasi lokal tidak
  berguna: `outer` tidak menyebutnya, jadi tidak ada yang bisa
  memilihnya. Reference §4 dan §5 tidak menyebut cakupan ini.
- **Bahasa lain:** OCaml sama dengan Hex sekarang (`'b` milik definisi
  tingkat atas, jadi contoh di atas ditolak). Haskell tanpa
  `ScopedTypeVariables` memberi setiap signature variabelnya sendiri.
  Rust dan TypeScript menulis parameter generik fungsi dalam secara
  eksplisit (`fn h<T>`, `<T>(z: T) => z`), dan Rust melarang fungsi dalam
  memakai generik fungsi luar.
- **Opsi:**
  - (A) **Variabel baru milik `let` terdekat:** nama yang belum disebut
    anotasi `let` yang melingkupinya menjadi variabel `let` lokal itu,
    kaku di dalamnya (D5 tetap) dan digeneralisasi bersamanya menurut D21
    butir 8. Nama yang sudah disebut anotasi luar tetap variabel luar,
    seperti sekarang (`let g = (y: 'a): 'a => y` di dalam `outer` memakai
    `'a` milik `outer`). Contoh di atas jalan. Kalau nilai `let` lokal itu
    bukan fungsi, konstruktor atau literal, variabelnya tidak bisa
    digeneralisasi, dan error yang sama dengan `let` tingkat atas
    (`not_generic`, "this binding cannot be generic over `'b`") berlaku.
  - (B) **Tetap seperti OCaml:** `'b` milik seluruh binding tingkat atas.
    Fungsi lokal yang generik hanya bisa ditulis tanpa anotasi. Yang
    diperbaiki hanya pesannya: `'b` di anotasi lokal yang tidak disebut
    binding luar diberi error sendiri yang menyarankan menghapus
    anotasinya.
- **Usulan:** (A). Itu yang diharapkan pembaca TypeScript dan Rust
  (fungsi dalam beranotasi bisa generik), tidak mengubah arti program
  yang sekarang sah (variabel yang disebut anotasi luar tetap milik
  luar), dan yang sekarang ditolak memang tidak berguna. Kerjanya: resolver
  membuka lapisan `TypeVars` baru untuk anotasi `let` lokal (nama yang
  ditemukan di lapisan luar tetap milik luar), dan checker membuat
  variabel kaku untuk lapisan itu pada level `let`-nya, bukan
  `ITEM_LEVEL`, supaya `generalize` mengambilnya. Reference §4 mendapat
  satu kalimat tentang cakupan ini.
- **Keputusan:** (A) Generik lokal (Damaera, 2026-11-29). Variabel tipe
  yang pertama disebut di anotasi `let` lokal milik `let` itu dan
  digeneralisasi bersamanya; nama yang sudah dipakai anotasi luar tetap
  milik luar. Reference §5 mendapat butir "Type variables".
- **Status:** diputuskan (Damaera, 2026-11-29); B11 selesai

## [2026-11-29] D222. Bentuk `Http.static` (T216)
- **Konteks:** stdlib §5 hanya berkata: `Http.static(dir, ~prefix,
  ~cacheControl)` melayani folder dengan `ETag`, `Last-Modified`, satu
  `Range` dan berkas yang sudah dikompres bila klien mau; path yang
  keluar dari folder ditolak; tidak ada yang dilayani kalau route tidak
  menyebutnya. Catatan DOC7 di T216: route string menang atas route
  bertipe, jadi `/:name` menjawab `/style.css` dengan 404 sebelum berkas
  statis dicoba, dan `~prefix="/"` harus jatuh ke route lain kalau berkas
  tidak ada. Yang belum ditentukan:
- **(a) Urutan dengan route.** (1) Static dicoba **lebih dulu** untuk
  `GET`/`HEAD`: berkas ada, dilayani; tidak ada, request jalan ke route
  seperti biasa (middleware tetap membungkus keduanya). Beberapa
  `Http.static` dicoba menurut urutan ditambahkan. (2) Static hanya
  dicoba kalau tidak ada route yang cocok; `/:name` lalu menelan
  `/style.css`. Biaya (1): satu `stat` per `GET`, juga untuk route
  dinamis, hanya di router yang memanggil `Http.static`.
- **(b) `~cacheControl`.** `string`, nilai bawaan (1) `"no-cache"` (boleh
  disimpan, selalu dicek ke server lewat ETag; aman untuk berkas tanpa
  sidik), atau (2) tanpa header (tebakan heuristik browser dari
  `Last-Modified`), atau (3) `"public, max-age=0"` seperti Express.
  Pengguna aset bersidik menulis `~cacheControl="public,
  max-age=31536000, immutable"`. Tanpa cara memberi nilai berbeda per
  berkas di T216 (dua `Http.static` dengan prefix berbeda cukup).
- **(c) Bentuk ETag.** (1) Kuat, dari ukuran dan waktu ubah:
  `"<ukuran hex>-<mtime ms hex>"`, ditambah `-br`/`-gz` untuk varian
  terkompres; murah, tanpa membaca isi; berubah kalau berkas ditulis
  ulang dengan isi sama. (2) Hash isi (SHA-256, dipotong): stabil di
  antara deploy, tetapi seluruh berkas dibaca per request atau disimpan
  di memori (cache yang harus dibatalkan). (3) Lemah `W/"..."`. Usulan
  (1).
- **(d) Folder.** Path berakhir `/` (atau `/` sendiri) melayani
  `index.html` di folder itu bila ada; `/docs` tanpa garis miring untuk
  folder yang punya `index.html` juga melayani `docs/index.html` tanpa
  pengalihan (sama seperti `Http.prerender` menulis `about/index.html`
  untuk `/about`, D123); folder tanpa `index.html`, tanpa daftar isi:
  jatuh ke route lain (404). Pilihan lain: 301 ke `/docs/`
  (link relatif benar, satu round trip lebih).
- **(e) Yang ditolak.** Segmen `..` (juga `%2e%2e`, `%2f`, `\`, NUL, UTF-8
  rusak), segmen berawal titik (`.git`, `.env`; pilihan lain: hanya `..`),
  dan symlink yang titik akhirnya keluar dari `dir` (`realPath` di luar
  `realPath(dir)`): (1) **404 untuk semuanya dan jatuh ke route lain**,
  tidak membocorkan apa yang ada; (2) 403 untuk traversal dan symlink
  keluar, 400 untuk percent-encoding rusak, 404 untuk yang lain (seperti
  `serve-static`); dengan (2) `~prefix="/"` tidak bisa jatuh ke route
  lain untuk path itu. Usulan (1).
- **(f) Rincian dari RFC 9110 yang ikut tanpa menambah fitur:**
  `Accept-Ranges: bytes` selalu; `If-None-Match` (cocok lemah, daftar,
  `*`) dan `If-Modified-Since` (dilewati bila `If-None-Match` ada)
  menjawab 304 dengan `ETag`, `Last-Modified`, `Cache-Control`, `Vary`;
  `If-Range` (ETag atau tanggal; tidak cocok: 200 penuh); `Range: bytes=a-b`,
  `a-`, `-n` untuk satu rentang: 206 dengan `Content-Range`; rentang
  di luar ukuran: 416 dengan `Content-Range: bytes */ukuran`; lebih dari
  satu rentang atau satuan lain: 200 penuh (RFC membolehkan, D199 tidak
  punya `multipart/byteranges`); `HEAD` memberi header yang sama tanpa
  body; selain `GET` dan `HEAD`: jatuh ke route (405 dari router).
  Berkas kecil (sampai 1 MB) dibaca utuh, yang lebih besar dikirim
  sebagai `Body.Stream` dari `Fs.openFile` + `File.seek`/`File.read`
  per 64 KB.
- **(g) Varian terkompres (T159).** Untuk `app.js`, bila `app.js.br`
  (atau `.gz`) ada, **lebih baru atau sama dengan** berkas asli, dan
  `Accept-Encoding` menerimanya (`br` lebih dulu dari `gzip`, `q=0`
  menolak), kirim isinya apa adanya dengan `Content-Encoding`,
  `Content-Type` dari berkas asli, `Vary: Accept-Encoding`, ukuran dan
  Range dari varian itu. `Vary: Accept-Encoding` juga pada jawaban
  tanpa kompresi bila ada varian. Tanpa varian, berkas tidak
  dikompres di sini (`Http.serve ~compress=true` yang melakukannya,
  D160, dan ia melewati jawaban yang sudah punya `content-encoding`).
  Berkas `.br`/`.gz` yang diminta langsung dilayani sebagai berkas biasa.
- **(h) `~prefix`.** `string`, bawaan `"/"`, harus diawali `/` (panic
  kalau tidak, seperti route); `/assets` dan `/assets/` sama; query string
  tidak ikut dibaca; dua `Http.static` dengan prefix yang sama panic.
- **Usulan:** (a) 1, (b) 1, (c) 1, (d) tanpa pengalihan, (e) 1 dengan
  dotfile ditolak, (f), (g) dan (h) seperti ditulis.
- **Status:** diputuskan (Damaera, 2026-11-29: semua usulan)
- **Dikerjakan di T216 (2026-11-29):** sesuai keputusan. Tambahan kecil:
  `Http.stream` yang diberi `content-length` mengirim isinya apa adanya
  (HTTP/1.1 tanpa chunk, HTTP/2 dengan header-nya), supaya `HEAD` dan
  unduhan berkas besar membawa panjangnya; `reason` memuat 206 dan 416.

## [2026-11-29] D223. Metadata berkas untuk `Http.static` (T216)
- **Konteks:** stdlib §3 menyebut `Fs` punya "metadata", tetapi `Fs`
  sekarang tidak punya `stat`, `realPath` atau `exists`; `Http.static`
  butuh ukuran dan waktu ubah (ETag, `Last-Modified`, `Content-Length`,
  `Range`), apakah path berkas atau folder, dan jalur sebenarnya
  tanpa symlink (menolak symlink keluar).
- **Opsi:**
  - (a) **Publik, kecil:** `Fs.stat(path): result<Fs.stat, fsError>`
    dengan `{size: int, modified: Date.t atau ms int, isFile, isDir,
    isSymlink}` (mengikuti symlink; `lstat` belum), dan
    `Fs.realPath(path): result<string, fsError>`. Dengan test, contoh
    doc, dan bagian di stdlib §3. Dibutuhkan juga pengguna lain.
  - (b) **`pub(package)`:** dua fungsi itu ada di `Fs.hex` hanya untuk
    `Http`, tanpa spec baru; API publik menunggu tugas Fs sendiri.
  - (c) Tanpa primitif baru: `Fs.readDir` pada folder induk untuk ada/
    tidaknya, `File.seek(End)` untuk ukuran; tidak ada waktu ubah dan
    tidak ada cara memeriksa symlink, jadi `Last-Modified` dan penolakan
    symlink tidak bisa dipenuhi. Tidak dianjurkan.
- **Di dalam (a) dan (b):** (1) di `Fs.withMemory` `stat` memberi ukuran
  dari isi, `modified` tetap pada epoch 0 (jadi `Last-Modified:
  Thu, 01 Jan 1970 00:00:00 GMT` dan ETag tetap, test snapshot stabil),
  `realPath` memberi path ternormalisasi, tanpa symlink; (2) tidak
  didukung, `Http.static` hanya untuk disk. Usulan (1): `Http.test`
  dengan berkas di memori memberi test tanpa disk.
- **Runtime:** satu fungsi Rust (`hex_fs_stat`) dan satu (`hex_fs_realpath`)
  di `crates/hex-runtime/src/fs.rs`, bentuk seperti `readDirRaw`
  (`result<..., nativeFailure>`, I/O blocking seperti `readBytesRaw`).
- **Usulan:** (b) sekarang, dengan (1): tidak ada API publik baru tanpa
  spec; (a) kalau Damaera mau `Fs.stat` ikut T216.
- **Status:** diputuskan (Damaera, 2026-11-29: semua usulan)
- **Dikerjakan di T216 (2026-11-29):** sesuai keputusan (b) dengan (1).

## [2026-11-29] D224. Modul `Mime` (T216)
- **Konteks:** stdlib §3: `Mime` (`hex/mime`) memberi jenis isi menurut
  nama berkas: `Mime.fromPath`, `Mime.extension`; murni.
  D92: yang di JS `undefined`/`null` menjadi `option`.
- **(a) Bentuk.** `Mime.fromPath(path: string): option<string>`: jenis
  menurut ekstensi terakhir, huruf besar-kecil tidak dibedakan,
  `None` untuk yang tidak dikenal (`Http.static` memakai
  `application/octet-stream`); `Mime.extension(mime: string):
  option<string>`: ekstensi pertama tanpa titik (`"image/jpeg"` ->
  `Some("jpg")`), parameter (`; charset=utf-8`) dan huruf besar
  diabaikan. Pilihan lain: `fromPath` memberi string dan
  `application/octet-stream` bila tidak dikenal.
- **(b) Tabel bawaan**, sekitar 50 entri, dalam kode Hex (tanpa berkas
  data): html/htm, css, js/mjs, json, map, txt, md, csv, xml, svg,
  webmanifest, ico, png, jpg/jpeg, gif, webp, avif, bmp, woff, woff2, ttf,
  otf, eot, wasm, pdf, zip, gz, br, tar, mp3, wav, ogg, mp4, webm, yaml/yml,
  toml, rss, atom. Tabel dari pengguna (`Mime.fromPath(path, ~extra=...)`)
  tidak ada di T216.
- **(c) Charset.** `Mime` memberi jenis tanpa parameter (`text/html`).
  `Http.static` menambah `; charset=utf-8` untuk `text/*`,
  `application/json`, `application/javascript`, `image/svg+xml` dan
  `application/xml` (seperti `Http.text` dan `Http.html`).
- **(d) Letak.** `lib/hex/Mime.hex` (modul bawaan `hex/mime`, D136, dipakai
  dengan namanya: `Mime`), bukan `lib/core`, karena hanya `Http` dan
  program yang menulis berkas yang memakainya; `Http` memanggilnya.
- **Usulan:** (a) `option<string>`, (b), (c) dan (d) seperti ditulis.
- **Status:** diputuskan (Damaera, 2026-11-29: semua usulan)
- **Dikerjakan di T216 (2026-11-29):** sesuai keputusan; tabel ditulis
  sebagai `switch`, bukan array di tingkat modul, karena array itu dibangun
  saat program yang menyebut `Http` mulai.

## [2026-11-29] D225. `tight` untuk daftar yang itemnya tanpa teks langsung (temuan DOC3)
- **Konteks:** stdlib §6 ("Markdown", D212 (b)): "`tight` is CommonMark's
  tight list, whose items toHtml writes without `<p>`". pulldown-cmark
  0.13.6 tidak memberi tanda rapat (`Tag::List(Option<u64>)`, dengan TODO
  di sumbernya); yang terlihat hanya bahwa paragraf item daftar rapat
  dibuang. Jadi DOC3 (`crates/hex-runtime/src/markdown.rs`, commit
  `35001dd`) menghitung `tight` sebagai "tidak ada item yang memegang
  `Paragraph` langsung". Itu sama dengan CommonMark untuk setiap daftar
  yang itemnya punya teks. Bedanya hanya pada daftar yang semua itemnya
  berisi quote, blok kode, daftar lain atau kosong, dan dipisah baris
  kosong (`- > a`, baris kosong, `- > b`): CommonMark menyebutnya
  longgar, di sini `tight` adalah `true`. HTML-nya sama persis, karena
  tidak ada `<p>` yang ditulis atau dibuang; hanya program yang membaca
  `tight` yang bisa melihat bedanya.
- **Opsi:**
  - (A) Dibiarkan, dan spec menyebutnya: `tight` adalah `true` kalau tidak
    ada item yang memegang paragraf teksnya sendiri, yaitu daftar rapat
    CommonMark untuk setiap daftar yang itemnya punya teks.
  - (B) Dihitung dari posisi di sumber (`into_offset_iter`: baris kosong
    di antara item atau di antara blok anak item). Lebih banyak kode dan
    lebih rapuh.
  - (C) Menunggu pulldown-cmark memberi tandanya.
- **Usulan:** (A).
- **Keputusan (Damaera, 2026-11-30):** (A), sesuai usulan.
- **Status:** diputuskan (Damaera, 2026-11-30); kalimat di stdlib §6
  ditulis di DOC17

## [2026-11-29] D235. Bentuk middleware bawaan, nilai dari middleware ke handler, `recover` dan `requestId` (T217, T237)
- **Konteks:** stdlib §5 hanya menyebut nama: `Http.Middleware.logger`,
  `recover` ("a handler's panic becomes a 500 and a log line"),
  `requestId`, `cors`, `csrf` dan `rateLimit`. Tipe `middleware` sudah
  ada: `(request, request => response) => response`, dan `Http.use`
  memasangnya, yang pertama ditambahkan paling luar. Yang tidak ditulis
  spec: bentuk tiap middleware (nilai atau fungsi yang memberi
  middleware), bagaimana handler membaca nilai yang dibuat middleware
  (id request, token CSRF), dan apa beda `recover` dengan 500 yang
  sudah dibuat server dan `Http.test` untuk setiap panic.
- **(a) Bentuk.** Yang tanpa pilihan adalah nilai, seperti `logger`:
  `Http.Middleware.recover` dan `requestId`. Yang punya pilihan adalah
  fungsi yang memberi middleware: `cors(~origins, ...)`, `csrf(key,
  ...)`, `rateLimit(~limit, ~window, ~key)` (D236–D238).
- **(b) Nilai ke handler.** `request` (opaque) mendapat satu field
  tersembunyi `locals: array<(string, string)>`; middleware meneruskan
  `{...req, locals}` ke `next`. Pembacanya publik dan bertipe, di modul
  `Request`: `Http.Request.id(req): option<string>` (`None` tanpa
  `requestId`) dan `Http.Request.csrfToken(req): string` (panic dengan
  pesan "add `Http.Middleware.csrf(key)` to the router" tanpa `csrf`,
  seperti `Http.param`). Opsi lain: (b2) `requestId` menulis
  `x-request-id` ke header request, jadi `Http.Request.headers`
  menunjukkannya (perlu header tambahan di sisi Hex atau runtime), dan
  token CSRF tetap lewat pembaca; (b3) peta `Http.Request.local(req,
  name)` yang umum, seperti `res.locals` di Express (tanpa tipe dan
  nama yang bisa salah ketik).
- **(c) `recover`.** Menjalankan `next` di `Task.isolate`; panic menjadi
  `500` teks `internal server error`, dicatat `ERROR request panicked`
  dengan `method`, `path`, `panic` (dan `id` kalau ada), seperti yang
  dilakukan server sekarang. Bedanya: middleware di luar `recover`
  melihat jawaban 500 itu (logger mencatat status 500, `requestId` dan
  `cors` menambah header-nya), dan panic di middleware yang ditambahkan
  sesudahnya ikut tertangkap. Panic di luar `recover` tetap ditangani
  server seperti sekarang. Panic di `~feed` stream atau di handler
  WebSocket terjadi sesudah jawaban dikembalikan, jadi tidak lewat
  `recover` (tetap dicatat seperti D199/D200).
- **(d) `requestId`.** Memakai `x-request-id` dari request kalau ada dan
  berisi 1–200 karakter ASCII yang terlihat (0x21–0x7E, seperti Rails
  yang membersihkannya), kalau tidak membuat `Crypto.uuid()`. Id
  dikembalikan di header jawaban `x-request-id` dan dibaca handler
  dengan `Http.Request.id`. `logger` dan `recover` menambah field
  `id=...` kalau `requestId` dipasang lebih dulu (lebih luar). Tanpa
  pilihan nama header.
- **(e) Urutan yang disarankan** di doc dan stdlib §5:
  `logger`, `requestId`, `recover`, `cors`, `rateLimit`, `csrf`, lalu
  route. Tidak ada urutan yang dipaksa.
- **(f) Interaksi dengan `Http.static` (D222).** Static sudah dicoba di
  dalam `route`, yang dibungkus middleware, jadi middleware membungkus
  jawaban static juga (logger mencatatnya, `rateLimit` menghitungnya;
  `csrf` tidak mengubahnya karena static hanya `GET`/`HEAD`). Ini
  ditulis di stdlib §5, bukan diubah.
- **(g) CSP.** Tidak ada middleware yang menambah header
  `Content-Security-Policy`, jadi tinjauan `hx-csp` (D193 (c)) tidak
  terpicu di T217 dan tetap terbuka untuk tugas yang menambah CSP.
- **(h) `Http.put` (T237).** `@Http.Route.put` ada, tetapi route string
  `Http.put(r, pattern, handler)` belum, padahal test T237 meminta
  route string `PUT`. Usulan: tambahkan `Http.put` (seperti
  `Http.patch`) bersama `Http.Request.put(target, ~body, ~form,
  ~headers)` dan `Http.Request.head(target, ~headers)`. `Http.test`
  untuk `HEAD` memberi jawaban route `GET` dengan body kosong, status
  dan header tetap (seperti server, yang tidak mengirim body).
- **Usulan:** (a), (b), (c), (d), (e), (f), (g), (h) seperti ditulis.
- **Keputusan (Damaera, 2026-11-29):** semua usulan, seperti ditulis.
- **Status:** diputuskan (Damaera, 2026-11-29); dikerjakan di T217/T237

## [2026-11-29] D236. `Http.Middleware.cors` (T217)
- **Konteks:** stdlib §5 hanya menyebut `cors`.
- **(a) Bentuk.** `cors(~origins: array<string>, ~methods=["GET",
  "HEAD", "POST", "PUT", "PATCH", "DELETE"], ~headers=[],
  ~exposeHeaders=[], ~credentials=false, ~maxAge: option<Duration.t>=?)`.
  `~origins` wajib (tanpa bawaan `*`): asal persis seperti
  `https://app.example.com` (huruf besar-kecil tidak dibedakan), atau
  `["*"]` untuk semua. `["*"]` dengan `~credentials=true` panic saat
  dibuat (browser menolaknya), dengan saran menulis daftar asalnya.
- **(b) Preflight** (`OPTIONS` dengan `Origin` dan
  `Access-Control-Request-Method`) dijawab middleware dengan `204` dan
  tidak sampai ke route: `Access-Control-Allow-Origin`,
  `-Allow-Methods`, `-Allow-Headers` (`~headers`, atau kalau kosong
  isi `Access-Control-Request-Headers` dipantulkan, seperti paket
  `cors` Node), `-Max-Age` kalau diberikan, `-Allow-Credentials: true`
  kalau diminta, dan `Vary: Origin, Access-Control-Request-Method,
  Access-Control-Request-Headers`. Asal yang tidak diizinkan tetap
  dapat `204`, tanpa header `Access-Control-*`, jadi browser menolak.
- **(c) Request biasa** dengan `Origin` yang diizinkan: jawaban route
  mendapat `Access-Control-Allow-Origin` (asal itu sendiri, atau `*`),
  `Vary: Origin` (kecuali `*`), `-Allow-Credentials` dan
  `-Expose-Headers` kalau diberikan. Tanpa `Origin`, atau asal lain:
  jawaban tidak diubah. Request tidak pernah ditolak oleh `cors`; yang
  menolak adalah browser (CSRF urusan `csrf`).
- **(d) `Http.Request.options(target, ~headers)`** untuk `Http.test`,
  seperti `head` (T237): tanpa itu preflight tidak bisa dicoba tanpa
  soket.
- **Usulan:** (a), (b), (c), (d).
- **Keputusan (Damaera, 2026-11-29):** semua usulan, seperti ditulis.
- **Status:** diputuskan (Damaera, 2026-11-29); dikerjakan di T217/T237

## [2026-11-29] D237. `Http.Middleware.csrf` (T217)
- **Konteks:** plan T217: token dalam cookie bertanda tangan dari T212,
  dicek di `POST`, `PUT`, `PATCH` dan `DELETE`, dan `Origin` harus cocok.
  Spec tidak menyebut nama cookie dan field, dari mana token dibaca,
  jawaban penolakan, dan body multipart (dibaca sekali, D206).
- **(a) Bentuk.** `csrf(key: Http.Cookie.key, ~origins=[],
  ~cookie="csrf", ~field="_csrf", ~header="x-csrf-token",
  ~secure=false)`: pola "signed double-submit cookie" OWASP. Token acak
  32 byte disimpan dengan `Http.Cookie.setSigned` (HttpOnly,
  `SameSite=Lax`, tanpa `maxAge`, `~secure` diteruskan) di jawaban
  request yang belum punya cookie sah; yang sudah punya memakai token
  itu.
- **(b) Token untuk halaman.** `Http.Request.csrfToken(req)` (D235 (b))
  memberi token yang di-*mask* setiap kali dipanggil (32 byte acak lalu
  token XOR byte itu, base64url), seperti Rails dan gorilla/csrf, supaya
  token di halaman yang dikompres (`~compress=true`) tidak bisa ditebak
  lewat BREACH. Halaman menaruhnya di `<input type="hidden"
  name="_csrf">`, atau htmx mengirimnya di `hx-headers` sebagai
  `x-csrf-token`.
- **(c) Pemeriksaan** di `POST`, `PUT`, `PATCH`, `DELETE` (bukan `GET`,
  `HEAD`, `OPTIONS`, `QUERY`, yang hanya membaca):
  1. `Origin`, kalau ada, harus asal server sendiri (host dan port
     `Host`, seperti `originAllowed` WebSocket, D200) atau ada di
     `~origins`; `Origin: null` ditolak. Tanpa `Origin` (klien bukan
     browser, atau browser lama) hanya token yang diperiksa.
  2. Token dari header `~header`, atau dari field `~field` body
     `application/x-www-form-urlencoded` (sudah ada di memori, dibaca
     tanpa menghabiskannya), harus cocok dengan cookie (dibandingkan
     dengan `Crypto.equal`). Body `multipart/form-data` dibaca
     sekali, saat handler meminta (D206), jadi token untuk form dengan
     file dikirim di header (htmx `hx-headers`); form multipart HTML
     tanpa JavaScript belum didukung. Opsi lain: middleware membaca
     form multipart dan menyimpannya untuk `formData` handler (batas
     `~maxBytes` handler jadi tidak berlaku), atau membaca token juga
     dari query string `?_csrf=` (tercatat di log dan `Referer`).
- **(d) Penolakan:** `403` teks `forbidden: CSRF check failed`, dicatat
  `WARN csrf refused` dengan `method`, `path` dan alasannya (`origin`,
  `missing token`, `bad token`); handler tidak dijalankan. Tanpa pilihan
  halaman sendiri (bisa dibungkus middleware lain yang melihat 403).
- **Usulan:** (a), (b), (c) dengan header untuk multipart, (d).
- **Keputusan (Damaera, 2026-11-29):** semua usulan, seperti ditulis.
- **Status:** diputuskan (Damaera, 2026-11-29); dikerjakan di T217/T237

## [2026-11-29] D238. `Http.Middleware.rateLimit` (T217)
- **Konteks:** plan T217: "per kunci, di memori". Spec tidak menyebut
  algoritma, kunci bawaan, header, dan perilaku saat memori penuh.
  Runtime tidak memberi alamat klien ke Hex (tidak ada
  `remoteAddress`), jadi kunci per IP tidak bisa jadi bawaan tanpa
  mengubah runtime.
- **(a) Bentuk.** `rateLimit(~limit: int, ~window: Duration.t, ~key:
  request => string)`. `~key` wajib, seperti `keyGenerator`
  hono-rate-limiter: misalnya `x-forwarded-for` di belakang proxy, atau
  kunci API. `~limit` < 1 atau `~window` kurang dari 1 detik panic.
  Opsi lain: tambah `Http.Request.remoteAddress` di runtime (tugas
  sendiri) dan jadikan itu bawaan `~key`.
- **(b) Algoritma:** jendela tetap (fixed window) yang berurutan sejak
  middleware dibuat, seperti MemoryStore express-rate-limit (bukan
  sejajar jam, supaya test tidak bergantung pada jam): hitungan per kunci
  dalam `Shared.t<Map>` milik middleware itu; saat jendela berganti
  seluruh peta dikosongkan, jadi memori terbatas pada kunci dalam satu
  jendela.
- **(c) Header** (draft IETF `RateLimit` versi 6, seperti
  `standardHeaders: 'draft-6'`): `RateLimit-Limit`, `RateLimit-Remaining`,
  `RateLimit-Reset` (detik) di setiap jawaban; lewat batas: `429` teks
  `too many requests` dengan `Retry-After` (detik), handler tidak
  dijalankan, dicatat `WARN rate limited` sekali per kunci per jendela
  (tanpa kuncinya, yang bisa rahasia seperti kunci API).
- **(d) Saat penuh:** paling banyak 100.000 kunci per jendela; kunci baru
  sesudahnya diperlakukan seperti lewat batas (`429`), dengan satu
  `WARN` per jendela, supaya kunci yang dibuat penyerang tidak
  menghabiskan memori. Opsi lain: kunci baru dibiarkan lewat tanpa
  dihitung (gagal terbuka).
- **Usulan:** (a) dengan `~key` wajib, (b), (c), (d) gagal tertutup.
- **Keputusan (Damaera, 2026-11-29):** semua usulan, seperti ditulis.
- **Status:** diputuskan (Damaera, 2026-11-29); dikerjakan di T217/T237

## [2026-11-29] D239. `Http.notFound` dan `~notFound` di `Http.prerender` (T217, D213 (b))
- **Konteks:** D213 (b) memutuskan `Http.notFound(r, handler)` (jawaban
  untuk request yang tidak cocok dengan route mana pun, lewat
  middleware) dan `~notFound="404.html"` di `Http.prerender`. Rinciannya
  belum.
- **(a) Router.** `notFound(r, handler: request => result<response,
  'e>)`: dipakai saat tidak ada static, route string, atau route bertipe
  yang cocok dan tidak ada method lain yang cocok (405 tetap 405).
  `Error` lewat `~onError` seperti route. Status adalah yang diberikan
  handler (doc menyarankan `Http.html(page, ~status=404)`; handler boleh
  mengalihkan alamat lama dengan 301). `HEAD` ke alamat yang tidak ada
  memakai handler yang sama, tanpa body. `notFound` dua kali panic,
  seperti route yang sama dua kali. Static yang jatuh (D222) sampai ke
  `notFound` seperti request lain.
- **(b) `Http.prerender(app, ~paths, ~outDir, ~notFound=?)`:**
  `~notFound` adalah nama berkas di `~outDir` (`"404.html"`). Prerender
  meminta `GET /404.html` lewat middleware ke router yang sama tanpa
  static dan route, jadi yang menjawab selalu `notFound` (route
  `/:name` tidak bisa menangkapnya). Jawabannya harus `404`, kalau
  tidak varian baru `NotFoundStatus({file, status})` (pesan `BadStatus`
  bilang "prerender writes only what answers 200", yang salah di sini). Router tanpa
  `Http.notFound` menulis teks `not found` bawaan. Nama yang tidak bisa
  jadi berkas memberi `InvalidPath`, dan nama yang sama dengan berkas
  sebuah path memberi `SameFile`.
- **Usulan:** (a), (b).
- **Keputusan (Damaera, 2026-11-29):** semua usulan, seperti ditulis.
- **Status:** diputuskan (Damaera, 2026-11-29); dikerjakan di T217/T237

## [2026-11-29] D240. Rantai datar yang panjang di compiler (B4)
- **Konteks:** `1 + 1 + ...` dengan 2.000 suku dan `else if` 1.600 kali
  membuat `hex build` di build debug kena stack overflow. Parser
  membatasi *kedalaman bersarang* (`MAX_DEPTH`, D2), tetapi rantai
  `a + b + c`, `if .. else if ..` dan `x->f->g` dibangun berulang di
  parser dan menjadi pohon yang sedalam panjangnya; pass sesudahnya
  (resolve, types, lower, rc, escape, codegen, `hex fmt`, penghancuran
  pohon) rekursif per tingkat. Spec tidak menyebut batas panjang rantai.
  Diukur di build debug `hex`: sekitar 4 KB stack per suku `+` dan 8 KB
  per `else if`.
- **Opsi:**
  - (A) Perintah `hex` jalan di thread dengan stack 1 GiB (hanya
    dicadangkan; halaman terpakai kalau passnya sampai di sana), dicoba
    lagi dengan 256 MiB dan 64 MiB kalau thread tidak bisa dibuat. Sampai
    sekitar 250.000 suku `+` dan 130.000 `else if` jalan di build debug
    (jauh lebih banyak di build release), dan semua pass, `hex fmt` dan
    `hex lsp` ikut tanpa diubah. Rantai lebih panjang dari itu masih
    crash.
  - (B) Seperti (A), ditambah batas panjang rantai di parser (misalnya
    100.000 suku) dengan error yang menunjuk baris dan menyarankan `let`
    untuk membaginya, supaya masukan sebesar apa pun tidak membuat
    compiler crash. Perlu menghitung rantai di setiap tempat parser
    membangunnya (operator biner, `else if`, `->`, `.`, `[]`, `?`), dan
    menambah error baru untuk pengguna.
  - (C) Pass yang memproses rantai dibuat iteratif. Tidak dipilih: rantai
    muncul di sepuluh pass dan di AST, IR dan penghancurannya; stack
    besar memberi hasil yang sama untuk semuanya.
- **Usulan:** (A), seperti yang sudah dikerjakan. 10.000 suku sudah
  jauh di atas kode nyata (dan build-nya makan beberapa detik: Cranelift
  tidak linear untuk satu fungsi raksasa; itu soal lain). (B) kalau
  Damaera mau compiler tidak pernah crash pada masukan apa pun.
- **Dikerjakan di B4 (2026-11-29):** (A): `main.rs` menjalankan perintah
  di thread bernama `hex` dengan `STACK` 1 GiB. Test e2e
  `long_flat_chains_build_and_run` (kedua backend): 10.000 suku `+`, 10.000
  `else if`, dan 3.000 untuk `||`, `&&` dan `->`.
- **Keputusan (Damaera, 2026-11-30):** (A) saja, sesuai usulan; tanpa batas
  panjang rantai di parser.
- **Status:** diputuskan; B4 selesai

## [2026-11-29] D242. Komentar di dalam `${ }` pada `hex fmt` (B10)
- **Konteks:** `hex fmt` menolak `` `a ${x /* c */} b` `` dengan
  "formatting would lose a comment". Isi `${ }` ditulis di satu baris
  (interpolasi tidak boleh melewati baris), tetapi teks antar-ekspresi
  disalin apa adanya sambil komentarnya tetap tercatat sebagai belum
  ditulis, jadi komentar itu ditulis lagi di tempat lain; dan ekspresi
  yang memuat komentar di dalamnya diberi tata letak yang menaruh
  komentar di baris sendiri, yang tidak bisa ada di `${ }`.
- **Pilihan yang diambil:**
  - Komentar `/* ... */` di samping ekspresi (sebelum atau sesudahnya)
    tetap di tempatnya, dengan satu spasi di antaranya dan ekspresinya:
    `` `${x /* c */}` ``, `` `${/* d */ x}` ``; spasi lain di dalam
    `${ }` hilang seperti sebelumnya.
  - Ekspresi yang memuat komentar di dalamnya (`${x + /* c */ 1}`)
    disalin apa adanya, tidak ditata ulang, karena tata letaknya akan
    memecah baris.
  - Komentar `//` tidak mungkin ada di dalam `${ }`.
- **Usulan:** seperti yang dikerjakan; satu-satunya alternatif adalah
  menata ulang ekspresi itu juga, dengan komentar di tempat yang dipilih
  formatter, yang bisa memindahkannya.
- **Keputusan (Damaera, 2026-11-30):** diterima seperti dikerjakan.
- **Status:** diputuskan; B10 selesai

## [2026-11-30] D243. Rincian `Markdown.toHtml` yang tidak dijawab stdlib §6 (DOC4)
- **Konteks:** stdlib §6 ("Markdown") berkata `toHtml` menulis apa yang
  ditulis renderer rujukan CommonMark dan GFM, ditambah beberapa hal (id
  judul, kelas bahasa, footnote cara GitHub, HTML mentah dan tujuan
  berbahaya). DOC4 (`lib/hex/Markdown.hex`, commit `eda6d3e`) menemukan
  tujuh hal yang tidak dijawab kalimat itu, memilih yang terdekat dengan
  renderer rujukan, dan menanyakannya. HTML-nya cocok dengan 691 dari 692
  contoh suite pulldown-cmark, termasuk semua 652 contoh CommonMark.
- **Pertanyaan, dengan yang sekarang dibuat:**
  - **(a) `HtmlBlock` tanpa `~allowHtml`.** Spec: "escaped and shows as
    text". Dibuat: `<p>` berisi teks ter-escape, baris barunya tetap,
    seperti markdown-it dengan `html: false`. Opsi lain: teks tanpa
    elemen, atau `<pre>`.
  - **(b) Id footnote.** Dibuat seperti cmark-gfm: `fn-<label>` dan
    `fnref-<label>`. GitHub.com menambah awalan `user-content-`. Id ini
    bisa bertabrakan dengan judul yang slug-nya `fn-...`. Opsi lain:
    awalan lewat argumen.
  - **(c) Referensi footnote tanpa definisi** di dokumen buatan tangan
    (dari `parse` tidak pernah terjadi). Dibuat: ditulis `[^label]`
    sebagai teks, seperti cmark-gfm.
  - **(d) Tabel tanpa baris.** Dibuat: tanpa `<tbody>`, seperti spec GFM
    dan cmark-gfm; pulldown-cmark menulis `<tbody></tbody>` kosong. Ini
    satu-satunya ketidakcocokan di daftar test.
  - **(e) Kelas task list.** GitHub.com menambah `task-list-item` dan
    `contains-task-list` lewat pasca-proses; cmark-gfm tidak. Dibuat:
    tidak ditulis.
  - **(f) `href` kosong lawan `about:invalid`.** Stdlib §6 (D212 (i))
    meminta tujuan berbahaya menjadi `href` atau `src` kosong.
    `Attr.href` di stdlib yang sama mengubah `javascript:` menjadi
    `about:invalid` (`Attr.safeUrl`). Jadi ada dua kebijakan untuk hal
    yang sama, dan `toHtml` memakai `Attr.custom` supaya mengikuti spec
    §6. Opsi: (A) dibiarkan berbeda, karena §6 meniru cmark-gfm; (B)
    `toHtml` memakai `about:invalid` juga, dan §6 diubah; (C)
    `Attr.safeUrl` memakai daftar skema yang sama dengan §6, hasilnya
    tetap berbeda.
  - **(g) Kedalaman.** `parse` tidak merekursi (DOC3), tetapi `toHtml`
    merekursi satu tingkat per blok bersarang: sekitar 1.800 tingkat
    jalan, 2.000 berakhir dengan panic stack overflow yang bersih (task
    berhenti, status 101). Opsi: (A) dibiarkan, dan spec menyebutnya; (B)
    `toHtml` ditulis ulang dengan tumpukan sendiri, jauh lebih rumit
    terutama untuk footnote; (C) `parse` membatasi kedalaman.
- **Usulan:** (a)–(e) seperti yang dibuat, masing-masing satu kalimat di
  stdlib §6. (f)(B): satu kebijakan di seluruh stdlib lebih mudah
  dijelaskan, dan `about:invalid` tidak memuat ulang halaman saat diklik
  seperti `href=""`; ini mengubah D212 (i), jadi perlu jawaban Damaera.
  (g)(A): teks yang bersarang 1.800 tingkat bukan dokumen, dan panic-nya
  hanya menghentikan task yang merender; untuk teks dari pengguna, spec
  menyarankan menjalankan `toHtml` di task sendiri.
- **Keputusan (Damaera, 2026-11-30):** sesuai usulan: (a)–(e) seperti
  yang dibuat; (f)(B), tujuan berbahaya menjadi `about:invalid` seperti
  `Attr.href`, yang menggantikan "`href` kosong" di D212 (i); (g)(A).
- **Status:** diputuskan (Damaera, 2026-11-30); (f) dibuat di DOC18
  (`toHtml` dan penulis HTML `hex doc`), kalimat di stdlib §6 di DOC17;
  (f) selesai di 67bfe10, dan daftar skemanya yang masih berbeda dari
  `Attr.safeUrl` ditanyakan di D250

## [2026-11-30] D244. Kalimat spec yang tidak benar tentang keadaan sekarang (DOC13)
- **Konteks:** DOC13 membaca ulang ketiga file spec sebelum terbit. Enam
  kalimat menyatakan sebagai fakta sesuatu yang berbeda dari kode, dan
  bukan rencana yang belum dibuat:
  - **(a)** overview "Data layout": "`Map` and `Set` are B-trees";
    reference §7 dan stdlib §3: tabel hash berurutan sisip, seperti
    kodenya (`lib/core/Map.hex`, D40, D49).
  - **(b)** overview ("Tools"), reference §13 dan §14: `#[hex::export]`,
    `#[hex::record]`, `#[hex::variant]`, `#[hex::opaque]`; contoh di
    reference §13 dan `hex-ffi` memakai `use hex_ffi::export;` lalu
    `#[export]` (crate `hex` di crates.io milik orang lain, D74).
  - **(c)** overview "Concurrency": scheduler "using io_uring, kqueue or
    IOCP"; runtime memakai mio, yaitu epoll di Linux dan kqueue di macOS
    (`reactor.rs`), dan Windows ditunda (D113).
  - **(d)** overview "Performance plan": "Benchmark suite in CI" dan "The
    suite runs on every commit and blocks changes"; repo tidak punya CI,
    `bench/check.sh` dijalankan dengan tangan (stats-only per tugas,
    penuh di akhir fase).
  - **(e)** overview "Memory model": siklus di `Shared` "debug builds
    report them"; tidak ada kode yang melaporkannya.
  - **(f)** reference §5: sifat closure tiap parameter "`hex doc` shows
    it"; `hex doc` tidak menampilkannya.
- **Opsi:**
  - (A) Spec dibetulkan supaya sesuai kode: (a) hapus "B-trees" (tabel
    hash sudah ditulis di reference §7 dan stdlib §3); (b) satu nama,
    `#[hex_ffi::export]` atau `#[export]` dengan `use`, di semua tempat;
    (c) "epoll or kqueue" (io_uring tetap di tabel rencana); (d) "run
    before every commit" tanpa "CI", atau baris CI tetap sebagai
    rencana; (e) dan (f) dihapus, atau ditandai "not yet".
  - (B) Spec tetap (target v0.1), dan kodenya menyusul: (a) B-tree
    bertentangan dengan dua bagian lain dan keputusan D40/D49, jadi (B)
    tidak masuk akal untuk (a); untuk (c)–(f) butuh tugas baru.
  - (C) Campuran: (A) untuk (a)–(d), (B) dengan tugas baru untuk (e) dan
    (f).
- **Usulan:** (A) untuk semuanya. (a)–(c) adalah deskripsi yang salah,
  bukan rencana; (d) menjanjikan pengaman yang tidak ada; (e) dan (f)
  kecil dan belum ada tugasnya, jadi "not yet" lebih jujur daripada
  janji. Perubahan teks kecil, satu commit spec, sebelum DOC14.
- **Keputusan (Damaera, 2026-11-30):** (A) untuk keenamnya, sesuai
  usulan.
- **Status:** diputuskan (Damaera, 2026-11-30); spec dibetulkan di DOC17

## [2026-11-30] D245. Nama modul di file test lawan contoh doc comment, dan keluaran `hex test` (DOC13, temuan DOC10)
- **Konteks:**
  - **(a)** Stdlib §7 berkata `Strings.test.hex` adalah modul `Strings`
    dan melihat item privatnya, dan bahwa contoh di doc comment melihat
    item `pub` saja "as code outside the module does". Yang tidak ditulis:
    di file test nama modul itu sendiri ditolak ("`Cleanup` is this
    file's own module", `resolve.rs`), sedangkan di contoh doc comment ia
    wajib (`Highlight.Keyword`). Contoh spec sendiri salah: stdlib §7,
    `// Cleanup.test.hex` memanggil `Cleanup.run("logs")`, yang ditolak
    compiler (korpus hanya mem-parse). Reference §9 juga tidak menulis
    dua aturan yang ada di compiler: file tidak menyebut modulnya sendiri,
    dan dua modul yang saling memakai adalah error.
  - **(b)** `hex help test` berkata "Only failures are printed" dan `-v`
    mencetak semua test; kodenya mencetak `Console.log` dari test yang
    lolos tanpa `-v` (hanya `example...` yang ditangkap). Stdlib §7 tidak
    menyebut keluaran test atau `-v` sama sekali.
- **Opsi:**
  - (a)(A) Contoh `Cleanup.test.hex` memakai `run("logs")`; satu kalimat
    di stdlib §7: "A test file is the module itself, so it names the
    module's items without the module's name; an example in a doc comment
    is code in another file, and names them with it"; dan satu butir di
    reference §9 untuk kedua aturan modul. (B) Compiler menerima nama
    modul sendiri di file test (dan di file mana pun), sehingga contoh
    tetap; kalimat yang sama tanpa larangannya. (C) Hanya contoh yang
    dibetulkan.
  - (b)(A) `hex test` menangkap keluaran setiap test dan mencetaknya
    hanya untuk test yang gagal atau dengan `-v`, seperti `go test`; satu
    kalimat dan `-v` di stdlib §7. (B) Keluaran tetap dicetak, dan
    bantuan `hex test` dibetulkan; spec menyebutnya. (C) Dibiarkan.
- **Usulan:** (a)(A): aturan compiler sudah jelas pesannya, dan yang
  kurang hanya tulisannya; (b)(A), karena itu yang dijanjikan bantuannya
  dan cara Go yang diikuti stdlib §7, dengan tugas runtime kecil.
- **Keputusan (Damaera, 2026-11-30):** (a)(A) dan (b)(A), sesuai usulan.
- **Dikoreksi (2026-11-30):** premis (a) keliru. DOC17 menemukan, dan
  sesi perencana mencobanya dengan `hex` dari `eda6d3e`: di file test,
  `Cleanup.run("logs")`, `run("logs")`, item privat, `Cleanup.Keyword` dan
  `Cleanup.kind` semuanya diterima (sengaja, T77: "as a test in Go's
  `_test` package names the package it tests", `resolve.rs`); hanya
  `open Cleanup` yang ditolak. Jadi contoh `Cleanup.test.hex` di stdlib §7
  tadinya benar, dan catatan DOC10 bahwa `Highlight.tokens` ditolak di
  file test tidak tepat. Damaera memilih (2026-11-30): spec mengikuti
  compiler. File biasa tidak menyebut modulnya sendiri; file test-nya
  boleh menulis item modul itu dengan atau tanpa nama modul; `open` atas
  modul sendiri ditolak di keduanya; contoh di doc comment adalah kode di
  file lain. Tanpa perubahan kode.
- **Status:** diputuskan (Damaera, 2026-11-30, dengan koreksi di atas);
  spec di DOC17; `hex test` yang menangkap keluaran adalah B13 di
  `docs/plan-m6.md`

## [2026-11-30] D246. Fitur di spec yang belum dibuat, dan perintah yang belum ada di spec (DOC13)
- **Konteks:** spec menulis target v0.1, dan situs menampilkannya apa
  adanya (D210 (d)). Pembaca luar tidak bisa tahu bagian mana yang belum
  bisa dipakai:
  - **(a)** overview ("Tools", `hex add`) dan reference §13: dependency
    git, workspace dan `-p`, `hex add --git`, `hex add github.com/...`,
    `hex update`, `hex fetch`, `hex cache clean`. CLI belum punya satu pun
    (T187–T190 terbuka, D110, D111, D139).
  - **(b)** Sebaliknya: `hex publish` ada tetapi tidak di tabel "Tools"
    overview; `hex test -v` tidak di stdlib §7 (lihat juga D245 tentang
    file test).
  - **(c)** overview "Data layout": array record datar (T229, T230, D132).
  - **(d)** stdlib §4: `Log` "text or JSON output"; hanya teks yang ada
    (keputusan M2: JSON dibahas saat `Log` dilengkapi).
  - **(e)** overview: "the PostgreSQL and SQLite drivers", tanpa Turso
    (D198), yang disebut reference §14 dan stdlib §6.
- **Opsi:**
  - (A) Tiap kalimat yang belum dibuat diberi penanda pendek di spec
    ("not built yet"), yang dihapus oleh tugas yang membuatnya.
  - (B) Spec tetap, dan situs menulis satu kalimat di setiap halaman
    spec: "This is the v0.1 specification; some of it is not built yet."
  - (C) Bagian yang belum dibuat dipindah dari spec ke rencana sampai
    dibuat.
  - Untuk (b) dan (e): ditambahkan ke spec (satu baris tabel, satu opsi,
    satu kata).
- **Usulan:** (A) untuk (a), (c) dan (d), karena hanya pembaca yang
  mencoba perintahnya yang menemukan bedanya, dan T187–T190 sedang
  berjalan di M6 sehingga penandanya berumur pendek; (b) dan (e)
  ditambahkan. (B) tidak memberi tahu bagian mana; (C) memecah spec
  sebagai sumber kebenaran.
- **Keputusan (Damaera, 2026-11-30):** sesuai usulan: penanda "not built
  yet" untuk (a), (c) dan (d), yang dihapus tugas yang membuatnya; (b)
  dan (e) ditambahkan.
- **Status:** diputuskan (Damaera, 2026-11-30); spec di DOC17

## [2026-11-30] D247. Pertentangan kecil antarbagian spec (DOC13)
- **Konteks:**
  - **(a)** overview "Goals": "Incremental debug builds within 2x of Go's
    compile times"; tabel target di overview yang sama: build debug
    100.000 baris "Within 1.5x of Go", dan "Rebuild after one module
    changed: No slower than Go".
  - **(b)** stdlib §5 menyarankan urutan `logger`, `requestId`, ... dan
    berkata `logger` mencatat `id` "when they run inside it" (di dalam
    `requestId`). Dengan urutan itu `logger` di luar, jadi tidak pernah
    mencatat `id` (D235 (d) dan (e); kode sama).
  - **(c)** Urutan pencarian nama: reference §9 menyebut empat tempat
    (paket, `hex.toml`, bawaan, inti); reference §14 baris Imports dan
    stdlib §2 hanya tiga, tanpa modul inti yang bisa disembunyikan paket.
  - **(d)** overview "Types": "everything else is private to its file";
    reference §9 punya `pub(package)`.
  - **(e)** stdlib §6 "implements the trait `Query.Table` (reference §8)";
    tabel trait reference §8 tidak memuatnya.
- **Opsi:**
  - (a) (A) Goals mengikuti tabel ("no slower than Go"); (B) tabel
    mengikuti Goals (2x); (C) keduanya, dengan Goals untuk build penuh.
  - (b) (A) Urutan yang disarankan menjadi `requestId`, `logger`,
    `recover`, ...; (B) `logger` membaca id yang dibuat `requestId` di
    dalamnya (dari header jawaban `x-request-id`), jadi urutan tetap; (C)
    dibiarkan, dengan satu kalimat bahwa `logger` tanpa id dalam urutan
    itu.
  - (c), (d), (e): (A) kalimat yang pendek dilengkapi (modul inti;
    "private to its file unless `pub` or `pub(package)`"; baris
    `Query.Table` di tabel trait); (B) dibiarkan.
- **Usulan:** (a)(A), karena tabel adalah yang diukur (`docs/bench/`);
  (b)(B): urutan yang disarankan alasannya jelas (logger melihat 500 dari
  `recover`), dan id di log adalah gunanya `requestId`; perubahan kecil
  di `Http.hex`; (c)–(e)(A).
- **Keputusan (Damaera, 2026-11-30):** sesuai usulan: (a)(A), (b)(B)
  (`logger` membaca id yang dibuat `requestId` di dalamnya; urutan yang
  disarankan tetap), (c)–(e)(A).
- **Status:** diputuskan (Damaera, 2026-11-30); spec di DOC17; `logger`
  yang membaca id adalah B14 di `docs/plan-m6.md`

## [2026-11-30] D248. Field singkat di record (`{name}`), B12 (DOC13, temuan DOC7)
- **Konteks:** spec memakai field singkat tanpa pernah
  mendefinisikannya: di ekspresi (reference §4 `Ok({email, name:
  form.name})`, stdlib §6 `{...u, name}`) dan di pattern (reference §4
  `let {name, id} = user`, reference §6 `{name, age: 18}`). Compiler
  membaca `{name, age}` sebagai record, tetapi `{name}` sebagai blok
  berisi `name`, sehingga `let a: r = {name}` gagal dengan "expected `r`,
  found `string`" (B12, `docs/plan-m6.md`, belum diputuskan dan belum
  dibetulkan). Di pattern `{name}` jalan.
- **Opsi:**
  - (A) `{name}` adalah record kalau tipe yang diharapkan sebuah record
    dengan field `name`, dan blok di tempat lain; reference §7 menulis
    field singkat di ekspresi dan pattern.
  - (B) `{name}` selalu blok, seperti di ReScript; reference §7 menulis
    field singkat dan pengecualian itu, dan pesan error menyarankan
    `{name: name}` saat blok satu nama ditemukan di tempat record.
  - (C) `{name}` selalu record, dan blok satu nama ditulis `name` saja
    (blok seperti itu tidak berguna); memecah kode yang menulis `{x}`
    sebagai blok.
- **Usulan:** (B): sama dengan ReScript yang sintaksnya diikuti, tanpa
  aturan yang bergantung pada tipe di parser; yang membuat B12 terasa
  hanya pesannya. Ditambah satu butir di reference §7.
- **Keputusan (Damaera, 2026-11-30):** (B), sesuai usulan: `{name}`
  tetap blok.
- **Status:** diputuskan (Damaera, 2026-11-30); reference §7 di DOC17;
  pesan error-nya adalah B12 di `docs/plan-m6.md`

## [2026-11-30] D249. Catatan kerja di spec yang terbit (DOC13, D210 (d))
- **Konteks:** D210 (d): bagian yang sementara tampil apa adanya, dan
  yang tidak pantas tampil dibetulkan di spec-nya. DOC13 menemukan
  bagian yang isinya sudah dijawab atau sudah basi:
  - **(a)** overview "Open questions and next steps": "Four design
    questions remain before a prototype" (prototipe sudah lewat, M1–M5
    selesai); ketujuh kotak centang kosong padahal semuanya sudah dibuat;
    pertanyaan 2 (siklus di `Shared`) sudah dijawab di overview "Memory
    model". Pertanyaan 1, 3 dan 4 (nama, "Keep both, or adjust?") masih
    terbuka.
  - **(b)** reference §14: "each can change before v0.1 is frozen", tetapi
    sebagian barisnya sudah diputuskan dengan keputusan bernomor (Imports
    D138, Database choice D140, SQLite engines D198).
  - **(c)** stdlib §9: pertanyaan format log setengah terjawab (satu
    format teks sejak M2; JSON belum ada); dua lainnya masih terbuka.
  - **(d)** Kata dari Google Doc: "This tab defines" dan "Standard
    library tab" sembilan kali di reference; teks tautan tanpa tautan di
    awal overview ("Full syntax and semantics: Language reference");
    `docs/spec/README.md` masih menyuruh mengekspor dari doc.
  - **(e)** 143 nomor keputusan di teks (stdlib paling banyak, 71 baris),
    "The full list is in D92" (stdlib §3, menyuruh membaca dokumen yang
    tidak terbit), dan satu nomor tugas ("T244", stdlib §5).
  - **(f)** Baris "Oct 26, 2026 · @Damaera" di bawah judul ketiga file.
- **Opsi:**
  - (a) (A) Kotak centang dan "before a prototype" dihapus, pertanyaan 2
    dihapus, sisanya tetap sebagai "Open questions"; (B) seluruh bagian
    tetap.
  - (b) (A) Kalimat pembuka menjadi "Choices made for v0.1, with the main
    alternative", tanpa "can change"; (B) baris yang sudah diputuskan
    dipindah ke bagiannya masing-masing; (C) tetap.
  - (c) (A) Pertanyaan pertama ditulis ulang: teks sekarang, JSON nanti;
    (B) tetap.
  - (d) (A) "tab" menjadi "page" atau nama dokumennya ("the Standard
    library, section 6"), dua baris pembuka overview menjadi tautan
    relatif (`reference.md`, `stdlib.md`) yang ditulis ulang oleh situs,
    README diperbarui; (B) tetap.
  - (e) (A) Tetap, karena memberi jejak ke alasan, dan situs menautkannya
    kalau `docs/decisions/` ikut terbit; (B) dihapus dari teks
    (keputusan tetap bisa dicari lewat git); (C) tetap, kecuali "full list
    is in D92" dan "T244", yang dihapus.
  - (f) (A) Dihapus; (B) diganti tanggal perubahan terakhir; (C) tetap.
- **Usulan:** (a)(A), (b)(A), (c)(A), (d)(A), (e)(C) dan (f)(A). Semua
  perubahan teks kecil yang tidak mengubah bahasa; (e)(C) karena dua
  itu satu-satunya yang menyuruh pembaca ke tempat yang tidak bisa ia
  buka, sedangkan nomor lain hanya tanda dalam kurung.
- **Keputusan (Damaera, 2026-11-30):** sesuai usulan: (a)(A), (b)(A),
  (c)(A), (d)(A), (e)(C) dan (f)(A).
- **Ditambah (Damaera, 2026-11-30):** dua judul bab ikut diganti supaya
  cocok dengan isinya: overview "Open questions and next steps" menjadi
  "Open questions", dan reference "14. Provisional decisions" menjadi
  "14. Design choices". Alamat halamannya di situs ikut berubah
  (`/overview/open-questions`, `/reference/14-design-choices`); situs
  belum terbit.
- **Status:** diputuskan (Damaera, 2026-11-30); spec di DOC17

## [2026-12-01] D251. Host dan deploy situs dokumentasi (D210 (e), DOC15)
- **Konteks:** D210 poin 5 menunda host. Sejak DOC14 (4fa8926)
  `scripts/docs.sh` menulis `docs/site/dist/`: 104 file statis, 2,5 MB,
  dengan `404.html`. Yang diketahui hari ini:
  - Repo ini tidak punya remote git dan tidak punya CI, jadi tidak ada
    tempat yang bisa mem-build saat push.
  - Build situs butuh `hex` terpasang; di mesin baru itu berarti
    mem-build `hex` dari Rust dengan LLVM 19 lebih dulu
    (`scripts/install.sh`).
  - Semua alamat di situs berawal dari akar (`/style.css`, `/std/Http`,
    `/search.json`), jadi situs tidak jalan di sub-path seperti
    `user.github.io/hex/` tanpa pekerjaan baru (awalan di `Http.href`
    dan layout).
  - Halaman ditulis sebagai `nama/index.html` dan ditaut tanpa `/` di
    akhir. Sebagian host statis menjawab alamat tanpa `/` dengan
    redirect ke yang ber-`/`; itu jalan, tetapi tiap klik menjadi dua
    permintaan. Perilaku ini berbeda antarhost dan belum dicoba.
  - Overview "Open questions" masih menanyakan nama: "Name: Hex, at
    hex.sh ... Keep both, or adjust?". Belum diketahui apakah domain
    itu sudah dimiliki.
  - Situs yang sama bisa dilayani binary-nya sendiri (`./docs --port`,
    `Http.serve`); test e2e sudah memastikan jawabannya sama byte demi
    byte dengan `dist/`.
- **Opsi:**
  - **(a) Tempat.** (A) Host statis yang memberi alamat di akar dan
    menerima unggahan folder dari baris perintah (Cloudflare Pages atau
    penggantinya Workers static assets, Netlify): gratis untuk ukuran
    ini, tidak ada server yang dijaga, kompresi dan `404.html` diurus
    host. (B) GitHub Pages: butuh repo di GitHub (publik, atau privat
    dengan paket berbayar), dan alamat proyeknya sub-path, jadi butuh
    domain sendiri atau pekerjaan awalan alamat. (C) Binary situs
    sendiri di sebuah mesin (`Http.serve` dengan TLS, atau di belakang
    proxy): dokumentasi Hex dilayani server Hex, tetapi ada mesin yang
    dibayar dan dijaga, dan situs mati kalau prosesnya mati. (D) Belum
    di-host; `dist/` tetap lokal.
  - **(b) Alamat.** (A) Alamat bawaan host (`nama.pages.dev` atau
    sejenisnya) sampai nama bahasa diputuskan; (B) `hex.sh` atau
    subdomainnya sekarang, kalau domainnya sudah dimiliki; (C) domain
    lain.
  - **(c) Cara deploy.** (A) Satu skrip di repo (`scripts/docs.sh` lalu
    unggah), dijalankan dari mesin ini saat spec atau stdlib berubah;
    login ke host dilakukan Damaera sekali. (B) CI saat push ke `main`:
    butuh remote, runner, dan `hex` yang di-build di CI (Rust dan LLVM
    19, beberapa menit tiap kali tanpa cache). (C) Keduanya: (A)
    sekarang, (B) sesudah repo punya remote.
  - **(d) Kapan terbit.** (A) Diunggah sekarang tetapi tidak diumumkan,
    dengan `<meta name="robots" content="noindex">` di setiap halaman
    sampai nama dan rilis diputuskan; (B) terbuka untuk mesin pencari
    sejak awal; (C) menunggu rilis publik bahasa.
- **Usulan:** (a)(A), (b)(A), (c)(A) lalu (B) kalau repo punya remote,
  dan (d)(A). Situs ini memang dibuat statis, dan host statis adalah
  jalan terpendek dari `dist/` ke alamat yang bisa dibuka: tidak ada
  yang perlu dijaga, dan tidak bergantung pada remote yang belum ada.
  Alamat bawaan host menghindari membeli atau mengikat domain sebelum
  pertanyaan nama dijawab, dan `noindex` menjaga supaya alamat sementara
  itu tidak tersebar. (a)(C) menarik sebagai bukti `Http.serve`, tetapi
  menambah pekerjaan operasi untuk sesuatu yang test e2e sudah jaga;
  bisa menjadi tugas sendiri nanti. Vendor di (a)(A) dipilih di DOC15
  sesudah `dist/` sungguhan dicoba di sana (redirect alamat tanpa `/`,
  `404.html`, kompresi `search.json`), bukan dari dokumentasinya saja.
  Membuat akun dan login tetap dilakukan Damaera.
- **Keputusan (Damaera, 2026-12-01):** (a)(D), (b)(B), (c)(A) dan
  (d)(C); (a) dan (d) berbeda dari usulan. Dibaca bersama: situs belum
  di-host dan tidak diunggah ke mana pun sebelum bahasa dirilis ke
  publik; saat itu alamatnya `hex.sh`, dan deploy-nya satu skrip yang
  dijalankan dari mesin ini. `noindex` tidak diperlukan, karena tidak
  ada yang diunggah sebelum rilis.
- **Belum diputuskan, ditanyakan saat rilis:** vendor host (jawaban (a)
  menunda memilihnya); `hex.sh` sendiri atau subdomain seperti
  `docs.hex.sh`; dan apakah domain itu sudah dimiliki. Jawaban (b) tidak
  menjawab pertanyaan nama di overview ("Keep both, or adjust?"), yang
  tetap terbuka di spec.
- **Status:** diputuskan (Damaera, 2026-12-01); DOC15 ditunda sampai
  rilis publik bahasa

## [2026-12-01] D260. Record yang semua field-nya opsional, ditulis tanpa satu pun (T218)
- **Konteks:** reference §7 berkata field opsional "can be left out when
  building a record", dan §8 memakai route `Search({q?: string})`. Di
  `examples/m6/htmx`, tautan dan `Htmx.request` ke pencarian tanpa
  kata kunci ditulis pertama kali `Routes.Search({})`; compiler
  membacanya sebagai blok kosong, `unit` ("expected `Routes.Search`,
  found `unit`"). Yang jalan adalah `Routes.Search({q: ?None})`. Contoh
  doc `Http.href` di `lib/hex/Http.hex` (`hex ignore`) menulis
  `Search({q: None})`, yang juga ditolak (`q` bertipe `string`), dan
  sudah dibetulkan menjadi `?None` di T218. Setiap route dengan query
  string yang semuanya opsional kena hal ini, di setiap tautan ke
  halamannya yang polos.
- **Opsi:**
  - (A) Tetap: `{}` adalah blok, record yang semua field-nya kosong
    ditulis dengan `?None` untuk paling sedikit satu field. Pesan error
    di tempat record seperti itu diharapkan menyarankan
    `Search({q: ?None})`. Reference §7 menyebutnya satu kalimat.
  - (B) `{}` di tempat yang mengharapkan record dengan semua field
    opsional dibaca sebagai record itu, seperti `{name}` dibaca sesuai
    tempatnya. Bertentangan dengan arah D248 (`{name}` tetap blok).
  - (C) Konstruktor yang record-nya semua opsional boleh ditulis tanpa
    record: `Search` sama dengan `Search({q: ?None})`. Menyentuh checker
    dan pattern matching (`| Search => ...`?), jadi perubahan bahasa.
- **Usulan:** (A) sekarang, dengan pesan error dan kalimat reference;
  (C) dicatat untuk M7 bersama deriving buatan pengguna (D112), kalau
  `?None` ternyata sering ditulis. Contoh T218 memakai `{q: ?None}` dan
  tidak bergantung pada jawabannya.
- **Keputusan (Damaera, 2026-12-01):** sesuai usulan, (A). `{}` tetap
  blok kosong; di tempat yang mengharapkan record, pesan error
  menyarankan `{q: ?None}` (field pertama, kalau semua field opsional)
  atau menyebut field yang wajib (`{name: ..., email: ...}`).
  Konstruktor tanpa record (C) tetap untuk M7.
- **Status:** diputuskan (Damaera, 2026-12-01); dibuat di T218: pesan
  error (`empty_record_help` di `crates/hex-types/src/check.rs`, snapshot
  `an_empty_block_is_no_record`) dan kalimat di reference §7. **Diubah
  D331 (Damaera, 2026-12-04):** di M7 (T429) yang dipilih adalah (B),
  bukan (C): `{}` adalah record di tempat yang mengharapkan record dengan
  semua field opsional

## [2026-12-01] D265. `Http.fetch` membuka gzip, deflate dan brotli: rincian (T234, D160)
- **Konteks:** D160 memutuskan `Http.fetch` seperti fetch di JS (undici):
  mengirim `accept-encoding` dan membuka gzip, deflate dan brotli. Yang
  belum tertulis: apa yang terjadi dengan header jawaban, pengodean yang
  tidak dikenal, `accept-encoding` milik pemanggil, body kosong, dan
  "juga saat distream".
- **Keputusan (rincian dari teks tugas T234 dan undici; tidak ada yang
  mengubah spec):**
  - `accept-encoding: gzip, deflate, br` dikirim kalau `~headers` tidak
    punya `accept-encoding` (ditambahkan runtime di HTTP/1.1 dan HTTP/2,
    di samping `accept` dan `user-agent`, jadi `Http.withMock` tidak
    mencatatnya di `sent`). Kalau pemanggil menulis satu, itu yang
    dikirim dan body-nya tidak dibuka: pemanggil yang meminta pengodean
    sendiri mengurusnya sendiri.
  - Body dibuka menurut `content-encoding` (nama tanpa pengaruh huruf
    besar, `x-gzip` sama dengan `gzip`, beberapa nama dipisah koma
    dibuka dari yang terakhir); `identity` dilewati. `deflate` dibaca
    sebagai zlib, dan kalau gagal sebagai deflate mentah, seperti undici
    membaca server yang mengirimnya begitu.
  - Header jawaban tetap seperti yang dikirim server, `content-encoding`
    dan `content-length` termasuk, seperti `Response.headers` di undici.
  - Jawaban tanpa body (`HEAD`, 204, 304, atau body kosong) dan jawaban
    dengan pengodean yang tidak dibuka (`zstd`, `compress`, nama lain)
    sampai apa adanya.
  - Body yang bukan seperti pengodeannya adalah `InvalidResponse(
    "the body of <url> is not valid <pengodean>: <pesan Compress>")`.
  - Yang dibuka adalah jawaban akhir, sesudah redirect, jadi body
    pengalihan yang rusak tidak mengubah apa-apa.
  - "Juga saat distream": `Http.fetch` memberi body penuh
    (`Body.Full`), jadi tidak ada body stream di sisi klien untuk
    dibuka; kalau `fetch` kelak memberi stream, ia memakai
    `Compress.Decompressor` yang sama.
  - Program yang memakai `Http.fetch` membawa dekompresor (+0,30 MB di
    macOS arm64, dari D160); encoder tidak ikut.
- **Status:** diputuskan oleh D160 dan teks T234; dikerjakan di T234.

## [2026-12-01] D266. Panggilan yang membiarkan argumen bawaan `bool` memakai instance tanpa parameter itu (T233, D160 opsi (b))
- **Konteks:** D160 (b): `Http.serve` selalu bisa sampai ke jalur
  kompresi, jadi setiap server membawa encoder brotli dan deflate, juga
  tanpa `~compress`. Sebuah parameter berlabel dengan nilai bawaan
  (`~compress: bool=false`) dilewatkan sebagai `option` dan nilai
  bawaannya dihitung di badan fungsi, jadi badan itu tidak pernah tahu
  bahwa pemanggilnya tidak memberinya; `compress` juga ditangkap closure
  `respond` sebagai isi objek, yang tidak dilipat LLVM.
- **Keputusan (dari teks T233; sintaks dan perilaku spec tidak berubah):**
  - Panggilan langsung ke fungsi dengan badan, yang memberi semua
    parameternya argumen atau nilai bawaan (bukan panggilan parsial atau
    dengan `_`), memakai *instance* fungsi itu yang tidak punya
    parameter berlabel dengan nilai bawaan literal `bool` yang tidak
    diberi argumen. Kuncinya di `Lowerer::instances` memuat himpunan itu
    (`instance_omitting` di `lower.rs`; nama instance, misalnya
    `Http.serve<...>[compress]`), jadi tiap himpunan lahir sekali.
  - Di badan instance itu nama parameter terikat ke literalnya seperti
    binding generik lokal (`Builder::lazy`): dihitung lagi di tiap
    pemakaian dan tidak ditangkap closure. Jadi `if compress && ...`
    adalah `if false && ...` di IR, LLVM membuang cabangnya, dan encoder
    brotli dan deflate yang hanya dicapai dari sana ikut dibuang linker.
    Debug (Cranelift) tidak melipat cabang itu: pengecilannya hanya
    untuk `--release`.
  - `~compress=false` yang ditulis, dan `~compress=true`, tetap memakai
    instance biasa yang menerima argumen (encoder ikut): menyebut
    `~compress=false` secara eksplisit tidak mengecilkan binary.
- **Dampak di luar `Http.serve`:** mekanismenya umum untuk semua fungsi
  dengan parameter berlabel `: bool=true|false`. Di stdlib ada lima belas
  (`Regex` tiga bendera, `Markdown.toHtml ~allowHtml`, `Fs.mkdir
  ~recursive`, `Http.serve ~compress`, cookie `~secure` dan
  `~httpOnly`, `Turso.connect ~mvcc`, dan lainnya): panggilan yang
  membiarkannya kosong mendapat instance sendiri tanpa parameter itu.
  Selain `Http.serve` itu hanya sedikit lebih cepat (tanpa `option`
  yang dibuat dan dibongkar), dan paling banyak menggandakan satu fungsi
  kalau programnya memanggilnya dengan dan tanpa argumen itu.
- **Opsi yang tidak diambil:** membatasinya ke fungsi yang ditandai
  (atribut khusus stdlib) atau ke `Http.serve` saja. Lebih sempit, tetapi
  menambah penanda yang harus diingat setiap penulis stdlib berikutnya,
  dan aturan umum ini tidak butuh apa-apa dari mereka.
- **Ukuran (macOS arm64, `--release`, server satu route):** 4.092.168
  byte sebelum, 2.881.976 sesudah; dengan `~compress=true` tetap
  4.091.848. Angka 2,58 MB di D160 tidak tercapai lagi: sisa
  0,3 MB-nya bukan encoder (tidak ada simbol `brotli`, `miniz` atau
  `flate` di binary tanpa `~compress`), tetapi hal lain yang tumbuh
  sejak T159 di runtime atau stdlib; itu tidak diselidiki di sini.
- **Keputusan (Damaera, 2026-12-01):** aturan umum diterima, tidak
  dipersempit ke `Http.serve` atau ke fungsi yang ditandai.
- **Status:** diputuskan oleh D160 (b) dan teks T233; dikerjakan di T233.

## [2026-12-01] D267. `Formal`: aturan produk yang diperiksa habis di dunia kecil (`docs/plan-formal.md`)
- **Konteks:** di luar spec v0.1. Damaera (2026-11-25 sampai 2026-12-01):
  orang makin jarang menulis kode dan makin sering menulis spec, jadi
  Hex seharusnya bisa memeriksa dari spec produk sampai kode, bukan
  hanya kodenya lewat tipe. Dua sketsa (`sketch/order/`,
  `sketch/jsonstore/`) menunjukkan bahwa logika produk
  sebagai keadaan dan aksi dengan satu `step`, ditambah pemeriksa gaya
  TLC yang ditulis dalam Hex (114 baris), jalan dengan compiler hari
  ini dan menemukan bug serta pertanyaan produk yang nyata; angka dan
  temuannya ada di `docs/plan-formal.md`. Bahasa intinya tidak perlu
  diubah. Yang harus diputuskan adalah apakah ini masuk Hex, dengan
  nama apa, dan empat hal yang sekarang hanya disiplin penulis model.
- **Opsi dan usulan:**
  - **(a) Tempat.** (A) Modul bawaan di `lib/hex`, ditulis dalam Hex;
    (B) paket pihak ketiga; (C) tidak masuk Hex. Usul: (A). Sebagian
    butuh compiler ((g), (h), `Formal.values`), dan alur skill butuh
    perintah yang hasilnya stabil.
  - **(b) Nama dan isi.** Modul `Formal`, dengan `verify`, `replay`,
    `problems`, `bounds`, `table`, `diagram`, `page`, `paths`, lalu
    `values` dan `sample`; `~within`, `~maxStates` dan `~canon` sebagai
    argumen. Tanpa operator temporal dan tanpa penggabung mesin.
    **Dijawab Damaera (2026-12-01):** nama `Formal` (pilihannya sendiri;
    yang ditolak: `Model`, karena bertabrakan dengan `model` di D149,
    dengan model database dan dengan model AI, dan `Spec`), `verify`
    dan bukan `check`, dan isi modul sesuai daftar itu.
  - **(c) Di mana ditulis dan dijalankan.** (A) Di file `.test.hex`,
    ditemukan lewat awalan nama (`verify...`), dijalankan `hex test`
    sebagai gerbang, dan `hex verify` mencetak halaman spec dari fungsi
    yang sama; (B) jenis file baru; (C) dekorator. Usul: (A), sejalan
    dengan reference §14 (awalan nama, bukan `@test`) dan D136.
  - **(d) Jenis aturan.** Selalu benar, per langkah (melihat keadaan,
    aksi dan hasilnya; untuk hak akses), bisa terjadi, dan "dari setiap
    keadaan tujuan masih bisa dicapai". Tanpa logika temporal dan
    fairness. Usul: keempatnya, dengan awalan `rule` dan `reach`; awalan
    untuk yang keempat dan cara membedakan aturan per langkah (jumlah
    parameter, atau awalan sendiri) diputuskan di FV7.
  - **(e) Bentuk `step`.** `('s, 'a) => result<'s, 'e>`, murni. Pelaku
    adalah bagian dari aksi atau dihitung dari keadaan; efek keluar
    adalah bagian dari hasil, bukan dijalankan; waktu dan nilai acak
    masuk sebagai data di dalam aksi. `Formal` tidak tahu soal pelaku,
    efek, waktu atau acak. Usul: begitu.
  - **(f) Kesetaraan keadaan.** Pemeriksa butuh dua keadaan yang isinya
    sama dianggap sama. Sketsa menghindari `Map` di keadaan karena dari
    sumbernya ia tampak dibandingkan lewat susunan dalamnya. **Diuji
    2026-12-01 dan ternyata tidak begitu:** dua `Map` yang isinya sama
    tetapi urutan sisip atau riwayat hapusnya berbeda adalah `==`, dan
    ditemukan sebagai anggota `Set` yang sama; `Set` juga. Jadi `Map`
    dan `Set` aman dipakai di keadaan, tidak ada yang perlu diputuskan
    di sini, dan `~canon` hanya untuk reduksi simetri (FV16). FV12
    menjadi test yang menjaga sifat ini.
  - **(g) Larangan `_` di `step`.** Satu `| _ => Error(...)` membuat
    `switch` lengkap tanpa ada yang memutuskan kasus tepinya. (A)
    Penanda pada fungsi yang membuat wildcard atas variant menjadi
    error; (B) peringatan dari `hex verify` saja; (C) tetap disiplin.
    Usul: (A), bentuk penandanya diputuskan di FV10.
  - **(h) Kemurnian `step`.** Hex tidak punya effects. (A) Aturan
    lapisan: modul yang ditandai (atau folder di `hex.toml`) tidak
    boleh menyebut modul io, seperti penjaga `lib/core` terhadap
    `lib/hex`; (B) tidak dijaga. Usul: (A).
  - **(i) Batas.** Pemeriksaan habis bisa lama (JsonStore versi
    pertama: 3,1 juta langkah, 12 detik di build debug). Usul:
    `~maxStates` punya nilai bawaan; kalau terlampaui hasilnya gagal
    dengan pesan "kecilkan dunianya", tidak berhenti diam-diam; dan
    laporan yang lolos selalu mencetak batasnya.
  - **(j) Arti status dan aksi.** Di sketsa: fungsi `describeStatus`
    dengan `switch` lengkap. Usul: doc comment pada konstruktor variant
    dibaca alat (`hex verify`, `hex doc`); reference §1 sekarang hanya
    menyebut doc comment untuk item. Deskripsi per lengan `switch`
    tidak dikejar.
- **Status:** diputuskan (Damaera, 2026-12-01, FV1), sesuai usulan
  kecuali (h):
  - (a) modul bawaan di `lib/hex`;
  - (b) `Formal`, `Formal.verify`, dan isi modul sesuai daftar. Di file
    test ia selalu ditulis dengan nama modulnya, `Formal.verify(...)`,
    seperti `Test.equal`; tidak ada `verify` tanpa nama modul (Damaera,
    2026-12-01). Awalan `verify...` di (c) adalah nama fungsi yang
    ditemukan `hex test`, hal yang lain;
  - (c) di file `.test.hex` dengan awalan nama; `hex test` gerbangnya,
    `hex verify` halamannya;
  - (d) empat jenis aturan;
  - (e) `Formal` hanya mengenal keadaan dan aksi. Ditanyakan dulu apa
    itu efek; jawabannya sesudah contoh `Charge(100)` dari sketsa. Model
    yang punya efek memberi pasangan (keadaan, efek langkah terakhir)
    sebagai keadaannya, jadi aturan tetap bisa membaca efek;
  - (f) tidak ada yang diputuskan: sudah terpenuhi (lihat di atas);
  - (g) penanda pada fungsi, error compile; bentuknya di FV10;
  - **(h) tidak dijaga** (berbeda dari usulan): kemurnian `step` tetap
    konvensi. Tidak ada aturan lapisan untuk paket pengguna; FV11
    batal. Akibat yang harus tertulis di spec `Formal`: kalau `step`
    membaca jam, database atau jaringan, hasil `verify` tidak berlaku
    untuk produksi, dan tidak ada alat yang memberi tahu. Ditanyakan
    ulang sesudah arti "dijaga" dijelaskan, dengan jalan tengah
    (`verify` memanggil `step` dua kali dan membandingkan hasilnya);
    jawabannya tetap: "yang penting sih exhaustion, semua state-nya
    didefinisikan", yaitu (g). Boleh ditambahkan nanti tanpa mengubah
    model yang sudah ada;
  - (i) `~maxStates` dengan nilai bawaan, gagal kalau terlampaui, dan
    laporan selalu mencetak batasnya;
  - (j) doc comment pada konstruktor variant; reference §1 berubah.
  Rencananya sendiri (`docs/plan-formal.md`) masih draf dan belum
  disetujui.
- **Tambahan (2026-12-04), dari percobaan contoh-mail:** spec Quint
  proyek itu dipindahkan ke Hex pada 2026-12-03 dengan salinan pemeriksa
  sketsa, dan pemeriksanya butuh lima hal yang tidak ada di (a) sampai
  (j). Angka dan ceritanya di "Temuan dari contoh-mail" di
  `docs/plan-formal.md`.
  - **(k) Batas kedalaman.** Gerbang harian, matriks bug dan
    perbandingan dengan Apalache semuanya dijalankan "sampai N langkah".
    (A) `~maxDepth` di `Formal.verify`; run yang dibatasi lolos dan
    laporannya berkata "setiap keadaan sampai N langkah"; (B) tidak ada:
    model menaruh penghitung langkah di keadaannya dan memotongnya
    dengan `~within`, yang menggandakan keadaan sebanyak kedalamannya.
    Usul: (A).
  - **(l) Saksi per langkah.** "Bisa terjadi" atas (sebelum, aksi,
    sesudah): setiap cabang aturan pernah terjadi, supaya aturan `A
    maka B` tidak lolos hanya karena `A` tidak pernah terjadi. (A)
    Bentuk kedua dari "bisa terjadi" di (d), seperti "selalu benar"
    punya bentuk per langkah; (B) jenis aturan kelima dengan awalan
    sendiri; (C) tidak ada: model menyimpan aksi terakhir di keadaannya
    (variabel `h` di Quint), yang memperbanyak keadaan. Usul: (A).
  - **(m) Aksi yang tidak pernah diterima.** Konstruktor aksi yang
    ditolak di setiap keadaan biasanya berarti dunianya terlalu kecil
    atau penjaganya salah. (A) `verify` melaporkannya sendiri sebagai
    peringatan; (B) sebagai kegagalan; (C) tidak: ditulis tangan sebagai
    saksi, seperti `never_*` di contoh-mail. Usul: (A). (B) terlalu
    keras: aksi yang hanya ada saat sebuah bug dipasang memang tidak
    pernah diterima.
  - **(n) `~maxStates` terlampaui.** Pemeriksa contoh-mail berhenti dan
    berkata `bounded`; (i) berkata gagal. (A) Tetap gagal, dan pesannya
    menyebut sampai kedalaman berapa semua keadaan sudah dicoba; yang
    mau run terbatas memakai `~maxDepth`; (B) berhenti, lolos, dan
    berkata "dibatasi". Usul: (A). Run yang tidak habis tanpa diminta
    adalah yang paling mudah disalahbaca sebagai "terverifikasi".
  - **(o) Build release.** `hex test` membangun debug, dan `Formal`
    hanya terlihat di file test, jadi program tersendiri yang dibangun
    `--release` (cara contoh-mail) tidak akan bisa memanggilnya. `hex
    test -release` ada tetapi tersembunyi (T164). (A) `-release` di
    `hex test` dan `--release` di `hex verify`, bawaannya debug, seperti
    `hex build`; (B) `hex verify` selalu release, `hex test` selalu
    debug; (C) hanya `hex test -release` yang dijadikan resmi. Usul:
    (A). Uji mutasi contoh-mail bergantung pada build debug yang 0,4
    detik, jadi debug harus tetap bisa dipilih di kedua perintah.
  Status tambahan ini: diputuskan (Damaera, 2026-12-04), semuanya
  sesuai usulan:
  - (k) `~maxDepth` di `Formal.verify`; run yang dibatasi lolos dan
    laporannya menyebut kedalamannya;
  - (l) saksi per langkah adalah bentuk kedua dari "bisa terjadi";
    tetap empat jenis aturan;
  - (m) aksi yang tidak pernah diterima dilaporkan `verify` sebagai
    peringatan, tidak menggagalkan;
  - (n) `~maxStates` terlampaui tetap gagal, seperti (i), dan pesannya
    menyebut sampai kedalaman berapa semua keadaan sudah dicoba;
  - (o) `-release` di `hex test` dan `--release` di `hex verify`;
    bawaannya debug.
  Pada hari yang sama `docs/plan-formal.md` disetujui, dimulai dari FV2
  dan FV3.
- **Terbuka, ditemukan saat FV3 (2026-12-04): (p) keluaran `verify`
  yang lolos.** Stdlib §7 ("Output") berkata apa yang ditulis sebuah
  test hanya ditampilkan kalau test-nya gagal atau dengan `-v` (belum
  dibuat; hari ini selalu tampil). (i) berkata laporan yang lolos selalu
  mencetak batasnya. `Formal.verify` sekarang menulis ringkasannya
  dengan `Console.log`, jadi begitu aturan §7 dibuat, ringkasan run yang
  lolos hilang. (A) Keluaran test biasa: tampil hanya dengan `-v`, dan
  (i) dilunakkan; (B) runner selalu menampilkan baris ringkasan
  `Formal`, satu per `verify`; (C) batasnya ditulis di baris paket.
  Usul: (B). Tanpa batasnya, `ok` dari `hex test` terbaca sebagai
  "terverifikasi" tanpa ukuran, dan itu yang (i) cegah. Tidak
  menghalangi apa pun sebelum FV7, yang menyentuh runner.
- **Tambahan (2026-12-04): pemain yang bisa diklik** (F6 di
  `docs/plan-formal.md`). Damaera: "nanti bisa ga ya, formal
  verification ini outputnya bisa playable, clickable, state machine",
  lalu "rencanakan juga ui/diagramnya". Rencana tadinya menaruh keluaran
  HTML ("tidak dulu", 2026-12-01) dan aplikasi seperti Quint Studio di
  "Tidak termasuk".
  - **(q) Masuk rencana?** (A) Ya, sebagai fase F6 sesudah `hex verify`
    (FV13), bukan syarat selesai; (B) ya, dan syarat selesai; (C) tetap
    di luar. Usul: (A).
  - **(r) Bentuk.** (A) Server kecil: program test melayani halamannya
    dan memanggil `step` asli tiap klik, jejak di URL; tanpa batas
    ukuran, tetapi harus dijalankan; (B) halaman statis berisi graf yang
    sudah dijelajah; satu file yang bisa dikirim, tetapi hanya untuk
    dunia kecil dan yang dimainkan salinan grafnya; (C) (A) dulu, (B)
    menyusul kalau diminta. Usul: (C).
  - **(s) Perintah.** (A) `hex verify --play`; (B) perintah sendiri,
    `hex play`. Usul: (A): ia menjalankan fungsi `verify...` yang sama.
  - **(t) Menggambar diagram.** (A) `mermaid.js` dari CDN; halaman butuh
    internet untuk diagramnya, dan tabel yang bisa diklik tetap bekerja
    tanpa itu; (B) `mermaid.js` disertakan di `hex`, sekitar 3 MB; (C)
    tata letak sendiri ke SVG, tanpa JavaScript pihak lain, pekerjaan
    paling besar. Usul: (A) dulu; (B) atau (C) kalau diagram tanpa
    internet ternyata penting.
  Dijawab Damaera (2026-12-04), semuanya sesuai usulan: (q) fase F6,
  bukan syarat selesai; (r) server dulu, halaman statis menyusul kalau
  diminta; (s) `hex verify --play`; (t) `mermaid.js` dari CDN.
- **Tambahan (2026-12-04): awalan di FV7.** (c) dan (d) menyebut tiga
  awalan: `verify`, `rule` dan `reach`. Sesudah dua contoh ditulis
  (FV6), daftar aturan yang ditulis langsung di `Formal.verify`
  (`~always`, `~moves`, `~reach`, `~reachMove`, `~alwaysReach`) terbaca
  baik, sedangkan `rule...` dan `reach...` sebagai fungsi tersendiri
  butuh aturan baru: aturan mana milik dunia mana kalau satu file punya
  beberapa `verify`.
  - **(u) Awalan mana yang dibuat.** (A) Hanya `verify`: fungsi
    `verify...` di file test bertipe `() => Formal.report<'s, 'a, 'e>`,
    dijalankan `hex test` seperti test, dan runner yang menggagalkannya
    kalau laporannya punya masalah; aturan tetap daftar di
    `Formal.verify`; (B) ketiganya, seperti (c) dan (d). Usul: (A).
    `rule` dan `reach` boleh ditambahkan nanti tanpa mengubah model yang
    sudah ada.
  - Dengan (A), (p) ikut terjawab dengan (B)-nya: baris ringkasan
    `Formal` selalu tampil, juga untuk run yang lolos dan juga sesudah
    keluaran test yang lolos disembunyikan (stdlib §7, belum dibuat).
  Dijawab Damaera (2026-12-04): "Ya, verify dulu". Jadi (u) = (A), dan
  (p) = (B). Ini mengubah (c) dan (d): tidak ada awalan `rule` dan
  `reach`; empat jenis aturannya tetap.
  Akibat yang ditemukan saat FV7: aturan awalannya sama dengan `test`,
  jadi di file test fungsi yang bernama persis `verify` juga pemeriksaan
  model, dan fungsi bantu `verify...` yang bertipe lain menjadi error
  compile dengan saran mengganti namanya. Di luar file test `verify...`
  tetap nama biasa (`Crypto.verifyRaw`).
- **Tambahan (2026-12-04): (v) bentuk penanda larangan `_` (FV10).** (g)
  memutuskan "penanda pada fungsi, error compile; bentuknya di FV10".
  Yang ditemukan saat menyiapkannya:
  - Atribut di Hex hari ini hanya ada pada tipe, konstruktor dan field
    (`@deriving`, `@noShow`, `@noEq`, `@Json.key`); belum ada atribut
    pada `let`.
  - Di kedua contoh, `step` tidak memakai `| _ =>`, tetapi memakai `_`
    untuk isi konstruktor: `(Cart, Checkout(_))`, dengan isi bertipe
    `Actor.t`, sebuah variant. Itu sengaja: siapa yang boleh diputuskan
    di fungsi `allowed`, yang menyebut setiap pelaku. Jadi larangannya
    bukan "tidak ada `_` sama sekali", dan `allowed` serta fungsi bantu
    lain yang dipanggil `step` juga harus kena.
  - Aturan di file test wajar memakai `| _ => true` (contoh `Door` di
    stdlib §7 begitu).
  Opsi:
  - (A) **Atribut pada tipe**, `@noWildcard` pada `type status` dan
    `type action`: di kode yang bukan file test, sebuah lengan `switch`
    tidak boleh menutup nilai tipe itu dengan `_` (juga `_` atas tuple
    yang memuatnya, seperti `| _ =>` pada `switch (s.status, a)`).
    Penulis memilih tipe mana yang dijaga, jadi `Checkout(_)` atas
    `Actor.t` tetap boleh selama `Actor.t` tidak ditandai. Berlaku di
    setiap `switch` atas tipe itu, `allowed` dan handler produksi
    termasuk. Tanpa sintaks baru; sekeluarga dengan `@noShow`.
  - (B) **Atribut pada fungsi**, `@total` pada `let step`: hanya
    `switch` di badan fungsi itu; butuh posisi atribut baru (pada
    `let`), aturan tambahan untuk `_` bersarang (hanya tingkat atas
    yang dilarang), dan setiap fungsi bantu harus ditandai sendiri.
  - (C) **Pada `switch`-nya**, misalnya `switch! (s, a)`: sintaks baru
    per `switch`, paling mudah terlupa.
  Usul: (A). Yang orang mau adalah "konstruktor baru di `action` atau
  `status` memaksa setiap tempat yang memutuskan dibaca ulang"; itu
  sifat tipenya, bukan sifat satu fungsi. Rinciannya, ikut usul: nama
  pengikat (`| (Paid, a) => f(s, a)`) tetap boleh, karena nilainya
  diteruskan; pesan error menyebut konstruktor yang tertelan `_`; file
  test dikecualikan. Ini mengubah kata "pada fungsi" di (g).
  Dijawab Damaera (2026-12-04): (A), atribut pada tipe, dengan nama
  `@noWildcard`. Rinciannya sesuai usul.
  Dibuat di FV10 (2026-12-04). Yang dipertajam saat membuatnya: setiap
  `_` dinilai dari tipenya sendiri, di kedalaman pola mana pun (`Some(_)`
  atas `option<status>` dan `{status: _}` juga error); variant `opaque`
  yang ditandai hanya dijaga di tempat konstruktornya bisa ditulis; dan
  atribut ini pada record atau alias adalah error. Dua celah yang
  sengaja dibiarkan dan belum diputuskan: nama yang diawali garis bawah
  (`| _other =>`) adalah nama biasa di Hex, jadi lolos; dan `let ...
  else` atas tipe yang ditandai tidak diperiksa.
  Kedua celah itu dijawab Damaera (2026-12-04): nama pengikat atas tipe
  yang ditandai yang tidak dipakai di penjaga atau badan lengannya
  dihitung sebagai `_`, apa pun namanya; nama yang dipakai tetap boleh.
  `let ... else` dibiarkan tidak diperiksa.
- **Tambahan (2026-12-04): bentuk `hex verify` (FV13).** (c) berkata
  `hex verify` mencetak halaman spec dari fungsi `verify...` yang sama.
  Sesudah FV7 fungsi itu hanya mengembalikan laporannya, sedangkan
  `Formal.page`, `table` dan `diagram` butuh `~status` (dan `page` butuh
  `~title`), yang sekarang ditulis di test tersendiri.
  - **(w) Dari mana `hex verify` tahu status sebuah keadaan.** (A)
    `Formal.verify` menerima `~status` dan `~title` yang boleh
    dikosongkan dan laporannya mengingat keduanya; `page`, `table`,
    `diagram` dan `paths` memakainya kalau tidak diberi yang lain, jadi
    `Formal.page(report)` cukup. Tanpa `~status`, halamannya berisi
    aturan dan batas saja, tanpa tabel dan diagram. (B) Fungsi
    `verify...` boleh mengembalikan nilai kedua, `Formal.spec(report,
    ~title, ~status)`, di samping laporan polos; satu tipe dan satu
    aturan tipe lagi. (C) Konvensi nama: fungsi `status...` di file test
    yang sama; aturan baru soal status mana milik `verify` mana. Usul:
    (A). Tidak mengubah kode yang sudah ada, dan pemain (F6) butuh
    status yang sama.
  - **(x) Arti status dan aksi dari doc comment konstruktor** ((j)).
    `~status` mengembalikan `string`, jadi hubungan ke konstruktor
    sebuah variant hilang, dan membaca doc comment saat program test
    berjalan butuh refleksi tipe di compiler, yang untuk pengguna baru
    datang di M7 (seperti FV8). (A) `hex verify` dibuat sekarang tanpa
    arti, dan (j) menjadi tugas tersendiri (FV13b) bersama FV8, sesudah
    refleksi M7; (B) (j) dikerjakan sekarang dengan jalan khusus di
    compiler untuk `Formal`. Usul: (A).
  Yang tidak ditanyakan, ikut usul kalau tidak dibantah: `hex verify`
  mencetak Markdown ke stdout, satu halaman per fungsi `verify...`;
  `hex verify Order` hanya yang di file test modul `Order`; `--json`
  satu dokumen JSON (batas, aturan dan statusnya, masalah dengan
  jejaknya, perpindahan); keluar dengan status 1 kalau ada laporan yang
  punya masalah, jadi ia juga bisa menjadi gerbang; `--release` seperti
  (o).
  Dijawab Damaera (2026-12-04), keduanya sesuai usul: (w) = (A),
  `~status` dan `~title` di `Formal.verify`; (x) = (A), arti dari doc
  comment menyusul bersama FV8 sesudah refleksi M7 (FV13b).
- **Tambahan (2026-12-04): beberapa tampilan status untuk reducer akar
  (FV27).** Keadaan `App` menyimpan banyak pesanan dan session di `Map`,
  jadi satu `~status: 's => string` tidak bisa menggambarnya; rencana
  berkata "beberapa diagram kecil berdampingan, satu per `~status`"
  tanpa berkata bagaimana beberapa status itu diberikan.
  - **(y) Dari mana pemain tahu tampilan-tampilan itu.** (A) Argumen
    baru yang boleh dikosongkan di `Formal.verify`, `~views:
    array<(string, 's => string)>`: tiap tampilan punya nama dan fungsi
    statusnya sendiri (`("order 1", app => statusOf(app, 1))`), dan
    `~status` tetap untuk model satu mesin. (B) `~status` sendiri
    menjadi daftar bernama; satu argumen, tetapi model satu mesin dan
    spec FV13 berubah. (C) FV27 ditunda. Usul: (A).
  Dijawab Damaera (2026-12-04): (y) = (A), `~views` di `Formal.verify`.
- **Tambahan (2026-12-05): apa yang digambar sebuah tampilan (FV27b).**
  Sesudah FV27, tabel tampilan `App` memakai aturan `~status`: kolom per
  konstruktor terluar aksi (`Browser`, `System`, `Provider`), dan tiap
  langkah yang diterima digambar. Sebuah tampilan hanya sebagian dari
  keadaan, jadi hampir tiap langkah adalah langkah mesin lain yang
  membiarkan tampilan itu apa adanya: hampir tiap sel berisi status
  barisnya sendiri dan tiap status di diagram punya panah ke dirinya.
  - **(z) Aturan gambar untuk tampilan `~views`.** (A) Di tampilan, yang
    digambar hanya *perpindahan tampilan itu*: langkah yang diterima dan
    mengubah status tampilan itu. Langkah yang membiarkannya tidak
    digambar, di tabel maupun di diagram. Kolom dinamai dari rangkaian
    konstruktor aksi seperti ditulis `Show`, tanpa nilai muatannya
    (`Browser("s1", OnOrder(1, Checkout))` menjadi `Browser OnOrder
    Checkout`), dan kolom yang tidak pernah memindahkan tampilan itu
    dibuang. `~status` (model satu mesin), `Formal.table`,
    `Formal.diagram` dan `Formal.paths` tidak berubah. (B) Tetap seperti
    FV27. Usul: (A).
  Yang tidak ditanyakan, ikut usul kalau tidak dibantah: penolakan dan
  panic tidak digambar di tampilan, karena sebuah penolakan tidak bisa
  dikatakan milik tampilan yang mana (penolakan `OnOrder(2, ...)` juga
  terjadi selagi "order 1" berstatus `Paid`); keduanya tetap ada di
  bagian aksi pemain untuk keadaan yang sedang dilihat, dan panic tetap
  sebuah masalah di laporan. Aksi yang memang milik tampilan itu tetapi
  tidak mengubah statusnya (menambah barang ke keranjang) ikut tidak
  digambar: dari status saja ia tidak bisa dibedakan dari aksi mesin
  lain.
  Dijawab Damaera (2026-12-05): (z) = (A), "Ya, rapikan".
- **Tambahan (2026-12-05): bentuk `Formal.sample` (FV15) dan tempat
  konvensi dan skill (FV17).** Rencana menyebut `Formal.sample` sebagai
  "urutan aksi acak dengan benih tetap, jejak yang gagal dikecilkan" dan
  "menyimpan jejaknya seperti korpus `Fuzz`", tanpa tanda tangannya; dan
  F5 menyebut "satu dokumen rujukan" dan lima skill tanpa berkata di
  mana mereka tinggal.
  - **(aa) Apa yang dikembalikan `Formal.sample`.** (A) `report` yang
    sama dengan `Formal.verify`, ditandai tidak lengkap, dengan
    jangkauan "1000 random runs of up to 50 steps, seed 0": fungsi
    `verify...` boleh mengembalikannya, jadi `hex test` gagal pada
    pelanggarannya, `hex verify` menulis halamannya dan `--play`
    memutar jejaknya, dan tabel serta diagramnya berkata bahwa mereka
    tidak lengkap. (B) Tipe kecil tersendiri (jumlah jalan, benih,
    pelanggaran), dipakai di fungsi `test...`; `hex verify` dan pemain
    tidak mengenalnya. Usul: (A).
  - **(ab) Jejak yang gagal.** (A) Tidak disimpan: benihnya tetap, jadi
    jalan yang sama menemukannya lagi; jejaknya dikecilkan lalu dicetak
    dengan baris `replay:` untuk ditempel ke test, seperti `verify`.
    (B) Disimpan di `testdata/formal/` dan diputar ulang lebih dulu,
    seperti korpus `Fuzz` (yang ditulis rencana). Usul: (A): lebih
    kecil, dan test hasil tempelan lebih terbaca daripada file korpus.
  - **(ac) Tempat konvensi dan skill.** (A) Di repo ini: dokumen rujukan
    `docs/formal.md` ("Bentuk model", susunan folder, format file
    perubahan) dan skill sebagai folder `SKILL.md` di `skills/formal/`
    (`change`, `apply`, `counterexample`, `model`, `wire`), disalin ke
    `.claude/skills/` sebuah proyek dengan tangan sampai ada `hex new`
    (D327). (B) Hanya di `examples/formal/order/` sebagai contoh yang
    dikerjakan. (C) Plugin Claude Code di repo tersendiri. Usul: (A).
  Yang tidak ditanyakan, ikut usul kalau tidak dibantah: `sample`
  menerima `~init`, `~actions`, `~step`, `~always`, `~moves`, `~canon`,
  `~within`, `~status`, `~title`, `~views` seperti `verify`, lalu
  `~runs` (1000), `~steps` (50) dan `~seed` (0); tanpa `~reach`,
  `~reachMove` dan `~alwaysReach`, yang butuh graf utuh. Laporannya
  berkata "sekian jalan acak, benih sekian, tidak menemukan
  pelanggaran", tanpa kata "terverifikasi". Dokumen dan skill ditulis
  dalam bahasa Inggris, seperti spec.
  Dijawab Damaera (2026-12-05), semuanya sesuai usul: (aa) = (A),
  `report` yang sama; (ab) = (A), jejak tidak disimpan; (ac) = (A), di
  repo ini (`docs/formal.md` dan `skills/formal/`). FV15 dan FV17
  dikerjakan sejajar.
  Diubah Damaera (2026-12-05, "namanya skill pake prefix hex-formal"):
  nama tiap skill berawalan `hex-formal-`, supaya tidak bertabrakan
  dengan skill lain di sebuah proyek: `hex-formal-change`,
  `hex-formal-apply`, `hex-formal-counterexample`, `hex-formal-model`,
  `hex-formal-wire`. Nama skill adalah nama foldernya, jadi tempatnya
  `skills/hex-formal-<nama>/SKILL.md`, bukan `skills/formal/<nama>/`.
  Diubah lagi Damaera (2026-12-05, "1 aja"): satu skill `hex-formal`,
  bukan lima. Foldernya `skills/hex-formal/`: `SKILL.md` (kapan dipakai,
  alurnya, aturan keras untuk semua langkah), satu file per langkah
  (`change.md`, `apply.md`, `counterexample.md`, `model.md`, `wire.md`)
  yang dibaca saat langkahnya dipakai, dan `reference.md`, yaitu
  dokumen rujukan yang tadinya `docs/formal.md`, supaya ikut tersalin
  bersama skill. Alasannya: kelima langkah satu alur dan berbagi
  konvensi serta aturan keras yang sama; satu deskripsi yang selalu
  dimuat, bukan lima yang mirip; memasangnya satu folder. Langkahnya
  disebut sebagai argumen (`/hex-formal change ...`) atau dipilih dari
  permintaannya.
  Tiga konvensi yang FV17 tinggalkan terbuka, sesuai usul (Damaera,
  2026-12-07, "Ya, FV18"): file perubahan bernama `NNN-slug.md` dan
  nomornya tetap saat pindah ke `spec/archive/`; bagian kosong ditulis
  `- nothing`, tidak dibuang; pertanyaan yang sudah dijawab produk tetap
  di `spec/questions.md`, ditandai dengan jawabannya dan tanggalnya.
  Dipilih saat menulis FV18 dan belum ditanyakan (2026-12-07; ditulis
  di `skills/hex-formal/reference.md` §4 dan §5, daftarnya di catatan
  hasil FV18 `docs/plan-formal.md`): jawaban sementara adalah bacaan
  yang paling sedikit mengubah perilaku sekarang; perubahan dunia
  sebagai butir `World:`; konstruktor mati dihapus di perubahan yang
  sama; modul pembungkus mendapat bagian `follows` hanya kalau faktanya
  berubah; perbaikan `step` butuh file perubahan kalau ada fakta yang
  berubah. Dari FV19, sama: masalah sebuah cek digolongkan menurut
  sumber (bug di `step`, aturan lawan sumber, belum diputuskan, dunia);
  langkah `counterexample` tidak pernah mengubah aturan, saksi, Contoh,
  batas atau golden; tanpa test regresi untuk bug yang ditangkap
  aturan.
  Tambahan dari sketsa FV20 (2026-12-07; model `order` disambungkan ke
  route bertipe dan SQLite di memori, dengan gerbang yang memutar urutan
  model lewat router asli; catatan hasilnya di `docs/plan-formal.md`),
  terbuka:
  - **(ad) Tempat dunia model, supaya gerbang bisa memakainya.** Gerbang
    di `shell/` butuh `~init`, `~actions`, `step` yang dibungkus, `~canon`
    dan `~views` yang sekarang privat di `App.test.hex`. (A) `pub let` di
    file test, terlihat dari file test lain: sudah jalan dengan compiler
    sekarang, tetapi spec tidak mengatakannya; ditulis di stdlib §7.
    (B) Modul biasa `domain/World.hex`: ikut terbawa ke binary. (C) Nilai
    `Formal.world` yang diterima `verify` dan gerbang: perubahan API.
    Usul: (A).
  - **(ae) Menyimpan keadaan yang `opaque`.** (A) Modul domain memberi
    pembaca field dan `restore`, dan gerbang wajib: kolom biasa yang bisa
    di-query, tetapi `restore` adalah cara ketiga membuat keadaan, jadi
    `opaque` tidak lagi menjamin; gerbanglah yang mengikat shell ke
    model. (B) `@deriving(Json)` dan kolom JSON: membuka tipe ke semua
    modul lewat `Json.Codec.fromJson` (spec tidak menyebutnya), tidak
    bisa di-query, dan `App.t` tidak bisa (`Map` tidak punya bentuk
    JSON). (C) Log aksi yang dilipat dengan `step`: `opaque` utuh, tetapi
    tiap muat memutar seluruh riwayat, dan mengubah `step` mengubah arti
    riwayat lama. Usul: (A); dan spec mengatakan bahwa derive pada tipe
    `opaque` membukanya.
  - **(af) Gerbang harus mencakup penolakan.** `Formal.paths` hanya
    berisi langkah yang diterima; handler yang memotong jalan melewati
    `step` lolos dari urutan itu, dan baru tertangkap ketika gerbang juga
    mengirim tiap aksi yang ditolak model di tiap keadaan yang
    dilewatinya. (A) Fungsi stdlib untuk gerbang: diberi report, cara
    memulai sistem dan cara mengirim satu aksi, ia berjalan, mengirim
    yang ditolak juga, dan mencetak selisihnya (gerbang sketsa, 225
    baris, sebagai purwarupa). (B) `Formal.paths(~rejections=true)` saja.
    (C) Tiap proyek menulis sendiri, menurut `wire.md`. Usul: (A).
  - **(ag) Efek membawa sasarannya.** `Charge(int)` tidak menyebut
    pesanannya, jadi shell menambahkan id dari permintaannya. (A)
    Konvensi model: efek membawa semua yang dibutuhkan klien
    (`Charge(order, amount)`); contoh `order` diubah lewat file
    perubahan. (B) Shell yang melengkapi. Usul: (A).
  Dijawab Damaera (2026-12-07), semuanya sesuai usul: (ad) = (A), `pub`
  di file test terlihat dari file test lain, ditulis di stdlib §7;
  (ae) = (A), pembaca field dan `restore` di modul domain dengan gerbang
  yang wajib, dan spec mengatakan bahwa derive pada tipe `opaque`
  membukanya; (af) = (A), fungsi gerbang di stdlib; (ag) = (A), efek
  membawa sasarannya.
  Bentuk fungsi gerbang (usul sesi ini untuk (af), 2026-12-07):
  `Formal.follow(report, ~start, ~send, ~expect, ~status=?)`. `~start:
  () => 'x` membuat sistem yang baru dengan keadaan `~init`; `~send:
  ('x, 'a) => option<'o>` mengirim satu aksi dan mengembalikan apa yang
  diamati, atau `None` kalau sistem tidak punya pintu untuk aksi itu
  (maka model harus menolaknya); `~expect: ('s, 'a, result<'s, 'e>) =>
  'o` mengatakan apa yang harus diamati menurut model, dari keadaan
  sebelum, aksi dan hasil `step`. Ia memutar urutan `Formal.paths`, dan
  di tiap keadaan yang belum pernah dilewati juga mengirim tiap aksi
  yang ditolak model; mencetak satu baris ringkasan dan selisih yang
  terpendek; mengembalikan daftar selisih, jadi di test:
  `Test.equal(Formal.follow(...), [])`. Dengan tampilan tanpa `~status`,
  ia berjalan menurut semua tampilan sekaligus.
  FV20e (2026-12-09): `hex test` kini menolak file biasa yang menyebut
  item file test, sama seperti `hex build`, jadi (ad) dijaga di kedua
  perintah. Belum diputuskan, dicatat saja: contoh di doc comment file
  biasa ikut ditolak (ia bukan file test); LSP yang membuka satu file
  test tidak memuat file test lain, jadi `App.actions` mungkin
  dilaporkan tidak ada di editor; trait yang didefinisikan di file test
  dan disebut dari `impl` atau derive tidak diperiksa.
  Konvensi yang dipilih saat menutup FV20 dan belum ditanyakan
  (2026-12-09; ditulis di `skills/hex-formal/`): (1) permintaan yang
  menyebut pelaku sebuah aksi baru ("customer membuka tiket")
  memutuskannya untuk pelaku itu; untuk pelaku lain aksinya ditolak dan
  dilaporkan sebagai "dibaca sebagai sudah diputuskan", bukan
  pertanyaan. Ini menyempitkan pengecualian aturan keras 1 ("akses:
  berhenti dan tanya"). (2) File perubahan dengan butir yang belum
  diputuskan dan tanpa jawaban sementara mendapat baris `Status: waits
  for question N`, dan `apply` tidak memulainya. (3) Pintu yang membuat
  mesin baru mengirim aksi yang membawa id-nya; id itu diambil shell
  dari fungsi di config (`nextId`), dan `step` menolak id yang sudah
  ada. (4) Route yang hanya membaca dijawab dari fungsi murni di domain
  yang menerima apa yang dibawa permintaan dan mengembalikan baris
  polos; gerbang tidak mengikutinya. (5) Efek membawa apa yang
  diputuskan `step`; data yang tidak dipegang model (alamat email)
  dicari klien dari id-nya. (6) Pembaca field yang dibaca aturan atau
  tampilan modul lain adalah bagian model (butir Add), bukan kode
  penyambungan.
  - **(ah) Tempat `Formal.values` (FV8; sketsa 2026-12-09).** "Semua
    nilai kecil sebuah tipe" bisa ditulis hari ini sebagai derive dalam
    Hex di atas F1 M7, tanpa perubahan compiler: trait dengan `count`,
    `nth` dan `values` atas `Type.t<self>` dan domain `{ints, strings}`,
    derive untuk record dan varian (`Fields.list`, `Fields.build`,
    `Constructors.list`), dan impl untuk `bool`, `int`, `string` dan
    `option`. Dicoba pada sembilan tipe (varian bersarang, payload
    posisi dan record, field opsional, tipe modul lain, generik,
    `opaque`): jumlah dan urutannya tepat; 1000 nilai dalam kurang dari
    1 ms, kompilasi bertambah 0,1 sampai 0,2 detik. Yang tidak ia
    punya adalah tempat: `Formal` hanya ada di file test, jadi
    `@deriving(Formal.Values)` pada tipe produksi ditolak ("`Formal` is
    only available in `.test.hex` files"); `@deriving` harus ada di
    deklarasi tipe; dan file test tidak boleh menulis `impl` untuk tipe
    modulnya ("this `impl` is in neither the module of ... nor of ...").
    Setiap tipe di dalamnya juga harus meminta derive itu sendiri.
    **Opsi:** (A) Trait di modul yang bukan khusus test (modul inti,
    misalnya `Values`), `@deriving(Values)` ditulis pada tipe produksi,
    dan `Formal.values(~ints, ~strings)` di file test hanya
    memanggilnya. Hanya `lib/`, bisa sekarang, dan berguna di luar test
    (semua status untuk sebuah pilihan di form); tetapi tipe produksi
    mendapat derive demi test, dan ini fitur stdlib baru. (B) Dibuat
    compiler seperti `Fuzz` (deskripsi tipe yang dibaca runtime, D124):
    tidak ada yang ditulis pada tipe produksi, tetapi menyentuh
    `hex-types`, codegen dan runtime, di tempat F2 M7 sedang bekerja.
    (C) File test boleh meminta derive untuk tipe modulnya: trait tetap
    di `Formal`, produksi tidak disentuh, tetapi butuh sintaks baru dan
    perubahan aturan koherensi di `hex-types`. Usul: (A).
  - **(ai) Domain per tempat.** Domain menurut tipe terlalu kasar untuk
    model nyata: di `order`, anggota (7, 8) dan pesanan (1, 2) sama-sama
    `int`. **Opsi:** (A) Domain hanya menurut tipe (`~ints`,
    `~strings`); tempat yang butuh domain lain disusun dengan tangan
    dari `values` tipe dalamnya (`[1, 2]->Array.flatMap(o =>
    requests->Array.map(r => OnOrder(o, r)))`). (B) Atribut pada
    konstruktor di tipe produksi (`@ints([7, 8]) Login(int)`): jalan di
    sketsa, tetapi data dunia test masuk ke deklarasi tipe produksi.
    Usul: (A).
  Dijawab Damaera (2026-12-09), keduanya sesuai usul: (ah) = (A), trait
  di modul inti dan `@deriving` pada tipe produksi; (ai) = (A), domain
  hanya menurut tipe dan tempat lain disusun dengan tangan.
- **FV16, angka dulu (2026-12-09).** Model contoh-mail diukur di salinan
  (repo-nya tidak disentuh), build release dengan runtime release, mesin
  sedang sibuk (waktu bisa meleset sampai 1,5 kali). Model itu diperluas
  2026-12-08, jadi angka 2026-12-03 tidak bisa diulang: tanpa batas
  kedalaman ruangnya melewati 5 juta keadaan di kedalaman 18, juga
  dengan reduksi simetri. Semua angka di bawah pada kedalaman 12, seperti
  `check.sh`-nya: 1.307.125 keadaan, 69.987.838 langkah, 27 aturan dan
  108 saksi.
  - `Formal.verify` memberi keadaan, langkah dan tingkat yang persis
    sama dengan pemeriksa milik model itu: 59 detik dan 930 MB (712 byte
    per keadaan); tanpa aturan 10 detik. Jadi 80% waktunya ada di
    aturan, bukan di pencarian.
  - **Perbaikan murah (FV16a, tanpa keputusan):** `check` membaca tuple
    setiap aturan di setiap langkah, juga yang sudah selesai, dan
    `verify` menjalankan `explore` di dalam `Task.isolate`, yang membuat
    hitungan rujukan model jadi atomik. Keduanya diperbaiki di salinan:
    59 menjadi kira-kira 30 detik, hasil sama.
  - **Hash `Map` lemah (bug, FV16a):** `Map.hashOf` menjumlah
    `31 * hash(kunci) + hash(nilai)`, jadi dua map yang menukar nilai
    antar kunci punya hash sama. Sebagai sidik jari, `hash(state)`
    kehilangan 131.095 dari 1.307.125 keadaan.
  - **Simetri:** id kotak surat anggota dan id orang bisa ditukar. Satu
    `~canon` yang mengurut dan menamai ulang keduanya: 191.722 keadaan
    (6,8 kali lebih sedikit), 12 detik, 139 MB, semua aturan dan saksi
    tetap. Jebakan: `canon` yang selalu membangun ulang map memutus
    berbagi memori dengan keadaan induk (490 MB); kalau penamaannya
    identitas, kembalikan keadaan apa adanya. Belum dicek: apakah setiap
    bug masih ditemukan di kedalaman terpendek yang sama.
  - **Paralel:** Hex memakai beberapa inti. Satu tingkat BFS dibagi ke
    beberapa task, digabung satu task menurut urutan, jadi kunjungan,
    tingkat dan jejak persis sama dengan satu task: 26,6 detik dengan 1
    pekerja, 16,4 dengan 2, 13,1 dengan 4, tidak lebih baik dengan 8
    (mesin punya 5 inti cepat; penggabungan serial 4 sampai 5 detik).
    Memori naik kira-kira 10%.
  - **Sidik jari:** dengan sidik jari yang benar (dibuat khusus model
    itu) dan keadaan hanya untuk dua tingkat terakhir: 615 sampai 697 MB
    lawan 750 sampai 856 MB, dan lebih lambat. Hematnya kecil karena dua
    tingkat terakhir adalah 82% keadaan. Semua pembaca laporan (`table`,
    `diagram`, `paths`, `~alwaysReach`, pemain) harus membangun ulang
    keadaan dari jejaknya (kira-kira +25% per pembaca kalau berjalan
    menurut urutan BFS), dan sidik jari bisa kehilangan keadaan (peluang
    kira-kira N kuadrat per 2 pangkat 64), yang menyentuh aturan keras
    3. Hex belum punya hash kedua atau hash 128 bit.
  - **(aj) Isi FV16 sesudah FV16a.** Rencana menyebut sidik jari sebagai
    langkah pertama; angkanya tidak mendukung itu. **Opsi:** (A) Simetri
    lalu paralel; sidik jari ditunda sampai ada model yang butuh, dan
    dicatat di rencana dengan alasannya. (B) Simetri saja. (C) Semuanya,
    termasuk sidik jari sebagai pilihan (`~fingerprints`), dengan baris
    ringkasan yang menyebut peluang kehilangan keadaan. (D) Berhenti di
    FV16a. Usul: (A).
  - **(ak) Bentuk simetri.** `~canon` sudah ada. **Opsi:** (A) Panduan
    dulu: spec dan skill menjelaskan cara menulis `~canon` untuk id yang
    bisa ditukar dan kedua jebakannya, `Formal.verify` memeriksa bahwa
    `canon(canon(s)) == canon(s)`, dan sebuah helper (derive yang
    menamai ulang semua nilai satu tipe di dalam keadaan) disketsa
    dulu, lalu ditanyakan lagi dengan sketsanya. (B) Panduan saja.
    (C) Helper langsung, tanpa sketsa. Usul: (A). Catatan: `~canon` yang
    salah menyembunyikan keadaan tanpa tanda; pemeriksaan idempoten
    menangkap sebagian kesalahan, tidak semuanya.
  Dijawab Damaera (2026-12-09), keduanya sesuai usul: (aj) = (A),
  simetri lalu paralel, sidik jari ditunda; (ak) = (A), panduan dan
  pemeriksaan idempoten dulu, helper disketsa lalu ditanyakan lagi.
- **FV16b, sketsa simetri (2026-12-09).** Di luar repo, dengan salinan
  `Formal` dari HEAD.
  - **Temuan: `~canon` yang menamai ulang id membuat jejak yang bukan
    jalan `step`.** Keadaan yang disimpan adalah `canon(step(s, a))`,
    jadi aksi berikutnya menyebut id menurut nama kanonik. Model
    terkecil (tiga id A, B, C; `Open`, `Close`, `Grab`): jejak yang
    dilaporkan `[Open(A), Open(B), Open(C), Close(A), Grab(A)]`, padahal
    `step` saja menolak langkah 5 dengan `NotOpen(A)`. Dengan `step`
    yang longgar jejak itu diterima dan berakhir di keadaan lain, jadi
    test regresi dari baris `replay:` lolos diam-diam. Yang rusak:
    jejak dan perubahan yang dicetak, baris `replay:`, `paths` (1 dari
    4 urutan ditolak), `follow` (perbedaan palsu terhadap sistem yang
    persis `step`), pemain, JSON `hex verify`, dan penyusutan `sample`.
    Putusan aturan, `table` dan `diagram` tetap benar. `~canon` yang
    hanya melupakan (efek langkah terakhir), seperti di contoh dan
    skill sekarang, tidak kena.
  - **Helper jalan dengan bahasa hari ini,** lewat pohon umum: trait
    dengan `toU`/`fromU`, derive untuk record dan variant, dan penamaan
    ulang, tanda tangan tiap id dan pemilihan bentuk terkecil sebagai
    kode Hex biasa. Di salinan contoh-mail: 191.722 keadaan, persis
    seperti `canon` tulisan tangan, memori sama, waktu kira-kira 1,3
    kali. Mencoba setiap permutasi (cara TLC) 8 kali lebih lambat. Yang
    diminta dari model: id yang bisa ditukar punya tipe sendiri
    (`Order(int)`, bukan `int`), dan derive pada setiap tipe di dalam
    keadaan (tipe produksi, seperti `Values`).
  - **Yang menghalangi derive yang lebih langsung:** derive tidak bisa
    membangun ulang nilai dari nilainya sendiri (`Fields.build` tidak
    memberi nilai field; tidak ada peta `'field => 'field`), dan
    koherensi mengabaikan parameter tipe trait (`impl Rename<mbid> for
    mbid` bersama `impl Rename<pid> for mbid` ditolak sebagai dua
    `impl`). Dengan intrinsic seperti `Fields.update`, penamaan ulang
    bisa berbagi field yang tidak berubah.
  - **(al) Bagaimana simetri masuk ke `Formal.verify`.** **Opsi:**
    (A) Argumen baru `~symmetry: 's => 's` yang hanya menjadi kunci:
    dua keadaan dengan kunci sama dijelajahi sekali, dan yang disimpan
    adalah keadaan pertama yang ditemukan, apa adanya. Jejak adalah
    jalan `step` karena dibangun begitu, kunci tidak perlu kanonik
    sempurna, dan `~canon` tetap seperti sekarang (melupakan, tidak
    menamai ulang). Begitu juga cara TLC. Biayanya: `paths` harus
    berhati-hati saat sebuah urutan masuk ke kelas yang wakilnya lain.
    (B) Tetap satu `~canon`, dan jejak nyata dicari ulang saat laporan
    (di tiap langkah dicari aksi yang hasilnya sama sesudah `canon`).
    Butuh `canon` yang kanonik sempurna: `canon` tulisan tangan dengan
    seri (seperti di salinan contoh-mail) memberi alarm palsu.
    (C) Tidak diubah; didokumentasikan bahwa jejak memakai nama
    kanonik. `follow` tetap rusak. Usul: (A).
  - **(am) Helper.** **Opsi:** (A) Sekarang, di atas pohon umum: modul
    inti `Symmetry` dengan `@deriving(Symmetry)` pada tipe keadaan, dan
    `Formal.symmetric([...])` yang menerima nilai id yang bisa ditukar
    dan mengembalikan `~symmetry`. (B) Menunggu intrinsic derive
    (`Fields.update`, pekerjaan compiler di wilayah M7); sekarang hanya
    `~symmetry` tulisan tangan dengan panduannya. (C) Tanpa helper.
    Usul: (A), dengan (B) sebagai lanjutan untuk kecepatan.
  Dijawab Damaera (2026-12-09), keduanya sesuai usul: (al) = (A),
  argumen baru `~symmetry` yang hanya menjadi kunci; (am) = (A), helper
  sekarang di atas pohon umum.
  - **Dipilih saat mengerjakan (am) (boleh dibalik):** tanpa atribut
    `@id` pada tipe produksi (id disebut lewat nilainya di file test);
    trait bernama `Symmetry.Rename` karena batas 80 kolom di `lib/`;
    tipe dikenali dari nama polosnya. Pesan compiler untuk derive
    buatan pengguna yang hilang masih salah (nama kosong, atau nama
    trait sebagai ganti nama yang ditulis di `@deriving`); itu wilayah
    F1 M7 dan belum diperbaiki (catatan hasil FV16b di rencana).
  - **Dipilih tanpa ditanyakan untuk (al) (A) (boleh dibalik):** baris
    ringkasan menyebut simetri ("... up to `~symmetry`"), supaya batas
    klaimnya terlihat (aturan keras 3); aturan `~always` yang masih
    berjalan diperiksa juga pada setiap keadaan yang digabung ke kelas
    yang wakilnya lain, supaya pelanggaran tidak bisa bersembunyi di
    balik penggabungan (di sketsa kira-kira +35% waktu); pada contoh
    pasangan yang digabung, jumlah aksi yang diterima dan status
    keduanya dibandingkan, dan beda dilaporkan sebagai masalah
    `~symmetry` (model yang menyebut satu id sering tertangkap
    begitu). Kunci penerus tidak dibandingkan: kunci yang tidak
    kanonik sempurna (tulisan tangan dengan seri) akan memberi alarm
    palsu. `paths` mengakhiri sebuah urutan saat langkahnya masuk ke
    kelas yang wakilnya keadaan lain, supaya setiap urutan tetap jalan
    `step`. `Formal.sample` tidak mendapat `~symmetry`.
  - **Dipilih tanpa ditanyakan (boleh dibalik):** paralel, kalau
    dikerjakan, menyala sendiri dengan jumlah pekerja dari runtime
    (`HEX_WORKERS`) karena hasilnya persis sama dengan satu task; tanpa
    argumen baru. **Hasil FV16c (2026-12-09), lain dari itu di satu
    hal:** jumlah task tetap 4, bukan jumlah pekerja runtime. Kode Hex
    tidak bisa menanyakan jumlah inti, dan pada model contoh-mail 2 dan
    8 task lebih lambat dari satu (hitungan referensi closure yang
    dipakai bersama); `HEX_WORKERS` di bawah 4 berarti satu task.
    Percepatannya 1,2 sampai 1,3 kali pada model itu dan 1,6 kali kalau
    aturannya nilai tingkat atas, bukan 2 kali seperti di sketsa
    (catatan hasil FV16c di rencana).
  - **Di luar `Formal`, belum ditangani:** `hex build --release` dari
    `target/debug/hex` menautkan runtime debug (6 kali lebih lambat)
    tanpa peringatan; `Formal` hanya ada di file test, jadi `hex prof`
    tidak bisa memprofil sebuah pemeriksaan model; tipe pengguna bernama
    `result` menutupi yang bawaan dengan pesan yang membingungkan;
    literal record dengan field sama seperti tipe privat modul lain
    disebut ambigu ("this could be `visit`, `visit`, ..."); `Set`/`Map`
    tidak bisa menerima hash yang sudah dihitung.
- **FV14 (c) sampai (f), keadaan dan tiga pertanyaan (2026-12-10).**
  Dibaca dari rencana, spec dan kode hari ini:
  - **(f) tidak butuh keputusan.** `hex test -cover -run verify` sudah
    mengukur pernyataan reducer mana yang dijalankan pemeriksaan model,
    dan `-coverprofile` menyebut bloknya. Pada contoh `order`:
    `App.inSession` 88%, `Order.owns` 83,3%, dengan blok yang tidak
    pernah jalan di `App.hex:99`, `:119`, `:132` dan `Order.hex:131`.
    Blok seperti itu berarti dunianya terlalu kecil atau kodenya tidak
    terjangkau. Dikerjakan sebagai panduan di skill `hex-formal`, tanpa
    fitur baru.
  - **(an) (c), diagram urutan per pelaku.** `Formal` tidak tahu soal
    pelaku (D267 (e)), jadi butuh fungsi publik baru dan fungsi dari
    pengguna yang memberi pelaku sebuah aksi. Sejak ditunda (2026-12-04)
    pemain sudah ada dan menunjukkan sebuah jejak langkah demi langkah
    dengan selisihnya. **Opsi:** (A) Tidak dikerjakan; keluar dari FV14
    dan kembali kalau diminta, seperti FV28. (B) `Formal.sequence(report,
    problem, ~actor)` yang mengembalikan teks Mermaid `sequenceDiagram`
    untuk satu jejak: satu garis hidup per pelaku dan satu untuk model,
    panah per langkah, panah balik untuk penolakan. (C) Hanya di pemain,
    di kartu tiap masalah, dengan `~actor` di `Formal.verify`.
    Usul: (A).
  - **(ao) (d), arti aksi dari doc comment konstruktor** (bersama FV13b
    dan separuh kedua FV24; arahnya sudah diputuskan di (j) dan (x)).
    Yang belum ada: doc comment pada konstruktor variant di bahasa (AST
    hanya menyimpan doc untuk item dan modul), dan `doc` di refleksi
    derive (`Constructors.list` memberi `name`, `index`, `payload`).
    Syarat (x), refleksi M7, sudah terpenuhi sejak F1 M7 selesai (FV8
    dibangun di atasnya). Pekerjaannya di `hex-syntax` (parser, `hex
    fmt`, tata bahasa editor), `hex-types` (refleksi), `hex doc`, hover
    LSP, reference bagian 1, lalu `Formal`. Bentuk yang diusulkan untuk
    `Formal`: derive inti yang memberi arti sebuah nilai dari doc
    konstruktornya, dan dua argumen pilihan di `Formal.verify` (arti
    aksi, arti status) yang menerima fungsi itu, jadi `Formal` tetap
    tidak tahu soal refleksi. **Opsi:** (A) Sekarang, sebagai tugas
    FV13b: bahasa dulu, lalu refleksi, lalu `Formal`; nama derive dan
    argumennya disketsa lalu ditanyakan sebelum dibangun. (B) Menunggu
    M7 selesai seluruhnya, supaya tidak bersinggungan dengan sesi M7 di
    `hex-syntax` dan `hex-types`. (C) Argumen `Formal.verify`-nya saja
    sekarang, diisi fungsi tulisan tangan (`switch` lengkap, seperti
    `describeStatus` di sketsa); doc comment dan derive menyusul dan
    mengisi argumen yang sama. Usul: (A).
  - **(ap) (e), nilai tiap bagian aturan.** Aturan adalah `(nama, 's =>
    bool)`: saat jalan, closure-nya tidak bisa dibuka, dan `Test` tidak
    punya penjelas ekspresi (hanya `Test.equal`). Menampilkan teks
    aturan dan nilai tiap bagiannya butuh fitur compiler baru yang
    tidak ada di spec (bentuk kedua tiap closure aturan yang mencatat
    nilai), yang paling besar dari keempatnya. Kebutuhannya sudah bisa
    dipenuhi tanpa fitur: laporan mencetak baris `replay:` siap tempel,
    dan `Test.equal(kiri, kanan)` pada hasilnya mencetak selisih kedua
    sisi aturan. **Opsi:** (A) Tidak sekarang: cara `replay` ditambah
    `Test.equal` ditulis di skill (`counterexample.md`), dan (e)
    menunggu sampai ada penjelas ekspresi untuk `Test` secara umum. (B)
    Tanpa compiler: argumen `~explain` di `Formal.verify`, per nama
    aturan sebuah fungsi `'s => string` yang teksnya dicetak di bawah
    aturan yang patah, dan `Formal.differ(a, b)` yang membuka pembaca
    selisih dari (a). (C) Fitur compiler sekarang. Usul: (A).
  Dijawab Damaera (2026-12-10), ketiganya sesuai usul: (an) = (A),
  diagram urutan tidak dikerjakan dan keluar dari FV14; (ao) = (A),
  FV13b sekarang, bahasa dulu, lalu refleksi, lalu `Formal`, dengan
  nama derive dan argumennya ditanyakan lagi sebelum dibangun; (ap) =
  (A), panduan `replay` ditambah `Test.equal` di skill, fitur compiler
  menunggu penjelas ekspresi untuk `Test`.
- **FV13b, bentuknya (2026-12-10).** Tiga langkah: bahasa, refleksi,
  `Formal`.
  - **Dipilih tanpa ditanyakan untuk langkah bahasa (boleh dibalik):**
    doc comment ditulis tepat di atas konstruktornya, sebelum `|`-nya,
    dengan aturan kedekatan yang sama seperti item (tanpa baris kosong);
    hanya konstruktor, field record tidak ikut; `hex fmt` menulis
    variant yang punya doc konstruktor satu konstruktor per baris; hover
    dan `hex doc` menampilkannya; contoh di dalamnya dijalankan `hex
    test` kalau perubahannya kecil. Untuk refleksi: `c.doc` bertipe
    `option<string>` (D92), `None` kalau tidak ditulis.
  - **(aq) Bentuk di `Formal`.** `Formal` sudah bekerja dengan nama
    konstruktor sebagai teks (kolom tabel adalah nama konstruktor aksi),
    dan `~status` mengembalikan `string`. Supaya `Formal` tetap tidak
    tahu soal refleksi, arti diberikan sebagai fungsi, dan sebuah derive
    inti mengisinya:

    ```hex
    @deriving(Doc)
    pub type status =
      /** Nothing is paid yet; the cart can still change. */
      | Cart
      ...
    // file test
    Formal.verify(
      ...
      ~status=((s, _)) => `${status(s)}`,
      ~statusDoc=((s, _)) => Doc.of(status(s)),
      ~actionDoc=Doc.of,
    )
    ```

    `Doc.of(nilai)` memberi doc konstruktor nilai itu sebagai
    `option<string>`. `Formal` mengingat arti tiap status dan tiap
    konstruktor aksi saat pertama bertemu, dan menampilkannya di halaman
    (`hex verify`: bagian status dan aksi dengan artinya), di `--json`
    dan di pemain. Teks jejak yang dicetak `verify` tidak berubah, jadi
    golden lama tetap. **Pertanyaan 1, nama derive dan modulnya:** (A)
    `Doc` (`@deriving(Doc)`, `Doc.of`, `~statusDoc`, `~actionDoc`): kata
    yang sama dengan "doc comment" dan `hex doc`. (B) `Meaning`
    (`Meaning.of`, `~statusMeaning`, `~actionMeaning`): menyebut gunanya
    bagi pembaca halaman. (C) `Describe` (`Describe.of`,
    `~describeStatus`, `~describeAction`): seperti `describeStatus` di
    sketsa. Usul: (A). **Pertanyaan 2, error:** tabel menulis penolakan
    dengan nama konstruktor error (`rejected: LoginRequired`). (A)
    `~errorDoc` juga, supaya halaman bisa menjelaskan tiap penolakan;
    (B) hanya status dan aksi, seperti bunyi (j). Usul: (A): biayanya
    satu argumen dan satu bagian halaman, dan penolakan adalah bagian
    yang paling sering ditanyakan pembaca produk.
  Dijawab Damaera (2026-12-10), keduanya sesuai usul: nama `Doc`
  (`@deriving(Doc)`, `Doc.of`, `~statusDoc`, `~actionDoc`), dan arti
  error ikut lewat `~errorDoc`.
  - **Hasil langkah bahasa (FV13b-1, 2026-12-10), lain dari pilihan di
    atas di satu hal:** doc di antara `|` dan nama konstruktor juga
    diterima, dan `hex fmt` memindahkannya ke atas `|`. Menolaknya akan
    membuat `hex fmt` diam-diam mengubah komentar yang diperingatkan
    menjadi doc. JSON `hex doc` membawa `constructors` hanya pada tipe
    yang punya doc konstruktor (boleh dibalik).
  - **Hasil langkah refleksi dan `Formal` (FV13b-2, FV13b-3,
    2026-12-10).** Trait-nya bernama `Doc.Documented` dengan fungsi
    `doc`; pengguna hanya menulis `@deriving(Doc)` dan `Doc.of`.
    **Dipilih tanpa ditanyakan (boleh dibalik):** arti adalah paragraf
    pertama doc comment; bagian halaman bernama `## Statuses`, `##
    Actions`, `## Rejections`, tepat sebelum tabel, dan bagian kosong
    dibuang; field JSON `statusDocs`, `actionDocs`, `errorDocs`;
    tampilan (`~views`) tidak punya arti sendiri; di pemain ada daftar
    arti error di bawah aksi. Di skill: setiap konstruktor `status`,
    `action` dan `error` sebuah model punya doc comment, dan artinya
    berasal dari sumber seperti fakta lain di halaman spec.

## [2026-12-01] D268. File test dan field tipe `opaque` milik modulnya (stdlib §7 lawan compiler)
- **Konteks:** stdlib §7: file test "sees its private items". Reference
  §9: pada `pub opaque type`, "constructors and fields stay private".
  Dengan `target/debug/hex` (2026-11-25), `Order.test.hex` yang membaca
  `next.status` dari `pub opaque type t = {...}` di `Order.hex` ditolak:
  "the fields of `Order.t` are private to `src/Order.hex`", dengan
  saran memakai fungsi `Order`. Item `let` privat modul itu terbaca dari
  file test yang sama. Akibatnya di `sketch/order/`: fungsi pembaca
  (`status`, `owner`) ditambahkan ke modul produksi, dan aturan yang
  membaca field ditulis di modul produksi, bukan di file test.
- **Opsi:**
  - (A) File test membaca field dan konstruktor tipe `opaque` modulnya,
    seperti item privat lain; compiler diubah.
  - (B) Tetap tertutup; stdlib §7 ditulis lebih sempit ("item privat,
    tetapi bukan isi tipe `opaque`").
- **Usulan:** (A). Test sebuah tipe `opaque` hampir selalu perlu
  melihat isinya, dan tanpa itu modul produksi mendapat fungsi pembaca
  yang hanya dipakai test. Penolakannya tampak kebetulan, bukan
  sengaja: `hidden_fields` di `crates/hex-types/src/check.rs`
  membandingkan file tempat tipe itu dideklarasikan dengan file yang
  sedang dicek (§9, D29), tanpa pengecualian untuk file test modul itu.
- **Status:** diputuskan: (A), compiler diubah (Damaera, 2026-12-01,
  FV1). Tugas: FV9 di `docs/plan-formal.md`.

## [2026-12-01] D270. State `hx-live` hilang saat elemennya di-morph (percobaan pertama T232, D149)
- **Konteks:** D149 meminta bukti bahwa state client (`Htmx.Live`)
  bertahan saat jawaban server di-morph. Percobaannya (2026-12-01,
  htmx 4.0.2 dan hx-live dari jsDelivr, di browser): komponen dengan
  `hx-swap="outerMorph"`; client mengubah `data-open`, class `sel` dan
  `aria-pressed` lewat `toggle`, lalu jawaban server (HTML yang sama,
  angkanya beda) di-morph masuk.
  - **Hasil:** ketiganya kembali ke nilai dari server (`data-open`
    hilang, class kosong, `aria-pressed="false"`). Simpulnya sendiri
    tetap (elemen yang sama), dan nilai `input` yang diketik tetap.
  - **Sebabnya** (`htmx.js`, `#copyAttributes`): morph menyalin setiap
    atribut jawaban dan menghapus yang tidak ada di jawaban, kecuali
    yang namanya diawali salah satu `htmx.config.morphIgnore` (bawaan
    `["data-htmx-powered"]`). hx-live tidak menjaga state-nya sendiri;
    ia hanya menghitung ulang binding sesudah swap.
  - **Varian yang jalan:** `<meta name="htmx-config"
    content='{"morphIgnore":["data-htmx-powered","data-live-"]}'>`.
    `data-live-open` bertahan melewati dua morph, tetap mati sesudah
    di-toggle mati (server tidak menyalakannya lagi), dan `:hidden` yang
    membacanya dihitung ulang dengan benar. Class dan ARIA tetap hilang.
- **Opsi:**
  - (A) **State client komponen hanya `data-live-*`.** `Htmx.Live.var`
    (nama dari D149) menulis `data-live-<nama>` dengan nilai awal dari
    server, dan halaman yang memakai komponen memasang `morphIgnore`
    (misalnya `Htmx.script(~morphIgnore=...)` atau
    `Htmx.Component.config()`). Class dan ARIA tetap bisa dipakai, tetapi
    sebagai binding yang dihitung dari `var` (`:.open`, `:aria-*`),
    bukan sebagai state yang di-`toggle`. Persis kalimat D149 "server
    ke client hanya sebagai nilai awal": server tidak bisa mengubah
    `var` yang sudah ada di halaman, hanya yang baru muncul. Batas:
    `morphIgnore` berlaku untuk satu halaman penuh, jadi `data-live-*`
    di luar komponen juga tidak lagi diubah oleh morph.
  - (B) `hx-morph-skip` pada elemen yang memegang state client: elemen
    itu (dan isinya) tidak pernah diubah server sesudah render pertama.
  - (C) State client hanya di elemen akar komponen, dan jawaban ditukar
    ke dalam akar (`innerMorph`), bukan akarnya.
  - (D) Terima: state client kembali ke nilai awal setiap kali `msg`
    dijawab; dicatat di spec.
- **Usulan:** (A). Pemisahan lewat tipe tetap: `var<'a>` hanya diterima
  `Htmx.Live.*`, dan `on` hanya `msg`. (B) dan (C) membatasi letak
  state lebih keras, dan (D) membuat menu yang terbuka tertutup lagi
  setiap kali angka berubah.
- **Status:** diputuskan: (A), "data-live-* saja" (Damaera, 2026-12-01).
  Dikerjakan di T232.

## [2026-12-01] D271. Bentuk API komponen (T232, D149)
- **Konteks:** D149 menulis `init`, `update`, `view` dan `on`, tetapi
  tidak nama modul, cara memasang komponen ke router, atau tanda tangan
  `update` saat ia memanggil database. Percobaan kedua T232 (2026-12-01)
  lolos: fungsi generik `render`/`step` dengan `where 'm: Json.Codec,
  'msg: Json.Codec` (trait D207) jalan di `hex test`, tanpa mengoper
  `toJson`/`fromJson`, dan `model` yang diubah ditolak.
- **Pertanyaan dan opsi:**
  - (a) **Nama modul:** (a1) `Htmx.Component`, di samping `Htmx.Live`;
    (a2) modul bawaan sendiri `hex/component`.
  - (b) **Nilai komponen:** (b1) record
    `Htmx.Component.t<'model, 'msg, 'e>` lewat
    `Htmx.Component.make(~name, ~update, ~view)`; `init` tidak disimpan,
    karena halaman memberi `model` awal saat merender
    (`Htmx.Component.render(c, key, init())`), sehingga satu komponen
    bisa muncul dengan nilai awal berbeda; (b2) `init` ikut di record dan
    selalu dipakai.
  - (c) **`update`:** (c1) `('model, 'msg) => result<'model, 'e>`, supaya
    `?` jalan untuk database dan error-nya mengikuti `router<'e>`;
    (c2) `('model, 'msg) => 'model` persis contoh D149, dan database
    tanpa `?`; (c3) seperti (c1) dengan `request` sebagai argumen
    pertama (cookie, pengguna yang masuk).
  - (d) **Router:** (d1) `router->Htmx.Component.mount(c, ~key)`
    menambah `POST /_component/<name>` (nama huruf kecil, digit dan
    `-`; nama ganda panic seperti route ganda); (d2) pengguna menulis
    route bertipe sendiri dan memanggil `Htmx.Component.handle(c, ~key,
    req)` di handler-nya.
  - (e) **CSRF (T217):** permintaan komponen adalah `POST`, jadi
    `Http.Middleware.csrf` memeriksanya. Usulan: tidak ada yang khusus;
    halaman memberi token lewat `hx-headers` yang diwariskan, seperti
    halaman htmx lain, dan spec menyebutnya.
- **Usulan:** (a1), (b1), (c3), (d1), (e). (c3) karena `update` yang
  memanggil database hampir selalu perlu tahu siapa yang meminta, dan
  `result` membuat error-nya sama dengan handler lain.
- **Status:** diputuskan: sesuai usulan, (a1), (b1), (c3), (d1), (e)
  (Damaera, 2026-12-01). Dikerjakan di T232.

## [2026-12-01] D272. Letak `model` di halaman, antrean, dan kunci (T232, D149)
- **Konteks:** D149: `model` ikut di halaman bertanda tangan HMAC
  dengan kunci T212, nilai yang diubah ditolak, dan klik diantre per
  komponen (`hx-sync`). Yang tidak ditulis:
  - **Antrean membawa `model` lama.** Di htmx 4.0.2 isi permintaan
    (`hx-vals`, form) dikumpulkan saat event terjadi, sebelum antrean
    `hx-sync` (`#handleTriggerEvent`, lalu `RequestQueue.admit` di
    `#issueRequest`). Klik kedua yang menunggu membawa `model` dari
    sebelum jawaban pertama, jadi dua `+1` cepat menjadi `1`, bukan
    `2`. `htmx:before:request` terjadi sesudah antrean, saat permintaan
    benar-benar dikirim, dan isi permintaan masih bisa diubah di sana
    (stdlib §5 sudah memakainya untuk JSON).
  - Kunci yang berganti, dan `model` lama yang dikirim ulang.
- **Opsi:**
  - (a) **Letak `model`:** (a1) `data-model` di elemen akar komponen,
    dan akar memasang `hx-on:htmx:before:request` dengan ekspresi tetap
    yang ditulis library (bukan pengguna): bila permintaan datang dari
    komponen ini (bukan dari komponen di dalamnya), `model` di isi
    permintaan diganti nilai `data-model` saat itu. Dengan
    `hx-sync="... :queue all"` di akar, klik kedua membawa `model`
    hasil jawaban pertama. (a2) `model` di `hx-vals` tiap elemen `on`,
    dan antrean memakai `drop` (klik selagi menunggu diabaikan), tanpa
    JavaScript; (a3) `input type=hidden` di akar dengan `hx-include`
    (masalah antrean sama dengan (a2)).
  - (b) **Kunci:** `Http.Cookie.key(~previous)` sudah memeriksa dengan
    semua kunci dan menandatangani dengan yang pertama, jadi `model` yang
    ditandatangani kunci lama tetap diterima dan dijawab dengan tanda
    tangan baru. `model` dari kunci yang sudah dibuang: 400 dengan HTML
    singkat ("halaman ini sudah lama, muat ulang"), sama dengan yang
    diubah. Konteks HMAC `component/<name>`, jadi `model` satu komponen
    tidak diterima komponen lain.
  - (c) **`model` lama dikirim ulang:** tanda tangan tidak mencegahnya
    (sama dengan Livewire). (c1) dicatat di spec: `model` tidak boleh
    memberi hak (saldo, peran); (c2) `~maxAge` dengan waktu di dalam
    teks yang ditandatangani.
- **Usulan:** (a1), (b), (c1). (a2) kehilangan klik, yang bertentangan
  dengan "diantre" di D149.
- **Status:** diputuskan: sesuai usulan, "dengan JS kecil": (a1), (b),
  (c1) (Damaera, 2026-12-01). Dikerjakan di T232.

## [2026-12-01] D273. Komponen di dalam komponen (T232, D149)
- **Konteks:** test T232 meminta komponen di dalam komponen. Saat
  komponen luar dijawab dan di-morph, `view`-nya merender komponen dalam
  lagi, dengan `model` yang diberikan komponen luar, padahal komponen
  dalam mungkin sudah berubah di halaman.
- **Opsi:**
  - (A) **Komponen dalam berdiri sendiri** (cara Livewire): `model`-nya
    hanya berubah lewat `msg`-nya sendiri. Saat komponen luar di-morph,
    akar komponen dalam dilewati (`hx-morph-skip` pada akarnya, dan
    jawaban komponen itu sendiri ditukar dengan `innerMorph` ke dalam
    akarnya, dengan `data-model` dan isinya di anak pertama). Komponen
    luar hanya memberi nilai awal.
  - (B) **Komponen luar pemilik:** `model` dalam adalah bagian `model`
    luar (cara Elm); render ulang luar menimpa dalam dengan nilai dari
    `model` luar. `msg` dalam hanya mengubah `model` dalam di halaman,
    jadi keduanya bisa tidak sejalan sampai luar dijawab.
- **Usulan:** (A): satu sumber untuk setiap `model`, dan tidak ada
  `msg` yang hilang saat komponen luar berubah. Batas: komponen luar
  tidak bisa mengubah `model` komponen dalam yang sudah tampil.
- **Status:** diputuskan: (A), berdiri sendiri (Damaera, 2026-12-01).
  Dikerjakan di T232.

## [2026-12-01] D274. CSS bertipe untuk halaman `Html` (`Html.Css`), terpisah dari `Style` milik `Ui`
- **Konteks:** stdlib §5 menaruh CSS halaman di file yang dilayani
  `Http.static`; tidak ada CSS bertipe untuk `Html`. D172 butir 2
  memutuskan style bertipe untuk `Ui` (M8): atom per simpul, himpunan
  properti tertutup bergaya React Native supaya renderer native bisa
  menggambarnya. Halaman `Html` digambar browser saja, jadi bisa memakai
  CSS penuh, dan butuh selector antar elemen (contoh todo dengan
  `Htmx.Live`, 2026-12-01: `.show-active li.done { display: none }`
  membaca class yang diubah hx-live). Damaera (2026-12-01): `Html.Css`
  dan `Ui` berbeda; buat `Html.Css` dulu, sebagai satu object besar
  seperti di rescript-react (`ReactDOM.Style`).
- **Pertanyaan dan opsi:**
  - (a) **Bentuk deklarasi:**
    - (a1) record dengan field opsional, `Html.Css.t = {display?:
      display, padding?: length, color?: color, ...}`, ditulis
      `{display: Flex, padding: Px(8)}`; seperti `ReactDOM.Style.t`
      di ReScript 11 (record dengan field opsional);
    - (a2) fungsi dengan argumen berlabel opsional,
      `Html.Css.make(~display=Flex, ~padding=Px(8))`, seperti
      `ReactDOM.Style.make` lama;
    - (a3) daftar atom, `[Html.Css.display(Flex), ...]`.
  - (b) **Tempat pakai:** (b1) inline saja, `Attr.css(t)` menulis
    `style="..."`; (b2) inline dan aturan stylesheet,
    `Html.Css.rule(selector, t)` dengan selector `Htmx.Css.t` (D194,
    D195), `Html.Css.sheet(rules)` menjadi tag `style` atau teks file
    `.css` yang dilayani route; (b3) aturan saja.
  - (c) **Nilai:** tipe tertutup untuk properti yang nilainya tertutup
    (`display`, `position`, `flexDirection`, `alignItems`, ...);
    panjang `Px(int) | Rem(float) | Em(float) | Percent(float) | Vw(float)
    | Vh(float) | Zero | Auto`; warna `Hex(string)` (diperiksa), `Rgb`,
    `Rgba`, `Var(name)` untuk variabel CSS; dan jalan keluar
    `Html.Css.unsafe(name, value)` untuk properti yang belum ada, seperti
    `ReactDOM.Style.unsafeAddProp`, yang tetap disaring supaya `;`, `}`
    dan `<` tidak bisa keluar dari deklarasi.
  - (d) **Properti v1:** sekitar 80 yang paling sering (tata letak, flex,
    grid, jarak, ukuran, warna, tipografi, border dan radius, visibilitas,
    overflow, transisi dan transform), sisanya lewat `unsafe`; atau
    seluruh daftar CSS.
  - (e) **Pseudo-class dan media query:** `Htmx.Css` belum punya
    pseudo-class (`:hover`, `:checked`). (e1) di luar v1; (e2) v1
    menambah `Hover`, `Focus`, `Checked`, `Not(...)` ke `Htmx.Css.t` dan
    `Html.Css.media(query, rules)`.
  - (f) **Nama dan letak:** (f1) `Html.Css` di `lib/hex/Html.hex`, dan
    style `Ui` tetap `Style` (T303); (f2) modul bawaan sendiri `Css`
    (`hex/css`), dengan selector `Htmx.Css` pindah ke `Css.Selector`.
  - (g) **Yang dibagi dengan `Ui`:** tipe nilai (warna, panjang,
    `Duration`) dan tema sebagai record, supaya satu tema dipakai
    keduanya. Bisa dibuat sekarang di `Html.Css` dan dipakai `Style` di
    M8, atau dibiarkan terpisah.
  - (h) **Milestone:** tugas baru di M6 (sesudah F4) atau di M7.
- **Usulan:** (a1), karena itu "object besar" yang diminta, `{}`-nya
  dibaca langsung, dan field yang salah ejaan ditolak compiler; (b2),
  karena contoh hx-live butuh aturan antar elemen, dan deklarasinya satu
  tipe untuk inline dan aturan; (c) seperti di atas; (d) sekitar 80
  properti dengan `unsafe`; (e1), supaya v1 kecil, dengan `unsafe`
  di aturan sebagai jalan sementara; (f1); (g) tipe nilai di
  `Html.Css` dan dipakai ulang `Style` M8; (h) diputuskan sesi
  perencana. Satu hal yang perlu dicek dulu: record dengan sekitar 80
  field opsional (ukuran nilai, waktu compile, pesan error yang
  menyebut field yang salah) dan D260 (record yang semua field-nya
  opsional tidak bisa ditulis `{}`; untuk CSS kosong ada
  `Html.Css.empty`).
- **Status:** diputuskan: sesuai usulan, (a1), (b2), (c), (d) sekitar 80
  properti dengan `unsafe`, (e1), (f1), (g) (Damaera, 2026-12-01). (h): M6, fase F4b sesudah F4, tugas T257 (sesi perencana,
  2026-12-01); record dengan sekitar 80 field opsional dicek di awal
  tugasnya.
- **Tambahan (Damaera, 2026-12-01): selector yang pendek.** Selector
  `Htmx.Css.t` yang ditulis lengkap terlalu panjang untuk aturan
  stylesheet (`Descendant(Class("show-active"), And([Li, Class("done")]))`
  untuk `.show-active li.done`). Opsi: (a) fungsi pendek di `Htmx.Css`
  yang tetap bertipe, disambung dengan `->`; (b) cukup `open Htmx.Css` di
  dalam blok; (c) constructor dikenali dari tipe yang diharapkan
  (perubahan bahasa). Dipilih (a). Nama dan daftarnya diusulkan di awal
  T257 dan ditanyakan sebelum ditulis; constructor yang ada tetap.

## [2026-12-01] D275. Letak `Html.Css`: siklus modul `Html`/`Htmx` dan `Attr`/`Html` (T257, D274)
- **Konteks:** modul yang saling memakai ditolak (reference §8, "use
  each other in a cycle"). `Htmx.hex` memakai `Html` (`Html.t` di
  `script`, `partial`, `Live`), dan `Html.hex` memakai `Attr` (`Attr.t`
  di `Html.t`). Jadi dua bagian D274 tidak bisa ditulis seperti di
  plan: `Html.Css.rule(selector, t)` dengan selector `Htmx.Css.t`
  membuat `Html` dan `Htmx` saling memakai, dan `Attr.css(t)` dengan
  `t: Html.Css.t` membuat `Attr` dan `Html` saling memakai. Damaera juga
  bertanya (2026-12-01) apakah `Htmx.Css` dan `Html.Css` seharusnya
  sama. Keduanya tidak bisa menjadi satu modul apa adanya: keduanya punya
  `t` (selector dan deklarasi), dan constructor di satu modul harus unik
  (`Em` elemen dan `Em(float)` panjang).
- **Opsi:**
  - (A) Tipe selector, escape-nya dan fungsi pendeknya (D278) pindah ke
    `Html.Css.Selector`; `Htmx.Css` menjadi `include Html.Css.Selector`,
    jadi tipe dan constructor-nya sama persis (`Htmx.Css.Li` adalah
    `Html.Css.Selector.Li`) dan kode yang ada tetap jalan. Inline
    menjadi `Html.css(t): Attr.t` (atribut yang ditulis di luar `Attr`,
    seperti atribut `hx-*` di `Htmx`), sehingga `open Html` membawanya di
    samping `class` dan `id`; `Attr.css` tidak ada.
  - (B) Semua CSS ditulis di `Attr.hex` sebagai `Attr.Css`; `Html.Css`
    dan `Htmx.Css` meng-`include`-nya. `Attr.css` tetap, tetapi satu
    modul punya tiga nama.
  - (C) Modul bawaan sendiri `Css` di bawah `Attr` (D274 (f2) yang dulu
    tidak dipilih): `Css.t`, `Css.Selector`, `Attr.css(Css.t)`;
    `Html.Css` dan `Htmx.Css` meng-`include`-nya.
- **Usulan:** (A): perubahan terkecil dari D274 (hanya `Attr.css`
  menjadi `Html.css`), dan "sama" dalam arti satu tipe selector dengan
  dua nama. Di blok stylesheet `open Htmx.Css` ditulis sebelum
  `open Html.Css`, karena `open` yang kemudian menutupi constructor
  bernama sama (`Em`); urutan sebaliknya memberi "`Em` takes no
  payload" (reference dan doc menyebutnya).
- **Keputusan (Damaera, 2026-12-01):** (A) `Html.Css.Selector`. Selector
  pindah ke `Html.Css.Selector`, `Htmx.Css` menjadi `include` darinya
  (tipe dan constructor sama, kode yang ada tetap jalan), dan inline
  lewat `Html.css(t)`, tanpa `Attr.css`. Pesan error yang menyebut `t`
  alih-alih `Html.Css.t` dicatat saja, tidak diperbaiki di T257.
- **Status:** diputuskan; dibuat di T257

## [2026-12-01] D276. Nama constructor nilai CSS yang tertutup (T257, D274 (c))
- **Konteks:** constructor di satu modul harus unik ("constructor
  `Center` is defined twice"), dan constructor tidak dikenali dari tipe
  yang diharapkan. Kata kunci CSS berulang di banyak properti: `none`
  (display, border-style, text-transform, list-style-type, user-select,
  pointer-events, object-fit), `auto`, `center`, `start`, `end`,
  `normal`, `hidden`, `visible`. Bentuk di plan, `{display: Flex,
  padding: Px(8)}` dengan semua constructor di `Html.Css`, tidak bisa
  dipakai untuk semuanya; `None` di tingkat `Html.Css` juga menutupi
  `None` milik `option` bagi yang membuka modulnya.
- **Opsi:**
  - (A) Satu submodul per tipe tertutup, constructor-nya kata kunci CSS
    dalam PascalCase: `Display.Flex`, `Display.None`, `Position.Absolute`,
    `Align.Center`, `Overflow.Hidden`, `TextAlign.Center`. Panjang dan
    warna tetap di `Html.Css` (`Px(8)`, `Rem(1.5)`, `Auto`, `Zero`,
    `Hex("fff")`, `Var("accent")`). Ditulis `{display: Display.Flex,
    padding: Px(8)}` sesudah `open Html.Css`. Sudah dicoba: `None` di
    submodul tidak menutupi `option` di luarnya.
  - (B) Semua di `Html.Css` dengan awalan hanya di tempat yang bentrok
    (`Flex`, `Absolute`, `DisplayNone`, `TextCenter`, `AlignCenter`):
    lebih pendek tetapi tidak beraturan.
  - (C) Perubahan bahasa: constructor dikenali dari tipe yang diharapkan
    (seperti OCaml), yang juga menjawab D274 tambahan (c). Untuk M7.
- **Usulan:** (A) sekarang; (C) dicatat untuk M7. Properti dengan nilai
  sama memakai satu tipe: `Align` (alignItems, alignSelf, justifyItems,
  justifySelf), `Content` (justifyContent, alignContent), `Overflow`
  (overflow, overflowX, overflowY), `LineStyle` (borderStyle,
  outlineStyle). Properti yang nilainya teks bebas (`fontFamily`,
  `gridTemplateColumns`, `transition`, `transform`, `boxShadow`) bertipe
  `string` dan disaring seperti `Html.Css.unsafe`.
- **Keputusan (Damaera, 2026-12-01):** (A) submodul per tipe:
  `Display.Flex`, `Align.Center` dan seterusnya; teks bebas bertipe
  `string` dan disaring.
- **Status:** diputuskan; dibuat di T257

## [2026-12-01] D277. Fungsi pendek untuk selector (T257, D274 tambahan (a))
- **Konteks:** D274 tambahan memilih fungsi pendek bertipe yang
  disambung dengan `->`; nama dan daftarnya ditanyakan dulu. Constructor
  yang ada tetap.
- **Usulan:** di modul selector (D275), semua mengembalikan `t`, dengan
  selector yang diperpanjang sebagai argumen pertama, supaya rantainya
  dibaca dalam urutan teks CSS:
  - `s->dot(name)`: `s` dengan class (`Li->dot("done")` adalah
    `li.done`);
  - `s->hash(name)`: dengan id (`Form->hash("search")`);
  - `s->attr(name)` dan `s->attrIs(name, value)`: dengan atribut;
  - `s->with(other)`: dengan selector lain di elemen yang sama (`And`);
  - `a->descendant(b)`: `a b`; `a->child(b)`: `a > b`;
  - `a->or(b)`: `a, b` (`Any`).
  `dot`, `hash`, `attr`, `attrIs` dan `with` pada `Descendant` atau
  `Child` menempel ke bagian terakhirnya, seperti CSS membaca
  `a b.x`: `Class("show-active")->descendant(Li)->dot("done")` adalah
  `.show-active li.done` (dengan constructor:
  `Descendant(Class("show-active"), And([Li, Class("done")]))`). Pada
  `Any` mereka menempel ke seluruhnya (`:is(a, b).x`). `And` dan `Any`
  yang bertingkat diratakan.
  Contoh lain: `Ul->dot("todo")->child(Li)` adalah `ul.todo > li`;
  `Input->attrIs("type", "checkbox")->or(Class("x"))` adalah
  `input[type="checkbox"], .x`.
  `descendant` dan `child` sengaja sama dengan nama constructor-nya.
- **Keputusan (Damaera, 2026-12-01):** setuju: `dot`, `hash`, `attr`,
  `attrIs`, `with`, `descendant`, `child`, `or`. Doc menyebut urutan
  `open Htmx.Css` sebelum `open Html.Css` karena `Em`.
- **Status:** diputuskan; dibuat di T257

## [2026-12-01] D280. Array record datar: tata letak, atau berhenti di sini (T230, D132)
- **Konteks:** overview, Data layout: "Arrays of records store the
  records flat and unboxed, not as pointers (not built yet)". D132
  menunda bagian ini sampai ada benchmark; T229 membuatnya
  (`bench/records`, di suite dan penjaganya).
- **Tata letak sekarang:** array menyimpan elemen dengan ukurannya
  sendiri dan satu flag "elemen adalah objek" (`array.rs`). Record di
  array adalah pointer ke objeknya: `{id, x, mut y, key}` (empat `int`)
  48 byte (16 header + 32), ditambah 8 byte pointer di buffer; 64 byte
  per record dengan sisa kapasitas buffer, 32 kalau datar.
- **Angka T229** (macOS arm64, `--release`, 100.000 record; instruksi
  per record per putaran dari `/usr/bin/time -l`, waktu dari suite):

  | Bagian | Hex | Rust | Go | Hex ms | Rust ms | Go ms | Alokasi Hex / record |
  |---|---:|---:|---:|---:|---:|---:|---:|
  | build (`push`) | 360 | 33 | 148 | 246 | 37 | 146 | 1,0 |
  | read (satu field) | 11 | 2,8 | 7,9 | 110 | 43 | 56 | 0 |
  | update (`xs[i].y = v`) | 148 | 7,9 | 17 | 216 | 18 | 25 | 0 (2 inc dan dec) |
  | `map` lalu `filter` | 479 | 18 | 55 | 352 | 20 | 66 | 1,0 |
  | sort menurut satu field | 4.390 | 280 | 711 | 635 | 59 | 243 | 0 (63 inc dan dec) |
  | record dengan string, `map` | 447 | 62 | 187 | 551 | 64 | 66 | 1,0 |

- **Percobaan pertama:** record datar ditiru dengan satu `array<int>`,
  empat angka per record, di Hex yang sekarang (tanpa mengubah compiler;
  batas bawah kasar dari yang bisa diberikan tata letak):

  | Bagian | Record (pointer) | Ditiru datar |
  |---|---:|---:|
  | build | 360 | 356 (empat `push`; satu `push` 32 byte kira-kira 100) |
  | read | 11 | 16 |
  | update | 148 | 78 |
  | `map` lalu `filter` | 479 | 203 |

  Sort tidak bisa ditiru dengan cara ini.
- **Yang dibaca dari angka:**
  - Tata letak menolong di bagian yang membuat record baru (build,
    `map`, string): satu alokasi per record hilang, sekitar 2–3,5 kali
    lebih sedikit instruksi, dan memori setengahnya.
  - Membaca field tidak tertolong (11 lawan 16): selisih dengan Go di
    sana adalah cek batas dan aritmetika indeks, bukan pointer.
  - Update dua kali lebih cepat, tetapi sebagian besar dari 148 itu
    adalah jalan tulis ke array (T248: `ps[i].y = v` 106 instruksi) dan
    dua `inc`/`dec` record saat field-nya dibaca, yang bisa hilang tanpa
    tata letak baru.
  - Sort 6 kali Go bukan karena tata letak: sekitar 250 instruksi per
    perbandingan, dengan 63 `inc`/`dec` per record. Dengan tata letak
    datar, setiap perbandingan yang memanggil fungsi pembanding tanpa
    inlining malah membuat dua objek baru.
- **Kalau dikerjakan, tata letaknya (jawaban atas pertanyaan D132):**
  1. **Keterangan per elemen:** flag `objects` diganti pointer ke
     deskriptor statis per tipe elemen yang dibuat compiler: ukuran
     elemen dan bitmask word yang dihitung (pointer atau nilai bertanda
     yang bisa objek). Semua fungsi array di runtime, drop, salinan keluar
     arena, `Shared` (hitungan atomik), `hex-ffi`, codec JSON dan SQL
     berjalan di atas bitmask itu.
  2. **Record yang datar:** paling banyak 8 word (64 byte); setiap field
     satu word, jadi record di dalam record tetap pointer di field-nya
     (tidak diratakan); record generik ikut sesudah monomorphization;
     field `mut` ikut (`xs[i].y = v` menulis ke buffer sesudah cek array
     unik; copy-on-write per elemen hilang karena elemen tidak punya
     hitungan sendiri).
  3. **Elemen dibaca sebagai nilai:** `xs[i].f` membaca buffer langsung,
     tanpa `inc` elemen. `xs[i]` yang disimpan, dikembalikan, ditangkap
     closure, atau dioper ke fungsi yang tidak di-inline menjadi objek baru
     (alokasi, `inc` field yang dihitung). `map`, `filter`, `forEach` dan
     `sort` hanya tanpa alokasi kalau closure-nya di-inline (T200, hanya
     `--release`); build debug (Cranelift) membuat satu objek per
     panggilan, dan `sort` per perbandingan, kecuali `sort` untuk array
     datar ditulis ulang supaya membaca field langsung.
  4. **`array<option<T>>` dan tuple:** tuple ikut, dengan aturan record.
     `array<option<record>>` tidak: `Some(r)` adalah `r` sendiri (D132
     bagian 2), dan versi datarnya butuh satu word penanda per elemen.
- **Opsi:**
  - (A) Kerjakan tata letak di atas. Perkiraan: build 3,5 kali lebih
    sedikit instruksi, `map` 2,4 kali (hanya dengan inlining), update 1,9
    kali (lebih kecil sesudah T248), read tidak berubah, sort tidak
    berubah atau lebih lambat tanpa `sort` khusus; memori setengah.
    Perubahannya menyentuh semua yang didaftar D132 ditambah representasi
    nilai elemen di kedua backend.
  - (B) **Berhenti di keputusan ini.** Kalimat overview diganti:
    "Arrays store records as pointers to them; reading a field of an
    element does not copy it. Flat records were measured and left out
    (D280): the cost that remains is per access, not layout." Biaya yang
    terlihat di T229 dikejar lewat tugas yang lebih kecil: jalan tulis
    (T248, sudah ada), field elemen dibaca tanpa `inc`/`dec` elemennya
    (update, sort), dan biaya panggilan pembanding `sort`. Benchmark
    T229 tetap di suite, jadi T230 bisa dibuka lagi dengan angka sesudah
    tugas-tugas itu.
  - (C) Datar terbatas: hanya record yang semua field-nya tidak dihitung
    (`int`, `float`, `bool`, `char`), paling banyak 4 word. Tidak butuh
    deskriptor: flag `objects` yang ada sudah cukup, dan `Shared`, arena,
    `hex-ffi` tidak berubah untuk elemen itu. Tetapi record di program
    web hampir selalu punya string (bagian `strings` di atas: tidak
    tertolong), jadi hasilnya terutama di benchmark.
- **Usulan:** (B). Untuk record yang dibuat lalu dibaca (hasil query,
  JSON, render HTML), tata letak menghemat satu alokasi per record dari
  beberapa (string di atas 7 byte tetap dialokasi), sementara selisih
  terbesar dengan Rust dan Go di T229 (update 8,6 kali Go, sort 2,6 kali,
  `map` 5,3 kali) sebagian besar biaya per akses. Perubahan (A) paling
  luas di M6 dan menambah jalan lambat baru (elemen sebagai nilai di
  build debug, `sort`). Kalau sesudah T248 dan perbaikan `inc`/`dec` di
  atas build dan `map` masih jauh, (A) atau (C) bisa dibuka lagi dengan
  angka itu.
- **Keputusan (Damaera, 2026-12-01):** (B) berhenti. Kalimat overview
  "Data layout" diganti seperti di atas; T230 dicentang sebagai berhenti
  di keputusan ini. Biaya per akses dikejar di F5b: T248 (jalan tulis,
  sudah ada), T258 (field elemen dibaca dan diubah tanpa `inc`/`dec`
  elemennya) dan T259 (biaya panggilan pembanding `Array.sort`).
  Benchmark T229 tetap di suite; T230 dibuka lagi hanya dengan angka
  sesudah tugas-tugas itu.
- **Status:** diputuskan (Damaera, 2026-12-01); tidak ada kode, entri
  menunggu T258 dan T259 sebelum dipindah ke arsip

## [2026-12-01] D286. T187 menambah parser `hex.toml` yang ada, tidak menulis ulang lewat `Toml` (D110, D159)
- **Konteks:** D159 dan T158 menulis bahwa T187 "menulis ulang manifest"
  dan membaca `hex.toml` lewat modul `Toml`, karena pesan error dengan
  span tidak bisa datang dari crate `toml`. Tetapi `manifest.rs` adalah
  parser Rust di `hex-types`, yang dipakai compiler, LSP dan `hex add`;
  modul `Toml` adalah kode Hex yang jalan di runtime. Compiler tidak
  menjalankan kode Hex untuk membaca manifestnya.
- **Opsi:**
  - (a) Parser `manifest.rs` ditambah: `[workspace]`, `members` sebagai
    array string, `[workspace.dependencies]`, dan `{ workspace = true }`.
  - (b) Parser ditulis ulang di atas crate `toml` (atau `toml_edit`, yang
    memberi span): dependency baru di `hex-types`, dan semua pesan error
    manifest (sekitar 90 snapshot) ditulis ulang.
  - (c) `hex` menjalankan program Hex kecil yang membaca manifest lewat
    `Toml`: compiler jadi bergantung pada dirinya sendiri untuk membaca
    manifestnya.
- **Usulan:** (a). Spannya sudah ada dan pesan errornya tetap; tidak ada
  dependency baru. Isi `hex.toml` tetap himpunan kecil TOML (satu field
  per baris, tabel inline satu baris); hanya `members` boleh menjangkau
  beberapa baris.
- **Status:** diputuskan (Damaera, 2026-12-02: diterima seperti dibuat di T187).

## [2026-12-01] D287. Aturan workspace yang belum tertulis (T187, D110, D139 e)
- **Konteks:** D110 dan D139 menentukan bentuknya, tetapi beberapa kasus
  tepi belum disebut.
- **Usulan (dibuat di T187):**
  - (a) **Siapa anggota:** `hex.toml` terdekat di atas folder (atau di
    folder itu sendiri) yang punya `[workspace]` dan menyebut folder itu
    di `members`. Folder di bawah root tetapi tidak disebut adalah paket
    sendiri (tidak error, dan `hex.lock`-nya sendiri).
  - (b) **Root dengan `[package]`** adalah anggota juga, tanpa ditulis di
    `members` (ditulis di `members` adalah error "terdaftar dua kali").
    Root tanpa `[package]` tidak punya program: `hex build` di sana
    (T188) membangun semua anggota, dan perintah yang membutuhkan satu
    paket menyuruh masuk ke anggota.
  - (c) **`{ workspace = true }` memakai nama paket** (`[package].name`
    anggota), bukan nama foldernya; sejalan dengan D139 (b). Dua anggota
    dengan nama sama adalah error.
  - (d) **Satu resolusi untuk semua anggota:** `hex build` di satu
    anggota memecahkan versi untuk seluruh workspace dan menulis satu
    `hex.lock` di root. Konsekuensinya: kebutuhan versi yang bentrok di
    anggota lain menggagalkan build anggota ini (pesan menyebut keduanya).
  - (e) **`[registry]`** hanya di root. `[registry]` di anggota adalah
    error, karena satu resolusi hanya bisa memakai satu registry. Opsi
    lain: mengabaikannya diam-diam, atau menggabungkan; keduanya
    menyembunyikan salah satu.
  - (f) **Anggota di dalam anggota** (`[workspace]` di anggota) dan anggota
    tanpa `[package]` adalah error.
  - (g) `hex publish` dengan `{ workspace = true }` ditolak sampai T189.
- **Status:** diputuskan (Damaera, 2026-12-02: diterima seperti dibuat di T187).

## [2026-12-01] D291. Perintah dari root workspace dan `target/` bersama (T188, D110, D142, D287)
- **Konteks:** D110 menyebut `hex build`, `test` dan `fmt` dari root,
  `-p`, satu `target/` dan LSP lintas anggota, tetapi tidak: di mana
  binary ditulis, apa yang terjadi pada anggota tanpa program, dan apa
  arti "satu `target/`" bagi cache compile yang selama ini satu file per
  binary (D69).
- **Usulan (dibuat di T188):**
  - (a) **Binary** ditulis di folder anggotanya, seperti dari folder itu
    sendiri: perintah pindah ke folder anggota dan jalan di sana. Anggota
    tanpa `src/main.hex` (perpustakaan, misalnya paket kontrak) dilewati
    oleh `hex build` dari root, dan `hex build -p <perpustakaan>` memberi
    error yang biasa. `hex test` boleh jalan di perpustakaan: ia tidak lagi
    meminta `src/main.hex`. Dari root tanpa `-p`, `hex test` mencetak
    `==> <anggota>` sebelum hasil setiap anggota.
  - (b) **Cache compile bersama:** satu file, `target/cache/workspace` di
    root (`workspace-<target>` untuk target lain), yang dipakai semua
    anggota. `hex build` beberapa anggota menyimpan satu `Cache` di memori
    dan menulisnya sekali di akhir, jadi fungsi yang sama di dua anggota
    (kode paket yang keduanya pakai, satu instance fungsi generik)
    di-compile sekali. Batasnya: `Cache::save` hanya menyimpan fungsi yang
    dipakai build terakhir, jadi `hex build -p web` sendirian membuang
    fungsi khusus `api` dari file itu, dan `api` berikutnya meng-compile-nya
    lagi. Perbaikannya ada di `hex-codegen/src/cache.rs` (simpan juga entri
    lama yang tidak dipakai, dibatasi ukurannya), tidak dikerjakan di sini
    karena fase F5 sedang mengubah codegen. Opsi lain: satu file per anggota
    (tanpa berbagi), atau satu file yang tumbuh tanpa batas.
  - (c) **`target/` di root** untuk cache build. Yang lain tetap di folder
    anggota: crate `[native]` (`target/hex-tools` dan build Cargo-nya),
    `hex db` (`target/db`), `hex publish`, `hex doc`, `hex dev` dan
    `hex prof`; dipindah kalau perlu bersama T189.
  - (d) **`hex fmt` dari root tanpa `-p`** memformat seluruh pohon
    workspace (folder kerja), yang berarti semua anggota; `-p` memformat
    folder anggota itu, dan argumen dibaca di sana.
  - (e) **`HEX_BUILD_STATS`** (tanpa dokumentasi, seperti `-release` di
    `hex test`): bila diset, `hex build` mencetak jumlah fungsi yang
    di-compile per binary. Test cache bersama membacanya.
  - (f) **LSP:** file milik workspace dibuka bersama semua anggotanya,
    walau editor hanya membuka satu folder; definisi dan rename lewat
    `mounts`, yang kini mengerti `{ workspace = true }`.
- **Status:** diputuskan (Damaera, 2026-12-02: diterima seperti dibuat di T188). Batas cache di (b) menjadi T262 di `docs/plan-m6.md` (F7).

## [2026-12-01] D295. `Html` dan `Html.Css` yang konstan: dihitung sekali, bukan setiap render (T261)
- **Konteks:** sesudah T260 (`bench/micro/html2`, `--release`, macOS
  arm64, per render) halaman dengan head, nav, hero, 50 baris dan footer
  makan 1,99 M instruksi dan 4.127 alokasi (sebelum T260: 4,40 M dan
  6.131). Dengan bagian konstan dihitung sekali oleh penulisnya
  (`Html.raw` dan `let` modul) 1,31 M dan 2.533. Selisihnya 0,68 M
  (34%):
  - sekitar 0,58 M dari `Html.css(...)` dengan record literal di setiap
    baris (11 k instruksi dan 25 alokasi per panggilan, termasuk record
    86 field-nya; sebelum T260 33 k);
  - sekitar 0,12 M dari pohon konstan (head, nav, hero, footer) yang
    dibangun dan di-`toString` lagi;
  - `Html.Css.sheet` (30 aturan: 0,45 M) biasanya sudah `let` modul,
    jadi melipatnya hanya mempercepat start.

  Satu request halaman sekitar 2,08 M (render plus `Http` sekitar
  90 k), jadi sisa penghematannya sekitar sepertiga request. Spec tidak
  menyebut pelipatan konstan; perilaku yang terlihat (keluaran, panic)
  tidak boleh berubah kecuali diputuskan.
- **Yang dianggap konstan (semua opsi):** literal, constructor dan
  record/array/tuple dari konstan, dan panggilan fungsi *murni* dengan
  argumen konstan. Fungsi murni: badannya, sampai ke yang dipanggilnya,
  hanya memanggil fungsi runtime dari daftar putih (string, angka,
  array dan `Bytes` milik sendiri) dan tidak memanggil closure yang
  tidak diketahui. IO, `Date.now`, `Crypto`, `Task`, `Shared` dan
  `Channel` tidak murni. Jalur `Html.css`, `Attr.*`, `Html.<elemen>` dan
  `Html.Css.sheet` tanpa closure sejak T260; `Html.toString` memanggil
  `out.flush` lewat closure, jadi tidak ikut tanpa aturan khusus.
- **Opsi:**
  - **(A) Dilipat saat build:** evaluator IR Hex di compiler menjalankan
    ekspresi konstan, dan hasilnya ditulis di data statis, bersama tabel
    T256. Panic saat build menjadi error compile yang menunjuk baris
    (`Hex("blue")`). Butuh versi Rust dari setiap fungsi runtime di
    daftar putih yang sama byte per byte dengan runtime (format float
    dan int, interpolasi, `replaceAll`, `Bytes`); perkiraan 1.500–2.500
    baris, dan setiap fungsi runtime baru harus ditulis dua kali.
  - **(B) Ditulis checker, seperti teks SQL `Query`:** checker mengenali
    `Html.css(literal)` dan `Html.Css.sheet` dari aturan literal, lalu
    menulis teksnya dalam Rust. Error compile mudah. Isinya menyalin
    `lengthText`, `colorText`, `number` dan teks ~25 enum ke Rust: dua
    implementasi yang harus sama, dijaga test yang membandingkan keduanya
    untuk setiap field. Pohon konstan tidak ikut. Perkiraan 600–900
    baris.
  - **(C) Dihitung sekali saat jalan:** pass IR (kedua backend) mengganti
    ekspresi konstan yang memanggil fungsi murni dengan nilai tersembunyi
    tingkat atas yang dihitung saat pertama kali dicapai (sekali per
    proses, aman antar thread lewat fungsi runtime `once`; immortal
    seperti `let` modul, T88). Keluarannya sama dengan sendirinya karena
    kodenya sama. Panic tetap panic saat jalan, di tempat dan saat yang
    sama dengan sekarang (pertama kali dicapai); tidak ada error compile.
    Berlaku juga untuk kode pengguna dan stdlib lain. Biayanya satu cek
    per pemakaian (beberapa instruksi). Perkiraan 400–700 baris plus
    test. (C) adalah separuh pertama (A): pengenalan konstan dan
    kemurniannya sama; (A) menambah evaluator.
  - **(D) Berhenti di keputusan ini:** doc `Html.css` dan
    `Html.Css.sheet` menyarankan `let` modul untuk nilai konstan;
    penghematan 34% itu sudah bisa didapat dengan tangan (mode `pageB`).
- **Pohon konstan (0,12 M):** menyimpan `toString` elemen konstan butuh
  aturan khusus `Html` di compiler: elemen konstan (bukan `html`, yang
  membawa doctype di akar) menjadi `Raw` dengan teksnya. Teksnya tidak
  tergantung induknya (escape `script`/`style` hanya untuk `Text` yang
  langsung di dalamnya), tetapi fungsi stdlib yang membaca pohon
  (`isBody` dan semacamnya) akan melihat `Raw`. Usulan: tidak sekarang;
  nilainya sekitar 6% render.
- **Usulan:** (C) untuk T261, tanpa aturan pohon. Ia menangkap hampir
  seluruh 0,58 M `Html.css` per baris dan pembangunan pohon konstan
  (bukan `toString`-nya), tanpa implementasi kedua yang bisa menyimpang
  dan tanpa mengubah perilaku panic. Error compile untuk panic konstan
  (usulan awal, butuh (A)) bisa menjadi tugas sesudahnya di atas
  pengenalan konstan dari (C). Kalau 34% dianggap tidak sebanding
  dengan 400–700 baris compiler: (D).
- **Test (untuk C):** keluaran sama dengan render saat jalan (program
  ukur dan snapshot `Html`); panic konstan tetap panic saat jalan dengan
  pesan dan status yang sama; ekspresi dengan nilai dinamis atau fungsi
  tidak murni tidak berubah (snapshot IR); dua task yang mencapai nilai
  yang sama bersamaan mendapat nilai yang sama.
- **Status:** diputuskan (C) oleh Damaera, 2026-12-01 ("(C) Sekali saat
  jalan"): pass IR mengganti panggilan fungsi murni dengan argumen
  konstan dengan nilai tersembunyi yang dihitung sekali per proses, aman
  antar thread dan immortal; panic tetap terjadi saat jalan. (A), error
  compile untuk panic konstan, bisa dibangun di atasnya nanti, memakai
  pengenalan konstan dan kemurnian yang sama. `memchr` sebagai
  dependency langsung runtime (T260) juga disetujui.
- **Dibuat di T261 (2026-12-02):**
  - Hanya `--release`, seperti inlining T200, bukan kedua backend seperti
    tertulis di (C): build debug dan snapshot IR-nya tidak berubah, dan
    keluarannya sama, jadi yang berbeda hanya kecepatan.
  - Pass `crates/hex-codegen/src/once.rs`, sebelum inlining; slot di
    runtime (`crates/hex-runtime/src/once.rs`, `hex_once_ready`, `_get`,
    `_put`). Nilai yang pertama kali dihitung di arena request disalin
    keluar dulu, lalu dibuat immortal; dua task yang mengisi slot yang
    sama bersamaan: yang pertama menang, nilai yang lain tetap sampai
    program selesai.
  - Yang disimpan hanya panggilan yang memberi objek dan membuat sesuatu
    (fungsinya mengalokasi atau memanggil); argumen konstan termasuk array
    literal konstan. Fungsi yang membaca nilai tingkat atas dianggap tidak
    murni, supaya nilai yang dihitung saat `init` belum selesai tidak
    tersimpan.
  - Akibat yang terlihat selain kecepatan: nilai yang disimpan tidak
    dilepas sampai program selesai, seperti `let` modul. Panggilan konstan
    yang memberi string besar (`String.repeat("x", 100000000)`) menahan
    memorinya.
  - Angka (`bench/micro/html2`, per render 50 baris): 1,99 M instruksi dan
    4.127 alokasi sesudah T260, 1,34 M dan 2.462 sesudah T261 (halaman
    yang ditulis tangan dengan `let` modul: 1,29 M). `Html.css` dengan
    record literal di fungsi render: 11 k menjadi 0,4 k, tanpa alokasi.
    `Html.Css.sheet` dari aturan yang dibuat dengan closure (`flatMap`)
    tidak ikut.
  - Dua batas yang tidak ada di (C): `main` dan fungsi lain yang dimulai
    runtime tidak diubah (jalan sekali, jadi menyimpan hanya biaya), dan
    nilai yang mencapai lebih dari 1.024 objek tidak disimpan: slotnya
    mencatat itu dan panggilannya dihitung setiap kali seperti dulu.
    Tanpa batas kedua, `make(20)` di sebuah test RC menjadi sejuta objek
    immortal dan `build(1000)` di `Arena.scope` disalin keluar arena.

## [2026-12-02] D300. `hex publish` di workspace: versi pengganti `{ workspace = true }` dan "sudah terbit" (T189, D110, D287 (g))
- **Konteks:** D110 hanya menulis "`hex publish` mengganti `{ workspace = true }`
  dengan versi member itu, dan menolak kalau member itu belum diterbitkan".
  Sekarang `registry::publish` menolak semua `{ workspace = true }` (D287
  (g)). Yang belum tertulis:
  - `{ workspace = true }` punya dua sumber (D139 e): **member** (dicari
    dari `[package].name`) dan **baris `[workspace.dependencies]`**.
  - Sebuah versi bisa ditulis `1.2.3` (persis) atau `1.2` (rentang
    `>=1.2.0 <2.0.0`, dan di `0.x` `>=0.1.0 <0.2.0`; `registry.rs`
    `requirement`).
  - "Sudah terbit" tidak punya definisi: di registry mana, dengan id apa,
    dan apakah isinya harus sama dengan member sekarang.
  - `publish` memakai satu `--registry <dir>`; member bisa terbit dengan
    `--name acme/contract`, padahal nama paketnya `contract`.
- **Pertanyaan dan opsi:**
  - (a) **Versi yang ditulis untuk member:** (a1) rentang `x.y` dari
    `[package].version` member (`0.4.2` menjadi `"0.4"`, `1.2.3` menjadi
    `"1.2"`), seperti yang ditulis `hex add`; (a2) persis `x.y.z`, seperti
    `workspace:*` di pnpm; (a3) `x.y.z` dengan flag `--exact` untuk memilih.
  - (b) **Baris `[workspace.dependencies]`:** teks versinya disalin apa
    adanya (satu sumber, di (a) tidak berlaku); baris `path` di sana tetap
    ditolak seperti dependency `path` (pesan yang sudah ada).
  - (c) **Definisi "sudah terbit":** (c1) registry `--registry` dari
    perintah itu punya `index.toml` untuk id member, dengan versi yang
    ditulis di `[package].version`-nya; tanpa membandingkan isi; id member
    adalah `[package].name`, jadi member yang diterbitkan dengan
    `--name` lain dianggap belum terbit (pesan menyebutnya); (c2) seperti
    c1, ditambah isi member sekarang harus sama dengan arsip di registry
    (checksum), jadi member yang berubah sejak terbit ditolak; (c3) member
    ikut diterbitkan otomatis.
  - (d) **Urutan:** pemakai menerbitkan anggota satu per satu, dasar lebih
    dulu; tidak ada `hex publish` untuk semua member sekaligus (di luar
    T189).
- **Usulan:** (a1); (b) seperti ditulis; (c1); (d) tidak ada publish massal.
  Pesan untuk member yang belum terbit:
  ```
  error: cannot publish `web`: dependency `contract` is `{ workspace = true }`, and the
         member `contract` 0.4.2 is not in the registry
   = help: publish it first: run `hex publish --registry <dir>` in `contract/`
  ```
  Arsip hasilnya berisi `hex.toml` dengan `contract = "0.4"` menggantikan
  `{ workspace = true }`, dan `index.toml` mencatat hal yang sama.
- **Status:** diputuskan: sesuai usulan (Damaera, 2026-12-02). Dibuat di T189.

## [2026-12-02] D301. `hex fetch`: lock, `--locked`, dan di mana ia jalan (T189, D110)
- **Konteks:** D110 memutuskan isinya (mengunduh semua yang dicatat
  `hex.lock`, tanpa membangun; resolusi dijalankan dan lock ditulis kalau
  tidak ada atau tidak cocok; `--locked` gagal kalau lock harus berubah).
  Yang belum tertulis:
  - **Di luar workspace:** satu paket punya satu `hex.lock` (D105).
  - **Dari folder anggota** workspace: lock-nya satu di root (D287 (d)).
  - **Apa yang "harus berubah" bagi `--locked`:** lock tidak ada; atau
    sidik jari `hex.toml` (`Lock::manifest`, gabungan teks semua
    `hex.toml` yang menyumbang kebutuhan) berbeda dari yang tercatat.
    Di keadaan kedua `hex build` memakai versi lock sebagai preferensi dan
    menulis lock baru, walau versi yang terpilih mungkin sama.
  - **Isi cetakan:** tidak disebut.
  - **Git (D111):** T190 belum ada, jadi hanya registry yang diunduh.
- **Pertanyaan dan opsi:**
  - (a) **`hex fetch` dari folder anggota:** (a1) sama dengan dari root:
    seluruh workspace, semua anggota (lock-nya satu, jadi "yang dicatat
    lock" adalah semuanya); (a2) hanya anggota itu.
  - (b) **Di luar workspace:** (b1) berlaku di paket itu, sama saja; folder
    tanpa `hex.toml` adalah error "no package here"; root workspace tanpa
    `[package]` boleh.
  - (c) **`--locked`:** (c1) gagal sebelum mengunduh atau menulis apa pun
    kalau lock tidak ada atau sidik jarinya tidak cocok, dengan pesan yang
    menyuruh menjalankan `hex fetch` tanpa `--locked` dan meng-commit lock;
    (c2) gagal hanya kalau versi yang terpilih berbeda dari lock (butuh
    registry, dan lock yang berubah hanya sidik jarinya diterima).
  - (d) **Yang diunduh:** (d1) setiap paket di `hex.lock`, termasuk yang
    sudah di cache, dengan registry ditanya lagi; (d2) hanya yang belum
    ada di cache atau yang di cache tidak cocok dengan checksum lock
    (cache tidak pernah ditulis ulang, jadi yang rusak tetap error yang
    biasa, dengan jalur yang harus dihapus).
  - (e) **Cetakan** (stdout, exit 0): satu baris per paket yang diunduh
    (`downloaded base 0.1.0`) lalu ringkasan `fetched 2 packages (1 was
    already in the cache)`; tanpa dependency versi: `nothing to fetch`;
    tidak ada `--quiet`.
  - (f) **Opsi lain:** tidak ada (`-p`, `--registry` dan sebagainya tidak
    dibuat).
- **Usulan:** (a1), (b1), (c1), (d2) (yang sudah di cache dan cocok dengan
  lock dilewati; yang rusak memberi error yang biasa), (e), (f).
- **Status:** diputuskan: sesuai usulan (Damaera, 2026-12-02). Dibuat di T189.

## [2026-12-02] D302. `hex cache clean`: letak cache, yang dihapus, dan cetakannya (T189, D110)
- **Konteks:** D110: "menghapus seluruh `~/.hex/cache` dan mencetak berapa
  yang dihapus; tidak ada pembersihan sebagian, dan `target/` tidak
  disentuh". Kode sudah punya `HEX_CACHE` (dipakai test dan
  `registry::cache_dir`, tidak tertulis di spec): kalau diset, itu cache;
  kalau tidak, `$HOME/.hex/cache`. Yang belum tertulis:
  - apakah `HEX_CACHE` tetap berlaku untuk `cache clean` (ya, kalau tidak
    test akan menghapus cache pengguna), dan apakah perlu penjaga, karena
    `HEX_CACHE=/` atau `=$HOME` lalu `hex cache clean` menghapus terlalu
    banyak;
  - apa "berapa": jumlah paket, ukuran, atau keduanya;
  - cache yang belum ada, dan subcommand `cache` tanpa `clean`.
- **Pertanyaan dan opsi:**
  - (a) **Penjaga:** (a1) menolak (error, exit 1) kalau jalurnya bukan
    absolut, `/`, atau `$HOME` itu sendiri; selain itu menghapus
    foldernya; (a2) tanpa penjaga; (a3) hanya menghapus isi yang bentuknya
    isi cache (`<id>/@<versi>`, `<id>/@<versi>.tar.gz`), dan membiarkan
    sisanya serta foldernya.
  - (b) **Cetakan:** satu baris di stdout: `removed 3 packages (1.2 MiB)
    from <jalur cache>`; satu paket sama dengan satu `@<versi>` yang
    diekstrak (arsipnya ikut dihitung dalam ukuran); cache yang tidak ada
    atau kosong: `the cache is empty (<jalur>)`, exit 0.
  - (c) **`hex cache` tanpa subcommand atau dengan yang tidak dikenal:**
    error pemakaian (exit 2) dengan usage `hex cache clean`.
  - (d) **Build yang sedang jalan:** tidak dijaga; folder yang hilang
    di tengah build membuat build itu gagal dan diulang.
  - (e) **Git:** `~/.hex/cache/git/` (T190) ikut terhapus karena seluruh
    folder; angkanya menjumlah paket registry dan repo git terpisah
    setelah T190 (belum sekarang).
- **Usulan:** (a1), (b), (c), (d), (e).
- **Status:** diputuskan: sesuai usulan (Damaera, 2026-12-02). Dibuat di T189.

## [2026-12-02] D303. Build tanpa jaringan dan paket yang belum terunduh: bentuk error (T189, D110)
- **Konteks:** D110 dan plan T189: "paket yang belum terunduh saat build
  tanpa jaringan memberi error yang menyarankan `hex fetch`. Tidak ada
  `--offline`." Yang ada sekarang (R15): lock yang cocok dengan
  `hex.toml` dan cache yang lengkap membuat build tidak menyentuh
  registry. Kalau cache kurang, `registry::solve` membaca registry, dan
  kalau jaringan mati yang muncul adalah pesan `curl` mentah (`cannot
  download 'https://.../index.toml'`) atau "registry has no package", tanpa
  petunjuk. Juga `registry::cached` (dipakai editor) menyuruh `hex build`
  untuk mengunduh.
- **Pertanyaan dan opsi:**
  - (a) **Kapan pesannya:** (a1) hanya kalau lock cocok dengan
    `hex.toml` (satu-satunya keadaan yang seharusnya tidak butuh
    jaringan) dan registry tidak bisa dibaca; yang lain tetap pesan
    sekarang, karena resolusi memang butuh registry; (a2) setiap kali
    registry tidak bisa dibaca dan ada paket dari lock yang belum di
    cache, apa pun keadaan lock-nya.
  - (b) **Isi:** nama dan versi semua paket lock yang belum ada di cache
    (bukan hanya yang pertama), pesan asli registry sebagai label, dan
    saran `hex fetch`.
  - (c) **Editor:** pesan `registry::cached` diganti dari "run `hex build`
    once to fetch it" menjadi "run `hex fetch`".
  - (d) **Registry berupa folder yang hilang** (`path`): kini
    "cannot find registry" dari `resolve_registry` sebelum lock dibaca.
    (d1) tetap, itu salah konfigurasi; (d2) diperlakukan sama dengan
    jaringan mati kalau lock cocok.
- **Usulan:** (a1), (b), (c), (d1). Bentuk pesannya:
  ```
  error: `base` 0.1.0 is not downloaded, and the registry cannot be reached
   --> hex.toml
    |
  3 | base = "0.1"
    |        ^^^^^ this version is in `hex.lock` but not in the cache
    = help: run `hex fetch` while the registry can be reached; a build needs no network afterwards
  ```
  Tidak ada `--offline`.
- **Status:** diputuskan: sesuai usulan (Damaera, 2026-12-02). Dibuat di T189.

## [2026-12-02] D304. Bentuk dokumentasi hex.sh: Learn, Language, Library, Play (LRN0, D288)
- **Konteks:** Damaera (2026-12-02): dokumentasi direncanakan matang:
  belajar (tutorial), playground (nanti, menunggu WASM) dan standard
  library. Dipilih hari itu: Learn adalah tour dan satu proyek terpandu;
  dokumentasi stdlib lengkap ditambah panduan per area; playground
  disiapkan sekarang, tombol Run menyusul WASM (D306). Sekarang situs
  punya `/docs` (beranda), tiga buku spec (`/overview`, `/reference`,
  `/stdlib`) dan referensi modul (`/std`); header: Docs, Language,
  Library, Design. Rencananya `docs/plan-learn.md`.
- **Pertanyaan dan opsi:**
  - (a) **Header:** (a1) Learn, Language, Library, Play; Design pindah ke
    footer; (a2) tetap Docs di header dan Learn di dalam `/docs`.
  - (b) **Alamat:** `/learn` (daftar tour), `/learn/:lesson`
    (`/learn/hello`), `/learn/project` dan `/learn/project/:step` untuk
    proyek; `/guides/:area` untuk panduan per area (`/guides/web`);
    `/play` untuk playground. `/docs` menjadi pusat yang menaut keempatnya.
    Opsi lain untuk panduan: `/std/guides/:area` (bertabrakan dengan
    `/std/:name` untuk modul bernama `Guides`) atau `/library/:area`.
  - (c) **Buku spec:** tetap seperti sekarang (`/overview`, `/reference`,
    `/stdlib`): spec tetap sumber kebenaran dan dibaca apa adanya;
    "Language" menuju `/reference`, dan `/overview` ditaut dari Learn
    sebagai ringkasan.
- **Usulan:** (a1), karena tiga jalan pembaca (belajar, mencari,
  mencoba) terlihat di setiap halaman; (b) dengan `/guides/:area`; (c).
- **Status:** diputuskan: sesuai usulan, (a1), (b) dengan `/guides/:area`,
  (c) (Damaera, 2026-12-02). Dibuat di LRN1, LRN3. **Diubah D313
  (2026-12-02):** tanpa Play di header dan tanpa alamat `/play`; header
  menjadi Learn, Language, Library, dan `/docs` menaut ketiganya.
  **Diubah lagi D352 (2026-12-13):** Play kembali ke header, dan `/play`
  adalah halaman program.

## [2026-12-02] D305. Pelajaran dan panduan sebagai Markdown yang contohnya dijalankan (LRN0, D288 (d1))
- **Konteks:** D288 (d1) menaruh prosa di `site/web/content/` sebagai
  Markdown. Contoh yang tidak di-build lama-lama salah (landing page
  memakai `samples/` yang di-build test, WEB11), dan tombol Run nanti
  (D306) butuh setiap contoh berupa program utuh.
- **Pertanyaan dan opsi:**
  - (a) **File:** `content/learn/NN-slug.md` (urutan dari nomor, judul dari
    `#`, alamat dari `slug`), `content/project/NN-slug.md`,
    `content/guides/slug.md`.
  - (b) **Contoh di tour dan panduan:** (b1) setiap pagar `hex` adalah
    program utuh (`pub let main`), di-build dan dijalankan test e2e baru
    (`learn_examples`), dan keluarannya harus sama dengan pagar `text`
    berikutnya kalau ada; `hex ignore` tidak dijalankan dan harus
    beralasan di kalimat sebelumnya; (b2) pecahan kode boleh, hanya
    di-parse.
  - (c) **Contoh di proyek:** kode proyek tersebar di beberapa langkah;
    pagar `hex file=src/notes.hex` menulis file itu, dan langkah terakhir
    berisi seluruh paket; test e2e merakit paket dari pagar, menjalankan
    `hex build` dan `hex test`-nya. Opsi lain: proyek adalah folder
    `examples/learn-notes/` dan pelajaran mengutipnya.
  - (d) **Tanda di halaman:** blok yang dicek diberi label kecil "Checked
    when the site is built".
  - (e) **Backend:** test memakai Cranelift; LLVM di cek akhir fase.
- **Usulan:** (a); (b1), karena satu aturan untuk semua dan siap untuk
  Run; (c) dengan folder `examples/learn-notes/` sebagai sumber dan pagar
  di pelajaran yang dibandingkan dengan filenya (seperti `samples/`),
  supaya proyek juga bisa dibuka dan di-build orang apa adanya; (d); (e).
- **Status:** diputuskan: sesuai usulan (Damaera, 2026-12-02). Dibuat di
  LRN1, LRN2, LRN9.

## [2026-12-02] D306. Playground menunggu WASM, contoh siap sekarang (LRN0; memutuskan D215)
- **Konteks:** D215 (terbuka sejak 2026-11-29) menimbang tanda saja,
  server ber-sandbox, WASM di browser, atau tautan keluar. Damaera
  (2026-12-02): playground menunggu WASM; sampai itu ada, contoh disiapkan
  dan diberi tanda. WASM ada di M8: T311 (`--target wasm32`, runtime
  minimal di browser); Cranelift tidak menghasilkan wasm (D101).
- **Pertanyaan dan opsi:**
  - (a) **Sekarang:** `/play` berisi penjelasan singkat dan tautan ke
    contoh yang sudah dicek, tanpa editor palsu; setiap contoh yang dicek
    diberi tanda (D305 (d)).
  - (b) **Nanti, dua bagian yang berbeda:** program Hex ke wasm (T311) dan
    compiler yang jalan di browser (parser, type checker dan codegen
    ke wasm32). Opsi saat waktunya: (b1) semuanya di browser; (b2)
    compile di server tanpa menjalankan apa pun, program wasm jalan di
    browser (sandbox-nya browser itu sendiri); (b3) server ber-sandbox
    (D215 (b)).
  - (c) **Modul yang tidak bisa di browser:** `Fs`, `Process`, `Net`,
    database; di playground diganti `Fs.withMemory` dan sejenisnya, atau
    contohnya ditandai "not in the playground".
- **Usulan:** (a) sekarang; (b) dan (c) diputuskan saat T311 dimulai,
  dengan (b2) sebagai titik awal pembahasan karena paling kecil dan
  tidak menjalankan kode orang di server; D215 ditutup dengan (a)
  sekarang dan (c)-nya (WASM) nanti.
- **Status:** diputuskan: sesuai usulan (Damaera, 2026-12-02): (a)
  sekarang (LRN4); (b) dan (c) saat T311 dimulai. D215 ikut diputuskan.
  **Diubah D313 (2026-12-02):** (a) dibatalkan, tidak ada halaman
  `/play` dan LRN4 batal; tanda pada contoh yang dicek (D305 (d)) tetap.
  **Diubah lagi D352 (2026-12-13):** playground ada, lewat `hex` di
  server, bukan WASM; `/play` adalah program yang dijalankan.

## [2026-12-02] D307. Dokumentasi stdlib lengkap dan panduan per area (LRN0, DOC20)
- **Konteks:** `doc.json` (2026-12-02): 63 modul `std`, hanya 2 dengan
  dokumen modul (`Option`, `Result`; DOC20); 1564 item, 92 tanpa dokumen
  (83 fungsi elemen `Html`, 9 di `Htmx`) dan 312 tanpa contoh. Damaera
  (2026-12-02): lengkap, ditambah panduan per area.
- **Pertanyaan dan opsi:**
  - (a) **Dokumen modul:** setiap modul punya `/*** */` (DOC20 pindah ke
    rencana ini): satu paragraf apa modul itu, kapan dipakai, dan satu
    contoh.
  - (b) **Item:** setiap item `pub` punya dokumen; setiap fungsi punya
    contoh yang dijalankan (D114), kecuali tipe dan constructor. Fungsi
    elemen `Html` (83): (b1) satu kalimat masing-masing ("`h1(attrs,
    children)` is the `h1` element") dan satu contoh bersama di dokumen
    modul; (b2) dibebaskan dari aturan.
  - (c) **Penjaga:** test yang membaca `doc.json` dan gagal untuk modul
    tanpa dokumen, item tanpa dokumen, atau fungsi tanpa contoh (selain
    yang dibebaskan dengan daftar di test itu), supaya modul baru tidak
    lolos tanpa dokumen.
  - (d) **Panduan per area:** web (`Http`, route bertipe, `Html`,
    `Html.Css`, `Htmx`), data (`Sql`, `Query`, `Sqlite`, `Postgres`,
    `Json`, `Toml`, `Markdown`), sistem (`Fs`, `Path`, `Process`, `Env`,
    `Flag`, `Time`, `Date`), konkurensi (`Task`, `Shared`, `Channel`),
    test (`Test`, `Bench`, `Fuzz`, `hex prof`), keamanan (`Crypto`, `Tls`,
    cookie bertanda tangan): satu halaman per area, dengan contoh yang
    dicek (D305) dan tautan ke modulnya.
  - (e) **Bentrok dengan sesi lain:** dokumen ada di file `lib/`, yang
    sering diubah sesi milestone. Dikerjakan per kelompok modul, hanya
    file yang sedang tidak diubah sesi lain, commit per kelompok.
- **Usulan:** (a); (b) dengan (b1); (c); (d); (e).
- **Status:** diputuskan: sesuai usulan, (a), (b1), (c), (d), (e)
  (Damaera, 2026-12-02). Dibuat di LRN12–LRN16.

## [2026-12-02] D310. Batas dan pembuangan entri cache compile yang tidak dipakai (T262, D291 (b), D69)
- **Konteks:** D291 (b) memutuskan "simpan juga entri lama yang tidak
  dipakai, dibatasi ukurannya", tetapi tidak menulis besar batasnya, siapa
  yang dibuang saat batas tercapai, dan apakah paket tunggal ikut. Ukuran
  sekarang (satu file per binary, hanya fungsi build terakhir): 0,6–3,5 MB
  (`site/web` 2,8 MB, `std-test` 3,2 MB). `Cache::load` membaca dan
  mengurai seluruh file di setiap build, jadi file yang membesar
  memperlambat setiap build, juga yang sudah kena cache semua.
- **Pertanyaan dan opsi:**
  - (a) **Siapa yang menyimpan entri lama:** (a1) hanya cache bersama
    workspace (`target/cache/workspace`, D291), yang memang dipakai
    bergantian oleh beberapa binary; paket tunggal tetap menyimpan yang
    dipakai build terakhir saja, jadi tidak ada yang berubah baginya
    (ukuran dan waktu muat sama); (a2) semua cache.
  - (b) **Batas:** (b1) 32 MiB per file (sekitar sepuluh anggota seukuran
    `site/web`); yang dipakai build ini selalu disimpan, walau melewati
    batas sendirian (batas hanya untuk yang tidak dipakai); (b2) 64 MiB;
    (b3) kelipatan dari yang dipakai (misalnya 4x), yang tumbuh bersama
    programnya tetapi tidak punya angka tetap untuk diuji.
  - (c) **Yang dibuang:** (c1) yang paling lama tidak dipakai (LRU),
    tanpa mengubah format file: file ditulis dengan urutan terbaru dulu
    (yang dipakai atau dikompilasi build ini, lalu sisanya dalam urutan
    lama), dan entri dari belakang dibuang sampai muat. Build yang semua
    fungsinya kena cache dan tanpa entri baru tidak menulis ulang (seperti
    sekarang), jadi urutan hanya diperbarui oleh build yang menulis;
    ini pendekatan LRU yang kasar tetapi tanpa biaya di build yang tidak
    mengubah apa-apa; (c2) LRU tepat: setiap entri membawa nomor build
    terakhir yang memakainya (format `HEXCACH2`), dan build yang hanya
    memakai ulang entri lama menulis ulang file; menambah satu penulisan
    beberapa MB ke setiap build; (c3) buang semua yang tidak dipakai bila
    batas lewat (kembali ke perilaku sekarang, dengan batas sebagai
    penjaga).
  - (d) **Format dan file lama:** (d1) format sama (`HEXCACH1`), urutan
    entri menjadi urutan terbaru dulu; file lama (urut kunci) tetap
    terbaca, hanya urutan awalnya sembarang; (d2) versi format baru, file
    lama dianggap kosong.
  - (e) **Test:** batas bisa diganti lewat parameter `Cache::save_limited`
    di crate (bukan lewat variabel lingkungan atau opsi pengguna);
    `Cache::save` memakai batas bawaan.
- **Usulan:** (a1), (b1), (c1), (d1), (e). Alasannya: paket tunggal tidak
  berubah sama sekali (syarat T262), batas 32 MiB menjaga waktu muat di
  bawah beberapa puluh milidetik, dan (c1) tidak menambah penulisan.
- **Status:** diputuskan: sesuai usulan, (a1), (b1) 32 MiB, (c1), (d1) dan (e) (Damaera, 2026-12-02). Dibuat di T262.

## [2026-12-02] D313. WASM untuk playground: apa yang dibutuhkan dan di mana dikerjakan
- **Konteks:** D306 memutuskan playground menunggu WASM, dan satu-satunya
  tempat WASM ada adalah T311 di draf M8, yang bersyarat pada D172 butir
  3 dan baru mulai sesudah M7. Damaera (2026-12-02): playground butuh
  WASM. T311 dirancang untuk web interaktif `Ui` (jembatan DOM, beda
  pohon); playground butuh lebih sedikit: program Hex yang jalan di
  browser dan mencetak ke `Console`. Yang diketahui:
  - Cranelift tidak menghasilkan wasm, LLVM 19 bisa (D101). Ukuran
    prototipe: 10,3 KB gzip untuk dua island dalam satu modul, dan
    `core::fmt` untuk float menambah sekitar 36 KB (D101).
  - Rancangan yang dibatalkan D133 (D106): `tail-call` wajib karena
    `musttail` adalah aturan bahasa, dan `hex-runtime` dipecah menjadi
    inti `no_std` yang dipakai server dan wasm. `hex-runtime` sekarang
    satu crate dengan `mio`, stack task lewat `mmap`, `ring`, `rustls`,
    `sonic-rs` dan mimalloc; tidak satu pun jalan di
    `wasm32-unknown-unknown`.
  - Task adalah green thread dengan stack sendiri (D43), dan wasm tidak
    punya pergantian stack. `Task`, `Channel` yang menunggu dan `Shared`
    tidak bisa jalan apa adanya (D105 dulu melarang `Task` di modul
    `@client`).
  - `hex` berisi LLVM statis (96 MB), jadi compiler dengan backend LLVM
    tidak wajar dijalankan di browser. Situs hex.sh statis
    (`Http.prerender`) dan belum di-host (D251).
  - **Parser dan type checker di wasm, diukur 2026-12-02** (ditanyakan
    Damaera untuk opsi (a2)). `hex-syntax` dan `hex-types` tanpa
    dependency, di-build untuk `wasm32-unknown-unknown` (rustc 1.99.1,
    LTO, satu codegen unit, `panic = "abort"`, tanpa `wasm-opt`) di
    salinan di luar repo, dengan satu fungsi `check` yang memanggil
    `hex_types::analyze` dan merender diagnostiknya:

    | Build | raw | gzip -9 | brotli 11 |
    | --- | --- | --- | --- |
    | parser + type checker, `-Oz` | 1.721.728 | 556.174 | 453.136 |
    | sama, ditambah `hex fmt`, `-Oz` | 1.780.113 | 577.029 | 468.959 |
    | sama, `-O3` | 2.598.334 | 794.537 | 604.821 |
    | teks stdlib saja (`lib/core` dan `lib/hex`) | 871.974 | 225.357 | 182.075 |

    - Teks stdlib tertanam di `hex-types` (`include_str!`), jadi sekitar
      separuh ukuran raw adalah sumber stdlib, bukan kode.
    - Dijalankan di Node 24 (macOS arm64): `examples/m1/hello.hex` 22 ms
      pada panggilan pertama, `shapes.hex` 7 ms, program kecil yang
      menyebut `Json`, `Html` dan `Date` 58 ms; memori 2,6 sampai
      9,6 MB. Pesan error-nya sama dengan `hex build`.
    - Satu perubahan diperlukan: `hex_syntax::parse` memulai thread
      berstack besar, yang tidak ada di wasm32 (panic "failed to start
      the parser thread"); di salinan itu ia memanggil `parse_here`
      langsung. Kedalaman bersarang yang aman di stack wasm belum
      diperiksa.
    - **Tidak termasuk,** dan belum ada untuk diukur: penurunan ke IR
      (`lower`, `rc`, `inline` ada di `hex-codegen`, satu crate dengan
      Cranelift dan LLVM), interpreter IR, dan fungsi runtime (string,
      array, `Map`, JSON) untuk wasm.
    - **Build itu belum menjalankan program:** `Console.log("a")` lolos
      cek tipe tetapi tidak mencetak apa-apa. Yang kurang untuk sampai
      ke sana, diperiksa hari itu juga: `cargo check -p hex-codegen
      --target wasm32-unknown-unknown` gagal, karena `hex-codegen`
      bergantung pada `hex-runtime` (untuk tata letak objek dan array,
      `unwind` dan `task`), dan `hex-runtime` membawa `ring` dan SQLite
      yang tidak di-build untuk target itu. IR-nya sendiri kecil
      (`ir.rs` 841 baris), tetapi program memanggil runtime lewat 363
      fungsi `hex_*`, yang harus ada untuk wasm atau ditulis ulang di
      interpreter.
- **Pertanyaan dan opsi:**
  - (a) **Bentuk.**
    - (a1) Compile di server, jalan di browser (D306 (b2)): `hex build
      --target wasm32` lewat LLVM dengan runtime wasm minimal. Satu
      semantik dengan binary native, dan backend-nya dipakai lagi oleh
      T311. Situs butuh satu layanan compile (dengan batas waktu dan
      ukuran), jadi tidak lagi statis seluruhnya; yang dijalankan server
      hanya compiler, bukan kode orang.
    - (a2) Semuanya di browser, tanpa backend wasm: parser, type checker
      dan penurunan ke IR Hex (kode Rust) di-compile ke wasm32, dan IR
      dijalankan sebuah interpreter di browser. Situs tetap statis.
      Harganya: mesin eksekusi kedua yang bisa berbeda dari binary
      native, fungsi runtime tetap harus ada untuk wasm, dan T311 tidak
      mendapat apa-apa darinya. Bagian depannya terukur (di atas):
      0,45 MB brotli; interpreter dan runtime belum ada.
    - (a3) Gabungan: type checker di browser untuk error saat mengetik
      dan `hex fmt` (0,47 MB brotli, tanpa server), dan Run lewat (a1).
      Bisa ditambahkan di atas (a1) kapan saja.
  - (b) **Cakupan playground pertama.**
    - (b1) Bahasa inti dan stdlib murni (`lib/core` tanpa `Task`,
      `Shared` dan `Channel`), dengan `Console` ke halaman dan `panic`
      sebagai pesan. `Task`, `Http`, `Fs`, `Sql` dan sejenisnya ditandai
      "not in the playground" (D306 (c)).
    - (b2) Juga `Task` dan `Channel`, lewat scheduler satu thread. Butuh
      pergantian stack di wasm (Asyncify atau proposal stack-switching);
      pekerjaan besar yang berdiri sendiri.
  - (c) **Letak.**
    - (c1) Rencana terpisah di luar milestone (`docs/plan-wasm.md`,
      awalan tugas sendiri), sesudah M7 dan sebelum M8. Ia menyentuh
      `hex-codegen` dan `hex-runtime`, jadi tidak sejajar dengan tugas
      milestone di sana. T311 di M8 lalu memakai backend-nya.
    - (c2) Fase di M7, yang sudah memuat enam bagian (D311, D312).
    - (c3) Tetap di M8, tetapi dimajukan ke depan M8 dan tidak lagi
      bersyarat pada D172 butir 3.
- **Usulan:** (a1), (b1), (c1). (a1) karena playground harus menjalankan
  Hex yang sama dengan yang di-install orang, dan backend-nya tidak
  terbuang; (b1) karena pergantian stack adalah proyek sendiri dan
  pelajaran awal tidak membutuhkannya; (c1) karena playground terbit
  bersama rilis publik (D251) dan M7 jatuh sebelum v0.1 (D311), jadi
  wasm perlu selesai sebelum rilis tanpa membesarkan M7 atau menunggu
  M8.
- **Keputusan (Damaera, 2026-12-02):** tidak ada playground dulu.
  Sesudah melihat angka di atas dan bahwa kedua bentuk masih butuh mesin
  eksekusi yang belum ada, (a), (b) dan (c) tidak dijawab: tidak ada
  pekerjaan WASM untuk playground, di M7 maupun sebagai rencana sendiri.
  Run tetap seperti D306 (b): paling cepat sesudah T311 di M8.
  Pengukuran di atas disimpan untuk saat pertanyaan ini dibuka lagi.
  Halaman `/play` dan tautan Play di header (LRN3, LRN4, D304 dan
  D306 (a)) ditanyakan terpisah, dan dijawab hari itu juga: ikut
  dibuang. LRN4 batal, LRN3 membuat header tanpa Play, dan D304 serta
  D306 (a) diubah menurut itu (`docs/plan-learn.md`). Belum ada kode
  untuk keduanya, jadi tidak ada yang dihapus dari `site/web`.
- **Status:** diputuskan (Damaera, 2026-12-02): ditunda, tanpa tugas.
  **Dibuka lagi D352 (2026-12-13):** playground ada, dan contoh di setiap
  halaman bisa dijalankan pembaca. Bentuk mesin tetap ditanya di sana.

## [2026-12-02] D314. Menerbitkan dukungan editor: ekstensi VS Code, sintaks dan `hex lsp`
- **Konteks:** Damaera (2026-12-02): tambah penerbitan `hex lsp`,
  sintaks bahasa dan ekstensi VS Code. Tidak ada rencana yang
  memuatnya. Yang ada sekarang:
  - **`hex lsp`** adalah bagian binary `hex` (crate `hex-lsp`, D53,
    T114–T115): diagnostik, hover, definisi, definisi tipe, referensi,
    simbol, format, completion, signature help, rename, code action dan
    inlay hint. Tidak ada yang diterbitkan terpisah; "menerbitkan LSP"
    berarti `hex` bisa di-install, lalu editor diberi tahu cara
    memanggilnya.
  - **`editors/vscode/`:** ekstensi versi 0.0.1 dengan grammar TextMate
    (`syntaxes/hex.tmLanguage.json`, 121 baris), konfigurasi bahasa, dan
    klien LSP (`src/extension.ts`, 63 baris) yang mencari
    `target/debug/hex` di repo lalu `hex` di `PATH`. Dipasang dengan
    symlink ke `~/.cursor/extensions`; README-nya berbahasa Indonesia
    dan hanya menyebut pewarnaan. Tidak dikemas (`.vsix`), tidak
    diterbitkan, tidak punya test, dan publisher `hex` di
    `package.json` belum tentu tersedia di marketplace.
  - **Hex belum dirilis:** `/install` meminta checkout repo dan
    `scripts/install.sh`; tidak ada binary untuk diunduh (D251: situs
    terbit bersama rilis publik). Ekstensi yang diterbitkan sebelum itu
    hanya memberi pewarnaan bagi orang yang belum punya `hex`.
  - **Grammar harus ikut bahasa:** M7 menambah sintaks (`derive`, T406)
    dan mengubah LSP (T411), jadi grammar disentuh lagi di sana.
  - Cursor, VSCodium dan Windsurf memasang dari Open VSX, bukan dari
    Marketplace VS Code. Zed, Neovim dan Helix memakai grammar
    tree-sitter, bukan TextMate. Pewarnaan di GitHub lewat Linguist,
    yang mensyaratkan bahasa sudah dipakai di banyak repo.
- **Pertanyaan dan opsi:**
  - (a) **Letak.** (a1) Rencana kecil terpisah (`docs/plan-editor.md`,
    awalan tugas sendiri), seperti `docs/plan-web.md`: hanya menyentuh
    `editors/`, jadi boleh sejajar dengan milestone; (a2) fase di M7;
    (a3) bagian dari rencana rilis publik, yang belum ada (binary untuk
    diunduh, host situs, ekstensi).
  - (b) **Editor mana.** (b1) Marketplace VS Code; (b2) Open VSX;
    (b3) grammar tree-sitter dengan konfigurasi untuk Zed, Neovim dan
    Helix; (b4) Linguist untuk GitHub (belum bisa dipenuhi syaratnya).
  - (c) **Kapan terbit.** (c1) Disiapkan sekarang (dikemas, diuji,
    README berbahasa Inggris, `.vsix` dari repo), diterbitkan bersama
    rilis publik (D251), saat `hex` bisa di-install; (c2) diterbitkan
    begitu siap, dengan pewarnaan saja bagi yang belum punya `hex`.
- **Usulan:** (a1); (b1) dan (b2), dengan (b3) sebagai tugas
  sesudahnya dan (b4) ditunda; (c1). Menerbitkan ke marketplace butuh
  akun dan token penerbit milik Damaera; tugasnya menyiapkan paket dan
  langkahnya, bukan menerbitkan sendiri.
- **Keputusan (Damaera, 2026-12-02):** ketiganya berbeda dari usulan.
  - (a2): fase di M7 (`docs/plan-m7.md`, F7b).
  - (b) semuanya: Marketplace VS Code, Open VSX, tree-sitter dengan Zed,
    Neovim dan Helix, dan Linguist. Syarat Linguist belum terpenuhi,
    jadi tugasnya menyiapkan dan mencatat syaratnya, lalu mengajukan
    saat terpenuhi.
  - (c2): diterbitkan begitu siap, tidak menunggu rilis publik. Sampai
    `hex` bisa di-install, ekstensi memberi pewarnaan, dan LSP hanya
    bagi yang mem-build `hex` dari repo; README dan pesan ekstensi
    mengatakannya.
  - Yang tidak berubah: `hex lsp` tetap bagian `hex`, dan binary `hex`
    untuk diunduh adalah urusan rilis publik, yang belum punya rencana
    dan bukan bagian keputusan ini.
- **Yang harus diubah:** `docs/plan-m7.md` (fase F7b, T437–T442) dan
  `docs/roadmap.md` (M7).
- **Status:** diputuskan (Damaera, 2026-12-02); dibuat di F7b M7

## [2026-12-02] D315. Rilis publik: kapan, dari mana, lewat apa
- **Konteks:** Damaera (2026-12-02) meminta draf rencana rilis publik,
  sesudah D314 menunjukkan bahwa ekstensi editor baru berguna penuh
  kalau `hex` bisa di-install. Roadmap menyebut "rilis publik pertama"
  di M2, tetapi belum pernah ada rilis, dan tidak ada rencananya. Yang
  ada sekarang (diperiksa hari itu):
  - **Install:** hanya `scripts/install.sh` dari checkout: `cargo build
    --release`, lalu `hex` dan `libhex_runtime.a` ke `~/.hex/bin`.
    Butuh Rust dan LLVM 19 di mesin pemakai.
  - **Binary:** `hex` 118,7 MB (96,9 MB di-strip), runtime 75,0 MB
    (32 MB di-strip menurut `docs/plan-m8.md`); ketiganya dengan `lib/`
    sekitar 41 MB gzip untuk satu target. `hex` hasil build di mesin ini
    menaut dinamis ke `/opt/homebrew/opt/zstd/lib/libzstd.1.dylib`, jadi
    tidak jalan di Mac tanpa Homebrew; build Linux belum pernah
    diperiksa untuk hal yang sama.
  - **Yang dibutuhkan pemakai:** `cc` untuk menaut program (D88), `zig`
    untuk `--target`, dan runtime target lain di `runtimes/<target>/`
    di samping `hex` (`scripts/runtimes.sh`). Paket dengan kode native
    butuh Rust kalau tidak membawa binary jadi (D89).
  - **Versi:** `hex --version` hanya menulis `hex 0.0.1`; commit ada di
    file `VERSION` buatan skrip install.
  - **Repo:** tanpa remote git, tanpa CI, tanpa file `LICENSE`
    (`Cargo.toml` menulis `MIT OR Apache-2.0`).
  - **Situs:** `site/web/dist/` siap, belum di-host; terbit bersama
    rilis publik di `hex.sh` (D251). Belum diketahui apakah domain itu
    sudah dimiliki, dan overview masih bertanya soal nama ("Name: Hex,
    at hex.sh ... Keep both, or adjust?": bentrok dengan hex.pm milik
    Elixir, dan `.hex` dipakai berkas Intel HEX).
  - **Registry paket:** format statis (D72) dan `hex publish` ke
    registry lokal; registry bawaan di hex.sh belum ada. Dependency dari
    git ada di T190.
  - **Platform:** macOS dan Linux, arm64 dan x86-64; Windows ditunda
    (D113).
- **Pertanyaan dan opsi:**
  - (a) **Kapan.** (a1) Pratinjau dulu: begitu saluran rilis siap,
    binary pratinjau (`0.1.0-pre.N`, tanpa janji stabil) terbit dari
    `main`, lalu v0.1 sesudah M7 (D311 (c)); (a2) hanya v0.1, sesudah
    M7.
  - (b) **Sumber dan tempat binary.** (b1) Repo dibuka di GitHub dengan
    lisensi di `Cargo.toml`; binary dibangun CI di sana dan disimpan di
    GitHub Releases; (b2) repo tetap tertutup; binary dibangun dari
    mesin ini dan Docker (D47) dengan satu skrip, dan disimpan di host
    statis yang sama dengan situs.
  - (c) **Saluran install.** (c1) skrip `curl -fsSL
    https://hex.sh/install.sh | sh` yang mengunduh arsip untuk platform
    pemakai ke `~/.hex`; (c2) Homebrew tap; (c3) `hex upgrade`, yang
    mengganti `hex` dengan versi terbaru; (c4) paket `.deb` dan `.rpm`.
  - (d) **Registry paket saat rilis pertama.** (d1) Belum: paket pihak
    ketiga lewat git dan `path` (D111, D139); registry publik di hex.sh
    menjadi rencana sendiri (akun, kepemilikan nama, penghapusan);
    (d2) registry statis di hex.sh yang hanya diisi dari repo ini;
    (d3) registry publik yang menerima `hex publish` dari siapa pun.
- **Usulan:** (a1), karena D314 menerbitkan ekstensi begitu siap dan
  pratinjau membuat LSP-nya berguna tanpa menunggu M7; (b1), karena CI
  di sana memberi keempat platform tanpa mesin sendiri dan lisensinya
  sudah terbuka; (c1) dan (c3), dengan (c2) sesudah v0.1 dan (c4)
  tidak; (d1).
- **Keputusan (Damaera, 2026-12-02):**
  - (a) **(a2), berbeda dari usulan:** hanya v0.1, sesudah M7. Tidak ada
    binary pratinjau; sampai v0.1, ekstensi yang terbit (D314) memberi
    pewarnaan, dan LSP-nya hanya untuk yang mem-build `hex` dari sumber.
    Latihan rilis memakai rilis draf, yang tidak terlihat orang lain.
  - (b) **(b1):** repo dibuka di GitHub dengan `MIT OR Apache-2.0`;
    binary keempat platform dibangun CI di sana dan disimpan di GitHub
    Releases. Membuat repo, mendorong isinya dan membukanya dilakukan
    Damaera.
  - (c) **(c1), (c2) dan (c3); (c2) berbeda dari usulan:** skrip
    install, Homebrew tap dan `hex upgrade` masuk rilis pertama. (c4)
    tidak.
  - (d) **(d2), berbeda dari usulan:** registry statis di hex.sh yang
    hanya diisi dari repo ini; orang lain belum bisa menerbitkan ke
    sana. Registry publik dengan akun tetap di luar rilis pertama.
  - **Belum dijawab,** dan ditulis sebagai keputusan sendiri saat
    tugasnya (REL0 di `docs/plan-release.md`): nama dan domain; pemilik
    repo di GitHub dan kapan repo dibuka; apakah `docs/` (rencana dan
    keputusan) ikut terbuka apa adanya; vendor host situs (DOC15);
    tanda tangan dan notarisasi macOS; dasar libc untuk `hex` di Linux;
    runtime target lain di dalam arsip atau diunduh; paket mana yang
    masuk registry.
- **Status:** diputuskan (Damaera, 2026-12-02); rencananya
  `docs/plan-release.md` (draf, belum disetujui)

## [2026-12-04] D328. `Ui` yang digerakkan server di desktop dan mobile
- **Diubah D389 (2026-12-25):** `Ui` menjadi paket; M8 tidak ada.
- **Konteks:** `Htmx.Component` (D149, T232, selesai 2026-12-01) sudah
  UI yang digerakkan server untuk web: `update` jalan di server, `model`
  ikut di halaman bertanda tangan, tiap `msg` satu request, server tidak
  menyimpan apa pun, dan state lokal pengunjung dipegang `Var`. M8 (D172)
  merencanakan `Ui` yang jalan di client (`App` dengan `Cmd`), dan D172
  butir 5 memutuskan (b): kedua bentuk dibiarkan berbeda. Damaera
  menanyakan UI yang digerakkan server lintas-platform (2026-12-04).
- **Bentuknya:** komponen berbentuk seperti `Htmx.Component` yang
  `view`-nya mengembalikan pohon `Ui`. Web menerima HTML seperti
  sekarang. Desktop dan mobile memakai klien tipis: renderer M8 ditambah
  protokol, tanpa kode app di dalamnya. Tiap event menjadi satu request
  berisi `model` bertanda tangan dan `msg`; jawabannya `model` baru dan
  patch pohon. Mode lokal (`App`, untuk app yang harus jalan tanpa
  jaringan) tetap ada, dan keduanya memakai pohon dan renderer yang
  sama. Ini sejalan dengan D172 butir 5 (b), bukan membukanya lagi.
- **Yang didapat:**
  - Compiler dan runtime tidak perlu di-port ke iOS dan Android (T319):
    kliennya hanya renderer, yang ditulis di Rust dan di-cross-compile.
    Tidak ada kode Hex di perangkat, jadi juga tidak ada scheduler Hex
    yang berebut thread utama di sana.
  - Web interaktif tanpa wasm (D172 butir 3), dengan cara yang sudah
    jalan.
  - `update` boleh memanggil database langsung, seperti D149.
  - Perubahan UI tidak butuh rilis ulang ke app store.
- **Kenapa desain `Ui` sudah dekat:** handler adalah nilai pesan, bukan
  closure, jadi pohon bisa dikirim; state lokal (hover, `pressed`,
  transisi, posisi scroll, teks yang sedang diketik) sudah dipegang
  renderer, jadi umpan balik visual tidak butuh round trip; dan beda
  pohon (T305) langsung menjadi patch.
- **Harganya:**
  - Latensi di tiap interaksi yang tidak bisa ditangani renderer
    sendiri. Perlu padanan `Var` untuk state lokal seperti buka-tutup.
  - Tidak jalan tanpa jaringan.
  - Versi protokol: app lama yang masih terpasang menerima pohon dari
    server baru, termasuk primitif yang belum dikenalnya. Butuh
    negosiasi versi sejak awal.
  - Gestur, seret dan editor tidak cocok.
  - Daftar panjang butuh protokol halaman (muat lagi saat ujung
    tercapai).
- **Pertanyaan dan opsi:**
  - **1. Dibuat atau tidak.**
    - (a) Ya, sebagai mode kedua di samping `App` lokal.
    - (b) Ya, dan mobile hanya lewat klien tipis: T319 tidak dikerjakan.
    - (c) Tidak; yang digerakkan server hanya web lewat
      `Htmx.Component`.
  - **2. Kapan.**
    - (a) Di dalam M8.
    - (b) Milestone sendiri sesudah renderer desktop jadi; M8 hanya
      menjaga pintunya (syarat di bawah).
  - **3. State.**
    - (a) Tanpa state di server, cara D149.
    - (b) Koneksi tetap dengan state per pengunjung, cara LiveView.
      D101 menolaknya untuk web.
  - **4. Klien.**
    - (a) Cangkang per app.
    - (b) Satu klien umum yang membuka app apa saja lewat URL. Itu pada
      dasarnya browser, dan berisiko ditolak app store.
- **Syarat yang menjaga pintunya di M8** (murah; sudah masuk ke
  `docs/plan-m8.md` sebagai usulan):
  - pohon `Ui` dan patch-nya bisa diserialkan, dengan nomor versi di
    formatnya (T303, T305);
  - crate renderer tidak bergantung pada scheduler Hex (F4);
  - keputusan mobile (D175, T318) menimbang klien tipis sebagai
    pengganti T319.
- **Usulan:** 1(a), dengan (b) ditimbang di D175; 2(b); 3(a); 4(a).
  Urutannya: web (sudah ada), desktop sesudah renderernya jadi, lalu
  mobile lewat klien tipis.
- **Status:** terbuka (2026-12-04).

## [2026-12-04] D332. Alokasi yang lebih besar dari memori mesin (sisa B6)
- **Konteks:** D214 (A): ukuran yang bisa dihitung tetapi tidak bisa
  dialokasikan mengakhiri program dengan `panic: out of memory` (status
  101). Tetapi mimalloc meminta blok raksasa dengan `MAP_NORESERVE` di
  sistem yang overcommit (macOS, dan Linux dengan `overcommit_memory` 0
  atau 1, bawaannya), jadi permintaan 100 TB diberi. Halamannya baru
  dibuat saat ditulis, dan `"a"->String.padStart(100000000000000, "x")`,
  `"abcdefgh"->String.repeat(1000000000000)` (8 TB) dan
  `Array.make(10000000000000, 0)` menulis sampai sistem membunuh
  prosesnya (diukur di macOS: RSS naik terus, ruang virtual 98 TB).
  Spec dan D214 tidak menyebut batas selain ruang alamat.
- **Opsi:**
  - (a) Satu alokasi yang ukurannya bisa datang dari angka program
    (buffer array dan `bytes`, string yang diberi ukuran sebelum ditulis,
    blok besar arena) dan lebih besar dari memori fisik
    (`sysconf(_SC_PHYS_PAGES)` kali ukuran halaman, dibaca sekali) adalah
    `out of memory`. Di bawah 1 GiB hanya satu perbandingan dengan
    konstanta; objek biasa tidak dicek.
  - (b) Seperti (a), dengan memori fisik ditambah swap, seperti heuristik
    overcommit Linux. Swap di macOS tumbuh sendiri, jadi angkanya tidak
    tetap.
  - (c) Tidak ada batas; sistem yang memutuskan (seperti sekarang).
- **Usulan:** (a). Satu nilai yang lebih besar dari seluruh memori mesin
  tidak pernah bisa dipakai; batasnya mudah dijelaskan dan sama di kedua
  sistem. Alokasi kecil-kecil yang bersama-sama melebihi memori tetap
  urusan sistem, seperti di Go.
- **Catatan:** `Array.make(Int.maxValue, ())` tidak tersentuh: elemen
  `unit` tidak butuh memori, jadi `make` menjalankan `push` 2^63 kali.
  Itu butuh batas panjang array (JS: 2^32 − 1), keputusan sendiri yang
  belum dibuat (catatan B6 di `docs/plan-m6.md`).
- **Status:** menunggu konfirmasi (2026-12-04); (a) sudah dibuat di R23.

## [2026-12-11] D340. `Formal` sesudah pemakai nyata pertama (F7 `docs/plan-formal.md`; D267)

Nomor: D337 yang terakhir di file ini, D338 sudah dipakai cabang T416.
Konteks: cek "Kapan selesai" dan contoh-mail dipindah ke `Formal` di
salinan (2026-12-11; angka dan temuan bernomor di `docs/plan-formal.md`,
bagian "Cek "Kapan selesai" dan contoh-mail"). Hitungan, aturan, saksi,
matriks 21 bug dan uji mutasi (116 dari 137, sama per mutan) sama
dengan pemeriksa tulisan tangan; yang di bawah adalah yang kurang.

- **(a) Perubahan produk nyata untuk "Kapan selesai" (FV31).** (A) Di
  contoh `order`, diulang dari uji FV18 ("a paid order may be cancelled
  until it ships, money back"), di-commit dengan file perubahannya. (B)
  Di contoh-mail, sesudah ia pindah ke `Formal`, oleh sesi di repo itu.
  (C) Keduanya. Usul: (A) sekarang, (B) kalau contoh-mail pindah:
  repo itu sedang dipakai sesi lain, dan (A) cukup untuk butirnya.
- **(b) Keluaran run yang hijau (FV33).** Matriks bug mencetak 1.127
  baris di `hex test` yang lolos. (A) Runner menahan keluaran tiap test
  dan mencetaknya hanya kalau test itu gagal, kecuali baris ringkasan
  `Formal` (yang sudah dibayangkan D267 (p), dan sesuai bantuan `hex
  test`: "Only failures are printed"); berlaku untuk semua test. (B)
  Hanya `Formal`: masalah dicetak oleh fungsi `verify...` dan saat test
  gagal; `Formal.verify` di dalam `test...` mencetak ringkasannya saja.
  (C) Tetap. Usul: (A); `-v` tetap mencetak semuanya.
- **(c) Laporan yang diharapkan bermasalah (FV35).** (A) `~expect` di
  `Formal.verify`: `[(aturan, panjang jejak terpendek)]`; laporannya
  hijau kalau tepat aturan itu yang patah dengan panjang itu, dan
  halaman serta JSON menulis "broken after 3 steps, as expected". Jadi
  matriks bug adalah 21 fungsi `verify...` (atau satu per bug lewat
  `Test.run`). (B) Tetap di `test...` dengan `Formal.problems`, dan
  skill menunjukkan polanya; matriks tidak ada di halaman. Usul: (A):
  satu argumen, dan tabel bug yang sekarang ditulis tangan di README
  contoh-mail lahir dari halaman.
- **(d) Aksi yang tidak pernah diterima (FV36; mengubah D267 (m)).**
  Hari ini peringatan, tidak menggagalkan. contoh-mail tetap menulis 40
  saksi `never_*` (dengan `covered` dan `name`, sekitar 90 baris) supaya
  gagal, dan peringatannya muncul untuk tiga aksi yang memang hanya ada
  saat bug dipasang. (A) `~neverAccepted=["PreviewAsInvitee", ...]`:
  konstruktor yang boleh tidak pernah diterima; yang lain dan tidak
  pernah diterima menjadi masalah (jenis baru, atau `ReachMove` dengan
  nama konstruktornya). (B) Seperti (A), tetapi tetap peringatan, hanya
  yang disebut tidak diperingatkan. (C) Tetap. Usul: (A); run dengan
  `~maxDepth` kecil tetap bisa memberi daftar itu.
- **(e) Kolom tampilan (FV37; mengubah D267 (z)).** Konstruktor tanpa
  muatan di dalam muatan aksi bisa aksi (`Checkout` di
  `Browser OnOrder Checkout`) atau id (`Mb0` di `BounceSpike Mb0`);
  dari teks `Show` keduanya sama. (A) `~column: 'a => string` di
  `Formal.verify`: nama kolom sebuah aksi; tanpa itu seperti sekarang.
  (B) Konstruktor tanpa muatan di dalam muatan tidak dihitung, kecuali
  yang terakhir dan satu-satunya di posisinya (aturan teks, lebih
  rapuh). (C) Tetap. Usul: (A).
- **(f) Aturan atas langkah yang diterima.** `~moves` dan `~reachMove`
  menerima `result`; contoh-mail membungkus 17 aturan dan 60 saksi
  dengan satu fungsi 10 baris, contoh `order` dan `jsonstore` menulis
  `| Error(_) => true` di tiga aturan. (A) Tanpa nama baru: pola itu
  ditulis di skill (FV40). (B) `Formal.accepted(rules)` dan
  `Formal.acceptedWitness(rules)` (dua nama baru di daftar D267 (b)).
  Usul: (A).
- **(g) Meneruskan `option` ke argumen `=?` (bahasa).** `~maxDepth?`
  adalah error parse, jadi kode yang memilih batas saat jalan menulis
  `~maxDepth=1000000` dan memanggil `Formal.verify` dua kali untuk
  `~symmetry` ada atau tidak. ReScript punya `~maxDepth=?depth`. (A)
  Calon fitur bahasa, dicatat untuk milestone berikut, bukan F7. (B)
  Sekarang. (C) Tidak. Usul: (A).
- **(h) Run setiap keadaan pada model yang besar.** Model contoh-mail
  yang diperluas tidak muat: tulisan tangan berhenti di 3 juta keadaan
  (13 langkah, 2,0 GB), `Formal` dengan `~symmetry` di 3 juta kelas (18
  langkah, 4,3 GB, 1,45 KB per kelas). Syarat penundaan sidik jari (FV16)
  terpenuhi secara harfiah, tetapi run itu tidak dipakai pemilik model
  sejak 2026-12-03, dan pemeriksaan hariannya 10 sampai 12 langkah. (A)
  Tetap ditunda sampai ada aturan produk yang butuh run setiap keadaan;
  angkanya dicatat. (B) Mulai sekarang: memori per kelas `~symmetry`
  dulu (kunci dan keadaan disimpan berdua), lalu sidik jari. Usul: (A).
- **Keputusan (Damaera, 2026-12-11):** semua sesuai usulan: (a) (A);
  (b) (A); (c) (A); (d) (A); (e) (A); (f) (A); (g) (A); (h) (A).
- **Status:** diputuskan (Damaera, 2026-12-11). Dibangun di F7
  `docs/plan-formal.md` (FV31, FV33, FV35–FV37, FV40); (g) dicatat
  untuk milestone berikutnya; (h) tetap ditunda.

## [2026-12-11] D342. Model desain Hex yang diperiksa `Formal` (`docs/plan-model.md`)
- **Konteks:** Damaera (2026-12-11): Hex perlu formal verification, dan
  yang diperiksa adalah desainnya, dengan `Formal` dan `hex` yang sudah
  terpasang. Sketsa `sketch/shared-lock/` (belum di-commit) memodelkan
  kunci sel `Shared` (D321) dan menemukan wakeup yang hilang saat waiter
  yang dibangunkan dengan `FREED` dibatalkan bersamaan (angka dan jejak di
  `docs/plan-model.md`, "Titik awal"). Spec dan `docs/plan-formal.md` tidak
  menyebut model desain Hex sendiri; `docs/plan-formal.md` hanya untuk
  aturan produk program Hex. Daftar model dan tugasnya ada di
  `docs/plan-model.md` (draf); yang di bawah adalah yang perlu diputuskan.
- **(a) Letak model.**
  - (1) `models/<nama>/` di akar repo, satu paket Hex per model,
    seperti `examples/formal/`.
  - (2) Di samping kodenya: `crates/hex-runtime/models/<nama>/`. Model
    komponen (D149) dan migration tidak masuk runtime, jadi letaknya
    terbelah.
  - (3) `docs/models/`, sebagai dokumen.
  - **Usulan:** (1): satu tempat untuk semua desain, dan gerbangnya satu.
- **(b) Gerbang.**
  - (1) Test e2e `crates/hex-cli/tests/models.rs` menjalankan `hex test`
    di setiap model dengan `hex` hasil build, bagian `cargo test`, seperti
    `formal.rs` untuk `examples/formal/`. Sketsa: 2 detik untuk tiga run.
  - (2) Skrip sendiri (seperti `bench/check.sh`), dijalankan di akhir fase.
  - **Usulan:** (1). Model yang ternyata lambat diberi `~maxDepth` di
    gerbang dan run penuhnya di skrip, dengan persetujuan (aturan keras 2
    skill `hex-formal`).
- **(c) Menjaga model tetap sama dengan kode.**
  - (1) Kepala file runtime yang dimodelkan menyebut modelnya, dan aturan
    kerja: tugas yang mengubah fungsi yang dimodelkan mengubah modelnya
    dulu.
  - (2) (1), ditambah test yang gagal kalau file yang dimodelkan berubah
    sesudah commit terakhir modelnya. Gagal juga untuk perubahan yang
    tidak menyentuh desainnya.
  - **Usulan:** (1).
- **(d) Bug yang ditemukan model.**
  - (1) Menjadi tugas di `docs/plan-model.md`, di fase modelnya, dengan
    jejaknya. Model "seperti ditulis" tetap ada dengan `~expect` (D340
    (c), FV35; sebelum FV35 ada, lewat `Formal.problems` di fungsi
    `test...`) sampai perbaikannya masuk, lalu dibuang.
  - (2) Menjadi butir R di rencana milestone yang sedang berjalan.
    `docs/plan-m7.md` tidak punya bagian "Perbaikan di luar fase".
  - **Usulan:** (1).
- **(e) Awalan tugas.** `MD` (model desain); `FV`, `DOC`, `LRN`, `WEB`, `R`
  dan `B` sudah dipakai.
- **(f) Urutan, dan replikasi.** T432–T434 (`docs/plan-m7.md` F7, D334)
  belum dimulai.
  - (1) F1 (kunci `Shared` dan perbaikannya), lalu F2 (model replikasi)
    sebelum T432, lalu F3; T432 menunggu MD4.
  - (2) F2 tidak menahan T432; modelnya ditulis bersamaan.
  - **Usulan:** (1): mengubah desain replikasi sebelum kodenya paling
    murah, dan D334 penuh dengan aturan yang bisa dipatahkan urutan
    (posisi dalam transaksi yang sama, checkpoint ditahan selama
    menyalin, frame penulis lain).
- **Yang harus diubah kalau diputuskan:** `docs/plan-model.md` (status);
  `docs/plan-m7.md` F7 (catatan bahwa T432 menunggu MD4, kalau (f) (1));
  `docs/roadmap.md` (rencana ini disebut, seperti `docs/plan-formal.md`).
- **Keputusan (Damaera, 2026-12-12):** semua sesuai usulan: (a) (1),
  `models/<nama>/` di akar repo; (b) (1), test e2e `models.rs` di `cargo
  test`; (c) (1), kepala file runtime menyebut modelnya, dan tugas yang
  mengubah desain mengubah modelnya dulu; (d) (1), bug dari model menjadi
  tugas di `docs/plan-model.md`; (e) awalan `MD`; (f) (1), F1, lalu F2
  sebelum T432, lalu F3.
- **Status:** diputuskan (Damaera, 2026-12-12). Dibangun di
  `docs/plan-model.md` (MD2 dan seterusnya).

## [2026-12-12] D343. `a[i]` mengembalikan `option`; baca yang panic adalah `unsafeGet`
- **Konteks:** reference §7 dan §14: `a[i]` panic di luar batas, `Array.get`
  dan `Array.at` mengembalikan `option`. Pemakai ingin bentuk yang sering
  ditulis tidak panic. Panic tetap untuk bug, yaitu indeks yang diklaim ada.
- **Opsi:**
  - (a) **`a[i]` adalah `option`.** Negatif dan di luar panjang adalah
    `None`, sama dengan `Array.get` (bukan `at`: negatif tidak dihitung dari
    belakang). `Array.unsafeGet(xs, i)` mengembalikan elemen dan panic kalau
    `i` bukan indeks, yaitu perilaku `a[i]` yang lama. `a[i] = v` tetap
    panic: penulisan menamai slot yang harus ada, dan tidak ada `option`
    yang bisa dikembalikan; panic terjadi sebelum nilai dikeluarkan dari
    tempatnya (R6).
  - (b) `a[i]` dan `a[i] = v` sama-sama `option` atau tidak panic. Penulisan
    yang di luar batas tidak punya hasil yang jujur selain diam-diam tidak
    menulis.
  - (c) Tetap panic, dan pemakai memakai `Array.get`.
- **Usulan:** (a).
- **Keputusan:** (a). `a[i]` mengembalikan `option`. `Array.unsafeGet` dan
  `a[i] = v` panic di luar batas. Indeks yang menjadi tempat (kiri `=`, atau
  argumen `@inout`) tetap bertipe elemen. `unsafeGet` diturunkan di tempat
  pemanggilan, jadi penghapusan pemeriksaan batas (T203) dan penjumlahan
  atomik `Shared.update` tetap berlaku.
- **Status:** diputuskan (Damaera, 2026-12-12).

## [2026-12-12] D344. `slice` dan `with` mengembalikan `option`; yang panic bernama `unsafe`
- **Konteks:** D343 membuat baca `a[i]` menjadi `option` dan menyisakan panic
  pada `Array.unsafeGet`. Beberapa operasi lain masih panic pada data yang
  sah untuk tidak ada: `String.slice` di tengah karakter, `Array.with` di
  luar array, dan `Bytes` yang byte-nya diambil tanpa `option`. `pow`,
  `abs` pada `minValue`, dan shift di luar lebar sudah punya pola
  `checkedAdd`: hasilnya `option`, dan operator atau fungsi yang lama
  tetap panic.
- **Opsi:**
  - (a) **Pasangan `unsafe` untuk yang bentuknya ambil bagian, `checked`
    untuk bilangan.** `String.slice` mengembalikan `option<string>`,
    `None` kalau batas memotong karakter; `String.unsafeSlice` panic di
    sana (perilaku `slice` yang lama). `Array.with` mengembalikan
    `option<array<'a>>`, `None` di luar array; `Array.unsafeWith` panic.
    `Bytes.get` tetap `option`; `Bytes.unsafeGet` panic di luar. `pow`,
    `abs`, `shiftLeft` dan `shiftRight` tetap panic; `checkedPow`,
    `checkedAbs`, `checkedShiftLeft` dan `checkedShiftRight` mengembalikan
    `option`. Kontrak yang salah (ukuran `chunk`, radix, rute HTTP) tetap
    panic: tidak ada nilai yang jujur untuk dikembalikan.
  - (b) Semua fungsi yang panic diganti namanya menjadi `unsafe`, termasuk
    kontrak yang salah.
  - (c) `slice` dan `with` tetap panic.
- **Usulan:** (a).
- **Keputusan:** (a).
- **Status:** diputuskan (Damaera, 2026-12-12).

## [2026-12-11] D351. Bagian di kolom samping Learn dan halaman pembuka panduan (LRN1, D304, D305)
- **Konteks:** `docs/plan-learn.md` mengelompokkan 24 pelajaran menjadi tiga
  bagian ("Kelompok menjadi bagian di kolom samping"), tetapi D305 (a) hanya
  menamai file `content/learn/NN-slug.md`: tidak ada tempat untuk nama
  bagian. D304 (b) juga tidak menyebut halaman yang membuka panduan
  (`/guides` tanpa `:area`), sedangkan `/learn` dan `/learn/project` ada.
  LRN1 dibangun tanpa keduanya: kolom samping tour datar (judul tiap
  pelajaran) dan panduan hanya punya `/guides/:area`, dengan kolom samping
  daftar panduan.
- **Pertanyaan dan opsi:**
  - (a) **Nama bagian:** (a1) subfolder: `content/learn/01-basics/01-hello.md`;
    nomor folder mengurutkan bagian, nomor file mengurutkan pelajaran di
    dalamnya, nama bagian dari nama folder (`basics` jadi "Basics") atau
    dari file `content/learn/01-basics/index.md`; alamat tetap
    `/learn/hello`; (a2) satu file `content/learn/parts.md` berisi daftar
    `## Nama bagian` dan di bawahnya slug pelajarannya; (a3) tetap datar,
    bagian hanya ada di halaman `/learn` sebagai judul `##` di sekitar
    daftar (ditulis tangan di kode).
  - (b) **Panduan:** (b1) `/guides` membuka panduan dengan daftar enam
    area, kalimat pembuka dari kode; (b2) tidak ada halaman itu: panduan
    ditaut dari `/docs` (LRN3) dan dari halaman modul yang bersangkutan;
    kolom samping tiap panduan sudah mendaftar yang lain.
- **Usulan:** (a1) dengan nama bagian dari judul `#` file `index.md` di
  folder itu, karena memakai aturan penomoran yang sama dan tanpa sintaks
  baru; (b1), karena `/docs` (LRN3) perlu satu tautan ke panduan dan
  `/learn` serta `/learn/project` sudah punya halaman pembuka.
- **Status:** diputuskan, Damaera 2026-12-12 ("Setuju"): (a1) dengan nama
  dari `index.md`, (b1), dan `/guides` di bawah Library di header. Nomor ini
  mungkin diganti saat merge, karena cabang M7 dan Formal juga mengambil
  nomor.

## [2026-12-13] D352. Playground ada, dan contoh di setiap halaman bisa dijalankan (mengubah D313)
- **Konteks:** D313 (2026-12-02) menunda playground. Tidak ada `/play`,
  tidak ada tautan Play, dan bentuk mesin tidak dijawab: compile di
  server lalu wasm di browser, interpreter di browser, atau gabungan.
  Keduanya masih butuh mesin eksekusi yang belum ada. Pengukuran hari
  itu: parser dan type checker di wasm 0,45 MB brotli, tetapi
  `Console.log` tidak mencetak apa-apa, dan `hex-runtime` tidak
  di-build untuk wasm32 (`ring`, SQLite, stack task lewat `mmap`).
  D305 menandai contoh yang lolos test dengan "Checked when the site
  is built". Pembaca tidak menjalankannya.
  Damaera (2026-12-13): berubah pikiran. Harus ada playground bahasa.
  Setiap contoh di Learn dan di halaman lain harus bisa dijalankan
  pembaca.
  Yang ada di situs sekarang:
  - Pelajaran (`content/learn/`): pagar `hex` adalah program utuh.
    `learn_examples` mem-build dan menjalankannya; keluarannya pagar
    `text` berikutnya. Pagar `hex ignore` tidak dijalankan. Ada yang
    memang gagal compile (pelajaran Types), ada yang satu file dari
    paket dua file (Modules), ada yang `Http.serve` dan tidak selesai
    (A web server).
  - Proyek (`content/project/`): pagar `hex file=...` merakit paket.
    `learn_project` mem-build, mengetes, dan menjalankannya.
  - Panduan, beranda (`samples/`), dan contoh di doc comment stdlib
    (`/std`): contoh doc comment berupa ekspresi (`compare(1, 2) == -1`),
    dijalankan `hex test`, dan bukan program `main`.
  - Situs di-prerender (`Http.prerender`) dan belum di-host (D251).
- **Yang sudah diputuskan (2026-12-13):** ada playground. Contoh di
  Learn, proyek, panduan, beranda, buku bahasa, dan referensi modul
  bisa dijalankan dari halamannya.
- **Pertanyaan dan opsi:**
  - (a) **Mesin.**
    - (a1) Layanan Run memanggil `hex` yang sama dengan yang
      di-install: `hex build`, lalu binary-nya, dan mengembalikan
      keluaran serta pesan error. Halaman tetap hasil prerender; satu
      layanan menerima kode. Sandbox (waktu, memori, tanpa jaringan)
      wajib sebelum situs dibuka ke internet. Selama situs hanya jalan
      di mesin ini, batas waktu dan memori cukup. `Task`, `Fs`,
      `Http`, `Sqlite`, dan paket beberapa file jalan dengan semantik
      yang sama dengan binary native.
    - (a2) Semuanya di browser, seperti D313 (a2): parser, type
      checker, dan interpreter IR sebagai wasm. Situs tetap statis.
      Mesin eksekusinya belum ada. `Task`, `Fs`, `Http`, dan `Sqlite`
      tidak jalan.
    - (a3) Type checker di browser untuk error saat mengetik, dan Run
      lewat (a1).
  - (b) **Apa yang tombol Run kerjakan.**
    - (b1) Program satu file (pagar `hex`), contoh yang gagal compile
      (pagar `hex ignore` yang errornya adalah isi pelajaran), paket
      beberapa file (pagar `file=` dan pelajaran modul), dan ekspresi
      di doc comment (dibungkus program yang mencetak hasilnya). Blok
      boleh diedit sebelum Run. Halaman `/play` untuk program kosong,
      dan Play kembali ke header. `Http.serve` yang tidak selesai
      tidak di-Run; halaman tetap menunjukkan transkripnya, dan bagian
      yang selesai tetap lewat `Http.test`.
    - (b2) Seperti (b1), dan `Http.serve` juga jalan: layanan memberi
      URL sementara yang hidup beberapa puluh detik.
    - (b3) Hanya program satu file yang lolos build. Sisanya tetap
      label "Checked when the site is built".
  - (c) **Letak pekerjaan.**
    - (c1) Tugas baru di `docs/plan-learn.md`, dikerjakan sekarang.
      Menyentuh `site/web` dan satu layanan Run. Tidak menunggu M8
      atau T311.
    - (c2) Rencana terpisah sesudah M7, seperti usulan D313 (c1).
- **Usulan:** (a1), (b1), (c1). (a1) karena contoh yang harus jalan
  meliputi `Task`, `Fs`, `Http`, dan `Sqlite`, dan `hex` yang ada
  sudah menjalankannya di `learn_examples`. (b1) karena `Http.serve`
  tidak mengembalikan keluaran; pelajaran itu sudah memakai
  `Http.test` untuk bagian yang selesai. (c1) karena tombolnya ada di
  situs yang sedang dikerjakan, dan sandbox publik mengikuti host
  (D251).
- **Yang harus diubah kalau diputuskan:** `docs/plan-learn.md` (LRN4
  hidup lagi, header Play, tombol Run di setiap contoh). D304, D306,
  dan D313 dicatat diubah oleh keputusan ini. Bagian "dijalankan
  pembaca" di D215 ikut.
- **Status:** diputuskan, Damaera 2026-12-13 ("Kerjakan itu"): (a1),
  (b1), (c1). `Http.serve` di-build dan tidak dijalankan; langkah proyek
  yang memuatnya tetap menjalankan `hex test` bila ada test. Batas:
  sumber 64 KB, 16 file, keluaran 32 KB, build 20 detik, jalan 3 detik
  (jalan dinaikkan ke 10 detik, Damaera 2026-12-18: jalan pertama binary
  baru di macOS bisa 4,7 detik saat mesin sibuk).
  Sandbox publik menyusul host (D251). D304 dan D306 (a) berubah: Play
  kembali ke header, dan `/play` adalah halaman program. Nomor ini
  mungkin diganti saat merge, karena cabang M7 dan Formal juga mengambil
  nomor.
  Diperjelas Damaera 2026-12-13 ("Tiap halaman ada code nya, harus bisa
  di run"): pagar `rescript` di buku bahasa, program di `/install`, dan
  program di beranda ikut tombol Run. `hex ignore` juga, termasuk yang
  tanpa `main` dan yang memanggil `Http.serve` (tetap di-build dan tidak
  dijalankan). Cuplikan tanpa `pub let main` dibungkus seperti ekspresi
  doc; `type` dan item modul lain ditaruh di luar `main`.

## [2026-12-13] D353. Nama Hex, domain hex.sh, dan URL pemasangan
- **Konteks:** Overview masih menanyakan apakah nama Hex dan domain
  hex.sh dipertahankan (bentrok dengan hex.pm milik Elixir, dan `.hex`
  untuk berkas Intel HEX). D251 dan D315 mencatat bahwa belum diketahui
  apakah domain itu dimiliki. REL0 di `docs/plan-release.md` menahan
  alamat pemasangan pada jawaban itu. Damaera (2026-12-13): "kita ada
  domain hex.sh", dan minta URL pemasangan.
- **Opsi:**
  - (a) Nama tetap Hex, domain hex.sh. URL
    `curl -fsSL https://hex.sh/install.sh | sh`, skripnya
    `site/web/public/install.sh`.
  - (b) Nama atau domain lain.
- **Usulan:** (a). Nama sudah dipakai di seluruh spec dan situs; domain
  yang dimiliki menghapus pertanyaan yang menahan REL0.
- **Keputusan (Damaera, 2026-12-13):** (a). Nama tetap Hex. Domain
  hex.sh dimiliki. Pemasangan publik adalah
  `curl -fsSL https://hex.sh/install.sh | sh`. Skripnya mengenali macOS
  dan Linux (arm64 dan x86-64), membaca daftar rilis teks di
  `https://hex.sh/releases/latest` (baris `version`, lalu
  `<target> <sha256> <url>`), memeriksa SHA-256, dan menyalin `hex`
  serta runtime ke `~/.hex/bin`. Tidak mengubah file shell. Belum ada
  rilis, jadi perintah itu belum mengunduh apa pun; `/install` tetap
  menjelaskan build dari checkout. `scripts/install.sh` tetap untuk
  yang bekerja di repo ini.
- **Yang berubah:** pertanyaan nama di overview dihapus. D251 (domain
  dimiliki) dan D315 (nama dan domain) tertutup untuk bagian itu.
  Pemilik repo, vendor host, dan pertanyaan REL0 yang lain tetap
  terbuka.
- **Status:** diputuskan (Damaera, 2026-12-13). Skrip dan halamannya
  dibuat; uji Docker dan arsip sungguhan tetap di REL11.

## [2026-12-16] D354. Learn untuk pembaca yang sudah bisa satu bahasa: urutan dan halaman "Coming from" (LRN5, LRN6, D304)
- **Konteks:** Tour (pelajaran 1–28) ditulis dalam urutan manual ReScript
  (LRN5, LRN6; permintaan Damaera 2026-12-12). Review 2026-12-16
  menemukan bahwa fungsi dan `switch` baru diajarkan di pelajaran 12 dan
  13, padahal dipakai sejak Types (3), Variants (8) dan Option (9);
  `option` dipakai sebelum pelajarannya; 23 kalimat "a later lesson"
  menambal urutan itu. Manual ReScript adalah referensi untuk orang yang
  sudah bisa JS, bukan tutorial. Damaera (2026-12-16): pembaca Hex
  hampir pasti bukan pemula; usul pilihan jalur menurut bahasa asal.
- **Opsi:**
  - (a) Tour terpisah per bahasa asal (JS, Rust, Go, dari nol).
  - (b) Satu tour untuk orang yang sudah bisa memprogram, ditambah satu
    halaman pendek per bahasa asal: tabel padanan, yang berbeda, dan
    pelajaran mana yang dibaca atau dilewati.
  - Urutan tour: (u1) tetap manual ReScript, (u2) tour Gleam, (u3) Tour
    of Go, (u4) Rust Book.
- **Usulan:** (b) dan (u2). (a) melipatgandakan isi yang harus tetap
  benar, dan sebagian besar isinya sama. Gleam paling mirip bentuk
  bahasanya (data tidak berubah, variant, pattern matching, `result`,
  pipe), dan turnya untuk orang yang sudah bisa memprogram. Rust Book
  dibangun di sekitar ownership; Tour of Go di sekitar pointer, method
  dan interface.
- **Keputusan (Damaera, 2026-12-16):** (b) dan (u2), "setuju semuanya".
  - Tidak ada jalur dari nol. `/learn` bilang tour untuk orang yang
    sudah bisa bahasa lain.
  - Bagian tour: Basics (Hello, Values, Types, Numbers and booleans,
    Strings), Functions and flow (Functions, The pipe, Choices and
    loops), Data (Tuples, Records, Variants, Option, Results and errors,
    Pattern matching), Collections (Arrays, Maps and sets, Changing
    data), Bigger code dan At the same time tetap. Dua simpangan dari
    Gleam: Pattern matching sesudah Variants dan Records, dan Arrays
    sesudah Functions.
  - Halaman bahasa asal adalah panduan `content/guides/from-<bahasa>.md`
    (`/guides/from-javascript`). `/learn` menaut setiap panduan yang
    slug-nya berawalan `from-`. JS/TS dulu; Rust dan Go sesudah
    bentuknya dibaca Damaera.
  - Alamat pelajaran tidak berubah (`/learn/<slug>`); hanya nomor file
    dan folder bagian.
- **Status:** diputuskan (Damaera, 2026-12-16). Tugasnya LRN22 dan
  LRN23 di `docs/plan-learn.md`; LRN24 (Rust, Go) menunggu.

## [2026-12-16] D355. Langkah proyek menandai baris yang berubah, sesudah file langkah menjadi editor (LRN25, D305, D352)

**Pertanyaan.** LRN25 ditulis sebagai "renderer menyorot baris baru" di
pagar `file=` langkah proyek. Sejak D352 pagar itu adalah editor Run,
sebuah `textarea`: barisnya tidak bisa diberi warna, dan isinya boleh
diubah pembaca. Bagaimana pembaca tahu bagian mana yang baru?

**Opsi.**
- (a) Satu baris keterangan di atas editor, dihitung renderer dari versi
  file itu di langkah sebelumnya: "New file", atau "New: lines 12-18".
  Tanpa skrip dan tanpa CSS baru; sumber tetap salinan persis (D305).
- (b) Tanda di tepi kiri editor untuk baris baru. Perlu lapisan di atas
  `textarea` dan skrip; tandanya salah begitu pembaca mengetik.
- (c) Di langkah proyek, file yang berubah ditampilkan sebagai kode
  berwarna dengan baris baru disorot, dan tombol Run membuka editornya.
  Paling jelas dibaca, tetapi mengubah bentuk Run di halaman proyek.
- (d) Tidak dikerjakan; LRN25 dicoret.

**Usulan.** (a): murah, benar selama sumbernya benar, dan tidak
menyentuh Run. (c) kalau sorotan baris dianggap perlu.

**Keputusan.** (a): satu baris keterangan di atas editor, "New file" atau
"Changed: lines 9-15, 20"; langkah pertama tanpa keterangan.

**Status.** Diputuskan (Damaera, 2026-12-17); dikerjakan di LRN25. Nomor D
bisa berubah saat merge.

## [2026-12-16] D356. Paket contoh yang dicek tetapi tidak bisa di-Run: pagar `check=<id>` (LRN26, D305, D352)

**Pertanyaan.** Pelajaran "Code in Rust" butuh paket dengan crate Rust
(`[native]`). D305 melarang contoh yang tidak di-build. Run (D352) hanya
menerima `.hex`, `.toml` dan `.sql`, dan tidak pantas menjalankan cargo
dari halaman web (lama, dan `build.rs` serta proc macro menjalankan kode
apa saja saat build).

**Opsi.**
- (a) Pagar `check=<id> file=<path>` di tempat `run=<id>`: `learn_examples`
  mem-build paketnya dan mencocokkan keluarannya persis seperti `run=`,
  halaman menampilkannya sebagai kode berwarna dengan nama file dan
  "Checked when the site is built", tanpa editor dan tanpa Run. Pagar
  `rust` hanya boleh dengan `check=`.
- (b) Run diajari mem-build Rust. Ditolak: alasan di atas.
- (c) Paketnya di `examples/` dengan test sendiri, dan pelajaran menyalin
  filenya (seperti proyek). Lebih banyak mesin untuk satu pelajaran.

**Keputusan.** (a).

**Status.** Diputuskan (Damaera, 2026-12-17); dikerjakan di LRN26. Nomor D
bisa berubah saat merge.
## [2026-12-11] D357. Rincian `~expect`, `~neverAccepted` dan `~column` (FV35–FV37, D340 (c), (d), (e))
- **Nomor:** di cabang `formal-verify` ini D342. Saat digabung ke `main` menjadi D357, karena D342–D344 di `main` sudah keputusan lain (model desain, `a[i]`, `slice`).
- **Konteks:** D340 memutuskan arahnya; spec stdlib §7 belum menulis
  rinciannya, dan beberapa pilihan mengubah apa yang dilihat pemakai
  (`problems`, halaman, JSON, test yang sudah ada). Usulan di tiap butir;
  yang bertanda * mengubah test atau golden yang ada.
- **(a) `~expect` (FV35).** `~expect: array<(string, int)>=?` di
  `verify` saja (bukan `sample`, yang jejaknya diperpendek, bukan
  terpendek). Satu pasangan cocok dengan satu masalah lewat `rule`
  (nama aturan, saksi, atau `"step"` untuk panik `step`) dan `steps`.
  - (a1) Apa isi `Formal.problems(report)`? (A) Hanya masalah yang tidak
    diharapkan, ditambah satu masalah jenis baru `Expected` per harapan
    yang tidak terpenuhi ("rule "x" was expected broken after 3 steps,
    but holds" / "...is broken after 4"); yang terpenuhi tidak di sana,
    jadi `Test.equal(Formal.problems(r), [])` dan model check `verify...`
    hijau kalau dan hanya kalau matriksnya benar. (B) Semua masalah,
    dengan field baru `expected: bool` di `problem` (mengubah tipe
    publik dan setiap `Test.equal` atas `problem`). Usul: (A); yang
    terpenuhi tetap ada di laporan untuk halaman, JSON dan pemain.
  - (a2) Keluaran dan halaman. Baris ringkasan: `1 of 27 rules broken,
    as expected` (atau `6 of 27 ... (6 as expected)` kalau ada yang tidak
    diharapkan); jejak yang diharapkan tetap dicetak (ditahan kalau
    lolos, FV33) dengan judul `rule "x" is broken after 3 steps, as
    expected:`. Halaman: aturannya "broken after 3 steps, as expected".
    JSON: `rules[].result` sama dengan halaman, dan `holds` laporan
    `true` kalau `problems` kosong. Pemain: masalah yang diharapkan di
    tab Problems dengan tanda "as expected", tanpa lencana merah.
- **(b) `~neverAccepted` (FV36, mengubah D267 (m)).**
  `~neverAccepted: array<string>=?` di `verify` dan `sample`.
  - (b1) Masalahnya: jenis baru `NeverAccepted`, `rule` nama
    konstruktornya, `steps` 0, pesan "step accepted Kick in no state up
    to 5 steps: list it in ~neverAccepted if no state should accept it,
    or the world is too small or a guard wrong". Juga pada run yang tidak
    lengkap (seperti saksi yang tidak tercapai). (Alternatif D340: `ReachMove`
    dengan nama konstruktor.) Usul: jenis baru.
  - (b2) Nama di `~neverAccepted` yang ternyata diterima (aksi bug
    saat bug-nya dipasang): (A) tidak apa-apa, "boleh" tidak pernah
    diterima; (B) masalah. Usul: (A), supaya matriks bug tidak perlu
    `~expect` tambahan.
  - (b3) `sample`: (A) sama dengan `verify` (masalah); (B) tetap
    peringatan, karena sampel tidak mencoba setiap keadaan. Usul: (B).
  - (b4)* Test yang ada: contoh `order` dan `jsonstore` dan test `formal`
    yang sekarang mencetak peringatan (pintu: `Kick`, `Close` dan
    `Unlock`) mendapat `~neverAccepted` atau aksinya diperbaiki. Nama di
    `~neverAccepted` yang bukan konstruktor aksi mana pun di `~actions`
    membuat `verify` panik dengan pesan (salah ketik).
- **(c) `~column` (FV37, mengubah D267 (z)).** `~column: 'a => string=?`
  di `verify` dan `sample`, disimpan di laporan.
  - (c1) Dipakai di mana: kolom `table` dan tampilan (`~views`), label
    `diagram` (`~label` milik `diagram` menang kalau diberikan), bagian
    `## Actions` halaman dan `actionDocs` JSON (arti per kolom: aksi
    pertama kolom itu yang punya arti), dan kelompok aksi pemain. Tidak
    dipakai untuk `neverAccepted` dan `~neverAccepted`, yang tetap per
    konstruktor. Usul: begitu.
  - (c2) Panik di `~column` adalah masalah `Panic` dengan `rule`
    `"~column"`, seperti `~canon`. Usul: begitu.
- **Usulan:** (a1) (A), (a2) seperti tertulis, (b1) jenis baru, (b2)
  (A), (b3) (B), (b4) seperti tertulis, (c1) dan (c2) seperti tertulis.
- **Status:** diputuskan sesuai usulan oleh Damaera 2026-12-11: (a1)
  (A), (a2) seperti tertulis, (b1) jenis baru `NeverAccepted`, (b2) (A),
  (b3) (B), (b4) seperti tertulis, (c1) dan (c2) seperti tertulis.
  Dibangun: (b) di FV36, (a) di FV35 (dengan D359 (C)), (c) di FV37; peta
  `~screen` (D358 (c), sesudahnya) tetap memakai konstruktor terakhir,
  karena (c1) tidak menyebutnya.

## [2026-12-11] D358. Pemain: judul app, pohon langkah, peta `~screen` (FV42–FV44)
- **Nomor:** di cabang `formal-verify` ini D343. Saat digabung ke `main` menjadi D358, karena D343 di `main` adalah `a[i]` yang mengembalikan `option`.
- **Konteks:** Damaera (2026-12-11), sesudah memakai pemain: "untuk next
  step, hanya nampilin yang bisa dipilih saja atau jadi sebuah click
  able tree, start -> click A -> [opsi 1] [opsi 2] [opsi 3]"; "harus ada
  judul app nya"; dan untuk model akar gabungan (`App` dari `Session`,
  `Billing`, `Dashboard`) "ga perlu di tampilin semua nya, cukup high
  level view, misal Session -> [sign in] -> Dashboard". Ditanya balik,
  dijawab: (a) pohon penuh, (b) di pemain saja, (c) lewat fungsi
  `~screen` baru.
- **(a) Pohon langkah (FV43).** Tab Play memakai pohon menggantikan
  strip jejak dan bagian aksi: `start` lalu tiap langkah jejak, dan di
  bawah setiap simpul aksi yang diterima `step` di keadaan itu sebagai
  cabang; yang diambil jejak ditandai, yang lain tautan ke cabang baru
  (langkah sebelumnya ditambah aksi itu). Simpul yang sudah lewat
  dilipat (`<details>`, dibuka untuk melihat cabangnya), simpul tempat
  halaman berdiri terbuka dengan pilihannya. Cabang dikelompokkan per
  konstruktor seperti FV38. Usul sesi: aksi yang ditolak dan yang panik
  tidak di pohon; bagian aksi lengkap (FV38, dengan galat dan artinya)
  pindah ke tab Map untuk keadaan halaman, dan aksi yang panik tetap
  disebut di pohon (itu masalah). Navigasi awal/mundur/maju/akhir dan
  "step 2 of 3" tetap.
- **(b) Judul app (FV42).** `hex verify --play` memberi tahu pemain nama
  paket (`name` di `hex.toml`, juga untuk anggota workspace lewat `-p`);
  bilah samping memakainya sebagai judul di atas `hex verify --play`,
  dan `<title>` setiap halaman `judul model · nama paket`. Mengubah
  kalimat spec "The player is not told the package's name".
- **(c) `~screen` (FV44).** `~screen: 's => string=?` di `verify` dan
  `sample`: nama "layar" sebuah keadaan, peta tingkat tinggi untuk model
  akar gabungan. Hanya pemain yang menggambarnya (`hex verify`, golden
  `.spec` dan `--json` tidak berubah). Usul sesi: digambar seperti view
  (D267 (z): hanya langkah yang mengganti layarnya, tanpa panah ke diri
  sendiri), tapi labelnya konstruktor terakhir aksi (`Login`, bukan
  `Browser OnSession Login`), dengan jalur lengkap dan artinya sebagai
  tooltip. Kalau ada `~screen`: tab Play kanan menampilkan peta layar
  dengan layar sekarang ditandai, dan diagram `~status`/`~views` dilipat
  di bawahnya; keadaan menyebut layar paling atas; tab Map menaruh panel
  layar pertama. Tanpa `~screen` semua seperti sekarang.
  Diperjelas Damaera (2026-12-11): "harusnya awalnya kita dikasih view
  highlevelnya, App.hex? terus kita bisa ngeklik session/dashboard,
  dimana nanti pindah ke session/dashboard model page sendiri". Jadi
  halaman awal `/` pemain dibuka dengan peta layar model yang memberi
  `~screen` (yang pertama, kalau ada beberapa), kartu model di bawahnya
  terlipat; simpul peta yang namanya sama dengan modul sebuah model check
  adalah tautan ke halaman model itu (yang pertama di modul itu), simpul
  lain teks biasa.
- **Status:** diputuskan (a), (b), (c) oleh Damaera 2026-12-11; rincian
  "usul sesi" di atas belum dibantah.

## [2026-12-11] D359. `NeverAccepted` pada run matriks bug yang dangkal (FV36, FV35, D357 (b1))
- **Nomor:** di cabang `formal-verify` ini D344. Saat digabung ke `main` menjadi D359, karena D344 di `main` adalah `slice` dan `with` yang mengembalikan `option`.
- **Konteks:** D357 (b1) menjadikan aksi yang tidak pernah diterima
  masalah `NeverAccepted`, juga pada run yang tidak lengkap. Dicoba pada
  contoh-mail (salinan 2026-12-11, FV36): run desain yang benar (10
  langkah) hijau tanpa saksi `never_*`, tetapi matriks bug memeriksa tiap
  bug hanya sampai pelanggaran terdalamnya (`~maxDepth=bugDepth`, 2 sampai
  10 langkah, dan `witnesses=false` karena alasan yang sama). Di
  kedalaman itu banyak aksi belum pernah diterima: B21 (6 langkah)
  mendapat lima masalah `NeverAccepted` (`LockPerson`, `UnlockPerson`,
  `RemovePerson`, `PauseMemberSending`, `ResumeMemberSending`) di samping
  aturan yang memang patah, jadi perbandingan matriksnya gagal. Dengan
  FV35 (`~expect`, (a1) (A)) masalah itu juga tidak diharapkan, sehingga
  matriks sebagai model check tidak bisa hijau.
- **Opsi:**
  - (A) Tetap seperti sekarang; matriks menyaring sendiri
    (`->Array.filter(p => p.kind != Formal.NeverAccepted)`), dan untuk
    FV35 menulis setiap aksi yang belum diterima di `~neverAccepted` per
    bug. Panjang dan rapuh: daftarnya berubah dengan kedalaman.
  - (B) Argumen baru untuk mematikannya, misalnya
    `~checkAccepted=false`. Jelas, tapi satu argumen lagi.
  - (C) Run yang diberi `~expect` (FV35) tidak memeriksa aksi yang tidak
    pernah diterima: run dengan masalah yang diharapkan adalah run bug
    yang ditanam, dan menjangkau setiap aksi adalah urusan run desain
    yang benar. `bounds.neverAccepted` tetap terisi. Sampai FV35 ada,
    matriks menyaring seperti (A).
  - (D) `NeverAccepted` hanya untuk run tanpa `~maxDepth`. Mengubah
    D357 (b1), dan run desain contoh-mail (`~maxDepth=10`) kehilangan
    pemeriksaannya, padahal di situ ia menggantikan 39 saksi.
- **Usulan:** (C): tidak ada argumen baru, run desain tetap diperiksa,
  dan matriks FV35 hijau kalau dan hanya kalau aturan dan panjangnya
  sesuai. Spec stdlib §7 dan doc comment `verify` menyebutnya di FV35.
- **Status:** diputuskan (C) oleh Damaera 2026-12-11. FV36 selesai tanpa
  ini (salinan contoh-mail menyaring seperti (A)); dibuat di FV35.
  Di FV35 (C) berlaku untuk `~expect` yang berisi pasangan; `~expect=[]`
  sama dengan tidak diberi, karena `option` tidak bisa diteruskan ke
  `=?` (D340 (g)) dan pembungkus seperti `check` contoh-mail menulis
  `~expect=expect->Option.getOr([])` juga untuk run desainnya.

## [2026-12-18] D360. Tiga kalimat reference yang tidak cocok dengan compiler, dan overview (review Learn)

**Konteks.** Tiap pelajaran Learn sekarang menaut bab reference-nya, jadi
pembaca sampai ke kalimat yang bertentangan dengan yang baru ia jalankan.
Yang dilakukan compiler dicek dengan program (`hex` dari `main`,
`bdc849c`).

**Pertanyaan.**
1. *Field `option` di JSON.* Reference §7 (baris 265): "a plain `option`
   field is sent as `null`". §8 (baris 372, D335): "a field of an `option`
   type is like an optional field: its key is left out when `None`".
   Compiler: `{a: 1, c: None}` dengan `c: option<string>` menjadi
   `{"a":1}`; `{"a":1}` dan `{"a":1,"c":null}` keduanya terbaca sebagai
   `c: None`; `None` yang bukan field tetap `null` (`[1,null]`).
2. *Derive buatan pengguna.* Reference §8 "Custom deriving" (baris 467),
   dan baris `Fields`, `Constructors` dan `Type` di stdlib.md (49–50),
   masih bertanda "not built yet". Pelajaran 26 menjalankan `derive Trait
   for record` dan `for variant`, dan `learn_examples` mem-build-nya.
3. *Template string lebih dari satu baris.* Reference §2 (baris 53): "a
   template string may span lines". Compiler menolaknya ("expected a new
   line after this statement").
4. *Overview.* `/docs` menyebut overview "the short version", tetapi
   isinya naskah desain dengan nomor keputusan dan catatan "not built
   yet".

**Opsi.**
- 1: (a) §7 mengikuti §8 dan compiler: kunci dihilangkan. (b) compiler
  mengikuti §7.
- 2: (a) buang "not built yet" dari yang sudah jalan; sesi M7 yang tahu
  bagian mana yang benar-benar belum. (b) biarkan sampai M7 diterima.
- 3: (a) compiler dibuat menerima template banyak baris (tugas lexer).
  (b) §2 dikoreksi: template satu baris, baris baru ditulis `\n`.
- 4: (a) kalimat di `/docs` diganti ("the design, with its reasons").
  (b) overview ditulis ulang sebagai ringkasan. (c) dibiarkan.

**Usulan.** 1 (a): D335 lebih baru dan compiler sudah begitu; satu
kalimat di §7. 2 (a), dikerjakan sesi M7. 3 (a) kalau murah, karena
spec dan JavaScript sama-sama membolehkannya; kalau tidak, (b) sampai
dikerjakan. 4 (a): satu kalimat di `site/web/src/pages.hex`, bisa
dikerjakan sesi Learn.

**Keputusan.** Semua usulan (Damaera, 2026-12-18): 1 (a), 2 (a), 3 (a)
kalau murah dan (b) kalau tidak, 4 (a).

**Status.** Diputuskan. 4 selesai (`Pages.docs`: "has the design, and the
reasons for it"). 1 selesai (reference §7, 2026-12-18). 2 dan 3 belum
dikerjakan: 2 untuk sesi M7, 3 (a) tugas lexer, 3 (b) satu kalimat di
reference §2.

## [2026-12-18] D361. Deploy hex.sh: dilayani binary Hex, dari GitHub (mengubah D251; REL17, DOC15)

**Konteks.** D251: situs terbit bersama rilis publik, dengan satu skrip
dari mesin ini; vendor belum dipilih. Usulan REL0/REL17: GitHub Pages
dengan `dist/`. Damaera (2026-12-18) meminta rencana deploy sekarang,
dari GitHub, dan menolak hosting statis: situsnya program Hex, jadi
program itu yang melayani. Rinciannya di `docs/plan-deploy.md`.

**Pertanyaan dan opsi.**
- (a) Yang melayani: binary `web`, atau `dist/` statis.
- (b) Host: Fly.io (TLS di proxy, satu image untuk dua aplikasi), atau
  VPS sendiri (`Http.serve(~tls)` atau proxy di depan).
- (c) Organisasi dan nama repo di GitHub, dan publik atau privat saat
  pertama didorong. Publik butuh REL6 (lisensi) dan REL7 (pemeriksaan
  riwayat git) lebih dulu.
- (d) `POST /run` menjalankan kode pengunjung, dan batasnya sekarang
  bukan sandbox. Ikut di peluncuran pertama, atau menyusul sesudah
  aplikasi Run yang terisolasi ada.
- (e) Terbit sekarang, sebelum v0.1, atau tetap bersama rilis (D251).
  Kalau sekarang, `/install` masih berkata belum dirilis.

**Usulan.** (b) Fly.io. (c) organisasi, privat dulu sampai REL6 dan
REL7 selesai. (d) menyusul. (e) sekarang, dengan `/install` apa adanya.

- (f) Pemasangan: `install.sh` bekerja saat situs terbit, atau
  `/install` tetap berkata belum dirilis sampai v0.1. Yang pertama
  berarti binary pratinjau sebelum M7 diterima, dan mengubah D315 (a)
  ("hanya v0.1, sesudah M7; tanpa pratinjau").
- (g) Kalau (f) ya: nama versinya dan apa yang dijanjikan. Usulan:
  `0.1.0-pre.N`, ditandai pratinjau, "belum stabil".

**Keputusan.** (a): binary `web`. (f): pemasangan ikut ("Installnya
juga"). Keduanya Damaera, 2026-12-18. Dengan (f), (e) terjawab
sebagian: situs terbit sesudah pemasangan bekerja, bukan sekarang juga.
(c): `hex-dot-sh/hex`, privat (Damaera, 2026-12-18). (b): Fly.io, paket
Free, untuk halaman dan nanti Run, dan (d): Run menyusul (Damaera,
2026-12-23, sesudah dibandingkan dengan Cloudflare Containers, Cloud
Run, Render dan Oracle). Biaya dan batasnya di `docs/plan-deploy.md`.

**Status.** (a), (b), (c), (d) dan (f) diputuskan; (e) dijawab D375, (g)
dijawab D377 (`0.1.0-pre.1`).

## [2026-12-20] D364. Array record datar ditinjau ulang sesudah T452 dan T453 (T454, D280)
- **Konteks:** D280 (B) berhenti di keputusan: array menyimpan record
  sebagai pointer. T454 meninjaunya lagi dengan angka sesudah T452
  (alokasi tanpa pengosongan) dan T453 (array membuang elemennya dalam
  satu loop): kalau `map` + `filter` masih di atas 2× instruksi Go,
  ditulis keputusan baru tentang array datar untuk record yang hanya
  berisi skalar.
- **Angka** (`bench/records/run.sh`, macOS arm64, `--release`, 100.000
  record, 2026-12-20; instruksi per record per putaran, dalam kurung
  angka T229 di D280; waktu median tiga run):

  | Bagian | Hex | Rust | Go | Hex / Go | Hex ms | Rust ms | Go ms |
  |---|---:|---:|---:|---:|---:|---:|---:|
  | build | 178 (360) | 31 | 145 | 1,2× | 86 | 26 | 105 |
  | read | 10 (11) | 2,6 | 6,3 | 1,6× | 82 | 28 | 38 |
  | update | 31 (148) | 8,5 | 22 | 1,5× | 42 | 11 | 17 |
  | `map` + `filter` | 196 (479) | 16 | 51 | 3,9× | 103 | 12 | 39 |
  | sort | 1.176 (4.390) | 287 | 721 | 1,6× | 140 | 37 | 159 |
  | record dengan string | 225 (447) | 47 | 176 | 1,3× | 121 | 37 | 40 |

- **Yang dibaca dari angka:**
  - Hanya `map` + `filter` yang di atas 2× instruksi Go, jadi menurut
    T454 keputusan ini ditulis. Waktunya 2,6× Go. Build dan sort sudah
    lebih cepat dari Go dalam waktu.
  - **Profil** (`sample`): alokasi, `mi_free` dan `dec_all` sekitar 60%
    sampel `map` + `filter`, sekitar 70% build, dan sekitar 50% record
    dengan string (ditambah drop function record-nya). Itu yang hilang
    dengan record datar, kecuali di bagian string: record di sana punya
    string, jadi tidak termasuk "hanya skalar".
  - **Perkiraan** dari profil itu: `map` + `filter` sekitar 80 instruksi
    per record (1,6× Go), build sekitar 60; memori 32 byte per record,
    bukan 64. Read, update dan sort hampir tidak berubah. Tiruan dengan
    satu `array<int>` (empat angka per record, seperti D280) tidak
    berguna sebagai batas kali ini: −17% instruksi tetapi +60% waktu,
    karena setiap angka ditulis lewat cek copy-on-write dan `push`,
    bukan disalin 32 byte sekaligus.
- **Opsi:**
  - (A) **Datar terbatas** (D280 (C)): record yang semua field-nya tidak
    dihitung (`int` dan bilangan bulat lain, `float`, `bool`, `char`,
    `unit`), paling banyak 4 word, disimpan datar. Tanpa deskriptor
    per tipe: flag `objects` array tetap `false` untuk elemen itu, jadi
    arena, `Shared` dan pembuangan tidak berubah. Yang berubah:
    - `xs[i].f` membaca buffer langsung; `xs[i]` sebagai nilai utuh
      menjadi objek (di stack kalau tidak lolos, T86; di heap kalau
      lolos); `push`, `xs[i] = r` dan `xs[i].f = v` (field `mut`)
      menyalin ke buffer sesudah cek array unik.
    - `map`, `filter` dan `sort` tanpa alokasi hanya kalau closure-nya
      di-inline (T200, `--release`); build debug membuat satu objek per
      panggilan.
    - Kedua backend (representasi elemen dan jalan baca dan tulis),
      `hex-ffi` (`#[record]` di dalam `Vec`), dan kalimat overview yang
      D280 ganti ("Arrays store records as pointers to them") menjadi
      "records whose fields are all scalars are stored flat".
  - (B) **D280 tetap.** Angka di atas dicatat, T454 selesai. Sisa
    `map` + `filter` dikejar lewat biaya alokasi dan pembebasan yang
    umum, yang juga menolong record dengan string.
  - (C) **Datar penuh** (D280 (A)): juga record dengan field yang
    dihitung, lewat deskriptor bitmask per tipe elemen. Menolong bagian
    string juga, tetapi menyentuh semua fungsi array di runtime, salinan
    keluar arena, `Shared`, `hex-ffi`, dan codec JSON dan SQL.
- **Kapan, kalau (A) atau (C):**
  - (1) Tugas baru di akhir F7c, sesudah T455–T457, sebelum sapuan
    kebenaran F8 (T450), supaya sapuan itu juga memeriksanya.
  - (2) Sesudah v0.1 (M8): v0.1 keluar dengan D280.
- **Usulan:** (A) dengan (2). Hasilnya nyata tetapi sempit: hanya
  record tanpa string, dan hanya di `--release` untuk `map`/`filter`;
  record di program web hampir selalu punya string, yang tidak
  tertolong. Perubahannya menyentuh representasi nilai di kedua backend,
  dan jalan lambat baru (elemen sebagai objek di build debug) lebih
  aman dikerjakan sesudah v0.1 daripada tepat sebelum sapuannya. Kalau
  `map` + `filter` dianggap harus di bawah 2× Go untuk v0.1, (A) dengan
  (1).
- **Keputusan:** (A) dengan (2) (Damaera, 2026-12-20), sesuai usulan.
  v0.1 keluar dengan D280; array datar untuk record skalar menjadi tugas
  sesudah v0.1, di rencana milestone sesudah M7.
- **Status:** diputuskan; belum dikerjakan.

## [2026-12-23] D369. Tampilan situs: hitam putih, huruf sistem (D290)
- **Konteks:** Damaera: "design systemnya hex diganti dong, lebih ke hitam
  putih saja, fontnya biasa aja", lalu "pake semua system font saja ya"
  dan "sans, serif, mono".
- **Keputusan (Damaera, 2026-12-23):** hitam putih, dan ketiga keluarga
  huruf dari sistem. Ini mengganti D290 (d): tidak ada Google Fonts.
  Sintaks kode tetap berwarna ("syntax nya hitam putih, jangan dong,
  harus berwarna").
- **Cara dikerjakan (pilihan pelaksana, bisa diubah di `Theme` dan
  `Tokens`):** judul dan nama "hex" serif, teks sans, kode mono; aksen
  emas, kaca, dan label huruf kapital hilang, bayangan hanya di hasil
  pencarian; garis 1px dan sudut kecil. Warna tinggal di sintaks kode
  dan status sukses, peringatan dan error. `Text.gold`, `Tag.Gold`, `Theme.fonts` dan `Tokens.fontsUrl`
  dihapus, `Button.Glass` menjadi `Button.Soft`. Nama paket `aurelle` dan
  prefix `au-` tetap.
- **Nomor:** D364–D368 sudah dipakai branch `m7-f3`.
- **Status:** diputuskan dan dibuat.

## [2026-12-23] D370. P-256, verifikasi RSA, dan modul `Jwt`
- **Nomor:** D364–D368 sudah dipakai branch `m7-f3`; entri ini semula
  D369, yang di `main` sudah dipakai tampilan situs.
- **Konteks:** contoh-auth akan di-port penuh ke Hex sebagai paket
  `signin` (contoh-auth D37). Damaera, 2026-12-21: "harusnya di hex kita
  perlu nambahin ini, biar tinggal pake jwt, masukin stdlib?". Stdlib §6
  hanya punya Ed25519, sedangkan:
  - passkey memakai ES256 (P-256, tanda tangan DER), dan RS256 di
    sebagian perangkat, misalnya Windows Hello;
  - JWT sesi signin memakai ES256 (tanda tangan mentah 64 byte, `r||s`);
  - ID token dari banyak penyedia OAuth memakai RS256.
- **Yang sudah dicoba (2026-12-23, `ring` 0.17.14 dari `Cargo.lock`):**
  tidak perlu crate baru.
  - `ring` membuat kunci P-256 (PKCS#8, 138 byte), menandatangani dan
    memverifikasi bentuk mentah maupun DER, dan membangun kunci dari
    skalar dan titik publik (bentuk JWK). Pasangan yang tidak cocok
    ditolak.
  - `ring` memverifikasi RSA PKCS#1 SHA-256 langsung dari `n` dan `e`,
    2048 sampai 8192 bit.
  - **Batas:** `ring` menutup trait `SecureRandom`, jadi kunci dan tanda
    tangan P-256 selalu memakai acak sistem dan **tidak berulang di
    `Crypto.withSeed`**. Test memakai kunci tetap.
- **Pertanyaan 1: bentuk di `Crypto`.**
  - (a) Submodul dengan tipe kunci sendiri; fungsi Ed25519 yang ada tidak
    berubah:
    - `Crypto.P256`: `keyPair()`, `sign(k, data)` (64 byte),
      `verify(k, data, signature)`, `verifyDer(k, data, signature)`,
      `publicKey(raw)` dan `publicKeyBytes` (65 byte, `04||x||y`),
      `privateKey(der)` dan `privateKeyBytes` (PKCS#8);
    - `Crypto.Rsa`: `publicKey(~n, ~e)` dan `verify` (PKCS#1 SHA-256).
      Tanpa membuat kunci dan tanpa menandatangani.
  - (b) `Crypto.publicKey` dan `privateKey` menjadi satu tipe untuk semua
    algoritma, dengan satu `sign` dan `verify`. Lebih ringkas, tetapi
    mengubah arti `publicKeyBytes` yang ada, dan bentuk DER tetap butuh
    fungsi sendiri.
  - **Usulan:** (a). Kunci dari algoritma lain menjadi type error.
- **Pertanyaan 2: letak JWT.**
  - (a) Modul stdlib `Jwt` (`hex/jwt`), dengan JWK dan JWKS.
  - (b) Paket terpisah; stdlib hanya menambah `Crypto`.
  - **Usulan:** (a), sesuai permintaan. Bagian Hex-nya kecil (`Json`,
    base64url, `Crypto`), dan salah memverifikasi JWT adalah lubang
    keamanan yang umum.
- **Pertanyaan 3: algoritma `Jwt`.**
  - (a) ES256 dan EdDSA untuk membuat dan memeriksa; RS256 hanya
    memeriksa.
  - (b) (a) ditambah HS256 (rahasia bersama, `hmacSha256`).
  - **Usulan:** (a). HS256 bisa ditambah kalau ada yang butuh.
- **Pertanyaan 4: kapan.** M7 tidak memuat ini.
  - (a) Sekarang, sebagai perbaikan di luar fase, di branch sendiri dari
    `main`. Menyentuh `Crypto.hex`, `crypto.rs`, satu modul baru dan
    stdlib §6, bukan compiler yang sedang diubah `m7-f3`.
  - (b) Sesudah M7. Port signin menunggu sampai saat itu.
  - **Usulan:** (a).
- **Aturan `Jwt.verify` (bagian dari usulan 2):**
  - Algoritma ditentukan oleh kunci. `alg` di header harus sama dengan
    itu; `none` selalu ditolak.
  - Di JWKS, kunci dipilih dengan `kid`. Token dengan `kid` yang tidak
    dikenal ditolak.
  - `exp` wajib. `nbf` diperiksa kalau ada. `~issuer` dan `~audience`
    adalah argumen wajib, supaya tidak terlupa.
  - Header `crit` ditolak. `jku`, `jwk` dan `x5u` tidak pernah dipakai.
  - Mengambil JWKS lewat jaringan bukan urusan `Jwt`: program memakai
    `Http.fetch` dan memberi teksnya.
  - Hasilnya `result` dengan sebab bertipe (kedaluwarsa, tanda tangan
    salah, dan seterusnya), dan klaim dibaca sebagai `Json.t` atau tipe
    dengan `@deriving(Json)`.
- **Di luar ini:** CBOR dan COSE untuk passkey ditulis di paket `signin`.
- **Keputusan:** (a) untuk keempat pertanyaan (Damaera, 2026-12-23).
- **Rincian saat dibuat (2026-12-23):**
  - Kunci membawa algoritmanya: `Jwt.SignEs256` dan `SignEdDsa` untuk
    membuat, `VerifyEs256`, `VerifyEdDsa` dan `VerifyRs256` untuk
    memeriksa.
  - `Jwt.sign` selalu menulis `kid`, dan menulis `iss`, `aud`, `iat` dan
    `exp` di atas klaim bernama sama. `~expiresAt` adalah `Date.t`.
  - Token tanpa `kid` diterima hanya kalau set berisi tepat satu kunci.
  - `Crypto.Rsa.publicKeyParts` ditambahkan, supaya `Jwt.keySetToJson`
    bisa menulis kunci RSA. Tidak ada di usulan.
  - Bagian token harus base64url tanpa padding dan tanpa spasi, jadi satu
    token hanya punya satu bentuk.
  - Kunci JWKS yang tidak dikenal atau rusak dilewati (RFC 7517 §5).
  - Titik P-256 di luar kurva tidak ditolak `publicKey`, tetapi tidak ada
    tanda tangan yang benar untuknya.
- **Status:** diputuskan; dan dibuat.

## [2026-12-23] D371. Turso menjadi paket GitHub, bukan modul bawaan
- **Konteks:** `hex/turso` (D198, D201, D334) ada di runtime setiap
  instalasi, padahal Turso masih beta. Tanpa `turso_core` dan
  `turso_sync_engine`, pohon dependency `hex-runtime` turun dari 223 ke
  sekitar 99 crate. Paket native dari git baru dites dengan repo lokal dan
  crate satu fungsi; belum ada paket besar yang dipasang dari GitHub.
- **Pertanyaan 1: letak Turso.**
  - (a) Paket sendiri di repo GitHub, dipasang dengan `hex add`.
  - (b) Tetap modul bawaan.
  - **Usulan:** (a).
- **Pertanyaan 2: dialek.** `Query` dan `schema` di compiler hanya mengenal
  dialek modul bawaan.
  - (a) Paket memakai dialek `Sqlite` (`Turso.t` = `Sqlite.t`), dan skema
    ditulis dengan `Sqlite.schema`. Compiler tidak berubah, tetapi tipe
    database Turso dan SQLite tidak lagi dibedakan.
  - (b) Cara bagi paket untuk menyatakan dialeknya sendiri: fitur bahasa
    baru, di luar spec.
  - **Usulan:** (a).
- **Pertanyaan 3: `hex db`.** Ia membuka file Turso lewat `Turso.connect`.
  - (a) Dilepas dulu; migrasi lewat `Query.migrate` saat program mulai.
    `hex db generate` tetap jalan, karena SQL-nya SQL SQLite.
  - (b) `hex db` memuat driver dari paket.
  - **Usulan:** (a).
- **Akibat:** `Tls.context` tidak bisa diterima crate native di luar
  runtime, jadi `Turso.Writer` menerima sertifikat dan kunci sebagai PEM.
  Paket dari git dibuild dari sumber, jadi pemakainya butuh Rust.
  Penerimaan M7 (T436) memakai paket ini.
- **Urutan:** (1) paket lokal: linking (`ring` dan `rustls` ada di runtime
  dan di paket), `Query` dan replikasi, dengan kedua backend, di macOS dan
  Linux; (2) repo GitHub bertag `v0.1.0` dan `hex add` dari cache kosong;
  (3) baru Turso dihapus dari stdlib, compiler, `hex db` dan runtime, dan
  spec diperbarui. Kalau (1) gagal, stdlib tidak berubah.
- **Keputusan:** (a) untuk ketiganya (Damaera, 2026-12-23).
- **Hasil percobaan lokal (2026-12-23, `~/Code/hex-turso`):**
  - macOS arm64 dan Linux arm64, Cranelift dan LLVM: program driver,
    transaksi serentak, `Query`, penulis dengan TLS dan replica dari
    `package.rs` dan `db.rs` jalan lewat paket. x86-64 belum diuji.
  - Di Linux paket baru bisa di-link sesudah Turso dilepas dari runtime
    (diuji di salinan): `turso_core` mengekspor simbol C yang bentrok kalau
    ada dua. `ring` dan `rustls` tidak bentrok. Jadi langkah (3) harus
    terjadi sebelum paket bisa dipakai di Linux.
  - Di Linux, dalam container yang sibuk, `a_writer_that_stops_sends_what_
    is_left` dan `reads_go_on_while_the_replica_applies` melewati batas
    waktunya: versi bawaan 3 dari 3 kali, paket 2 dari 3. Satu
    `SQLITE_BUSY` di program driver (LLVM) tidak terulang: 0 dari 40 kali di
    kedua versi. Versi bawaan sekali gagal di `a_writer_killed_goes_on`
    dengan `SQLITE_CORRUPT` ("WAL has committed frames but logical log
    header is missing"); belum ditelusuri.
  - Pemindai `#[export]` di `native.rs` membaca literal `b'"'` sebagai awal
    string dan melewatkan export sesudahnya tanpa error. Paket memakai
    `b'\x22'`.
  - Paket tidak bisa membaca `Duration.t`, jadi `waitFor` menerima `~ms`.
  - Modul paket ada di bawah nama paketnya: `Turso.Turso.connect`;
    diselesaikan D382.
- **Urutan dibalik (Damaera, 2026-12-23),** karena bentrokan simbol di
  Linux: Turso dilepas dari Hex dulu di branch `turso-package`, lalu repo
  GitHub dan `hex add` dites dengan compiler dari branch itu; branch
  digabung ke `main` sesudah tes GitHub lolos.
- **Dibuat (2026-12-23):** Turso dilepas dari stdlib, compiler, `hex db`
  dan runtime (paket di `Cargo.lock`: 385 menjadi 241). Program tes dan
  benchmark tulisnya pindah ke repo paket (`tests/run.sh`,
  `bench/write.sh`); contoh writer dan replica-nya tidak ikut di repo
  ini. Repo: `github.com/hex-dot-sh/turso-replica`, publik (Damaera).
  Nama repo diganti dari `turso` (Damaera, 2026-12-24); nama paketnya
  tetap `turso`, jadi modulnya tetap `Turso`.
  Dua kesalahan `hex` yang ditemukan paket ini diperbaiki: `hex db` dan
  `hex doc` menulis jembatan `[native]` sendiri, jadi jalan sebelum build
  pertama; dan pemindai `#[export]` mengenal literal karakter `'"'`.
- **Masih terbuka:** `SQLITE_CORRUPT` sesudah penulis dimatikan paksa, dan
  cara paket membaca `Duration.t`.
- **Status:** diputuskan dan dibuat.

## [2026-12-23] D372. Setiap tombol Run harus jalan (mengubah D352)
- **Konteks:** Damaera: "ada beberapa yang ga runnable, coba cek semua
  nya". Semua tombol Run di 160 halaman ditekan: dari 1.652 program,
  184 gagal. 15 memang contoh error, 35 benar tetapi layanan Run salah
  membungkusnya, 134 potongan program yang memakai nama dari luar.
- **Keputusan (Damaera, 2026-12-23: "Setuju semua usulan, kerjakan"):**
  - Layanan Run menjalankan juga contoh yang berupa test, benchmark,
    fuzz, dua fungsi `and`, `return` lepas, dan beberapa file.
  - Potongan di pelajaran, panduan dan buku bahasa dilengkapi. Nama yang
    kurang datang dari modul `Setup`, yang ikut dikirim dan disebut di
    bawah editornya. Di `reference.md` hanya kode contoh yang berubah.
  - Potongan di pustaka tampil sebagai kode biasa, tanpa Run.
  - Program server dijalankan di port kosong, ditanya `GET /`, jawabannya
    ditampilkan sebagai teks, lalu dihentikan (dulu hanya di-build).
    Panel browser tidak dibuat ("ga jadi, g usah kasih browser").
  - Test `docs_run` menekan semua tombol.
- **Tempat daftarnya:** `site/web/content/run.txt`, bukan label pagar di
  `lib/`: label ketiga (`hex ignore ...`) tidak dikenal compiler.
- **Yang tetap tanpa Run:** contoh `Native.slugify` di bab 13 reference,
  karena butuh crate Rust.
- **Nomor:** D370 milik `Jwt`, D371 milik paket Turso; commit pertamanya
  menyebut D371.
- **Status:** diputuskan dan dibuat.

## [2026-12-23] D373. Calon tipe untuk record yang ditebak dari nama field
- **Nomor:** D372 (tombol Run) dipakai branch `learn`.
- **Konteks:** spec §7 hanya menulis "The type is inferred from the fields
  used; annotate when two types share field names". Tipe mana yang boleh
  menjadi calon tidak disebut. Checker memakai semua record yang sudah
  dibaca di seluruh program (`fields` di `check.rs`), tanpa melihat `pub`,
  `opaque`, atau paketnya. Ini berlaku untuk literal, pola `let {a, b} = v`,
  dan `x.a` ketika tipe `x` belum diketahui. Akibatnya, dicoba 2026-12-23:
  - Record `{kid, key}` di file lain sebuah program, walau privat, membuat
    `Jwt.hex` di stdlib gagal dikompilasi. `Jwt` sudah diberi anotasi
    (D370), tetapi modul dan paket lain masih bisa kena.
  - Dua file dengan record privat yang field-nya sama: literal di file
    kedua disebut ambigu, dan anotasi yang disarankan bisa memakai tipe
    yang privat di file lain. Sudah pernah dicatat, belum ditangani
    ("Di luar `Formal`", FV16).
  - `{zip: "1", zap: "2"}` di `Bb.hex` diam-diam menjadi tipe privat milik
    `Aa.hex`, padahal menulis `Aa.a` di sana adalah error. `x => x.zap`
    juga begitu.
  - `{kid: Some("a"), key: "z"}` di program dianggap tipe privat `Jwt`,
    dengan error yang menunjuk ke `hex/Jwt.hex`.
  - Hasilnya bergantung pada urutan file dibaca: record yang sama di file
    utama tidak mengganggu `Jwt`.
- **Pertanyaan 1: tipe mana yang menjadi calon.**
  - (a) Hanya tipe yang bisa ditulis sebagai anotasi di file itu, dan yang
    field-nya boleh dibaca di sana: tipe file itu sendiri; tipe `pub`;
    tipe `pub(package)` di paket yang sama. Tidak termasuk tipe `opaque`
    dari modul lain, dan tidak termasuk tipe program di dalam stdlib.
    File test tetap melihat tipe privat modulnya (D268).
  - (b) Hanya tipe yang ada di scope, seperti konstruktor (D331): tipe
    `pub` modul lain butuh `open` atau anotasi. Paling konsisten, tetapi
    program yang sekarang memakai literal untuk tipe `pub` modul lain
    menjadi error.
  - (c) Tetap seperti sekarang; stdlib dan paket menulis anotasi sendiri.
  - **Usulan:** (a).
- **Pertanyaan 2: kalau masih ada beberapa calon.** Contohnya record di
  file sendiri dan record `pub` di modul lain dengan field yang sama.
  - (a) Kalau tepat satu calon berasal dari file itu sendiri, itu yang
    dipilih. Selain itu tetap error yang meminta anotasi.
  - (b) Selalu error, seperti sekarang.
  - **Usulan:** (a). Dengan (b), record `pub` di program masih bisa
    merusak paket yang tidak menulis anotasi. Aturan ini dipakai terakhir,
    sesudah "semua field ada" dan "tidak ada field yang kurang", jadi
    hanya mengubah kode yang sekarang error.
- **Pertanyaan 3: pesan kalau satu-satunya tipe yang cocok tidak boleh
  dipakai.**
  - (a) Sebut tipenya: "type `a` is private to `Aa.hex`", dengan saran
    `pub type` atau membuat tipe sendiri. Untuk tipe `opaque`, pesan yang
    sekarang dipertahankan. Tipe privat paket lain dan stdlib tidak
    disebut.
  - (b) "no type has a field `zip`" saja.
  - **Usulan:** (a).
- **Akibat:** kode yang tanpa sadar memakai tipe privat modul lain menjadi
  error, dan harus menandainya `pub` atau membuat tipe sendiri. Program lain
  yang sekarang jalan tidak berubah artinya.
- **Yang tersisa:** dua tipe `pub` dari dua modul lain tetap ambigu, dan
  tetap meminta anotasi.
- **Percobaan (2026-12-23, usulan 1 dan 2, tidak di-commit):** kecil, hanya
  di `check.rs`. Test `hex-types` lolos semua. Semua paket di `examples`,
  `site` dan `bench`, dan signin, tetap jalan tanpa diubah. Kasus di atas
  menjadi benar, atau error di file yang tepat. Test `hex-cli` belum
  dijalankan.
- **Keputusan:** (a) untuk ketiganya (Damaera, 2026-12-23).
- **Rincian saat dibuat (2026-12-23):**
  - Tipe `pub` di dalam `module` yang tidak `pub` juga bukan calon, karena
    tidak bisa ditulis dari file lain.
  - Tipe privat hanya disebut di pesan kalau ia punya semua field yang
    dipakai.
  - Saran salah ketik hanya memakai field dari tipe yang boleh dipilih.
- **Status:** diputuskan dan dibuat.

## [2026-12-23] D374. Data pencarian dan CSS disiapkan sekali (DEP4)
- **Konteks:** diukur di container 256 MB dengan satu core: `search.json`
  (509 KB) disusun dari semua halaman di setiap permintaan, 41 per detik,
  dan sepuluh sekaligus menghabiskan memori, jadi server mati. Cek DEP4
  tidak menemukannya karena meminta file itu hanya tiga kali.
- **Keputusan (Damaera, 2026-12-23: "Ya, kerjakan perbaikan data
  pencariannya, lalu ukur ulang"):** `Prepared.keep` membuat kedua jawaban
  itu sekali, polos dan terkompresi. `cache-control: no-cache` dengan
  `etag`: browser menyimpannya dan bertanya apakah masih sama (304 tanpa
  isi), jadi versi baru langsung terlihat.
- **Di luar ini:** halaman HTML masih dirender di setiap permintaan dan
  dikirim tanpa kompresi.
- **Status:** diputuskan dan dibuat.

## [2026-12-23] D375. hex.sh: halaman di Cloudflare, Run di Fly.io (mengubah D361)
- **Asal:** disampaikan sesi `m7-f3`; Damaera menjawab di sana "setuju,
  halaman di Cloudflare, runner di Fly.io", lalu "setuju, arsip di R2,
  halaman terbit duluan". Di sesi `learn`, hari yang sama, ia meminta
  "buat hex-site di Fly.io dan tambahkan install.sh nya".
- **Isi:**
  - (a) Halaman dilayani dari `dist/` hasil `web --build`, bukan oleh
    binary `web`.
  - (b) Cloudflare untuk halaman; Fly.io hanya untuk Run
    (`web --only-run`, `run.hex.sh`), yang tetap menyusul.
  - (e) Halaman terbit sekarang. `/install` berkata Hex belum dirilis.
  - (f) Pemasangan menyusul; arsipnya di R2 selama repo masih privat.
- **Masih terbuka:** nasib `scripts/site-image*.sh` dan `Prepared`
  (D374). Aplikasi kosong `hex-site` dihapus (Damaera, 2026-12-24); nama
  versi pratinjau dijawab D377.
- **Harus dicek:** 404 dan tipe isi `/install.sh` di Cloudflare. Run di
  Fly.io butuh build release x86-64, yang gagal sampai D376.
- **Keputusan:** dikonfirmasi Damaera di sesi `learn` (2026-12-23: "Ya,
  pakai rencana itu").
- **Dibuat:** `scripts/site-deploy.sh` dan `site/cloudflare/`
  (`wrangler.jsonc`, `_headers`), tanpa skrip Worker. Dicoba di emulator
  `wrangler dev`: alamat tanpa garis miring, 404, dan tipe isi benar.
- **Diterbitkan:** 2026-12-24, atas permintaan Damaera, di akun
  Cloudflare contoh-mail: `https://hex.sh`. `scripts/site-check.py`
  mendapati 175 alamat sama dengan build.
- **Status:** diputuskan dan terbit; "masih terbuka" di atas tetap.

## [2026-12-23] D376. Hasil banyak nilai di x86-64 (perbaikan D309)
- **Konteks:** `hex build --release --target x86_64-linux` atas `site/web`
  berhenti: "LLVM ERROR: failed to perform tail call elimination on a call
  site marked musttail". D309 mengembalikan tag dan sampai empat slot field
  sebagai beberapa nilai. `tailcc` di x86-64 mengembalikan paling banyak
  tiga bilangan bulat atau alamat di register (arm64 delapan). Lebih dari
  itu LLVM memakai memori, dan `musttail` tidak bisa dibuat. Kena semua
  program x86-64 (Linux dan macOS) dengan panggilan ekor yang hasilnya tag
  dan tiga field bulat, `Some`/`Ok` besar, atau dua `i128`.
- **Opsi:** (a) yang tidak muat dibawa register XMM (ada empat, sama dengan
  batas slot D309); (b) pointer keluaran sebagai argumen; (c) batas slot
  lebih kecil di x86-64, jadi kembali ke objek.
- **Keputusan:** (a) (Damaera: "perbaiki bug compilernya di sini"; bentuknya
  pilihan pelaksana): tanpa memori dan tanpa objek, arm64 tidak berubah,
  dan hanya di `llvm.rs` (`Gen::carried`). `musttail` tetap (§5).
- **Status:** dibuat. Test: `tail_calls_return_many_parts` dan
  `a_tail_call_that_returns_many_parts_compiles_for_every_target`.

## [2026-12-24] D377. Pemegang hak cipta dan nama versi pratinjau (REL6, D361 (g))
- **Konteks:** `Cargo.toml` menulis `MIT OR Apache-2.0` (D315 (b)), tetapi
  tidak ada berkas lisensi, dan pemegang hak ciptanya belum disebut.
  Pemasangan dari hex.sh butuh nama versi untuk binary pratinjau.
- **(a) Pemegang hak cipta.** Nama pribadi, atau "The Hex Authors".
  Usulan: yang kedua, tetap cocok kalau ada kontributor.
- **(b) Nama versi.** Usulan: `0.1.0-pre.1` dan seterusnya, "belum
  stabil, bisa berubah tanpa pemberitahuan".
- **Keputusan:** (a) "The Hex Authors", (b) `0.1.0-pre.1` (Damaera,
  2026-12-24).
- **Nomor:** D365–D376 dipakai branch lain atau arsip M7. (b) juga
  ditulis di D361 (g), di branch `learn`.
- **Sesudahnya (Damaera di sesi `learn`, 2026-12-24):** lisensinya tetap
  `MIT OR Apache-2.0`, ditanyakan dua kali karena sesi lain mencatat "MIT
  saja". `0.1.0-pre.1` untuk macOS arm64 tetap terbit; Linux ikut di
  `0.1.0-pre.2`, yang dibangun sesudah riwayat git dibersihkan.
- **Status:** diputuskan; `0.1.0-pre.1` terbit untuk macOS arm64.

## [2026-12-23] D379. Paket `[native]` dan versi Rust yang berbeda di Linux
- **Konteks:** `libhex_runtime.a` dan arsip crate `[native]` masing-masing
  memuat `std` Rust. Kalau versinya sama, linker memakai satu. Kalau
  berbeda, nama simbolnya berbeda, keduanya ikut, dan
  `rust_eh_personality` (satu-satunya nama yang tidak dibedakan) bentrok:
  `multiple definition`. Ketahuan dengan runtime dari Rust 1.100.1 dan
  paket `turso` dari 1.99.1. Pengguna Hex hasil unduhan hampir pasti
  punya versi lain. macOS tidak terkena.
- **Opsi:**
  - (a) `-Wl,--allow-multiple-definition` di Linux kalau program punya
    crate `[native]`. Yang dipakai definisi pertama. Akibatnya bentrokan C
    yang sungguhan (dua salinan satu pustaka dengan versi berbeda) juga
    tidak lagi menjadi error.
  - (b) `rust_eh_personality` di arsip crate dijadikan lokal dengan
    `objcopy` sebelum linking: bentrokan lain tetap error, tetapi butuh
    `objcopy`, juga saat cross-compile.
  - (c) Paket wajib dibuild dengan versi Rust yang sama dengan runtime
    (`rustup` mengunduhnya).
  - **Usulan:** (b) kalau `objcopy` bisa diandalkan di semua target, kalau
    tidak (a).
- **Percobaan:** dengan (a) semua tes paket `turso` lolos di Linux arm64
  dengan kedua versi itu (debug).
- **Keputusan:** Damaera 2026-12-24: simbolnya disembunyikan (b).
- **Yang dibuat:** `objcopy` tidak dipakai. `hex` sendiri menyalin arsip
  crate ke folder sementara dan mengubah `rust_eh_personality` di sana dari
  `GLOBAL` menjadi `WEAK`, dengan crate `object` yang sudah dipakai
  (`crates/hex-cli/src/link.rs`). Definisi milik runtime yang dipakai;
  bentrokan nama lain tetap error. Hanya di Linux.
- **Status:** diputuskan dan dibuat.

## [2026-12-23] D380. `Console.log` yang tertahan saat stdout bukan terminal
- **Nomor:** semula D376, yang dipakai `main` untuk LLVM di x86-64; D377
  sampai D379 dipakai branch lain.
- **Konteks:** D36 memilih buffer 8 KB kalau stdout pipe atau file, seperti
  stdio C. Buffer itu ditulis saat penuh, saat program selesai atau panic,
  sebelum tulisan ke stderr, dan sekali ketika server mulai (T79).
  Ditemukan di contoh signin: kode login dari `Console.log` di sebuah
  handler tidak pernah muncul di keluaran server. Dicoba 2026-12-23,
  macOS, stdout ke file:

  | Program | Dihentikan dengan | Tulisan yang tertahan |
  | --- | --- | --- |
  | `Http.serve` | masih berjalan | belum terlihat sampai 8 KB |
  | `Http.serve` | SIGTERM, SIGINT | ditulis semua |
  | `Http.serve` | SIGKILL | hilang |
  | tanpa server (`Task.sleep`, worker) | masih berjalan | belum terlihat sampai 8 KB |
  | tanpa server | SIGTERM, SIGINT | hilang semua |
  | apa pun | selesai, `Error` dari `main`, panic | ditulis semua |

  Program tanpa server tidak menangani sinyal, jadi langsung dimatikan
  sistem. Ini mengenai program di Docker atau systemd, yang stdout-nya
  selalu pipe. Spec tidak menyebut kapan stdout ditulis.
- **Pertanyaan 1: kapan stdout yang bukan terminal ditulis.**
  - (a) Seperti sekarang, dan juga paling lama 100 ms sesudah tulisan
    pertama yang tertahan. Program yang mencetak banyak tetap menulis per
    8 KB. Yang bisa hilang saat dimatikan hanya 100 ms terakhir.
  - (b) Selalu per baris. Tidak ada yang hilang, tetapi mencetak banyak
    baris lebih lambat: 2 juta baris 0,34 s dengan buffer, dan 1,45 s
    sampai 1,81 s per baris (diukur dengan `Console.error`, yang menulis
    per baris, `--release`, ke `/dev/null`).
  - (c) Per baris sesudah server mulai, selain itu tetap seperti sekarang.
    Worker tanpa server tetap kena.
  - (d) Tetap; dokumentasi menyarankan `Console.error` atau `Log`.
  - **Usulan:** (a).
- **Pertanyaan 2: SIGTERM dan SIGINT di program tanpa server.**
  - (a) Tidak ditangani, seperti sekarang. Dengan 1 (a), yang hilang paling
    banyak 100 ms terakhir.
  - (b) Runtime menulis buffer dulu, lalu berhenti dengan sinyal yang sama.
    Tidak ada yang hilang, tetapi semua program mendapat penangan sinyal.
  - **Usulan:** (a). (b) bisa ditambah kalau ternyata masih mengganggu.
- **Keputusan:** (a) untuk keduanya (Damaera, 2026-12-23).
- **Hasil (2026-12-24):** mencetak 5 juta baris, `--release`, median 31 kali:
  119,3 ms sebelum dan 119,2 ms sesudah ke `/dev/null`; 136,7 ms dan
  134,7 ms ke file. Statistik `bench/check.sh --stats-only` tidak berubah.
- **Status:** diputuskan dan dibuat.

## [2026-12-24] D381. Replica Turso yang bangun dari suspend (mengubah D334 (e), D363)
- **Nomor:** D377 sampai D380 dipakai branch lain.
- **Konteks:** replikasi dicoba di Fly.io (satu writer dengan volume,
  empat replica, Singapura). Tidak ada tulisan yang dijawab 200 yang
  hilang saat scale up, scale ke 0, stop, suspend dan SIGKILL. Dua celah:
  - (1) Replica yang bangun dari suspend menjawab data lama dengan
    `ready: true` dalam 11 dari 12 kali bangun. `ready` memakai umur kabar
    terakhir dari writer, dan jam mesin ikut berhenti saat suspend, juga
    jam dinding sampai NTP menyamakannya.
  - (2) Replica yang tidur sampai tempatnya tidak disimpan writer lagi
    berhenti mengikuti selamanya (D334 (e)). Mesin yang di-suspend tidak
    pernah start ulang, jadi ia tidak pernah mengambil salinan baru.
- **(a) `ready`.**
  - (1) Ditanyakan ke writer setiap kali, lewat koneksi sendiri: siap
    kalau replica sudah sejauh posisi writer saat ditanya, atau sampai di
    sana dalam 1 s.
  - (2) Batas umur kabar diperpendek: jam yang berhenti tetap tidak
    terlihat.
  - **Dipilih:** (1). Harganya satu koneksi pendek ke writer per
    `Turso.replication` di replica; `waitFor` dan `position` tidak berubah.
- **(b) Replica yang tertinggal.**
  - (1) Writer mengirim salinan di koneksi yang sama; replica membukanya
    di samping database lama, lalu panggilan berikutnya memakai yang baru.
  - (2) Tetap berhenti, dan program yang me-restart dirinya.
  - **Dipilih:** (1). Baca tidak berhenti, transaksi yang terbuka selesai
    di database lama, dan disk memuat keduanya selama itu. Writer lain di
    alamat yang sama tetap membuat replica berhenti.
- **Akibat:** versi kawat menjadi 2. Writer dan replica memang harus dari
  versi Hex yang sama.
- **Keputusan:** memperbaiki keduanya, dan (b) (1) (Damaera, 2026-12-24:
  "setuju, perbaiki dua-duanya"). Bentuk (a) pilihan pelaksana.
- **Status:** diputuskan dan dibuat di paket `turso` (D371), v0.2.0.

## [2026-12-23] D382. Modul bernama sama dengan paketnya adalah paket itu
- **Konteks:** modul sebuah dependency ada di bawah nama paketnya, jadi
  `src/turso.hex` di paket `turso` adalah `Turso.Turso`. Spec stdlib §9
  menyimpan ini sebagai pertanyaan terbuka (`Mysql.connect` atau
  `Mysql.Driver.connect`), dan contoh `Slugify` di reference §13 sudah
  terbaca seperti bentuk pendek.
- **Opsi:**
  - (a) Modul yang bernama sama dengan paketnya adalah isi utama paket:
    `Turso.connect`, `Turso.t`.
  - (b) Aturan tetap; paket memilih nama lain (`Turso.Db.connect`).
  - **Usulan:** (a).
- **Aturan:** nama diambil dari nama paket, bukan dari `as`; `as` hanya
  mengganti nama di pemakainya. Modul lain paket tetap di sampingnya
  (`Turso.Replica`), dan file menang atas modul bersarang yang bernama
  sama. `Turso.Turso` tetap jalan. File lain di paket itu memakai `Turso`
  seperti saat paketnya dibuild sendiri. Pesan error, dokumentasi dan
  completion menulis `Turso.t`. Paket tanpa modul utama tidak berubah.
- **Keputusan:** (a) (Damaera, 2026-12-23).

## [2026-12-24] D383. Build `--release` di-cache dan paralel (FV34, mengubah D69)
- **Konteks:** `--release` mengompilasi seluruh program sebagai satu modul
  LLVM, di satu thread, dan tanpa cache (D69). Situs hex.sh butuh 47,6 s
  CPU, lawan 2,0 s untuk build debug, juga saat tidak ada yang berubah.
- **Opsi:** (a) cache seluruh objek saja; (b) program dibagi menjadi unit
  yang dikompilasi bersamaan dan di-cache satu per satu; (c) seperti (b)
  dengan ThinLTO dari LLVM.
- **Keputusan:** (b). Damaera menyetujui cache lalu paralel (2026-12-24);
  rinciannya dari hasil ukur:
  - Program di bawah 12.000 pernyataan IR tetap satu unit. Yang lebih
    besar dipotong per modul Hex, dan batasnya tidak bergantung pada
    jumlah thread, jadi binary-nya sama di setiap mesin.
  - Tiap unit membawa salinan fungsi kecil (sampai 12 pernyataan) dari
    unit lain untuk di-inline LLVM. Salinan sampai 40 pernyataan menambah
    kerja LLVM 13% tanpa membuat program lebih cepat.
  - Kunci cache adalah SHA-256 dari bitcode sebelum optimasi, prosesor
    dan versi LLVM. File-nya `target/cache/<nama>.release`, terpisah dari
    cache debug.
  - Simbol fungsi memakai nomor urut di antara nama yang sama, bukan
    indeks di program, supaya satu fungsi baru tidak mengubah semua unit.
  - Cache satu objek utuh dari FV34 (`<nama>-release`, branch
    `formal-verify`) dihapus saat `main` digabung (2026-12-25): cache per
    unit mencakupnya, dan sesudah edit hanya unit yang berubah dikompilasi.
- **Nomor:** D378–D382 dipakai branch lain.
- **Status:** diputuskan; dikerjakan di branch `release-units`.

## [2026-12-24] D384. Dasar libc untuk `hex` di Linux (REL3)
- **Pertanyaan:** binary `hex` di arsip Linux memakai glibc lama atau musl
  statis. Program yang dibuat `hex build` ditaut `cc` di mesin pengguna
  (D88), jadi `libhex_runtime.a` di arsip harus cocok dengan libc mesin
  itu, apa pun pilihannya.
- **Percobaan (2026-12-24, Docker arm64, LLVM 19, Rust 1.99.1, `ff720ae`,
  di-strip):**

  | | glibc, dibangun di Debian 11 | musl statis, dibangun di Alpine 3.22 |
  | --- | --- | --- |
  | Yang dibutuhkan | glibc 2.30, `libgcc_s` | tidak ada |
  | `hex`, dan sesudah gzip | 118 MB, 37 MB | 139 MB, 51 MB |
  | Ubuntu 22.04 | `examples/m1` lolos, kedua build | tidak dicoba |
  | Debian 12 | lolos, kedua build | lolos, dengan runtime glibc |
  | Alpine 3.22 | tidak jalan | lolos, dengan runtime musl |
  | CPU build `todo-api`, terkecil dari 3 | 2,4 s; `--release` 10,9 s | 3,3 s; `--release` 10,3 s |

  Mesinnya sibuk (load sekitar 45), jadi angka CPU hanya kasar. Menaut
  musl butuh `libgcc` dan `libffi.a` yang diberikan dengan tangan.
- **Opsi:**
  - (a) glibc lama: satu arsip per arsitektur untuk distro dengan glibc
    2.31 ke atas (Debian 11, Ubuntu 20.04 dan yang lebih baru). Alpine
    tidak didukung.
  - (b) musl statis dengan runtime glibc: `hex` jalan di mana saja, tetapi
    di Alpine programnya tidak bisa ditaut tanpa runtime musl.
  - (c) musl statis dengan kedua runtime, dan `hex` memilih menurut libc
    mesinnya: Alpine didukung penuh. Arsip lebih besar, dan pemilihan
    runtime harus dibuat.
- **Usulan:** (a) untuk pratinjau dan v0.1. (c) bisa menyusul kalau ada
  yang memintanya, tanpa mengubah susunan arsip bagi pengguna glibc.
- **Keputusan:** (a) (Damaera, 2026-12-24), sesuai usulan.
- **Nomor:** semula D378, lalu D380 di branch `m7-f3`; diganti D384 saat
  merge ke `main` (2026-12-25), karena D380 di sana milik `Console.log`.
- **Status:** diputuskan; dikerjakan di REL3.

## [2026-12-25] D386. Versi `hex-ffi` dan letaknya di arsip rilis (D117, REL4)
- **Yang ditemukan** (saat `examples/m7` memakai paket `turso`, D371):
  - `hex-ffi` ikut versi workspace, jadi commit versi `0.1.0-pre.1`
    membuat setiap paket native yang sudah terbit gagal di-build: paket
    meminta `hex-ffi = "0.0.1"`, dan `[patch]` (D117) memberi versi lain.
    Mengganti permintaan di paket tidak cukup: `Cargo.lock` paket mencatat
    versi itu, dan `hex` mem-build dengan `--locked`, jadi setiap rilis
    Hex berikutnya merusaknya lagi.
  - Arsip rilis tidak membawa `hex-ffi`. `hex` yang dipasang dari arsip
    hanya bisa mem-build paket native di mesin yang punya sumber Hex.
- **Dibuat:**
  - `hex-ffi` dan `hex-ffi-macros` punya versi sendiri, tetap `0.0.1`,
    dan hanya naik kalau yang dilihat paket berubah. Paket yang sudah
    terbit jalan tanpa diubah.
  - Arsip berisi `bin/hex-ffi/` dan `bin/hex-ffi-macros/`, letak yang sudah
    dicari `hex` menurut D117, dan `install.sh` memasangnya.
- **Status:** dibuat (2026-12-25), sebagai perbaikan supaya D117 dan D371
  berlaku di `hex` yang dirilis; dilaporkan ke Damaera.

## [2026-12-25] D387. `Htmx` menjadi paket GitHub, bukan modul bawaan
- **Konteks:** Hex sebaiknya hanya memuat dasar HTML dan HTTP, dan
  mengeluarkannya sebelum v0.1 tidak merusak program siapa pun. Contohnya
  D371 (Turso).
- **Keputusan** (Damaera, 2026-12-24; urutannya 2026-12-25):
  - Paket `htmx` di repo publik `hex-dot-sh/htmx`, lisensi MIT OR
    Apache-2.0. Kode pemakai tetap `Htmx.target(...)` (D382), dengan satu
    baris di `hex.toml`.
  - `PageTest` tetap di Hex dan tetap mengikuti `hx-*`; `PageTest.trigger`
    memakai tipenya sendiri, bukan `Htmx.trigger`.
  - `hex html-to-hex` dan saran di pesan error tetap menulis `Htmx...`,
    dengan petunjuk `hex add` kalau paketnya belum ada.
  - `examples/m5`, `m6`, `m7` dan `examples/learn-notes` memakai paket
    dari GitHub dengan versi terkunci; server Run situs sudah membawanya.
  - Dikerjakan sebelum `0.1.0-pre.2`, bukan sesudahnya.
- **Percobaan lokal (2026-12-25, `~/Code/hex-htmx`):** `Htmx.hex` jalan
  sebagai paket tanpa perubahan lain begitu empat fungsi `pub(package)`
  dibuka: `Duration.nanoseconds`, `Attr.parts`, serta `one` dan `alone` di
  `Html.Css.Selector`. Baru satu program kecil, build debug di macOS.
- **Pertanyaan: bagaimana paket mendapat yang diberikan keempat
  fungsi itu?**
  - (a) Tiga fungsi publik baru di stdlib, untuk paket siapa pun:
    `Duration.toMilliseconds(d)`, `Attr.toPair(a)` (nama dan nilainya), dan
    `Html.Css.Selector.toString(s)`. `one` ditulis paket di atas
    `toString`.
  - (b) Paket menyalin bagian yang ia butuhkan: penulis selector dengan
    escape-nya ada di dua tempat, dan panjang `Duration` serta isi
    `Attr.t` tidak bisa dibaca dari luar tanpa mengurai teksnya.
  - (c) Compiler memberi paket `htmx` akses khusus: aturan bahasa untuk
    satu paket, dan pustaka lain tidak bisa dibuat setara.
  - **Usulan:** (a).
- **Keputusan:** (a) (Damaera, 2026-12-25).
- **Dibuat (2026-12-25):** paket `htmx` v0.0.1, dipasang dengan
  `hex add github.com/hex-dot-sh/htmx`.
  - Empat test htmx pindah dari repo ini ke paketnya. Hasilnya sama persis,
    kecuali awalan 17 pesan panic: teks selector kini ditulis
    `Html.Css.Selector.toString`.
  - Test yang memakai `Htmx` mengambil paketnya dari GitHub sekali, ke
    `target/tmp` (`crates/hex-cli/tests/common/htmx.rs`).
  - Run di situs tidak mengambil paket. Program satu file yang menyebut
    `Htmx` mendapat modulnya dari image (`RUN_HTMX`).
  - Bagian htmx di stdlib §5 pindah ke `docs/guide.md` di paketnya.
- **Status:** diputuskan dan dibuat di branch `htmx-package`.

## [2026-12-25] D388. `hex html-to-hex` dihapus
- **Konteks:** perintah ini mengubah potongan HTML menjadi kode Hex (T130,
  D101). Tidak ada contoh, situs atau bagian compiler yang memakainya.
  Kodenya sekitar 2.000 baris, sebagian besar kosakata htmx yang harus
  mengikuti paket `htmx`, padahal paket itu di luar repo ini (D387).
- **Keputusan** (Damaera, 2026-12-25): dihapus, sebelum `0.1.0-pre.2`.
  Bagian D387 tentang perintah ini tidak berlaku lagi.
- **Yang tetap:** saran di pesan error untuk selector dan target yang
  ditulis sebagai string (`crates/hex-types/src/css.rs`), dengan test yang
  mencocokkan daftar elemennya dengan `Html.hex`.
- **Status:** dibuat di branch `drop-html-to-hex`.

## [2026-12-25] D389. Yang tetap di stdlib, dan yang menjadi paket (mengubah D172, D267, D328)
- **Konteks:** sesudah Turso (D371) dan `Htmx` (D387), Damaera: isi stdlib cukup yang sekarang; UI dan WASM
  menjadi paket terpisah, dan rencananya diubah.
- **Keputusan** (Damaera, 2026-12-25):
  - **`Ui` menjadi paket sendiri,** bukan modul bawaan, dan M8 bukan lagi
    milestone Hex. `docs/plan-m8.md` menjadi draf rencana paket itu.
    Yang sudah diputuskan D172 tentang bentuk `Ui` tetap.
  - **Game engine** juga paket sendiri, kalau jadi dibuat.
  - **WASM keluar dari rencana** (diubah D390 hari itu juga: target
    browser untuk paket, sesudah v0.1). Target `wasm32` dan runtime-nya harus ada
    di compiler dan runtime Hex, jadi tidak bisa seluruhnya menjadi paket;
    hanya jembatan ke browser yang bisa. Run di situs jalan lewat server
    (D352, D375). Dibuka lagi hanya dengan keputusan baru.
  - **`Formal`** (dengan `FormalHtml` dan `FormalPlay`) dipisah sesudah
    v0.1. `hex verify`, `hex test` dan type checker mengenalnya, jadi
    caranya diputuskan dulu.
  - **Situs hex.sh** dipisah sesudah v0.1: `site/web`, `site/cloudflare`
    dan `site/run` pindah; spec, `install.sh`, dan materi Learn dan panduan
    tetap di repo ini, karena test compiler menjalankan contohnya. Aurelle
    boleh menjadi paket lebih dulu. Alasannya: dari 68 commit yang
    menyentuh `site/` sejak 2026-12-01, 40 juga mengubah `lib/`, `crates/`
    atau `docs/spec/`.
  - **Tetap bawaan:** `Jwt` dan `Http.Cookie`
    (umum dipakai; D370 tidak berubah), `Postgres`, `Sqlite`, `Sql` dan `Query` (compiler
    mengenal dialeknya), `PageTest` (D387), `Markdown`, `Toml` dan `Regex`
    (bagian Rust-nya di runtime; sebagai paket native dari git pemakainya
    butuh Rust).
- **Yang dibutuhkan paket `Ui` dan game dari Hex,** sesudah v0.1:
  - task yang tetap di main thread;
  - library sistem yang diminta crate native ikut di-link;
  - `bool` di jembatan `#[export]`.
- **Status:** diputuskan. Belum ada kode yang dipindah.

## [2026-12-25] D390. Target WASM untuk paket `Ui` (mengubah D389)
- **Konteks:** D389 mengeluarkan WASM dari rencana dan hanya membukanya
  lagi dengan keputusan baru. Pada hari yang sama Damaera meminta worktree
  untuk target WASM, supaya paket `Ui` bisa jalan di web. Bagian lain D389
  tidak dipertanyakan: `Ui` tetap paket, dan tidak ada M8. Rancangannya di
  `docs/plan-wasm.md` (draf).
- **Yang baru diketahui (prototipe di luar repo, 2026-12-25):** compiler
  Hex yang ditambal menghasilkan modul wasm32 yang jalan. `examples/m1/`
  dan satu program berbentuk Elm mencetak keluaran yang sama dengan native;
  yang berbentuk Elm 15 KB gzip tanpa DOM. Dua hal tidak ada di D106:
  string pendek di dalam pointer (D131) tidak muat di pointer 32-bit, dan
  backend wasm LLVM belum mendukung `tailcc`. Keduanya punya jalan keluar
  yang sudah dicoba. Prototipe kedua hari itu juga jalan dengan DOM di
  Chrome 159, Firefox 162 dan mesin WebKit Safari 26.6.2.
- **1. Apakah WASM kembali ke rencana?**
  - (a) Ya, hanya target `wasm32-browser` untuk paket seperti `Ui`; tanpa
    island, modul DOM bawaan, atau playground.
  - (b) Tidak; D389 tetap. `Ui` di web memakai `update` di server atau
    halaman statis (D172 butir 3 (b) dan (c)).
  - **Usulan:** (a). Tanpa target ini `Ui` interaktif di web butuh satu
    perjalanan ke server per event, dan bagian compiler-nya tidak bisa
    ditulis sebagai paket.
- **2. Kapan, terhadap v0.1?**
  - (a) Sesudah v0.1.0 terbit (REL20). Yang boleh sekarang hanya prototipe
    kedua di luar repo (WA1).
  - (b) Sekarang, di branch sendiri, digabung sesudah v0.1.
  - (c) Masuk v0.1.
  - **Usulan:** (a). Rilis sedang mengubah build, arsip runtime dan
    `hex-codegen` yang sama, dan `Ui` sendiri baru sesudah v0.1. (b)
    berarti branch panjang yang terus disesuaikan; (c) menunda rilis.
- **3. Tata letak objek di wasm:**
  - (a) wasm32: pointer 32-bit, string pendek sampai 3 byte.
  - (b) `Memory64`: tata letak tetap sama dengan native, tetapi hanya di
    Safari 27.3 (14 Desember 2026) ke atas.
  - **Usulan:** (a), sudah dicoba.
- **4. Cara program menunggu event browser.** `#[export]` tidak menerima
  closure, jadi JavaScript tidak bisa memanggil balik ke Hex.
  - (a) JSPI: fungsi paket seperti `nextEvent()` menghentikan program
    sampai ada event. Tanpa perubahan bahasa, dan bentuk loop-nya bisa sama
    dengan desktop. Butuh Chrome 137, Firefox 153 (Juli 2026) atau Safari
    27 (September 2026).
  - (b) Closure boleh lewat `#[export]`: jalan di browser yang punya tail
    call (Safari 18.2 ke atas), tetapi menambah kemampuan jembatan Rust,
    jadi spec berubah.
  - **Usulan awal:** (a). **Diganti sesudah WA1 menjadi (b).** Safari
    26.6.2 tidak punya JSPI, sedangkan closure jalan di ketiga mesin
    dengan kecepatan yang sama. Harganya spec `#[export]` berubah: satu
    tipe parameter baru, closure yang dipanggil di main thread.
  - **Keputusan:** (b) (Damaera, 2026-12-25).
- **5. Panic di browser:** (a) menghentikan seluruh program, dengan pesan
  di konsol (D106 U5); (b) unwinding lewat exception wasm.
  **Usulan:** (a).
- **Yang ikut diubah:** catatan di D389, roadmap dan `docs/plan-m8.md`
  (sudah). Overview dan reference di WA2. D172 butir 3 (web interaktif
  `Ui`) tetap dijawab di rencana paketnya; jalan (a) di sana terbuka lagi.
- **Nomor:** D390 belum dipakai di branch atau worktree mana pun
  (diperiksa 2026-12-25; tertinggi D389).
- **Status:** butir 1, 2, 3 dan 5 diputuskan sesuai usulan (Damaera,
  2026-12-25: "Lanjut"), lalu butir 4 (b) sesudah mencoba demo WA1. Draf
  spec di `docs/plan-wasm.md` (WA2) dan empat pilihannya disetujui hari itu
  juga. Belum dibuat; menunggu v0.1.0 (REL20).

## [2026-12-25] D391. Repo Hex tidak memakai paket `turso` (melengkapi D371)
- **Konteks:** sesudah Turso keluar dari stdlib (D371), `examples/m7` masih
  memakainya dari GitHub, jadi contoh dan test penerimaannya ikut mem-build
  paket di repo lain.
- **Keputusan (Damaera, 2026-12-25):** repo Hex tidak perlu Turso.
  - `examples/m7` memakai `Sqlite.connect`. Penulis dan replica-nya
    menjadi dua server di satu file: `BOOK_ROLE=writer` dan
    `BOOK_ROLE=reader`. `BOOK_PEER` dan `BOOK_TOKEN` dihapus.
  - Replikasi diuji dan dicontohkan di repo paketnya.
  - Paket native dari git tetap diuji di sini oleh
    `a_native_package_from_git_is_built_from_source`.
  - Yang tetap: petunjuk compiler "`Turso` is a package now", rujukan ke
    paketnya di spec, dan catatan sejarah.
- **Status:** dibuat.

## [2026-12-26] D395. `hex build` berhenti kalau tidak ada yang berubah (melengkapi D69 dan D383)
- **Konteks:** cache fungsi (D69) dan cache unit (D383) hanya melewati
  codegen. Build tanpa perubahan tetap mengecek, menurunkan ke IR dan menaut
  seluruh program: 2,3–3 s untuk 100.000 baris, lawan 0,07 s di Go.
- **Keputusan (Damaera, 2026-12-26):** build yang berhasil menulis
  `target/cache/<binary>.stamp`. Build berikutnya berhenti di awal kalau
  semuanya masih sama:
  - isi setiap file yang dibaca: sumber, dependency, file `Fs.embed*` dan
    migrasi;
  - daftar file `.hex` di tiap `src/`, karena file baru bisa mengganti arti
    nama modul;
  - `hex.toml`, opsi build, `hex`, runtime, crate native, `cc`, dan variabel
    lingkungan yang dibaca linker;
  - binary-nya: ukuran, waktu tulis, inode dan izin.
- **Rincian:**
  - Yang dicatat adalah isi yang benar-benar dibaca build, bukan isi file
    saat build selesai. File yang disimpan di tengah build tetap dianggap
    perubahan.
  - Program dengan peringatan tidak dicatat, supaya peringatannya muncul di
    setiap build.
  - Hanya `hex build`. `hex dev`, `hex test` dan `hex prof` tetap mem-build.
  - Crate native tetap diperiksa `cargo` di setiap build.
  - `HEX_BUILD_STATS` mencetak "up to date".
- **Batas:** `cc` di macOS hanya perantara, jadi Xcode yang diperbarui tidak
  terlihat. Hapus binary atau `target/` untuk menaut ulang.
- **Nomor:** D392–D394 dipakai branch lain.
- **Status:** dibuat di branch `build-up-to-date`.

## [2026-12-27] D397. Benchmark dijalankan di CI (mengubah D61)
- **Konteks:** suite penuh butuh mesin yang tenang, dan laptop ini hampir
  tidak pernah tenang, jadi tabel angka akhir M7 (T436) tertunda sejak
  2026-12-23. Runner GitHub tidak menjalankan pekerjaan lain selama satu
  job, tetapi mesinnya berganti tiap kali dan hostnya dipakai bersama.
- **Keputusan (Damaera, 2026-12-27):** benchmark di CI saja. Bentuknya
  (`.github/workflows/bench.yml`):
  - **Hitungan:** `bench/check.sh --stats-only` di setiap push ke `main`
    dan pull request yang menyentuh kode, di macOS arm64, Linux arm64 dan
    x86-64, dibandingkan persis dengan `bench/baseline/*-stats.tsv`.
  - **Suite penuh:** dijalankan dengan tangan. Baseline waktu tidak bisa
    dipakai di mesin yang berganti, jadi job yang sama mem-build commit
    lama juga dan keduanya diukur bergantian (`bench/check.sh
    --against`). Yang lebih lambat 10% di kedua putaran gagal.
  - PostgreSQL dan SQLite hanya di Linux: runner macOS tidak punya Docker.
- **Akibatnya:** angka req/s dan ms dari CI tidak dibandingkan dengan
  angka M5 dan M6 di `docs/bench/`, yang dari Apple M3 Pro. Yang bisa
  dibaca bersama adalah rasio terhadap Go dan Rust, dan itu pun
  bergantung CPU-nya. `bench/baseline/darwin-arm64.tsv` tetap ada untuk
  dijalankan di laptop. Kalimat di overview ("Benchmarks and targets")
  diubah menurut ini.
- **Nomor:** D392–D396 dipakai branch lain; D397 belum dipakai di branch
  atau worktree mana pun (diperiksa 2026-12-27).
- **Status:** dibuat. Hitungan dan suite penuh jalan di ketiga runner
  (2026-12-27); suite penuh 29 menit di Linux arm64, 40 menit di macOS dan
  61 menit di Linux x86-64.
- **Diubah (Damaera, 2026-12-27):** waktu di macOS hanya dilaporkan dan tidak
  lagi menggagalkan suite (`TIMINGS=report`). Suite pertama yang benar
  merah di sana pada tiga baris yang instruksinya sama di kedua commit;
  waktu sort saja berkisar 242 sampai 489 ms dalam satu job. Hitungan dan
  angka yang hilang tetap gagal, dan waktu di Linux tetap dijaga.

## [2026-12-27] D398. Windows sebagai target build (mengubah D113)
- **Konteks:** D113 menunda Windows sampai ada keputusan baru. Yang
  dibutuhkan adalah hasil build yang jalan di Windows, misalnya game yang
  dibuat dengan Hex, bukan `hex` yang jalan di Windows.
- **Keputusan (Damaera, 2026-12-27):**
  - `hex build --target x86_64-windows` dari macOS dan Linux, dengan ABI
    mingw dan `zig cc` (seperti D88). `hex` untuk Windows, MSVC, dan
    Windows arm64 tidak termasuk.
  - Targetnya dibuat sekarang, di branch yang sama dengan CI-nya. (Semula
    sesudah v0.1; diubah Damaera di hari yang sama.) Branch `wasm` (D390)
    mengubah codegen dan runtime yang sama, jadi salah satunya harus
    menyesuaikan saat digabung.
  - CI-nya dibuat sekarang: `.github/workflows/windows.yml` mem-build di
    Linux dan menjalankan `.exe` di runner Windows asli, jadi Wine (D88)
    tidak dipakai. Workflow ini terpisah dari `ci.yml`.
- **Yang diuji di Windows** (`scripts/windows.sh`): `examples/m1` dan
  program di `crates/hex-cli/tests/windows`, debug dan `--release`; keluaran
  dan statusnya harus sama dengan di mesin yang mem-build.
- **Tahapan** (menggantikan T142–T144):
  1. target di codegen, linker, dan runtime inti, sampai hello world jalan;
  2. `examples/m1` dengan kedua backend: `Task`, file, waktu, jaringan;
  3. crate `[native]` untuk Windows;
  4. program tanpa jendela konsol (dibuat, D403), server HTTP (dibuat), dan
     `Process`, yang sekarang menjawab dengan error.
- **Nomor:** D392–D397 dipakai branch lain; D398 belum dipakai di branch
  atau worktree mana pun (diperiksa 2026-12-27).
- **Status:** diputuskan dan dibuat, kecuali `Process`.

## [2026-12-27] D401. Kunci SQLite menunggu sebentar sebelum tidur
- **Konteks:** di CI, query SQLite dari 8 task di Linux hanya 0,50× sampai
  0,73× Go (`docs/bench/m7.md`). Hampir semua waktu tunggu ada di kunci
  memori bersama WAL di dalam SQLite, yang dipakai bersama semua koneksi.
- **Pilihan:** (a) mengganti kunci SQLite lewat
  `sqlite3_config(SQLITE_CONFIG_MUTEX)`, antarmuka resminya; (b) menambal
  sumber SQLite; (c) dibiarkan.
- **Dibuat:** (a), di `crates/hex-runtime/src/sqlite_lock.rs`. Tetap mutex
  pthread, tetapi thread mencoba lagi paling banyak 10 kali, dengan jeda
  yang memanjang, sebelum tidur; tidak di mesin satu core. Tanpa
  dependency baru, dan perilaku `Sqlite` tidak berubah.
- **Batas:** kalau kode native lain di program yang sama sudah memakai
  SQLite lebih dulu, SQLite menolak penggantian dan memakai kuncinya
  sendiri. Di program untuk Windows (D398) SQLite selalu memakai
  kuncinya sendiri.
- **Nomor:** pesan commit-nya menyebut D398, yang di `main` lebih dulu dipakai
  untuk Windows; D399 dan D400 dipakai branch `wasm` (diperiksa 2026-12-27).
- **Status:** dibuat. Di CI, Linux x86-64 250 → 542 ribu query/detik (Go
  517), Linux arm64 534 → 889 ribu (Go 724).

## [2026-12-27] D404. Keaslian arsip rilis (REL9)
- **Pertanyaan:** apa yang menyertai arsip rilis selain SHA-256.
- **Opsi:** (a) attestation GitHub: catatan bertanda tangan bahwa arsip
  dibangun workflow repo ini dari commit itu, diperiksa dengan `gh
  attestation verify`; (b) tanda tangan `minisign` dengan kunci sendiri,
  yang harus disimpan dan bisa hilang; (c) SHA-256 saja.
- **Keputusan (Damaera, 2026-12-27):** (a), seperti di rencana rilis. Catatannya masuk log publik
  Sigstore, jadi hanya dibuat untuk tag, tidak untuk latihan.
- **Batas:** `install.sh` hanya memeriksa SHA-256; attestation untuk yang
  ingin memeriksa sendiri.
- **Status:** dibuat di workflow rilis; belum pernah jalan, menunggu tag
  pertama.

## [2026-12-27] D402. Build setelah edit: hitungan referensi di banyak thread, dan mimalloc untuk `hex`
- **Konteks:** build debug 100.000 baris setelah satu edit butuh 2,05 s.
  Diukur per tahap: cek tipe 451 ms, penyisipan hitungan referensi 440 ms,
  Cranelift 416 ms, penurunan ke IR 229 ms. Hampir semuanya di satu core.
- **Keputusan (Damaera, 2026-12-27):**
  - `rc::insert_all` mengerjakan fungsi di banyak thread
    (`hex_codegen::threads`). `Modes::infer` dan `escape` tetap di satu
    thread, karena melihat seluruh program. Program sampai 256 fungsi
    tidak memulai thread. Stack tiap thread 1 GiB, seperti `hex` (D240).
  - `hex` memakai mimalloc sebagai allocator, lewat
    `hex_runtime::alloc::Mimalloc`, yang juga dipakai
    `libhex_runtime.a` (D365). Tidak ada crate baru di pohon dependency.
- **Hasil:** binary-nya sama byte demi byte dengan sebelumnya, debug dan
  `--release`. Diukur bergantian di laptop yang sibuk (median 10 build):
  2,70 s menjadi 1,90 s; memori puncak 459 MB menjadi 531 MB.
- **Belum:** Cranelift masih menerjemahkan semua fungsi walau satu yang
  berubah, dan cek tipe masih di satu thread.
- **Nomor:** D399–D401 dipakai branch lain.
- **Status:** dibuat di branch `build-up-to-date`.

## [2026-12-27] D403. Program Windows tanpa jendela konsol (melengkapi D398)
- **Konteks:** program Windows biasanya membuka jendela konsol hitam di
  belakang jendelanya sendiri, yang tidak diinginkan untuk game.
- **Opsi:** (a) kunci di `hex.toml`; (b) flag `hex build`, yang harus
  diingat di setiap build.
- **Keputusan (Damaera, 2026-12-27):** (a), `[build] windows-console =
  false`. Bawaannya `true`. Berlaku untuk build debug dan `--release`,
  tidak berpengaruh di sistem lain, dan yang dibaca hanya `hex.toml`
  program itu sendiri, bukan milik dependency (seperti `tzdata`, D170).
- **Akibat:** yang dicetak program, juga pesan `panic`, hanya terlihat
  kalau keluarannya dialihkan (`game.exe > log.txt`).
- **Nomor:** D399–D402 dipakai branch lain; D403 belum dipakai di
  branch atau worktree mana pun (diperiksa 2026-12-27).
- **Status:** diputuskan dan dibuat.

## [2026-12-27] D406. Cache debug berkunci IR: fungsi yang sama tidak diterjemahkan lagi (mengubah D69)
- **Konteks:** cache fungsi (D69) memakai kunci dari CLIF, jadi setiap build
  menerjemahkan semua fungsi ke Cranelift dulu, walau satu yang berubah:
  sekitar 0,33 s dari build 100.000 baris sesudah D402.
- **Keputusan (Damaera, 2026-12-27):** kuncinya hash IR fungsi
  (`hex_codegen::key`), dihitung di banyak thread. Fungsi yang ada di cache
  tidak diterjemahkan; yang disimpan kode jadinya dan relokasinya
  (`backend/stored.rs`).
- **Rincian:**
  - Kunci tidak memuat nomor milik program. Fungsi, string panjang, nilai
    top-level dan tabel dinomori menurut urutan muncul di fungsi itu, jadi
    perubahan di tempat lain tidak mengubahnya.
  - Kunci memuat identitas berkas `hex` (jalur, ukuran, waktu tulis), karena
    perubahan cara menerjemahkan tidak terlihat di IR. `hex` yang diganti
    mengompilasi ulang sekali.
  - `hex` debug, yang dipakai test, mengompilasi ulang setiap fungsi dari
    cache dan membandingkannya.
  - Fitur `incremental-cache` Cranelift tidak dipakai lagi.
- **Hasil:** 100.000 baris sesudah satu edit, median: 2,08 s sebelum D402,
  1,43 s sesudahnya, 1,17 s sekarang; build pertama 1,57 s menjadi 1,50 s.
  Object file sama byte demi byte dengan sebelumnya. File cache
  `examples/m6` 2,44 MB menjadi 1,79 MB.
- **Nomor:** D405 dipakai branch lain.
- **Status:** diputuskan dan dibuat.

## [2026-12-28] D407. Runtime Windows ikut di arsip rilis (REL4, REL14, melengkapi D398)
- **Konteks:** arsip rilis hanya membawa runtime untuk mesinnya sendiri,
  jadi `hex` yang dipasang dari rilis tidak bisa `--target
  x86_64-windows`. Rencana rilis mengusulkan arsip runtime sendiri yang
  diunduh saat dipakai, karena keempat runtime bersama-sama besar.
- **Diukur:** runtime Windows 24 MB, terkompres 7,3 MB. Arsip macOS arm64
  naik dari 43,5 MB menjadi sekitar 51 MB.
- **Keputusan (Damaera, 2026-12-28):** runtime Windows ikut di setiap
  arsip, di `bin/runtimes/x86_64-windows/`, dan `install.sh` memasangnya.
  `zig` tetap dipasang sendiri oleh pemakai. Runtime Linux dan macOS untuk
  `--target` belum diputuskan (REL14).
- **Cara:** `scripts/release-windows.sh` membangunnya sekali dari commit
  rilis, dan `scripts/release.sh` menolak runtime dari commit lain.
  Workflow rilis membuat `.exe` dengan `hex` dari keempat arsip, lalu
  menjalankannya di Windows.
- **Nomor:** D399–D406 sudah dipakai; D407 belum dipakai di branch atau
  worktree mana pun (diperiksa 2026-12-28).
- **Status:** diputuskan dan dibuat.

## [2026-12-28] D408. Nama ekstensi VS Code, dan editor mana yang diajukan sekarang (REL21)
- **Penerbit (Damaera, 2026-12-28):** `hex-dot-sh`, sama dengan organisasi
  GitHub-nya. Kosong di Marketplace dan Open VSX hari itu; id penerbit
  tidak bisa diganti sesudah dibuat.
- **Nama ekstensi:** `hex-lang`, dengan nama tampilan "Hex Language".
  Marketplace meminta keduanya unik, sedangkan nama `hex` dan nama tampilan
  "hex" sudah dipakai ekstensi lain. Dipilih saat mengerjakan; masih bisa
  diganti sebelum terbit pertama.
- **Token:** Microsoft menghentikan token untuk semua organisasi pada
  2027-01-27. Unggahan pertama lewat halaman penerbit tanpa token;
  berikutnya `scripts/vscode-publish.sh`, yang di GitHub Actions memakai
  Trusted Publishing.
- **Zed dan Helix diajukan sekarang.** Pengajuan Zed dibuka dan ditulis
  Damaera sendiri: `AI_POLICY.md` mereka melarang agen mengajukan. Helix
  belum punya kebijakan, tapi pengelolanya menyukai kebijakan Ghostty
  (diskusi 15408): pemakaian AI disebut, dan pengirimnya memahami isinya.
- **Neovim menunggu.** nvim-lspconfig meminta sekitar 100 bintang atau
  bukti pemakaian lain. nvim-treesitter meminta filetype yang dikenal
  Neovim, dan di sana `.hex` adalah Intel HEX. `editors/neovim/` jalan
  tanpa keduanya.
- **Nomor:** D405 dan D407 dipakai branch lain.
- **Status:** diputuskan; belum terbit dan belum diajukan.

## [2026-12-28] D409. Operator `??`: nilai cadangan untuk `option`
- **Konteks:** Damaera meminta `a ?? b` yang berarti `a->getOr(b)`, "kek JS
  gitu". Spec (reference §3) belum punya `??`. Perilaku compiler sekarang
  (0.1.0-pre.4, dijalankan):
  - `r??` adalah dua `?`: pada `result<result<int, string>, string>` kedua
    lapis error dipropagasi. `hex fmt` juga mengubah `r ? ?` dan `(r?)?`
    menjadi `r??`. Bentuk ini tidak ada di `lib/`, `examples/`, `bench/`
    dan `site/`.
  - `a ?? 3` adalah error sintaks, jadi tidak ada kode sah berbentuk
    `a ?? nilai` yang artinya berubah, kecuali yang di poin 4.
  - `getOr` menghitung cadangannya selalu: `Some(1)->Option.getOr(loud(2))`
    menjalankan `loud`, dan `o->Option.getOr(return 7)` keluar dari fungsi
    juga kalau `o` adalah `Some`.
  - `a || return x` sudah sah, dan sisi kanannya malas.
  - `a->Option.getOr(b)->Option.getOr(3)` dengan `a` dan `b` option
    ditolak: cadangan `getOr` harus `'a`, bukan `option<'a>`.
- **Pertanyaan 1, kapan sisi kanan dihitung:**
  - (a) hanya kalau `a` adalah `None`, seperti JS dan `||`;
  - (b) selalu, persis `getOr`.
  - **Usulan:** (a). `a ?? return x` dan `a ?? mahal()` hanya berguna kalau
    malas. Hasilnya sama dengan `getOr` kecuali sisi kanannya punya efek.
  - **Keputusan (Damaera, 2026-12-28):** (a). Sisi kanan yang terakhir
    bertipe `'a`, sudah bukan option.
- **Pertanyaan 2, tipe sisi kiri:**
  - (a) `option` saja;
  - (b) `option` dan `result`.
  - **Usulan:** (a). Pada `result`, error-nya hilang tanpa terlihat,
    padahal §11 meminta error terlihat; `Result.getOr` tetap ada untuk yang
    sengaja. Dengan (a) `o => o ?? 0` juga bisa disimpulkan tanpa anotasi.
    Error untuk `result` menyarankan `Result.getOr` atau `?`. (b) bisa
    ditambah nanti tanpa merusak kode; sebaliknya tidak.
  - **Keputusan (Damaera, 2026-12-28, disampaikan lewat sesi Orca lain):**
    (a), `option` saja. `Result.getOr` tidak berubah, dan `??` pada `result`
    adalah error tipe yang menyarankan `Result.getOr`. Satu `?` juga tidak
    berubah: `f()? ?? b` harus jalan untuk `result` berisi option, dengan
    test.
- **Pertanyaan 3, prioritas dan rantai:**
  - (a) cara JS: paling longgar di atas `=`, dan campuran langsung dengan
    `&&` atau `||` adalah error yang meminta kurung;
  - (b) cara Swift: lebih kuat dari perbandingan, jadi `a ?? 0 > 5` berarti
    `(a ?? 0) > 5`.
  - **Usulan:** (a), dengan asosiasi kanan: `a ?? b ?? 3` adalah
    `a ?? (b ?? 3)`, yang bertipe benar untuk `a` dan `b` option dan
    hasilnya sama dengan JS. `a ?? 0 > 5` dibaca `a ?? (0 > 5)`, seperti
    JS; untuk `option<int>` itu error tipe, dengan saran kurung. Cadangan
    terakhir harus nilai, bukan option: untuk `option ?? option` tanpa
    nilai akhir, error-nya menyarankan `Option.orElse`.
  - **Keputusan (Damaera, 2026-12-28):** (a), sesuai usulan: campuran butuh
    kurung.
- **Pertanyaan 4, `x??` yang sekarang berarti dua kali `?`:**
  - (a) `??` selalu satu operator; propagasi dua kali ditulis `(x?)?`;
  - (b) parser menebak dari yang mengikutinya. `x ?? -1` dan `x??(y)` punya
    dua arti, jadi butuh aturan tambahan.
  - **Usulan:** (a). `x??` tanpa sisi kanan menjadi error yang menyarankan
    `(x?)?`, dan `hex fmt` mempertahankan kurung itu. `x?` lalu cadangan
    ditulis `x? ?? 0`. Ini perubahan yang merusak untuk kode yang memakai
    `x??`.
  - **Keputusan (Damaera, 2026-12-28):** (a).
- **Di luar tugas ini:** `??` di lambda `Query` (menjadi `coalesce` di SQL)
  tetap ditolak dengan error "tidak didukung" yang sudah ada. `getOr` di
  stdlib, contoh dan dokumentasi tidak diganti massal.
- **Nomor:** D407 dan D408 dipakai branch lain; D409 belum dipakai di
  branch atau worktree mana pun (diperiksa 2026-12-28).
- **Status:** diputuskan dan dibuat.

## [2026-12-28] D410. `try` menggantikan `?` untuk meneruskan error
- **Konteks:** Damaera merasa `x?` tidak familier. Sekitar 390 baris Hex di
  repo ini memakainya, juga spec, dokumentasi dan paket lain.
- **Keputusan (Damaera, 2026-12-28):** `try x`, bukan `x?`. Artinya sama:
  nilai `Ok`, atau keluar dari fungsi dengan error lewat `From`.
- **Pertanyaan, `catch`:**
  - (a) tidak ada; error ditangani dengan `switch`;
  - (b) `try x catch { | E => nilai }`: cabangnya mencocokkan error dari
    satu `result` itu, singkatan dari `switch` dengan `| Ok(v) => v`;
  - (c) blok seperti JS, yang menangkap error dari semua `try` di dalamnya.
  - **Usulan:** (b). Bentuknya dikenal dari JS dan ReScript, tetap sebuah
    ekspresi, dan tipe error-nya tetap satu dan dicek lengkap. `panic`
    tidak tertangkap. (c) harus menyatukan beberapa tipe error.
  - **Keputusan (Damaera, 2026-12-28):** (b).
- **Prioritas (pilihan saat dibuat):** awalan setingkat `-` dan `!`, seperti
  `await` di JS. `try a->f(b) ?? c` berarti `(try a->f(b)) ?? c`; untuk
  meneruskan rantai ditulis `(try x)->g`.
- **`?` lama (Damaera, 2026-12-28):** dihapus. `x?` menjadi error yang
  menyarankan `try x`. `try` dan `catch` menjadi kata kunci. Bentuk
  `x??` dan `x? ?? b` di D409 karena itu tidak ada lagi: tulis
  `try try x` dan `try x ?? b`.
- **Di luar repo ini:** paket htmx, Turso, Ui dan Cloudflare masih memakai
  `?` dan harus diubah sebelum memakai versi ini.
- **Status:** diputuskan dan dibuat.

## [2026-12-28] D411. Cek tipe per file di banyak thread
- **Konteks:** sesudah D406, cek tipe adalah tahap terbesar yang masih di
  satu thread: sekitar 0,40 s dari build 100.000 baris (217 file). Diukur
  2026-12-28, di mesin yang sedang dipakai:

  | Bagian | Waktu |
  | --- | ---: |
  | Isi file, satu demi satu (terlama satu file: 6 ms) | 0,27 s |
  | Closure dan `let mut` (`escape`) | 0,07 s |
  | Menyelesaikan 353.588 tipe ekspresi (`finish`) | 0,04 s |
  | Membaca query (`read_lambdas`) | 0,02 s |

- **Opsi cara:**
  - (a) Paralel: setiap file dicek oleh `Checker` sendiri, begitu semua file
    yang dipakainya selesai. Berlaku juga untuk build pertama.
  - (b) Cache di disk per file. Span dan `DefId` bernomor untuk seluruh
    program, jadi satu edit menggeser nomor semua file sesudahnya. Penurunan
    ke IR juga membaca semua tipe ekspresi, jadi semuanya tetap harus
    dimuat. Lebih rumit, dan cache yang salah berarti error tipe yang
    hilang.
  - **Usulan:** (a).
- **Yang menghalangi:** hasil cek satu file sekarang bisa bergantung pada
  file yang tidak dipakainya. Dicoba 2026-12-28:
  - `Store.box` adalah `Shared.make([])`, tipenya belum diketahui. `A`
    memakainya dengan `int`, `B` dengan `string`. Yang dibaca lebih dulu
    menang, dan errornya muncul di file yang lain.
  - `pub let tall = x => x.height + 1` di `Other`, yang tidak menyebut
    `Point`. Kalau `main` menyebut `Point` sebelum `Other`, program lolos;
    kalau urutannya ditukar, `Other` gagal dengan "no type has a field
    `height`".
- **Arahan (Damaera, 2026-12-28):** program Hex harus bisa berjalan dengan
  minim anotasi. Dua usulan pertama (tipe nilai `pub` wajib jelas di filenya,
  dan nama field hanya dicari di modul yang dipakai) ditolak, karena
  menambah anotasi.
- **Usulan 1, nama field (mengubah D373):** calonnya tipe dari semua file
  program, tidak bergantung urutan. Yang terdekat menang: file itu sendiri,
  lalu modul yang dipakainya (langsung atau tidak), lalu file lain. Anotasi
  hanya diminta kalau di tingkat terdekat ada lebih dari satu. Aturan D373
  tentang tipe yang boleh dipakai tetap.
  - Contoh `Other` di atas selalu lolos, dan sebagian kode yang sekarang
    ambigu menjadi lolos.
  - Yang bisa menjadi error: field yang hanya ada di dua tipe atau lebih,
    semuanya di file yang tidak dipakai. Sekarang itu lolos atau gagal
    menurut urutan file.
- **Usulan 2, nilai `pub` yang tipenya belum diketahui di filenya:** tetap
  ditentukan pemakainya, tanpa anotasi. Kalau dua pemakai berbeda, itu tetap
  error, dan pesannya menunjuk kedua pemakaian.
- **Rancangan (a):**
  1. Resolver mencatat file mana yang dipakai setiap file.
  2. Deklarasi `type` semua file dibaca dulu, sebelum isi fungsi mana pun:
     isinya hanya anotasi, jadi tidak butuh hasil cek fungsi. Lalu usulan 1
     dan 2 dibuat, masih di satu thread, dengan test yang menukar urutan
     file. `examples/`, `site/`, `lib/` dan paket htmx, Turso, Ui,
     Cloudflare harus tetap lolos tanpa anotasi baru.
  3. Keadaan `Checker` dipisah: milik file (substitusi, literal, frame), dan
     hasil yang dibaca file lain (tipe, skema, `impl`, trait, tabel). Hasil
     terbit sekali saat file selesai, dan tidak berubah lagi. Kalau nilai
     `pub` sebuah file masih punya tipe terbuka (usulan 2), file yang
     memakainya, langsung atau tidak, dicek berurutan seperti sekarang.
  4. `finish` dan `read_lambdas` ikut per file. Nomor query dan variabel
     tipe, urutan `impl`, dan urutan error disusun ulang menurut urutan
     file, supaya tidak bergantung pada thread.
  5. `escape` per file dengan urutan yang sama.
  6. Baru dijalankan di banyak thread, dengan `threads::each_on`.
- **Pengaman:** hasil dengan `HEX_BUILD_THREADS=1` dan banyak thread harus
  sama: error yang sama dengan urutan yang sama, dan binary identik byte
  demi byte. Langkah 2 sampai 5 bisa digabung ke `main` satu per satu.
- **Perkiraan, belum diukur:** 0,40 s menjadi 0,10–0,15 s di proyek uji, yang
  modulnya hampir tidak saling memakai (rantai terpanjang 1% dari baris).
  Di proyek yang modulnya berantai hasilnya jauh lebih kecil: rantai
  terpanjang `site/web` 50% dan paket Ui 64%, jadi paling cepat 1,5–2 kali.
  Proyek itu di bawah 10.000 baris, dan cek tipenya sudah puluhan ms.
- **Usulan 1 dibuat (Damaera, 2026-12-28):**
  - `Checker::declarations` membaca trait, kepala `impl`, tipe dan derive
    semua file dulu; `Checker::items` lalu mengecek nilainya. Error tetap
    dilaporkan menurut urutan kode.
  - Resolver mencatat file mana yang dipakai setiap file (`file_uses`).
  - Bukan calon, seperti sebelumnya: tipe yang dideklarasikan di bawah
    pemakaiannya di file yang sama, dan tipe di file yang memakai file ini,
    karena anotasi di sini tidak bisa menyebutnya.
  - Dicek: semua contoh, situs dan bench, paket htmx dan Turso, juga Ui dan
    Cloudflare dengan compiler branch `wasm`. Hasilnya sama dengan
    sebelumnya, tanpa anotasi baru. Binary yang dibandingkan identik, dan
    waktu build tidak berubah.
- **Usulan 2 dibuat (2026-12-28):** programnya tidak berubah; error tipe
  sekarang juga menunjuk pemakaian yang menentukan tipenya, "this use gives
  `box` the type `Shared.t<array<int>>`", di file mana pun.
- **Nomor:** D407 sampai D410 dipakai yang lain.
- **Status:** usulan 1 dan 2 dibuat. Pengecekan paralel belum.


## [2026-12-29] D421. Runtime dan program Hex di bawah AddressSanitizer
- **Konteks:** runtime dan kode hasil compile mengelola memori sendiri:
  hitungan referensi, arena, stack task. Test dan program acak hanya
  melihat output yang salah atau program yang mati. Membaca memori yang
  sudah dibebaskan sering tidak kelihatan sama sekali.
- **Yang dibuat:** `scripts/asan.sh`, dengan empat bagian: test runtime,
  test end-to-end dengan build debug, yang sama dengan `--release`, dan
  program acak dari `scripts/fuzz`.
  - Runtime dibangun dengan fitur `asan`: memori dari alokator sistem, blok
    sendiri untuk setiap objek di arena, dan setiap pindah stack
    diberitahukan ke sanitizer. Tanpa fitur itu runtime tidak berubah.
  - Dengan `HEX_ASAN_CODE=1`, kode `--release` juga ditanyakan alamatnya.
    Kode Cranelift tidak bisa, jadi di build debug hanya runtime yang
    diperiksa.
  - `HEX_ASAN_PROBE` membuat kesalahan dengan sengaja di stack sebuah task.
    Skripnya berhenti kalau salah satunya tidak dilaporkan.
- **Perubahan di compiler:** membaca `let mut` yang diubah closure menjadi
  operasi sendiri di IR (`unbox`). Hasilnya hanya dipinjam selama tidak ada
  yang bisa mengubah variabelnya; selain itu referensinya dihitung.
- **CI:** `.github/workflows/asan.yml`, di push ke `main` dan pull request
  yang menyentuh compiler, runtime atau stdlib.
- **Tidak diperiksa:** kebocoran (itu tugas `HEX_LEAK_CHECK`), balapan data
  antar-thread, dan kode C di SQLite.
- **Status:** dibuat. Workflow-nya belum pernah berjalan di GitHub.

## [2026-12-29] D422. `unsafe` runtime hanya di modul inti
- **Konteks:** `unsafe` tersebar di 48 file `crates/hex-runtime/src`. Hampir
  semuanya hanya membaca argumen dari kode Hex dan membuat hasilnya, dan
  setiap salinan pola itu bisa salah sendiri.
- **Keputusan:**
  1. `value.rs` memberi nilai Hex sebagai tipe Rust yang aman: yang dipinjam,
     yang dimiliki, closure, dan hasil. `node.rs` menyimpan bentuk `Json.t`,
     `http/slot.rs` slot stream, `system.rs` panggilan sistem.
  2. Fungsi yang dipanggil kode Hex ditulis sebagai fungsi aman dengan
     `#[abi]` (`hex-ffi-macros`); macro itu membuat pintu masuk
     `extern "C"`-nya. Nama, ABI dan kepemilikan tidak berubah.
  3. `lib.rs` memakai `#![deny(unsafe_code)]`. Modul yang boleh ditandai di
     sana dengan alasannya, dan setiap blok `unsafe` di dalamnya wajib punya
     komentar `SAFETY`.
- **Mengapa bukan `#[export]`:** ia mengganti nama simbol, menyalin string dan
  array, dan membungkus setiap panggilan dengan penangkap panic. Itu cocok
  untuk paket pengguna, tetapi mengubah ABI dan kecepatan fungsi inti. Yang
  sudah memakainya (sqlite, toml, regex dan lain-lain) dibiarkan.
- **Pengaman:** `tests/unsafe_code.rs` menyimpan daftar modulnya.
  `tests/signatures.rs` mencocokkan setiap fungsi `#[abi]` dengan tabel
  codegen, deklarasi di `lib/`, dan daftar argumen yang diambil alih.
  Setiap tipe milik stdlib harus berpasangan dengan tepat satu tipe Rust, dan
  fungsi tanpa deklarasi harus ada di daftar dengan alasannya.
- **Kunci dan menunggu:** `std::sync::Mutex` tidak boleh dipegang selama task
  menunggu, karena task bisa lanjut di thread lain. Yang dipakai sambil
  menunggu memakai `gate.rs`.
- **Batas:** kepemilikan di deklarasi `lib/` hanya sebenar daftarnya; test itu
  tidak membuktikan bahwa codegen melepas nilai yang sama.
- **Status:** dibuat, menunggu tinjauan Damaera; belum di `main`.

## [2026-12-29] D423. Hitungan referensi diperiksa sekali lagi
- **Konteks:** `rc.rs` menentukan di mana referensi diambil dan dilepas, apa
  yang dipinjam, dan kapan sebuah objek boleh diubah di tempat. Kesalahannya
  hanya kelihatan kalau ada program yang mati, bocor, atau salah output.
  Itu sudah pernah terjadi, misalnya isi variabel yang diubah closure saat
  masih dibaca.
- **Yang dibuat:** `crates/hex-codegen/src/recount.rs`. Modul ini membaca
  program setelah hitungannya disisipkan, mengikuti setiap objek di setiap
  jalur, lalu melaporkan:
  - objek yang dipakai setelah dilepas, dilepas dua kali, atau tidak pernah
    dilepas;
  - daftar pelepasan saat panic, pembatalan, atau stack penuh yang tidak
    sama dengan yang dimiliki;
  - jalur yang bertemu dengan kepemilikan berbeda, juga di loop;
  - isi variabel yang bisa diubah closure, dipakai setelah kode lain jalan;
  - objek yang diubah di tempat padahal mungkin masih dipegang yang lain;
  - objek di stack yang bisa disimpan di luar fungsinya.
- **Aturannya** ditulis di awal modul, dari arti IR dan kedua backend. Modul
  ini tidak memakai fungsi bersama dengan `rc.rs`, supaya salah paham di sana
  tidak terulang di sini.
- **Kapan jalan:** seperti pemeriksa tipe kedua: di build debug compiler, atau
  dengan `HEX_RECHECK=1`. Kegagalannya error internal yang menyebut fungsi,
  variabel dan pernyataannya, dengan IR fungsi itu. Build rilis compiler
  tidak menjalankannya.
- **Tambahan di IR:** `Function.boxes` (variabel yang memegang kotak sebuah
  `let mut`), tipe field di `free` dan `emptied`, dan `Program.uncounted`.
  Kode yang dihasilkan tidak berubah.
- **Pengaman:** `tests/recount.rs` merusak hitungan program sungguhan dengan
  dua puluh cara, dan setiap kerusakan harus dilaporkan atau berada di tempat
  yang hitungannya tidak pernah dilihat. Setiap kesalahan lama punya test
  bentuk kecilnya.
- **Pemeriksaan batas:** dengan `HEX_KEEP_CHECKS=1`, pemeriksaan indeks yang
  dihapus `checks.rs` tetap ada sebagai pernyataan. Kalau gagal, program
  menulis error internal dan berhenti. Tidak menyala sendiri di build debug
  compiler, karena test di sana melihat hasil build rilis yang sebenarnya.
- **Batas:** yang dipercaya begitu saja ditulis di modulnya: apa yang dilakukan
  fungsi runtime, variabel mana yang memegang kotak, dan larangan pemeriksa
  tipe untuk menyimpan closure yang mengubah variabel.
- **Status:** dibuat, menunggu tinjauan Damaera; belum di `main`.

## [2026-12-29] D424. Pemeriksa kedua untuk sisa aturan tipe
- **Konteks:** `recheck.rs` memeriksa ulang tipe setiap ekspresi, tetapi lima
  hal masih dipercaya begitu saja: closure mana yang boleh mengubah `let mut`,
  trait bawaan, `switch` yang lengkap, anotasi, dan pasangan yang tidak
  dikatakan tipe mana pun (`Query.insert`, `Http.contract`, `Sql.rows`,
  `Flag.parse`, `Http.client`).
- **Keputusan:** setiap aturan itu diputuskan sekali lagi dengan cara lain,
  tanpa kode yang sama dengan yang pertama:
  1. **Closure:** `spot.rs` di `hex-codegen` mengikuti setiap closure yang
     mengubah variabel di IR, sampai ke fungsi runtime. Yang disimpan, dikirim
     ke task lain, atau dipanggil sesudah fungsinya selesai adalah error.
  2. **Trait bawaan** (`recheck/traits.rs`): tipenya ditelusuri sampai field
     terakhir, dan `impl` ditanya apa yang dipakai operasinya sendiri.
  3. **`switch`** (`recheck/arms.rs`): nilainya dibuat, dipecah hanya di
     tempat pola bertanya, paling banyak 20.000 nilai.
  4. **Anotasi** (`recheck/written.rs`): tipe yang ditulis dibaca ulang dari
     sintaks. `'a` tidak boleh menjadi tipe tertentu atau `'b`, dan setiap
     trait yang dibutuhkannya ada di `where`.
  5. **Pasangan** (`recheck/ties.rs`): baris `insert` dicocokkan dengan kolom
     tabelnya, handler dengan router dan kontraknya.
- **Aturan yang diperketat di pemeriksa kedua:** `-x` dan template dengan
  `${}` dihitung sekali, dan `let` yang membaca `let mut` tidak generik. Spec
  belum menulis kedua aturan ini.
- **Sakelar:** sama dengan `recheck.rs`: menyala di build debug compiler dan
  dengan `HEX_RECHECK=1`. Yang gagal dilaporkan sebagai bug compiler.
- **Batas:** fungsi runtime di daftar `ON_THE_SPOT` dan pemanggilan di dalam
  modul `Iter` dipercaya. `spot.rs` hanya melihat kode yang dipakai program.
  `switch` yang butuh lebih banyak nilai tidak diputuskan. Tipe baris
  `Sql.rows` di fungsi generik baru ditolak saat kode dibuat. SQL sebuah
  query dan isi derive bawaan compiler tidak diperiksa.
- **Status:** dibuat, menunggu tinjauan Damaera; belum di `main`.

## [2026-12-29] D425. Kode antar-task di runtime diperiksa dalam setiap urutan thread
- **Konteks:** bangun, tidur, pembatalan dan hitungan referensi antar-thread
  hanya salah dalam urutan yang jarang terjadi. Tiga balapan yang diperbaiki
  2026-12-29 ditemukan dengan membaca, bukan oleh test. `docs/plan-model.md`
  memeriksa desainnya, bukan kode Rust-nya.
- **Yang dibuat:** `scripts/loom.py` menjalankan kode runtime yang sebenarnya
  dengan `loom`, dalam setiap urutan thread yang diizinkan model memori.
  - `src/sync.rs` memberi kunci, atomik dan jam: milik Rust, atau milik
    `loom` dengan fitur `loom`. Tidak ada build Hex yang menyalakan fitur
    itu; daftar lisensi dan dependency-nya tetap sama.
  - Model ada di `src/models/`, satu file per modul: scheduler, reactor,
    task, scope, `Channel`, `Shared`, gate, hitungan objek, nilai yang
    dihitung sekali, dan koneksi.
  - Task dan objek yang sudah berakhir tetap di memori dengan tanda, jadi
    bangun yang terlambat atau pemakaian sesudahnya menjadi kegagalan.
  - `scripts/loom.py weaken` melemahkan setiap atomik satu per satu menjadi
    `Relaxed` dan menyebut model yang melihatnya. Tidak dijalankan CI.
- **Yang diperbaiki di runtime:** dua urutan memori yang terlalu lemah. Bangun
  kedua bisa hilang saat task sedang menuju tidur, dan nilai lama `Shared`
  bisa dibebaskan saat masih dibaca. Keduanya salah menurut model memori;
  belum pernah terlihat di program.
- **CI:** `.github/workflows/loom.yml`, di push ke `main` dan pull request yang
  menyentuh runtime.
- **Batas:** sebagian model membatasi berapa kali thread saling menyela, dan
  menyebut batasnya. `Arc` milik Rust, deque `crossbeam` dan poll `mio`
  dipercaya. Loop pemantau scheduler tidak dijalankan, hanya satu lihatannya.
- **Status:** dibuat, menunggu tinjauan Damaera; belum di `main`.
  Workflow-nya belum pernah berjalan di GitHub.

## [2026-12-29] D426. Aturan inti Hex dibuktikan di Lean
- **Konteks:** aturan tipe Hex hanya tertulis sebagai kalimat di reference dan
  sebagai kode di compiler. Celah yang pernah ada (`let` yang generik padahal
  nilainya memegang `Shared`) baru ketahuan dari program yang salah. Test tidak
  bisa mengatakan bahwa celah lain tidak ada di aturannya.
- **Yang dibuat:** folder `proof/`, proyek Lean 4 tanpa dependency (juga tanpa
  Mathlib), dengan dua bagian:
  1. Tipe. Program yang diberi tipe oleh aturan tidak pernah macet, dan tidak
     ada closure yang memakai variabel setelah bloknya selesai. Isinya fungsi,
     `let` generik, variant dan `switch`, rekursi, `Shared`, `let mut`,
     closure yang mengubah variabel, array, dan `return`. Tiga aturan yang
     dilonggarkan masing-masing punya program yang macet.
  2. Hitungan referensi. Program yang diberi `inc` dan `dec` menurut aturan
     `rc.rs` tidak pernah memakai objek yang sudah dibebaskan, tidak
     meninggalkan objek, dan hasilnya sama seperti kalau setiap perubahan
     membuat salinan.
- **Mengapa hitungan referensi, bukan task:** bagian pertama menyalin array
  setiap kali diubah. Hex mengubahnya di tempat kalau hitungannya 1, dan itu
  hanya benar kalau hitungannya benar. Jadi janji "sama seperti salinan" baru
  lengkap dengan bagian kedua.
- **Pengaman:** `proof/check.sh` gagal kalau ada `sorry` atau aksioma selain
  `propext`, `Classical.choice` dan `Quot.sound`.
  `.github/workflows/proof.yml` menjalankannya kalau `proof/` berubah.
  `crates/hex-types/tests/core_proof.rs` memberi program yang sama ke type
  checker.
- **Beda dengan Hex:** tidak ada celah yang ditemukan. Di beberapa tempat Hex
  menolak lebih banyak dari yang perlu, dan `recheck.rs` memeriksa sedikit
  lebih longgar daripada `check.rs`. Daftarnya di `proof/README.md`.
- **Batas:** yang dibuktikan aturannya, bukan compiler-nya. Kedua bagian belum
  disambung dengan teorema. Di luar bukti: task, trait, record, `float`, apa
  yang dilepas saat panic, loop di bagian hitungan referensi, dan penghematan
  di `rc.rs` (`reuse`, `specialize`, `lend_reads`). Daftar lengkapnya di
  `proof/README.md`.
- **Yang perlu dijaga:** kalau aturan tipe di `recheck.rs` atau `escape.rs`,
  atau aturan `inc` dan `dec` di `rc.rs` berubah, `proof/` ikut diperiksa.
  Tidak ada mesin yang mencocokkan keduanya.
- **Status:** dibuat, menunggu tinjauan Damaera; belum di `main`. Workflow-nya
  belum pernah berjalan di GitHub.

## [2026-12-29] D427. Nilai top-level yang dibaca sebelum dihitung
- **Konteks:** nilai top-level dihitung menurut urutan teks, dan modul yang
  dipakai lebih dulu (D15). Nama yang dideklarasikan di bawah tidak dikenal,
  jadi pembacaan terlalu awal lewat nama tidak mungkin. Tetapi `impl` dan
  derive berjalan di tempat trait-nya dipakai, tanpa disebut di sana. `let
  early = Go.go(3)` di atas `let later = ...` yang dibaca `impl Go for int`
  membaca referensi null (segfault), atau angka 0 yang sesudahnya 42.
- **Opsi:** (a) error yang menunjuk kedua nilai; (b) compiler mengurutkan ulang
  nilainya; (c) nilai dihitung saat pertama kali dibaca.
- **Yang dibuat:** (a). `crates/hex-codegen/src/order.rs` mengikuti setiap nilai
  lewat semua fungsi yang mungkin ia jalankan. (b) mengubah urutan efek yang
  ditulis pengguna, dan (c) menambah cek di setiap pembacaan.
- **Batas:** fungsi yang hanya disimpan dianggap mungkin dipanggil, jadi
  sebagian program yang sebenarnya benar juga ditolak. Tidak ada satu pun di
  1.549 program repo ini yang ditolak karenanya.
- **Status:** dibuat, menunggu tinjauan Damaera; belum di `main`.

## [2026-12-29] D428. Stack overflow di fungsi dengan frame besar
- **Konteks:** setiap fungsi mengecek di awalnya bahwa masih ada 64 KB stack
  (D46). Fungsi yang frame-nya sendiri lebih besar dari itu (ribuan nilai hidup
  sekaligus, atau fungsi Rust yang rekursif) melewati cek itu dan menyentuh
  penjaga di bawah stack: bus error tanpa pesan, dan stdout yang masih di
  buffer hilang. Frame di atas 1 MB bahkan bisa melompati penjaganya dan
  menulis di stack task lain; itu belum pernah terlihat, tetapi tidak ada yang
  mencegahnya di macOS dan Linux.
- **Yang dibuat:**
  - Frame di atas 64 KB menyentuh stack setiap 64 KB sebelum dipakai, di
    Cranelift dan LLVM. Sebesar apa pun, ia pasti menyentuh penjaga.
  - Runtime menangkap SIGSEGV dan SIGBUS di stack cadangan setiap worker. Kalau
    alamatnya di penjaga stack task yang sedang berjalan, ia menulis isi stdout,
    `panic: stack overflow`, dan keluar dengan 101. Fault lain tetap seperti
    sebelumnya.
- **Yang berbeda dari D46:** seluruh program berakhir, bukan hanya task-nya,
  karena tidak ada frame yang bisa di-unwind dari sana.
- **Opsi lain:** ukuran frame dibaca setelah kode dibuat, lalu fungsi itu diberi
  pembungkus yang mengecek ukuran sebenarnya. Panic-nya lalu tetap milik task,
  dengan kompilasi kedua di kedua backend untuk kasus yang sangat jarang.
- **Status:** dibuat, menunggu tinjauan Damaera; belum di `main`.

## [2026-12-29] D429. Yang ditemukan serangan ke runtime
- **Konteks:** satu putaran serangan ke runtime (task, scope, stack, database,
  library Rust) menemukan program biasa yang berakhir dengan bus error, dua
  program SQLite yang tidak pernah selesai, dan satu kebocoran yang tidak
  disebut spec. Tidak ada nilai yang salah atau memori yang rusak.
- **Yang dibuat:**
  - **Library dengan frame besar atau rekursi** berjalan di stack worker
    (`blocking::with_room`), bukan di stack task yang mungkin tinggal 64 KB:
    kompilasi `Regex`, `Toml`, `Compress` dan jabat tangan TLS. Yang diperiksa:
    50 fungsi stdlib dipanggil di setiap jarak dari ujung stack, dengan kedua
    backend; semuanya selesai atau panic `stack overflow` di task-nya.
  - **Kedalaman dibatasi** kalau library-nya rekursif menurut isi masukan:
    grup regex 250 (batas crate-nya juga; lebih dari itu `Error`), nilai TOML
    yang ditulis 500 (lebih dari itu panic; yang dibaca sudah 80).
  - **Membatalkan scope** memakai daftar, bukan panggilan per scope: scope
    bisa bersarang sebanyak jumlah task.
  - **SQLite:** transaksi menunggu giliran menulis sebagai task, di luar
    panggilan yang memakai thread. Dulu setiap yang menunggu memegang satu
    thread, jadi dengan 60 transaksi sekaligus yang sedang menulis tidak
    mendapat thread untuk selesai. Menunggu bisa dibatalkan, dan menjadi
    `Error` setelah 30 detik tanpa giliran yang bergerak. Hal yang sama untuk
    satu-satunya koneksi database di memori: perintah lewat `db` di dalam
    transaksinya sendiri dulu menunggu selamanya. Yang di depan antrean
    dibangunkan untuk mencoba lagi, dan paling lambat setiap 0,5 ms satu
    diserahkan langsung: menyerahkan setiap koneksi membuat 100 task yang
    membaca lewat 8 koneksi hampir tiga kali lebih lambat.
- **Spec:** `Channel` yang dikirimi ujungnya sendiri juga membuat siklus dan
  bocor, sama seperti `Shared`; kalimat di `overview.md` hanya menyebut
  `Shared`. Kalimatnya yang diperbaiki, bukan bahasanya: melarangnya butuh
  aturan tipe baru, dan bocornya tetap aman untuk memori.
- **Yang bisa diubah Damaera:** angka 250, 500 dan 30 detik, dan apakah TOML
  yang terlalu dalam sebaiknya `Error` (perlu varian baru di
  `stringifyError`) daripada panic.
- **Batas:** paket `turso` di luar repo ini menyalin antrean lama SQLite, jadi
  kemungkinan punya masalah yang sama.
- **Status:** dibuat, menunggu tinjauan Damaera; belum di `main`.

## [2026-12-29] D430. Transaksi yang dibuka atau diakhiri oleh statement
- **Konteks:** `db->Sql.execute("begin", [])`, atau teks `begin; ...; commit`
  yang gagal di tengah, mengembalikan koneksinya ke pool dengan transaksi
  masih terbuka. Task lain yang lalu mendapat koneksi itu menulis dan mendapat
  `Ok`, dan tulisannya hilang saat program selesai (SQLite), atau semua
  statement-nya ditolak (Postgres). Sebaliknya, setelah statement yang
  mengakhiri transaksi dari dalam (`commit`, `rollback`, atau `insert or
  rollback` yang gagal di SQLite), statement berikutnya dalam transaksi itu
  tersimpan satu per satu.
- **Yang dibuat:** setelah setiap statement, driver melihat apakah transaksi
  masih terbuka (`sqlite3_get_autocommit`, `ReadyForQuery`). Di luar
  `Sql.transaction`, transaksi yang tertinggal di-rollback dan statement-nya
  menjadi `Error`. Di dalamnya, statement yang mengakhiri transaksi dan semua
  yang sesudahnya menjadi `Error`.
- **Opsi lain:** seperti node-postgres, yang membiarkannya dan hanya menulis di
  dokumentasi bahwa transaksi tidak boleh lewat pool.
- **Batas:** keadaan lain yang menempel di koneksi (`set`, `pragma`, tabel
  sementara, `listen`) tetap menempel, seperti di pool lain. Driver di luar
  repo ini (`turso`) harus menjaganya sendiri.
- **Status:** dibuat, menunggu tinjauan Damaera; belum di `main`.

## [2026-12-29] D431. Server dan pembatalan
- **Konteks:** spec: pembatalan sampai ke task lain dalam satu `Task.scope`, dan
  berlaku di titik tunggu. `Http.serve`, `Net.serve` dan `Tls.serve` memakai
  scope sendiri di luar scope task-nya, jadi `Task.timeout` di sekelilingnya
  tidak pernah kembali, dan panic di samping server (`Task.both`) tidak pernah
  tampil. Hal serupa di `hex test`: cek yang gagal di satu task tidak
  membatalkan task di sampingnya, dan `hex test` menggantung tanpa pesan.
- **Yang dibuat:** scope server ada di dalam scope task-nya. Saat dibatalkan,
  server berhenti menerima koneksi, koneksi yang menunggu ditutup, dan handler
  yang berjalan dibatalkan di titik tunggu berikutnya; `serve` menunggu mereka
  paling lama `graceTime` (10 detik). SIGTERM tetap seperti dulu: permintaan
  yang berjalan boleh selesai. Cek yang gagal membatalkan scope-nya seperti
  panic.
- **Akibat lain:** handler ada di dalam scope yang memanggil `serve`, jadi
  `Env.withVars`, `Time.withFixed` dan `Log.collect` di sekelilingnya berlaku
  juga untuk handler, seperti untuk task lain yang dimulai di dalamnya.
- **Opsi lain:** permintaan yang berjalan boleh selesai juga saat dibatalkan;
  tetapi `Task.timeout` lalu bisa molor 10 detik.
- **Status:** dibuat, menunggu tinjauan Damaera; belum di `main`.

## [2026-12-29] D432. Batas terhadap server yang diam atau jahat
- **Konteks:** D121 menjanjikan bahwa `Http.fetch` tanpa `~timeout` tidak
  menunggu selamanya dan tidak membaca lebih dari 64 MB. Tidak dijaga: membuka
  koneksi (server yang tidak menjawab handshake TLS), mengirim body (server
  yang tidak membaca), dan body terkompresi (1 KB menjadi 600 MB). Koneksi yang
  disimpan hanya ditutup oleh permintaan ke host yang sama, jadi program yang
  memanggil banyak host kehabisan descriptor.
- **Yang dibuat, `Http.fetch`:**
  - membuka koneksi paling lama 300 detik, dan body yang dikirim tidak boleh
    berhenti lebih dari 300 detik;
  - batas 64 MB berlaku untuk body sesudah dibuka, dan paling banyak 5 encoding
    bertumpuk, seperti undici;
  - koneksi yang tidak dipakai selama 4 detik ditutup, HTTP/2 juga, dan yang
    disimpan paling banyak seperdelapan dari descriptor yang boleh dibuka
    (16 sampai 1024);
  - koneksi HTTP/2 yang menganggur diperiksa dulu sebelum dipakai; kalau server
    menutupnya, permintaan dikirim di koneksi baru. Kalau koneksi putus sebelum
    ada jawaban, hanya metode yang boleh diulang (RFC 9110 §9.2.2) yang diulang,
    seperti di HTTP/1.1;
  - permintaan lain ke host yang sama menunggu koneksi pertama paling lama satu
    detik, lalu membuka koneksinya sendiri.
- **Yang dibuat, `Postgres`:** server yang memulai SCRAM tanpa memberi buktinya
  ditolak; paling banyak 10 juta putaran SCRAM (Postgres memakai 4096);
  `COPY ... FROM STDIN` menjadi `Error` karena driver tidak mengirim data; sampai
  65535 argumen, dan lebih dari itu `Error`.
- **Opsi lain:** batas-batas itu menjadi argumen `fetch`; bisa ditambah nanti
  tanpa mengubah yang ada.
- **Status:** dibuat, menunggu tinjauan Damaera; belum di `main`.

## [2026-12-29] D433. Tempat yang tidak bisa ditinggalkan dengan `return`, `try`, `break`
- **Konteks:** serangan putaran ketiga: tiga tempat dicek sebagai bagian dari
  kode di sekelilingnya, tetapi dijalankan di tempat lain, sehingga nilai
  bertipe lain dibaca sebagai alamat dan program rusak. Spec tidak menyebutnya.
- **Yang dibuat:**
  - default parameter (`~k=...`): `return`, `try`, `break` dan `continue`
    adalah error compile. Default hanya memberi nilai parameter;
  - kondisi `while`: `break` dan `continue` adalah error compile. Kepala `for`
    dihitung sekali dan tetap bagian dari loop di luarnya;
  - lambda `Query`: `return` dan `try` adalah error compile, karena lambda itu
    menjadi SQL dan tidak pernah berjalan.
  Di dalam fungsi atau loop yang ditulis di tempat-tempat itu, semuanya tetap
  boleh.
- **Juga ditutup, tanpa perubahan spec:** `Shared.modify` hanya bisa dipanggil
  langsung (bukan sebagai nilai), `panic(_)` tidak dianggap berhenti, dan fungsi
  lokal generik yang membaca `let mut` ditolak dengan pesan, bukan internal
  error. Di `impl` untuk tipe berparameter dan di derive, nilai trait (`let
  zero: self`) harus berupa fungsi, konstruktor atau literal, seperti binding
  generik lain (D21.8), dan tidak boleh memakai dirinya sendiri; dulu compiler
  memberi internal error atau kehabisan stack.
- **Opsi lain:** `return` di default keluar dari fungsi luarnya; tetapi default
  dihitung di dalam panggilan, sesudah fungsi luarnya mungkin selesai.
- **Status:** dibuat, menunggu tinjauan Damaera; belum di `main`.

## [2026-12-29] D434. Tanggal, teks ber-NUL, dan bilangan di `Query` untuk SQLite
- **Konteks:** SQLite menyimpan `Date.t` sebagai teks ISO 8601. Tahun di luar 0
  sampai 9999 ditulis dengan tanda, dan terurut sebelum angka, jadi filter dan
  urutannya salah tanpa pesan. `length` dan `substr` berhenti di karakter NUL.
- **Yang dibuat:** tanggal di luar tahun 0 sampai 9999 menjadi `Error` saat query
  dijalankan, sebagai argumen maupun isi baris; `startsWith` dan `endsWith`
  membandingkan byte; literal dengan NUL menjadi parameter, dan default kolom
  dengan NUL ditolak saat compile.
- **Dibiarkan, dan ditulis di spec:** `int` yang meluap di dalam SQL menjadi
  `Error` di Postgres dan `float` di SQLite, sedangkan Hex panic.
- **Opsi lain:** menyimpan tanggal sebagai bilangan; mengubah format kolom yang
  sudah ada dan tidak terbaca oleh fungsi tanggal SQLite.
- **Status:** dibuat, menunggu tinjauan Damaera; belum di `main`.

## [2026-12-29] D435. `self.arguments` dan nama skema tipe generik
- **Konteks:** `page<int>` dan `page<string>` berbagi satu skema `page` di dokumen
  OpenAPI, dan `page<page<int>>` menunjuk dirinya sendiri. Derive tidak punya cara
  mengetahui dengan tipe apa sebuah tipe dipakai.
- **Yang dibuat:** `self.arguments` di dalam derive, seperti `<int>`, atau teks
  kosong untuk tipe tanpa parameter. Skema bernama `page_int`, `page_string`,
  dan untuk tipe buatan sendiri dengan modulnya: `page_Note.tag`.
- **Opsi lain:** `self.name` memuat argumennya; itu mengubah derive yang sudah
  ada, seperti nama tabel.
- **Status:** dibuat, menunggu tinjauan Damaera; belum di `main`.

## [2026-12-29] D436. Pembaca yang memberi giliran, dan tempat koneksi HTTP/2
- **Konteks:** klien yang mengirim tanpa jeda menahan worker selamanya: pembaca
  WebSocket dan HTTP/2 baru menunggu kalau tidak ada yang bisa dibaca, dan hanya
  saat menunggu task lain berjalan serta pembatalan dan tenggat terlihat. Handler
  HTTP/2 tetap berjalan sesudah kliennya pergi, sementara tempat koneksinya sudah
  bebas. Panggilan berkas yang menunggu giliran tidak bisa dibatalkan.
- **Yang dibuat:**
  1. Baca dan tulis soket di runtime mengurangi jatah task yang sama dengan kode
     Hex (D30): 250 per panggilan sistem ditambah satu per 8 byte. Saat habis,
     task lain berjalan, lalu pembatalan dan tenggat dicek.
  2. Koneksi HTTP/2 memegang tempatnya sampai semua handler-nya selesai. Handler
     tidak dibatalkan saat klien pergi, sama seperti HTTP/1.1.
  3. Panggilan yang masih menunggu giliran batal bersama task-nya. Export
     `blocking` dari task yang sudah dibatalkan langsung dijalankan kalau
     kodenya membatalkan sesuatu (`Task.steady`), seperti rollback sebuah
     driver. Kode lain ikut antre, lalu batal: task yang belum melihat
     pembatalannya mengambil worker terakhir yang menjalankan task.
  4. Data deflate yang menyalin dari sebelum awalnya adalah `InvalidData`.
     `miniz_oxide` tidak memeriksa jaraknya, jadi awal data dibuka dua kali kalau
     32 KB pertama hasilnya berisi byte nol.
- **Masih terbuka:** batas handler untuk seluruh server (sekarang tempat koneksi
  kali 256).
- **Status:** dibuat, menunggu tinjauan Damaera; belum di `main`.

## [2026-12-29] D437. SQLite: nama kolom yang tidak ada, NaN, dan pembagian dengan nol
- **Konteks:** SQLite menganggap `"nama"` sebagai teks kalau tidak ada kolom
  bernama itu, jadi kueri ke tabel yang migrasinya belum dijalankan memberi nama
  kolomnya sebagai isi di setiap baris, tanpa pesan. NaN disimpannya sebagai
  NULL, dan pembagian dengan nol juga NULL.
- **Yang dibuat:** pilihan SQLite yang membaca `"nama"` sebagai teks dimatikan
  untuk kueri dan untuk DDL (skema lama yang memakainya tetap terbaca), juga di
  `Sql.execute`; dan argumen NaN adalah `Error`, juga di `Sql.execute`. Migrasi
  yang sudah ditulis tidak berubah.
- **Dibiarkan, dan ditulis di spec:** pembagian dengan nol adalah `Error` di
  Postgres dan NULL di SQLite, yang tidak punya cara mudah untuk menolaknya;
  dan cek `@maxLength` di SQLite menghitung sampai `\0`, karena `length`
  berhenti di sana. Cek yang juga menolak `\0` bisa ditulis, tetapi setiap
  skema SQLite yang sudah ada lalu perlu migrasi yang menulis ulang tabelnya.
- **Opsi lain:** menyimpan NaN sebagai NULL seperti pustaka SQLite di JS; tetapi
  `None` dan NaN lalu tidak terbedakan, dan kolom wajib gagal dengan pesan lain.
- **Akibat:** SQL tulisan tangan yang memakai `"teks"` untuk teks sekarang error
  di SQLite; teks ditulis `'teks'`. Paket Turso punya sambungan sendiri dan
  belum berubah.
- **Status:** dibuat, menunggu tinjauan Damaera; belum di `main`.

## [2026-12-30] D438. Yang terjadi pada hasil dan program anak saat tugas dibatalkan
- **Konteks:** `Task.scope` yang tugas-tugasnya dibatalkan kembali seolah
  semuanya selesai, jadi `Task.timeout` di sekelilingnya memberi `Ok`.
  `Process.run` yang dibatalkan saat programnya baru dijalankan membiarkan
  program itu hidup. Dan pembacaan yang sudah mendapat datanya tepat saat
  waktunya habis membuang data itu tanpa pesan.
- **Yang dibuat:** lingkup yang tugasnya terpotong ikut berhenti; `Process.run`
  menjalankan dan menunggu programnya dalam satu panggilan, dan mematikannya
  kalau tidak selesai; `Process.wait` yang dibatalkan menyimpan keluaran yang
  sudah dibaca untuk `wait` atau `read` berikutnya; dan pembacaan (`Net`, `Tls`,
  `Dgram`, `File`, `Process`, `Http.WebSocket`) serta `Net.Server.accept` dan
  `Process.spawn` yang berhasil memberi hasilnya walaupun tugasnya dibatalkan:
  tugas itu berhenti di titik berikutnya.
- **Opsi lain:** `Process.spawn` juga mematikan programnya saat pegangannya
  dilepas. Tidak dibuat, karena spec dan Node membiarkannya hidup.
- **Akibat lain di perbaikan yang sama:** `Http.fetch` membaca jawaban sambil
  mengirim, dan jawaban yang selesai sebelum permintaannya terkirim semua
  menutup sambungannya, seperti `fetch` di Node; server menunggu klien yang
  masih mengirim paling lama lima detik sesudah menjawab 413; program anak
  tidak lagi mewarisi port server.
- **Pertanyaan terpisah:** tabel stdlib menyebut file sementara dan pengawasan
  folder untuk `Fs`, tetapi `Fs` tidak punya keduanya. Usulan: hapus dari tabel
  untuk v0.1, sesuai D389 (isi stdlib cukup yang sekarang).
- **Status:** dibuat, menunggu tinjauan Damaera; belum di `main`.

## [2026-12-30] D439. Penjaga pola, `@deriving(From)`, dan `try` di file tipe `opaque`
- **Konteks:** tiga hal yang tidak disebut spec, dan compiler menjawabnya
  berbeda-beda menurut tempatnya.
- **Yang dibuat:**
  1. Penjaga (`if` sesudah pola) ditanya sekali, dengan nama dari alternatif
     pertama yang cocok. Sebelumnya setiap alternatif yang cocok ditanya, jadi
     penjaga yang punya efek bisa berjalan dua kali.
  2. `@deriving(From)` ditolak kalau dua konstruktor membungkus tipe yang bisa
     sama, misalnya `A('a) | B(string)`: tidak ada satu jawaban untuk `string`.
     Sebelumnya konstruktor pertama dipakai tanpa pesan.
  3. `try` di dalam file sebuah tipe `opaque` mengubah error menurut tipenya,
     sama seperti di file lain. Isi tipe itu baru dilihat kalau menurut tipenya
     tidak ada `From` yang cocok.
- **Opsi lain:** (1) setiap alternatif dicoba lagi saat penjaganya gagal, seperti
  Rust. Yang dipilih mengikuti OCaml dan ReScript.
- **Akibat:** `| Pair(x, _) | Pair(_, x) if x > 0` untuk `Pair(0, 1)` sekarang
  lanjut ke kasus berikutnya. Untuk mencoba keduanya, tulis dua kasus.
- **Status:** dibuat, menunggu tinjauan Damaera; belum di `main`.

## [2026-12-30] D440. Nama crate native, nama tipenya, dan `impl` di file tes
- **Konteks:** dua crate native dengan `name` yang sama dalam satu program
  memakai simbol yang sama, jadi fungsi crate yang satu dipanggil untuk yang
  lain tanpa pesan. Tipe Rust bernama `Float` atau `Int` menjadi `float` dan
  `int` di Hex dan menutupi tipe bawaan. Dan `impl` di file `.test.hex` untuk
  tipe atau trait di file itu sendiri ditolak.
- **Yang dibuat:** `hex build` menolak dua crate native dengan satu nama;
  menolak tipe Rust yang namanya menjadi tipe bawaan, dan tipe atau field yang
  namanya menjadi kata kunci Hex; menolak `#[cfg]` pada field atau case; dan file
  tes dihitung sebagai modulnya untuk aturan letak `impl`.
- **Opsi lain:** nama paket Hex ikut di dalam simbol, supaya dua paket boleh
  memakai nama crate yang sama. Itu mengubah `hex-ffi` dan pustaka jadi yang
  sudah diterbitkan, jadi tidak untuk v0.1.
- **Akibat:** contoh di dokumentasi memakai `native` sebagai nama folder; paket
  yang juga menamai crate-nya `native` akan bentrok dengan paket lain yang
  begitu. Usulan: crate dinamai menurut paketnya.
- **Status:** dibuat, menunggu tinjauan Damaera; belum di `main`.

## [2026-12-30] D441. Nama variabel untuk field di `Env.load`
- **Konteks:** `Env.load` hanya menemukan field camelCase biasa. `pool_size`,
  `databaseURL`, `type_` dan field dengan `@Json.key` selalu dilaporkan
  "missing" walaupun variabelnya ada, dan aturan `Validate` yang gagal menyebut
  variabel yang salah. Angka dengan `@Json.string` tidak bisa dibaca dari
  variabel maupun formulir.
- **Yang dibuat:** nama variabel dihitung dari kunci JSON field itu, per kata:
  `databaseUrl`, `databaseURL` dan `database_url` semuanya `DATABASE_URL`;
  `@Json.key("appPort") port` adalah `APP_PORT`. Pesan error memakai hitungan
  yang sama. Angka dengan `@Json.string` dibaca seperti angka biasa.
- **Di perbaikan yang sama:** `@deriving(Flag)` menolak dua field yang salah
  satunya mematikan yang lain (`cache: bool` dan `noCache`), karena `--no-cache`
  tidak bisa berarti keduanya; kolom `i64` ditolak di tipenya dengan saran
  `int`; dan `Compress.brotliDecompress` menolak format "large window", seperti
  Node.
- **Status:** dibuat, menunggu tinjauan Damaera; belum di `main`.

## [2026-12-30] D442. Urutan langkah migrasi, dan nama yang bentrok di database
- **Konteks:** beberapa migrasi yang sah ditolak database (default bersama
  tipenya, kunci yang dirujuk tabel lain, nama index yang pindah tabel), dan satu
  menghapus semua baris tanpa pesan: tabel SQLite yang semua kolomnya diganti.
- **Yang dibuat:**
  1. Urutannya selalu: hapus yang memakai nama lama, ganti nama, lalu tambah yang
     baru, dengan rujukan (`references`) paling akhir. Ini mengganti butir 7 di
     rincian `hex db` (D189).
  2. Baris selalu disalin saat tabel SQLite dibangun ulang, juga kalau tidak ada
     kolom lama yang tersisa; `@autoIncrement` di tabel Postgres yang sudah
     berisi melanjutkan dari angka terbesar.
  3. Dua constraint, index atau tabel yang mendapat nama sama di database adalah
     error compile, begitu juga nama yang dipesan (`hex_migrations`, `hex_push`,
     `__hex_…`, `sqlite_…`, kolom sistem Postgres seperti `xmin`).
  4. `--rename` ke nama yang sudah dipakai ditolak, dan kolom SQLite yang
     menjadi kunci ditolak kalau berisi NULL.
- **Akibat:** database Postgres yang sudah punya dua constraint bentrok menyebut
  yang kedua `…_key1`; nama itu mungkin perlu disunting tangan di file
  migrasinya.
- **Status:** dibuat, menunggu tinjauan Damaera; belum di `main`.

## [2026-12-30] D443. Ganti tipe yang tidak terlihat oleh SQLite
- **Konteks:** `snapshot.json` hanya menyimpan tipe database. SQLite memakai satu
  tipe untuk `int` dan `bool`, dan satu untuk `string`, tanggal, uuid dan varian.
  Jadi `int` menjadi `bool`, atau `string` menjadi `Date.t`, tidak menghasilkan
  migrasi, dan nilai lama baru gagal dibaca saat program berjalan. Sekarang hanya
  ketahuan kalau default atau check kolom lamanya menunjukkan isinya.
- **Usulan:** satu kunci tambahan per kolom SQLite di `snapshot.json` dan
  `hex_push`, `"holds": "int"` (atau `bool`, `string`, `uuid`, `date`,
  `variant`). `hexSnapshot` tetap 1: compiler lama mengabaikan kunci itu.
- **Yang perlu dijawab:**
  1. Kapan file lama mendapat kunci itu? Usulan: langsung di `hex db generate`
     berikutnya, bukan menunggu migrasi baru.
  2. Apa isi migrasinya, karena tabelnya sendiri tidak berubah? Usulan: file
     berisi komentar, tempat orang menulis pengubahan nilainya.
- **Status:** terbuka, menunggu jawaban Damaera.

## [2026-12-30] D444. Halaman, `PageTest`, target fuzz, dan file di memori mengikuti yang ditirunya
- **Konteks:** beberapa bagian stdlib berbeda dari browser, dari disk, atau dari
  tipenya sendiri: teks di dalam `<script>` bisa menutup elemennya, teks CSS
  dengan kurung terbuka menelan aturan sesudahnya, `PageTest` mengirim formulir
  yang tidak dikirim browser, dan `Fs.withMemory` menerima yang ditolak disk.
- **Yang dibuat, dan perlu disetujui:**
  1. Masukan fuzz disimpan dengan nama field di Hex, bukan kunci JSON-nya.
     Masukan yang sudah tersimpan untuk tipe dengan `@Json.key` perlu diganti
     namanya. `Flag.parse` juga tidak lagi lewat `Json` milik record-nya.
  2. Satu file di memori paling besar 1 GiB; menulis lebih jauh adalah `Error`.
  3. `Fs.withMemory` panic kalau satu path di map-nya ada di dalam file lain.
  4. Kurung atau tanda kutip yang dibiarkan terbuka di teks CSS ditutup di
     akhir teks itu, bukan ditolak.
  5. Di `PageTest`, tindakan pada field yang `disabled`, `fill` pada yang
     `readonly`, dan memilih opsi yang `disabled` adalah kegagalan.
  6. `PageTest.submit` bekerja seperti `requestSubmit()` di JavaScript, tanpa
     tombol. Menekan Enter di browser mengirim tombol bawaannya.
  7. `Http.test` menjawab 500 untuk jawaban yang tidak bisa dikirim server, dan
     tanpa isi untuk `HEAD`, 204 dan 304.
- **Status:** dibuat, menunggu tinjauan Damaera; belum di `main`.

## [2026-12-30] D445. Build release: argumen tanpa register tidak lewat stack
- **Konteks:** fungsi Hex di build release memanggil dengan `tailcc`, yang
  membuat fungsi yang dipanggil membuang argumennya sendiri dari stack. Kalau
  fungsi itu berhenti karena `panic` atau dibatalkan, tabel pembongkaran stack
  tidak tahu berapa yang sudah dibuang, jadi program berhenti dengan
  `SIGSEGV` atau membaca memori yang salah. Ini kena setiap fungsi dengan
  argumen lebih banyak dari register: 8 bilangan bulat di arm64, 6 di x86-64.
- **Yang dibuat:** argumen tanpa register ditulis pemanggil ke memori milik
  thread (`task::ARGS`, 8.192 tempat), dan dibaca fungsi yang dipanggil di awal
  sekali, sebelum ia memanggil apa pun. Stack tidak pernah berisi argumen.
- **Akibatnya:** fungsi dengan lebih dari 8.192 argumen ditolak saat build.
  Panggilan dengan argumen yang muat di register tidak berubah.
- **Status:** dibuat, menunggu tinjauan Damaera; belum di `main`.

## [2026-12-30] D446. Kolom `Date.t` di Postgres menyimpan milidetik
- **Konteks:** `now()` Postgres punya mikrodetik, sedangkan `Date.t` milidetik.
  Kolom yang diisi `@defaultNow` dibandingkan dengan mikrodetiknya, tetapi
  dibaca tanpa itu. Jadi `filter(m => m.at == row.at)` tidak menemukan barisnya
  sendiri, dan `m.at > row.at` menemukannya: halaman sesudah satu baris
  mengulang baris itu. Di SQLite dan di array tidak begitu.
- **Yang dibuat:** tipe kolomnya `timestamptz(3)` (sebelumnya `timestamptz`),
  sehingga nilai dari `now()` dan dari program lain ikut dibulatkan.
- **Database lama:** `snapshot.json` mencatat tipe kolom, jadi `hex db generate`
  berikutnya menulis `alter table ... type timestamptz(3)` untuk setiap kolom
  tanggal, dengan nilai seperti yang selama ini terbaca. Postgres menulis ulang
  tabelnya dan menguncinya selama itu.
- **Pilihan lain:** memotong mikrodetik di setiap perbandingan (indeks kolomnya
  tidak terpakai), atau hanya di `default` (nilai dari program lain tetap salah).
- **Yang perlu dijawab:** cukupkah migrasi otomatis itu, atau perlu catatan
  khusus di pengumuman rilis karena tabel besar terkunci selama ditulis ulang?
- **Status:** dibuat, menunggu tinjauan Damaera; belum di `main`.

## [2026-12-30] D447. Record di dalam `Some`, `Ok`, array, dan tuple memakai tipe yang diharapkan
- **Konteks:** dua tipe record boleh punya field yang sama. `let a: step = {x: 1,
  y: 1}` memilih `step`, tetapi `let a: option<step> = Some({x: 1, y: 1})`,
  `Ok({x: 1, y: 1})` di fungsi yang mengembalikan `result<step, string>`, dan
  isi `array<step>` atau tuple ditolak dengan "cannot tell which record type this
  is", padahal tipenya sudah ditulis. Spec bagian 7 menyebut aturan ini untuk
  konstruktor (`Some(Center)`), tidak untuk record.
- **Yang dibuat:** record mengikuti aturan konstruktor (D331, D367): isi
  konstruktor, elemen array, dan tempat di tuple memakai tipe yang diharapkan di
  situ. Tanpa tipe yang diharapkan, record dicari dari fieldnya seperti dulu.
- **Pilihan lain:** tetap menolak, dan meminta `let x: step = {...}` lebih dulu.
- **Status:** dibuat, menunggu tinjauan Damaera; belum di `main`.

## [2026-12-30] D448. UUID di query dibandingkan sebagai teksnya
- **Konteks:** kolom `@uuid` adalah `string` di Hex dan `uuid` di Postgres. Di
  Postgres `u.id == teks` menjadi `Error` kalau `teks` bukan UUID, misalnya dari
  alamat `/users/abc`, dan UUID berhuruf besar dianggap sama. Di SQLite dan di
  array string itu tidak sama dengan UUID mana pun.
- **Yang dibuat:** string dari program diperiksa dulu di SQL
  (`case when $1 ~ '^[0-9a-f]{8}-...$' then $1::uuid end`). Kuncinya tetap
  dibandingkan sebagai `uuid`, jadi indeksnya tetap dipakai. Kolom teks yang
  dibandingkan dengan kolom UUID, di luar `Query.find`, memakai teks dari UUID
  itu. `Query.insert` dan `Query.update` dengan string yang bukan UUID tetap
  `Error`, karena tidak ada yang bisa disimpan.
- **Akibatnya:** SQL untuk Postgres lebih panjang di setiap pencarian lewat
  UUID. Lama satu pencarian tidak berubah di atas derau pengukuran.
- **Pilihan lain:** tetap `Error` (program harus memeriksa sendiri), atau tipe
  `Uuid` sendiri (fitur baru, di luar v0.1).
- **Status:** dibuat, menunggu tinjauan Damaera; belum di `main`.

## [2026-12-30] D449. Pemeriksa kedua di compiler yang dipakai pengguna
- **Konteks:** pemeriksa kedua (`recheck.rs`, `recount.rs`, `spot.rs`) memeriksa
  hasil pemeriksa tipe dan pembuat kode dengan cara lain. Sekarang ia hanya
  menyala di build debug compiler, jadi di semua test dan di fuzzer, dan mati di
  compiler yang dipasang pengguna (`HEX_RECHECK=1` menyalakannya). Di putaran
  ke-8 pencarian celah, sepuluh program lolos pemeriksa tipe padahal salah: enam
  crash, satu membaca alamat sebagai angka, dan tiga memakai trait yang tidak
  ada. Pemeriksa kedua menolak sembilan di antaranya dengan "internal error"
  (yang kesepuluh juga, sejak pemeriksaan `where` di tipe konkret ditambahkan).
- **Biayanya**, dengan `hex` release di laptop: `examples/m7` (`api`) 0,23 menjadi
  0,25 detik (CPU +9 %), `site/web` 0,51 menjadi 0,69 detik (CPU +18 %), dan
  `api --release` 0,29 menjadi 0,31 detik (CPU +7 %).
- **Opsi:** (a) menyala untuk semua, dan `HEX_RECHECK=0` mematikannya; (b)
  menyala hanya untuk `hex build --release`; (c) tetap seperti sekarang.
- **Usulan:** (a), paling tidak sampai Hex sudah lama dipakai. Celah di pemeriksa
  tipe lalu menjadi pesan yang bisa dilaporkan, bukan data yang rusak.
- **Keputusan (Damaera, 2026-12-30):** (c). Pemeriksa kedua tetap alat untuk
  mengembangkan Hex: menyala di build debug compiler, di test dan di fuzzer, dan
  mati di compiler pengguna. Yang jalan di semua build hanya pemeriksaan trait
  di tipe konkret (D453).
- **Status:** selesai, tidak ada yang perlu dibuat.

## [2026-12-30] D450. Modul yang bernama sama dengan trait bawaan
- **Konteks:** `Hash.hex` di paket sendiri tidak pernah terpakai: `Hash.hash(...)`
  dan `open Hash` selalu berarti trait bawaan `Hash`, tanpa pesan apa pun. Spec
  (bagian 9) mengatakan modul paket sendiri menutupi yang bawaan, tetapi hanya
  menyebut modul, bukan trait.
- **Yang dibuat:** memakai nama itu adalah error yang menyebut filenya dan
  menyarankan nama lain. Trait bawaan tetap terlihat di setiap file. Berlaku
  juga untuk dependency dan nama di `[modules]`.
- **Pilihan lain:** modul paket sendiri menutupi trait itu. Lalu `Hash.hash`
  berarti modulnya, sedangkan `where 'x: Hash` di file yang sama tetap berarti
  trait-nya.
- **Status:** dibuat, menunggu tinjauan Damaera; belum di `main`.

## [2026-12-30] D451. Giliran di `Channel`, pool database dan antrean runtime
- **Konteks:** task yang menunggu nilai dari `Channel` dibangunkan, lalu mencoba
  lagi. Task lain yang sedang berjalan bisa mengambil nilainya lebih dulu, dan
  yang disalip kembali ke ujung antrean. Pekerjaan yang memakai `Sql.Pool` terus
  menerus karena itu selalu menang: dengan `max=1`, sebuah permintaan menunggu
  5,9 dari 6 detik selama pekerjaan itu mengirim 6.000 query.
- **Yang dibuat:** aturan `Shared` (D321) berlaku juga di sini. Yang disalip
  kembali ke kepala antrean, dan yang sudah menunggu 1 ms langsung diberi
  nilainya. Sama untuk pengirim yang menunggu tempat dan untuk antrean di dalam
  runtime (`gate.rs`). Jam hanya dibaca kalau ada yang disalip.
- **Biayanya:** bolak-balik lewat `Channel` dan pool dengan 10 koneksi tidak
  berubah. Pool dengan satu koneksi yang dipakai 8 task tanpa pekerjaan apa pun
  di dalamnya 25 % lebih lama, karena gilirannya sekarang berpindah.
- **Pilihan lain:** selalu berurutan ketat; lebih lambat setiap kali ada antrean.
- **Status:** dibuat, menunggu tinjauan Damaera; belum di `main`.

## [2026-12-30] D452. `Http.static` dan file yang tidak bisa dibuka
- **Konteks:** kalau program kehabisan descriptor, file yang ada dijawab 404,
  yang boleh disimpan browser dan proxy, tanpa baris di log.
- **Yang dibuat:** jawabannya 500 dengan baris log `file not served` yang
  menyebut alasannya. File yang tidak boleh dibaca (`PermissionDenied`) tetap
  dianggap tidak ada, seperti sebelumnya.
- **Status:** dibuat, menunggu tinjauan Damaera; belum di `main`.

## [2026-12-30] D453. Trait yang diminta di tipe konkret, dan alias `opaque` di filenya sendiri
- **Konteks:** di putaran ke-9 pencarian celah, lima program lolos pemeriksa
  tipe lalu crash. Empat memakai `impl` yang hanya berlaku untuk sebagian tipe
  (`impl Show for two<int, 'i> where 'i: Hash`) pada tipe yang tidak
  memenuhinya; satu memakai `for` atas alias `opaque` yang punya `Iterable`
  sendiri, di filenya sendiri.
- **Yang dibuat:**
  1. Bagian pemeriksa tipe yang memutuskan "apakah tipe ini pasti punya trait
     itu" ditulis ulang sebagai pembuktian tersendiri (`holds.rs`): yang tidak
     terbukti ditolak. Pencariannya dibatasi, jadi compiler selalu selesai.
     Program buatan yang butuh lebih dari 10.000 langkah ditolak walau benar.
  2. Di semua build, juga compiler pengguna, setiap fungsi generik diperiksa
     sekali lagi di tipe konkretnya saat dibuat menjadi kode mesin. Kalau trait
     yang dipakai tidak ada, hasilnya error, bukan program yang crash.
     Bagian lain dari pemeriksa kedua tetap mati di sana (D449).
  3. Error dari `main` dan dari sebuah test, dan baris `a == b` di contoh
     dokumentasi, sekarang meminta `Show`.
  4. Alias `opaque` di filenya sendiri: operator, `${}`, `compare` dan `hash`
     memakai milik tipe yang diwakilinya, untuk semua tipe (dulu untuk `string`
     begitu, untuk tuple tidak). `impl` milik alias dipakai kalau nilainya ada
     di dalam tipe lain, dan oleh `for`. Alias dengan `Eq` sendiri butuh `Ord`
     dan `Hash` sendiri juga di sana, seperti di file lain.
  5. Di file itu pula, `Map.t<string, int>` bukan lagi `Map.t<name, int>` kalau
     `name` punya `Eq` atau `Hash` sendiri. Dulu cocok, dan tidak ada kunci yang
     bisa ditemukan.
- **Pilihan lain untuk 4:** `impl` milik alias dipakai juga oleh operator di
  filenya sendiri. Lebih seragam dengan file lain, tetapi `impl Eq for name`
  yang ditulis `(a, b) => a == b` lalu memanggil dirinya sendiri tanpa akhir.
- **Status:** dibuat, menunggu tinjauan Damaera; belum di `main`.

## [2026-12-30] D454. Koneksi yang dikembalikan ke pool, `Sql.close` dan `connect_timeout`
- **Konteks:** tiga hal di `Sql` dan `Postgres` yang tidak ditulis di dokumentasi.
  1. `Sql.Pool.release` dua kali untuk satu koneksi menaruhnya dua kali di pool:
     dua task memakai satu koneksi sekaligus, atau `release` menunggu selamanya.
  2. `Sql.close` pada Postgres membiarkan koneksinya terbuka sampai nilainya
     dibuang.
  3. `connect_timeout` di URL hanya berlaku untuk sambungan TCP. Server yang
     menerima sambungan lalu diam membuat `Postgres.connect` menunggu tanpa akhir.
- **Yang dibuat:**
  1. `release` yang kedua, dan `release` dari koneksi yang bukan milik pool itu,
     adalah `panic` yang menyebut sebabnya.
  2. `Sql.close` menutup koneksi yang menganggur saat itu juga, dan yang sedang
     dipakai begitu kembali.
  3. `connect_timeout` mencakup TLS dan masuk ke database juga.
- **Pilihan lain untuk 1:** `release` kedua tidak berbuat apa-apa. Kesalahannya
  jadi tidak terlihat, padahal bagian program yang satu lagi mungkin masih
  memakai koneksinya.
- **Status:** dibuat, menunggu tinjauan Damaera; belum di `main`.

## [2026-12-30] D455. Pamit HTTP/2, `close` WebSocket, dan alias di `Map`, `Query` dan filenya sendiri
- **Konteks:** temuan putaran kesepuluh yang aturannya tidak ditulis di
  dokumentasi.
  1. Koneksi HTTP/2 yang menganggur diberi pamit 60 detik sesudah permintaan
     terakhir *datang*, lalu ditutup 10 detik kemudian: unduhan yang lambat
     terpotong, dan permintaan yang berpapasan dengan pamit itu tidak dijawab.
  2. `Http.WebSocket.close` memotong pesan yang masih dikirim task lain.
  3. `Map.t<string, int>` masih bisa menjadi `Map.t<name, int>` lewat tipe lain
     yang menyimpan peta itu, atau lewat `SharedMap`.
  4. `Query` membandingkan dan mengurutkan kolom menurut nama konstruktornya,
     walau tipenya punya `Eq` atau `Ord` sendiri: barisnya lain dari lambda yang
     sama atas array.
  5. Di filenya sendiri, alias `opaque` sering tidak diterima sebagai tipe yang
     diwakilinya, misalnya `let s: side = Center`.
- **Yang dibuat:**
  1. Waktu menganggur dihitung dari jawaban terakhir. Sesudah pamit, koneksi
     tetap ada selama masih ada jawaban yang berjalan atau klien masih membaca;
     batas 10 detik hanya untuk server yang berhenti.
  2. `close` menunggu pesan yang sedang ditulis. Lima detik untuk klien menutup
     dihitung dari saat frame `close` keluar.
  3. Untuk setiap tipe dicari parameter mana yang menjadi kunci di dalamnya, dan
     di situ alias dengan `Eq` atau `Hash` sendiri tidak cocok dengan tipe yang
     diwakilinya.
  4. Membandingkan atau mengurutkan kolom seperti itu adalah error yang
     menyarankan melakukannya sesudah `Query.all`. `== None` tetap boleh.
  5. Alias di sana menentukan konstruktor, rekor, dan parameter lambda, dan
     berlaku di `for i in k to 9`, `~x: alias=?`, `??`, dan `Query`.
- **Tetap ditolak:** memberikan nilai alias kepada fungsi yang meminta sebuah
  trait, di filenya sendiri, kalau hanya aliasnya yang punya trait itu dan tipe
  yang diwakilinya tidak. Di filenya sendiri operator memakai milik tipe yang
  diwakili, jadi keduanya harus punya. `main` dan test juga tidak boleh
  mengembalikan alias dari `result`.
- **Pilihan lain untuk 4:** `Eq` sendiri diterjemahkan ke SQL. Tidak bisa untuk
  fungsi sembarang.
- **Status:** dibuat, menunggu tinjauan Damaera; belum di `main`.

## [2026-12-30] D456. Alias di file test, variabel tipe yang tak terpilih, dan batas `Sql.Pool`
- **Konteks:** temuan putaran kesebelas yang aturannya tidak ditulis di
  dokumentasi.
  1. File test sebuah modul melihat isi tipe `opaque` modulnya, tetapi alias
     `opaque` di sana tetap tertutup bagi pemeriksa tipe, sementara generator
     kode sudah menganggapnya terbuka.
  2. Variabel tipe yang hanya disebut di anotasi sebuah lambda atau nilai
     lokal, dan tidak dipilih siapa pun, menghentikan build dengan galat
     internal.
  3. `Map.t<string, int>` masih bisa menjadi `Map.t<name, int>` lewat argumen
     sebuah trait, atau kalau `impl Hash` ditulis untuk tipe yang memuat
     aliasnya (`box<name>`).
  4. `Sql.Pool.release` yang kedua untuk koneksi yang sama masih diterima
     kalau koneksi lain sedang dipinjam.
  5. File dari formulir hilang sebelum dibaca kalau permintaannya tidak dibaca
     server, dan di `Http.test` sebelum jawaban yang mengalir selesai.
- **Yang dibuat:**
  1. File test melihat alias modulnya seperti modul itu sendiri:
     `Test.equal(cents(5) + 1, 6)`.
  2. Variabel seperti itu menjadi `unit`, atau error yang jelas kalau ia
     diminta punya trait yang tidak dimiliki `unit`.
  3. Keduanya ditolak.
  4. Tidak diubah, batasnya ditulis di dokumentasi `release`. Koneksi yang
     dikembalikan boleh berupa salinan yang sudah berubah, jadi pool tidak bisa
     membedakannya dari koneksi lain yang sedang dipinjam. Driver bawaan tidak
     pernah mengembalikan dua kali.
  5. File itu tetap di memori, karena badan permintaannya memang sudah di
     memori.
- **Pilihan lain untuk 4:** `Pool.connect` memberi tiket yang harus dibawa ke
  `release`. Itu mengubah API semua driver, jadi tidak dilakukan tanpa
  persetujuan.
- **Status:** dibuat, menunggu tinjauan Damaera; belum di `main`.

## [2026-12-30] D457. Argumen atribut yang disalin, dan nilai generik di file lain
- **Konteks:** temuan putaran kedua belas yang aturannya tidak ditulis di spec.
  1. `{...base}` menyalin field beserta atributnya, dan argumennya diperiksa
     untuk tiap tipe. Yang dicatat pemeriksa (konversi `try`, `{}`, nilai
     generik yang dipecah) hanya satu untuk semua salinan, sehingga sebuah
     `int` bisa dibaca sebagai `string`.
  2. Nilai generik yang dipakai dari file lain dibuat dengan pandangan file
     pemakainya, juga terhadap tipe `opaque`.
  3. Fungsi di sebuah `let rec ... and` yang memanggil anggota lain dengan
     variabel tipe yang tidak dipilih siapa pun menghentikan build.
- **Yang dibuat:**
  1. Tiap salinan menyimpan catatannya sendiri. Argumen atribut adalah kode file
     tempat ia ditulis, juga di tipe file lain yang menyalinnya: alias `opaque`
     dan operator di dalamnya berlaku seperti di sana.
  2. Nilai generik, juga `compare`, `hash` dan `Console.log` sebagai nilai,
     melihat tipe seperti file tempat ia ditulis, sama dengan fungsi.
  3. Variabel seperti itu menjadi `unit`, sama dengan D456 nomor 2, atau error
     yang jelas kalau ia diminta punya trait yang tidak dimiliki `unit`.
- **Status:** dibuat, menunggu tinjauan Damaera; belum di `main`.

## [2026-12-30] D458. Atribut di field yang menjadi `option`, dan variabel tipe yang tersimpan di luar `impl`
- **Konteks:** temuan putaran ketiga belas (khusus type system) yang aturannya
  tidak ditulis di spec.
  1. `type box<'a> = {@with(x => ...) item: 'a}` dipakai sebagai
     `box<option<int>>`: derive membacanya sebagai field opsional (D335),
     dengan `'field` tipe di dalam `option`, sedangkan atributnya dibuat untuk
     seluruh `option`. Sebuah `int` terbaca sebagai `option`.
  2. Atribut yang boleh di `Field` dan `OptionalField`, dengan `'field` di
     hasilnya, dibaca di `Fields.map` tanpa `~optional`: di field opsional
     `'field`-nya dua tipe sekaligus.
  3. `let last = Shared.make(None)` bisa menerima `'a` milik sebuah `impl`,
     derive atau atribut, sehingga satu nilai menyimpan tipe yang berbeda-beda.
- **Yang dibuat:**
  1. Atribut di field itu dibuat untuk tipe di dalam `option`-nya, sama
     seperti kalau field-nya ditulis `item: option<int>`. Untuk `None` ia tidak
     dipanggil. Kalau tipe di dalamnya tidak punya trait yang diminta derive,
     build berhenti dengan error yang menyebut trait-nya.
  2. Itu error, dengan saran memberi `~optional=f => ...`.
  3. Itu error yang menunjuk nilainya dan tempat `'a`-nya.
- **Pilihan lain untuk 1:** field bertipe `'a` tidak pernah opsional bagi
  derive, apa pun `'a`-nya. Lebih sederhana dan tidak bisa kekurangan trait,
  tetapi JSON `box<option<int>>` dengan `None` lalu menulis `null`, bukan
  menghilangkan kuncinya (D335).
- **Status:** dibuat, menunggu tinjauan Damaera; belum di `main`.

## [2026-12-30] D459. `where` di dalam `impl`, atribut yang tipenya belum diketahui, dan field yang sedang dibuka
- **Konteks:** temuan putaran keempat belas (type system) yang aturannya tidak
  ditulis di spec.
  1. Fungsi di dalam sebuah `impl` atau derive bisa menulis `where 'a: Num`
     untuk `'a` milik `impl`-nya. Pemakainya tidak pernah diberi tahu, jadi dua
     `string` dijumlahkan seperti angka.
  2. `@attribute(Field) let hook = top`, dengan `top` yang tipenya baru
     ditentukan di bawah derive: `hook` dibaca sebagai nilai dan ditulis
     sebagai fungsi.
  3. `Fields.map(value, (mut f) => ...)`: `f.name` dibaca sebagai field yang
     sedang dibuka, juga sesudah `f` diberi nilai lain.
  4. `{a: _, a: 1}` di sebuah pola: pemeriksa kelengkapan memakai yang satu,
     kode yang dibuat memakai yang lain.
  5. `derive All for record where 'field: Conv`, dengan `Conv<'k>` yang punya
     parameter: setiap field ditolak, dengan saran menulis `impl` yang sudah
     ada.
  6. Jawaban sebuah kontrak HTTP yang tipenya `opaque` dan isinya `result`:
     yang dikirim isinya (dengan 422 untuk `Error`), bukan `Json.Codec`
     miliknya, jadi yang disembunyikan modulnya ikut terkirim.
- **Yang dibuat:** yang pertama sampai kelima error yang jelas.
  1. `where` di fungsi di dalamnya hanya boleh meminta yang sudah diminta
     `impl` atau derive-nya. Di fungsi biasa tidak berubah: permintaannya
     menjadi permintaan fungsi luarnya.
  2. Tipe atribut harus diketahui di tempat ia ditulis; saran errornya menulis
     tipenya.
  3. Field dan constructor yang sedang dibuka tidak bisa `mut`; akumulator
     `Fields.fold` tetap bisa. Sarannya `let mut other = f`.
  4. Satu field sekali saja di sebuah pola, sama dengan di record.
  5. `where` sebuah derive hanya menyebut trait tanpa parameter, sama dengan
     trait yang diturunkannya.
  6. Tipe `opaque` adalah tipenya sendiri di kontrak: dikirim dengan 200 lewat
     `Json.Codec`-nya, dan `Http.Schema`-nya yang masuk dokumen.
- **Status:** dibuat, menunggu tinjauan Damaera; belum di `main`.

## [2026-12-30] D461. Panggilan ekor di Windows dengan `--release` (melengkapi D398)
- **Konteks:** `hex build --release --target x86_64-windows` bisa berhenti
  dengan "Can't handle guaranteed tail call under win64 yet", juga untuk
  program biasa. Pemicunya fungsi yang diakhiri panggilan ke fungsi dengan
  parameter lebih banyak, kalau lebih dari empat: sisanya lewat stack, dan
  LLVM tidak bisa meluaskan tempatnya di Windows. Build biasa (Cranelift)
  tidak kena.
- **Opsi:** (a) panggilan seperti itu menjadi panggilan biasa, jadi rekursi
  yang panjang bisa menghabiskan stack hanya di Windows; (b) fungsi
  pemanggil menerima parameter kosong secukupnya, sehingga tempatnya sudah
  ada.
- **Keputusan (2026-12-30):** (b), di `crates/hex-codegen/src/room.rs`, dan
  hanya untuk Windows. Fungsi yang dipakai sebagai nilai semuanya mendapat
  tempat yang sama, karena pemanggilnya tidak tahu fungsi mana yang
  dipanggil. Panggilan ekor yang dibuat LLVM sendiri, dan tidak muat,
  menjadi panggilan biasa lagi.
- **Test:** `crates/hex-cli/tests/windows/tails.hex`, yang dijalankan
  `scripts/windows.sh`, dan test LLVM yang membangunnya untuk Windows.
- **Nomor:** D412–D460 dipakai branch lain (diperiksa 2026-12-30).
- **Diganti D445 (2026-12-30):** sejak argumen tanpa register lewat memori
  milik thread, tidak ada fungsi yang menerima argumen di stack, juga di
  Windows. Tempat kosong itu tidak dibutuhkan lagi, jadi `room.rs` dihapus.
  Kedua test-nya tetap.
- **Status:** diputuskan dan dibuat, lalu diganti D445.

## [2026-12-30] D463. `[scripts]` di `hex.toml` dan `hex run`
- **Konteks:** Damaera mengusulkan perintah bernama untuk sebuah proyek,
  seperti `scripts` di `package.json`. Fitur ini di luar spec: `hex.toml`
  menolak `[scripts]` dengan "unknown section", dan `hex run` tidak ada.

  ```toml
  [scripts]
  bundle = "cd bundle && hex build && ./bundle"
  ```

  ```
  $ hex run bundle
  ```
- **Fakta (dicoba 2026-12-30 dengan `hex` 0.0.1 yang terpasang; parsernya
  sama di `main`):** dependency yang `hex.toml`-nya punya `[scripts]`
  menggagalkan build pemakainya. Jadi kalau v0.1.0 tidak mengenal bagian itu,
  paket yang memakainya nanti tidak bisa dipakai siapa pun di v0.1.0.
- **Pertanyaan 1, arti `hex run`:**
  - (a) `hex run <nama>` hanya untuk script. Tanpa nama: daftar script.
  - (b) seperti (a), dan `hex run main.hex` atau `hex run` tanpa nama
    menjalankan program, seperti `go run` dan `cargo run`.
  - (c) nama lain untuk script, misalnya `hex task <nama>`, supaya `hex run`
    bisa berarti "jalankan program".
  - **Usulan:** (a). `hex run main.hex` dijawab error yang menyebut `hex dev`
    dan `hex build`, dan nama script tidak boleh memuat titik, jadi bentuk
    itu masih bisa diberi arti nanti. Yang tertutup hanya `hex run` tanpa
    nama sebagai "jalankan program"; draf paket `Ui` (T317 di
    `docs/plan-m8.md`) memakainya dengan arti itu dan perlu disesuaikan.
- **Pertanyaan 2, shell:**
  - (a) `/bin/sh -c`, seperti npm di macOS dan Linux.
  - (b) shell kecil buatan sendiri di dalam `hex`, sama di semua sistem,
    seperti Deno dan Bun. Butuh dependency atau banyak kode.
  - (c) tanpa shell: array program dan argumennya. Contoh di atas, dengan
    `cd` dan `&&`, tidak bisa ditulis.
  - **Usulan:** (a). `$SHELL` pengguna tidak dipakai, supaya script sama
    untuk semua orang. Di Linux `sh` sering `dash`, jadi yang ditulis harus
    POSIX, bukan khusus bash.
  - **Windows:** ditunda bersama toolchain Windows (D113). Pilihannya waktu
    itu `cmd` seperti npm (`./bundle` tidak jalan di sana) atau baris
    tersendiri per sistem. Sekarang nilai script hanya string; bentuk lain
    adalah error, jadi bisa ditambah nanti.
- **Pertanyaan 3, kapan:**
  - (a) lengkap di v0.1.0.
  - (b) v0.1.0 hanya menerima bagian `[scripts]` tanpa memakainya, dan
    `hex run` menyusul.
  - (c) semuanya sesudah v0.1.0.
  - **Usulan:** (a), tetapi tidak menahan rilis: kalau belum selesai saat
    v0.1.0 siap, paling sedikit (b) ikut. (c) ditolak karena fakta di atas.
- **Usulan rincian:**
  1. **Nama:** huruf ASCII, angka, `-` dan `_`, diawali huruf atau angka.
     Nilainya string satu baris yang tidak kosong; yang panjang ditulis di
     file `.sh` atau program Hex. Nama ganda adalah error.
  2. **Argumen tambahan** sesudah `--`, seperti `hex dev` dan `hex prof`:
     `hex run bundle -- --sign "Nama Saya"`. Ditambahkan di akhir perintah,
     masing-masing dikutip, jadi spasi dan `$` sampai apa adanya. Pada
     `a && b` hanya `b` yang menerimanya. Tanpa `--` adalah error yang
     menunjukkan bentuk benarnya.
  3. **Folder kerja:** folder `hex.toml` yang memuat script. `hex run`
     dipanggil dari folder itu, seperti `hex build`; folder di atasnya tidak
     dicari.
  4. **Workspace:** root boleh punya `[scripts]`, juga tanpa `[package]`.
     Dari root, `hex run x` hanya menjalankan script root, sekali; tidak
     untuk semua anggota seperti `hex build`. `hex run -p web x` menjalankan
     script `web` di folder `web`. Anggota tidak mewarisi script root, tetapi
     errornya menyebut kalau nama itu ada di root atau di anggota lain.
  5. **Yang dicetak:** perintahnya lebih dulu, `$ cd bundle && ...`, ke
     stderr, supaya stdout hanya milik script.
  6. **Status dan sinyal:** proses `hex` digantikan oleh `sh` (`exec`). Jadi
     status keluar, Ctrl-C, dan SIGTERM persis milik script, tanpa proses
     `hex` di tengah. Status 1 kalau nama script tidak ada atau `sh` tidak
     bisa dijalankan, 2 untuk baris perintah yang salah.
  7. **`hex` di dalam script** adalah `hex` yang sedang jalan: foldernya
     ditaruh paling depan di `PATH`. Kalau tidak, `target/debug/hex run x`
     memanggil `hex` lain yang kebetulan terpasang. Akibatnya
     `.hex-version` (D460) di folder lain yang dimasuki script tidak dibaca.
     Selebihnya lingkungan diteruskan apa adanya.
  8. **Tanpa nama:** daftar nama dan perintahnya menurut urutan di
     `hex.toml`, ke stdout, status 0. Dari root workspace, script anggota
     ikut ditampilkan dengan `-p`-nya. Tanpa script satu pun: kalimat yang
     menunjukkan cara menulisnya, juga status 0.
  9. **Tidak ada script otomatis.** Script hanya jalan lewat `hex run`
     dengan namanya. Tidak ada `prebuild`, `postinstall` atau hook lain, dan
     script bernama `build` tidak mengubah `hex build`.
  10. **Dependency:** scriptnya tidak pernah dijalankan, tidak ditampilkan,
      dan tidak bisa dipanggil; `-p` hanya menerima anggota workspace. Isi
      `[scripts]` milik dependency dilewati tanpa diperiksa, jadi bentuk
      baru di versi nanti tidak merusak pemakai versi lama. Ini tidak
      mengubah `[native]`: crate Rust milik dependency tetap dibangun Cargo,
      yang bisa menjalankan kode saat build (`SECURITY.md`).
- **Batasnya:** paket tidak bisa memberi perintah kepada pemakainya lewat
  `[scripts]`. Pembungkus aplikasi macOS dari paket `Ui` tetap butuh barisnya
  di `hex.toml` tiap aplikasi, dan program pembungkusnya di sana juga atau
  terpasang sendiri.
- **Pesan error (contoh):**

  ```
  hex run: there is no script `bundel`
    = help: did you mean `bundle`?

  hex run: there is no script `bundle` in this folder
    = help: the member `desktop` has it: `hex run -p desktop bundle`

  hex run: `--sign` is not an option of `hex run`
    = help: put arguments of the script after `--`: `hex run bundle -- --sign`
  ```
- **Pengerjaan:** `[scripts]` di parser `manifest.rs`,
  `crates/hex-cli/src/run.rs`, bantuan, test, lalu spec (tabel `hex.toml` dan
  tabel perintah) dan situs. Tanpa dependency baru. `-p` hanya boleh dibaca
  sebelum `--`; `take_package` sekarang membaca semua argumen.
- **Nomor:** D461 dipakai dua keputusan di dua branch, jadi D462 dikosongkan
  untuk salah satunya (semua branch dan worktree diperiksa 2026-12-30).
- **Keputusan (Damaera, 2026-12-30):** ketiga usulan disetujui: 1 (a), 2 (a),
  3 (a).
- **Dibuat:** seperti usulan, dengan test di `crates/hex-cli/tests/scripts.rs`.
  `parse_dependency` di `manifest.rs` membaca `hex.toml` milik dependency.
- **Status:** diputuskan dan dibuat; belum di `main`.

## [2026-12-30] D465. Pertukaran kunci TLS pasca-kuantum (mengubah D83 dan D85)
- **Konteks:** Damaera meminta Hex aman dari komputer kuantum. TLS di atas
  `ring` hanya punya kurva klasik, jadi trafik yang direkam sekarang bisa
  dibuka nanti. AES-256-GCM, SHA-256 dan HMAC tidak perlu diganti.
- **Opsi:**
  - (a) `rustls` dengan `aws-lc-rs`, yang punya X25519MLKEM768; `Crypto`
    ikut pindah, dan `ring` keluar.
  - (b) `ring` tetap, dan ML-KEM dari crate Rust murni lewat
    `SupportedKxGroup` buatan sendiri. Binary lebih kecil, tetapi bagian
    hibridanya menjadi kode kripto yang kita rawat sendiri.
- **Dibuat:** (a). `Http`, `Tls` dan klien `https://` menawarkan
  X25519MLKEM768 lebih dulu; pihak yang belum punya mendapat kurva klasik.
  API dan program Hex tidak berubah.
- **Belum:** tanda tangan pasca-kuantum (ML-DSA) di sertifikat, `Crypto` dan
  `Jwt`; Ed25519, P-256 dan RSA tetap klasik. TLS 1.2 dan pihak tanpa
  ML-KEM juga tetap klasik, jadi Hex tidak disebut "quantum-safe" tanpa
  keterangan.
- **Hasil (2026-12-30):** ke `pq.cloudflareresearch.com`, `Http.fetch`
  mendapat `kex=X25519MLKEM768` di macOS arm64, Linux arm64 dan x86-64;
  sebelumnya `X25519`. Handshake lokal, median: 676 µs menjadi 681 µs.
  Hello world macOS 0,91 MB menjadi 1,54 MB, karena linker tidak membuang
  assembly `aws-lc`; klien HTTPS macOS 4,07 MB menjadi 5,55 MB. Di Linux
  arm64 hello world sekitar 0,85 MB menjadi 1,07 MB dan klien HTTPS 3,28 MB
  menjadi 4,94 MB (pembandingnya build `game-engine`, jadi kira-kira).
  Windows baru dicek sampai linking.
- **Nomor:** D412 sampai D464 dipakai branch lain.
- **Status:** dibuat di branch `post-quantum-tls`; belum digabung.

## [2026-12-30] D466. Batas waktu server untuk klien lambat, dan tugas yang dibatalkan di tengah `Shared`, transaksi, dan form
- **Konteks:** temuan putaran kedua belas (stdlib dan runtime) yang aturannya
  tidak ditulis di spec.
  1. Server yang penuh menutup koneksi yang menunggu permintaan berikutnya,
     juga kalau permintaannya sudah terkirim: 5 dari 20 yang terjawab.
  2. Jawaban HTTP/2 untuk klien yang membaca pelan terpotong lima detik
     sesudah kata terakhir klien.
  3. Transaksi Postgres yang dibatalkan saat menunggu `Shared` milik tugas
     lain meninggalkan koneksinya di pool dengan transaksi terbuka.
  4. `Shared.update` di dalam `update`-nya sendiri kadang dikira tugas lain,
     jadi tugasnya menunggu dirinya sendiri.
  5. Panic di dalam transaksi dilaporkan dengan tempat di `Task.hex`.
  6. File sementara sebuah form tertinggal kalau servernya dibatalkan.
- **Yang dibuat:**
  1. Permintaan yang sudah terkirim dijawab dulu, paling lama 5 detik; klien
     yang tidak berhenti mengirim tetap ditutup.
  2. Koneksi ditutup kalau semuanya sudah diambil, atau kalau klien tidak
     mengambil apa pun selama satu menit.
  3. Kode stdlib yang membereskan sesuatu (`Task.steady`) tetap menunggu
     `Shared` itu, bukan berhenti di sana.
  4. Kunci sebuah `Shared` menyebut tugas pemegangnya, jadi `update` di dalam
     `update`-nya sendiri selalu panic yang jelas.
  5. Panic itu dilaporkan di tempat aslinya.
  6. Server menghapusnya sendiri, juga saat dibatalkan.
- **Status:** dibuat, menunggu tinjauan Damaera; belum di `main`.

## [2026-12-31] D467. `'field` di luar sebuah field, dan `'a` milik tipe di argumen atribut
- **Konteks:** temuan putaran kelima belas (type system) yang aturannya tidak
  ditulis di spec.
  1. `let f = (x: 'field) => [x]` di sebuah derive, di luar fungsi yang
     diberikan ke `Fields.map`: tidak ada field, jadi tipenya tidak pernah
     diketahui. Compiler menjawab "internal error".
  2. `type range<'a> = {@with((v: 'a) => ...) v: 'a}`: `'a` di argumen atribut
     adalah variabel lain, jadi selalu ditolak ("expected `'a`, found `'a`").
- **Yang dibuat:**
  1. Error yang jelas: `'field` ada di fungsi yang diberikan ke `Fields` dan di
     atribut. Untuk fungsi yang menerima tipe apa pun, sarannya `'a`.
  2. `'a` di argumen atribut adalah `'a` milik tipenya. Di tipe yang menyalin
     field itu lewat `...range<int>`, `'a` adalah `int`.
- **Status:** dibuat, menunggu tinjauan Damaera; belum di `main`.

## [2026-12-31] D468. Tipe `opaque` yang ditanya di satu file dan ditemukan di file lain
- **Konteks:** temuan putaran keenam belas (type system). Di filenya sendiri
  sebuah tipe `opaque` yang menamai tipe lain adalah tipe itu juga, di file
  lain tidak. Kalau modulnya meminta trait dari nilai yang tipenya belum
  diketahui, lalu file lain (atau `try` ke tipe error fungsi) yang menemukan
  tipenya, pemeriksa bertanya dengan satu aturan dan kode yang dibuat memakai
  aturan lain: isi memori dibaca sebagai tipe yang salah.
- **Yang dibuat:**
  1. Tipe yang ditemukan file lain harus punya trait yang diminta, dan tipe
     yang dinamainya juga (seperti D455). Kalau tidak, error di tempat
     tipenya ditemukan: "this is a `t`, as another file says".
  2. `'a` milik fungsi yang tipenya ditulis lewat alias (`box<'a>` di filenya
     sendiri) memakai `impl` milik tipe `'a`, sama seperti `'a` biasa.
  3. Variabel tipe bernama (`'n`) di dalam sebuah `let` milik `let` itu, di
     mana pun pertama kali disebut.
  4. File test sebuah modul melihat tipe `opaque`-nya seperti modulnya, juga
     untuk operator: `+`, `==` dan `${}` adalah milik tipe yang dinamainya.
  5. `@noShow` pada tipe seperti itu menyembunyikan isinya juga kalau tipe di
     baliknya punya `impl Show`.
  6. `try` ke `Error.t` menulis error `opaque` dengan `impl Show` miliknya di
     setiap file, juga di file modulnya.
  7. Kalau modul lain di program bernama sama, `self.moduleName` dan nama tipe
     di skema OpenAPI dan TypeScript menyebut paketnya: `Utils.Kinds`.
  8. Hitungan pada nilai yang bukan angka tidak pernah menjadi kode: compiler
     berhenti dengan "internal error", juga di build milik pengguna.
- **Status:** dibuat, menunggu tinjauan Damaera; belum di `main`.

## [2026-12-31] D469. Kunci `Map` dengan `Hash` sendiri, dan batas dengan Rust
- **Konteks:** temuan putaran ketujuh belas (type system dan pembuat kode)
  yang aturannya belum ditulis di spec.
  1. `Map` yang kuncinya punya `Hash` atau `Eq` buatan sendiri bisa dipakai
     sebagai `Map` dengan tipe kunci lain, lalu `Map.get` menjawab `None`
     untuk kunci yang ada.
  2. `==` pada tipe `opaque` yang menamai tipe `@noEq` jalan di file tipenya.
  3. Nilai `#[opaque]` milik Rust bisa dibuat dari angka di file test
     `native.test.hex`; `native.hex` tulisan tangan bisa memanggil fungsi
     runtime; crate native bernama `hex-runtime` menggantikan fungsi runtime;
     dan tipe Rust yang atributnya tidak terbaca `hex build` tertukar dengan
     tipe lain yang bernama sama. Semuanya membuat Rust membaca memori yang
     salah.
- **Yang dibuat:**
  1. Di dalam kunci, tipe dengan `Eq` atau `Hash` sendiri tidak pernah melihat
     lewat tipe `opaque`: `box<name>` dan `box<string>` adalah dua tipe,
     untuk `impl` mana pun yang dipunyai `box`.
  2. Operator di file tipe itu tetap milik tipe yang dinamainya, jadi `==`
     di sana ditolak kalau tipe itu `@noEq`.
  3. Tidak ada file Hex yang melihat isi nilai `#[opaque]`. Hanya
     `src/native.hex` buatan `hex build`, di paket yang punya `[native]`, yang
     fungsinya ada di Rust. Crate bernama `hex-runtime` ditolak. Atribut
     Rust yang tidak terbaca `hex build` adalah error saat crate dibangun.
  4. `hex test` menolak `utils.test.hex` kalau `Utils` adalah dependency (dulu
     test-nya diam-diam tidak jalan), dan memberi tahu kalau program test mati
     karena sinyal.
- **Status:** dibuat, menunggu tinjauan Damaera; belum di `main`.

## [2026-12-30] D470. Yang dibutuhkan server SMTP: `Dns.resolve*`, `Tls.accept`, dan kunci RSA 1024 bit
- **Konteks:** MX small.email ditulis ulang dengan Hex (pengganti Haraka,
  hanya email masuk). Tiga hal belum ada di stdlib: record DNS selain
  alamat, STARTTLS di sisi server, dan kunci RSA di bawah 2048 bit.
  Pengguna mempersilakan menambahkannya di repo ini (Damaera, 2026-12-30).
- **Dibuat, semuanya tambahan:**
  - `Dns.getServers`, `resolve4`, `resolve6`, `resolveMx`, `resolveTxt` dan
    `reverse`, dengan nama, bentuk hasil dan kode error Node. Ditulis dengan
    Hex di atas `Dgram` dan `Net`: UDP dengan EDNS, lalu TCP kalau
    jawabannya terpotong. Empat putaran, 2 detik lalu dua kali lipatnya,
    seperti c-ares. `~servers` mengganti `setServers` Node, karena Hex tidak
    punya keadaan global yang bisa diubah. `reverse` selalu `ENOTFOUND` kalau
    gagal, seperti Node, yang setelah itu mencari di `/etc/hosts`.
  - `Tls.accept(~socket, ~context)`, padanan `new tls.TLSSocket(socket,
    {isServer: true})`, dan `Tls.Socket.getProtocol` serta `getCipher`
    dengan nama OpenSSL. Pilihan cipher dan versi protokol tidak berubah.
  - `Crypto.Rsa.legacyPublicKey`, dari 1024 bit, hanya untuk memeriksa. DKIM
    (RFC 6376) masih memakainya. `publicKey` tetap menolaknya.
- **Runtime:**
  - `Http.fetch` menyimpan paling banyak 256 koneksi menganggur per host,
    sebelumnya 16, seperti `maxFreeSockets` di agent Node.
  - Koneksi HTTP/2 milik `Http.fetch` tidak dipakai lagi setelah 4 detik
    menganggur, seperti HTTP/1.1, atau setelah satu permintaan di atasnya
    tidak dijawab sampai batas waktunya. Sebelumnya dipakai selamanya. Mesin
    yang ditidurkan (Fly) tidak tahu koneksinya sudah ditutup, dan setelah
    bangun semua permintaan ke host itu gagal.
  - Menunggu soket dengan batas waktu yang sudah lewat langsung selesai,
    tanpa timer dan tanpa lewat reactor. Dipakai untuk membaca yang sudah
    tiba tanpa menunggu.
- **Yang perlu diingat:** kalau `ring` diganti `aws-lc-rs`, dukungan RSA 1024
  bit perlu dicek; `rsa_verifies_a_key_of_1024_bits` menjaganya.
- **Status:** dibuat; digabung ke `main` lokal 2026-12-31, belum di-push.

## [2026-12-31] D471. Dua tipe Rust bernama sama, dan aturan yang jadi diperiksa
- **Konteks:** temuan putaran kedelapan belas (type system dan pembuat kode)
  yang aturannya belum tertulis, atau tertulis tetapi tidak diperiksa.
  1. Macro Rust, atau satu file yang menjadi dua modul, membuat dua tipe
     `#[opaque]` dengan nama dan teks yang sama tetapi arti berbeda. Hex
     menganggapnya satu tipe, jadi Rust membaca angka sebagai teks.
  2. `Sqlite.schema(_, [users, 1.5])`: tabelnya tidak diperiksa karena
     namanya dikosongkan.
  3. `pub let (a, b) = ...` mengeluarkan tipe privat tanpa error, padahal
     `pub let a = ...` ditolak.
- **Yang dibuat:**
  1. Satu crate punya satu tipe untuk tiap nama; yang kedua adalah error saat
     crate dibangun. `#[record]` dan `#[opaque]` dengan teks sama juga
     dibedakan.
  2. Nama dan tabel sebuah skema wajib ditulis, seperti yang sudah dikatakan
     dokumentasinya; `_` dan `...` di sana adalah error.
  3. Setiap nama di pola `pub let` diperiksa seperti nama biasa. Program yang
     dulu diterima bisa ditolak; perbaikannya menandai tipenya `pub`.
- **Status:** dibuat, menunggu tinjauan Damaera; belum di `main`.

## [2026-12-31] D472. Atribut tidak bertanya tentang tipenya, dan crate Rust bernama sama di dalam dependency
- **Konteks:** temuan putaran kesembilan belas (type system dan pembuat
  kode) yang aturannya belum tertulis, atau tertulis tetapi tidak diperiksa.
  1. Fungsi sebuah atribut (`@attribute(Field)`) memakai `Fields.list`,
     `Fields.build` atau `self`. Atribut dibuat sekali untuk semua tipe, jadi
     tidak ada tipe yang bisa dijawab: program crash.
  2. `where 'a: Eq` di argumen atribut, dengan `'a` milik tipenya, tidak
     ditagih ke siapa pun: tipe `@noEq` dibandingkan juga.
  3. Atribut yang dihitung (misalnya `Shared.make([])`) dan generik di
     `'field` dibuat ulang tiap kali dibaca, jadi isinya hilang.
  4. `let mk = Sqlite.schema` melewati aturan "skema ditulis langsung", lalu
     `hex db` tidak melihat tabelnya.
  5. `pub trait` boleh menyebut tipe privat, padahal `pub let` ditolak.
  6. Crate Rust yang menjadi dependency boleh bernama sama dengan crate
     native program ini. Fungsi atau tipenya bisa terambil sebagai milik
     crate yang dibaca Hex: angka dibaca sebagai teks, lalu crash.
  7. Linker memakai nama pertama yang ditemukannya. Dua crate native dengan
     allocator berbeda memakai allocator crate pertama untuk sebagian
     memori crate kedua (crash di `--release`), dan dua fungsi C bernama
     sama menjadi satu.
  8. Atribut pendek (`@maxLength`) di field yang disalin type spread dicari
     ulang di derive tipe penyalinnya: hilang tanpa pesan, atau menjadi
     milik derive lain. `Validate.check` lalu menerima nilai yang salah.
  9. Atribut di tempat yang hanya dipunyai blok bentuk lain (record atau
     variant) dibuang tanpa pesan: `@hide` di field sebuah constructor
     tidak menyembunyikan apa pun.
- **Yang dibuat:**
  1. `self` dan intrinsic `Fields`/`Constructors` di dalam atribut adalah
     error, dengan saran memindahkannya ke operasi derive.
  2. `where` seperti itu adalah error di tempatnya.
  3. Atribut yang dihitung punya satu tipe; yang generik di `'field` ditolak
     dengan saran menjadikannya fungsi. `'field` di badan atribut untuk
     `Constructor` juga ditolak kalau tidak terlihat di tipenya.
  4. `Postgres.schema` dan `Sqlite.schema` hanya bisa dipanggil langsung.
  5. Operasi `pub trait` diperiksa seperti `pub let`. Program yang dulu
     diterima bisa ditolak; perbaikannya menandai tipenya `pub`.
  6. Hanya crate yang dibaca `hex build` yang mendapat simbol C dan nama tipe
     yang dikenal Hex. `cargo build` biasa tidak membuat simbol
     `hex_export_...` lagi.
  7. `hex build` memberi setiap nama di dalam library sebuah crate native
     akhiran milik crate itu, kecuali fungsi yang dipanggil Hex. Jadi tiap
     crate, dan runtime, memakai allocator, pustaka standar Rust dan kode C
     miliknya sendiri. Dua pengecualian: `malloc` yang didefinisikan sebuah
     crate tetap berlaku untuk seluruh program, dan di macOS hanya ada satu
     mimalloc 3 (milik runtime), karena ia memakai slot thread yang tetap.
     Ini menggantikan simbol lemah dari D379 dan pemisahan `std` untuk
     Windows dari D398.
  8. Atribut pendek tetap milik derive tempat ia ditulis, seperti sudah
     berlaku untuk derive bawaan.
  9. Atribut di tempat seperti itu adalah error, juga lewat type spread;
     begitu juga dua atribut bernama sama di satu blok.
- **Status:** dibuat, menunggu tinjauan Damaera; belum di `main`.

## [2026-12-31] D473. Yang hanya ada satu di sebuah program, walau tiap crate Rust punya salinannya sendiri
- **Konteks:** temuan putaran kedua puluh. Sejak D472 tiap crate native
  memakai pustaka standar Rust dan kode C miliknya sendiri. Beberapa hal
  ternyata milik proses, bukan milik crate:
  1. SQLite di sebuah crate dan SQLite milik runtime membuka file yang sama:
     kuncinya milik proses, jadi yang satu melepas kunci yang lain. Baris
     hilang dan transaksi setengah jadi.
  2. `std::env::set_var` di satu crate membebaskan teks yang sedang dibaca
     crate lain: kunci pustaka standar Rust ada satu per salinan.
  3. Yang ditulis crate ke standard output tanpa akhir baris tidak keluar
     saat program selesai.
  4. Penaut mengumpulkan section bernama sama dari semua crate menjadi satu
     tabel (`section$start$...`, `__start_...`, crate `linkme`), jadi isi
     satu crate dibaca sebagai tipe crate lain.
  5. Di Linux, dua crate dengan C++ dan satu template yang sama: penaut
     membuang grup milik crate kedua.
  6. Data C yang dideklarasikan di satu file dan diisi di file lain
     (`-fcommon`) menjadi nol.
- **Yang dibuat:**
  1. Satu SQLite per program, milik runtime. Crate yang meminta fungsi yang
     tidak ada di sana (misalnya SQLCipher atau libSQL) tetap memakai
     miliknya, dan spec melarang membuka satu file dengan keduanya. SQLite
     milik runtime sekarang dibuat dengan `unlock_notify`, karena sqlx
     memintanya.
  2. `setenv`, `unsetenv` dan `putenv` di crate native diganti fungsi
     runtime yang tidak pernah membebaskan yang mungkin sedang dibaca. Akibat
     sampingnya: tiap teks `NAMA=nilai` yang baru tetap di memori.
  3. Sisa standard output sebuah crate ditulis saat program selesai, juga
     milik Hex kalau crate memanggil `exit`. Standard input tetap punya
     buffer per crate, jadi hanya boleh dibaca oleh salah satu.
  4. Nama section seperti itu, dan nama grup C++, ikut diberi akhiran milik
     crate.
  5. Objek dengan nilai awal diambil dari pustakanya seperti dilakukan
     penaut.
  6. Dua crate yang sama-sama mendefinisikan `malloc`, dan dua crate yang
     membangun file pustaka yang sama, ditolak dengan pesan yang menyebut
     keduanya.
  7. Pustaka `prebuilt/` hanya dipakai kalau semua file crate masih sama
     persis: juga kode C, `build.rs` dan `Cargo.lock`. Dulu yang dibandingkan
     hanya `Cargo.toml` dan file `.rs`, tanpa spasi dan baris barunya.
- **Alternatif:** memaketkan tiap crate sebagai pustaka dinamis. Ditolak:
  program Hex adalah satu file.
- **Belum dikerjakan:** dua crate dengan kelas Objective-C bernama sama
  berjalan benar, tetapi macOS mencetak peringatan.
- **Status:** dibuat, menunggu tinjauan Damaera; belum di `main`.

## [2026-12-31] D474. Yang dibawa `open` dan `include` bersama, dan dua paket bernama sama di satu database
- **Konteks:** temuan putaran kedua puluh satu di pemeriksa tipe. Tidak ada
  yang menyangkut memori atau tipe nilai; semuanya sudah ada sejak lama.
- **Yang dibuat:**
  1. Yang dibawa `include` adalah anggota modulnya, juga kalau `open`
     membawa hal yang sama. Dulu `include A` di samping `open A` membuat
     `B.limit` tidak ada, dan program yang membuka `B` diam-diam membaca
     `limit` lain.
  2. `type` dan `trait` boleh bernama sama dengan yang dibawa `open`, seperti
     nilai dan konstruktor: di bawah definisi itu, yang berlaku milik modul
     sendiri. Yang dibawa `include` tetap tidak boleh didefinisikan lagi.
  3. Folder paket dari git dibaca tanpa symbolic link, seperti folder
     dependency `path`. Dulu satu paket yang disebut lewat git dan lewat
     `path` masuk dua kali kalau cache-nya ada di balik symbolic link.
  4. Dua paket bernama sama, masing-masing dengan skema dan migrasi bernama
     sama, punya satu catatan di `hex_migrations`. `Query.migrate` untuk yang
     kedua menjawab `Ok()` tanpa menjalankan apa pun. `hex build` sekarang
     memberi peringatan yang menyebut kedua folder.
  5. Dokumentasi menyebut bahwa nilai di lambda query yang tidak dipakai
     SQL-nya tidak dihitung.
- **Alternatif untuk nomor 4:** menolak programnya. Tidak dipilih: kalau
  keduanya memakai database sendiri-sendiri, programnya benar, dan paket
  orang lain tidak bisa diganti namanya. Mengganti kuncinya juga tidak: kunci
  `<paket>/<nama>` sudah tercatat di database yang ada.
- **Status:** dibuat, menunggu tinjauan Damaera; belum di `main`.

## [2026-12-31] D475. Crate native: yang tetap terpisah di satu SQLite, dan tabel milik penaut
- **Konteks:** temuan putaran kedua puluh satu, semuanya di jembatan ke crate
  Rust. Dua di antaranya akibat D473.
- **Yang dibuat:**
  1. Sejak SQLite di sebuah program hanya satu, dua crate yang menamai
     database di memori dengan cara yang sama (sqlx memakai
     `file:sqlx-in-memory-0`) mendapat database yang sama. Tiap crate
     sekarang membuka database lewat salinan sistem file SQLite dengan nama
     sendiri. Kunci file tetap sama untuk semuanya. Paling banyak 16 crate
     yang memakai SQLite di satu program.
  2. Runtime mengatur kunci di dalam SQLite sebelum pemakaian pertama, dan
     itu tidak aman kalau sebuah crate sedang memulai SQLite. Fungsi pertama
     crate seperti itu sekarang menunggu pengaturan itu.
  3. Akhir keluaran ditunggu selama yang membacanya masih membaca. Dulu
     paling lama satu detik.
  4. Nama section milik compiler dibandingkan utuh (`__constructors` bukan
     `__const`), dan segmen sendiri di macOS ikut terpisah.
  5. Kode Rust yang menambah isi tabel penaut atau fungsi yang jalan saat
     program mulai selalu ikut ditautkan, seperti yang dilakukan rustc.
  6. Untuk Windows, dari pustaka crate hanya bagian yang mewakili fungsi DLL
     yang ditautkan lagi sesudah runtime. Dulu seluruhnya, dengan nama
     lamanya, jadi `usleep` milik satu crate dipakai crate lain.
- **Yang ditolak dengan pesan:** dua crate yang sama-sama mendefinisikan
  `operator new` atau fungsi alokasi lain, dan dua crate dengan section
  bernama sama kalau salah satunya mencari section lewat nama saat jalan.
- **Batas yang tersisa:** pustaka lain yang menjaga file dengan daftar di
  dalam prosesnya sendiri, seperti RocksDB, punya satu daftar per crate. Dua
  crate tidak boleh membuka folder yang sama dengannya; spec menyebutnya.
- **Status:** dibuat, menunggu tinjauan Damaera; belum di `main`.

## [2026-12-31] D476. Parameter path yang tidak punya alamat, dan `@Json.default` di field opsional
- **Konteks:** dua hal di library yang ditemukan penyerang pemeriksa tipe.
  1. Parameter path `".."`, `"."` atau `""`: `fetch` dan browser membaca
     `/users/..` sebagai `/`, juga kalau ditulis `%2E%2E`. Jadi
     `api.dropUser({name: ".."})` mengirim `DELETE /`, route lain.
  2. `@Json.default(x)` di field opsional (`port?: int`) lolos kompilasi dan
     tidak berbuat apa pun. Spec menyebutnya hanya untuk field yang wajib.
- **Yang dibuat untuk nomor 1:** klien kontrak (`Http.client`) memberi
  `Transport(InvalidUrl(...))` tanpa mengirim apa pun, dan klien TypeScript
  dari `hex api ts` memberi `kind: "transport"`. `Http.href` tetap memberi
  string apa adanya, karena tidak bisa gagal; dokumentasinya menyebutnya.
- **Pertanyaan (nomor 2):** apa yang dilakukan `@Json.default` di field
  opsional?
  - **A (usulan):** error saat kompilasi, seperti atribut lain yang tidak ada
    di tempatnya: "a field that may be left out has no default".
  - **B:** field yang tidak ada di JSON menjadi `Some(x)`.
  - **C:** dibiarkan.
- **Status:** nomor 1 dibuat, menunggu tinjauan Damaera; belum di `main`.
  Nomor 2 diputuskan Damaera (A, 2026-12-31) dan dibuat, dengan aturan yang
  sama untuk atribut derive buatan pengguna: atribut field yang bloknya hanya
  baca untuk field wajib adalah error di field opsional.

## [2026-12-31] D477. Runtime: yang hilang, tertahan atau berhenti karena keadaan di luar program
- **Konteks:** temuan putaran kedua puluh dua di runtime, semuanya sudah ada
  sejak lama.
- **Yang dibuat:**
  1. Body multipart yang tidak datang utuh bukan lagi body kosong.
     `Http.Request.bytes`, `text` dan `json` panic kalau client pergi, terlalu
     lama, atau jawabannya sudah dikirim. Kalau satu pembaca dibatalkan
     (`Task.timeout`), pembaca lain tetap mendapat body utuh.
  2. File sementara dari form yang dibaca setelah jawaban dikirim dihapus.
  3. Task yang bekerja terus tidak lagi menahan task lain. Gilirannya
     berakhir setelah kira-kira 10 ms, dan sesudah itu ia mengantre di antrean
     bersama. Dulu, dengan task sibuk sebanyak worker, sebuah server tidak
     menjawab siapa pun.
  4. Di macOS program lain yang dijalankan tidak lagi mewarisi socket.
  5. Batas ukuran file (`ulimit -f`), named pipe yang pembacanya sudah pergi,
     dan descriptor yang habis sebelum `Task.sleep` pertama tidak lagi
     mengakhiri program.
  6. Program yang dimulai tanpa stdin, stdout atau stderr mendapat
     `/dev/null`. Dulu isi `Console.log` masuk ke file pertama yang dibuka.
  7. Argumen `main` yang bukan UTF-8 dibaca dengan U+FFFD, seperti `Env.get`.
  8. HTTP/2: `h2` mengakhiri koneksi beserta semua stream-nya setelah 1.024
     frame untuk stream yang sudah selesai, atau 128 frame kecil yang belum
     dibaca. Batasnya sekarang 20.000 untuk keduanya, dan stream yang
     dibatalkan diingat 30 detik. Batas itu ada supaya satu client tidak
     menghabiskan memori: paling banyak kira-kira 5 MB per koneksi.
     `content-length` di atas batas dijawab 413 saat itu juga.
  9. Sertifikat dan zona waktu yang gagal dibaca karena descriptor habis
     dibaca lagi lain kali. `Process.run` di Linux benar juga kalau program
     dimulai dengan `SIGCHLD` diabaikan.
- **Batas yang tersisa:** port server yang baru berhenti kadang masih terpakai
  sesaat di macOS kalau pada saat yang sama program lain dijalankan (0,4%,
  dulu 17%).
- **Status:** dibuat, menunggu tinjauan Damaera; belum di `main`.

## [2026-12-31] D478. Crate native: struct tanpa nama field, dan `exit` saat Hex mencetak
- **Konteks:** temuan putaran kedua puluh dua di jembatan ke crate Rust.
- **Yang dibuat:**
  1. `#[opaque]` pada struct tanpa nama field (`struct Texts(Vec<String>)`)
     yang tidak dibaca `hex build` sekarang ditolak, seperti struct lain
     (D469). Dulu Hex bisa memakainya sebagai tipe lain yang bernama sama,
     atau sebagai `bytes`.
  2. `exit` yang dipanggil sebuah crate saat Hex masih mencetak selalu
     mengakhiri program. Task yang mencetak berhenti, dan sisa keluaran
     ditunggu selama masih ada yang membacanya; kalau dua detik tidak ada yang
     membaca, program berakhir tanpa sisanya. Ini mengubah D475 nomor 3, yang
     menunggu tanpa batas.
  3. `&Permutation` dan nama lain yang berisi `mut` diterima, fungsi ekspor
     berawalan huruf besar ditolak dengan pesan, dan paket yang juga menjadi
     crate-nya sendiri tetap bisa memakai pustaka siap pakainya.
- **Yang tidak diubah:** objek C yang hanya berisi fungsi awal
  (`+whole-archive`) tidak ikut ditautkan, dan `Http.serve` mengganti penangan
  `SIGTERM` milik crate.
- **Status:** dibuat, menunggu tinjauan Damaera; belum di `main`.

## [2026-12-31] D479. Runtime dan database: yang tertahan, terulang atau hilang diam-diam
- **Konteks:** temuan putaran kedua puluh tiga di runtime dan di bagian
  database dari stdlib. Semuanya sudah ada sejak lama.
- **Runtime:**
  1. Giliran sebuah task benar-benar berakhir setelah kira-kira 10 ms, juga
     kalau putaran perulangannya tiba-tiba menjadi lambat, dan juga untuk
     `for` yang memanggil fungsi runtime. Dulu bisa ratusan milidetik.
  2. Task yang dibangunkan tidak menunggu ribuan task baru selesai (dulu
     sampai 13 detik), dan task baru tidak menunggu dua task yang saling
     membangunkan. Worker membagi waktunya bergantian antara antreannya
     sendiri dan antrean bersama, 10 ms masing-masing.
  3. Koneksi yang sudah diputus client sebelum diterima tidak lagi menahan
     server satu detik per koneksi (macOS). `Net.serve` yang kehabisan
     descriptor menunggu, bukan berputar terus.
  4. `formData` setelah `bytes` yang menolak body terlalu besar membaca
     form dari awal.
  5. `Fs.copy` ke named pipe yang pembacanya sudah pergi menjadi `Error`
     (dulu program mati oleh SIGPIPE), dan menyalin named pipe atau socket,
     juga yang ada di dalam folder, menjadi `Error` (dulu menunggu
     selamanya).
  6. Waktu membaca form urlencoded dan memeriksa daftar dengan `Validate`
     sebanding dengan panjangnya (dulu kuadratnya: 200 KB makan 44 detik,
     sekarang 0,04). `@pattern` mengompilasi regex-nya sekali.
  7. Markdown yang bersarang lebih dari 100 tingkat diratakan. Dulu
     `Markdown.toHtml` panic pada beberapa ribu `>`.
- **Database:**
  8. File database SQLite yang sedang dibuka program boleh dibaca dengan `Fs`.
     Dulu kunci program di file itu lepas, dan tulisan program lain hilang.
     Descriptor-nya sekarang dibiarkan terbuka dan dipakai lagi.
  9. `rollback; begin`, `commit; begin` dan `commit and chain` di dalam
     `Sql.transaction` adalah `Error`, seperti `rollback` (D430). Dulu
     setengah transaksinya hilang tetapi dilaporkan berhasil.
  10. `hex db push` membandingkan keadaan database lagi di dalam
      transaksinya, dan tidak mengubah apa pun kalau push atau migrasi lain
      lewat sementara ia menunggu jawaban.
  11. `hex db generate` menulis kedua file dengan nama sementara dulu, jadi
      yang terhenti di tengah tidak meninggalkan migrasi tanpa snapshot.
  12. `hex db migrate` yang koneksinya putus saat `commit` mengatakan tidak
      tahu apakah migrasinya tersimpan, bukan "nothing of it was kept".
  13. Migrasi SQLite yang membangun ulang sebuah tabel menulis komentar di
      atasnya: trigger, index dan kolom yang hanya ada di file migrasi tidak
      ikut, dan harus ditulis lagi di sana. Alternatif yang tidak diambil:
      menolak migrasi kalau tabelnya punya kolom yang tidak dikenal.
  14. Dua field `@deriving(Sql)` dengan kolom yang sama adalah error, seperti
      dua key JSON yang sama. Nama `@column` tidak boleh berisi karakter
      kontrol.
- **Aturan untuk driver yang ditulis pengguna:** `finish` sebuah transaksi
  juga dipanggil saat task-nya dibatalkan, dan tidak boleh menunggu di sana.
  Driver menutup koneksinya, atau mengembalikannya sebagai rusak
  (`~broken=true`). Tertulis di dokumentasi `Sql.t`.
- **Batas yang tersisa:** `Sql.execute` tidak bisa menjalankan `vacuum`
  (menunggu keputusan).
- **Status:** dibuat, menunggu tinjauan Damaera; belum di `main`.

## [2026-12-31] D480. Runtime dan database, putaran 24: giliran yang adil, dan tidak ada data yang hilang diam-diam
- **Konteks:** temuan putaran kedua puluh empat di runtime dan di bagian
  database dari stdlib. Hampir semuanya sudah ada sejak lama.
- **Runtime:**
  1. Worker punya tiga jalur: task yang dibangunkan, task baru, dan task yang
     sudah menghitung 10 ms sejak terakhir menunggu. Waktu yang dipakai tiap
     jalur dihitung, dan jalur yang paling sedikit mendapat waktu maju dulu.
     Jadi task yang dibangunkan hanya menunggu satu giliran, juga dengan satu
     worker dan ratusan task yang menghitung (dulu sampai 5,6 detik, sekarang
     sekitar 30 ms). Ini mengganti pembagian bergantian di D479 nomor 2.
  2. Thread pemantau, yang tadinya hanya mengawasi panggilan yang lama, kini
     juga memotong giliran yang lebih dari 10 ms. Dulu sebuah task bisa
     menahan worker 4.000 putaran yang lambat, dan `Task.timeout(~ms=50)`
     baru berakhir setelah 5 detik atau tidak pernah. Pemantau mulai saat
     task pertama dibuat, dan beristirahat (sekali per detik) saat tidak ada
     yang berjalan.
  3. Di build `--release`, `for` yang memanggil fungsi runtime melihat
     anggarannya di setiap putaran (satu baca dan satu lompatan). Dulu hanya
     setiap 64 putaran.
  4. Klien HTTP/2 mengirim badan request sebanyak ruang yang diberikan
     server, dan membatalkan sisanya kalau jawabannya sudah lengkap. Dulu
     100 unggahan yang dijawab lebih awal membuat semua request berikutnya
     ke host itu habis waktu. Sebabnya juga ada di pustaka `h2`: pembatalan
     yang datang saat satu potongan sedang ditulis tidak mengembalikan
     tempatnya.
  5. Request pertama di koneksi HTTP/2 baru yang ditolak server karena
     terlalu banyak sekaligus dikirim sekali lagi.
  6. Markdown: daftar dan isinya disimpan atau diratakan bersama. Perataan di
     D479 nomor 7 menghilangkan teks daftar yang tepat menjadi tingkat
     keseratus.
  7. `Fs.copy` sebuah folder ke dalam dirinya sendiri lewat jalur kedua macOS
     (`/System/Volumes/Data/...`) adalah `Error`.
- **Database:**
  8. SQLite: `?` dan `:name` di satu statement masing-masing mendapat nilainya
     sendiri. Dulu SQLite menghitung keduanya bersama, sehingga `update ...
     where id = ?` diam-diam tidak mengubah apa pun. Nilai yang kurang atau
     lebih adalah `Error`.
  9. Postgres: `commit and chain` dan `rollback and chain` ditemukan juga di
     belakang teks yang memuat tanda kutip atau komentar.
  10. Postgres: statement yang disimpan per koneksi berumur paling lama satu
      menit, dibuang kalau gagal karena tabelnya berubah, dan hanya `select`,
      `insert`, `update`, `delete`, `merge`, `values`, `with` dan `table` yang
      disimpan. Dulu jawabannya bisa memakai nama atau tipe kolom yang lama.
  11. Postgres: `update` dan `delete` sesudah `take` atau `skip` mengunci baris
      yang dipilihnya (`for update`), jadi dua yang berjalan bersamaan tidak
      mengambil baris yang sama. Ini mengubah D184 nomor 5.
  12. `Sql.Pool.guard(p, c, f)` baru: driver memakainya untuk `begin` dan
      `commit`, supaya koneksi kembali ke pool kalau task-nya dibatalkan di
      sana. Dulu tempatnya di pool hilang selamanya. Ini satu fungsi tambahan
      di stdlib yang sudah dibekukan (D389); driver buatan pengguna tidak
      punya cara lain untuk itu.
  13. Migrasi yang memuat `commit` atau `rollback` sendiri dilaporkan apa
      adanya: sebagian mungkin tersimpan. Dulu pesannya "nothing of it was
      kept". Berlaku di `hex db migrate` dan `Query.migrate`.
  14. `hex db migrate` memeriksa riwayat dan catatan `hex db push` lagi di
      dalam transaksinya, seperti `hex db push` di D479 nomor 10.
  15. Dua `hex db generate` bersamaan di satu paket berjalan bergantian. Dulu
      keduanya bisa menulis migrasi bernomor sama.
- **`Crypto`:** byte acak diambil langsung dari sistem lewat crate kecil
  `getrandom`. Sejak `aws-lc` (D465), yang pertama di setiap proses makan
  22 ms, karena pustaka itu mengumpulkan keacakannya sendiri dulu. TLS tetap
  memakai milik `aws-lc`.
- **Batas yang diketahui:**
  - Statement yang disimpan sebelum sebuah kolom diperlebar masih memakai tipe
    lama sampai satu menit.
  - Koneksi menganggur yang diputus server menggagalkan satu statement.
  - Password Postgres di luar ASCII tidak dinormalkan (SASLprep).
- **Status:** dibuat, menunggu tinjauan Damaera; belum di `main`.

## D481. Putaran serangan 25: runtime dan database

- **Pertanyaan:** apa yang harus terjadi pada celah yang ditemukan putaran 25
  di penjadwal task, HTTP/2, `Fs.copy`, dan database? Semuanya celah lama
  kecuali satu (nomor 6).
- **Runtime:**
  1. Task di antrean worker yang sedang dalam panggilan lama pindah ke antrean
     bersama begitu pemantau melihatnya, juga kalau tidak ada worker cadangan
     yang bebas. Dulu task itu menunggu panggilannya selesai selama ada cukup
     banyak task lain yang menghitung. Hal yang sama berlaku untuk satu
     langkah yang lama tanpa jeda (mengurutkan array besar), dan untuk task
     yang menunggu giliran panggilan file lalu dibangunkan bersama.
  2. `Fs.copy` sebuah folder ke dalam dirinya lewat `..` di belakang folder
     yang belum ada (`src/baru/../y`) adalah `Error`. Dulu ia menyalin sampai
     jalurnya terlalu panjang.
  3. Unggahan lewat HTTP/2 tidak dibatasi 300 detik lagi secara keseluruhan:
     batas untuk kepala jawaban dihitung sesudah badan request terkirim, dan
     selama badan dikirim yang berlaku adalah batas jeda, seperti HTTP/1.1.
  4. Akhir badan request baru diberikan ke `h2` sesudah semuanya keluar.
     Ini menutup sisa D480 nomor 4: server yang menarik kembali ruangnya lalu
     menjawab lebih awal membuat satu tempat stream hilang.
     Harganya sekitar 3 sampai 7 % untuk `POST` kecil di satu mesin.
  5. Koneksi TCP yang tersambung ke dirinya sendiri dibuang dan dicoba lagi,
     seperti di Go. Itu bisa terjadi di port yang tidak didengarkan siapa pun,
     dan `Postgres.connect` lalu menunggu tanpa akhir.
- **Database:**
  6. Postgres: `update` dan `delete` sesudah `sortBy` dan `take` mengurutkan
     juga menurut kunci tabelnya. Tanpa itu `for update` dari D480 nomor 11
     mengunci baris yang seri dalam urutan yang berbeda, dan dua antrean yang
     berprioritas sama saling menunggu (deadlock 1 sampai 12 detik).
  7. Postgres: teks yang melakukan `commit` sendiri lalu terkena konflik
     dilaporkan sebagai transaksi yang berakhir di tengah, dan `~retries`
     tidak mengulangnya. Dulu barisnya tertulis empat kali.
  8. Postgres: nama statement yang disimpan berbeda untuk setiap koneksi. Di
     belakang pooler per transaksi, sebuah `select` dulu bisa menjalankan
     `delete` milik klien lain.
  9. Postgres: statement yang disimpan disiapkan lagi juga sesudah sebuah enum
     dihapus dan dibuat lagi (`XX000`).
  10. SQLite: `?1` sesudah `:name` selalu `Error`. Dulu, kalau nilainya tidak
      diberikan, ia diam-diam memakai nilai dari nama itu.
  11. `hex db migrate` memeriksa lagi di dalam transaksinya apakah database
      sudah menjalankan migrasi yang tidak ada di folder ini. Dua cabang yang
      bermigrasi bersamaan dulu bisa menghilangkan kolom di SQLite.
  12. Pesan migrasi dan `hex db push` yang koneksinya putus di tengah
      mengatakan apa yang mungkin tersimpan, dan `Query.migrate` menyebut nama
      migrasi yang barisnya gagal dicatat.
- **Batas yang diketahui (ditulis di spec):**
  - Selama tidak ada yang membaca keluaran program, task yang mencetak
    menahan worker-nya. Kalau sebanyak jumlah worker, seluruh program diam,
    seperti Node.
  - `delete` sesudah `take` di Postgres membutuhkan hak `update`, dan view
    yang barisnya tidak bisa dikunci ditolak.
  - Statement lewat `db` di dalam `Sql.transaction` bisa menghabiskan pool dan
    menunggu tanpa akhir; pakai `tx`.
  - `savepoint a; rollback to a; begin` ditolak seolah transaksinya berakhir.
- **Status:** dibuat, menunggu tinjauan Damaera; belum di `main`.

## D482. Putaran serangan 26: runtime dan database

- **Pertanyaan:** apa yang harus terjadi pada celah yang ditemukan putaran 26
  dan CI-nya? Nomor 1 baru dari perbaikan D481; yang lain sudah lama ada.
- **Runtime:**
  1. Task baru milik worker yang sibuk pindah ke antrean bersamanya sendiri,
     bukan ke antrean task yang dibangunkan. Perbaikan D481 nomor 1
     mencampurnya, sehingga tidur 1 ms bisa menjadi 1 sampai 16 detik di
     samping banyak hash kata sandi, atau di mesin yang lambat. Sekarang
     paling lama satu langkah task yang sedang jalan.
  2. Di HTTP/2, sebuah tulisan atau bacaan hanya boleh menunggu giliran satu
     kali. Dulu bacaan yang tidak menemukan apa pun bisa menghabiskan jatah
     setiap giliran, dan tulisan sesudahnya ditunda terus. Di runtime biasa
     jatahnya cukup, jadi ini belum pernah terjadi di program.
  3. `Fs.copy` sebuah folder lewat symlink ke folder di dalamnya yang belum
     ada (`out/` ke `src/baru`) adalah `Error`. Di macOS ia dulu menyalin ke
     dirinya sampai jalurnya terlalu panjang.
- **Database:**
  4. Postgres: `update` dan `delete` sesudah `take` tanpa `sortBy` juga
     mengunci baris menurut kunci tabel. Pembacaan tabel tidak punya urutan
     tetap, dan dua tulisan seperti itu saling menunggu.
  5. Postgres: `update` sesudah `take` memakai kunci yang sama dengan
     `update` biasa (`for no key update`), kecuali kalau ia mengubah kolom
     kunci. `for update` dari D480 bentrok dengan `insert` di tabel yang
     merujuk ke baris itu.
  6. Postgres: `insert`, `update`, `delete` atau `merge` di luar transaksi
     yang dihentikan karena konflik (`40P01`, `40001`) dijalankan lagi oleh
     driver, paling banyak lima kali. Tidak ada yang tersimpan dari yang
     gagal. Di dalam transaksi, itu tetap urusan `~retries`.
  7. Postgres: `sslrootcert` di URL tanpa `sslmode` memakai TLS dengan
     sertifikat yang diperiksa, seperti `pg-connection-string`. Dulu
     koneksinya tanpa TLS dan tidak mengatakan apa pun.
  8. Nama file migrasi yang berisi tab, baris baru, atau karakter kontrol lain
     ditolak. Komentar untuk tabel yang dibangun ulang di SQLite menyebut
     view juga.
- **Pengujian:** feature `restless` di `hex-runtime` membuat task berganti di
  setiap awal fungsi dan putaran loop. Workflow `fuzz.yml` menjalankan program
  acak dengannya juga; nomor 2 ditemukan olehnya.
- **Batas yang diketahui:**
  - Tulisan yang diurutkan menurut kolom yang terus diubah pihak lain masih
    bisa saling menunggu. Postgres menghentikan salah satunya sesudah satu
    detik, lalu driver mengulangnya. Ditulis di spec.
  - Dengan satu worker, `Shared` yang ditunggu ribuan task berpindah sekitar
    1.700 kali per detik kalau ada banyak pekerjaan lain.
  - `Query.migrate` untuk 1.200 file sekaligus di database SQLite baru butuh
    sekitar 4 detik, dan query dengan 400 langkah `Query.filter` ditolak
    SQLite.
- **Status:** dibuat, menunggu tinjauan Damaera; belum di `main`.

## D483. Putaran serangan 27: runtime dan database

- **Pertanyaan:** apa yang harus terjadi pada celah yang ditemukan putaran 27
  sebelum dihentikan di tengah jalan? Nomor 1 sampai 4 berasal dari perbaikan
  putaran sebelumnya; nomor 5 sudah lama ada.
- **Runtime:**
  1. Task yang dibangunkan dan task baru sekarang punya antrean sendiri di
     tiap worker, dan worker mengambil satu task bergantian dari antreannya
     sendiri dan dari antrean bersama. Dulu sekelompok task yang langkahnya
     panjang bisa menahan yang lain sampai 17 detik. Sekarang paling lama satu
     giliran semua task yang siap.
  2. Task yang sudah dibangunkan lalu kehabisan jatah giliran tetap di
     antrean yang dibangunkan. Dulu ia pindah ke belakang semua task baru, dan
     menunggu 6 detik di samping banyak hash kata sandi; sekarang 0,08 detik.
- **Database (Postgres):**
  3. `update` dan `delete` sesudah `take` tanpa `sortBy` tidak lagi diurutkan
     menurut kunci kalau filternya menyebut kolom yang punya index. Urutan
     dari D482 membuat Postgres membaca seluruh tabel menurut kunci: di
     tabel berisi banyak job yang sudah selesai, hanya 297 pengecekan antrean
     yang jalan dalam 4 detik, sekarang 163.266.
  4. **Dicabut oleh D484, belum pernah dirilis.** `update` dengan filter saja,
     yang bisa mengubah lebih dari satu baris, mengunci barisnya menurut kunci
     tabel, supaya dua `update` besar yang jalan bersamaan bergantian.
  5. Pernyataan yang dihentikan (`Task.timeout`, atau task-nya dibatalkan)
     dibatalkan juga di server, lewat permintaan batal milik Postgres, sebelum
     tempatnya di pool dibuka lagi. Dulu server tetap menjalankannya: ia
     menulis sesudah program mengira batal, dan jumlah koneksinya melewati
     `max`. Permintaan itu dikirim task yang tidak ikut dibatalkan
     (`Task.apart`, hanya untuk stdlib), paling lama 5 detik.
- **Ditemukan di samping itu:** `scripts/postgres.sh` menyebut testnya satu per
  satu, sehingga test Postgres dari D480 sampai D482 belum pernah jalan di CI.
  Sekarang ikut.
- **Batas yang diketahui:**
  - Tulisan dengan `take` yang barisnya ditemukan lewat index, sementara yang
    lain mengubah kolom index itu, sesekali bisa saling menunggu satu detik
    lalu diulang.
  - Kalau server tidak bisa dihubungi, tempat koneksi yang dihentikan baru
    bebas sesudah 5 detik.
- **Status:** dibuat, menunggu tinjauan Damaera; belum di `main`.

## D484. Putaran serangan 28: runtime dan database

- **Pertanyaan:** apa yang harus terjadi pada celah yang ditemukan putaran 28?
  Empat dari enam celah database berasal dari D483 nomor 3 dan 4.
- **Runtime:**
  1. Panjang giliran sebuah task mengikuti langkah task lain di worker yang
     sama: setengah dari lamanya mereka jalan sekali jalan, paling lama 10 ms.
     Dulu satu giliran komputasi hanya sekitar 0,07 ms, lalu menunggu satu
     langkah penuh semua task lain. Loop 4 ms di samping sepuluh task yang
     menghitung hash kata sandi selesai dalam 19,5 detik, sekarang 4 ms; task
     baru 47 detik, sekarang 0,8 detik; halaman web di samping login tidak
     pernah terjawab, sekarang 0,8 detik. Kalau semua task hanya berhitung,
     gilirannya tetap pendek, jadi yang dibangunkan tidak menunggu lebih lama.
  2. `Fs.copy` selalu membuka dan menutup filenya lewat bagian yang tahu file
     mana yang dipakai SQLite. Dulu ia melihat itu sekali, di awal. Penyalinan
     yang mulai sebelum `Sqlite.connect` pertama dan selesai di tengah
     transaksi melepas kunci program, dan tulisan program lain hilang.
  3. Task yang dibangunkan sesudah program menganggur sebentar tidak lagi
     menunggu sampai satu detik di belakang langkah panjang yang
     membangunkannya kalau ada worker lain yang bebas.
- **Database (Postgres):**
  4. `update` dengan filter saja kembali menjadi `update` biasa. Bentuk dari
     D483 melewatkan baris yang kuncinya diganti pada saat itu, tanpa `Error`;
     bertabrakan dengan `delete`, yang tidak memakai urutan itu; dan membaca
     seluruh tabel kalau statistiknya sudah lama.
  5. Urutan menurut kunci pada tulisan sesudah `take` hanya dilepas kalau
     filternya membandingkan kolom pertama sebuah index dengan sebuah nilai
     (`==`, `<`, `<=`, `>`, `>=`, `== None`, atau kolom `bool` itu sendiri).
     Dulu cukup menyebut kolomnya, juga dengan `!=`, yang tidak bisa dilayani
     index.
  6. Tulisan di luar transaksi yang dihentikan karena konflik diulang sampai
     sepuluh kali, dulu lima, masing-masing sesudah jeda acak yang makin
     panjang. Di tiga percobaan dengan enam task yang terus mengubah baris
     yang sama, `Error` turun dari sembilan menjadi nol.
- **Batas yang diambil:** Hex menulis SQL yang diminta program, dan tidak
  mencoba membuat Postgres bebas deadlock. Tulisan banyak baris yang terus
  bertabrakan saling menunggu di Postgres, seperti di semua driver lain:
  Postgres menghentikan salah satunya sesudah satu detik, lalu driver
  mengulangnya. Tidak ada yang hilang. Itu ditulis di spec, dan putaran
  berikutnya tidak menghitungnya sebagai celah.
- **Batas yang diketahui:**
  - Baris yang kuncinya diganti pihak lain saat sebuah tulisan sesudah `take`
    menunggunya dilewati, dan tidak ada di hasilnya.
  - Panggilan file dan SQLite yang menunggu satu dari 16 thread pembantu
    dilayani tanpa urutan.
  - Mencari alamat sebuah nama tidak bisa dipotong batas waktu.
- **Status:** dibuat, menunggu tinjauan Damaera; belum di `main`.

## D485. Putaran serangan 29: runtime dan database

- **Pertanyaan:** apa yang harus terjadi pada celah yang ditemukan putaran 29?
  Semuanya celah lama, kecuali sebagian nomor 3, yang datang dari D484 nomor 5.
- **Runtime:**
  1. Sebuah `Task.scope` tidak menyimpan apa pun dari task `Task.spawn` yang
     sudah selesai. Dulu 16 sampai 32 byte per task tinggal sampai scope-nya
     berakhir: program yang memulai satu task per pesan di satu scope tumbuh
     terus (428 MB sesudah 10 juta task, sekarang 9,5 MB). Hanya task
     `Task.both` dan `Task.map`, yang hasilnya ditanyakan, yang dicatat.
  2. Zona waktu disimpan sekali, apa pun huruf besar kecilnya. Dulu setiap cara
     menulis sebuah nama disimpan selamanya, sekitar 1,6 KB, dan nama itu bisa
     datang dari klien server.
- **Database (Postgres):**
  3. Tulisan sesudah `take` atau `skip` tanpa `sortBy` tidak lagi diberi urutan
     menurut kunci: SQL-nya seperti yang diminta program, sejalan dengan batas
     D484. Dengan statistik yang sudah lama, urutan itu membuat Postgres
     menyusuri seluruh tabel: 600 sampai 770 ms per pengambilan di 1 juta
     baris dan 4,9 detik di 3 juta; sekarang 40 ms, sama dengan SQL buatan
     tangan. Akibatnya, pekerja yang berebut baris yang sama bisa saling
     menunggu satu detik lalu diulang; kalau perlu, program mengurutkan
     menurut kunci.
  4. Dengan `sortBy`, urutan kunci di belakangnya tetap ada: tanpa itu enam
     pekerja yang berebut 300 baris hanya mendapat 40 giliran dalam 5 detik,
     dengan itu 62.000. Arahnya sekarang mengikuti kolom terakhir, jadi index
     yang berakhir dengan kunci melayaninya ke dua arah.
  5. `==` pada kolom opsional ditulis `a = b or (a is null and b is null)` di
     dalam filter, bukan `is not distinct from`, yang tidak dilayani index mana
     pun; dengan nilai yang ditulis langsung cukup `a = b`. Index berisi kolom
     opsional dibuat dengan `nulls first`, urutan `Query.sortBy`. Di 1 juta
     baris `==` turun dari 173 ms menjadi 0,1 ms, dan antrean "yang paling lama
     tidak diperiksa" naik dari 40 menjadi 7.000 pengambilan per detik.
     Migrasi yang membuat sebuah kolom opsional, atau tidak lagi, membuat ulang
     index-nya.
  6. Acuan ke kunci yang sendirinya sebuah acuan ke UUID bertipe `uuid`. Dulu
     `text`, lalu migrasinya ditolak Postgres.
- **Database (SQLite):**
  7. Tanggal tanpa zona di sebuah kolom teks dibaca sebagai UTC, seperti yang
     ditulis `current_timestamp` dan `datetime` SQLite, bukan waktu setempat.
  8. Baris yang lebih dulu dihapus oleh `Cascade` dari `delete` itu sendiri tidak
     ada di hasilnya: begitu SQLite sendiri. Ditulis di spec, tidak diubah.
- **Batas yang diketahui:** index pada kolom opsional yang dibuat versi
  sebelumnya tidak dibuat ulang oleh `hex db generate`; `drop index` lalu
  `create index` dengan `nulls first` di sebuah file migrasi memperbaikinya.
- **Ditemukan di samping itu:** `scripts/postgres.sh` sekarang menjalankan semua
  test yang namanya diawali `postgres_`, jadi test baru tidak bisa terlewat.
- **Status:** dibuat, menunggu tinjauan Damaera; belum di `main`.

## D486. Putaran serangan 30: runtime dan database

- **Pertanyaan:** apa yang harus terjadi pada celah yang ditemukan putaran 30,
  dan pada yang ditemukan CI sesudah putaran 29?
- **Runtime:**
  1. Pengawas penjadwal yang hendak istirahat juga melihat task di slot setiap
     pekerja, bukan hanya yang antre. Dulu task yang dibangunkan tepat saat itu
     tinggal di slot pekerja yang sibuk sampai satu detik, kalau tidak ada
     pekerja lain yang kebetulan mengambilnya. Ditemukan CI (Linux x86-64), di
     test yang dibuat untuk D484 nomor 1. Istirahatnya sekarang di modul
     sendiri (`rest.rs`) dengan model loom.
  2. `Map`, `Set` dan `SharedMap` yang pernah besar menyusut lagi: slotnya
     dihitung dari isinya sekarang, paling sedikit empat untuk tiap kunci. Dulu
     jumlah slot tidak pernah berkurang, dan tabel berisi sepuluh kunci yang
     pernah berisi satu juta butuh 0,4 ms untuk `set` dan `delete`.
  3. Keluaran proses anak yang disimpan `Process.wait` yang dipotong diberikan
     `Process.read` sebagai salinan per potong. Dulu tiap potong menyalin semua
     sisanya: 12 MB keluaran memakai 1,1 GB.
  4. `bytes` yang diberikan runtime tidak lagi membawa ruang kosong yang lebih
     besar dari isinya (satu baris dari `Process.read`, `File.read` atau
     `Compressor` menahan 32 sampai 64 KB), dan `Bytes.slice` yang kosong tidak
     menahan buffer asalnya.
  5. Koneksi WebSocket, HTTP/1, `Http.fetch` dan Postgres tidak lagi menyimpan
     buffer sebesar pesan terbesar yang pernah lewat.
  6. `Http.Middleware.rateLimit` menghitung di 512 bagian, bukan satu tabel yang
     disalin setiap permintaan (1,2 ms menjadi 0,01 ms di 52.000 kunci). Kunci
     yang lebih panjang dari 40 karakter dihitung lewat SHA-256-nya, jadi batas
     100.000 kunci juga membatasi memori.
  7. macOS bisa menutup soket pendengar sebuah program (kalau memori
     jaringannya hampir habis) tanpa memberi tahu: `accept` tetap menjawab
     "belum ada". `Http.serve`, `Net.serve` dan `Net.Server.accept` sekarang
     memeriksanya setiap 5 detik di sistem Apple, menyelesaikan permintaan
     yang masih berjalan, lalu memberi `Error`. Begitu juga kalau `accept`
     gagal dengan kesalahan yang tidak akan hilang. Dulu server hidup terus
     tanpa bisa melayani siapa pun.
  8. Tulisan ke soket yang gagal karena macOS sedang kehabisan memori jaringan
     (`ENOBUFS`) diulang, seperti di libuv; dulu koneksinya putus di tengah
     jawaban.
  9. Banyak task yang menunggu satu channel dan dibatalkan sekaligus tidak lagi
     masing-masing mencari tempatnya di seluruh antrean.
  10. `String.slice` memberi `None` kalau salah satu batasnya jatuh di tengah
      karakter, juga untuk rentang kosong. Dulu hanya kalau batas awalnya.
- **Database:**
  11. Query yang disusun bertahap (`let mut q = orders`, lalu `if` yang
      menambah `filter`) tidak lagi membaca, menomori dan mengurutkan seluruh
      tabel di setiap langkah: 0,5 sampai 1,5 detik di 1 juta baris, sekarang
      0,1 sampai 0,3 ms, sama dengan satu rantai. Sebuah langkah memberikan
      kolom urutannya kepada langkah berikutnya, bukan `row_number()` (D183),
      dan hanya mengurutkan sendiri kalau ada `take` atau `skip`. Jumlah kolom
      urutan dan kolom mana yang UUID baru diketahui saat program berjalan,
      jadi teks SQL-nya punya bagian yang diisi `Query.textOf`.
  12. UUID di query seperti itu dibandingkan sebagai UUID, bukan teks, jadi
      index dan kunci utamanya terpakai (28 menjadi 0,2 ms).
  13. Di filter, `<`, `<=`, `>`, `>=` dan `==` pada kolom opsional ditulis sebagai
      perbandingan biasa kalau `None` tidak mungkin terpilih: di seberangnya ada
      `Some(...)`, atau filter lain sudah mengecualikan `None`. Untuk `option`
      dari luar, program memilih satu dari dua teks menurut isinya: dengan satu
      teks untuk keduanya, Postgres tidak memakai index lagi sesudah eksekusi
      keenam (sampai 1 detik di 3 juta baris). Sebagai nilai, bukan filter,
      bentuknya tetap yang lama.
  14. Tulisan dengan `sortBy` sesudah `take` tidak diberi urutan kunci di `take`
      pertamanya, yang tidak punya `sortBy`. D485 nomor 3 hanya melihat urutan
      yang terluar: 0,6 detik per pengambilan di 1 juta baris dan 5 detik di
      3 juta dengan statistik lama, sekarang 35 ms.
  15. SQLite: kolom `bool` sebagai syarat ditulis `"sent" = 0`, karena SQLite
      hanya memakai index untuk perbandingan (43 menjadi 0,02 ms).
  16. Dua tabel yang saling mengacu, salah satunya lewat kuncinya: kedua acuan
      bertipe sama dengan kuncinya. Dulu satu di antaranya `text`, dan Postgres
      menolak migrasinya.
  17. SQLite: teks tanggal dengan `t` kecil atau tahun negatif tanpa zona juga
      dibaca sebagai UTC.
- **Batas yang diketahui:** antrean per thread untuk objek yang dilepas atau
  dibagikan menyimpan ruang sebesar yang terbesar (4 MB untuk 500.000 objek).
  Array dan channel yang pernah besar menyimpan ruangnya selama mereka hidup,
  seperti di bahasa lain; itu tidak memperlambatnya.
- **Status:** dibuat, menunggu tinjauan Damaera; belum di `main`.

## D487. Putaran serangan 31: runtime, jembatan ke crate Rust dan database

- **Pertanyaan:** apa yang harus terjadi pada celah yang ditemukan putaran 31?
- **Runtime:**
  1. Kalau macOS kehabisan memori jaringan (`ENOBUFS`), penulisan menunggu
     1 ms sebagai task lalu dicoba lagi, sampai batas waktunya sendiri atau
     sampai dibatalkan. Sejak perbaikan putaran 30 (D486), penulisan TLS, HTTP/2
     dan `Net.Socket.write` mencoba terus tanpa menanyakan batas waktu, dan
     worker-nya tidak menjalankan task lain: kalau koneksi seperti itu sebanyak
     worker-nya, seluruh program berhenti. Satu-satunya temuan serius; hanya
     terlihat dengan kegagalan buatan.
  2. Semua task yang menunggu di `Net.Server.accept` tahu sekaligus bahwa sistem
     menutup soketnya. Dulu satu per satu, berselang lima detik.
  3. `Http.fetch` lewat HTTP/2 langsung gagal kalau task yang menjalankan
     koneksinya tidak bisa dimulai karena kehabisan memori. Dulu ia menunggu
     lima menit.
  4. Worker yang menganggur mengembalikan memori yang dilepas thread lain,
     paling sering sekali sedetik (`mi_collect`). Dulu mimalloc baru
     mencarinya kalau thread yang sama mengalokasi ukuran yang sama lagi:
     server yang selesai menerima banyak unggahan menyimpan 378 MB, sekarang
     23 MB sesudah beberapa detik menganggur. Selama sibuk, pemakaiannya
     tetap seperti dulu.
  5. `Process.run(~stdin)` memberi error kalau penulisan ke program itu gagal.
     Hanya program yang berhenti membaca (`EPIPE`) yang bukan error.
- **Jembatan ke crate Rust** (temuannya semua sudah lama ada, bukan dari
  perubahan putaran sebelumnya):
  1. Menulis ke pipa atau soket yang pembacanya sudah pergi memberi crate `Err`,
     seperti di program Rust mana pun. Dulu seluruh program mati tanpa pesan
     (SIGPIPE), karena `main` Hex tidak mengabaikan sinyal itu seperti `main`
     Rust.
  2. Atribut di bawah `#[record]` atau `#[variant]` yang mengganti tipe field
     membuat crate-nya tidak lolos kompilasi. Dulu Rust membaca angka dari Hex
     sebagai teks.
  3. `panic = "abort"` di profil crate tidak dipakai: `hex build` membangunnya
     dengan `unwind`, jadi panic di Rust tetap menjadi panic Hex. Kalau
     `RUSTFLAGS` yang memintanya, crate-nya ditolak dengan pesan. Alternatif:
     menghormati permintaan itu dan mematikan program; ditolak, karena spec
     menjanjikan panic yang bisa ditangkap, dan build debug sudah begitu.
  4. Library sebuah crate menyebut dari apa ia dibangun (folder crate-nya dan
     tipe yang dibaca `hex build`), dan `hex build` hanya memakai yang cocok.
     Dua build yang memakai satu `CARGO_TARGET_DIR` menaruh library-nya di satu
     tempat, dan program yang satu bisa ditautkan dengan crate yang lain: 15
     dari 22 kali kalau dimulai bersamaan. Kalau yang ada di sana punya build
     lain, cargo dijalankan lagi, paling banyak 20 kali.
  5. Panggilan `#[export(blocking)]` yang rekursinya terlalu dalam mengakhiri
     program dengan `panic: stack overflow` dan status 101, dan yang sudah
     dicetak tidak hilang, seperti ekspor biasa.
  6. Yang kecil: field bernama `object` dan record bernama `Box`; payload panic
     yang `Drop`-nya panic lagi; pesan untuk fungsi yang dihilangkan `#[cfg]`
     dan untuk tipe yang memuat dirinya sendiri.
  7. Hanya ditulis di spec: `Drop` yang lama menahan task lain; 16 panggilan
     lama dipakai bersama oleh berkas, SQLite dan pencarian nama; thread milik
     crate; letak `rust-toolchain.toml`.
- **Batas yang diketahui:** `std::process::Command::exec` di sebuah crate
  mengganti programnya saat itu juga, jadi yang dicetak Hex dalam 100 ms
  terakhir ke pipa hilang.
- **Database** (hanya perbaikan putaran 30 yang diserang):
  1. Daftar yang diurutkan lagi sesudah `take`, lalu dilanjutkan di langkah
     lain, kehilangan urutan lamanya untuk baris yang nilainya sama di urutan
     yang baru (Postgres): dua kolom urutan punya nama yang sama, dan `order
     by` memakai yang salah. Begitu juga kolom yang dinamai program
     `@column("#order.0")` atau `"#uuid.0"`. Sekarang kolom urutan dari dalam
     ditulis bersama nama tabelnya (`"q1"."#order.0"`).
  2. `@default` berupa teks berisi salah satu karakter U+0001 sampai U+0008,
     yang menandai bagian SQL yang diisi saat program berjalan, disimpan
     sebagai teks lain. Karakter itu sekarang ditulis `chr(6)`.
  3. `Query.find` dengan UUID di langkah sendiri membandingkan UUID-nya, bukan
     teksnya: 1,0 menjadi 0,1 detik untuk 171.000 baris, sama dengan satu
     rantai.
- **Status:** dibuat, menunggu tinjauan Damaera; belum di `main`.

## D488. Putaran serangan 32: runtime dan jembatan ke crate Rust

- **Pertanyaan:** apa yang harus terjadi pada celah yang ditemukan putaran 32?
- **Runtime:**
  1. Jabat tangan TLS di `Http.serve(~tls)` menunggu dua arah. Kalau satu
     penulisannya tertunda karena sistem kehabisan memori jaringan (D487),
     tidak ada yang menunggu untuk mencobanya lagi, dan koneksinya ditutup
     sesudah 10 detik tanpa jawaban. Sekarang dicoba lagi seperti penulisan
     lain.
  2. Penulisan yang tertunda itu dicoba lagi sesudah 1 ms, lalu dua kali lebih
     lama setiap kali, paling lama 32 ms. Dulu setiap 1 ms, sehingga 200
     koneksi yang menunggu memakai dua sampai tiga core.
  3. Server yang menerima koneksi dengan batas waktu di bawah 5 detik
     (`Task.timeout` di sekitar `Net.Server.accept`) juga tahu kalau macOS
     menutup soketnya: waktunya dihitung per server, bukan per panggilan.
  4. Jam sebelum 1970 tidak lagi mengakhiri program pada koneksi TLS
     berikutnya: sertifikatnya dianggap belum berlaku.
- **Jembatan ke crate Rust:**
  1. Program yang keluarannya tidak dibaca lagi (`prog | head`) berhenti saat
     mencetak, oleh SIGPIPE, seperti program lain. Perbaikan D487 mengabaikan
     sinyal itu sejak crate pertama dipanggil, jadi program yang mencetak terus
     berjalan selamanya dengan satu core penuh; sesudah `Process.run` atau
     `Http.fetch` sudah begitu sejak lama. Aturannya seperti di Go: penulisan ke
     soket dan pipa lain memberi error, penulisan ke stdout atau stderr yang
     ditinggalkan mengakhiri program. Di Windows, yang tidak punya sinyal itu,
     statusnya 1.
     Kecualinya program yang sedang menjalankan server: ia tetap melayani tanpa
     log, seperti selama ini. Begitu juga kalau induknya mengabaikan SIGPIPE,
     seperti systemd. Alternatif: server juga berhenti, seperti di Go dan Node;
     ditolak, karena pembaca log yang mati akan ikut mematikan server.
  2. **Hanya ditulis di spec:** crate yang membuka file database SQLite yang
     sedang dibuka program (`std::fs::read` untuk checksum atau salinan)
     melepas kunci SQLite di seluruh proses, dan kalau program lain menulis ke
     file yang sama saat itu, tulisan salah satunya hilang. Ini aturan kunci
     POSIX yang juga berlaku untuk program Rust dengan rusqlite. `Fs` sudah
     menjaganya (D479); untuk crate, jalannya `Fs.readBytes` lalu memberi
     `Bytes`-nya ke crate. Alternatif: mengganti `open` dan `close` setiap
     crate dengan milik runtime; belum dipilih, karena menyentuh setiap soket
     dan berkas di semua crate (fork, handler sinyal, file yang ditahan
     terbuka) untuk kejadian yang butuh dua program yang menulis bersamaan.
  3. Panggilan `#[export(blocking)]` punya stack 8 MB di setiap thread. Dulu 2
     atau 8 MB, tergantung worker mana yang menjalankannya, jadi rekursi 3
     sampai 7 MB kadang berhasil dan kadang mengakhiri program.
  4. Yang sudah dicetak keluar sekali, juga kalau dua task kehabisan stack
     bersamaan.
- **Belum dibuat:** crate yang butuh library sistem selain Security dan
  CoreFoundation (zlib, IOKit, C++ dengan pustaka standarnya) tidak bisa
  ditautkan di macOS. Perbaikannya sudah ada di branch `game-native` (D418).
- **Status:** dibuat, menunggu tinjauan Damaera; belum di `main`.

## D489. Putaran serangan 33: runtime dan jembatan ke crate Rust

- **Pertanyaan:** apa yang harus terjadi pada celah yang ditemukan putaran 33?
- **Runtime:**
  1. Jabat tangan TLS 1.2 berakhir dengan tulisan server. Kalau tulisan itu
     yang tertunda (D487), perbaikan D488 tidak mencakupnya, karena jabat
     tangannya sudah dianggap selesai. Sekarang server baru membaca permintaan
     sesudah semua bagiannya tertulis.
  2. Program yang pernah menjadi server tidak berakhir saat mencetak tanpa
     pembaca, juga sesudah servernya berhenti: aturan D488 mengakhirinya di
     antara `Http.serve` dan penyimpanan datanya, misalnya sesudah Ctrl-C pada
     `app | tee log`. `Dgram.bind` juga dihitung sebagai server.
  3. `Test.serial()` yang ditunggu dua task dari satu test memberi kuncinya ke
     keduanya. Dulu yang kedua menunggu test-nya sendiri selesai, dan `hex
     test` menggantung selamanya (celah lama).
  4. Arena satu permintaan memakai lagi memori nilai yang sudah dilepas.
     Dulu (D65) semuanya ditahan sampai jawaban terkirim: satu `GET` yang
     membaca 10 MB byte demi byte memuncak di 414 MB, sekarang 14 MB, dan
     halaman depan `examples/m6` dengan 20 unggahan 838 MB. Kecepatan server
     tidak berubah. Kalimat "with no per-object freeing" di overview diganti.
     Alternatif: hanya menulis di dokumentasi bahwa loop panjang sebaiknya
     memakai `Arena.scope`; ditolak, karena klien bisa menghabiskan memori
     server tanpa penulis programnya sadar.
  5. Dua task yang mengikat satu soket UDP bersamaan: satu berhasil, yang lain
     mendapat `ERR_SOCKET_ALREADY_BOUND`. Dulu keduanya diberi tahu berhasil.
- **Jembatan ke crate Rust:**
  1. Kode yang ditulis makro (`#[export]`, `#[record]`, `#[variant]`,
     `#[opaque]`) tidak memakai nama polos lagi. Kode itu berada di dalam
     crate pengguna, jadi `usize`, `panic!`, `as_mut_ptr()` atau `into_abi()`
     bisa berarti milik crate itu, dan Rust yang aman lalu membaca memori
     sebagai tipe lain. Sekarang semuanya lewat jalur `::hex_ffi::...`, juga
     yang dari `std`, dan pemanggilan method menyebut trait atau tipenya.
  2. `HexValue` dan `HexOpaque` menjadi `unsafe trait`: hanya makro yang
     membuatnya, dan implementasi yang salah merusak memori.
- **Belum dibuat:** `hex test` tidak menyebut test mana yang kehabisan stack di
  dalam crate; yang tercetak hanya pesannya. Cara mencarinya sekarang: `-run`
  dengan nama test.
- **Status:** dibuat, menunggu tinjauan Damaera; belum di `main`.

## D490. Putaran serangan 34: runtime dan jembatan ke crate Rust

- **Pertanyaan:** apa yang harus terjadi pada celah yang ditemukan putaran 34?
- **Jembatan ke crate Rust:**
  1. Fungsi `hex-ffi` yang hanya untuk kode makro tidak tampil lagi di
     dokumentasi crate itu, dan `guard_blocking`, `alloc_tagged` serta
     `alloc_heap_tagged` menjadi `unsafe`. Dulu Rust yang aman bisa memanggil
     `guard_blocking` di tengah export biasa: task-nya lalu dilanjutkan di
     thread lain, dan `thread_local!` crate itu dipakai dua thread sekaligus.
  2. Nama yang ditulis makro tidak lagi membawa `allow` untuk lint, jadi crate
     dengan `#![forbid(non_snake_case)]` bisa dibangun. Export yang
     `#[deprecated]` juga.
  3. `hex-ffi` yang diberi nama lain di `Cargo.toml` ditolak dengan pesan yang
     jelas: kode makronya memakai nama itu.
  4. `hex publish` menolak crate yang bergantung pada folder di luar foldernya
     sendiri. Dulu folder itu ditinggalkan tanpa pesan, dan program yang
     memakai paketnya tidak bisa membangun crate-nya.
- **Runtime:**
  1. Task yang dibatalkan tidak diberi tahu lagi bahwa channel-nya habis.
     Dulu batas waktu yang mengakhiri pengirim dan penerima sekaligus membuat
     penerima menyimpan sebagian data seolah-olah itu semuanya, sebab pengirim
     dilepas lebih dulu. Task yang panic tetap melepas pengirimnya sebelum
     scope-nya dibatalkan, dan itu tertulis di reference. Alternatif: penerima
     menunggu sampai scope-nya batal kalau pengirim terakhir dilepas oleh
     panic; belum dibuat, karena menambah keadaan di setiap channel.
  2. `Dns.resolve4` dan `resolve6` menolak alamat yang panjangnya salah
     (`EBADRESP`), seperti Node. Dulu byte sesudahnya ikut terbaca.
  3. Klien HTTP/1.0 mendapat stream sebagian demi sebagian, dan badan
     jawabannya berakhir bersama koneksinya. Dulu seluruh stream dikumpulkan
     dulu di memori: stream yang tidak berakhir menghabiskan memori server,
     juga sesudah kliennya pergi, cukup dengan satu permintaan. Stream yang
     terpotong memutus koneksinya (reset), sebab klien HTTP/1.0 tidak punya
     tanda lain. Halaman `Http.html` tetap dikirim utuh dengan panjangnya.
  4. Klien HTTP/1.0 yang meminta koneksinya dipertahankan diberi tahu
     (`connection: keep-alive`). Dulu `ab -k` menggantung 60 detik.
  5. Arena menyimpan memori yang dilepas per ukuran, jadi pekerjaan dengan
     banyak ukuran berganti-ganti bisa memakai beberapa kali lipat dari yang
     dipakai sekaligus (contoh terburuk: 249 MB untuk 10 MB, 24 ukuran). Tidak
     bertambah dengan lamanya pekerjaan. Kalimat di overview dibetulkan.
     Alternatif: mengembalikan potongan yang kosong ke ukuran lain; belum
     dibuat. Di dalam `Arena.scope`, D489 memperlambat 2 sampai 10 %.
- **Tidak dicegah:** crate yang menaruh modulnya sendiri di tempat `hex_ffi`
  (`extern crate self as hex_ffi`) memalsukan jembatannya. Makro tidak bisa
  melihatnya, tidak ada yang menulisnya tanpa sengaja, dan crate seperti itu
  sama saja dengan crate yang memakai `unsafe` dengan salah.
- **Status:** dibuat, menunggu tinjauan Damaera; belum di `main`.

## D491. Putaran serangan 35: jembatan ke crate Rust

- **Pertanyaan:** apa yang harus terjadi pada celah yang ditemukan putaran 35?
- **Jembatan ke crate Rust:**
  1. `#[export(blocking)]` tidak lagi mengalokasi memori di fungsi yang
     menunggu. Compiler Rust menganggap alamat `thread_local!` tetap sama
     selama satu fungsi, padahal task bisa dilanjutkan di thread lain. Crate
     dengan pengalokasi sendiri yang menyimpan sesuatu per thread jadi memakai
     milik thread lain, dan program rilis crash. Pekerjaannya sekarang ada di
     stack task, dan yang dikerjakan sesudahnya ada di fungsi tersendiri.
  2. Di macOS, program yang dijalankan crate (`posix_spawn`, `posix_spawnp`,
     `fork`) bergantian dengan pipe dan socket yang dibuat runtime, lewat
     fungsi runtime, seperti `setenv` (D473). Dulu `Process.run` dengan
     `~stdin` kadang menunggu sampai program milik crate itu selesai (15 dari
     13.500). Arah sebaliknya, yaitu pipe buatan crate, tidak dicegah: program
     Rust biasa di macOS juga begitu, dan kode C boleh sengaja mewariskannya.
  3. Komentar di `Cargo.toml` tidak lagi dibaca sebagai dependency, dan
     `hex-ffi.workspace = true` dikenali.
  4. `hex publish` juga menolak `hex-ffi` yang ditulis dengan `path`, crate di
     dalam foldernya yang bergantung pada folder di luar, dan crate yang
     menjadi anggota workspace Cargo di luar paket.
- **Runtime:** penghitung `HEX_STATS` mengambil alamat miliknya lewat fungsi
  tersendiri. Di loop yang menerima koneksi, alamat itu bisa milik thread lain.
  Kode mesin runtime sudah diperiksa: tidak ada `thread_local!` lain yang
  alamatnya disimpan melewati tempat task bisa berpindah thread.
- **Tidak diubah:** C++ dan Objective-C dengan exception di satu program rilis
  macOS belum bisa ditautkan (C++ memang belum didukung tanpa bantuan linker),
  dan di bawah `hex prof` `connect` dari crate kadang gagal, karena `std` Rust
  salah membaca panggilan yang terputus oleh sinyal.
- **Status:** dibuat, menunggu tinjauan Damaera; belum di `main`.

## D492. Putaran serangan 35: runtime

- **Pertanyaan:** apa yang harus terjadi pada celah yang ditemukan putaran 35
  di runtime?
- **Keputusan:**
  1. Sebelum memutus koneksi klien HTTP/1.0 yang stream-nya terpotong (D490),
     server menunggu sampai semua yang sudah dikirim diterima, paling lama 5
     detik tanpa kemajuan. macOS kadang melupakan reset yang dikirim selagi
     data masih di jalan. Klien lalu tidak mendapat akhir maupun error (1
     sampai 15 dari 300), atau kehilangan potongan terakhir.
  2. Program yang berakhir seketika (SIGTERM kedua, atau crash) menutup koneksi
     itu seperti biasa, jadi klien HTTP/1.0 tidak bisa tahu. Itu tertulis di
     spec. Alternatif: meminta reset sejak stream dimulai. Tidak dibuat, karena
     di macOS reset itu kadang hilang dan klien menunggu selamanya, yang lebih
     buruk.
  3. Stream dan halaman yang header-nya berisi baris baru menjadi 500 juga
     lewat HTTP/2. Dulu 500 itu dibuang oleh reset yang menyusul.
  4. `Dns.resolveMx`, `resolveTxt` dan `reverse` menolak jawaban yang isinya
     melewati batas record (`EBADRESP`), dan byte sisa sesudah isi yang benar
     diabaikan. Dulu sebuah server surat bisa dibuat dari record berikutnya.
     Teks alamat (`::ffff:192.0.2.1`), alamat yang diterima `reverse`, dan
     tanda `\` di nama yang aneh sama dengan Node: 16.000 jawaban acak sama.
- **Status:** dibuat, menunggu tinjauan Damaera; belum di `main`.

## D493. Putaran serangan 36: jembatan ke crate Rust

- **Pertanyaan:** apa yang harus terjadi pada celah yang ditemukan putaran 36
  di jembatan ke crate?
- **Keputusan:**
  1. Anak dari `fork` di kode C atau Rust boleh berakhir dengan `exit`, seperti
     di semua buku C (`fork`, `exec`, lalu `exit(127)` kalau programnya tidak
     ada). Dulu kode penutup milik runtime dan `hex-ffi` ikut berjalan di anak
     itu, padahal hanya satu thread yang tersalin: 60 % anak mati oleh sinyal 5
     di macOS (akibat perbaikan D491), dan sampai 0,6 % menggantung (lama).
     Sekarang runtime tahu bahwa ia salinan dan tidak melakukan apa-apa,
     `setenv` di anak memakai kuncinya sendiri, dan output yang belum tertulis
     tidak lagi ditulis dua kali.
  2. Di macOS anak itu juga mati (sinyal 9) kalau thread-nya pernah menunggu
     di dua crate, karena pustaka standar Rust tiap crate membuang semaphore
     yang tidak ikut tersalin. Tiap crate sekarang menahan pegangan thread-nya,
     sekitar 1 ns per panggilan. Ini ditemukan saat memperbaiki, bukan oleh
     penyerang.
  3. Kunci yang memisahkan "anak sedang dimulai" dari "socket sedang dibuat"
     ditulis sendiri (`apart.rs`, dengan tiga model loom). Sebuah koneksi baru
     menunggu satu anak, bukan seluruh antrean (median 53 menjadi 4 ms saat
     1.500 program dimulai sekaligus), dan tidak ada yang menunggu lebih dari
     satu detik tanpa kemajuan. Jadi `posix_spawn` yang membuka FIFO, dan
     `fork` di dalam penangan sinyal, tidak lagi menggantung program.
  4. Stack cadangan untuk penangan sinyal menjadi 256 KB dengan halaman
     penjaga. Dulu 64 KB di heap tanpa penjaga, jadi penangan milik crate yang
     memakai lebih menulis ke memori orang lain.
  5. `Cargo.toml` dibaca dengan crate `toml`, yang sudah ada di pohon
     dependency lewat runtime, bukan baris demi baris: 10 dari 25 cara menulis
     yang benar dulu ditolak. `hex publish` juga menolak `[patch]` ke folder di
     luar crate, dan kegagalan `build.rs` tidak lagi tertutup oleh peringatan.
- **Tidak diubah:** anak dari `fork` yang terus bekerja dengan thread baru dan
  `std::env`. POSIX melarangnya, dan di program Rust biasa pun itu bisa
  menggantung.
- **Status:** dibuat, menunggu tinjauan Damaera; belum di `main`.

## D494. Putaran serangan 36: runtime

- **Pertanyaan:** apa yang harus terjadi pada celah yang ditemukan putaran 36
  di runtime?
- **Keputusan:**
  1. Klien HTTP/1.0 yang sudah menutup sisi kirimnya sendiri tidak lagi
     dianggap pergi. Sebelum memutus koneksi yang stream-nya terpotong (D492),
     server juga menunggu klien itu menerima semuanya. Dulu ia langsung
     diputus, dan di macOS bisa kehilangan potongan terakhir atau kabar bahwa
     jawabannya terpotong.
  2. Tanda penutup jawaban `Http.multipart` dikirim setelah semua feed
     berhenti dan tidak ada yang panic. Dulu feed yang panic sering tetap
     diikuti tanda itu (393 dari 500), karena ia melepas channel-nya lebih
     dulu. Koneksinya memang tetap diputus.
- **Status:** dibuat, menunggu tinjauan Damaera; belum di `main`.

## D495. Putaran serangan 37: jembatan ke crate Rust

- **Pertanyaan:** apa yang harus terjadi pada celah yang ditemukan putaran 37
  di jembatan ke crate?
- **Keputusan:**
  1. Anak dari `fork` yang kembali ke Hex, lewat panic, `?` atau `return`,
     berakhir di situ dengan status 101. Dulu `hex-ffi` menangkap panic itu
     juga di anak, sehingga anak berjalan terus sebagai program Hex kedua:
     baris database tertulis 2, 4, lalu 8 kali, dan induknya menunggu tanpa
     akhir. Anak yang kembali tanpa panic menulis ke stderr apa yang salah.
     Akibatnya sebuah crate tidak bisa menjadikan program itu daemon (`fork`,
     induk berakhir, anak lanjut). Dulu pun itu tidak jalan: di macOS anaknya
     panic begitu menunggu apa pun (`the io poll failed`), dan thread lain tidak
     ikut tersalin.
  2. SIGTERM dan SIGINT untuk anak seperti itu mengakhiri anaknya. Dulu
     penangan sinyal di anak menulis ke pipe milik induk, jadi server induklah
     yang berhenti, dan Ctrl-C di terminal memutus permintaan yang sedang
     berjalan karena sinyalnya terhitung dua kali.
  3. Anak yang lama dimulai menahan yang lain satu detik saja, sekali. Setelah
     itu gilirannya dianggap selesai bagi semua. Dulu setiap yang menunggu
     mulai menghitung detiknya sendiri, jadi server menerima satu koneksi per
     detik dan `Process.run` bisa menunggu sampai anak itu selesai dimulai.
     `fork` di dalam penangan sinyal tidak lagi menunggu thread-nya sendiri:
     yang paling lama turun dari 17–26 detik menjadi 12 ms.
  4. Crate yang memasang penangan SIGSEGV sebelum `main` sekarang juga punya
     stack cadangan di setiap thread, sehingga laporannya sempat tertulis saat
     stack habis.
  5. `hex_ffi = { package = "hex-ffi" }` di `Cargo.toml` diterima.
- **Status:** dibuat, menunggu tinjauan Damaera; belum di `main`.

## D496. Putaran serangan 38: jembatan ke crate Rust

- **Pertanyaan:** apa yang harus terjadi pada celah yang ditemukan putaran 38
  di jembatan ke crate?
- **Keputusan:**
  1. SIGTERM atau SIGINT yang sampai di anak dari `fork` sebelum anak itu
     keluar dari `fork` juga mengakhiri anak itu (D495 belum menutup saat ini).
     Di macOS `getpid` masih memberi nomor induk di situ dan `raise` gagal,
     jadi runtime menanyakan nomornya ke sistem dan memakai `kill`. Dulu server
     induk ikut berhenti, atau sinyalnya hilang, kira-kira sekali dalam 2.000
     anak yang langsung dihentikan.
  2. Database SQLite dengan nama relatif tetap file yang sama selama
     terbuka. Dulu setiap koneksi baru mencari namanya lagi, jadi setelah
     sebuah crate mengganti folder kerja, sebagian baris masuk ke file lain
     dengan nama yang sama. Profil dari `hex prof` dan `hex test
     -coverprofile` juga ditulis ke folder awal. `Http.static` masih mencari
     foldernya di setiap permintaan; itu milik library, sesudah merge.
  3. Anak yang kembali ke Hex berakhir dengan `_exit`, sehingga output crate
     yang belum tertulis tidak lagi keluar dua kali.
  4. Program yang dimulai `Process` tidak mewarisi sinyal yang diblokir di
     thread itu, seperti di Node. Dulu `Process.kill` tidak berpengaruh kalau
     sebuah crate memblokir SIGTERM.
  5. `file:b?mode=memory` tanpa `cache=shared` adalah satu database untuk
     semua task, seperti `:memory:`. Dulu setiap koneksi punya database kosong
     sendiri.
- **Status:** dibuat, menunggu tinjauan Damaera; belum di `main`.

## D497. Putaran serangan 37: runtime

- **Pertanyaan:** apa yang harus terjadi pada celah yang ditemukan putaran 37
  di runtime?
- **Keputusan:**
  1. Server yang berhenti, atau yang dipotong `Task.timeout`, tidak menunggu
     klien yang membaca sedikit demi sedikit. Sesudah `grace_time` (10 detik),
     klien HTTP/1.0 yang jawabannya terpotong paling lama mendapat setengah
     detik lagi, lalu koneksinya diputus. Sejak D494 satu klien lambat bisa
     menahan program sampai beberapa menit sesudah `Http.serve` selesai.
  2. Di dalam `Time.withFixed`, `Dns` dan `Postgres` menunggu jawaban dari
     jaringan menurut jam yang sebenarnya. Dulu batas waktunya dihitung dengan
     jam yang dibekukan, jadi server yang diam ditunggu selamanya.
     `Task.timeout` milik program tetap mengikuti jam yang dibekukan (D165).
  3. Batas waktu juga sampai ke pernyataan SQLite yang menunggu kunci program
     lain: ia berhenti dalam 0,1 detik sesudah dibatalkan, dulu sampai 10
     detik. Tanpa pembatalan, lamanya menunggu tetap lima detik.
- **Status:** dibuat, menunggu tinjauan Damaera; belum di `main`.

## D498. Putaran serangan 39: jembatan ke crate Rust dan runtime

- **Pertanyaan:** apa yang harus terjadi pada celah yang ditemukan putaran 39?
  Tiga di jembatan, semuanya dibuat oleh perbaikan D496; di runtime hanya dua
  yang kecil.
- **Keputusan:**
  1. Setiap koneksi baru ke database SQLite diperiksa: filenya harus yang sama
     (perangkat dan nomor inode, cara SQLite sendiri mengenal file) dengan
     koneksi pertama. Kalau file itu sudah dipindah atau diganti file lain,
     panggilan yang butuh koneksi baru adalah error, bukan baris yang masuk ke
     file lain. Koneksi dan transaksi yang sudah membuka filenya terus
     bekerja di file itu. Cara menjaganya diganti oleh D500.
     Yang sempat dibuat, yaitu membuka koneksi baru dengan nama baru file
     itu, dibatalkan di putaran 40: SQLite menyimpan nama koneksi pertama
     untuk yang dipakai bersama, dan dengan dua nama ia menghapus file milik
     database lain. Program yang mau memindah database menutupnya dulu.
     File yang dipindah tepat selama satu pernyataan berjalan tetap di luar
     jaminan, seperti di SQLite sendiri. Windows tidak memberi nomor file,
     jadi di sana hanya namanya yang dipakai.
  2. `Process` di macOS memanggil `posix_spawn` sendiri dan memberi program
     baru topeng sinyal yang kosong. Runtime tidak lagi membuka sinyal di
     thread-nya sendiri untuk sesaat: sinyal untuk thread crate yang menunggu
     dengan `sigwait` sampai ke situ dan mengakhiri program.
  3. Crate yang memanggil `fork` di konstruktor, sebelum `main`, dan
     melanjutkan di anaknya membuat daemon dari program itu. Anak itu adalah
     programnya, bukan salinan: SIGTERM menutup server dengan baik, output
     ditulis, dan stack task dikembalikan.
  4. Sesudah transaksi dipotong saat menunggu kunci program lain, pernyataan
     berikutnya di koneksi itu kembali menunggu sampai lima detik. Dulu ia
     langsung ditolak.
  5. Koneksi HTTP/2 yang sedang tidak dipakai `Http.fetch` dibaca setiap
     setengah detik. Dulu server Hex yang berhenti menunggu klien Hex yang
     diam sampai 5,5 detik.
  6. `hex test` gagal dengan pesan kalau crate Rust memanggil `exit` di tengah
     test (putaran 40). Dulu statusnya mengikuti `exit`, jadi `exit(0)`
     dianggap semua test lolos.
     Caranya diganti oleh D500.
- **Status:** dibuat, menunggu tinjauan Damaera; belum di `main`.

## D499. Putaran serangan 40: profiler di macOS

- **Pertanyaan:** `hex prof` mengirim sinyal ke setiap thread yang menjalankan
  task. Di macOS, sinyal ke thread yang sedang menunggu `pthread_rwlock`
  membuat sistem kehilangan hitungan: tidak ada yang memegang kuncinya, dan
  semua menunggu selamanya (program C tanpa Hex juga begitu). aws-lc memakai
  kunci itu untuk angka acak pertama setiap thread, jadi program dengan TLS
  atau `Crypto.P256` bisa berhenti selamanya di bawah `hex prof`.
- **Keputusan:** di macOS profiler tidak memakai sinyal. Thread sampler
  menahan satu thread sebentar (`thread_suspend`), membaca register dan
  stack-nya, lalu melepaskannya. Selama itu sampler tidak mengambil kunci apa
  pun. Di Linux tetap `SIGPROF`. Hasil dan biayanya sama dengan yang lama.
- **Status:** dibuat, menunggu tinjauan Damaera; belum di `main`.

## D500. Putaran serangan 41: file di sebelah database SQLite

- **Pertanyaan:** tiga putaran berturut-turut (39, 40, 41) menemukan baris yang
  hilang kalau folder database SQLite ditukar saat program jalan, setiap kali
  di tempat yang belum diperiksa: koneksi tambahan, `commit`, database yang
  di-`attach`, `pragma journal_mode`, folder yang menjadi link. Di mana
  pemeriksaannya harus berada?
- **Keputusan:**
  1. Di bawah SQLite, bukan di setiap panggilan. SQLite mencari jurnal
     (`-journal`) dan log (`-wal`, `-shm`) lewat nama database waktu dibuka.
     Runtime berdiri di antara SQLite dan file (`sqlite_files.rs`): kalau
     database dari koneksi itu sudah berpindah nama, file di sebelah nama lama
     tidak dicari dan tidak dibuka. Panggilannya error,
     `SQLITE_READONLY_DBMOVED`, kode SQLite sendiri untuk hal ini.
  2. SQLite hanya menghapus file yang tadinya ia buka sendiri (`held.rs`).
     Kalau nama itu sekarang milik file lain, file yang tadinya dibuka
     dikosongkan; jurnal kosong sama artinya dengan tidak ada jurnal.
  3. Ini berlaku untuk setiap database di satu koneksi, termasuk yang
     di-`attach`, dan untuk koneksi milik crate Rust sesudah program memakai
     `Sqlite` atau crate itu memakai SQLite milik program.
  4. Kalau nama lama kembali ke file itu, koneksinya jalan lagi.
  5. `hex test` menganggap test lolos hanya kalau program test sendiri bilang
     semua test selesai, lewat file catatan (`note.rs`). Status 0 dari crate
     yang memanggil `exit`, juga `_exit` atau beberapa `exit` sekaligus, tidak
     cukup. File yang sama menyimpan input fuzz yang sedang jalan, jadi input
     yang membuat program mati tersimpan di `testdata/fuzz`, tanpa disusutkan.
  6. `hex dev` tidak membangun ulang untuk file crate yang ditulis lagi dengan
     isi yang sama, seperti header buatan `build.rs`.
  7. `hex test -fuzz` yang dihentikan dengan SIGTERM tidak meninggalkan
     program test yang jalan terus.
  8. Di `Fs.withMemory`, `bin/../conf/app.toml` adalah file `conf/app.toml`,
     seperti di disk. Dulu `..` dibiarkan dan menjadi file lain (D162 tidak
     menyebutnya).
- **Di luar jaminan:** folder yang ditukar tepat selama satu pernyataan
  berjalan, seperti di SQLite sendiri.
- **Status:** dibuat, menunggu tinjauan Damaera; belum di `main`.

## D501. Putaran serangan 42: file SQLite dikenal dari apa adanya, bukan dari namanya

- **Pertanyaan:** penjaga dari D500 menebak jenis file dari akhiran namanya dan
  menitipkan pertanyaan "sudah berpindah?" ke SQLite. Putaran 42 menemukan
  empat kasus yang lolos: database yang namanya sendiri `trade-journal`,
  `?vfs=unix-flock` dan `unix-none`, koneksi crate yang ditutup saat thread
  berakhir, dan disk FAT atau exFAT.
- **Keputusan:**
  1. Jenis file diambil dari cara SQLite membukanya (jurnal, log, memori
     bersama, atau database), tidak dari namanya.
  2. "Sudah berpindah" dicek runtime sendiri untuk semua cara mengunci: file
     yang terbuka dibandingkan dengan file yang sekarang punya nama itu, juga
     disknya. SQLite sendiri mendapat jawaban yang sama.
  3. `unix-dotfile`, `unix-afp` dan `unix-proxy` tidak ada lagi:
     `?vfs=unix-dotfile` menjadi error. Dua yang pertama mengunci lewat nama
     database, jadi kunci database lain bisa terlepas. Yang ketiga crash di
     SQLite sendiri; gantinya `pragma lock_proxy_file`.
  4. Di disk FAT dan exFAT, macOS memberi nomor baru ke file kosong saat byte
     pertamanya ditulis. Nomor file yang tadinya kosong dibaca ulang sebelum
     dipakai. Dulu `Fs.readBytes` atas database baru di disk itu melepas
     kuncinya.
  5. Crate yang memasang fungsi sendiri di file SQLite yang terbuka tetap
     jalan.
  6. Catatan untuk `hex test` memuat status test-nya. Crate yang mengakhiri
     program dengan `_exit(0)` sesudah test selesai tidak lagi menutupi test
     yang gagal.
  7. `Process.withMock` mencatat stdin per byte, jadi huruf yang terbagi di dua
     `writeBytes` tetap utuh, dan `write` sesudah `end` adalah error (`EPIPE`),
     seperti proses asli.
- **Di luar jaminan:** salinan file system SQLite yang dibuat crate sebelum
  program membuka database pertamanya, dan disk jaringan yang tidak punya kunci
  sendiri, tempat SQLite mengunci lewat nama (`.lock`).
- **Status:** dibuat, menunggu tinjauan Damaera; belum di `main`.

## D502. Putaran serangan 43: file SQLite dikenal dari koneksinya

- **Pertanyaan:** jurnal dan log yang baru ditutup SQLite diingat per thread
  (D501), dan file dikenali dari nomornya. Putaran 43 menemukan empat kasus
  yang lolos: koneksi baru atas nama yang sama mengosongkan log koneksi lama;
  koneksi crate di `thread_local!` meninggalkan jurnalnya untuk database
  berikutnya; file system buatan crate menyalin nama file SQLite; dan di disk
  FAT, `Fs.readText` memberi isi file lain.
- **Keputusan:**
  1. Jurnal, log dan memori bersama dikenali dari koneksi yang memilikinya.
     SQLite menamainya dari tempat memori yang sama selama koneksi itu
     terbuka. Tidak ada lagi yang diingat per thread.
  2. Nama yang disalin crate dicocokkan dari teksnya. Kalau dua koneksi
     membuka nama yang sama, jurnalnya ditolak hanya kalau file keduanya sudah
     berpindah.
  3. Di FAT dan exFAT, macOS memberi file nomor dari tempat isinya, dan nomor
     itu dipakai lagi oleh file lain. Di disk itu saja, database selalu
     berisi paling sedikit satu byte selama terbuka (SQLite membacanya sebagai
     kosong, dan melakukan hal yang sama saat membuka database baru), dan
     nomor file lain dibaca ulang setiap kali. File yang dipakai ulang dicek
     lagi sebelum diberikan. Di disk lain tidak ada tambahan kerja.
  4. `Fs.remove(~recursive=true)` tidak berhenti di file yang sudah dihapus
     pihak lain, seperti `fs.rm` di Node.
  5. Beberapa task boleh `Dgram.send` di satu socket bersamaan, seperti di
     Node. Dulu sebagian mendapat `EBUSY`.
  6. `Process.read` dari `Process.withMock` memberi paling banyak 64 KiB
     sekali baca, seperti proses asli.
  7. Nama di jawaban name server paling panjang 255 byte (RFC 1035). Jawaban
     dengan nama yang lebih panjang, atau yang tidak bisa dibaca sampai habis,
     langsung `EBADRESP`, seperti di Node. Dulu satu jawaban jahat bisa memakan
     satu core selama belasan detik.
- **Di luar jaminan:** file system SQLite buatan crate yang memberi salinan
  nama jurnal, bukan nama dari SQLite sendiri. Sesudah file-nya berpindah,
  koneksinya mendapat error dan jurnalnya tertinggal di nama lama. Tidak ada
  crate yang diketahui berbuat begitu.
- **Terbuka:** beberapa task yang menulis ke satu koneksi TCP atau TLS, atau ke
  stdin satu proses, tetap mendapat `EBUSY` (keputusan M5), dan itu sekarang
  tertulis di dokumentasinya. Node mengantrekannya. Usulan: antre seperti
  Node, dikerjakan bersama bagian server web sesudah merge.
- **Status:** dibuat, menunggu tinjauan Damaera; belum di `main`.

## D503. Putaran serangan 44: file SQLite dikenal dari descriptor-nya

- **Pertanyaan:**
  - Sejak D502, database di disk FAT atau exFAT selalu berisi paling sedikit
    satu byte supaya nomornya tetap. Itu tidak cukup: program lain bisa
    mengosongkan file itu, dan macOS 15 memberi nomornya terlambat. Koneksi Hex
    lalu mendapat "database dipindah", padahal tidak. Dengan dua koneksi dalam
    satu program, SQLite sendiri melepas kuncinya, karena mengenali file dari
    nomor itu juga, dan program lain bisa menulis di tengah transaksi.
  - Runtime mengenali database yang terbuka dari alamat objek file SQLite.
    Ekstensi `appendvfs` dari SQLite memindahkan objek itu: file-nya tidak
    pernah ditutup, log tidak bisa dipakai, dan nama yang sudah dikembalikan
    SQLite dibaca lagi.
  - Pencocokan nama dari teksnya (D502 poin 2) juga mengenai jurnal yang dibaca
    SQLite dari catatan transaksi atas beberapa database. Koneksi baru mendapat
    satu error, padahal yang berpindah database lama.
- **Keputusan:**
  1. Di FAT dan exFAT, runtime membaca nomor file dari file yang sedang
     terbuka setiap kali perlu, dan memberi SQLite satu nomor tetap untuk file
     itu selama terbuka. Satu byte dari D502 tidak dipakai lagi.
  2. Database yang terbuka dikenali dari nomor descriptor-nya, yang ditanyakan
     lewat fungsi SQLite sendiri. Runtime menyimpan salinan namanya.
  3. Nama yang hanya dikenal dari teksnya ditolak untuk ditulis dan dihapus,
     tidak untuk dibaca.
  4. Satu nama yang dipakai dua file terbuka dilepas sesudah keduanya ditutup,
     dan ditolak hanya kalau keduanya sudah berpindah.
  5. Permintaan `Http.fetch` yang tidak diambil server HTTP/2 (GOAWAY menyebut
     stream terakhir yang diambilnya) dikirim lagi di koneksi lain, apa pun
     metodenya, paling banyak lima kali (RFC 9113 §6.8). Dulu POST menjadi error
     `Network`, dan GET hanya diulang sekali. Permintaan yang mungkin sudah
     diambil tetap diulang sekali saja, dan hanya kalau metodenya boleh.
- **Di luar jaminan:** crate `h2` mengakhiri koneksi sesudah seratus frame DATA
  kosong. Tidak ada server umum yang diketahui mengirimnya.
- **Ditunda ke bagian server web (sesudah merge):** `Dns` menunggu sampai batas
  waktunya kalau name server tidak berjalan; Node langsung memberi
  `ECONNREFUSED`.
- **Status:** dibuat, menunggu tinjauan Damaera; belum di `main`.

## D504. Putaran serangan 45: nomor file yang tidak dimiliki file mana pun

- **Pertanyaan:** sejak D503, SQLite diberi nomor buatan runtime untuk file
  yang dibukanya di disk FAT dan exFAT, dihitung dari 1. File yang belum
  terbuka tetap ditanyakan dengan nomor aslinya, yang di disk itu juga kecil.
  Kalau keduanya sama, SQLite memakai ulang descriptor database yang salah:
  baris terbaca dari dan tertulis ke database lain, tanpa error. Kedua penyerang
  menemukannya. Selain itu, dengan `pragma lock_proxy_file` SQLite menutup dan
  membuka ulang file-nya, dan runtime kehilangan jejak database itu.
- **Keputusan:**
  1. Nomor buatan dimulai dari 2^62. Nomor asli di FAT dan exFAT adalah nomor
     blok (32 bit), dan nomor sementara file kosong dihitung turun dari 2^64,
     jadi tidak ada file yang bisa memilikinya.
  2. Setiap kali dua nomor dicocokkan di disk itu, yang pertama dibaca ulang
     sesudah yang kedua, karena program lain bisa mengubahnya di antaranya.
  3. File mana yang dibuka sebuah koneksi diambil dari descriptor-nya, tidak
     dari namanya sesudah itu, yang saat itu bisa sudah milik file lain.
  4. `pragma lock_proxy_file` (hanya macOS) menjadi error, seperti
     `vfs=unix-proxy` di D501. Poin 3 D501, yang menyebutnya sebagai ganti,
     tidak berlaku lagi.
- **Di luar jaminan:** disk FAT16 yang penuh dan berulang kali kosong lagi:
  dua dari sekitar 140 percobaan meninggalkan satu database yang rusak, berisi
  potongan file program lain. Tidak ada panggilan sistem yang bisa memberi
  sebuah program blok milik file program lain, jadi ini dianggap cacat driver
  FAT di macOS (belum terbukti).
- **Status:** dibuat, menunggu tinjauan Damaera; belum di `main`.

## D505. Putaran serangan 46: folder yang ditukar di tengah jalan, file SQLite yang dipotong, dan disk yang hilang lalu kembali

- **Pertanyaan:** tiga keadaan langka di SQLite, satu dari penyerang jembatan
  dan dua dari penyerang runtime:
  1. Runtime memeriksa dulu apakah sebuah database masih di tempatnya, lalu
     SQLite membuka jurnalnya dengan nama. Kalau folder dua database ditukar
     program lain tepat di antaranya, keduanya memakai jurnal yang sama: baris
     hilang atau masuk ke database lain, tanpa error.
  2. Database dengan log (`journal_mode = wal`) membaca file `-shm` lewat
     memori. Kalau file itu dipotong (`Fs.writeText`, `Fs.copy`, atau `cp`
     cadangan ke atas database yang sedang dipakai) atau disknya dicabut,
     sistem menghentikan program dengan SIGBUS, tanpa pesan.
  3. Disk yang hilang lalu kembali mendapat nomor yang sama di macOS. SQLite
     mengira file yang baru adalah file yang masih dibukanya di disk lama, jadi
     merasa sudah memegang kuncinya. Program lain menulis pada saat yang sama,
     dan baris hilang.
- **Keputusan:**
  1. Jurnal, log, dan file `-shm` dibuka dan dihapus lewat folder yang dipegang
     runtime: database diperiksa ada di folder itu, dan file di sampingnya
     dibuka di folder yang sama, tidak dengan nama lengkapnya lagi. Kalau
     database tidak ada di sana, hasilnya error yang sudah ada
     (`SQLITE_READONLY_DBMOVED`). Ada tidaknya jurnal dilihat di antara dua
     pemeriksaan.
  2. Program berakhir dengan pesan yang menyebut sebabnya dan status 101,
     seperti stack overflow (D428). Runtime mencatat bagian memori mana yang
     dipakai SQLite untuk file; SIGBUS di tempat lain tetap seperti semula.
  3. File yang nomornya sama dengan nomor file di disk yang sudah hilang diberi
     nomor buatan, seperti di FAT (D504). Koneksi yang disknya hilang dianggap
     databasenya sudah pindah.
  4. Hanya bentuk `operator new` dan `operator delete` dari standar C++ (dan
     bentuk tambahan Apple dan LLVM) yang dianggap milik seluruh program. Dua
     crate yang masing-masing punya `operator new(size_t, Arena&)` tidak ditolak
     lagi.
- **Pilihan lain untuk poin 2:** mengganti halaman yang hilang dengan halaman
  kosong dan menjadikan koneksinya error, supaya program jalan terus. Tidak
  diambil: SQLite sedang membaca di sana, dan indeks log yang kosong di tengah
  jalan bisa membuatnya menulis hal yang salah. Selama database dan lognya
  sendiri utuh, yang sudah tersimpan dibaca lagi saat program mulai berikutnya.
- **Biaya:** pembacaan pendek dari database tanpa log naik dari 6,7 menjadi 7,9
  mikrodetik. Dengan log tidak berubah.
- **Status:** dibuat, menunggu tinjauan Damaera; belum di `main`.

## D506. Putaran serangan 47: gzip yang jahat, koneksi SQLite yang tinggal bisa membaca, dan nama di sertifikat

- **Pertanyaan:** temuan dua penyerang, dan satu test yang kadang gagal di CI:
  1. Kepala gzip dengan nama yang panjang dibaca dengan waktu kuadrat: isi
     1 MB butuh 142 detik, dan 64 MB kira-kira seminggu. `Http.fetch`
     membukanya sendiri, dan batas waktunya (`~timeout`) tidak berlaku saat isi
     dibuka. Satu jawaban server jahat cukup untuk menahan sebuah tugas.
  2. Kalau program kehabisan deskriptor sesaat, SQLite membuka databasenya lagi
     hanya untuk membaca, dan koneksi itu tetap di pool. Sesudahnya sebagian
     tulisan ditolak (`SQLITE_READONLY`) sampai program dimulai lagi.
  3. `Tls.Socket.getPeerCertificate` memberi nama yang tidak ada di
     sertifikat, kalau salah satu namanya berisi baris baru atau koma.
  4. Pembacaan pendek dari database tanpa log oleh banyak tugas menjadi dua
     sampai empat kali lebih lambat sejak D505, dan makin lambat kalau ribuan
     database terbuka.
  5. `Compress.gunzip` tidak memeriksa checksum kepala gzip, `Fs.readDir` gagal
     untuk `/dev/fd`, dan `hex publish` menyarankan `hex build` untuk library,
     yang tidak bisa dibangun begitu.
  6. Di `hex dev`, halaman yang terhubung tepat sebelum programnya dicatat
     sudah jalan disuruh memuat ulang sekali lagi.
  7. Sebuah program dimatikan di tengah `commit` atas dua database. Kalau saat
     program berikutnya membuka salah satunya foldernya dipindah lalu
     dikembalikan, SQLite tidak menemukan file yang mengikat kedua jurnal dan
     mengira transaksinya sudah selesai. Runtime lalu mengosongkan jurnalnya
     (D500 poin 2), dan separuh transaksi tinggal di database itu. SQLite
     sendiri membiarkan jurnalnya.
- **Keputusan:**
  1. Kepala gzip dibaca sekali jalan, dan checksumnya diperiksa seperti di
     Node. `Http.fetch` membuka isi per 64 KB dan memberi `TimedOut` begitu
     batas waktunya lewat.
  2. SQLite hanya boleh membuka file untuk dibaca saja kalau sebabnya izin
     (`EACCES`, `EPERM`, `EROFS`). Untuk sebab lain pembukaannya gagal dengan
     error, dan dicoba lagi pada permintaan berikutnya.
  3. Nama dari sertifikat dikirim ke Hex sebagai bagian-bagian, tidak sebagai
     satu teks; `subjectAltName` diberi kutip seperti di Node
     (CVE-2021-44532).
  4. Letak database dilihat tanpa kunci bersama, dan dengan satu panggilan
     sistem per pembacaan untuk file yang nomornya asli.
  5. `Fs.readDir` memuat deskriptor yang sudah tertutup sebagai bukan folder,
     dan melewati file yang hilang selama folder dibaca. `hex publish`
     menyarankan `hex test` untuk paket tanpa `src/main.hex`.
  6. Halaman disuruh memuat ulang hanya kalau programnya lebih lama daripada
     yang sedang jalan.
  7. Jurnal yang ditinggalkan program lain tidak pernah dikosongkan: kalau tidak
     ada lagi di tempatnya, panggilannya error, dan jurnalnya dipakai saat
     database dibuka lagi. File pengikat (`...-mj...`) dicari hanya selama
     database yang membuatnya masih di tempatnya. Transaksi yang sedang jalan
     tetap bisa selesai di file yang dipindah (D498).
- **Biaya:** pembacaan pendek dari database tanpa log masih sekitar 20 % lebih
  lambat daripada sebelum D505 (satu panggilan `stat` lebih), dengan satu
  maupun banyak thread, berapa pun database yang terbuka. Dengan log tidak
  berubah.
- **Status:** dibuat, menunggu tinjauan Damaera; belum di `main`.

## D507. Putaran serangan 48: koneksi lama ke database yang diganti, dan hal kecil lain

- **Pertanyaan:** putaran ini tidak menemukan hal yang menahan merge. Yang
  kecil:
  1. File yang mengikat jurnal beberapa database (D506 poin 7) dicari hanya
     kalau database yang membuatnya masih di tempatnya. Kalau databasenya
     diganti file baru dan sebuah koneksi lama masih terbuka, koneksi lama itu
     yang dilihat: `commit` atas dua database ditolak
     (`SQLITE_READONLY_DBMOVED`) sampai koneksi lama ditutup.
  2. `Tls.Socket.getPeerCertificate` menyebut sebagian bagian nama dengan
     nomornya (`2.5.4.15`, bukan `businessCategory`), dan salah membaca
     `T61String` dan `UniversalString`.
  3. `Url.searchParams` membuang tanda tanya kedua dari `??a=1`.
  4. `Task.timeout` memberi hasil panggilan yang tidak bisa dipotong walau
     selesai jauh sesudah batasnya; dokumen tidak menyebutnya.
  5. Isi gzip dari blok kosong dibuka 450 kali lebih lambat daripada di Node:
     64 MB memakai satu thread sekitar tiga menit. Waktunya sebanding dengan
     ukurannya, dan `~timeout` pada `Http.fetch` berlaku.
- **Keputusan:**
  1. Yang dilihat adalah database dari jurnal yang sedang dibaca SQLite. File
     pengikat yang dibuat program ini sendiri dicatat sampai SQLite
     menghapusnya; kalau tidak ditemukan sebelum itu, panggilannya error.
     Koneksi lama ke file yang sudah diganti tidak dihitung lagi.
  2. Nama bagiannya seperti di OpenSSL, dan kedua jenis teks itu dibaca. Dari
     dua bagian dengan nama yang sama tetap yang terakhir, yang sekarang
     tertulis di dokumennya.
  3. Hanya `SearchParams.fromString` yang membuang tanda tanya di depan.
  4. Perilakunya tetap (D438: hasil yang sudah ada tidak dibuang), dan
     kalimatnya ditambahkan.
  5. **Terbuka:** sebabnya di crate `miniz_oxide`, yang membuat tabelnya lagi
     untuk setiap blok. Usulan: pindah ke `zlib-rs` lewat `flate2` sesudah
     merge. Itu dependency baru dengan banyak `unsafe`, jadi perlu persetujuan
     Damaera.
- **Status:** poin 1 sampai 4 dibuat, menunggu tinjauan Damaera; belum di
  `main`.

## D508. Dua koneksi yang membuat log SQLite bersamaan di macOS

- **Pertanyaan:** sejak D505 jurnal dan log dibuka dengan `openat` di folder
  yang dipegang runtime. Kalau dua panggilan `openat` membuat file yang sama
  pada saat yang sama, macOS menjawab salah satunya dengan `ENOENT` ("tidak
  ada"); `open` dengan nama lengkap tidak begitu. Akibatnya, tugas-tugas yang
  pertama kali memakai database `wal` bersamaan kadang mendapat error
  (`SQLITE_CANTOPEN`), misalnya saat server mulai. Tidak ada data yang hilang,
  dan percobaan kedua berhasil.
- **Keputusan:** runtime mencoba lagi sendiri, paling banyak sepuluh kali, dan
  hanya selama databasenya masih di folder itu. Satu kali sudah cukup di semua
  percobaan (sampai 8 thread, 20.000 putaran).
- **Status:** dibuat, menunggu tinjauan Damaera; belum di `main`.

## D509. Putaran serangan 49: transaksi atas dua database yang foldernya hilang, dan hash `Map`

- **Pertanyaan:** putaran ini tidak menemukan crash, kesalahan memori, nilai
  yang salah tipe, hang, atau data hilang. Yang ditemukan:
  1. File yang mengikat jurnal beberapa database (D507 poin 1) bisa hilang
     bersama foldernya, misalnya saat folder seorang pelanggan dihapus di
     tengah `commit` atas databasenya dan database bersama. D507 menjawab
     error selama program berjalan: database bersama tidak bisa dibaca lagi
     sampai program dimulai ulang, juga sesudah `Sqlite.connect` lagi. Satu
     `fsync` folder yang gagal sesudah file itu dihapus berakibat sama.
  2. `commit` atas dua database yang tidak pindah ditolak kalau jurnal yang
     terakhir dilihat di thread itu milik database ketiga yang pindah.
  3. Hash `Map` dan `HashSet` memakai kunci acak per proses (D49) hanya
     sebagai nilai awal, dan pengali yang tetap. Kunci yang dipilih penyerang
     tetap berkumpul, apa pun kunci acaknya: 65.536 angka butuh 335 langkah
     per sisipan (terburuk 1.500; kunci acak 1,5), dan satu dari empat
     pasangan perubahan pada teks memberi hash 64 bit yang persis sama.
- **Keputusan:**
  1. Runtime memegang file pengikat yang dibuat program ini sampai SQLite
     menghapusnya. Kalau saat itu file tersebut tidak ada di tempatnya,
     runtime mengosongkannya lewat pegangan itu; untuk SQLite file kosong sama
     dengan tidak ada. Jadi `commit` berhasil di semua database, juga yang
     foldernya pindah (transaksi yang sedang jalan selesai di file yang sudah
     terbuka, D498), dan tetap begitu kalau foldernya kembali. Kalau `commit`
     gagal sebelum itu, setiap database mengambil kembali bagiannya: untuk
     SQLite filenya dijawab "ada" walau tidak ditemukan. File itu dihitung
     sudah dihapus juga kalau hanya `fsync` foldernya yang gagal; transaksinya
     lalu ada di semua database walau dijawab error, seperti di SQLite
     sendiri. Pilihan lain, selalu mengambil kembali, meninggalkan setengah
     transaksi kalau salah satu databasenya memakai `wal`: yang itu menyimpan
     bagiannya lebih dulu.
  2. Jurnal yang dilihat hanya dihitung kalau isinya memang menyebut file
     pengikat itu.
  3. Hash memakai tiga kunci acak: nilai awal, pengali tiap bagian, dan
     pengali terakhir. Setiap langkah mengambil kedua paruh hasil kali 128 bit.
     Untuk keluarga kunci yang sama paling banyak 1,54 langkah per sisipan.
     `Map<int, ...>` sama cepatnya; kunci teks 120 huruf sekitar sepertiga lebih
     cepat.
- **Status:** dibuat, menunggu tinjauan Damaera; belum di `main`.

## D510. Putaran serangan 50: `commit` atas beberapa database yang gagal di disk penuh, dan hash konstruktor

- **Pertanyaan:** yang ditemukan:
  1. `commit` atas dua database gagal karena disk penuh sesudah folder
     database yang kedua berganti nama: database kedua itu rusak ("malformed")
     atau menyimpan setengah transaksi. SQLite tidak menemukan jurnalnya di nama
     lama, menganggap tidak ada lagi yang butuh file pengikat (D507, D509), dan
     menghapusnya sebelum database kedua mengambil kembali bagiannya. SQLite
     sendiri juga begitu, tetapi D509 menjanjikan lebih.
  2. File pengikat itu tetap dipegang selama program berjalan kalau disk penuh
     sebelum satu jurnal pun menyebut namanya: satu descriptor per `commit` yang
     gagal. Baru sejak D509.
  3. `Ok(0)` dan `Error(1)`, atau `true` dan `2` di JSON, punya hash 0, apa pun
     kunci acaknya. `Set` berisi array nilai seperti itu dari JSON 3,8 MB
     butuh satu menit. Juga baru sejak D509.
  4. `hex dev` memegang satu descriptor untuk setiap halaman yang sudah
     ditutup, sampai perubahan berikutnya; sesudah sekitar 250 halaman perubahan
     tidak terlihat lagi.
  5. Soket `Dgram.Udp4` yang diikat ke `"localhost"` mendapat `::1`, dan yang
     dikirim kepadanya tidak pernah sampai. `Dns.resolve4` menerima jawaban dari
     alamat lain daripada server yang ditanya, asal portnya sama.
- **Keputusan:**
  1. Begitu sebuah `commit` atas beberapa database gagal, runtime menghapus nama
     file pengikat dari semua jurnalnya, baru kemudian file itu sendiri. Setiap
     database lalu mengambil kembali bagiannya tanpa bergantung pada yang lain,
     pada foldernya, atau pada program ini: juga kalau program dihentikan di
     tengahnya dan program lain yang melanjutkan. Kalau disk menolak perubahan
     itu, file pengikatnya dibiarkan, seperti di SQLite.
  2. File pengikat dilepas dan dihapus pada saat yang sama, juga di folder yang
     pindah: file `app.db-mj...` tidak tertinggal lagi. SQLite sendiri
     meninggalkannya.
  3. Bagian yang sudah dihitung diputar dulu sebelum bagian berikutnya masuk,
     jadi dua bagian yang sama tidak saling menghapus.
  4. Halaman yang sudah ditutup dilepas saat halaman berikutnya datang.
  5. Nama dicari di keluarga alamat soketnya, seperti saat mengirim; alamat
     dari keluarga lain adalah error. Jawaban DNS hanya diterima dari alamat yang
     ditanya, kecuali server diberikan dengan nama atau sebagai `0.0.0.0`.
  6. Diterima: `commit` atas dua database sekitar 10% (0,06 ms) lebih lama sejak
     D509, karena file pengikatnya masih dipegang saat dihapus.
- **Status:** dibuat, menunggu tinjauan Damaera; belum di `main`.
