# Rencana game engine: paket `game`, dan yang dibutuhkannya dari Hex

**Status: disetujui Damaera 2026-12-29.**
Ditulis ulang hari itu dari catatan 2026-12-25. Jawabannya
ada di "Keputusan" (D418).

Engine adalah **paket sendiri di repo sendiri** (D389), seperti `turso`,
`htmx` dan `ui`. Tidak ada kode engine di repo Hex. Yang dikerjakan di sini
hanya celah yang tidak bisa ditutup dari paket. Sesudah repo paketnya ada,
bagian "Paket" di bawah pindah ke sana.

Game pertamanya sudah ditentukan (Damaera, 2026-12-25). Spec dan catatan
engine-nya ada di repo game itu sendiri.

## Keadaan sekarang (diperiksa 2026-12-29)

| Yang dibutuhkan | Di mana sekarang |
| --- | --- |
| Program Windows, dengan crate native, jendela dan Direct3D | ada di `main` (D398, D403, D407) |
| Program browser, dan JavaScript milik paket | ada di branch `wasm`, digabung sesudah v0.1.0 (D393) |
| `bool` di jembatan Rust | ada di branch `wasm`, belum di `main` |
| `Task` dan `Channel` di browser | belum ada; diputuskan di atas JSPI (lihat "Web") |
| Panggilan yang tetap di main thread | ada di worktree `game-native`, belum di-commit (GE2) |
| Program iOS dan Android | belum ada di branch mana pun |
| Library sistem dari crate ikut di-link | ada di worktree `game-native`, belum di-commit (GE1) |

Prototipe `Ui` di desktop menemukan dua celah terakhir yang sama (D174 di
branch `wasm`), jadi keduanya bukan hanya untuk game.

### Yang diuji untuk rencana ini

Semuanya di folder sementara, di luar repo.

- **Kode lama untuk main thread** (worktree `game-engine`): keenam test-nya
  lolos di basis lamanya, macOS arm64. Yang diuji hanya scheduler-nya.
  Penerusan library sistem dan percobaan jendela belum diulang.
- **SDL3 statis di macOS:** `sdl3-sys` 0.6.8 (SDL 3.4.14) dibangun dari
  sumber dalam 1 menit 12 detik di mesin yang sibuk. Program uji 2,8 MB
  menyalakan video, suara dan gamepad, tanpa library dari Homebrew. SDL
  meminta 15 framework, jadi penerusan library sistem memang wajib.
- **SDL3 untuk Windows dari macOS lewat `zig`:** terbangun statis dalam 1 menit
  44 detik, dan program ujinya menjadi `.exe` 2,9 MB dengan daftar library
  Windows yang sudah ada di Hex. `.exe`-nya belum dijalankan di Windows.
  CMake butuh setelan sendiri: compiler, `ar` dan `ranlib` dari `zig`, dan
  versi DLL dimatikan.
- **JSPI di Node 24 (V8):** satu jeda sekitar 0,06 µs, dibanding 0,003 µs
  untuk panggilan biasa. Biaya ini tidak terasa dalam frame 16,7 ms. Yang
  diukur hanya jedanya, di Node dan dengan modul Rust kecil, bukan browser
  dan bukan program Hex.
- **Beberapa task JSPI sekaligus:** 20 task yang berbagi satu stack di
  memori linear saling merusak isinya (hampir semua task kena). Dengan stack
  sendiri untuk tiap task, dan penunjuk stack dikembalikan saat task
  dilanjutkan, tidak ada yang rusak. Ini masalah yang sama dengan catatan
  Cloudflare di `docs/plan-wasm.md`.
- **Bentuk API di bawah** dikompilasi dan dijalankan dengan paket tiruan.
  `update` dan `view` tidak butuh anotasi.

## Library di bawah engine: SDL3

| | SDL3 | `winit` + `wgpu` + suara + gamepad | Macroquad |
| --- | --- | --- | --- |
| Isi | jendela, input, gamepad, gambar 2D, suara, PNG | empat library atau lebih; shader dan batching ditulis sendiri | lengkap |
| Loop | dipanggil program | milik `winit`, bisa di-poll | milik library |
| Windows, macOS, Linux | ya | ya | ya |
| iOS, Android | ya | ya | ya |
| Web dengan target Hex | tidak: SDL butuh Emscripten | perlu diuji | perlu diuji |
| Yang dibutuhkan untuk membangun | Rust, CMake, compiler C | Rust | Rust |

**Dipilih: SDL3, di-link statis,** lewat crate `sdl3-sys` (lisensi Zlib).
Alasannya: satu dependency memuat semua yang dibutuhkan game pertama di desktop,
loop-nya cocok dengan Hex, dan gambarnya lewat Metal di macOS dan Direct3D
di Windows. Untuk 2D, GPU API sendiri belum perlu.

Yang dipakai dari SDL: jendela, keyboard, mouse, sentuhan, gamepad, gambar
2D, membaca PNG, keluaran suara, dan tanda aplikasi masuk atau keluar dari
latar belakang. Yang ditulis sendiri di engine: langkah tetap, atlas,
kamera, teks bitmap, pencampuran suara dan posisi musik, simpanan, dan test.

Framework Haxe memakai cara yang mirip (sumbernya dibaca 2026-12-29):
HashLink, tempat Heaps berjalan, memakai SDL 3.4.10 untuk jendela dan input,
OpenAL untuk suara, dan OpenGL atau DirectX untuk gambar. Lime, dasar OpenFL
dan HaxeFlixel, memakai SDL 2.32.10 dan OpenAL. Di web keduanya tidak memakai
SDL. Bedanya, Heaps menggambar sendiri dengan shader; `Game` memakai
penggambar 2D milik SDL karena game pertama hanya butuh sprite.

**Performa,** diukur 2026-12-29 di M3 Pro yang sedang sibuk, program Rust,
sprite 16×16 dari satu tekstur, digambar ke tekstur 1280×720 sampai GPU
selesai (p50 / p99): 2.000 sprite 0,46 / 1,14 ms, 10.000 sprite
1,04 / 1,97 ms, 50.000 sprite 4,23 / 7,73 ms dengan penggambar Metal. Dengan
penggambar GPU: 0,62 / 1,50, 1,63 / 2,40 dan 7,02 / 8,96 ms. Belum termasuk
kode Hex, jendela, Windows atau HP.

**Shader:** penggambar 2D menerima fragment shader sendiri sejak SDL 3.4
(`SDL_CreateGPURenderState`), hanya dengan penggambar GPU. Shader-nya harus
disiapkan per platform (Metal, Direct3D 12, Vulkan), dan web butuh versi
sendiri. Tidak masuk versi pertama. Belum dicoba.

**Suara:** buffer bawaan di mesin itu 1.024 frame pada 48 kHz, sekitar 21 ms.
Untuk panen berirama perlu diperkecil, dan diukur di GE4.

Harga pilihan ini:

- pembuat game butuh Rust dan CMake sampai paketnya punya library jadi
  (D89). Library jadi dibuat sebelum paket dipakai orang lain;
- web memakai penampil sendiri, ditulis dalam JavaScript di paket;
- SDL ikut target macOS di mesin pembuatnya (di uji ini 26.5). Supaya
  program jalan di macOS lama, `MACOSX_DEPLOYMENT_TARGET` harus diatur.

## Bentuk API

Pemain engine menulis tiga hal: keadaan awal, `update`, dan `view`.

```rescript
type model = {x: float, y: float}

let farmer = Game.tile("warga.png", 0, 2)

let update = (game, m) => {
  if game->Game.isDown(Space) {
    game->Game.play("cangkul.wav")
  }
  let step = if game->Game.isDown(Right) { 1.5 } else { 0.0 }
  {...m, x: m.x + step}
}

let view = m => [farmer->Game.sprite(~x=m.x, ~y=m.y)]

pub let main = (_: array<string>) =>
  Game.run({init: {x: 0.0, y: 80.0}, update, view}, ~title="Ladang")
```

- **Langkah tetap.** `update` jalan 60 kali per detik, `view` sekali per
  gambar. Kecepatan game tidak bergantung pada layar, dan test memberi hasil
  yang sama setiap kali.
- **`game`** membawa input dan mencatat yang diminta, seperti suara. Bentuk
  ini sama dengan `app` di paket `Ui`.
- **`view` mengembalikan nilai.** Engine menulis semua sprite ke satu
  `Bytes` dan menyeberang ke Rust sekali per frame, karena `Vec` disalin
  setiap menyeberang.
- **Test tanpa jendela:** `GameTest` menekan tombol, memajukan sekian
  langkah, lalu memeriksa keadaan dan sprite.
- **Isi versi pertama,** hanya yang dipakai game pertama: sprite dari atlas,
  kamera, urutan gambar, teks bitmap, keyboard, gamepad, suara, dan
  simpanan. Animasi dan peta dibuat di Hex di atas sprite.
- **Suara dan irama.** Panen berirama butuh waktu suara yang tepat, jadi
  engine memberi posisi musik, bukan hanya `play`. Selisih suara dan input
  diukur di langkah pertama.
- `type model` harus ditulis di atas `update`. Kalau di bawah, compiler
  bisa mengira modelnya tipe milik engine yang juga punya `x` dan `y`.

### Siapa yang memegang loop

| | Program menulis loop sendiri | `init`, `update`, `view` |
| --- | --- | --- |
| Desktop | bisa | bisa |
| Web dengan JSPI | bisa | bisa |
| Test, langkah tetap | dikerjakan tiap game | dikerjakan engine |
| Muat ulang aset, jeda | dikerjakan tiap game | dikerjakan engine |

**Usulan: `init`, `update`, `view`,** dengan loop di dalam paket. Kodenya
Hex biasa yang menunggu frame berikutnya, dan dengan JSPI bentuknya sama di
desktop dan web. Biaya jeda bukan alasan memilih: sekali per frame, sekitar
0,06 µs. Kalau JSPI batal, game tidak berubah; hanya isi `Game.run` untuk
web yang diganti dengan closure.

## Yang dikerjakan di repo Hex

Dari `main`, di branch `game-native`.

1. **Library sistem ikut di-link.** Diambil otomatis dari `cargo`
   (`native-static-libs` dan lokasi pencariannya), tanpa kunci baru di
   `hex.toml`: crate sudah menyebutnya sendiri. Daftarnya juga masuk
   ke paket dengan library jadi, dan ke catatan "tidak ada yang berubah"
   milik `hex build` (D395).
2. **`#[export(main_thread)]`.** Fungsi itu selalu dipanggil di main thread,
   dan task-nya menunggu. Program yang tidak memakainya berjalan seperti
   sekarang, jadi server tidak berubah. Scheduler ikut berubah, jadi
   hitungan benchmark di CI harus tetap sama.
3. **CMake untuk target Windows.** `hex build` sudah memberi crate compiler
   C dan `ar` dari `zig`, tetapi crate yang memakai CMake, seperti SDL3,
   juga butuh berkas toolchain. Yang dipakai di uji di atas menjadi
   dasarnya. Ini baru perlu di langkah Windows.
4. **Spec** untuk butir 1 dan 2, di reference bagian "Native code from Rust".

**`bool` tidak dikerjakan di sini.** Branch `wasm` sudah punya, dan menulisnya
dua kali hanya membuat konflik. Sampai digabung, engine memakai `u8` di
jembatannya; pemakai engine tidak melihatnya. `char`, `usize` dan `isize`
tetap ditolak: engine tidak membutuhkannya.

### Selesai kalau

- Jendela SDL3 yang terlihat menggambar 300 frame berisi 2.000 sprite, dan
  berhasil 100 dari 100 kali dengan jumlah worker bawaan. Percobaan
  2026-12-25 hanya berhasil 1 dari 8.
- Setiap frame tercatat berjalan di main thread, sementara task lain sibuk.
- Build-nya tidak memakai pembungkus linker.
- Ada test untuk macOS dan Linux, dan `.exe` dengan SDL3 jalan di CI
  Windows.
- CI hijau, dan hitungan benchmark tanpa regresi.

Satu hal dari percobaan lama belum diketahui sebabnya: dengan satu worker,
2 dari 3 jalan tidak selesai. Itu diulang dengan jendela yang terlihat.

### Nasib pekerjaan lama

Dipakai, tetapi tidak digabung mentah: basisnya tertinggal 116 commit.

| Bagian | Nasib |
| --- | --- |
| Panggilan di main thread, dengan test-nya | dipakai; masuk tanpa konflik di scheduler |
| Library sistem ke linker | dipakai; konflik kecil dengan target Windows di `link.rs` dan `build.rs` |
| `bool` di jembatan | dibuang; versi branch `wasm` yang dipakai |

Worktree `game-engine` tidak disentuh. Sesudah isinya masuk ke
`game-native` dan lolos test, Damaera ditanya apakah boleh dihapus. Kalau
nanti branch `wasm` digabung, `sched.rs`, `native.rs` dan `link.rs` akan
bentrok, karena keduanya mengubah file yang sama.

## iOS dan Android

Damaera, 2026-12-29: sesudah Windows, sebelum web. SDL3 mendukung keduanya,
tetapi Hex belum punya targetnya. Belum ada yang diuji, jadi langkah
mobile dimulai dengan prototipe dan rencana sendiri. Yang sudah terlihat:

- **Target baru di Hex:** `aarch64-apple-ios` (juga simulatornya) dan
  `aarch64-linux-android`: pembuat kode, runtime, dan crate native.
- **Bentuk hasilnya bukan program biasa.** iOS butuh aplikasi yang dibungkus
  dan ditandatangani. Android memuat program sebagai library dari
  activity milik SDL, lalu dibungkus menjadi APK atau AAB.
- **`main` dipanggil SDL,** bukan sebaliknya. Panggilan di main thread harus
  tetap benar di sana.
- **Isi engine:** sentuhan, layar dengan ukuran berbeda, dan jeda saat
  aplikasi masuk ke latar belakang. Bentuk `init`, `update`, `view` tidak
  berubah.
- **Alat:** Xcode dengan SDK iOS sudah ada di mesin Damaera. Android SDK ada,
  NDK belum. Memasang di iPhone butuh akun penandatangan.
- Target ini juga dibutuhkan paket `Ui`, jadi dikerjakan sekali di repo Hex.

## Web

Damaera, 2026-12-29 (disampaikan lewat sesi lain): `Task` dan `Channel` di
web dibuat di atas JSPI, dan browser tanpa JSPI tidak perlu didukung. Itu
berarti Chrome 137, Firefox 153 dan Safari 27 ke atas. Keputusan ini mengubah
D390 dan bagian browser di spec.

- **Tetap satu thread.** `Task` bergantian, tidak bersamaan. Hitungan berat
  tetap menahan gambar.
- **Yang belum ada:** penjadwal task, stack per task dengan pengaman supaya
  rekursi dalam tidak merusak memori task lain, dan JavaScript paket yang
  boleh ditunggu dari Hex.
- **Usulan: JSPI hanya diminta program yang memakainya.** Compiler sudah
  tahu fungsi mana yang dicapai dari `main`. Dengan begitu program paket
  `Ui`, yang memakai closure, tetap jalan di Safari 18.2.
- **Di mana dan kapan:** branch baru dari `wasm`, dengan worktree sendiri,
  sesudah game jalan di iOS dan Android (Damaera, 2026-12-29). Worktree `wasm` tidak disentuh.
- **Mulai dari prototipe,** di luar repo: satu program Hex dengan beberapa
  task yang menunggu bersamaan, rekursi dalam, dan panic, di Chrome, Firefox
  dan Safari 27. Rencana web ditinjau lagi dari hasilnya.
- Loop game sendiri hanya butuh satu tempat menunggu, jadi web untuk engine
  tidak harus menunggu `Task` dan `Channel` selesai.

## Paket

- **Nama:** `game`, dipakai sebagai `Game`. Repo `~/Code/hex-game`, nanti
  `hex-dot-sh/game` kalau Damaera mau menerbitkannya.
- **Bukan di dalam repo game itu,** seperti usulan lama di sana. Game itu
  memakainya dengan `path` selama dikerjakan.
- **Pipeline aset, data game dan dialog** tetap di game pertama sampai ada game
  kedua yang membutuhkannya.

## Urutan kerja

Setiap langkah berakhir dengan sesuatu yang bisa dijalankan.

| | Langkah | Di mana | Hasilnya |
| --- | --- | --- | --- |
| GE1 | Library sistem ikut di-link | repo Hex | crate dengan SDL3 tersambung tanpa akal-akalan |
| GE2 | Panggilan di main thread | repo Hex | percobaan lama berhasil 100 dari 100 |
| GE3 | Jendela, sprite, input, langkah tetap, `GameTest` | paket, macOS | kotak yang bisa digerakkan |
| GE4 | Suara dengan posisi musik, gamepad, teks | paket, macOS | selisih suara dan input diukur |
| GE5 | Panen berirama, gambar kotak-kotak | repo game | langkah pertama spec game bisa dimainkan |
| GE6 | Windows, dengan toolchain CMake dari `hex build` | repo Hex, paket dan CI | `.exe` game pertama jalan di Windows |
| GE7 | Benchmark frame: p50, p99, frame terlambat | paket | angka untuk ribuan sprite |
| GE8 | iOS: prototipe dan rencana, lalu target | repo Hex, paket | game pertama di simulator, lalu iPhone |
| GE9 | Android | repo Hex, paket | game pertama di emulator, lalu ponsel |
| GE10 | JSPI: prototipe, lalu keputusan | di luar repo | ya atau tidak untuk penjadwal task |
| GE11 | Web | paket, dan branch dari `wasm` | game pertama di browser |

**GE1 dan GE2 dibuat 2026-12-29.** Program Hex dengan SDL 3.4.22 dibangun
dengan `hex build` biasa. Jendela kecil yang terlihat, 300 frame berisi 2.000
sprite, sementara empat task lain menghitung: 100 dari 100 kali berhasil
dengan worker bawaan dan 30 dari 30 dengan satu worker, semua panggilan di
main thread (macOS arm64). Kemacetan lama dengan satu worker tidak muncul
lagi; sebabnya tidak dicari. Program uji Windows yang ada tetap tersambung
dari macOS, tetapi `.exe`-nya tidak dijalankan. Belum dicek: test di Linux,
`.exe` dengan SDL3, dan hitungan benchmark; ketiganya lewat CI.

GE5 adalah titik berhenti: menurut spec game itu, kalau panen berirama tidak
seru, inti game dibahas ulang dulu sebelum engine ditambah. Muat ulang
gambar tanpa menutup game menyusul sesudah GE5.

**Target pertama macOS** (mesin kerja Damaera, umpan baliknya paling cepat),
**lalu Windows** (sudah didukung `main`), **lalu iOS, Android, dan terakhir
web.** Linux ikut dites
untuk GE1 dan GE2, tetapi rilis game di Linux belum dijanjikan: program yang
dibuat dari mesin lain memakai musl statis, dan SDL di sana perlu memuat
library desktop saat jalan.

## Keputusan

Dijawab Damaera 2026-12-29.

| | Pertanyaan | Jawaban |
| --- | --- | --- |
| 1 | Apakah SDL3 boleh menjadi dependency paket engine? | Ya, statis, lewat `sdl3-sys`, versi terbaru yang dikunci di paket |
| 2 | Bentuk API | `init`, `update`, `view`, loop di dalam paket |
| 3 | Urutan target | macOS, Windows, iOS, Android, web |
| 4 | Nama dan letak | paket `game` di `~/Code/hex-game`, repo lokal dulu |
| 5 | Kapan perubahan di Hex digabung ke `main` | sesudah v0.1.0, sesuai D389; selama itu engine memakai `hex` dari branch `game-native` |
| 6 | Kapan `Task` dan `Channel` di web dikerjakan | sesudah iOS dan Android, di branch baru dari `wasm` |

Pertanyaan terbuka dari catatan lama:

- **Sebelum M8, bagiannya, atau tidak dulu?** Tidak berlaku lagi: M8 bukan
  milestone Hex (D389).
- **Main thread selalu untuk `main`, atau hanya kalau diminta?** Hanya kalau
  diminta, per fungsi, dengan `#[export(main_thread)]`.
- **Library sistem dari cargo, `hex.toml`, atau keduanya?** Dari cargo saja.

## Risiko

| Risiko | Penanganan |
| --- | --- |
| Target iOS dan Android lebih besar dari perkiraan | prototipe dan rencana sendiri di GE8 sebelum menulis target |
| Scheduler berubah untuk semua program | jalur lama tidak berubah tanpa panggilan main thread; hitungan benchmark dicek di CI |
| Jendela yang digeser atau diubah ukurannya menahan loop di macOS dan Windows | dicoba di GE3; langkah tetap mengejar paling banyak beberapa langkah, bukan semuanya |
| Penampil web berbeda dari SDL | keduanya membaca `Bytes` sprite yang sama; gambar hasilnya dibandingkan di test |
| Dua branch lama (`wasm` dan ini) mengubah file yang sama | perubahan di sini dijaga kecil, tanpa `bool` |
