# Hex compiler

Hex adalah bahasa baru: sintaks ReScript, compile ke binary native, data
immutable dengan `let mut` (copy-on-write), reference counting tanpa GC,
error lewat `result` dan `?`, concurrency dengan `Task`/`Shared`/`Channel`
tanpa async/await. Compiler, runtime dan tooling ditulis di Rust.

## Sumber kebenaran
- Spec lengkap ada di `docs/spec/` (overview.md, reference.md, stdlib.md).
- Spec adalah sumber kebenaran. Jangan menambah fitur di luar spec.
- Kalau spec ambigu atau bertentangan: jangan menebak. Catat di
  `docs/decisions.md` (pertanyaan + opsi + usulan), lalu tanya.

## Keputusan penting (ringkasan; detailnya di spec)
- Tidak ada: null, exception/try-catch, effects (`! io`), async/await,
  functor, polymorphic variant, list bawaan, operator `++`, tipe `never`,
  `unique`/`local`, pointer mentah, FFI ke C.
- Ada: `let` (immutable), `let mut` dan field `mut` (copy-on-write),
  `return`, `?` (singkatan return + From), `let ... else`, trait kecil
  (Eq/Ord/Hash/Show otomatis), `@deriving(json, from)`, `pub`, `opaque`.
- `panic` hanya menghentikan task-nya; di `main` keluar dengan status 101.
- Float: NaN == NaN dan diurutkan paling akhir; 0.0 == -0.0 (SameValueZero).
- Generik: monomorphization. Debug lewat Cranelift, release lewat LLVM.

## Milestone sekarang: M4 (ekosistem)
M1 (bahasa inti), M2 (server) dan M3 (cepat) selesai di macOS dan Linux
(T56a, T79, T96). `examples/m1/` dan `examples/todo-api/` jalan persis
seperti ditulis dengan kedua backend: Cranelift untuk build biasa, LLVM 19
untuk `--release`. Angka akhir M3 dan usulan target baru ada di
`docs/bench/m3.md`. Dari roadmap:
- trait dan `impl` buatan pengguna
- `hex add` dan registry
- jembatan Rust `#[hex::export]` untuk pengguna
- LSP lengkap (dasarnya sudah ada, D53) dan `hex doc`

`docs/plan-m4.md` masih draf: baru berisi tugas yang dibawa dari M3
(`Json.parse` di runtime). Susun dulu tugas roadmap M4 dari roadmap dan
spec, lalu minta persetujuan sebelum mulai.
- Suite benchmark dan penjaganya (`bench/check.sh`, T81) tetap dijalankan
  sebelum commit tugas yang menyentuh codegen atau runtime.
- Setiap tugas runtime tetap diuji di macOS dan Linux (Docker, D47), di
  arm64 dan x86-64.
- BELUM dikerjakan di M4: klien HTTP, TLS, HTTP/2 dan cross-compile (M5)

## Struktur
Cargo workspace di `crates/`:
- `hex-syntax`   lexer, parser, AST
- `hex-types`    type checker
- `hex-codegen`  Cranelift, dan LLVM 19 untuk `--release` (feature `llvm`)
- `hex-runtime`  reference counting, panic, scheduler, io, Task/Shared/
  Channel, server HTTP, runner `hex test`
- `hex-cli`      perintah `hex`
- `hex-lsp`      language server untuk `hex lsp` (D53)

Program contoh untuk test ada di `examples/m1/` (target M1) dan
`examples/todo-api/` (target M2). Benchmark ada di `bench/` (T78).

## Aturan kerja
- Kerjakan satu tugas kecil per kali, sesuai `docs/plan-m3.md`.
- Setiap fitur wajib punya test; `cargo test` harus lolos sebelum selesai.
- Test parser dan pesan error memakai snapshot test (crate `insta`).
- Pesan error untuk pengguna harus jelas, menunjuk baris, dan menyarankan
  perbaikan.
- Jalankan `cargo fmt` dan `cargo clippy` sebelum menganggap tugas selesai.
- Jangan menambah dependency besar tanpa bertanya dulu.
