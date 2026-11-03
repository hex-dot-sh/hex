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

## Milestone sekarang: M2 (server)
M1 (bahasa inti) selesai di macOS dan Linux (T56a). Lihat `docs/roadmap.md`
dan `docs/plan-m2.md`. Ringkasnya:
- Paket dengan `hex.toml` (D45); `Hash`, `HashMap`, `Map` sederhana;
  subset `Flag` dan `@deriving(flags)` (D39); `Json` dan `@deriving(json)`
- Runtime green thread: stack 1 MB dengan guard page, scheduler M:N,
  RC atomik hanya untuk nilai yang dibagi (D41), io lewat `mio` (D43),
  unwinding saat panic (D22), cek batas stack (D46)
- `Task`, `Shared`, `Channel`; `Log`, `Time`, `Duration`, `Env`
- Server HTTP/1.1 di atas `httparse` (D38), router, `Http.test`
- `hex test`, `Test.equal`, `Fs.withMemory`; benchmark pertama lawan Go
- Setiap tugas runtime diuji di macOS dan Linux (Docker, D47)
- BELUM dikerjakan di M2: klien HTTP dan TLS (M5), io_uring (dihapus, D43),
  Perceus dan LLVM (M3), trait/impl buatan pengguna (M4)

## Struktur
Cargo workspace di `crates/`:
- `hex-syntax`   lexer, parser, AST
- `hex-types`    type checker
- `hex-codegen`  Cranelift
- `hex-runtime`  reference counting, panic, Console
- `hex-cli`      perintah `hex`
- `hex-lsp`      language server untuk `hex lsp` (D53)

Program contoh untuk test ada di `examples/m1/` (target M1) dan
`examples/todo-api/` (target M2).

## Aturan kerja
- Kerjakan satu tugas kecil per kali, sesuai `docs/plan-m2.md`.
- Setiap fitur wajib punya test; `cargo test` harus lolos sebelum selesai.
- Test parser dan pesan error memakai snapshot test (crate `insta`).
- Pesan error untuk pengguna harus jelas, menunjuk baris, dan menyarankan
  perbaikan.
- Jalankan `cargo fmt` dan `cargo clippy` sebelum menganggap tugas selesai.
- Jangan menambah dependency besar tanpa bertanya dulu.
