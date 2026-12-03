# Rencana Formal: aturan produk yang diperiksa mesin

**Status: draf, belum disetujui; keputusannya sudah dijawab (FV1,
2026-12-01).** Ditulis 2026-12-01 atas permintaan
Damaera, dari percakapan 2026-11-25 sampai 2026-12-01 dan dua sketsa yang
jalan dengan `hex` hari ini (`sketch/order/` dan `sketch/jsonstore/`;
bukan contoh resmi, dan FV6 memindahkannya ke `examples/formal/`).
Rencana ini terpisah dari milestone, seperti
`docs/plan-docs.md`: ia tidak menambah syarat selesai M6 atau M7,
tugasnya berawalan `FV` supaya tidak bertabrakan dengan deret `T...` dan
`DOC...`, dan tidak ada tugasnya sesudah FV1 yang dimulai sebelum
rencana ini disetujui. Semua isinya fitur di luar spec v0.1.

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
- `sketch/order/` dan `sketch/jsonstore/`;
- di luar repo: quint.sh (Quint dan Quint Studio, dibaca 2026-11-25),
  TLA+ dan TLC.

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
| D267 (c) | Ditulis di file `.test.hex` dengan awalan nama; `hex test` gerbangnya, `hex verify` halamannya | FV7, FV13 |
| D267 (d) | Empat jenis aturan: selalu benar, per langkah, bisa terjadi, tujuan masih bisa dicapai. Tanpa logika temporal | FV3, FV4, FV7 |
| D267 (e) | `Formal` hanya mengenal keadaan dan aksi: `step: ('s, 'a) => result<'s, 'e>`. Model yang punya efek memberi pasangan (keadaan, efek langkah terakhir) sebagai keadaannya | FV2, FV3 |
| D267 (f) | Tidak ada yang diputuskan: `Map` dan `Set` sudah dibandingkan menurut isinya | FV12 |
| D267 (g) | Larangan `_` di `step`: penanda pada fungsi, error compile | FV10 |
| D267 (h) | **Kemurnian `step` tidak dijaga** (berbeda dari usulan, yaitu aturan lapisan). Tetap konvensi; spec `Formal` menulis akibatnya | FV2; FV11 batal |
| D267 (i) | `~maxStates` dengan nilai bawaan; gagal kalau terlampaui; laporan selalu mencetak batasnya | FV3 |
| D267 (j) | Arti status dan aksi dari doc comment pada konstruktor variant; reference §1 berubah | FV2, FV13 |
| D268 | File test membaca field dan konstruktor tipe `opaque` modulnya; compiler diubah | FV9 |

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
`~maxStates`, `~canon` (merapikan keadaan sebelum dibandingkan), dan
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

- [ ] **FV2: Spec.** Bagian baru di stdlib §7 untuk `Formal`: delapan
  nama fase F1 dengan signature-nya, tipe `Formal.report`, arti "dalam
  batas", dan konvensi di "Bentuk model". Baris di overview (tabel
  tooling) dan di tabel modul bawaan. Cek: `corpus.rs` mem-parse
  contohnya.
- [ ] **FV3: `Formal.verify`, `problems`, `bounds`.** `lib/hex/Formal.hex`
  dari `sketch/jsonstore/src/Check.hex`: jelajah lebar dulu, jejak
  terpendek, aturan selalu benar, per langkah dan bisa dicapai,
  `~within`, `~maxStates` (gagal dengan pesan "kecilkan dunianya" kalau
  terlampaui), `~canon`. Panic di dalam `step` atau aturan dilaporkan
  sebagai pelanggaran dengan jejaknya. Hanya terlihat di file test,
  seperti `Test` (D136). Cek: test atas satu mesin kecil yang benar dan
  satu yang sengaja salah per jenis aturan; snapshot teks laporannya;
  doc comment dengan contoh.
- [ ] **FV4: Aturan "selalu masih bisa selesai".** Dari setiap keadaan
  yang dicapai, keadaan tujuan masih bisa dicapai (satu penelusuran
  mundur atas graf yang sudah ada). Cek: mesin dengan satu keadaan
  buntu dilaporkan dengan jejak ke keadaan itu.
- [ ] **FV5: `Formal.replay`, `table`, `diagram`, `page`, `paths`.**
  Semuanya mengembalikan teks atau data, jadi bisa masuk `Test.golden`.
  Cek: golden untuk mesin contoh; `paths` melewati setiap perpindahan.
- [ ] **FV6: Contoh.** `examples/formal/order/` dan
  `examples/formal/jsonstore/` dari kedua sketsa, memakai `Formal`
  sebagai ganti pemeriksa tulisan tangan. JsonStore dipecah menjadi
  `Session`, `ApiKey`, `Billing`, `Trail` dan `App`. Pertanyaan produk
  yang ditemukan (keranjang ganda; downgrade dengan koleksi lebih)
  ditulis sebagai pertanyaan di contohnya, tidak diputuskan diam-diam.
  Cek: test e2e yang menjalankan `hex test` di keduanya dengan kedua
  backend.

### F2. Bantuan compiler

- [ ] **FV7: Awalan `verify`, `rule`, `reach` di `hex test`** (D267 (c),
  (d)), dan awalan untuk jenis aturan ketiga. Sejalan dengan `test`,
  `bench`, `fuzz` dan `example`. Cek: test runner; pesan untuk
  signature yang salah.
- [ ] **FV8: `Formal.values`.** Semua nilai kecil sebuah tipe, di atas
  mesin yang sudah membuat nilai dari tipe untuk `Fuzz` (D124); isi
  seperti `int` dan `string` diberi domainnya oleh pemanggil. Kalau
  bentuknya derive, ia mengikuti aturan derive (D150–D152) dan boleh
  menunggu M7 (D112). Cek: variant bersarang, record, `option`.
- [ ] **FV9: File test dan field `opaque`** (D268). Sesudah ini aturan
  pindah dari modul produksi ke file test di kedua contoh.
- [ ] **FV10: Larangan `_` di `step`** (D267 (g)). Cek: snapshot pesan
  error yang menyebut pasangan yang tertelan wildcard.
- **FV11: batal** (D267 (h), 2026-12-01). Tadinya aturan lapisan untuk
  paket pengguna: modul model tidak boleh menyebut modul io. Kemurnian
  `step` tetap konvensi, ditulis di spec (FV2) dan di dokumen rujukan
  (FV17).
- [ ] **FV12: Kesetaraan keadaan** (D267 (f)). Sudah diuji dengan
  tangan (2026-12-01): dua `Map` atau `Set` yang isinya sama tetapi
  urutan sisip atau riwayat hapusnya berbeda adalah `==` dan ditemukan
  di `Set` yang sama. Tugasnya tinggal test yang menjaga sifat itu,
  karena `Formal.verify` bergantung padanya, dan kalimatnya di spec.

### F3. Perintah

- [ ] **FV13: `hex verify [Modul]`** (D267 (c)). Menjalankan fungsi
  `verify...` yang sama dengan `hex test`, tetapi keluarannya dokumen:
  aturan dan statusnya, tabel, diagram, batas; `--json` untuk mesin.
  Doc comment pada konstruktor variant dibaca sebagai arti status dan
  aksi (D267 (j)). Cek: snapshot keluaran untuk kedua contoh.
- [ ] **FV14: Jejak yang enak dibaca.** Sekarang pemeriksa mencetak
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

### F4. Saat ada model yang terlalu besar

- [ ] **FV15: `Formal.sample`.** Urutan aksi acak dengan benih tetap dan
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
- [ ] **FV16: Skala.** Menyimpan sidik jari sebagai ganti keadaan utuh,
  pekerja paralel dengan `Task`, dan reduksi simetri lewat `~canon`.
  Dimulai dengan angka: model mana, berapa keadaan, berapa lama.

### F5. Alur kerja

- [ ] **FV17: Konvensi proyek.** Susunan folder (`spec/changes/`,
  `spec/archive/`, `spec/questions.md`, `src/domain/`, `src/clients/`,
  `src/shell/`) dan satu dokumen rujukan untuk "Bentuk model". Format
  file perubahan: Kenapa; per modul Tambah, Ubah, Hapus; Contoh;
  Pertanyaan untuk produk.
- [ ] **FV18: Skill `change` dan `apply`.** `change` menulis file
  perubahan tanpa kode. `apply` mengubah model dan test, menjalankan
  `hex test`, dan mencocokkan selisih halaman spec dengan file
  perubahan. `apply` tidak boleh melemahkan atau menghapus aturan yang
  tidak disebut di Ubah atau Hapus.
- [ ] **FV19: Skill `counterexample`.** Membedakan bug di `step` dari
  pertanyaan produk; yang kedua masuk `spec/questions.md` dengan
  jejaknya dan pilihannya, dan tidak diputuskan skill.
- [ ] **FV20: Skill `model` dan `wire`.** `model` untuk konsep baru.
  `wire` untuk route, penyimpanan dan efek, dengan gerbang: urutan dari
  `Formal.paths` diputar ulang lewat handler asli dengan `Sqlite` di
  memori dan hasilnya dibandingkan dengan model. Bagian ini belum
  pernah dicoba; FV20 dimulai dengan sketsa, dan boleh menambah tugas.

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
  M6; belum dicatat di sana.
- **Di tingkat `App` sketsa pesanan belum ada jalan menjadi admin,**
  jadi pengiriman hanya diperiksa di tingkat `Order`.

## Urutan dan ketergantungan

- **FV1 selesai,** jadi tidak ada tugas yang masih menunggu keputusan;
  yang ditunggu tinggal persetujuan rencana ini.
- **F1 tidak butuh compiler,** jadi boleh sejajar dengan milestone yang
  berjalan. FV2 sebelum FV3–FV5; FV6 sesudah FV5.
- **F2 menyentuh `hex-types` dan runner `hex test`,** jadi tidak sejajar
  dengan tugas milestone di tempat yang sama. FV8 boleh menunggu M7.
- **FV14 (a) sampai (c) boleh bersama FV5,** dan FV15 boleh kapan saja
  sesudah FV3, karena `Fuzz` sudah ada.
- **F3 sesudah FV5 dan FV7.** F5 sesudah FV13, karena skill butuh
  keluaran untuk mesin; FV17 boleh lebih awal.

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
- **Aplikasi grafis** seperti Quint Studio. Halaman spec adalah teks
  dari `hex verify`.
- **Keluaran HTML** (`hex verify --html`): tidak dulu (Damaera,
  2026-12-01). Diagram tetap teks Mermaid dari `Formal.diagram`, yang
  dibaca GitHub, editor dan alat lain. Kalau nanti diinginkan,
  halamannya mudah dengan `Html`; yang perlu diputuskan adalah cara
  menggambar grafnya (`mermaid.js` dari CDN, disertakan di `hex`, atau
  tata letak sendiri ke SVG).
- **Modul AI di dalam Hex.** AI tinggal di luar, dan memakai keluaran
  `hex verify` dan `hex test`.
