# Rencana coverage stdlib Hex dan Rust

**Status: draf, belum disetujui (2026-11-24), fase depan.** Bukan milestone:
M7 tetap deriving (D112) di `docs/roadmap.md`. Belum ada keputusan (D)
baru; keputusan yang dibutuhkan ada di "Keputusan yang perlu disetujui".

## Keadaan sekarang (2026-11-24)

Diukur dari working tree dengan T164 dan T235 (D167, D168) sudah masuk.

- **Stdlib Hex:** `hex test -std -cover` **57,1%** statement, 969 tes,
  48 file. Dijalankan dari paket kosong dengan `hex.toml` (`-std` tetap
  butuh satu paket di folder kerja).
- **Rust:** `cargo llvm-cov --workspace` **84,2%** baris (60.553 baris,
  9.593 tidak tercakup). Per crate: `hex-codegen` 95,4%, `hex-syntax`
  97,6%, `hex-lsp` 92,8%, `hex-types` 91,4%, `hex-ffi` 86,3%, `hex-cli`
  82,3%, `hex-ffi-macros` 79,2%, `hex-runtime` 65,6%.

### Modul stdlib Hex yang paling rendah

| Modul | Cover | Catatan |
|---|---|---|
| `hex/Bench`, `hex/Dgram`, `hex/Dns`, `hex/Flag`, `hex/Postgres` | 0% | tanpa tes sama sekali |
| `hex/Tls` | 2,3% | butuh sertifikat dan lawan bicara TLS |
| `hex/Net` | 3,6% | butuh socket nyata |
| `hex/Test` | 9,4% | dipakai runner, bukan lewat API-nya |
| `core/Json` | 22,4% | |
| `hex/Sql` | 35,4% | |
| `hex/Sqlite` | 53,1% | |
| `hex/Http` | 55,8% | |
| `hex/Url` | 57,8% | banyak `with*` dan `hexOf` belum jalan |

### File Rust yang paling banyak baris tidak tercakup

| File | Tidak tercakup | Cover |
|---|---|---|
| `hex-runtime/src/test.rs` | 916 | 7,3% |
| `hex-runtime/src/http/client.rs` | 696 | 14,1% |
| `hex-runtime/src/net.rs` | 603 | 16,9% |
| `hex-runtime/src/tls.rs` | 477 | 36,2% |
| `hex-types/src/check.rs` | 315 | 93,3% |
| `hex-types/src/manifest.rs` | 298 | 80,0% |
| `hex-runtime/src/sqlite.rs` | 287 | 49,0% |
| `hex-cli/src/native.rs` | 284 | 78,5% |
| `hex-runtime/src/http/hex.rs` | 266 | 13,6% |
| `hex-types/src/registry.rs` | 259 | 84,1% |
| `hex-runtime/src/prof.rs` | 255 | 39,6% |
| `hex-runtime/src/scope.rs` | 216 | 44,0% |

## Kenapa angka Rust di `hex-runtime` mungkin terlalu rendah

Saya cek dengan `libhex_runtime.a` yang sudah ter-instrumentasi, dan
angkanya tidak berubah (65,6% → 65,6%). Jadi kemungkinan besarnya:
kode runtime yang dijalankan **di dalam program Hex** (lewat `hex build`
atau `hex test`, yaitu subproses) tidak ikut terhitung oleh
`cargo llvm-cov`. `test.rs`, `http/client.rs` dan `net.rs` kemungkinan
besar termasuk. Ini belum dibuktikan; F0 memastikannya dulu.

## Cara kerja

- Setiap tugas menjalankan tes yang tersentuh saja. Penuh sekali per
  fase, sebelum commit (sama dengan CLAUDE.md).
- Tes baru untuk stdlib ditulis sebagai contoh di doc comment (```hex)
  atau sebagai `.test.hex`, sesuai D168; test Rust sebagai `#[test]` atau
  di `crates/*/tests/`.
- Target tidak boleh diturunkan untuk meloloskan tes. Kalau kode tidak
  bisa diuji, kode itu ditandai di tabel "Dikecualikan" dengan alasan.
- Tes yang butuh jaringan, TLS atau Postgres memakai server lokal yang
  dibuat di tes itu sendiri, bukan layanan luar (lihat keputusan 3).

## Target

Diusulkan (bisa diubah saat disetujui):

- **Stdlib Hex:** 85% statement di total; tidak ada modul di bawah 70%,
  kecuali yang ada di "Dikecualikan".
- **Rust:** 90% baris di total; `hex-runtime` 80%; `hex-cli`,
  `hex-types` dan `hex-syntax` masing-masing di atas 90%.
- **Ratchet:** angka di CI tidak boleh turun dari baseline fase terakhir.

## Tugas

### F0. Ukur dengan benar

- [x] **T236: skrip coverage tunggal.** `scripts/coverage.sh` menjalankan
  `cargo llvm-cov --workspace --summary-only` dan `hex test -std -cover`
  (dari paket di `target/` atau folder sementara) dan mencetak ringkasan
  per crate dan per modul. Test: skrip gagal kalau salah satu gagal.
- [ ] **T237: runtime yang dijalankan program ikut terhitung.** Buktikan
  dulu penyebabnya (lihat "Kenapa angka Rust..."), lalu perbaiki
  pengukuran, misalnya dengan `LLVM_PROFILE_FILE` untuk subproses atau
  dengan membangun `libhex_runtime.a` ter-instrumentasi. Hasilnya dicatat
  di `docs/bench/` atau di plan ini.
- [ ] **T238: baseline dikunci.** Angka hasil T236–T237 ditulis sebagai
  baseline per modul dan per crate, dan menjadi batas ratchet.

### F1. Stdlib Hex

Satu tugas per kelompok modul. Tiap tugas menutup modul yang belum
tercakup dan menambah contoh di doc comment-nya.

- [x] **T239: modul tanpa tes.** `Bench`, `Flag`, `Dgram`, `Dns`:
  contoh dan `.test.hex` sampai di atas 70%. `Dgram` dan `Dns` memakai
  socket UDP lokal.
- [x] **T240: `Json` dan `Url`.** Semua `with*`, `hexOf`, `Show` dan jalur
  error `parse` di `Url`; `Json` sampai 70% (parser dan encoder).
- [x] **T241: `Sql`, `Sqlite` dan `Postgres`.** `Sqlite` memakai file
  sementara. `Postgres` memakai server lokal bila ada; kalau tidak, tes
  dilewati dengan pesan jelas dan modul dicatat di "Dikecualikan" sampai
  keputusan 3 diambil.
- [ ] **T242: `Http`, `Net` dan `Tls`.** Server dan klien lokal dalam
  tes. Sertifikat tes dibuat dari `Crypto` atau dari file di repo.
- [ ] **T243: `Test` dan `Fs`/`File`.** Jalur yang belum jalan lewat API
  publik, bukan lewat runner.

### F2. Rust

- [ ] **T244: `hex-runtime` jalur I/O.** `net.rs`, `http/client.rs`,
  `http/hex.rs`, `tls.rs`: uji dengan lawan bicara lokal. Target 80%.
- [ ] **T245: `hex-runtime` sisanya.** `sqlite.rs`, `prof.rs`, `scope.rs`,
  `unwind.rs`, `codec.rs`, `process.rs`.
- [ ] **T246: `hex-types`.** `check.rs`, `manifest.rs`, `registry.rs`:
  jalur error yang belum jalan, dengan snapshot pesan error (CLAUDE.md).
- [ ] **T247: `hex-cli`.** `native.rs`, `dev.rs`, `link.rs`, `add.rs`.

### F3. Kunci dan tutup

- [ ] **T248: ratchet di CI.** Angka di bawah baseline gagal. Ambang
  naik sesuai hasil tiap fase.
- [ ] **T249: laporan akhir.** Angka akhir per modul dan per crate di
  `docs/bench/m7.md` (atau dokumen laporan sejenis) dan tabel
  "Dikecualikan".

## Kapan fase ini selesai

- Target stdlib dan Rust di atas tercapai, atau sisanya tercantum di
  "Dikecualikan" dengan alasan.
- `scripts/coverage.sh` lolos di macOS dan Linux arm64.
- Ratchet aktif di CI.

## Keputusan yang perlu disetujui

1. **Kapan dikerjakan.** Sudah diputuskan (2026-11-24): fase depan, M7
   tetap deriving. Yang belum: letaknya, sebelum atau sesudah M7.
2. **Target angka.** Stdlib 85%, Rust 90%, `hex-runtime` 80%. Angka ini
   usulan, bukan hasil pengukuran.
3. **Tes yang butuh layanan luar.** `hex/Postgres` dan `hex/Tls`:
   (a) server lokal di tes, atau (b) tes Postgres hanya jalan di CI
   yang punya Postgres, dengan modul ini dikecualikan di mesin lain.
   Usulan: (a) untuk TLS, (b) untuk Postgres.
4. **Pengukuran runtime (T237).** Kalau penyebabnya terbukti, angka
   `hex-runtime` naik tanpa satu tes pun. Ini perlu dicatat sebagai
   keputusan karena mengubah cara angka dibaca.

## Dikecualikan

| Modul | Alasan |
| --- | --- |
| `hex/Postgres` | Tidak ada server lokal (port 5432 dan 55432 kosong, `HEX_TEST_POSTGRES` tidak di-set) pada 2026-12-12. Keputusan 3 mengusulkan tes Postgres hanya di mesin yang punya server. `Sql` 88,3% dan `Sqlite` 92,3% lewat `sqlite::memory:`. |

## Belum di fase ini

- Coverage cabang (`branches`) di Rust. `cargo llvm-cov` mengukur
  region, bukan cabang, jadi belum dipakai sebagai target.
- Mutation testing.
