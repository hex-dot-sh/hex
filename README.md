# Hex

Bahasa pemrograman dengan sintaks ReScript, di-compile ke binary native,
tanpa garbage collector. Situs: hex.sh

Status: **M1 (bahasa inti) selesai di macOS dan Linux** (aarch64 dan
x86-64). Program CLI kecil bisa di-build dan jalan: semua program di
`examples/m1/` keluar persis seperti tabel di `docs/plan-m1.md`, tanpa
objek yang bocor. Linux diuji lewat Docker (`scripts/linux.sh`, T56a).
Sekarang M2 (server dan `examples/todo-api/`); lihat `docs/plan-m2.md`.

Yang ada di M1:
- **Bahasa:** sintaks reference §1–9, type checker dengan inferensi, record,
  variant, `switch` exhaustive, `option`/`result`, `?`, `return`, `let mut`
  dengan copy-on-write, closure, argumen berlabel dan opsional, partial
  application, modul dan `pub`, serta trait bawaan Eq, Ord, Show dan Num.
- **Codegen dan stdlib:** codegen Cranelift dengan reference counting
  sederhana. Stdlib: `Int`, `Float`, `String`, `Array`, `Option`, `Result`,
  `Error`, `Console` dan `Fs` dasar.
- **Tooling:** `hex build`, `hex dev`, `hex fmt`, dan `hex lsp` untuk editor
  (hover tipe, lompat ke definisi, referensi, simbol, diagnostik, format).

Yang belum ada di M1: `Task`/`Shared`/`Channel`, `Http`, LLVM untuk
`--release`, trait dan `impl` buatan pengguna.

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

Dengan `HEX_LEAK_CHECK=1`, program melaporkan objek yang tidak pernah
dilepas dan keluar dengan status 1.

## Dokumen
- `docs/spec/`        spec bahasa (sumber kebenaran)
- `docs/roadmap.md`   milestone M1–M5
- `docs/plan-m1.md`   daftar tugas M1 (dibuat oleh Claude Code)
- `docs/plan-m2.md`   daftar tugas M2
- `docs/decisions.md` keputusan dan pertanyaan yang muncul saat membangun
- `PROMPTS.md`        prompt awal untuk Claude Code
