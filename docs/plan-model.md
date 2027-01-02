# Rencana Model: desain Hex yang diperiksa `Formal`

**Status: disetujui Damaera pada 2026-12-12, dimulai dari MD2;
keputusannya D342, semua sesuai usulan.** Ditulis 2026-12-11 atas
permintaan Damaera, dari percakapan hari itu dan satu sketsa yang jalan
dengan `hex` terpasang (`~/.hex/bin/hex`, commit `b3901e7`):
`sketch/shared-lock/`, yang di MD2 menjadi `models/shared-lock/`.
Rencana ini terpisah dari
milestone, seperti `docs/plan-formal.md`: ia tidak menambah syarat selesai
M7, dan tugasnya berawalan `MD` (D342 (e)).

`docs/plan-formal.md` memeriksa aturan produk program yang ditulis dalam
Hex. Rencana ini memakai alat yang sama untuk **desain Hex sendiri**:
protokol runtime, server dan replikasi ditulis sebagai model kecil dalam
Hex (keadaan, aksi, satu `step`), dan `Formal.verify` mencoba setiap
urutan langkah antar-thread, antar-task atau antar-proses di dunia kecil.
Yang diperiksa adalah desainnya, bukan kode Rust-nya. Model desain yang
sudah jalan dibaca dari keputusan dan kodenya; model desain baru ditulis
sebelum kodenya, saat mengubah desain masih murah.

| Sambungan | Apa yang memeriksa |
| --- | --- |
| Keputusan ke model | manusia: setiap model menyebut keputusan dan fungsi yang ia tiru, dan apa yang ia tinggalkan |
| Model ke aturan | `Formal.verify`: semua urutan di dunia kecil; uji mutasi untuk setiap aturan |
| Model ke kode Rust | review, dan test Rust yang ditulis dari jejak model. `scripts/loom.py` (D425) menjalankan kode Rust-nya sendiri; model desain tetap untuk desain |

Sumber:

- `CLAUDE.md` (spec sumber kebenaran; cara verifikasi tugas runtime);
- `docs/plan-formal.md`, `skills/hex-formal/` (bentuk model, aturan
  keras, uji mutasi), D267, dan D340 (c) (`~expect`, FV35);
- keputusan desain yang disebut di tiap model di bawah;
- `models/shared-lock/` (sketsa 2026-12-11, dipindah di MD2).

## Titik awal (sketsa, 2026-12-11)

Jawaban singkat untuk "apakah bahasa atau `Formal` perlu diubah?":
**tidak.** Model desain adalah paket Hex biasa dengan fungsi `verify...`.

Sketsanya (sekarang `models/shared-lock/`) memodelkan kunci sel `Shared` (D321) seperti
`crates/hex-runtime/src/shared.rs` menulisnya (`acquire`, `take_free`,
`release`): satu aksi adalah satu operasi atomik pada word kunci, atau
satu blok yang memegang mutex antrean. Yang bergantung waktu dibiarkan
sebagai pilihan: berputar dulu atau tidak (`others_run`), dan sudah lewat
`FAIR` atau belum saat kunci dilepas. Dunianya tiga task yang
masing-masing menjalankan satu `update`, dan satu pembatalan (T69) yang
bisa datang kapan saja.

| Run | Hasil |
| --- | --- |
| Seperti ditulis, 3 task | 7.418 keadaan dan 289.302 langkah, paling dalam 27: 1 dari 6 aturan patah |
| Dengan perbaikan, 3 task | 7.460 keadaan dan 290.940 langkah, paling dalam 27: 6 aturan terpenuhi, 4 saksi tercapai |
| Dengan perbaikan, 4 task | 150.828 keadaan dan 7.843.056 langkah, paling dalam 38: 6 aturan terpenuhi, 5 saksi tercapai |

Ketiganya 2 detik, build debug. Kelima aturan keselamatan patah oleh
mutasinya masing-masing: tanpa tanda `QUEUED`, `take_free` yang
mengabaikan `LOCKED`, penyerahan yang membiarkan word tidak terkunci,
waiter yang menyerah tanpa dibatalkan, dan antrean yang tidak dibersihkan.

**Temuan: wakeup yang hilang** ("every task can still end", 15 langkah).
A memegang kunci, B dan C menunggu di antrean. B dibatalkan, dan
`park_until`-nya kembali dengan `ready = false`; tepat saat itu A melepas
kunci dengan `FREED` untuk B. B melihat `FREED` dan pergi
(`FREED => return false`) tanpa membangunkan siapa pun, padahal jalur
`HANDED` meneruskan kunci. Kunci bebas dengan `QUEUED`, dan C parkir
sampai ada `update` lain pada sel yang sama; kalau tidak ada lagi, C
menggantung. Perbaikan yang dicoba di model: B membangunkan waiter
berikutnya dengan `FREED`, di bawah mutex antrean, dan membersihkan
`QUEUED` kalau antreannya habis. Jalurnya juga ditelusuri di kode
(`acquire`, dan `park_until` di `scope.rs`); belum ada test Rust yang
mereproduksinya.

## Desain mana yang diberi model

Sebuah desain diberi model kalau ketiganya berlaku:

1. ada keadaan yang bertahan antar langkah;
2. ada lebih dari satu pelaku yang langkahnya bisa berselang-seling
   (task, thread, proses, klien), atau lingkungan yang bisa gagal di
   tengah (jaringan putus, proses mati, pembatalan);
3. aturannya "tidak pernah", "selalu" atau "masih bisa", dan benar
   atau salahnya bergantung pada urutan kejadian, jadi test biasa sulit
   mengenainya.

Modul stdlib yang berupa fungsi murni tidak diberi model: `step`-nya
akan sama dengan fungsinya, jadi `Formal` tidak menemukan apa pun yang
tidak ditemukan test. Alatnya test contoh, `Fuzz` (D91, D124),
`Test.golden` dan perbandingan dengan JS (D92). Pembagian stdlib
(2026-12-11):

| Kelompok | Modul |
| --- | --- |
| Diberi model | `Shared`, `Channel`, `Task` (di tingkat runtime, karena pembungkus stdlib-nya tipis); `Http` (server, pool klien, WebSocket); `Turso` (replikasi); `Sql.Pool`, `Sqlite`, `Turso` dan `Query.migrate`; `Process`; komponen `Htmx` |
| Fungsi murni | `Array`, `String`, `Map`, `Set`, `Iter`, `Json`, `Bytes`, `Char`, `Math`, `Option`, `Result`, `Date`, `Duration`, `Time`, `Path`, `Url`, `Mime`, `Regex`, `Toml`, `Markdown`, `Html`, `Attr`, `Form`, `Validate`, `Env`, `Flag`, `Crypto`, `Compress` |
| Pembungkus tipis | `Fs`, `File`, `Console`, `Log`, `Net`, `Dns`, `Dgram`, `Tls`: cara mereka menunggu tercakup MD9, dan mesin keadaan TLS milik `rustls` |
| Tercakup model lain | `SharedMap` (64 `Shared` yang terpisah; MD5), `Arena` (MD10) |
| Alat | `Test`, `Bench`, `Fuzz`, `Formal`, `FormalPlay`, `PageTest` |

Modul baru, atau modul yang berubah sehingga memenuhi ketiga syarat,
diberi model menurut cara kerja di bawah.

## Daftar model

| Tugas | Model | Desain | Kenapa diperiksa | Fase |
| --- | --- | --- | --- | --- |
| MD2, MD3 | Kunci `Shared` | D321, T70 | wakeup yang hilang, sudah diperbaiki | F1 |
| MD4 | Replikasi Turso | D334, sebelum T432–T434 | protokol antar-proses, belum ada kodenya | F2 |
| MD5 | Baca dan penjumlahan `Shared` | T70, T85, D56, D321 (e3) | epoch pembaca, ubah di tempat, `UPDATING` | F3 |
| MD6 | `Channel` | T71, D31, D49, D99, D199 | park dan bangun, tutup saat sender terakhir lepas, pembatalan | F3 |
| MD7 | Scope dan pembatalan | T68, T69, D49 | tidak ada task yang hidup lebih lama dari scope-nya, panic, `Task.timeout` | F3 |
| MD8 | Scheduler | T64, T89, D66, D321, D130 | tidur dan bangun tanpa lock, slot `NEXT`, worker cadangan | F3 |
| MD9 | Reactor | T66 | kesiapan edge-triggered yang diingat, timer, pembatalan | F3 |
| MD10 | Hitungan referensi lintas thread dan arena | D41, T65, T85, T87, T88, D65 | penanda `SHARED`, dilepas lagi, salinan keluar arena | F3 |
| MD11 | Siklus hidup server HTTP | T73, D48, D120, T126 | keep-alive, batas koneksi, shutdown, GOAWAY | F4 |
| MD12 | Pool klien HTTP | T124, D84, D95, D100 | koneksi yang dipakai lagi dan dikirim ulang | F4 |
| MD13 | Pool database dan migration bersamaan | `Sql.Pool`, T226, D198, D190 | token kapasitas lawan pembatalan, slot koneksi, antrean penulis WAL, migration sekali | F4 |
| MD14 | Proses anak | T161 | reap dan `kill` tanpa pid yang sudah dipakai lagi | F4 |
| MD15 | WebSocket | T214, D200 | gerbang tulis, close, shutdown 1001 | F4 |
| MD16 | Komponen | D149 | `model` bertanda tangan, `hx-sync`, dua tab, model lama dikirim ulang | F5 |

## Kapan selesai

Rencana ini selesai kalau:

- D342 diputuskan, model tinggal di tempatnya dan dijalankan `cargo test`
  (D342 (a), (b));
- **F1 sampai F3 selesai:** setiap model punya kepala yang menyebut
  desainnya, aturan dan saksi, dunia yang ditulis beserta yang
  ditinggalkan, dan uji mutasi untuk setiap aturan;
- **setiap bug yang ditemukan model diperbaiki**, dengan model hijau dan
  test Rust, atau dicatat sebagai tugas dengan jejaknya (D342 (d));
- **model replikasi hijau sebelum kode T432** (D342 (f)).

F4 dan F5 bukan syarat selesai: model-model itu dikerjakan saat bagiannya
berubah berikutnya, atau kalau diminta.

## Cara kerja

Aturan `CLAUDE.md` berlaku, ditambah:

- **Aturan keras skill `hex-formal` yang berlaku di sini:** aturan tidak
  dilemahkan supaya lolos, batas dunia tidak dikecilkan tanpa persetujuan,
  setiap klaim membawa batasnya (baris yang dicetak `Formal.verify`), dan
  setiap aturan diuji dengan mutasi. Pengganti aturan keras 1: jejak yang
  menunjukkan perilaku yang tidak diputuskan keputusan mana pun menjadi
  pertanyaan di `docs/decisions.md`, bukan tambalan di model.
- **Kepala setiap model:** keputusan dan fungsi yang ditiru (file dan
  nama fungsi), ukuran satu aksi (satu operasi atomik, satu blok di bawah
  kunci, satu pesan), dan yang ditinggalkan.
- **Waktu dan lingkungan sebagai pilihan,** bukan angka: putaran, `FAIR`,
  batas waktu, jaringan putus, proses mati. Setiap pilihan adalah aksi,
  jadi semuanya dicoba.
- **Asumsi memori:** setiap operasi atomik dianggap sequentially
  consistent. Urutan `Acquire`, `Release` dan `Relaxed` tidak diperiksa;
  itu pekerjaan loom (lihat "Tidak termasuk").
- **Desain baru** (MD4): model hijau sebelum kode tugasnya. Desain yang
  berubah di tengah kode kembali ke model dulu.
- **Desain yang sudah jalan:** tugas yang mengubah fungsi yang dimodelkan
  mengubah modelnya dulu (D342 (c)).
- **Bug dari model:** jejaknya dicatat, perbaikannya dicoba di model dulu,
  lalu perbaikan runtime adalah tugas runtime biasa: test Rust yang
  memutar jejak itu kalau bisa deterministik, `cargo test` penuh,
  `bench/check.sh --stats-only`, macOS dan Linux arm64 (`--quick`).
- **Tidak menyentuh compiler atau `Formal`.** Model yang butuh fitur
  `Formal` baru lewat `docs/plan-formal.md`.
- **Checkout bersama.** Commit hanya path sendiri.

## Keputusan

D342 (diputuskan Damaera 2026-12-12, semua sesuai usulan; rinciannya di
`docs/decisions.md`):

| Butir | Pertanyaan | Keputusan |
| --- | --- | --- |
| (a) | Letak model | `models/<nama>/` di akar repo, satu paket Hex per model |
| (b) | Gerbang | test e2e `crates/hex-cli/tests/models.rs` di `cargo test`, dengan `hex` hasil build |
| (c) | Model tetap sama dengan kode | komentar di kepala file runtime yang menunjuk modelnya, dan aturan kerja di atas |
| (d) | Bug dari model | tugas di rencana ini; model "seperti ditulis" tetap ada dengan `~expect` sampai perbaikannya masuk |
| (e) | Awalan tugas | `MD` |
| (f) | Urutan | F1, lalu F2 sebelum T432, lalu F3; T432–T434 di `docs/plan-m7.md` menunggu MD4 |

## Tugas

### F0. Keputusan

- [x] **MD1: D342 dijawab.** Rencana ini disetujui atau diubah, dan
  `docs/plan-m7.md` F7 diberi catatan bahwa T432 menunggu MD4 (kalau
  (f) disetujui).
  Catatan (2026-12-12): semua sesuai usulan (Damaera); catatan T432
  ditulis di `docs/plan-m7.md` F7, dan rencana ini disebut di
  `docs/roadmap.md`.

### F1. Kunci `Shared` dan bugnya

- [x] **MD2: Model kunci `Shared`** (D321). Sketsa pindah ke
  `models/shared-lock/` menurut D342 (a): kepala model, tiga run di atas,
  saksi "a woken task waits again ahead of the others" di dunia empat
  task, dan uji mutasi yang tercatat. Model "seperti ditulis" memakai
  `~expect` (FV35); sampai FV35 ada, sebuah fungsi `test...` memeriksa
  `Formal.problems` sama dengan masalah wakeup yang hilang itu.
  Catatan (2026-12-12): model di `Lock.hex`, aturan dan run di
  `Lock.test.hex`; gerbangnya `every_model_passes` di
  `crates/hex-cli/tests/models.rs` (setiap paket `models/`, build debug,
  `HEX_LEAK_CHECK=1`, stderr kosong, setiap run memeriksa semua keadaan).
  Kepala `shared.rs` menunjuk modelnya (D342 (c)); `sketch/` dihapus.
  Batasnya, dicetak `hex test` di macOS:
  - seperti ditulis, 3 task: 7.418 keadaan dan 289.302 langkah, paling
    dalam 27: 1 dari 6 aturan patah, "every task can still end" sesudah
    15 langkah. `testTheLockAsWrittenLosesAWakeup` memeriksa masalah itu
    lewat `Formal.problems`, dan jejaknya di
    `src/testdata/Lock.lostWakeup.golden`;
  - dengan perbaikan, 3 task: 7.460 keadaan dan 290.940 langkah, paling
    dalam 27: 6 aturan terpenuhi, 4 saksi tercapai;
  - dengan perbaikan, 4 task: 150.828 keadaan dan 7.843.056 langkah,
    paling dalam 38: 6 aturan terpenuhi, 5 saksi tercapai.

  Uji mutasi, diulang pada model yang dipindah (run dengan perbaikan,
  3 task, salinan di luar repo): `take_free` yang mengabaikan `LOCKED`
  mematahkan "the word knows the holder" (3 langkah) dan "only one f runs
  at a time" (5); tanda `QUEUED` yang tidak dipasang mematahkan "a
  release finds the waiters" (5) dan "every task can still end" (8);
  penyerahan yang membiarkan word tidak terkunci mematahkan "the word
  knows the holder" (9) dan "only one f runs at a time" (14); waiter yang
  menyerah tanpa dibatalkan mematahkan "only a cancelled task skips its
  f" (7); antrean yang tidak dibersihkan mematahkan "the queue is the
  waiters" (8), "the word knows the holder" (12) dan "every task can
  still end" (11). "every task can still end" juga patah oleh desain
  seperti ditulis, yaitu bug MD3.
- [x] **MD3: Perbaikan runtime.** Cabang `FREED` yang dibatalkan di
  `acquire` membangunkan waiter berikutnya, seperti di model. Test:
  test Rust yang memutar jejak 15 langkah, deterministik seperti
  `the_lock_goes_to_a_task_that_waited_long` kalau bisa; stres
  `share.rs` dengan pembatalan. Sesudahnya model "seperti ditulis"
  dibuang dan `step` model mengikuti kode baru.
  Catatan (2026-12-25): akhir tunggu task yang dibatalkan pindah ke
  `give_up` di `shared.rs`; cabang `FREED`-nya membangunkan waiter
  berikutnya. Test deterministik
  `a_cancelled_task_gives_its_turn_to_the_next` memutar akhir jejak
  model (tiga waiter menyerah berturut-turut, dengan kunci dibebaskan
  dan diserahkan), dan gagal tanpa perbaikan. Stres
  `a_cancelled_task_leaves_the_lock_to_the_next` di `tests/shared.rs`
  (40.000 putaran, pemegang kunci membatalkan waiter pertama tepat
  sebelum melepas): dengan 20.000 putaran dan tanpa perbaikan 3 dari 8
  jalan macet; dengan perbaikan 16 dari 16 lolos. `passOn` dan
  `Lock.lostWakeup.golden` dibuang dari model; 3 task 7.460 keadaan
  dengan 5 saksi, 4 task 150.828 keadaan dengan 6 saksi, 6 aturan
  terpenuhi. Saksi barunya "a cancelled task wakes the next waiter".

### F2. Replikasi, sebelum kode (D334)

- [ ] **MD4: Model replikasi Turso.** Satu aksi satu pesan, `fsync` atau
  transaksi, bukan per byte.
  - **Penulis:** commit, `fsync`, checkpoint yang membuka generasi log
    baru, generasi lama disimpan sampai `keep`, checkpoint ditahan
    selama menyalin `app.db` (D334 (e)).
  - **Jaringan:** frame terkirim, sambungan putus, frame terpotong atau
    checksum salah (D334 (h)).
  - **Replica:** frame dan posisinya diterapkan dalam satu transaksi;
    mati dan nyala lagi; meminta dari posisinya; salinan saat `connect`;
    berhenti mengikuti kalau tertinggal melewati `keep`; menolak frame
    penulis lain (D334 (i)); `waitFor` (D334 (g)); `Query.migrate`
    menunggu migration lewat log (D334 (j)).
  - **Aturan:** replica tidak pernah mendahului log penulis yang sudah
    di-`fsync`; isi replica selalu awalan riwayat penulisnya, jadi tidak
    ada frame yang hilang atau ganda, juga sesudah mati; frame penulis
    lain tidak pernah diterapkan tanpa salinan baru; replica yang
    berhenti mengikuti mengatakannya di status; `waitFor` memberi `Ok`
    hanya kalau posisinya sudah diterapkan; `Query.migrate` di replica
    memberi `Ok` hanya kalau migration-nya sudah datang.
  - **Saksi:** replica mengejar sesudah mati, mengambil salinan, berhenti
    mengikuti, dan dua penulis berturut-turut. Selalu bisa dicapai:
    replica yang tersambung bisa mengejar penulisnya.
  - Pertanyaan yang muncul masuk ke `docs/decisions.md` sebelum T432.

### F3. Konkurensi runtime yang sudah jalan

- [ ] **MD5: Baca dan penjumlahan `Shared`** (T70, T85, D56, D321 (e3)).
  Pembaca dengan dua penghitung menurut epoch, penulis yang mengganti
  nilai lalu menunggu pembaca epoch lama, pemegang yang mengubah di tempat
  saat unik (T85), dan penjumlahan yang mendaftar di `state` lawan
  `UPDATING`. Aturan: objek tidak pernah dibebaskan atau diubah di tempat
  selama pembaca lain masih bisa mendapatkannya; `f` jalan tepat sekali
  pada nilai terbaru; penjumlahan tidak pernah hilang dan tidak pernah
  mendarat di tengah `f`.
- [ ] **MD6: `Channel`** (T71, D31, D49, D99, D199). Antrean terbatas,
  sender dan receiver yang parkir, `trySend`, sender terakhir yang lepas
  (tutup), receiver yang lepas (kiriman dibuang), dan pembatalan. Aturan:
  setiap nilai diterima tepat sekali atau dilepas saat kedua ujung hilang;
  receiver mendapat akhir hanya sesudah semua nilai; urutan kiriman satu
  sender terjaga; tidak ada wakeup yang hilang; sender yang dibatalkan
  berhenti.
- [ ] **MD7: Scope dan pembatalan** (T68, T69, D49). Pohon scope dan task,
  panic di satu task, scope di dalam scope, `Task.timeout`. Aturan: tidak
  ada task yang hidup lebih lama dari scope-nya; panic membatalkan
  saudaranya dan menjadi panic scope tepat sekali; task yang dibatalkan
  berhenti di titik tunda berikutnya; tidak ada scope yang menunggu
  selamanya.
- [ ] **MD8: Scheduler** (T64, T89, D66, D321, D130). Deque per worker,
  injector, slot `NEXT` dengan `NEXT_MAX`, `sleepers` lawan `queued`,
  panggilan blocking, monitor dan worker cadangan sampai `CALLS`. Aturan:
  tidak ada bangun yang hilang (task antre, semua worker tidur); task yang
  antre selalu masih bisa jalan; jumlah cadangan tidak melewati batasnya.
- [ ] **MD9: Reactor** (T66). Kesiapan yang dilaporkan sekali saat
  berubah, task yang membaca sampai `WouldBlock` lalu mendaftar, timer,
  dan pembatalan. Aturan: kesiapan yang datang sebelum task mendaftar
  tidak pernah hilang; task yang menunggu socket yang siap selalu masih
  bisa bangun.
- [ ] **MD10: Hitungan referensi lintas thread dan arena** (D41, T65, T85,
  T87, T88, D65). Graf objek kecil di dua thread: `hex_share` saat dikirim,
  `inc` dan `dec`, copy-on-write, dilepas dari status dibagi (T85),
  alokasi di arena dan salinan keluar arena, objek immortal. Aturan: objek
  tidak dibagi hanya bisa dicapai satu thread; objek dibagi hanya memegang
  objek dibagi; tidak ada yang lebih tua memegang objek arena; objek
  tidak dibebaskan selama masih bisa dicapai; "unik" hanya kalau memang
  unik. Model ini yang paling sulit dibatasi; dunianya diputuskan di awal
  tugas dan ditulis di kepalanya.

### F4. Server, klien dan proses (bukan syarat selesai)

- [ ] **MD11: Siklus hidup server HTTP** (T73, D48, D120, T126). Koneksi
  yang menganggur dan yang sedang menjawab, batas koneksi (yang paling
  lama menganggur ditutup), shutdown (berhenti menerima, tutup yang
  menganggur, tunggu paling lama 10 detik, lalu batalkan), GOAWAY HTTP/2.
- [ ] **MD12: Pool klien HTTP** (T124, D84, D95, D100). Koneksi yang
  disimpan, yang ditutup server diam-diam, dan pengiriman ulang sekali.
  Aturan utama: request yang metodenya tidak boleh dikirim dua kali tidak
  pernah dikirim dua kali.
- [ ] **MD13: Pool database dan migration bersamaan** (`Sql.Pool`, T226,
  D198, D190). `Sql.Pool` di `lib/hex/Sql.hex` (dipakai `Postgres`):
  kapasitas `max` sebagai token `None` di sebuah `Channel`, `connect`,
  `release`, `use` dengan `Task.isolate`, dan pembatalan di setiap titik
  tunda. Slot koneksi SQLite dengan flag atomik dan condition variable,
  antrean penulis WAL Turso, dan `Query.migrate` dari beberapa program dan
  task. Aturan: jumlah token ditambah koneksi yang terbuka selalu `max`;
  setiap migration jalan tepat sekali; migration yang gagal tidak
  menyisakan apa pun; tidak ada pemanggil yang menunggu selamanya.
  - **Diduga dari membaca kode, belum dibuktikan (2026-12-11):**
    `Pool.connect` mengembalikan token hanya kalau `p.connect()` memberi
    `Error`. `Net` menghentikan task yang dibatalkan (`if cancelled() {
    stop() }`) dan Hex tidak punya `finally`, jadi pembatalan selama
    koneksi dibuka (misalnya `Task.timeout` saat database lambat)
    menghilangkan tokennya, dan setelah `max` kejadian setiap query
    menunggu selamanya. Kalau model membuktikannya, `Sql.Pool` didahulukan
    dari F4, seperti F1.
- [ ] **MD14: Proses anak** (T161). Thread reap per anak, `kill` di bawah
  kunci yang sama, dan pid yang dipakai lagi oleh sistem. Aturan: `kill`
  tidak pernah mengirim sinyal ke pid yang sudah diberikan ke proses lain;
  setiap anak di-reap.
- [ ] **MD15: WebSocket** (T214, D200). Gerbang tulis, pembaca yang
  menjawab ping dan close, close dengan tunggu 5 detik, dan shutdown 1001.
  Aturan: satu pesan keluar utuh; kiriman sesudah akhir dibuang; setiap
  koneksi berakhir dalam batasnya.

### F5. Desain stdlib (bukan syarat selesai)

- [ ] **MD16: Komponen** (D149). `model` bertanda tangan di halaman,
  `hx-sync` per komponen, dua tab, dan model lama yang dikirim ulang.
  Kemungkinan besar menghasilkan pertanyaan, bukan bug: tanda tangan
  menolak model yang diubah, tetapi tidak menolak model lama yang pernah
  diberikan server.

## Urutan dan ketergantungan

- F0 dulu.
- F1: MD2, lalu MD3 (tugas runtime).
- F2 sebelum T432 (D342 (f)); sejajar dengan F1.
- F3: MD5 dulu, karena selnya sama dengan MD2; MD6 sampai MD10 dalam
  urutan apa pun. MD10 terakhir kalau dunianya ternyata besar.
- F4 dan F5 saat bagiannya berubah, atau kalau diminta.

## Tidak termasuk

- **Kode Rust sama dengan model.** Miri untuk `unsafe`, loom atau shuttle
  untuk urutan thread di kode asli, Kani untuk fungsi kecil: rencana
  tersendiri kalau diinginkan. Model di sini memeriksa desain.
- **Urutan memori yang lemah** (`Acquire`, `Release`, `Relaxed`). Model
  menganggap setiap operasi atomik sequentially consistent.
- **Semantik bahasa dan compiler:** soundness sistem tipe, copy-on-write
  dan reuse di codegen, escape analysis. MD10 hanya tingkat runtime.
- **Penjadwal deterministik** untuk memutar jejak model di runtime asli
  (sama dengan `docs/plan-formal.md`).
- **Fitur baru `Formal`.** Kebutuhan dari model dicatat, lalu lewat
  `docs/plan-formal.md`.
- **Windows** (D113).
