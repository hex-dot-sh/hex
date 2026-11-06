# Hex

Bahasa pemrograman dengan sintaks ReScript, di-compile ke binary native,
tanpa garbage collector. Situs: hex.sh

Status: **M2 (server) selesai di macOS dan Linux** (aarch64 dan x86-64).
`examples/todo-api/` jalan persis seperti ditulis: server JSON dengan
router, store bersama antar request, log, shutdown rapi lewat SIGTERM,
dan `hex test` yang lolos. Semuanya tanpa objek yang bocor, juga setelah
panic dan pembatalan. Linux diuji lewat Docker (`scripts/linux.sh`).
Sekarang M3 (cepat); lihat `docs/plan-m3.md`.

Yang ada sekarang:
- **Bahasa (M1):** sintaks reference §1–9, type checker dengan inferensi,
  record, variant, `switch` exhaustive, `option`/`result`, `?`, `return`,
  `let mut` dengan copy-on-write, closure, argumen berlabel dan opsional,
  partial application, modul dan `pub`, serta trait bawaan Eq, Ord, Hash,
  Show dan Num. `@deriving(json, from, flags)`.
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
- **Tooling:** `hex build`, `hex dev`, `hex test`, `hex fmt`, dan
  `hex lsp` untuk editor.

Yang belum ada: optimasi (Perceus, arena, LLVM untuk `--release`; M3),
trait dan `impl` buatan pengguna (M4), klien HTTP, TLS dan HTTP/2 (M5).
Benchmark pertama lawan Go `net/http` ada di `docs/bench/m2.md`.

## Mulai
```bash
cargo build
cargo test
```

`cargo build` membuat `target/debug/hex` dan, di sebelahnya, runtime
`libhex_runtime.a` yang dicari `hex build`. Untuk mem-build dan link
program, `hex build` memanggil `cc`, jadi perlu C compiler.

```bash
./target/debug/hex build examples/m1/hello.hex   # menulis ./hello
./hello
./target/debug/hex dev examples/m1/fib.hex        # build ulang setiap kali disimpan
./target/debug/hex fmt examples/                  # format di tempat
./target/debug/hex lsp                            # language server, untuk editor
./target/debug/hex help                           # semua perintah
```

Paket (direktori dengan `hex.toml`, program di `src/main.hex`):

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
- `docs/bench/m2.md`  benchmark pertama, Hex lawan Go
- `docs/decisions.md` keputusan dan pertanyaan yang muncul saat membangun
- `PROMPTS.md`        prompt awal untuk Claude Code
