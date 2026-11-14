# Hex

Bahasa pemrograman dengan sintaks ReScript, di-compile ke binary native,
tanpa garbage collector. Situs: hex.sh

Status: **M4 (ekosistem) selesai di macOS dan Linux** (aarch64 dan
x86-64). `examples/m1/`, `examples/todo-api/` dan `examples/m4/` jalan
persis seperti ditulis dengan kedua backend: Cranelift untuk build biasa,
LLVM 19 untuk `--release`. `examples/m4/shelf` memakai trait dan `impl`
buatan sendiri, dependency dari registry lokal lewat `hex add` dan
`hex.lock`, crate native Rust, contoh di `hex test`, dan `hex doc`.
Semuanya tanpa objek yang bocor, juga setelah panic dan pembatalan.
Linux diuji lewat Docker (`scripts/linux.sh`).

Angka M3 (`docs/bench/m3.md`, Apple M3 Pro):

- **Binary trees:** 0,84× Rust.
- **JSON parse dan print:** sekitar 5,5× Rust; 1,8× sejak T97 (M4).
- **Build debug proyek 100.000 baris:** 1,3–1,6× Go dari awal, dan 0,74×
  Go setelah satu modul berubah.
- **HTTP:** plaintext 0,92–1,03× throughput Go, JSON 0,73–0,95×.

Berikutnya M5 (web lengkap); lihat `docs/roadmap.md`.

Yang ada sekarang:
- **Bahasa (M1):** sintaks reference §1–9, type checker dengan inferensi,
  record, variant, `switch` exhaustive, `option`/`result`, `?`, `return`,
  `let mut` dengan copy-on-write, closure, argumen berlabel dan opsional,
  partial application, modul dan `pub`, serta trait bawaan Eq, Ord, Hash,
  Show dan Num. `@deriving(json, from, flags)`.
- **Trait (M4):** `trait` dan `impl` buatan pengguna, juga untuk tipe
  generik dengan `where`; panggilan lewat nama trait (`p->Describe.describe`)
  yang menjadi panggilan langsung. `impl` untuk trait bawaan menggantikan
  versi strukturalnya: Eq, Ord, Hash, Show, Num untuk operator, Iterable
  untuk `for`, dan From untuk `?`. `@noShow` mencetak tipe sebagai
  `<hidden>`, juga di dalam tipe lain. `@noEq` menghapus Eq, Ord dan Hash.
- **Paket (M4):** dependency `path` dan versi dari registry (direktori
  lokal atau HTTPS) di `hex.toml`, `hex add`, `hex publish`, resolusi
  versi yang kompatibel dengan `hex.lock`, dan cache unduhan yang dicek
  checksum-nya per file. Setiap paket hanya melihat dependency-nya
  sendiri.
- **Kode native (M4):** crate Rust di `[native]` dengan `#[export]`,
  `#[export(blocking)]`, `#[record]`, `#[variant]` dan `#[opaque]`
  (`hex-ffi`); `hex build` mem-build-nya lewat `cargo` dan menulis
  `src/native.hex`. Panic Rust menjadi panic Hex.
- **Runtime (M2):** green thread dengan stack 1 MB dan guard page,
  scheduler M:N, io lewat `mio`, reference count atomik hanya untuk nilai
  yang dibagi, unwinding saat panic, dan pembatalan.
- **Concurrency:** `Task` (`both`, `map`, `scope`/`spawn`, `timeout`,
  `sleep`, `isolate`), `Shared` dan `Channel`.
- **Server:** HTTP/1.1 di atas `httparse`, dengan framing ketat, batas
  ukuran dan waktu, dan shutdown rapi. Router dengan `:param`,
  middleware, `~onError`, `Http.json`, `Http.test`.
- **Stdlib:** `Int`, `Float`, `String`, `Array`, `Option`, `Result`,
  `Error`, `Console`, `Fs` (dengan `withMemory`), `Map`, `HashMap`,
  `HashSet`, `Json`, `Flag`, `Log`, `Time`, `Duration`, `Env`, `Test`.
- **Performa (M3):**
  - Reference counting: borrow inference, drop khusus, reuse (Perceus),
    dan perubahan di tempat untuk nilai yang tidak dibagi lagi.
  - Memori: escape analysis ke stack, arena per request dan
    `Arena.scope`, nilai global abadi, dan alokator mimalloc.
  - Scheduler work-stealing.
  - `--release` lewat LLVM 19.
  - Cache monomorphization di `target/cache/`.
  - Suite benchmark dengan penjaga regresi (`bench/check.sh`).
- **Tooling:** `hex build` (`--release` dengan LLVM), `hex dev`, `hex
  test` (termasuk contoh `example` yang dicocokkan dengan `// Output:`),
  `hex doc` (HTML di `target/doc/`), `hex fmt`, `hex add`, `hex
  publish`, dan `hex lsp` untuk editor: hover, definisi, referensi,
  outline, format, completion, signature help, rename lintas file dan
  paket, workspace symbol, quick fix, dan inlay hint. Komentar `///`
  menempel ke item di bawahnya, tetap ada setelah `hex fmt`, dan tampil
  di hover.

Yang belum ada (M5): klien HTTP, TLS, HTTP/2, driver database, `Html` dan
`Htmx`, cross-compile, binary jadi untuk paket native, `Bytes`, `hex
prof`, fuzz dan bench.

## Mulai
```bash
cargo build
cargo test
```

`cargo build` membuat `target/debug/hex` dan, di sebelahnya, runtime
`libhex_runtime.a` yang dicari `hex build`. Untuk mem-build dan link
program, `hex build` memanggil `cc`, jadi perlu C compiler. `--release`
butuh LLVM 19 (di macOS: `brew install llvm@19`; lokasinya diatur di
`.cargo/config.toml`). `hex` tanpa LLVM bisa dibangun dengan
`cargo build -p hex-cli --no-default-features`.

```bash
./target/debug/hex build examples/m1/hello.hex   # menulis ./hello
./hello
./target/debug/hex dev examples/m1/fib.hex        # build ulang setiap kali disimpan
./target/debug/hex fmt examples/                  # format di tempat
./target/debug/hex lsp                            # language server, untuk editor
./target/debug/hex help                           # semua perintah
```

Paket (direktori dengan `hex.toml`, program di `src/main.hex`).
Dependency `path` menjadi modul: `left = { path = "../left" }` dipakai
sebagai `Left`, dan hanya item `pub` yang terlihat. `hex publish
--registry <dir>` menulis paket ke registry lokal; `"greet" = "1.0.0"`
dengan `[registry]` mengunduh versi itu. `"2.3"` memilih rilis
kompatibel terbaru sebelum `3.0.0`, dan `hex.lock` mengunci versi
persis beserta checksum-nya. `hex add greet` menulis syarat itu ke
`hex.toml` tanpa mengubah baris lain, lalu memperbarui `hex.lock`.
`#[export]` di crate `hex-ffi` menyalin `String`, `Vec`, `Option`,
`Result`, dan angka ke nilai Hex; `resize_image` menjadi `resizeImage`.
`#[export(blocking)]` menjalankan fungsi di pool thread dan memarkir
task, jadi scheduler tidak tertahan. Panic Rust di batas menjadi panic
Hex yang bisa ditangkap `Task.isolate`.
`[native] crate = "native"` membuat `hex build` mengompilasi crate itu
dan menulis `src/native.hex`. `#[record]`, `#[variant]`, dan `#[opaque]`
menjadi tipe Hex; `Drop` pada tipe opaque berjalan saat pegangan
terakhir dilepas.

```bash
cd examples/todo-api
../../target/debug/hex dev -- --port 8080   # build, jalankan, ulangi setiap kali disimpan
../../target/debug/hex test                 # semua fungsi test... di src/*_test.hex
```

Dengan `HEX_LEAK_CHECK=1`, program melaporkan objek yang tidak pernah
dilepas dan keluar dengan status 1.

## Dokumen
- `docs/spec/`        spec bahasa (sumber kebenaran)
- `docs/roadmap.md`   milestone M1–M5
- `docs/plan-m1.md`   daftar tugas M1 (dibuat oleh Claude Code)
- `docs/plan-m2.md`   daftar tugas M2
- `docs/plan-m3.md`   daftar tugas M3
- `docs/plan-m4.md`   draf rencana M4
- `docs/bench/m2.md`  benchmark pertama, Hex lawan Go
- `docs/bench/m3.md`  suite benchmark M3, angka akhir dan usulan target
- `docs/bench/m4.md`  perubahan angka selama M4
- `docs/decisions.md` keputusan dan pertanyaan yang muncul saat membangun
  yang masih terbuka atau belum selesai dibuat; yang sudah dibuat
  diarsipkan per milestone di `docs/decisions/`
- `PROMPTS.md`        prompt awal untuk Claude Code
