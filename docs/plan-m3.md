# Rencana M3: cepat

**Status: aktif** (disetujui 2026-11-06; keputusan D60–D63). Rencana M2 ada di `docs/plan-m2.md`.

Sumber: `CLAUDE.md`, `docs/roadmap.md` (M3), overview (Memory model,
Compiler, Performance plan), dan `docs/bench/m2.md`.

Titik awal (T78, M3 Pro): plaintext Hex sekitar 83% throughput Go, JSON
73–80%. Waktunya habis untuk menunggu mutex di scheduler dan reactor,
alokasi dan reference counting per request, dan `Json.print` di Hex.
Compiler masih menghitung setiap referensi (`rc::insert`, D31), semua objek
ada di heap, dan `--release` hanya Cranelift dengan `opt_level=speed`.

M3 selesai kalau (D62):
- semua yang ada di roadmap M3 sudah dibuat;
- penerimaan M1 (`examples/m1/`) dan M2 (`examples/todo-api/`, T79) tetap
  lolos dengan kedua backend, di macOS dan Linux;
- suite benchmark dan penjaga regresinya jalan;
- angka terukur tercatat di `docs/bench/m3.md`, sebagai usulan pengganti
  target di Performance plan.

Penomoran tugas melanjutkan M2 (T80 dan seterusnya).

## Cara kerja

Sama dengan M2, ditambah:

- **Ukur dulu.** Setiap tugas optimasi mencatat angka sebelum dan
  sesudahnya di catatannya: suite T80, dan statistik alokasi dan count
  `HEX_STATS`.
- **Penjaga regresi** (T81, D61) dijalankan sebelum commit setiap tugas
  yang menyentuh codegen atau runtime.
- **Snapshot IR berubah besar di F1.** Setiap perubahan snapshot dilihat
  satu per satu, bukan diterima begitu saja.
- **Kedua backend** (F4) menjalankan suite e2e yang sama.

## Keputusan

Sudah diputuskan (lihat `docs/decisions.md`):

| Keputusan | Isi | Tugas |
| --- | --- | --- |
| D60 | `inkwell` dengan LLVM 19, sebagai feature Cargo opsional; tanpa LLVM, `--release` menjadi error yang jelas | T92–T94 |
| D61 | Suite dan penjaga regresi lewat skrip lokal, dengan baseline di repo | T80, T81 |
| D62 | M3 selesai dengan fitur roadmap, penerimaan di kedua backend, suite dan penjaga, serta angka terukur; target lama menjadi arah | T96 |
| D63 | `Shared.modify` tetap menyalin (D22), dangkal setelah Perceus | T85 |

D63 mengubah kalimat "in place" di reference §12, dan D60 menambah LLVM
ke image Docker (D47). Doc spec perlu diperbarui dan diekspor ulang ke
`docs/spec/`.

Diputuskan di tugasnya, dengan pertanyaan kalau perlu:

- **Dependency:** `mimalloc` (T90) dan deque work-stealing (T89). `inkwell`
  sudah disetujui lewat D60.
- **Detail arena per request:** bagaimana nilai yang lolos keluar dari
  request dipindah ke heap (T87).
- **Mekanisme panic di LLVM** (T93).

Masih terbuka dari sebelumnya: D25 (`Fs.open`), dan Doc spec yang perlu
diperbarui untuk D43.

## Arsitektur M3

```
hex-codegen
  rc        borrow inference, pasangan inc/dec yang batal, drop khusus,
            reuse (Perceus)
  escape    nilai yang tidak keluar dari fungsinya: di stack frame
  arena     nilai milik request: di arena, kecuali yang lolos
  llvm      backend kedua, untuk --release (D60)
  cache     instansiasi generik yang disimpan antar build
hex-runtime
  sched     deque work-stealing tanpa lock
  alloc     alokator (mimalloc atau milik sendiri), arena per task
  stats     HEX_STATS: alokasi, inc/dec, atomik
bench/      suite Performance plan dan penjaga regresi
```

## Tugas

### F0. Ukur dulu

- [x] **T80: Suite benchmark** (D61), berdasarkan T78 dan tabel
  Performance plan:
  - HTTP plaintext dan JSON lawan Go, seperti di T78;
  - binary trees, serta JSON parse dan print, lawan Rust;
  - build debug proyek 100.000 baris lawan Go, dengan proyek yang dibuat
    oleh skrip untuk kedua bahasa;
  - `HEX_STATS=1` di runtime, yang di akhir program mencetak jumlah objek
    yang dialokasikan, inc/dec, dan operasi atomik.

  Query database menunggu driver (M5). Test: skrip jalan di macOS dan
  Linux; baseline tercatat di `docs/bench/m3.md`.
  Catatan:
  - **Program dan alat:**
    - `bench/trees/trees.hex` dan `bench/json/parse_print.hex`, dengan
      pembandingnya di `bench/rust`. Crate itu berada di luar workspace dan
      memakai `serde_json` (disetujui).
    - `bench/rust` juga berisi `gen-json`, `gen-project` (proyek yang sama
      dalam Hex dan Go) dan `timeit` (median wall time).
    - `bench/suite.sh` menjalankan semuanya, termasuk HTTP dari
      `bench/run.sh`, lalu menulis `bench/results.tsv` dan tabel
      Markdown. `QUICK=1` memakai input yang lebih kecil.
  - **`HEX_STATS=1`** (`hex-runtime/src/stats.rs`):
    - menghitung alokasi, byte, free, inc, dec, operasi atomik, dan objek
      yang dibagi;
    - penghitungnya per thread, dan saat mati biayanya hanya satu load dan
      satu cabang;
    - baris `hex stats: key=value ...` dicetak ke stderr di akhir program,
      dan sama di setiap run.
  - **Linux:** image Docker mendapat Go 1.19 dan curl (disetujui), dan
    server Go benchmark tidak lagi memakai pola rute Go 1.22.
  - **Baseline** (M3 Pro, di `docs/bench/m3.md`):
    - binary trees 1,6× Rust;
    - JSON 23× Rust;
    - build debug 100.000 baris 1,4× Go;
    - HTTP plaintext 85–90% Go, JSON 67–74% Go.
  - **Perbaikan type checker:** hint untuk literal record kini juga memakai
    argumen sebelumnya, seperti hint closure di T75. Tanpanya,
    `out->Array.push({id: 1, ...})` ambigu kalau dua tipe record punya
    field yang sama, walaupun `out` sudah dianotasi.
  - **Test:**
    - e2e `HEX_STATS` sama dengan 1 worker dan 4 worker, dan tidak ada
      keluaran tanpanya;
    - snapshot type checker untuk hint record;
    - suite penuh di macOS, `QUICK=1` di Linux aarch64 (Docker).

- [x] **T81: Penjaga regresi** (D61). Baseline disimpan di repo. Skrip
  mengulang setiap benchmark dan memakai median, lalu gagal kalau ada yang
  lebih dari 5% lebih lambat (overview, Benchmarks and targets). Statistik
  `HEX_STATS` dibandingkan persis, karena tidak bergantung pada noise.
  Test: skrip terbukti gagal pada perlambatan yang sengaja dibuat.
  Catatan:
  - **Pemakaian:** `bench/check.sh` menjalankan suite dan membandingkannya
    dengan `bench/baseline/<platform>.tsv` lewat `bench/rust` `compare`.
    `--update` menjadikan run itu baseline. `--stats-only` hanya
    menjalankan `HEX_STATS`, cepat dan tanpa waktu, dan dipakai juga di
    Docker. Baseline yang di-commit:
    - `darwin-arm64.tsv`, suite penuh M3 Pro;
    - statistik untuk `darwin-arm64`, `linux-aarch64` dan `linux-x86_64`.
  - **Aturan:**
    - **Statistik** dibandingkan persis: naik berarti gagal, dan turun
      dilaporkan sebagai perbaikan untuk dicatat dengan `--update`.
    - **Waktu dan req/s Hex** dinilai sebagai rasio terhadap
      pembandingnya (Rust atau Go), dengan ambang 5%. Angka pembanding
      hanya ditampilkan. Kalau ada yang lebih lambat, suite dijalankan
      lagi, dan yang gagal hanya yang lebih lambat di kedua run.
  - **Kenapa rasio:** run pertama pada kode yang tidak berubah melaporkan
    semuanya 7–16% lebih lambat, karena seluruh laptop sedang lebih
    lambat. Rust dan Go juga ikut 12–15% lebih lambat.
  - **HTTP:** kini kedua server jalan bersamaan, dan setiap ronde
    mengukur Hex lalu Go. Suite memakai 3 ronde × 5 detik, dengan median.
  - **Perbaikan runtime:** dengan `HEX_STATS`, kunci hash (D40) kini
    tetap. Tanpa itu, probe `HashMap` di parser JSON berbeda di setiap run,
    sehingga jumlah `inc` berubah (45,1 juta lawan 51,7 juta pada dua run
    berturut-turut).
  - **Bukti:**
    - dua kali pada kode yang tidak berubah: lolos, dan pada run kedua
      noise HTTP terbukti hanya sekali;
    - satu pasangan `inc`/`dec` tambahan di `hex_array_join`:
      `--stats-only` gagal (`inc` +7,8%, `dec` +4,0%);
    - spin di `hex_alloc`: gagal di kedua run (binary trees +78% dan JSON
      +71% dalam rasio, HTTP JSON sekitar −15%), sedangkan build tidak
      terpengaruh.
  - **Test unit** `compare` ada di `bench/rust`
    (`cargo test --manifest-path bench/rust/Cargo.toml`).

### F1. Perceus

- [ ] **T82: Borrow inference** (overview, Memory model 2). Parameter yang
  hanya dibaca oleh fungsinya dipinjam: pemanggil tidak melakukan inc/dec,
  juga lintas fungsi dan rekursi (fixpoint). Dipakai juga untuk fungsi
  runtime dan closure. Test: snapshot IR, inc/dec di `HEX_STATS` turun,
  semua test dan leak check tetap lolos.
- [ ] **T83: Hapus pasangan inc/dec yang batal, dan drop khusus.** Sebuah
  `dec` yang tahu tipenya melepas field secara langsung, tanpa lewat drop
  function. Test: snapshot IR, statistik.
- [ ] **T84: Reuse** (Memory model 3). Konstruktor dan record update
  `{...r, x}` memakai ulang memori objek yang baru mati dengan ukuran sama,
  saat objek itu unik. Test: binary trees, alokasi di `HEX_STATS` turun,
  dan semua test tetap lolos.
- [ ] **T85: Di tempat untuk nilai yang pernah dibagi** (T65, D63). Objek
  yang dibagi dengan count 1 boleh diubah di tempat oleh pemilik
  tunggalnya, seperti `Arc::get_mut`. Contohnya nilai yang diterima dari
  channel, atau tangkapan task yang tidak dipegang lagi oleh siapa pun.
  `Shared.modify` tetap menyalin (D63). Test: stress test T65 dan T70,
  D22.

### F2. Tempat nilai

- [ ] **T86: Escape analysis untuk stack** (Memory model 5). Record, tuple
  dan closure berukuran tetap yang tidak keluar dari fungsinya disimpan di
  stack frame, dengan batas ukuran supaya stack task 1 MB aman. Test:
  snapshot, alokasi turun, cek batas stack (D46) tetap jalan.
- [ ] **T87: Arena per request** (Performance plan, Request arenas). Setiap
  request `Http` berjalan dengan arena. Nilai yang lolos keluar dari
  request (disimpan di `Shared`, dikirim lewat channel, dijadikan global)
  ke heap. Ditambah `Arena.scope(f)`. Detailnya dicatat sebagai keputusan.
  Test: todo-api tetap lolos T79, leak check nol, alokasi heap per request
  turun.
- [ ] **T88: Nilai abadi** (Performance plan, prioritas 2). Global dan
  literal tidak dihitung sama sekali. Global kini atomik sejak T70, jadi
  ini menghapus operasi atomik dari setiap request yang membacanya. Test:
  statistik atomik.

### F3. Runtime

- [ ] **T89: Scheduler tanpa lock.** Deque work-stealing per worker dan
  injector tanpa mutex. Dependency (`crossbeam-deque`) atau milik sendiri
  ditanyakan di tugas ini. Reactor dengan lock yang lebih sedikit. Test:
  stress test T64, T69 dan T70, wake yang hilang (T70), dan suite T80.
- [ ] **T90: Alokator.** `mimalloc` (overview: "an allocator such as
  mimalloc", ditanyakan dulu), atau size class milik sendiri. Pilihan
  diambil dari ukuran. Test: leak check, suite T80.
- [ ] **T91: JSON dan string di runtime.** `Json.print` dan quote di
  runtime, dan buffer string untuk interpolasi dan `Array.join`. Format
  tetap D48. Test: snapshot JSON M2, suite T80.

### F4. LLVM untuk `--release`

- [ ] **T92: Backend LLVM dasar** (D60). `inkwell` dengan LLVM 19,
  di belakang feature Cargo `llvm`, ditambah LLVM 19 di image Docker
  (apt.llvm.org). IR Hex diterjemahkan ke LLVM,
  dengan:
  - tail call lewat `musttail`;
  - cek batas stack (D46) dan titik jatah (D30), yang menyerahkan giliran
    lewat green thread;
  - konvensi panggil yang sama dengan runtime.

  `hex build --release` memakai LLVM, sedangkan `hex build` dan `hex dev`
  tetap Cranelift. Test: `examples/m1/` dengan LLVM.
- [ ] **T93: Panic dan pembatalan di LLVM** (D22, T69). Landing pad di
  LLVM, dan batas `enter`. Mekanismenya dicatat sebagai keputusan. Test:
  semua test unwinding, pembatalan dan leak.
- [ ] **T94: Suite di kedua backend.** Test e2e dijalankan juga dengan
  `--release`, di macOS dan Linux, ditambah suite T80 dengan LLVM.

### F5. Waktu kompilasi

- [ ] **T95: Cache monomorphization** (Compiler 4). Instansiasi generik
  disimpan di direktori build, dengan kunci hash fungsi, tipe dan versi
  compiler, lalu dipakai ulang saat rebuild, supaya `hex dev` tetap cepat.
  Test: proyek 100.000 baris dari T80, build kedua lebih cepat, dan hasil
  dari cache sama dengan hasil tanpa cache.

### F6. Penutup

- [ ] **T96: Penerimaan M3** (D62). Penerimaan M1 dan M2 lolos di kedua
  backend, macOS dan Linux. Suite dan penjaganya jalan. `docs/bench/m3.md`
  berisi angka akhir dan usulan target baru untuk Performance plan; spec
  diperbarui oleh pemiliknya. Perbarui `README.md` dan bagian milestone di
  `CLAUDE.md` menjadi M4.

## Belum di M3

- **Bahasa:** trait dan `impl` buatan pengguna (M4).
- **Web:** klien HTTP, TLS, HTTP/2 dan cross-compile (M5).
- **Prioritas 2 di Performance plan yang tidak ada di roadmap M3:** biased
  reference counting, closure inlining, data layout (string pendek inline,
  array record datar, `Map` B-tree), dan `hex prof` (M5). Bisa ditarik ke
  M3 kalau suite T80 menunjukkan perlu.
- **Prioritas 3:** check elimination dan thread-per-core.
