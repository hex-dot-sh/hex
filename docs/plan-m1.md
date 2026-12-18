# Rencana M1: bahasa inti

Sumber: `CLAUDE.md`, `docs/roadmap.md` (M1) dan `docs/spec/`. M1 selesai kalau
semua program di `examples/m1/` di-compile oleh `hex build`, jalan, dan
keluarannya sama dengan tabel di bawah.

Keputusan yang tidak tertulis di spec ada di `docs/decisions/m1.md` dan dirujuk di
sini sebagai D1–D21; semuanya diputuskan pada 2026-10-28. D1 (operator bitwise
dihapus) dan D2 (tanpa titik koma) mengubah isi spec, jadi doc spec perlu
diperbarui dan diekspor ulang supaya tetap menjadi sumber kebenaran.

## Cara kerja

- Satu tugas per kali, berurutan. Satu tugas = satu commit.
- Sebelum commit: `cargo test`, `cargo fmt`, `cargo clippy -- -D warnings` lolos.
- Test parser dan pesan error memakai snapshot (`insta`).
- Pesan error untuk pengguna berbahasa Inggris (seperti CLI sekarang), menunjuk
  baris dan kolom, dan memberi saran perbaikan kalau ada.
- Fitur di luar spec tidak ditambahkan. Kalau spec ambigu: catat di
  `docs/decisions.md`, lalu tanya.

## Keluaran yang diharapkan

| Program | stdout | Exit |
| --- | --- | --- |
| `hello.hex` | `Hello, Hex!` | 0 |
| `fib.hex` | `fib(20) = 6765`, `fibFast(90) = 2880067194370816120` | 0 |
| `shapes.hex` | `total area: 25.141592653589793` | 0 |
| `mutation.hex` | `total: 10`, `[1, 2, 3] [99, 2, 3]`, `home: 1`, `sum: 30` | 0 |
| `errors.hex` | `age: 42`, `error: BadAge(NotANumber("abc"))` | 0 |

Format angka dan `Show` bergantung pada D6.

## Arsitektur M1

```
sumber .hex
  → hex-syntax   lexer (token + komentar) → parser → AST dengan span
  → hex-types    resolusi nama dan modul → inferensi HM + batasan trait bawaan
                 → cek exhaustive, let mut, ?, closure → AST bertipe
  → hex-codegen  monomorfisasi → IR dengan RC eksplisit dan closure conversion
                 → Cranelift → file objek
  → hex-cli      `cc` menautkan objek + libhex_runtime.a → binary
```

- `hex-runtime` dibangun sebagai `staticlib` (dan `rlib` untuk test): entry
  `main`, alokasi dengan header RC, panic, Console, Fs.
- Stdlib ditulis sebagian besar dalam Hex di direktori baru `lib/std/*.hex`,
  di-embed ke compiler. Fungsi yang butuh runtime ditulis sebagai deklarasi
  `let` tanpa badan (bentuk yang sama dengan binding hasil generate di
  reference §13), dihubungkan ke simbol runtime. Penanda ini hanya berlaku di
  file stdlib.
- Sengaja sederhana di M1: semua nilai non-skalar di heap, RC non-atomik,
  argumen dimiliki callee (cocok untuk tail call), tanpa borrow inference.
  Perceus, layout unboxed dan string inline baru di M3.
- Test end-to-end di `crates/hex-cli/tests/`: build, jalankan, lalu snapshot
  stdout, stderr dan exit code. Dengan `HEX_LEAK_CHECK=1` runtime melaporkan
  alokasi yang tersisa, dan semua test e2e harus menghasilkan nol.

## Dependency

- Sudah ditetapkan di `CLAUDE.md`: Cranelift (`cranelift-codegen`, `-frontend`,
  `-module`, `-object`, `-native`, `target-lexicon`) dan `insta` (dev).
  Daftar crate persisnya saya konfirmasi dulu di T36.
- Tidak ada dependency lain yang direncanakan: renderer diagnostik ditulis
  sendiri, dan `hex dev` memantau file dengan polling.

## Tugas

### F0. Persiapan

- [x] **T01: Repo dan workspace.** `git init` dan commit awal. `cargo build`,
  `test`, `fmt --check` dan `clippy` lolos untuk stub. Test: smoke test
  `hex --version` lewat `CARGO_BIN_EXE_hex`.
- [x] **T02: Sumber dan diagnostik.** `SourceFile`, `Span` (offset byte),
  pencarian baris dan kolom, `Diagnostic` (error/warning, pesan, label utama
  dan tambahan, help), plus renderer teks dengan nomor baris dan tanda `^`.
  Test: snapshot hasil render.

### F1. Lexer, reference §1–2 (PROMPTS langkah 2)

- [x] **T03: Token dasar.** Keyword (daftar persis §1), nama kecil dan besar,
  `_` dan `_x`, variabel tipe `'a`, operator §3 kecuali operator bitwise yang
  dihapus (D1), ditambah `=> -> ... .. ~ @ ? : ,`. Setiap token menyimpan span dan penanda "ada baris
  baru sebelumnya". Test: snapshot.
- [x] **T04: Komentar.** `//`, `/* */` bersarang, dan `///` sebagai doc comment.
  Komentar disimpan sebagai trivia untuk `hex fmt`. Error untuk komentar yang
  tidak ditutup, menunjuk awalnya.
- [x] **T05: Literal angka.** Desimal, `0x`, `0o`, `0b`, `_`, sufiks `i8`–`u128`
  dan `f32`, float dengan titik dan eksponen, `1..9` sebagai int..int (D21).
  Error: sufiks salah, digit di luar basis. Rentang nilai dicek di T23.
- [x] **T06: Char dan string.** Escape `\n \t \\ \" \'` dan `\u{...}` (harus
  scalar yang sah), aturan char lawan variabel tipe (D21). Error: tidak
  ditutup, escape salah, char kosong.
- [x] **T07: Template string.** Backtick dengan `${expr}` bersarang (kurung
  kurawal, string dan template di dalamnya) memakai tumpukan mode lexer.
  Baris baru mentah adalah error, sama dengan string biasa (D23).
  Test: snapshot; error kalau tidak ditutup.
- [x] **T08: Ketahanan lexer.** Tidak pernah panic pada input acak (PRNG
  sederhana, tanpa dependency). Span token urut dan tidak tumpang tindih.
  Semua file `examples/` bisa di-lex.

### F2. Parser, reference §4–9 (PROMPTS langkah 3)

- [x] **T09: AST dan kerangka.** Item `let`, `type`, `module X = {...}`,
  `open`, `include`, `pub`, `pub(package)`, dekorator `@nama(arg)`. Pemulihan
  error ke item berikutnya. Printer AST ringkas untuk snapshot.
- [x] **T10: Ekspresi.** Literal, template, nama, path modul (`Float.pi`),
  konstruktor (`Some(x)`, `Ok()`), tuple, unit, array, akses field, indeks,
  panggilan, pipe `x->f(a)` dan `x->f`, `?`, operator unary dan biner sesuai
  tabel presedensi §3 tanpa level bitwise (D1). `a < b < c` jadi error dengan saran `&&`.
- [x] **T11: Blok dan baris baru.** Pernyataan dipisah baris baru. Baris
  bersambung kalau baris berakhir dengan, atau baris berikutnya diawali,
  operator biner atau `->`. Baris baru diabaikan di dalam `()` dan `[]`.
  `|` di awal baris tidak pernah menyambung karena bukan operator lagi (D1).
  `;` menjadi error dengan saran baris baru (D2). Blok lawan record mengikuti
  D3; aturan kepala `if`/`while`/`switch`/`for` pindah ke T14, karena
  konstruksinya baru ada di sana. Banyak snapshot kecil.
- [x] **T12: Record dan assignment.** `{a: 1, b}`, punning, spread
  `{...u, id: 99}`, field opsional `age: ?x`. `=` asosiatif kanan untuk
  variabel, field dan indeks.
- [x] **T13: Fungsi.** `x =>`, `_ =>`, `() =>`, `(a, b) =>`, parameter bertipe,
  tipe kembalian, `where 'a: Ord`, parameter `mut`, `~x`, `~x: t`,
  `~x=default`, `~x: option<t>=?`. Argumen: posisional, `~x=e`, `~x`
  (punning), `...` (partial), placeholder `_`.
- [x] **T14: Kontrol alur.** `if`/`else if`/`else`, `switch` dengan guard,
  `for pola in a to b` / `downto` / koleksi, `while`, `break`, `continue`,
  `return` (dengan atau tanpa nilai, D21), `let ... else`, `let rec ... and`.
  Literal record di kepala `if`/`while`/`switch`/`for` harus dikurung (D3).
- [x] **T15: Pola.** Semua bentuk di tabel §6 (literal, `_`, nama,
  konstruktor, tuple, record parsial dan punning, array dengan `...rest`,
  range, or, `as`), di `switch`, `let`, parameter dan `for`.
- [x] **T16: Tipe dan deklarasi tipe.** Ekspresi tipe (`array<'a>`,
  `Map.t<'k, 'v>`, tuple, `a => b`, `(a, b) => c`), alias, record (`mut`,
  `?`), varian (`|` di depan, payload tuple dan inline record), parameter
  `<'a>`, `type rec ... and`, `pub opaque type`, dan deklarasi `let x: t`
  tanpa badan.
- [x] **T17: Trait, impl dan atribut.** `trait X = {...}`,
  `impl X for t = {...}`, dekorator pada item dan field
  (`@json.key("x") name: string`). Hanya di-parse; type checker menolaknya di
  M1 (T33).
- [x] **T18: Pesan error dan korpus.** Snapshot sekitar 15 error parser yang
  umum, lengkap dengan saran. Test yang mem-parse semua `examples/m1`,
  `examples/todo-api/src`, dan setiap blok kode `rescript` di `docs/spec/`.
  Fragmen dan sketsa dikecualikan lewat daftar eksplisit beserta alasannya.

### F3. Type checker I (PROMPTS langkah 4)

- [x] **T19: Resolusi nama.** Scope, shadowing, urutan top-level, `let rec` /
  `and` (error yang menyarankan `rec`), prelude (`option`, `result`, `Some`,
  `None`, `Ok`, `Error`, `panic`), namespace terpisah untuk nilai, tipe,
  konstruktor dan modul. Saran "did you mean" berdasarkan jarak edit.
- [x] **T20: Inti HM.** Representasi tipe, unifikasi union-find, occurs check,
  literal (D4), `let`, blok, `if` (D21), fungsi, panggilan dengan cek jumlah
  argumen, anotasi. Error "expected X, found Y" menunjuk kedua span.
  Helper test mencetak tipe top-level untuk snapshot.
- [x] **T21: Generalisasi.** Polimorfisme `let` dengan value restriction (D21),
  `let mut` tidak pernah digeneralisasi, variabel tipe di anotasi (D5),
  klausa `where`.
- [x] **T22: Trait bawaan sebagai batasan.** Eq, Ord, Show dan Num pada
  variabel tipe (tanpa Bits, D1). Operator aritmetika, wrapping (integer
  saja), perbandingan, `!`, `&&`, `||`. Fungsi tidak punya Eq/Ord.
  Error ambigu minta anotasi; variabel sisa diisi menurut D21. Contoh: `add`
  di §5 bertipe `('a, 'a) => 'a where 'a: Num`.
- [x] **T23: Tipe primitif.** Semua lebar angka, sufiks, `char`, `string`,
  `unit`, `bool`. Cek rentang literal, dengan `-` di depan literal dihitung
  sebagai literal negatif (D21). Tidak ada konversi implisit; error menyarankan
  `Int.toFloat` dan sejenisnya.

### F4. Type checker II (PROMPTS langkah 5)

- [x] **T24: Deklarasi tipe.** Record, varian, payload inline record,
  parameter tipe, alias, `type rec` wajib untuk tipe rekursif (dengan saran),
  nama ganda. Field dicari ke tipe yang punya field itu; kalau lebih dari satu,
  minta anotasi (§7).
- [x] **T25: Ekspresi record.** Field kurang atau berlebih (error menyebut
  namanya), punning, spread, field opsional (`age: 54` jadi `Some(54)`, `?x`
  meneruskan option, tidak ditulis jadi `None`), membaca field `?` sebagai
  option.
- [x] **T26: Pola dan switch.** Penentuan tipe pola. Cek exhaustive dan
  kegunaan lengan (algoritma Maranget) untuk tuple, record, array dengan rest,
  literal, range, or dan `as`. Guard tidak dihitung. Error menyebut nilai yang
  belum tertangani (`missing case: Square(_)`), dan lengan yang tak terjangkau
  jadi warning. Pola `let` yang bisa gagal → saran `let ... else`.
- [x] **T27: `let mut` dan assignment.** Target yang sah: variabel `let mut`,
  field `mut` atau indeks lewat salah satunya, juga argumen inout (D9; aturan
  tempatnya dibuat di sini, dipakai di T33 saat `Array.push` ada). Error
  dengan saran untuk `let` biasa, field bukan `mut` (sarankan `mut` atau
  spread), dan indeks lewat nilai immutable. Parameter `mut`, `let x = x`.
- [x] **T28: Divergensi.** `return` harus cocok dengan tipe kembalian; `return`
  dan `?` hanya di dalam fungsi; `break`/`continue` hanya di loop; blok else
  pada `let ... else` harus tidak pernah selesai. `return`, `break`,
  `continue` dan `panic` cocok di tipe apa pun. Loop bertipe `unit`; `for`
  atas array dan range (D20).
- [x] **T29: `?` dan From.** `?` hanya untuk `result` (pada option → error
  dengan saran `let ... else` atau `Option.okOr`), fungsi pembungkus harus
  mengembalikan `result`, konversi menurut D16, nilai `result` yang dibuang
  (D11).
- [x] **T30: Closure dan `let mut`.** Untuk setiap parameter fungsi,
  disimpulkan apakah closure yang diterimanya bisa lolos (disimpan,
  dikembalikan, ditangkap closure yang lolos, diteruskan ke parameter yang
  lolos). Signature stdlib ditandai secara internal. Assignment ke `let mut`
  yang ditangkap hanya boleh menurut D10, dengan pesan seperti contoh §5.
- [x] **T31: Modul.** `module` bersarang, banyak file (D14), `pub`,
  `pub(package)`, `opaque` (tidak bisa dibuat atau di-match dari luar),
  `open` (berlaku di blok), `include`, error untuk siklus. Detail di D29.
  Nama dari `@deriving(json)` (`toJson`, `createFromJson`, ...) sudah ada
  tetapi bertipe `Error` sampai JSON dikerjakan di M2.
- [x] **T31a: Type spread (D28).** Parser: `...t` di deklarasi record
  (`type admin = {...user, perms: array<string>}`), boleh lebih dari satu dan
  di posisi mana pun, dengan argumen tipe (`...page<'a>`). Checker: ekspansi
  saat deklarasi dibaca; `mut`, `?` dan atribut field ikut, `@deriving`
  tidak. Error: sumber bukan record, field ganda, variabel tipe yang tidak
  dideklarasikan, tipe `opaque` dari modul lain, spread berputar. Tidak ada
  subtipe. Pesan field ambigu (§7) menyebut tipe kandidat. Codegen tidak
  berubah.
- [x] **T32: Argumen berlabel dan partial.** Urutan bebas, default, `=?`
  menjadi option, `...`, placeholder `_`, pipe dengan label. Detail di D32.
- [x] **T33: Signature stdlib dan program.** `lib/std/*.hex` di-embed dan
  dibaca type checker, sementara berisi signature M1 saja (D12); badannya
  menyusul di T46–T50. Modul prelude tersedia tanpa import. `pub let main`
  wajib ada dengan tipe `array<string> => result<unit, 'e>` dan `'e: Show`.
  Parameter inout stdlib (D9) ditandai, dan argumennya dicek dengan aturan
  tempat dari T27 (`mutable_place`); di dalam closure, argumen inout juga
  dicek dengan aturan D10 dari T30 seperti assignment. Tanda closure stdlib
  (`escape::STDLIB`) dipindah ke dekat signature-nya.
  `trait`/`impl` buatan pengguna dan dekorator selain `deriving(from)` →
  error "not supported yet" yang menyebut milestone-nya. Semua `examples/m1`
  lolos cek tipe, dan AST bertipe tidak menyisakan variabel tipe. Detail di D33.
  `examples/todo-api` dicek lagi di M2.

### F5. Hello, Hex (PROMPTS langkah 6)

- [x] **T34: Runtime minimal.** `staticlib` + `rlib`; `main` C memanggil
  `hex_main(args)` (D8); stdout ber-buffer dan di-flush saat keluar;
  `hex_panic` ke stderr dan exit 101 (D7); alokasi dengan header (rc, fungsi
  drop); objek statis untuk literal; penghitung alokasi untuk
  `HEX_LEAK_CHECK`. Test unit Rust.
- [x] **T35: IR dan lowering.** AST bertipe → IR monomorfik (satu instance per
  tipe konkret), closure conversion, `inc`/`dec` eksplisit; nilai dilepas
  setelah penggunaan terakhirnya, bukan di akhir blok (D31). Deklarasi stdlib
  tanpa badan diturunkan jadi panggilan ke simbol runtime (`Console.log`
  untuk string lebih dulu). Dimulai dari subset untuk hello. Test: snapshot IR.
- [x] **T36: Backend Cranelift (subset).** Fungsi, operasi int dan bool,
  panggilan dengan calling convention `tail` untuk fungsi Hex, konstanta
  string, panggilan ke runtime. File objek untuk host (x86-64 Linux, arm64
  macOS). Daftar crate dikonfirmasi sebelum ditambahkan.
- [x] **T37: Linking dan `hex build`.** `cc` menautkan objek dengan
  `libhex_runtime.a` (dicari lewat `HEX_RUNTIME_LIB`, lalu di samping
  executable `hex`); output menurut D19. Harness e2e. **hello.hex jalan.**
  `main` C kini ditulis backend dan memanggil `hex_start(argc, argv,
  hex_main)` di runtime, jadi runtime tidak punya `main` sendiri.

### F6. Semua examples/m1 (PROMPTS langkah 7)

- [x] **T38: Angka.** Semua lebar; overflow, `/` dan `%` dengan nol → panic
  dengan lokasi; operasi wrapping; pembagian dan sisa menurut D17; konversi; `==` dan urutan
  float menurut SameValueZero. Test e2e termasuk panic (exit 101).
  Hasil perbandingan, float dan `Int.toFloat` belum bisa diamati tanpa `if`
  atau Show; test e2e-nya menyusul di T39.
- [x] **T39: Kontrol alur.** `if`, blok, assignment ke variabel `let mut`,
  `while`, `for` atas range, `break`, `continue`, `return`, `let ... else`. Tail call dengan `return_call`: test
  rekursi diri sendiri dan rekursi bersama sedalam 10⁷ tetap jalan. Juga `&&`/`||` dan test e2e
  untuk perbandingan dan float dari T38.
- [x] **T40: Show dasar dan interpolasi.** Template string, `Console.log`
  polimorfik, format int, float, bool, char, string dan unit (D6).
  **fib.hex jalan.**
- [x] **T41: Nilai heap.** Tuple, record, varian (inline record, tipe
  rekursif), assignment field `mut` dengan copy-on-write, fungsi drop per
  tipe, `inc`/`dec` yang benar. Leak check nol di
  semua test e2e.
  Inline record disimpan sebagai objek variannya sendiri (dengan tag
  konstruktor). Fungsi drop dibagi per daftar tipe field. `hex_dec` melepas
  objek bersarang tanpa rekursi, jadi list panjang tidak menghabiskan stack.
  Pola yang tidak bisa gagal (tuple, record) di `let` dan parameter sudah
  jalan; pola yang bisa gagal tetap di T42.
- [x] **T42: Kompilasi pola.** Decision tree untuk `switch`, `let`, parameter
  dan `for`; guard; literal termasuk string; range, or, `as`.
  Matriks pola ala Maranget; tag dan field dibaca sekali per jalur. Badan
  tiap kasus ditaruh sekali setelah blok berlabel (IR baru: `Block`, `Exit`,
  `Unreachable`), dan daun pohon keluar ke sana. Pola array dan `for` atas
  array menyusul di T44.
- [x] **T43: Show, Eq, Ord turunan.** Untuk semua tipe (D6): record menurut
  urutan field, varian menurut urutan kasus, float menurut SameValueZero,
  fungsi `<function>`; `compare` (D12).
  Skalar dan string langsung (instruksi atau runtime). Tipe lain mendapat
  fungsi `eq`, `compare` dan `show` per tipe konkret yang saling memanggil,
  jadi tipe rekursif jalan; bagian terakhir dibandingkan lewat tail call.
  Fungsi itu meminjam argumennya (IR baru: `borrow call`, dan `peek` untuk
  membaca field tanpa referensi baru). Show menulis ke buffer runtime
  (`hex_buf_*`); string dan char di dalam struktur ditulis sebagai literal.
  Sekalian diperbaiki di pass RC: `return` dini tidak lagi menambah `inc`
  yang bocor.
- [x] **T44: Array.** Literal, `a[i]` dengan panic di luar batas, slice
  `[x, ...rest]` yang berbagi buffer, `for` atas array, copy-on-write saat
  `a[i] = v` dan operasi inout (D9) kalau rc > 1. Show, Eq dan Ord untuk
  array (sisa T43).
  Objek array menunjuk ke buffer elemen (ukuran alami tiap elemen); slice
  menunjuk ke buffer pemiliknya dan menahan pemilik itu. Array diubah di
  tempat hanya kalau ia pemilik buffer dan rc-nya 1, jadi objeknya tidak
  pernah pindah saat tumbuh. IR baru: `length`, `element`/`peek` dengan
  indeks, `store a[i]`, `dec a[i]`. Assignment dan argumen inout memakai
  jalur tempat yang sama (field dan indeks, misalnya `u.tags[0] = x`).
  Pola array diuji lewat panjangnya, seperti literal. Array diurutkan
  leksikografis, yang lebih pendek dulu kalau prefiks. `Array.length` dan
  `Array.push` sudah jalan di sini karena bergantung pada layout; fungsi
  `Array` lainnya tetap di T48.
- [x] **T45: Closure.** Env ber-RC, fungsi sebagai nilai (`Array.map(area)`),
  closure yang tidak lolos menulis `let mut` lewat pointer ke slot variabel
  (D10).
  Closure adalah objek `[alamat kode, nilai yang ditangkap...]`; kodenya
  menerima closure itu lalu argumennya (IR baru: `addr`, `call closure`,
  dengan tail call). Fungsi bernama dan konstruktor sebagai nilai mendapat
  closure kecil yang memanggilnya. Fungsi lokal generik di-lower per
  pemakaian; `let rec` lokal memanggil dirinya lewat closure-nya sendiri.
  Variabel `let mut` yang diubah closure disimpan di box (objek satu field)
  yang dipakai bersama, bukan pointer ke slot; closure yang hanya membaca
  menyalin nilainya (D34). `let rec` lokal yang saling
  memanggil belum didukung.
- [x] **T46: Badan stdlib dalam Hex.** Fungsi di `lib/std` yang punya badan
  dikompilasi bersama program (hanya yang dipakai, lewat monomorfisasi),
  ditambah beberapa intrinsic untuk array dan string.
  File stdlib sudah dimuat dan dicek seperti modul biasa, jadi fungsi
  berbadan langsung masuk lewat instance per tipe. Deklarasi tanpa badan
  di-lower di `lower/intrinsics.rs` atas argumen yang sudah dihitung: tabel
  `RUNTIME` (modul, nama, simbol runtime) untuk yang cukup satu panggilan,
  plus intrinsic compiler (`compare`, `Int.toFloat`, `Console.*`,
  `Array.length`, `Array.withCapacity` privat). Karena itu fungsi stdlib apa
  pun bisa dipakai sebagai nilai (`xs->Array.forEach(Console.log)`), kecuali
  `Array.push` (inout). Binding lokal generik (D21.8) di-lower per pemakaian.
  Sebagai contoh dan untuk menguji: `Array.map`, `reduce`, `forEach` sudah
  ditulis dalam Hex, `Array.join` dan `String.length` lewat runtime.
  **mutation.hex jalan** (lebih awal dari T48); shapes.hex menunggu
  `Float.pi` (T47).
- [x] **T47: Int, Float, String** sesuai D12 dan D13, dengan test.
  `Int.parse`, `Int.checkedAdd`, `Float.isNaN` dan `Float.parse` ditulis
  dalam Hex di atas fungsi runtime privat (cek teks, lalu nilainya, jadi
  runtime tidak membuat `option`). `Float.pi`/`nan` adalah konstanta
  compiler. Sisanya lewat tabel runtime. `String.slice` adalah intrinsic
  supaya panic-nya menunjuk ke pemanggil, seperti `a[i]`; pesannya
  `slice 2..9 out of bounds for string of length 6`, `slice 3..1 starts
  after it ends`, `slice 0..2 cuts the character at byte 2`. D344: `slice`
  mengembalikan `option` (`None` di tengah karakter); pesan potongan
  karakter tetap, dari `String.unsafeSlice`, di baris pemanggil. `split`
  menyimpan bagian kosong (split lalu join mengembalikan teks asal, stdlib
  §8) dan memecah per karakter kalau pemisahnya kosong. `Float.parse`
  menerima angka desimal dan `NaN`/`Infinity`/`-Infinity` seperti Show
  (D6), bukan `inf`/`nan`. **shapes.hex jalan.**
- [x] **T48: Array, Option, Result** sesuai D12, sebagian besar ditulis dalam
  Hex di atas beberapa intrinsic, dengan test. **shapes.hex dan mutation.hex
  jalan.**
  Semua fungsi ditulis dalam Hex; intrinsic-nya hanya `length`, `push`,
  `withCapacity` (privat) dan `join` dari T46. `sortBy` adalah merge sort
  bottom-up yang stabil (elemen yang sama tetap berurutan), dan `sort`
  memakai `compare`, jadi NaN paling akhir (§8). `get` memberi `None` di
  luar indeks, `make` dengan `n` tidak positif memberi array kosong.
  shapes.hex dan mutation.hex sudah jalan sejak T46–T47.
- [x] **T49: Error dan `?`.** Lowering `?` dengan konversi From, `Error.t`
  (`make`, `fail`, `context`, `contextWith`, `message`, `causes`, Show), dan
  `main` yang mengembalikan Error → stderr, exit 1 (D7). **errors.hex jalan.**
  `?` membaca tag; untuk `Error`, konversinya dihitung ulang dari tipe
  konkret dengan urutan D16 (sama, konstruktor `@deriving(from)` yang
  payload tunggalnya bertipe error itu, lalu `Error.t`). Error yang sudah
  `Error.t` tidak dibungkus lagi; yang lain menjadi `Error.make(Show)`.
  `Error.t` ditulis dalam Hex di `lib/std/error.hex`, dengan intrinsic
  privat `from` (konversi yang sama, untuk `context`/`contextWith`). Show
  `Error.t` adalah rantai stdlib §3 (pesan, lalu satu `  caused by: ...`
  per sebab), jadi di dalam struktur ia tampil lebih dari satu baris.
  `hex_main` sekarang dibangun lewat `Builder` dan menulis
  `error: <Show>` ke stderr. **errors.hex jalan.**
- [x] **T50: Console.error dan Fs dasar.** `readText`, `writeText`, `fsError`
  (D12); test memakai direktori sementara.
  `Fs.readText`/`writeText` ditulis dalam Hex di atas fungsi runtime privat
  `read`, `write`, `status` dan `problem`: runtime mencatat hasil panggilan
  terakhir (seperti errno), lalu Hex membentuk `result` dan `fsError`, jadi
  runtime tidak membuat nilai Hex selain string. Isi `fsError` di D35.
  `Console.error` sudah ada sejak T40. Pesan untuk nilai top-level kini
  menunjuk T51, dan error lanjutan dari parameter berlabel tidak
  dilaporkan dua kali.
- [x] **T51: Nilai top-level dan banyak file.** Urutan inisialisasi (D15),
  penamaan simbol per modul, test e2e dengan beberapa file.
  Setiap nilai top-level non-generik disimpan di global (IR baru: `global`,
  `set`, `dec gN`). Fungsi `init` menghitung semuanya sebelum `main`,
  modul demi modul dalam urutan resolver memuatnya (dependensi lebih dulu,
  file utama terakhir), lalu urutan teks; `hex_main` melepas global objek
  di akhir, jadi leak check tetap nol. `init` tidak dibuat kalau tidak ada
  yang dihitung. Nilai top-level generik (`let empty = []`) di-lower per
  pemakaian seperti nilai lokal. Nama fungsi dan global memakai nama modul
  (`Util.name`), dan simbolnya diberi nomor, jadi nama yang sama di modul
  lain tidak bentrok.
- [x] **T52: Sisa fitur inti.** Codegen argumen berlabel dan opsional,
  partial application, placeholder dan parameter `mut`.
  Catatan: fungsi mengambil parameternya dalam satu urutan tetap, yaitu
  posisional dulu lalu berlabel diurutkan menurut label, karena tipe fungsi
  yang hanya beda urutan label adalah tipe yang sama. Parameter opsional
  (default maupun `=?`) dioper sebagai `option`; default dihitung di dalam
  fungsi pada setiap panggilan yang tidak memberinya. `f(a, ...)` dan
  `f(_, b)` menjadi closure yang menyimpan fungsi dan argumen yang sudah
  dihitung di tempat panggilan. Checker: `let rec` tanpa anotasi kini
  mengenal label dan parameter opsionalnya sebelum memeriksa badannya, jadi
  panggilan rekursif boleh melewatkan argumen opsional. Parameter `mut`
  sudah jalan sejak T45; di sini diuji bersama label.

### F7. Tooling

- [x] **T53: `hex fmt`.** Komentar dipertahankan, printer kanonis (D18),
  `return` di baris terakhir dihapus. Test: idempoten
  (`fmt(fmt(x)) == fmt(x)`), `examples/m1` tidak berubah, snapshot untuk
  input berantakan.
  Catatan: printer gaya Wadler/Prettier di `hex-syntax/src/format`.
  - Komentar ditempel di batas item, statement, case, dan elemen daftar.
    Komentar di ujung baris menjaga jaraknya; komentar di tengah ekspresi
    pindah ke baris sendiri setelahnya.
  - Blok berisi satu statement boleh satu baris kalau muat. Badan fungsi
    berupa blok selalu dipecah. `switch` sebagai badan fungsi turun ke baris
    berikutnya, seperti di `shapes.hex`.
  - Rantai `->` yang pecah: satu `->` per baris, sejajar dengan awal rantai,
    seperti `examples/todo-api`. Closure sebagai argumen terakhir boleh
    tetap di baris pemanggilnya.
  - `return x` di baris terakhir badan fungsi menjadi `x`; `return` tanpa
    nilai dibiarkan.
  - Sebelum menulis, hasilnya di-parse ulang dan dibandingkan: AST harus
    sama dan jumlah komentar tidak berkurang; kalau tidak, file dibiarkan.
  - `hex fmt` tanpa argumen memformat semua `.hex` di direktori kerja,
    melewati direktori tersembunyi dan `target`. File dengan error sintaks
    tidak disentuh, dan exit code-nya 1.
  - Di `lib/std` tiga signature di atas 80 kolom akan dipecah; file stdlib
    belum diformat di commit ini.
- [x] **T54: `hex dev`.** Build dan jalankan; pantau file di akar modul
  dengan polling sekitar 200 ms; saat berubah, build ulang dan restart.
  Error compile ditampilkan tanpa keluar; argumen setelah `--` diteruskan ke
  program. Test: deteksi perubahan (unit) dan satu test integrasi dengan
  batas waktu.
  Catatan:
  - Yang dipantau: semua `.hex` di bawah direktori file yang di-build,
    termasuk subdirektori modul, melewati direktori tersembunyi dan
    `target`. Perubahan dikenali dari waktu ubah dan ukuran file. Setelah
    perubahan, `hex dev` menunggu satu putaran polling yang tenang sebelum
    build ulang.
  - Binary dibuat di direktori sementara, bukan di direktori kerja.
  - Program yang masih berjalan dihentikan (kill) sebelum build ulang.
    Program yang selesai sendiri dilaporkan dengan status keluarnya.
  - Reload halaman browser dari spec menunggu `Http` (M2).
  - Stdout program yang berjalan lama dulu tertahan di buffer runtime.
    Diselesaikan oleh D36 (A): ke terminal, stdout ditulis per baris.
- [x] **T55: Rapikan CLI.** Teks usage, `--release` (D19), exit code yang
  konsisten untuk error compile.
  Catatan:
  - Exit code sama untuk semua perintah: 0 berhasil; 1 untuk error di
    program atau build/format yang gagal; 2 untuk command line yang salah
    (`crates/hex-cli/src/cli.rs`). Perintah tidak dikenal kini exit 2;
    sebelumnya mencetak usage dengan 0.
  - `hex help <perintah>` dan `hex <perintah> --help`/`-h` menampilkan
    bantuan per perintah ke stdout dengan exit 0. Error command line
    menyebut `run hex <perintah> --help`.
  - Pesan error alat diawali `hex:` atau `hex <perintah>:`, tanpa
    `(os error N)` dari Rust.
  - `--release` sudah ada sejak T37 (D19); kini diuji: build jalan dan
    mencetak catatan LLVM.

### F8. Penutup

- [x] **T56: Penerimaan M1.** Semua `examples/m1` cocok dengan tabel di atas,
  leak check nol, `hex fmt` idempoten, `cargo fmt` dan `clippy` bersih, dicoba
  di Linux dan macOS. Perbarui status di `README.md`.
  Catatan, hasil di macOS 26.6 (aarch64, Rust 1.99.1):
  - Kelima `examples/m1` keluar persis seperti tabel dengan exit 0 dan
    `HEX_LEAK_CHECK=1` tanpa kebocoran, baik build biasa maupun
    `--release`.
  - `hex fmt` tidak mengubah `examples/m1` dan idempoten untuk contoh,
    stdlib, dan kode spec.
  - `cargo fmt --check` dan `cargo clippy --all-targets -- -D warnings`
    bersih; 315 test lolos.
  - Linux menyusul di T56a (`docs/plan-m2.md`): lolos di aarch64 dan
    x86-64.
  - `README.md` diperbarui.
