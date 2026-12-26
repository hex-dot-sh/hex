# Rencana target WASM: program Hex yang jalan di browser

**Status: disetujui (Damaera, 2026-12-25) dan sedang dikerjakan di branch
`wasm`, yang tidak digabung ke `main` sebelum v0.1.0 terbit (D393).** WA1
selesai, di luar repo; WA3 sampai WA10 selesai. Cara menunggu
event juga diputuskan: closure lewat `#[export]` (D390 butir 4). Draf
spec-nya (WA2) di bawah, disetujui hari itu juga. Tugasnya berawalan `WA`, di luar milestone.
Ditulis supaya paket `Ui` nanti bisa jalan di web.
Paket `Ui` sendiri tidak dikerjakan di sini.

Sumber: D101 (ukuran), D106 (rancangan lama), D133 (island dibatalkan),
D172 butir 3 (web interaktif `Ui`), D313 (kebutuhan playground), D389,
`docs/plan-m8.md`, dan prototipe di bawah.

## Yang sudah dibuktikan prototipe (2026-12-25)

Di salinan di luar repo (`~/hex-wasm-proto`), codegen LLVM ditambal
seperlunya, dan runtime mini dirakit dari berkas `hex-runtime` yang asli.
Program Hex sungguhan dikompilasi ke `wasm32-unknown-unknown` dan
dijalankan di Node 24 (V8).

- **Sama dengan native:** kelima program `examples/m1/`, satu program
  berbentuk Elm (`model`, `update`, `view`, pohon variant), `Map`, `i128`,
  JSON, dan hasil banyak nilai (D309) mencetak keluaran yang sama persis
  dengan `hex build --release`, tanpa objek yang bocor.
- **Tail call jalan:** 5 juta panggilan bersama antara dua fungsi dengan
  parameter berbeda tidak menambah stack.
- **Panic** berhenti dengan pesan dan baris yang sama.
- **Menunggu event jalan:** dengan JSPI, program Hex berhenti di tengah
  sebuah panggilan sementara event loop JavaScript tetap berputar.

Ukuran (Hex `O2`, runtime `opt-level = "z"`, tanpa `wasm-opt`):

| Program | raw | gzip | brotli |
| --- | --- | --- | --- |
| `hello.hex` | 20,2 KB | 8,2 KB | 7,2 KB |
| Bentuk Elm, tanpa DOM | 39,9 KB | 15,0 KB | 12,8 KB |
| `shapes.hex` (mencetak float) | 49,8 KB | 20,5 KB | 17,8 KB |
| `Map`, `i128`, float | 107,6 KB | 38,2 KB | 32,7 KB |
| `Json.parse` dan derive, lewat `sonic-rs` | 235,9 KB | 78,6 KB | 66,6 KB |

Kecepatan, satu kali ukur dan kasar: `fib(35)` ditambah 20 pohon biner
sedalam 16 selesai dalam 133 ms di wasm dan sekitar 90 ms native.

### WA1: di browser, dengan DOM (2026-12-25)

Satu program Hex berbentuk Elm: penghitung, input teks, dan 1.000 baris
dengan tombol. `view` membuat pohon baru dan `diff` ditulis dalam Hex.
Crate `[native]` memakai `hex-ffi` tanpa perubahan dan memanggil JavaScript
milik paket. Dicoba dengan dua cara menunggu event:

| Mesin | Closure | JSPI |
| --- | --- | --- |
| WebKit (Safari 26.6.2) | jalan, 1 ms per klik | **tidak ada JSPI** |
| Chrome 159 | jalan, 0,6 ms per klik | jalan, 0,6 ms |
| Firefox 162 | jalan, 1 ms per klik | jalan, 1 ms |

- Angka per klik adalah median 300 klik, sampai DOM berubah dan tanpa waktu
  gambar; Safari dan Firefox membulatkannya ke 1 ms. WebKit dijalankan
  lewat WKWebView, bukan aplikasi Safari.
- Modulnya 25 KB gzip, termasuk crate paket dan tanpa JSON. Tidak ada objek
  yang bocor sesudah 500 klik dan program selesai. Teks non-ASCII, isi
  input dan fokus tetap benar.
- **Closure tidak butuh state yang bisa berubah:** setiap event memasang
  closure sekali pakai berikutnya, yang membawa model barunya. `main`
  sudah selesai saat event pertama datang, jadi nilai top-level tidak boleh
  dilepas selama masih ada pendengar.
- **Crate paket dan runtime bentrok kalau di-build dengan LTO,** karena
  masing-masing membawa `std`. Tanpa LTO keduanya bisa di-link.

**Belum dibuktikan:** Safari di iPhone, program besar, dan crate paket yang
di-build dengan versi Rust lain dari runtime (di native ini D379).

## Cakupan terkecil yang berguna untuk `Ui`

`hex build --release --target wasm32-browser` menulis `<nama>.wasm` dan
`<nama>.js` (glue kecil yang memuatnya). Di dalamnya:

- bahasa lengkap dan `lib/core`, kecuali `Task`, `Shared`, `SharedMap`
  dan `Channel`;
- `Console` ke konsol browser, dan panic yang menghentikan programnya;
- jam, angka acak, dan zona waktu dari browser;
- crate `[native]` milik paket yang di-build untuk wasm dan boleh
  memanggil JavaScript yang dibawa paket itu. Inilah jalan `Ui` ke DOM,
  jadi DOM, vdom dan `Cmd` tetap di paket, sesuai D389;
- closure Hex yang bisa dipegang dan dipanggil crate paket saat ada event
  (D390 butir 4).

Yang sengaja tidak masuk: modul DOM bawaan, island dan `@client` (D133;
island ada di paket `Ui`, D393),
hydration, playground, WASI, dan `hex dev` untuk wasm.

## Yang tidak didukung di browser

Memakai yang di bawah ini harus menjadi error saat compile yang menunjuk
pemakaiannya, bukan gagal saat jalan.

| Kelompok | Sebab |
| --- | --- |
| `Task`, `Shared`, `SharedMap`, `Channel` | task butuh stack sendiri; wasm tidak bisa menukar stack |
| `Fs`, `File`, `Process`, `Env`, `Flag` | tidak ada di browser |
| `Net`, `Dgram`, `Dns`, `Tls`, `Http.serve`, `Postgres`, `Sqlite`, `Query` | tidak ada soket |
| `Http.fetch` | bisa lewat `fetch` browser, tetapi ditunda; `Ui` melakukannya lewat paketnya |
| `Crypto` selain acak, `Compress`, `Regex`, `Toml`, `Markdown`, `Jwt` | bisa menyusul satu per satu; masing-masing menambah ukuran |
| `Task.isolate` | panic menghentikan seluruh program |
| `hex test`, `-cover`, `hex prof` | logika diuji di host |

Akibat untuk draf `Ui`: `Cmd` dan `App` di `docs/plan-m8.md` (T304)
memakai `Task` dan `Channel`. Untuk web, `Cmd` harus berupa data yang
dikerjakan sisi browser lalu kembali sebagai event.

Browser minimum: tail call ada sejak Chrome 112, Firefox 121 dan Safari
18.2. JSPI ada sejak Chrome 137 (Mei 2025), Firefox 153
(Juli 2026) dan Safari 27 (September 2026). Angka dari data MDN,
2026-12-17.

## Yang harus berubah

### `hex-codegen`

1. **Lebar nilai objek.** Ini perubahan yang tidak disebut D106. String
   sampai 7 byte disimpan di dalam nilai pointer 64-bit (D131), padahal
   pointer wasm32 hanya 32-bit. Di prototipe batasnya menjadi 3 byte, dan
   elemen array objek 4 byte, bukan 8. Jadi lowering perlu tahu target.
   Header objek dan slot field tetap sama.
   - Alternatifnya `Memory64`, yang membuat semua tata letak tetap. Tidak
     diusulkan: Safari baru mendukungnya di 27.3 (14 Desember 2026).
2. **Alamat ke runtime selalu `u64`.** Alamat fungsi dan tabel di IR
   bertipe `u64`. Dua fungsi runtime menerimanya sebagai pointer, yang di
   wasm 32-bit; linker hanya memberi peringatan lalu program berhenti saat
   jalan (kena di `hex_json_parse`). Keduanya sekarang menerima `u64`
   seperti yang lain (WA3), jadi IR tidak perlu tipe alamat sendiri.
   Peringatan itu juga harus dijadikan error.
3. **Konvensi panggilan.** Backend wasm LLVM belum mendukung `tailcc`, dan
   `musttail` tanpa `tailcc` menolak fungsi yang parameternya berbeda.
   Prototipe memakai konvensi C dengan tanda `tail`. Itu ternyata tidak
   cukup (WA5): optimizer menggabungkan beberapa `return`, dan panggilannya
   diam-diam menjadi panggilan biasa. Yang dipakai: `tailcc` dan `musttail`
   sampai optimizer selesai, lalu konvensinya diganti menjadi C.
4. **Tanpa mekanisme native:** landing pad, tabel unwind, bagian
   `hex_code`, `main` C, cek stack, budget task dan arena dilewati, jadi
   header task tidak dibaca sama sekali.
5. **Target baru** di `target.rs`, dan error untuk fungsi runtime yang
   tidak ada di browser.

### `hex-runtime`

- **Tetap satu crate, dipilah dengan `cfg`,** bukan crate `no_std` baru
  seperti D106. Sepuluh berkas (`object`, `string`, `array`, `bytes`,
  `num`, `show`, `hash`, `once`, `json`, `stats`) terkompilasi untuk
  wasm32 dengan dua perubahan: batas string pendek, dan tipe parameter
  fungsi di `json`. `std` tersedia di target itu, dan linker membuang yang
  tidak dipakai.
- **Versi wasm** untuk `alloc`, `io`, `panic`, `arena`, `task`, `unwind`
  dan jam. Dependency berat (`ring`, `rusqlite`, `mio`, `rustls`,
  mimalloc) hanya untuk target native.
- Dari 410 nama fungsi `hex_*` di codegen dan `lib/`, 151 sudah ada di
  runtime mini. Sisanya sebagian besar jaringan, kripto, task dan test.
  Yang masih perlu untuk cakupan di atas terutama `Math`, `Char`, sisa
  `Bytes`, waktu dan acak.
- **JSON:** `sonic-rs` mendorong ukuran ke 78,6 KB gzip, di atas batas
  50 KB di D101. Di wasm dipakai parser Hex di stdlib (WA4), yang di
  native membaca ulang teks yang ditolak `sonic-rs`.

### `hex-cli`

- `--target wasm32-browser` dengan `--release`. Tanpa `--release` memberi
  error yang menjelaskan bahwa Cranelift tidak menghasilkan wasm.
- **Linker:** `cc` tidak bisa menautkan wasm. Dipakai `zig wasm-ld`, karena
  `zig` sudah dipakai untuk target Linux (D127), dan tanpa `zig`,
  `rust-lld` dari Rust pengguna (D394). Keduanya LLD, dan modulnya sama
  besar.
- **Runtime wasm** di `runtimes/wasm32-browser/`, seperti target lain.
- **Crate `[native]`** di-build untuk `wasm32-unknown-unknown`, dan berkas
  JavaScript paket ikut disalin. Target ini masuk ke daftar library jadi
  (D89), supaya pemakai `Ui` tidak perlu memasang Rust.
- **Glue JS** ditulis `hex`, bukan pengguna. Sesudah panic atau stack
  habis, glue menolak semua panggilan berikutnya, karena memorinya tidak
  lagi bisa dipercaya.

## Draf spec (WA2)

Teks untuk target dan "Programs in the browser" sudah pindah ke
`docs/spec/` (WA6), begitu juga closure dan JavaScript paket (WA9). Yang
berlaku adalah yang di sana.
Disetujui Damaera, 2026-12-25.

### Overview, "Non-goals for v1"

> - JavaScript output; ReScript already covers that. A Hex program runs in a
>   browser as WebAssembly instead (reference, section 13).

### Reference, section 13: "Programs in the browser" (baru)

> `hex build --release --target wasm32-browser` builds a program for the
> browser: `<name>.wasm` and `<name>.js`, a module that starts it.
>
> ```html
> <script type="module">
>   import { start } from "./app.js";
>   await start();
> </script>
> ```
>
> - **`main`** runs once, with an empty array of arguments. The program stays
>   when `main` returns `Ok()`, with its top-level values, so that events can
>   call it. An `Error` is written to the console, and ends the program.
> - **`Console`** writes to the browser's console. `Time`, `Date`, local time
>   zones and `Crypto.randomBytes` ask the browser.
> - **Panics** end the whole program: the message goes to the console, and
>   what the page shows stays as it is. Later events do nothing. A stack
>   overflow does the same.
> - **Not available:** `Task`, `Shared`, `SharedMap`, `Channel`, and what
>   needs files, processes or sockets (`Fs`, `File`, `Process`, `Env`, `Flag`,
>   `Net`, `Dgram`, `Dns`, `Tls`, `Http`, `Postgres`, `Sqlite`). A program that
>   reaches one of them does not build:
>
>   ```
>   error: `Task.spawn` is not available in the browser
>     --> src/main.hex:12:3
>      = help: do the work in the page, and take its result as an event
>   ```
>
> - **Browsers:** those with WebAssembly tail calls: Chrome 112, Firefox 121,
>   Safari 18.2 and later.
> - **Without `--release`** the build is an error: only the LLVM backend
>   writes WebAssembly.

### Reference, section 13: "Native code from Rust" (tambahan)

Tabel tipe:

> | Rust | Hex |
> | --- | --- |
> | `bool` | `bool` |
> | `()`, as a result | `unit` |
> | `Callback<T>`, as a parameter | `T => unit` |

Sesudah tabel:

> A `Callback<T>` is a Hex function that Rust keeps and calls later:
>
> ```rust
> #[export]
> pub fn on_event(listener: Callback<String>) {
>     LISTENER.set(Some(listener));
> }
> ```
>
> ```rescript
> // Generated by hex build
> pub let onEvent: (string => unit) => unit
> ```
>
> - **Calling:** `listener.call(value)`, as often as wanted. Rust owns the
>   callback: dropping it releases the function and what it captured.
> - **Parameters:** one, of any type that crosses the boundary; a `#[record]`
>   or `#[variant]` carries more. The function gives nothing back.
> - **`let mut`:** Rust may store the function, so it cannot change a
>   `let mut` variable (section 5).
> - **When:** in the browser, at any time on the page's main thread. In other
>   programs, only while the task that is inside an export of the crate runs
>   it; anywhere else, and in an `#[export(blocking)]`, `call` panics.
> - **Panics** of the function pass through `call` and leave the export as a
>   Hex panic. In the browser they end the program.

### Reference, section 13: "JavaScript of a package" (baru)

> A crate built for the browser may call JavaScript that its package brings:
>
> ```toml
> [native]
> crate = "native"
> js = "native/ui.js"   # copied beside the program, and loaded with it
> ```
>
> ```js
> // `program.memory` is the program's memory; `program.exports` has the
> // functions of the crate.
> export default (program) => ({
>   apply(address, length) { /* ... */ },
> });
> ```
>
> ```rust
> #[link(wasm_import_module = "ui")]   // the name of the Hex package
> extern "C" {
>     fn apply(address: *const u8, length: usize);
> }
> ```
>
> - **From JavaScript to Rust:** the crate's `#[no_mangle]` functions whose
>   names start with the crate's name and `_`, such as `ui_event`.
> - Other targets do not read `js`.
> - `hex publish` puts the file in the archive, and builds
>   `wasm32-browser` with `--native-targets all`.

### Pilihan di draf ini (disetujui Damaera, 2026-12-25)

1. **Closure di luar browser.** Tipenya ada di semua target,
   tetapi di native hanya boleh dipanggil selama task yang memanggil crate
   itu masih di dalamnya. Memanggil Hex dari thread Rust sembarang butuh
   task dan stack Hex, dan itu pekerjaan sendiri. Alternatifnya, melarang
   `Callback` di native, menyulitkan paket yang jalan di dua target.
2. **`js` di `[native]`,** satu berkas modul ES per paket, tanpa bundler
   dan tanpa npm.
3. **Tanpa `--release` menjadi error,** bukan diam-diam memakai LLVM.
4. **`bool` dan `()` di jembatan** ikut di sini. `bool` memang sudah diminta
   D389 untuk `Ui`; `()` ditemukan kurang saat WA1.

## Cloudflare Workers (prototipe, 2026-12-25)

Belum dijadwalkan dan bukan bagian dari WA1–WA10. Usulannya: paket
`cloudflare` sendiri, sesudah target browser selesai.

Sebuah handler yang ditulis dalam Hex melayani request di `wrangler dev`
4.177 (`~/hex-wasm-proto/worker`, dibangun dengan `buildcf.sh`, diuji dengan
`worker/test.mjs`). Hanya lokal; tidak di-deploy.

- **Route:** HTML dan JSON, dengan derive `Json`, teks non-ASCII, dan error
  400, 404 dan 422.
- **`fetch` keluar** lewat JSPI, jadi kode Hex-nya tetap terlihat sinkron.
  Jalan dengan `compatibility_date` 2026-12-01, tanpa flag tambahan.
- **30 request bersamaan** selesai dalam 334 ms tanpa jawaban tertukar, dan
  300 request berikutnya tidak membocorkan objek.
- **Ukuran:** 274 KB, 84 KB gzip, dengan `sonic-rs`. Batas Workers 64 MiB.

Yang dipelajari:

- **Stack per request.** Request yang menunggu lewat JSPI berbagi satu
  memori linear, jadi setiap request butuh shadow stack sendiri. Glue
  menukar `__stack_pointer` saat masuk, dan sesaat sesudah program
  dilanjutkan. Di prototipe besarnya 128 KB tanpa pengaman: rekursi yang
  terlalu dalam merusak memori, bukan berhenti dengan panic.
- **Panic** membuang instance-nya. Request baru memakai instance baru;
  request yang sedang menunggu di instance lama diselesaikan. Ini berbeda
  dari glue browser, yang menolak semua panggilan sesudah panic.
- **Pemuatan.** Workers melarang compile WASM dari byte saat jalan, jadi
  modulnya diimpor (`import module from "./app.wasm"`), bukan lewat `fetch`.
- **Handler** adalah closure Hex yang mengembalikan nilai, sedangkan
  `Callback<T>` di draf spec di atas tidak mengembalikan apa-apa. Paket ini
  butuh perluasan itu.

Belum ada: D1, KV dan R2; streaming; header request; method dan body untuk
`fetch` keluar; `Task` satu thread di atas JSPI. Belum diketahui: JSPI,
waktu mulai, dan batas CPU (10 ms per request di paket gratis) di produksi.

## Risiko

| Risiko | Tingkat | Penanganan |
| --- | --- | --- |
| Closure lewat `#[export]` mengubah spec dan menambah masa hidup objek yang dipegang Rust | sedang | dirinci di WA2; test bocor untuk closure yang dilepas, diganti, dan tidak pernah dipanggil |
| Dua tata letak objek; bug yang hanya muncul di wasm | sedang | contoh dan test yang sama dijalankan di kedua target; tanda tangan yang tidak cocok menjadi error |
| Konvensi diganti sesudah optimizer, sebelum LLVM menulis wasm | rendah | tetap `musttail`, jadi LLVM memberi error kalau tidak bisa; test tail call 3 juta tingkat di Node |
| Ukuran modul `Ui` | sedang | batas 50 KB gzip tanpa JSON dijaga test; parser JSON kecil |
| Biaya tetap: setiap fungsi runtime baru perlu keputusan "ada di browser atau tidak" | sedang | daftar satu tempat, dan test yang gagal kalau ada fungsi yang belum digolongkan |
| Bentrok dengan rilis v0.1, yang mengubah berkas build yang sama | rendah kalau sesudah v0.1 | urutan di D390 butir 2 |

## Tugas

Setiap tugas berakhir dengan test sendiri. Tugas yang menyentuh codegen
atau runtime juga menjalankan `bench/check.sh --stats-only`, dan hasil
native tidak boleh berubah.

- [x] **WA1: Prototipe kedua, di luar repo.** Selesai 2026-12-25; hasilnya
  di atas. Rencana diteruskan.
- [x] **WA2: Spec.** Draf disetujui 2026-12-25. Target, modul yang tidak ada, arti panic, JavaScript
  di paket native, dan closure di `#[export]`. Teksnya di "Draf spec"; pindah ke
  `docs/spec/` saat target ini dibuat, di WA6 dan WA9.
- [x] **WA3: Lebar pointer di IR.** Selesai 2026-12-25, tanpa target baru
  dan tanpa perubahan hasil native. `Program.width` (`Width::W32` atau
  `W64`) menentukan ukuran objek di array dan panjang string pendek.
  Tipe alamat sendiri tidak jadi dibuat: runtime sudah menerima alamat
  sebagai `u64`, kecuali di `hex_array_from` dan `hex_json_parse`, yang
  sekarang mengikuti aturan yang sama. Buktinya: IR LLVM dan objek
  Cranelift dari 143 program di `examples/`, `bench/` dan `site/` (build
  biasa, `--release`, dan test) sama persis dengan sebelumnya.
- [x] **WA4: Runtime dipilah.** Selesai 2026-12-25. Tiga golongan di
  `crates/hex-runtime/src/lib.rs`: modul yang sama di native dan browser,
  modul dengan versi browser di `src/wasm/`, dan modul yang hanya native.
  Satu-satunya dependency di wasm adalah `memchr`. Dua belas program
  (`examples/m1/`, bentuk Elm, `Map`, `i128`, tail call, arena, JSON 5.000
  objek) dengan compiler prototipe dan runtime ini mencetak keluaran yang
  sama dengan native tanpa objek bocor; `hello.hex` 10,2 KB gzip.
  - **`Json.parse` di browser** memakai parser Hex di stdlib, bukan
    `sonic-rs`: perilakunya memang acuan, dan kodenya sudah ada di setiap
    program. 5.000 objek dibaca dan dicetak lagi dalam sekitar 0,1 detik
    di Node. Jadi parser kecil di WA8 tidak perlu dibuat.
  - **`Arena.scope`** menjalankan fungsinya di heap.
  - **Ukuran 32-bit:** jumlah panjang string dihitung dalam 64 bit, supaya
    gabungan lebih dari 4 GB menjadi `out of memory`, bukan meluap.
  - `scripts/linux-check.sh` menjalankan clippy untuk target ini.
- [x] **WA5: Backend LLVM untuk wasm32.** Selesai 2026-12-25.
  `Target::browser()` dipakai `llvm.rs` seperti target lain; `--target`
  belum menerimanya (WA6). Program yang lebarnya tidak cocok dengan
  target ditolak dengan error.
  - **Tail call dijamin** (lihat "Konvensi panggilan" di atas). Program uji
    prototipe tidak menangkap masalahnya karena LLVM mengubahnya menjadi
    loop; `tests/wasm/tails.hex` tidak bisa diubah begitu.
  - **Hasil lebih dari satu nilai wasm** (`i128`, dan hasil banyak nilai
    dari D309) ditulis ke tempat yang diberikan pemanggil, dan tail call
    meneruskan tempat itu. ABI `multivalue` LLVM tidak dipakai: fungsi
    128-bit bawaan Rust seperti `__multi3` memakai ABI yang lama.
  - **Test** (`crates/hex-codegen/tests/wasm.rs`) menjalankan program di
    Node 22 ke atas, dengan `rust-lld --fatal-warnings`: `examples/m1/`,
    setiap jenis nilai, tail call, panic, dan program yang dibagi beberapa
    unit. Tanpa Node atau target Rust-nya test itu dilewati, kecuali
    `HEX_REQUIRE_WASM=1`, seperti di image Linux.
  - Keluaran native 145 program (dua backend, dan objek untuk dua target lain)
    sama persis dengan sebelumnya.
- [x] **WA6: `hex build --target wasm32-browser`.** Selesai 2026-12-26
  (D394). `hex build --release --target wasm32-browser` menulis
  `<nama>.wasm` dan `<nama>.js`; `examples/m1/` mencetak yang sama dengan
  native di Node (`crates/hex-cli/tests/browser.rs`), dan jalan di Chrome
  158. `hello` 24 KB, 10,2 KB gzip.
  - `scripts/runtimes.sh`, arsip rilis dan kedua penginstal membawa runtime
    `runtimes/wasm32-browser/`. `hex` dari arsip macOS sudah dicoba
    membangun program web; test-nya juga lolos di Linux arm64.
  - Paket dengan `[native]` ditolak dengan pesan sampai WA9.
- [x] **WA7: Error untuk yang tidak ada di browser.** Selesai 2026-12-26.
  Pesannya menunjuk baris program, bukan stdlib, dan hanya untuk yang
  dicapai dari `main`. Daftarnya di `crates/hex-codegen/src/lower/browser.rs`;
  `tests/browser.rs` gagal kalau ada fungsi runtime yang belum
  digolongkan.
- [x] **WA8: Sisa `lib/core`:** waktu, tanggal, acak dan `Log`. Selesai
  2026-12-26. `Math`, `Char` dan `Bytes` sudah jalan sejak WA4.
  - **Fungsi yang diimpor** dari `<nama>.js`: jam, jam monoton, byte acak,
    dan zona waktu dari `Intl`. Yang tidak dipakai program tidak ikut.
  - **Kode bersama** native dan browser: `calendar.rs`, `random.rs` dan
    `logline.rs`, jadi bentuk teksnya satu.
  - **Elemen array objek** di `hex-ffi` sebesar pointer, seperti yang dibuat
    compiler; di wasm32 itu 4 byte, bukan 8.
  - **Test** membandingkan native dan Node di empat zona waktu, termasuk
    sebelum 1900 dan jam yang dilewati atau berulang.
  - **Belum ada di browser:** `Regex`, `Toml`, `Markdown`, `Compress`, `Jwt`,
    dan hash, tanda tangan dan enkripsi `Crypto`. Memakainya adalah error
    build di baris program.
- [x] **WA9: Crate `[native]` untuk wasm,** dengan JavaScript paket,
  library jadi, dan closure di `#[export]`. Selesai 2026-12-26.
  - **`Callback<T>`, `bool` dan `()`** di `hex-ffi`, di semua target.
    Compiler mengirim closure beserta fungsi C yang memanggilnya; nilainya
    lewat di dalam satu objek, jadi satu fungsi runtime cukup untuk semua
    tipe.
  - **Di native,** task yang sedang dipanggil balik tetap di thread-nya
    (`task::Pinned`), karena frame Rust di bawahnya bisa memegang kunci milik
    thread itu. Kalau fungsinya menunggu, worker lain menggantikan.
  - **Panic** dari fungsi Hex melewati frame Rust sebagai panic Rust, lalu
    menjadi panic Hex yang sama, dengan tempatnya.
  - **`js` di `[native]`** disalin menjadi `<nama>.<paket>.js`; fungsi
    `#[no_mangle]` yang diawali nama crate diekspor, dan tidak dipanggil lagi
    sesudah program berakhir.
  - **`hex_ffi::Bytes` disalin** di browser: crate dan runtime bisa dibuat
    oleh Rust yang berbeda, dan masing-masing lalu punya allocator sendiri.
  - **`wasm32-browser` ikut `--native-targets all`.**
- [x] **WA10: Penerimaan.** Selesai 2026-12-26. Program berbentuk Elm dengan tombol, input teks
  dan daftar 1.000 baris jalan di tiga browser; ukuran dijaga test; Linux
  arm64 dan x86-64 menghasilkan modul yang jalan.
  - **`examples/browser/`:** 28,3 KB gzip, dan test gagal di atas 32 KB
    (batas D101 50 KB). Memori tidak bertambah dalam 1.000 event.
  - **Browser (2026-12-26, macOS):** lolos di Chrome 159, Firefox 162 dan
    WebKit macOS dengan `scripts/browsers.mjs`; satu event di daftar 1.000
    baris dijawab dalam sekitar 1 ms atau kurang. Aplikasi Safari sendiri
    dan browser di ponsel belum dicoba.
  - **Linux arm64:** test browser lolos.
  - **Crate dan runtime dari Rust yang berbeda,** seperti pada `hex` yang
    dirilis (runtime dari 1.99.1), tadinya gagal ditaut karena keduanya
    punya `rust_eh_personality`. Sekarang simbol itu lemah di crate, seperti
    di Linux (D379). Diuji dengan 1.99.1 dan 1.101.0: contoh di atas jalan,
    dan menjadi 34,9 KB gzip karena ada dua salinan pustaka standar.
  - **Linux x86-64** (teremulasi): `hex` dari `scripts/release-linux.sh`
    membuat `fib` dan contoh di atas dengan `rust-lld`, tanpa `zig`; kedua
    modulnya jalan di Node. Suite test tidak dijalankan di sana.
- [x] **WA11: Ukuran.** Selesai 2026-12-26 (D395). Contoh `Ui` 158,7 KB
  menjadi 88,7 KB gzip.
- [x] **WA12: Satu perintah untuk server dan program browsernya.** Selesai
  2026-12-26 (D396). `[browser] app = "public"` di `hex.toml` server;
  `hex build` dan `hex dev` membuat `app` lebih dulu.

Urutan: WA1, lalu WA2, lalu WA3 dan WA4 (boleh sejajar), WA5, WA6, dan
sesudahnya WA7 sampai WA9. Test memakai Node, bukan `wasmi` (Damaera,
2026-12-25), jadi tidak ada dependency Rust baru.
