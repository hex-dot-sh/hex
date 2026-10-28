# Prompt awal untuk Claude Code

Jalankan satu per satu. Commit setelah setiap langkah lolos `cargo test`.

## 1. Rencana (mode Plan)
Baca CLAUDE.md, docs/roadmap.md dan semua file di docs/spec. Buat rencana
implementasi M1 sebagai daftar tugas kecil (masing-masing bisa dites) di
docs/plan.md. Jangan menulis kode dulu. Kalau ada bagian spec yang ambigu,
catat di docs/decisions.md.

## 2. Workspace dan lexer
Pastikan `cargo build` dan `cargo test` jalan untuk workspace ini. Lalu
kerjakan lexer di crates/hex-syntax untuk semua token di reference section 1
dan 2: keyword, identifier (huruf kecil/besar, 'a), literal angka (termasuk
_ , 0x, 0b, sufiks seperti 42i8), string, template string, char, komentar
(termasuk /* */ bersarang dan ///). Lengkap dengan test.

## 3. Parser bertahap
Buat parser dan AST untuk: let (termasuk let mut dan let ... else), fungsi
(termasuk labeled dan optional argument), record (termasuk field mut dan
field opsional ?), variant, switch dengan semua pola di reference section 6,
pipe ->, ? dan return. Mulai dari contoh di reference section 4–7 dan
examples/m1. Pakai snapshot test (insta) untuk AST dan pesan error parser.

## 4. Type checker, bagian 1
Tipe dasar, fungsi, let, if, inferensi Hindley-Milner. Pesan error harus
jelas dan menunjuk baris. Snapshot test untuk pesan error.

## 5. Type checker, bagian 2
Record, variant, switch exhaustive (error yang menyebut kasus yang terlewat),
option/result, ?, return, let mut.

## 6. Hello, Hex
Codegen Cranelift dan runtime minimal sampai examples/m1/hello.hex
di-compile oleh `hex build` dan jalan.

## 7. Seterusnya
Lanjutkan docs/plan.md sampai semua examples/m1 jalan.
