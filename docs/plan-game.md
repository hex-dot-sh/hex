# Rencana game engine: paket `game`, dan yang dibutuhkannya dari Hex

**Status: disetujui Damaera 2026-12-29.**
Ditulis ulang hari itu dari catatan 2026-12-25. Jawabannya
ada di "Keputusan" (D490).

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
| `Task` dan `Channel` di browser | belum ada; diputuskan di atas JSPI, untuk `Online` (lihat "Web") |
| Panggilan yang tetap di main thread | ada di branch `game-native` (GE2) |
| Program iOS dan Android | ada di branch `game-native` (GE8, GE9) |
| Library sistem dari crate ikut di-link | ada di branch `game-native` (GE1) |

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
Paket `game` meminta 512 frame, sekitar 11 ms; angka ukurnya di bagian GE4.

Harga pilihan ini:

- pembuat game butuh Rust dan CMake sampai paketnya punya library jadi
  (D89). Library jadi dibuat sebelum paket dipakai orang lain;
- web memakai penampil sendiri, ditulis dalam JavaScript di paket;
- SDL ikut target macOS di mesin pembuatnya (di uji ini 26.5). Supaya
  program jalan di macOS lama, `MACOSX_DEPLOYMENT_TARGET` harus diatur.

## Bentuk API: mirip `Ui`, untuk 2D, 3D dan console

Diputuskan Damaera, 2026-12-29: engine harus bisa 2D dan 3D seperti Heaps,
dan game untuk console, dengan bentuk seperti paket `Ui`: `update` dengan
pesan, dan `view` yang mengembalikan pohon. Ini jawaban ketiga di hari yang
sama. Yang pertama `init`, `update`, `view`; yang kedua gaya Godot, dengan
`Node.behavior` dan `Signal`, yang ternyata tidak terasa familiar.

```rescript
// src/level.hex; coin, model dan init tidak ditulis di sini
type msg = Step(float) | Take(int) | Hurt

let update = (game, m: model, msg) =>
  switch msg {
  | Step(delta) => {...m, hero: game->Hero.step(m.hero, delta)}
  | Take(id) => {...m, coins: m.coins->Array.filter(c => c.id != id), score: m.score + 1}
  | Hurt => {...m, hero: {...m.hero, lives: m.hero.lives - 1}}
  }

let coin = c =>
  Game.area(Box(8.0, 8.0), ~color=Rgb(255, 221, 87), ~at=c.at, ~by="hero", ~onTouch=Take(c.id))
  ->Game.key(c.id)

let view = m =>
  Game.group([
    Game.wall(Box(400.0, 16.0), ~color=Rgb(70, 78, 96), ~y=-16.0),
    Hero.view(m.hero),
    Game.group(m.coins->Array.map(coin)),
    Game.area(Box(8.0, 4.0), ~color=Rgb(230, 80, 80), ~x=100.0, ~by="hero", ~onTouch=Hurt),
    Game.layer([Game.label(`Koin: ${m.score}`, ~align=Left, ~x=-150.0, ~y=80.0)]),
  ])
```

```rescript
// src/hero.hex; tipe t dan size tidak ditulis di sini
pub let step = (game, me: t, delta) => {
  let fall = if me.isOnFloor && game->Game.isDown(Space) { 160.0 } else { me.fall - 400.0 * delta }
  let x = if game->Game.isDown(ArrowRight) { 60.0 * delta } else { 0.0 }
  let hit = game->Game.slide(me.at, size, ~x, ~y=fall * delta)
  {...me, at: hit.at, isOnFloor: hit.isOnFloor, fall: if hit.isOnFloor || hit.isOnCeiling { 0.0 } else { fall }}
}

pub let view = (me: t) =>
  Game.body(size, ~nodes=[Game.sprite("hero.png")], ~at=me.at, ~id="hero")
```

- **Sentuhan menjadi pesan:** `~onTouch=Take(c.id)`, seperti `~onPress` di
  `Ui`. Tidak ada `Signal`.
- **`view` bukan fungsi gambar.** Ia mengembalikan pohon; engine yang
  menggambar.
- **Seluruh game satu nilai.** Dites: simpan dan muat lewat JSON, lalu maju
  lagi, memberi hasil yang sama. Main bersama lewat jaringan butuh ini.
- **Langkah tetap:** `Step(delta)` datang 60 kali per detik di layar apa pun.
  Gambar di antara dua langkah ada di antara kedua tempatnya.
- **Tempat dan rupa:** `~at` menerima tempat dari model, `~x` dan `~y`
  dihitung dari sana. Bentuk dengan `~color` langsung terlihat; `~nodes`
  untuk gambar di dalamnya.
- **`y` ke atas,** di 2D dan 3D, dengan (0, 0) di tengah layar.
- **`Game.wall`** menahan, **`Game.body`** bergerak dengan `Game.slide`, dan
  **`Game.area`** hanya merasakan. Bentuknya kotak, lingkaran dan `polygon`.
  Benda yang jatuh, menggelinding dan saling dorong adalah **`Game.rigid`**
  (lihat "Fisika, cahaya, pemain, getar dan pemuatan").
- **Tombol** dibaca dari `game`: `game->Game.isDown(ArrowRight)`, dengan nama
  `KeyboardEvent.code` di browser. Tombol gamepad dibaca dengan cara yang
  sama (`PadSouth`), dan `Game.direction` menyatukan panah, WASD, d-pad dan
  stik kiri. Beberapa pemain dengan gamepad masing-masing: `Game.player(2)`.
  Pemetaan tombol ke aksi belum dirancang.
- **Kekurangannya:** `update` tumbuh bersama game dan harus dipecah per file,
  seperti `Hero.step`; benda dalam daftar perlu `key`; dan `~by="hero"`
  adalah teks, jadi salah ketik tidak ditolak compiler.

Waktu satu langkah paketnya tanpa gambar, `--release`, M3 Pro yang sibuk:
1.000 benda bergerak 0,15 sampai 0,18 ms, 10.000 benda 1,7 sampai 2,0 ms.
Satu langkah punya 16,7 ms.

### Isi engine (diajukan)

Bagian 2D sudah ada semua di paket (2026-12-30): `sprite`, `animation`,
`tiles`, `map`, `rect`, `circle`, `polygon`, `line`, `particles`, `label`,
`button`, `menu`, `input`, `layer`, `camera`, `bounds`, `background`, `body`,
`wall`, `area`, `group`, `music`, `sound`, `listener`, `every` dan `after`;
sejak 2026-12-31 juga `rigid`, `gravity`, `rope`, `hinge`, `spring`, `light`,
`darkness`, `glow` dan `preload`.
Kolom 3D masih usulan nama.

| | 2D, versi pertama | 3D, sesudahnya |
| --- | --- | --- |
| Tampilan | `sprite`, `animation`, `tiles`, `label`, `rect`, `circle`, `line`, `particles` | `model`, `mesh`, `sprite3d`, `particles3d` |
| Kamera | `camera`: ikut node, zoom, batas, guncang | `camera3d`: sudut pandang, arah |
| Cahaya | `darkness`, `light`, `glow` | `sun`, `lamp`, `spot`, `sky` |
| Tabrakan | `body`, `wall`, `area` | bentuk 3D untuk ketiganya |
| Fisika | `rigid`, `gravity`, `rope`, `hinge`, `spring` | sama, dengan `rapier3d` |
| Layar | `layer`: tetap di layar, untuk skor dan menu | sama |
| Suara | `sound`, `music`, `listener` | arah hadap telinga |

Bukan bagian dari `view`: angka acak (`random`, `randomInt`, `pick`,
`shuffle`), `save` dan `load`, `quit`, `setFullScreen`, `readMap`, `Online`,
dan `Play` untuk test (dulu `GameTest`). `Tween` menjadi `glide` dan `Timer`
menjadi `every` dan `after`, keduanya di dalam `view`. Shader buatan pemakai,
tulang yang dicampur dan editor tidak masuk rencana awal.

### Jaringan (diajukan)

Damaera, 2026-12-29: game sekarang kadang memakai jaringan. Modulnya
`Online`, bukan `Net`, karena `Net` sudah ada di Hex.

- **Layanan** (papan skor, simpanan awan, masuk akun) cukup dengan `Http.fetch`
  yang sudah ada, di task lain supaya gambar tidak tertahan.
- **Main bersama:** server yang menentukan. Pemain mengirim tombolnya, bukan
  posisinya; game bergerak dulu tanpa menunggu, lalu dicocokkan dengan jawaban
  server. Server menjalankan script yang sama tanpa jendela.
- **Pengangkut:** UDP (`Dgram`) di desktop dan mobile. Browser tidak punya
  UDP, jadi web memakai WebSocket. Server WebSocket sudah ada di Hex; klien
  WebSocket untuk desktop belum.
- **Console:** jaringan harus lewat layanan pemilik console.

Dicoba 2026-12-29 di satu mesin: server UDP dan empat pemain dalam satu
program Hex, dengan tipe pesan dan aturan gerak yang sama di kedua sisi.
24.000 pesan bolak-balik selesai dalam 0,5 sampai 0,7 detik (M3 Pro, JSON,
`--release`), dan tebakan pemain tidak pernah berbeda dari server. Paket
hilang dan jeda internet belum dicoba.

Dijaga sejak versi pertama supaya tidak perlu ditulis ulang: langkah tetap,
`Input` per pemain, `Random` dengan benih, dan game bisa jalan tanpa jendela.
`Online` sendiri dibuat sesudah game 2D pertama bisa dimainkan.

### Lima gaya yang dibandingkan

Damaera meminta beberapa pilihan (2026-12-29). Game mini yang sama (jalan,
lompat, ambil koin) ditulis dalam lima gaya, 2D dan 3D, dan semuanya jalan
di Hex dengan paket tiruan. Waktunya untuk memindahkan 10.000 benda satu
langkah, dengan `--release` dan runtime rilis, di M3 Pro yang sibuk.

| Gaya | Seperti | Waktu | Di Hex |
| --- | --- | --- | --- |
| Fungsi gambar | LÖVE, raylib, PICO-8 | 0,07 ms | pas; `for` biasa untuk menggambar |
| Gambar sebagai nilai | Elm, React | 0,07 ms | pas; menggabung array terasa kaku |
| Pohon objek | Godot, Heaps | 2,2 ms | keadaan harus lewat `Shared` |
| Objek dengan `update` sendiri | Unity | 0,8 ms | bisa lewat closure; antarobjek sulit |
| Komponen | Bevy ECS | 0,2 ms | record dengan field opsional; tanpa query |

Dua gaya pertama memakai `update` yang sama; waktunya hanya untuk `update`.

Yang dipilih "gambar sebagai nilai". Pohon objek dengan node yang disimpan di
engine juga dicoba: 0,5 ms untuk 10.000 benda.

### Yang berubah di lapisan gambar

- **SDL3 tetap,** tetapi gambarnya lewat `SDL_GPU` untuk 2D dan 3D, bukan
  penggambar 2D bawaan SDL. Batching sprite, shader dan kamera ditulis di
  engine.
- **Shader** milik engine disiapkan saat paket dibuat, dalam format tiap
  platform. Shader buatan pemakai menyusul.
- **Web:** `SDL_GPU` tidak ada di browser, jadi penampil web ditulis sendiri,
  juga untuk 3D.

### Console

- SDL 3 jalan di Switch, PS4, PS5 dan Xbox. Untuk Nintendo dan Sony port-nya
  terpisah dan hanya untuk developer yang terikat NDA; untuk Xbox kodenya
  terbuka, tetapi SDK-nya hanya untuk developer berlisensi.
- Penghalang terbesarnya runtime Hex, yang memakai library standar Rust. Rust
  1.101 hanya punya target Switch tanpa library standar, dan tidak punya
  target PS5 atau Xbox. Belum ada yang diuji.
- Kode khusus console tidak boleh masuk repo publik.
- Yang dijaga dari sekarang: semua bisa dimainkan dengan gamepad, simpanan
  lewat engine, jeda saat aplikasi ditinggal, dan tidak ada shader yang
  dikompilasi saat game jalan.

## Yang dikerjakan di repo Hex

Dari `main`, di branch `game-native`.

1. **Library sistem ikut di-link.** Diambil otomatis dari `cargo`
   (`native-static-libs` dan lokasi pencariannya), tanpa kunci baru di
   `hex.toml`: crate sudah menyebutnya sendiri. Daftarnya juga masuk
   ke paket dengan library jadi, dan ke catatan "tidak ada yang berubah"
   milik `hex build` (D395).
2. **`#[export(main)]`.** Fungsi itu selalu dipanggil di main thread,
   dan task-nya menunggu. Program yang tidak memakainya berjalan seperti
   sekarang, jadi server tidak berubah. Scheduler ikut berubah, jadi
   hitungan benchmark di CI harus tetap sama.
3. **CMake untuk target Windows.** `hex build` sudah memberi crate compiler
   C dan `ar` dari `zig`, tetapi crate yang memakai CMake, seperti SDL3,
   juga butuh berkas toolchain. Sudah dibuat (2026-12-30), juga untuk C++
   dan untuk Linux.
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

Damaera, 2026-12-29: sesudah Windows, sebelum web. Target ini juga
dibutuhkan paket `Ui`, jadi dikerjakan sekali di repo Hex.

### Prototipe iOS (2026-12-30)

Kode sekali pakai, di branch lokal `ios-prototype` di repo Hex dan di paket.
Tidak digabung. Mesin: Xcode 26.5, simulator iOS 26.5.

| Pertanyaan | Hasil |
| --- | --- |
| Runtime Hex untuk iOS | terbangun utuh, juga SQLite dan TLS; hanya nama satu konstanta jaringan yang salah |
| Program uji Hex di dalam iOS | 11 program, biasa dan `--release`: 22 dari 22 sama dengan di Mac, juga panic, stack yang meluap, jaringan dan berkas |
| SDL dan engine | terbangun dari sumber tanpa setelan tambahan |
| Gambar | `tests/screens` di simulator sama persis dengan di Mac, 0 piksel beda |
| Game utuh untuk iPhone | `hills --release` ter-link untuk iPhone: 4,5 MB, minimal iOS 15 |
| Jendela, sentuhan, suara | belum terlihat di prototipe: simulator di Mac ini macet belasan detik sesudah menyala, juga untuk aplikasi Apple sendiri |
| iPhone asli | belum dicoba: belum ada sertifikat |

Yang dipelajari:

- **SDL menolak GPU simulator.** SDL minta GPU setingkat iPhone 6s, dan
  simulator mengaku lebih tua. SDL menulis simulator tidak didukung; usulan
  untuk mengizinkannya masih terbuka (SDL #16930). Engine bisa menjawab ya
  untuk simulator saja, tanpa menambal SDL; sudah dicoba dan gambarnya benar.
- **Aplikasi dimulai oleh UIKit,** jadi `main` program Hex harus dipanggil
  dari dalam SDL. Panggilan di main thread tetap jalan seperti sekarang.
- **Berkas dan simpanan** sudah benar: engine mencari berkas di sebelah
  program, dan SDL memberi folder simpanan milik aplikasi.

### Rencana iOS

Disetujui Damaera, 2026-12-30. Pilihan lain yang dipertimbangkan di D462.
Langkah 1 sampai 5 dibuat hari itu juga. `hills` dan `coins` sudah terlihat
sebagai aplikasi di simulator GitHub (`scripts/ios.sh --github` di paket),
karena simulator di Mac Damaera tidak pernah selesai menyala: menunya utuh,
tongkat dan tombolnya di tempatnya, dan `hills` lanjut sesudah orang pindah
ke aplikasi lain. Sentuhan jari dan suara baru diuji di test, belum di layar
sungguhan; itu bagian dari langkah 6.

1. **Target** `aarch64-ios` dan `aarch64-ios-simulator`, minimal iOS 15.
   Hanya bisa dibangun di Mac dengan Xcode.
2. **`hex build` menghasilkan aplikasi,** misalnya `Hills.app`, dari bagian
   baru di `hex.toml`:

   ```toml
   [app]
   id = "sh.hex.hills"
   name = "Hills"
   icon = "images/icon.png"
   orientation = "landscape"
   files = ["images", "sounds", "maps"]
   ```

3. **Crate boleh memulai aplikasi** dengan `#[start]` dari `hex-ffi`. Engine
   memakainya untuk SDL, `Ui` nanti untuk SwiftUI. Penulis game tidak
   melihatnya: kode game tidak berubah.
4. **Engine:** berhenti menggambar dan bersuara saat aplikasi di latar
   belakang, dan `Game.quit` tidak melakukan apa-apa di iOS, karena Apple
   tidak mau aplikasi menutup dirinya.
5. **Bermain dengan jari:** `Game.button` sudah menerima jari. Yang belum ada
   tongkat di layar. Usulan, yang mengisi `Game.direction` seperti tongkat
   gamepad:

   ```rescript
   Game.controls([
     Game.stick(~x=-120.0, ~y=-55.0),
     Game.button(Circle(14.0), ~onPress=Jump, ~x=125.0, ~y=-55.0),
   ])
   ```

   Saat dibuat, `Game.layer` di usulan menjadi `Game.controls`: layer yang
   hanya terlihat selama orang bermain dengan jari. Tanpa itu tongkatnya
   juga muncul di komputer.

| | Langkah | Di mana | Selesai kalau |
| --- | --- | --- | --- |
| iOS 1 | Target di compiler, runtime, dan CI | repo Hex | program uji Hex jalan di simulator di CI |
| iOS 2 | `#[start]`, dan engine mulai di iOS | repo Hex, paket | `hills` terlihat di simulator |
| iOS 3 | `[app]`: `hex build` membuat `.app` | repo Hex | `hills` terpasang tanpa menulis apa pun di Xcode |
| iOS 4 | Latar belakang, tepi layar, papan ketik | paket | pindah aplikasi lalu kembali, game dan musik lanjut |
| iOS 5 | Tongkat di layar | paket | `coins` dan `hills` bisa dimainkan dengan jari |
| iOS 6 | iPhone asli: tanda tangan, TestFlight | repo Hex | game terpasang di iPhone Damaera |

**CI:** repo Hex publik, jadi mesin macOS-nya gratis. Di `hex-dot-sh/game`
yang privat macOS $0,062 per menit, sekitar $0,30 per uji, jadi di sana hanya
kalau dipicu.

**Akun Apple:** langkah 1 sampai 5 tidak butuh. Untuk langkah 6 ada dua
jalan. Akun gratis: dipasang lewat kabel dari Mac dan habis dalam 7 hari.
Apple Developer Program, 99 dolar per tahun: lewat TestFlight, jadi bisa
dipasang dari iPhone tanpa Mac, dan ini juga syarat App Store. Damaera belum
punya akun (2026-12-31), jadi langkah 6 menunggu.

### Yang beda di HP (2026-12-31)

Tiga kekurangan yang terlihat di simulator, dibereskan sebelum Android karena
Android akan kena juga. Bentuknya disetujui Damaera, 2026-12-31.

- **Layar penuh.** Layar yang bentuknya lain dari `~width` dan `~height`
  melihat dunia lebih banyak, bukan pita hitam, juga di jendela komputer.
  `~hasBars=true` mengembalikan pita hitamnya, untuk game yang semua
  pemainnya harus melihat sama banyak.
- **`Game.layer(nodes, ~side=TopLeft)`** ikut ke sudut layar, tanpa tertutup
  kamera. Tempat isinya tetap dihitung seperti di layar seukuran view. Tiap
  isi `Game.controls` ikut ke tepi terdekat sendiri.
- **`Game.onComputer` dan `Game.onPhone`:** isinya hanya ada di salah satunya.
- **`Game.button(~holds=Space)`** menahan tombol itu untuk game selama jari di
  atasnya, jadi satu kode berlaku untuk keyboard dan jari.
- **Test:** `Play.start(game, ~isPhone=true, ~screen=(2556, 1179))`.

### Prototipe Android (2026-12-31)

Kode sekali pakai, di branch lokal `android-prototype` di repo Hex dan di
paket. Tidak digabung. Mesin: NDK 30, emulator Android 14 arm64 di Mac.

| Pertanyaan | Hasil |
| --- | --- |
| Runtime Hex untuk Android | terbangun utuh, juga SQLite dan TLS, untuk arm64 dan x86-64 |
| Program uji Hex di dalam Android | 13 program, biasa dan `--release`: 26 dari 26 sama dengan di Mac. Program CMake belum: tesnya sendiri menolak `zlib.h` milik NDK |
| SDL dan engine | terbangun dari sumber dengan CMake milik NDK |
| Gambar | `tests/screens` sama persis dengan di Mac, sampai ke byte. Tanpa GPU beda di bawah 0,01% piksel |
| `hills` sebagai aplikasi | jalan: menu, peta, sentuhan, papan ketik, pindah aplikasi lalu kembali. APK 5,4 MB |
| Kecepatan di emulator | 60 fps, 126 frame tanpa yang telat |
| Panic | aplikasi menutup, pesan dan barisnya ada di log, lalu bisa dibuka lagi |
| HP asli, suara, gamepad | belum dicoba |

Yang dipelajari:

- **Tidak perlu Gradle atau proyek Android Studio.** `aapt2`, `d8`,
  `zipalign` dan `apksigner` dari Android SDK, ditambah `javac`, cukup.
- **SDL di Android butuh 12 berkas Java,** yang versinya harus sama dengan
  SDL-nya, dan satu kelas kecil milik kita yang memulainya.
- **Memanggil Java dari stack milik task mematikan aplikasi.** Android
  memeriksa alamat stack. Simpanan game memanggilnya begitu, dan lolos hanya
  karena alamatnya kebetulan cocok. `#[export(blocking)]` dan
  `#[export(main)]` memakai stack asli thread: 120 panggilan dari 40
  task sekaligus aman.
- **mimalloc** harus memakai opsi `local_dynamic_tls`, kalau tidak Android
  menolak memuat programnya.
- **GPU:** empat fitur Vulkan yang tidak dipakai engine harus dimatikan saat
  meminta GPU, supaya HP lama tidak ditolak.
- **Keluaran program** (`Console.log`, pesan panic) hilang kalau tidak
  diteruskan ke log Android.
- **Papan ketik** menutupi kolom yang sedang diisi, dan sesudahnya ada strip
  hitam di bawah. Stripnya sudah terjawab, kolomnya belum.

### Rencana Android

Disetujui Damaera, 2026-12-31. Pilihan lain di D491. Langkah 1 sampai 4
dibuat hari itu juga. `scripts/android.sh` di paket memeriksanya di emulator
dalam semenit lebih sedikit: gambar uji sama persis dengan di Mac, simpanan
terbaca lagi, nama diketik di `hills` lewat papan ketik, Back menjeda dan
keluar, dan `coins` dimainkan dengan dua jari sekaligus. `coins` berjalan 60
fps, dan aplikasinya 5,1 sampai 5,5 MB. HP asli belum: langkah 5 menunggu HP
Android. Emulator di GitHub untuk paket privat juga belum dibuat; skripnya
cukup di Mac.

1. **Target** `aarch64-android` untuk HP dan `x86_64-android` untuk emulator
   di mesin Intel, minimal Android 10. Bisa dibangun dari macOS dan Linux.
2. **`hex build --target aarch64-android` menghasilkan `Hills.apk`,** dari
   `[app]` yang sama dengan iOS. `hex.toml` game tidak berubah. Yang harus
   terpasang: Android SDK, NDK dan Java.
3. **Berkas Java datang dari crate yang punya `#[start]`,** di foldernya,
   `android/`. Penulis game tidak melihatnya.
4. **Tombol Back sama dengan Escape.** Kalau game sedang tidak bertanya soal
   Escape, aplikasinya pindah ke latar belakang. Jadi di `hills` Back saat
   main menjeda, dan Back di layar judul keluar.
5. **Papan ketik:** gambarnya naik supaya kolom yang diisi tetap terlihat.

| | Langkah | Di mana | Selesai kalau |
| --- | --- | --- | --- |
| Android 1 | Target, runtime, dan pemeriksaan di GitHub | repo Hex | program uji Hex jalan di emulator di GitHub |
| Android 2 | `#[start]` dan `hex build` membuat `.apk` | repo Hex | program uji terbuka sebagai aplikasi |
| Android 3 | Engine: berkas dari dalam aplikasi, simpanan, GPU, log | paket | `hills` dan gambar uji benar di emulator |
| Android 4 | Back, papan ketik, layar penuh, latar belakang | paket | `hills` dan `coins` dimainkan di emulator |
| Android 5 | HP asli | HP | game terpasang di HP Android lewat kabel |
| Android 6 | Tanda tangan dan `.aab` untuk Google Play | repo Hex | berkasnya diterima Play Console |

**Pemeriksaan di GitHub** memakai Linux, bukan macOS: gratis di repo Hex, dan
$0,006 per menit di `hex-dot-sh/game`, sepersepuluh harga iOS. Emulator di
sana tanpa GPU, dan itu cukup (lihat tabel). Apakah emulatornya dipercepat
juga di repo privat belum pasti; dilihat di Android 1.

**Membagikan ke orang lain:** Google menjadwalkan sejak 30 September 2026 di
Indonesia, aplikasi dari pengembang yang tidak terdaftar hanya bisa dipasang
lewat kabel (`adb`) atau jalur lanjutan
([jadwal](https://developer.android.com/developer-verification/guides)).
Jadi Android 1 sampai 5 tidak butuh akun. Akun terbatas gratis, untuk sampai
20 HP; akun penuh $25. Google Play
juga meminta target Android 16
([syarat](https://support.google.com/googleplay/android-developer/answer/11926878)),
dan prototipenya sudah memakai itu.

## Web

**Disetujui Damaera, 2027-01-01,** dengan JSPI pindah ke `Online`. Web 1
selesai hari itu: branch `game-web` (D493).

Damaera, 2026-12-29 (disampaikan lewat sesi lain): `Task` dan `Channel` di
web dibuat di atas JSPI, dan browser tanpa JSPI tidak perlu didukung.

### Yang berubah sejak itu: loop game tidak butuh JSPI

Branch `wasm` sekarang bisa memanggil balik ke Hex dari JavaScript (closure
lewat `#[export]`, D390). Browser memanggil game di setiap frame, dan tidak ada
yang perlu menunggu. JSPI hanya dibutuhkan `Task` dan `Channel`, yang baru
dipakai `Online`, jadi JSPI pindah ke sana. Dengan begitu game jalan di
Chrome 112, Firefox 121 dan Safari 18.2 ke atas.

### Bentuknya

- **Kode game tidak berubah.** `Game.run` yang sama; di browser ia mendaftar ke
  frame browser lalu kembali.
- **Dunia engine tetap Rust yang sama** (tempat, sentuhan, fisika, teks, peta):
  18 dari 25 berkasnya tidak menyebut SDL. SDL sendiri tidak ikut, karena
  butuh Emscripten; yang diganti hanya jendela, gambar, suara dan input, dalam
  JavaScript milik paket.
- **Gambar lewat WebGL2,** dengan shader dari sumber HLSL yang sama. WebGPU
  belum ada di Firefox untuk Linux dan Android (status Mei 2026), dan 2D tidak
  membutuhkannya.
- **Suara lewat Web Audio,** satu simpul per suara, supaya tidak terputus saat
  game sibuk.
- **`hex build --release --target wasm32-browser` membuat folder `Hills.web`** dari
  `[app]` yang sama dengan iOS dan Android: `index.html`, ikon, program dan
  berkasnya, siap ditaruh di server mana pun.
- **Berkas di `files` diunduh sebelum game mulai,** dengan garis kemajuan,
  karena `readMap` dibaca saat program mulai.

### Yang dicek sebelum mengajukan (2026-12-31)

- Rapier dibangun untuk browser: 337 KB dengan brotli. 1.000 benda 1,3 ms per
  langkah di Node, 0,5 ms native, dan hasilnya sama.
- Menggabungkan branch `wasm` ke sini: 25 berkas bentrok, sekitar 100 tempat.
  Sebabnya terutama target iOS yang dibuat dua kali, dan panggilan di main
  thread dengan dua nama (`#[export(main)]` di sana, `#[export(main_thread)]`
  di sini).

### Langkah

| | Langkah | Di mana | Selesai kalau |
| --- | --- | --- | --- |
| Web 1 | Branch baru dari ini, digabung dengan `wasm`: satu target iOS, satu nama untuk main thread | repo Hex | test kedua branch hijau di CI (branch `game-web`, 2027-01-01) |
| Web 2 | Dunia dan gambar di browser | paket | tiga gambar uji sama di Chrome, Firefox dan WebKit (`scripts/browsers.sh`, 2027-01-01) |
| Web 3 | Tombol, mouse, jari, gamepad, papan ketik, suara, simpanan | paket | `hills` dan `cave` dimainkan oleh skrip di browser (2027-01-01) |
| Web 4 | `[app]` menjadi folder siap unggah | repo Hex, paket | folder `Hills.web` jalan dari server biasa (2027-01-01, D495) |
| Web 5 | Browser di HP | HP | Damaera memainkannya dari sebuah tautan |

### Batas browser

- Suara baru mulai sesudah sentuhan pertama.
- Di iPhone, Safari tidak memberi layar penuh untuk game kecuali dibuka dari
  ikon di layar utama.
- Simpanan ada di browser itu, dan bisa dihapus oleh browser atau pemakainya.
- Satu thread: `preload` memakai pembaca gambar milik browser.

## 3D (diajukan 2027-01-01)

Belum ada kode. Bentuknya sama dengan 2D: model, `update` dengan pesan, dan
`view` yang mengembalikan pohon. Contoh ini, tanpa tipe dan isi awalnya, sudah
diterima compiler Hex dengan paket tiruan; anotasi tipenya sesedikit contoh 2D.

```rescript
let step = (game, m: model, delta) => {
  let by = game->Game.look
  let look: Game.place = {
    x: m.look.x + by.x,
    y: Math.max(-80.0, Math.min(20.0, m.look.y + by.y)),
  }
  let way = game->Game.direction3d(~turn=look.x)
  let speed = 5.0 * delta
  let fall = if m.isOnFloor && game->Game.isPressed(Space) {
    7.0
  } else {
    m.fall - 20.0 * delta
  }
  let hit = game
  ->Game.slide(
    m.at,
    size,
    ~x=way.x * speed,
    ~y=fall * delta,
    ~z=(way.z ?? 0.0) * speed,
  )
  {
    ...m,
    at: hit.at,
    isOnFloor: hit.isOnFloor,
    fall: if hit.isOnFloor || hit.isOnCeiling { 0.0 } else { fall },
    facing: Game.angleOf(way) ?? m.facing,
    isRunning: Option.isSome(Game.angleOf(way)),
    look,
  }
}

let update = (game, m: model, msg) =>
  switch msg {
  | Step(delta) => game->step(m, delta)
  | Take(id) => {...m, gems: m.gems->Array.filter(gem => gem.id != id)}
  }

let hero = (m: model) =>
  Game.body(
    size,
    ~id="hero",
    ~at=m.at,
    ~nodes=[
      Game.model("fox.glb", ~play=if m.isRunning { "Run" } else { "Idle" })
      ->Game.turn(m.facing),
    ],
  )

let gem = gem =>
  Game.area(
    Ball(0.6),
    ~by="hero",
    ~onTouch=Take(gem.id),
    ~at=gem.at,
    ~nodes=[Game.model("gem.glb")],
  )
  ->Game.key(gem.id)

let view = (m: model) =>
  Game.group(
    [
      Game.background(Rgb(140, 190, 230)),
      Game.sun(~turn=30.0, ~tilt=50.0),
      Game.wall(Mesh("island.glb"), ~nodes=[Game.model("island.glb")]),
      Game.gravity(20.0),
      Game.rigid(Box3(1.0, 1.0, 1.0), ~color=Rgb(150, 100, 60), ~x=3.0, ~y=2.0),
      hero(m),
      Game.group(m.gems->Array.map(gem)),
      Game.camera3d(
        ~at=m.at,
        ~turn=m.look.x,
        ~tilt=m.look.y,
        ~distance=6.0,
        ~holdsMouse=true,
      ),
      Game.layer(
        [Game.label(`Permata tersisa: ${Array.length(m.gems)}`, ~y=80.0)],
      ),
    ],
  )
```

### Bentuknya

- **Tanpa mode 3D.** Dunia menjadi 3D kalau di `view` ada `Game.camera3d`.
  Satuannya meter, bukan piksel. `wall`, `body`, `area`, `rigid`, `light`,
  `sound`, `label` dan `layer` tetap bernama sama, dan `layer` tetap datar.
- **Satu kamera untuk tiga sudut pandang:** `~distance=6.0` di belakang tokoh,
  `0.0` dari matanya, dan jauh dengan `~tilt=-60.0` dari atas.
- **Bentuk baru** untuk dinding, tubuh dan benda jatuh: `Ball`, `Capsule` dan
  `Mesh(file)`, di samping `Box3` yang sudah ada. Dengan `~color` langsung
  terlihat, jadi game bisa dicoba sebelum ada modelnya. `Game.solid` untuk
  bentuk yang hanya dilihat.
- **Model** dari berkas glTF (`.glb`), yang bisa dibuat di Blender.
  `~play="Run"` memilih gerakannya, dan dari satu ke yang lain halus sendiri.
- **Arah:** `game->Game.look` adalah seberapa jauh orang menoleh, dengan mouse,
  stik kanan atau jari. `Game.direction3d(~turn)` adalah `Game.direction`
  dilihat dari kamera.
- **`turn`** memutar ke kiri dilihat dari atas; `~tilt` dan `~roll` untuk yang
  lain.
- **Cahaya:** `Game.sun` dengan bayangan; `Game.light` dan `Game.darkness`
  seperti di 2D. `Game.fog` untuk yang jauh.
- **`sprite` dan `particles`** selalu menghadap kamera, jadi `sprite3d` dan
  `particles3d` dari daftar lama tidak perlu.
- **Simpanan, test tanpa jendela, pemain, menu** tidak berubah.

### Langkah

| | Langkah | Selesai kalau |
| --- | --- | --- |
| 3D 1 | Bentuk, kamera, matahari dan bayangan, di Mac dan browser | gambar uji sama di keduanya |
| 3D 2 | Model glTF dengan gerakan | rubah berjalan di Mac dan browser |
| 3D 3 | Jalan, lompat, lereng, menoleh, kamera yang tidak menembus dinding | contoh `island` bisa dimainkan di HP lewat tautan |
| 3D 4 | Benda jatuh dan saling dorong | peti bisa didorong di `island` |
| 3D 5 | Windows, iOS dan Android | gambar uji sama di sana |

Browser ikut sejak langkah pertama, karena penggambarnya ditulis terpisah
(WebGL 2) dan supaya Damaera bisa mencoba tiap langkah di HP.

### Yang harus disetujui

- **`rapier3d`**, pustaka besar, saudara `rapier2d` yang sudah dipakai. Dalam
  browser `rapier2d` 337 KB dengan brotli; yang 3D belum diukur. Diukur di
  3D 3, dan dicari cara supaya game 2D tidak ikut membawanya.
- **`gltf`**, pustaka kecil untuk membaca model.

### Belum ikut

Shader buatan sendiri, pantulan, medan yang luas, dan editor.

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
| GE5b | Bagian 2D sampai lengkap | paket, macOS | daftar "Isi engine" untuk 2D habis (selesai 2026-12-30) |
| GE6 | Windows, dengan toolchain CMake dari `hex build` | repo Hex, paket dan CI | `.exe` game pertama jalan di Windows (selesai, 2026-12-30) |
| GE7 | Benchmark frame: p50, p99, frame terlambat | paket | angka untuk ribuan sprite (selesai, 2026-12-30) |
| GE7b | Fisika, cahaya, pemain, getar, pemuatan | paket | `cave` bisa dimainkan berdua (selesai, 2026-12-31) |
| GE8 | iOS: prototipe dan rencana (disetujui 2026-12-30), lalu target | repo Hex, paket | game pertama di simulator, lalu iPhone |
| GE9 | Android (di emulator selesai, 2026-12-31) | repo Hex, paket | game pertama di emulator, lalu ponsel |
| GE10 | Web (disetujui 2027-01-01, lihat "Web") | paket, dan branch gabungan dengan `wasm` | game pertama di browser |
| GE11 | 3D (diajukan 2027-01-01, lihat "3D") | paket | contoh `island` bisa dimainkan |
| GE12 | `Online`, dan JSPI untuk `Task` di browser | paket, repo Hex | main bersama lewat jaringan |

**GE1 dan GE2 dibuat 2026-12-29.** Program Hex dengan SDL 3.4.22 dibangun
dengan `hex build` biasa. Jendela kecil yang terlihat, 300 frame berisi 2.000
sprite, sementara empat task lain menghitung: 100 dari 100 kali berhasil
dengan worker bawaan dan 30 dari 30 dengan satu worker, semua panggilan di
main thread (macOS arm64). Kemacetan lama dengan satu worker tidak muncul
lagi; sebabnya tidak dicari. Program uji Windows yang ada tetap tersambung
dari macOS. CI hijau di macOS dan Linux, program uji Windows jalan di
Windows, dan benchmark tanpa regresi di Linux (kecepatan di macOS tidak
sempat diukur). Belum dicek: `.exe` dengan SDL3.

**GE3 dibuat 2026-12-29** di `~/Code/hex-game` (repo lokal, belum ada di
GitHub): jendela, kotak, gambar PNG, dinding, sentuhan, kamera, keyboard dan
`Play`, digambar lewat `SDL_GPU` dengan Metal. Jendela yang terlihat
berisi 2.000 kotak jalan sekitar 118 frame per detik di layar 120 Hz (p50
8,4 ms, p99 16 sampai 27 ms, mesin sibuk). Shader untuk Windows belum ada.

**Teks dari GE4 dibuat 2026-12-29:** `Game.label` dan `Game.layer`. Huruf
digambar dari font dengan crate kecil `fontdue`, seukuran piksel jendelanya.
Font bawaannya Atkinson Hyperlegible (OFL, 55 KB); emoji dan aksara selain
Latin butuh font sendiri.

**Suara dan gamepad dari GE4 dibuat 2026-12-29:** `Game.play` dari `update`,
`Game.music` di `view`, `Game.musicTime`, tombol gamepad, `leftStick`,
`rightStick` dan `direction`. WAV dibaca SDL, OGG Vorbis dibaca crate kecil
`lewton`. Diukur di macOS arm64 dengan mesin yang sangat sibuk, 50 tekanan
tombol per putaran: dari event tombol sampai sampel pertama dicampur p50
14,8 ms dan p95 24,6 ms, lalu ditambah satu buffer (11 ms) dan jeda
perangkatnya sendiri, yang tidak terukur dari dalam program. Jam musik
berjalan 1,00006 kali waktu nyata selama 14 detik. Belum dicoba: gamepad
sungguhan (test memakai gamepad tiruan SDL) dan jeda headphone Bluetooth.

**Suara yang punya tempat dibuat 2026-12-29** (permintaan Damaera):
`Game.play(~at, ~reach)`, `Game.sound` di `view`, dan `Game.listener` untuk
telinganya; tanpa itu, kameranya. Yang di kiri terdengar di kiri, dan yang
jauh makin pelan. Yang belum ada: pantulan ruang, arah hadap di 3D, dan
pembatas saat jumlah suara melewati batas, jadi game mengatur sendiri
kerasnya.

**Suara terjadwal dibuat 2026-12-29:** `Game.play(~after=0.1)`, tepat sampai
sampelnya di mana pun frame-nya jatuh. Di macOS arm64, 40 ketukan yang
diminta dari `update` meleset p50 0,01 ms dan paling jauh 0,16 ms.

**Panen berirama dari GE5 dibuat 2026-12-29** di repo game itu, dengan tiga
lagu dan gambar kotak-kotak. Test-nya memainkan ketiga lagu sampai selesai.
Belum dinilai: apakah seru, dan itu hanya bisa dijawab orang yang
memainkannya.

GE5 adalah titik berhenti: menurut spec game itu, kalau panen berirama tidak
seru, inti game dibahas ulang dulu sebelum engine ditambah. Damaera memilih
mengerjakan engine dulu (2026-12-30); gamenya ditinggal apa adanya, dan
pertanyaan itu tetap terbuka.

**Gambar dan tombol dari GE5b dibuat 2026-12-30:** potongan gambar
(`sprite(~cell, ~frame)`), `animation`, `tiles` dengan tembok, `turn`,
`scale`, `flip`, `fade`, `tint`, `button`, `pointer` dan tombol mouse (jari
adalah tombol kiri), teks yang turun baris di `~width`, `bounds` dan
`~shake` untuk kamera, dan muat ulang gambar saat game jalan. `~width` dan
`~height` pindah dari `run` ke `make`. Di macOS arm64 dengan mesin sibuk,
satu langkah dengan 2.000 kotak 0,35 ms, 2.000 animasi yang diputar 0,8 ms,
dan peta 500 kali 500 tile 1,1 ms; 6,2 juta pixel peta tidak punya celah
antar-tile.

**Sisa GE5b dibuat 2026-12-30:** `rect` dengan sudut bulat dan garis tepi,
`circle`, `line`, `particles` dan `burst`, `glide` dengan tujuh pilihan gerak
(`EaseOut`, `Bounce` dan lainnya), `every` dan `after`, angka acak yang sama
di setiap test, `save` dan `load` lewat `@deriving(Json)`, dan pesan
`~onStart` di `make`. Simpanan ditulis utuh atau tidak sama sekali, dan yang
tidak bisa dibaca versi baru disisihkan, bukan ditimpa. Contohnya
`examples/stars`, tanpa satu pun file gambar. Di macOS arm64 satu langkah
dengan 2.000 lingkaran yang bergerak halus 0,7 ms, dan 9.000 partikel per
detik 0,02 ms; contohnya memakai 7% CPU di jendela sungguhan.

Dengan itu GE5b selesai menurut daftarnya.

**Yang hampir selalu dibutuhkan game 2D, dibuat 2026-12-30** (Damaera: engine
harus lengkap dulu). Layar penuh dan `quit`; `menu` yang dipilih dengan panah,
stick, gamepad, mouse atau jari; `input` untuk mengetik nama; dinding
berbentuk lingkaran dan `polygon`, tanjakan sampai 50 derajat, papan satu
arah, dan `bounce`; roda mouse dan beberapa jari; JPG dan WebP; peta dari
Tiled lewat `readMap`; dan `GAME_STATS=1`, yang menulis waktu frame p50, p99
dan yang terburuk saat game ditutup. Contohnya `examples/hills`, satu game
kecil utuh: menu, nama, jeda, dan waktu terbaik. Crate kecil yang ditambah:
`image-webp`, `zune-jpeg` dan `roxmltree`.

Diukur di jendela sungguhan (M3 Pro, layar 120 Hz, mesin sibuk, sprite yang
semuanya bergerak): dengan `--release` 10.000 sprite 117 frame per detik (p50
langkah dan `view` 1,9 ms) dan 20.000 sprite 102; build biasa 2.000 sprite 117
(sebelumnya 56) dan 5.000 sprite 111, karena crate-nya sekarang dioptimalkan
di build biasa juga.

Belum ada: jarak antar-tile di gambar Tiled, tile Tiled yang bergerak, peta
isometrik, peta Tiled selain CSV, shader sendiri, dan kursor di tengah teks
`input`. (Benda yang saling mendorong dan cahaya menyusul 2026-12-31.) Belum dicoba dengan benda
sungguhan: gamepad dan jari (test memakai tiruan).

Pekerjaan pada gambar menemukan celah kecepatan di compiler: record yang diserahkan
ke fungsi lalu diubah sesudahnya (`rows = push(rows, x)`, lalu
`rows.count = n`) menyalin semua isi array-nya di setiap putaran, sehingga
2.000 kotak butuh 22 ms. Diperbaiki di `rc.rs` branch ini: memori record
lama tidak ditahan untuk dipakai ulang kalau pemakaian terakhirnya
menyerahkannya. Berlaku untuk semua program Hex, jadi baik juga masuk
`main` tanpa menunggu engine.

**GE6 selesai 2026-12-30.** `hex build
--target x86_64-windows` membangun game utuh dari macOS, tanpa setelan apa
pun: crate yang memakai CMake atau C++ mendapat compiler dari `zig` dan
berkas toolchain (juga untuk Linux). `examples/hills` menjadi satu `.exe`
6,1 MB dengan `--release`, dengan gambar, suara dan peta di sebelahnya. Shader-nya
ditulis satu kali dalam HLSL, lalu dijadikan DXIL untuk Direct3D 12, SPIR-V
untuk Vulkan dan MSL untuk Metal; hasilnya disimpan di paket, jadi pemakai
engine tidak butuh compiler shader.

Diuji dengan `scripts/windows.sh` di paket: `.exe`-nya jalan di Wine di dalam
Docker, dengan Direct3D 12 milik Proton dan dengan Vulkan, keduanya di GPU
perangkat lunak. Gambarnya sama dengan yang di Mac (paling jauh selisih 2 dari
255 per warna), dan jendela, layar penuh, simpanan dan `quit` jalan.

Paketnya ada di `hex-dot-sh/game`, privat (Damaera, 2026-12-30). Di sana
`scripts/windows.sh --github` menjalankan `.exe` yang sama di Windows asli
milik GitHub, biasa dan `--release`: semuanya lolos, dan di luar beberapa
piksel di tepi benda gambarnya sama dengan di Mac. `.exe`-nya dibangun di
Mac, karena CI belum bisa mendapat Hex dari branch ini. Mesin itu tidak
punya GPU dan suara, jadi yang belum dicoba: GPU sungguhan, suara yang
terdengar, dan gamepad.

`--release` untuk Windows sempat gagal di compiler: panggilan ekor ke fungsi
yang parameternya lebih banyak. Itu bug untuk semua program Hex, dan sudah
diperbaiki di `main` (D461).
Program uji Windows milik Hex juga dijalankan di Wine, biasa dan `--release`:
hasilnya sama dengan di Mac, kecuali `native` dan `stacks`, yang berhenti di
Rosetta. Di Windows asli semuanya lolos, juga dua itu (CI `main`, 2026-12-30).

Gambar yang dibandingkan itu juga menemukan tepi bergerigi pada huruf dan
kotak yang diputar; sudah halus di semua sistem.

**GE7 dibuat 2026-12-30:** `scripts/frames.sh` di paket membuka jendela
dengan banyak benda selama lima detik per baris, dan menulis tabel ini dari
`GAME_STATS`. Di M3 Pro dengan layar 120 Hz, `--release`, sementara mesinnya
sangat sibuk (jadi p99 lebih banyak berisi gangguan program lain):

| | frame per detik | terlambat | game, p50 | game, p99 |
| --- | --- | --- | --- | --- |
| 2.000 sprite bergerak | 115 | 9 dari 544 | 0,45 ms | 6,2 ms |
| 10.000 sprite bergerak | 108 | 25 dari 506 | 2,1 ms | 13,9 ms |
| 20.000 sprite bergerak | 79 | 61 dari 352 | 5,4 ms | 30,2 ms |
| 1.000 benda yang memantul di 200 dinding | 116 | 19 dari 543 | 0,95 ms | 15,6 ms |
| 5.000 benda yang memantul di 200 dinding | 105 | 31 dari 500 | 4,5 ms | 33,8 ms |
| 5.000 tulisan yang berubah tiap langkah | 116 | 11 dari 541 | 1,6 ms | 4,9 ms |
| 20.000 partikel | 118 | 11 dari 563 | 0,11 ms | 9,4 ms |

### Fisika, cahaya, pemain, getar dan pemuatan (2026-12-31)

Urutan dan contoh penulisannya disetujui Damaera, 2026-12-31, juga Rapier
sebagai dependency besar di paket (D492). Kelimanya dibuat hari itu:

```rescript
Game.gravity(600.0)
Game.rigid(Box(20.0, 20.0), ~id="crate", ~at, ~nodes, ~bounce=0.3, ~onHit=speed => Thud(speed))
Game.rope("lamp", 60.0, ~y=90.0)
Game.darkness(Rgb(22, 24, 44))
Game.light(80.0, ~color=warm, ~hasShadows=true)
Game.preload(["images/cave"], ~onReady=Go)

// di update
game->Game.push("ball", ~x=200.0)
game->Game.placeOf("ball")
game->Game.player(2)->Game.isDown(Space)
game->Game.rumble(~strength=0.4)
```

- **Fisika adalah bagian dari dunia engine, bukan dari model.** `view` menulis
  bendanya sekali, engine yang menggerakkannya, dan `update` bertanya
  tempatnya lewat `id`. Tokoh tetap digerakkan `Game.slide`: benda adalah
  dinding baginya, bisa ia dorong dan naiki. Benda tidak bisa mendorong
  tokoh, sama seperti di Godot.
- **Hasilnya sama di semua sistem:** Rapier dengan `enhanced-determinism`.
  Tempat lima benda sesudah dua detik dibandingkan angka demi angka oleh
  `scripts/windows.sh`, `ios.sh` dan `android.sh`.
- **Cahaya** dihitung di gambar tersendiri lalu dikalikan ke dunia; bayangan
  datang dari `wall`, `body`, `rigid` dan peta.
- **Pemain:** alat pertama yang dipakai adalah pemain 1, dan keyboard, mouse
  dan jari dihitung satu alat. `Game.players` memberi jumlahnya.
- **Getar:** gamepad, atau HP-nya sendiri. Belum dicoba di gamepad dan iPhone
  sungguhan.
- **Pemuatan:** empat thread, dan paling banyak 16 MB per frame ke GPU,
  supaya gambarnya tetap jalan.

Contohnya `examples/cave`: gua gelap untuk satu atau dua orang, dengan peti
yang didorong, bola, papan pada engsel, dan lampu di talinya.

Waktu di `scripts/frames.sh` (M3 Pro, `--release`, layar terkunci sehingga
programnya jalan di inti yang lambat; tidak ada frame yang terlambat):

| | game, p99 |
| --- | --- |
| 500 peti yang jatuh dan bertumpuk | 4,8 ms |
| 1.000 peti | 5,4 ms |
| 2.000 peti | 7,2 ms |
| 10 lampu dengan bayangan | 0,7 ms |
| 50 lampu dengan bayangan | 0,2 ms |

Gambar uji cahaya dan fisika sama di macOS, Windows (GitHub), Android
(emulator) dan iOS (simulator di GitHub), dan emulator Android mencatat
getarnya. Dengan Rapier `hills` bertambah dari 6,1 menjadi 9,6 MB di Windows
dan dari sekitar 5,5 menjadi 8 MB di Android, juga untuk game yang tidak
memakai fisika.

Belum ada: gambar yang sudah tidak dipakai tidak pernah dilepas dari memori
GPU, yang terasa di game panjang dengan banyak gambar besar.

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
| 2 | Bentuk API | mirip `Ui`: `update` dengan pesan, `view`, loop di dalam paket |
| 3 | Urutan target | macOS, Windows, iOS, Android, web |
| 4 | Nama dan letak | paket `game` di `~/Code/hex-game`, repo lokal dulu |
| 5 | Kapan perubahan di Hex digabung ke `main` | sesudah v0.1.0, sesuai D389; selama itu engine memakai `hex` dari branch `game-native` |
| 6 | Kapan `Task` dan `Channel` di web dikerjakan | sesudah iOS dan Android, di branch baru dari `wasm` |

Pertanyaan terbuka dari catatan lama:

- **Sebelum M8, bagiannya, atau tidak dulu?** Tidak berlaku lagi: M8 bukan
  milestone Hex (D389).
- **Main thread selalu untuk `main`, atau hanya kalau diminta?** Hanya kalau
  diminta, per fungsi, dengan `#[export(main)]`.
- **Library sistem dari cargo, `hex.toml`, atau keduanya?** Dari cargo saja.

## Risiko

| Risiko | Penanganan |
| --- | --- |
| Target iOS dan Android lebih besar dari perkiraan | prototipe dan rencana sendiri di GE8 sebelum menulis target |
| Scheduler berubah untuk semua program | jalur lama tidak berubah tanpa panggilan main thread; hitungan benchmark dicek di CI |
| Jendela yang digeser atau diubah ukurannya menahan loop di macOS dan Windows | dicoba di GE3; langkah tetap mengejar paling banyak beberapa langkah, bukan semuanya |
| Penampil web berbeda dari SDL | keduanya membaca `Bytes` sprite yang sama; gambar hasilnya dibandingkan di test |
| Dua branch lama (`wasm` dan ini) mengubah file yang sama | perubahan di sini dijaga kecil, tanpa `bool` |
