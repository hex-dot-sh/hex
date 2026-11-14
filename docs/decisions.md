# Keputusan dan pertanyaan

Dicatat saat membangun compiler. Format setiap entri:

## [tanggal] Judul singkat
- **Konteks:** bagian spec mana, dan apa yang ambigu
- **Opsi:** A, B, ...
- **Usulan:** opsi yang disarankan dan alasannya
- **Status:** terbuka / diputuskan (oleh siapa)

Nomor D1–D21 dirujuk dari `docs/plan-m1.md`.

---

## [2026-10-28] D1. Baris yang diawali `|`
- **Konteks:** Reference §1: baris baru tidak mengakhiri ekspresi kalau baris
  berikutnya diawali operator biner. `|` adalah bitwise or (§3, level 8),
  padahal lengan `switch` (§6) juga diawali `|` di baris baru. Akibatnya
  `| Rect({w, h}) => w * h` setelah `Float.pi * radius * radius` bisa terbaca
  sebagai `... * radius | Rect(...)`.
- **Opsi:** A. `|` di awal baris tidak pernah menyambung baris sebelumnya;
  bitwise or lintas baris ditulis dengan `|` di akhir baris.
  B. Hanya di dalam badan `switch`, `|` di awal baris memulai lengan baru.
  C. Ganti nama bitwise or (misalnya `lor` seperti ReScript); ini mengubah spec.
- **Usulan:** A. Aturannya tidak bergantung konteks, mudah dijelaskan di pesan
  error, dan semua contoh di spec tetap sah.
- **Keputusan:** tidak satu pun dari opsi di atas. Operator bitwise (`&`, `|`,
  `^`, `~`, `<<`, `>>`) dihapus dari bahasa, termasuk trait `Bits` sebagai
  penyedia operator. Operasi bit nanti disediakan sebagai fungsi biasa (jarang
  dipakai, bukan bagian M1). `|` hanya dipakai untuk lengan `switch`, varian
  dan or-pattern, jadi tidak pernah menyambung baris.
- **Dampak ke spec:** sudah diperbarui di doc spec pada 2026-10-28: reference
  §3 (`~x` dan level 5–8 dihapus, level dinomori ulang, satu butir baru),
  §8 (baris `Bits` dihapus), §14 (baris "Bitwise operators") dan stdlib §3
  (`Bits` dihapus dari daftar trait). `docs/spec/` disinkronkan.
- **Status:** diputuskan (Damaera, 2026-10-28)

## [2026-10-28] D2. Titik koma
- **Konteks:** Reference §1 menyebut "there are no semicolons", tetapi contoh
  di §5 menulis `_ => { total = total + 1; Ok(Http.text("ok")) }`.
- **Opsi:** A. `;` diterima sebagai pemisah pernyataan dalam satu baris (sama
  dengan baris baru), dan `hex fmt` mengubahnya jadi baris baru.
  B. `;` selalu error ("Hex has no semicolons; start a new line"), dan contoh
  §5 diperbaiki di doc spec.
- **Usulan:** B, karena §1 menyatakannya dengan tegas. A juga masuk akal kalau
  closure satu baris dengan dua pernyataan dianggap penting.
- **Keputusan:** B. Tidak ada titik koma; pernyataan berikutnya harus di baris
  baru. `;` menjadi error dengan saran memulai baris baru.
- **Dampak ke spec:** contoh di reference §5 (`Http.get("/hit", ...)`) sudah
  ditulis ulang tanpa `;` di doc spec pada 2026-10-28, dan `docs/spec/`
  disinkronkan.
- **Status:** diputuskan (Damaera, 2026-10-28)

## [2026-10-28] D3. `{`: blok atau record
- **Konteks:** `{ ... }` bisa berupa blok (§4) atau literal record (§7). `{x}`
  bisa berarti blok yang bernilai `x` atau record dengan satu field punning
  (punning dipakai di `{email, name: form.name}`, §4). Kondisi `if`/`while`
  juga langsung diikuti `{`, jadi `if x == {a: 1} {` ambigu.
- **Opsi:** A. Parser melihat token sesudah `{`: `...`, `nama:` atau `nama,`
  berarti record; selain itu blok. `{x}` adalah blok, record satu field ditulis
  `{x: x}`, dan `{}` adalah blok kosong `()`. Di kepala `if`, `while`, `switch`
  dan `for ... in`, literal record harus diberi kurung (seperti Rust).
  B. Ditentukan dari tipe yang diharapkan. Ini bergantung konteks dan
  mempersulit parser.
- **Usulan:** A.
- **Keputusan:** A.
- **Status:** diputuskan (Damaera, 2026-10-28)

## [2026-10-28] D4. Tipe literal angka tanpa sufiks
- **Konteks:** Reference §2 menyebut `int` dan `float` sebagai tipe "default",
  dan ada literal bersufiks (`7i32`). Tidak jelas apakah `let x: i32 = 7` sah.
- **Opsi:** A. Literal tanpa sufiks selalu `int` atau `float`; tipe lain wajib
  pakai sufiks. B. Seperti Rust: literal integer boleh bertipe integer apa pun
  menurut inferensi, dengan default `int`.
- **Usulan:** A untuk M1. Paling sederhana, sejalan dengan "nothing converts
  implicitly", pesan error bisa menyarankan sufiks, dan nanti bisa dilonggarkan
  ke B tanpa merusak program yang sudah ada.
- **Keputusan:** A.
- **Status:** diputuskan (Damaera, 2026-10-28)

## [2026-10-28] D5. Variabel tipe di anotasi
- **Konteks:** Reference §5: `let max = (a: 'a, b: 'a): 'a where 'a: Ord`.
  Di OCaml, `'a` dalam anotasi hanya variabel unifikasi (boleh berubah jadi
  `int`); di Rust dan TypeScript ia parameter generik yang kaku. Adanya
  `where 'a: Ord` lebih cocok dengan model kaku.
- **Opsi:** A. Kaku: `'a` berlaku untuk seluruh binding `let`; error kalau
  badan fungsi memaksanya jadi tipe konkret atau memakai trait yang tidak ada
  di `where`. B. Seperti OCaml.
- **Usulan:** A.
- **Keputusan:** A.
- **Status:** diputuskan (Damaera, 2026-10-28)

## [2026-10-28] D6. Format `Show`
- **Konteks:** Spec hanya memberi contoh (`[1.0, 3.0, NaN]`, `Some("empty")`,
  `["a", "b"]`), dan contoh M1 mengharapkan `BadAge(NotANumber("abc"))`. String
  di dalam struktur diberi kutip, tetapi `${c.name}` dan
  `Console.log("Hello, Hex!")` tidak. Aturan lengkapnya tidak ada.
- **Usulan:**
  - string dan char di tingkat atas (langsung di `${}` atau `Console.log`)
    dicetak apa adanya; di dalam struktur dicetak sebagai literal Hex dengan
    escape (`"abc"`, `'a'`);
  - int dalam desimal; float dalam bentuk terpendek yang round-trip dan selalu
    punya titik atau eksponen (`1.0`, `25.141592653589793`, `1e21`), serta
    `NaN`, `Infinity`, `-Infinity`, `-0.0`;
  - `true`/`false`, `()`;
  - array `[1, 2, 3]`, tuple `(1, "a")`, record `{name: "home", hits: 1}`
    menurut urutan deklarasi, dengan field `?` ditulis seperti literalnya
    (`age: 54`, dan tidak muncul kalau `None`);
  - varian `Red`, `Square(4.0)`, `Circle({radius: 1.0})`;
  - fungsi `<function>`, tipe ber-`@noShow` `<hidden>` (§8);
  - `Error.t`: lihat D7.
- **Keputusan:** sesuai usulan, dengan satu perubahan: field `?` selalu
  ditampilkan sebagai option, persis seperti saat dibaca
  (`{id: 2, name: "Linus", tags: [], age: Some(54)}`, dan `age: None` kalau
  kosong). Cara menampilkan `Ok(())` ikut D21 butir 4.
- **Status:** diputuskan (Damaera, 2026-10-28)

## [2026-10-28] D7. Keluaran saat program gagal
- **Konteks:** Reference §13: kalau `main` mengembalikan `Error`, Hex mencetak
  error itu lewat `Show` dan keluar dengan status 1; panic keluar dengan 101.
  Stdlib §3 menunjukkan format `Error.t` (`error: ...` lalu `caused by: ...`).
  Stream (stdout atau stderr), awalan untuk tipe error lain, dan format pesan
  panic tidak disebut.
- **Usulan:** semuanya ke stderr, dan stdout di-flush lebih dulu.
  - Error dari `main`: `error: <Show>`. Untuk `Error.t` memakai format berantai
    di stdlib §3, satu `  caused by: ...` per baris.
  - Panic: `panic: <pesan>` lalu `  at <file>:<baris>:<kolom>`. Panic bawaan
    memakai pesan tetap: `integer overflow`, `division by zero`,
    `index 5 out of bounds for array of length 3`.
- **Keputusan:** sesuai usulan.
- **Status:** diputuskan (Damaera, 2026-10-28)

## [2026-10-28] D8. Isi `args` di `main`
- **Konteks:** Reference §14 menetapkan argumen program sebagai parameter
  `main`, tetapi tidak menyebut apakah elemen pertamanya nama program.
- **Opsi:** A. Tanpa nama program. B. Seperti C, Go dan Rust: `args[0]` adalah
  nama program.
- **Usulan:** A. `Flag.parse(args)` di stdlib §6 dan `examples/todo-api`
  langsung mengurai flag, dan `hex dev -- --port 8080` meneruskan argumen
  setelah `--`.
- **Keputusan:** A.
- **Status:** diputuskan (Damaera, 2026-10-28)

## [2026-10-28] D9. Fungsi yang mengubah variabel pemanggil
- **Konteks:** Reference §4 (`items->Array.push(newItem)`) dan §7
  (`u.tags->Array.push("admin")`) mengubah variabel `let mut` milik pemanggil.
  Tetapi menurut §10, parameter `mut v` hanyalah salinan lokal: "the caller's
  data never changes", jadi pemanggil harus memakai nilai kembaliannya
  (`let buf = normalize(buf)`). Mekanisme untuk `Array.push` tidak dijelaskan.
- **Opsi:** A. Parameter "inout" khusus stdlib: penanda internal, dan
  argumennya harus tempat yang bisa diubah (variabel `let mut`, field `mut`,
  atau indeks lewat salah satunya). Pengguna belum bisa menulisnya.
  B. Sintaks inout untuk pengguna; ini fitur baru di luar spec.
  C. `push` mengembalikan array baru; ini bertentangan dengan contoh spec.
- **Usulan:** A untuk M1 (di M1 hanya `Array.push`). B diputuskan nanti.
- **Keputusan:** A. Inout untuk pengguna (B) tetap pertanyaan terbuka untuk
  milestone berikutnya.
- **Status:** diputuskan (Damaera, 2026-10-28)

## [2026-10-28] D10. Closure yang mengubah `let mut`
- **Konteks:** Reference §5 hanya membahas closure yang diberikan sebagai
  argumen (`items->Array.forEach(item => total = total + item.price)`). Tidak
  jelas apakah `let inc = () => total = total + 1` lalu `inc()` boleh, atau
  closure seperti itu yang disimpan di record.
- **Opsi:** A. Hanya closure yang ditulis langsung sebagai argumen ke parameter
  yang tidak lolos boleh mengubah `let mut`; selain itu error. B. Juga closure
  yang diikat `let`, asalkan closure itu sendiri tidak lolos (butuh analisis
  lebih luas).
- **Usulan:** A untuk M1. Ini cukup untuk `Array.forEach`, `Array.sort` dan
  nanti `Shared.modify`, dan B bisa ditambahkan belakangan tanpa merusak
  program.
- **Keputusan:** A.
- **Status:** diputuskan (Damaera, 2026-10-28)

## [2026-10-28] D11. Membuang nilai di posisi pernyataan
- **Konteks:** Spec tidak menyebut apakah nilai selain `unit` boleh dibuang di
  tengah blok. Contoh M1 menulis `let _ = parseAge("abc")?`, sedangkan §12
  memakai `hits->Shared.update(n => n + 1)`, yang mengembalikan nilai baru,
  sebagai pernyataan.
- **Opsi:** A. Semua nilai boleh dibuang. B. Hanya `unit`; selain itu perlu
  `let _ =`. C. Semua boleh dibuang kecuali `result` (error: "unused result;
  handle it with `?`, `switch` or `let _ =`"), seperti `#[must_use]` di Rust.
- **Usulan:** C. Error tidak bisa terlupakan begitu saja, dan kedua contoh di
  spec tetap sah.
- **Keputusan:** C.
- **Status:** diputuskan (Damaera, 2026-10-28)

## [2026-10-28] D12. API stdlib M1
- **Konteks:** Roadmap M1 meminta Int, Float, String, Array, Option, Result,
  Console dan Fs dasar, tetapi stdlib spec hanya mendaftar isi secara garis
  besar, tanpa signature. Semua contoh M1 juga memakai `Error.t` sebagai tipe
  error `main`, padahal `Error` tidak ada di daftar M1.
- **Usulan:** hanya fungsi yang disebut spec atau dipakai contoh, dengan data
  di argumen pertama:
  - `Int`: `parse` (desimal, tanda opsional) → `option<int>`, `toFloat`,
    `checkedAdd` → `option<int>`.
  - `Float`: `pi`, `nan`, `sqrt`, `isNaN`, `ieeeEqual`, `parse` →
    `option<float>`.
  - `String`: `length` (D13), `trim`, `split`, `startsWith`, `endsWith`,
    `chars` → `array<char>`, `slice(s, start, end)` (rentang byte; panic kalau
    di luar batas atau tidak di batas karakter).
  - `Array`: `length`, `get` → option, `make(n, v)`, `map`, `filter`,
    `reduce(xs, init, f)`, `forEach`, `push` (D9), `concat`, `join(xs, sep)`,
    `find` → option, `sort(xs)` (memakai Ord, mengembalikan array baru),
    `sortBy(xs, cmp)`. `Array.sum` (dipakai di overview) ditunda, karena Num
    tidak punya nilai nol.
  - `Option`: `map`, `flatMap`, `getOr`, `okOr`. `Result`: `map`, `flatMap`,
    `mapError`, `getOr`, `all`.
  - `Console`: `log`, `error` (ke stderr), untuk nilai apa pun yang punya Show.
  - `Error`: `t`, `make`, `fail`, `context`, `contextWith`, `message`,
    `causes`.
  - `Fs`: `readText`, `writeText`, dengan
    `type fsError = NotFound(string) | PermissionDenied(string) | Other(string)`.
  - `compare` (dari Ord) mengembalikan `int`: -1, 0 atau 1; `sortBy` memakai
    bentuk yang sama.
- **Keputusan:** sesuai usulan, termasuk `Error` di stdlib M1.
- **Status:** diputuskan (Damaera, 2026-10-28)

## [2026-10-28] D13. Satuan `String.length`
- **Konteks:** Reference §4 memakai `form.password->String.length < 8`, dan §2
  menyebut `String.slice` bekerja dengan rentang byte. Satuan `length` tidak
  disebut.
- **Opsi:** A. Byte UTF-8 (O(1), cocok dengan `slice`). B. Jumlah karakter
  Unicode (O(n)). C. Satuan UTF-16 seperti ReScript dan JavaScript.
- **Usulan:** A. Jumlah karakter tetap bisa didapat dengan
  `s->String.chars->Array.length`.
- **Keputusan:** A.
- **Status:** diputuskan (Damaera, 2026-10-28)

## [2026-10-28] D14. Modul di M1, tanpa hex.toml
- **Konteks:** Reference §13: program adalah paket dengan `hex.toml` dan
  `src/main.hex`. Contoh M1 berupa satu file tanpa `hex.toml`, dan CLI stub
  memakai `hex build <file.hex>`. Spec juga tidak menyebut apakah modul boleh
  saling bergantung melingkar.
- **Usulan:** di M1, direktori file yang di-build menjadi akar modul. `Foo.x`
  dicari di `foo.hex`, dan `Net.Http` di `net/http.hex`. File `_test.hex`
  diabaikan. Paket dengan `hex.toml` dimulai di M2 (todo-api). Ketergantungan
  melingkar antar file menjadi error yang menyebut rantainya, seperti OCaml.
- **Keputusan:** sesuai usulan. File lain di direktori hanya dibaca kalau
  modulnya dipakai, jadi file-file di `examples/m1` (masing-masing punya `main`)
  tidak saling mengganggu.
- **Status:** diputuskan (Damaera, 2026-10-28)

## [2026-10-28] D15. Nilai top-level
- **Konteks:** Top-level boleh berisi nilai seperti `let epsilon = 1e-9` (§9),
  tetapi spec tidak menyebut kapan ekspresi non-fungsi di top-level dihitung.
- **Opsi:** A. Sekali saat program mulai, sebelum `main`: per modul menurut
  urutan ketergantungan, lalu urutan teks. Panic di tahap ini keluar dengan
  101. B. Top-level hanya boleh berisi konstanta yang bisa dihitung saat
  compile.
- **Usulan:** A.
- **Keputusan:** A.
- **Status:** diputuskan (Damaera, 2026-10-28)

## [2026-10-28] D16. `@deriving(from)` dan konversi ke `Error.t`
- **Konteks:** Reference §8 menyebut `@deriving(from)` membuat From "for each
  wrapped error", dan stdlib §3 menyebut "any error converts into Error.t
  through ?, because every type implements Show". Detailnya tidak ada.
- **Usulan:**
  - From dibuat untuk setiap konstruktor dengan tepat satu payload; konstruktor
    lain dilewati. Dua konstruktor dengan payload bertipe sama menjadi error
    yang menyebut keduanya.
  - `?` mencoba berurutan: tipe yang sama (identitas), From hasil deriving,
    lalu `Error.t` dari tipe apa pun yang punya Show (pesannya hasil Show).
- **Keputusan:** sesuai usulan.
- **Status:** diputuskan (Damaera, 2026-10-28)

## [2026-10-28] D17. Detail operasi integer
- **Konteks:** Reference §3 menyebut `>>` sebagai "arithmetic shift right",
  yang tidak jelas untuk tipe unsigned. Shift sejauh lebar tipe atau lebih,
  dan tanda hasil `%`, juga tidak disebut.
- **Usulan:** `>>` aritmetika untuk signed dan logis untuk unsigned (seperti
  Rust). Jumlah shift negatif atau ≥ lebar tipe → panic (sejalan dengan
  "overflow panics in every build"). `%` mengikuti `/` yang memotong ke nol,
  jadi tandanya ikut pembilang (`-7 % 3 == -1`). `%` dengan nol dan
  `MIN / -1` → panic.
- **Keputusan:** bagian shift gugur karena operator bitwise dihapus (D1).
  Bagian pembagian sesuai usulan: `/` memotong ke nol, tanda `%` ikut
  pembilang, `%` dengan nol dan `MIN / -1` panic.
- **Status:** diputuskan (Damaera, 2026-10-28)

## [2026-10-28] D18. Gaya `hex fmt`
- **Konteks:** Spec hanya menyebut "one canonical formatter, no options", tanpa
  gayanya.
- **Usulan:** ikuti gaya kode di spec dan `examples/`: indentasi 2 spasi,
  lengan `|` sejajar dengan `switch`, lebar baris 100, koma di akhir untuk
  daftar multi-baris, spasi di sekitar operator biner, `return` di baris
  terakhir dihapus (§4). Komentar di ujung baris mempertahankan jaraknya.
  File di `examples/m1` dianggap sudah kanonis.
- **Keputusan:** sesuai usulan, tetapi lebar baris maksimum 80. Komentar di
  ujung baris tidak dihitung dalam lebar, karena tidak bisa dipecah. Dengan
  aturan itu semua kode di `examples/m1` muat; beberapa baris di
  `examples/todo-api` (83–92 kolom) akan dipecah oleh `hex fmt`.
- **Status:** diputuskan (Damaera, 2026-10-28)

## [2026-10-28] D19. Perilaku CLI di M1
- **Konteks:** Spec menyebut `hex build --release` (LLVM, baru di M3) dan
  `--target`, tetapi tidak menyebut lokasi binary hasil build.
- **Usulan:** binary ditulis ke direktori kerja dengan nama file tanpa `.hex`
  (`hex build examples/m1/hello.hex` menghasilkan `./hello`, seperti
  `go build`). Di M1, `--release` memakai Cranelift dengan optimasi `speed`
  dan mencetak catatan bahwa LLVM menyusul di M3. `--target` menjadi error
  "not supported yet". Opsi `-o` tidak ditambahkan karena tidak ada di spec.
- **Keputusan:** sesuai usulan.
- **Status:** diputuskan (Damaera, 2026-10-28)

## [2026-10-28] D20. Range di luar `for`
- **Konteks:** Reference §6 punya `for i in 0 to 9` dan menyebut "any
  Iterable: arrays, maps, ranges", tetapi tidak jelas apakah `0 to 9` adalah
  ekspresi biasa yang menghasilkan nilai range.
- **Usulan:** di M1, `a to b` dan `a downto b` hanya boleh di kepala `for`.
  Nilai range umum diputuskan bersama `Iter`, yang belum masuk M1.
- **Keputusan:** sesuai usulan.
- **Status:** diputuskan (Damaera, 2026-10-28)

## [2026-10-28] D21. Tafsiran kecil lainnya
- **Konteks:** Hal-hal kecil yang tidak ditulis di spec tetapi perlu
  diputuskan untuk lexer, parser dan type checker. Setiap butir bisa disetujui
  atau dikoreksi sendiri-sendiri.
- **Usulan:**
  1. Identifier hanya memakai huruf ASCII, angka dan `_`.
  2. `'a'` (dengan kutip penutup) adalah char; `'a` tanpa kutip penutup adalah
     variabel tipe.
  3. Float harus punya angka di kedua sisi titik (`1.0`, bukan `1.` atau
     `.5`), supaya `1..9` terbaca sebagai range. Literal `0x`, `0o` dan `0b`
     selalu integer, jadi `0x1f32` adalah int.
  4. `C()` untuk konstruktor berarti `C(())`, seperti `Ok()`, baik di ekspresi
     maupun di pola.
  5. `return` tanpa nilai berarti `return ()`.
  6. `panic` bukan keyword (tidak ada di daftar §1), melainkan fungsi bawaan
     bertipe `string => 'a`. Karena itu ia cocok di tipe apa pun.
  7. `if` tanpa `else`: cabang `then` harus bertipe `unit` atau tidak pernah
     selesai.
  8. Generalisasi: hanya binding `let` (bukan `let mut`) yang nilainya fungsi,
     konstruktor atau literal (value restriction seperti OCaml).
  9. Variabel tipe yang tersisa setelah inferensi (misalnya di
     `Console.log([])`) diisi `unit` kalau `unit` memenuhi batasannya; kalau
     tidak (misalnya Num), error yang meminta anotasi.
  10. `Show` untuk konstruktor dengan payload `()` ditulis tanpa isi:
      `Ok()`, cocok dengan butir 4 (muncul dari D6).
  11. `-` tepat di depan literal angka dihitung sebagai literal negatif saat
      cek rentang, jadi `-9223372036854775808` sah (muncul dari D17).
- **Keputusan:** semua butir 1–11 disetujui.
- **Status:** diputuskan (Damaera, 2026-10-28)

## [2026-10-28] D22. Pembersihan saat task panic (untuk M2)
- **Konteks:** Reference §11 dan §12: `panic` hanya menghentikan task-nya, dan
  `Task.isolate` mengubahnya jadi `Error`. Stdlib §1 menjanjikan "resources
  close themselves when their last reference drops". Spec tidak menyebut apa
  yang terjadi pada nilai ber-RC dan resource (file, socket, `Drop` Rust untuk
  `#[hex::opaque]`) yang masih dipegang task saat panic. Kalau stack task
  dibuang begitu saja, referensinya tidak pernah dilepas. Di M1 belum relevan,
  karena panic langsung mengakhiri proses (D7).
- **Opsi:** A. Unwinding dengan pembersihan, seperti Rust: setiap panggilan
  yang bisa panic diberi landing pad yang menurunkan RC nilai yang masih hidup
  di frame itu, lalu unwind berlanjut sampai batas task. B. Dibiarkan bocor.
  C. Flag "panic" dicek setelah setiap panggilan, seperti `throws` di Swift.
  D. Setiap task mencatat resource miliknya, dan catatan itu dibersihkan saat
  task mati.
- **Usulan:** A.
  - Jalur normal tidak berubah; tabel unwind hanya dibaca saat panic.
  - Saat unwind hanya penurunan RC dan drop bawaan yang jalan. Tidak ada kode
    pengguna, karena Hex tidak punya destructor, `defer` atau `finally`.
  - Panic di tengah unwind (misalnya `Drop` Rust yang panic) langsung
    mengakhiri proses dengan status 101.
  - Request arena (Performance plan, prioritas 1) membuang memori request
    sekaligus, jadi unwind hanya mengurus nilai di luar arena dan resource.
  - B membuat server yang punya endpoint bug kehabisan file descriptor dan
    memori. C memperlambat setiap panggilan demi kejadian yang jarang. D tidak
    menangani memori di luar arena, dan nilai yang dibagi antar task tidak
    bisa dianggap milik satu task.
  - Biaya: binary sedikit lebih besar. Cranelift punya `try_call` dengan
    exception table dan landing pad (dipakai rustc_codegen_cranelift untuk
    unwinding), tetapi tabel dan unwinder harus dibangun di runtime Hex, dan
    status fitur itu perlu dicek lagi di M2. LLVM sudah lengkap. Di M3,
    landing pad harus dirancang bersama Perceus.
- **Sub-pertanyaan:** kalau closure di `Shared.modify` panic setelah sebagian
  nilai diubah di tempat, task lain bisa melihat nilai setengah berubah.
  Opsi: (a) perubahan dibatalkan dan `Shared` tetap berisi nilai lama;
  `modify` memegang versi lama sampai closure selesai, sehingga perubahan di
  tempat jadi copy-on-write (murah untuk `Map`/`Set`, satu salinan penuh untuk
  array). (b) Seperti Rust: `Shared` ditandai rusak, dan setiap akses
  berikutnya ikut panic. Usulan: (a), karena sejalan dengan "a change is never
  visible through another name".
- **Keputusan:** A, dan (a) untuk `Shared.modify`.
- **Status:** diputuskan (Damaera, 2026-10-29)

## [2026-10-28] D23. Baris baru di dalam string
- **Konteks:** Reference §2 tidak menyebut apakah literal `"..."` boleh berisi
  baris baru mentah (string multi-baris). Tidak ada contoh di spec atau
  `examples/` yang memakainya. Muncul di T06.
- **Opsi:** A. Dilarang: baris baru mentah di dalam `"..."` adalah error, dan
  pesannya menyarankan `\n`. B. Boleh, seperti ReScript dan Rust; baris baru
  ikut menjadi isi string.
- **Usulan:** A untuk M1, dan berlaku juga untuk template string (T07).
  - String yang lupa ditutup dilaporkan di baris tempat ia dibuka, tidak
    menelan sisa file.
  - Bisa dilonggarkan ke B nanti tanpa merusak program yang sudah ada
    (alasan yang sama dengan D4).
- **Keputusan:** A, termasuk untuk template string (T07).
- **Tafsiran di T07:** satu template string, termasuk kode di dalam `${ }`,
  harus muat di satu baris. `${` yang belum ditutup di akhir baris
  dilaporkan di baris itu, tidak menelan sisa file.
- **Status:** diputuskan (Damaera, 2026-10-28)

## [2026-10-28] D24. Urutan argumen berlabel dan posisional
- **Konteks:** Reference §5 menulis "Labeled arguments (`~name`) can be
  passed in any order, after the positional ones." Tetapi contoh spec sendiri
  menaruh argumen berlabel lebih dulu: `Task.timeout(~ms=5000, () => ...)` di
  reference §12 dan `layout(~title="Todos", [...])` di stdlib §5, yang
  definisinya juga berlabel lebih dulu
  (`(~title: string, children: array<Html.t>) =>`). Muncul di T18 saat
  mem-parse blok kode spec.
- **Opsi:** A. Seperti ReScript: argumen dan parameter berlabel boleh di
  mana saja; posisional dicocokkan menurut urutan di antara sesamanya.
  Kalimat di §5 dibaca sebagai "labeled ones in any order". B. Ketat sesuai
  kalimat §5: berlabel selalu setelah posisional (parser T13 sekarang), dan
  kedua contoh spec diperbaiki menjadi `Task.timeout(() => ..., ~ms=5000)`
  dan `layout([...], ~title="Todos")`.
- **Usulan:** A. Kedua contoh menunjukkan pola yang wajar: opsi pendek di
  depan, lalu closure atau daftar anak yang panjang di belakang. Aturan B
  memaksa opsi pendek ditulis setelah blok yang panjang.
- **Keputusan:** A. Argumen berlabel tetap dikerjakan di M1 (T32, T52).
- **Dampak ke spec:** kalimat di reference §5 perlu diubah di doc spec,
  misalnya menjadi "Labeled arguments (`~name`) can be passed in any order,
  before, between or after the positional ones", lalu `docs/spec/`
  disinkronkan.
- **Status:** diputuskan (Damaera, 2026-10-28)

## [2026-10-28] D25. `Fs.open` memakai keyword `open`
- **Konteks:** `open` ada di daftar keyword reference §1, tetapi stdlib §4
  memakai `Fs.open("app.log", ~mode=Fs.Append)`. Parser menolak keyword
  sebagai nama setelah `.`, dan stdlib tidak bisa mendeklarasikan
  `let open = ...`. `Fs.open` tidak termasuk API M1 (D12). Muncul di T18.
- **Opsi:** A. Ganti nama di spec menjadi `Fs.openFile`. B. `open` menjadi
  keyword kontekstual, yang hanya berarti `open` di awal item atau
  pernyataan; di tempat lain ia nama biasa. Daftar keyword §1 berubah.
  C. Tambah sintaks untuk memakai keyword sebagai nama (seperti `\"open"` di
  ReScript). Ini fitur baru di luar spec.
- **Usulan:** A. Tidak mengubah tata bahasa, dan nama lebih jelas di sisi
  pemanggil.
- **Status:** terbuka (diputuskan sebelum `Fs.open` dibuat di M2). Blok
  stdlib §4 dikecualikan dari test korpus T18 sampai diputuskan.

## [2026-10-28] D26. `Ord` mencakup `Eq`
- **Konteks:** Reference §8 memberi `Eq` untuk `==`/`!=` dan `Ord` untuk
  `<`, `<=`, `>`, `>=`, `compare`, tetapi tidak menyebut apakah `Ord`
  mencakup `Eq`. Ini penting untuk variabel tipe kaku (D5): dengan
  `where 'a: Ord`, apakah `a == b` sah? Muncul di T22.
- **Opsi:** A. `Ord` mencakup `Eq`, seperti Rust (`Ord: Eq`) dan Haskell,
  jadi `where 'a: Ord` cukup untuk `==` dan `<`. B. Terpisah, jadi perlu
  `where 'a: Eq, 'a: Ord`.
- **Usulan:** A. Urutan total selalu memberi kesamaan, dan tipe yang punya
  `Ord` otomatis juga punya `Eq` (keduanya hilang bersama lewat `@noEq`).
  Tipe yang dicetak menulis `where 'a: Ord` saja.
- **Keputusan:** A.
- **Status:** diputuskan (Damaera, 2026-10-28)

## [2026-10-28] D27. Nama tipe dan konstruktor ganda
- **Konteks:** Plan T24 meminta error untuk nama ganda, tetapi spec tidak
  menyebut apakah dua `type` bernama sama, atau dua tipe dengan konstruktor
  bernama sama, boleh ada dalam satu modul. Nilai boleh dibayangi
  (`let port = port + 1`). Untuk field, §7 sudah menjawab: boleh dipakai
  beberapa tipe, dan pemakaiannya perlu anotasi.
- **Opsi:** A. Error kalau nama tipe atau nama konstruktor sudah ada di modul
  yang sama, termasuk konstruktor yang sama di dua tipe berbeda. Tipe dan
  konstruktor di prelude (`result`, `Error`, ...) tetap boleh dibayangi.
  B. Seperti OCaml dan ReScript: definisi berikutnya membayangi yang lama,
  dan ambiguitas diselesaikan lewat tipe yang diharapkan.
- **Usulan:** A. Tidak ada aturan disambiguasi konstruktor di spec, dan
  bayangan diam-diam membuat pesan error membingungkan.
- **Keputusan:** A.
- **Status:** diputuskan (Damaera, 2026-10-28)

## [2026-10-29] D28. Memperluas tipe record (type spread)
- **Konteks:** Di TypeScript, `interface B extends A` dan `A & {...}` sangat
  sering dipakai. Spec hanya punya spread nilai (`{...u, id: 99}`, reference
  §7) dan record nominal; belum ada cara menurunkan tipe record dari tipe
  lain. `extends` di TS sebenarnya mengerjakan tiga hal: (1) memakai ulang
  deklarasi field, (2) subtipe (`B` boleh dipakai di tempat `A`), (3) fungsi
  atas "apa saja yang punya field X". Ini fitur baru di luar spec.
- **Opsi:**
  A. Type spread seperti ReScript 11, hanya untuk (1):
  `type admin = {...user, perms: array<string>}`. Field disalin saat
  deklarasi; `admin` tipe nominal baru tanpa hubungan dengan `user`.
  B. A ditambah subtipe atau konversi implisit untuk (2).
  C. Tidak ada fitur baru; pakai komposisi `{user: user, perms: ...}`.
- **Usulan:** A, dengan aturan:
  - Spread boleh lebih dari satu dan di posisi mana pun:
    `{...a, ...b, x: int}`. Sumbernya harus tipe record (bukan varian, alias
    tuple atau variabel tipe).
  - Nama field yang sama dua kali (dari spread mana pun atau field biasa)
    adalah error; tidak ada menimpa field atau mengganti tipenya.
  - Tipe generik disebar dengan argumennya (`{...page<'a>, next: int}`), dan
    variabel tipenya harus dideklarasikan di tipe baru.
  - Modifier `mut` dan `?` serta atribut field (`@json.key`, `@json.skip`,
    ...) ikut tersalin. `@deriving` dan atribut tingkat tipe tidak ikut;
    masing-masing tipe memilih sendiri.
  - Menyebar tipe `opaque` dari modul lain adalah error, karena membuka
    fieldnya. Tipe `pub` biasa boleh.
  - Tipe yang menyebar dirinya sendiri, langsung atau berputar, adalah
    error, juga dengan `type rec`.
  - Tidak ada subtipe dan tidak ada konversi implisit (B ditolak): record
    disimpan unboxed sehingga offset field bisa berbeda, subtipe membuat satu
    fungsi harus menerima banyak layout (bertabrakan dengan monomorphization),
    dan subtipe ditambah inferensi menghasilkan error yang buruk. Konversi
    ditulis sebagai fungsi biasa. Coercion eksplisit `(a :> user)` yang
    menyalin field bisa dipertimbangkan nanti sebagai keputusan terpisah.
  - (3) ditangani lewat trait buatan pengguna setelah M1, bukan lewat record.
  - Karena lebih banyak tipe berbagi nama field, aturan "tipe ditebak dari
    field yang dipakai" (§7) lebih sering ambigu. Pesan error untuk kasus
    itu harus menyebut tipe-tipe kandidat dan menyarankan anotasi.
  - Implementasinya hanya di parser (sintaks spread di deklarasi tipe) dan
    checker (ekspansi saat deklarasi dibaca); codegen tidak berubah.
- **Keputusan:** A dengan aturan di atas, tanpa subtipe. Dikerjakan di sisa
  M1 sebagai T31a (sesudah T31, karena aturan `opaque` butuh modul).
  Diimplementasikan di T31a sesuai aturan di atas; spread juga berlaku di
  inline record (`Signup({...user, at: int})`), karena keduanya deklarasi
  record dengan parser yang sama.
- **Dampak ke spec:** `docs/spec/reference.md` diperbarui pada 2026-10-29:
  §7 (contoh `type admin` dan butir "Type spread") dan §14 (baris "Record
  extension"). Doc spec diperbarui dengan isi yang sama pada 2026-10-29.
- **Status:** diputuskan (Damaera, 2026-10-29)

## [2026-10-29] D29. Detail modul di M1
- **Konteks:** Reference §9 dan D14 memberi garis besar modul, tetapi
  beberapa hal tidak disebut. Muncul di T31.
- **Usulan:**
  1. Item tanpa `pub`, termasuk di dalam `module` bersarang, terlihat di
     seluruh file yang sama (tabel §9: "This file only"). Dari file lain hanya
     item `pub` dan `pub(package)` yang terlihat; keduanya sama di M1 karena
     baru ada satu paket.
  2. `open M` membawa semua item `M` yang terlihat dari tempat itu: di file
     yang sama semuanya, dari file lain yang `pub`. `include M` sama, dan
     itemnya juga menjadi anggota modul yang meng-include dengan visibilitas
     aslinya.
  3. Nama modul `A` dicari berurutan: modul bersarang atau hasil `open` di
     scope, lalu file `a.hex` atau direktori `a/` (D14), lalu modul stdlib.
     File pengguna menutupi modul stdlib yang bernama sama.
  4. `opaque type t = ...` yang berupa alias: di luar file, `t` adalah tipe
     baru yang tidak cocok dengan representasinya. Di dalam file keduanya
     saling cocok. Fungsi publik memberi `t` ke luar kalau anotasinya
     menyebut `t`, seperti `make` di §9.
  5. Siklus antar file dilaporkan di rujukan yang menutup siklus, dengan
     rantainya. Ketergantungan dihitung dari rujukan yang benar-benar dipakai.
     File juga tidak bisa merujuk dirinya sendiri lewat namanya (`Main.x` di
     `main.hex`).
  6. Modul bersarang hanya terlihat setelah definisinya, dan tidak bisa
     merujuk dirinya sendiri, seperti `let`.
- **Keputusan:** sesuai usulan, butir 1–6.
- **Status:** diputuskan (Damaera, 2026-10-29)

## [2026-10-29] D30. Preemption untuk task yang sibuk menghitung (untuk M2)
- **Konteks:** Overview (Concurrency) dan reference §12: scheduler M:N
  "parks tasks on io", dan "cancellation takes effect at io calls and other
  suspension points". Spec tidak menyebut apakah task yang menghitung tanpa io
  (loop panjang, rekursi lewat tail call) tetap digilir. Kalau tidak, satu task
  bisa menguasai satu thread scheduler: task lain di thread itu tertunda, dan
  `Task.timeout` serta pembatalan tidak pernah sampai ke task tersebut.
- **Opsi:** A. Kooperatif murni: task hanya berganti di io dan titik suspensi
  lain. B. Compiler menyisipkan pengecekan murah di setiap putaran loop dan di
  awal setiap fungsi (termasuk tail call): penghitung jatah per task, seperti
  "reductions" di BEAM. Kalau jatahnya habis, task menyerah ke scheduler, dan
  pembatalan ikut dicek di titik itu. C. Preemption lewat sinyal OS, seperti
  Go sejak 1.14: thread bisa diinterupsi di titik mana pun.
- **Usulan:** B.
  - Titik pergantian selalu di tempat yang diketahui compiler, jadi keadaan
    RC dan nilai yang masih hidup selalu konsisten. C bisa menginterupsi di
    tengah urutan `inc`/`dec`.
  - Biayanya satu pengurangan dan satu cabang per putaran loop atau panggilan.
    Untuk loop pendek yang terbukti terbatas, pengecekan bisa dihapus
    (check elimination, Performance plan, prioritas 3).
  - Titik yang sama dipakai untuk `Task.timeout` dan pembatalan, sehingga
    "other suspension points" punya arti yang jelas.
  - A tidak cocok untuk server: satu request yang menghitung lama menahan
    request lain di thread yang sama.
- **Dampak ke M1:** tidak ada, karena M1 belum punya task.
- **Keputusan:** B, sesuai usulan.
- **Status:** diputuskan (Damaera, 2026-10-29)

## [2026-10-29] D31. Kapan nilai dilepas
- **Konteks:** Reference §12: `for x in rx` "receives until the last sender is
  dropped". Stdlib §1: file dan koneksi "close when their last reference
  drops". Spec tidak menyebut apakah referensi dilepas setelah penggunaan
  terakhirnya atau di akhir blok yang memuatnya. Beberapa contoh di spec
  bergantung pada jawabannya:
  - §12: `tx` dibuat di luar `Task.scope`. Penerima hanya berhenti kalau `tx`
    dilepas setelah penggunaan terakhirnya; kalau baru di akhir blok, program
    menunggu selamanya.
  - §10: `let buf = normalize(buf)` dengan komentar "buf is not used again,
    so v is changed in place". Kalau `buf` yang lama baru dilepas di akhir
    blok, rc-nya 2 dan array itu disalin.
- **Opsi:** A. Dilepas setelah penggunaan terakhir, seperti Perceus (Koka,
  Lean 4) dan Swift. B. Dilepas di akhir blok, seperti `Drop` di Rust dan RAII
  di C++.
- **Usulan:** A, dan berlaku sejak M1.
  - Reference counting sederhana di T35 sudah melepas nilai setelah
    penggunaan terakhirnya, sehingga perilakunya tidak berubah saat Perceus
    masuk di M3 (kapan file ditutup, kapan channel berakhir, kapan
    copy-on-write tidak perlu menyalin).
  - Hex tidak punya destructor buatan pengguna, jadi satu-satunya efek yang
    terlihat adalah kapan resource bawaan ditutup dan kapan channel berakhir.
  - Konsekuensi untuk M2: `Task.scope` melepas closure-nya sebelum menunggu
    task anak, supaya contoh §12 selesai.
- **Keputusan:** A, sesuai usulan, berlaku sejak M1.
- **Status:** diputuskan (Damaera, 2026-10-29)

## [2026-10-29] D32. Detail argumen berlabel dan partial
- **Konteks:** Reference §5 dan D24 memberi aturan dasar argumen berlabel,
  `...` dan `_`, tetapi beberapa hal tidak disebut. Muncul di T32.
- **Usulan:**
  1. Anotasi parameter `=?` adalah tipe di dalam fungsi, seperti contoh
     `~port: option<int>=?` di §5; pemanggil memberi `int`. Anotasi yang bukan
     `option` adalah error yang menyarankan `option<int>` atau default. Belum
     ada cara meneruskan `option` yang sudah ada (seperti `age: ?x` di
     record); bisa ditambahkan nanti.
  2. Di tipe yang dicetak, parameter dengan default dan `=?` sama-sama
     ditulis seperti field opsional: `(~name: string, ~greeting?: string) =>
     string`.
  3. Tanpa `...`, parameter opsional yang tidak diberi memakai default-nya.
     Dengan `...`, semua parameter yang belum diberi, termasuk yang opsional,
     tetap terbuka di fungsi baru. `f(1, 2, ...)` yang lengkap menghasilkan
     `() => ...`.
  4. Satu `_` per panggilan, dan `_` tidak bisa digabung dengan `...`. Di
     pipe, nilai yang di-pipe masuk ke tempat `_`, seperti ReScript:
     `"t"->tag(1, _)` adalah `tag(1, "t")`.
  5. Dua tipe fungsi cocok kalau parameter posisionalnya cocok berurutan, dan
     parameter berlabelnya cocok menurut label (urutan bebas), dengan
     opsionalitas yang sama. Fungsi tidak otomatis kehilangan parameter
     opsional saat diberikan sebagai nilai.
  6. `...` atau `_` pada fungsi yang tipenya belum diketahui (misalnya
     parameter tanpa anotasi) adalah error yang meminta anotasi.
  7. Sintaks tipe fungsi di anotasi belum bisa menulis parameter berlabel;
     spec tidak menyebutnya dan stdlib M1 (D12) tidak membutuhkannya.
- **Keputusan:** sesuai usulan, butir 1–7.
- **Status:** diputuskan (Damaera, 2026-10-29)

## [2026-10-29] D33. Detail stdlib M1 dan program
- **Konteks:** T33 membaca signature stdlib dari `lib/std/*.hex`. D12 memberi
  daftar fungsinya, tetapi beberapa hal tidak disebut. Muncul di T33.
- **Usulan:**
  1. File stdlib berisi `let name: type`, boleh dengan `where 'a: Ord`, dan
     atribut internal yang hanya sah di stdlib: `@inout(i)` (D9),
     `@stores(i)` dan `@onTask(i)` (§5). Di program pengguna, `let` tanpa
     nilai adalah error.
  2. `std/prelude.hex` dibaca sebelum setiap file. Isinya
     `type fsError = NotFound(string) | PermissionDenied(string) |
     Other(string)` (D12) dan `compare: ('a, 'a) => int where 'a: Ord`.
     Konstruktor `NotFound` dan lainnya ada di scope dan boleh dibayangi
     (D27).
  3. `Error.t` dideklarasikan sebagai record opaque `{message, causes}`.
     Isinya hanya terlihat di `std/error.hex`.
  4. Di M1 setiap tipe punya Show, termasuk fungsi (`<function>`), jadi syarat
     `'e: Show` di `main` dan konversi `?` ke `Error.t` (D16) selalu
     terpenuhi sampai `@noShow` ada.
  5. Milestone di pesan "not supported yet": `trait`/`impl` M4,
     `@deriving(json)` dan `@json.*` M2, `@deriving(flags)` dan
     `@deriving(sql)` M5, `@noShow`/`@noEq` "a later milestone" (tidak ada di
     roadmap).
  6. Modul stdlib yang belum punya signature (Http, Task, Json, ...) tetap
     tidak dicek sampai milestone-nya.
- **Pertanyaan terbuka:** `examples/todo-api` (target M2) memakai dua hal di
  luar D12: `Int.compare(a.id, b.id)`, padahal M1 hanya punya `compare` di
  prelude; dan `Array.sort(byId)` dengan comparator, padahal D12 memberi
  `sort(xs)` (memakai Ord) dan `sortBy(xs, cmp)`. Opsi: A. Ubah contoh menjadi
  `compare(a.id, b.id)` dan `Array.sortBy(byId)`. B. Tambah `Int.compare` dan
  ubah `sort` agar menerima comparator. Usulan: A, karena tidak menambah API.
- **Keputusan:** butir 1–6 sesuai usulan; untuk todo-api opsi A
  (`store.hex` memakai `compare` dan `Array.sortBy`).
- **Status:** diputuskan (Damaera, 2026-10-29)

## [2026-10-29] D34. Closure yang hanya membaca `let mut` yang diubah closure lain
- **Konteks:** D10 (opsi A) mengizinkan closure yang ditulis langsung sebagai
  argumen ke parameter "on the spot" mengubah `let mut`. Reference §5:
  "Other closures capture the variable's value at the moment they are
  created." Tidak jelas apa yang dilihat closure yang hanya *membaca*
  variabel itu, sementara variabel tersebut diubah closure lain. Contoh:
  `let before = () => n`, lalu `each([5], x => n = n + x)`, lalu `before()`.
  Muncul di T45.
- **Opsi:** A. Hanya closure yang mengubah variabel (langsung atau lewat
  closure di dalamnya) yang berbagi variabel itu. Closure lain menyalin
  nilainya saat dibuat, jadi `before()` memberi nilai lama. B. Setiap closure
  yang ditulis di posisi on-the-spot juga berbagi, walaupun hanya membaca.
  Closure lain tetap menyalin.
- **Usulan:** A. Aturannya sederhana, tidak bergantung pada parameter
  fungsi yang dipanggil, dan sesuai kalimat §5 untuk semua closure yang
  tidak mengubah. Perbedaannya hanya terlihat kalau satu panggilan menerima
  closure yang mengubah dan closure lain yang membaca, dan ini jarang.
- **Catatan implementasi:** variabel yang diubah closure disimpan di "box"
  (objek ber-RC dengan satu field) yang dipakai bersama fungsi dan closure
  itu, bukan pointer ke slot stack seperti tertulis di plan T45. Box
  memakai IR yang sudah ada (field dan store), dan escape analysis di M3
  bisa memindahkannya ke stack.
- **Keputusan:** A.
- **Status:** diputuskan (Damaera, 2026-10-29)

## [2026-10-29] D35. Isi `fsError`
- **Konteks:** D12 menetapkan `type fsError = NotFound(string) |
  PermissionDenied(string) | Other(string)`, tetapi tidak menyebut isi
  string-nya. Juga tidak disebut apa yang terjadi kalau isi file bukan UTF-8
  (D13: string selalu UTF-8). Muncul di T50.
- **Usulan:**
  - `NotFound` dan `PermissionDenied` berisi path seperti yang diberikan
    pemanggil, supaya bisa dicocokkan dan pesannya jelas tanpa teks sistem.
  - `Other` berisi path lalu deskripsi sistem, misalnya
    `"logs: Is a directory"`, tanpa kode OS.
  - File yang bukan UTF-8 menjadi `Other("<path>: the file is not UTF-8
    text")`.
  - Folder induk yang tidak ada saat `writeText` menjadi `NotFound(path)`.
- **Keputusan:** sesuai usulan.
- **Status:** diputuskan (Damaera, 2026-10-29)

## [2026-10-29] D36. Buffer stdout untuk program yang berjalan lama
- **Konteks:** Runtime menahan stdout dalam buffer 8 KB dan baru menulisnya
  saat program selesai, saat panic, atau sebelum ada tulisan ke stderr (T38,
  D7). Untuk program M1 yang langsung selesai, ini cepat dan benar. Tetapi
  `hex dev` (T54) dibuat untuk program yang berjalan terus, seperti server di
  M2: `Console.log` dari program seperti itu baru muncul setelah 8 KB
  terkumpul. Spec tidak menyebut kapan stdout ditulis. Muncul di T54.
- **Opsi:**
  - A. Seperti stdio C: per baris kalau stdout adalah terminal, buffer 8 KB
    kalau stdout pipe atau file. Di `hex dev` di terminal, log langsung
    muncul.
  - B. Selalu per baris. Paling sederhana, tetapi lebih lambat untuk program
    yang mencetak banyak ke file atau pipe.
  - C. Tetap seperti sekarang, dan baru dibahas lagi bersama `Http` di M2.
- **Usulan:** A. Untuk tahu apakah stdout terminal, runtime butuh
  `isatty`; tanpa crate `libc` itu bisa lewat `std::io::IsTerminal` dari
  library standar Rust, jadi tanpa dependency baru.
- **Keputusan:** A.
- **Status:** diputuskan (Damaera, 2026-10-29)

## [2026-10-29] D37. Penerimaan M1 hanya di macOS
- **Konteks:** T56 meminta M1 dicoba di Linux dan macOS, dan roadmap M1
  menyebut platform Linux dan macOS. Pemeriksaan di Linux lewat Docker
  dihentikan karena disk mesin pengembangan hampir penuh.
- **Keputusan:** M1 diterima dengan pemeriksaan di macOS (aarch64) saja.
  Linux belum teruji. Kode untuk Linux sudah ada, yaitu flag link
  `-lpthread -ldl -lm -lrt -lutil` (T37), tetapi belum pernah dijalankan.
  Yang paling mungkin berbeda: format object (ELF vs Mach-O), ABI aarch64
  Apple vs Linux, x86_64, dan pesan error sistem di `Fs`. Uji Linux
  dilakukan nanti, misalnya di CI.
- **Status:** diputuskan (Damaera, 2026-10-29). Ditindaklanjuti oleh T56a:
  Linux aarch64 dan x86-64 lolos.

## [2026-10-29] D38. Library HTTP/1.1 untuk server (M2)
- **Konteks:** Roadmap M2: "Http HTTP/1.1 (membungkus hyper)". Spec tidak
  menyebut library; stdlib §5 hanya meminta HTTP/1.1 dan HTTP/2. hyper
  berbasis `Future`/`Waker`, sedangkan runtime Hex memakai green thread
  stackful (reference §12), jadi hyper butuh jembatan async ke green thread.
- **Opsi:** A. Bungkus hyper. B. Lapisan HTTP/1.1 sendiri di atas `httparse`,
  ditulis gaya blocking di atas green thread (seperti may-minihttp). C. B
  untuk HTTP/1.1, dan HTTP/2 diputuskan di M5.
- **Usulan:** C. Lebih cocok dengan runtime, dan dependency-nya kecil
  (`httparse` juga dipakai hyper). Kebenaran protokol jadi tanggungan kita,
  jadi parser diuji dengan korpus kasus sulit (request smuggling, header
  terpotong) dan fuzzing.
- **Keputusan:** C. Roadmap M2 diperbarui.
- **Status:** diputuskan (Damaera, 2026-10-29)

## [2026-10-29] D39. `Flag` dan `@deriving(flags)` di M2
- **Konteks:** `examples/todo-api/src/main.hex` memakai `@deriving(flags)` dan
  `Flag.parse(args, ~defaults=...)`, padahal roadmap dan D33 menaruh keduanya
  di M5. M2 selesai kalau todo-api jalan persis seperti ditulis.
- **Opsi:** A. Subset ke M2. B. Ubah `main.hex` agar mengurai `args` sendiri.
- **Usulan:** A. Subset: field `int`, `float`, `bool`, `string` dan `option`;
  `--name value` dan `--name=value`; `~defaults`. Sisanya tetap M5.
- **Keputusan:** A. Roadmap M2 dan pesan "planned for" di type checker
  diperbarui.
- **Status:** diputuskan (Damaera, 2026-10-29)

## [2026-10-29] D40. `HashMap` dan `HashSet` di M2
- **Konteks:** `examples/todo-api/src/store.hex` memakai `HashMap`. Modulnya ada
  di core (stdlib §3), tetapi tidak disebut di roadmap M1 maupun M2. Trait
  `Hash` sudah dikenal type checker, tetapi belum punya codegen.
- **Opsi:** A. Masuk M2 dengan API minimal. B. Ubah `store.hex` memakai `Map`,
  yang juga belum ada.
- **Usulan:** A. `HashMap` dan `HashSet`: `make`, `get`, `set`, `remove`,
  `values`, `keys`, `length`, berubah di tempat lewat `let mut` (D9). `Hash`
  turunan mengikuti `Eq` (SameValueZero untuk float). Daftar persisnya masuk
  API stdlib M2.
- **Keputusan:** A. Roadmap M2 diperbarui.
- **Status:** diputuskan (Damaera, 2026-10-29)

## [2026-10-29] D41. Thread scheduler dan reference count (M2)
- **Konteks:** Overview (Concurrency): scheduler M:N work-stealing, dan
  "reference counts stay non-atomic until a value is first shared across
  threads, then switch to atomic, as in Lean 4".
- **Opsi:** A. M:N sejak M2, dengan penanda "dibagi" dan RC atomik untuk nilai
  yang ditandai. B. M:N dengan RC yang selalu atomik. C. Satu thread scheduler
  di M2, multi-thread di M3.
- **Usulan:** A. B dan C harus dibongkar di M3, dan C membuat benchmark lawan
  Go di M2 tidak berarti. Nilai ditandai saat dibagi (`Shared.make`,
  `Channel.send`, tangkapan task). Jalur yang terlewat menjadi crash yang sulit
  dilacak, jadi dijaga dengan stress test dan ThreadSanitizer.
- **Keputusan:** A.
- **Status:** diputuskan (Damaera, 2026-10-29)

## [2026-10-29] D42. Tipe error fungsi test tanpa anotasi
- **Konteks:** Stdlib §7: fungsi test bertipe `() => unit` atau
  `() => result<unit, 'e>`. `testCreateThenFetch` di
  `examples/todo-api/src/api_test.hex` tidak diberi anotasi dan memakai `?`
  pada `httpError` lalu `Json.decodeError`. Di M1, `?` pertama menetapkan tipe
  error fungsi yang belum dianotasi, jadi `?` kedua gagal.
- **Opsi:** A. Untuk fungsi berawalan `test` saja: kalau tipe kembaliannya
  tidak dianotasi dan tipe errornya belum terikat, tipe errornya `Error.t`
  (konversi D16). B. Wajib anotasi; ubah contoh.
- **Usulan:** A. Contoh tetap seperti ditulis, dan fungsi biasa tidak berubah.
- **Keputusan:** A.
- **Status:** diputuskan (Damaera, 2026-10-29)

## [2026-10-29] D43. Pergantian task dan lapisan io (M2)
- **Konteks:** Overview (Concurrency): scheduler "parks tasks on io, using
  io_uring, kqueue or IOCP depending on the OS". Roadmap M2: "io
  (io_uring/kqueue)". Library standar Rust hanya punya io blocking, tanpa API
  notifikasi kejadian (epoll, kqueue, IOCP), tanpa `mmap`/`mprotect` untuk
  stack dengan guard page, dan tanpa penanganan sinyal.
- **Opsi:**
  - Pergantian konteks: A. assembly sendiri untuk x86-64 dan aarch64.
    B. crate `corosensei`.
  - Syscall: A. crate `libc`. B. crate `rustix`. Keduanya sudah ada di
    `Cargo.lock` sebagai dependency tidak langsung.
  - io: A. crate `mio` (epoll di Linux, kqueue di macOS, IOCP di Windows) saja.
    B. poller sendiri untuk kqueue dan io_uring.
- **Usulan:** assembly sendiri, `libc` dan `mio`.
  - Unwinding (D22) dan cek batas stack (D46) harus tahu persis bentuk stack
    task; kodenya kecil, jadi lebih murah ditulis sendiri.
  - `mio` dipakai tokio; kecepatan epoll sudah cukup untuk server jaringan.
    io_uring sering tidak tersedia (profil seccomp default Docker
    memblokirnya), jadi epoll tetap dibutuhkan sebagai cadangan. File tetap
    lewat pool thread, karena epoll tidak bisa menunggu file.
  - Windows (M5) mendapat IOCP dari `mio` tanpa kode tambahan.
- **Keputusan:** sesuai usulan; io_uring dihapus dari rencana. Kalau benchmark
  kelak menunjukkan io_uring perlu, dibahas sebagai keputusan baru.
- **Perubahan spec:** overview (Concurrency, butir Runtime): "using io_uring,
  kqueue or IOCP depending on the OS" menjadi "using the operating system's
  event API (epoll, kqueue or IOCP)". Overview (Performance plan): baris
  "io\_uring batching, per-core tasks" menjadi "Per-core tasks", kolom Saves
  "Cross-core cache traffic". Doc spec perlu diperbarui dan diekspor ulang;
  roadmap M2 diperbarui di repo.
- **Status:** diputuskan (Damaera, 2026-10-29)

## [2026-10-29] D44. Klien HTTP ditunda ke M5
- **Konteks:** Stdlib §5: `Http` berisi klien dan server. Roadmap M2 hanya
  menyebut "Http HTTP/1.1". `examples/todo-api` hanya memakai server.
- **Opsi:** A. M2 hanya server; klien (`Http.fetch`, `Http.withMock`) di M5
  bersama TLS. B. Klien HTTP/1.1 tanpa TLS di M2.
- **Usulan:** A. Klien tanpa https kurang berguna.
- **Keputusan:** A. Roadmap M2 dan M5 diperbarui.
- **Status:** diputuskan (Damaera, 2026-10-29)

## [2026-10-29] D45. Paket dengan `hex.toml` di M2
- **Konteks:** Reference §13: program adalah paket dengan `hex.toml` dan
  `src/main.hex`. D14 menunda paket ke M2.
- **Usulan:** akar modul `src/`; `hex build`, `hex dev` dan `hex test` tanpa
  argumen di direktori yang punya `hex.toml`; versi `hex` yang tidak dikenal
  menjadi error; `[dependencies]` menjadi error "planned for M4"; `hex.toml`
  diurai parser kecil buatan sendiri, tanpa crate `toml`. Cara M1 (`hex build
  file.hex`, D14) tetap jalan.
- **Keputusan:** sesuai usulan.
- **Status:** diputuskan (Damaera, 2026-10-29)

## [2026-10-29] D46. Overflow stack task
- **Konteks:** Reference §12: "a stack overflow panics that task alone".
  Overflow terjadi di tengah kode apa pun, sedangkan unwinding (D22) hanya
  bisa dimulai di titik panggilan.
- **Opsi:** A. Di awal fungsi, bandingkan stack pointer dengan batas stack
  task, lalu panggil panic runtime, seperti Go. B. Guard page dan handler
  sinyal: tanpa biaya cek, tetapi panic harus dimulai dari handler sinyal di
  instruksi sembarang (Rust sendiri mematikan proses di kasus ini).
- **Usulan:** A, dengan guard page tetap ada sebagai cadangan yang mematikan
  proses dengan pesan jelas. `stack_limit` di Cranelift menghasilkan trap
  (sinyal), jadi di T63 dicek apakah bisa dipakai atau cek ditulis sendiri.
  Di M3 cek ini bisa digabung dengan cek jatah D30.
- **Keputusan:** A.
- **Status:** diputuskan (Damaera, 2026-10-29)

## [2026-10-29] D47. Pengujian Linux
- **Konteks:** D37: M1 diterima di macOS saja. Runtime M2 menambah kode yang
  berbeda per OS, dan codegen sudah berbeda (ELF vs Mach-O, ABI aarch64).
- **Opsi:** A. CI GitHub Actions. B. Docker lokal. C. Mesin Linux lain.
- **Keputusan:** B. Disk dikosongkan dulu oleh Damaera. Tugas pertama M2
  menjalankan pemeriksaan T56 di Linux (aarch64 lewat Docker), lalu setiap
  tugas runtime diuji di macOS dan Linux sebelum commit.
- **Status:** diputuskan (Damaera, 2026-10-29)

## [2026-10-29] D48. Teks dan format di M2 (K6)
- **Konteks:** `examples/todo-api` dan stdlib §5–§7 menampilkan keluaran yang
  formatnya tidak disebut spec: JSON di body response, teks `Json.decodeError`
  di `unexpected JSON: ${e}`, jawaban untuk rute yang tidak ada, baris log dari
  `Http.Middleware.logger` (stdlib §9 menanyakan format log default), keluaran
  `hex test`, dan `Show` untuk tipe stdlib baru.
- **Usulan:**
  1. **`Json.print`:** rapat, tanpa spasi; key menurut urutan field atau urutan
     sisipan. Escape hanya `\"`, `\\`, `\n`, `\r`, `\t`, `\b`, `\f`, dan
     karakter kontrol lain sebagai `\u00XX`; selain itu UTF-8 apa adanya, dan
     `/` tidak di-escape. int desimal; float seperti D6 (`1.0`, `1e21`), dengan
     NaN dan tak hingga sebagai `null` (reference §8).
  2. **`Json.parse`:** RFC 8259 ketat: tanpa koma di akhir, tanpa komentar.
     Kedalaman paling banyak 128. Key ganda: yang terakhir menang, seperti
     JavaScript. Angka tanpa pecahan dan eksponen yang muat di `int` menjadi
     int, selain itu float. `fromJson` mengabaikan key yang tidak dikenal,
     menolak `1.0` untuk field `int`, dan menerima `1` untuk field `float`.
  3. **`Json.decodeError`** punya `Show` khusus yang mudah dibaca, seperti
     `Error.t` (D7), dengan path gaya `$`, `$.title`, `$.items[2].id`:
     `missing field "title" at $`, `expected string at $.title, found number`,
     `unknown variant "Foo" at $.status`,
     `invalid JSON at line 1, column 2: expected value`. Body untuk `POST
     /todos {}` di todo-api menjadi
     `{"error":"unexpected JSON: missing field \"title\" at $"}`.
  4. **`httpError`, `flagError`, `taskError`:** `Show` biasa menurut D6.
  5. **HTTP:** `Http.json` memberi `content-type: application/json`,
     `Http.text` memberi `text/plain; charset=utf-8`. Server menambah `date`
     dan `content-length`, tanpa header `server`. Jawaban bawaan berupa teks
     polos: 404 `not found`, 405 `method not allowed` dengan header `allow`,
     400 `bad request` (request HTTP rusak), 408 `request timeout`,
     413 `payload too large`, 500 `internal server error` (panic dan `Error`
     tanpa `~onError`). Batas bawaan: header 16 KB, body 1 MB, header harus
     lengkap dalam 10 detik, body dalam 30 detik, koneksi keep-alive yang diam
     ditutup setelah 60 detik. Saat SIGTERM atau SIGINT, server berhenti
     menerima koneksi dan menunggu request yang sedang jalan paling lama 10
     detik.
  6. **Log:** satu format teks di M2, gaya `slog` Go, ke stderr:
     `time=2026-10-29T10:15:02.123Z level=INFO msg="request" method=GET
     path=/todos status=200 duration=1.24ms`. Nilai yang berisi spasi atau `"`
     diberi kutip dengan escape seperti JSON. Format JSON dan pertanyaan stdlib
     §9 dibahas lagi saat `Log` dilengkapi.
  7. **`Show` tipe stdlib baru:** `Duration` seperti Go (`350µs`, `1.24ms`,
     `2.5s`, `1m30s`, `0s`); `Time.t` sebagai RFC 3339 UTC dengan milidetik;
     `Json.t` sebagai hasil `Json.print`; `Map` dan `HashMap` sebagai
     `Map.fromArray([(1, "a"), (2, "b")])` dan
     `HashMap.fromArray([(1, "a")])`; `Http.request` dan `Shared`, `Channel`,
     `Task.scope` sebagai `<Http.request>` dan seterusnya.
  8. **`hex test`:** seperti `go test`. Hanya kegagalan yang dicetak, lalu satu
     baris ringkasan; `-v` mencetak setiap test. Exit 0 kalau semua lolos,
     1 kalau ada yang gagal.
     ```
     --- FAIL: testRejectsBadInput/not JSON
         src/api_test.hex:32:7: Test.equal
           got:  422
           want: 400
     FAIL  todo-api  1 of 4 tests failed (3 subtests)  0.04s
     ok    todo-api  4 tests (3 subtests)  0.04s
     ```
     Argumen pertama `Test.equal` adalah `got`, yang kedua `want`, sesuai
     pemakaian di todo-api. Kalau baris `Show`-nya panjang, baris ketiga diberi
     tanda `^` di kolom pertama yang berbeda. Panic di test dicetak seperti D7
     di bawah nama test-nya.
  9. **`Flag`:** field camelCase menjadi flag kebab-case (`maxConn` →
     `--max-conn`); `bool` dengan `--verbose` atau `--verbose=false`. `--help`
     belum ada di M2 dan menjadi `UnknownFlag("--help")`.
- **Keputusan:** sesuai usulan.
- **Status:** diputuskan (Damaera, 2026-10-29)

## [2026-10-29] D49. API stdlib M2 (K7)
- **Konteks:** Seperti D12 untuk M1: stdlib spec hanya mendaftar isi modul
  secara garis besar. D39, D40 dan D44 sudah menentukan cakupannya.
- **Usulan:** hanya fungsi yang disebut spec atau dipakai contoh, data di
  argumen pertama. Tipe error modul baru ada di prelude, seperti `fsError`
  (D33).
  - **`Task`:** `both(f, g)` → tuple; `map(xs, f)` → array berurutan;
    `timeout(~ms, f)` → `result<'a, taskError>` dengan
    `type taskError = Timeout`; `sleep(~ms)`; `isolate(f)` →
    `result<'a, Task.panic>` dengan `Task.panic = {message: string}`;
    `scope(f: Task.scope => 'a)` → `'a`; `spawn(s, f: () => unit)`. Panic di
    task anak membatalkan saudaranya, lalu panic itu diteruskan ke pemanggil
    `scope`, `both` atau `map`. Task yang dibatalkan berhenti di titik
    suspensi berikutnya dan di-unwind seperti panic, tanpa pesan.
  - **`Shared`:** `Shared.t<'a>`; `make`, `get`, `update(s, f)` → nilai baru,
    `modify(s, f: (mut 'a) => 'b)` → `'b` (reference §12, D22).
  - **`Channel`:** `bounded(n)` → `(Channel.sender<'a>,
    Channel.receiver<'a>)`; `send(tx, v)`; `for x in rx`. Satu receiver boleh
    dipakai beberapa task, dan setiap nilai diterima satu task.
  - **`HashMap`, `HashSet`** (D40): `make`, `fromArray`, `get` → option,
    `set` → unit dan `remove` → bool (keduanya mengubah `let mut`, D9), `keys`,
    `values`, `length`; `HashSet`: `make`, `fromArray`, `add`, `has`,
    `remove`, `toArray`, `length`. Urutan iterasi adalah urutan sisipan, jadi
    keluaran `Show` dan `values` sama di setiap run. Hash memakai kunci acak
    per proses, untuk melawan serangan hash flooding. `Eq` tidak bergantung
    pada urutan.
  - **`Map`** (dibutuhkan `Fs.withMemory` di stdlib §7 dan contoh reference
    §8): `Map.t<'k, 'v>` dengan key `Ord`; `empty`, `fromArray`, `get`, `set`,
    `remove`, `keys`, `values`, `toArray`, `length`. Persisten: `set`
    mengembalikan map baru. Di M2 berupa array terurut; B-tree di M3 (Data
    layout).
  - **`Json`:** `Json.t` opaque di M2 (pola pada JSON belum ada); `parse` →
    `result<Json.t, Json.decodeError>`; `print`; `null`, `bool`, `int`,
    `float`, `string`, `array(xs, f)` (seperti todo-api), `object(pairs)`.
    `type decodeError = Syntax({line: int, column: int, message: string}) |
    MissingField({path: string, field: string}) | WrongType({path: string,
    expected: string, found: string}) | UnknownVariant({path: string,
    tag: string})`.
  - **`Http`** (server saja, D44): `Http.router<'e>` (D50);
    `router(~onError=?)`; `get`, `post`, `patch`, `delete`; `use(r,
    middleware)` dengan `Http.middleware = (Http.request, Http.request =>
    Http.response) => Http.response`; `Middleware.logger`; `param(req, name)`
    → string (sudah di-percent-decode; panic kalau nama tidak ada di pola
    rute); `json(body, ~status=?)`, `text(s, ~status=?)`, `noContent()`;
    `Request.json(req)` dan `Response.json(res)` →
    `result<Json.t, httpError>`; `serve(r, ~port)` →
    `result<unit, httpError>`, mendengarkan di semua alamat; `test(r, req)` →
    response; `Request.get(path)`, `Request.post(path, ~body=?)`,
    `Request.patch` dan `Request.delete` untuk test. `Http.request` opaque;
    `Http.response = {status: int, headers: array<(string, string)>,
    body: string}`. `type httpError = InvalidJson(string) |
    BodyTooLarge(int) | ReadTimeout | ConnectionClosed |
    Bind({port: int, message: string}) | Io(string)`. Rute statis menang atas
    `:param`, lalu urutan pendaftaran; rute ganda panic saat router dibuat.
  - **`Log`:** `info`, `warn`, `error`, masing-masing `(msg,
    ~fields: array<(string, string)>=?)`. Level debug dan pengaturan level
    belum ada.
  - **`Time`, `Duration`:** `Time.now()` → `Time.t` yang membawa jam dinding
    dan jam monotonic, seperti Go; `Time.since(t)` → `Duration.t`, dan
    perbandingan `Time.t` (reference §6, `Time.now() < deadline`) memakai jam
    monotonic. `Duration.seconds(n)`, `Duration.milliseconds(n)`. `Instant`
    tidak dibuat terpisah di M2.
  - **`Env`:** `get(name)` → `option<string>`.
  - **`Flag`** (D39): `parse(args, ~defaults=?)` → `result<'a, flagError>`
    untuk tipe ber-`@deriving(flags)`. `type flagError = UnknownFlag(string)
    | MissingFlag(string) | MissingValue(string) | InvalidValue({flag:
    string, value: string, expected: string}) |
    UnexpectedArgument(string)`.
  - **`Test`:** `equal(got, want)`; `run(name, f: () => unit)`; `error(msg)`
    mencatat kegagalan dan lanjut; `fatal(msg)` menghentikan test.
  - **`Fs`:** `withMemory(files: Map.t<string, string>, f)` → `('a,
    Map.t<string, string>)`, untuk `readText` dan `writeText`.
- **Pertanyaan:**
  1. `Test.equal` yang gagal: lanjut seperti `Test.error`, atau berhenti
     seperti `Test.fatal`? Usulan: berhenti. Di `testCreateThenFetch`, status
     yang salah membuat `?` berikutnya gagal dengan pesan yang membingungkan.
  2. `Channel.send` kalau semua receiver sudah dilepas: nilai dibuang, atau
     panic? Usulan: dibuang. Di dalam `Task.scope`, receiver yang gagal sudah
     membatalkan pengirimnya.
  3. Overview menyebut `Channel.t<'a>`; usulan di atas memakai
     `Channel.sender<'a>` dan `Channel.receiver<'a>`. Usulan: dua tipe,
     karena `bounded` mengembalikan dua nilai yang perannya berbeda.
- **Keputusan:** sesuai usulan, termasuk ketiga pertanyaan: `Test.equal` yang
  gagal menghentikan test, `Channel.send` tanpa receiver membuang nilainya, dan
  channel memakai `Channel.sender<'a>` dan `Channel.receiver<'a>`.
- **Status:** diputuskan (Damaera, 2026-10-29)

## [2026-10-29] D50. Tipe `Http.router` dan `~onError`
- **Konteks:** `Http.router(~onError=toResponse)` menerima fungsi untuk satu
  tipe error tertentu, dan setiap handler mengembalikan `result<response,
  'e>` dengan `'e` yang sama. Supaya type checker bisa memastikannya, router
  harus membawa `'e`: `Http.router<'e>`. Tetapi `examples/todo-api/src/api.hex`
  menulis `pub let routes = (store: Store.t): Http.router =>` tanpa parameter
  tipe, dan Hex tidak punya tipe yang menyembunyikan parameternya (tanpa dyn,
  reference §14).
- **Opsi:** A. `Http.router<'e>`, dan contoh diubah menjadi
  `: Http.router<error>`. B. Anotasi boleh menghilangkan parameter tipe, yang
  lalu diinferensi. Ini fitur baru di luar spec. C. Router tidak generik:
  `~onError` menerima `Error.t`. Contoh tidak bisa lagi `switch` pada `error`.
- **Usulan:** A. Satu baris contoh berubah, tanpa fitur baru.
- **Keputusan:** A. `examples/todo-api/src/api.hex` diubah.
- **Status:** diputuskan (Damaera, 2026-10-29)

## [2026-11-03] D51. Perbaikan dari review T56a–T59 (T59a)
- **Konteks:** Review atas commit T56a–T59, yang dikerjakan agent lain,
  menemukan bug yang memaksa beberapa pilihan kecil. Spec tidak menyebutnya
  secara langsung.
- **Keputusan:**
  1. Tipe yang memuat fungsi, langsung atau lewat tipe lain (field record,
     payload varian, isi alias), tidak punya `Eq`, `Ord` dan `Hash`, sama
     seperti fungsi (reference §8). Sebelumnya compiler crash di codegen.
  2. `--name value`: nilai boleh diawali satu `-` (`--offset -5`,
     `--name -`). Argumen yang diawali `--` tetap dianggap flag, jadi
     `--port --verbose` tetap `MissingValue`.
  3. `Flag.parse` harus dipanggil langsung dengan semua argumennya, dengan
     tipe record yang diketahui di tempat itu. Memakainya sebagai nilai,
     partial application, atau meneruskan `'a` dari fungsi generik menjadi
     error yang menunjuk baris pemanggil, karena compiler menulis parser per
     record.
  4. Kalau nama binary sudah dipakai sebuah direktori (paket bernama `src`),
     `hex build` berhenti dengan pesan yang menyebut penyebab dan
     perbaikannya, tidak lagi dengan error `ld`.
  5. `HashMap.remove` meninggalkan lubang yang dibuang saat rehash, sehingga
     biayanya O(1) rata-rata. `HashMap.set` pada key yang sudah ada mengganti
     key-nya juga, sama dengan `Map.set` (berbeda hanya untuk `0.0`/`-0.0`
     dan NaN).
- **Status:** diputuskan (Damaera, 2026-11-03)

## [2026-11-03] D52. `--` di argumen program
- **Konteks:** `Flag.parse(["--"])` sekarang menghasilkan `UnknownFlag("--")`.
  Spec tidak menyebut `--`. Di Go, Rust (clap) dan getopt, `--` mengakhiri
  flag: semua argumen sesudahnya positional. D8: `hex dev` sudah membuang
  `--` miliknya sendiri.
- **Opsi:** A. `--` mengakhiri flag. Record flag di M2 tidak punya argumen
  positional, jadi argumen pertama sesudahnya menjadi
  `UnexpectedArgument(arg)`, dan `--` di akhir diabaikan. B. Tetap
  `UnknownFlag("--")`.
- **Usulan:** A, karena sesuai kebiasaan CLI lain.
- **Keputusan:** A. Diterapkan di `lib/std/flag.hex` (`Flag.piece` mendapat
  `Positional`).
- **Status:** diputuskan (Damaera, 2026-11-03)

## [2026-11-03] D53. LSP lebih awal dari roadmap, dan `AGENTS.md`
- **Konteks:** Commit 51df588 menambah crate `hex-lsp` dan `hex lsp` (hover,
  definisi, referensi, simbol, diagnostik, format) serta dependency
  `lsp-server`, `lsp-types`, `serde` dan `serde_json`. Roadmap menaruh LSP
  di M4, dan CLAUDE.md meminta dependency besar ditanyakan dulu. Commit T57
  juga menambah `AGENTS.md`, salinan persis `CLAUDE.md`, yang lama-lama akan
  berbeda isi.
- **Opsi LSP:** A. Dicatat sebagai keputusan: LSP dasar dimajukan dari M4,
  dependency-nya disetujui, dan roadmap M4 menyebut sisanya. B. Dikeluarkan
  dari workspace sampai M4.
- **Opsi `AGENTS.md`:** A. Isinya diganti satu baris yang menunjuk ke
  `CLAUDE.md`. B. Dihapus. C. Tetap salinan.
- **Usulan:** A untuk LSP (terpisah di crate sendiri dan sudah teruji), A
  untuk `AGENTS.md`.
- **Keputusan:** A untuk LSP dan A untuk `AGENTS.md`. Roadmap M4 kini
  menyebut "LSP lengkap", dan `CLAUDE.md` mendaftar crate `hex-lsp`.
- **Status:** diputuskan (Damaera, 2026-11-03)

## [2026-11-03] D54. Section dan field `hex.toml` yang belum didukung
- **Konteks:** `[native]` (reference §13) ditolak sebagai section yang tidak
  dikenal, dengan saran "remove it", padahal ia bagian dari spec. Field
  `[package]` yang tidak dikenal (misalnya `description`) juga error. D45
  tidak menyebut keduanya.
- **Opsi:** A. `[native]` menjadi "planned for M4", seperti `[dependencies]`;
  field dan section lain yang tidak dikenal tetap error. B. Sama, tetapi
  field yang tidak dikenal hanya warning.
- **Usulan:** A. Aturan ketat bisa dilonggarkan nanti tanpa merusak paket
  yang sudah ada; kebalikannya tidak.
- **Keputusan:** A.
- **Status:** diputuskan (Damaera, 2026-11-03)

## [2026-11-03] D55. Detail `@deriving(json)` di M2
- **Konteks:** Reference §8 memberi tabel bentuk JSON dan atribut `@json.*`,
  tetapi beberapa detail tidak disebut. Muncul di T61.
- **Usulan:**
  1. Nama fungsi: `toJson`/`fromJson` untuk tipe `t`, dan
     `<nama>ToJson`/`<nama>FromJson` untuk tipe lain (`createToJson`,
     `createFromJson`), sesuai "and so on" di §8.
  2. Angka: di M2 hanya `int` dan `float`. `i8`–`u64`, `f32`, serta
     `i128`/`u128` sebagai string (§8) menjadi error yang menyebut D55, dan
     dibuat nanti. Untuk itu perlu konversi dan pengecekan rentang yang belum
     ada di stdlib.
  3. Field `option<T>` (tanpa `?`): key harus ada, dan `null` berarti
     `None`. Field opsional `x?: T`: key yang hilang atau `null` berarti
     `None`, dan `None` ditulis tanpa key.
  4. Varian: konstruktor tanpa payload ditulis sebagai string, satu payload
     sebagai `value`, beberapa payload sebagai array di `value`, dan inline
     record sebagai objek di `value`. `@json.case` tidak mengubah nama tag.
  5. `@json.default` hanya menerima literal `int`, `float`, `bool` atau
     `string` yang cocok dengan tipe field, dan tidak untuk field opsional.
  6. `@json.*` pada tipe tanpa `@deriving(json)` menjadi error, juga pada
     tipe dasar yang hanya dipakai lewat type spread (D28).
  7. Tipe dengan parameter tidak bisa `@deriving(json)`, seperti
     `@deriving(flags)`.
- **Keputusan:** sesuai usulan, termasuk butir 2.
- **Status:** diputuskan (Damaera, 2026-11-03)

## [2026-11-05] D56. Detail `Shared` di M2 (T70)
- **Konteks:** Reference §12 dan D49 memberi `Shared.modify(s, f: (mut 'a)
  => 'b)`, tetapi di §10 parameter `mut` adalah salinan lokal: "The caller's
  data never changes". Tipe fungsi juga tidak punya `mut` (`(mut int) =>
  int` tidak bisa di-parse). Jadi tidak ada cara bagi `modify` untuk melihat
  perubahan `f`, padahal `store.hex` bergantung padanya. Selain itu, §12
  berkata "updates to one Shared value run one at a time" sekaligus "a
  number updates with a single atomic instruction"; dan Eq/Ord/Hash untuk
  `Shared.t` tidak disebut (Show-nya `<Shared>`, D48).
- **Pertanyaan dan usulan:**
  1. **Perubahan di `modify` kembali ke `Shared`.** Opsi: (a) argumen
     `modify` harus closure yang ditulis di tempat dengan parameter `mut`,
     `(mut s) => ...`; compiler membuat closure itu juga memberi kembali
     nilai `s` terakhir di setiap `return` dan di akhir badannya, seperti
     `@inout` (D9). Nilai fungsi lain menjadi error yang menyarankan bentuk
     itu. (b) Ubah API menjadi `modify(s, f: 'a => ('a, 'b))`, berbeda dari
     spec dan `store.hex`. Usulan: (a).
  2. **Angka.** Opsi: (a) setiap `update` menjalankan `f` tepat sekali di
     bawah lock (sesuai "one at a time"); `get` untuk angka adalah satu
     load atomik; untuk `int` dengan closure `n => n + e` atau `n => n - e`
     (`e` literal atau variabel), compiler memakai penjumlahan atomik
     (compare-and-swap, overflow tetap panic seperti `+`). (b) Semua
     `update` angka lewat loop compare-and-swap, sehingga `f` bisa jalan
     lebih dari sekali saat ada perebutan. (c) Selalu lock; jalur atomik di
     M3. Usulan: (a).
  3. **Eq, Ord, Hash.** Opsi: (a) tidak ada, seperti fungsi; error-nya
     menyarankan membandingkan `Shared.get`. (b) Membandingkan nilai saat
     ini. Usulan: (a), karena hasil (b) bisa langsung basi.
- **Keputusan:** (a) untuk ketiganya.
- **Status:** diputuskan (Damaera, 2026-11-05)

## [2026-11-05] D57. `Channel.bounded(0)`
- **Konteks:** Reference §12 memberi `Channel.bounded(n)` "with room for `n`
  values", tetapi tidak menyebut `n` nol atau negatif. Muncul di T71.
- **Opsi:** A. `n < 1` panic. B. `bounded(0)` menjadi channel tanpa ruang
  seperti di Go: setiap `send` menunggu sampai nilainya diambil.
- **Usulan:** A. Spec tidak meminta channel tanpa ruang, dan aturan ketat
  bisa dilonggarkan nanti tanpa merusak program (seperti D54). B dibahas
  lagi bersama `select` (§12: "later versions").
- **Keputusan:** A.
- **Status:** diputuskan (Damaera, 2026-11-05)

## [2026-11-05] D58. Kutip di baris `Log` (T72)
- **Konteks:** D48.6 memberi aturan "nilai yang berisi spasi atau `"` diberi
  kutip", dengan contoh `level=INFO msg="request" method=GET`. Di contoh itu
  `msg` dikutip walaupun tidak berisi spasi, padahal `method=GET` tidak.
  `slog` Go menulis `msg=request`. Aturan itu juga tidak menyebut nilai
  kosong, `=`, atau baris baru: nilai `"a\nb"` tanpa kutip memecah satu
  baris log menjadi dua.
- **Pertanyaan dan usulan:**
  1. **`msg`.** Opsi: (a) seperti nilai lain, dikutip hanya kalau perlu
     (`msg=request`, seperti Go); (b) selalu dikutip, seperti contoh D48.
     Usulan: (a).
  2. **Kapan dikutip.** Opsi: (a) seperti Go: nilai kosong, atau berisi
     spasi, `"`, `=`, atau karakter kontrol (termasuk baris baru); berlaku
     juga untuk key; (b) hanya spasi dan `"`, sesuai teks D48. Usulan: (a),
     supaya satu entri log selalu satu baris yang bisa dibaca ulang.
- **Keputusan:** (a) untuk keduanya.
- **Status:** diputuskan (Damaera, 2026-11-05)

## [2026-11-05] D59. Detail server HTTP/1.1 (T73)
- **Konteks:** D38 dan D48.5 memberi library, jawaban bawaan, batas ukuran
  dan timeout. Beberapa hal yang muncul di T73 tidak disebut.
- **Pertanyaan dan usulan:**
  1. **Header lebih dari 16 KB.** Opsi: (a) `431 request header fields too
     large` (RFC 6585); (b) `413 payload too large`; (c) `400 bad request`.
     Usulan: (a), status yang memang untuk kasus ini.
  2. **`Content-Length` bersama `Transfer-Encoding`, atau framing lain yang
     ambigu** (dua `Content-Length` berbeda, `Transfer-Encoding` yang tidak
     diakhiri `chunked`). Opsi: (a) tolak dengan 400 lalu tutup koneksi;
     (b) `Transfer-Encoding` menang, lalu tutup setelah jawaban (dibolehkan
     RFC 9112 §6.3). Usulan: (a), paling aman terhadap request smuggling.
  3. **"Semua alamat".** Opsi: (a) IPv6 `[::]` yang juga menerima IPv4,
     dan `0.0.0.0` kalau IPv6 tidak ada; (b) hanya IPv4 `0.0.0.0`.
     Usulan: (a).
  4. **Klien yang lambat membaca jawaban.** D48 tidak memberi batas waktu
     menulis. Opsi: (a) 30 detik per jawaban, lalu koneksi ditutup;
     (b) tanpa batas. Usulan: (a), supaya klien yang diam tidak menahan
     task selamanya.
- **Keputusan:** (a) untuk keempatnya.
- **Status:** diputuskan (Damaera, 2026-11-05)

## [2026-11-06] D60. LLVM untuk `--release` (M3)
- **Konteks:** CLAUDE.md dan overview: debug lewat Cranelift, release lewat
  LLVM. Mesin ini belum punya LLVM (hanya Apple clang), dan belum ada crate
  binding-nya. Image Docker (Debian bookworm) membawa LLVM 14–16; versi
  yang lebih baru lewat apt.llvm.org.
- **Opsi:**
  - (a) `inkwell` (atau `llvm-sys`) dengan LLVM sistem versi tetap,
    misalnya 19, dari Homebrew dan apt.llvm.org. Ini cara yang lazim, tapi
    menjadi dependency build yang besar untuk siapa pun yang membangun
    compiler, dan Docker perlu LLVM yang sama.
  - (b) IR LLVM berupa teks, dikompilasi dengan `clang` yang sudah dipakai
    untuk link. Tidak ada dependency Rust, tapi bergantung pada versi IR
    clang sistem, yang berbeda antara Apple dan Linux, jadi rapuh.
  - (c) Tunda LLVM. `--release` di M3 tetap Cranelift (`speed`) ditambah
    optimasi Hex sendiri (Perceus, arena, runtime), dan LLVM pindah ke
    milestone berikutnya.
- **Usulan:** (a), dengan LLVM opsional: `--release` tanpa LLVM terpasang
  menjadi error yang jelas, dan build compiler tanpa LLVM tetap bisa,
  lewat feature Cargo.
- **Keputusan:** (a): `inkwell` dengan LLVM 19 sebagai feature Cargo
  opsional. Tanpa LLVM, `--release` menjadi error yang jelas.
- **Status:** diputuskan (Damaera, 2026-11-06)

## [2026-11-06] D61. Tempat suite benchmark dan penjaga regresi (M3)
- **Konteks:** Overview: "The suite runs on every commit and blocks changes
  that slow any benchmark by more than 5%". Repo ini belum punya CI.
  Linux diuji lewat Docker lokal (D47).
- **Opsi:**
  - (a) Skrip lokal `bench/check.sh` dengan baseline di repo, dijalankan
    sebelum commit tugas yang menyentuh codegen atau runtime, seperti
    `scripts/linux.sh`.
  - (b) GitHub Actions. Butuh repo remote dan runner, dan runner bersama
    terlalu berisik untuk ambang 5%.
- **Usulan:** (a). Statistik `HEX_STATS` (alokasi, inc/dec) dibandingkan
  persis, karena tidak berisik, sedangkan waktu memakai median dari
  beberapa ulangan.
- **Keputusan:** (a): skrip lokal dengan baseline di repo.
- **Status:** diputuskan (Damaera, 2026-11-06)

## [2026-11-06] D62. Kapan M3 selesai
- **Konteks:** Roadmap M3: "target Performance plan diganti angka
  sungguhan". T78 mencatat benchmark sebagai pengukuran, bukan syarat
  lulus.
- **Opsi:**
  - (a) Selesai kalau fitur roadmap M3 ada, penerimaan M1 dan M2 lolos di
    kedua backend, suite dan penjaga jalan, dan angka terukur tercatat
    sebagai usulan target baru. Target lama menjadi arah, bukan gerbang.
  - (b) Selesai hanya kalau target sementara terpenuhi: plaintext dan JSON
    setidaknya setara Go, binary trees dan JSON dalam 1,5 kali Rust, dan
    build debug dalam 2 kali Go.
- **Usulan:** (a). Target sementara memang ditulis untuk diganti oleh
  angka pertama yang terukur.
- **Keputusan:** (a): fitur roadmap, penerimaan di kedua backend, suite
  dan penjaga, serta angka terukur. Target lama menjadi arah.
- **Status:** diputuskan (Damaera, 2026-11-06)

## [2026-11-06] D63. `Shared.modify` di tempat lawan batal saat panic
- **Konteks:** Reference §12: "`modify` changes the value in place when no
  reader still holds an old snapshot, and copies it otherwise". D22(a):
  panic di `modify` membatalkan perubahan, jadi `Shared` memegang nilai
  lama sampai closure selesai. Selama cell memegang nilai lama, nilai itu
  tidak pernah unik, sehingga `modify` selalu menyalin (T70). Keduanya
  tidak bisa berlaku bersamaan. Mengubah di tempat berarti mengeluarkan
  nilai dari cell, dan panic di tengah jalan meninggalkan nilai yang
  setengah berubah.
- **Opsi:**
  - (a) Tetap D22: selalu salin, dan kalimat "in place" di spec diubah.
    Perceus tetap membuat salinannya dangkal: hanya bagian yang berubah
    disalin.
  - (b) Di tempat kalau tidak ada pembaca. Panic di tengah membuat `Shared`
    "rusak": akses berikutnya panic, seperti `Mutex` Rust. D22 diubah.
  - (c) Di tempat dengan log undo untuk perubahan field. Rumit, dan tidak
    berlaku untuk perubahan lewat stdlib seperti `HashMap.set`.
- **Usulan:** (a). Perilaku saat panic tetap sederhana, dan biaya salinan
  dangkal kecil setelah T84.
- **Keputusan:** (a): tetap D22, `modify` selalu menyalin (dangkal
  setelah Perceus). Kalimat "in place" di reference §12 perlu diubah di
  Doc spec.
- **Dampak ke spec:** `docs/spec/reference.md` §12 diperbarui pada
  2026-11-13: butir "In place when possible" menjadi "All or nothing"
  (salinan dangkal, panic meninggalkan nilai lama). Doc spec perlu isi
  yang sama.
- **Status:** diputuskan (Damaera, 2026-11-06)

## [2026-11-07] D64. Closure saat borrow inference (T82)
- **Konteks:** T82 meminjam parameter yang hanya dibaca. Untuk fungsi Hex
  yang dipanggil langsung, itu disimpulkan per fungsi. Closure dipanggil
  lewat alamat kodenya (`call closure`), jadi pemanggil tidak tahu closure
  mana yang ia panggil, dan semua kode closure butuh satu aturan yang
  sama. Kini `call closure` mengambil alih closure itu sendiri dan semua
  argumennya. Akibatnya, `Array.map(xs, f)` dan sejenisnya melakukan
  `inc f` sebelum setiap panggilan dan `dec` lingkungannya di akhir
  setiap panggilan. Untuk closure sekali pakai, seperti tugas `Task` dan
  `Task.scope`, lingkungannya dilepas segera setelah tangkapan terakhir
  dibaca (D31). Tangkapan yang tidak dipegang siapa pun lalu menjadi unik
  dan boleh diubah di tempat, dan T85 bergantung pada itu.
- **Opsi:**
  - (a) Closure tetap mengambil alih lingkungannya, seperti Lean 4.
    Closure tetap ikut T82 sebagai pemanggil: panggilan di dalam
    badannya memakai parameter pinjaman. Tidak ada perubahan untuk tugas
    dan T85.
  - (b) Closure selalu meminjam lingkungannya: `call closure` tidak lagi
    melakukan `inc` atau `dec` pada closure. Ini menghemat satu pasang
    inc/dec per panggilan di `map`, `filter`, `reduce`, router dan
    handler `Http`. Tapi lingkungan baru dilepas setelah panggilan
    selesai, bukan setelah tangkapan terakhir dibaca (beda dengan D31).
    Tangkapan tugas tidak pernah unik selama tugas berjalan, jadi
    mengubahnya selalu menyalin, dan kasus itu hilang dari T85.
  - (c) Seperti (b), ditambah satu pengecualian: pemanggil dari runtime
    (tugas, scope, test, handler `Http`) memberi tahu closure bahwa
    lingkungannya boleh dilepas. Ini butuh dua pintu masuk per closure,
    jadi lebih rumit.
- **Usulan:** (a) untuk T82. Penghematan (b) lebih cocok diukur di
  "Closure inlining" (Performance plan, prioritas 2), yang menghapus
  panggilan closure di `map`, `filter` dan `reduce` sama sekali.
- **Keputusan:** (a): closure tetap mengambil alih lingkungannya, dan ikut
  T82 sebagai pemanggil.
- **Status:** diputuskan (Damaera, 2026-11-07)

## [2026-11-10] D65. Arena per request: nilai yang lolos, dan objek lama (T87)
- **Konteks:** Overview, Performance plan, Request arenas: setiap handler
  `Http` berjalan dengan arena; semua yang dialokasikan request "is freed
  in one step when the response is sent, with no per-object counting", dan
  escape analysis menaruh nilai yang hidup lebih lama dari request
  (dikirim lewat channel, disimpan di `Shared`, cache) di heap. Ditambah
  `Arena.scope(f)`. Kini server bench melakukan sekitar 24 alokasi heap per
  request `/plaintext` dan 60 per request `/json`. Ada tiga hal yang harus
  diputuskan:
  1. **Nilai yang lolos.** Escape analysis T86 hanya per fungsi tanpa
     inlining. Nilai yang dibuat jauh di dalam stdlib lalu disimpan ke
     `Shared` oleh handler tidak bisa dibuktikan secara statis, karena
     fungsi yang sama juga dipanggil di luar request.
  2. **Objek lama.** Selama arena aktif, objek yang dibuat sebelumnya (di
     heap, atau di arena luar) tidak boleh diubah atau dipakai ulang di
     tempat (copy-on-write, reuse T84, T85). Kalau boleh, objek itu bisa
     memegang pointer ke arena setelah arena dibebaskan.
  3. **"No per-object counting".** Tanpa count tidak ada keunikan, jadi
     copy-on-write selalu menyalin. Membangun array atau `HashMap` di
     handler menjadi kuadratik.
- **Opsi:**
  - (a) **Arena dinamis per task, objek tetap dihitung.**
    - Selama arena aktif, `hex_alloc` mengambil memori dari chunk arena
      (bump, 64 KB, dipakai ulang per thread). Objek besar tetap ke heap.
    - Objek arena dihitung seperti biasa. Saat count-nya nol, drop
      function-nya jalan (melepas field-nya), tanpa membebaskan memori,
      seperti objek stack T86. Arena dibebaskan sekaligus setelah jawaban
      diambil.
    - Titik keluar adalah tempat runtime kini memanggil `hex_share`:
      `Channel.send`, `Shared.make`/`set`/`update`/`modify`, `Task.spawn`,
      ditambah hasil `Arena.scope`. Di sana objek arena disalin dalam
      (deep copy) ke heap, dengan berbagi yang tetap terjaga. Drop
      function mendapat mode ketiga untuk itu, di samping `RELEASE` dan
      `SHARE`.
    - Selama arena aktif, hanya objek arena itu sendiri yang unik. Objek
      lain dianggap tidak unik, jadi copy-on-write menyalinnya ke arena.
      Header objek mencatat id arenanya (bit atas `size`), dan cek unik
      inline membandingkannya dengan id arena task saat ini.
    - Kalau di akhir masih ada objek arena yang hidup (bug, atau leak),
      arena tidak dibebaskan. Hasilnya leak yang dilaporkan leak check,
      bukan crash.
    - `HEX_STATS` ditambah `arena` (objek di arena) dan `promoted` (objek
      yang disalin keluar), dan `allocated` tetap menghitung heap.
    - Beda dengan spec: count tetap berjalan. Yang dihemat adalah
      malloc/free, bukan inc/dec.
  - (b) **Escape analysis statis**, seperti kalimat spec. Compiler
    memutuskan arena atau heap per tempat alokasi, dengan analisis lintas
    fungsi dan fungsi yang dispesialisasi untuk "di dalam request". Tidak
    ada salinan saat runtime, tetapi jauh lebih besar dan konservatif:
    nilai yang lewat stdlib dan generik cenderung ke heap. Masalah 2 dan 3
    tetap harus dijawab.
  - (c) **(a) tanpa count untuk objek arena:** inc dan dec gratis, tetapi
    tanpa keunikan, sehingga copy-on-write selalu menyalin (masalah 3).
    Tidak layak tanpa bantuan compiler.
- **Usulan:** (a). Semantiknya sama dengan spec (nilai yang lolos hidup di
  heap, sisanya dibebaskan sekaligus), dan aman walaupun ada yang
  terlewat (arena ditahan, bukan crash). Biayanya ada di titik keluar
  (salinan) dan di objek lama yang diubah di request (disalin sekali ke
  arena). Kalimat "with no per-object counting" di spec perlu diubah
  menjadi "with no per-object freeing".
- **Keputusan:** (a): arena dinamis per task, objek arena tetap dihitung,
  salinan dalam ke heap di titik keluar, dan objek lama tidak unik selama
  arena aktif. Kalimat spec diubah di Doc spec.
- **Dampak ke spec:** `docs/spec/overview.md` (Request arenas)
  diperbarui pada 2026-11-13: "with no per-object counting" menjadi "with
  no per-object freeing". Doc spec perlu isi yang sama.
- **Status:** diputuskan (Damaera, 2026-11-10)

## [2026-11-11] D66. Deque work-stealing untuk scheduler (T89)
- **Konteks:** T89 mengganti antrean `Mutex<VecDeque>` per worker dan
  injector dengan deque work-stealing dan injector tanpa mutex. Rencana M3
  meminta pilihan dependency ditanyakan di tugas ini.
- **Opsi:**
  - (a) `crossbeam-deque`: deque Chase-Lev (`Worker`, `Stealer`) dan
    `Injector`, sudah teruji luas (Rayon dan banyak runtime). Menambah
    `crossbeam-deque` dan `crossbeam-epoch`; `crossbeam-utils` sudah ada.
  - (b) Ditulis sendiri di `hex-runtime`, tanpa dependency baru. Lebih
    banyak kode dengan memory ordering yang halus, dan hanya diuji dengan
    stress test kita sendiri.
- **Usulan:** (a). Risiko bug memory ordering paling kecil.
- **Keputusan:** (a) `crossbeam-deque`.
- **Status:** diputuskan (Damaera, 2026-11-11)

## [2026-11-11] D67. Alokator objek (T90)
- **Konteks:** overview, Toolchain: "an allocator such as mimalloc". Rencana
  M3 meminta `mimalloc` ditanyakan dulu, dan pilihan diambil dari ukuran.
  Sekitar 58% waktu aktif binary trees ada di malloc/free sistem macOS.
  Damaera meminta keduanya diukur.
- **Opsi dan ukuran** (M3 Pro, `time -l`, 3 ronde; objek heap dan buffer
  array):

  | | binary trees 18 | JSON 5000 × 10 | HTTP JSON 64 koneksi | RSS binary trees / JSON |
  | --- | --- | --- | --- | --- |
  | Sistem | 17,5 miliar siklus | 4,97 miliar | 94 ribu siklus per request | 83 / 28 MB |
  | (a) `mimalloc` (`libmimalloc-sys`) | 8,7 miliar (−50%) | 3,21 miliar (−35%) | 89 ribu (−6%) | 97 / 25 MB |
  | (b) size class sendiri | 9,3 miliar | 3,17 miliar | 88 ribu | 119 / 30 MB |

  Size class sendiri: kelas berkelipatan 16 byte sampai 512, free list per
  thread, chunk 64 KB, setengah dikembalikan ke daftar global di atas 1024
  blok. Memori tidak pernah dikembalikan ke sistem.
- **Usulan:** (a). Lebih cepat di binary trees, setara di JSON dan HTTP,
  lebih hemat memori daripada (b), dan sudah matang untuk free lintas
  thread serta mengembalikan memori.
- **Keputusan:** (a) `mimalloc`, untuk objek heap dan buffer array. Nilai
  Rust milik runtime sendiri tetap memakai alokator sistem.
- **Status:** diputuskan (Damaera, 2026-11-11: "ukur keduanya", pakai yang
  lebih cepat)

## [2026-11-11] D68. Panic dan pembatalan di kode LLVM (T93)
- **Konteks:** unwinder runtime (D22, T67a) menelusuri frame pointer dan
  melanjutkan di landing pad hanya dengan sp, fp dan pc. Itu benar untuk
  Cranelift, karena konvensi `tail` menganggap semua register rusak
  setelah call. Di LLVM, `tailcc` menyimpan register callee-saved, jadi
  melompat ke tengah fungsi tanpa memulihkannya salah. T92 belum punya
  landing pad: yang dipegang pemanggil bocor saat panic atau pembatalan
  lewat, dan guard `Shared.update`/`modify` yang tertinggal tidak pernah
  melepas kuncinya. Panic hanya dimulai dari kode yang dikompilasi
  (runtime tidak pernah unwind sendiri), dan selalu berhenti di `enter`,
  yang memulihkan semua register callee-saved.
- **Opsi:**
  - (a) **Unwinder sistem, tanpa biaya saat tidak panic.** Call yang
    memegang objek menjadi `invoke` dengan landing pad `cleanup`
    (melepas, lalu `resume`), memakai personality `__gcc_personality_v0`
    (ada di libSystem macOS dan libgcc Linux). Runtime memulai unwind
    dengan `_Unwind_ForcedUnwind`. Fungsi stop-nya berhenti di frame
    `hex_enter` (fp sama dengan `entry`), lalu melanjutkan di sana
    seperti sekarang. Butuh tabel unwind (`uwtable`), jadi binary lebih
    besar, dan bergantung pada libunwind/libgcc.
  - (b) **Cek setelah call.** `hex_unwind` di kode LLVM hanya menandai
    header task lalu kembali. Setiap call yang bisa panic diikuti load
    dan branch: kalau ditandai, fungsi melepas yang dipegangnya lalu
    kembali ke pemanggilnya, sampai `enter`. Tidak bergantung pada
    unwinder sistem, tetapi ada biaya di setiap call, juga saat tidak
    panic.
  - (c) Walker frame pointer sendiri yang membaca LSDA LLVM. Tidak layak:
    register callee-saved harus dipulihkan dari CFI.
- **Usulan:** (a). `--release` adalah build untuk kecepatan, dan (a) tidak
  menambah apa pun di jalur normal. Mekanismenya sama dengan C dan Rust di
  platform yang sama. Batas `enter` dan perilakunya tetap.
- **Keputusan:** (a) unwinder sistem: landing pad `cleanup` di LLVM,
  `_Unwind_ForcedUnwind` dari runtime, berhenti di `enter`.
- **Status:** diputuskan (Damaera, 2026-11-11)

## [2026-11-11] D69. Di mana cache monomorphization disimpan (T95)
- **Konteks:** T95 menyimpan hasil kompilasi setiap instansiasi "di
  direktori build", tetapi Hex belum punya direktori build: `hex build`
  menulis binary ke direktori kerja, `hex dev` ke direktori sementara, dan
  `hex test` ke direktori sementara juga. Yang sudah ada: `hex dev` dan
  `hex fmt` melewati direktori `target`. Di proyek 100.000 baris (T80),
  kompilasi Cranelift memakan sekitar 3,5 dari 7 detik build; check dan
  lower sekitar 2,4 detik. Kunci cache adalah hash isi fungsi (CLIF
  setelah monomorphization), ISA, versi Cranelift dan versi `hex`. Isinya
  hanya fungsi yang dipakai build terakhir, jadi ukurannya mengikuti
  program. Hanya build Cranelift yang memakai cache; LLVM (`--release`)
  mengoptimasi seluruh modul sekaligus.
- **Opsi:**
  - (a) **`target/cache/` di akar program:** direktori paket (yang punya
    `hex.toml`), atau direktori file yang dibangun. Satu file cache per
    binary (`target/cache/<nama>`). Sederhana, sesuai kata plan, dan
    `target` sudah dilewati `hex dev` dan `hex fmt`. Kekurangannya, `hex
    build hello.hex` membuat `target/` di sebelah skrip kecil.
  - (b) Cache per pengguna (`~/Library/Caches/hex`, `$XDG_CACHE_HOME/hex`),
    seperti Go. Tidak mengotori proyek dan dipakai bersama antarproyek,
    tetapi butuh aturan pembersihan ukuran.
  - (c) Seperti (a) hanya untuk paket; build satu file tanpa cache.
- **Usulan:** (a). `hex dev`, `hex build` dan `hex test` memakai cache yang
  sama di akar program; `--release` tidak memakainya. Cache yang rusak
  atau dari versi lain diabaikan dan ditulis ulang, jadi menghapus
  `target/` selalu aman.
- **Keputusan:** (a) `target/cache/<nama binary>` di akar program, untuk
  `hex build`, `hex dev` dan `hex test` dengan Cranelift.
- **Status:** diputuskan (Damaera, 2026-11-11)

## [2026-11-11] D70. Cara memanggil anggota trait (M4, T100)
- **Konteks:** reference §8 menunjukkan `trait Show = { let show: self =>
  string }` dan `impl Show for point`, tetapi tidak menunjukkan cara
  memanggil `show` untuk sebuah `point`. Trait bawaan dipakai lewat
  operator, interpolasi dan `for`. Hex memanggil fungsi lewat modul dan
  pipe (`p->Point.area`).
- **Opsi:**
  - (a) **Lewat nama trait, seperti modul:** `Describe.describe(p)` dan
    `p->Describe.describe`. Tidak ada aturan pencarian baru, dan selalu
    jelas trait mana yang dipakai.
  - (b) Nama anggota langsung, kalau trait-nya di scope (`describe(p)`,
    `p->describe`). Lebih pendek, tetapi bisa bentrok dengan fungsi biasa
    dan butuh aturan scope trait.
  - (c) Keduanya: (a) selalu bisa, (b) setelah `open Describe`.
- **Usulan:** (a). Sama dengan cara memanggil fungsi modul, dan pipe tetap
  enak dibaca. (c) bisa ditambah nanti tanpa merusak kode lama.
- **Keputusan:** (a) lewat nama trait: `Describe.describe(p)` dan
  `p->Describe.describe`.
- **Status:** diputuskan (Damaera, 2026-11-11)

## [2026-11-11] D71. Batas trait di M4 (T98–T101)
- **Konteks:** reference §8 hanya mengecualikan associated types, `dyn` dan
  specialization dari v0.1. Ada dua hal yang tidak disebut: `impl` untuk
  tipe generik (`impl Iterable<'a> for stack<'a> where 'a: ...`), dan
  anggota trait dengan isi bawaan.
- **Opsi:**
  - (a) **`impl` generik boleh, isi bawaan tidak.** Anggota trait hanya
    deklarasi, seperti contoh §8. `impl` boleh untuk tipe generik dengan
    `where` untuk parameternya. Ini perlu untuk `Iterable` dan `Show` pada
    koleksi buatan pengguna.
  - (b) Keduanya boleh. Isi bawaan mengurangi kode berulang, tetapi
    menambah aturan (isi bawaan yang ditimpa, dan urutan pengecekan).
  - (c) Hanya `impl` untuk tipe konkret.
- **Usulan:** (a). Isi bawaan bisa ditambah nanti tanpa merusak kode lama.
- **Keputusan:** (a) `impl` generik boleh, dengan `where` untuk
  parameternya; anggota trait tanpa isi bawaan.
- **Status:** diputuskan (Damaera, 2026-11-11)

## [2026-11-11] D72. Registry dan sumber dependency (T103–T106)
- **Konteks:** overview: "`hex add`: package manager with a lockfile and
  versioned registry". Reference §13 hanya menunjukkan `"hex/postgres" =
  "2.3"`. Spec tidak menyebut bentuk registry, cara paket masuk ke sana,
  tempat unduhan disimpan, cara resolusi versi, atau dependency lokal.
  Layanan registry di hex.sh belum ada.
- **Opsi:**
  - (a) **Registry statis:** indeks per paket (versi, sha256, dependency)
    dan arsip per versi, sebagai file biasa yang bisa dilayani dari
    direktori lokal atau dari host statis mana pun lewat HTTPS. `hex`
    mengunduh dengan `curl` dan membongkar dengan `tar`, seperti `cc` untuk
    link, jadi tanpa crate HTTP. Ada juga dependency `path` untuk
    pengembangan, dan `hex publish` menulis ke registry lokal. Registry
    default di hex.sh dipasang nanti, dengan format yang sama.
  - (b) Berbasis git: dependency adalah repo git dengan tag versi (lewat
    perintah `git`), dan registry hanya indeks nama ke URL.
  - (c) M4 hanya dependency `path` dan git, registry di M5.
- **Rincian usulan untuk (a):**
  - `"2.3"` berarti versi kompatibel terbaru (`>= 2.3.0, < 3.0.0`), dengan
    satu versi per paket di program;
  - `hex.lock` mencatat versi persis dan sha256;
  - unduhan disimpan di cache per pengguna, yang tidak pernah diubah;
  - test hanya memakai registry lokal.
- **Usulan:** (a). Sesuai kata "versioned registry" di spec, bisa diuji
  tanpa jaringan, dan tidak menambah dependency besar.
- **Keputusan:** (a) registry statis (indeks dan arsip, dari direktori lokal
  atau HTTPS lewat `curl` dan `tar`), dependency `path`, `hex publish` ke
  registry lokal, dan rincian versi, `hex.lock` serta cache sesuai usulan.
- **Status:** diputuskan (Damaera, 2026-11-11)

## [2026-11-11] D73. Nama modul dependency di kode (T103)
- **Konteks:** `"hex/postgres" = "2.3"` tidak menjelaskan bagaimana kode
  memanggil isi paket itu, atau apa yang terjadi kalau namanya bentrok
  dengan modul lokal.
- **Opsi:**
  - (a) **Segmen terakhir dengan huruf besar:** `hex/postgres` menjadi
    `Postgres`, dan `src/pool.hex` milik paket itu menjadi
    `Postgres.Pool`. Bentrok dengan modul lokal atau dependency lain
    adalah error, dengan saran `as` di `hex.toml`.
  - (b) Selalu nama eksplisit: `"hex/postgres" = { version = "2.3", as =
    "Pg" }`.
  - (c) Path lengkap: `Hex.Postgres`.
- **Usulan:** (a), dengan `as` hanya untuk bentrokan. Pendek seperti Go,
  dan bentrokan tidak pernah diam-diam.
- **Keputusan:** (a) segmen terakhir dengan huruf besar (`hex/postgres`
  menjadi `Postgres`); bentrokan adalah error, dengan `as` di `hex.toml`
  sebagai jalan keluar.
- **Status:** diputuskan (Damaera, 2026-11-11)

## [2026-11-11] D74. Kode native dari Rust di M4 (T107–T110)
- **Konteks:** reference §13 meminta:
  - `#[hex::export]` dengan binding yang dibuat `hex build`;
  - tipe `Bytes` yang melewati batas tanpa salinan;
  - binary jadi per platform untuk paket dengan kode native, supaya
    pengguna tidak butuh toolchain Rust.

  Contohnya memakai `use hex_ffi::export; #[export]`. Crate `hex` di
  crates.io sudah dipakai orang lain. Binary per platform butuh
  cross-compile, yang ada di M5. `Bytes` belum ada di stdlib.
- **Opsi:**
  - (a) **Dari sumber di M4.** Crate `hex-ffi`, dengan proc macro di
    `hex-ffi-macros` (dependency `syn`, `quote` dan `proc-macro2`).
    `hex build` menjalankan `cargo build`, termasuk untuk dependency yang
    punya `[native]`, jadi butuh toolchain Rust. Binary jadi menyusul di
    M5 bersama cross-compile, dan `Bytes` ditunda (`Vec<u8>` disalin
    sebagai `array<u8>`).
  - (b) Seperti (a), ditambah binary jadi untuk platform host di M4.
  - (c) Seperti (a), ditambah `Bytes` di M4.
- **Usulan:** (a). Binary jadi tanpa cross-compile hanya berguna untuk
  satu platform, dan `Bytes` adalah tipe stdlib tersendiri.
- **Keputusan:** (a) dari sumber: `hex-ffi` dan `hex-ffi-macros` (`syn`,
  `quote`, `proc-macro2` disetujui), `cargo build` lewat `hex build`; binary
  jadi menyusul di M5 bersama cross-compile, `Bytes` ditunda.
- **Status:** diputuskan (Damaera, 2026-11-11)

## [2026-11-11] D75. Keluaran `hex doc` (T113)
- **Konteks:** overview: "Documentation generated from pub items and doc
  comments". Stdlib §7: `example` "also shown by `hex doc`". Spec tidak
  menyebut bentuk keluarannya.
- **Opsi:**
  - (a) **HTML statis** di `target/doc/`, satu halaman per modul, dengan
    tautan antartipe, seperti rustdoc. Bisa dibuka tanpa server.
  - (b) Markdown di `target/doc/`.
  - (c) Teks di terminal untuk satu item (`hex doc Http.serve`), seperti
    `go doc`.
- **Usulan:** (a), dan (c) kalau waktunya cukup. HTML yang bisa dibuka
  langsung paling berguna untuk paket di registry.
- **Keputusan:** (a) HTML statis di `target/doc/`; tampilan terminal untuk
  satu item kalau waktunya cukup.
- **Status:** diputuskan (Damaera, 2026-11-11)

## [2026-11-11] D76. `Json.parse` di runtime lewat `sonic-rs` (T97)
- **Konteks:** parse JSON di Hex sekitar 34 ms per putaran, lawan sekitar
  5 ms di Rust (T97), dengan sekitar 9 alokasi per nilai. T97 memindahkan
  parse ke runtime. Pilihannya: parser biasa tulisan sendiri, atau parser
  SIMD. simdjson asli ditulis dalam C++, yang butuh toolchain C++ dan
  library C++ di setiap binary, jadi tidak dipakai.
- **Opsi:**
  - (a) Parser biasa di Rust, tanpa dependency.
  - (b) **`sonic-rs` 0.5** (SIMD untuk x86-64 dan aarch64, Rust stable).
    Dependency baru di `hex-runtime`: `ahash`, `bumpalo`, `bytes`,
    `faststr`, `itoa`, `ref-cast`, `serde` (dengan derive), `simdutf8`,
    `sonic-number`, `sonic-simd`, `thiserror`, `zmij`.
  - (c) `simd-json`, port simdjson. Input harus bisa diubah, jadi string
    Hex harus disalin dulu.
- **Keputusan:** (b) `sonic-rs`.
  - **Cara pakai:** lewat `Visitor` serde yang langsung membangun `node`
    Hex, tanpa `sonic_rs::Value` perantara. Angka mengikuti D48: `int`
    kalau muat, selain itu `float`. Batas kedalaman 128 dicek di
    `Visitor`.
  - **Error:** kalau `sonic-rs` menolak input, parser yang sekarang
    dijalankan ulang untuk menghasilkan baris, kolom dan pesan D48 yang
    sama persis. Input yang ditolak salah satu parser harus ditolak juga
    oleh yang lain; ini diuji.
  - **Ukuran:** ukuran binary program Hex sebelum dan sesudahnya dicatat
    di T97.
- **Status:** diputuskan (Damaera, 2026-11-11)

## [2026-11-12] D77. Anggota trait bawaan untuk `impl` (T101)
- **Konteks:** reference §8 hanya menulis anggota `Show` (`let show: self
  => string`) dan `From` (`From.from(e)` di §11). Prelude sudah punya
  `compare: ('a, 'a) => int` (D12) dan `hash: 'a => int`. Nama anggota
  `Eq`, `Num` dan `Iterable` tidak ditulis di mana pun. D71: anggota
  tanpa isi bawaan, jadi `impl` harus menulis semua anggota.
- **Yang hampir pasti (dari spec dan prelude):**
  - `Eq`: `let equal: (self, self) => bool`; `!=` adalah kebalikannya.
  - `Ord`: `let compare: (self, self) => int` (negatif, nol, positif);
    `<`, `<=`, `>`, `>=` lewat `compare`.
  - `Hash`: `let hash: self => int`.
  - `Show`: `let show: self => string`.
  - `From<'a>`: `let from: 'a => self`.
  - Lewat D70, `Eq`, `Ord`, `Hash`, `Show` dan `Num` bisa dipanggil untuk
    tipe apa pun yang memilikinya (`Show.show(3)`, `Ord.compare(a, b)`);
    `Iterable` dan `From` hanya untuk tipe dengan `impl`.
- **`Num`, opsi:**
  - (a) **Kata lengkap:** `add`, `subtract`, `multiply`, `divide`,
    `remainder` (semuanya `(self, self) => self`) dan `negate` (`self =>
    self`). Sesuai gaya nama stdlib (`String.startsWith`).
  - (b) Singkat: `add`, `sub`, `mul`, `div`, `rem`, `neg`.
- **`Iterable<'a>`, opsi:**
  - (a) **`let toArray: self => array<'a>`.** `for` memanggilnya sekali,
    lalu berjalan seperti `for` di array. Koleksi yang membungkus array
    tidak menyalin apa pun (hanya reference count). `break`, `continue`
    dan `return` bekerja seperti biasa. Tidak bisa malas (lazy): pohon
    dibangun dulu menjadi array.
  - (b) `let next: self => option<('a, self)>`. Malas, dan bisa tak
    terbatas, tetapi setiap langkah membuat tuple dan option, dan tipe
    itu sendiri menjadi kursornya.
- **Usulan:** `Num` (a), `Iterable` (a).
- **Keputusan:** `Num` (a) kata lengkap; `Iterable` (a) `toArray`; anggota
  `Eq`, `Ord`, `Hash`, `Show` dan `From` seperti di atas.
- **Status:** diputuskan (Damaera, 2026-11-12)

## [2026-11-12] D78. `impl Eq` dan `Hash` / `Ord` struktural (T101)
- **Konteks:** §8: `impl` trait otomatis menggantikan versi strukturalnya,
  misalnya membandingkan user lewat id. Kalau hanya `Eq` diganti, `Hash`
  struktural masih memakai semua field, jadi dua user yang `==` bisa punya
  hash berbeda, dan `HashMap` salah. Hal yang sama untuk `Ord`
  (`compare(a, b) != 0` padahal `a == b`).
- **Opsi:**
  - (a) **`impl Eq` menghapus `Ord` dan `Hash` struktural tipe itu.**
    Keduanya hanya ada lewat `impl` sendiri. Memakainya tanpa `impl`
    (kunci `HashMap`, `Array.sort`) adalah error di tempat pemakaian:
    "`user` has its own `Eq`, so it needs its own `Hash`" dengan saran
    `impl`. `impl Ord` atau `impl Hash` saja (tanpa `impl Eq`) boleh,
    misalnya mengurutkan menurut nama.
  - (b) Bebas, tanpa aturan; ketidakcocokan didokumentasikan.
  - (c) `impl` salah satu dari `Eq`, `Ord`, `Hash` mewajibkan ketiganya.
- **Usulan:** (a). Kode yang tidak memakai hash atau urutan tetap cukup
  satu `impl Eq`, dan kode yang salah tidak bisa terjadi diam-diam.
- **Keputusan:** (a) `impl Eq` menghapus `Ord` dan `Hash` struktural.
- **Status:** diputuskan (Damaera, 2026-11-12)

## [2026-11-12] D79. Nilai opaque yang dikirim kembali ke Rust (perbaikan T109)
- **Konteks:** reference §13: `Drop` sebuah `#[hex::opaque] struct` berjalan
  saat pemegang Hex terakhir selesai. Spec tidak menulis bagaimana nilai
  opaque dikirim kembali ke fungsi Rust. T109 menerimanya by value
  (`label(t: Ticket)`), yang memindahkan isinya keluar dari objek Hex:
  panggilan kedua panic, `Drop` berjalan terlalu cepat, dan dua task yang
  memanggilnya bersamaan membebaskan memori dua kali. Nilai opaque bisa
  dibagi antar task (D10), jadi bisa dipakai dari beberapa thread.
- **Opsi:**
  - (a) **Hanya `&Ticket`.** Rust meminjam isinya selama panggilan; Hex
    tetap pemiliknya. `Ticket` by value, dan opaque di dalam record,
    variant atau `Vec` yang dikirim ke Rust, adalah error dari macro
    dengan saran `&Ticket`. Tipe opaque wajib `Send + Sync`, karena
    `Drop` dan pinjaman bisa terjadi di thread mana pun.
  - (b) Seperti (a), ditambah by value untuk tipe `Clone`: Rust mendapat
    salinan.
  - (c) `&mut Ticket` juga boleh. Tidak aman, karena nilai Hex bisa
    dibagi.
- **Usulan:** (a). (b) bisa ditambah nanti tanpa merusak kode lama.
- **Keputusan:** (a) hanya `&Ticket`; by value dan opaque di dalam argumen
  adalah error macro; tipe opaque wajib `Send + Sync`.
- **Status:** diputuskan (Damaera, 2026-11-12)

## [2026-11-12] D80. Dependency transitif sebagai modul (perbaikan T103)
- **Konteks:** D73 memberi nama modul untuk dependency, dan bentrokan
  adalah error dengan `as` di `hex.toml`. D73 tidak menulis dependency
  milik dependency. T103 menjadikan semuanya modul tingkat atas program:
  app bisa memakai paket yang tidak dideklarasikannya, dan bentrokan
  dengan dependency transitif menunjuk ke `hex.toml` di dalam cache, yang
  tidak bisa diubah pengguna.
- **Opsi:**
  - (a) **Setiap paket hanya melihat dependency-nya sendiri.** Modul
    dependency `left` milik app tidak terlihat dari paket lain, dan
    dependency milik `left` tidak terlihat dari app. Bentrokan hanya dicek
    di dalam satu paket, jadi selalu bisa diperbaiki dengan `as` di
    `hex.toml` paket itu. Satu versi per paket di seluruh program (T105)
    tetap berlaku.
  - (b) Seperti sekarang: semua modul tingkat atas, satu ruang nama.
- **Usulan:** (a), seperti Go dan Cargo.
- **Keputusan:** (a) setiap paket hanya melihat dependency-nya sendiri.
- **Status:** diputuskan (Damaera, 2026-11-12)

## [2026-11-12] D81. Format dan tambahan yang ditulis di T104–T105
- **Konteks:** plan M4 meminta format persis `hex.lock` dan indeks
  registry diputuskan di tugasnya, dengan pertanyaan kalau perlu. T104 dan
  T105 menuliskannya hanya di catatan plan, ditambah hal di luar D72:
  - URL `file://`, bagian `[registry]` di `hex.toml`, `hex publish
    --name`, dan variabel `HEX_CACHE` untuk lokasi cache;
  - versi `0.y` kompatibel sampai minor berikutnya (`"0.2"` berarti `>=
    0.2.0, < 0.3.0`), dan `"1.2.3"` berarti versi itu saja;
  - `hex.lock` dan indeks mirip TOML tetapi bukan TOML yang sah
    (`[acme/widget]`, `[1.2.3]`, nilai tanpa tanda kutip).
- **Opsi:**
  - (a) **Terima tambahan itu; ubah kedua file menjadi TOML yang sah**
    (`[[package]]` dengan `name`, `version`, `checksum` bertanda kutip),
    dibaca dengan parser TOML kecil yang sudah ada untuk `hex.toml`.
  - (b) Terima semuanya apa adanya.
  - (c) Buang tambahan yang tidak ada di D72.
- **Usulan:** (a). File yang terlihat seperti TOML akan dibuka orang
  dengan alat TOML.
- **Keputusan:** (a) tambahan diterima; `hex.lock` dan indeks menjadi TOML
  yang sah.
- **Status:** diputuskan (Damaera, 2026-11-12)

## [2026-11-13] D82. Daftar code action di LSP (T115)
- **Konteks:** plan M4 meminta daftar persis code action diputuskan di
  T115: hanya dari diagnostik yang saran perbaikannya pasti.
- **Keputusan (diambil di tugas, tanpa pertanyaan: daftar ini kecil dan
  bisa ditambah tanpa merusak apa pun):**
  - nama, field, modul atau anggota modul yang salah ketik, kalau saran
    "did you mean `x`?" hanya satu nama: ganti dengan nama itu;
  - assign ke `let` atau parameter yang tidak `mut`: sisipkan `mut ` di
    deklarasinya;
  - record di kepala `if`/`while`/`switch`/`for`: bungkus dengan `( )`.
- **Bukan code action:** saran yang butuh keputusan (tipe yang salah,
  `where` yang kurang, kasus `switch` yang hilang, `impl` yang kurang).
- **Status:** diputuskan di T115 (2026-11-13); bisa ditinjau ulang.

## [2026-11-13] D83. Implementasi TLS (M5)
- **Konteks:** stdlib §5: `Tls` untuk klien dan server, TLS 1.2 dan 1.3,
  memuat sertifikat; `Http.serve(app, ~port, ~tls)` dan `Http.fetch` ke
  `https://`. Membuat TLS sendiri tidak masuk akal. Runtime sudah memakai
  `mio`, jadi pustakanya harus bisa digerakkan dari socket non-blocking.
- **Opsi:**
  - (a) **`rustls` 0.23 dengan provider kripto `ring`.** Rust murni kecuali
    assembly `ring` (di-build lewat `cc` yang sudah dipakai). Sertifikat
    akar dari sistem lewat `rustls-native-certs`; PEM lewat
    `rustls-pki-types`. Dependency baru: `rustls`, `ring`, `webpki`,
    `rustls-pki-types`, `rustls-native-certs`.
  - (b) `rustls` dengan `aws-lc-rs`: lebih cepat untuk sebagian cipher dan
    punya mode FIPS, tetapi butuh `cmake` dan build C yang besar.
  - (c) OpenSSL lewat `native-tls`: memakai pustaka sistem; berbeda tiap
    platform, dan di macOS bukan OpenSSL.
- **Usulan:** (a). `ring` juga cukup untuk `Crypto` (D85).
- **Keputusan:** (a) `rustls` 0.23 dengan `ring`, akar sertifikat dari sistem; dependency
  `rustls`, `ring`, `webpki`, `rustls-pki-types`, `rustls-native-certs`
  disetujui.
- **Status:** diputuskan (Damaera, 2026-11-13)

## [2026-11-13] D84. HTTP/2 (M5)
- **Konteks:** stdlib §5: `Http` mendukung HTTP/1.1 dan HTTP/2, dan klien
  memakai ulang stream HTTP/2. Crate `h2` matang, tetapi memakai trait io
  dan `Future` gaya tokio; runtime Hex memakai green thread di atas `mio`.
- **Opsi:**
  - (a) **`h2` dengan adaptor kecil:** socket Hex mengimplementasikan
    `AsyncRead`/`AsyncWrite` lewat reactor yang sudah ada, dan future `h2`
    dijalankan di task Hex yang parkir sampai waker-nya dipanggil. Tidak
    ada runtime tokio. Dependency baru: `h2`, `http`, `bytes`, dan `tokio`
    (hanya fitur `io-util`, tanpa runtime).
  - (b) HTTP/2 ditulis sendiri di runtime (frame, flow control, HPACK).
    Tanpa dependency besar, tetapi kode protokol yang banyak dan rawan.
  - (c) HTTP/2 hanya di server, klien HTTP/1.1 saja di M5.
- **Usulan:** (a). HTTP/2 lewat ALPN di atas TLS; tanpa TLS, HTTP/2 hanya
  dengan "prior knowledge" (h2c) di sisi klien bila diminta.
- **Keputusan:** (a) `h2` dengan adaptor ke reactor Hex, tanpa runtime tokio; dependency
  `h2`, `http`, `bytes`, `tokio` (fitur `io-util`) disetujui.
- **Status:** diputuskan (Damaera, 2026-11-13)

## [2026-11-13] D85. Implementasi `Crypto` (M5)
- **Konteks:** stdlib §6: SHA-256 dan SHA-512, HMAC, random yang aman,
  AES-GCM, Ed25519, perbandingan constant-time; §7: `Crypto.withSeed`.
- **Opsi:**
  - (a) **`ring`** (sama dengan TLS, D83(a)) untuk semuanya.
  - (b) Crate RustCrypto (`sha2`, `hmac`, `aes-gcm`, `ed25519-dalek`,
    `getrandom`): lebih banyak crate kecil.
- **Usulan:** (a); `Crypto.withSeed` memakai generator yang bisa diulang
  (ChaCha20 dari benih) hanya di dalam test.
- **Keputusan:** (a) `ring`; `Crypto.withSeed` memakai generator yang bisa diulang di
  test saja.
- **Status:** diputuskan (Damaera, 2026-11-13)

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
- **Status:** diputuskan (Damaera, 2026-11-13)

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
- **Status:** diputuskan (Damaera, 2026-11-13)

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

## [2026-11-13] D90. `Bytes` (M5, dari D74)
- **Konteks:** stdlib §3: `Bytes`, buffer byte yang immutable, dibangun
  dengan `Bytes.Builder` lewat `let mut`; reference §13: `Bytes` melewati
  jembatan Rust tanpa salinan. Body HTTP, TLS, `Crypto` dan driver memakai
  byte.
- **Opsi:**
  - (a) **Objek runtime sendiri** (header, panjang, byte), berbeda dari
    `array<u8>`; slice tanpa salinan; `Bytes.Builder` memakai copy-on-write
    seperti array. Di jembatan, Rust meminjam `&[u8]` dan mengembalikan
    `hex_ffi::Bytes` yang membungkus `Vec<u8>` tanpa salinan.
  - (b) `Bytes` sebagai alias opaque untuk `array<u8>`: lebih sedikit kode,
    tetapi setiap byte disimpan satu slot elemen dan tidak bisa
    menyerahkan `Vec<u8>` tanpa salinan.
- **Usulan:** (a).
- **Keputusan:** (a) objek runtime sendiri, tanpa salinan di jembatan.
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
    di luar batas.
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
        `toReversed`, `with(xs, i, v)`.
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

## [2026-11-14] D93. Satuan `padStart`/`padEnd` dan `$` di `replace` (T151)
- **Konteks:** D92 meminta nama dan perilaku JS untuk `String`. Ada dua
  hal yang tidak bisa ditiru langsung:
  - Di JS, panjang target `padStart`/`padEnd` dihitung dalam satuan
    UTF-16. Di Hex, `String.length` menghitung byte (D13), dan menambah
    pad per byte bisa memotong karakter di tengah.
  - Di JS, teks pengganti `replace`/`replaceAll` membaca pola `$&`,
    `` $` ``, `$'` dan `$$`, bahkan kalau polanya string biasa.
- **Pertanyaan 1: satuan pad.**
  - (a) **Karakter (code point):** `"é"->String.padStart(3, " ")`
    memberi `"  é"`, jadi teks tetap rata. Pad yang tidak muat dipotong per
    karakter, seperti JS.
  - (b) Byte, sama dengan `String.length`; pad dipotong di batas karakter,
    jadi hasilnya bisa lebih pendek dari target.
  - **Usulan:** (a). Indeks `indexOf`, `lastIndexOf` dan `slice` tetap
    byte (D13), karena hasilnya dipakai sebagai offset untuk `slice`.
- **Pertanyaan 2: `$` di teks pengganti.**
  - (a) **Teks pengganti dipakai apa adanya;** pola `$` JS tidak dibaca.
    Pola dengan `$&` menunggu `Regex`.
  - (b) Seperti JS, `$&` dan kawan-kawan dibaca.
  - **Usulan:** (a): perilaku JS ini jarang disengaja dan mudah
    mengejutkan.
- **Keputusan:** kedua usulan: (a) untuk Pertanyaan 1 (pad dihitung
  dalam karakter) dan (a) untuk Pertanyaan 2 (teks pengganti apa adanya).
- **Status:** diputuskan (Damaera, 2026-11-14)

## [2026-11-14] D94. API F1 mengikuti Node (`Bytes`, `Encoding`, `Net`, `Url`)
- **Konteks:** D92 membuat stdlib primitif mengikuti JS. Untuk F1
  (T117–T120) diminta API yang terasa seperti Node. Yang tetap berlaku:
  - data-first;
  - tanpa callback, event atau promise: panggilan menunda task (stdlib §1
    prinsip 4), jadi `socket.on("data", ...)` menjadi `Net.Socket.read`
    dan `net.createServer(cb)` menjadi `Net.serve(handler, ...)`, sejajar
    dengan `Http.serve`;
  - resource menutup diri (prinsip 3), jadi tidak ada `close`/`destroy`;
  - error bertipe (prinsip 1), dan `option`/`result` menggantikan
    `null`/`undefined`/throw (D92).
  Yang ditiru dari Node adalah nama, bentuk data dan perilaku.

- **Pertanyaan 1: `Bytes` (review T117).** Dibandingkan dengan `Buffer` dan
  `Uint8Array`, ada lima hal yang berbeda:
  - `slice` sekarang panik di luar rentang. `Buffer.subarray` dan
    `Uint8Array.slice` membaca indeks negatif dari belakang dan memotong
    rentang yang lewat ujung, sama seperti `Array.slice` dan
    `String.slice` sejak D92.
  - `concat(a, b)` menerima dua buffer. Node: `Buffer.concat(list)`.
  - `Bytes.Builder` adalah submodul tersendiri, padahal sejak D92
    `Array.push` mengubah variabel `let mut` di tempat. Builder sendiri
    tidak punya tipe: `withCapacity` sudah mengembalikan `bytes`.
  - Belum ada pencarian (`indexOf`, `includes`) dan pembacaan angka biner
    (`readUInt32BE`, ...), padahal TLS, HTTP/2 dan protokol Postgres
    membutuhkannya.
  - `at` dengan indeks negatif belum ada (`Uint8Array.at`).
  - **Opsi:**
    - (a) **Samakan dengan Node:**
      - `slice(b, start, end)` seperti JS (negatif dari belakang,
        dipotong, mundur menjadi kosong), tetap tanpa salinan seperti
        `subarray`.
      - `at(b, i) -> option<int>`.
      - `concat(array<bytes>)`.
      - `indexOf(b, needle) -> option<int>` dan `includes`.
      - `push` dan `append` pindah ke `Bytes` dan mengubah `let mut` di
        tempat, seperti `Array.push`; `Bytes.Builder` dihapus.
        `Bytes.alloc(n)` memberi n byte nol (seperti `Buffer.alloc`),
        dan `Bytes.withCapacity(n)` tetap ada sebagai tambahan Hex.
      - `readUInt8/16/32/64BE/LE` dan `readInt...` memberi `option`
        (`None` di luar buffer). `writeUInt...BE/LE(b, offset, value)`
        mengubah di tempat dan panik di luar buffer, seperti `RangeError`
        di Node. 64-bit memakai `u64`/`i64`, jadi tanpa kata `Big` dari
        Node.
      - `get` dan `push` tetap memakai `int` (seperti `number` di Node),
        karena literal `u8` butuh akhiran `255u8`.
      - `toString` tetap `result` (stdlib §3: validasi UTF-8). `Show`
        tetap hex rapat (`6869`).
    - (b) Tetap seperti T117. Hanya `slice` disamakan dengan JS.
  - Catatan: seperti `subarray` di Node, slice kecil menahan seluruh
    buffer induknya. Ini perlu ditulis di dokumentasi.
  - **Usulan:** (a). Stdlib §3 (`Bytes.Builder`) diperbarui.

- **Pertanyaan 2: `Encoding`.**
  - (a) **Nama JS standar di `Bytes`** (`Uint8Array.fromBase64`,
    `toBase64`, `fromHex` dan `toHex`, ES2026, ada di Node 25):
    - `Bytes.toBase64(b, ~alphabet=?, ~omitPadding=?)` dengan
      `alphabet` `Base64 | Base64Url`;
    - `Bytes.fromBase64(s, ~alphabet=?) -> result<bytes, encodingError>`;
    - `Bytes.toHex`, dan `Bytes.fromHex -> result`;
    - UTF-16 lewat `~encoding` di `fromString` dan `toString`
      (`Utf8 | Utf16le | Latin1`), seperti `Buffer.from(s, "utf16le")`
      dan `buf.toString("utf16le")`.
    Modul `Encoding` dihapus dari stdlib §6, dan T118 menjadi "encoding
    di `Bytes`".
  - (b) Satu argumen `~encoding` untuk semuanya, seperti `Buffer`
    (`Bytes.fromString(s, ~encoding=Base64)`). Masalahnya, `fromString`
    harus selalu mengembalikan `result` karena base64 bisa gagal,
    sedangkan `toString` hex tidak pernah gagal.
  - (c) Modul `Encoding` sesuai spec (`Encoding.base64Encode(b)`). Ini
    tidak seperti Node.
  - **Usulan:** (a).

- **Pertanyaan 3: `Net`, DNS dan UDP.** Node memisahkan `net` (TCP),
  `dns` dan `dgram` (UDP). Stdlib §5 menaruh ketiganya di `Net`.
  - **TCP, sama untuk semua opsi:**
    - `Net.listen(~port, ~host=?) -> result<Net.Server.t, netError>`, dan
      `Net.Server.address(s)` memberi `{address, family, port}`, seperti
      `server.address()`. Port 0 memberi port bebas untuk test.
    - `Net.Server.accept(s)` memberi satu socket.
    - `Net.serve(handler, ~port, ~host=?)` menjalankan setiap koneksi di
      task sendiri, seperti callback `net.createServer`.
    - `Net.connect(~host, ~port, ~timeout=?)`.
    - `Net.Socket.read -> result<option<bytes>, netError>`, dengan `None`
      untuk event `end`.
    - `write(s, bytes)`; `end(s)` untuk half-close.
    - `remoteAddress` dan `localAddress`.
    - `setNoDelay`, `setKeepAlive`, dan `setTimeout(s, duration)`: `read`
      memberi `Error(TimedOut)`.
  - **`netError`:**
    - kode error Node dipetakan ke variant: `ConnectionRefused`,
      `ConnectionReset`, `TimedOut`, `AddressInUse`, `NotFound(host)`,
      `BrokenPipe`, `Unreachable`, dan `Other(string)`;
    - `Show` mencetak seperti Node (`connect ECONNREFUSED
      127.0.0.1:8080`);
    - `Net.code(e)` memberi kodenya (`"ECONNREFUSED"`).
  - **Opsi tempat DNS dan UDP:**
    - (a) **Modul Node:**
      - `Dns.lookup(host) -> result<{address, family}, netError>`;
      - `Dns.lookupAll` untuk `{all: true}`;
      - `Dgram.createSocket(Udp4 | Udp6)`, `bind(~port, ~address=?)`,
        `send(s, msg, ~port, ~address)`, dan `receive(s)`, yang memberi
        `(bytes, remoteInfo)` sebagai ganti event `message`.
      Tabel stdlib §5 diperbarui.
    - (b) Tetap di `Net` sesuai spec, dengan nama yang sama: `Net.lookup`
      dan `Net.Udp.*`.
    - (c) Gaya Go untuk semuanya (`Net.dial`, `conn.close`).
  - **Usulan:** (a). Orang Node mencari `dns.lookup`, bukan
    `net.lookup`.

- **Pertanyaan 4: `Url`.**
  - (a) **WHATWG `URL` dan `URLSearchParams` seperti JS:**
    - `Url.parse(input, ~base=?) -> result<Url.t, urlError>`. Ini
      `result`, bukan `option` seperti `URL.parse` di JS, karena spec
      meminta `urlError` dengan alasannya (`new URL` melempar error).
      `Url.canParse` juga ada.
    - `Url.t` opaque, dengan getter bernama properti JS: `href`,
      `protocol` (`"https:"`), `username`, `password`, `host`,
      `hostname`, `port` (di JS string kosong, di Hex `option<int>`),
      `pathname`, `search`, `hash`, `origin`, dan `toString`.
    - Setter (`setPathname`, `setSearch`, `setHash`, `setPort`, ...)
      mengubah `let mut` di tempat, seperti setter `Date` (D92), supaya
      normalisasi tetap terjaga.
    - `Url.SearchParams` seperti `URLSearchParams`: `fromString`,
      `get -> option`, `getAll`, `has`, `size`, `entries`, `toString`.
      `append`, `set`, `delete` dan `sort` mengubah di tempat.
      `Url.searchParams(u)` dan `Url.setSearchParams(u, p)` juga ada.
    - Percent-encoding memakai nama global JS: `Url.encodeURIComponent`,
      `Url.decodeURIComponent -> result`, `Url.encodeURI` dan
      `Url.decodeURI`.
  - (b) Record dengan field biasa. Mengisi field langsung melewati
    normalisasi dan percent-encoding.
  - **Usulan:** (a).
- **Keputusan:** semua usulan (a): `Bytes` disamakan dengan Node
  (`Bytes.Builder` dihapus), encoding memakai nama JS standar di `Bytes`
  (modul `Encoding` dihapus), DNS dan UDP di modul `Dns` dan `Dgram`, dan
  `Url` mengikuti WHATWG `URL`/`URLSearchParams`.
- **Status:** diputuskan (Damaera, 2026-11-14)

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

## [2026-11-14] D96. Mengambil byte kunci `Crypto` (T121)
- **Konteks:** D95 memberi `Crypto.generateKey()` dan `ed25519KeyPair()`,
  serta `key(bytes)`, `ed25519PrivateKey(bytes)` dan
  `ed25519PublicKey(bytes)` untuk arah sebaliknya. Tidak ada cara
  mengambil byte dari kunci yang sudah dibuat, padahal kunci publik
  Ed25519 harus dikirim ke pihak lain, dan kunci yang dibuat
  `generateKey` perlu disimpan supaya data bisa dibuka lagi nanti. Di
  Node ini `keyObject.export()`.
- **Opsi:**
  - (a) Kunci tetap bertipe sendiri (`Crypto.key`,
    `Crypto.publicKey`, `Crypto.privateKey`), ditambah `keyBytes`,
    `publicKeyBytes` dan `privateKeyBytes` yang memberi `bytes` mentah
    (32 byte). `Show` kunci tidak mencetak isinya.
  - (b) Semua kunci berupa `bytes` biasa: `generateKey()` dan
    `ed25519KeyPair()` memberi `bytes`, sedangkan `seal`, `open`, `sign`
    dan `verify` memeriksa panjangnya sendiri (`seal` dan `sign` jadi
    `result`).
- **Usulan:** (a). Tipe sendiri mencegah kunci publik dipakai sebagai
  kunci privat, dan isi kunci tidak bocor lewat log.
- **Keputusan:** (a), tipe sendiri ditambah `keyBytes`, `publicKeyBytes`
  dan `privateKeyBytes`.
- **Status:** diputuskan (Damaera, 2026-11-14)

## [2026-11-14] D97. `Crypto.open` bentrok dengan kata kunci `open` (T121)
- **Konteks:** D95 menamai pasangan AES-GCM `seal` dan `open`. Tetapi
  `open` adalah kata kunci (reference §1, `open Geometry`), jadi
  `Crypto.open(k, sealed)` ditolak parser: "expected a field name after
  `.`".
- **Opsi:**
  - (a) Ganti nama menjadi `unseal`, pasangan `seal`.
  - (b) `encrypt` dan `decrypt`, seperti nama umum di Node dan Web Crypto.
  - (c) Bahasa mengizinkan kata kunci sebagai nama sesudah `Modul.` dan
    sebagai nama `let` di stdlib, seperti `x.default` di JS. Ini
    mengubah reference §1.
- **Usulan:** (a). Perubahan terkecil, dan pasangannya tetap jelas.
- **Keputusan:** (a), `seal` dan `unseal`.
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
- **Status:** terbuka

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
- **Status:** terbuka

## [2026-11-14] D100. `Http.Response`, `httpError` dan `Http.withMock` untuk klien (T124–T125)
- **Konteks:** D95 memberi `Http.fetch` bentuk WHATWG, dengan
  `Http.Response` berisi `status`, `ok`, `statusText`, `url`,
  `redirected` dan `headers` (`Http.Headers`). Tetapi `Http.response`
  sudah ada untuk server: record `{status, headers: array<(string,
  string)>, body: string}`, dan `Http.Response.json` sudah dipakai test
  server (`examples/todo-api`). Contoh stdlib §5 juga memakai
  `Http.Response.json` untuk hasil `fetch`. Selain itu `httpError` (D49)
  hanya punya error server, dan bentuk `withMock` belum ditulis.
- **Pertanyaan 1: tipe respons.**
  - (a) **Satu tipe untuk server dan klien,** seperti `Response` di
    Deno, Bun dan Workers: `Http.response` = `Http.Response.t` = `{status,
    statusText, headers: Http.Headers.t, body: bytes, url, redirected}`.
    `Http.Response.ok`, `text`, `json` dan `bytes` membaca keduanya.
    `Http.text`, `Http.json` dan `Http.noContent` tetap membuatnya, dan
    mock memakainya juga. Kode yang menulis record respons sendiri atau
    membaca `.body` sebagai `string` harus diubah.
  - (b) Dua tipe: `Http.response` server tetap, dan `Http.Response.t`
    baru untuk klien. `Http.Response.json` hanya untuk salah satunya,
    jadi test server atau contoh stdlib §5 harus memakai nama lain.
  - **Usulan:** (a).
- **Pertanyaan 2: `httpError` untuk klien.** Ditambah:
  `Network(Net.netError)`, `Tls(Tls.tlsError)`, `Timeout` (dari
  `~timeout`), `TooManyRedirects(string)` (lebih dari 20),
  `RedirectNotAllowed(string)` (`~redirect=Error`), `InvalidUrl(string)`
  dan `InvalidResponse(string)` (jawaban yang bukan HTTP yang sah). Error
  server yang lama tetap.
  - **Usulan:** ditambah seperti ini.
- **Pertanyaan 3: `Http.withMock(routes, f)`.**
  - (a) `routes: array<(string, Http.Response.t)>`, URL lengkap ke
    respons, dan hasilnya `('a, array<Http.sent>)` dengan `sent = {method,
    url, headers, body}`. URL yang tidak ada di mock membuat `panic` yang
    menyebut URL itu dan daftar URL mock, karena di test itu salah tulis.
    Redirect di mock diikuti seperti biasa.
  - (b) Sama, tetapi URL yang tidak ada memberi
    `Error(Network(ConnectionRefused(...)))`.
  - **Usulan:** (a).
- **Keputusan:** usulan diterima:
  - satu tipe respons `Http.Response.t` (= `Http.response`) untuk server,
    klien dan mock, dengan `body: bytes` dan `headers: Http.Headers.t`;
  - `httpError` ditambah `Network`, `Tls`, `Timeout`, `TooManyRedirects`,
    `RedirectNotAllowed`, `InvalidUrl` dan `InvalidResponse`;
  - `Http.withMock` dengan URL lengkap ke respons, log `Http.sent`, dan
    `panic` untuk URL yang tidak ada di mock.
- **Catatan pelaksanaan (T124):**
  - Varian timeout `fetch` bernama `TimedOut`, karena `Timeout` sudah
    milik `taskError` di prelude yang sama, dan konstruktor di satu modul
    harus berbeda (D27).
  - Pilihan `~redirect` ditulis `Http.Redirect.Follow`, `Manual` dan
    `Error`, di modul `Http.Redirect`: konstruktor `Error` di tingkat atas
    `Http` akan menutupi `Error` milik `result` di seluruh `http.hex`.
- **Status:** diputuskan (Damaera, 2026-11-14)
