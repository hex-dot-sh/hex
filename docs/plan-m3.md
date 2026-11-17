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

Sudah diputuskan (lihat `docs/decisions/m3.md`):

| Keputusan | Isi | Tugas |
| --- | --- | --- |
| D60 | `inkwell` dengan LLVM 19, sebagai feature Cargo opsional; tanpa LLVM, `--release` menjadi error yang jelas | T92–T94 |
| D61 | Suite dan penjaga regresi lewat skrip lokal, dengan baseline di repo | T80, T81 |
| D62 | M3 selesai dengan fitur roadmap, penerimaan di kedua backend, suite dan penjaga, serta angka terukur; target lama menjadi arah | T96 |
| D63 | `Shared.modify` tetap menyalin (D22), dangkal setelah Perceus | T85 |
| D65 | Arena dinamis per task: objek tetap dihitung, salinan dalam ke heap di titik keluar, objek lama tidak unik selama arena aktif | T87 |
| D68 | Panic di kode LLVM lewat unwinder sistem: landing pad `cleanup`, `_Unwind_ForcedUnwind`, berhenti di `enter` | T93 |
| D69 | Cache monomorphization di `target/cache/<nama binary>` di akar program, untuk build Cranelift | T95 |

D63 mengubah kalimat "in place" di reference §12, D65 mengubah "with no
per-object counting" di overview (Request arenas) menjadi "with no
per-object freeing", dan D60 menambah LLVM ke image Docker (D47). Doc spec
perlu diperbarui dan diekspor ulang ke `docs/spec/`.

Diputuskan di tugasnya, dengan pertanyaan kalau perlu:

- **Dependency:** `mimalloc` (T90) dan deque work-stealing (T89). `inkwell`
  sudah disetujui lewat D60.
- **Detail arena per request:** bagaimana nilai yang lolos keluar dari
  request dipindah ke heap (T87).
- **Mekanisme panic di LLVM** (T93): diputuskan, D68.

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
    - `bench/trees/hex/trees.hex` dan `bench/json/hex/parse_print.hex`, dengan
      pembandingnya di `bench/trees/rust` dan `bench/json/rust`. Crate itu berada di luar workspace dan
      memakai `serde_json` (disetujui).
    - `bench/tools/rust` berisi `gen-json`, `gen-project` (proyek yang sama
      dalam Hex dan Go) dan `timeit` (median wall time).
    - `bench/suite.sh` menjalankan semuanya, termasuk HTTP dari
      `bench/http/run.sh`, lalu menulis `bench/results.tsv` dan tabel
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
    dengan `bench/baseline/<platform>.tsv` lewat `bench/tools/rust` `compare`.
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
  - **Test unit** `compare` ada di `bench/tools/rust`
    (`cargo test --manifest-path bench/Cargo.toml -p hex-bench-tools`).

### F1. Perceus

- [x] **T82: Borrow inference** (overview, Memory model 2). Parameter yang
  hanya dibaca oleh fungsinya dipinjam: pemanggil tidak melakukan inc/dec,
  juga lintas fungsi dan rekursi (fixpoint). Dipakai juga untuk fungsi
  runtime dan closure. Test: snapshot IR, inc/dec di `HEX_STATS` turun,
  semua test dan leak check tetap lolos.
  Catatan:
  - **Cara kerja** (`hex-codegen` `rc`, `Modes::infer`):
    - Semua parameter `obj` mulai sebagai pinjaman. Sebuah parameter
      menjadi milik kalau fungsinya mengambil alihnya: `return`, disimpan,
      dimasukkan ke konstruktor, di-assign, diberikan ke parameter milik
      atau ke closure. Parameter juga menjadi milik kalau ia di-assign atau
      diubah di tempat (`store`, cek unik copy-on-write).
    - Ini diulang di seluruh program sampai tidak ada yang berubah, jadi
      rekursi dan rekursi bersama ikut tercakup.
    - Parameter pinjaman tidak dimiliki fungsinya: setiap pemakaian yang
      mengambil alih mendapat `inc`, dan parameter itu tidak pernah
      dilepas atau dicatat untuk panic. Daftar `on panic` milik pemanggil
      sudah mencakupnya.
    - Di IR, parameter pinjaman ditulis `v0: borrowed obj`
      (`Function::borrowed`).
  - **Field dari nilai pinjaman:** field atau elemen yang dibaca dari
    variabel pinjaman, dan salinannya yang di-set sekali (cara `switch`
    mengikat pola), ikut dipinjam. Nilai itu dibaca dengan `peek`, tanpa
    count, karena tetap valid selama parameternya valid. Pengecualiannya
    nilai yang dicek unik untuk diubah di tempat. Tanpa aturan ini, binary
    trees tidak berubah sama sekali: `check(left)` hanya memindahkan
    `inc`/`dec` dari callee ke pemanggil.
  - **Aturan yang menjaga perilaku lama:**
    - **Tail call tetap tail call** (§5). Kalau `let r = call g(..);
      return r` memberikan nilai milik pemanggil ke parameter `g` yang
      dipinjam, parameter itu dijadikan milik, karena pemanggil tidak
      bisa melepasnya setelah panggilan. Rekursi bersama `evens`/`odds`
      sedalam 1 juta dengan parameter pinjaman tetap jalan.
    - **Satu variabel ke parameter pinjaman dan milik sekaligus**
      (`g(x, x)`): variabel itu tetap dipegang pemanggil sampai `g`
      kembali, supaya `g` tidak membebaskannya selagi ia masih
      membacanya.
    - **Fungsi yang tidak disimpulkan:** kode closure (dipanggil lewat
      `addr`), fungsi yang dipanggil runtime (`export`, konvensi C), dan
      fungsi turunan tanpa count. Semuanya tetap memiliki parameternya,
      dan yang dipanggil fungsi tanpa count mengambil alih semuanya.
  - **Fungsi runtime** tetap meminjam semua argumennya kecuali
    `TAKES_OVER` (D31), dan inferensi memakai aturan itu.
  - **Closure (D64):** closure tetap mengambil alih lingkungannya, seperti
    Lean 4, dan ikut T82 sebagai pemanggil. Lingkungan tugas tetap dilepas
    segera setelah tangkapan terakhirnya dibaca, untuk T85.
  - **Beda dengan D31:** argumen yang dipinjam dilepas oleh pemanggil
    setelah panggilan, bukan oleh callee setelah pemakaian terakhirnya.
    Lean 4 dan Koka juga begitu.
  - **Angka** (`HEX_STATS`, M3 Pro):

    | Program | `inc` sebelum | `inc` sesudah | `dec` sebelum | `dec` sesudah |
    | --- | ---: | ---: | ---: | ---: |
    | Binary trees, kedalaman 18 | 136.664.414 | 2 | 273.678.420 | 137.014.008 |
    | JSON, 5000 record × 20 | 51.098.448 | 20.800.127 | 100.546.523 | 70.248.202 |

    Alokasi tidak berubah. Di binary trees, `dec` yang tersisa adalah satu
    pelepasan per objek.
  - **Waktu** (penjaga T81, macOS): JSON 2.883 → 2.703 ms (−6,2%, rasio
    terhadap Rust −9,6%). Binary trees tetap (rasio +1,8%): `inc`
    non-atomik murah, dan waktunya didominasi alokasi dan pembebasan,
    sasaran T84 dan T90. Build dan HTTP dalam noise. Baseline macOS
    (penuh dan statistik), Linux aarch64 dan x86-64 (statistik)
    diperbarui.
  - **Test:**
    - unit `rc` untuk inferensi (pinjam, milik, rekursi, `addr`), tail
      call, `peek` dan `g(x, x)`;
    - 16 snapshot IR, ditinjau satu per satu;
    - e2e `borrowed_parameters_count_nothing`: `inc` = 0, dan `dec` sama
      dengan jumlah alokasi.
- [x] **T83: Hapus pasangan inc/dec yang batal, dan drop khusus.** Sebuah
  `dec` yang tahu tipenya melepas field secara langsung, tanpa lewat drop
  function. Test: snapshot IR, statistik.
  Catatan:
  - **Bentuk:** lowering menandai bentuk objek dengan `shape x: objects at
    ..`, yaitu slot field objeknya. Tanda itu dipasang setelah `switch`
    menguji konstruktornya, pada record (akses field, `{...base}`), `?`,
    `Option.getOr`, dan lingkungan closure. IR tidak punya tipe, jadi
    tanpa tanda ini `rc` tidak tahu field mana yang objek.
  - **Drop khusus** (`rc::specialize`): `dec x` yang bentuknya diketahui
    menjadi `if hex_is_unique(x) { dec x.j …; free x } else { dec x }`.
    `free` (`hex_free`) membebaskan tanpa drop function, dan dihitung
    sebagai satu `dec` di `HEX_STATS`.
  - **Pasangan yang batal:** field yang dibaca dengan `y = field x.s`
    sebelum `dec x` di daftar yang sama dibaca dengan `peek`. Kalau `x`
    unik, `y` mengambil alih referensi `x` ke field itu, dan slotnya tidak
    dilepas. Kalau tidak unik, `y` mendapat `inc`. Jadi `inc` dari
    pembacaan dan `dec` dari drop function saling batal (Perceus, dup/drop
    fusion).
  - **Kapan field tidak dipindahkan:** kalau di antara pembacaan dan `dec`
    ada sesuatu yang bisa melihat count-nya. Itu mencakup `on panic`,
    cabang, `inc`/`dec`, pemakaian `y` selain membaca, dan `x` yang diubah
    atau diambil alih.
  - **Pasangan `inc`/`dec` biasa:** setelah T82, IR suite tidak berisi
    `inc v … dec v` tanpa pemakaian di antaranya, jadi yang batal hanya
    pasangan di atas.
  - **Variabel yang di-set di loop** kehilangan bentuknya di dalam loop
    itu.
  - **Angka** (`HEX_STATS`, M3 Pro):
    - JSON: `inc` 20.800.127 → 14.400.026 (−31%), `dec` 70.248.202 →
      63.848.101 (−9%).
    - Binary trees tidak berubah: `check` sudah meminjam (T82), dan `dec`
      di `main` melepas pohon yang bentuknya tidak diketahui.
    - Sisa `inc` JSON berasal dari runtime (`HashMap`, array, string),
      sasaran T91.
    - Waktu (penjaga T81, macOS): JSON −4,8%, binary trees −2,9%, HTTP dan
      build dalam noise.
  - **Cek unik inline:** `hex_is_unique` kini dikerjakan langsung di
    backend: baca count, bandingkan dengan 1. Cek ini muncul sebelum
    setiap pelepasan yang bentuknya diketahui, termasuk lingkungan closure
    handler yang dipanggil di setiap request.
  - **Codegen unit runtime:** penjaga sempat gagal karena HTTP JSON turun
    9–10% di dua run. Mencari penyebabnya:
    - T82 yang hanya ditambah `hex_free`, tanpa dipakai, sudah turun dari
      133 ribu menjadi 120 ribu req/s;
    - kode `hex_dec`, `hex_alloc` dan `hex_inc` identik, dan memaksa
      perataan 64 byte tidak membantu;
    - yang berubah adalah pembagian fungsi ke semua 16 codegen unit, dan
      tanpa LTO fungsi tidak di-inline lintas unit.

    Jadi `hex-runtime` kini dibangun dengan `codegen-units = 1` di profil
    release (`Cargo.toml`). Hasilnya T82 136,5 ribu dan T83 133 ribu
    req/s, sehingga angka runtime tidak lagi bergeser oleh perubahan yang
    tidak terkait. Baseline macOS (penuh dan statistik) dan statistik
    Linux diperbarui.
  - **Test:**
    - unit `rc`: pemindahan field, drop khusus tanpa field yang diambil,
      loop, `on panic` dan field yang diberikan sebelum `dec`;
    - 16 snapshot IR, ditinjau satu per satu;
    - e2e `matching_a_unique_value_moves_its_fields`: 1000 pasangan tanpa
      `inc`, cabang tidak unik, dan leak check.
- [x] **T84: Reuse** (Memory model 3). Konstruktor dan record update
  `{...r, x}` memakai ulang memori objek yang baru mati dengan ukuran sama,
  saat objek itu unik. Test: binary trees, alokasi di `HEX_STATS` turun,
  dan semua test tetap lolos.
  Catatan:
  - **Reset** (`rc::reuse`, sebelum penghitungan, seperti ResetReuse di
    Lean): untuk objek yang bentuknya diketahui, di tempat ia mati,
    ditambah `w = reset x` bila sesudahnya ada konstruktor yang field-nya
    disimpan dengan tipe yang sama. Konstruktor itu bisa ada di daftar
    yang sama, atau di setiap cabang `if`/blok berikutnya, tetapi tidak di
    dalam loop. Konstruktor itu menjadi `construct … in w`. Di dalam loop
    hanya variabel yang di-set di loop itu yang boleh di-reset. Di cabang
    salinan copy-on-write (`hex_is_unique` gagal) objeknya tidak di-reset.
  - **Tata letak sama, bukan ukuran sama:** versi pertama memakai ulang
    objek apa pun dengan jumlah slot sama. Di `Json.render`, simpul JSON
    yang mati dipakai untuk closure `render`, sehingga parameternya menjadi
    milik dan `inc` JSON naik 43%. Jadi `shape` kini membawa tipe
    field-nya, dan reuse hanya terjadi antarobjek bertata letak sama.
    Itulah kasus membangun ulang nilai yang layak membuat parameter
    menjadi milik.
  - **Token biasa:** `reset` mengambil alih `x`, dan token `w` adalah
    objek biasa bagi penghitungan. Ia dilepas di cabang yang tidak
    memakainya, ikut daftar `on panic` dan `on cancel`. Jadi penghitungan
    T82 tidak perlu aturan baru.
  - **Ekspansi** (drop specialization T83):
    `if unik(x) { dec field lain; w = emptied x } else { inc field yang
    diambil; dec x; w = no memory }`.
    - `emptied` mengosongkan drop function, jadi melepas token yang tidak
      terpakai hanya membebaskannya.
    - `no memory` adalah objek statis (count `STATIC_RC`), yang diabaikan
      `hex_dec`.
    - Konstruktor membangun di token bila count-nya 1. Kalau tidak, ia
      mengalokasi seperti biasa. Slot field yang lebih sempit dari 8 byte
      dinolkan dulu, seperti hasil `hex_alloc`.
  - **Parameter:** `reset` mengambil alih, jadi parameter yang di-reset
    menjadi milik (T82, sama dengan Lean). Nilai yang dibaca dari parameter
    pinjaman tidak pernah unik, jadi `reset`-nya dibuang dan konstruktornya
    mengalokasi lagi.
  - **Bentuk di badan case:** `switch` kini mengulang `shape` yang
    diketahui di semua daun ke badan case-nya (tanpa guard), karena di
    sanalah objek biasanya mati.
  - **Yang dipakai ulang di IR suite:** `?` (`Error` lama untuk `From`)
    dan lingkungan closure. Di stdlib: `Error.context` dan
    `Error.wrap` membangun ulang `result`-nya, sehingga parameternya kini
    milik, dan pembacaan JSON memakai ulang `Ok`/`Error` lokal.
  - **Angka** (`HEX_STATS`):
    - Pohon 1000 kunci (insert, lalu dua kali `map`): alokasi 20.871 →
      6.011 (−71%).
    - Binary trees tidak berubah. `make` membangun pohon baru dan `check`
      hanya membaca, jadi tidak ada objek yang mati lalu dibangun ulang.
      Karena itu test T84 memakai pohon sendiri.
    - JSON: alokasi 49.448.075 → 47.748.014 (−3,4%), `dec` 63.848.101 →
      62.148.060 (−2,7%), `inc` tetap (+20).
    - IR binary trees identik dengan T83.
    - Waktu (penjaga T81, macOS): mesin sangat sibuk saat diukur
      (`syspolicyd`, referensi Go dan Rust 80–135% lebih lambat). Rasio
      JSON dan binary trees lebih baik. HTTP plaintext −5 sampai −7% di
      dua run, tetapi IR jalur request identik dengan T83; yang berubah
      hanya pembuatan router. Karena itu hanya baseline statistik yang
      diperbarui (macOS, Linux aarch64 dan x86-64), bukan baseline waktu.
  - **Belum:** field yang dibaca di daun `switch` lalu di-reset di badan
    case (daftar lain) tidak dipindahkan. Di jalur unik, `inc` dari
    pembacaan dan `dec` field dari reset tetap ada. Tidak ada alokasi, tapi
    masih ada dua panggilan runtime per field.
  - **Test e2e:** helper server di `e2e.rs` kini menunggu sampai 30 detik
    dan mematikan server bila gagal. Saat test ini dibuat, macOS menahan
    binary baru beberapa detik (`syspolicyd`), sehingga tiga test server
    gagal di 5 detik dan meninggalkan proses server.
  - **Test:**
    - unit `rc` `dead_objects_are_rebuilt_in_their_memory`: reset di
      cabang dengan `on panic`, reset nilai pinjaman dibuang, reset di loop;
    - 2 snapshot IR (`?` dan lingkungan closure), ditinjau;
    - e2e `dead_nodes_are_rebuilt_in_place`: alokasi < 7000, leak check,
      dan `panic` saat token dipegang.
- [x] **T85: Di tempat untuk nilai yang pernah dibagi** (T65, D63). Objek
  yang dibagi dengan count 1 boleh diubah di tempat oleh pemilik
  tunggalnya, seperti `Arc::get_mut`. Contohnya nilai yang diterima dari
  channel, atau tangkapan task yang tidak dipegang lagi oleh siapa pun.
  `Shared.modify` tetap menyalin (D63). Test: stress test T65 dan T70,
  D22.
  Catatan:
  - **Cek unik:** count `SHARED` + 1 kini juga unik. Pemegangnya satu-satunya
    referensi, jadi tidak ada thread lain yang bisa mengubah count-nya.
    - Backend: count 1 tetap jalur cepat. Count `SHARED` + 1 memanggil
      `hex_is_unique` di runtime (blok dingin), dan count lain langsung
      tidak unik, jadi jalur yang tidak unik hanya bertambah satu
      perbandingan.
    - Runtime: load dengan Acquire, seperti `Arc::get_mut`. Thread yang
      melepas referensi lain (Release, di `hex_dec`) sudah selesai dengan
      objek itu sebelum objek diubah atau dibebaskan.
  - **Dilepas dari status dibagi:** objek yang ditemukan unik kembali
    menjadi tidak dibagi (count 1 biasa). Ini perlu karena `hex_share`
    tidak mengunjungi lagi objek yang sudah dibagi beserta isinya. Kalau
    objek tetap bertanda dibagi lalu diberi field baru yang belum dibagi,
    pengiriman berikutnya tidak akan membagi field itu, dan count-nya
    berubah tanpa atomik di dua thread. Isinya tetap dibagi, dan objek
    biasa yang memegang objek dibagi memang sudah biasa terjadi.
  - **Yang ikut berubah tanpa kode baru:** semua copy-on-write (record,
    array, `HashMap` di stdlib), drop khusus T83 (objek dibagi yang
    terakhir dibebaskan tanpa drop function), dan reuse T84.
    `hex_array_is_unique` memeriksa owner lebih dulu, supaya array yang
    tidak bisa diubah di tempat tidak dilepas dari status dibagi.
  - **D63 tetap:** `Shared.modify` memberi `f` snapshot yang masih
    dipegang cell, jadi count-nya ≥ 2 dan tetap disalin. Snapshot dari
    `Shared.get` boleh diubah di tempat setelah cell menggantinya dan tidak
    ada lagi yang memegangnya. Pembaca yang sedang menambah referensi
    sudah ditunggu penulis (epoch T70) sebelum nilai lama dilepas.
  - **`HEX_STATS`:** ditambah `unshared`, yaitu objek dibagi yang ditemukan
    unik lagi. Binary trees dan JSON berjalan di satu task, jadi nilainya
    0 dan statistik lain tidak berubah.
  - **Angka** (program test e2e: 100 array 1000 elemen lewat channel, dan
    tangkapan task): alokasi 534 → 432, `unshared` 110. Array yang masih
    dibaca task induknya tetap disalin.
  - **Waktu:** penjaga menandai HTTP JSON 256 koneksi (rasio −7,7% di
    dua run) di mesin yang sibuk (load 16–22). A/B langsung server T84 dan
    T85, bergantian 4 ronde: T85 118–120 ribu lawan T84 106–117 ribu
    req/s, jadi tidak ada regresi. Binary trees, JSON dan build dalam noise.
    Baseline waktu tidak diperbarui. Baseline statistik ditambah
    `unshared` = 0.
  - **Test:**
    - unit runtime: objek dibagi dengan referensi lain tidak unik; setelah
      referensi itu lepas, objeknya unik dan tidak dibagi, sedangkan isinya
      tetap dibagi;
    - stres `share.rs` `an_object_handed_on_changes_in_place_once_alone`:
      2000 box lewat 8 task. Setiap penerima menunggu sampai unik, lalu
      mengganti field-nya dengan string baru yang belum dibagi. Pengirim
      masih membaca nilai lama, dan pembagian berikutnya ikut membagi
      string baru itu. Lolos 20 kali di debug dan release;
    - `sharing_marks_the_whole_graph` diperbarui;
    - e2e `values_no_other_task_holds_change_in_place`;
    - test T65, T70 (`shared.rs`, e2e `Shared`) dan D22 tetap lolos.

### F2. Tempat nilai

- [x] **T86: Escape analysis untuk stack** (Memory model 5). Record, tuple
  dan closure berukuran tetap yang tidak keluar dari fungsinya disimpan di
  stack frame, dengan batas ukuran supaya stack task 1 MB aman. Test:
  snapshot, alokasi turun, cek batas stack (D46) tetap jalan.
  Catatan:
  - **Objek stack seperti objek lain:** header dengan count 1 dan drop
    function, di slot frame milik konstruktornya (`construct … on stack`).
    - Size-nya 0. Pelepasan yang membuat count-nya nol menjalankan drop
      function, sehingga field-nya dilepas, tetapi tidak membebaskan apa
      pun (`free` dan `hex_free` di runtime, tanpa hitungan `freed`).
    - Jadi `inc`/`dec`, copy-on-write, drop khusus T83, `on panic` dan
      pembatalan tidak perlu aturan baru.
    - Ini aman karena tidak ada yang di luar frame memegangnya. Pelepasan
      terakhirnya selalu terjadi sebelum fungsi kembali atau unwind.
  - **Analisis** (`escape.rs`, setelah reuse T84 dan inferensi T82,
    sebelum penghitungan):
    - Sebuah konstruktor dan semua variabel yang disambung assignment
      dengannya (`y = x`) membentuk satu keluarga.
    - Keluarga itu tetap di fungsinya bila hanya dibaca (`field`, `tag`,
      Eq/Ord/Show turunan), diubah di tempat, atau diberikan ke parameter
      yang tetap.
    - Keluarga itu keluar bila diambil alih (parameter milik, `return`,
      konstruktor, `store`, panggilan closure, `reset`), diberikan ke
      fungsi runtime, atau diberikan ke parameter pinjaman yang tidak
      tetap.
  - **Parameter yang tetap:** parameter pinjaman (T82) belum tentu tetap.
    Fungsi runtime meminjam argumennya, tetapi `Array.push` menambah
    referensi lalu menyimpannya. Jadi `Stays::infer` mulai dengan semua
    parameter pinjaman tetap dan membuang yang keluarganya keluar,
    berulang untuk seluruh program seperti `Modes::infer`.
  - **Loop:** satu slot per konstruktor, dipakai ulang tiap ronde. Karena
    itu konstruktor di loop hanya di stack bila tidak ada variabel
    keluarganya yang hidup di situ. Objek ronde sebelumnya sudah dilepas.
  - **Batas:** objek paling besar 256 byte, dan paling banyak 1 KB per
    fungsi. Keduanya jauh di dalam ruang yang boleh dipakai fungsi saat
    mulai (`RED_ZONE` 64 KB, D46), jadi cek batas stack D46 tetap berlaku
    dan rekursi dalam tetap berakhir dengan `stack overflow`.
  - **Closure tidak pernah di stack:** setiap panggilan mengambil alih
    closure-nya (D64), jadi closure selalu keluar dari fungsinya.
  - **Hasil di benchmark:** tanpa inlining, hampir tidak ada konstruktor
    yang lokal. JSON hanya punya closure untuk `Array.map` dan nilai yang
    diberikan ke parameter milik. Statistik binary trees dan JSON tidak
    berubah. Yang kena adalah pola seperti `switch (a, b)`, record
    sementara, `let mut r = {...}` beserta salinan copy-on-write-nya, dan
    `Some`/`None` untuk argumen opsional (7 snapshot IR, ditinjau).
  - **Angka** (program test e2e, 1000 ronde): alokasi 8 → 4 per ronde.
  - **Waktu:** penjaga menandai HTTP plaintext (rasio −7% di dua run) di
    mesin yang sibuk (load 17–22). A/B langsung server T85 dan T86,
    bergantian 3 ronde: 64 koneksi −0,3 sampai −0,5%, 256 koneksi ±1,5%
    bergantian, jadi noise. Statistik binary trees dan JSON tidak berubah,
    dan baseline tidak diperbarui.
  - **Test:**
    - unit `escape`: parameter tetap, parameter yang diberikan ke runtime,
      `return`, fungsi runtime, batas ukuran, dan loop dengan objek ronde
      sebelumnya yang masih dibaca atau sudah dilepas;
    - e2e `objects_that_stay_in_their_function_live_on_the_stack`: hasil,
      alokasi, `panic` saat record di stack memegang string, dan stack
      overflow D46 di rekursi yang setiap frame-nya memegang record
      semacam itu, semuanya tanpa leak.
- [x] **T87: Arena per request** (Performance plan, Request arenas). Setiap
  request `Http` berjalan dengan arena. Nilai yang lolos keluar dari
  request (disimpan di `Shared`, dikirim lewat channel, dijadikan global)
  ke heap. Ditambah `Arena.scope(f)`. Detailnya dicatat sebagai keputusan.
  Test: todo-api tetap lolos T79, leak check nol, alokasi heap per request
  turun.
  Catatan (D65 (a), `hex-runtime/src/arena.rs`):
  - **Alokasi:** selama task punya arena, `hex_alloc` mengambil dari chunk
    64 KB (bump). Objek di atas 16 KB mendapat blok sendiri, dan chunk
    kembali ke pool per thread. Objek yang memegang sumber daya Rust
    (ujung channel, cell dan guard `Shared`, request HTTP, buffer Show,
    memori `Fs`) memakai `alloc_heap`.
  - **Count tetap jalan:** saat count nol, drop function jalan tanpa
    membebaskan memori, seperti objek stack T86. Setiap arena menghitung
    objeknya yang hidup.
  - **Tag:** `size` objek arena berisi `ARENA` dan tag arenanya di separuh
    atas. Header task (`arena_tag`) berisi tag arena terdalamnya. Hanya
    objek bertag sama yang unik, baik di runtime maupun di cek inline
    backend (count 1, lalu tag dibandingkan lewat stack pointer). Objek
    yang lebih tua disalin ke arena sebelum diubah, jadi tidak ada objek
    lama yang memegang objek arena. Ini juga berlaku untuk reuse T84 dan
    T85.
  - **Titik keluar** (tempat runtime memanggil `hex_share`): `Channel.send`,
    `Shared.make`/`set`/`update`/`modify`, `Task.spawn`, ditambah hasil
    `Arena.scope`.
    - Di sana objek arena disalin dalam ke heap (`out_of_arenas`), dengan
      memo supaya objek yang dipegang dua kali disalin sekali.
    - Salinannya iteratif: drop function mendapat mode ketiga, `PROMOTE`,
      di compiler maupun di array runtime (buffer baru).
  - **Box:** `let mut` yang diubah closure tinggal di box, yang diubah di
    tempat tanpa cek unik. Karena itu simpanan objek ke box melewati
    `hex_arena_keep`, yang menyalin nilai dari arena yang lebih muda ke
    tempat box berada. Contohnya `Arena.scope` yang mendorong ke array
    `let mut` di luarnya. Biayanya, array itu disalin keluar di setiap
    perubahan.
  - **`Arena.scope(f)`** (stdlib `lib/std/arena.hex`): `enter` memberi guard
    di heap, dan `leave(guard, Kept(f()))` mengambil alih keduanya.
    - `leave` menyalin hasilnya ke arena luar atau heap, lalu menutup
      arenanya.
    - Kalau `f` panic, unwinding melepas guard, dan drop function-nya
      menutup arena.
  - **Request HTTP:** `run` membuka arena setelah objek request dibuat di
    heap, lalu menutupnya setelah jawaban diambil (juga saat panic atau
    pembatalan). `Http.test` berjalan tanpa arena.
  - **Pengaman:** arena yang ditutup dengan objek yang masih hidup tidak
    dibebaskan. Objek itu dihitung sebagai leak oleh `HEX_LEAK_CHECK`,
    bukan menjadi crash.
  - **`HEX_STATS`:** `arena` (objek di arena) dan `promoted` (objek yang
    disalin keluar). `allocated`, `bytes` dan `freed` tetap untuk heap.
  - **Angka** (server bench, `HEX_STATS`): alokasi heap per request
    `/plaintext` 24 → 1 dan `/json` 60 → 1. Yang tersisa adalah objek
    request; sisanya (23 dan 59) di arena.
  - **Waktu:** binary trees sempat +6,9% di penjaga. Penyebabnya, setiap
    `hex_alloc` mencari arena lewat thread-local.
    - Kini compiled code membaca tag arena di header task lewat stack
      pointer dan langsung memanggil `hex_alloc_heap` bila tidak ada arena.
    - Cek unik inline hanya membandingkan tag bila ada arena.
    - Hasilnya, instruksi +1,2% dan siklus +1–2% (`time -l`). Di penjaga,
      rasio binary trees +1,7%, JSON +1,6%, HTTP JSON +11 sampai +17%
      lebih baik.
    - Plaintext 256 koneksi ditandai −6,6% di mesin yang sibuk (load 22).
      A/B langsung dengan T85, bergantian 3 ronde, bergantian menang-kalah,
      jadi noise. JSON 256 koneksi T87 104–105 ribu lawan 94–103 ribu.
    - Baseline waktu tidak diperbarui. Baseline statistik ditambah `arena`
      dan `promoted` = 0.
  - **Test:**
    - unit runtime: objek muda di arena, objek lama tidak unik di arena,
      salinan dalam dengan berbagi terjaga, dan arena yang ditutup dengan
      objek hidup ditahan sebagai leak;
    - e2e `arena_scope_frees_in_one_step`: hasil, `let mut` di luar,
      `Shared`, channel, scope bersarang, `panic`, statistik dan leak
      check;
    - e2e `each_request_allocates_in_an_arena`: 205 request, kurang dari
      300 alokasi heap, `Shared` dari request, request yang panic, dan
      leak check;
    - todo-api T79 dan semua test lain tetap lolos;
    - 13 snapshot IR berubah karena cabang `PROMOTE` di drop function,
      ditinjau.
- [x] **T88: Nilai abadi** (Performance plan, prioritas 2). Global dan
  literal tidak dihitung sama sekali. Global kini atomik sejak T70, jadi
  ini menghapus operasi atomik dari setiap request yang membacanya. Test:
  statistik atomik.
  Catatan:
  - **Literal** sudah statis sejak M1 (`STATIC_RC`).
  - **`hex_immortal`:** count objek dan semua isinya menjadi `STATIC_RC`.
    Akibatnya `inc` dan `dec` langsung kembali tanpa operasi atomik, dan
    objek itu tidak pernah dibebaskan atau diubah di tempat (cek unik
    selalu gagal).
    - Penelusurannya sama dengan `hex_share` (drop function mode `SHARE`).
      Nilai di dalam cell `Shared` tidak ikut, karena nilai itu berganti
      dan tetap dihitung.
    - Objek abadi dikeluarkan dari hitungan leak check.
  - **Global:** `init` memanggil `hex_immortal`, bukan `hex_share`, sebelum
    `SetGlobal`. `hex_release_globals` kini kosong (`DecGlobal` dihapus).
  - **Akhir program:** runtime mencatat setiap objek abadi.
    - Sebelum leak check, `release_immortals` menjalankan drop function
      semuanya, lalu membebaskannya.
    - Jadi yang dipegangnya dan masih dihitung (nilai cell `Shared`, ujung
      channel) dilepas seperti sebelum T88. Tanpa itu, global yang memegang
      cell membuat leak check melapor.
  - **Compiler:** `global gN` tidak lagi `inc`. Di `rc`, variabel yang
    membaca global, dan field atau elemen yang dibaca darinya, tidak
    memiliki apa pun, seperti parameter pinjaman. Pemakaian yang
    mengambil alihnya juga tidak perlu `inc`, jadi tidak ada `inc`, `dec`
    maupun `on panic` untuknya.
  - **Closure `Http.serve` (dicoba, tidak dipakai):** spec juga menyebut
    "startup config". Membuat router `Http.serve` abadi menghapus sekitar 9
    operasi atomik per request (menjadi 0), dengan `inc` 26 → 17 dan `dec`
    88 → 79 per request.
    - A/B dengan dua server yang hidup bersamaan menunjukkan JSON −18%,
      konsisten. Profilnya: worker lebih lama tidur di condvar scheduler.
    - A/B berurutan, satu server per giliran, setara dengan T87.
    - Dua salinan binary yang identik pun berselisih hingga ±15% bila
      hidup bersamaan.
    - Karena manfaatnya belum terbukti dan rencana T88 hanya menyebut
      global dan literal, closure itu tetap dibagi (`hex_share`). Ini layak
      dicoba lagi setelah scheduler tanpa lock T89.
    - Yang tetap: closure itu kini disalin keluar dari arena sebelum
      dibagi, bila `Http.serve` dipanggil di dalam `Arena.scope` (T87).
  - **`HEX_STATS`:** ditambah `immortal`, yaitu objek yang dibuat abadi.
  - **Angka:**
    - Program test e2e (4 task × 1000 ronde yang membaca record dan array
      global): `atomic_inc` 24.005 → 4.005 dan `atomic_dec` 24.010 →
      4.006. Sisanya cell `Shared` yang dibaca di setiap ronde.
    - Benchmark JSON: dua global stdlib kini abadi (`shared` dan
      `atomic_dec` 2 → 0). Binary trees tidak punya global objek.
  - **Waktu:** penjaga lolos (load mesin 18–23). HTTP JSON rasio +9,6% dan
    +18%, plaintext −0,5% dan −3,5%. Waktu JSON sempat lebih lambat di satu
    run, tetapi tidak di run kedua, jadi noise. Baseline waktu tidak
    diperbarui. Baseline statistik ditambah `immortal`, dan JSON `shared`/
    `atomic_dec` 2 → 0.
  - **Test:**
    - e2e `top_level_values_are_never_counted`;
    - `a_panic_while_computing_top_level_values_releases_those_set` tetap
      lolos;
    - 2 snapshot IR (`hex_immortal`, tanpa `dec` untuk global), ditinjau.

### F3. Runtime

- [x] **T89: Scheduler tanpa lock.** Deque work-stealing per worker dan
  injector tanpa mutex. Dependency (`crossbeam-deque`) atau milik sendiri
  ditanyakan di tugas ini. Reactor dengan lock yang lebih sedikit. Test:
  stress test T64, T69 dan T70, wake yang hilang (T70), dan suite T80.
  Catatan (D66: `crossbeam-deque`):
  - **Antrean:** setiap worker punya `Worker` FIFO, yang disimpan di
    thread-local supaya `spawn` dan task yang yield atau dibangunkan saat
    berpindah memakai deque worker-nya. Task yang dibangunkan dari thread
    lain masuk ke `Injector`.
  - **Urutan ambil:** deque sendiri, lalu `steal_batch_and_pop` dari
    injector, lalu `steal` dari worker lain (diulang selama ada `Retry`).
    Setiap 61 kali, injector didahulukan, seperti sebelumnya (T69).
  - **Tidur-bangun:** mutex dan condvar kini hanya disentuh bila ada worker
    yang tidur (`sleepers`). Sebelumnya setiap push mengunci mutex.
    - Worker yang akan tidur menambah `sleepers` lalu membaca `queued`,
      keduanya di bawah mutex.
    - Push menambah `queued` lalu membaca `sleepers`.
    - Semuanya SeqCst, jadi salah satunya pasti melihat yang lain, dan
      tidak ada wake yang hilang.
    - Batas waktu 100 ms tetap ada sebagai jaring pengaman.
  - **Reactor:** tabel sumber dikunci sekali per batch event, bukan sekali
    per event. Lock per sumber (`Ready`) dan timer tetap.
  - **Hasil:** per request (`time -l`, 256 koneksi, satu server per
    giliran):
    - plaintext: instruksi −0,8%, siklus −2,5%;
    - JSON: instruksi −0,6%, siklus −0,7%;
    - throughput setara.

    Sekitar 90 ribu instruksi per request sebagian besar ada di kernel
    (waktu `sys` lebih besar dari `user`), jadi scheduler bukan hambatan
    utama server bench. Penjaga menandai plaintext −6,9% saat load 22;
    A/B berurutan dan hitungan CPU tidak menunjukkan regresi. Baseline
    tidak diperbarui.
  - **Test:** semua test runtime 10 kali berturut-turut di debug dan 10 kali
    di release, ditambah 3 kali di release pada Linux aarch64 dan x86-64.
    Itu mencakup stres scheduler T64, pembatalan T69, `Shared` T70 dengan
    pengawas wake yang hilang, channel, share dan HTTP. Suite T80 lewat
    penjaga.
- [x] **T90: Alokator.** `mimalloc` (overview: "an allocator such as
  mimalloc", ditanyakan dulu), atau size class milik sendiri. Pilihan
  diambil dari ukuran. Test: leak check, suite T80.
  Catatan (D67: `mimalloc`):
  - **Satu tempat:** alokasi objek heap dan buffer array kini lewat
    `hex-runtime/src/alloc.rs` (`object`/`free_object`,
    `buffer`/`free_buffer`), yang memakai `mi_zalloc`, `mi_zalloc_aligned`
    dan `mi_free` dari `libmimalloc-sys`. Kode C-nya dibangun lewat `cc`
    dan ikut di dalam `libhex_runtime.a`. Chunk arena (T87) dan nilai Rust
    milik runtime sendiri tetap memakai alokator sistem.
  - **Ukuran sebelum memilih:** sekitar 58% waktu aktif binary trees ada di
    malloc/free sistem. Hasil ukur ketiga pilihan ada di D67:
    - binary trees: `mimalloc` −50% siklus, size class sendiri −47%;
    - JSON: keduanya −35%;
    - HTTP: keduanya −6% siklus per request;
    - memori: `mimalloc` lebih hemat daripada size class sendiri.
  - **Penjaga** (macOS): binary trees 4.570 → 2.530 ms (−44,7%, rasio
    −48,7%), kini lebih cepat daripada Rust dengan alokator sistem (3.018
    ms); JSON 2.465 → 1.795 ms (−27%, rasio −36%); HTTP dan build dalam
    noise.
  - **Baseline:** waktu binary trees dan JSON beserta referensi Rust-nya
    diperbarui dari run yang sama. HTTP dan build tidak, karena diukur
    saat beban mesin naik. Statistik tidak berubah.
  - **Test:** semua test dengan leak check lolos, ditambah stres runtime di
    release pada Linux aarch64 dan x86-64.
- [x] **T91: JSON dan string di runtime.** `Json.print` dan quote di
  runtime, dan buffer string untuk interpolasi dan `Array.join`. Format
  tetap D48. Test: snapshot JSON M2, suite T80.
  Catatan:
  - **Profil dulu:** di benchmark JSON, print dan parse masing-masing
    memakan sekitar separuh waktu. `quote` membuat satu string per karakter
    lalu `Array.join`, dan `render` menyusun string bertingkat lewat
    interpolasi.
  - **`Json.print` di runtime** (`hex-runtime/src/json.rs`,
    `hex_json_print`):
    - menelusuri objek `node` (tag sesuai urutan deklarasi, field di
      offset 32; anggota adalah tuple) dengan tumpukan sendiri, jadi
      nesting dalam tidak memakan stack task;
    - menulis ke satu `Vec`;
    - escape sesuai D48 (`"`, `\`, `\n`, `\r`, `\t`, `\b`, `\f`, `\u00xx`
      untuk kontrol lain, selebihnya byte mentah);
    - angka dengan format Show yang sama (`float_text`); NaN dan tak
      hingga menjadi `null`.

    Di stdlib, `quote`, `render`, `member` dan `hexDigits` dihapus.
    `print` dan Show memanggil `printNode`.
  - **Parse:** `piece` dan `quoted` tidak lagi membuat string per karakter.
    Keduanya mengumpulkan karakter (`array<char>`), lalu `fromChars`
    (`hex_chars_string`) membuat satu string. Logika parse tetap di Hex.
  - **Interpolasi:** semua bagian template dihitung dulu sesuai urutannya,
    lalu digabung sampai empat sekaligus (`hex_string_concat3`/`concat4`)
    ke satu string berukuran pas. `hex_string_concat` juga tidak lagi
    lewat `Vec` perantara.
  - **`Array.join`:** total ukuran dihitung dulu, lalu ditulis langsung ke
    string baru.
  - **Angka:**
    - JSON (`time -l`): 3,26 → 1,32 miliar siklus (−60%), 0,93 → 0,37 s.
    - Penjaga: JSON 1.795 → 875 ms (−51%, rasio −54,5%), alokasi −61%,
      `inc` −43%, `dec` −57%.
    - HTTP JSON rasio +15–17%.
    - Binary trees sempat ditandai saat load 25, tetapi instruksi dan
      siklusnya sama dengan T90 (`time -l`), jadi noise.
    - Baseline statistik dan waktu JSON (beserta referensi Rust dari run
      yang sama) diperbarui.
  - **Test:**
    - snapshot JSON M2 dan fuzz print-parse tetap lolos tanpa perubahan
      keluaran;
    - unit runtime untuk quote;
    - snapshot IR `concat3`;
    - test tipe yang memastikan item privat `Json` tidak bisa diakses kini
      memakai `printNode`, karena `render` sudah tidak ada.

### F4. LLVM untuk `--release`

- [x] **T92: Backend LLVM dasar** (D60). `inkwell` dengan LLVM 19,
  di belakang feature Cargo `llvm`, ditambah LLVM 19 di image Docker
  (apt.llvm.org). IR Hex diterjemahkan ke LLVM,
  dengan:
  - tail call lewat `musttail`;
  - cek batas stack (D46) dan titik jatah (D30), yang menyerahkan giliran
    lewat green thread;
  - konvensi panggil yang sama dengan runtime.

  `hex build --release` memakai LLVM, sedangkan `hex build` dan `hex dev`
  tetap Cranelift. Test: `examples/m1/` dengan LLVM.
  Catatan:
  - **Pemasangan:**
    - `inkwell` 0.11 (`llvm19-1`) opsional di `hex-codegen`, lewat feature
      `llvm`;
    - di `hex-cli` feature itu default, dan
      `cargo build -p hex-cli --no-default-features` membangun `hex` tanpa
      LLVM;
    - `.cargo/config.toml` menunjuk `llvm@19` dari Homebrew
      (`LLVM_SYS_191_PREFIX`), dan nilai dari environment tetap menang;
    - image Docker memasang `llvm-19-dev`, Polly, zstd dan zlib dari
      apt.llvm.org, dengan `LLVM_SYS_191_PREFIX=/usr/lib/llvm-19`.
  - **`hex build --release`** memakai `hex_codegen::llvm::object`. Tanpa
    LLVM, perintah itu berhenti dengan error yang menyebut cara membangun
    `hex` dengan LLVM, atau membangun tanpa `--release` (snapshot
    `release_needs_llvm`). Catatan "LLVM comes in M3" dihapus.
  - **Terjemahan** (`hex-codegen/src/llvm.rs`), dari IR yang sama dengan
    Cranelift:
    - setiap variabel IR mendapat satu `alloca`, yang dijadikan register
      oleh `default<O2>`;
    - fungsi Hex memakai `tailcc`, dan `let r = call f(..); return r`
      antarfungsi Hex menjadi `musttail`. `hex_main`, fungsi drop dan
      runtime memakai C, dengan `zeroext`/`signext` untuk argumen sempit
      ke runtime;
    - header task diambil dari `llvm.frameaddress` yang di-mask, untuk
      cek stack (D46), jatah (D30), tag arena, dan cek unik inline;
    - overflow lewat `llvm.*.with.overflow`. Perkalian `i128` dengan cek,
      pembagian `i128` dan sisa float lewat runtime, seperti di
      Cranelift. Perbandingan float memakai aturan Hex (NaN sama dengan
      NaN dan paling akhir);
    - konstruktor, reuse, `Emptied`, objek stack (alloca di blok masuk)
      dan string statis memakai tata letak yang sama;
    - target adalah mesin host (CPU dan fiturnya), PIC, `default<O2>`.
  - **Unwinding:**
    - semua fungsi memakai `frame-pointer=all` dan satu section
      (`__TEXT,__hexcode` di macOS, `hex_code` di Linux);
    - `hex_code_table` berisi satu rentang, ujung section dari linker;
    - runtime menerima tabel rentang lewat bit `RANGES` (bit 63 jumlah
      entri), sehingga kata kedua menjadi alamat akhir, bukan ukuran;
    - panic melepas yang dipegang fungsinya sendiri lalu memanggil
      `hex_unwind`, dan walker melewati frame LLVM sampai `enter`.

    Landing pad belum ada (T93). Akibatnya, yang dipegang pemanggil tidak
    dilepas saat panic atau pembatalan lewat, dan guard
    `Shared.update`/`modify` yang tertinggal membuat kuncinya tidak
    pernah dilepas.
  - **Uji coba seluruh e2e lewat LLVM** (sementara, tidak di-commit):
    - 63 dari 87 lolos;
    - 22 gagal hanya karena leak check setelah panic atau pembatalan;
    - 2 macet di kunci `Shared` setelah panic di `modify`.

    Semuanya bagian dari T93. Program yang tidak panic memberi keluaran
    yang sama, termasuk tail call dalam, preemption, task, channel,
    arena, HTTP dan `hex test`.
  - **Angka** (A/B berurutan, macOS):
    - binary trees 2.640 → 2.534 ms (−4%);
    - JSON 757 → 683 ms (−10%);
    - statistik `HEX_STATS` sama persis;
    - build `--release` program JSON 0,12 → 0,38 s;
    - penjaga (load 10–27): JSON 875 → 686 ms (−21,6%), binary trees
      dalam noise. HTTP plaintext 256 koneksi ditandai, tetapi A/B
      berurutan, satu server sekaligus, median 3 ronde, setara: plaintext
      139,4 ribu (Cranelift) lawan 140,8 ribu (LLVM) req/s, dan JSON 139,4
      ribu lawan 140,0 ribu req/s;
    - baseline waktu JSON macOS (beserta Rust dari run yang sama)
      diperbarui.
  - **Test:**
    - e2e `release_builds_the_m1_examples_with_llvm` membangun kelima
      contoh M1 dengan `--release`, keluaran sama, stderr kosong, tanpa
      leak;
    - `release_needs_llvm` (tanpa feature) memeriksa error-nya;
    - `scripts/linux-check.sh` kini menjalankan contoh M1 `--release`
      lewat LLVM di arm64 dan x86-64.
- [x] **T93: Panic dan pembatalan di LLVM** (D22, T69). Landing pad di
  LLVM, dan batas `enter`. Mekanismenya dicatat sebagai keputusan. Test:
  semua test unwinding, pembatalan dan leak.
  Catatan:
  - **Keputusan D68:** unwinder sistem. Jalur frame pointer runtime tidak
    bisa dipakai, karena `tailcc` LLVM menyimpan register callee-saved,
    jadi melanjutkan di tengah fungsi LLVM dengan hanya sp, fp dan pc
    salah.
  - **Kode LLVM:**
    - setiap fungsi punya `uwtable`;
    - call ke kode Hex (langsung atau closure) saat pernyataan memegang
      objek menjadi `invoke`. Landing pad `cleanup`-nya melepas objek itu
      lalu `resume`, dengan personality `__gcc_personality_v0`;
    - call lain dan `musttail` tetap call biasa;
    - panic dan pembatalan melepas yang dipegang fungsinya sendiri lalu
      memanggil `hex_raise`, bukan `hex_unwind`.
  - **Runtime** (`unwind.rs`):
    - `hex_raise` (`extern "C-unwind"`) membuat `_Unwind_Exception` di
      heap, karena landing pad berjalan di atas stack-nya, lalu memanggil
      `_Unwind_ForcedUnwind`;
    - fungsi `stop` membaca frame pointer setiap frame (`_Unwind_GetGR`).
      Di frame `hex_enter`, yaitu fp sama dengan `entry` task, ia
      membebaskan exception dan melanjutkan di titik unwind `hex_enter`,
      seperti jalur Cranelift;
    - `hex_enter` mendapat CFI (`.cfi_startproc`, CFA dari fp), supaya
      libunwind menemukan frame-nya. Sebelumnya encoding compact unwind-nya
      0, dan libunwind berhenti dengan error di frame tanpa info;
    - panic di luar `enter` tetap mengakhiri program dengan pesan yang sama.
  - **Uji coba seluruh test `hex-cli` lewat LLVM** (sementara, tidak
    di-commit): 87 e2e dan test paket lolos semua. Termasuk leak check
    setelah panic dan pembatalan, serta dua program yang di T92 macet di
    kunci `Shared`.
  - **Biaya:** di jalur tanpa panic tidak ada. Binary trees dan JSON
    dengan instruksi dan siklus yang sama dengan T92 (`time -l`, dua
    ronde), binary +0,7% paling besar (tabel unwind).
    Penjaga lolos (load 8 sampai 27). Rasio terhadap pembanding: binary
    trees −5%, JSON −15,7%, HTTP JSON +19–21%, plaintext dalam noise.
  - **Test:**
    - test unwinding, pembatalan dan leak kini juga dibangun dengan
      `--release` saat `hex` punya LLVM (`runs` dan `run_each`, dengan
      label build): `panics`, `a_panic_unwinds...`,
      `a_panic_in_a_task...`, `a_panic_while_computing_top_level...`,
      `a_panic_before_main...`, `main_runs_as_a_task_with_a_checked_stack`
      (stack overflow), serta semua test task, `Shared`, channel dan
      `m2_acceptance_no_leaks...`;
    - e2e 57 → 72 detik.
- [x] **T94: Suite di kedua backend.** Test e2e dijalankan juga dengan
  `--release`, di macOS dan Linux, ditambah suite T80 dengan LLVM.
  Catatan:
  - **Dua run e2e:** `HEX_E2E_RELEASE=1` membuat setiap `hex build` di
    test e2e memakai `--release`. Lewat `build_command`, `hex_build`, `run`,
    `run_each` dan paket contoh, jadi semua program test ikut.
  - **Run kedua dari `cargo test`:** test
    `every_test_passes_with_release_builds` (dengan feature `llvm`)
    menjalankan binary test e2e itu sendiri sekali lagi dengan
    `HEX_E2E_RELEASE=1`, kecuali dirinya. Jadi `cargo test` biasa
    mencakup kedua backend.
  - **Dari T93:** build ganda di `runs` dan `run_each` dihapus, karena kini
    dicakup run kedua. Label build tetap ada di pesan test.
  - **Pemeriksaan:** dengan `hex` tanpa LLVM, run release gagal dengan
    error D60. Jadi `--release` memang dipakai.
  - **Hasil macOS:** semua 87 test lolos di kedua run, tanpa perbedaan
    keluaran. e2e 72 → 125 detik.
  - **Linux:**
    - `scripts/linux-check.sh` menjalankan suite yang sama, lalu
      statistik suite T80 yang dibangun dengan LLVM
      (`bench/check.sh --stats-only`) terhadap baseline platform;
    - `bench/target` kini volume Docker sendiri
      (`hex-linux-bench-<arch>`). Sebelumnya build Linux menimpa tool
      macOS (`timeit` menjadi ELF).
    Di arm64 dan x86-64, kedua run e2e dan contoh M1 lolos, dan statistik
    T80 lewat LLVM sama persis dengan baseline Linux.
  - **Suite T80 di macOS** sudah memakai LLVM sejak T92 (`--release`), dan
    penjaga T93 lolos. T94 tidak mengubah compiler atau runtime, jadi
    penjaga tidak dijalankan ulang.

### F5. Waktu kompilasi

- [x] **T95: Cache monomorphization** (Compiler 4). Instansiasi generik
  disimpan di direktori build, dengan kunci hash fungsi, tipe dan versi
  compiler, lalu dipakai ulang saat rebuild, supaya `hex dev` tetap cepat.
  Test: proyek 100.000 baris dari T80, build kedua lebih cepat, dan hasil
  dari cache sama dengan hasil tanpa cache.
  - **Tempat (D69):** `target/cache/<nama binary>` di akar program, yaitu
    direktori paket atau direktori file yang dibangun. Dipakai oleh `hex
    build`, `hex dev` dan `hex test` (`<paket>-test`). `--release` (LLVM)
    tidak memakainya.
  - **Kunci:** dihitung oleh fitur `incremental-cache` Cranelift dari CLIF
    fungsi setelah monomorphization (jadi tipenya juga), ISA dan
    flag-nya, serta versi Cranelift. Header file menyimpan versi `hex`.
    Kunci tidak bergantung pada nomor fungsi, string atau global, jadi
    perubahan di tempat lain tidak membatalkannya.
  - **Isi:** hanya fungsi yang dipakai build terakhir, jadi ukurannya
    mengikuti program. File ditulis ulang lewat rename; file rusak atau
    dari versi lain dianggap kosong. Gagal menulis cache hanya
    memunculkan peringatan.
  - **Hasil sama:** objek dari cache identik byte demi byte dengan objek
    tanpa cache. Ini dicek untuk semua contoh M1 dan untuk proyek 100.000
    baris (binary-nya juga).
  - **Waktu proyek 100.000 baris:** build dari awal sekitar 7 detik.
    Kompilasi Cranelift memakan 3,5 detik dari itu, dan itulah yang
    di-cache. Sisanya check dan lower (2,4 detik) serta terjemahan ke
    CLIF (0,7 detik), yang tetap jalan di setiap build. Rebuild memakan
    sekitar 3,4 detik.
  - **Suite:** `compile.hex.ms` menghapus `target/` di setiap run, jadi
    tetap build dari awal. `rebuild.hex.ms` baru: build setelah satu
    modul berubah, lawan Go yang mengompilasi ulang paketnya.
  - **Linux:** arm64 dan x86-64 lolos (kedua run e2e, contoh, statistik
    T80 lewat LLVM). Di run x86-64 pertama, `values_no_other_task_holds_
    change_in_place` (T85) gagal sekali dengan `unshared=88` (batasnya
    101). Test itu lolos 6 dari 6 kali saat dijalankan sendiri, dan lolos
    lagi di run penuh berikutnya. Hitungannya bergantung pada urutan task
    di bawah load emulasi; cache tidak terlibat (direktori test baru).
  - **Belum:** verifier Cranelift (`enable_verifier`, default menyala)
    memakan sekitar 40% waktu kompilasi saat cache kosong. Mematikannya
    di build debug bisa dibahas nanti.

### F6. Penutup

- [x] **T96: Penerimaan M3** (D62). Penerimaan M1 dan M2 lolos di kedua
  backend, macOS dan Linux. Suite dan penjaganya jalan. `docs/bench/m3.md`
  berisi angka akhir dan usulan target baru untuk Performance plan; spec
  diperbarui oleh pemiliknya. Perbarui `README.md` dan bagian milestone di
  `CLAUDE.md` menjadi M4.
  Catatan:
  - **Penerimaan M1:** kelima `examples/m1` keluar seperti tabel M1 dengan
    Cranelift dan LLVM, dengan `HEX_LEAK_CHECK=1` tanpa kebocoran. `hex
    fmt` tidak mengubah `examples/m1`. Baris `todo-api` yang lebih dari 80
    kolom tetap dipecah, sesuai D18.
  - **Penerimaan M2:** di run release (T94), `m2_acceptance_todo_api` kini
    membangun `todo-api` dengan `hex build --release` dan menjalankan
    binary-nya langsung, karena `hex dev` selalu memakai Cranelift.
    Ke-13 request tabel, log request (snapshot yang sama), SIGTERM dengan
    exit 0 tanpa leak, dan `hex test` lolos di kedua backend.
  - **Bug yang ditemukan:** `values_no_other_task_holds_change_in_place`
    (T85) dua kali gagal di x86-64 (`unshared` 88 dan 65, batasnya 101).
    Penyebabnya, `hex_channel_send_object` meminjam nilainya. Pengirim
    masih memegang referensinya sampai `send` selesai, jadi penerima yang
    sudah bangun di worker lain melihat count 2 dan menyalin array itu.
    Sekarang send mengambil alih nilainya (`TAKES_OVER_LAST` di `ir.rs`):
    `value` di `Channel.send` menjadi owned, dan referensi pemanggil
    dilepas di runtime sebelum nilai dibagi. Program channel test itu:
    `atomic_dec` 304 → 204, inc dan dec lain tetap, tanpa leak. Test unit
    baru: nilai yang diterima itu unik.
  - **macOS:** `cargo test` (kedua run e2e) dan clippy lolos.
  - **Penjaga:** run sebelum perbaikan lolos. Run setelahnya (load 25)
    menandai `http.plaintext.256.hex.rps` di kedua run (rasio −7,6%), dan
    kompilasi hanya sekali. Section `__hexcode` server benchmark yang
    dibangun compiler lama dan baru identik, dan server itu tidak memakai
    `Channel`, jadi angka itu noise. Baseline tidak diperbarui.
  - **Linux:** arm64 dan x86-64 lolos penuh setelah perbaikan: kedua run
    e2e (89 test, termasuk test T85 tadi), contoh M1, dan statistik T80
    lewat LLVM.
  - **Untuk pemilik spec:** target baru di Performance plan (usulan di
    `docs/bench/m3.md`), ditambah perubahan D60, D63 dan D65 yang masih
    menunggu.

## Belum di M3

- **Bahasa:** trait dan `impl` buatan pengguna (M4).
- **Web:** klien HTTP, TLS, HTTP/2 dan cross-compile (M5).
- **Prioritas 2 di Performance plan yang tidak ada di roadmap M3:** biased
  reference counting, closure inlining, data layout (string pendek inline,
  array record datar, `Map` B-tree), dan `hex prof` (M5). Bisa ditarik ke
  M3 kalau suite T80 menunjukkan perlu.
- **Prioritas 3:** check elimination dan thread-per-core.
- **`Json.parse` di runtime:** dibawa ke `docs/plan-m4.md`. Parse adalah
  sisa terbesar dari selisih JSON 5,5× dengan Rust (diukur setelah T96).
