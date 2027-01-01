# Rencana paket `Ui`: UI lintas-target dengan primitif bergaya React Native

**Status: bagian web dimulai 2026-12-25 (D392); desktop dan mobile masih
draf. Bukan lagi milestone Hex (D389, 2026-12-25).** `Ui` menjadi paket di repo sendiri, seperti `turso` dan
`htmx`. Kalau berbeda, bagian "Perubahan 2026-12-25" menang atas teks di
bawahnya, yang masih memakai nama M8. Ditulis 2026-11-24 atas permintaan
Damaera, saat M6 masih berjalan dan M7 belum punya rencana. Rencana ini
bergantung pada D172, yang baru sebagian diputuskan: elemennya sudah
(primitif bergaya React Native), desktop digambar sendiri tanpa WebView,
dan style mengikuti cara React Native dengan tema sebagai record, tetapi
web interaktif dan urutan target masih terbuka, dan jawabannya bisa
mengubah fase F1, F3 dan F5. Nomor tugas dimulai dari T301 untuk memberi
ruang pada M7; nomornya diatur ulang saat rencana disetujui.

**Penampil per platform (D399, 2026-12-27):** SwiftUI di macOS dan iOS,
Jetpack Compose di Android, Linux dan Windows diputuskan sesudah Android.
D399 menang atas "desktop digambar sendiri", tabel library desktop dan
mobile, serta fase F4 dan F5 di bawah. Kodenya menunggu aba-aba Damaera.

Tinjauan 2026-11-25 menemukan empat masalah struktur dan sejumlah hal yang
belum disebut; lihat "Tinjauan rencana". Semuanya harus dijawab sebelum
rencana ini disetujui, dan daftar tugas di bawah belum mengikutinya.

Gagasannya: satu pohon UI dari sedikit primitif (`View`, `Text`, `Image`,
`TextInput`, `ScrollView`, `Pressable`, `Link`, dan satu daftar
tervirtualisasi), dengan style cara React Native yang bisa diberi tema dan
state bergaya Elm, supaya pohon yang sama bisa ditampilkan di web, desktop
dan mobile. Hex sudah punya separuh bahannya: data immutable yang cocok
dengan model `model`/`update`/`view`, `Task` dan `Channel` untuk kerja
latar belakang, `Html` untuk keluaran di web, dan binary native tanpa GC.

Draf pertama meniru react-strict-dom (subset DOM dan CSS, modul `Strict`).
Arah itu diganti pada hari yang sama; alasannya ada di D172. Nama modul di
sini `Ui`, masih sementara (T302).

Sumber:

- `CLAUDE.md` dan `docs/roadmap.md`;
- stdlib §5 (halaman HTML) dan `lib/hex/Html.hex`, `lib/hex/Attr.hex`;
- overview (Non-goals: keluaran JavaScript, mode tanpa runtime);
- D74 (`hex-ffi`), D101 dan D133 (island WASM dibatalkan di M6),
  D149 (komponen bergaya Elm lewat htmx, T232), D113 (Windows ditunda),
  D112 (M7), dan D172 (keputusan UI ini).

## Perubahan 2026-12-25 (D389)

- **Letak:** `Ui`, `Style`, `App` dan crate `hex-ui` ada di repo paket,
  bukan di `lib/hex` dan `crates/`. Dokumentasinya juga di sana (T301,
  T321), bukan di `docs/spec/`. Pustaka UI tidak masuk arsip Hex, jadi
  aturan ukuran untuk installer tidak berlaku lagi.
- **Yang dibutuhkan dari Hex lebih dulu** (`docs/roadmap.md`, "Sesudah
  v0.1"): task yang tetap di main thread, library sistem yang ikut
  di-link, dan `bool` di jembatan Rust.
- **WASM kembali ke rencana (D390, 2026-12-25), sesudah v0.1:** target
  compiler-nya di `docs/plan-wasm.md`, jadi jalan wasm di T310 dan T311
  terbuka lagi; vdom dan jembatan DOM tetap milik paket. Sebelumnya, untuk
  web tinggal `update` di server atau web statis (D172 butir 3 (b) dan (c)),
  yang masih terbuka.
- **Harga sebagai paket:** paket native dari git dibangun dari sumber,
  jadi pemakainya butuh Rust, sampai ada binary jadi untuk paket (D89).
- **Belum dijawab:** T317 meminta `hex dev` mengenal `App`;
  T305a meminta tipe `role` yang sama dengan `PageTest`; dan T319 butuh
  target iOS atau Android di compiler, yang tidak bisa ditulis paket.
- **Waktu:** bagian yang tidak menyentuh compiler dimulai 2026-12-25
  (D392); sisanya sesudah v0.1.

### Yang sudah dibuat (D392, 2026-12-25)

Di folder paket, di luar repo ini. Web dikerjakan dulu, lalu desktop, lalu
mobile, masing-masing dengan penerimaan sendiri.

| Tugas | Keadaan |
| --- | --- |
| T301 spec, T302 bentuk | versi pertama sebagai komentar dokumen dan README paket; belum ditinjau |
| T303 pohon dan style | ada, tanpa daftar tervirtualisasi, breakpoint, modal, dan elemen form selain teks |
| T304 `App` | ada, dengan `Cmd`, tanpa `Sub` |
| T305 perbandingan pohon | ada, dengan `key` dan JSON; tanpa `lazy` |
| T305a test pengguna | ada (`Ui.AppTest`), dengan tipe `role` sendiri |
| T309 halaman statis | ada (`Ui.Web.page`) |
| T310, T311 web interaktif | jalan dengan compiler prototipe di Chrome 159 dan WebKit: contoh todos 87 KB gzip. Menunggu WA3–WA9 di `docs/plan-wasm.md` |
| Island (D393) | jalan dengan compiler prototipe: server native menulis halaman, dan WASM memakai elemen yang ada; 136 KB gzip |
| Berikutnya | elemen lain di web; penampil desktop dan mobile (D399) menunggu aba-aba |
| Lainnya | belum |

## Titik awal (perkiraan, saat M6 selesai)

Diperiksa ulang saat rencana disetujui.

- **Web:** `Html`, `Attr` dan `Htmx` untuk halaman di server, dan komponen
  bergaya Elm yang `update`-nya jalan di server (D149, T232). Tidak ada
  kode Hex yang jalan di browser (D133).
- **Codegen:** Cranelift (debug) dan LLVM 19 (`--release`) untuk macOS dan
  Linux. Cranelift tidak menghasilkan wasm (D101), jadi wasm hanya lewat
  LLVM, dan backend itu belum ada.
- **Runtime:** satu crate `hex-runtime` (scheduler, io, HTTP, SQLite).
  Belum ada jendela, input, gambar, atau teks.
- **FFI:** tidak ada FFI ke C. `hex-ffi` hanya untuk jembatan Rust milik
  pengguna (D74).
- **Platform:** macOS dan Linux, arm64 dan x86-64. Belum ada iOS atau
  Android.

## Kapan M8 selesai

M8 selesai kalau:

- **Pohon `Ui`:** satu modul bawaan dengan primitif tadi, style bertipe
  dan event bertipe, yang tidak menyebut renderer mana pun, dan yang bisa
  dites tanpa jendela;
- **Web:** pohon yang sama ditulis sebagai `Html` dengan CSS atomik untuk
  halaman dari server, dengan tag semantik menurut `role`, dan interaktif
  dengan cara yang diputuskan D172 butir 3;
- **Desktop:** jendela, input papan ketik dan mouse, teks (termasuk IME
  dan clipboard), dan gambar di macOS dan Linux, digambar sendiri (D172),
  dengan kedua backend compiler;
- **Layout:** flexbox dihitung sekali untuk renderer native, dengan test
  snapshot pada kotak hasil dan test perbandingan terhadap browser. Di
  web, browser yang menghitung;
- **Mobile:** iOS atau Android dijalankan sampai satu layar dengan input
  sentuh, atau fase F5 berhenti di keputusannya dengan alasan tertulis;
- **Penerimaan:** `examples/m8/` jalan persis seperti ditulis di tiap
  target yang selesai, `cargo test`, `bench/check.sh --stats-only` dan
  Linux `--quick` lolos, dan `README.md`, `docs/roadmap.md` serta
  `CLAUDE.md` diperbarui.

## Cara kerja

Sama dengan M6, ditambah:

- **Spec dulu.** Spec belum menyebut UI. Tugas pertama (T301) menulis
  bagian spec dan meminta persetujuan Damaera; tidak ada kode fitur
  sebelum itu.
- **Pohon terpisah dari renderer.** Kode di `Ui` tidak boleh tahu target.
  Perbedaan target hidup di renderer, bukan di aplikasi.
- **Primitif sedikit.** Hal yang tidak bisa dijalankan sama di semua
  target tidak masuk (cascade, selector, CSS global, layout block dan
  inline). Menambah primitif butuh keputusan; mengurangi tidak mungkin
  tanpa merusak pemakai.
- **Web adalah acuan.** Kalau layout sendiri dan browser berbeda, browser
  yang benar. Nilai bawaan style mengikuti react-native-web. Metrik font
  tetap berbeda antar-target, dan itu dicatat, bukan dijanjikan sama.
- **Angka dulu untuk pilihan renderer** (T312), bukan dari artikel orang
  lain; bukti publik tidak meyakinkan.
- **Tanpa mesin browser.** App desktop dan mobile tidak membawa WebView
  (D172).
- **Dependency besar ditanyakan.** `taffy`, `wgpu`, `winit`, mesin teks
  dan `accesskit` masing-masing dicatat sebagai keputusan sebelum
  dipakai.
- **Pintu untuk mode server tetap terbuka** (usulan; D328 masih
  terbuka). `Ui` yang digerakkan server di desktop dan mobile tidak
  dibuat di M8, tetapi tiga hal dijaga supaya bisa menyusul tanpa
  membongkar: pohon `Ui` dan patch-nya bisa diserialkan dengan nomor
  versi di formatnya (T303, T305); crate renderer tidak bergantung pada
  scheduler Hex (F4); dan keputusan mobile menimbang klien tipis sebagai
  pengganti port compiler (T318).

## Keputusan

| Keputusan | Status | Yang menunggu |
| --- | --- | --- |
| D172 | diputuskan, kecuali mobile | diputuskan: elemen bergaya RN, modul terpisah dari `Html`, bukan WebView, desktop digambar sendiri, style cara RN dengan tema sebagai record, transisi sebagai properti style, bentuk program dibiarkan berbeda dari D149 (butir 5 (b), 2026-12-01). Web interaktif lewat WASM (3), `role` menentukan tag (4), web lalu desktop lalu mobile (6): D392 |
| D173 | belum ditulis | rincian web interaktif menurut D172 butir 3 (T310) |
| D174 | ditunda (D399); prototipe selesai | tumpukan gambar desktop: layout, gambar dan mesin teks (T306, T312) |
| D175 | sebagian dijawab D399 | mobile: SwiftUI di iOS dan Compose di Android (D399); yang belum: mana yang dulu, dan cangkang tanpa FFI ke C (T318) |
| D188 | diputuskan | test tingkat pohon untuk `Ui` di M8 (T305a, T317); pustaka test web cara Phoenix di M7 (`PageTest`). Kosakata bersama diputuskan di D333 (j) |
| D328 | terbuka | `Ui` yang digerakkan server di desktop dan mobile (bentuk `Htmx.Component` dengan pohon `Ui`, klien tipis). Tidak dibuat di M8; syarat penjaga pintunya ada di "Cara kerja", T305, T313 dan T318 |

## Arsitektur M8

```
 aplikasi Hex:  init, update(model, msg), view(model): Ui.t<msg>
                          |
               Ui.t (pohon: primitif, style, pesan)
                          |
              beda pohon (operasi, dengan `key` dan `lazy`)
              +-----------+-------------+
         renderer web          layout (flexbox, kotak hasil)
        (Html + CSS            +-----------+-----------+
         atomik; layout   renderer desktop    renderer mobile
         oleh browser)    (gambar sendiri)    (cangkang iOS
                                               atau Android)
```

- **`Ui.t<'msg>`:** varian tertutup dari primitif: `View` (kotak flexbox,
  arah kolom), `Text` (satu-satunya tempat teks), `Image`, `TextInput`,
  `ScrollView`, `Pressable`, `Link`, dan daftar tervirtualisasi yang
  membangun barisnya saat diminta. Aturan isi dipaksa lewat tipe: `Text`
  hanya berisi teks dan `Text` lain, `View` hanya berisi elemen. Tidak ada
  atribut berupa string bebas.
- **Handler:** nilai pesan (`onPress(Increment)`), atau konstruktor pesan
  untuk event yang membawa nilai (`onChange(SetName)`), bukan closure
  bebas. Pohon jadi bisa dibandingkan dan diserialkan.
- **Style** (D172 butir 2): daftar properti bertipe dengan nilai biasa,
  cara React Native; yang terakhir menang. Style adalah nilai biasa:
  `let` di tingkat atas untuk yang tetap, fungsi untuk yang bergantung
  pada tema. Varian `hover`, `focus`, `pressed` dan `disabled` adalah
  bagian dari style dan dipegang renderer, bukan `model` (rincian di
  T302). Tidak ada cascade; pewarisan terbatas pada tipografi di dalam
  `Text`.
- **Tema** (D172 butir 2): record biasa milik pengguna yang dioper ke
  `view`. Ganti tema berarti `view` dipanggil dengan record lain dan
  pohon dibangun ulang; `lazy` ikut memegang tema. Sebagian pohon bisa
  memakai tema lain dengan mengoper record yang berbeda. Mode gelap
  adalah record tema kedua.
- **Transisi** (D172): properti style. Kalau nilai opacity, `transform`
  atau warna berubah di simpul yang sama, renderer menghaluskannya selama
  durasi yang diminta; di web ini `transition` CSS. Properti layout tidak
  dianimasikan. Nilai yang sedang berjalan disimpan renderer, bukan
  `model`. Animasi lain ada di "Belum di M8".
- **`role`:** atribut bertipe untuk aksesibilitas di semua target, yang di
  web juga menentukan tag (usulan D172 4(a)).
- **`App`:** `App.run(init, update, view)` untuk satu program. `update`
  mengembalikan model baru dan `Cmd`; `Sub` untuk waktu dan ukuran
  jendela. Pesan diantar lewat `Channel`; kerja latar belakang memakai
  `Task` dan mengirim pesan balik.
- **State renderer:** posisi scroll, kursor, komposisi IME, fokus, varian
  yang aktif dan transisi yang sedang berjalan disimpan renderer per
  simpul, dikenali lewat posisi dan `key`. `model` tidak pernah dimutasi
  oleh renderer.
- **Perbandingan pohon:** `view` selalu membuat pohon baru, jadi pohon
  lama dan baru tidak berbagi simpul dengan sendirinya. `Ui.lazy(f, x)`
  melewati `f` kalau `x` masih nilai yang sama (murah dicek karena data
  immutable dan dihitung referensinya). Hanya perbedaan yang diteruskan
  ke renderer.

## Kandidat library per renderer

Usulan awal, bukan keputusan: desktop diputuskan di D174 sesudah benchmark
T312, mobile di D175. Status tiap library diperiksa ulang saat itu, dan
masing-masing ditanyakan sebelum ditambahkan (aturan dependency besar).

| Lapisan | Web | Desktop (macOS, Linux) | Mobile |
| --- | --- | --- | --- |
| Jendela dan input | browser | `winit` | `winit`, atau cangkang platform lewat `objc2` (iOS) dan `jni` serta `ndk` (Android) |
| Layout | browser | `taffy` | `taffy` |
| Teks dan IME | browser | `parley` (pembanding: `cosmic-text`) | `parley`; `TextInput` mungkin widget platform (D172 butir 1(d)) |
| Gambar | browser | `vello` di atas `wgpu` (pembanding: `skia-safe`; cadangan tanpa GPU: `vello_cpu`) | sama dengan desktop |
| Aksesibilitas | HTML semantik dari `role` | `accesskit` | `accesskit` kalau adaptornya ada, atau dari widget platform |
| Clipboard | browser | `arboard` | API platform |
| Decode gambar | browser | `image` (hanya PNG, JPEG, WebP) | `image` |
| Interaktif | htmx 4, atau jembatan JS yang dihasilkan compiler (D172 butir 3) | tidak perlu | tidak perlu |

- **Web tidak butuh library.** Browser yang menghitung layout, teks dan
  aksesibilitas; `Ui.toHtml` hanya menulis `Html` dan CSS.
- **Renderer di balik antarmuka kecil.** Daftar gambar (kotak, sudut
  bulat, border, gambar, deretan glyph, klip) dipisah dari `vello`, supaya
  mesin gambar bisa diganti tanpa menyentuh layout dan teks. `vello` belum
  1.0 dan butuh compute shader.
- **GPUI** ikut dibandingkan untuk desktop (D393).
- **Bukan kandidat:** iced, egui dan Slint (pohon, layout dan state
  sendiri), dan Blitz utuh (membawa Stylo, mesin CSS penuh, padahal style
  di sini nilai bertipe). Blitz dan GPUI tetap jadi rujukan cara merangkai
  `taffy`, teks dan gambar.

## Ukuran

Diukur 2026-11-25 di macOS arm64, dari `target/release`. Hex belum punya
installer, jadi ini isi yang akan masuk ke sana.

| Yang diukur | Ukuran |
| --- | --- |
| `hex`, di-strip (sebagian besar LLVM 19 statis) | 96 MB |
| `libhex_runtime.a`, di-strip, per target | 32 MB |
| `lib/` | 0,6 MB |
| Ketiganya untuk satu target, gzip | 41 MB |
| `examples/m1/hello.hex`, release, di-strip | 0,64 MB |
| `examples/m1/hello.hex`, debug | 0,87 MB |

Pembanding unduhan untuk satu target: Node.js 24.14.0 51 MB, Go 1.27.4
68 MB, Rust 1.99.1 profil minimal 90 MB.

Perkiraan untuk tumpukan UI di tabel kandidat (belum diukur; tidak ada
angka terbitan yang bisa dipakai):

- binary app yang memakai `Ui`: dari 0,6 MB menjadi sekitar 10–15 MB di
  macOS, sedikit lebih besar di Linux;
- pustaka UI per target: sekitar 60–120 MB terpasang, 20–35 MB unduhan.
  Empat target yang dibundel berarti 80–140 MB unduhan tambahan, lebih
  besar dari seluruh Hex sekarang.

Aturan yang mengikutinya (usulan, masuk ke D174):

- **Pustaka UI terpisah dari `libhex_runtime.a`,** dan hanya ditautkan
  kalau program memakai `Ui`, seperti data zona waktu di D170. Program
  tanpa `Ui` tidak bertambah ukurannya, dan itu dites (T317).
- **Runtime UI untuk target lain diunduh saat diminta,** bukan dibundel,
  supaya installer dasar tetap sekitar 41 MB untuk satu target.
- **Batas ukuran ditetapkan dari angka T312:** ukuran binary app `Ui`
  kosong dicatat per kandidat, batasnya ditulis di D174, dan dijaga
  dengan bench ukuran sesudahnya.

## Tinjauan rencana (2026-11-25)

Arahnya sudah koheren, tetapi rencana ini belum siap disetujui. Tiap
butir di bawah harus berakhir sebagai keputusan, tugas, atau baris di
"Belum di M8". Yang ditulis sebagai usulan belum dijawab Damaera.

### Struktur

1. **Tiga milestone dalam satu.** Pohon dan web, renderer desktop, dan
   mobile masing-masing sebesar milestone yang sudah lewat; T315 (teks dan
   IME) sendirian lebih besar dari gabungan F1–F3. Usulan: pecah menjadi
   tiga dengan penerimaan sendiri-sendiri: pohon dan web (F0, F1, F3),
   desktop (F2, F4), mobile (F5).
2. **Tidak ada yang tampil di layar sampai T314.** Fasenya berlapis
   (pohon, layout, jendela, gambar, teks), jadi API di F1 dirancang tanpa
   pernah dicoba di renderer sungguhan. Usulan: prototipe kecil di Rust,
   di luar repo seperti prototipe wasm D101, sebelum T301 disetujui:
   penghitung, satu `TextInput`, dan daftar 10.000 baris. T312 pindah ke
   F0, dan angka ukurannya mengisi bagian "Ukuran".
3. **Thread utama belum diputuskan.** `sched::run` memakai thread yang
   memanggilnya sebagai worker 0, dan task berpindah antar-thread (D30).
   macOS dan iOS mewajibkan loop event jendela di thread utama. Jadi
   program `App` harus dimulai dengan cara lain: siapa yang memegang
   thread utama, di mana `update` dan `view` jalan, dan bagaimana event
   serta beda pohon menyeberang. Butuh keputusan sendiri sebelum T304,
   karena ia menentukan bentuk `App` dan cangkang mobile (T318).
4. **Penerimaan tanpa angka.** Belum ada anggaran untuk waktu frame, CPU
   saat diam (harus nol: menggambar hanya kalau ada yang berubah), memori
   dan ukuran. M3 menetapkan angkanya lebih dulu; di sini juga perlu.

### Yang belum disebut

Tanpa ini app sungguhan tidak bisa dibuat (masuk ke T301–T302):

- **Lapisan di atas pohon:** modal, dropdown, tooltip dan menu konteks.
  Posisi absolut tidak bisa keluar dari klip `ScrollView`, dan elemen
  pilihan membutuhkannya.
- **Fokus dan papan ketik:** urutan tab, pintasan, dan perintah ke
  renderer ("fokus ke input ini", "gulir ke sini"). `Cmd` sekarang hanya
  untuk kerja latar belakang.
- **Pemilik teks di `TextInput`:** `model` atau renderer, terutama saat
  komposisi IME.
- **Gambar dan aset:** sumber gambar (berkas, URL, tertanam), pemuatan di
  latar belakang, font kustom, dan cara aset masuk ke binary.
- **`Link` dan rute:** artinya di desktop dan mobile, dan hubungannya
  dengan route bertipe (T172, D176).
- **Scrollbar,** yang harus digambar sendiri, dan baris dengan tinggi
  berbeda di daftar tervirtualisasi.
- **Event:** hit test, masuk dan keluar hover, dan tap melawan gulir di
  layar sentuh.

Khusus desktop (masuk ke F4 atau "Belum di M8"):

- **Menu bar macOS, dialog berkas, judul jendela, lebih dari satu
  jendela.** `winit` tidak memberi menu.
- **Bundel app:** `.app`, ikon dan penandatanganan di macOS, berkas
  `.desktop` di Linux. Rencana baru menyebutnya untuk mobile.

Untuk kerja dan test:

- **API test untuk pengguna:** dijawab D188 (2026-11-26), menjadi T305a
  dan tingkat kedua di T317. Menyetir jendela sungguhan tidak dibuat.
- **Perilaku saat `update` panic.** T304 bilang hanya task-nya yang
  berhenti, tetapi app-nya lalu beku; perlu perilaku yang ditentukan.
- **Test yang deterministik:** satu font tetap untuk snapshot, dan
  renderer CPU, karena Docker (D47) tidak punya GPU dan `vello` butuh
  compute shader.

## Tugas

### F0. Spec dan keputusan

- [ ] **T301: Spec `Ui`.** Bagian baru di `docs/spec/stdlib.md`: primitif,
  style, varian, transisi dan tema, `role`, event, `App`, `Cmd`, `Sub`,
  dan daftar yang tidak ada (grid, selector, CSS global, block dan inline,
  animasi selain transisi). Ditanyakan sebelum kode; D172 butir 1–6 harus
  sudah dijawab. Tidak mengubah compiler.
- [ ] **T302: Keputusan bentuk.** Rincian yang tidak disebut D172: nama
  modul dan primitif, elemen form (checkbox, pilihan, teks banyak baris),
  ikon dan gambar vektor, nama properti style (pendek atau panjang),
  varian, bentuk `transition` dan `transform`, skala bawaan sebagai
  konstanta, breakpoint (di web butuh media query), indikator loading
  sebagai primitif, `Sub` per frame, dan bentuk daftar tervirtualisasi.
  Dicatat sebagai keputusan, lalu dikerjakan di F1.

### F1. Pohon dan model aplikasi (tanpa renderer)

- [ ] **T303: `Ui` dan `Style`** (`lib/hex/Ui.hex`, `Style.hex`): tipe,
  konstruktor primitif, properti style (termasuk `transform` dan
  `transition`) dan varian, dan fungsi murni untuk pohon (`map` pesan,
  `find`, `text`). Doc comment dengan contoh dari awal (aturan T192),
  termasuk satu contoh tema sebagai record. Test: pohon dibangun dan
  dibaca, urutan properti (yang terakhir menang), dan error tipe untuk
  teks di luar `Text` (pesan menunjuk baris dan menyarankan perbaikan).
- [ ] **T304: `App` dan loop pesan.** `App.run`, antrean pesan lewat
  `Channel`, `Cmd` untuk kerja latar belakang dengan `Task`, dan `Sub`.
  Renderer palsu di test mengirim event dan membaca pohon hasilnya. Test:
  urutan pesan, `Cmd` yang selesai setelah model berubah, `Sub` yang
  berhenti saat tidak lagi diminta, dan `panic` di `update` yang hanya
  menghentikan task-nya.
- [ ] **T305: Perbandingan pohon.** Beda dua `Ui.t` menjadi daftar operasi
  (sisip, buang, ganti atribut, ganti teks, pindah) dengan `key` opsional
  untuk daftar, dan `Ui.lazy`. Test: properti (terapkan beda ke pohon lama
  menghasilkan pohon baru) dengan `Fuzz`, `lazy` yang tidak memanggil
  `view` untuk nilai yang sama, dan benchmark kecil di `bench/` untuk
  pohon dengan 10.000 simpul. Pohon dan daftar operasinya bisa diserialkan
  dan dibaca kembali, dengan nomor versi di formatnya (D328); test: pohon
  yang ditulis lalu dibaca lagi sama dengan aslinya.
- [ ] **T305a: Test tingkat pohon untuk pengguna** (D188). `App.test`
  menjalankan `init`, `update` dan `view` tanpa jendela dan tanpa
  renderer. Test mencari elemen menurut `role`, label atau teks, mengirim
  aksi (klik, isi, tekan tombol papan ketik), menunggu `Cmd` selesai, dan
  memeriksa pohon. Efek dipalsukan dengan yang sudah ada (`Http.withMock`,
  override `Time`, D165). Kosakatanya mengikuti `PageTest` dari M7 (D333
  (j), stdlib §7 "Page tests"): nama dan arti `click`, `fill`, `check`,
  `uncheck`, `select`, `within`, `expect`, `expectNone`, `text` dan
  `count`; konstruktor `Role`, `Any`, `Label` dan `Text` dengan aturan
  nama yang sama; pemeriksaan yang mengembalikan `unit`; dan bentuk
  pesan kegagalan yang sama. Tipe `role` satu: tugas ini boleh
  memindahnya dari `PageTest` ke modul yang dijangkau keduanya dengan
  `include`, tanpa mengubah test. Yang hanya milik web (`visit`, `goto`,
  `Css`, cookie, `fetch`, `trigger`) tidak dibawa; tombol papan ketik
  dan menunggu `Cmd` milik tugas ini. Test: contoh penghitung dan form,
  elemen yang tidak ditemukan (pesan menyebut yang dicari dan yang ada
  di pohon), dan `Cmd` yang gagal.

### F2. Layout

Dipakai renderer desktop dan mobile. Di web, browser yang menghitung
layout.

- [ ] **T306: Keputusan layout engine** (D174, bagian pertama): pakai
  `taffy` atau tulis sendiri. `taffy` punya test yang dibangkitkan dari
  Chrome, dan itu sejalan dengan "web adalah acuan". Dicatat dengan
  alasan ukuran dan lisensi, dan ditanyakan sebelum menambah dependency.
- [ ] **T307: Layout flexbox** di crate baru `hex-ui` (atau
  `hex-runtime`, menurut T306): arah, wrap, grow, shrink, basis, align,
  justify, gap, padding, margin, ukuran min dan max, posisi relatif dan
  absolut. Pengukuran teks lewat antarmuka yang diisi renderer. Test
  snapshot pada kotak hasil, dan test yang membandingkan kotak yang sama
  dengan browser tanpa kepala untuk kasus tanpa teks.
- [ ] **T308: `Ui` ke pohon layout.** Style menjadi masukan layout, teks
  diukur lewat antarmuka tadi, dan hasilnya kotak per elemen yang bisa
  dibaca dari Hex (`Ui.measure`) untuk test. Test: contoh tata letak umum
  (bilah atas, daftar, dua kolom, tengah-tengah).

### F3. Web

- [ ] **T309: Renderer statis.** `Ui.toHtml(tree)` menulis `Html.t` dan
  CSS atomik: satu kelas per pasangan properti dan nilai yang ada di
  pohon, varian sebagai pseudo-class, transisi sebagai `transition` CSS
  (dimatikan di bawah `prefers-reduced-motion`), dengan reset flex kolom
  pada tiap `View`, tag menurut `role`, dan `Link` sebagai `a href`.
  Tidak ada langkah build: CSS ditulis saat render dari pohon itu
  sendiri. Pohon yang sama bisa disajikan oleh `Http.html`. Test snapshot
  HTML dan CSS, dan satu halaman contoh lewat `hex dev`.
- [ ] **T310: Rincian web interaktif** (D173). Arah besarnya sudah dijawab
  di D172 butir 3 sebelum M8 dimulai; tugas ini merinci jalan yang
  dipilih. Kalau wasm: ukuran modul dengan angka D101, hydration atau
  render dari awal. Kalau `update` di server: hubungannya dengan T232,
  `Cmd` di server, dan `TextInput` tanpa round trip per ketukan. Kalau web
  hanya statis, F3 selesai di T309.
- [ ] **T311: Web interaktif** (hanya kalau T310 jadi; jalan wasm batal,
  D389). Jalan wasm:
  `--target wasm32`, runtime minimal untuk browser, dan jembatan JS yang
  dihasilkan compiler (bukan ditulis pengguna) untuk menerapkan beda pohon
  (T305) ke DOM. Jalan server: beda pohon dikirim lewat mekanisme D149.
  Test di browser tanpa kepala; pemeriksaan ukuran di `docs/bench/m8.md`.

### F4. Desktop

Desktop digambar sendiri (D172): satu renderer untuk macOS dan Linux.

- [ ] **T312: Benchmark dan keputusan tumpukan gambar** (D174, bagian
  kedua). Satu program kecil per kandidat pada beban yang sama: daftar
  10.000 sampai 100.000 baris dengan virtualisasi (frame time dan biaya
  shaping teks), satu field berubah di model besar sampai frame
  berikutnya, ditambah ukuran binary app kosong, ukuran pustaka per target
  (bagian "Ukuran") dan memori saat diam. Kandidat
  menurut tabel "Kandidat library per renderer": `vello` melawan
  `skia-safe` untuk gambar, dan `parley` melawan `cosmic-text` untuk teks.
  Dicatat di `docs/bench/m8.md` dengan mesin dan versinya. Tidak mengubah
  compiler.
- [ ] **T313: Jendela dan input.** Pembuatan jendela, loop event, papan
  ketik, mouse, scroll dan ukuran/skala layar (HiDPI) di macOS dan Linux,
  dihubungkan ke `App` (T304). Jembatannya ditulis di Rust di crate
  `hex-ui`, tanpa membuka FFI C ke pengguna. Bagian renderer di `hex-ui`
  tidak bergantung pada scheduler Hex: ia menerima pohon dan patch dan
  mengembalikan event, supaya bisa dipakai klien tipis (D328). Test:
  otomatis untuk perutean event pada renderer palsu; jendela sebenarnya
  diuji lewat skrip `--quick`.
- [ ] **T314: Gambar.** Kotak, border, radius, warna, `Image`, klip,
  scroll dan `transform` dengan satu renderer sesuai D174, dan varian
  `hover`, `focus` dan `pressed` dari state yang dipegang renderer.
  - Tahap gambar terpisah dari tahap layout, dan jam frame milik
    renderer.
  - Transisi untuk opacity, `transform` dan warna hanya menggambar ulang,
    tanpa layout dan tanpa memanggil `view`.
  - Setelan "kurangi gerakan" dari sistem membuat durasi menjadi nol.

  Test: snapshot piksel pada beberapa contoh (termasuk satu layar dengan
  dua tema), dengan toleransi antar GPU dicatat; transisi dengan jam palsu
  (override `Time`, D165) di awal, tengah dan akhir, dan tidak ada
  panggilan `view` selama transisi berjalan.
- [ ] **T315: Teks.** Shaping, baris, pembungkus, font sistem, emoji,
  seleksi, kursor dan `TextInput` (satu dan banyak baris), IME dan
  clipboard. Ini porsi terbesar F4; dipecah per kemampuan saat
  dikerjakan.
- [ ] **T316: Aksesibilitas.** Pohon aksesibilitas dari `Ui` (`role`,
  nama, fokus) lewat `accesskit` (kalau D174 memilihnya). Test: pohon
  aksesibilitas untuk contoh yang sama dengan T308.
- [ ] **T317: Penutup desktop.** `hex dev` membuka jendela untuk program
  `App` dan memuat ulang saat file berubah (`hex run` hanya untuk
  `[scripts]`, D463), dan Linux `--quick`
  dengan layar virtual. Pustaka UI hanya ditautkan untuk program yang
  memakai `Ui`: test membandingkan ukuran `hello` sebelum dan sesudah, dan
  bench ukuran menjaga batas dari D174. Test pengguna (T305a) mendapat
  tingkat kedua: klik lewat hit test pada layout sungguhan, dan tangkapan
  layar dari renderer CPU yang dibandingkan dengan `Test.golden`, tanpa
  jendela dan tanpa GPU. Cek Linux penuh di akhir fase (D47).

### F5. Mobile

Fase ini paling berisiko: butuh target compiler dan cangkang platform
tanpa FFI ke C. Ia berjalan sesudah F4, dan boleh berhenti di T318.

- [ ] **T318: Keputusan mobile** (D175): iOS atau Android dulu, bentuk
  cangkang (Swift atau Kotlin yang dihasilkan, memanggil binary Hex
  sebagai pustaka), bagaimana tanpa FFI ke C, penandatanganan dan
  distribusi, dan apakah M8 cukup sampai satu layar di simulator atau
  emulator. Ditimbang juga: klien tipis yang digerakkan server (D328)
  sebagai pengganti T319, karena kliennya hanya renderer di Rust dan
  tidak butuh compiler atau runtime Hex di perangkat. Boleh berhenti:
  kalau biayanya tidak sepadan, mobile pindah ke milestone sendiri
  (seperti Windows, D113) dan M8 selesai di F4.
- [ ] **T319: Target compiler** untuk platform terpilih: triple, linker,
  runtime tanpa fitur yang tidak ada di sana, dan binary sebagai pustaka.
  Test: program non-UI dijalankan di simulator atau emulator.
- [ ] **T320: Cangkang dan renderer mobile:** jendela, sentuhan, papan
  ketik layar, dan tampilan lewat renderer F4 kalau ia jalan di sana, atau
  widget platform untuk `TextInput` dan `ScrollView`. Contoh dijalankan
  sampai satu layar.

### F6. Penutup

- [ ] **T321: Dokumentasi.** Bagian `Ui` di `README.md`, dan `hex doc`
  untuk semua modul baru terbaca utuh.
- [ ] **T322: Penerimaan M8.** `examples/m8/` jalan persis seperti
  ditulis di tiap target yang selesai. Aplikasinya memakai: daftar
  tervirtualisasi dengan `key`, form dengan `TextInput`, tombol dengan
  varian `hover` dan `pressed` dan transisi warna, tema terang dan gelap
  yang bisa diganti saat jalan, kerja latar belakang lewat `Cmd`, dan
  satu layar yang sama dirender di web, desktop dan (kalau selesai)
  mobile. Contohnya membawa test yang ditulis dengan `App.test` (T305a)
  dan lolos lewat `hex test`. Suite dan penjaganya lolos, dan
  `docs/roadmap.md` serta bagian milestone di `CLAUDE.md` diperbarui.

## Urutan dan ketergantungan

- **Sudah dijawab di M6:** D172 butir 5 diputuskan (b) pada 2026-12-01,
  dan T232 selesai dengan bentuknya sendiri (`Htmx.Component`). Bentuk
  `App` di sini tidak harus mengikutinya.
- **Mulai setelah M7.** M8 tidak butuh lapisan refleksi, tetapi dikerjakan
  satu per satu setelah M7 supaya tidak ada dua milestone yang menyentuh
  compiler bersamaan.
- **F0 dulu,** dan D172 butir 1–6 harus dijawab sebelum T301.
- **F1 sesudah T301–T302.** T305 sesudah T303, dan T305a sesudah T304. F1
  hanya menyentuh `lib/`.
- **F2 sesudah T303.** T307 sesudah T306. T308 sesudah T307.
- **F3:** T309 hanya butuh F1. T311 di jalan wasm menyentuh codegen dan
  LLVM secara luas, jadi tidak sejajar dengan tugas lain yang menyentuh
  `hex-codegen`.
- **F4 sesudah F2.** T312 boleh kapan saja sesudah T303 (memakai pohon
  sederhana). T313–T316 satu per satu (semuanya menyentuh `hex-ui`).
- **F5 sesudah F4,** dan T318 menentukan apakah T319–T320 dikerjakan.
- **Risiko terbesar:** T315 (teks dan IME), T311 (backend wasm), dan F5
  (mobile tanpa FFI ke C). Yang pertama dikerjakan lebih awal di fasenya.

## Belum di M8

- **Windows:** ditunda (D113), termasuk jendelanya.
- **CSS penuh:** grid, selector dan cascade. Ditinjau lagi hanya dengan
  keputusan tertulis.
- **Animasi selain transisi** (D172): masuk dan keluar, animasi layout,
  keyframe umum, pegas, dan yang digerakkan gestur.
- **WebView:** bukan renderer (ditolak di D172), dan bukan elemen di
  dalam pohon.
- **`Ui` yang digerakkan server di desktop dan mobile** (D328, terbuka):
  protokol, klien tipis dan komponen server dengan pohon `Ui`. M8 hanya
  menjaga pintunya.
- **Navigasi platform:** tumpukan layar, gestur kembali, tab bawaan.
- **Grafis 3D dan video.**
- **Hot reload dengan state tetap:** `hex dev` memuat ulang dari awal.
- **Lokalisasi dan teks dua arah penuh,** di luar yang diberikan mesin
  teks atau platform terpilih.
