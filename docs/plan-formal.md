# Rencana Formal: aturan produk yang diperiksa mesin

**Status: disetujui Damaera pada 2026-12-04, dimulai dari FV2 dan FV3;
keputusannya dijawab 2026-12-01 (FV1) dan 2026-12-04 (D267 (k) sampai
(o)).** Ditulis 2026-12-01 atas permintaan
Damaera, dari percakapan 2026-11-25 sampai 2026-12-01 dan dua sketsa yang
jalan dengan `hex` waktu itu (`sketch/order/` dan `sketch/jsonstore/`;
FV6 memindahkannya ke `examples/formal/` pada 2026-12-04, jadi folder
`sketch/` yang disebut di bawah ada di riwayat git sampai `98aec0b`).
Percobaan ketiga, 2026-12-03, memindahkan spec Quint sebuah proyek nyata
(contoh-mail) ke Hex; hasilnya di "Temuan dari contoh-mail", dan lima
pertanyaan yang dibawanya dijawab 2026-12-04.
Rencana ini terpisah dari milestone, seperti
`docs/plan-docs.md`: ia tidak menambah syarat selesai M6 atau M7,
tugasnya berawalan `FV` supaya tidak bertabrakan dengan deret `T...` dan
`DOC...`. Semua isinya fitur di luar spec v0.1.

Gagasannya: orang tidak lagi menulis kode, mereka menulis spec, dan AI
yang menulis kodenya. Yang harus bisa dipercaya manusia lalu bukan
kodenya, tetapi **aturan produknya**, dan mesin yang memeriksa bahwa
kode menaatinya. Logika produk ditulis sebagai keadaan dan aksi dengan
satu fungsi `step`; aturan ditulis sebagai fungsi biasa dengan satu
kalimat; dan pemeriksa mencoba setiap keadaan yang bisa dicapai di dunia
kecil, seperti TLC untuk TLA+. Bedanya dengan TLA+ dan Quint: `step`
yang diperiksa adalah fungsi yang jalan di produksi, bukan spec di
bahasa lain yang bisa menjadi berbeda dari kodenya.

Rantainya, dan apa yang menjaga tiap sambungan:

| Sambungan | Siapa menulis | Apa yang memeriksa |
| --- | --- | --- |
| Niat produk ke aturan | manusia, dibantu AI | tidak bisa dibuktikan; dibuat mudah dibaca: halaman spec, tabel, diagram, contoh |
| Aturan ke `step` | AI | `Formal.verify`: semua urutan aksi di dunia kecil |
| `step` ke seluruh program | tidak ada | `pub opaque type`: nilai keadaan hanya lahir dari `make` dan `step`. Berlaku selama `step` murni, yang tidak dijaga alat (D267 (h)) |
| Program ke database, HTTP, HTML | AI | tipe yang sudah ada (`Sql`, `Http.Route`, `Html`), dan jejak model yang diputar ulang lewat handler asli |

Sumber:

- `CLAUDE.md` (spec adalah sumber kebenaran; fitur baru lewat keputusan);
- reference §6 (`switch` yang lengkap), §8 (`Eq`, `Hash`, `Show`
  otomatis), §9 (`opaque`, file test), §12; stdlib §7 (`hex test`,
  awalan nama, `Test.golden`, `Fuzz`);
- D91 dan D124 (`Fuzz`: nilai dibuat dari tipe), D136 (`Test`, `Bench`,
  `Fuzz` hanya di file test), D112 (derive buatan pengguna, M7), D149
  (komponen bergaya Elm), D188 (test tingkat halaman);
- `sketch/order/` dan `sketch/jsonstore/` (sekarang
  `examples/formal/order/` dan `examples/formal/jsonstore/`);
- di luar repo: quint.sh (Quint dan Quint Studio, dibaca 2026-11-25),
  TLA+ dan TLC; dan `apps/prototype/spec/` di repo contoh-mail (model
  Hex sejak commit `f8abe16`; sebelumnya `prototype.qnt`).

## Titik awal (dicoba 2026-11-25 sampai 2026-12-01, `target/debug/hex`)

Jawaban singkat untuk "apakah bahasanya perlu diubah?": **intinya tidak.**
Kedua sketsa jalan dengan compiler hari ini, tanpa satu fitur baru. Yang
kurang ada di stdlib, di alat, dan di empat hal kecil yang sekarang
hanya disiplin penulisnya.

Yang sudah terbukti:

| Bahan | Bukti |
| --- | --- |
| Pemeriksa generik bisa ditulis dalam Hex | `sketch/jsonstore/src/Check.hex`, 114 baris, generik atas keadaan, aksi dan error: jelajah lebar dulu, himpunan keadaan yang sudah dilihat, jejak terpendek lewat penunjuk ke keadaan asal, batas model (`within`) |
| Cukup cepat untuk dunia kecil | JsonStore: 19.060 keadaan dan 466.224 langkah dalam 1,6 detik, build debug. Versi pertamanya (dengan bug): 140.470 keadaan, 3,1 juta langkah, 12 detik |
| Menemukan bug yang nyata | pesanan: kabar pembayaran yang datang setelah pesanan dibatalkan; JsonStore: entri yang datang tidak urut waktu, ringkasan yang basi sesudah entri lama dibuang, dan user lain yang bisa tahu koleksi mana yang ada |
| Menemukan pertanyaan produk | pesanan: member login dari dua browser yang masing-masing punya keranjang; sesudah diperbaiki, pemeriksa menemukan urutan kedua (pesanan lama sedang ditagih, lalu tagihannya gagal) yang tidak terduga |
| Perubahan dituntun compiler | menambah tiga konstruktor membuat compiler menunjuk tiga `switch` yang belum lengkap |
| Reducer akar | `sketch/order/src/App.hex`: satu `step` untuk semua session dan pesanan; pelaku dihitung dari session, bukan dikirim dari luar; 3.064 keadaan dalam 0,3 detik |
| Halaman spec dari model | tabel status kali aksi, diagram Mermaid dan arti tiap status dan aksi dihasilkan dari penjelajahan yang sama, dan dijaga `Test.golden` |
| Hasilnya sama dengan alat lain | contoh-mail (2026-12-03): untuk sepuluh bug, aturan yang dilanggar dan panjang jejak terpendeknya sama dengan tabel Quint dan Apalache-nya |
| Cukup cepat untuk model nyata | contoh-mail, build release: 35.754 keadaan sampai 10 langkah dalam 0,8 detik (Apalache 17,8 menit); seluruh 1.885.204 keadaan yang bisa dicapai dalam 101 detik |

Yang belum ada, dan di mana ia dikerjakan:

| Celah | Keadaan | Di rencana ini |
| --- | --- | --- |
| Pemeriksa di stdlib | kode tangan sekitar 100 baris per model | FV3–FV5 |
| Daftar aksi dan pelaku | ditulis tangan di file test | FV8 |
| Daftar aturan | array `(nama, fungsi)` ditulis tangan | FV7 |
| Larangan `_` di `step` | tidak ada yang memaksa; satu `\| _ => Error(...)` menelan semua kasus tepi tanpa ada yang memutuskan | FV10 |
| `step` harus murni | tidak ada yang memaksa (Hex tidak punya effects) | tetap konvensi: tidak dijaga (D267 (h)); FV11 batal |
| Keadaan yang sama harus sama persis | sudah terpenuhi: `Map` dan `Set` yang isinya sama adalah `==` dan ber-hash sama, apa pun urutan sisip dan riwayat hapusnya (diuji 2026-12-01). Array terurut di sketsa JsonStore tidak perlu | FV12 menjaganya dengan test |
| File test dan field `opaque` | compiler menolak `next.status` dari `Order.test.hex`, padahal stdlib §7 berkata file test melihat item privat modulnya; di sketsa aturannya terpaksa pindah ke modul produksi | D268, FV9 |
| Arti status dan aksi | fungsi `describeStatus` dengan `switch` lengkap; tempat alaminya doc comment pada konstruktor | D267 (j), FV13 |
| Perintah dan keluaran untuk mesin | tidak ada | FV13 |
| Dari model ke handler dan database | belum pernah dicoba | FV20 |
| Batas kedalaman dan saksi per langkah | ditambahkan dengan tangan di pemeriksa contoh-mail | D267 (k), (l); FV3 |
| Run yang dalam dengan build release | `hex test` membangun debug; contoh-mail memakai program tersendiri (`main.hex`) dengan `hex build --release` | D267 (o); FV7, FV13 |

## Kapan selesai

Rencana ini selesai kalau:

- **`Formal`** ada sebagai modul bawaan, dengan spec, doc comment dan
  contohnya, dan seperti `Test` hanya terlihat di file test;
- aturan yang dilanggar **menggagalkan `hex test`**, dengan jejak
  terpendek, dan laporan yang lolos **selalu mencetak batasnya** (berapa
  user, berapa keadaan), supaya "terverifikasi" tidak pernah muncul
  tanpa ukurannya;
- **`hex verify`** mencetak halaman spec sebuah model: aturan dan
  statusnya, tabel, diagram, batas; juga dalam bentuk untuk mesin;
- dua contoh di repo, pesanan dan JsonStore, masing-masing dipecah
  menjadi beberapa modul dengan satu reducer akar, lolos dengan kedua
  backend di macOS dan Linux, dan dijaga satu test e2e;
- satu perubahan produk yang nyata dikerjakan dari file perubahan sampai
  kode dengan skill `change` dan `apply`, tanpa aturan yang dilemahkan
  diam-diam.

Mode acak, pekerja paralel dan reduksi simetri (F4) bukan syarat selesai:
mereka dikerjakan saat ada model nyata yang terlalu lambat.

## Cara kerja

Aturan `CLAUDE.md` berlaku, ditambah:

- **Spec dulu.** Setiap nama di `Formal`, setiap awalan dan perintah
  ditulis di spec (FV2) dan diputuskan sebelum kodenya.
- **Sekecil mungkin.** Tanpa logika temporal, tanpa bahasa spec
  tersendiri, tanpa solver. Begitu itu masuk, orang produk tidak bisa
  lagi membaca aturannya, dan itu nilai utamanya.
- **Jujur soal jangkauan.** Ini pemeriksaan habis di dunia kecil, bukan
  bukti untuk semua ukuran. Kalimat itu ada di spec, di doc comment dan
  di setiap laporan.
- **Pertanyaan produk tidak dijawab alat atau AI.** Jejak yang
  menunjukkan kebijakan yang belum diputuskan dicatat sebagai
  pertanyaan, bukan ditambal supaya lolos. (Di sketsa pesanan,
  kebijakan keranjang ganda dipasang sementara supaya test lolos; itu
  contoh yang tidak boleh dilakukan skill.)
- **Yang menyentuh compiler atau stdlib** mengikuti aturan verifikasi
  milestone. `lib/*.hex` tertanam di `hex`, jadi `hex-cli` dibangun
  ulang sebelum mencoba.
- **Checkout bersama.** Commit hanya path sendiri.

## Keputusan

D267 dan D268 dijawab Damaera pada 2026-12-01 (FV1; lihat
`docs/decisions.md`), sesuai usulan kecuali (h):

| Keputusan | Isi | Tugas |
| --- | --- | --- |
| D267 (a) | `Formal` adalah modul bawaan di `lib/hex`, ditulis dalam Hex, hanya terlihat di file test | FV2–FV5 |
| D267 (b) | Nama `Formal`, `Formal.verify` (bukan `check`), dan sepuluh nama di bawah. Selalu dipanggil dengan nama modulnya, seperti `Test.equal`; tidak ada `verify` tanpa nama modul | FV2–FV5, FV8, FV15 |
| D267 (c) | Ditulis di file `.test.hex` dengan awalan nama `verify` (lihat (u)); `hex test` gerbangnya, `hex verify` halamannya | FV7, FV13 |
| D267 (d) | Empat jenis aturan: selalu benar, per langkah, bisa terjadi, tujuan masih bisa dicapai. Tanpa logika temporal | FV3, FV4, FV7 |
| D267 (e) | `Formal` hanya mengenal keadaan dan aksi: `step: ('s, 'a) => result<'s, 'e>`. Model yang punya efek memberi pasangan (keadaan, efek langkah terakhir) sebagai keadaannya | FV2, FV3 |
| D267 (f) | Tidak ada yang diputuskan: `Map` dan `Set` sudah dibandingkan menurut isinya | FV12 |
| D267 (g) | Larangan `_` di `step`: penanda, error compile; bentuknya di (v) | FV10 |
| D267 (h) | **Kemurnian `step` tidak dijaga** (berbeda dari usulan, yaitu aturan lapisan). Tetap konvensi; spec `Formal` menulis akibatnya | FV2; FV11 batal |
| D267 (i) | `~maxStates` dengan nilai bawaan; gagal kalau terlampaui; laporan selalu mencetak batasnya | FV3 |
| D267 (j) | Arti status dan aksi dari doc comment pada konstruktor variant; reference §1 berubah | FV2, FV13 |
| D267 (k) | `~maxDepth` di `Formal.verify`; run yang dibatasi lolos, dan laporannya berkata "setiap keadaan sampai N langkah" | FV2, FV3 |
| D267 (l) | Saksi per langkah: bentuk kedua dari "bisa terjadi", atas (sebelum, aksi, sesudah). Tetap empat jenis aturan | FV2, FV3, FV7 |
| D267 (m) | Konstruktor aksi yang tidak pernah diterima dilaporkan `verify` sebagai peringatan; tidak menggagalkan | FV3 |
| D267 (n) | `~maxStates` terlampaui tetap gagal, seperti (i); pesannya menyebut sampai kedalaman berapa semua keadaan sudah dicoba | FV3 |
| D267 (o) | `-release` di `hex test` dan `--release` di `hex verify`; bawaannya debug | FV7, FV13 |
| D267 (p) | Baris ringkasan `Formal` selalu tampil, juga untuk run yang lolos dan juga sesudah keluaran test yang lolos disembunyikan (stdlib §7, belum dibuat) | FV7 |
| D267 (q)–(t) | Pemain yang bisa diklik (F6): fase tersendiri, bukan syarat selesai; server yang memanggil `step` asli, halaman statis menyusul; `hex verify --play`; `mermaid.js` dari CDN, dengan tabel yang tetap bekerja tanpa itu | FV22–FV28 |
| D267 (u) | Hanya awalan `verify`: fungsi `verify...` bertipe `() => Formal.report<'s, 'a, 'e>`, dan runner yang menggagalkannya kalau laporannya punya masalah. Tidak ada awalan `rule` dan `reach`; aturan tetap daftar di `Formal.verify`. Mengubah (c) dan (d) | FV7 |
| D267 (v) | Larangan `_` ditandai pada tipe: `@noWildcard` pada `type status` dan `type action`. Di kode yang bukan file test, lengan `switch` tidak boleh menutup nilai tipe itu dengan `_`; nama pengikat tetap boleh. Mengubah kata "pada fungsi" di (g) | FV10 |
| D267 (w) | `hex verify` tahu status dari `Formal.verify`: `~status` dan `~title` yang boleh dikosongkan, diingat laporannya; `page`, `table`, `diagram` dan `paths` memakainya kalau tidak diberi yang lain. Tanpa `~status`, halamannya hanya aturan dan batas | FV13 |
| D267 (x) | Arti status dan aksi dari doc comment konstruktor ((j)) menyusul sesudah refleksi M7, bersama FV8 | FV13b |
| D267 (y) | Reducer akar memberi beberapa tampilan status lewat `~views: array<(string, 's => string)>` di `Formal.verify`; `~status` tetap untuk model satu mesin | FV27 |
| D267 (z) | Sebuah tampilan `~views` hanya menggambar perpindahannya sendiri: langkah yang mengubah statusnya, kolom dinamai dari rangkaian konstruktor aksi, kolom yang tidak pernah memindahkannya dibuang; `~status` dan `Formal.table`/`diagram`/`paths` tidak berubah | FV27b |
| D268 | File test membaca field dan konstruktor tipe `opaque` modulnya; compiler diubah | FV9 |

(k) sampai (o) dijawab 2026-12-04, sesudah percobaan contoh-mail,
semuanya sesuai usulan. (p) ditemukan saat FV3; ia dan (u) dijawab
2026-12-04 ("Ya, verify dulu"), sesudah dua contoh ditulis.

Isi `Formal` (D267 (b)):

| Nama | Gunanya | Fase |
| --- | --- | --- |
| `Formal.verify` | mencoba habis setiap keadaan yang bisa dicapai dalam batas; mengembalikan `Formal.report` | F1 |
| `Formal.replay` | menjalankan satu urutan aksi yang ditulis tangan; keadaan akhir atau penolakan pertama | F1 |
| `Formal.problems` | pelanggaran, masing-masing dengan aturan dan jejak terpendeknya | F1 |
| `Formal.bounds` | batas yang dipakai dan jumlah keadaan | F1 |
| `Formal.table` | tabel status kali aksi | F1 |
| `Formal.diagram` | diagram Mermaid dari perpindahan yang benar-benar terjadi | F1 |
| `Formal.page` | halaman spec utuh | F1 |
| `Formal.paths` | urutan aksi yang melewati setiap perpindahan paling tidak sekali | F1 |
| `Formal.values` | semua nilai sebuah tipe, dengan domain kecil untuk `int` dan `string` | F2 |
| `Formal.sample` | urutan aksi acak dengan benih tetap, jejak yang gagal dikecilkan | F4 |

Argumen `verify`, bukan fungsi tersendiri: `~within` (batas model),
`~maxStates`, `~maxDepth` (D267 (k)), `~canon` (merapikan keadaan
sebelum dibandingkan), dan
aturannya selama awalan nama belum dikenali `hex test`.

Sengaja tidak ada: operator temporal, penggabung mesin (reducer akar
adalah `step` biasa), dan apa pun soal penyimpanan atau HTTP.

## Bentuk model

Yang dipakai kedua sketsa, dan yang akan ditulis FV2 sebagai konvensi:

- **Satu modul per konsep** (`Session`, `Order`, `Billing`, `Trail`),
  masing-masing dengan `t` (opaque), `action`, `error`, `step` dan
  aturannya, diperiksa sendiri dengan dunia kecilnya sendiri.
- **Satu reducer akar** (`App`) per database: keadaannya gabungan semua
  modul, aksinya variant bersarang, dan `step`-nya hanya meneruskan dan
  menangani hal lintas modul. Aturan lintas modul diperiksa di sini,
  dengan dunia yang lebih miskin dari dunia lokal.
- **Pelaku dihitung, tidak dikirim.** `App.step` menerima dari mana
  aksinya datang (`Browser(session)`, `ApiKey(token)`, `System`,
  `Provider`) dan menghitung pelakunya dari keadaan session.
- **Modul tidak saling membaca.** Yang dibutuhkan dari modul lain
  diberikan reducer akar sebagai parameter (batas paket dari `Billing`
  ke `Trail`).
- **`step` murni dan lengkap.** Tanpa io dan tanpa `_` atas pasangan
  keadaan dan aksi. Yang kedua dijaga compiler (FV10); yang pertama
  hanya konvensi (D267 (h)): kalau `step` membaca jam, database atau
  jaringan, hasil `verify` tidak berlaku untuk produksi, dan tidak ada
  alat yang memberi tahu.
- **Efek dikembalikan, tidak dijalankan.** `step` mengembalikan keadaan
  baru dan daftar yang harus dikerjakan lapisan luar (`Charge(100)`,
  `PayBack(100)`); jawaban dari luar masuk sebagai aksi
  (`PaymentConfirmed`, `PaymentFailed`). `Formal` tidak mengenal efek
  (D267 (e)): model seperti itu memberi pasangan (keadaan, efek langkah
  terakhir) sebagai keadaannya, dan aturan atas efek adalah aturan
  biasa atas pasangan itu.
- **Waktu dan nilai acak masuk sebagai data.** `step` tidak membaca jam
  dan tidak mengundi. Jam adalah bagian dari keadaan atau dari aksi, dan
  hasil undian (gacha, kupon acak) dibawa aksinya, misalnya
  `Pull(user, roll)`: lapisan luar yang mengundi, lalu mengirim aksinya.
  Pemeriksa mencoba setiap hasil undian yang mungkin, jadi yang
  diperiksa adalah apa yang bisa terjadi, bukan peluangnya. Peluang
  (tabel bobot berjumlah 100%, laju yang dijanjikan) adalah test biasa
  atas tabelnya, bukan urusan `Formal.verify`.
- **Penolakan adalah bagian dari spec:** `Error(alasan)` dengan variant,
  bukan string, dan muncul di tabel.
- **Tiga jenis aturan:** selalu benar, bisa terjadi, dan selalu masih
  bisa selesai; ditambah aturan per langkah (untuk hak akses).

## Tugas

### F0. Keputusan

- [x] **FV1: D267 dan D268 dijawab.** Sekali tanya dengan usulannya.
  Tidak ada kode. Cek: status kedua entri dan tabel di atas diperbarui;
  tugas yang bentuknya berubah karena jawabannya ditulis ulang di sini.

  Catatan hasil (2026-12-01): sepuluh pertanyaan, sembilan dijawab
  sesuai usulan. Yang berbeda: (h), kemurnian `step` tidak dijaga, jadi
  FV11 batal. (e) ditanyakan dua kali: jawaban pertama adalah pertanyaan
  balik ("efek itu contohnya gimana"), dan dijawab sesudah contoh dari
  sketsa pesanan. (f) tidak jadi ditanyakan: sebelum bertanya diuji
  dulu, dan `Map` serta `Set` ternyata sudah dibandingkan menurut isinya
  (dugaan sebaliknya di sketsa JsonStore salah). D268: penolakannya
  tampak kebetulan, dari `hidden_fields` di `check.rs` yang
  membandingkan file. Tidak ada kode yang diubah.

### F1. `Formal` tanpa perubahan compiler

- [x] **FV2: Spec.** Bagian baru di stdlib §7 untuk `Formal`: delapan
  nama fase F1 dengan signature-nya, tipe `Formal.report`, arti "dalam
  batas", dan konvensi di "Bentuk model". Baris di overview (tabel
  tooling) dan di tabel modul bawaan. Cek: `corpus.rs` mem-parse
  contohnya.

  Catatan hasil (2026-12-04): bagian "Formal models" di stdlib §7,
  baris `Formal` di tabel modul §6 dan baris `hex verify` di overview
  (ditandai belum dibuat). Berbeda dari rencana: hanya tiga nama FV3
  yang punya signature; lima nama FV5 disebut dengan gunanya dan
  "signature-nya datang bersama mereka", supaya tidak menebak.
  Signature `verify` ada di blok polos, bukan `rescript`, karena tipe
  fungsi di Hex tidak bisa membawa argumen berlabel; tipe dan contohnya
  di-parse `corpus.rs`.
- [x] **FV3: `Formal.verify`, `problems`, `bounds`.** `lib/hex/Formal.hex`
  dari `sketch/jsonstore/src/Check.hex`: jelajah lebar dulu, jejak
  terpendek, aturan selalu benar, per langkah dan bisa dicapai,
  `~within`, `~maxStates` (gagal dengan pesan "kecilkan dunianya" kalau
  terlampaui), `~canon`. Panic di dalam `step` atau aturan dilaporkan
  sebagai pelanggaran dengan jejaknya. Hanya terlihat di file test,
  seperti `Test` (D136). Cek: test atas satu mesin kecil yang benar dan
  satu yang sengaja salah per jenis aturan; snapshot teks laporannya;
  doc comment dengan contoh. Satu run melaporkan setiap aturan yang
  dilanggar, masing-masing dengan jejak terpendeknya sendiri (matriks
  bug contoh-mail bergantung pada itu). Dari D267 (k) sampai (n):
  `~maxDepth`, dengan laporan "setiap keadaan sampai N langkah"; saksi
  per langkah; peringatan untuk konstruktor aksi yang tidak pernah
  diterima; dan pesan `~maxStates` yang menyebut kedalaman yang sudah
  habis dicoba. Cek tambahan: satu test per butir itu.

  Catatan hasil (2026-12-04; ditulis subagent Opus, sekitar 280 ribu
  token, lalu dibaca dan dijalankan ulang di sesi ini):
  - **Isi:** `lib/hex/Formal.hex` (sekitar 790 baris), `Formal` di
    `TEST_MODULES` (`resolve.rs`) dan di daftar modul bawaan
    (`stdlib.rs`), test `crates/hex-cli/tests/formal.rs` (paket pintu
    dengan 10 test Hex, dan snapshot teks laporannya) dan
    `formal_is_only_in_test_files` di `hex-types`.
  - **Signature:** `~init`, `~actions`, `~step` wajib; `~always`,
    `~moves`, `~reach`, `~reachMove`, `~within`, `~maxStates` (bawaan
    1.000.000), `~maxDepth` dan `~canon` boleh dilewati. Aturan per
    langkah dan saksinya menerima `(sebelum, aksi, result)`, jadi
    langkah yang ditolak ikut dilihat (D267 (d)). Nama-nama argumen itu
    dan nilai bawaan `~maxStates` dipilih di sesi ini, bukan diputuskan
    Damaera.
  - **Cocok dengan pemeriksa tulisan tangan** (salinan di luar repo,
    dijalankan ulang): JsonStore 19.060 keadaan dan 466.224 langkah;
    contoh-mail sampai 10 langkah 35.754 keadaan dan 1.290.338 langkah,
    12 aturan berlaku, 45 saksi tercapai; B1 terpendek 3 dan B10
    terpendek 2, dengan himpunan aturan yang sama.
  - **Kecepatan** (angka subagent, tidak diukur ulang): contoh-mail 10
    langkah, debug 3,05 detik (tulisan tangan 3,23); `hex test -release`
    0,45 detik (tulisan tangan 0,33). Selisih release-nya dari saksi
    per langkah yang sekarang melihat langkah yang ditolak juga.
    JsonStore sama cepat. `Array.entries` di putaran panas membuat satu
    tuple per isi; putaran berindeks 1,6 kali lebih cepat.
  - **Panic:** seluruh pencarian dicoba dulu di satu task
    (`Task.isolate`); hanya kalau ia panic, pencarian diulang dengan
    tiap keadaan di task sendiri. Run tanpa panic tidak membayar apa-apa.
  - **Yang ditambah dari desain:** `problem` punya field `message`
    (teks utuh dengan jejak bernomor); `report` punya tiga parameter
    tipe (`'s`, `'a`, `'e`).
  - **Nama yang sama di `~always` dan `~moves` adalah satu aturan,**
    dilaporkan sekali (contoh-mail memakainya untuk `privacy` dan
    `freeLimitsHold`). Versi subagent menutup kedua bagian begitu salah
    satunya dilanggar, sehingga jejaknya bisa satu langkah lebih panjang
    dari yang terpendek; dibetulkan di sesi ini (kedua bagian diperiksa
    terpisah, yang lebih pendek dilaporkan), dengan test-nya.
  - **Test tidak gagal sendiri.** `verify` mencetak laporannya, tetapi
    test gagal lewat `Test.equal(Formal.problems(r), [])`; test yang
    lupa baris itu lolos. Sengaja: matriks bug butuh laporan yang
    berisi pelanggaran tanpa menggagalkan. FV7 yang menutupnya.
  - **Contoh di doc comment tidak dijalankan** (`hex ignore`), seperti
    `Test`, `Bench` dan `Fuzz`: contoh di doc comment bukan file test,
    jadi tidak boleh menyebut `Formal`.
  - **Terbuka:** D267 (p), di bawah.
- [x] **FV4: Aturan "selalu masih bisa selesai".** Dari setiap keadaan
  yang dicapai, keadaan tujuan masih bisa dicapai (satu penelusuran
  mundur atas graf yang sudah ada). Cek: mesin dengan satu keadaan
  buntu dilaporkan dengan jejak ke keadaan itu.

  Catatan hasil (2026-12-04; subagent Opus, lalu dibaca dan dijalankan
  ulang di sesi ini):
  - **Bentuknya** argumen `~alwaysReach` di `Formal.verify`, dan
    konstruktor `AlwaysReach` di `Formal.kind`. Nama argumennya dipilih
    di sesi ini.
  - **Graf tidak disimpan.** `verify` tetap menyimpan satu induk per
    keadaan; `~alwaysReach` dan pembaca FV5 menjalankan `step` sekali
    lagi di setiap keadaan yang dilanjutkan. Run tanpa keduanya tidak
    membayar apa-apa: JsonStore 1,2 detik sebelum dan sesudah (debug).
    Dua aturan `~alwaysReach` di JsonStore menambah sekitar 0,5 detik.
  - **Di dalam batas, aturannya hanya melapor kalau pasti.** Keadaan
    yang tidak dilanjutkan (di luar `~within`, di `~maxDepth`, atau
    sesudah `~maxStates`) dianggap masih bisa mencapai tujuan. Akibatnya
    aturan ini lemah di bawah `~within`: di JsonStore "bisa dikosongkan"
    lolos hanya karena setiap keadaan bisa mencapai batas jam, yang
    tidak dilanjutkan. Kalimat sarannya masuk dokumen rujukan (FV17):
    pakai `~canon`, atau `~within` yang tepinya memang tujuan.
  - **Nama yang sama dengan aturan di `~always` atau `~moves`** tetap
    aturan tersendiri.
  - Sketsa pesanan ternyata tidak punya aturan jenis ini. Dua
    ditambahkan di salinannya: "bisa selesai" berlaku, dan "bisa dikirim
    atau dikembalikan uangnya" dilanggar sesudah satu langkah (`Cancel`),
    seperti seharusnya.
- [x] **FV5: `Formal.replay`, `table`, `diagram`, `page`, `paths`.**
  Semuanya mengembalikan teks atau data, jadi bisa masuk `Test.golden`.
  Cek: golden untuk mesin contoh; `paths` melewati setiap perpindahan.

  Catatan hasil (2026-12-04; subagent Opus untuk FV4 dan FV5 sekitar
  233 ribu token; lalu dibaca dan dijalankan ulang di sesi ini):
  - **`~status`** (wajib di `table`, `diagram`, `paths` dan `page`)
    menamai status sebuah keadaan. Satu perpindahan adalah (status
    sebelum, konstruktor aksi, status sesudah), untuk langkah yang
    diterima. Graf yang sama bisa digambar dari sudut mana pun dengan
    `~status` yang lain, jadi diagram `App` tidak harus satu graf besar.
  - **`replay`** mengembalikan keadaan akhir atau `Formal.rejection`
    (`at`, `state`, `action`, `error`); tidak butuh laporan.
  - **`table`**: Markdown, baris per status, kolom per konstruktor aksi,
    sel berisi setiap hasil yang terjadi (`to S`, `rejected: E`,
    `panicked`) disambung `or`. **`diagram`**: Mermaid
    `stateDiagram-v2`, satu panah per pasangan status, `--> [*]` untuk
    status yang tidak ditinggalkan langkah mana pun; `~label` mengganti
    teks aksinya. **`page`**: judul, batas, tabel aturan dan saksi,
    peringatan, pelanggaran, tabel, diagram.
  - **`paths`**: jejak terpendek ke keadaan pertama yang punya
    perpindahan belum dilewati, lalu terus lewat perpindahan yang belum
    dilewati selama ada. Hanya langkah yang diterima. Sketsa pesanan: 7
    urutan, panjang 2 sampai 5.
  - **Run yang tidak habis berkata begitu:** kalimat di bawah tabel,
    komentar `%%` di diagram, paragraf tebal di halaman.
  - **Cocok dengan golden tulisan tangan sketsa pesanan** (salinan di
    luar repo, dijalankan ulang): 8 status yang sama dan urutannya,
    panah yang sama, `[*] --> Cart`, `Shipped --> [*]` dan `Refunded -->
    [*]`. Bedanya: teks berbahasa Inggris; satu panah per pasangan
    status; kolomnya `Claim`, bukan `Claim(1)`; dan arti status belum
    ada (FV13).
  - **Tabelnya masih berisik kalau pelaku ada di dalam aksi.** Sketsa
    menyembunyikan `NotAllowed`; `Formal` tidak tahu penolakan mana yang
    berarti "tidak berhak", jadi hampir setiap sel memuatnya ("rejected:
    NotAllowed or rejected: Closed"). Perlu jalan keluar sebelum
    contohnya jadi resmi (FV6): misalnya tabel per pelaku, atau
    penolakan dikelompokkan di dalam sel.
  - **Biaya pembaca** di JsonStore (19.060 keadaan, debug): `table` dan
    `paths` masing-masing menambah sekitar 1 detik, sebagian besar untuk
    teks `Show` dari 450 ribu penolakan.
  - **Gesekan:** pelaku sebagai tuple `(pelaku, aksi)` tidak punya
    konstruktor di teks `Show`-nya, jadi salinan sketsa memakai satu
    konstruktor per aksi yang membawa pelakunya. `hex fmt` menolak baris
    yang dimulai dengan bilangan negatif dalam kurung, `(-2)`, dengan
    "formatting would change the program"; bug formatter, belum dicatat
    di tempat lain. File test adalah bagian modulnya, jadi test yang
    memakai modul lain yang memakai modul itu membuat lingkaran.
- [x] **FV6: Contoh.** `examples/formal/order/` dan
  `examples/formal/jsonstore/` dari kedua sketsa, memakai `Formal`
  sebagai ganti pemeriksa tulisan tangan. JsonStore dipecah menjadi
  `Session`, `ApiKey`, `Billing`, `Trail` dan `App`. Pertanyaan produk
  yang ditemukan (keranjang ganda; downgrade dengan koleksi lebih)
  ditulis sebagai pertanyaan di contohnya, tidak diputuskan diam-diam.
  Cek: test e2e yang menjalankan `hex test` di keduanya dengan kedua
  backend. Model contoh-mail ada di luar repo ini dan memakai salinan
  pemeriksa tulisan tangan; ia calon pertama untuk pindah ke `Formal`,
  dan angka-angkanya pembanding untuk FV3.

  Catatan hasil (2026-12-04; subagent Opus, sekitar 277 ribu token;
  lalu contohnya dibaca dan dijalankan ulang di sesi ini):
  - **`examples/formal/order/`**: `Actor`, `Session`, `Order` dan
    reducer akar `App`, dengan `README.md`, `QUESTIONS.md` dan dua file
    perubahan di `changes/`. Dunia: `Session` 3 keadaan, `Order` 12
    keadaan dan 672 langkah, `App` 3.064 keadaan (sama dengan sketsa)
    dan 208.352 langkah; tidak ada yang butuh `~within`. Keempat jenis
    aturan dipakai, `~alwaysReach` untuk "pesanan masih bisa berakhir".
    `hex test`: 8 test dalam 0,4 detik. Halaman spec-nya file golden
    (`Order.spec.golden`), dengan satu tabel per pelaku; diagramnya
    punya 8 status dan 17 panah yang sama dengan golden sketsa.
  - **`examples/formal/jsonstore/`**: dipecah menjadi `Session`,
    `ApiKey`, `Billing`, `Trail` dan `App`. `Trail` menerima batas
    paket sebagai parameter; modul tidak saling membaca. Dunia: `Trail`
    19.060 keadaan (sama dengan sketsa), `App` 6.144 keadaan dan
    184.320 langkah. `hex test`: 11 test dalam 1,25 detik.
  - **Tiga bug sketsa dijaga test,** dan masing-masing dipasang lagi di
    salinan untuk melihat contohnya gagal dengan jejak (angka subagent):
    entri tidak urut waktu (4 langkah), ringkasan basi sesudah `Sweep`
    (5 langkah), dan orang lain tahu koleksi mana yang ada (1 langkah
    di `Trail`, 2 di `App`).
  - **Empat pertanyaan produk ditulis sebagai pertanyaan,** masing-
    masing dengan jejak dan test yang mencatat apa yang dilakukan model
    sekarang: keranjang ganda saat member login dari dua browser;
    pesanan lama yang sedang ditagih saat login kedua; downgrade dengan
    koleksi melebihi batas paket gratis; dan satu yang baru ditemukan
    saat memodelkan, apakah kuota menghitung entri yang disimpan atau
    entri yang pernah dicatat.
  - **Dua perubahan di `Formal.table`** untuk tabel yang terbaca: sel
    mengelompokkan hasilnya (`to S; rejected: A, B`, penolakan diurut
    menurut teksnya), dan `~only` di `table` dan `diagram` menyaring
    aksi, dipakai untuk satu tabel per pelaku. `page` tidak menerima
    `~only`.
  - **Supaya ada satu kolom per aksi, pelaku pindah ke dalam aksi**
    (`Checkout(Actor.t)`); `App` punya tipe permintaan tanpa pelaku dan
    menghitung pelakunya dari session, seperti di "Bentuk model".
  - **`~alwaysReach` di bawah `~within` kosong artinya di JsonStore,**
    jadi "pengguna selalu bisa menghapus datanya" diperiksa di dunia
    tersendiri yang terbatas tanpa `~within` (jam berhenti di 2).
  - **`~maxStates` bawaan terlalu besar untuk bug yang meledakkan
    keadaan:** dengan bug `Sweep` dipasang, run-nya 65 detik sampai
    kena 1 juta keadaan; dengan `~maxStates=50000` gagal dalam 2 detik.
    Contohnya memakai 50.000. Nilai bawaannya layak ditinjau.
  - **Aturan yang membaca field `opaque` masih di modul model** (D268),
    dengan komentar bahwa FV9 memindahkannya.
  - **Test e2e** `formal_examples_pass_with_both_backends` menjalankan
    `hex test` dan `hex test -release` di kedua contoh. `sketch/`
    dihapus.
  - **Gesekan:** `hex fmt` menaruh lambda di dalam daftar aturan pada
    satu baris sampai 116 kolom, jadi aturan ditulis sebagai fungsi
    bernama; model yang punya efek butuh beberapa baris pasangan
    (keadaan, efek) dan `~canon` di tiap file test.

### F2. Bantuan compiler

- [x] **FV7: Awalan `verify` di `hex test`** (D267 (c), (p), (u)).
  Fungsi `verify...` di file test bertipe `() => Formal.report<'s, 'a,
  'e>`; runner yang menggagalkannya kalau laporannya punya masalah, jadi
  test yang lupa `Test.equal(Formal.problems(report), [])` tidak lagi
  lolos, dan baris ringkasannya selalu tampil. Tanpa awalan `rule` dan
  `reach`. Sejalan dengan `test`, `bench`, `fuzz` dan `example`. Cek:
  test runner; pesan untuk signature yang salah. `hex test -release`
  menjadi resmi (D267 (o)): masuk bantuan dan spec.

  Catatan hasil (2026-12-04; subagent Opus, sekitar 198 ribu token;
  perubahannya dibaca dan test-nya dijalankan ulang di sesi ini):
  - **Cara kerjanya:** resolver mengumpulkan fungsi `verify...` di file
    test (`Resolution.verifies`, aturan awalan yang sama dengan `test`),
    checker memeriksa tipenya (`verify_signature`), dan codegen
    mendaftarkannya lewat `Formal.registerVerify`, yang membungkusnya
    menjadi test biasa: gagal kalau `problems` tidak kosong. Jadi
    `-run`, `-v`, `-cover`, `-release`, panic dan cek `Test` di dalamnya
    berlaku seperti test.
  - **Yang dicetak saat gagal:** masalahnya tidak diulang; satu baris di
    tempat nama fungsinya, `the report has 3 problems, printed above:
    rule "..", rule ".." and witness ".."`.
  - **Tipe yang salah** adalah error compile di nama fungsinya, dengan
    saran: akhiri dengan laporannya, atau ganti namanya kalau ia hanya
    fungsi bantu. Tipe di laporan yang tidak ditentukan apa pun (error
    dari `step` yang tidak pernah menolak) menjadi `unit`, seperti di
    dalam test.
  - **(p):** hari ini tidak ada yang menyembunyikan keluaran test yang
    lolos, jadi ini kalimat di spec saja; yang membuat penyembunyian itu
    nanti harus mengecualikan baris `Formal.verify`.
  - **`pub(package)`:** `Formal.registerVerify`, `Test.registerUnit` dan
    `Test.failAt` dipanggil compiler dan antar modul stdlib, jadi
    `pub(package)`. Completion tadinya menawarkan item `pub(package)`
    stdlib (`Fs.stat` dan lain-lain); sekarang tidak.
  - **Contoh:** fungsi bantu `verify` di kedua contoh diganti namanya
    menjadi `verifyRulesHold...` dan test yang hanya membandingkan
    `problems` dihapus. Jumlah test (8 dan 11), golden dan baris
    ringkasannya tidak berubah. Yang tetap test: yang memakai
    `Formal.replay` dan yang memang mengharapkan masalah.
  - **Akibat:** fungsi bantu bernama persis `verify` di file test
    sekarang pemeriksaan model (dicatat di D267 (u)). Dengan `-v`,
    pemeriksaan model didaftar sesudah semua `test...`, bukan menurut
    urutan di file.
- [x] **FV8: `Formal.values`.** Semua nilai kecil sebuah tipe, di atas
  mesin yang sudah membuat nilai dari tipe untuk `Fuzz` (D124); isi
  seperti `int` dan `string` diberi domainnya oleh pemanggil. Kalau
  bentuknya derive, ia mengikuti aturan derive (D150–D152) dan boleh
  menunggu M7 (D112). Cek: variant bersarang, record, `option`.
  Kebutuhannya nyata: di contoh-mail 21 aksi Quint menjadi 74 aksi
  konkret yang didaftar dengan tangan.

  Catatan hasil (2026-12-09; sketsa oleh subagent Opus, sekitar 136
  ribu token dan 8 menit; implementasi oleh subagent Opus, sekitar 186
  ribu token dan 28 menit, sebagian besar menunggu build sesudah
  `target/` terhapus; kodenya dibaca dan test-nya dijalankan di sesi
  ini):
  - **Bentuknya derive dalam Hex, bukan mesin `Fuzz`** (D267 (ah),
    (ai), dijawab Damaera 2026-12-09). F1 M7 (T406–T412) masuk ke `main`
    hari itu juga, jadi FV8 tidak menunggu lagi. Sketsanya menunjukkan
    derive itu bisa ditulis tanpa perubahan compiler; yang tidak ia
    punya adalah tempat (`Formal` hanya ada di file test, dan
    `@deriving` harus di deklarasi tipe), jadi trait-nya di modul inti.
  - **`lib/core/Values.hex`** (modul inti baru): `domain = {ints,
    strings}`; trait `Values` dengan `count` dan `nth` atas
    `Type.t<self>`; impl untuk `bool`, `int`, `string` dan `option`;
    `derive Values for record` dan `for variant` (hitungan per field
    dari `Fields.list`, indeks kombinasi dibaca sebagai basis campuran,
    nilai dibangun `Fields.build`); dan `Values.all(~ints, ~strings)`,
    yang tipenya datang dari anotasi pemanggil. Urutan: konstruktor
    seperti dideklarasikan, field pertama berubah paling lambat. Linear
    (versi pertama sketsa, yang mengambil `values` tiap field per
    kombinasi, kuadratik: 598 ms untuk 3000 nilai bersarang). `int` atau
    `string` yang dibutuhkan dengan daftar kosong panic dengan pesan
    yang mengatakan apa yang harus diberi, supaya tidak ada konstruktor
    yang hilang diam-diam. Compiler hanya mendaftarkan modulnya
    (`stdlib.rs`, `resolve.rs`).
  - **`Formal.values(~ints, ~strings)`** di `lib/hex/Formal.hex`: satu
    baris yang memanggil `Values.all`.
  - **Spec:** stdlib §3 (baris `Values`), §7 (tanda tangan dan butir
    "The world by its type"), reference §8 (baris `@deriving(Values)`).
  - **Contoh `order` memakainya:** `orderRequest` mendapat
    `@deriving(Values)`, dan tujuh permintaan pesanan di dunianya
    datang dari `Formal.values()`. Dunia yang sama (68 aksi, urutan
    sama): baris ringkasan `hex test` sama persis dan tidak ada golden
    yang berubah. File perubahan `spec/archive/004-the-world-is-listed-
    by-the-type.md` (butir `World:`, tidak ada yang bertambah atau
    hilang).
  - **Test:** e2e `values_lists_every_small_value_of_a_type` (9 test:
    varian bersarang, payload posisi dan record, record, `option`,
    field opsional, tipe modul lain, generik, `opaque`),
    `values_with_an_empty_list_panics_with_what_to_pass` (status 101,
    snapshot), `values_needs_the_derive_on_every_type_inside` (snapshot
    error compile), dan `formal_values_gives_the_world_the_list_by_hand_gives`
    di `formal.rs` (baris ringkasan sama dengan daftar tangan). Tiga
    snapshot bergeser hanya oleh nomor baris `Formal.hex`, daftar modul
    inti yang dimuat, dan halaman `std/Values` di situs dokumentasi.
  - **Skill:** `reference.md` §2 (Bounds) dan `model.md` menyebut
    `Formal.values`.
  - **Batas dan temuan:** (1) domain hanya menurut tipe; tempat yang
    butuh nilai lain disusun dengan tangan, dan konstruktor tipe luar
    yang ditulis tangan tetap bisa terlupa. (2) Tiap tipe di dalamnya
    butuh `@deriving(Values)` sendiri; error-nya menunjuk payload dan
    menyarankannya. (3) Dari luar modulnya trait itu ditulis
    `Values.Values`. (4) File test tidak boleh menulis `impl` untuk tipe
    modulnya, juga untuk trait yang dideklarasikan di file test itu
    sendiri ("this `impl` is in neither the module of ... nor of ...");
    tampaknya bug di cek koherensi (`check.rs`), belum ditelusuri.
    (5) `to` tidak bisa jadi nama field (kata kunci).
  - **Cek sebelum commit:** macOS `cargo test` penuh berhenti di
    `e2e` dengan dua gagal: `hex_doc_json_writes_one_file_with_the_modules_of_the_html`
    (tes itu belum mengenal jenis item `derive` dari T411, dan `Values`
    adalah derive `pub` pertama di stdlib; daftar jenisnya ditambah) dan
    `a_long_literal_of_constants_builds_in_seconds` (tes waktu, mesin
    sedang dipakai sesi lain; diulang sendiri, lolos di debug dan
    release). Sisanya dijalankan sesudah itu: target `hex-cli` yang lain
    dan semua crate lain, 961 lolos dan 1 gagal:
    `every_source_file_parses_without_an_error_node` (grammar
    tree-sitter) pada `lib/hex/PageTest.hex` baris 1468, file dari T424,
    bukan dari tugas ini; tidak diperbaiki di sini. `cargo fmt` dan
    `cargo clippy` bersih. Tidak ada perubahan runtime atau codegen.
- [x] **FV9: File test dan field `opaque`** (D268). Sesudah ini aturan
  pindah dari modul produksi ke file test di kedua contoh.

  Catatan hasil (2026-12-04; subagent Opus untuk FV9 dan FV12, sekitar
  197 ribu token; perubahannya dibaca dan test-nya dijalankan ulang di
  sesi ini):
  - **Sebabnya seperti dugaan:** `hidden_fields` di `check.rs`
    membandingkan file. Sekarang `sees_inside` menerima file itu
    sendiri atau file test modulnya. Yang berubah: membaca field,
    membuat dan memperbarui record, pola record, dan spread tipe.
    Konstruktor variant `opaque` ternyata sudah terlihat dari file test.
    File test modul lain dan kode biasa tetap ditolak dengan pesan yang
    sama (snapshot `a_test_file_sees_inside_its_modules_opaque_types`).
  - **Spec:** satu kalimat di reference §9 dan di stdlib §7.
  - **Contoh:** aturan pindah ke file test (`Order`, `App`, `ApiKey`,
    `Trail`), dan pembaca yang hanya dipakai test dihapus. Jumlah
    keadaan dan langkah sama persis, dan tidak ada golden yang berubah.
  - **Belum:** alias `opaque` (`pub opaque type id = int`) tetap tipe
    tersendiri di file test modulnya; D268 hanya menyebut field dan
    konstruktor. Dan **editor masih menandai error:** `hex lsp`
    memeriksa file test sendirian, jadi item privat modulnya, field
    `opaque` pun, ditolak di editor walaupun `hex test` lolos. Celah itu
    sudah ada sebelum ini dan berlaku untuk semua item privat; calon
    tugas tersendiri, belum dicatat di rencana lain.
- [x] **FV10: Larangan `_` di `step`** (D267 (g), (v)): atribut
  `@noWildcard` pada tipe variant. Di kode yang bukan file test, lengan
  `switch` tidak boleh menutup nilai tipe itu dengan `_`, juga `_` atas
  tuple yang memuatnya; nama pengikat tetap boleh. Cek: snapshot pesan
  error yang menyebut konstruktor yang tertelan wildcard; kedua contoh
  menandai `status` dan `action`-nya.

  Catatan hasil (2026-12-04; subagent Opus, sekitar 216 ribu token;
  perubahannya dibaca dan test-nya dijalankan ulang di sesi ini):
  - **Aturannya:** setiap `_` di lengan `switch` dinilai dari tipenya
    sendiri: error kalau tipenya variant yang ditandai, atau tuple yang
    memuatnya di kedalaman tuple mana pun. Berlaku di kedalaman pola
    mana pun, jadi `Some(_)` atas `option<status>` dan `{status: _}`
    juga error; field record yang tidak disebut bukan `_`. Tipe dibaca
    di akhir pemeriksaan, sesudah inferensi selesai. File `.test.hex`
    dikecualikan; kode hasil derive tidak lewat checker.
  - **Konstruktor yang tertelan dihitung tepat**, dengan mesin
    kelengkapan `switch` yang sudah ada: konstruktor yang, ditulis di
    tempat `_` itu, masih cocok dengan nilai yang belum ditangkap lengan
    sebelumnya. Pesannya menyebutnya dan menyarankan tulisannya
    (`Cancel(_) | Expire`); `_` yang tidak tercapai mendapat pesan
    sendiri ("nothing reaches this `_` now, but a constructor added
    later would").
  - **Dipertajam:** variant `opaque` yang ditandai hanya dijaga di
    tempat konstruktornya bisa ditulis; atribut ini pada record, alias,
    `let`, konstruktor atau field adalah error dengan saran.
  - **Contoh:** `status` dan `action` tiap modul ditandai, juga
    `request` dan `orderRequest` di `App` (bukan `Actor.t` dan bukan
    tipe error). Dua tempat gagal dan sekarang menyebut konstruktornya:
    `App.step` di `order` (`System(InSession(_))`), yang memunculkan
    pertanyaan produk baru, "bolehkah sistem mengakhiri sesi?"
    (`QUESTIONS.md` nomor 3); dan `App.fromBrowser` di `jsonstore`, yang
    sekarang memutuskan per permintaan apakah ia butuh login. Jumlah
    keadaan, langkah, test dan golden tidak berubah.
  - **Dua celah, dijawab 2026-12-04:** nama pengikat yang tidak dipakai
    di penjaga atau badan lengannya (`| other => Error(Nope)`, `|
    _other =>`) dihitung sebagai `_`; nama yang dipakai tetap boleh.
    `let ... else` atas tipe yang ditandai dibiarkan tidak diperiksa.
  - **Gesekan:** `hex fmt` memecah pola-atau yang panjang dengan buruk
    (`NewCollection(\n _,\n )`).
- **FV11: batal** (D267 (h), 2026-12-01). Tadinya aturan lapisan untuk
  paket pengguna: modul model tidak boleh menyebut modul io. Kemurnian
  `step` tetap konvensi, ditulis di spec (FV2) dan di dokumen rujukan
  (FV17).
- [x] **FV12: Kesetaraan keadaan** (D267 (f)). Sudah diuji dengan
  tangan (2026-12-01): dua `Map` atau `Set` yang isinya sama tetapi
  urutan sisip atau riwayat hapusnya berbeda adalah `==` dan ditemukan
  di `Set` yang sama. Tugasnya tinggal test yang menjaga sifat itu,
  karena `Formal.verify` bergantung padanya, dan kalimatnya di spec.

  Catatan hasil (2026-12-04): test e2e
  `maps_and_sets_are_equal_by_their_contents`, yang juga jalan dengan
  build release: urutan sisip berbeda, riwayat sisip lalu hapus,
  tumbuh sampai 5.000 kunci lalu turun ke 3, dan `Map` di dalam `Set`,
  `Set` di dalam `Map` serta record yang memuat keduanya. Untuk tiap
  pasangan: `==` dua arah, hash sama, satu anggota `Set`, dan ditemukan
  sebagai kunci `Map`. Semuanya benar. Kalimatnya masuk baris `Map`
  dan `Set` di stdlib §3.

### F3. Perintah

- [x] **FV13: `hex verify [Modul]`** (D267 (c), (w)). Menjalankan
  fungsi `verify...` yang sama dengan `hex test`, tetapi keluarannya
  dokumen: aturan dan statusnya, tabel, diagram, batas; `--json` untuk
  mesin. `Formal.verify` mendapat `~status` dan `~title` yang boleh
  dikosongkan, dan laporannya mengingatnya (D267 (w)). Markdown ke
  stdout, satu halaman per fungsi `verify...`; `hex verify Order` hanya
  yang di file test modul `Order`; status keluar 1 kalau ada laporan
  yang punya masalah. Cek: snapshot keluaran untuk kedua contoh. `hex
  verify --release` untuk run yang dalam; bawaannya debug (D267 (o)).

  Catatan hasil (2026-12-04; subagent Opus, sekitar 293 ribu token;
  perubahannya dibaca dan test-nya dijalankan ulang di sesi ini):
  - **Program yang sama dengan `hex test`,** dijalankan runner dengan
    `-verify page` atau `-verify json`. `hex verify` membuang semua
    selain pemeriksaan model sebelum codegen (test, contoh, bench,
    fuzz), dan memakai nama cache build sendiri supaya tidak mengusir
    cache `hex test`. Halaman ditulis runner sesudah semua pemeriksaan
    selesai, menurut file lalu urutan di file, jadi tidak pernah
    bercampur.
  - **Tidak ada yang tercetak dua kali:** di mode ini keluaran tiap
    pemeriksaan ditangkap (seperti contoh), dibuang kalau lolos, dan
    ditampilkan di stderr di bawah kegagalannya kalau gagal. Stdout
    hanya berisi halaman atau JSON; stderr berisi kegagalan dan satu
    baris ringkasan (`ok    order  3 model checks, no problems`).
  - **Status keluar:** 1 kalau ada laporan bermasalah atau pemeriksaan
    gagal; 2 untuk nama modul yang tidak punya pemeriksaan model
    (seperti kesalahan pemakaian `hex test`), dengan saran nama terdekat
    dan daftar modul yang punya; 0 kalau tidak ada pemeriksaan sama
    sekali dan tidak ada nama yang diminta.
  - **`~status` dan `~title`** di `Formal.verify`, diingat laporan;
    `page`, `table`, `diagram` dan `paths` memakainya kalau tidak diberi
    sendiri. Tanpa status di mana pun: `page` tanpa tabel dan diagram,
    tiga lainnya panic dengan pesan yang menyebut jalan keluarnya. Judul
    bawaan di `hex verify`: `Order: verifyRulesHold...`.
  - **`--json`:** `{"version": 1, "package", "checks": [...]}`, tiap
    pemeriksaan dengan modul, fungsi, judul, tempat, `holds`, ringkasan,
    batas, aturan, saksi, peringatan, masalah, dan (kalau ada status)
    status, perpindahan, tabel dan diagram. Ditulis penulis JSON kecil
    di `Formal.hex`: modul `Json` akan menarik enam modul lain ke setiap
    program test yang punya pemeriksaan model.
  - **Contoh:** `Order`, `Session` dan `Billing` memberi `~title` dan
    `~status`; `App`, `ApiKey` dan `Trail` tidak punya status yang
    wajar, jadi halamannya tanpa tabel dan diagram. Golden dan jumlah
    test tidak berubah.
  - **Waktu** (menurut subagent, build dominan): order 3,9 detik dengan
    cache hangat, jsonstore 6,3 detik; `--release` sekitar 22 dan 36
    detik.
  - **Cek sebelum dan sesudah commit `d998152`:** macOS `cargo test`
    penuh 1225 lolos dan `bench/check.sh --stats-only` tanpa regresi
    (sebelum commit); Linux arm64 1227 lolos (selesai sesudah commit).
    Run Linux pertama berhenti di test waktu yang tidak terkait,
    `a_long_literal_of_constants_builds_in_seconds` (batas 20 detik,
    butuh 20,01 di VM yang sibuk), dan lolos saat diulang. Test lain
    yang goyah hari ini di macOS: `publish_writes_the_versions_of_
    members_and_lines` (lolos 3 dari 3 saat diulang sendirian).
  - **Belum / celah:** keluaran di dalam subtest `Test.run` sebuah
    fungsi `verify...` tidak tertangkap dan sampai ke stdout; jalur
    workspace hanya dicoba dengan tangan, tanpa test otomatis; field
    laporan terpaksa bernama `givenStatus` karena bug ambiguitas nama
    field antar modul.
- [x] **FV13b: Arti status dan aksi** dari doc comment pada konstruktor
  variant (D267 (j), (x)). Butuh refleksi tipe; menyusul sesudah M7,
  bersama FV8. Dimulai 2026-12-10 (D267 (ao), (aq)), tiga langkah,
  bersama FV14 (d) dan separuh kedua FV24:
  - [x] **FV13b-1: bahasa.** `/** */` di atas sebuah konstruktor adalah
    doc comment-nya.
    - **Catatan hasil (2026-12-10; subagent Opus, sekitar 197 ribu
      token; diff-nya dibaca dan format, peringatan serta JSON `hex doc`
      dicoba di sesi ini).** `ConstructorDecl.doc` di AST; parser
      mencarinya tepat sebelum `|` konstruktor itu, atau sebelum atribut
      atau namanya kalau yang pertama ditulis tanpa `|`, dengan aturan
      kedekatan item (tanpa baris kosong). Field record tidak ikut.
    - **Dua tempat diterima, satu yang dicetak:** doc di antara `|` dan
      nama juga dihitung (aturan kedekatannya sama, dan `hex fmt` memang
      sudah memindahkan komentar dari sana ke atas `|`), dan `hex fmt`
      selalu menulisnya di atas `|`. Tetap peringatan: doc sesudah
      atribut konstruktor, doc yang dipisah baris kosong, doc di dalam
      payload, doc pada field record. Teks peringatannya sekarang "not
      followed by an item or a constructor".
    - **`hex fmt`:** variant yang punya doc konstruktor ditulis satu
      konstruktor per baris. Tiga hal diperbaiki di `fn variant`: doc
      yang ditulis sesudah konstruktor sebelumnya di baris yang sama
      dulu dicetak di ujung baris itu; baris kosong di bawah sebuah doc
      comment sekarang dijaga (supaya format tidak menempelkan doc yang
      lepas); komentar di antara atribut dan nama tetap di tempatnya
      (dulu pindah dan format tidak idempoten).
    - **Hover:** doc konstruktor masuk tabel yang sama dengan doc item
      (satu baris di `resolve.rs`), jadi hover menampilkannya di
      deklarasi, di ekspresi dan di pola. Completion dan simbol dokumen
      memang tidak menampilkan doc apa pun.
    - **`hex doc`:** di halaman tipe, sesudah doc tipenya, daftar `<dl
      class="constructors">` dengan satu butir per konstruktor yang
      punya doc (jangkar `tipe.Konstruktor`). JSON: item tipe mendapat
      `"constructors": [{name, signature, doc}]` hanya kalau ada yang
      punya doc, jadi keluaran yang ada tidak berubah. Tipe `opaque`
      tidak menampilkan apa-apa.
    - **Contoh di doc konstruktor** dijalankan `hex test` seperti contoh
      item, dengan nama seperti ditulis di file lain (`Orders.Cart`);
      milik tipe `opaque` tidak dijalankan.
    - **Editor:** kasus baru di corpus tree-sitter dan fixture TextMate;
      keduanya sudah memperlakukannya sebagai komentar doc.
    - **Spec:** reference bagian 1 (butir doc comment dan satu contoh),
      stdlib bagian 7 (contoh di doc comment).
    - **Test:** parser, format (idempoten), hover (`hex-types` dan LSP),
      `hex doc` (HTML dan JSON), contoh yang dijalankan. Snapshot lama
      yang berubah: dua karena teks peringatan, dan `textmate__scopes`
      (baris baru saja). `cargo test` penuh: 1310 lolos, 2 gagal:
      `division_by_zero_panics` (gagal menaut karena
      `libhex_runtime.a` sedang dibangun ulang sesi lain; lolos saat
      diulang sendiri) dan test tree-sitter pada `lib/hex/PageTest.hex`
      (T424, milik sesi lain).
    - **Belum / terbuka:** apakah JSON `hex doc` sebaiknya selalu
      membawa `constructors` pada item tipe (sekarang hanya kalau ada);
      `fn variant` membuang baris kosong di antara konstruktor (sudah
      begitu sebelumnya); `docs/plan-m4.md` masih mengutip teks
      peringatan lama.
  - [x] **FV13b-2: refleksi.** `c.doc` (`option<string>`) di derive, dan
    modul inti `Doc` dengan `@deriving(Doc)` dan `Doc.of`.
    - **Catatan hasil (2026-12-10; subagent Opus, sekitar 164 ribu
      token; diff-nya dibaca dan `Doc.of` dicoba di sesi ini, termasuk
      mengubah sebuah doc comment lalu membangun ulang).** `c.doc` di
      `Constructors.match`, `find` dan `list`: `Some` teks doc comment
      konstruktor tanpa penandanya (seluruh Markdown-nya, seperti di
      hover), `None` kalau tidak ditulis atau kosong. `c` yang dipakai
      utuh membawa field `doc` juga (`Constructors.constructor`).
    - **Caranya:** `lower/fields.rs` membaca tabel doc resolver
      (`Resolution::docs`, yang diisi langkah 1) dan memotong teksnya
      dari file sumber yang dimuat, lalu menulisnya sebagai konstanta.
      Itu terjadi sebelum backend bercabang, jadi Cranelift dan LLVM
      sama; program yang tidak membaca `c.doc` tidak mendapat string
      apa pun. Tipe dari dependency `path` jalan di debug dan release.
    - **Modul inti `Doc`** (`lib/core/Doc.hex`): trait `Doc.Documented`
      dengan fungsi `doc`, derive untuk variant saja (tanpa syarat pada
      tipe di dalamnya), dan `Doc.of(nilai): option<string>`. Hanya
      konstruktor terluar: `Doc.of(Wrap(Cart))` adalah doc `Wrap`.
      `@deriving(Doc)` pada record adalah kesalahan compile.
    - **Spec:** reference bagian 8 (`c.doc`, baris `@deriving(Doc)`),
      stdlib bagian 3 (baris `Doc`).
    - **Test:** e2e `doc_of_reads_the_doc_comment_of_a_constructor`
      (satu baris, banyak baris, awalan `*`, doc kosong, payload, tipe
      `opaque`, variant generik, modul lain, dependency) dan
      `derives_written_in_hex_read_the_doc_of_a_constructor`; di
      `check.rs`, `doc_of_needs_the_derive_on_a_variant`. Dijalankan
      subagent juga dengan `HEX_E2E_RELEASE=1` (LLVM). `cargo test`
      penuh: 1314 lolos, 1 gagal (test tree-sitter pada
      `lib/hex/PageTest.hex`, T424, milik sesi lain). `bench/check.sh --stats-only`: tanpa regresi (`hex` release
      dibangun ulang dulu, karena `target/release/hex` tidak ada).
    - **Belum / celah:** kedua contoh di `Doc.hex` ditulis `hex ignore`
      dan tidak dijalankan `hex test -std`: sebuah contoh adalah badan
      fungsi, jadi tidak bisa mendeklarasikan tipe dengan
      `@deriving(Doc)`, dan belum ada tipe stdlib yang memakainya.
      Snapshot pesan kesalahannya memuat pesan compiler yang sudah
      diketahui salah (nama trait kosong, "add `@deriving()`");
      perbaikannya ada di branch `claude/relaxed-sanderson-afbda9`
      (6df194d), belum di-merge, dan snapshot itu akan berubah saat
      merge.
    - **Sesudah merge (2026-12-11, 47d5e2e, atas kata Damaera).** T444
      di `main` sudah memperbaiki pesan yang sama dengan cara lain
      (`trait_label`, `deriving_label`, khusus `Json`), jadi merge-nya
      konflik di `check.rs`, `check/derives.rs`, `tests/check.rs` dan
      satu snapshot. Yang dipakai: penamaan branch (`type_path`,
      `derive_name`) untuk setiap derive yang ditulis dalam Hex, dan
      bantuan T444 untuk codec JSON dari paket lain. Pesannya sekarang
      "`status` does not implement `Doc.Documented`" dengan bantuan
      "add `@deriving(Doc)` above `type status`". Snapshot
      `json_deriving_errors` berubah di satu label ("`@deriving(Json)`
      asks it of every field"). Merge di-commit sesudah test
      `hex-types`, `package` dan e2e derive lolos, sebelum suite penuh,
      supaya checkout bersama tidak lama berada di tengah merge; suite
      penuh sesudahnya: 1320 lolos, 1 gagal (test tree-sitter pada
      `lib/hex/PageTest.hex`, T424). Belum disatukan: `deriving_label`
      di tiga tempat lain (derive pada bentuk yang salah, completion,
      hover) masih menulis `Documented`, bukan `Doc`.
  - [x] **FV13b-3: `Formal`.** `~statusDoc`, `~actionDoc` dan
    `~errorDoc` di `Formal.verify`; artinya di halaman, `--json` dan
    pemain.
    - **Catatan hasil (2026-12-10; subagent Opus, sekitar 253 ribu
      token; diff contoh dibaca, kedua contoh dijalankan ulang dan
      pemain dilihat di browser di sesi ini).** Tiga argumen pilihan di
      `Formal.verify` dan `Formal.sample`, masing-masing fungsi ke
      `option<string>`, diingat laporan. `Formal` tidak menyebut `Doc`
      dan tidak menambah syarat `where`.
    - **Arti** adalah paragraf pertama teks yang diberikan fungsinya,
      barisnya digabung dengan satu spasi. Status: `~statusDoc` pada
      keadaan tersimpan pertama dengan status itu. Aksi: per nama
      konstruktor (kolom tabel), aksi pertama di `~actions` yang punya
      arti. Error: per teks sesudah `rejected:`, error pertama yang
      punya arti.
    - **Biaya:** `explore` tidak disentuh. Arti dikumpulkan pembaca
      (`pageText`, JSON, pemain) dari gambar yang memang sudah mereka
      bangun; error saat langkah dicoba ulang. `table`, `diagram`,
      `paths` dan `follow` tidak berubah, dan teks yang dicetak
      `verify` juga tidak. Waktu `hex test` contoh `order` tidak
      bergerak (5,8 detik).
    - **Halaman (`Formal.page`, `hex verify`):** bagian `## Statuses`,
      `## Actions` dan `## Rejections` tepat sebelum `## Table`, tiap
      bagian hanya kalau fungsinya diberikan, dengan sel kosong untuk
      nama tanpa arti. Bagian yang tidak punya nama dibuang. Laporan
      dengan tampilan saja: tanpa Statuses; Actions dan Rejections
      sekali, sebelum tampilan pertama.
    - **`--json`:** `statusDocs`, `actionDocs`, `errorDocs` di tiap
      pemeriksaan: `null` kalau fungsinya tidak diberikan, kalau diberi
      daftar `{name, doc}` dengan `doc: null` untuk yang tanpa arti.
      Snapshot JSON lama berubah hanya di tiga field itu.
    - **Pemain:** arti status di bawah `status X` di tab Play; tiap
      kelompok aksi dengan arti konstruktornya (satu baris redup dan
      `title`); penolakan dengan arti error-nya, dan daftar "The errors
      here, and what they mean" di bawah aksi (tambahan subagent, supaya
      terlihat tanpa hover); tab Map dengan tiga daftar yang sama
      sebelum tabel.
    - **Contoh `order`:** `Order.status`, `action` dan `error` mendapat
      `@deriving(Doc)` dan satu kalimat per konstruktor (26 kalimat,
      ditulis subagent dari komentar dan aturan file itu; tidak ada
      perilaku yang berubah). `Order.spec.golden` bertambah 41 baris,
      tiga bagian itu; golden lain tidak berubah. `jsonstore` tidak
      disentuh.
    - **Skill `hex-formal`:** `reference.md` bagian 2 ("Meanings") dan
      `model.md` langkah 1 dan 6. Konvensi yang dipilih di sana dan
      belum ditanyakan: setiap konstruktor `status`, `action` dan
      `error` sebuah model punya doc comment, dan artinya berasal dari
      sumber seperti fakta lain di halaman. Belum diikuti agen baru.
    - **Test:** `formal_shows_the_meanings_of_statuses_actions_and_
      errors` (halaman, JSON, pemain, sampel, satu fungsi saja, tampilan
      saja, dan bahwa `table`, `diagram`, `paths` tidak berubah).
      `cargo test` penuh: 1314 lolos, 2 gagal:
      `formatting_twice_changes_nothing` (satu kepala fungsi di
      `Formal.hex` lewat 80 kolom; diperbaiki di sesi ini dengan alias
      tipe `drawnAll`, lalu test `format`, `formal`, `docs_site`,
      `modules` dan contoh stdlib diulang dan lolos) dan test
      tree-sitter pada `lib/hex/PageTest.hex` (T424, milik sesi lain).
    - **Terbuka, tidak ditanyakan:** status yang hanya dicapai keadaan
      yang tidak tersimpan (run yang terpotong) tidak punya arti di
      halaman; `page(report, ~status=lain)` memakai `~statusDoc` pada
      keadaan pertama tiap nama status lain itu; panic di salah satu
      fungsi arti tidak ditangkap di halaman dan JSON (sama seperti
      `~status`), pemain menangkapnya. Kalimat contoh yang subagent
      ragukan: `Cancelled` (tidak menyebut pembayaran yang terlambat),
      `Closed`, `NoChargeRunning`, `NoRefundRunning`, `NotAllowed`,
      `Checkout`. Label aksi tampilan dengan `option` (`Browser Some
      Some OnTicket Reply`) tidak diubah: membuang `Some` dan `None`
      bisa menyatukan kolom yang berbeda.
- [x] **FV14: Jejak yang enak dibaca.** (Selesai 2026-12-10 kecuali
  (d), yang dikerjakan sebagai FV13b; (c) tidak dikerjakan.) Sekarang
  pemeriksa mencetak
  aksi demi aksi dan satu keadaan utuh di akhir. Yang dituju
  (dibicarakan 2026-12-03):

  ```
  aturan summaryMatchesEntries dilanggar setelah 5 langkah

    1. Tick                    now: 0 → 1
    2. Tick                    now: 1 → 2
    3. Create(1, "app")        + koleksi (1, "app")
    4. Log(1, app, 0, {...})   entries: 0 → 1, slowest: None → Some(3)
    5. Sweep                   entries: 1 → 0, count: 1 → 0

    aturan:  c.summary == summarize(c.entries)
    beda:    firstAt, lastAt, slowest
  ```

  - (a) **Selisih keadaan per langkah** sebagai ganti keadaan utuh.
    `Test.equal` sudah mencetak diff dua nilai, jadi pembandingnya ada.
  - (b) **Jejak sebagai test siap tempel:** pelanggaran dicetak juga
    sebagai satu panggilan `Formal.replay`, untuk disalin ke file
    perubahan sebagai contoh.
  - (c) **Diagram urutan** Mermaid per pelaku untuk satu jejak.
  - (d) **Arti aksi** dari doc comment konstruktornya (D267 (j)).
  - (e) **Nilai tiap bagian aturan** pada keadaan yang melanggar. Satu-
    satunya yang butuh compiler.
  - (f) Coverage perpindahan dari `-cover` yang sudah ada.

  (a) sampai (c) tidak butuh compiler dan dibaca setiap pemakai
  pemeriksa, jadi boleh dikerjakan bersama FV5, lebih awal dari sisa F3.
  (c) ditunda sampai pemain (F6) ada (2026-12-04): ia butuh fungsi
  publik baru di `Formal` yang tidak ada di daftar D267 (b), dan pemain
  menggantikan sebagian besar gunanya. (a) dan (b) dikerjakan dulu.

  Catatan hasil (a) dan (b) (2026-12-04; subagent Opus, sekitar 230
  ribu token; snapshot dan spec-nya dibaca di sesi ini):
  - **(a)** Tiap langkah jejak menunjukkan yang berubah, dibaca dari
    teks `Show` keadaan sebelum dan sesudahnya lewat pembaca kecil di
    `Formal.hex` (sekitar 600 baris): `path: lama → baru`, field dengan
    namanya, posisi tuple `.0`, elemen array `[i]`, isi `Map` dengan
    kuncinya; `+ x` dan `- x` untuk koleksi; variant yang berganti
    konstruktor satu nilai. Nilai di atas 60 karakter dipotong; aksi
    atau perubahan yang panjang turun ke baris di bawah aksinya. Langkah
    tanpa perubahan berkata `no change`; `Show` tulisan tangan jatuh ke
    `now: ...`. Untuk masalah per langkah, langkah terakhir menunjukkan
    hasil `step`: perubahannya, `rejected: <error>` atau `panicked`.
  - **(b)** Di bawah keadaannya: `replay: Formal.replay(~init, ~step,
    ~actions=[...])`, ditata seperti `hex fmt`.
  - Tidak ada nama publik baru dan `problem` tidak berubah. Run yang
    tidak menemukan masalah tidak membayar apa pun; waktu test kedua
    contoh sama (0,43 dan 1,22 detik). Golden contoh tidak berubah.
  - `Test.equal` tidak bisa dipakai ulang: diff-nya dua teks utuh dengan
    penunjuk kolom, tanpa struktur.
  - **Belum:** baris `state:` di akhir masih utuh, dan awalan path yang
    panjang (`collections[{owner: 1, name: "app"}].`) berulang di tiap
    perubahan satu langkah. (c) sampai (f) belum.
  - **Gesekan `hex fmt`:** `return -1` membuatnya menolak file, dan
    komentar sebelum `and` di grup `let rec` dipindahkannya ke daftar
    parameter.

  Catatan (c) sampai (f) (2026-12-10; D267 (an) sampai (ap), dijawab
  Damaera hari itu):
  - **(c) tidak dikerjakan.** `Formal` tidak tahu soal pelaku, dan
    pemain sudah menunjukkan sebuah jejak langkah demi langkah. Kembali
    kalau diminta.
  - **(d) dikerjakan sebagai FV13b** (di atas): doc comment pada
    konstruktor di bahasa, `doc` di refleksi derive, lalu `Formal`.
  - **(e) panduan saja:** `counterexample.md` bagian 1 langkah 5: tempel
    panggilan `replay:` ke sebuah test dan bandingkan kedua sisi aturan
    dengan `Test.equal`, yang mencetak keduanya. Dicoba di sesi ini pada
    salinan `order` (jejak yang ditolak mencetak penolakannya; yang
    diterima mencetak `got` dan `want`). Fitur compiler (teks aturan dan
    nilai tiap bagiannya) menunggu penjelas ekspresi untuk `Test`
    secara umum.
  - **(f) panduan saja, dari `-cover` yang ada:** `reference.md` bagian
    2 ("What the world never runs") dan satu baris di tabel perintah;
    `model.md` bagian 7 memintanya di laporan. `hex test -cover -run
    verify` memberi bagian tiap fungsi, `-coverprofile` bloknya. Pada
    contoh `order`: `App.inSession` 88%, `Order.owns` 83,3%; blok yang
    tidak pernah jalan di `App.hex:99`, `:119`, `:132`, `:147` dan
    `Order.hex:131`. Contoh itu sendiri tidak diubah.
  - **Belum:** kedua panduan itu belum diikuti agen baru.

### F4. Saat ada model yang terlalu besar

- [x] **FV15: `Formal.sample`.** Urutan aksi acak dengan benih tetap dan
  jejak yang gagal dikecilkan, di atas `Fuzz`. Lebih tipis dari yang
  diduga: `Fuzz` yang ada sudah mengerjakan bagian sulitnya. Dicoba
  2026-12-03 di salinan `sketch/jsonstore/` dengan bug `Sweep` dipasang
  lagi (`hex test -fuzz`, build debug):

  | Target fuzz | Ketemu setelah | Jejak sesudah dikecilkan | Total |
  | --- | --- | --- | --- |
  | `(steps: array<action>)`: aksi sembarang dari tipenya | 684 jalan | `Create(0, "")`, `Log(0, {owner: 0, name: ""}, 0, Null)`, `Tick`, `Tick`, `Sweep` | 22 detik |
  | `(picks: array<int>)`: nomor ke daftar aksi model | 45 jalan | `[-660, 0, -618, -4, -1]` | 0,02 detik |

  Cara pertama memberi jejak yang persis minimal, tetapi pengecilannya
  lama; cara kedua cepat, tetapi hasilnya nomor yang tidak terbaca.
  Tanpa bug, cara pertama menjalankan 5.663 urutan dalam 3 detik. Jadi
  yang tersisa untuk `Formal.sample`: memilih dari daftar aksi model,
  memeriksa semua aturan sekaligus, mencetak aksinya dan bukan
  nomornya, dan menyimpan jejaknya seperti korpus `Fuzz`. Laporannya
  berkata "sekian jalan acak, benih sekian, tidak menemukan
  pelanggaran", tanpa kata "terverifikasi".

  Catatan hasil FV15 (2026-12-05; subagent Opus, sekitar 256 ribu
  token; spec, snapshot dan fungsi `sample` dibaca di sesi ini):
  - **Bentuk** (D267 (aa), (ab)): `Formal.sample(~init, ~actions,
    ~step, ~always, ~moves, ~within, ~canon, ~status, ~views, ~title,
    ~runs, ~steps, ~seed)` mengembalikan `report` yang sama dengan
    `verify`, tidak pernah `complete`. Bawaan: 1000 jalan, 50 langkah,
    benih 0. Tanpa `~reach`, `~reachMove`, `~alwaysReach`, `~maxStates`
    dan `~maxDepth`. `~runs` atau `~steps` di bawah 1 panic dengan pesan
    yang menyebut argumennya.
  - **Satu jalan:** di tiap keadaan yang dipijak, setiap aksi dicoba
    (seperti `verify` saat membuka keadaan): tiap langkah diperiksa
    `~moves`, tiap keadaan yang dicapai diperiksa `~always`, panic
    menjadi masalah `Panic`. Lalu satu langkah yang diterima diambil
    acak merata. Jalan berhenti sesudah `~steps` langkah, di keadaan
    tanpa langkah yang diterima, atau di luar `~within`. Keadaan
    disimpan lewat `~canon`, masing-masing dibuka sekali untuk semua
    jalan.
  - **Pembangkit acak:** LCG atas `int` dengan operator yang membungkus
    (`*%`, `+%`), ditulis di `Formal.hex`, satu tarikan per langkah.
    Teksnya sama dengan Cranelift dan dengan `-release` (LLVM 19),
    dibandingkan subagent dengan tangan dan di test baru.
  - **Jejak dikecilkan:** potongan lalu langkah tunggal dibuang (cara
    delta debugging, paling banyak 1000 percobaan per masalah) selama
    sisanya masih bisa diputar dari `~init` tanpa penolakan dan berakhir
    di masalah yang sama dari aturan yang sama. Jejak yang dikecilkan
    itulah yang disimpan laporan, jadi pesan, baris `replay:`, halaman
    dan `--play` menunjukkannya. Tidak ada yang disimpan ke file. Model
    uji: ditemukan pada langkah 16 jalan pertama, jejak akhirnya 5
    langkah.
  - **Teks:** `Formal.sample checked 1000 random runs of up to 50 steps
    (seed 0), 63 states and 378 steps: 1 rule holds in them`. Catatan
    "Not complete" di halaman, tabel dan diagram berkata bahwa ini
    sampel. Tidak ada teks sampel yang memuat "verified" atau "every
    reachable"; test halamannya memeriksa itu.
  - **`Formal.bounds`** mendapat `runs: option<int>` dan `seed:
    option<int>` (`None` untuk `verify`), jadi `--json` menulis `"runs":
    null, "seed": null` untuk `verify`; `formal__verify_json.snap`
    berubah hanya di dua field itu. Untuk sampel `maxStates` 0 dan
    `depth` 1 atau 0. `~steps` tidak ada di `bounds`, hanya di teksnya.
  - **`verify` tidak berubah:** ekornya dipindah ke fungsi bersama
    (`finish`), dan semua snapshot lamanya lolos.
  - **Waktu** (subagent, build debug, salinan `order` `App`): `sample`
    bawaan bertemu 1.966 keadaan dan 93.296 langkah dalam 0,16 detik;
    `verify` penuh di model yang sama 0,98 detik untuk 3.064 keadaan.
  - **Tidak ada perubahan di runtime atau codegen.**
  - **Cek sebelum commit:** macOS `cargo test` penuh (FV15 dan FV17
    bersama) 1259 lolos, 1 gagal: test
    `a_debug_build_is_the_same_on_one_thread_and_on_many` (T451) gagal menaut karena `libhex_runtime.a`
    sedang dibangun ulang sesi lain di checkout ini; diulang sendiri,
    lolos. `cargo fmt` dan `cargo clippy` bersih.
  - **Celah:** `Formal.sample` belum dicoba pada model yang memang
    terlalu besar untuk `verify` (contoh-mail); panjang jalan yang
    menemukan masalah tidak ada di laporan, jadi "lebih pendek dari
    jalan asalnya" tidak diperiksa test; memori dibatasi kira-kira oleh
    jalan kali langkah kali jumlah aksi, tanpa `~maxStates`.
- [x] **FV16: Skala.** (Selesai 2026-12-09 sebagai FV16a, FV16b dan
  FV16c di bawah; sidik jari ditunda.) Menyimpan sidik jari sebagai ganti
  keadaan utuh,
  pekerja paralel dengan `Task`, dan reduksi simetri lewat `~canon`.
  Dimulai dengan angka: model mana, berapa keadaan, berapa lama.
  Angka pertama (contoh-mail, 2026-12-03, build release, satu inti,
  keadaan disimpan utuh, tanpa reduksi simetri): 1.885.204 keadaan dan
  133 juta langkah dalam 101 detik dengan sekitar 1 GB memori, jadi
  kira-kira 500 byte per keadaan. Dengan satu bug dipasang ruangnya
  melewati 3 juta keadaan. Jadi yang pertama habis adalah memori, di
  sekitar beberapa juta keadaan, dan sidik jari adalah langkah pertama.
  - **Angka 2026-12-09 (D267, "FV16, angka dulu").** Model contoh-mail
    sesudah diperluas 2026-12-08, di salinan, kedalaman 12: 1.307.125
    keadaan dan 69.987.838 langkah, 27 aturan dan 108 saksi.
    `Formal.verify` memberi hitungan yang persis sama dengan pemeriksa
    milik model itu, dalam 59 detik dan 930 MB; tanpa aturan 10 detik.
    Simetri lewat `~canon` tulisan tangan: 191.722 keadaan, 12 detik,
    139 MB. Paralel per tingkat: 2 kali lebih cepat dengan 4 pekerja,
    urutan dan jejak tetap. Sidik jari: hemat memori kira-kira 15%
    saja (dua tingkat terakhir adalah 82% keadaan), lebih lambat,
    mematikan pembaca laporan dan bisa kehilangan keadaan. Jadi
    kesimpulan 2026-12-03 di atas tidak berlaku lagi: sidik jari bukan
    langkah pertama.
  - **Pembagian (Damaera, 2026-12-09; D267 (aj), (ak)):**
    - [x] **FV16a: perbaikan murah.** Aturan yang sudah selesai tidak
      dibaca lagi di tiap langkah, biaya `Task.isolate` di jalan biasa,
      dan `Map.hashOf` yang mencampur kunci dengan nilainya. Hasil
      `Formal.verify` tidak berubah.
      - **Catatan hasil (2026-12-09).** `check` dan `checked` sekarang
        menerima daftar indeks aturan yang masih berjalan (`todo`),
        yang dibangun ulang hanya saat sebuah aturan patah, saksi
        tercapai atau ada panic; `explore` dan `wander` memakainya.
        Urutan temuan dan semua hitungan tetap. `Map.hashOf` menjumlah
        `hash((kode kunci, nilai))` per entri, jadi nilai yang ditukar
        antar kunci tidak lagi ber-hash sama, dan hash tetap tidak
        bergantung pada urutan isi; `Set` ikut karena ia `Map`.
      - **Angka** (model contoh-mail di salinan, kedalaman 12, mesin
        sibuk, tiga kali jalan berselang): dengan aturan 94 / 87 / 76
        detik menjadi 41 / 37 / 38 detik; di mesin yang lebih tenang
        34 / 28 / 29 detik. Tanpa aturan tetap kira-kira 10 detik.
        Keadaan, langkah, tingkat dan baris ringkasan sama di setiap
        jalan. Golden `examples/formal/` tidak berubah.
      - **Tidak dikerjakan: biaya `Task.isolate`.** Sesudah perbaikan
        di atas masih 6 sampai 7 detik (kira-kira 20%): menyerahkan
        closure ke task menandai model sebagai dibagi, dan hitungan
        rujukannya jadi atomik. Tidak bisa dihilangkan dari
        `Formal.hex` saja; butuh pekerjaan runtime (`Task.isolate` yang
        tidak membagi saat pemanggilnya hanya menunggu, atau codegen
        yang lebih jarang menaikkan hitungan pada closure aturan).
        Belum menjadi tugas.
    - [ ] **FV16b: simetri.** Sketsanya (2026-12-09, D267 "FV16b,
      sketsa simetri") menunjukkan bahwa `~canon` yang menamai ulang id
      membuat jejak yang bukan jalan `step`, jadi simetri mendapat
      argumennya sendiri (D267 (al)) dan sebuah helper (D267 (am)).
      Tiga bagian:
      - [x] **`~symmetry` di `Formal.verify`.** Fungsi yang memberi
        kunci sebuah keadaan; kelas yang sama dijelajahi sekali, dan
        yang disimpan, diperiksa, ditampilkan dan dilangkahi adalah
        keadaan pertama yang ditemukan. `~canon` tetap melupakan dan
        tidak boleh menamai ulang.
        - **Catatan hasil (2026-12-09).** Tanpa `~symmetry` jalan lama
          dipakai apa adanya: hitungan, golden dan kecepatan sama (27
          detik pada model contoh-mail di salinan, sebelum dan
          sesudah). Keadaan yang digabung (kunci sudah ada, keadaannya
          lain) diperiksa: aturan `~always` yang masih berjalan pada
          setiap keadaan seperti itu, dan pada contoh (64 pertama, lalu
          setiap ke-1024) juga `~within`, jumlah aksi yang diterima,
          `~status` dan tiap tampilan. Beda dilaporkan sebagai masalah
          jenis baru `Symmetry` dengan aturan `~symmetry`, jejak ke
          keadaan yang digabung dan keadaan yang disimpan untuk
          kuncinya; paling banyak satu per jalan. Baris ringkasan, chip
          pemain dan `bounds` (`symmetry: bool`, juga di JSON kalau
          diberikan) menyebutnya. `paths` mengakhiri urutan pada
          langkah yang hasilnya keadaan lain dari yang disimpan, dan
          `follow` tidak menguji keadaan itu; `table` dan `diagram`
          membaca status dari hasil yang nyata.
        - **Angka** (model yang sama, `canon` tulisan tangan sebagai
          `~symmetry`): 191.722 keadaan dan 11.622.638 langkah dalam 7
          detik, 27 aturan dan 108 saksi seperti tanpa simetri, tanpa
          masalah `~symmetry`; 412 MB, lawan 900 MB tanpa simetri dan
          131 MB kalau fungsi yang sama dipakai sebagai `~canon` (cara
          lama yang jejaknya salah). Memorinya lebih besar karena
          setiap kelas menyimpan keadaan pertamanya dan juga kuncinya,
          dan kunci yang menamai ulang tidak berbagi apa pun dengan
          keadaan itu.
        - **Yang masih bisa disembunyikan `~symmetry` yang salah:**
          langkah dari keadaan yang digabung tidak dicoba, jadi aturan
          `~moves` yang patah hanya di sana, saksi yang hanya ada di
          sana (terlihat sebagai "never reached"), beda yang baru
          muncul satu langkah kemudian, dan beda di luar contoh. Spec
          menyebut syarat model dan batas kedua pemeriksaan itu.
        - **Mengubah API:** `bounds` mendapat field `symmetry`, jadi
          kode yang menulis literal `bounds` harus menambahkannya;
          `kind` mendapat konstruktor `Symmetry`.
      - [x] **Modul inti `Symmetry` dan `Formal.symmetric`.**
        `@deriving(Symmetry)` pada tipe keadaan, dan kunci yang dibuat
        dari nilai id yang bisa ditukar.
        - **Catatan hasil (2026-12-09).** `lib/core/Symmetry.hex`:
          nilai menjadi pohon satu tipe dan kembali (trait
          `Symmetry.Rename`, derive untuk record dan variant, `impl`
          untuk `int`, `float`, `bool`, `string`, `unit`, `option`,
          `result`, `array`, pasangan, tuple tiga, `Set.t` dan `Map.t`),
          lalu `Symmetry.ids(nilai)`, `Symmetry.canonical(keadaan,
          grup)` dan `Symmetry.key(grup)`; `Formal.symmetric` adalah
          `Symmetry.key`. Tanpa atribut pada tipe produksi: tiap simpul
          pohon membawa nama tipenya, dan id adalah nilai apa pun dari
          tipe ber-derive (`Mb1`, `Order(1)`), disebut lewat nilainya
          di file test. Id diurut menurut tempat mereka berada, yang
          tidak dipakai paling akhir; id yang seri dicoba di setiap
          urutan. Keadaan yang sudah berbentuk kanonik dikembalikan apa
          adanya, jadi memorinya dibagi.
        - **Angka** (model contoh-mail di salinan, kedalaman 12):
          191.722 keadaan dan 11.622.638 langkah, persis seperti kunci
          tulisan tangan, dengan laporan yang sama; 8,6 detik lawan 6,8
          detik (1,27 kali), dan 160 MB lawan 413 MB, karena urutannya
          mengikuti urutan id baru dipakai sehingga kebanyakan keadaan
          adalah kuncinya sendiri.
        - **Batas:** tuple empat ke atas, `char`, angka berlebar tetap,
          `Date`, `bytes` dan fungsi tidak didukung (bungkus dalam
          record); id `int` polos ditolak dengan pesan, modelnya harus
          memberi id tipe sendiri; tipe dikenali dari nama polosnya,
          jadi dua tipe senama dengan bentuk berbeda di dalam satu
          keadaan ditolak, dan yang bentuknya sama tidak terbedakan.
        - **Nama trait `Rename`, bukan `Symmetry`:** `hex fmt` tidak
          memecah kepala `impl`, dan `impl Symmetry for Map.t<'k, 'v>
          where ...` melewati 80 kolom. Akibatnya terlihat di pesan
          compiler, lihat di bawah.
        - **Pesan compiler yang salah, belum diperbaiki (wilayah F1
          M7, `crates/hex-types/src/check.rs` dan `resolve.rs`):**
          derive buatan pengguna tidak punya nama di pesan
          (`Derive::User` memberi teks kosong), jadi tipe tanpa derive
          mendapat "does not implement ``" dan "add `@deriving()`"
          (juga untuk `Values.all`); field tanpa derive mendapat "add
          `@deriving(Rename)`", padahal yang ditulis pengguna
          `@deriving(Symmetry)`; dan field `Map.t<member, int>`
          mendapat saran tentang `impl` di "another package". Snapshot
          `check__symmetry_needs_the_derive_on_every_type_inside`
          memuat pesan itu seperti adanya sekarang.
      - [x] **Panduan di skill `hex-formal`.** `reference.md` bagian 2
        (Bounds): `~canon` melupakan dan tidak pernah menamai ulang;
        `~symmetry` dengan `Formal.symmetric`, syaratnya, dan
        pembandingan sekali dengan jalan tanpa simetri kalau dunianya
        cukup kecil. `counterexample.md`: jenis `Symmetry` dan cara
        menjawabnya (keluarkan id yang disebut dari grupnya, jangan
        mengubah aturan). `model.md`: satu kalimat di langkah 6.
        Belum diuji dengan agen baru.
    - [x] **FV16c: paralel.** `explore` per tingkat dengan beberapa
      task dan penggabungan berurutan; menyala sendiri, hasil persis
      sama dengan satu task.
      - **Catatan hasil (2026-12-09).** Jalan cepat `explore` memeriksa
        tingkat yang lebar per kelompok (paling banyak 4 x 256 keadaan)
        di 4 task dengan `Task.map`. Tiap task menjalankan `check` yang
        sama dan mengembalikan `outcome` utuh, tanpa menyaring. Task
        pemanggil lalu menggabung per kunjungan menurut urutan, dengan
        kode lama, dan dari sebuah `outcome` hanya mengambil apa yang
        jalan satu task juga akan menemukan: aturan yang masih terbuka,
        dan langkah hanya kalau belum ada henti `~maxStates`. Jadi
        kunjungan, induk, jejak, temuan dan urutannya, pemeriksaan
        `~symmetry` beserta hitungan sampelnya, dan JSON sama persis.
        Jalan aman (sesudah panic) tetap satu task.
      - **Angka** (salinan contoh-mail, kedalaman 12, runtime release,
        mesin 5 inti cepat dan 6 lambat, sedang sibuk): 27 aturan tanpa
        simetri 25,1 detik dengan satu task, 20,6 dengan 4 (1,2 sampai
        1,3 kali; memori puncak 912 menjadi 999 MB); dengan `~symmetry`
        6,3 menjadi 5,0 detik (414 menjadi 470 MB).
        `examples/formal/jsonstore` 1,24 menjadi 0,76 detik. Laporan
        dibandingkan byte demi byte dengan yang sebelum FV16c untuk
        `HEX_WORKERS` 1, 2, 4, 8 dan tanpa.
      - **Lebih kecil dari sketsa** (26,6 menjadi 13,1 detik dengan 4
        task): aturan model itu closure yang dibuat saat jalan
        (`onOk(...)`), dan setiap task menaikturunkan hitungan
        referensi atomik closure yang sama, jadi waktu CPU 2,4 kali
        jalan satu task. Dengan aturan yang sama sebagai nilai tingkat
        atas (abadi, tidak dihitung): 21,1 menjadi 13,0 detik (1,6
        kali). Membungkus ulang closure per task tidak menolong.
        Perbaikannya di runtime atau compiler (meminjam nilai yang
        ditangkap, atau hitungan per thread), bukan tugas rencana ini.
        Penggabungan serial kira-kira 6 dari 25 detik, jadi batas
        atasnya sekitar 2,3 kali.
      - **Jumlah task tetap 4, bukan jumlah pekerja runtime** (lain
        dari catatan D267 semula): kode Hex tidak bisa menanyakan
        jumlah inti, dan pada model itu 2 task (29,0 detik) dan 8 task
        (30,5 detik) lebih lambat dari satu. `HEX_WORKERS` di bawah 4
        berarti satu task; dengan 8 sekarang 21,2 detik. Di mesin
        dengan kurang dari 4 inti tanpa `HEX_WORKERS`, jalan paralel
        tetap dipakai dan bisa sedikit lebih lambat; `Task.workers()`
        dari runtime akan menutupnya (belum ada, bukan tugas).
      - **Kapan sebuah tingkat dibagi:** masih ada 64 keadaan, tingkat
        satu-task terakhir memakan paling sedikit 5 mikrodetik per
        keadaan, dan sisanya paling sedikit 10 ms. Waktu hanya
        menentukan kecepatan, tidak pernah laporan. Model murah (0,5
        mikrodetik per keadaan) tetap satu task; dipaksa paralel ia 13%
        lebih lambat.
      - **Yang berubah bagi pengguna:** tidak ada API. Task pekerja
        menjalankan sebagian pekerjaan yang jalan satu task lewati
        (aturan yang sudah patah lebih awal di tingkat itu, langkah
        sesudah henti); kalau itu panic, jalan cepat gagal dan jalan
        aman mengulang di satu task dengan laporan yang sama, hanya
        lebih lama. `Time.withFixed` dan `Env.withVars` di sekeliling
        `Formal.verify` berlaku juga di task pekerja (diwarisi task
        yang dimulai di dalamnya).
      - **Test:** `formal_verify_reports_the_same_on_any_number_of_tasks`
        (aturan patah dan saksi di tingkat lebar, henti `~maxStates` di
        tengah tingkat, kunci `~symmetry` yang salah, panic di `step`
        pada task pekerja) membandingkan keluaran `hex test` untuk
        `HEX_WORKERS` 1, 2, 4, 8 dan `hex verify --json` untuk 1, 4, 8.
        Test itu tidak memastikan jalan paralel benar-benar dipakai,
        karena itu ditentukan waktu. `cargo test` penuh: 1305 lolos, 2 gagal: snapshot
        `formal_is_only_in_test_files` (daftar modul yang dimuat sekarang
        memuat `hex/Env.hex`, `core/Math.hex` dan `hex/Date.hex`, yang
        dipakai `Formal`; diterima, lalu lolos) dan test tree-sitter pada
        `lib/hex/PageTest.hex` (T424, milik sesi lain).
    - **Ditunda: sidik jari**, sampai ada model yang kehabisan memori
      dengan simetri. Butuh hash kedua atau 128 bit, dan pembaca
      laporan yang membangun ulang keadaan dari jejaknya.

### F5. Alur kerja

Satu skill, `hex-formal` (Damaera, 2026-12-05; D267 (ac)), di
`skills/hex-formal/`: `SKILL.md`, satu file per langkah (`change.md`,
`apply.md`, `counterexample.md`, `model.md`, `wire.md`) dan
`reference.md` (dokumen rujukan FV17). "Skill `change`" di bawah ini
berarti langkah `change` skill itu.

- [x] **FV17: Konvensi proyek.** Susunan folder (`spec/changes/`,
  `spec/archive/`, `spec/questions.md`, `src/domain/`, `src/clients/`,
  `src/shell/`) dan satu dokumen rujukan untuk "Bentuk model". Format
  file perubahan: Kenapa; per modul Tambah, Ubah, Hapus; Contoh;
  Pertanyaan untuk produk.

  Catatan hasil FV17 (2026-12-05; subagent Opus, sekitar 180 ribu
  token; dokumennya dibaca utuh di sesi ini):
  - **`skills/hex-formal/reference.md`** (D267 (ac); ditulis sebagai
    `docs/formal.md`, lalu dipindah ke folder skill supaya ikut
    tersalin bersamanya), bahasa Inggris, sekitar 490
    baris: susunan proyek dan arah ketergantungan (domain tidak menyebut
    clients, shell, atau modul bawaan yang ber-efek; tidak dijaga
    compiler); bentuk model (tipe, satu `step`, efek dikembalikan,
    pelaku dihitung, aturan, fungsi `verify...`, `~status` dan `~views`,
    batas, `~canon`); yang dipelajari saat menulis model; format file
    perubahan dengan templat; format file pertanyaan; tabel perintah.
    Tiap potongan kode disalin dari `examples/formal/`.
  - **Contoh ikut susunan itu sebagian:** `order/changes/` menjadi
    `order/spec/changes/`, dan `QUESTIONS.md` di kedua contoh menjadi
    `spec/questions.md`; rujukan di README, komentar sumber dan file
    perubahan diperbarui (komentar saja, jumlah baris tetap, jadi nomor
    baris di snapshot tidak berubah). `src/` tetap datar. Catatan hasil
    yang lebih lama di rencana ini masih menyebut nama lama.
  - **Dua judul di file perubahan** disamakan dengan FV17: `## Examples`
    dan `## Questions for product`.
  - **Diperbaiki di sesi ini:** pagar kode `hex` (seperti spec), dan
    satu nama file yang terpotong baris.
  - **Belum diputuskan sumbernya** (tidak ditulis di dokumen): apa yang
    boleh disebut `clients/`; penomoran file perubahan dan nasibnya saat
    diarsipkan; bagian kosong ditulis `- nothing` atau dibuang;
    pertanyaan yang sudah dijawab produk dihapus atau ditandai; tempat
    matriks bug dan skrip mutasi.
  - **Cek sebelum commit:** macOS `cargo test` penuh (FV15 dan FV17
    bersama) 1259 lolos, 1 gagal: test
    `a_debug_build_is_the_same_on_one_thread_and_on_many` (T451) gagal menaut karena `libhex_runtime.a`
    sedang dibangun ulang sesi lain di checkout ini; diulang sendiri,
    lolos. `cargo fmt` dan `cargo clippy` bersih.
- [x] **FV18: Skill `change` dan `apply`.** `change` menulis file
  perubahan tanpa kode. `apply` mengubah model dan test, menjalankan
  `hex test`, dan mencocokkan selisih halaman spec dengan file
  perubahan. `apply` tidak boleh melemahkan atau menghapus aturan yang
  tidak disebut di Ubah atau Hapus.

  Catatan hasil FV18 (2026-12-07; ditulis subagent Opus dalam dua
  putaran; diuji subagent Sonnet, sekitar 120 ribu token; `SKILL.md`,
  `change.md` dan `apply.md` dibaca utuh di sesi ini, `reference.md`
  lewat diff-nya):
  - **`skills/hex-formal/SKILL.md`** (86 baris): kapan skill dipakai,
    tabel langkah (`counterexample`, `model`, `wire` ditandai belum
    ditulis, dengan apa yang diikuti sampai ada), alurnya, dan enam
    aturan keras, masing-masing dengan alasannya: pertanyaan produk
    tidak dijawab; aturan tidak dilemahkan dan batas tidak dikecilkan;
    tiap klaim membawa batasnya; `step` murni; file perubahan sebelum
    kode; mulai dari `hex test` yang hijau.
  - **`change.md`** (141 baris): baca dulu (modul, halaman spec, sel
    tabel tiap status dan aksi yang disebut permintaan, pertanyaan dan
    perubahan yang sedang berjalan), nomor dan nama, isi tiap bagian,
    kapan sebuah pilihan menjadi pertanyaan produk, yang dilarang, dan
    laporan. Tidak menulis kode.
  - **`apply.md`** (180 baris): simpan "sebelum" di
    `target/formal-before/`; ubah tipe, `step`, aturan dan test; penjaga
    (aturan lama masih ada dengan kalimat dan daftar yang sama, badan
    fungsi aturan tidak berubah, batas tidak mengecil); bandingkan
    fakta; golden; arsip; laporan. Perbandingannya program `jq` atas
    `hex verify --json`, satu baris per fakta (aturan, saksi,
    peringatan, status, perpindahan, penolakan, tampilan), lalu `diff`:
    tiap baris selisih harus disebut sebuah butir file perubahan, dan
    tiap butir harus muncul sebagai baris selisih atau test Contoh.
    Penolakan dibaca dari teks tabel, karena JSON-nya tidak punya field
    untuk itu.
  - **`reference.md`** (549 baris) mendapat konvensi yang dipakai kedua
    langkah: tiga yang dijawab (D267 (ac)), dan yang dipilih di tugas
    ini (di bawah).
  - **Uji coba:** agen Sonnet yang hanya diberi folder skill dan
    permintaan "a paid order may be cancelled until it ships, money
    back", pada salinan `examples/formal/order`. Ia menulis
    `003-cancel-a-paid-order.md`, menaikkan pertanyaan 4 ("May an admin
    cancel a paid order?", jawaban sementara: ya, dipaku satu test),
    mengubah `(Paid, Cancel(_))` menjadi `RefundDue` dengan efek
    `PayBack`, menghapus error `AlreadyPaid`, menambah aturan "a shipped
    order is never cancelled" dan saksi "a paid order can be cancelled
    and paid back", empat test, lalu mengarsipkan filenya. Diperiksa di
    sesi ini: `hex test` lolos (12 test); `Formal.verify checked every
    reachable state, 12 states and 672 steps, at most 5 deep: 11 rules
    hold, 5 witnesses reached` untuk `Order` (tadinya 10 aturan, 4
    saksi); `App` tetap 4 aturan, 1 saksi; tidak ada aturan lama yang
    berubah. Perbandingan fakta versi akhir, dijalankan pada sebelum
    dan sesudah uji itu, memberi enam baris: perpindahan `Paid
    -[Cancel]-> RefundDue` di `Order` dan di kedua tampilan pesanan
    `App`, penolakan `AlreadyPaid` yang hilang, satu aturan dan satu
    saksi baru.
  - **Gesekan dari uji coba, diperbaiki di putaran kedua** (12 butir):
    kapan sebuah pilihan adalah pertanyaan; aturan "tidak pernah" butuh
    saksi; modul yang membungkus modul yang berubah (`App`); test yang
    memaku jawaban sementara dan urutan komentarnya; konstruktor yang
    tidak dihasilkan lagi; folder "sebelum" yang hilang antar perintah
    shell; penolakan tidak ada di perbandingan; tiap potongan selisih
    golden harus disebut sebuah butir; angka di README yang basi;
    `target/` tanpa `.gitignore`; sel tabel dikutip di butir Ubah;
    mulai dari `hex test` yang hijau. Putaran kedua belum diuji ulang
    oleh agen baru; hanya perintahnya yang dijalankan.
  - **Konvensi yang dipilih di tugas ini, belum ditanyakan** (ditulis
    di `reference.md` §4 dan §5, bisa diubah): jawaban sementara adalah
    bacaan yang paling sedikit mengubah perilaku sekarang, dan kalau
    tidak ada yang jelas begitu, tanya; test yang memakunya adalah
    Contoh; perubahan dunia ditulis sebagai butir `World:`, dan
    mengecilkannya butuh "ya" pengguna yang dikutip; konstruktor mati
    dihapus di perubahan yang sama; modul pembungkus mendapat bagian
    `follows <Modul>: ...` hanya kalau faktanya berubah; perbaikan
    `step` butuh file perubahan kalau ada fakta yang berubah, dan tidak
    kalau perbandingannya kosong.
  - **`examples/formal/order/spec/changes/002-guest-login.md`** kini
    menulis `- nothing` di bagian kosong, seperti 001.
  - **Kelemahan yang diketahui:** program `jq` memungut nama error dari
    teks sel tabel dengan pola; error yang nilainya memuat `|` atau
    kurung bersarang akan terpotong salah. `apply.md` dan `change.md`
    lebih panjang dari yang diniatkan (sekitar 120 baris).
  - **Cek:** hanya file Markdown yang berubah, jadi `cargo test` tidak
    dijalankan; tidak ada test yang membaca `skills/` atau file
    perubahan contoh.
- [x] **FV19: Skill `counterexample`.** Membedakan bug di `step` dari
  pertanyaan produk; yang kedua masuk `spec/questions.md` dengan
  jejaknya dan pilihannya, dan tidak diputuskan skill.

  Catatan hasil FV19 (2026-12-07; ditulis subagent Opus yang sama dalam
  dua putaran; diuji dua subagent Sonnet, sekitar 90 ribu token
  masing-masing; `counterexample.md` dibaca utuh di sesi ini, file lain
  lewat diff-nya):
  - **`skills/hex-formal/counterexample.md`** (156 baris): ulangi dan
    baca (baris ringkasan dengan batasnya, cara membaca jejak, tautan
    pemain, tujuh jenis masalah `Formal.kind` dan yang bukan masalah
    tetapi harus dibaca); golongkan menurut sumber; perbaikan `step`;
    pertanyaan; jalankan ulang; larangan; laporan. Langkah ini tidak
    pernah mengubah aturan, saksi, Contoh, batas atau golden.
  - **Penggolongan menurut sumber, bukan menurut yang tampak masuk
    akal.** Sumber: file perubahan, pertanyaan yang sudah dijawab, test
    Contoh, aturan lain dengan doc comment-nya, halaman spec yang
    di-commit (golden), doc comment tipe atau field. Empat hasil: (a)
    bug di `step` (ada sumber yang mengatakan lain); (b) aturan
    bertentangan dengan sebuah sumber (pertanyaan: mana yang menang;
    aturannya tidak diubah di sini); (c) belum ada yang memutuskan
    (pertanyaan); (d) dunia (dibesarkan boleh, dikecilkan tidak).
  - **Perbaikan `step`:** kalau `hex test` lolos dengan golden tidak
    berubah, tanpa file perubahan; kalau sebuah golden berubah, lewat
    `change` dan `apply`; kalau patahnya di tengah `apply`, perbaikannya
    milik perubahan itu. Tanpa test regresi: aturan yang menangkapnya
    memeriksanya di setiap keadaan.
  - **Uji coba pertama (bug):** `(AwaitingPayment, PaymentConfirmed)`
    tidak lagi mematikan `charging`, jadi konfirmasi kedua ditolak dan
    aturan "the provider's news is never refused" patah (`1 of 10 rules
    broken`). Agen menggolongkannya (a), mengutip doc comment field
    `charging`, memperbaiki satu baris itu; `Formal.verify checked every
    reachable state, 12 states and 672 steps, at most 5 deep: 10 rules
    hold, 4 witnesses reached`, 8 test lolos, golden tidak berubah, tanpa
    file perubahan. Diperiksa di sesi ini.
  - **Uji coba kedua (aturan lawan keputusan lama):** file perubahan 003
    menambah aturan "a cancelled order stays cancelled", yang patah oleh
    konfirmasi terlambat ke `RefundDue` (perubahan 001). Agen
    menggolongkannya (b), menulis pertanyaan 4 dengan jejak dan tiga
    pilihan, tidak memilih jawaban sementara (tidak ada yang jelas
    paling kecil), dan berhenti dengan cek tetap merah; aturan, `step`
    dan golden tidak disentuh. Diperiksa di sesi ini.
  - **Gesekan dari kedua uji, diperbaiki di putaran kedua** (13 butir):
    aturan keras 6 terbaca "merah: berhenti" untuk semua langkah; modul
    mana yang diberikan ke `hex verify`, dan masalah yang tercetak
    beberapa kali; golden yang gagal di samping aturan yang patah;
    golden dan `-update` tidak disebut di larangan; cara melihat "golden
    tidak berubah", dan cek tanpa golden (`App`); `hex fmt`; kata-kata
    aturan keras 5; mengambil alih perubahan yang setengah diterapkan
    dan dari mana "sebelum"-nya; "applied" untuk file yang masih di
    `spec/changes/`; penunjuk pertanyaan di file perubahan yang sedang
    diterapkan, dan menyingkirkan perubahan itu sebagai pilihan
    pengguna; bentuk pertanyaan tanpa jawaban sementara dan tempatnya;
    pengguna yang tidak bisa dihubungi; satu laporan kalau
    `counterexample` dijalankan dari dalam `apply`. Putaran kedua belum
    diuji ulang oleh agen baru; hanya perintahnya yang dijalankan.
  - **Ikut berubah:** `SKILL.md` (87 baris), `apply.md` (196; bagian 4
    kini menunjuk ke `counterexample.md`), `change.md` (142),
    `reference.md` (555; §3 tidak lagi menyuruh menyimpan tiap bug
    sebagai test, §5 mendapat bentuk pertanyaan tanpa jawaban
    sementara).
  - **Konvensi yang dipilih di tugas ini, belum ditanyakan:** aturan
    yang patah hanya dihitung sumber kalau ia menyisakan satu hal saja
    untuk `step`; `TooManyStates` tidak dijawab dengan `~maxDepth`;
    panic di dalam aturan diperbaiki lewat file perubahan; jawaban
    sementara yang mengubah aturan lewat file perubahan yang menyebut
    aturannya di Ubah; cek tanpa golden tidak punya halaman yang
    disepakati untuk dibandingkan.
  - **Belum disentuh:** pertanyaan 1 JsonStore menyimpan aturan yang
    lebih lemah di `App` sebagai "what the model does now", hal yang
    sekarang harus lewat file perubahan; contohnya dibiarkan.
  - **Cek:** hanya file Markdown yang berubah, jadi `cargo test` tidak
    dijalankan.
- [x] **FV20: Skill `model` dan `wire`.** `model` untuk konsep baru.
  `wire` untuk route, penyimpanan dan efek, dengan gerbang: urutan dari
  `Formal.paths` diputar ulang lewat handler asli dengan `Sqlite` di
  memori dan hasilnya dibandingkan dengan model. Bagian ini belum
  pernah dicoba; FV20 dimulai dengan sketsa, dan boleh menambah tugas.

  Catatan sketsa FV20 (2026-12-07; subagent Opus, sekitar 220 ribu
  token; gerbang dan route dibaca utuh di sesi ini, dan satu bug ditanam
  ulang di sini). Sketsanya di luar repo; salinannya sebagai bundle git
  di `target/formal-wire-sketch.bundle` (7 commit).
  - **Jawabannya ya:** dengan Hex sekarang, model `order` bisa
    disambungkan ke route bertipe (`@deriving(Http.Route)`) dan SQLite
    di memori, dan sebuah test bisa memutar urutan model lewat router
    asli (`Http.test`) dan membandingkan tiga hal sesudah tiap langkah:
    jawabannya, keadaan yang dimuat dari database, dan apa yang diminta
    dari klien pembayaran tiruan. `ok order 10 tests 6.20s`; `gate: 693
    sequences, 5855 steps, 1256 states probed, 27010 requests, 0
    sequences differ`.
  - **Susunan:** model pindah ke `src/domain/` tanpa perubahan kode
    (golden ikut ke `src/domain/testdata/`); `clients/Payments.hex` (27
    baris, record satu fungsi, dengan yang asli dan yang merekam);
    `shell/Tables.hex`, `Store.hex`, `Routes.hex` (25, 83, 148 baris);
    gerbang `shell/Routes.test.hex` (225 baris). `step`, aturan, dunia
    dan golden tidak berubah.
  - **Handler:** satu `apply` memuat, memanggil `App.step`, menyimpan
    (satu transaksi), menjalankan efek, lalu menjawab; `App.error` ke
    kode status dalam satu `switch` tanpa `_`. Seluruh `App` dimuat dan
    disimpan per permintaan.
  - **Lima bug shell yang ditanam, semuanya tertangkap:** field
    `charging` tidak disimpan; handler cancel menulis `Cancelled`
    sendiri; webhook `failed` membuat `PaymentConfirmed`; efek tidak
    dijalankan; efek dijalankan dua kali. Yang kedua **lolos** kalau
    gerbang hanya memakai `Formal.paths`: tiap cancel di urutan itu
    diterima model, dan jalan pintasnya memberi keadaan yang sama. Ia
    tertangkap setelah gerbang juga mengirim tiap aksi yang ditolak
    model di tiap keadaan yang dilewati (D267 (af)).
  - **`Formal.paths` untuk `App`:** butuh status, dan `App` hanya punya
    tampilan; sketsa menggabung semua tampilan menjadi satu status.
    Varian per tampilan: 35 urutan, 1530 permintaan, 2,0 detik, dan
    menangkap empat bug yang dicoba padanya.
  - **Tiga cara menyimpan** dicoba (D267 (ae)); yang dipakai: pembaca
    field dan `restore`.
  - **Yang kurang di Hex atau stdlib:** `paths` tanpa penolakan, dan
    tidak ada cara mendaftar keadaan sebuah report; `opaque` lawan
    penyimpanan; `pub` di file test tidak disebut spec, dan file test
    domain tidak bisa menyebut modul shell (siklus, 96 error untuk satu
    siklus); `Json.toJson` tidak ada (`Json.Codec.toJson` ada); pesan
    bantuan yang salah saat `App.t` men-derive `Json`; `Query` tanpa
    upsert; `Formal.verify` mencetak barisnya juga tanpa aturan; `hex
    build` menulis binary ke akar paket.
  - **Belum dicoba:** membuat sesi dan pesanan (model tidak punya
    aksinya); cookie bertanda tangan dan tanda tangan webhook;
    kegagalan provider, pengulangan dan idempotensi efek; dua
    permintaan yang berlomba; `--release` dan Linux.
  - **Usul tugas sesudah (ad) sampai (ag) dijawab:** FV20a, langkah
    `model` (termasuk yang dibutuhkan penyambungan: efek membawa
    sasaran, dunia yang bisa dipakai gerbang); FV20b, fungsi gerbang di
    stdlib kalau (af) = (A); FV20c, contoh `order` disambungkan di repo
    dari sketsa ini; FV20d, langkah `wire` dan uji cobanya.

  Keempat keputusan dijawab sesuai usul (D267 (ad) sampai (ag),
  2026-12-07), jadi keempat tugas itu berlaku.

  Catatan hasil FV20a, langkah `model` (2026-12-07; ditulis subagent
  Opus yang sama dalam dua putaran; diuji subagent Sonnet, sekitar 110
  ribu token; `model.md` dibaca utuh di sesi ini):
  - **`skills/hex-formal/model.md`** (148 baris): dua pemakaian (bagian
    `## <Modul> (new)` di dalam `apply`, atau model pertama sebuah
    proyek, tanpa "sebelum" dan tanpa perbandingan); sebelum menulis;
    urutan kerja dengan cek tiap bagian (tipe, `step`, aturan, saksi,
    dunia, `~status` dan `~canon`, golden); cek mutasi; yang dibutuhkan
    penyambungan; bergabung ke `App`; larangan; laporan.
  - **Cek mutasi adalah gerbang langkah ini:** untuk tiap aturan, `step`
    dirusak dengan sengaja, aturannya harus patah dengan jejak, lalu
    file dipulihkan (`cp`, `cmp`). Aturan yang tidak bisa dipatahkan
    mutasi apa pun tetap di daftar dan disebut di laporan.
  - **`reference.md` §2** (583 baris) mendapat yang diputuskan (ad),
    (ae), (ag): efek membawa sasarannya; dunia sebagai `pub let` di
    file test; pembaca field dan `restore` ditulis hanya ketika `wire`
    memintanya; aksi adalah data biasa.
  - **Uji coba:** proyek kosong dan permintaan "tiket dukungan" dalam
    prosa, dengan tiga kalimat "must always hold" dan beberapa hal yang
    sengaja tidak diputuskan. Agen menulis modul `Ticket` (113 baris)
    dan test-nya (162 baris): `Formal.verify checked every reachable
    state, 6 states and 72 steps, at most 3 deep: 3 rules hold, 6
    witnesses reached`, 7 test lolos, tanpa `_`. Ketiga aturan dari
    kalimat pemilik produk; empat pertanyaan dinaikkan dengan jawaban
    sementara (ditolak, keadaan tetap); tiap aturan patah oleh satu
    mutasi. Diperiksa di sesi ini.
  - **Gesekan, diperbaiki di putaran kedua** (8 butir): `App` untuk
    proyek satu modul; jawaban sementara ketika belum ada "sekarang";
    apa yang menjadi aturan dan apa yang menjadi test; bentuk saksi
    aturan akses; `mkdir -p target` dan `hex fmt` sebelum mutasi; doc
    comment di konstruktor (compiler memberi peringatan, D267 (x) belum
    dibuat); `spec/questions.md` yang masih rintisan; halaman dibaca
    sebelum `-update` menulisnya. Putaran kedua belum diuji ulang.
  - **Konvensi yang dipilih di tugas ini, belum ditanyakan:** proyek
    satu modul belum punya `App`; pasangan status dan aksi yang tidak
    diputuskan sumber mana pun ditolak sementara tanpa berhenti,
    kecuali kalau menolak itu sendiri kebijakan yang terasa (uang,
    akses); hanya kalimat "selalu" atau "tidak pernah" yang menjadi
    aturan, perilaku dalam prosa menjadi `step` dan test.
  - **Belum diuji:** pemakaian (1), modul baru di dalam `apply` dengan
    bagian `## App`.

  Catatan hasil FV20b, `Formal.follow` (2026-12-07; subagent Opus,
  sekitar 220 ribu token; fungsi dan teks spec-nya dibaca di sesi ini):
  - **`Formal.follow(report, ~start, ~send, ~expect, ~status=?)`** di
    `lib/hex/Formal.hex`, dengan tipe `difference`. Ia memutar urutan
    `paths`, satu sistem baru per urutan, membandingkan apa yang
    diberikan `~send` dengan apa yang dikatakan `~expect` sesudah tiap
    langkah, dan di tiap keadaan yang belum pernah diperiksa mengirim
    tiap aksi yang ditolak model (probe). `None` dari `~send` berarti
    sistem tidak punya pintu: selisih kalau model menerima aksinya.
    Laporan dengan tampilan tanpa status diikuti menurut semua tampilan
    sekaligus; tanpa keduanya, panic dengan pesan yang mengatakan apa
    yang harus diberikan.
  - **Yang dicetak:** satu baris ringkasan, selalu (`Formal.follow sent
    6 sequences (19 steps) and probed 9 states with 41 rejected actions:
    the system did what the model says`, atau `: 2 of 6 sequences
    differ`, dengan catatan kalau report-nya punya masalah, tidak
    lengkap atau sebuah sampel), lalu dua selisih terpendek: langkah
    sebelumnya dan apa yang diubah tiap langkah, langkah atau probe-nya,
    di mana kedua sisi berbeda (`model → system: saved.locked: false →
    true`, dengan mesin yang sama dengan jejak `verify`), dan kedua sisi
    utuh.
  - **Diubah dari bentuk yang diusulkan:** batas `'s: Show` ditambah
    (jejaknya mencetak keadaan); idiom test menjadi
    `Test.equal(Formal.follow(...)->Array.length, 0)`, karena
    `Test.equal(..., [])` mencetak tiap selisih utuh saat gagal (1,8 MB
    untuk satu bug di sketsa). Badan `paths` pindah tanpa perubahan ke
    `sequencesOf`, yang dipakai keduanya.
  - **Spec:** stdlib §7 (tipe, tanda tangan, butir `Formal.follow`; dan
    untuk (ad), item `pub` file test terlihat dari file test lain);
    reference §9 (untuk (ae), derive yang membuat nilai membuka tipe
    `opaque`; dicek dengan `@deriving(Json)` saja).
  - **Test:** `formal_follow_finds_where_a_system_differs_from_its_model`
    dengan enam snapshot: sistem yang mengikuti model (dan report
    dengan `~maxDepth`), bug yang hanya ditemukan probe, keadaan yang
    salah tersimpan, aksi tanpa pintu, report dengan tampilan, dan
    pesan panic. Snapshot pesan panic memuat nomor baris `Formal.hex`.
  - **Pada sketsa:** gerbang dengan `follow` 53 baris baru (file
    tersendiri sekitar 128 baris, lawan 225), hitungan yang sama (693
    urutan, 5855 langkah, 1256 keadaan diperiksa, 0 selisih), dan bug
    "handler cancel menulis `Cancelled` sendiri" tertangkap di probe
    pertama: `answer.0: 403 → 200`, `saved.orders[1].status: Cart →
    Cancelled`.
  - **Temuan, belum dikerjakan:** (1) `hex test` mengompilasi file
    biasa yang menyebut item `pub` sebuah file test; hanya `hex build`
    yang menolaknya. Spec mengatakannya apa adanya; menolaknya di `hex
    test` adalah tugas tersendiri (FV20e). (2) `hex fmt` tidak memotong
    klausa `where`, jadi tipe hasil `follow` tidak ditulis di sumbernya
    supaya barisnya di bawah 80 kolom. (3) `~canon` yang menamai ulang
    (simetri) akan membuat sistem yang benar tampak berbeda; butir spec
    mengatakannya.
  - **Cek sebelum commit:** macOS `cargo test` penuh 1260 lolos, 1
    gagal: `json::tests::a_key_seen_twice_keeps_its_first_place_and_its_last_value`
    di `hex-runtime` (menghitung objek yang tersisa: "an object is
    left", 1 lawan 0), file yang tidak disentuh tugas ini; diulang
    sendiri, lolos. Belum ditelusuri. `cargo fmt` dan `cargo clippy`
    bersih. Tidak ada perubahan runtime atau codegen, jadi tanpa
    penjaga benchmark dan tanpa Linux.

  Catatan hasil FV20c, contoh `order` disambungkan (2026-12-08; subagent
  Sonnet, sekitar 165 ribu token; `hex test` dijalankan ulang di sesi
  ini):
  - **Perubahan model lewat skill:** file perubahan
    `spec/archive/003-effects-name-their-order.md` (langkah `change`
    lalu `apply`): `Order.t` mendapat `id`, efek menjadi `Charge(order,
    amount)` dan `PayBack(order, amount)` (D267 (ag)), `App.make`
    menerima pesanan saja dan menyimpannya menurut id-nya. Perbandingan
    fakta `apply` kosong (221 baris di kedua sisi), golden tidak
    berubah, tidak ada aturan atau saksi yang bertambah atau hilang;
    empat test Contoh. 001 dan 002 ikut pindah ke `spec/archive/`.
  - **Susunan:** `src/domain/` (model dan golden), `src/clients/
    Payments.hex` (23 baris), `src/shell/Tables.hex`, `Store.hex`,
    `Routes.hex` (25, 81, 132 baris), gerbang `src/shell/
    Routes.test.hex` (117 baris, hanya `Formal.follow`), `migrations/
    app/` dari `hex db generate`, dan `main` yang sebenarnya. Penyimpanan
    cara (c) dan gerbang tulisan tangan tidak dibawa.
  - **`hex test`:** 12 test; `Formal.follow sent 693 sequences (5855
    steps) and probed 1256 states with 78931 rejected actions: the
    system did what the model says`; sekitar 6 detik, sebagian besar
    gerbangnya. Bug yang ditanam sekali di tempat (handler cancel
    menulis `Cancelled` lewat `Order.restore`): `557 of 693 sequences
    differ`, pertama di probe keadaan awal; dikembalikan.
  - **`crates/hex-cli/tests/formal.rs`:** jumlah test `order` 8 menjadi
    12, dan jalur golden relatif ke `src/`. Tidak ada snapshot yang
    berubah.
  - **Gesekan skill saat menerapkan 003** (13 butir); lima diperbaiki
    langsung di `reference.md` §4 dan `change.md`: field baru sebagai
    butir; modul pembungkus yang kodenya ikut berubah; aturan yang
    badannya berubah tanpa mengubah arti; Contoh dari perubahan lama
    yang harus berubah; dunia yang dibangun dengan cara lain.

  Catatan hasil FV20d, langkah `wire` (2026-12-08; subagent Opus
  berkonteks baru, sekitar 145 ribu token; `wire.md` dibaca utuh di sesi
  ini):
  - **`skills/hex-formal/wire.md`** (208 baris): kapan dan prasyaratnya;
    aturan shell (handler tidak memutuskan apa pun yang diputuskan
    `step`, dan cara melihat pelanggarannya saat meninjau); urutan kerja
    dengan cek tiap butir (susunan, dunia `pub`, klien, tabel dan
    migration, `restore` dan `Store`, route, satu `apply`, pemetaan
    error, `main`); gerbang (`~start`, `~send`, `~expect`, catatan
    pengamatan `{answer, saved, asked}`); cek gerbang itu sendiri (tiga
    bug ditanam, tiap-tiapnya harus membuat gerbang gagal); selisih yang
    muncul kemudian; larangan dan batas; laporan.
  - **Dijalankan penulisnya pada salinan sketsa:** penyimpanan yang
    membuang `refunded` (`192 of 693`), `Logout` yang menjawab tanpa
    `step` (`440 of 693`, pertama di probe), efek yang tidak dijalankan
    (`666 of 693`). **Temuan baru:** bug di pemetaan error ke kode
    status lolos, karena `~expect` memakai `Routes.status` yang sama;
    ditulis sebagai batas.
  - **Ikut berubah:** `SKILL.md` (kelima langkah kini punya filenya;
    aturan keras 3 menyebut `Formal.follow`), `apply.md`, `model.md`,
    `reference.md` (§1: `order` kini mengikuti susunan dan tersambung;
    jalur `order/src/domain/...`; §6 mendapat `hex db generate`).
  - **Uji coba oleh agen baru TIDAK sampai ke `wire`:** pada model
    `Ticket` dengan permintaan "buat tiket ini jalan" (cookie `customer`
    dan `agent=yes`), agen berhenti di langkah `change` menurut aturan
    keras 1: browser yang mengirim kedua cookie adalah kebijakan akses
    yang belum diputuskan. Ia menulis file perubahan untuk `App` (belum
    siap diterapkan) dan tiga pertanyaan (kedua cookie; siapa boleh
    membaca tiket; bagaimana tiket dibuka). Jadi `wire.md` belum pernah
    diikuti agen yang hanya membacanya.
  - **Gesekan dari uji itu, belum diperbaiki:** `SKILL.md` tidak
    mengatakan bahwa satu permintaan bisa merantai `change`, `model`,
    `apply`, lalu `wire`; file perubahan dengan butir yang belum
    diputuskan tidak punya bentuk; route yang hanya membaca tidak
    dibahas di mana pun (siapa boleh melihat apa tidak lewat `step`);
    membuat mesin baru (membuka tiket) adalah batas yang langsung
    terkena; apa yang dibawa efek kalau klien butuh lebih dari id
    (alamat email).
  - **Konvensi yang dipilih di tugas ini, belum ditanyakan:** proyek
    satu modul mendapat `App` lewat `change` sebelum `wire`; kode
    penyambungan (pembaca field, `restore`, dunia `pub`) tanpa file
    perubahan karena tidak mengubah fakta halaman; efek dijalankan
    sesudah transaksi commit; penolakan dijawab dengan status hasil
    pemetaan dan error-nya; seluruh `App` dimuat dan disimpan per
    permintaan sebagai batas, bukan aturan.
  - **Cek sebelum commit (FV20c dan FV20d bersama):** macOS `cargo
    test` penuh 1261 lolos, 0 gagal; `cargo fmt` dan `cargo clippy`
    bersih. Tidak ada perubahan runtime atau codegen.
  - **Sisa FV20:** uji `wire.md` oleh agen baru sampai gerbangnya;
    gesekan di atas; FV20e (`hex test` menolak file biasa yang menyebut
    item `pub` file test).

  Catatan hasil penutup FV20 (2026-12-09; FV20e oleh subagent Opus,
  sekitar 117 ribu token dan 6 menit; uji `wire` oleh subagent Sonnet
  berkonteks baru, sekitar 174 ribu token dan 9 menit; keduanya sejajar,
  teks skill diperbaiki langsung di sesi ini):
  - **FV20e, `hex test` menolak file biasa yang menyebut item file
    test.** Ternyata (ad) tidak pernah butuh perubahan compiler: `hex
    test` menambahkan item `X.test.hex` ke modul `X`, jadi item `pub`-
    nya terlihat dari mana saja. Sekarang `Resolver` (`crates/hex-types/
    src/resolve.rs`) mencatat rentang tiap file test (`test_files`) dan
    menolak pemakaian dari luar file test, untuk nilai, tipe,
    konstruktor dan modul: "value `actions` is an item of the test file
    `src/app.test.hex`", label "only test files see it", label kedua di
    tempat definisinya, dan saran memindahkannya ke `src/app.hex`. File
    modul itu sendiri yang menyebutnya tanpa nama modul mendapat pesan
    yang sama (dulu "defined later in this file"), dan item privat file
    test kini disebut privat terhadap file test itu. `hex build` dan
    LSP tidak berubah. Test: `a_test_files_pub_items_are_for_test_files_alone`
    di `crates/hex-types/tests/modules.rs` dan
    `a_test_files_pub_items_are_for_other_test_files_alone` di
    `crates/hex-cli/tests/formal.rs`, masing-masing satu snapshot.
    Kalimat stdlib §7 diperbarui. Tiga hal terbuka dicatat di D267.
  - **Gesekan uji `wire` yang pertama, diperbaiki sebelum uji ulang:**
    `SKILL.md` kini mengatakan satu permintaan bisa merantai beberapa
    langkah dan berhenti di mana; `reference.md` §4 mendapat bentuk
    butir yang belum diputuskan (`Status: waits for question N`, dan
    `apply` menolaknya); `wire.md` §2 butir 6 mendapat pintu yang
    membuat mesin baru dan route yang hanya membaca; `reference.md` §2:
    efek membawa apa yang diputuskan `step`, sisanya dicari klien.
  - **Uji ulang `wire` SAMPAI ke gerbang.** Pada model `Ticket` dengan
    permintaan yang kebijakannya sudah diputuskan (cookie `agent=yes`
    menang; customer membuka tiket lewat form; customer membaca
    tiketnya sendiri, agen semuanya; email lewat penyedia, alamat dicari
    dari nomor customer), agen merantai `change`, `apply` dengan `model`
    di dalamnya, lalu `wire`, tanpa berhenti. Hasilnya, dijalankan ulang
    di sesi ini: `ok desk 19 tests` (tadinya 7); `App` baru dengan 169
    keadaan dan 8450 langkah, 2 aturan dan 6 saksi; `Formal.follow sent
    12 sequences (72 steps) and probed 29 states with 1287 rejected
    actions: the system did what the model says`. Empat bug ditanam dan
    semuanya tertangkap: penyimpanan membuang `reopened` (`7 of 12`),
    handler `Close` tanpa `step` (`11 of 12`, di probe), `apply`
    menjawab "accepted" pada penolakan (`11 of 12`, di probe), efek
    tidak dijalankan (`11 of 12`). Handler-nya dibaca di sesi ini: tiap
    pintu hanya membangun aksi, dan halaman dijawab dari `App.listFor`.
  - **Gesekan uji ulang (13 butir), yang diperbaiki langsung:** pembaca
    field yang dibaca aturan modul lain adalah butir Add, bukan kode
    `wire`; celah di file perubahan yang ketemu saat `apply` kembali ke
    `change` dulu; penunjuk `// (spec/changes/NNN).` di atas doc
    comment, bukan di antaranya dan itemnya; `start` mengembalikan
    keadaan saja; klien yang butuh pencarian (alamat) menerima klien
    lain dan punya test sendiri; fungsi baca menerima apa yang dibawa
    permintaan dan mengembalikan baris polos; jawaban boleh apa saja
    yang hanya bergantung pada hasil (303); `nextId` di `main` adalah
    satu lebih dari id tertinggi, dan dua permintaan bersamaan adalah
    batas.
  - **Tidak diperbaiki, temuan untuk alat:** label aksi dengan record
    berisi `option` tampil sebagai `Browser Some Some OnTicket Reply` di
    halaman spec dan di baris `move` `facts.jq` (bersama FV13b); `{x}`
    satu field dibaca sebagai blok, dan tidak ada spread array.
  - **Konvensi yang dipilih, belum ditanyakan:** enam butir, di D267;
    yang paling perlu dilihat: permintaan yang menyebut pelaku sebuah
    aksi dianggap memutuskan bahwa pelaku lain ditolak.
  - **Cek sebelum commit:** macOS `cargo test` penuh 1263 lolos, 0
    gagal; `cargo fmt` dan `cargo clippy` bersih. Hanya `hex-types`
    (resolver) yang berubah, tanpa runtime atau codegen, jadi tanpa
    penjaga benchmark dan tanpa Linux.

### F6. Pemain: mesin keadaan yang bisa diklik

Diminta Damaera pada 2026-12-04 ("outputnya bisa playable, clickable,
state machine", lalu "rencanakan juga ui/diagramnya"). Ini membalik dua
butir "Tidak termasuk" (keluaran HTML, dan aplikasi seperti Quint
Studio), jadi masuk lewat keputusan: D267 (q) sampai (t), dijawab
Damaera pada hari yang sama, semuanya sesuai usulan (FV21).

Gagasannya: orang produk tidak membaca jejak, mereka memainkannya. Yang
dimainkan adalah `step` yang sama dengan yang jalan di produksi, bukan
salinan grafnya.

Yang tampil di satu halaman, per model:

```
Order                                  setiap keadaan yang bisa dicapai, 12 keadaan
+--------------------------+  +------------------------------------+
| Keadaan       AwaitingPayment |  | Diagram (status sekarang disorot)  |
|   owner: ByMember(1)     |  |  Cart -> [AwaitingPayment] -> Paid |
|   charge: Running   baru |  |                                    |
| Aturan                   |  | Tabel (baris sekarang disorot,     |
|   v paid orders ship     |  |  sel bisa diklik)                  |
|   v refunds are paid back|  +------------------------------------+
+--------------------------+
| Aksi                                                              |
|  [PaymentConfirmed] [PaymentFailed] [Cancel] [Expire]             |
|  Checkout: ditolak, AlreadyCheckedOut     Ship: ditolak, NotPaid  |
+-------------------------------------------------------------------+
| Jejak   1. Checkout(Member(1))   2. ...          [mundur] [ulang] |
+-------------------------------------------------------------------+
```

- **Keadaan sekarang,** dengan field yang berubah di langkah terakhir
  disorot (FV14 (a)), status aturannya di keadaan itu, dan arti status
  dari doc comment (D267 (j)).
- **Setiap aksi jadi tombol.** Yang diterima `step` bisa diklik; yang
  ditolak tampil redup dengan alasan penolakannya.
- **Jejak** dengan nomor langkah: klik satu langkah untuk kembali ke
  sana, lalu belok dengan aksi lain.
- **Pelanggaran bisa diputar:** setiap pelanggaran di laporan punya
  tautan yang memuat jejaknya, lalu maju dan mundur langkah demi
  langkah.
- **Diagram dan tabel ikut:** status sekarang disorot di diagram, baris
  sekarang disorot di tabel, dan sel tabel yang berisi perpindahan bisa
  diklik.
- **Per modul, bukan satu graf raksasa.** Setiap model punya pemainnya
  sendiri. Untuk reducer akar `App` yang dijelajah seluruh aplikasi,
  tetapi yang digambar beberapa diagram kecil berdampingan, satu per
  `~status` (status pesanan, status session), masing-masing menyorot
  statusnya sendiri. Quint sendiri tidak menggambar diagram dan
  meratakan semua modul menjadi satu mesin sebelum memeriksa; Quint
  Studio memecah per komponen (quint.sh, dibaca 2026-12-04).

Cara kerjanya (D267 (r) sampai (t)):

- **Server kecil, bukan file.** `hex verify --play` membangun program
  test seperti biasa, lalu program itu melayani halamannya di localhost
  dan memanggil `step` yang asli pada setiap klik. Jadi tidak ada batas
  ukuran, dan orang bisa main keluar dari `~within`.
- **Jejak ada di URL** (`/Order?t=0.3.5`, nomor aksi dari keadaan
  awal). Server tidak menyimpan apa-apa: setiap permintaan memutar
  ulang jejaknya dari awal. Tautan bisa dibagikan, dan tombol mundur
  browser bekerja.
- **Ditulis dengan Hex sendiri:** `Http`, `Html` dan htmx, di dalam
  `lib/hex/Formal.hex` atau modul privat di sampingnya. Tanpa WASM,
  tanpa `Ui` dari M8.
- **Diagramnya Mermaid** dari `Formal.diagram`, digambar `mermaid.js`.
  Tabel yang bisa diklik bekerja tanpa itu, jadi halamannya tetap
  berguna tanpa internet.

- [x] **FV21: D267 (q) sampai (t) dijawab** (2026-12-04): (q) pemain
  masuk sebagai fase F6, bukan syarat selesai; (r) server yang memanggil
  `step` asli dulu, halaman statis menyusul kalau diminta; (s) `hex
  verify --play`; (t) `mermaid.js` dari CDN, dengan tabel yang tetap
  bekerja tanpa itu.
- [x] **FV22: Spec.** Perintahnya, bentuk URL, dan apa yang tampil.
  Dari mana pemain tahu `~status` dan judul tiap model diputuskan
  bersama FV13, karena halaman `hex verify` butuh hal yang sama.
- [x] **FV23: Pemain satu model.** Keadaan, tombol aksi dengan alasan
  penolakan, jejak dengan mundur, status aturan di keadaan sekarang.
  Cek: test tingkat halaman lewat `Http.test` yang mengklik model pintu
  sampai satu penolakan dan satu pelanggaran; snapshot HTML-nya.

  Catatan hasil FV22 dan FV23 (2026-12-04; subagent Opus, sekitar 283
  ribu token; laporannya dibaca dan test-nya dijalankan ulang di sesi
  ini):
  - **`hex verify --play [--port <n>] [Modul...]`**: menghitung tiap
    laporan sekali, lalu melayani di 127.0.0.1 (port bawaan 4173; `0`
    minta port bebas) sampai Ctrl-C. `/` daftar model;
    `/<fungsi>?t=49.2.34` satu model pada satu jejak.
  - **Halaman model:** judul dan baris batas; status dan keadaan (satu
    field per baris) dengan apa yang diubah langkah terakhir (pembeda
    FV14, jadi separuh pertama FV24 sudah ikut); aturan `~always` di
    keadaan ini dan `~moves` untuk langkah terakhir; aksi per
    konstruktor (yang diterima berupa tautan, yang ditolak redup dengan
    error-nya, yang panic berkata begitu); jejak bernomor yang bisa
    diklik untuk mundur lalu belok. Jejak yang tidak bisa diputar ulang
    menyebut langkah dan sebabnya dan menawarkan awalan yang sah.
    Keadaan di luar `~within` diberi catatan.
  - **`~canon`:** pemain menampilkan keadaan seperti yang dikembalikan
    `step`, bukan bentuk kanonisnya.
  - **Di luar `hex test`:** kodenya di modul bawaan tersendiri,
    `lib/hex/FormalPlay.hex`, yang hanya dimuat build `--play`;
    `Formal.hex` tidak menyebut `Http` atau `Html`. Waktu `hex test`
    contoh `order` tidak berubah menurut subagent.
  - **Runtime dan codegen berubah:** `Http.serveLocal` (hanya
    127.0.0.1), mode runner `-verify play`, dan pendaftaran lewat
    `FormalPlay` di codegen.
  - **Cek sebelum commit:** macOS `cargo test` penuh 1242 lolos, guard
    `--stats-only` tanpa regresi, Linux arm64 1239 lolos dan 1 gagal:
    `publish_writes_the_versions_of_members_and_lines`, test `hex
    publish` yang goyah dan tidak terkait (gagal sekali di macOS hari
    ini juga, lolos saat diulang); semua test `Formal` dan pemain lolos
    di Linux.
  - **Celah:** `kill` pada proses `hex verify` saja meninggalkan proses
    servernya (Ctrl-C mematikan keduanya); nama `FormalPlay` masih bisa
    ditulis di file test walaupun isinya `pub(package)`; `--play` di
    akar workspace butuh `-p`; halaman tidak punya test `Http.test`,
    hanya e2e lewat soket.
- [x] **FV24: Selisih dan arti.** Field yang berubah disorot (FV14
  (a)); arti status dan aksi dari doc comment (D267 (j), FV13).
  Separuh pertama ikut FV22 dan FV23; separuh kedua selesai bersama
  FV13b-3 (2026-12-10): arti status, aksi dan error di tab Play dan
  Map.
- [x] **FV25: Diagram dan tabel yang ikut.** Status sekarang disorot;
  sel tabel bisa diklik.
- [x] **FV26: Pelanggaran bisa diputar.** Tautan per pelanggaran,
  maju, mundur, belok. Di jejak A, B, C: klik B untuk berhenti di sana,
  dan semua aksi yang mungkin dari B tampil sebagai tombol; memilih
  satu membuat cabang baru dari B (ditegaskan Damaera, 2026-12-04).

  Catatan hasil FV25 dan FV26 (2026-12-04; subagent Opus, sekitar 239
  ribu token; diff-nya dibaca, halamannya dilihat di browser, dan
  test-nya dijalankan ulang di sesi ini):
  - **Kursor di URL:** `/<model>?t=0.3.5&at=2`. `t` seluruh jejak, `at`
    berapa langkahnya yang sudah diambil (tanpa `at`: semuanya). Halaman
    selalu tentang keadaan sesudah `at` langkah. Jejak menampilkan semua
    langkah, yang di depan kursor redup; ada `start`, `back`, `forward`,
    `end`. Memilih aksi di langkah `at` membuat cabang baru: `at`
    langkah pertama ditambah aksi itu, sisanya dibuang. `at` yang salah
    disebut di halaman.
  - **Bagian "Problems and witnesses"** (`#problems`): tiap masalah dan
    tiap saksi yang tercapai, dengan kalimat laporannya, jenisnya, dan
    tautan yang memuat jejaknya. Masalah pada langkah yang ditolak atau
    panic memuat jejak sampai keadaan sebelum langkah itu dan menyebut
    aksinya. Kalau jejak di halaman persis jejak sebuah masalah atau
    saksi, bagian jejak berkata begitu. Daftar model menautkan "N
    problems" ke sana.
  - **Posisi jejak tidak dicari dengan `==`:** laporan sekarang
    mengingat kunjungan dan aksi tiap masalah (`foundAt`), jadi posisinya
    dibaca dari rantai induk. Saksi dicari ulang saat pemain dimulai,
    jadi `verify` tidak membayar apa-apa untuk itu.
  - **Tabel** (`#table`, hanya dengan `~status`): tabel `Formal.table`
    sebagai HTML, dari data yang sama (`cellsOf`). Baris status sekarang
    disorot; di baris itu, status tujuan menjadi tautan kalau ada aksi
    konstruktor kolom itu yang diterima dari keadaan ini dan sampai ke
    sana (aksi pertama menurut urutan `~actions`). Status di luar tabel
    (main melewati batas) disebut dalam satu baris.
  - **Diagram** (`#diagram`, sesudah tabel): teks Mermaid
    `Formal.diagram` ditambah `classDef` dan `class` untuk status
    sekarang, digambar `mermaid.js` dari CDN (D267 (t)); itu satu-satunya
    permintaan keluar, dan hanya pada model yang punya status.
  - **`~canon`:** jejak laporan lewat keadaan yang disimpan, jadi bisa
    tidak terputar ulang lewat `step` asli; halaman lalu berkata di
    langkah mana (ada test dengan model yang sengaja begitu). Di contoh
    `order` semua jejak terputar ulang.
  - **Dilihat di browser (sesi ini, contoh `order`):** daftar model,
    halaman `Order`, tautan saksi, kursor di tengah jejak, baris tabel
    yang disorot dengan tautannya, dan diagram yang digambar dengan
    status sekarang ditandai. Satu cacat diperbaiki di sini: tabel yang
    lebar menggeser seluruh halaman; sekarang bagian tabelnya saja yang
    bergulir.
  - **Klik tidak lagi melompat ke atas** (ditemukan Damaera saat
    mencoba, 2026-12-04): setiap klik memuat halaman baru, jadi tampilan
    kembali ke atas. Sekarang halaman punya satu skrip kecil sendiri
    (tanpa permintaan keluar) yang mengingat bagian tempat tautan
    diklik dan menaruh bagian itu di posisi layar yang sama di halaman
    berikutnya. Tanpa skrip semua tautan tetap bekerja, dari atas.
  - **Tabel pemain disederhanakan** (Damaera: "overwhelming",
    2026-12-04): sel hanya berisi status tujuan; sel tanpa perpindahan
    adalah titik redup, dan error penolakannya pindah ke tooltip sel
    (bagian Actions sudah menyebutnya untuk keadaan sekarang). `panicked`
    tetap terlihat. `Formal.table` dan halaman `hex verify` tidak
    berubah: di sana daftar penolakan itu bagian dari spec.
  - **Tidak ada perubahan di runtime atau codegen**, jadi guard
    benchmark dan Linux tidak dijalankan untuk tugas ini.
  - **Cek sebelum commit:** macOS `cargo test` penuh 1244 lolos, 0
    gagal; `cargo fmt` dan `cargo clippy` bersih.
  - **Celah:** panic di `step` sebagai masalah
    langkah dan saksi `~reachMove` yang langkahnya ditolak tidak punya
    test; status yang berisi spasi dipakai apa adanya sebagai id
    Mermaid (seperti `Formal.diagram` sejak awal).
- [x] **FV27: Banyak model dan `App`.** Halaman daftar model; untuk
  reducer akar, beberapa tampilan status berdampingan, diberikan lewat
  `~views` di `Formal.verify` (D267 (y)).

  Catatan hasil FV27 (2026-12-04; subagent Opus, sekitar 249 ribu
  token; halamannya dilihat di browser dan test-nya dijalankan ulang di
  sesi ini):
  - **`Formal.verify(~views=[("order 1", f), ...])`**: tiap tampilan
    sebuah nama dan fungsi status. Dua tampilan bernama sama, atau nama
    kosong, panic dengan pesan yang menyebutnya. `~status` dan `~views`
    boleh dua-duanya. `verify` tidak menggambar apa-apa, jadi `hex test`
    tidak membayar; yang menggambar mencoba ulang tiap aksi sekali
    untuk semua tampilan bersama.
  - **`Formal.page` dan `hex verify`:** sesudah tabel dan diagram
    `~status`, satu bagian per tampilan: `## View: <nama>`, lalu `###
    Table` dan `### Diagram`. `--json` mendapat `"views": [{name,
    statuses, moves, table, diagram}]` (`[]` kalau tidak ada).
  - **Pemain:** bagian keadaan menulis `nama: status` per tampilan;
    bagian baru `#views` berisi satu panel per tampilan (`#view-0`,
    ...) dalam grid yang membungkus, masing-masing dengan tabel (baris
    sekarang disorot, sel bisa diklik) dan diagramnya. Kalau `~status`
    juga diberikan, ia menjadi panel pertama (`#view-status`) dan
    `#table`/`#diagram` tidak ada; model yang hanya punya `~status`
    tampil persis seperti sebelumnya.
  - **Contoh:** `order` `App` punya "order 1", "order 2", "session
    s1", "session s2"; `jsonstore` `App` punya "browser b1", "key k1",
    "plan of user 1", "plan of user 2".
  - **Waktu mulai pemain** (subagent, mesin sibuk, sekitar ±0,3 detik):
    `order` 4,2–4,7 menjadi 4,9–5,0 detik; `jsonstore` 7,0–7,2 menjadi
    7,7–7,8 detik.
  - **Dilihat di browser (sesi ini, `order` `App`):** empat panel,
    empat diagram tergambar oleh satu skrip, status tiap tampilan di
    bagian keadaan, dan tautan sel "Cancelled" di panel "order 1"
    memindahkan hanya tampilan itu.
  - **Tidak ada perubahan di runtime atau codegen.**
  - **Cek sebelum commit:** macOS `cargo test` penuh 1251 lolos, 0
    gagal; `cargo fmt` dan `cargo clippy` bersih.
  - **Celah, belum diputuskan:** (1) kolom tabel tampilan adalah
    konstruktor terluar aksi `App` (`Browser`, `System`, `Provider`),
    jadi kolomnya sedikit dan labelnya berkata sedikit; (2) hampir tiap
    sel dan tiap status punya perpindahan ke dirinya sendiri, karena
    aksi mesin lain membiarkan tampilan ini apa adanya; (3) fungsi
    status yang panic saat menggambar tidak ditangkap (sama seperti
    `~status`); (4) nama status harus satu kata untuk Mermaid, jadi
    contoh menulis `Member7` untuk `LoggedIn(7)`; (5) di panel browser
    selebar 760 px panelnya satu kolom, berdampingan baru di layar
    lebar.
- [x] **FV27b: Apa yang digambar sebuah tampilan.** Menutup celah (1)
  dan (2) FV27 (D267 (z), dijawab 2026-12-05): sebuah tampilan `~views`
  hanya menggambar perpindahannya sendiri.

  Catatan hasil FV27b (2026-12-05; subagent Opus, sekitar 162 ribu
  token; diff-nya ditinjau dan halamannya dilihat di browser di sesi
  ini):
  - **Aturan:** di tabel, diagram dan `moves` sebuah tampilan, yang
    digambar hanya langkah yang diterima dan mengubah status tampilan
    itu. Langkah yang membiarkannya, penolakan dan panic tidak digambar.
    Kolom dinamai dari rangkaian konstruktor aksi seperti ditulis
    `Show`, tanpa nilai muatannya (`Browser("s1", OnOrder(1,
    Checkout))` menjadi `Browser OnOrder Checkout`); kolom yang tidak
    pernah memindahkan tampilan itu dibuang. Tampilan yang tidak pernah
    berpindah punya tabel tanpa kolom aksi.
  - **Yang bukan konstruktor** (bacaan subagent, masuk spec): isi string
    dan char, nama bertitik (`Map.fromEntries`, `Set.fromArray`, cara
    `Show` menulis `Map` dan `Set`), `NaN` dan `Infinity`. `Some` dan
    `None` ikut dihitung. Aksi tanpa konstruktor dinamai seperti
    sebelumnya.
  - **Tidak berubah:** semua yang digambar dari `~status` (halaman, JSON
    dan pemain model satu mesin sama byte demi byte; snapshot lamanya
    tidak berubah), dan `Formal.table`, `Formal.diagram`, `Formal.paths`,
    juga kalau diberi fungsi sebuah tampilan sebagai `~status`.
  - **Pemain:** tautan di baris status sekarang mengambil aksi pertama
    `~actions` yang rangkaian konstruktornya sama dengan kolom, diterima
    di keadaan ini, dan membawa tampilan itu ke status tersebut. Sel
    tampilan tidak punya tooltip penolakan. Bagian `#views` punya
    kalimat sendiri; panel `status` (kalau `~status` juga diberikan)
    tetap memakai aturan dan kalimat tabel status.
  - **Contoh `order` `App`:** "order 1" dan "order 2" masing-masing 7
    kolom (sebelumnya 3), "session s1" dan "session s2" 2 kolom (`Browser
    InSession Login`, `Browser InSession Logout`). `jsonstore` `App`: 2
    kolom per tampilan.
  - **Test:** `formal_views_draw_each_machine_of_a_model` diperbarui
    (snapshot `formal__verify_hall.snap`); baru:
    `formal_views_draw_only_their_moves` dengan snapshot
    `formal__verify_desk.snap` (rangkaian tiga konstruktor, muatan
    string berisi huruf besar dan kurung, kolom yang dibuang, tampilan
    yang tidak berpindah, tanpa panah ke diri sendiri, `moves` di JSON,
    tautan pemain yang melewati aksi sekolom yang tidak memindahkan
    tampilan).
  - **Dilihat di browser (sesi ini, `order` `App`):** empat panel dengan
    kolom baru, tanpa sel yang menunjuk ke statusnya sendiri; diagram
    tanpa panah ke diri sendiri; tautan "Cancelled" di panel "order 1"
    memindahkan hanya tampilan itu dan halaman tetap di tempatnya;
    `Checkout` dari keadaan awal bukan tautan karena ditolak
    (`LoginRequired`).
  - **Tidak ada perubahan di runtime atau codegen.**
  - **Cek sebelum commit:** macOS `cargo test` penuh 1258 lolos, 0
    gagal; `cargo fmt` dan `cargo clippy` bersih.
  - **Celah:** (1) aksi milik tampilan itu yang tidak mengubah statusnya
    tidak terlihat di tampilan (dari status saja tidak bisa dibedakan
    dari aksi mesin lain); (2) muatan berupa variant ikut memecah kolom
    (`Login(Member(Gold))` menjadi `Login Member Gold`), jadi aksi
    dengan banyak nilai variant bisa memberi banyak kolom; (3) tabel
    "order 1" (7 kolom, judul tiga kata) lebih lebar dari panelnya dan
    digulir di dalam panel; (4) bagian aksi pemain masih dikelompokkan
    per konstruktor terluar (`Browser 5/34`); celah (3) sampai (5) FV27
    tetap.
- [x] **FV28: Halaman statis** (`hex verify --html <folder>`): halaman
  spec sebagai HTML, dan graf yang sudah dijelajah supaya bisa diklik
  di dalam batasnya tanpa server. Hanya untuk dunia kecil (35 ribu
  keadaan muat, 1,9 juta tidak). Menyusul, kalau diminta (D267 (r)).

  Catatan hasil FV28 (2026-12-12): `hex verify --html <folder>` menulis
  `index.html` dan satu berkas per pemeriksaan model (`<fungsi>.html`,
  atau `Modul.fungsi` kalau dua modul berbagi nama). Berkasnya halaman
  `Formal.page` sebagai HTML, lalu graf yang run simpan: tiap keadaan,
  dan tiap aksi yang dicoba pada keadaan yang diperluas. Aksi yang
  diterima tautan ke keadaan tersimpan (`#s-N` di berkas yang sama);
  yang ditolak menampilkan errornya; keadaan yang tidak diperluas
  berkata begitu dan tidak punya aksi. Membuka berkas dan mengikuti
  tautan tidak memanggil `step` dan tidak butuh server: yang bisa
  dibuka salinan graf yang run simpan. Lebih dari 35.000 keadaan
  tersimpan: halamannya tetap, grafnya tidak, dengan kalimat yang
  menyebut jumlahnya. Diagram tetap `mermaid.js` dari CDN, seperti
  pemain; tabel dan graf tidak butuh jaringan. Status 1 kalau laporan
  punya masalah atau pemeriksaan gagal, dan berkas yang sempat dihitung
  tetap ditulis. Modulnya `FormalHtml`, hanya dimuat build `--html`.
  - **Test:** `hex_verify_html_writes_the_page_and_the_explored_graph`
    (pintu: spec, tabel, tautan `#s-N` ke keadaan yang ada, status 0),
    `hex_verify_html_writes_a_broken_model_and_an_unavailable_check`
    (status 1, halaman masalah, pemeriksaan yang gagal disebut
    unavailable), dan
    `hex_verify_html_omits_a_graph_past_thirty_five_thousand_states`
    (rantai 35.001 keadaan: kalimat batas, tanpa `#s-0`).
  - **Cek:** `cargo fmt`, `cargo clippy`, `cargo test` penuh di macOS.
    Satu gagal, `formal_follow_finds_where_a_system_differs_from_its_model`:
    `hex fmt` sempat merapikan tanda tangan fungsi yang tidak terkait,
    jadi nomor baris panic-nya bergeser. Rapikan itu dikembalikan;
    snapshot tidak berubah. Tes itu dan tes `--html` dijalankan ulang,
    lolos. `bench/check.sh --stats-only` tanpa regresi.
- [x] **FV29: Tata letak pemain seperti Quint Studio.** Diminta Damaera
  (2026-12-05: "uinya kalau bisa dimiripin dengan ui nya quint.sh,
  layoutnya aja, bukan themenya"), sesudah melihat video demo di
  quint.sh/product. Hanya susunannya yang ditiru; warna, huruf, logo dan
  kalimatnya tetap milik pemain ini. Pemetaannya (usul sesi ini, belum
  dibantah):
  - **Kerangka:** bilah samping kiri di setiap halaman (nama paket,
    lalu tiap model per modul dengan lencana jumlah masalah, yang
    sedang dibuka ditandai) dan isi di kanan; di layar sempit bilah itu
    naik ke atas isi.
  - **Halaman `/` (dasbor):** judul paket; sebaris kartu angka
    (masalah, aturan yang berlaku, saksi yang tercapai, model); lalu
    kartu per model (modul, judul, status, batasnya). Garis penghubung
    antar kartu tidak digambar: hubungan antar modul tidak ada di
    laporan.
  - **Halaman model:** kepala (modul, judul, lencana lengkap atau
    tidak dan jumlah masalah, baris ringkasan `verify`); tab sebagai
    tautan biasa dengan jejak tetap di URL: Play, Problems (dengan
    lencana), Rules, Map.
  - **Tab Play:** jejak sebagai deretan langkah mendatar bernomor di
    atas (mulai, lalu tiap aksi; langkah sekarang ditandai, yang di
    depan diredupkan, langkah tempat aturan patah bergaris merah),
    lalu dua kolom: keadaan dan apa yang berubah di kiri dengan aksi di
    bawahnya, tabel dan diagram (atau panel tampilan) di kanan.
  - **Tab Problems:** satu kartu per pelanggaran dan saksi: nama
    aturan, kalimat `verify`, deretan langkahnya, dan "play it".
  - **Tab Rules:** aturan dan saksi dengan hasilnya, dan apakah
    berlaku di keadaan sekarang.
  - **Tab Map:** tabel dan diagram utuh (atau semua panel tampilan)
    selebar halaman.
  Yang tidak ditiru karena tidak ada padanannya di sini: properti yang
  ditandai benar atau salah per bagian (butuh refleksi, M7), coverage
  oleh test, usulan perbaikan, dan MCP. Sesudah FV15, karena menyentuh
  `FormalPlay.hex` dan test yang sama.

  Catatan hasil FV29 (2026-12-05; subagent Opus, sekitar 227 ribu
  token; halamannya dilihat di browser dan CSS-nya dirapikan di sesi
  ini):
  - **Kerangka:** `nav.side` (nama pemain, tautan `Models`, tiap model
    per modul dengan lencana jumlah masalah, yang dibuka ditandai
    `aria-current="page"`) dan `main.content`. Nama paket tidak
    tampil: pemain tidak diberi tahu nama itu, dan meneruskannya butuh
    perubahan CLI.
  - **`/`:** empat kartu angka (masalah, aturan yang berlaku, saksi
    yang tercapai, model) dan satu kartu per model (modul dan fungsi,
    judul, lencana status, batasnya); model yang gagal tampil dengan
    kegagalannya.
  - **Halaman model:** kepala (modul dan fungsi, judul, lencana
    jangkauan dan masalah, baris ringkasan) dan tab sebagai tautan di
    `nav.tabs`: Play (tanpa `tab`), `tab=problems`, `tab=rules`,
    `tab=map`; `t` dan `at` ikut di tiap tautan, dan `tab` yang tidak
    dikenal jatuh ke Play. Tab-nya tautan biasa dengan
    `aria-current="page"`, bukan `role="tab"`, karena tiap tab memuat
    halaman baru.
  - **Play:** `#trace` sebagai deretan langkah bernomor (apa yang
    diubah tiap langkah menjadi tooltip), lalu `#state` dan `#actions`
    di kiri dan `#diagram` (atau diagram tiap tampilan, bertumpuk) di
    kanan. Tabel tidak ada di tab ini.
  - **Problems:** satu kartu per pelanggaran dan saksi, dengan deretan
    langkahnya dan "play it". **Rules:** tiap aturan dan saksi dengan
    hasilnya di laporan dan di keadaan sekarang. **Map:** tabel dan
    diagram, atau panel tiap tampilan, seperti sebelumnya; tautan sel
    tetap di tab Map.
  - **Tambahan subagent:** di Play, bagian keadaan menulis "Broken
    here: ..." dengan tautan ke tab Rules, supaya jejak sebuah masalah
    tetap berkata aturan mana yang patah; tab Rules dan Map menulis di
    langkah mana halaman berdiri. Lencana masalah menghitung masalah
    saja, bukan saksi.
  - **Dirapikan di sesi ini (hanya CSS):** judul model yang panjang
    membungkus di bilah samping; di bawah 800 px bilah samping menjadi
    satu baris ringkas di atas isi (sebelumnya memenuhi layar pertama);
    di bawah 1100 px, saat Play satu kolom, diagram tampil di antara
    keadaan dan aksi, dan diagram tampilan berjajar dua.
  - **Lebar:** dua kolom di Play mulai 1100 px; bilah samping 15rem.
  - **Dilihat di browser (sesi ini, `order`):** dasbor dengan empat
    kartu angka dan tiga kartu model; halaman `Order` dengan deretan
    langkah, keempat tab, dan kartu saksi dengan "play it"; pada 1440
    px dua kolom (564 px masing-masing) dengan empat diagram tampilan
    `App` di kanan; pada 480 px bilah samping setinggi 76 px dan urutan
    keadaan, diagram, aksi; tab Map `App` dengan panel tiap tampilan.
  - **Tidak ditiru:** garis antar kartu, properti yang ditandai per
    bagian, coverage oleh test, usulan perbaikan, MCP.
  - **Tidak ada perubahan di runtime atau codegen.** `Formal.hex`
    hanya mendapat `coveredOf`.
  - **Cek sebelum commit:** macOS `cargo test` penuh 1260 lolos, 0
    gagal (sebelum perapian CSS); sesudahnya `cargo test -p hex-cli
    --test formal` 16 lolos. `cargo fmt` dan `cargo clippy` bersih.
  - **Celah:** nama paket tidak tampil; panel tabel "order 1" di tab
    Map masih lebih lebar dari panelnya dan digulir di dalamnya; daftar
    aksi `App` (68 aksi) panjang; tema gelap dan terang hanya dilihat
    yang gelap.

F6 butuh FV13 (perintah `hex verify`), FV7 (fungsi `verify...`
ditemukan), FV14 (a) dan FV5. Ia bukan syarat selesai rencana ini
(D267 (q)).

### F7. Sesudah pemakai nyata pertama (disetujui Damaera 2026-12-11)

Dari cek "Kapan selesai" dan percobaan contoh-mail di atas `Formal`
(bagian "Cek "Kapan selesai" dan contoh-mail", nomor temuan di sana).
FV30 sampai FV32 menutup butir "Kapan selesai" yang belum terpenuhi;
sisanya dari contoh-mail. Yang butuh keputusan ditanyakan di D340.
Pembanding tiap tugas yang menyebut contoh-mail: salinan model
2026-12-08, tulisan tangan (`orig/`) dan `Formal` (`formal/`, dengan
`RUN.md` dan `mutants-formal.mjs`), di
`target/small-email-formal-2026-12-11.tar.gz` worktree `formal-verify`
(tidak di-commit: kode proyek lain).

contoh-mail memakai `Formal` sejak 2026-12-11 (commit `fa90ed8` di
sana, disetujui Damaera): `Check.hex` dan `main.hex` dihapus,
`pnpm spec:check` memakai `hex test` dan lolos dalam 6 menit dengan
Hex `b3901e7` di `~/.hex/bin` (hasil mutasi sama per mutan). Matriks
bug tidak lagi diperiksa sampai 12 langkah, tetapi sampai pelanggaran
terdalam tiap bug.

- [x] **FV30: Linux untuk `Formal`.** Test `formal` (`crates/hex-cli/
  tests/formal.rs`, termasuk kedua contoh dengan kedua backend) di
  Linux arm64 (`--quick`, Docker) dan x86-64. Bukti: run Linux terakhir
  2026-12-04, sebelum FV20c (SQLite dan gerbang `follow`), FV8, FV13b
  dan FV16c (task paralel); x86-64 belum pernah. Cek: test `formal`
  lolos di keduanya.

  Catatan hasil FV30 (2026-12-12): `scripts/linux.sh cargo test -p
  hex-cli --test formal`, 25 test, 0 gagal.
  - **arm64** (native): lolos, 364 detik. Termasuk
    `formal_examples_pass_with_both_backends` (contoh `order` dan
    `jsonstore`, Cranelift dan LLVM).
  - **x86-64** (`--platform linux/amd64`, ditiru): lolos, 574 detik,
    image `hex-linux:amd64`. x86-64 belum pernah menjalankan test ini.
- [x] **FV31: Satu perubahan produk nyata lewat `change` dan `apply`,
  di-commit.** Tempatnya D340 (a). Bukti: di repo hanya 003 dan 004,
  keduanya tanpa fakta yang berubah. Cek: file perubahan di
  `spec/archive/`, perbandingan fakta `apply` yang tidak kosong dan
  semuanya disebut butir file itu, tidak ada aturan lama yang berubah
  tanpa butir Ubah, `hex test` lolos.

  Catatan hasil FV31 (2026-12-11; langkah `change` lalu `apply` diikuti
  di sesi ini, tiap bagian `change.md` dan `apply.md` berurutan):
  permintaan D340 (a), "a paid order may be cancelled until it ships,
  money back", menjadi `examples/formal/order/spec/archive/
  005-cancel-a-paid-order.md`.
  - **File perubahan:** `Cancel` pada `Paid` oleh pemilik dan oleh admin
    menjadi `RefundDue` dengan `PayBack(order, captured)` (tadinya
    ditolak `AlreadyPaid`); arti `Cancel` dan `RefundDue` berubah; aturan
    baru "a shipped order is never cancelled" dan saksi "a paid order
    can be cancelled and paid back"; error `AlreadyPaid` dihapus (juga
    barisnya di kode status `shell/Routes.hex`); bagian `App` dengan
    dua butir `follows Order`; tiga Contoh. Pertanyaan 4 baru di
    `spec/questions.md`: "May an admin cancel a paid order?", jawaban
    sementara ya (seperti sebelum dibayar), dipaku
    `testAnAdminCancelsAPaidOrder` (`PROVISIONAL`).
  - **Penjaga:** utuh: tidak ada aturan atau saksi lama yang berubah
    kalimat, daftar atau badannya (baris `-` di `.test.hex` hanya daftar
    `~reachMove` yang ditulis ulang untuk menambah satu); tidak ada batas
    yang mengecil.
  - **Perbandingan fakta** (`facts.jq` atas `hex verify --json`), enam
    baris, semuanya disebut butir: perpindahan `Paid -[Cancel]->
    RefundDue` di `Order` dan di tampilan "order 1" dan "order 2" `App`,
    penolakan `Paid -[Cancel]-> AlreadyPaid` yang hilang, satu aturan,
    satu saksi. Potongan golden (`Order.spec`, `Order.diagram`) juga
    semuanya disebut butir.
  - **Ringkasan:** `Order` dari `10 rules hold, 4 witnesses reached`
    menjadi `Formal.verify checked every reachable state, 12 states and
    672 steps, at most 5 deep: 11 rules hold, 5 witnesses reached`;
    `App` tetap `3064 states and 208352 steps, at most 14 deep: 4 rules
    hold, 1 witness reached`; gerbang `Formal.follow sent 724 sequences
    (6137 steps) and probed 1272 states with 79698 rejected actions: the
    system did what the model says` (tadinya 693). `hex test`: `ok order
    15 tests`.
  - **Angka basi diperbaiki:** README contoh (tabel dunia dan baris
    ringkasan), `skills/hex-formal/reference.md` (baris ringkasan dan
    gerbang), dan contoh `AlreadyPaid` di `change.md` dan `apply.md`
    (kini `AlreadyShipped`). Test `formal`: contoh `order` 15 test,
    snapshot `play_order_actions` (`Cancel 2/7` pada pesanan yang
    dibayar) dan `verify_example_order`.
  - **Cek:** `cargo test` penuh di macOS (67 suite, 1.331 lolos),
    `cargo fmt`, `cargo clippy`.
  - **Untuk Damaera:** pertanyaan 4 menunggu jawaban produk.
- [x] **FV32: `hex test` menolak `Formal` di file biasa,** seperti `hex
  build` (dan `Test`, `Bench`, `Fuzz`, yang sama celahnya). Bukti: file
  `Use.hex` yang memanggil `Formal.verify` lolos `hex test`, ditolak
  `hex build`. Cek: snapshot pesan yang sama dengan `hex build`.

  Catatan hasil FV32 (2026-12-12): `hex test` hanya menyusun modul yang
  punya `.test.hex` atau contoh di doc comment, jadi `Use.hex` yang
  hanya dijangkau dari `src/main.hex` tidak pernah dimuat. `build_tests`
  kini juga menyusun program dari `src/main.hex` (loader yang sama) dan
  mencetak diagnostik `outside_tests` untuk file yang belum ada di
  resolusi test; file yang sudah disusun test dilaporkan sekali. Berkas
  itu tidak masuk binary test. `hex verify` memakai `build_tests`, jadi
  sama. Spec stdlib §7 satu kalimat. Test: `Use.hex` (`Formal.verify`)
  dipanggil dari `main` di `test_modules_are_only_in_test_files`; pesan
  `Test`, `Bench` dan `Formal` sama dengan `hex build` (jalur `./src`
  dan `src` sudah berbeda sebelumnya); pengganti `<lib>` juga pada
  stderr test.
  - **Cek:** `cargo fmt`, `cargo clippy -p hex-cli`, `cargo test` penuh
    di macOS (67 suite, 1.333 lolos, 2 diabaikan).
- [x] **FV33: Run yang hijau tidak mencetak masalah yang diharapkan**
  (D340 (b)). Bukti: 1.127 baris untuk `ok prototype 2 tests`. Cek:
  `hex test` contoh-mail yang lolos mencetak baris ringkasan `Formal`
  saja (D267 (p)); test yang gagal tetap mencetak semuanya.

  Catatan hasil FV33 (2026-12-11): runner (`hex-runtime/src/test.rs`)
  menahan `Console.log` setiap test, subtest dan input korpus fuzz
  (`capture`, yang dulu hanya untuk contoh dan `hex verify`), lalu
  mencetaknya tepat di atas `--- FAIL:` kalau kasus itu (atau subtest-nya)
  gagal, atau di atas `--- PASS:` dengan `-v`. Kasus yang lolos hanya
  mencetak baris yang ditulis lewat intrinsik baru `Test.logAlways`
  (pub(package), `hex_test_log_always`; di luar test sama dengan
  `Console.log`): baris ringkasan `Formal.verify`/`sample` dan baris
  pertama `Formal.follow` (sama-sama "berapa jauh pemeriksaannya";
  peringatan dan masalah ikut ditahan). Urutan keluaran kini mengikuti
  urutan test, bukan urutan selesai. `hex verify` tetap menaruh yang
  dicetak di bawah kegagalannya ("printed:"). Spec stdlib §7 (Output,
  tanpa "not built yet") dan bantuan `hex test` menyebutnya.
  - **contoh-mail** (`hex test` debug, model 2026-12-08): lolos, 23
    baris (22 ringkasan `Formal.verify` dan baris paket), lawan 1.127;
    127 detik pada load sekitar 13–50. Harapan B2 diubah (3 jadi 4):
    status 1, keluaran utuh B2 (ringkasan, peringatan, jejak) di atas
    `--- FAIL: testEachBugAlone/B2`, subtest lain yang lolos satu baris.
  - **Test:** baru `hex_test_prints_what_a_test_wrote_only_when_it_fails`
    (e2e: lolos diam, gagal di atas `--- FAIL`, subtest dengan hasilnya
    sendiri, `-v`). Test `formal` yang memeriksa jejak dari `test...`
    yang lolos kini memakai `-v` (snapshot hanya bertambah `--- PASS:`);
    `formal_verify_functions_are_model_checks` memeriksa bahwa peringatan
    hanya muncul dengan `-v`. `follow_neither` hanya nomor baris panic.
    Test lain yang membaca cetakan test yang lolos ikut memakai `-v`
    (`docs_site_builds`, `symmetry_mistakes_panic_with_what_to_change`);
    snapshot `hex-types` `formal_is_only_in_test_files` hanya urutan
    modul termuat (`hex/Test.hex` kini dimuat sebelum `core/Console.hex`).
  - **Cek:** `cargo test` penuh di macOS (dengan perbaikan test di atas
    dijalankan ulang satu per satu), `bench/check.sh --stats-only` tanpa
    regresi. Linux arm64 `--quick` (Docker, klon commit 743e71e): 350
    lolos, 2 gagal karena waktu pada load sekitar 58–75
    (`router_routes_errors_and_middleware` connection reset,
    `timeout_sleep_and_isolate` urutan `fast`/`slow`); keduanya lolos
    saat dijalankan ulang sendiri.
- [x] **FV34: Cache build release** untuk `hex test -release` dan `hex
  verify --release`. Bukti: 45–62 detik build LLVM di setiap run
  contoh-mail, juga tanpa perubahan sumber; `hex verify --release` 117
  detik. Cek: run kedua tanpa perubahan tidak membangun ulang (waktu
  build di bawah 2 detik), dan perubahan satu file membangun ulang.

  Catatan hasil FV34 (2026-12-11): build `--release` (juga `hex build
  --release`) menyimpan objek LLVM build terakhirnya di
  `target/cache/<binary>-release` (`-<target>` untuk target lain), dengan
  kunci dua hash 64-bit atas bentuk program sesudah lowering (teks
  `Debug` IR), nama binary, target, dan versi, ukuran dan waktu
  executable `hex` (supaya `hex` yang dibangun ulang tidak memakai objek
  lama). Kunci sama: objek dipakai apa adanya, lalu hanya link. File
  ditulis lewat rename; file rusak atau dari format lain dihitung tidak
  ada. `HEX_BUILD_STATS` menyebut "compiled with LLVM" atau "taken from
  the release cache". Bantuan `hex build` menyebutnya.
  - **contoh-mail** (salinan 2026-12-11, `hex` release dari cabang ini,
    `DEPTH=1 READS=0 hex test -release -run verifyFixedDesign`, load
    sekitar 7): run pertama 35,9 detik (build LLVM), run kedua dan
    ketiga 0,74 dan 0,71 detik seluruhnya; satu baris ditambah di
    `Prototype.hex` membangun ulang ("compiled with LLVM", 36,0 detik
    dengan `hex` debug). `DEPTH=12` dari cache: 22,0 detik seluruhnya,
    21,3 di antaranya pemeriksaan. Cache `-test` dan `-verify` terpisah
    (4,3 dan 4,0 MB).
  - **Test:** `rebuilds_use_the_build_cache` (e2e) kini juga di run
    release (`HEX_E2E_RELEASE`): file cache, binary sama dari cache,
    pesan stats, modul berubah dibangun ulang, cache rusak diabaikan;
    `hex_verify_writes_the_page_of_each_model_check` (formal): `hex
    verify --release` kedua memakai cache dengan halaman yang sama.
  - **Diganti D383 (2026-12-25):** cache-nya kini per unit, di
    `target/cache/<binary>.release`; `HEX_BUILD_STATS` menyebut "N units
    compiled".
- [x] **FV35: Laporan yang diharapkan bermasalah** (D340 (c)). Bukti:
  matriks 21 bug hanya di `test...` dan README. Cek: matriks contoh-mail
  sebagai pemeriksaan model yang hijau kalau dan hanya kalau aturan dan
  jejak terpendeknya sesuai; muncul di `hex verify` dan `--json`.

  Catatan hasil FV35 (2026-12-11; D357 (a) dan D359 (C) seperti
  diputuskan): `~expect: array<(string, int)>=?` di `verify` saja.
  Pasangan cocok dengan masalah lewat nama (aturan, saksi, atau
  `"step"`) dan `steps`. Laporan menyimpan semua masalah (`actual`);
  `problems` hanya yang tidak diharapkan ditambah satu masalah `Expected`
  per pasangan yang tidak cocok ("rule "x" was expected broken after 3
  steps, but holds"; untuk saksi "..., but is reached", untuk `"step"`
  "..., but did not"). Masalah bernama sama dengan panjang lain diganti
  masalah `Expected` di tempatnya, pesannya harapan lalu masalah itu
  ("..., but rule "x" is broken after 4 steps:" dan jejaknya).
  - **Pembaca:** baris ringkasan `6 of 27 rules broken, as expected` (`(5
    as expected)` kalau sebagian; begitu juga saksi); yang diharapkan
    tetap dicetak dengan baris pertama berakhir `, as expected` (ditahan
    kalau lolos); halaman: hasil aturan `broken after 3 steps, as
    expected` dan bagian `## Expected problems`; `--json`: `rules[].result`
    sama dengan halaman, dan `expected` (bentuk `problems`) hanya di check
    yang punya masalah yang diharapkan, supaya dokumen lain tidak
    berubah; pemain: kartu di Problems bertanda `ok`, chip `~expect`,
    tanpa lencana.
  - **Tambahan di luar teks keputusan:** nama di `~expect` yang bukan
    aturan, saksi, atau `"step"` panik sebelum run ("check its
    spelling"), seperti `~neverAccepted`. D359 (C) berlaku untuk
    `~expect` yang **berisi** pasangan: `~expect=[]` sama dengan tidak
    diberi. Alasannya D340 (g): `option` tidak bisa diteruskan ke `=?`,
    jadi pembungkus seperti `check` di contoh-mail menulis
    `~expect=expect->Option.getOr([])`, dan run desain yang benar lewat
    pembungkus itu akan kehilangan pemeriksaan `NeverAccepted` kalau
    daftar kosong dihitung "diberi".
  - **Test:** `testExpectedProblemsAreNoProblems` (juga `~expect=[]`
    yang mengembalikan `NeverAccepted`), `testAnExpectationNotMetIsAProblem`,
    `testAMisspeltExpectationPanics`, dan e2e baru
    `hex_verify_shows_what_was_expected` (`hex test`, `-v`, halaman,
    `--json`, tab Problems pemain). Snapshot lain hanya nomor baris panic
    (`follow_neither`).
  - **contoh-mail** (salinan FV36, tidak di-commit): `testEachBugAlone`
    diganti 21 model check `verifyBug1` sampai `verifyBug21` lewat
    `check(..., ~expect=...)`, dengan panjang tiap aturan dari run
    matriks lama. `hex test` lolos, 23 test, 66 detik (matriks lama 123
    detik, kini paralel per model check), tiap baris
    `N of 27 rules broken, as expected`. `hex verify --json`: 22 model
    check, semuanya `holds`, 42 masalah di `expected` (jumlah pasangan
    matriks), tanpa peringatan; stderr `22 model checks, no problems`.
    Dibalik: B5 diharapkan 8 langkah menjadi `~expect
    "lockedPersonInactive"` "was expected broken after 8 steps, but
    rule "lockedPersonInactive" is broken after 9 steps"; B1 tanpa
    `inviteAcceptedByInvitee` gagal dengan aturan itu sebagai masalah,
    lima lainnya tetap `as expected`.
- [x] **FV36: Aksi yang tidak pernah diterima** (D340 (d), mengubah
  D267 (m)). Bukti: peringatan untuk tiga aksi bug di setiap run hijau,
  dan 40 saksi `never_*` beserta `covered` dan `name`. Cek: model
  contoh-mail tanpa saksi `never_*` menangkap mutan yang sama (116 dari
  137, sama per mutan) dan run hijaunya tanpa peringatan.

  Catatan hasil FV36 (2026-12-11; D357 (b) seperti diputuskan):
  `~neverAccepted: array<string>=?` di `verify` dan `sample`. Di
  `verify`, setiap konstruktor yang tidak pernah diterima dan tidak
  didaftar menjadi masalah jenis baru `NeverAccepted` (`rule` nama
  konstruktornya, `steps` 0, sesudah saksi), juga pada run yang tidak
  lengkap: "action Kick is never accepted: step rejected it in every
  reachable state. List it in ~neverAccepted if no state should accept
  it; otherwise the world may be too small, or a guard wrong". Yang
  didaftar boleh tetap diterima (b2). Nama yang bukan konstruktor
  `~actions` panik ("check its spelling"). `sample` tetap memberi
  peringatan, tanpa nama yang didaftar (b3); `verify` tidak lagi punya
  peringatan. `bounds.neverAccepted` tetap fakta (semua yang tidak pernah
  diterima). Laporan menyimpan daftarnya (`givenNeverAccepted`) untuk
  halaman dan `--json`; pemain menampilkan masalahnya seperti masalah
  tanpa jejak, dengan chip `~neverAccepted`, dan kegagalan model check
  menyebutnya `action Kick`. Spec stdlib §7 (tipe, tanda tangan, "Actions
  never accepted", Output, page, JSON, tab Problems), doc comment, skill
  `counterexample.md` (tabel jenis) dan `reference.md` ("Actions never
  accepted") diperbarui.
  - **Test (b4):** model pintu di test `formal` mendaftar `Kick` (dan
    `Close` atau `Unlock` di run yang `step`-nya atau kedalamannya memang
    tidak menerimanya); toko dengan arti mendaftar `Wait`. Sengaja tidak
    didaftar, supaya snapshot menunjukkan masalah baru: pintu buggy di
    laporan cetak, halaman `buggy.page` dan `verifyBuggyDoor`, dan
    `verifyChecksItsReport` (kedalaman 1). Baru: `testAnActionNeverAcceptedIsAProblem`,
    `testASampleOnlyWarns`, `testAMisspeltNameNeverAcceptedPanics`.
    Snapshot yang berubah hanya kehilangan peringatan, mendapat masalah
    itu, atau nomor barisnya. Contoh `order` dan `jsonstore` tidak
    berubah (tidak ada aksi yang tidak pernah diterima).
  - **contoh-mail** (salinan 2026-12-11 di
    `target/small-email-formal-2026-12-11.tar.gz`, tidak di-commit):
    `covered` dan 39 saksi `never_*` dihapus (`reachStep` hanya saksi
    bernama; 69 saksi, bukan 108), `~neverAccepted` tiga aksi bug. `hex
    test` lolos, 123 detik; `-v -run verifyFixedDesign` tanpa
    peringatan. Uji mutasi (skrip yang juga membaca `action X is never
    accepted` sebagai saksi `never_x` yang hilang): 116 dari 137, sama
    per mutan termasuk daftar saksi yang hilang (1.346 detik pada load
    sekitar 20, lawan 554). `name` tetap dipakai saksi bernama.
  - **Temuan, D359 (terbuka):** matriks bug memeriksa tiap bug sampai
    pelanggaran terdalamnya, dan di kedalaman itu banyak aksi belum
    diterima (B21, 6 langkah: lima). Salinan contoh-mail menyaring
    `NeverAccepted` di `testEachBugAlone`; FV35 menunggu D359.
- [x] **FV37: Kolom tampilan** (D340 (e), mengubah D267 (z)). Bukti:
  tampilan `sending` contoh-mail 11 kolom, 8 di antaranya
  `BounceSpike`/`ComplaintSpike` per mailbox. Cek: tampilan itu 5 kolom;
  golden contoh tidak berubah kecuali yang disebut keputusannya.

  Catatan hasil FV37 (2026-12-12; D357 (c1), (c2) seperti diputuskan):
  `~column: 'a => string=?` di `verify` dan `sample`. `verify` memanggilnya
  sekali per aksi sebelum run (semua dalam satu task, satu per satu hanya
  kalau panik) dan laporan menyimpan namanya (`givenColumns`), jadi
  pembaca tidak memanggilnya lagi dan pemain tidak perlu teks aksi untuk
  menamai kolom. Panik adalah masalah `Panic` dengan `rule` `"~column"`,
  "~column panicked on action Back(Say("X")): no column", tanpa jejak,
  dan aksi itu memakai kolomnya tanpa `~column`.
  - **Yang memakainya:** kolom tabel `~status` dan tiap tampilan
    (`columnNames`), panah `diagram` (`~label` menang), `action` di
    `moves` `--json` (status dan tampilan, karena itu kolom tabelnya),
    `## Actions` dan `actionDocs` (arti nama = arti aksi pertama yang
    punya), dan di pemain kelompok aksi di Map, cabang pohon di Play,
    kolom tabel dan tautannya. Pemain kini membaca nama kolom tiap aksi
    dari `cells.cellNames` dan kelompoknya dari `played.playGroups`,
    bukan dari teks aksi; `constructorOf` di `FormalPlay` dibuang dan
    `constructorPath` tidak lagi `pub(package)`. Kalimat bagian Actions
    menjadi "grouped by ~column." hanya kalau `~column` memberi nama.
  - **Yang tidak:** `bounds.neverAccepted`, `~neverAccepted` dan
    peringatannya, `paths` dan `follow` (D357 (c1)); peta `~screen` tetap
    konstruktor terakhir (D358 (c) datang sesudah D357 dan tidak
    menyebut `~column`; ditulis di spec).
  - **Spec:** signature `verify` dan `sample` juga mendapat `~screen`, yang
    terlewat di FV44.
  - **Test:** e2e baru `formal_column_names_the_columns_of_actions` di
    model meja FV27b (buka/tutup tiket dari depan atau belakang menjadi
    satu kolom): snapshot halaman `verify_columns`, JSON, pemain (kelompok,
    tautan sel `t=1.2`, tooltip arti, pohon), panik di `~column`, `~label`
    menang, `sample`. Snapshot lain hanya nomor baris panic
    (`follow_neither`); golden contoh tidak berubah.
  - **contoh-mail** (salinan FV35 di `/tmp/se-fv36/formal4`, tidak
    di-commit): ``~column=a => `${a}`->String.split("(")[0]`` di kedua
    panggilan `verify`. `hex verify Prototype`: 22 model check, tanpa
    masalah; tampilan `sending` 5 kolom (`Downgrade`, `EditSetupDomain`,
    `ResumeSending`, `BounceSpike`, `ComplaintSpike`), sebelumnya 11;
    `plan`, `domain` dan `SES tenant` tidak berubah. Yang berubah di
    halaman hanya tabel dan diagram `sending` (16 halaman).
- [x] **FV38: Bagian Actions pemain untuk model besar.** Aksi yang
  diterima di atas; kelompok yang semuanya ditolak dilipat (`<details>`)
  dengan jumlah dan error-nya. Bukti: 164 aksi per keadaan, 27 baris
  `AcceptInvite`. Cek: snapshot pemain contoh `order`, dan halaman
  contoh-mail di browser.

  Catatan hasil FV38 (2026-12-11): `actionsSection` di
  `lib/hex/FormalPlay.hex`. Kelompok yang punya aksi diterima (atau
  panik) di atas, urutan `~actions` tetap; kelompok yang semuanya
  ditolak sesudahnya, masing-masing `<details class="group">` dengan
  ringkasan nama, `0/n` dan error-nya (berbeda, urutan pertama muncul).
  Tambahan di luar teks tugas, karena kasus `AcceptInvite` 27 baris
  adalah kelompok campuran: aksi yang ditolak di kelompok campuran juga
  dilipat sesudah yang diterima, `<details class="rest">` "6 rejected:
  NotAllowed" (▸/▾ lewat CSS). Arti (`~actionDoc`) tetap di bawah
  kelompok. Spec stdlib §7 (pemain, "The actions") menyebutnya.
  - **Snapshot:** baru `play_order_actions` (bagian Actions pesanan
    yang dibayar: `Ship 1/7` satu tautan dan "6 rejected: NotAllowed",
    kelompok lain terlipat); `play_door_opened`, `play_door_cursor` dan
    `play_buggy_lock_broken` berubah di bagian itu saja.
  - **contoh-mail di browser** (pemain Orca, `DEPTH=4 hex verify
    --play`, keadaan pertama): 4 kelompok terbuka (`OwnerSignIn`,
    `DnsBreaks`, `BounceSpike 1/4` dan `ComplaintSpike 1/4` dengan "3
    rejected: no mailbox") dan 38 baris terlipat, lawan 164 aksi
    sebelumnya; lipatan dibuka dan ditutup dengan benar.
- [x] **FV39: Jejak yang terbaca untuk keadaan besar.** Baris `state:`
  satu field per baris kalau melewati 80 kolom (seperti pemain). Bukti:
  sekitar 900 karakter per baris di contoh-mail. Cek: snapshot jejak;
  golden contoh hanya berubah di baris itu.

  Catatan hasil FV39 (2026-12-11): `stateLines` di `lib/hex/Formal.hex`
  menulis `    state: ...` (juga `state before it:` dan `stored for its
  key:` pada masalah `~symmetry`) dalam satu baris kalau muat 80 kolom;
  kalau tidak dan keadaannya terbaca sebagai record atau tuple, labelnya
  sendiri lalu satu field per baris dengan indentasi 6, lewat `fieldsOf`
  yang sama dengan pemain (dipindah ke atas). Keadaan `impl Show` tetap
  satu baris. Spec stdlib §7 (Output) dan doc comment `verify`
  menyebutnya.
  - **Snapshot:** `formal_traces_show_what_each_step_changed` (lima
    keadaan pesanan dipecah, tuple dan keadaan pendek tetap satu baris)
    dan `symmetry_wrong_key` (`stored for its key:`); `follow_neither`
    hanya nomor baris panic. Golden contoh `order` dan `jsonstore` tidak
    berubah (keadaannya di bawah 80 kolom).
  - **contoh-mail** (`-run testEachBugAlone/B2`): baris terpanjang di
    bawah `state before it:` kini 112 karakter (satu field `persons`),
    bukan sekitar 900; yang masih panjang adalah baris peringatan aksi
    yang tidak pernah diterima (406), urusan FV36.
- [x] **FV40: Skill dari contoh-mail.** `reference.md` dan `model.md`:
  run dalam lewat variabel lingkungan dan `-run`; pola aturan yang hanya
  untuk langkah yang diterima (kalau D340 (f) = (A)); matriks bug
  (sesudah FV35); uji mutasi yang membaca `hex verify --json`, dengan
  skripnya; `Formal.sample` bukan pengganti `verify` (B13 tidak
  ketemu). Cek: dibaca dan diikuti satu agen baru pada contoh `order`.

  Catatan hasil FV40 (2026-12-12): `reference.md` dan `model.md`, plus
  `skills/hex-formal/mutants.mjs`. Run dalam adalah pemeriksaan hijau
  yang sama: `depth()` membaca `Env.get("DEPTH")` (`Some("all") => None`,
  teks lain `Int.parse`, tanpa variabel `Some(10)`), lalu
  `~maxDepth=depth()->Option.getOr(1000000)` karena `~maxDepth?` tidak
  terurai (D340 (g)). Perintahnya `DEPTH=12 hex test -release -run`
  dengan nama fungsi hijau; `-run verify` ikut menjalankan matriks bug.
  `SYMMETRY=1` memilih salah satu dari dua panggilan `Formal.verify`.
  Aturan untuk langkah yang diterima (D340 (f) = (A)): tidak ada nama
  `Formal.accepted`. Sedikit aturan menulis `| Error(_) => true`, seperti
  `keepsItsSession`; saksi `~reachMove` menulis `false`; banyak aturan
  dibungkus sekali lewat `onAccepted`. Tiap bug matriks fungsi
  `verify...` sendiri, dan pemeriksaan hijau tidak punya `~expect`.
  Skrip mutasi menyalin paket, menjalankan `hex verify <Modul> --json`
  (`version: 1`), dan menghakimi hanya `CHECK`. Mutan terbunuh kalau
  `problems` tidak kosong, atau saksi yang tercapai pada run dasar tidak
  lagi tercapai. `Formal.sample` bukan pemeriksaan ini: pada model yang
  lebih besar dari `order`, bug berjejak terpendek 10 langkah luput dari
  2000 run sampel 30 langkah dan ketemu `verify`.
  - **Cek:** satu agen baru membaca `SKILL.md`, lalu `model.md` dan
    bagian 2 `reference.md`. Pada salinan `examples/formal/order` ia
    menandai lengan login di `src/domain/Session.hex`
    (`// @m memberCanLogIn`) dan menjalankan
    `CHECK=verifyRulesHoldInEverySession ONLY=memberCanLogIn` dengan
    `target/debug/hex`. Keluarannya: `memberCanLogIn killed: a member can
    log in (0), Login (0), Logout (0)`, lalu `1/1 mutants killed`.
    Status 0. Contoh `order` di repo tidak berubah.
- [x] **FV41: `hex fmt` memotong klausa `where`** yang membuat baris
  lewat 80 kolom. Bukti: dicoba 2026-12-11, baris 81 dan 87 kolom
  dibiarkan. Cek: test format, idempoten.

  Catatan hasil FV41 (2026-12-12): klausa `where` dulu satu teks, jadi
  tidak punya tempat putus. Kini diputus sebelum `where` kalau barisnya
  lewat 80 kolom, dan tiap batasnya sendiri kalau satu baris batas masih
  lewat; `=>` atau ` = {` tetap di baris batas terakhir. Yang muat,
  termasuk baris pas 80, tidak berubah. Badan yang sudah mengakhiri
  baris (seperti `if` dengan blok) tidak membuat klausanya pindah.
  Berlaku pada fungsi, `impl`, `derive` dan deklarasi `let`. Spec
  reference §4 satu kalimat. Test `where_clauses_break_past_eighty_columns`
  (yang muat, yang putus sebelum `where`, batas yang putus per baris)
  dan idempoten lewat test format yang sudah ada.
  - **Cek:** `cargo fmt`, `cargo clippy -p hex-syntax`, `cargo test` penuh
    di macOS. Satu kegagalan, `tls_clients_check_certificates` (dan
    `every_test_passes_with_release_builds` yang menyertakannya): di bawah
    beban `connect` memberi `EINVAL`, bukan `ECONNREFUSED`. Diulang
    sendiri, lolos. Format tidak menyentuh tes itu.
- [x] **FV42: Judul app di pemain** (D358 (b)). Bukti: bilah samping
  hanya `hex verify --play`, tanpa nama paket. Cek: snapshot halaman
  dengan nama paket di bilah samping dan `<title>`.

  Catatan hasil FV42 (2026-12-11): `hex verify --play` memberi pemain
  nama paket (anggota dengan `-p`) lewat `HEX_VERIFY_PLAY_NAME`, seperti
  port; `appName` di `FormalPlay` membacanya. Bilah samping menulis nama
  itu besar di atas `hex verify --play` yang redup, dan `<title>` setiap
  halaman `judul - nama paket` (tanpa nama, seperti dulu). Spec stdlib §7
  (`hex verify --play`) menyebutnya.
  - **Test:** `hex_verify_play_serves_a_player_of_each_model_check`
    memeriksa `<title>Models - formal-play</title>` dan bilah sampingnya;
    empat snapshot `play_*` hanya berubah di baris itu.
  - **Cek:** `cargo test` penuh di macOS, `cargo fmt`, `cargo clippy`.
- [x] **FV43: Pohon langkah di Play** (D358 (a)). Bukti: Play
  menampilkan semua aksi, juga yang ditolak (164 kelompok di
  contoh-mail sebelum FV38). Cek: snapshot Play contoh `order` dengan
  pohon; cabang di simpul yang sudah lewat menuju jejak bercabang; aksi
  yang ditolak ada di tab Map.

  Catatan hasil FV43 (2026-12-11): bagian `#trace` tab Play kini
  "Steps": navigasi awal/mundur/maju/akhir seperti dulu, lalu pohon
  (`treeOf`): `start` dan tiap langkah yang bisa diputar ulang, satu
  simpul masing-masing dengan jumlah pilihannya (`3 choices`), dan di
  bawahnya cabang (`branchesOf`): aksi yang diterima `step` di keadaan
  itu, per konstruktor, tautan ke jejak sampai simpul itu ditambah aksi
  itu; aksi yang diambil jejak berikutnya ditandai `taken` dan menuju
  sepanjang jejak. Simpul tempat halaman berdiri terbuka, yang lain
  `<details>` terlipat, yang di depan redup. Aksi yang panik tetap di
  pohon; yang ditolak tidak. Bagian aksi lengkap FV38 (dengan galat dan
  artinya) pindah ke tab Map, paling atas. Tata letak Play: kiri
  langkah, kanan keadaan lalu diagram/views. Atas permintaan Damaera
  ("kepala terlalu teknis"), kepala halaman model kini judul dengan chip
  masalah dan cakupan; modul, fungsi dan baris `verify` dilipat di bawah
  `About this check`. Spec stdlib §7 (kepala, Play, langkah, aksi, Map,
  Problems) diperbarui; skill `counterexample.md` dan `reference.md`
  menyebut pohon dan tab Map.
  - **Dilihat** di browser Orca pada contoh `order`
    (`?t=49.2.9.34&at=2`): simpul 2 terbuka dengan `Cancel`, `Expire`,
    `PaymentConfirmed`, `PaymentFailed`, langkah 3 dan 4 redup.
  - **Test:** `hex_verify_play_serves_a_player_of_each_model_check`
    memeriksa pohon (simpul terlipat, terbuka, di depan, cabang `taken`,
    cabang baru dari simpul aktif), kepala baru, dan aksi yang ditolak di
    tab Map (juga `Kick(1) rejected: Never` dan escape `Tags`); snapshot
    baru `play_order_steps`; `play_order_actions` kini dari tab Map dan
    tidak berubah; tiga snapshot `play_door_*`/`play_buggy_lock_broken`;
    `formal_shows_the_meanings_of_statuses_actions_and_errors` membaca
    arti di cabang pohon, dan aksi dengan galatnya dari tab Map.
  - **Cek:** `cargo test` penuh di macOS (1.330 lolos; test arti yang
    masih membaca `#actions` dari Play diperbaiki lalu dijalankan ulang),
    `cargo fmt`, `cargo clippy`.
- [x] **FV44: Peta `~screen`** (D358 (c)). Bukti: model akar gabungan
  hanya bisa digambar lengkap (semua `~views`). Cek: contoh `jsonstore`
  `App` memberi `~screen`; `/` pemain dibuka dengan peta layar itu,
  simpulnya tautan ke halaman model modul yang sama namanya, label panah
  konstruktor terakhir; `hex verify`, golden `.spec` dan `--json` tidak
  berubah.

  Catatan hasil FV44 (2026-12-11): `~screen: 's => string` baru di
  `Formal.verify` dan `Formal.sample`, disimpan di laporan
  (`givenScreen`, lewat `finish`). `drawnOf` menggambarnya seperti view
  dengan `drawingScreen`, kolom dan label panah konstruktor terakhir
  (`lastConstructor`: `Browser("b1", Login(1))` menjadi `Login`);
  langkahnya dicoba ulang sendiri, hanya kalau `~screen` diberikan.
  `playAt` memberi `playScreen`. Di pemain (`FormalPlay`): `/` dibuka
  dengan peta layar model check pertama yang memberi `~screen`
  (`homePage`): nama paket sebagai judul, kotak per layar dengan
  geraknya (`[Login] → Trail`), layar pertama `start`, nama layar
  tautan ke model check pertama di modul bernama sama (`screenName`),
  diagramnya, lalu angka dan kartu semua model terlipat di
  `All models (n)`; tanpa `~screen`, `/` tetap daftar. Di halaman model:
  keadaan menyebut `screen` paling atas; Play kanan menampilkan `#screen`
  dengan layar sekarang `here`, diagram/views terlipat di bawahnya
  (`Status and views`); tab Map menaruh layar sesudah aksi. `hex verify`,
  halaman, golden dan `--json` tidak berubah. Contoh `jsonstore` `App`
  memberi `~screen` (browser b1: `Session` sampai login, lalu `Trail`).
  Spec stdlib §7 (Screens, `/`, keadaan, Play, Map), doc comment `verify`,
  dan skill (`model.md` §4 dan §5: satu app dari beberapa model, layar
  dinamai persis seperti modul; `reference.md` "Status and views" dan
  baris `hex verify --play`) diperbarui.
  - **Dilihat** di browser Orca: `/` `jsonstore` dengan dua kotak
    `Session` (start) dan `Trail` dan diagramnya; halaman `App` setelah
    `Login` dengan `screen Trail` dan peta yang menandai `Trail`.
  - **Test:** `hex_verify_play_on_the_examples` memeriksa `/` `order`
    (tetap daftar) dan `jsonstore` (judul, kotak, tautan ke `Session` dan
    `Trail`, diagram, kartu terlipat), dan halaman `App` (layar di
    keadaan, `#screen` dengan `here`, views terlipat, urutan tab Map).
    Snapshot `follow_neither` hanya nomor baris panic.
  - **Cek:** `cargo test` penuh di macOS (1.330 lolos; satu gagal,
    `formatting_twice_changes_nothing`: tipe tuple `drawnAll` 83 kolom,
    kini record `allStatus`/`allViews`/`allMeanings`/`allScreen`; test
    format dan seluruh `formal` dijalankan ulang, lolos), `cargo fmt`,
    `cargo clippy`.

**FV28 selesai** (2026-12-12). Model nyata terkecil yang berguna (233
ribu keadaan di 10 langkah, 56 ribu dengan simetri) tetap di atas batas
35 ribu keadaan halaman statis, jadi pemain lewat server yang dipakai
untuk model itu. Halaman statis untuk dunia yang muat di satu berkas.

## Temuan dari sketsa

- **Jumlah keadaan turun saat bug diperbaiki** (JsonStore: 140 ribu, 75
  ribu, 19 ribu). Ringkasan yang salah membuat keadaan yang seharusnya
  sama terhitung berbeda.
- **Aturan dilaporkan sekali,** jadi satu pelanggaran bisa menutupi yang
  lain pada aturan yang sama (bug `Sweep` baru muncul sesudah bug urutan
  waktu diperbaiki).
- **Tabel menunjukkan state yang tersembunyi.** Sel dengan dua jawaban
  ("ditolak atau ke RefundDue") berarti statusnya saja tidak cukup untuk
  menentukan hasilnya.
- **`Json.t` tertutup dan tidak punya pembaca field,** jadi model
  JsonStore memakai variant JSON sendiri.
- **Pesan compiler:** dua file test yang masing-masing punya record
  `visit` menghasilkan "this could be `visit` or `visit`", tanpa
  menyebut modulnya. Calon entri di "Perbaikan di luar fase" rencana
  M6; belum dicatat di sana. Di FV3 muncul bentuk yang lebih tajam:
  record privat `visit` di `Check.hex` milik pengguna membuat
  `hex/Formal.hex` gagal dibangun dengan pesan yang sama, jadi tipe
  record privat sebuah modul ikut menjadi calon saat modul lain, stdlib
  pun, menyimpulkan tipe sebuah record. `Formal.hex` menghindarinya
  dengan memberi tipe pada setiap record; bug compiler-nya belum
  diperbaiki.
- **Di tingkat `App` sketsa pesanan belum ada jalan menjadi admin,**
  jadi pengiriman hanya diperiksa di tingkat `Order`.

## Temuan dari contoh-mail (2026-12-03)

Percobaan ketiga, dan yang pertama atas model yang tidak ditulis untuk
rencana ini. contoh-mail (proyek lain milik Damaera) punya spec Quint
591 baris untuk prototipenya: satu workspace email dengan pemilik,
anggota, undangan, mailbox, alias, token dan paket Free atau Paid; 21
aksi, dua belas aturan, 45 saksi, dan sepuluh sakelar bug (B1 sampai
B10) yang masing-masing menyalin penjaga sebuah handler sebelum
diperbaiki. Spec itu dipindahkan ke Hex oleh subagent (Opus, sekitar
195 ribu token; menulis modelnya sekitar 10 menit): `Prototype.hex` 725
baris, dan salinan `sketch/jsonstore/src/Check.hex` yang tumbuh dari 114
menjadi 150 baris. Modelnya dibaca berdampingan dengan spec Quint-nya
dan tidak ada penjaga, aturan atau saksi yang berbeda.

Angka, diukur ulang pada 2026-12-03 (Mac Apple Silicon, `hex build
--release` kecuali baris terakhir):

| Pemeriksaan | Keadaan | Waktu | Pembanding |
| --- | --- | --- | --- |
| Desain yang diperbaiki, sampai 10 langkah | 35.754 | 0,8 detik | Apalache 17,8 menit (dari README Quint-nya, tidak diukur ulang) |
| Sama, sampai 12 langkah | 121.179 | 3 detik | |
| Sama, setiap keadaan yang bisa dicapai | 1.885.204 | 101 detik, sekitar 1 GB | tidak pernah dijalankan dengan Quint |
| Tiap bug sendiri, sampai 12 langkah | 126 ribu sampai 561 ribu per bug | 46 detik untuk sepuluh bug | simulasi acak Quint sekitar 5 menit, tidak habis |
| `hex test` (build debug): 10 langkah, dan tiap bug sampai 9 | | 14 detik | |

Kedua belas aturan berlaku di setiap keadaan yang bisa dicapai, dan
ke-45 saksi tercapai. Untuk kesepuluh bug, aturan yang dilanggar dan
panjang jejak terpendeknya (3, 3, 8, 6, 9, 8, 8, 5, 3, 2) sama dengan
tabel Quint. Itu bukti pertama dari alat lain bahwa pemeriksanya benar.

Sesudahnya, di sesi lain di repo itu (commit `f8abe16`; angkanya dari
README-nya, tidak diukur di sini): spec Quint dihapus dan model Hex
menjadi satu-satunya, uji mutasinya ikut pindah (55 mutan, masing-masing
dibangun 0,4 detik dengan build debug dan diperiksa sampai 10 langkah;
28 detik, 39 mati), dan seluruh pemeriksaan turun dari sekitar 5 menit
menjadi 1,5 menit. Jadi pola ini punya pemakai nyata pertama, dengan
pemeriksa tulisan tangan.

Yang dibutuhkan pemeriksanya dan belum ada di rencana ini:

- **Batas kedalaman** (`maxDepth`). Dipakai untuk gerbang harian, untuk
  matriks bug, dan untuk membandingkan dengan Apalache. Run yang
  dibatasi melaporkan "setiap keadaan sampai N langkah", bukan lolos
  tanpa keterangan.
- **Saksi per langkah.** "Bisa terjadi" atas (sebelum, aksi, sesudah),
  bukan atas satu keadaan: setiap aksi pernah diterima, dan setiap
  cabang aturan pernah terjadi. Aturan `A maka B` lolos tanpa diuji
  kalau `A` tidak pernah terjadi; 21 dari 45 saksi ada untuk itu.
- **Batas keadaan yang kena tidak menggagalkan.** Pemeriksanya berhenti,
  berkata `bounded`, dan menyebut sampai kedalaman berapa semua keadaan
  sudah dicoba. D267 (i) berkata sebaliknya: gagal.
- **Build release.** `hex test` membangun debug, kira-kira sepuluh kali
  lebih lambat (perkiraan; belum diukur A/B). Run yang dalam dijalankan
  program tersendiri (`main.hex`) yang dibangun dengan `--release`, jadi
  daftar aksi dan aturannya pindah dari file test ke modul produksi.
  Dengan `Formal` yang hanya terlihat di file test (D267 (a)) jalan itu
  tertutup. `hex test -release` sudah ada tetapi tersembunyi: tidak ada
  di bantuan dan di spec, dan dibuat untuk test compiler sendiri (T164).

Yang dipelajari soal menulis model, untuk konvensi di FV2 dan FV17:

- **Variabel riwayat tidak perlu.** Variabel `h` di Quint (aksi
  terakhir) hilang, karena aturan per langkah sudah menerima (sebelum,
  aksi, sesudah). Variabel hantu yang hanya bertambah (`reads`) dinilai
  per langkah sebagai ganti disimpan; menyimpannya hampir menggandakan
  keadaan (67.372 dan 35.754 pada 10 langkah). Yang hanya dibaca aturan
  satu langkah ke belakang jangan masuk keadaan.
- **Pilihan tak tentu menjadi parameter aksi.** `nondet` di Quint
  menjadi `SendInvite(email)` dan `AcceptInvite(email, pid, mbid)`.
- **Penghitung tanpa batas dipotong `within`.** Alias di paket Paid
  tidak dibatasi; keadaan dengan lebih dari 4 alias tetap diperiksa
  tetapi tidak dilanjutkan.
- **Aturannya sendiri diuji** dengan tiga cara: saksi cabang, matriks
  bug (`step` menerima himpunan bug yang dipasang, dan tiap bug harus
  melanggar aturan yang diharapkan pada panjang yang diharapkan), dan
  mutasi. Mutasi dikerjakan skrip di luar Hex yang mengubah baris
  bertanda di sumbernya dan membangun ulang; itu mungkin karena build
  debug hanya 0,4 detik. Ketiganya tidak ada di rencana ini; paling
  tidak masuk dokumen rujukan (FV17).

Gesekan kecil: `hex build --release` menulis programnya di akar paket,
jadi perlu `.gitignore`; dan penolakan di model itu string, bukan
variant seperti di "Bentuk model", jadi tidak ada tabel penolakannya.

Kelima hal itu menambah D267, dan dijawab Damaera pada 2026-12-04,
semuanya sesuai usulan (D267 (k) sampai (o), tabel di "Keputusan"):

1. **`~maxDepth` di `Formal.verify`** (k): ada, dan laporannya menyebut
   kedalamannya.
2. **Saksi per langkah** (l): bentuk kedua dari "bisa terjadi", seperti
   "selalu benar" punya bentuk per langkah; bukan jenis kelima.
3. **Aksi yang tidak pernah diterima** (m): dilaporkan sendiri oleh
   `verify`, per konstruktor, sebagai peringatan. Sebagian besar dari
   20 saksi `never_*` di contoh-mail hanya untuk itu.
4. **`~maxStates` terlampaui** (n): tetap gagal, karena run yang
   diam-diam tidak habis adalah yang paling mudah disalahbaca; pesannya
   menyebut sampai kedalaman berapa semuanya sudah dicoba.
5. **Build release** (o): `-release` di `hex test` dan `--release` di
   `hex verify`, bawaannya debug. Usul pertama di catatan ini (`hex
   verify` selalu release) diganti sebelum ditanyakan: uji mutasi
   contoh-mail bergantung pada build debug yang 0,4 detik.

## Cek "Kapan selesai" dan contoh-mail di atas `Formal` (2026-12-11)

Dijalankan di cabang `formal-verify` (b3901e7) dengan `hex` debug yang
dibangun di sana; angka release memakai runtime release yang dibangun
2026-12-10 22:14 di checkout utama (sumber runtime tidak berubah sejak
2026-12-04). Mesin dipakai sesi lain (load 10 sampai 70); angka waktu
yang dibandingkan diambil berpasangan pada load sekitar 10.

**"Kapan selesai":**

| Butir | Hasil | Bukti |
| --- | --- | --- |
| `Formal` bawaan, spec, doc comment, contoh, hanya di file test | sebagian | spec stdlib §7; 12 nama `pub` punya doc comment, contohnya `hex ignore` (tidak dijalankan). `hex build` menolak `Formal` di file biasa ("`Formal` is only available in `.test.hex` files"); `hex test` menerimanya tanpa error, seperti `Test` |
| Aturan yang dilanggar menggagalkan `hex test`, jejak terpendek, batas selalu tercetak | terpenuhi | penghitung yang sengaja salah: `rule "at most 3" is broken after 4 steps`, selisih per langkah, `replay:`, `--- FAIL`, status 1; setiap baris ringkasan menyebut keadaan, langkah dan kedalaman |
| `hex verify`: halaman dan bentuk mesin | terpenuhi | `order`: 3 halaman (aturan, saksi, arti, tabel, diagram, batas), `--json` versi 1; `ok order 3 model checks, no problems` |
| Dua contoh, kedua backend, macOS dan Linux, test e2e | sebagian | macOS: `order` 12 test (debug 6,0 detik, `-release` 1,0), `jsonstore` 11 test (2,0 detik); `formal_examples_pass_with_both_backends` lolos (65 detik). Linux: tercatat hanya arm64, dua kali pada 2026-12-04 (FV13, FV22/23); sesudah FV20c, FV8, FV13b dan FV16c tidak ada run Linux, dan x86-64 tidak pernah |
| Satu perubahan produk nyata lewat `change` dan `apply` | sebagian | di repo hanya 003 (efek membawa id, perbandingan fakta kosong) dan 004 (dunia dari tipe, tanpa fakta berubah); 001 dan 002 ditulis FV6 sebelum skill ada. Perubahan produk sungguhan lewat skill (membatalkan pesanan yang sudah dibayar, FV18; tiket, FV20) hanya di salinan, tidak di-commit |

**contoh-mail** (`apps/prototype/spec/` disalin ke luar kedua repo; model
2026-12-08: 27 aturan, 108 saksi, 21 bug, 137 mutan). `Check.hex` dan
`main.hex` dihapus; `Prototype.hex` hanya kehilangan `check` dan mendapat
`@deriving(Symmetry)` (16 tipe) dan `@deriving(Values)` (6 tipe); file
test 121 menjadi 240 baris (dengan pilihan lewat variabel lingkungan,
simetri, dunia dari tipe dan sampel).

| Pemeriksaan | Tulisan tangan | `Formal` |
| --- | --- | --- |
| `hex test` debug (10 langkah dengan `reads`, lalu 21 bug) | 387.215 keadaan, 19.328.930 langkah; 74,6 detik, 670 MB; 1 baris keluaran | hitungan sama; 52,7 detik, 627 MB; 1.127 baris keluaran |
| Sama, dengan `~symmetry` (PA–PC, Mb1–Mb3, A dan B) | | 56.254 kelas; 18,5 detik, 137 MB; aturan, saksi dan matriks sama |
| Release, 10 langkah | 233.151 keadaan, 11.851.106 langkah; 5,7–5,8 detik, 176 MB | sama; 4,4–5,1 detik dengan 1 task, 3,5–4,2 dengan 4; 173 dan 201 MB |
| Release, 12 langkah | 1.307.125 keadaan, 69.987.838 langkah; 36,0–36,8 detik, 900–916 MB | sama; 25,6–30,2 detik dengan 1 task, 25,5–28,4 dengan 4; 896–914 dan 1.019 MB |
| Release, 12 langkah, `~symmetry` | | 115.955 kelas; 3,5 detik, 117 MB |
| Setiap keadaan | tidak muat: berhenti di 3 juta keadaan, habis sampai 13 langkah; 155 detik, 2,0 GB | dengan `~symmetry` juga tidak: `TooManyStates` di 3 juta kelas, habis sampai 18 langkah; 192 detik, 4,3 GB (1,45 KB per kelas, lawan 0,66 KB per keadaan) |
| 21 bug, aturan dan jejak terpendek | tabel README | sama untuk ke-21 (`Test.equal`), juga dengan `~symmetry`; hitungan 9 bug yang dibandingkan sama persis |
| Uji mutasi, 10 langkah | 116 dari 137 mati, 522 detik | 116 dari 137, sama per mutan (aturan dan panjang); 554 detik pada load lebih tinggi |
| Build release | `hex build --release` sekali (22 detik), lalu `./prototype` berkali-kali | setiap `hex test -release` 45–62 detik build LLVM; `hex verify --release` 12 langkah 117 detik |
| `hex verify` | tidak ada | debug 23 detik, 248 baris, 4 tampilan; `--json` 17 KB |
| `hex verify --play` | tidak ada | siap 28 detik; halaman 1–35 KB, tab Problems 153 KB dalam 0,2 detik |
| `Formal.sample` (2000 jalan, 30 langkah) | tidak ada | B5 (9 langkah, terpendek 9), B17 (12, terpendek 10), B20 (9, 9); B13 (10) tidak ketemu |

Yang kurang, janggal atau lambat (bukti dari run di atas; nomor tugas di
F7):

1. **Run yang hijau mencetak 1.127 baris.** Setiap `Formal.verify` di
   matriks bug mencetak masalah yang memang diharapkan, dengan jejak dan
   keadaan utuh, walaupun test-nya lolos. Tulisan tangan: satu baris.
   (FV33, D340 (b))
2. **Build release tidak di-cache.** Run dalam yang dulu satu perintah
   (`./prototype fixed 12`) sekarang build LLVM ulang tiap kali.
   Parameter (`fixed 12`, `bug B5 12`) menjadi variabel lingkungan
   (`DEPTH`, `SYMMETRY`, `READS`, `WORLD`). (FV34)
3. **Matriks bug bukan pemeriksaan model.** Laporan yang memang berisi
   masalah hanya bisa diuji di fungsi `test...`, jadi matriks yang
   ditulis tangan di README tidak muncul di `hex verify`, `--json` atau
   pemain. (FV35, D340 (c))
4. **Peringatan aksi yang tidak pernah diterima** menyebut
   `PreviewAsInvitee`, `FlipToAdminViaSignup` dan `OpenMessageByUrl` di
   setiap run yang hijau dan di halaman: ketiganya memang hanya diterima
   saat bug-nya dipasang. Sebaliknya, karena peringatan tidak
   menggagalkan, model tetap butuh 40 saksi `never_*`, daftar `covered`
   dan fungsi `name` (sekitar 90 baris) untuk hal yang sama. (FV36, D340
   (d))
5. **Aturan langkah hanya untuk langkah yang diterima** harus dibungkus:
   `Formal` memberi `result`, pemeriksa tulisan tangan memberi keadaan
   sesudah. 17 aturan dan 60 saksi memakai satu fungsi pembungkus 10
   baris. (D340 (f))
6. **`option` tidak bisa diteruskan ke argumen `=?`** (`~maxDepth?` error
   parse): "semua keadaan" ditulis `~maxDepth=1000000`, dan panggilan
   `Formal.verify` ditulis dua kali (dengan dan tanpa `~symmetry`).
   Soal bahasa, bukan `Formal`. (D340 (g))
7. **Kolom tampilan dipecah per id:** `BounceSpike Mb0` sampai `Mb3`
   menjadi 8 kolom yang bisa 2 (celah (2) FV27b, sekarang di model
   nyata). (FV37, D340 (e))
8. **Bagian Actions pemain** mendaftar 164 aksi per keadaan, kebanyakan
   ditolak; `AcceptInvite` saja 27 baris. (FV38)
9. **Baris `state:` di jejak** satu baris sekitar 900 karakter; baris
   `replay:` memakai `~init, ~step`, padahal `step` model ini dibungkus.
   (FV39)
10. **Memori dengan `~symmetry`** 2,2 kali per kelas dibanding tulisan
    tangan per keadaan, dan model yang diperluas tidak muat untuk run
    setiap keadaan. Syarat penundaan sidik jari (FV16, "model yang
    kehabisan memori dengan simetri") secara harfiah terpenuhi, tetapi
    pemilik model tidak menjalankan run itu lagi sejak 2026-12-03.
    (D340 (h))
11. **Paralel tidak menolong di 12 langkah** (25,5 lawan 25,6 detik,
    +100 MB): biaya hitungan referensi closure aturan (FV16c). Pekerjaan
    runtime, bukan rencana ini.
12. **`Formal.sample` bukan pengganti:** B13 tidak ketemu. (FV40)
13. **Pemeriksaan tulisan tangan bisa, `Formal` tidak:** dijalankan
    sebagai program biasa dengan argumen (dari `main.hex`); uji mutasi
    membaca keluarannya. Versi `Formal` membaca teks `hex test`
    (`rule "x" is broken after N`); `hex verify --json` akan lebih kokoh.
    (FV40)
14. **Dua temuan FV20:** `hex fmt` masih tidak memotong klausa `where`
    (dicoba: baris 81 dan 87 kolom dibiarkan; FV41). `~canon` yang
    menamai ulang masih tidak dideteksi, tetapi sekarang ada jalan yang
    benar (`~symmetry`, FV16b) dan spec melarangnya; tidak ada tugas.
15. **Di luar `Formal`:** `name` di model punya lengan `| Downgrade |
    Pay(_)` sesudah `| Downgrade`, dan compiler tidak memperingatkan
    alternatif pola yang tidak tercapai.

Yang lancar: `Formal.values` dengan saringan enam baris memberi dunia
yang sama (hitungan sama); `Formal.symmetric` jalan tanpa masalah
`Symmetry` pada bug mana pun; halaman, JSON dan pemain cukup cepat untuk
387 ribu keadaan.

## Urutan dan ketergantungan

- **FV1 selesai, dan rencana ini disetujui 2026-12-04.** FV2 sampai FV6
  selesai hari itu juga, jadi F1 selesai; dari F2 selesai FV7, FV9, FV10
  dan FV12, dan tinggal FV8, yang boleh menunggu M7.
- **F1 tidak butuh compiler,** jadi boleh sejajar dengan milestone yang
  berjalan. FV2 sebelum FV3–FV5; FV6 sesudah FV5.
- **F2 menyentuh `hex-types` dan runner `hex test`,** jadi tidak sejajar
  dengan tugas milestone di tempat yang sama. FV8 boleh menunggu M7.
- **FV14 (a) sampai (c) boleh bersama FV5,** dan FV15 boleh kapan saja
  sesudah FV3, karena `Fuzz` sudah ada.
- **F3 sesudah FV5 dan FV7.** FV13 dan FV14 (a), (b) selesai
  2026-12-04; FV13b menunggu M7. F5 sesudah FV13, karena skill butuh
  keluaran untuk mesin; FV17 boleh lebih awal.
- **F6 sesudah FV13 dan FV14 (a),** jadi sekarang bisa dimulai. FV21
  sudah dijawab.
- **F7 (disetujui 2026-12-11; D340 diputuskan sesuai usulan).** FV30,
  FV32, FV34, FV38, FV39 dan FV41 tidak butuh keputusan dan boleh
  sejajar kecuali FV32 dan FV41 (keduanya di `hex-syntax`/`hex-types`,
  wilayah sesi M7). FV40 terakhir, sesudah FV35 dan FV36.

## Tidak termasuk

- **Logika temporal dan fairness,** pemeriksaan simbolik dengan SMT,
  refinement types, dan bukti penuh. Kalau nanti ada model nyata yang
  butuh (dibicarakan 2026-12-03): hanya satu pola, "kalau P maka pada
  akhirnya Q" (`Formal.leadsTo(p, q)`), dengan `~fair` yang menyatakan
  aksi mana yang dijamin terjadi (sistem dan provider ya, user tidak).
  Bedanya dengan aturan "tujuan masih bisa dicapai": itu berkata
  jalannya ada, ini berkata jalannya pasti ditempuh, jadi putaran tanpa
  akhir ikut tertangkap. Algoritmanya kecil (mencari putaran di graf
  yang sudah ada, tanpa compiler); yang berat adalah menjelaskan
  fairness, dan asumsi yang salah membuat aturannya lolos tanpa arti.
  Itu mengubah D267 (d), jadi lewat keputusan baru. Urutan ("dikirim
  hanya sesudah dibayar") dan tenggat ("paling lambat pull ke-N") tidak
  butuh ini: cukup aturan per langkah dan penghitung di keadaan.
- **Effects system, dan penjaga kemurnian apa pun** (D267 (h)).
  Kemurnian `step` adalah konvensi.
- **Menerjemahkan model ke TLA+ atau Quint.** Itu semantik kedua untuk
  bahasanya.
- **Urutan tugas di dalam `Task`, `Shared` dan `Channel`** (penjadwal
  deterministik). Pekerjaan lain yang jauh lebih besar.
- **Menyalin keadaan antar mesin** (`Shared` yang tersinkron, log aksi
  yang direplikasi). Dibicarakan 2026-11-29; state tetap di database.
- **Aplikasi grafis** seperti Quint Studio, di luar pemain di F6
  (D267 (q)). Halaman spec adalah teks dari `hex verify`.
- **Menggambar diagram tanpa jaringan.** `hex verify --html` (FV28,
  2026-12-12) menulis halaman spec dan graf yang sudah dijelajah;
  diagramnya tetap `mermaid.js` dari CDN, seperti pemain (D267 (t)).
  Menyertakan `mermaid.js` di `hex`, atau tata letak sendiri ke SVG,
  tetap di luar. Teks Mermaid dari `Formal.diagram` tetap bisa dibaca
  GitHub, editor dan alat lain.
- **Modul AI di dalam Hex.** AI tinggal di luar, dan memakai keluaran
  `hex verify` dan `hex test`.
