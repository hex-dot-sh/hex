# Rencana rilis publik: `hex` v0.1 untuk diunduh

**Status: disetujui (Damaera, 2026-12-23: "lanjut rilis"); F1 berjalan.
Pertanyaan di tabel "Keputusan" tetap dijawab per tugas.** Diminta
Damaera 2026-12-02, sesudah
D314 menunjukkan bahwa ekstensi editor baru berguna penuh kalau `hex`
bisa di-install. Cakupannya dijawab hari itu (D315): hanya v0.1, sesudah
M7, tanpa binary pratinjau; repo dibuka di GitHub dan binary dibangun CI
di sana; skrip install, Homebrew tap dan `hex upgrade`; registry statis
di hex.sh yang hanya diisi dari repo ini. Yang belum dijawab ada di
tabel "Keputusan" dan dikerjakan lebih dulu (REL0).

Rencana ini terpisah dari milestone, seperti `docs/plan-docs.md` dan
`docs/plan-web.md`; tugasnya berawalan `REL`. Persiapannya (F1 sampai
F6) tidak menunggu M7; rilisnya sendiri (F7) sesudah penerimaan M7
(T436 di `docs/plan-m7.md`), karena v0.1 jatuh sesudah M7 (D311).

Membuat repo di GitHub, mendorong isinya, membukanya, menerbitkan rilis,
mengurus akun dan DNS, dan mengumumkan dilakukan Damaera. Tugas di sini
menyiapkan berkas, skrip dan workflow, dan mencobanya tanpa menerbitkan
apa pun.

## Sumber

- D315 (cakupan), D311 (v0.1 sesudah M7), D314 (ekstensi editor terbit
  lebih dulu), D251 dan DOC15 (situs di-host saat rilis, di `hex.sh`);
- D72 (registry statis: index dan arsip, dibaca dengan `curl` dan
  `tar`), D88 (program ditaut dengan `cc`), D89 (binary jadi untuk paket
  native), D127 dan T141 (`--target`, `zig cc`, `runtimes/`), D113
  (Windows ditunda), D47 (Linux lewat Docker);
- `scripts/install.sh`, `scripts/runtimes.sh`, `scripts/cross.sh`,
  `crates/hex-cli/src/link.rs`, `crates/hex-cli/src/add.rs`,
  `site/web/content/install.md`.

## Titik awal (2026-12-02)

- **Install:** hanya dari checkout. `scripts/install.sh` menjalankan
  `cargo build --release -p hex-cli -p hex-runtime`, lalu menyalin `hex`
  dan `libhex_runtime.a` ke `~/.hex/bin` dan menulis file `VERSION`
  (commit dan tanggal). Pemakai butuh Rust dan LLVM 19. Halaman
  `/install` berkata "Hex is not released yet".
- **Binary:** `hex` 118,7 MB (96,9 MB di-strip), `libhex_runtime.a`
  75,0 MB (32 MB di-strip); stdlib ada di dalam `hex`. Satu target
  sekitar 41 MB gzip (`docs/plan-m8.md`).
- **Tidak bisa dipindah:** `hex` hasil build di mesin ini menaut dinamis
  ke `/opt/homebrew/opt/zstd/lib/libzstd.1.dylib`, jadi tidak jalan di
  Mac tanpa Homebrew. Sisanya pustaka sistem (`libffi`, `libz`,
  `libxml2`, `libc++`, `libiconv`, Security, CoreFoundation). Build
  Linux belum pernah diperiksa untuk hal yang sama.
- **Yang dibutuhkan pemakai saat memakai `hex`:** `cc` untuk menaut
  program (D88); `zig` untuk `--target`; runtime target lain di
  `runtimes/<target>/libhex_runtime.a` di samping `hex`, atau di
  `HEX_RUNTIME_DIR`.
- **Versi:** `Cargo.toml` menulis `0.0.1`; `hex --version` hanya
  menulis `hex 0.0.1`.
- **Repo:** tanpa remote git, tanpa CI, tanpa file lisensi (`Cargo.toml`
  menulis `MIT OR Apache-2.0`). Rencana dan keputusan di `docs/` ditulis
  dalam bahasa Indonesia; situs dan pesan `hex` dalam bahasa Inggris.
- **Registry:** `hex add` menolak paket tanpa `[registry]` di
  `hex.toml` (`path` atau `url`); tidak ada registry bawaan. D72
  menyebut registry bawaan di hex.sh "dipasang nanti". Paket di repo ini
  yang bisa diterbitkan: `site/aurelle`.
- **Situs:** `scripts/docs.sh` menulis 104 halaman ke `site/web/dist/`;
  belum di-host (DOC15).
- **Platform:** macOS dan Linux, arm64 dan x86-64.

## Kapan selesai

- Di mesin bersih (hanya `cc`), macOS dan Linux, arm64 dan x86-64:
  `curl -fsSL https://hex.sh/install.sh | sh` memasang `hex` v0.1.0 ke
  `~/.hex`, dan `hex build`, `hex build --release`, `hex test` dan
  `hex lsp` jalan tanpa Rust, LLVM atau Homebrew;
- `brew install` dari tap memasang versi yang sama di macOS dan Linux;
- `hex upgrade` mengganti `hex` terpasang dengan versi terbaru, dan
  menolak dengan pesan yang jelas kalau `hex` dipasang Homebrew atau
  di-build dari sumber;
- `hex --version` menyebut versi, commit, tanggal dan target;
- setiap arsip rilis dibangun CI dari tag, punya SHA-256, dan diperiksa
  skrip install dan `hex upgrade` sebelum dipasang;
- `hex add aurelle` di paket tanpa `[registry]` mengambil dari registry
  di hex.sh;
- repo terbuka di GitHub dengan file lisensi, README untuk orang luar
  dan CI yang menjalankan test;
- `hex.sh` menyajikan situs, `install.sh` dan registry; halaman
  `/install` menjelaskan cara memasang, memperbarui dan menghapus;
- ekstensi editor (F7b M7) menemukan `hex` yang dipasang kedua saluran.

Yang tidak termasuk ada di "Belum di rencana ini".

## Cara kerja

Seperti rencana lain: satu tugas kecil per kali, hanya test yang
tersentuh yang dijalankan; `cargo test` penuh di akhir fase. Tugas yang
menyentuh cara `hex` ditaut (REL2, REL3) memeriksa `bench/check.sh
--stats-only` dan Linux arm64 `--quick`; cek Linux penuh di akhir F1.
Perintah baru (`hex upgrade`) dan registry bawaan masuk spec dulu
(overview, bagian tooling), baru kodenya.

Yang keluar dari mesin ini tidak dikerjakan tugas mana pun tanpa
Damaera: push, membuat repo atau rilis, mengunggah situs, membuat tap.
Setiap tugas yang ujungnya di luar berhenti di "siap", dengan satu
perintah atau satu tombol yang Damaera jalankan.

## Keputusan

Sudah diputuskan:

| Keputusan | Isi |
| --- | --- |
| D315 (a) | Hanya v0.1, sesudah M7; tanpa pratinjau. Latihan memakai rilis draf |
| D384 | `hex` di Linux dibangun dengan glibc 2.31 (Debian 11), satu arsip per arsitektur; Alpine belum didukung |
| D377 | Pratinjau pertama bernama `0.1.0-pre.1` (mengubah "tanpa pratinjau" di D315 (a), menurut D361 (f)); hak cipta "The Hex Authors" |
| D315 (b) | Repo terbuka di GitHub, `MIT OR Apache-2.0`; binary dari CI, di GitHub Releases |
| D315 (c) | Skrip install, Homebrew tap, `hex upgrade`; tanpa `.deb` dan `.rpm` |
| D315 (d) | Registry statis di hex.sh, hanya diisi dari repo ini |
| D311 | M7 sebelum v0.1 |
| D314 | Ekstensi editor terbit begitu siap, tidak menunggu rilis ini |
| D385 | M7 diterima sebelum ekstensi terbit; nama publisher VS Code (T439) dan pengajuan Zed, Neovim dan Helix (sisa T441) pindah ke sini, REL21 |
| D251 | Situs di `hex.sh`, di-host saat rilis; deploy satu skrip dari mesin ini |
| D113 | Windows ditunda |
| D88, D127 | Program ditaut `cc`; target lain lewat `zig cc` dan `runtimes/` |
| D353 | Nama tetap Hex; domain `hex.sh` dimiliki. Pemasangan: `curl -fsSL https://hex.sh/install.sh \| sh` |
| D404 | Arsip rilis disertai SHA-256 dan attestation GitHub, tanpa kunci sendiri |

Belum diputuskan; ditulis ke `docs/decisions.md` (pertanyaan, opsi,
usulan) di tugas yang disebut, dan ditanyakan sebelum tugas itu jalan:

| Pertanyaan | Usulan awal | Tugas |
| --- | --- | --- |
| Pemilik repo di GitHub (akun pribadi atau organisasi), nama repo, dan kapan dibuka: begitu F2 siap, atau baru saat v0.1 | Organisasi; dibuka begitu F2 siap, supaya CI dan ekstensi (field `repository`) punya alamat, tanpa binary sampai v0.1 | REL0 |
| Apakah `docs/` (rencana dan `decisions`, bahasa Indonesia) ikut terbuka apa adanya | Ikut, apa adanya; README berkata bahasanya | REL0 |
| Vendor host situs, dan `hex.sh` atau subdomain (DOC15); deploy tetap dari mesin ini (D251) atau dari CI | GitHub Pages dengan domain sendiri, sesudah `dist/` dicoba di sana; deploy dari CI saat tag | REL0, REL17 |
| Runtime target Linux dan macOS (Windows sudah ikut di setiap arsip, D407): keempatnya di setiap arsip, atau arsip sendiri yang diunduh saat `--target` pertama kali | Arsip sendiri, diunduh dengan bertanya dulu; arsip utama tetap sekitar 41 MB | REL4 |
| Tanda tangan dan notarisasi macOS (butuh akun Apple Developer berbayar) | Tidak di v0.1 kalau REL10 menunjukkan `curl` dan Homebrew tidak terkena Gatekeeper | REL10 |
| Skrip install mengubah file shell untuk `PATH`, atau hanya mencetak barisnya | Hanya mencetak | REL11 |
| Dari mana `hex upgrade` tahu versi terbaru: API GitHub atau satu file statis di hex.sh | File statis `releases/latest.json` di hex.sh | REL12 |
| Paket mana yang masuk registry, dan siapa pemilik sebuah nama sebelum ada registry publik | `aurelle` saja; nama lain belum bisa dipesan | REL15 |
| Arti "0.1" bagi pemakai: apa yang boleh berubah di 0.1.x dan 0.2 | Ditulis di catatan rilis: belum stabil; 0.1.x hanya perbaikan | REL19 |
| Alat cek lisensi dependency (`cargo deny` atau `cargo about`) sebagai alat CI | Satu alat, hanya di CI, bukan dependency crate | REL6 |

## Bentuk rilis

```
tag v0.1.0 di GitHub
  └─ workflow rilis (REL9)
       ├─ hex-0.1.0-aarch64-macos.tar.gz     bin/hex, bin/libhex_runtime.a,
       ├─ hex-0.1.0-x86_64-macos.tar.gz      LICENSE-*, THIRD-PARTY, VERSION
       ├─ hex-0.1.0-aarch64-linux.tar.gz
       ├─ hex-0.1.0-x86_64-linux.tar.gz
       ├─ hex-runtime-0.1.0-<target>.tar.gz  untuk --target (REL4, REL14)
       └─ SHA256SUMS
            │
            ├─ hex.sh/install.sh (REL11)  ──▶ ~/.hex/bin/hex
            ├─ hex upgrade (REL12)        ──▶ mengganti ~/.hex/bin
            └─ Homebrew tap (REL13)       ──▶ prefix Homebrew

hex.sh (REL17): situs (dist/), install.sh, releases/latest.json,
                registry/ (REL15, REL16)
```

Susunan di dalam `~/.hex/bin` tetap seperti yang ditulis
`scripts/install.sh` sekarang, karena `hex` mencari runtime di samping
dirinya; tidak ada jalur pencarian baru.

## Tugas

### F0. Keputusan

- [ ] **REL0: Pertanyaan yang menahan semuanya dijawab.** Nama dan
  domain, pemilik dan waktu repo dibuka, `docs/` ikut atau tidak, dan
  vendor host; masing-masing sebagai entri di `docs/decisions.md`.
  Overview dibetulkan menurut jawabannya (pertanyaan nama dihapus atau
  nama diganti). Tanpa test; selesai kalau tabel di atas tidak lagi
  punya baris bertanda REL0.

### F1. Binary yang bisa dipindah (tidak menunggu REL0)

- [x] **REL1: `hex --version` yang lengkap.** `hex 0.1.0 (abc1234
  2026-12-02, aarch64-macos)`: commit dan tanggal dari build
  (`build.rs`, dengan nilai pengganti kalau di-build di luar git, mis.
  dari arsip sumber), target dari `hex-codegen`. File `VERSION` buatan
  skrip install tidak lagi satu-satunya sumber. Test: snapshot bentuk
  barisnya; build tanpa `.git` tetap jalan dan menulis `unknown`.
  - **Catatan hasil (2026-12-23):** `hex 0.0.1 (b2d1bbb 2026-12-23,
    aarch64-macos)`; nomor versinya sendiri naik di REL19. Tanggalnya
    tanggal commit (UTC), bukan tanggal build, supaya dua build dari
    commit yang sama menulis baris yang sama. Tanpa repo git, `build.rs`
    membaca `HEX_COMMIT` dan `HEX_COMMIT_DATE` (untuk container dan CI),
    lalu `unknown`; arsip yang dibuka di dalam repo lain juga `unknown`.
    Perubahan yang belum di-commit tidak terlihat di baris itu;
    `scripts/install.sh` tetap menolaknya. `hex-cli` dikompilasi ulang
    sesudah tiap commit.
- [ ] **REL2: `hex` macOS tanpa pustaka Homebrew.** zstd (dan apa pun
  lain yang ditemukan) ditaut statis ke `hex`; LLVM tetap statis. Test:
  `scripts/release-check.sh` membaca `otool -L` dan menolak jalur di
  luar `/usr/lib` dan `/System`; dijalankan untuk arm64 dan x86-64.
  `bench/check.sh --stats-only` tidak berubah.
  - **Catatan hasil (2026-12-24), arm64 selesai:** hanya zstd yang di
    luar sistem, dari LLVM Homebrew; `llvm-sys` selalu menautnya dinamis.
    `build.rs` di `hex-cli` memasukkan `libzstd.a` dari paket Homebrew
    yang sama (`HEX_ZSTD_STATIC` menunjuk yang lain) dan membuang pustaka
    dinamis yang tidak terpakai, jadi `libxml2` dan `libiconv` juga
    hilang dari daftar. Test di `tests/cli.rs`: `hex` lolos
    `scripts/release-check.sh`, dan program dengan pustaka lain ditolak.
  - **Belum, sebab itu belum dicentang:** x86-64. Mesin ini tidak punya
    LLVM 19 untuk x86-64; skrip yang sama dijalankan di runner macOS
    x86-64 (REL9).
  - **Untuk REL5:** LLVM dan zstd Homebrew dibangun untuk macOS mesin ini
    (26 dan 15), sedangkan `hex` menyebut macOS 11 sebagai yang tertua.
    Tidak ditemukan simbol yang hanya ada di macOS baru, tetapi `hex`
    belum dijalankan di macOS lama. Versi tertua yang didukung ditulis
    sesudah dicoba di sana.
- [x] **REL3: `hex` Linux yang bisa dipindah.** Percobaan dulu: glibc
  dengan dasar lama (build di image distro lama) lawan musl statis,
  dengan LLVM 19; hasilnya menjadi keputusan. Test:
  `scripts/release-check.sh` membaca `ldd` dan versi simbol glibc
  tertinggi; binary yang sama menjalankan `examples/m1` di image
  Debian dan Ubuntu LTS tertua yang masih didukung, satu image berbasis
  musl, arm64 dan x86-64 (Docker, D47).
  - **Diputuskan (D384, 2026-12-24):** glibc 2.31, dibangun di Debian 11;
    musl tidak dipakai, jadi image berbasis musl tidak ikut dicek.
    Perbandingannya di D384.
  - **Dibuat:** `scripts/release-linux.sh <target>` membangun `hex` dan
    runtime-nya di Docker (`scripts/release-linux.Dockerfile`, dengan
    `libstdc++`, zstd, zlib dan `libffi` statis) ke
    `target/dist/linux/<target>/`, untuk `scripts/release.sh --from`.
    `scripts/release-check.sh` juga membaca binary Linux, dari Mac pun:
    hanya glibc sampai 2.31 dan `libgcc_s`. Ia memakai `objdump -p`, bukan
    `ldd`, supaya tidak menjalankan binary-nya dan bisa untuk kedua
    arsitektur. Image dan paket Debian 11 dikunci ke arsipnya per
    2026-08-24, karena paketnya mulai hilang dari server utama.
  - **Diuji (2026-12-24):** kelima `examples/m1`, debug dan `--release`,
    lolos di Ubuntu 22.04 dan Debian 12 bersih (hanya `gcc` dan
    `libc6-dev`), arm64 (`a72c0a6`) dan x86-64 (dari `main`, dengan
    D376; teremulasi, dibangun sebelum skripnya ada). Keduanya butuh
    glibc 2.30.
  - **Selesai (2026-12-25):** arsip percobaan kedua arsitektur, dibangun
    skripnya dari commit `0.1.0-pre.1`, lolos 17 langkah uji asap di
    kedua distro (x86-64 teremulasi). `cargo test` penuh: empat test e2e
    gagal, bukan karena kodenya: dua bagian suite yang jalan bersamaan
    memakai pilihan paket yang berbeda, sehingga cargo mengganti
    `libhex_runtime.a` di tengah test, dan mesinnya sedang penuh. Diulang
    sendiri, test-test itu lolos, juga dengan `HEX_E2E_RELEASE=1`.
    Linux arm64 `--quick` lolos.
- [ ] **REL4: Susunan arsip dan `scripts/release.sh`.** Satu perintah
  membuat `hex-<versi>-<target>.tar.gz` (`bin/hex` dan
  `bin/libhex_runtime.a` di-strip, file lisensi, `VERSION`) dan
  `SHA256SUMS`; arsip runtime per target menurut keputusannya; menolak
  checkout kotor. Ukuran tiap arsip dicatat di sini, gzip lawan zstd.
  Test: arsip dibuka di folder kosong, isinya persis daftar yang
  diharapkan, dan `hex --version` dari sana cocok dengan tag.
  - **Ditambah (D386, 2026-12-25):** `bin/hex-ffi/` dan
    `bin/hex-ffi-macros/`, supaya paket dengan kode Rust, seperti `turso`,
    bisa di-build oleh `hex` dari arsip. `0.1.0-pre.1` belum membawanya.
  - **Catatan hasil (2026-12-24, sebagian):** `scripts/release.sh`
    membuat arsip macOS arm64, dan mengemas `hex` dari tempat lain dengan
    `--from`. Menolak checkout kotor, versi yang tidak cocok, dan binary
    yang memuat `$HOME`. gzip: 52,4 MB; zstd belum dibandingkan.
  - **`0.1.0-pre.2` terbit (2026-12-25):** dari commit 3993c03 di repo
    publik, untuk macOS arm64 (43,1 MB), Linux arm64 (49,1 MB) dan Linux
    x86-64 (52,0 MB). Uji asap 17 langkah lolos di macOS, dan di Debian 12
    dan Ubuntu 22.04 untuk kedua arsitektur Linux (x86-64 teremulasi).
    `install.sh` dari `hex.sh` memasangnya di macOS, Debian 12 arm64 dan
    Ubuntu 22.04 x86-64; Alpine ditolak dengan pesan. Paket `htmx` dan
    `turso` bisa dipakai dengan `hex` dari arsip di macOS.
  - **`0.1.0-pre.3` dibangun (2026-12-26):** dari commit d434d449, untuk
    target yang sama. Membawa perbaikan `i128` di Linux x86-64 dan
    `SIGKILL` pada `Process` di macOS. CI hijau di commit itu; uji asap 17
    langkah lolos di macOS, Debian 12 dan Ubuntu 22.04 (x86-64
    teremulasi).
- [ ] **REL5: Uji asap arsip di mesin bersih.** Skrip
  `scripts/release-smoke.sh <arsip>`: di container yang hanya punya
  `cc` (dan di runner macOS), buka arsip, lalu untuk satu paket kecil
  yang ditulis skrip itu (belum ada `hex new`): `hex build`,
  `hex build --release`, `hex test`; satu program `examples/m1`, satu
  server dari `examples/todo-api` yang menjawab satu permintaan, dan
  `hex lsp` yang menjawab `initialize`. Pesan kalau `cc` tidak ada
  menyebut cara memasangnya per OS, dan kalau `zig` tidak ada untuk
  `--target`; keduanya snapshot. Cek Linux penuh di akhir fase.
  - **Catatan hasil (2026-12-24, sebagian):** `scripts/release-smoke.sh`
    lolos untuk arsip macOS arm64. Belum: Linux, dan snapshot pesan
    `cc` dan `zig`.

### F1b. Build yang hemat disk (D464; sebelum REL19)

- [ ] **REL22: Cache compile global.** Fungsi yang dikompilasi Cranelift
  disimpan di `~/.hex/cache/.build` (di bawah `HEX_CACHE` kalau diset), satu
  entri per kunci, ditulis lewat file sementara dan rename; `target/cache/`
  tinggal untuk stempel build dan program `--release`. Batas ukuran
  (usulan 1 GB), yang paling lama tidak dipakai dibuang, dan
  `hex cache clean` ikut menghapusnya; spec (overview, bantuan `hex build`
  dan `hex cache`) diperbarui dulu. Test: dua salinan satu proyek di
  folder berbeda, yang kedua tidak mengompilasi ulang fungsi apa pun
  (`HEX_BUILD_STATS`); dua build bersamaan ke cache yang sama tanpa entri
  hilang atau rusak; batas ukuran membuang yang paling lama; cache format
  lama dianggap kosong. A/B waktu build di laptop, dan benchmark di CI
  (`bench.yml`) karena menyentuh build.
- [ ] **REL23: Runtime bersama untuk build debug.** Build tanpa
  `--release` untuk mesin ini me-link `libhex_runtime-<versi>.dylib`
  (`.so` di Linux) lewat rpath absolut; `--release` dan `--target` tetap
  statis. Library-nya dibuat `crates/hex-runtime/archive`, ikut di arsip
  rilis (REL4) dan dicek uji asap (REL5). Pesan yang jelas kalau library
  tidak ditemukan saat binary dijalankan. Yang dicek: `hex run`,
  `hex test`, `hex dev`, test e2e yang menyalin binary, paket native
  (D74, D89), AddressSanitizer (D421), dan `HEX_LEAK_CHECK`. Ukuran binary
  debug sebelum dan sesudah dicatat di sini, misalnya `examples/m7`
  (`api` 78 MB, `client` 14 MB pada 2026-12-30). Sesudah REL22, karena
  keduanya menyentuh `build.rs` dan `link.rs`.

### F2. Repo siap dibuka (sesudah REL0)

- [ ] **REL6: Lisensi.** `LICENSE-MIT` dan `LICENSE-APACHE` dengan
  pemegang hak cipta "The Hex Authors" (D377); daftar lisensi pihak ketiga
  untuk yang ikut di `hex` (LLVM, Cranelift) dan di program pemakai
  lewat runtime (SQLite, Turso, `ring`, tzdata, dan lainnya), ditulis
  alat ke `THIRD-PARTY-LICENSES` dan ikut di arsip. Test: cek lisensi
  di CI gagal kalau ada lisensi di luar daftar yang diizinkan; lisensi
  yang tidak cocok dengan `MIT OR Apache-2.0` dilaporkan, bukan
  didiamkan.
  - **Catatan hasil (2026-12-24, sebagian):** `LICENSE-MIT`,
    `LICENSE-APACHE`, dan `scripts/licenses.py`, yang berhenti kalau ada
    lisensi di luar daftar. 257 crate, semuanya permisif. Damaera
    menegaskan `MIT OR Apache-2.0` (2026-12-24). Cek di CI: dibuat di
    REL8 (2026-12-26).
- [ ] **REL7: Pemeriksaan sebelum dibuka.** Seluruh riwayat git
  diperiksa: rahasia (kunci, token), data pribadi dan nama mesin di
  hasil benchmark, file besar, dan `.claude/`; temuan dilaporkan ke
  Damaera dengan pilihan (biarkan, hapus dari pohon, atau riwayat baru),
  tidak ada riwayat yang ditulis ulang tanpa diminta. README untuk orang
  luar (bahasa Inggris: apa Hex, statusnya, cara memasang, cara
  mem-build dari sumber, bahasa `docs/`), `CONTRIBUTING.md` pendek dan
  `SECURITY.md`. Test: pemindai rahasia jalan bersih di CI; tautan di
  README dicek.
- [x] **REL8: CI untuk test.** Workflow GitHub Actions: `cargo fmt
  --check`, `cargo clippy`, `cargo test` di macOS arm64 dan Linux
  x86-64 dan arm64, dengan LLVM 19 dan cache; `bench/` tidak ikut
  (butuh mesin tenang). Runner yang tersedia dan biayanya untuk repo
  terbuka diperiksa di tugas ini, bukan diandaikan. Dicoba dulu di repo
  privat. Selesai kalau satu run hijau di ketiga runner dan waktunya
  dicatat. Sesudahnya Damaera membuat repo dan mendorong `main`.
  - **Dibuat (2026-12-26):** `.github/workflows/ci.yml`, dengan
    `scripts/ci-test.sh <bagian>` yang juga bisa dijalankan di laptop.
    Runner standar gratis untuk repo publik. Linux arm64 dan x86-64: lima
    job masing-masing, ditambah PostgreSQL. macOS arm64: dua job, karena
    runner-nya sedikit dan job yang terlalu lama menunggu dibatalkan
    GitHub. Rust dikunci di 1.101.0. `scripts/licenses.py` (REL6) jalan di
    job macOS. Cache hanya disimpan dari `main`.
  - **Waktunya, tanpa cache:** job terlama 11 menit di Linux dan 20 menit
    di macOS; run hijau pertama 20 menit, lebih lama kalau macOS antre.
  - **Yang ditemukan:** `hex build --release` untuk x86-64 membuat program
    yang crash kalau ada `i128` di record atau array (LLVM memakai
    `movaps` di alamat yang hanya sejajar 8 byte; emulasi tidak
    menunjukkannya, dan `0.1.0-pre.2` kena). Ekstensi Zed menunjuk
    commit dari sebelum riwayat dibersihkan. Di macOS, koneksi yang
    ditolak kadang dilaporkan `EINVAL`, bukan `ECONNREFUSED`. Dan di
    macOS, proses dari `Process` kadang mati dengan `SIGKILL` sebelum
    programnya jalan (D163). Semuanya diperbaiki.
  - **Kalau job macOS dibatalkan** dengan "not acquired by Runner", GitHub
    kehabisan mesin: jalankan ulang job itu (`gh run rerun --failed`).
  - **Tidak ikut:** `scripts/cross.sh` dan macOS Intel (REL9). `bench/`
    punya workflow sendiri, `.github/workflows/bench.yml` (D397).

### F2b. Ekstensi editor terbit (sesudah repo dibuka; D385)

- [ ] **REL21: Ekstensi editor terbit.** Sisa F7b M7 yang menunggu
  nama dan repo publik (D385), dikerjakan menurut tugas aslinya di
  `docs/plan-m7.md`:
  - T439: nama publisher VS Code dicatat sebagai keputusan, lalu
    `.vsix` yang sama terbit di Marketplace dan Open VSX (ditanyakan
    dulu); tidak harus menunggu repo dibuka kalau namanya sudah ada.
  - T441: `rev` di `editors/zed/extension.toml` diganti commit publik,
    lalu pengajuan ke daftar ekstensi Zed, nvim-lspconfig,
    nvim-treesitter dan Helix (`languages.toml` dan query di
    `editors/helix/`), dan daftar periksa manual di `editors/README.md`
    dijalankan Damaera pada `examples/m1/`.

  Selesai kalau ekstensi VS Code terpasang dari kedua tempat, dan
  pengajuan Zed dan Helix terkirim dengan alamatnya dicatat di sini
  (Neovim menunggu pemakaian, D408).

  - **Disiapkan (2026-12-28, D408):** penerbit `hex-dot-sh`,
    `scripts/vscode-publish.sh` (dengan `--dry-run` dan test), lisensi di
    `editors/zed`, dan grammar untuk Helix dari GitHub.
  - **Dicoba di Helix `master`:** `query-check`, `indent-check` dan
    `highlight-check` lolos. Indentasi Helix dulu salah di 9.388 dari
    45.280 baris `examples/` dan `lib/hex/`, sekarang 415.
  - **Diperbaiki:** nama dekorator (`@deriving`) berwarna seperti
    variabel atau konstruktor di Zed, Neovim dan Helix.
  - **Belum:** akun penerbit dan unggahan pertama, daftar periksa tangan,
    dan kedua pengajuan. Halaman `/install` berubah sesudah terbit.

### F3. Rilis dari CI (sesudah F1 dan REL8)

- [x] **REL9: Workflow rilis.** Dari tag `v*`: build `hex` dan runtime
  untuk empat target (cara REL2 dan REL3), `scripts/release.sh`,
  `scripts/release-check.sh`, `scripts/release-smoke.sh` per arsip,
  attestation, lalu semuanya ke satu rilis **draf**. Menolak tag yang
  tidak sama dengan versi di `Cargo.toml`. Test: satu tag latihan di
  repo privat menghasilkan draf dengan keempat arsip, dan uji asapnya
  lolos di runner yang bukan pembuatnya.
  - **Dibuat (2026-12-27, D404):** `.github/workflows/release.yml`. Pull
    request yang mengubah skrip rilis, dan run dengan tangan, membangun
    dan mencoba keempat arsip tanpa membuat draf. Rust 1.99.1, seperti
    skripnya; tidak ada cache. Linux tetap dibangun di Debian 11. Uji
    asap: macOS 26 (dibangun di 15), Debian 12 dan Ubuntu 22.04.
  - **macOS Intel:** Homebrew tidak lagi punya LLVM 19 jadi untuk Intel,
    jadi `scripts/release-macos-intel.sh` memakai build resmi LLVM dan
    membangun zstd sendiri.
  - **Run pertama di GitHub (2026-12-27):** keempat arsip jadi: macOS
    arm64 43,5 MB, macOS Intel 52,9 MB, Linux arm64 49,1 MB, Linux x86-64
    52,1 MB. Build 3 sampai 5 menit, Intel 28 menit. Uji asap keempatnya
    lolos semua langkahnya. Kalau job macOS tidak kebagian
    runner, jalankan ulang (`gh run rerun <id> --failed`); arsip yang
    sudah jadi dipakai lagi.
  - **Tag latihan lolos (2026-12-28):** `v0.1.0-pre.4` (48ff8c44)
    menghasilkan draf dengan keempat arsip dan `SHA256SUMS`. Sesudah
    diunduh, checksum dan attestation keempatnya cocok dengan tag, commit
    dan workflow-nya (`gh attestation verify`). Sekali job uji asap macOS
    arm64 tidak kebagian runner; diulang tanpa membangun arsipnya lagi.
  - **`0.1.0-pre.4` terbit (2026-12-28):** arsip dari draf itu ada di
    `dl.hex.sh`, hex.sh menawarkannya, dan `install.sh` dari hex.sh
    memasangnya; yang pertama dengan macOS Intel.
  - Menerbitkan tetap langkah terpisah: arsip di draf diunduh ke
    `target/dist/`, lalu `scripts/release-publish.sh`. Arsip runtime untuk
    `--target` menunggu REL14.
- [ ] **REL10: macOS dan Gatekeeper.** Diperiksa di Mac bersih: `hex`
  dari arsip yang diunduh `curl` dan dari Homebrew jalan tanpa
  peringatan, dan apa yang terjadi kalau arsip diunduh browser.
  Hasilnya menjadi keputusan notarisasi; kalau ya, langkahnya masuk
  REL9 dan akun Apple diurus Damaera. Test: langkah pemeriksaan itu
  tertulis di `scripts/release-smoke.sh` untuk macOS.

### F4. Memasang dan memperbarui (sesudah REL4; REL12 dan REL13 sejajar)

- [ ] **REL11: Skrip install.** `sh` POSIX: mengenali OS dan arsitektur,
  mengunduh arsip dari GitHub Releases (versi terbaru atau `--version`),
  memeriksa SHA-256, membuka ke `~/.hex` (`HEX_HOME`), memasang ulang
  dengan aman di atas yang lama, dan mencetak baris `PATH`; platform
  yang tidak didukung (Windows: saran WSL) dan `cc` yang tidak ada
  dijawab dengan pesan yang jelas. `scripts/install.sh` yang sekarang
  (build dari sumber) tetap untuk kontributor, dengan nama yang tidak
  tertukar. Test (Docker dan macOS, dengan server statis lokal sebagai
  host rilis): pasang baru, pasang ulang, checksum salah, arsitektur
  asing, unduhan terputus, tanpa `curl` (dengan `wget`); `shellcheck`.
  Skripnya sudah ada di `site/web/public/install.sh` (D353), dilayani
  sebagai `https://hex.sh/install.sh`. Daftar rilis adalah teks di
  `$HEX_RELEASES_URL/latest` (bawaan `https://hex.sh/releases/latest`):
  baris `version <versi>`, lalu `<target> <sha256> <url>` per target;
  URL arsipnya nanti menunjuk GitHub Releases. Test macOS:
  `cargo test -p hex-cli --test release_install`. Belum: uji Docker,
  arsip sungguhan, dan nama `scripts/install.sh` yang tidak tertukar
  dengan skrip unduhan.
- [ ] **REL12: `hex upgrade`.** Spec dulu (overview, daftar perintah).
  `hex upgrade` (terbaru), `hex upgrade <versi>`, `hex upgrade --check`
  (hanya berkata ada versi baru; `hex` tidak pernah memeriksa sendiri
  tanpa diminta). Mengunduh dengan `curl` dan `tar` seperti registry
  (D72), memeriksa SHA-256, mengganti `hex` dan runtime secara atomik,
  dan mengembalikan yang lama kalau gagal di tengah. Menolak kalau
  `hex` ada di prefix Homebrew ("run `brew upgrade`") atau di-build
  dari sumber. Test e2e dengan host rilis lokal (`HEX_RELEASES_URL`):
  naik versi, sudah terbaru, checksum salah, gagal di tengah, terpasang
  lewat Homebrew; pesan errornya snapshot.
- [ ] **REL13: Homebrew tap.** Formula yang mengunduh arsip rilis per
  platform (tidak mem-build dari sumber), dengan blok `test` yang
  mem-build satu program; diperbarui workflow rilis sebagai perubahan
  yang Damaera setujui. Nama formula diperiksa dulu terhadap
  homebrew-core; kalau bentrok, nama lain ditanyakan. Test: `brew audit
  --strict` dan `brew install` dari tap lokal di macOS arm64 dan Linux,
  terhadap arsip latihan. Repo tap dibuat Damaera.
- [ ] **REL14: Runtime target lain.** Menurut keputusan di REL4. Kalau
  arsip sendiri: `hex build --target` yang tidak menemukan runtime
  berkata apa yang kurang dan perintah untuk mengunduhnya, dan perintah
  itu memeriksa SHA-256. Test: `--target` dari pemasangan baru, dengan
  host rilis lokal, di macOS dan Linux; `zig` yang tidak ada tetap
  dijawab pesan REL5.
  - **Windows (2026-12-28, D407):** runtime-nya ikut di setiap arsip
    (+7,3 MB). Target Linux dan macOS belum.

### F5. Registry statis (sesudah REL0; sejajar dengan F3 dan F4)

- [ ] **REL15: Registry bawaan.** Spec dulu (overview dan D72):
  `hex.toml` tanpa `[registry]` memakai `https://hex.sh/registry/`;
  `[registry]` sendiri tetap menang. Keputusan isi dan kepemilikan nama
  ditulis di sini. `hex publish` tanpa `[registry]` berkata bahwa
  registry hex.sh belum menerima paket dari luar, dan menyarankan
  dependency git (D111) atau registry sendiri. Test: `hex add` dan
  `hex build` terhadap registry lokal lewat variabel lingkungan; pesan
  `hex publish` snapshot; paket dengan `[registry]` tidak berubah.
- [ ] **REL16: Isi registry dari repo ini.** `scripts/registry.sh`
  menjalankan `hex publish` untuk paket yang didaftar (awalnya
  `aurelle`) ke folder yang ikut situs, dan menolak mengganti versi
  yang sudah terbit dengan isi berbeda. `site/web` tetap memakai `path`
  ke `site/aurelle`. Test: paket baru di folder kosong, `hex add
  aurelle`, satu halaman yang memakai satu komponennya di-build dan
  dijalankan; menerbitkan ulang versi yang sama dengan isi lain gagal
  dengan pesan yang jelas.
  - **Perhatian (2026-12-24):** arsip memuat waktu ubah dan pemilik tiap
    file. Di satu checkout, menerbitkan ulang sekarang memberi checksum
    yang sama (dulu tidak, kalau detiknya berbeda), tetapi checkout baru
    memberi waktu baru, jadi isi yang sama tetap ditolak sebagai isi
    berbeda. Kalau skrip ini jalan di CI, arsipnya harus dibuat tanpa
    waktu dan pemilik lebih dulu.

### F6. Situs (sesudah REL0, REL11 dan REL16)

- [ ] **REL17: Host dan deploy** (DOC15). Vendor dicoba dengan `dist/`
  sungguhan: alamat tanpa `/` di akhir, `404.html` dengan status 404,
  kompresi `search.json`, dan tipe isi untuk `install.sh`. Skrip deploy
  menyusun `dist/` situs, `install.sh`, `releases/latest.json` dan
  `registry/`; menolak checkout kotor. Akun dan DNS oleh Damaera. Test:
  cek sesudah unggah membandingkan beberapa alamat dari host dengan
  `dist/`, termasuk alamat yang tidak ada dan `install.sh`; dijalankan
  dulu terhadap server lokal.
- [ ] **REL18: Halaman `/install` dan README.** Menggantikan "Hex is not
  released yet": baris `curl`, Homebrew, yang dibutuhkan (`cc`; `zig`
  untuk `--target`), memperbarui, menghapus (`rm -rf ~/.hex`), mem-build
  dari sumber, dan tautan ke bagian editor (T435 di M7). Landing page
  menuju ke sana. Test: `docs_site_builds` dan cek tautan; setiap
  perintah di halaman itu diambil dari satu sumber yang juga dipakai
  uji REL11, supaya tidak berbeda.

### F7. v0.1 (sesudah T436 di M7 dan semua di atas)

- [ ] **REL19: Daftar periksa rilis dan latihan.** `docs/release.md`:
  versi di `Cargo.toml` dan apa saja yang membacanya (`hex = "0.1"` di
  `hex.toml`, cek versi paket native), `CHANGELOG.md`, catatan rilis
  dengan arti "0.1", tag, menunggu CI, uji asap, menerbitkan draf,
  deploy situs, tap, registry, lalu ekstensi editor yang menyebut versi
  minimum. Latihan penuh dengan tag latihan sampai rilis draf, yang
  lalu dihapus; tidak ada yang terbit. Selesai kalau latihan jalan dari
  awal sampai akhir tanpa langkah yang tidak tertulis.
- [ ] **REL20: v0.1.0.** Versi dinaikkan, `cargo test` penuh,
  suite benchmark penuh di CI terhadap rilis sebelumnya (D397), cek Linux
  penuh arm64 dan x86-64. Damaera mendorong tag, menerbitkan draf, menjalankan deploy
  dan menyetujui perubahan tap. Sesudahnya uji asap dari alamat
  sungguhan di keempat platform: skrip install, `brew install`,
  `hex upgrade --check`, `hex add aurelle`, dan ekstensi editor yang
  menemukan `hex` (T437). CLAUDE.md, roadmap dan `/install` diperbarui.

## Urutan dan ketergantungan

```
REL0 ──┬─▶ F2 (REL6, REL7, REL8) ──▶ repo dibuka ──┐
       ├─▶ F5 (REL15, REL16) ───────────────┐      │
       └─▶ REL17 ◀── REL11, REL16           │      │
F1 (REL1..REL5) ──▶ REL9, REL10 ◀───────────┼──────┘
        └─▶ F4 (REL11; REL12, REL13, REL14) │
                                            ▼
              M7 selesai (T436) ──▶ REL19 ──▶ REL20
```

F1 bisa mulai sekarang dan tidak bergantung pada jawaban apa pun; F1
menyentuh build `hex-cli` dan `hex-codegen`, jadi tidak sejajar dengan
tugas M6 yang mengubah file yang sama. F5 menyentuh `add.rs` dan spec.
F2 dan F6 hanya menyentuh berkas baru, `scripts/` dan `site/web`.
F1b (REL22, lalu REL23) menyentuh `build.rs` dan `link.rs`, jadi tidak
sejajar dengan tugas lain di file itu; REL23 mengubah isi arsip (REL4)
dan harus selesai sebelum REL19. REL19 dan REL20 menunggu M7. REL21 menunggu repo dibuka, kecuali
terbit di Marketplace dan Open VSX, yang hanya menunggu nama publisher.

## Belum di rencana ini

- **Binary sebelum v0.1:** pratinjau, nightly, atau rilis kandidat yang
  terbuka (D315 (a)).
- **Windows** (D113), juga winget dan scoop.
- **Paket distro:** `.deb`, `.rpm` (D315 (c)), homebrew-core, Nix, AUR,
  plugin asdf dan mise, dan image Docker resmi.
- **Registry publik:** akun, token, `hex publish` dari siapa pun,
  kepemilikan dan penghapusan nama (D315 (d)); rencana sendiri kalau
  diminta.
- **Binary jadi untuk paket native** (D89): paket di registry pada
  rilis pertama tidak membawa kode native.
- **`hex` tanpa `cc`:** membawa linker sendiri.
- **Pemeriksaan versi otomatis dan telemetri:** tidak ada; `hex` hanya
  menghubungi jaringan kalau diminta.
- **Janji kestabilan** di luar catatan rilis 0.1, dan dukungan jangka
  panjang.
- **`hex new`:** perintah yang membuat paket baru belum ada dan tidak
  ada di spec; `/install` menunjukkan `hex.toml` dan `src/` yang ditulis
  tangan. Diusulkan ke draf M7 (D327, terbuka; T448); kalau jadi, REL5
  dan REL18 memakainya.
- **Pengumuman** dan tulisan untuk rilisnya.
- **Ekstensi editor:** F7b di `docs/plan-m7.md` (D314).
