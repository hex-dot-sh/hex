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
- `docs/decisions.md` hanya berisi keputusan yang terbuka atau belum selesai
  dibuat. Setelah tugasnya selesai, entri dipindah apa adanya ke
  `docs/decisions/mN.md` (D1–D37 di m1, D38–D59 di m2, D60–D69 di m3,
  D70–D82 di m4, D83 dan seterusnya di m5).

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
- Stdlib: nama dan perilaku mengikuti JS (`Math.floor`, `Array.at`,
  `Map`, `Date`); yang di JS `undefined`/`null`/`-1` menjadi `option`, yang
  melempar menjadi `result` (D92).

## Milestone sekarang: M5 (web lengkap)
M1 (bahasa inti), M2 (server), M3 (cepat) dan M4 (ekosistem) selesai di
macOS dan Linux (T56a, T79, T96, T116). `examples/m1/`,
`examples/todo-api/` dan `examples/m4/` jalan persis seperti ditulis
dengan kedua backend: Cranelift untuk build biasa, LLVM 19 untuk
`--release`. Ringkasan M4 ada di `docs/plan-m4.md` (T97–T116, perbaikan
R1–R5; keputusan D70–D82). Dari roadmap untuk M5:
- Html/Attr/Htmx, Sql dengan hex/postgres dan hex/sqlite
- TLS, HTTP/2, cross-compile antar macOS dan Linux (Windows ditunda di
  semua milestone, D113)
- klien Http (D44), sisa Flag (D39), Crypto, `hex prof`, fuzz dan bench
- binary jadi per platform untuk paket native, dan `Bytes` (D74)
- stdlib primitif ala JS, `Map`/`Set` dan `Date` (D92)

Lihat `docs/plan-m5.md` (T117–T153; keputusan D83–D97 dan D100), disetujui
2026-11-13 dan ditulis ulang 2026-11-14: API M5 mengikuti Node dan web
(D94, D95), dengan `Sql` seperti klien Turso dan `Crypto` bernama pendek.
- Suite benchmark dan penjaganya (`bench/check.sh`, T81) tetap dijalankan
  sebelum commit tugas yang menyentuh codegen atau runtime.
- Setiap tugas runtime tetap diuji di macOS dan Linux (Docker, D47), di
  arm64 dan x86-64.

## Struktur
Cargo workspace di `crates/`:
- `hex-syntax`   lexer, parser, AST
- `hex-types`    type checker
- `hex-codegen`  Cranelift, dan LLVM 19 untuk `--release` (feature `llvm`)
- `hex-runtime`  reference counting, panic, scheduler, io, Task/Shared/
  Channel, server HTTP, runner `hex test`
- `hex-cli`      perintah `hex`
- `hex-lsp`      language server untuk `hex lsp` (D53)
- `hex-ffi`      jembatan Rust untuk pengguna: `#[export]`, `#[record]`,
  `#[variant]`, `#[opaque]` (D74); proc macro di `hex-ffi-macros`

Program contoh untuk test ada di `examples/m1/` (target M1),
`examples/todo-api/` (target M2) dan `examples/m4/` (target M4). Benchmark ada di `bench/` (T78).

## Aturan kerja
- Kerjakan satu tugas kecil per kali, sesuai `docs/plan-m5.md`.
- Setiap fitur wajib punya test; `cargo test` harus lolos sebelum selesai.
- Test parser dan pesan error memakai snapshot test (crate `insta`).
- Pesan error untuk pengguna harus jelas, menunjuk baris, dan menyarankan
  perbaikan.
- Jalankan `cargo fmt` dan `cargo clippy` sebelum menganggap tugas selesai.
- Jangan menambah dependency besar tanpa bertanya dulu.
