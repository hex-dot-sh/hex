# Hex compiler

Hex adalah bahasa baru: sintaks ReScript, compile ke binary native, data
immutable dengan `let mut` (copy-on-write), reference counting tanpa GC,
error lewat `result` dan `try`, concurrency dengan `Task`/`Shared`/`Channel`
tanpa async/await. Compiler, runtime dan tooling ditulis di Rust.

## Sumber kebenaran
- Spec lengkap ada di `docs/spec/` (overview.md, reference.md, stdlib.md).
- Spec adalah sumber kebenaran. Jangan menambah fitur di luar spec.
- Kalau spec ambigu atau bertentangan: jangan menebak. Catat di
  `docs/decisions.md` (pertanyaan + opsi + usulan), lalu tanya.
- `docs/decisions.md` hanya berisi keputusan yang terbuka atau belum selesai
  dibuat. Setelah tugasnya selesai, entri dipindah apa adanya ke
  `docs/decisions/mN.md` (D1–D37 di m1, D38–D59 di m2, D60–D69 di m3,
  D70–D82 di m4, D83–D310 di m5, D311 dan seterusnya di m7).

## Keputusan penting (ringkasan; detailnya di spec)
- Tidak ada: null, exception (`try`/`catch` hanya untuk `result`), effects (`! io`), async/await,
  functor, polymorphic variant, list bawaan, operator `++`, tipe `never`,
  `unique`/`local`, pointer mentah, FFI ke C, `import` (modul dipakai
  dengan namanya: paket sendiri, `hex.toml`, lalu bawaan `hex/...`; D138).
- Ada: `let` (immutable), `let mut` dan field `mut` (copy-on-write),
  `return`, `try` (singkatan return + From) dengan `catch`, `??` untuk
  `option`, `let ... else`, trait kecil
  (Eq/Ord/Hash/Show otomatis), `@deriving(Json, From)`, `pub`, `opaque`.
- `panic` hanya menghentikan task-nya; di `main` keluar dengan status 101.
- Float: NaN == NaN dan diurutkan paling akhir; 0.0 == -0.0 (SameValueZero).
- Generik: monomorphization. Debug lewat Cranelift, release lewat LLVM.
- Stdlib: nama dan perilaku mengikuti JS (`Math.floor`, `Array.at`,
  `Map`, `Date`); yang di JS `undefined`/`null`/`-1` menjadi `option`, yang
  melempar menjadi `result` (D92).
- Database dipilih di kode, bukan di `hex.toml`: `Postgres.connect` dan
  `Sqlite.connect`, `Sql.t<'d>`, skema dan `Query.migrate` (D140).

## Milestone: M1–M7 selesai; rilis v0.1 berjalan
M1 (bahasa inti), M2 (server), M3 (cepat), M4 (ekosistem), M5 (web
lengkap) dan M6 (bertipe dari SQL sampai HTML) selesai di macOS dan
Linux (T56a, T79, T96, T116, T146, T186).
`examples/m1/`, `examples/todo-api/`, `examples/m4/` dan `examples/m5/`
jalan persis seperti ditulis dengan kedua backend: Cranelift untuk build
biasa, LLVM 19 untuk `--release`. Ringkasan M5 ada di `docs/plan-m5.md`
(T117–T199 dan T206–T208, perbaikan R6–R17; keputusan D83–D130), dan angka
akhirnya di `docs/bench/m5.md`.

M6 diterima (T186, 2026-12-04): `examples/m6/`, sebuah workspace
(`contract`, `api`, `web`) dengan tabel `Query`, htmx 4, `Toml`, `Path`,
`Regex`, `Process` dan gzip, jalan persis seperti ditulis dengan kedua
backend di macOS dan Linux arm64 (test e2e `m6_acceptance`). Daftar
tugasnya di `docs/plan-m6.md` (disetujui 2026-11-20; keputusan D131–D140
dan yang lebih lama yang disebut di sana). Cek akhir fase lolos
(2026-12-04: test penuh di macOS, Linux arm64 dan x86-64, Postgres, dan
`bench/check.sh` penuh tanpa regresi); angka akhirnya di
`docs/bench/m6.md`.

M7 (deriving buatan pengguna) diterima (T436, 2026-12-23): `examples/m7/`,
sebuah workspace (`contract`, `api`, `client`) dengan derive buatan
sendiri, `Validate`, `Env.load`, kontrak route dan `PageTest` di atas
SQLite, jalan persis seperti ditulis dengan kedua backend di macOS dan
Linux (test e2e `m7_acceptance`). Daftar tugasnya di `docs/plan-m7.md`;
keputusannya di `docs/decisions/m7.md`. Cek akhir fase tanpa regresi
dan angka akhirnya, dari CI, di `docs/bench/m7.md`. Yang tersisa dari M7:
penerbitan ekstensi editor (T439 dan pengajuan T441), yang pindah ke
REL21 di rencana rilis (D385).

Berikutnya: rilis publik v0.1 (`docs/plan-release.md`, disetujui
2026-12-23, tugas berawalan `REL`). Tidak ada M8: isi
stdlib cukup yang sekarang, dan `Ui` dan game engine menjadi paket
sendiri; `Formal` dan situs dipisah sesudah v0.1, dan WASM tidak ada di
rencana (D389). `docs/plan-m8.md` adalah draf paket `Ui`.
Sisa M6 (B12, B13, sisa B6, dua kegagalan yang belum ditelusuri) tetap di
"Perbaikan di luar fase" `docs/plan-m6.md`. Windows (T142–T144) ditunda
di semua milestone (D113).

Yang tetap berlaku (cara verifikasi diputuskan Damaera, 2026-11-19):
- Per tugas, hanya test yang tersentuh perubahan yang dijalankan, juga
  sebelum commit, ditambah `cargo fmt` dan `cargo clippy`. Test penuh
  dijalankan CI di GitHub (macOS arm64, Linux arm64 dan x86-64, juga
  `--release`), bukan di laptop: commit dianggap lolos cek penuh kalau
  CI-nya hijau, juga di akhir fase dan sebelum rilis (diubah Damaera,
  2026-12-27). CI jalan saat push ke `main`, di pull request, atau lewat
  `gh workflow run ci.yml --ref <branch>`. Perubahan yang hanya di
  `site/`: `hex test` di `site/web` dan
  `cargo test -p hex-cli --test docs_site`.
- Benchmark dijalankan CI (`.github/workflows/bench.yml`, D397). Hitungan
  `HEX_STATS` dicek di setiap push ke `main` dan pull request yang
  menyentuh `crates/`, `lib/` atau `bench/`. Suite penuh di akhir fase,
  sebelum rilis, atau kalau tugasnya bisa mengubah kecepatan: `gh workflow
  run bench.yml --ref <branch> -f base=<commit>`, yang membandingkan dua
  commit di mesin yang sama. Di laptop cukup A/B kecil saat mengerjakan.
- Program acak dijalankan CI (`.github/workflows/fuzz.yml`): seed tetap di
  `main` dan pull request, seed baru tiap malam. `scripts/fuzz/fuzz.py`
  juga jalan di laptop: seed yang gagal diulang dengan perintah yang
  dicetaknya.
- AddressSanitizer dijalankan CI (`.github/workflows/asan.yml`, D421):
  test runtime, test e2e dan program acak. `scripts/asan.sh <bagian>
  [nama test]` juga jalan di laptop.
- Kode antar-task di runtime dijalankan `loom` dalam setiap urutan thread di
  CI (`.github/workflows/loom.yml`, D425). `scripts/loom.py [nama]` juga
  jalan di laptop. Kode baru yang memakai atomik, kunci atau `park`
  mengambilnya dari `crate::sync` dan mendapat model di `src/models/`.
- Compiler memeriksa hasilnya sendiri di build debug, atau dengan
  `HEX_RECHECK=1`: tipe (`recheck.rs`, `spot.rs`, D424) dan hitungan
  referensi (`recount.rs`, D423). `HEX_KEEP_CHECKS=1` menahan pemeriksaan
  batas array yang dihapus build rilis.
- Linux di Docker (`scripts/linux.sh --quick`, D47) hanya untuk mengulang
  kegagalan CI atau mengerjakan kode khusus Linux.
- Tidak ada di CI, jadi tetap dicek lokal: `scripts/cross.sh`,
  macOS Intel, dan smoke test arsip rilis.

## Struktur
Cargo workspace di `crates/`:
- `hex-syntax`   lexer, parser, AST
- `hex-types`    type checker
- `hex-codegen`  Cranelift, dan LLVM 19 untuk `--release` (feature `llvm`)
- `hex-runtime`  reference counting, panic, scheduler, io, Task/Shared/
  Channel, server HTTP, runner `hex test`, SQLite untuk `hex/sqlite`
  (D147); Turso dan htmx adalah paket sendiri di luar repo ini (D371,
  D387). `unsafe` hanya boleh di modul yang disebut di `lib.rs`; fungsi
  yang dipanggil kode Hex ditulis aman dengan `#[abi]` (D422). Package
  kodenya `hex-runtime-core` (rlib, dipakai compiler); package
  `hex-runtime` di `crates/hex-runtime/archive` membungkusnya menjadi
  `libhex_runtime.a` dengan mimalloc untuk alokasi Rust (T459, D365)
- `hex-cli`      perintah `hex`
- `hex-lsp`      language server untuk `hex lsp` (D53)
- `hex-ffi`      jembatan Rust untuk pengguna: `#[export]`, `#[record]`,
  `#[variant]`, `#[opaque]` (D74); proc macro di `hex-ffi-macros`

Aturan tipe dan hitungan referensi inti Hex dibuktikan di Lean di `proof/`
(D426). Kalau aturan di `recheck.rs`, `escape.rs` atau `rc.rs` berubah,
periksa `proof/` juga (`proof/check.sh`, CI `proof.yml`).

Situs hex.sh ada di `site/` (`docs/plan-web.md`): `site/web` (paket `web`:
landing page, dokumentasi, `/install`, `/design`) dan `site/aurelle`
(design system Aurelle, dependency `path` dari `site/web`).

Stdlib ditulis dalam Hex di `lib/`: `lib/core` untuk modul inti yang
terlihat di setiap file, dan `lib/hex` untuk modul bawaan `hex/...`
(D136). File di `lib/core` tidak boleh menyebut modul `lib/hex`.
Nama modul adalah nama file dengan huruf pertama dibesarkan; folder
tidak ikut, dan nama modul unik per paket (D145). Urutan pencarian:
paket sendiri, `hex.toml`, modul bawaan, lalu modul inti (D144).

Program contoh untuk test ada di `examples/m1/` (target M1),
`examples/todo-api/` (target M2), `examples/m4/` (target M4),
`examples/m5/` (target M5), `examples/m6/` (target M6) dan `examples/m7/`
(target M7). Benchmark ada di `bench/` (T78).

## Aturan kerja
- Kerjakan satu tugas kecil per kali, sesuai rencana milestone yang
  sedang berjalan (`docs/plan-mN.md`).
- Setiap fitur wajib punya test; test yang tersentuh harus lolos sebelum
  selesai.
- Test parser dan pesan error memakai snapshot test (crate `insta`).
- Pesan error untuk pengguna harus jelas, menunjuk baris, dan menyarankan
  perbaikan.
- Jalankan `cargo fmt` dan `cargo clippy` sebelum menganggap tugas selesai.
- Jangan menambah dependency besar tanpa bertanya dulu.
