# Rencana M2: server

**Status: selesai** (2026-11-06, T79; disetujui 2026-10-29). Rencana M1 ada di `docs/plan-m1.md`.
T56 selesai di macOS (D37); T56a menambah Linux. Keputusan D22 dan D38–D50
sudah diambil.

Sumber: `CLAUDE.md`, `docs/roadmap.md` (M2), `docs/spec/` dan
`examples/todo-api/`. M2 selesai kalau `examples/todo-api/` jalan persis
seperti ditulis: `hex build` dan `hex dev` jalan di direktori paket, server
menjawab semua permintaan di tabel di bawah, dan `hex test` lolos, di macOS
dan Linux.

Penomoran tugas melanjutkan M1 (T57 dan seterusnya).

## Cara kerja

Sama dengan M1, ditambah dua aturan:

- Satu tugas per kali, berurutan. Satu tugas = satu commit.
- Sebelum commit: `cargo test`, `cargo fmt`, `cargo clippy -- -D warnings` lolos.
- Test parser dan pesan error memakai snapshot (`insta`).
- Pesan error untuk pengguna berbahasa Inggris, menunjuk baris dan kolom, dan
  memberi saran perbaikan kalau ada.
- Fitur di luar spec tidak ditambahkan. Kalau spec ambigu: catat di
  `docs/decisions.md`, lalu tanya.
- Kode runtime yang memakai `unsafe` (stack, pergantian konteks, syscall)
  diberi komentar `SAFETY:` dan diuji dengan test Rust di `hex-runtime`.
- Mulai F2, setiap tugas runtime diuji di macOS dan di Linux lewat Docker
  sebelum commit (D47).

## Keluaran yang diharapkan

`hex dev -- --port 8080` di `examples/todo-api/` mencetak `listening on :8080`.
Lalu, berurutan pada server yang sama:

| Permintaan | Status | Body |
| --- | --- | --- |
| `POST /todos` `{"title": "Write the parser"}` | 201 | `{"id":1,"title":"Write the parser","done":false}` |
| `GET /todos` | 200 | `[{"id":1,"title":"Write the parser","done":false}]` |
| `GET /todos/1` | 200 | `{"id":1,"title":"Write the parser","done":false}` |
| `PATCH /todos/1` `{"done": true}` | 200 | `{"id":1,"title":"Write the parser","done":true}` |
| `GET /todos/abc` | 400 | `{"error":"\"abc\" is not a todo id"}` |
| `GET /todos/42` | 404 | `{"error":"no todo with id 42"}` |
| `POST /todos` `{"title": "   "}` | 422 | `{"error":"title must not be empty"}` |
| `POST /todos` `{title:` | 400 | `{"error":"request body is not valid JSON"}` |
| `POST /todos` `{}` | 400 | `{"error":"unexpected JSON: missing field \"title\" at $"}` |
| `DELETE /todos/1` | 204 | kosong |
| `DELETE /todos/1` | 404 | `{"error":"no todo with id 1"}` |
| `GET /tidak-ada` | 404 | `not found` (teks polos) |
| `PUT /todos/1` | 405 | `method not allowed`, header `allow` |

- Setiap permintaan menghasilkan satu baris log di stderr, misalnya
  `time=... level=INFO msg=request method=GET path=/todos status=200
  duration=1.24ms` (tanpa kutip di `msg`, D58).
- SIGTERM: server berhenti dengan rapi, `main` mengembalikan `Ok()`, exit 0.
- `hex test` di `examples/todo-api/`: mencetak
  `ok    todo-api  4 tests (3 subtests)  ...`, exit 0.
- Format JSON, teks `decodeError`, log dan `hex test` mengikuti D48.

## Keputusan

Sudah diputuskan:

| | Isi | Dipakai di |
| --- | --- | --- |
| D22 | Unwinding dengan landing pad; panic di `Shared.modify` membatalkan perubahan | T67a, T69, T70 |
| D38 | Server HTTP/1.1 sendiri di atas `httparse`; HTTP/2 diputuskan di M5 | T73 |
| D39 | Subset `Flag` dan `@deriving(flags)` masuk M2 | T59 |
| D40 | `HashMap`, `HashSet` dan `Hash` turunan masuk M2 | T58 |
| D41 | Scheduler M:N; RC atomik hanya untuk nilai yang ditandai "dibagi" | T64, T65 |
| D42 | Fungsi `test...` tanpa anotasi: tipe error yang belum terikat menjadi `Error.t` | T76 |
| D43 | Pergantian konteks dengan assembly sendiri, `libc`, io lewat `mio`; io_uring dihapus dari rencana | T62, T66 |
| D44 | Klien HTTP ditunda ke M5 | T73 |
| D45 | Paket dengan `hex.toml`, akar modul `src/` | T57 |
| D46 | Overflow stack: cek stack pointer di awal fungsi, lalu panic biasa | T63, T67a |
| D47 | Linux diuji lewat Docker lokal | T56a dan seterusnya |
| D48 | Teks dan format: JSON, `Show` tipe stdlib baru, jawaban HTTP bawaan dan batasnya, log, `hex test`, nama flag | T59, T60, T72–T76 |
| D49 | API stdlib M2, termasuk `Map` sederhana untuk `Fs.withMemory`; `Test.equal` yang gagal menghentikan test; `Channel.sender`/`Channel.receiver` | T58 dan seterusnya |
| D50 | `Http.router<'e>`; `api.hex` memakai `: Http.router<error>` | T74 |
| D51 | Perbaikan dari review T56a–T59 | T59a |
| D52 | `--` mengakhiri flag; argumen sesudahnya positional | T59a |
| D53 | LSP dasar dimajukan dari M4; `AGENTS.md` menunjuk ke `CLAUDE.md` | — |
| D54 | `[native]` di `hex.toml` "planned for M4"; field tak dikenal tetap error | T59a |
| D55 | Detail `@deriving(json)`: nama fungsi, hanya `int`/`float`, `option` lawan field opsional, bentuk varian | T61 |
| D56 | `Shared`: closure `modify` memberi kembali nilainya, lock plus jalur atomik untuk `int`, tanpa Eq/Ord/Hash | T70 |
| D57 | `Channel.bounded(n)` dengan `n < 1` panic; channel tanpa ruang dibahas bersama `select` | T71 |
| D58 | Kutip di baris `Log` seperti `slog` Go, juga untuk `msg` dan key | T72 |
| D59 | Server: 431 untuk header besar, framing ambigu ditolak 400, `[::]` plus IPv4, batas tulis 30 detik | T73 |

Masih terbuka: D25 (`Fs.open` memakai keyword `open`). Todo-api tidak
memakainya, jadi bisa tetap terbuka selama M2.

D43 mengubah teks overview (Concurrency dan Performance plan). Doc spec perlu
diperbarui dan diekspor ulang ke `docs/spec/`.

## Arsitektur M2

```
hex-cli      hex build / dev / test di direktori paket (hex.toml)
hex-types    signature stdlib M2, @deriving(json, flags), aturan tangkapan task
hex-codegen  titik jatah (D30), landing pad (D22), cek batas stack (D46)
hex-runtime
  task       stack 1 MB virtual + guard page, pergantian konteks (asm)
  sched      M:N work-stealing, satu thread per core, main sebagai task
  io         mio (epoll / kqueue), timer, pool thread untuk Fs
  rc         penanda "dibagi" dan RC atomik untuk nilai yang dibagi (D41)
  http       parser dan koneksi HTTP/1.1 (D38), satu task per request
lib/std      Task, Shared, Channel, Json, Http, Log, Time, Env, Test, HashMap, Flag
```

- Kode yang menunggu io ditulis biasa. Fungsi runtime mencoba syscall
  non-blocking; kalau belum siap, ia mendaftarkan socket ke `mio`, memarkir
  task, dan mencoba lagi saat task dibangunkan.
- `Fs` dari M1 tetap blocking, tetapi dijalankan di pool thread terpisah agar
  scheduler tidak macet (seperti `#[export(blocking)]` di reference §13).
- Request arena, Perceus dan borrow inference tetap di M3. M2 hanya perlu
  benar dan bebas leak, belum cepat.

## Dependency

Disetujui lewat D38 dan D43:

- `libc`: `mmap`/`mprotect` untuk stack, sinyal (SIGTERM, SIGINT). Sudah ada
  di `Cargo.lock` sebagai dependency tidak langsung.
- `mio`: socket non-blocking dan notifikasi kejadian (epoll, kqueue, IOCP).
- `httparse`: parser request HTTP/1.1.
- Untuk benchmark saja (bukan dependency Cargo): Go, dan `wrk` atau `oha`.

## Tugas

### F0. Sisa M1

- [x] **T56a: Penerimaan M1 di Linux** (D37, D47). Image Docker Linux aarch64
  dengan Rust dan `cc`; jalankan `cargo test` dan pemeriksaan T56. Perbaiki
  perbedaan ELF/Mach-O, ABI dan pesan error `Fs`. Skrip untuk menjalankannya
  lagi disimpan di repo, karena dipakai setiap tugas runtime. x86-64 lewat
  emulasi kalau waktunya masih wajar.
  Catatan (Rust 1.99.1, Debian bookworm, gcc 12.2):
  - `scripts/linux.sh` membangun image `scripts/linux.Dockerfile` dan
    menjalankan pemeriksaan di bawah. Tanpa argumen: aarch64. Perintah lain
    diteruskan ke container, misalnya `scripts/linux.sh cargo test -p
    hex-runtime`. x86-64: `scripts/linux.sh --platform linux/amd64`.
  - aarch64 dan x86-64: `cargo fmt --check`, `cargo clippy --all-targets
    -- -D warnings`, dan `cargo test` lolos. Kelima `examples/m1` keluar
    seperti tabel M1, exit 0, `HEX_LEAK_CHECK=1` tanpa kebocoran, debug
    dan `--release`.
  - Objek ELF tertaut, dan pesan `Fs` sama dengan macOS. Di x86-64 Cranelift
    panik pada argumen atau hasil `i128` dengan konvensi C, sampai
    `enable_llvm_abi_extensions` diaktifkan agar cocok dengan `extern "C"`
    di runtime (`hex_show_i128` dan operasi `i128`).

### F1. Paket dan modul tanpa runtime

- [x] **T57: Paket dengan `hex.toml`** (D45). Parser kecil untuk `[package]`
  (`name`, `version`, `hex`). Akar modul `src/`, `main` di `src/main.hex`.
  `hex build`, `hex dev` dan (nanti) `hex test` tanpa argumen di direktori
  paket. Versi `hex` yang tidak dikenal dan `[dependencies]` menjadi error
  yang jelas. Test: snapshot error, build paket kecil di
  `crates/hex-cli/tests/`.
  Catatan: binary paket memakai `name` (`./todo-api` untuk paket
  `todo-api`, supaya `src/main.hex` tidak menjadi `./main`). `hex build
  file.hex` tidak membaca `hex.toml`.
- [x] **T58: `Hash`, `HashMap` dan `Map`** (D40, D49). Codegen `Hash`
  turunan untuk semua tipe yang punya `Eq`. Float mengikuti `Eq`-nya
  (SameValueZero): `0.0` dan `-0.0` sama hash-nya, begitu juga semua NaN.
  `HashMap` dan `HashSet` dengan API dari D49, ditulis sebagian besar dalam
  Hex, berubah di tempat lewat `let mut` dan field `mut` (D9). `Map` persisten
  sebagai array terurut. Test: e2e, leak check, perilaku copy-on-write.
  Catatan: `hash` di prelude memakai kunci acak per proses. `HashMap.set`,
  `HashMap.remove`, `HashSet.add` dan `HashSet.remove` ditulis tanpa badan;
  compiler memanggil `update`, `without`, `included` dan `excluded`, lalu
  menulis hasilnya kembali ke tempat pemanggil, jadi nilai yang dibagi
  disalin dulu. Urutan `keys`, `values`, `toArray` dan `Show` adalah urutan
  sisipan. `Eq` tidak bergantung pada urutan. `Show` mengikuti D48
  (`HashMap.fromArray(...)`, `HashSet.fromArray(...)`,
  `Map.fromArray(...)`). `Map` adalah array terurut; `for` pada alias
  `opaque` di file sendiri melihat representasinya (D29).
- [x] **T59: `Flag` dan `@deriving(flags)`** (subset D39). `Flag.parse(args,
  ~defaults)` untuk record; error dengan pesan yang menyebut flag-nya.
  Test: snapshot pesan error, e2e dengan `main.hex` todo-api tanpa server.
  Catatan: field yang diterima `int`, `float`, `bool`, `string`, dan
  `option` dari itu (termasuk field opsional). `maxConn` menjadi
  `--max-conn`. `bool` lewat `--verbose` atau `--verbose=false`. `--help`
  adalah `UnknownFlag`. Parser-nya dihasilkan compiler; `Flag.pieces`
  hanya memecah argumen. `~defaults` boleh ditinggal, dan flag wajib yang
  tidak ada menjadi `MissingFlag`.
- [x] **T59a: Perbaikan dari review T56a–T59** (D51). Tipe yang memuat
  fungsi tidak punya `Eq`/`Ord`/`Hash`; `--offset -5`; `Flag.parse` yang
  tidak dipanggil langsung atau dengan `'a` generik menjadi error di baris
  pemanggil; error jelas kalau nama binary dipakai direktori;
  `HashMap.remove` tanpa membangun ulang. Test: snapshot `check`, e2e flags
  dan HashMap, test paket. Lalu D52 (`--` mengakhiri flag) dan D54
  (`[native]` planned for M4).
- [x] **T60: `Json`.** `Json.t`, `parse`, `print` (format D48), konstruktor
  (`object`, `array`, `string`, ...), `Json.decodeError`. Angka mengikuti
  tabel deriving di reference §8 (`i128`/`u128` sebagai string, NaN sebagai
  `null`). Test: korpus JSONTestSuite yang relevan, fuzz parse/print.
  Catatan: ditulis dalam Hex di `lib/std/json.hex`; `Json.t` adalah alias
  opaque dari varian privat, dan `decodeError` ada di modul `Json` (seperti
  `Json.decodeError` di todo-api). Show memakai `Json.text` dan
  `Json.errorText`. Dua intrinsik internal mengubah `char` ke kode dan
  sebaliknya. Korpus ditulis sendiri di e2e (tanpa mengunduh JSONTestSuite),
  ditambah fuzz 600 input yang tetap dari seed. Angka di luar jangkauan
  `float` (`1e400`) menjadi tak hingga, lalu dicetak `null`. `Eq` pada
  `Json.t` membandingkan urutan key.
- [x] **T61: `@deriving(json)`.** `toJson`/`fromJson`, dan
  `createFromJson`/`patchFromJson` untuk tipe selain `t`. Field opsional,
  varian dengan dan tanpa payload, `@json.case`, `@json.key`, `@json.skip`,
  `@json.default`, `@json.string`. Error compile kalau tipe field tidak
  mendukung JSON. Test: snapshot error, round-trip, `todo.hex`.
  Catatan: type checker (`check/json.rs`) memeriksa bentuk JSON tiap field
  dan atribut, lalu memberi tipe ke fungsi yang dideklarasikan resolver.
  Codegen (`lower/json.rs`) menulis satu writer dan reader per tipe; isinya
  hanya membongkar dan membangun nilai, sedangkan pencarian key, path dan
  error ada di fungsi privat `std/json.hex`. Atribut field ikut tersalin
  lewat type spread (D28). Detail yang tidak disebut spec ada di D55, termasuk
  angka selain `int`/`float` yang ditunda.

### F2. Runtime green thread

- [x] **T62: Stack dan pergantian konteks** (D43). Stack 1 MB virtual dengan
  guard page, pergantian konteks dalam assembly untuk x86-64 dan aarch64,
  spawn dan yield di satu thread. Test: test Rust di `hex-runtime`, ribuan
  task idle.
  Catatan: `hex-runtime/src/task.rs`. `Stack` memetakan 1 MB dengan `mmap`
  ditambah satu guard page (`MAP_NORESERVE` di Linux); `Stack::limit` untuk
  cek D46. `hex_switch` adalah fungsi naked untuk x86-64 (rbx, rbp, r12–r15,
  MXCSR, control word x87) dan aarch64 (x19–x29, lr, d8–d15; x18 tidak
  disentuh). `Local` menjalankan task bergiliran di satu thread, dengan
  `spawn` dan `yield_now`; panic Rust di task ditangkap supaya tidak
  melewati trampoline. Test di `tests/task.rs`, termasuk 5000 task dan
  overflow yang mengenai guard page (proses anak mati karena SIGSEGV/SIGBUS);
  lolos di macOS aarch64 dan Linux aarch64 serta x86-64 (Docker).
- [x] **T63: Task di codegen.** `main` berjalan sebagai task. Titik jatah di
  header loop dan awal fungsi (D30), cek batas stack (D46). Test: rekursi
  dalam muat, rekursi tanpa batas menjadi `panic: stack overflow` (exit 101).
  Catatan: region tiap task sejajar 2 MB: header task (jatah), guard page
  64 KB, lalu stack 1 MB (`task.rs`). Kode hasil compile mencari header dan
  batas stack dari stack pointer saja (`sp & ~(2 MB - 1)`), tanpa
  thread-local, jadi tetap benar saat task berpindah thread di T64. Fungsi
  yang masuk dengan sisa stack kurang dari 64 KB memanggil
  `hex_stack_overflow`; jatah 20 000 habis memanggil `hex_preempt`. Pesan
  `stack overflow` belum menyebut lokasi. Unwinding (D22) dipisah menjadi
  T67a, karena panic di task selain `main` baru bisa terjadi lewat
  `Task.spawn`; panic di `main` tetap keluar dengan 101 (D7). Test "loop
  panjang tidak menahan task lain" pindah ke T68.
- [x] **T64: Scheduler M:N** (D41). Satu thread per core, antrean per thread,
  work stealing, parkir dan bangunkan. Console aman dipakai dari banyak thread
  (D36 tetap berlaku). Test: stress test Rust, e2e banyak task.
  Catatan: `hex-runtime/src/sched.rs`. Satu worker per core (thread utama
  ikut jadi worker), antrean per worker, injector untuk task yang
  dibangunkan, stealing dari belakang antrean worker lain, dan worker tidur
  di condvar saat tidak ada pekerjaan. `park` dan `Waker::wake` (dari task
  atau thread mana pun) memakai state atomik per task, sehingga wake sebelum
  park tidak hilang. `run` selesai saat semua task selesai; task yang park
  selamanya membuatnya menunggu (deteksi deadlock belum ada). `hex_start`
  menjalankan `main` sebagai task pertama. Drop function dan `hex_main`
  (konvensi C) tanpa titik jatah, karena antrean drop di `hex_dec` per
  thread; `fs.hex` membaca status tepat setelah `read`/`write` karena
  alasan yang sama. Test Rust di `tests/sched.rs`; test e2e banyak task
  menunggu `Task` (T68).
- [x] **T65: RC lintas thread** (D41). Nilai diberi penanda saat dibagi
  (`Shared.make`, `Channel.send`, tangkapan task); inc/dec memeriksa penanda.
  Test: stress test, leak check, ThreadSanitizer di Linux.
  Catatan: `hex_share` (object.rs) menyalakan bit `SHARED` di count objek
  dan semua yang dicapainya; setelah itu `hex_inc`/`hex_dec` memakai operasi
  atomik (seperti `Arc`), dan count objek lain tetap biasa. Fungsi drop kini
  punya mode kedua: `RELEASE` melepas field, `SHARE` meneruskan `hex_share`
  ke setiap field objek, jadi penelusuran tidak butuh info layout baru;
  slice meneruskannya ke array pemilik buffernya. Seperti Lean 4, objek
  shared tidak pernah unik, sehingga copy-on-write selalu menyalinnya. Ini
  berarti `Shared.modify` di T70 akan menyalin lapisan luar nilai, bukan
  mengubahnya di tempat; optimasinya di M3. Pemanggil `hex_share`
  (`Shared.make`, `Channel.send`, tangkapan task) datang di T68–T71.
  ThreadSanitizer belum dijalankan: butuh Rust nightly, sedangkan image
  Docker memakai 1.99.1 stable. Sebagai gantinya, stress test di
  `tests/share.rs` terbukti gagal (5 dari 5) saat jalur atomik sengaja
  dibuat non-atomik.
- [x] **T66: io dan timer** (D43). Socket non-blocking lewat `mio`, timer
  untuk `Task.sleep` dan timeout, pool thread untuk `Fs` blocking. Test: test
  Rust di macOS dan Linux, e2e `Task.sleep`.
  Catatan: `reactor.rs` menjalankan `mio::Poll` dan heap timer di satu
  thread reactor; task yang menunggu socket atau waktu mendaftarkan
  `Waker`-nya lalu park. Kesiapan yang datang lebih dulu diingat, jadi
  tidak hilang (mio edge-triggered). `blocking.rs` adalah pool 16 thread
  untuk panggilan blocking; panic di sana diteruskan ke task. `Fs.read` dan
  `Fs.write` kini lewat pool. `hex_task_sleep` sudah ada di runtime; e2e
  `Task.sleep` pindah ke T69, karena modul `Task` baru dibuat di T68. Test
  Rust di `tests/io.rs` (50 sleep bersamaan, urutan timer, server echo
  dengan 20 klien, pool tidak menahan worker) lolos di macOS (kqueue) dan
  Linux aarch64/x86-64 (epoll).

### F3. Task, Shared, Channel

- [x] **T67: Aturan tangkapan task di type checker.** Closure yang dijalankan
  task lain hanya boleh menangkap nilai immutable, `Shared` dan channel;
  `let mut` tidak boleh menyeberang (reference §12). Pesan error menunjuk
  variabelnya dan menyarankan `Shared`. Test: snapshot error.
  Catatan: dasarnya sudah ada sejak M1 di `hex-types/src/escape.rs` (D10):
  parameter `Task.both`/`map`/`timeout`/`isolate`/`spawn` ditandai
  "jalan di task lain", dan mengubah `let mut` (termasuk parameter `mut`,
  lewat indeks, field, atau `Array.push`) di closure itu adalah error.
  T67 menambah: fungsi buatan pengguna yang meneruskan parameternya ke task,
  langsung atau lewat closure (`let inBackground = (s, f) =>
  s->Task.spawn(f)`), kini dilaporkan sebagai "runs this closure on another
  task", menunjuk tempat ia diteruskan, dan menyarankan `Shared`. Membaca
  `let mut` di closure task boleh: closure menangkap nilainya saat dibuat
  (reference §4 dan §5), dan nilai itu immutable. `Task.scope` menjalankan
  closure-nya di task yang sama, jadi boleh mengubah `let mut`. Test:
  snapshot `task_closures_capture_no_let_mut`. Tanda di signature `Task`
  pindah dari `LATER_MODULES` ke `@onTask(n)` di `lib/std` saat modulnya dibuat di T68.
- [x] **T67a: Unwinding saat panic** (D22). Panic hanya menghentikan task-nya:
  landing pad (`try_call` di Cranelift, atau tabel sendiri) menurunkan RC
  nilai yang masih hidup sampai batas task, lalu task berakhir. Panic di
  `main` tetap keluar dengan 101 (D7). Status `try_call` di Cranelift 0.137
  dicek dulu (D22). Test: leak check setelah panic di task, panic saat
  unwinding mengakhiri proses dengan 101.
  Catatan: `try_call` di Cranelift 0.137 sudah lengkap (dipakai Wasmtime).
  Dengan callee berkonvensi `tail`, semua register dianggap rusak setelah
  exception, jadi unwinder cukup memulihkan SP, FP dan PC.
  - **IR:** `rc::insert` menaruh `on panic dec ...` sebelum setiap pernyataan
    yang bisa panic: panggilan, `panic`, dan aritmetika integer yang dicek.
    Isinya variabel yang hidup sesudahnya ditambah yang dipinjam untuk
    terakhir kalinya. Argumen yang diambil alih menjadi urusan callee.
    `Function.entry_cleanup` berisi parameter objek, untuk `stack overflow`
    di awal fungsi.
  - **Backend:** di titik panic, kode mencatat pesan (`hex_panic*` dan
    `hex_stack_overflow` kini kembali normal), melepas objeknya, lalu
    memanggil `hex_unwind`. Panggilan ke fungsi Hex saat fungsi memegang
    objek menjadi `try_call` dengan landing pad yang melepasnya dan
    melanjutkan unwind. `hex_code_table` mencatat setiap fungsi (alamat dan
    ukuran) dan landing pad-nya (alamat kembali, pad, jarak FP ke SP), lalu
    diberikan C `main` ke `hex_start`. Fungsi drop tidak lagi punya cek
    stack: ia tidak bersarang dalam, dan tidak boleh panic saat unwind.
  - **Runtime:** `hex-runtime/src/unwind.rs` berisi `hex_unwind` (assembly)
    yang menelusuri rantai frame pointer. Frame dengan pad dilanjutkan di
    pad-nya, dan frame Hex tanpa pad dilewati. Penelusuran berhenti di
    `hex_enter`, stub assembly yang menyimpan register callee-saved dan
    dicatat di `TaskHeader.entry`. `unwind::enter` lalu mengembalikan `None`.
    Pesan panic disimpan di `TaskHeader.failure`. Panic kedua saat unwind,
    atau panic di kode Hex yang dipanggil runtime tanpa `enter`,
    mengakhiri proses dengan 101.
  - **`main`:** `hex_start` menjalankan `hex_main` lewat `enter`. Setelah
    unwind, `hex_release_globals` (fungsi baru, juga dipanggil di akhir
    `hex_main`) melepas nilai top-level yang sudah terisi, pesan ditulis,
    lalu leak check jalan dan status 101.
  - **Test:** e2e `a_panic_unwinds_and_releases_what_each_frame_holds`
    (panic, pembagian nol, overflow, stack overflow, indeks di luar batas,
    panic di closure `Array.map`) dan
    `a_panic_while_computing_top_level_values_releases_those_set`, semuanya
    dengan leak check. Semua test panic e2e yang lama kini juga lolos leak
    check. Dengan pelepasan di landing pad dimatikan, leak check melaporkan
    4 sampai 11.155 objek. Test runtime `tests/unwind.rs`: `enter` biasa,
    panic kedua saat unwind, dan panic di luar kode Hex. Panic di task
    selain `main` diuji di T68, setelah `Task.spawn` ada; T68 menjalankan
    closure task lewat `unwind::enter` juga.
- [x] **T68: `Task`.** `scope`/`spawn`, `both`, `map` (hasil berurutan),
  kegagalan dan pembatalan merambat ke saudara, `Task.scope` melepas
  closure-nya sebelum menunggu (D31). Test: e2e contoh reference §12; loop
  panjang tanpa io tidak menahan task lain (titik jatah T63).
  Catatan:
  - **Stdlib:** `lib/std/task.hex` ditulis dalam Hex di atas empat fungsi
    tanpa body: `runScope`, `spawnRaw`, `awaitRaw` dan `rethrow`. Setiap
    closure dibungkus supaya mengembalikan `outcome<'a> = Failed | Done('a)`,
    yaitu objek heap apa pun tipe nilainya. `both` dan `map` adalah `scope`
    yang menjalankan setiap fungsi di task anak lalu menunggu hasilnya
    berurutan. `@onTask` kini juga dibaca pada fungsi stdlib yang punya
    body, dan `Task.*` dihapus dari `LATER_MODULES`.
  - **Runtime (`hex-runtime/src/scope.rs`):** scope bernomor disimpan di
    tabel selama terbuka, sehingga `Task.spawn` pada scope yang sudah
    selesai menjadi panic, bukan use-after-free. `hex_task_scope`
    menjalankan closure lewat `unwind::enter`, yang kini menerima dua
    argumen dan boleh bersarang. Setelah itu ia menunggu semua task anak,
    melepas hasil yang tidak diambil, lalu memberi `Done` atau `Failed`
    (objek statis bertag 0). Saat `Failed`, panic task anak atau closure
    ditaruh di header task, dan `rethrow` (IR `Stmt::Unwind`) melanjutkan
    unwind dengannya. `hex_task_spawn` membagi (`hex_share`) closure
    sebelum task baru jalan. `hex_task_await` langsung memberi `Failed`
    begitu ada saudara yang panic. Panic menandai scope "dibatalkan", dan
    tanda itu diwarisi scope di dalamnya (`scope::cancelled()`). Titik yang
    berhenti saat dibatalkan dipasang di T69; sampai itu, task yang
    dibatalkan jalan sampai selesai dan scope menunggunya.
  - **Compiler:** `hex_task_scope` dan `hex_task_spawn` ada di
    `ir::TAKES_OVER`: argumen objeknya diambil alih, bukan dipinjam,
    sehingga closure scope dilepas sebelum menunggu (D31). Runtime
    memanggil closure lewat dua fungsi berkonvensi C buatan compiler,
    `task caller` dan `scope caller`, yang alamatnya diberikan di setiap
    panggilan.
  - **`HEX_WORKERS`:** variabel lingkungan baru yang mengatur jumlah worker
    (bawaannya satu per core), untuk test scheduler. Dengan banyak worker,
    loop panjang di satu task tidak bisa dibuktikan bebas menahan task
    lain, karena worker yang menganggur langsung mencuri task itu.
  - **Test:** e2e `tasks_run_at_the_same_time` (contoh §12 tanpa `Channel`,
    dan 500 `map` bersarang), `a_panic_in_a_task_fails_its_scope` (`map`,
    `both`, `spawn`, panic di closure scope, bersarang; leak check bersih),
    `a_kept_scope_cannot_start_tasks`,
    `a_long_loop_does_not_hold_up_other_tasks` (`HEX_WORKERS=1`; gagal kalau
    titik jatah dimatikan), dan snapshot IR
    `task_scope_takes_over_its_closure`. Skenario panic lolos 40 kali dengan
    worker bawaan, dan 15 kali dengan 1 dan 2 worker. Contoh `Channel` dari
    §12, yang membuktikan D31, menunggu T71. Kasus `Task.timeout` di
    snapshot T67 dihapus dan kembali di T69.
- [x] **T69: `Task.timeout`, `sleep`, `isolate`.** Pembatalan di io dan titik
  jatah. `isolate` mengubah panic menjadi `Error(panic)` dengan
  `panic.message`. Test: e2e (termasuk `Task.sleep`, yang memakai
  `hex_task_sleep` dari T66), leak check setelah pembatalan.
  Catatan:
  - **API (D49):** `timeout(~ms, f)` → `result<'a, taskError>`, dengan
    `type taskError = Timeout` di prelude; `sleep(~ms)`; `isolate(f)` →
    `result<'a, Task.panic>`, dengan `Task.panic = {message: string}`.
    Ketiganya ditulis dalam Hex di `lib/std/task.hex`. Tipe fungsi berlabel
    tidak diperlukan, karena fungsi yang punya badan memakai parameter
    berlabel biasa.
  - **Pembatalan:**
    - Membatalkan scope juga membatalkan scope di dalamnya, dan
      membangunkan task-nya yang sedang menunggu.
    - Task yang dibatalkan berhenti di titik suspensi berikutnya: titik
      jatah (D30), `Task.sleep`, menunggu scope, dan setelah panggilan
      `Fs`. Lalu ia di-unwind seperti panic, tanpa pesan.
    - Closure `Task.scope` sendiri kini ikut dibatalkan saat task anaknya
      panic. Header task menunjuk scope kode yang sedang jalan.
    - Runtime memberi tahu kode lewat nilai kembali `hex_preempt`,
      `hex_task_sleep` dan `hex_task_cancelled`. Header tidak menyimpan
      tanda pembatalan, jadi `failure` yang null berarti task sedang
      dibatalkan.
  - **`Task.timeout`:** closure-nya jalan di task yang sama, dalam scope
    sendiri yang dibatalkan oleh alarm reactor (`reactor::after`).
    `outcome` mendapat `TimedOut` (tag 2). Aturan tangkapan T67 tetap
    berlaku untuk closure-nya (`@onTask(0)`), supaya implementasinya bisa
    pindah ke task lain tanpa mengubah bahasa.
  - **`Task.isolate`:** task sendiri di scope sendiri. Pembatalan dari luar
    diteruskan, bukan diubah menjadi `Error`. Panic kini menyimpan pesan
    dan teksnya terpisah (`panic::Failure`).
  - **IR:** `Stmt::Loop` mendapat `held`, yaitu objek yang dipegang di awal
    setiap putaran, diisi oleh `rc::insert` dan dicetak
    `loop, on cancel dec ...`. Titik jatah di awal fungsi memakai
    `entry_cleanup`.
  - **Perbaikan T68:** `finish` kini membangunkan task scope sambil
    memegang lock-nya. Sebelumnya task scope bisa sudah selesai saat
    dibangunkan.
  - **Perbaikan T64:** worker hanya mengambil dari injector kalau antreannya
    sendiri kosong. Akibatnya, dengan satu worker, task yang dibangunkan
    reactor tidak pernah jalan selama task lain terus menyerah di titik
    jatah. Kini setiap pengambilan ke-61 melihat injector dulu, seperti Go.
    Test Rust: `a_woken_task_runs_while_another_keeps_yielding`.
  - **Belum:** `Fs` tidak bisa dihentikan di tengah panggilan; pembatalan
    berlaku setelah panggilannya kembali. Socket (T73) dan channel (T71)
    akan menunggu lewat `scope::park_until` supaya ikut terbangun.
  - **Test:**
    - e2e `timeout_sleep_and_isolate`: urutan sleep, timeout lolos dan
      habis, dan `isolate` untuk indeks, stack overflow dan `panic`.
    - e2e `cancelled_tasks_stop_and_release_what_they_hold`: loop panjang,
      sleep, task di dalam timeout, `isolate` dan timeout bersarang,
      saudara yang panic, serta closure scope. Setiap kasus jalan dengan
      worker bawaan dan dengan `HEX_WORKERS=1`, selesai di bawah 3 detik,
      dan leak check-nya bersih.
    - Stress: delapan skenario pembatalan, masing-masing 20 kali dengan
      worker bawaan, 1 worker dan 2 worker (480 run), tanpa gagal.
    - Test e2e itu gagal kalau `hex_preempt` mengabaikan pembatalan, kalau
      titik jatah tidak melepas `held`, atau kalau sleep tidak terbangun.
    - Test Rust `alarms_run_their_action_unless_stopped`.
    - Kasus `Task.timeout` dan `Task.isolate` kembali ke snapshot T67.
- [x] **T70: `Shared`.** `make`, `get` (snapshot, tidak pernah menunggu),
  `update`, `modify` dengan parameter `mut`; angka lewat instruksi atomik,
  nilai besar lewat lock internal singkat; panic di `modify` membatalkan
  perubahan (D22). Test: stress test, `store.hex` dari todo-api.
  Catatan: stdlib di `lib/std/shared.hex`, runtime di
  `hex-runtime/src/shared.rs`. Cell adalah objek runtime yang menyimpan
  satu word: bit angka, `bool` atau `char`, atau sebuah objek yang dibagi
  (D41) sebelum masuk. Cell sendiri dibagi sejak dibuat.
  - **Membaca:** angka cukup satu load atomik. Untuk objek, pembaca
    menghitung dirinya di salah satu dari dua penghitung menurut epoch cell.
    Penulis mengganti objek, memajukan epoch, lalu menunggu pembaca epoch
    lama (beberapa instruksi) sebelum melepas objek lama. Pembaca tidak
    pernah menunggu penulis.
  - **Mengubah:** `update` dan `modify` memegang lock, berupa antrean task
    yang park. Lock diserahkan langsung ke task berikutnya secara FIFO, dan
    pembatalan (T69) membangunkan task yang menunggu. Lock dipegang lewat
    objek guard, jadi panic di `f` melepas guard saat unwinding, dan cell
    tetap berisi nilai lama (D22). `f` bekerja pada snapshot yang dibagi,
    sehingga perubahannya menyalin lapisan luar (lihat T65; optimasinya di
    M3). `return` atau `?` di closure `modify` adalah return biasa, jadi
    perubahan sebelumnya tetap disimpan.
  - **Closure `modify` (D56):** ditulis di tempat dengan parameter `mut`.
    Type checker mencatat span-nya (`@givesBack(1)`), dan codegen membuat
    closure itu mengembalikan pasangan (hasil, nilai terakhir parameter) di
    setiap return (`Builder::return_`). Nilai fungsi, atau closure tanpa
    `mut`, menjadi error dengan saran.
  - **Jalur atomik (D56):** `update(s, n => n + e)`, `e + n` dan `n - e`
    pada `int`, dengan `e` literal atau variabel, menjadi
    compare-and-swap. Overflow tidak mengubah apa-apa, lalu `+` di kode
    panic seperti biasa, di kolom operatornya. Penambahan tidak boleh
    mendarat di tengah `f` milik update lain, jadi ia mendaftar dulu di
    state cell. Update yang memegang lock memberi tanda `UPDATING` dan
    menunggu penambahan yang sedang berjalan; penambahan yang melihat tanda
    itu memakai `update` stdlib. Jadi biayanya tiga operasi atomik, bukan
    satu instruksi seperti tertulis di §12; satu instruksi hanya mungkin
    kalau tidak ada update lain pada `Shared` yang sama.
  - **Eq, Ord, Hash** tidak ada (D56): `cell` di Hex memuat fungsi, jadi
    tidak bisa dibandingkan. Error-nya menyarankan `Shared.get`, juga untuk
    record yang memuat `Shared`. Show-nya `<Shared>` (D48).
  - **Belum:** `Shared` dari `f32`, `i128` dan `u128` (error "cannot be
    compiled yet", "comes with M3").
  - **Perbaikan T64 (scheduler):** wake bisa hilang. Saat sinyal lama
    `NOTIFIED` masih ada, `park` menghapusnya dengan store biasa lalu
    membaca flag-nya, sedangkan `wake` hanya membaca status, melihat
    `NOTIFIED`, lalu berhenti. Dengan Acquire/Release saja, kedua sisi bisa
    melihat nilai lama (pola store-buffer; di Apple silicon load Acquire
    memakai `LDAPR`), dan task park selamanya. Sekarang setiap perubahan
    status adalah read-modify-write: `swap` di `park` dan `leave`, dan
    `wake` menulis ulang `NOTIFIED`. Ketahuan dari stress test lock
    `Shared`: macet 15 dari 40 run sebelum perbaikan, 0 dari 40 sesudahnya.
  - **Perbaikan T65 dan T68:** nilai top-level berupa objek tidak dibagi,
    jadi hitungannya berubah non-atomik dari banyak thread. Program yang
    membaca array top-level dari `Task.map` rusak di 20 dari 20 run (bocor,
    crash, keluaran kosong). Sekarang `init` membagi setiap global objek.
  - **Test:**
    - unit test runtime dan `tests/shared.rs`: objek yang diracuni saat
      dilepas tidak pernah sampai ke pembaca. Test ini terbukti crash kalau
      penulis tidak menunggu pembaca.
    - stress penambahan lawan update dengan pengawas waktu: menangkap wake
      yang hilang di 3 dari 10 run kode lama.
    - snapshot error type checker dan IR jalur atomik.
    - e2e semua jenis nilai; banyak task dengan invarian yang tidak pernah
      rusak; panic dan timeout membatalkan perubahan; timeout saat
      menunggu lock. E2e ini terbukti gagal kalau tanda `UPDATING`
      diabaikan.
    - `store.hex` todo-api apa adanya, dipakai 100 task.
    - Stress 100 run dengan 1, 2, 4 dan semua worker: 0 gagal.
- [x] **T71: `Channel`.** `bounded(n)`, `send` menunggu saat penuh,
  `for x in rx` berakhir saat sender terakhir dilepas (D31). Test: e2e
  contoh reference §12.
  Catatan: stdlib di `lib/std/channel.hex`, runtime di
  `hex-runtime/src/channel.rs`.
  - **Ujung channel:** `bounded` membuat dua objek runtime,
    `Channel.sender<'a>` dan `Channel.receiver<'a>` (D49), yang berbagi satu
    antrean. Salinan sebuah ujung adalah referensi ke objek yang sama.
    Begitu referensi terakhir ke sender dilepas (D31), channel tertutup:
    receiver mengambil sisa nilainya, lalu `for` berakhir. Kalau receiver
    sudah dilepas, `send` membuang nilainya (D49). Sisa nilai di channel
    dilepas saat kedua ujungnya hilang.
  - **Nilai:** disimpan sebagai word, seperti cell `Shared`. Objek dibagi
    saat dikirim, tidak disalin. Setiap nilai sampai ke satu receiver,
    dengan urutan kirim dari tiap pengirim.
  - **Menunggu:** pengirim park saat channel penuh, dan penerima park saat
    kosong. Keduanya menunggu lewat `scope::park_until`, jadi pembatalan
    (T69) menghentikannya. Penerima yang panic membatalkan pengirim yang
    sedang menunggu tempat.
  - **`for x in rx`:** type checker memberi `x` tipe nilai channel. Codegen
    memanggil `Channel.receive` (privat, memberi `option`) di setiap
    putaran dan berhenti di `None`. `receive` membaca status `take` per
    thread tepat setelah panggilan, seperti `Fs`.
  - **Eq, Ord, Hash** tidak ada, seperti `Shared` (D56), juga untuk record
    yang memuat ujung channel. Show-nya `<Channel.sender>` dan
    `<Channel.receiver>`.
  - **`bounded(n)` dengan `n < 1`** panic (D57); channel tanpa ruang
    seperti di Go tidak dibuat. Lokasi
    panic-nya menunjuk ke `std/channel.hex`, seperti panic stdlib lain.
  - **Belum:** `select` (§12: versi berikutnya); channel `f32`, `i128`
    dan `u128` (M3, seperti `Shared`).
  - **Test:**
    - unit test runtime, dan `tests/channel.rs` dengan pengawas waktu:
      4 pengirim dan 3 penerima, setiap nilai tepat sekali dan urut;
      penerima yang menunggu dibangunkan saat sender dilepas. Test ini
      terbukti gagal kalau wake saat nilai masuk, atau saat channel
      ditutup, dihapus.
    - snapshot error type checker dan IR `for x in rx`.
    - e2e contoh §12 apa adanya (dengan semua worker dan 1 worker), dan
      skenario lain: banyak pengirim dan penerima, tuple dan float, kirim
      tanpa receiver, sisa nilai (leak check), timeout saat kosong dan
      penuh, panic yang membatalkan pengirim, `bounded(0)`.
    - stress 200 run dengan 1, 2, 4 dan semua worker: 0 gagal.

### F4. Stdlib server

- [x] **T72: `Log`, `Time`, `Duration`, `Env`** dengan API dari D49: level dan
  field log dalam format D48, `Time.now`, `Time.since`,
  `Duration.seconds`, `Env.get`. Test: e2e, snapshot format log.
  Catatan: stdlib di `lib/std/{log,time,duration,env}.hex`, runtime di
  `hex-runtime/src/{log,clock,env}.rs`.
  - **`Log.info`, `warn`, `error`** menerima `(msg, ~fields=?)`. Setiap entri
    satu baris ke stderr, ditulis dalam satu kali tulis, sehingga baris dari
    task di thread berbeda tidak tercampur. stdout di-flush dulu.
    Formatnya
    `time=2026-11-05T09:08:00.457Z level=INFO msg=request method=GET`.
  - **Kutip (D58):** key dan nilai, termasuk `msg`, dikutip dengan escape
    JSON hanya kalau kosong atau berisi spasi, `"`, `=`, atau karakter
    kontrol, seperti `slog`. Backslash saja tidak perlu kutip.
  - **`Time.t`:** `{mono, wall}` dalam nanodetik, opaque. `mono` di depan,
    jadi Eq, Ord dan Hash turunan mengikuti jam monotonic (D49).
    `Time.since` mengurangkan jam monotonic. Show-nya RFC 3339 UTC dengan
    milidetik (D48).
  - **`Duration.t`:** `int` nanodetik, opaque. Ada `seconds` dan
    `milliseconds`. Show-nya meniru `time.Duration.String` Go persis
    (`1m30s`, `1.5s`, `350µs`, `0s`).
  - **`Env.get`** memberi `option<string>`. Nama kosong atau berisi `=`
    memberi `None`. Nilai yang bukan UTF-8 dibaca dengan U+FFFD.
  - **Belum:** `Log.collect`, `Time.withFixed` dan `Env.withVars` (stdlib
    §7, bersama `hex test`); format JSON dan level debug (D48.6, D49);
    `Instant` terpisah (D49).
  - **Perbaikan T58:** Show turunan memanggil fungsi Show stdlib dengan
    `inc` pada nilainya, juga untuk tipe yang disimpan sebagai angka.
    `Console.log((Duration.seconds(90), ...))` crash dengan SIGBUS.
    Sekarang `inc` hanya untuk objek.
  - **Test:**
    - unit test Rust: teks durasi (termasuk `i64::MIN`/`MAX`), RFC 3339
      (termasuk 29 Februari dan sebelum 1970), dan aturan kutip.
    - e2e dengan snapshot baris log (waktunya diganti `<time>` setelah
      formatnya dicek).
    - snapshot type checker.

### F5. Http

- [x] **T73: Server HTTP/1.1** (D38, tanpa klien: D44). Listener, satu task
  per koneksi, keep-alive, chunked, batas ukuran header dan body, timeout
  header dan body, shutdown rapi saat SIGTERM. Test: test socket mentah untuk
  kasus sulit (request smuggling, header terpotong), fuzz parser.
  Catatan: runtime di `hex-runtime/src/http/` (`mod.rs` untuk server,
  `parse.rs` untuk parser) dan `signal.rs`. Dependency baru: `httparse`
  1.10.1 (D38). Antarmukanya masih Rust (`bind`, `Server::serve` dengan
  handler `Fn(&Request) -> Response`); router dan API Hex datang di T74 dan
  T75.
  - **Koneksi:** satu task per koneksi, ditulis gaya blocking di atas green
    thread. Mendukung keep-alive, pipelining, body lewat `Content-Length`
    atau chunked (ekstensi dilewati, trailer dibuang),
    `Expect: 100-continue`, `HEAD`, dan HTTP/1.0 (ditutup kecuali
    `keep-alive`). HTTP/1.1 harus punya tepat satu `Host`, seperti Go.
  - **Framing ketat (D59.2):** framing yang ambigu atau rusak dijawab 400,
    lalu koneksi ditutup. Termasuk: `Content-Length` bersama
    `Transfer-Encoding`, dua panjang berbeda, panjang yang bukan digit,
    coding selain `chunked`, `Transfer-Encoding` di HTTP/1.0, dan baris
    chunk tanpa CRLF.
  - **Batas (D48, D59):** header 16 KB atau lebih dari 100 header dijawab
    431. Body lebih dari 1 MB dijawab 413. Header yang tidak lengkap dalam
    10 detik, atau body yang tidak lengkap dalam 30 detik, dijawab 408.
    Koneksi idle ditutup diam-diam setelah 60 detik, dan menulis satu
    jawaban paling lama 30 detik. Setelah jawaban penolakan, server
    berhenti menulis dan menguras sisa kiriman sebentar, supaya
    jawabannya tidak hilang karena reset.
  - **Jawaban:** `date` dan `content-length` ditambahkan, tanpa `server`,
    dan `connection: close` kalau koneksi ditutup. `204` dan `304` tanpa
    panjang dan body. `content-length`, `transfer-encoding`, `connection`
    dan `date` dari handler dibuang. Header yang bisa memecah jawaban (CR,
    LF, NUL, atau nama yang bukan token), atau status di luar 200–599,
    menjadi 500 polos.
  - **Alamat (D59.3):** `[::]` dengan `IPV6_V6ONLY` mati; `0.0.0.0` kalau
    IPv6 tidak ada.
  - **Shutdown:** lewat SIGTERM/SIGINT atau `Shutdown::shutdown`. Server
    berhenti menerima koneksi dan menutup koneksi idle. Request yang
    sedang jalan dibiarkan selesai dengan `connection: close`, dan
    ditunggu paling lama 10 detik. Sesudah itu sisanya dibatalkan (T69).
    Signal handler hanya menulis ke pipe, lalu thread `hex-signals`
    menghentikan semua server. Kalau tidak ada server, atau sinyal kedua
    datang saat shutdown, sinyal kembali ke aksi bawaannya, jadi Ctrl-C
    tetap mengakhiri program.
  - **Runtime:** `Registration::wait_readable_until` dan
    `wait_writable_until` menunggu socket dengan tenggat dan bisa
    dibatalkan, lewat `scope::park_until` (yang dijanjikan di T69).
    `scope::Cancel` adalah scope yang dibuka dan dibatalkan dari kode Rust.
  - **Belum:** HTTP/2 (M5); kompresi; batas jumlah koneksi.
  - **Test:**
    - unit: parser, framing, decoder chunked, dan render jawaban; fuzz
      20.000 mutasi yang tidak boleh panic dan harus memberi hasil sama di
      mana pun byte-nya dipotong.
    - `tests/http.rs` dengan socket mentah: keep-alive, pipelining, body,
      100-continue, `HEAD`; 12 serangan framing yang semuanya 400 tanpa
      request tersembunyi yang jalan; header terpotong; batas ukuran,
      timeout, klien yang tidak membaca; 500 untuk header jahat; IPv4 dan
      IPv6; shutdown rapi dan batas grace.
    - `tests/http_signal.rs`: SIGTERM sungguhan.
    - Terbukti gagal kalau `Content-Length` + `Transfer-Encoding` diterima,
      atau koneksi idle tidak ditutup saat shutdown. 20 kali berturut-turut
      tanpa flaky.
- [x] **T74: Router.** `Http.router<'e>(~onError)` (D50), `get`/`post`/`patch`/
  `delete`, pola `:param`, `Http.param`, `Http.use`,
  `Http.Middleware.logger`, 404 dan 405 (D48). Setiap request di task-nya
  sendiri; panic menjadi 500; `Error` yang tidak dipetakan dicatat dengan
  rantai lengkapnya dan menjadi 500 polos (stdlib §3). Test: e2e.
  Catatan: stdlib di `lib/std/http.hex`, jembatan runtime di
  `hex-runtime/src/http/hex.rs`. Supaya router bisa diuji end-to-end,
  `Http.serve(app, ~port)`, `Http.text(~status=?)`, tipe `Http.response`
  dan `httpError` (di prelude, D49) ikut dibuat di sini, lebih awal dari
  T75.
  - **Router:** nilai biasa (opaque) yang berisi rute, middleware dan
    `~onError`. `get`, `post`, `patch` dan `delete` memberi router baru.
  - **Pola:** harus diawali `/`, dan `:name` cocok dengan satu segmen yang
    tidak kosong. Segmen di-percent-decode sebelum dicocokkan, jadi
    `%2F` tetap di dalam satu segmen. Escape yang rusak dibiarkan apa
    adanya.
  - **Urutan rute:** segmen statis menang atas `:param` di segmen pertama
    tempat keduanya berbeda, lalu yang didaftarkan lebih dulu. Rute dengan
    bentuk sama (nama param boleh beda) panic saat didaftarkan, begitu
    juga pola tanpa `/` di depan, `:` tanpa nama, atau param ganda.
  - **404 dan 405:** jalur yang tidak cocok dengan rute mana pun dijawab
    404. Jalur yang cocok hanya untuk method lain dijawab 405 dengan
    `allow`. `HEAD` menjalankan rute `GET`, dan server membuang body-nya.
  - **Middleware:** berjalan sesuai urutan `use` (yang pertama paling
    luar) dan juga membungkus 404 dan 405. `Middleware.logger` menulis
    baris D48 dengan `status` dan `duration`.
  - **Error:** `Error` dari handler dikirim ke `~onError`. Tanpa
    `~onError`, error dicatat (`msg="request failed"`, dengan Show error
    itu, jadi `Error.t` dengan seluruh rantainya) dan dijawab 500 polos.
  - **Panic** di router, middleware, handler atau `~onError` ditangkap
    batas unwinding di task koneksi, dicatat dengan pesan dan lokasinya,
    dan dijawab 500; koneksi tetap jalan. Request berjalan di task
    koneksinya, satu per satu, dalam scope kerja server, sehingga shutdown
    yang melewati masa grace membatalkannya.
  - **Escape:** `@stores(i)` kini juga menerima nama label
    (`@stores(onError)`), jadi closure `~onError` yang mengubah `let mut`
    adalah error, seperti handler.
  - **Belum:** header request, `Request.json` (T75); `Http.test` (T77);
    wildcard dan `OPTIONS`.
  - **Test:**
    - unit: jalur dan decode.
    - e2e server Hex sungguhan, dengan klien socket dan SIGTERM: semua
      rute di atas, middleware berurutan, snapshot log, error tanpa
      `~onError` (rantai tercatat, tidak bocor ke klien), rute ganda dan
      pola salah yang panic, port terpakai yang memberi
      `Error(Bind(...))`.
    - snapshot type checker untuk `~onError` dan handler yang disimpan.
- [x] **T75: Request dan response.** `Http.json(~status)`, `noContent`,
  `Http.Request.json`, `Http.Response.json`; `text`, `serve` dan
  `httpError` sudah ada sejak T74. Test: e2e `api.hex` dan `main.hex`
  dengan klien HTTP dari test Rust.
  Catatan: `examples/todo-api` kini terkompilasi dan jalan apa adanya
  (kecuali `api_test.hex`, yang menunggu `hex test` di T76 dan
  `Http.test` di T77).
  - **API:** `Http.json(body, ~status=?)` mencetak JSON dengan rapat
    (D48) dan memberi `content-type: application/json`. `noContent()`
    memberi 204 tanpa body. `Request.json(req)` dan `Response.json(res)`
    memberi `result<Json.t, httpError>`, dengan `InvalidJson` yang memuat
    teks `Json.decodeError`.
  - **Perbaikan type checker:** hint closure kini memakai tipe dari
    argumen sebelumnya. Di `router->Http.post(path, req => ...)` tanpa
    anotasi, `?` pertama di closure dulu menetapkan tipe error closure
    itu (misalnya `httpError` dari `Request.json?`), sehingga `api.hex`
    gagal dengan "cannot turn `Json.decodeError` into `httpError`".
    Sekarang argumen sebelumnya dicoba diunifikasi dengan parameternya
    di salinan substitusi, dan hint closure di-resolve dari situ. Kalau
    unifikasinya gagal, hint tetap seperti dulu. Efek sampingnya, error
    untuk handler dengan tipe error yang salah kini menunjuk ke
    `Error(...)` di handler, bukan ke router.
  - **Lokasi stdlib di test:** lokasi panic stdlib di snapshot dan test
    e2e kini tanpa nomor baris, karena nomornya bergeser setiap kali stdlib berubah.
  - **Test:**
    - e2e paket `todo-api`: disalin, `hex build`, dijalankan dengan
      `--port`, lalu diuji lewat socket dan dihentikan dengan SIGTERM.
      Mencakup semua rute dan semua error yang dipetakan `api.hex`, sesuai
      teks D48. Juga mengecek `content-type` JSON, 405, snapshot log, exit
      0, dan leak check bersih.
    - port terpakai memberi `error: menjalankan server` dengan
      `Bind(...)` dan exit 1.
    - snapshot type checker untuk perbaikan hint.

### F6. `hex test`

- [x] **T76: `hex test`.** Menemukan `_test.hex` dan fungsi berawalan `test`
  (`() => unit` atau `() => result<unit, 'e>`, D42), test melihat item privat
  modulnya, berjalan paralel sebagai task, `-run`. `Test.equal` dengan diff,
  `Test.run` untuk subtest, `Test.error` dan `Test.fatal`. Gagal kalau
  pengecekan gagal, `Error` dikembalikan, atau panic. Test: snapshot keluaran
  lolos dan gagal.
  Catatan: CLI di `hex-cli/src/test.rs`, runner di
  `hex-runtime/src/test.rs`, stdlib di `lib/std/test.hex`.
  - **Penemuan:** setiap `src/**/x_test.hex` adalah test untuk modul `X`
    (`src/net/http_test.hex` untuk `Net.Http`). `resolve_tests` membaca
    item file itu bersama item `x.hex` dalam satu scope, jadi item privat
    terlihat, dan modul yang hanya punya test juga boleh. `hex build`
    tetap mengabaikan file test.
  - **Fungsi test:** fungsi top-level bernama `test` lalu huruf besar,
    angka, `_` atau tidak ada apa-apa (`tester` bukan test). Tanda tangan
    lain menjadi error dengan saran.
  - **D42:** dalam test tanpa anotasi, `?` pertama mengikat tipe error ke
    `Error.t`, lalu setiap error dikonversi lewat From.
  - **Program test:** codegen (`lower_tests`) menulis `hex_main` yang
    mendaftarkan setiap test lewat `Test.registerUnit` atau
    `Test.registerResult` (fungsi Hex yang membungkus test menjadi
    `() => unit`), lalu memanggil runner. Program dibangun ke direktori
    sementara, dijalankan dengan `-package`, `-v` dan `-run`, lalu
    dihapus.
  - **Runner:** setiap test jalan di task sendiri, semuanya sekaligus,
    dalam scope yang membawa `Case`-nya (`scope::Cancel::with_context`).
    Karena konteks itu diwarisi scope di dalamnya, `Test.equal` dari task
    yang dimulai test pun tercatat di test itu. `Test.run` menjalankan
    subtest berurutan di task yang sama, di scope bersarang.
  - **Berhenti:** `Test.equal` yang gagal dan `Test.fatal` mencatat, lalu
    unwinding seperti pembatalan sampai ke batas test-nya. `Test.error`
    mencatat dan lanjut. Panic dan `Error` yang dikembalikan juga gagal.
  - **Lokasi:** `Test.equal`, `error` dan `fatal` dideklarasikan tanpa
    badan, dan diturunkan di tempat pemanggilan dengan string lokasi
    (`src/x_test.hex:5:24`), yang diteruskan ke fungsi Hex `check` atau
    `failAt`.
  - **Keluaran D48.8:** blok `--- FAIL: nama` dengan lokasi, `got:` dan
    `want:` (string bertanda kutip). Baris yang lebih dari 30 karakter
    mendapat `^` di kolom pertama yang berbeda; angka 30 ini pilihan saya,
    karena D48 hanya bilang "panjang". Setelah itu satu baris paket
    (`FAIL  calc  9 of 11 tests failed (3 subtests)  0.00s` atau
    `ok    calc  5 tests (3 subtests)  0.00s`). Urutannya urutan deklarasi.
    `-v` menambah `--- PASS: nama`. Panic dicetak seperti D7, dan `Error`
    sebagai `error: ...` dengan rantainya. Tanpa file test:
    `?     calc  no test files`. Exit 1 kalau ada yang gagal.
  - **`-run`:** setiap bagian pola yang dipisah `/` harus ada di nama test
    pada kedalaman itu (substring, bukan regex; regex butuh dependency).
  - **Belum:** `bench`, `fuzz`, `example`, `Test.golden`, `Test.serial`,
    `-cover`, `./net/...` (stdlib §7). `api_test.hex` todo-api menunggu
    `Http.test` (T77), jadi `hex test` di sana belum terkompilasi.
  - **Perbaikan runtime:** fungsi di `TAKES_OVER` mengambil alih *semua*
    argumennya, termasuk string. `hex_test_add` dan `hex_test_run` kini
    melepas nama yang mereka ambil alih; tanpa ini, nama subtest hasil
    interpolasi bocor.
  - **Test:**
    - snapshot laporan gagal (semua jenis kegagalan, subtest, `^`, rantai
      error, panic, gagal dari task anak, item privat).
    - lolos, `-v` dan `-run` dengan subtest, modul di direktori, tanpa file
      test.
    - test berjalan bersamaan: 4 × 400 ms selesai di bawah 1,2 detik
      menurut waktu runner.
    - error tanda tangan, `-run` tanpa pola, `Test.equal` di luar test.
    - snapshot type checker untuk D42 dan item privat.
- [x] **T77: Override per task.** Mekanisme override task-local untuk io
  stdlib (stdlib §7), `Fs.withMemory` (mengembalikan hasil dan file akhir),
  `Http.test(app, req)` tanpa socket, dan pembangun
  `Http.Request.get`/`post`/`patch`/`delete`. Test: `api_test.hex` lolos,
  test paralel tidak melihat override satu sama lain.
  Catatan:
  - **Mekanisme:** override adalah konteks yang dibawa scope
    (`scope::Cancel::with_context`, dibuat di T76). Kode di task itu, dan
    di task yang dimulainya (scope-nya bersarang), melihat override
    tersebut. Task lain tidak, termasuk test lain yang jalan bersamaan.
  - **`Fs.withMemory(files, f)`:** runtime membuat objek memori
    (`BTreeMap` path ke teks) dan menjalankan `f` dalam scope yang
    membawanya. `hex_fs_read` dan `hex_fs_write` memeriksa konteks itu
    sebelum menyentuh disk; path yang tidak ada adalah `NotFound`. Hasilnya
    nilai `f` dan file akhirnya, sebagai `Map` yang urut menurut path.
    Panic atau pembatalan di dalam `f` diteruskan keluar.
  - **`Http.test(app, req)`:** menjalankan pipeline router (middleware,
    404 dan 405, `~onError`) tanpa socket, di dalam `Task.isolate`, jadi
    panic dicatat dan menjadi 500 seperti di server.
  - **Pembangun request:** `Http.Request.get`, `post(~body=?)`,
    `patch(~body=?)` dan `delete` membuat request mentah tanpa koneksi
    (`hex_http_raw_new`). Target boleh membawa query.
  - **Resolver:** di file `_test.hex`, nama modulnya sendiri boleh dipakai
    sebagai awalan (`Api.routes` di `api_test.hex`), seperti paket `_test`
    di Go. Di file lain tetap error "is this file's own module".
  - **Log saat test:** log middleware dari `Http.test` tetap tercetak ke
    stderr selama `hex test`. Menangkapnya adalah tugas `Log.collect`
    (stdlib §7), yang belum ada.
  - **Belum:** `Http.withMock`, `Time.withFixed`, `Env.withVars`,
    `Log.collect`, `Crypto.withSeed` (stdlib §7, tidak ada di D49).
  - **Test:**
    - `api_test.hex` todo-api lolos dengan `hex test` apa adanya:
      `ok    todo-api  4 tests (3 subtests)`.
    - `Fs.withMemory`: dua test paralel yang menulis file yang sama di
      memori masing-masing; task anak (`Task.both`) melihat memori itu;
      `NotFound` di memori; di luar `withMemory` kembali ke disk; panic
      di dalam diteruskan. Hasilnya di snapshot.
    - `Http.test`: param dengan query, 405, panic menjadi 500 dan dicatat.
    - Diulang 3 kali tanpa flaky.

### F7. Penutup

- [x] **T78: Benchmark pertama.** HTTP plaintext dan JSON gaya TechEmpower,
  Hex lawan Go `net/http`, skrip di `bench/` dan hasilnya di
  `docs/bench/m2.md`. Ini pengukuran, bukan syarat lulus: target di
  Performance plan baru diganti angka sungguhan di M3.
  Catatan: `bench/http/run.sh` membangun `bench/http/hex` (paket Hex, `--release`),
  `bench/http/go` (`net/http`) dan `bench/load`. Yang terakhir adalah
  pembangkit beban kecil dalam Go, karena `wrk` dan `oha` tidak terpasang:
  koneksi keep-alive, satu request per koneksi pada satu waktu, setiap
  jawaban dicek. Skrip mencetak tabel Markdown.
  - **Hasil** (M3 Pro, server dan beban di satu mesin): plaintext Hex
    sekitar 83% throughput Go, JSON 73–80%. p99 Hex lebih rendah, terutama
    di 256 koneksi.
  - **Profil:** waktu habis untuk menunggu mutex di antrean scheduler dan
    reactor, alokasi per request, dan `Json.print` yang mengutip string
    karakter demi karakter di Hex. Ketiganya dicatat sebagai kandidat M3;
    tidak ada yang dioptimalkan di T78.
  - Run pertama sempat gagal karena server Go lambat start pada peluncuran
    pertama di macOS. Skripnya kini menunggu sampai setiap server
    menjawab.
- [x] **T79: Penerimaan M2.** Semua baris tabel keluaran cocok, `hex test`
  lolos, leak check nol (termasuk setelah panic dan pembatalan), di macOS dan
  Linux. Perbarui `README.md` dan bagian milestone di `CLAUDE.md` menjadi M3.
  Catatan:
  - **Test `m2_acceptance_todo_api`** (e2e) mengikuti bagian "Keluaran
    yang diharapkan" persis:
    - salinan `examples/todo-api` dijalankan dengan
      `hex dev -- --port N`, yang mencetak `listening on :N`;
    - ke-13 request tabel dikirim berurutan ke server yang sama, dan
      status serta body-nya cocok, termasuk `allow` untuk 405 dan teks
      polos untuk 404;
    - setiap request memberi satu baris log, dikunci lewat snapshot;
    - SIGTERM ke programnya membuat `hex dev` melaporkan "exited with
      status 0", tanpa leak;
    - `hex test` di direktori yang sama mencetak
      `ok    todo-api  4 tests (3 subtests)` dan keluar 0.
  - **Test `m2_acceptance_no_leaks_after_panics_and_cancellation`** memakai
    satu program, dengan semua worker dan dengan satu worker:
    - panic yang ditangkap `isolate` saat objek sedang dipegang;
    - pembatalan oleh timeout di loop, di `Task.both`, saat menunggu
      tempat dan saat menunggu nilai channel, dan saat menunggu lock
      `Shared`;
    - `Shared.modify` yang panic, dengan nilai lama yang tetap;
    - `Http.test` yang panic.

    Leak check-nya nol.
  - **Perbaikan:** `Http.serve` kini mem-flush stdout sebelum menunggu
    koneksi. Tanpa itu, `listening on :8080` tertahan di buffer selama
    stdout berupa pipe (bukan terminal, D36), misalnya di bawah systemd
    atau Docker, sampai server berhenti.
  - `README.md` dan bagian milestone `CLAUDE.md` kini M3. Rencana M3 belum
    dibuat.
  - **Masih terbuka setelah M2:** D25 (`Fs.open`), dan Doc spec yang perlu
    diperbarui untuk D43 lalu diekspor ulang ke `docs/spec/`.
