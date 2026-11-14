# Rencana M4: ekosistem

**Status: aktif** (disetujui 2026-11-11; keputusan D70–D76). Rencana M3
ada di `docs/plan-m3.md`.

Sumber:

- `CLAUDE.md` dan `docs/roadmap.md` (M4);
- reference §8 (Traits) dan §13 (Programs and packages, Native code from
  Rust);
- overview (Compiler, performance and tooling);
- stdlib §7 (Testing: `example`) dan §8 (Official packages);
- `docs/bench/m3.md`.

## Titik awal

- **Trait:** parser sudah mengenal `trait`, `impl` dan `where`. Type
  checker menolak trait dan `impl` buatan pengguna dengan pesan "planned
  for M4". `where` hanya menerima trait bawaan (Eq, Ord, Hash, Show, Num).
  `@noShow` dan `@noEq` ditolak sebagai "planned for a later milestone".
- **Paket:** `hex.toml` diurai parser kecil sendiri (D45).
  `[dependencies]` dan `[native]` menjadi error "planned for M4" (D45,
  D54). Akar modul adalah `src/`.
- **Rust:** belum ada crate untuk pengguna; runtime hanya bisa dipanggil
  dari kode Hex sendiri.
- **Editor:** `hex lsp` (D53) punya hover, definisi, definisi tipe,
  referensi, outline, format dan diagnostik, untuk satu file yang terbuka
  dan modul di sebelahnya. Komentar `///` belum menempel ke item, `hex
  doc` belum ada, dan fungsi `example` belum dijalankan `hex test`.

## Kapan M4 selesai

M4 selesai kalau:

- semua yang ada di roadmap M4 sudah dibuat: trait dan `impl` buatan
  pengguna, `hex add` dengan registry dan lockfile, jembatan Rust untuk
  pengguna, LSP lengkap (lihat T114–T115), dan `hex doc`;
- paket contoh `examples/m4/` jalan persis seperti ditulis (T116), dengan
  kedua backend, di macOS dan Linux;
- penerimaan M1, M2 dan M3 tetap lolos, dan penjaga regresi (T81) tidak
  menemukan regresi.

Penomoran tugas melanjutkan M3 (T97 dan seterusnya).

## Cara kerja

Sama dengan M3, ditambah:

- **Sintaks baru ikut tooling.** Setiap fitur bahasa baru juga jalan di
  `hex fmt` (idempoten) dan `hex lsp` (hover, definisi, diagnostik) di
  tugas yang sama.
- **Pesan error lebih dulu.** Error trait, coherence, versi dan registry
  ditulis seperti pesan yang sudah ada: menunjuk baris dan menyarankan
  perbaikan, dengan snapshot.
- **Tanpa jaringan di test.** Registry di test berupa direktori lokal
  (D72). Test tidak boleh bergantung pada internet.
- **Dependency besar ditanyakan dulu.** Yang sudah disetujui: crate proc
  macro (D74) dan `sonic-rs` (D76). Klien HTTP tidak dipakai (D72).

## Keputusan

Sudah diputuskan (lihat `docs/decisions/m4.md`):

| Keputusan | Isi | Tugas |
| --- | --- | --- |
| D70 | Anggota trait dipanggil lewat nama trait: `Describe.describe(p)`, `p->Describe.describe` | T100 |
| D71 | `impl` generik boleh, dengan `where`; anggota trait tanpa isi bawaan | T98–T101 |
| D72 | Registry statis (indeks dan arsip, dari direktori lokal atau HTTPS lewat `curl` dan `tar`), dependency `path`, `hex publish` ke registry lokal | T103–T106 |
| D73 | Modul dependency bernama segmen terakhir (`hex/postgres` menjadi `Postgres`); bentrokan adalah error, dengan `as` | T103 |
| D74 | Kode native dari sumber lewat `cargo`; `syn`, `quote`, `proc-macro2` disetujui; binary jadi di M5, `Bytes` ditunda | T107–T110 |
| D75 | `hex doc` menulis HTML statis di `target/doc/` | T113 |
| D76 | `Json.parse` di runtime lewat `sonic-rs`; parser Hex hanya untuk pesan error | T97 |

Diputuskan di tugasnya, dengan pertanyaan kalau perlu:

- format persis `hex.lock` dan indeks registry;
- tata letak C ABI antara `hex-ffi` dan runtime;
- daftar persis code action di LSP.

## Arsitektur M4

```
hex-syntax
  doc       komentar /// yang menempel ke item
hex-types
  traits    deklarasi, impl, coherence, bound where
hex-codegen
  lower     anggota trait diselesaikan ke impl-nya saat monomorphization
hex-cli
  deps      dependency, resolusi versi, hex.lock, cache unduhan
  registry  indeks dan arsip paket; hex add, hex publish (D72)
  native    cargo build untuk [native], binding src/native.hex
  doc       hex doc (D75)
hex-ffi     crate untuk pengguna: #[export], #[hex::record], #[hex::variant],
            #[hex::opaque]; proc macro di hex-ffi-macros (D74)
hex-runtime
  ffi       panggilan dari Rust: konversi nilai, panic di batas, pool blocking
hex-lsp     completion, signature help, rename, workspace symbol,
            code action, inlay hint
```

## Tugas

### F0. Dibawa dari M3

- [x] **T97: `Json.parse` di runtime** (D76; Performance plan: JSON parse
  dan print, data layout).
  - **Kenapa.** JSON masih sekitar 5,5× Rust (`docs/bench/m3.md`), dan
    hampir seluruh selisihnya ada di parse. Diukur setelah T96, 5000
    record, 20 putaran, `--release`, M3 Pro dengan load 7–13:
    - parse + print 745 ms (Rust `serde_json` 134 ms);
    - parse saja 690 ms, sekitar 34 ms per putaran (Rust sekitar 5 ms);
    - print saja kurang dari 100 ms (sudah di runtime sejak T91, setara
      Rust);
    - `String.chars` seluruh file 17 ms.
  - **Ke mana waktunya pergi.** Parser `lib/std/json.hex` ditulis di Hex
    dan mengalokasikan sekitar 940 ribu objek, 43 MB, per putaran, untuk
    input 0,9 MB. Itu sekitar 9 alokasi per nilai JSON:
    - `result<(node, int), problem>` di setiap langkah parser;
    - tuple `(string, node)` untuk setiap field objek, dalam array yang
      tumbuh lewat `push`;
    - string sementara untuk setiap angka (`piece`, lalu `Int.parse`);
    - `word->String.chars` untuk setiap `true`, `false` dan `null`.
  - **Rencana (D76).**
    - `Json.parse` memanggil fungsi runtime, seperti `Json.print`
      (`hex_json_print`, T91).
    - Fungsi itu mem-parse dengan `sonic-rs`, lewat `Visitor` serde yang
      langsung membangun `node` dengan tata letak yang sudah dipakai
      `hex_json_print`. Tidak ada `sonic_rs::Value` perantara.
    - Satu alokasi per nilai JSON. Angka `int` kalau muat, selain itu
      `float` (D48). Batas kedalaman 128.
    - Kalau `sonic-rs` menolak input, parser Hex yang sekarang dijalankan
      ulang untuk mendapatkan baris, kolom dan teks error D48 yang sama
      persis. Jadi parser lama tetap ada, tetapi hanya dipakai di jalur
      error.
    - Waktu dicatat terpisah untuk pemindaian dan pembangunan `node`, dan
      ukuran binary dicatat sebelum dan sesudahnya.
  - **Test.**
    - Semua test `Json` yang ada tetap lolos tanpa mengubah snapshot,
      termasuk pesan error dan `@deriving(json)`.
    - Test baru: hasil `sonic-rs` sama dengan parser Hex untuk
      `bench/json` dan kasus-kasus tepi (escape `\u`, surrogate pair dan
      surrogate tunggal, angka besar dan di luar `i64`, `-0`, kunci ganda,
      kedalaman 128 dan 129).
    - Input yang ditolak salah satu parser juga ditolak yang lain, dengan
      pesan error yang sama.
    - Penerimaan M2 (`todo-api`) tetap lolos.
  - **Target.**
    - JSON dalam 2× Rust, di bawah usulan 3× di `docs/bench/m3.md`;
    - alokasi per putaran sekitar satu per nilai;
    - `json.hex.*` di baseline diperbarui;
    - HTTP JSON diukur lagi, karena `Http.Request.json` memakai
      `Json.parse`.

  - **Catatan hasil.**
    - **Builder:** `hex_json_parse` (runtime) memakai `Visitor` serde dari
      `sonic-rs`, yang membangun `node` dan tuple anggota dengan drop
      function dari compiler (`drop([obj])` dan `drop([obj, obj])`, lewat
      intrinsic `Json.parseFast`). `Json.parsed()` memberi tahu apakah
      teks terbaca.
    - **Fallback ke parser Hex** untuk tiga hal:
      - error: pesan D48 tetap sama persis;
      - nol negatif: `sonic-rs` memberi `-0`, `-0.0` dan `-0e5` sebagai
        `0.0`. Kalau parse bertemu float nol, teks dipindai untuk mencari
        nol negatif;
      - stack task yang tinggal kurang dari 64 KB: `sonic-rs` berekursi di
        stack task, dan build tanpa optimasi memakan lebih dari 16 KB per
        level. `task::stack_room` mengeceknya di setiap level.
    - **Kesamaan:**
      - 89 kasus tepi memberi baris yang sama persis dengan parser lama
        (dicek dengan compiler sebelum T97, lalu dikunci snapshot);
      - 600 input acak: yang dibaca `sonic-rs` dicetak sama dengan hasil
        parser Hex untuk `[input,-0]`;
      - print seluruh data benchmark sama byte demi byte.
    - **Link:** `-dead_strip` (macOS) dan `--gc-sections` (Linux).
      Runtime adalah satu object file, jadi tanpa flag itu seluruh
      `sonic-rs` ikut masuk ke setiap program.
    - **Angka:** lihat `docs/bench/m4.md`.
    - **Pemeriksaan:**
      - macOS: `cargo test` (kedua run e2e, 90 test) dan clippy lolos;
      - Linux arm64 dan x86-64: lolos penuh;
      - baseline statistik macOS dan kedua Linux diperbarui dengan
        `--stats-only --update`, dan baris JSON baseline waktu macOS
        diperbarui.

### F1. Trait dan `impl` (reference §8)

- [x] **T98: Deklarasi trait** (D71).
  - **Bentuk:** `trait Name<'a> = { let member: type }`, dengan `self`
    sebagai tipe yang mengimplementasikan. `self` hanya boleh di dalam
    trait. Trait adalah item modul dan bisa `pub`.
  - **Dicek:**
    - nama anggota unik, dan tipenya valid;
    - setiap anggota memakai `self`;
    - nama trait tidak bentrok dengan trait bawaan.
  - **Test:** snapshot error untuk setiap aturan, dan pesan "planned for
    M4" hilang.
  - **Catatan hasil.**
    - **Resolver:** trait menjadi `DefKind::Trait`, dengan anggota seperti
      modul (`Resolution::modules`), supaya `Describe.describe` nanti
      ditemukan lewat path biasa (D70). `Resolution::traits` mencatat
      parameter, `self` dan anggotanya.
    - **`self`:** variabel tipe milik trait. Di dalam `impl`, `self`
      dibiarkan dulu untuk T99. Di tempat lain, `self` adalah error.
    - **Anggota:** setiap anggota mendapat tipe yang generik dalam `self`
      dan parameter trait, seperti deklarasi tanpa isi. Variabel tipe lain
      (`'b`) ditolak, karena D71 tidak memberi anggota generik.
    - **Error:**
      - nama trait bawaan (Eq, Ord, Hash, Show, Num, Iterable, From);
      - anggota yang dideklarasikan dua kali;
      - anggota tanpa `self`;
      - trait atau modul bernama sama di satu modul;
      - `self` di luar trait.
    - **Sementara:** memanggil anggota trait dan memakai trait buatan
      sendiri di `where` memberi pesan "not supported yet", sampai T99 dan
      T100.
    - **Tooling:**
      - `hex fmt` sudah benar dan idempoten (snapshot);
      - di LSP, hover anggota menampilkan `self => option<'a>`;
      - outline menampilkan trait beserta anggotanya.
- [x] **T99: `impl` dan coherence** (reference §8, D71).
  - **Bentuk:** `impl Trait for type = { let member = ... }`. Setiap
    anggota wajib ada, tidak ada anggota tambahan, dan tipenya sama
    dengan deklarasi setelah `self` diganti.
  - **Coherence:**
    - paling banyak satu `impl` per trait dan tipe di seluruh program,
      termasuk dependency;
    - `impl` hanya boleh di modul trait atau modul tipe.
  - **`impl` generik** sesuai D71: `impl Iterable<'a> for stack<'a>`,
    dengan `where` untuk parameter tipe.
  - **Test:** error untuk anggota yang kurang, tipe yang salah, `impl`
    ganda, `impl` di modul ketiga, dan `impl` generik yang bound-nya
    kurang.
  - **Catatan hasil.**
    - **Parser:** `impl Trait for t<'a> where 'a: Show = { ... }`, dengan
      `bounds` baru di AST, printer AST dan `hex fmt`.
    - **Resolver:**
      - trait di `impl` dicari seperti modul. Ada error "cannot find
        trait" (dengan saran) dan "is a module, not a trait"; nama trait
        bawaan dibiarkan untuk T101;
      - `self` di `impl` punya definisinya sendiri;
      - semua anggota `impl` berbagi variabel tipe dari tipe target;
      - `Resolution::enclosing` mencatat modul tempat setiap tipe dan
        trait dideklarasikan.
    - **`self` sebagai variabel:** sejak T99, `self` (dan setiap nama yang
      menunjuk ke variabel tipe) menjadi variabel rigid di checker. Di
      T98, `self` menjadi tipe bernama. Tanpa perbaikan ini `self` tidak
      bisa disubstitusi.
    - **Checker:**
      - trait dicek lebih dulu di setiap daftar item, supaya `impl` di
        atas trait-nya tetap tahu trait itu;
      - `Checked::traits` menyimpan tipe setiap anggota, dengan `self` dan
        parameter sebagai variabel;
      - setiap anggota `impl` diperiksa terhadap tipe itu setelah
        substitusi, dan tipe yang diharapkan juga menjadi petunjuk
        inferensi (`p => p.x` tahu `p` adalah `point`);
      - `Checked::impls` mencatat setiap `impl` dan binding-nya untuk
        T100.
    - **Error:**
      - anggota yang kurang, beserta tipe yang diharapkan;
      - anggota yang bukan milik trait, atau yang didefinisikan dua kali;
      - `let rec` dan pola yang bukan nama;
      - jumlah argumen tipe trait yang salah;
      - bound yang kurang di `impl` generik ("add `where 'a: Show` after
        the type of the `impl`");
      - variabel `where` yang tidak ada di tipe;
      - `impl` untuk trait bawaan masih "not supported yet" sampai T101.
    - **Coherence:**
      - `impl` harus berada di modul (file atau `module` inline) milik
        trait atau milik tipe kepalanya;
      - untuk tipe bawaan, hanya di modul trait;
      - dua `impl` satu trait dilarang kalau tipenya bisa sama, dengan
        variabel dianggap tipe apa pun. Ini dicek di seluruh program,
        juga antar-file;
      - `array<int>` dan `array<string>` boleh punya `impl` masing-masing.
    - **Belum:** anggota `impl` belum menghasilkan kode, karena belum ada
      yang memanggilnya (T100).
- [x] **T100: Memanggil anggota trait dan bound `where`** (D70).
  - **Pemanggilan:** anggota dipanggil dengan sintaks D70, dan `where 'a:
    Trait` berlaku untuk trait buatan pengguna. Generalisasi menyimpulkan
    bound, seperti untuk trait bawaan sekarang.
  - **Codegen:** monomorphization memilih `impl` saat lowering, jadi
    panggilan trait adalah panggilan langsung (reference §8: "costs the
    same as a direct call").
  - **Error:** tipe tanpa `impl` memberi error di tempat pemakaian, yang
    menyebut tipe dan trait-nya dan menyarankan `impl`.
  - **Test:**
    - e2e di kedua backend;
    - snapshot IR: panggilan lewat trait sama dengan panggilan langsung ke
      fungsi `impl`-nya;
    - cache monomorphization (T95) tetap benar setelah `impl` berubah.
  - **Catatan hasil.**
    - **Obligasi:**
      - setiap variabel tipe di `Subst` membawa trait buatan sendiri yang
        dibutuhkannya, beserta argumen trait-nya, seperti `Traits` untuk
        trait bawaan;
      - ikut di-generalize dan di-instantiate lewat `Scheme::declared`;
      - setiap anggota trait membawa "`self`: Trait<params>".
    - **Saat terikat:**
      - variabel rigid harus punya bound itu di `where`;
      - tipe lain membutuhkan satu kepala `impl` (`Subst::impls`) yang
        menutupinya. Kepala itu di-instantiate dan diunifikasi, sehingga
        bound `where` milik `impl` berlaku untuk bagian-bagian tipenya,
        dan argumen trait mengikuti `impl`;
      - satu tipe punya satu `impl` per trait (coherence), jadi tipe
        menentukan argumennya;
      - tanpa `impl`, hasilnya error "`string` does not implement
        `Describe`" dengan saran `impl`;
      - lebih dari satu `impl` yang mungkin memberi error "cannot tell
        which `impl`".
    - **Pra-langkah:** kepala `impl` didaftarkan sebelum isi item lain
      dicek, jadi kode di atas sebuah `impl` tetap bisa memakainya.
    - **Inferensi:** fungsi tanpa anotasi mendapat bound yang
      disimpulkan (`'a => string where 'a: Describe`). Printer skema
      mencetak bound trait buatan sendiri, juga di hover.
    - **`where`:**
      - nama trait di `where` kini diselesaikan oleh resolver, dengan
        saran yang juga menyebut trait bawaan;
      - `where 'a: Container` belum bisa menulis argumen trait. Argumennya
        menjadi variabel anotasi baru, jadi fungsi generik belum bisa
        menghubungkan argumen trait ke tipe lain di signature-nya. Dengan
        inferensi, hal ini sudah bisa.
    - **Lowering:**
      - anggota `impl` diberi nama `Describe[point].describe` dan masuk ke
        `bodies`;
      - di tiga titik pengambilan fungsi (panggilan, panggilan berlabel,
        dan nilai fungsi), `through_trait` memilih anggota `impl` yang
        menutupi tipe `self` di titik itu;
      - snapshot IR membuktikan panggilan lewat trait sama dengan
        panggilan langsung.
    - **Test:** snapshot checker untuk panggilan dan error-nya, snapshot
      IR, e2e di kedua backend (termasuk `Array.map(Describe.describe)` dan
      leak check), serta rebuild dengan cache setelah isi `impl` berubah.
    - **Penjaga:** dengan load 12–29, penjaga menandai HTTP plaintext 64
      koneksi (rasio −6%) di kedua run. Binary server benchmark buatan
      compiler sebelum dan sesudah T100 identik byte demi byte, jadi angka
      itu noise. Baseline tidak diubah. Linux tidak dijalankan, karena
      runtime tidak berubah.
- [x] **T101: `impl` untuk trait bawaan** (reference §8, tabel trait).
  - **Eq, Ord, Hash, Show:** `impl` menggantikan versi struktural di
    semua tempat: `==` dan `compare`, kode turunan tipe yang memuatnya,
    kunci `Map` dan `HashMap`, interpolasi `${}`, `Console.log`, dan diff
    `Test.equal`.
  - **Num:** operator aritmetika untuk tipe pengguna.
  - **Iterable:** `for x in` untuk koleksi pengguna.
  - **From:** konversi `?`. Coherence dengan `@deriving(from)`: keduanya
    untuk pasangan tipe yang sama adalah error `impl` ganda.
  - **Test:** e2e untuk setiap trait, termasuk penggantian di dalam
    record dan variant, dan statistik `HEX_STATS` yang sama dengan
    fungsi tulisan tangan.
  - **Catatan hasil** (D77, D78).
    - **Deklarasi:** ketujuh trait bawaan kini dideklarasikan di
      `lib/std/prelude.hex`, dengan anggota D77. Resolver memasukkannya ke
      scope prelude, jadi `impl Show`, `where 'a: Show` dan `Show.show`
      menemukannya seperti trait buatan sendiri.
    - **Checker:**
      - `Eq`, `Ord`, `Hash`, `Show` dan `Num` tetap memakai obligasi
        `Traits`. `impl`-nya didaftarkan di `Subst::builtin_impls`;
      - saat tipe bernama harus punya trait, `impl`-nya dipakai lebih
        dulu (di-instantiate, jadi bound `where`-nya berlaku untuk isinya),
        lalu sisanya struktural;
      - D78: tipe dengan `impl Eq` sendiri tidak punya `Ord` dan `Hash`
        struktural. Pesan error menyarankan `impl`-nya;
      - `Iterable` dan `From` memakai obligasi trait buatan (T100).
        `From` boleh punya satu `impl` per tipe argumen: coherence dan
        pemilihan `impl` ikut membandingkan argumen trait;
      - `impl From` dan `@deriving(from)` untuk pasangan yang sama adalah
        error;
      - `Iterable` dan `From` tidak bisa ditulis di `where`, karena
        argumennya tidak bisa ditulis di sana (T100);
      - pesan baru: `impl` untuk trait dan tipe bawaan ("wrap it in a type
        of your own"), saran `impl Num`, `impl Iterable`, dan `impl Eq`
        untuk tipe yang memuat fungsi.
    - **Lowering:**
      - `equal`, `ordering`, `hash_value` dan `show` (titik masuk semua
        pemakaian struktural) memanggil anggota `impl` kalau tipenya punya;
        `==`, `<`, `+`, unary `-`, `for` dan `?` juga;
      - di kode biasa, panggilan itu langsung. Snapshot IR membuktikan
        `a + b == b` sama dengan panggilan fungsi biasa;
      - fungsi turunan (yang menghitung reference sendiri) memanggilnya
        lewat pembungkus `eq[money]` dengan `borrow call`. Sesudah
        inferensi mode (T82), rc memberi `inc` hanya untuk parameter yang
        owned, jadi mode anggota `impl` tidak dipaksa owned;
      - analisis escape (T86) menganggap argumen fungsi turunan yang
        menjangkau anggota `impl` bisa keluar, karena kode pengguna bisa
        menyimpannya;
      - hasil `compare` dari `impl` dinormalisasi ke -1, 0, 1 (D12), dan
        hasil `hash` dicampur seperti `int` supaya tidak negatif (D40).
        `Ord.compare` dan `Hash.hash` sama dengan `compare` dan `hash`;
      - anggota yang diikat ke nilai lain (`let toArray = walk`) mendapat
        fungsi penerus yang memanggil nilai itu;
      - di file milik tipe `opaque`, operasi langsung memakai
        representasinya, seperti checker (D29). Tanpa ini, `let add = (a,
        b) => a + b` memanggil dirinya sendiri.
    - **Test:**
      - snapshot checker untuk `impl` yang benar dan error-nya;
      - snapshot IR untuk operator lewat `impl`;
      - e2e di kedua backend tanpa leak: Eq, Ord, Hash dan Show di dalam
        tuple, array, record, variant, `Map` dan `HashMap`, Num juga
        lewat fungsi generik, Iterable dengan `continue` dan `return`, From
        dengan dua tipe error, tipe `opaque` berbasis `int`, dan
        `Test.equal`;
      - statistik `HEX_STATS` program dengan operator lewat `impl` sama
        persis dengan versi fungsi tulisan tangan.
- [x] **T102: `@noShow` dan `@noEq`** (reference §8).
  - **`@noShow`:** tipe dicetak `<hidden>`, juga di dalam tipe lain.
    `impl Show` menggantikan teks itu.
  - **`@noEq`:** menghapus Eq, Ord dan Hash. Pemakaiannya, termasuk
    sebagai kunci `Map` atau lewat tipe yang memuatnya, menjadi error
    yang jelas. `impl` bisa mengembalikan trait yang dihapus.
  - Alias transparan ditolak, karena ia bukan tipe sendiri: pakai
    record, variant, atau `opaque`.
  - **Test:** snapshot error dan e2e.
  - **Catatan hasil.**
    - **Atribut:** `@noShow` dan `@noEq` tanpa argumen, pada item `type`.
      Keduanya disimpan di `TypeDecl` (`no_show`, `no_eq`). Alias
      transparan (bukan `opaque`) ditolak: "`@noEq` needs a type of its
      own", dengan saran record, variant, atau `opaque type`. Atribut
      tidak menempel pada alias itu. Dengan tanda kurung: "`@noShow`
      takes no arguments". Pada `let` atau field: "`@noShow` belongs on
      a type". Bantuan atribut yang tidak dikenal kini menyebut keduanya.
    - **`@noEq`, checker:** `mark_no_eq` bekerja seperti
      `mark_incomparable`. Mulanya tipe yang membawa atribut, lalu setiap
      tipe yang badannya memuatnya: field record, payload variant, record
      inline lewat id konstruktor, badan alias, dan argumen tipe.
      Hasilnya `Subst::no_eq`. Tipe di sana hanya punya `Show` struktural,
      di lengan yang sama dengan tipe yang memuat fungsi. `satisfy` tidak
      membuka alias `opaque` yang ada di himpunan itu, juga di filenya
      sendiri, jadi trait representasinya (misalnya `string`) tidak kembali.
      `through_impls` tetap lebih dulu, jadi `impl Eq`, `Ord` atau `Hash`
      mengembalikan trait itu. D78 tidak berubah: `impl Eq` tidak
      mengembalikan `Ord` dan `Hash`; errornya pesan D78, bukan pesan
      `@noEq`. `@noShow` tidak menghapus `Eq`.
    - **Error `@noEq`:**
      - tipe yang sendiri beratribut: "`key` has `@noEq`, so it cannot be
        compared or hashed", dengan saran `impl Eq for key`;
      - tipe yang memuatnya (`user`, `bag`, variant, record inline):
        "`user` holds `key`, which has `@noEq`";
      - `array`, tuple, `option` dan generik seperti `box<key>`: "it
        contains `key`", dan bantuan yang sama pada `key`. Kunci `Map`
        butuh `Ord`, kunci `HashMap` butuh `Hash` dan `Eq`; keduanya lewat
        jalur ini.
    - **`@noShow`, lowering:** `is_hidden` mengikuti tipe bernama dan
      aliasnya, termasuk `opaque`, dan berhenti di `no_show`. `show`
      (`Console.log`, interpolasi) mencoba `impl Show` lebih dulu, lalu
      memakai konstanta `<hidden>`. `show_into` (di dalam record, variant,
      array, tuple dan `option`) mencoba `impl` lebih dulu, lalu menulis
      `<hidden>` ke buffer. Jadi field atau payload tercetak `<hidden>`,
      dan `impl Show` pada tipe itu menggantikan teksnya juga di dalam
      nilai lain. Tipe `@noEq` tetap memakai `Show` struktural.
    - **Test:**
      - snapshot `opt_outs_keep_show`: `@noShow` tetap punya `Show` dan
        `Eq`, `impl Show` dan `impl Eq` diterima, `?` mengonversi error
        yang disembunyikan;
      - snapshot `opt_out_errors` untuk aturan di atas;
      - e2e di kedua backend, dengan leak check: `<hidden>` di dalam
        record, array, tuple, `option` dan variant; alias `opaque` dari
        `string` tetap tersembunyi; `impl Show` menggantikan teks di
        tingkat atas, di dalam record, dan di interpolasi; dua nilai
        berbeda tetap dibandingkan; `impl Eq` pada record `@noEq`;
      - snapshot IR `derived_eq_ord_and_show` tidak berubah.
    - **Pemeriksaan:**
      - macOS: suite `hex-types` dan `hex-codegen`, e2e program baru di
        Cranelift dan LLVM `--release`, dan clippy lolos. Suite e2e
        Cranelift lolos; satu tes penerimaan M2 gagal karena tidak
        menemukan proses anak `hex dev`, lalu lolos saat dijalankan ulang;
      - penjaga `--stats-only` tidak menemukan regresi. Baseline tidak
        diubah. Linux tidak dijalankan, karena runtime tidak berubah.

### F2. Paket dan registry (reference §13, overview: `hex add`)

- [x] **T103: Dependency dan nama modulnya** (D72, D73).
  - **`[dependencies]` di `hex.toml`:** versi dari registry, dan `path`
    untuk pengembangan lokal (D72).
  - **Modul:** modul dependency masuk dengan nama D73. Hanya item `pub`
    yang terlihat. Bentrokan nama dengan modul lokal adalah error.
  - **Build:** `hex build`, `hex dev`, `hex test` dan `hex lsp` membaca
    dependency. `hex dev` juga mengawasi dependency `path`.
  - **Test:** paket dengan dua dependency `path` yang saling bergantung,
    error siklus, dan error bentrokan nama.
  - **Catatan hasil.**
    - **`hex.toml`:** `left = { path = "../left" }`, dan `as = "Other"`
      untuk memilih nama modul. `"hex/postgres" = "2.3"` diurai, lalu
      ditolak: registry belum ada (T104), dengan saran `path`.
      `[dependencies.foo]` bukan bentuknya. Parser tetap subset kecil
      (D45), sekarang di `hex-types::manifest`.
    - **Nama:** segmen terakhir, `-` dan `_` menjadi batas kata
      (`hex/postgres` adalah `Postgres`, `todo-api` adalah `TodoApi`).
      Nama modul stdlib ditolak. `as` harus sudah berbentuk nama modul.
    - **Muatan:** `mounts` mengikuti `path` dari direktori paket yang
      menulisnya. Paket yang sama (path kanonik) dimuat sekali, jadi
      graf berlian berbagi satu id paket. Siklus menyebut rantai
      namanya. Tiap dependency mendapat id paket mulai dari 1; program
      yang dibangun adalah 0.
    - **Modul:** `PackageLoader` memasang `src/` dependency di bawah
      nama modulnya. `src/pool.hex` adalah `Postgres.Pool`; `Postgres`
      sendiri direktori modul. File di dalam dependency yang menyebut
      `Answer` mencari `Right.Answer` dulu, supaya modul sepaket tetap
      ketemu tanpa mengulang nama mount.
    - **Visibilitas:** `pub` terlihat oleh paket lain. `pub(package)`
      hanya di id paket yang sama. Tanpa `pub` tetap di filenya.
      `pub(package)` yang dipakai dari luar menyarankan `pub`.
    - **Perintah:** `hex build`, `hex dev`, `hex test` dan `hex lsp`
      memakai muatan yang sama. `hex dev` mengawasi `src/` tiap
      dependency `path`. Argumen file tetap tidak membaca `hex.toml`.
    - **Test:** dua paket `path` yang salah satunya bergantung pada yang
      lain, lolos di build dan `hex test`, dengan leak check; item
      privat dan `pub(package)` tidak terlihat dari luar; siklus;
      bentrokan dengan `src/right.hex`, lalu `as` menghindarinya;
      `hex dev` membangun ulang saat file dependency berubah.
    - **Pemeriksaan:** suite `hex-types`, tes paket dan suite e2e
      Cranelift lolos. Satu tes penerimaan M2 gagal karena tidak
      menemukan proses anak `hex dev`, lalu lolos saat dijalankan ulang.
      Clippy pada `hex-types`, `hex-cli` dan `hex-lsp` lolos. Runtime
      tidak berubah, jadi penjaga statistik dan Linux tidak dijalankan.
- [x] **T104: Registry dan unduhan** (D72).
  - **Format registry:** indeks per paket (versi, checksum sha256,
    dependency) dan satu arsip per versi.
  - **Sumber:** registry lokal (direktori) dan registry jarak jauh (D72).
  - **Cache unduhan:** satu cache per pengguna yang tidak pernah diubah
    setelah ditulis. Checksum dicek setiap kali.
  - **`hex publish`** (D72) menulis paket ke registry lokal.
  - **Test:** dengan registry lokal; unduhan dengan checksum yang salah
    adalah error.
  - **Catatan hasil.**
    - **Bentuk:** `<registry>/<id>/index.toml` dan
      `<id>/<versi>.tar.gz`. Indeks punya satu seksi per versi persis
      `x.y.z`: `checksum` sha256 dan `dependencies` berupa
      `nama@versi` yang dipisah spasi. Arsip berisi `hex.toml` dan
      `src/` di akarnya. `"2.3"` belum berarti rentang; itu T105.
      Kalau versi itu tidak ada di indeks, error menyebut versi yang
      ada.
    - **`[registry]`:** `path` direktori, atau `url` `https://` atau
      `file://`. Keduanya sekaligus ditolak. URL diunduh dengan `curl`,
      arsip dibongkar dengan `tar`.
    - **`hex publish --registry <dir> [--name <id>]`:** versi paket
      harus `x.y.z`, dependency harus versi (bukan `path`). `--name`
      adalah id di registry, atau `[package].name` kalau tidak ditulis.
      Checksum yang sama untuk versi itu tidak mengubah apa pun.
      Checksum berbeda ditolak: terbitkan versi baru.
    - **Cache:** `HEX_CACHE`, atau `~/.hex/cache`. Arsip ditulis sekali.
      Setiap build menghitung sha256-nya lagi dan membandingkan dengan
      indeks. Tidak cocok adalah error, dan file cache tidak ditimpa.
      Indeks tidak di-cache, karena versi baru boleh muncul.
    - **Build:** versi di `hex.toml` diunduh lalu dipasang seperti
      dependency `path`. Paket di dalamnya memakai registry program
      yang membangun, bukan `[registry]` yang ikut terarsip.
    - **Test:** terbit `greet` 1.0.0, program memakainya, checksum
      cache yang diubah adalah error dan file itu tetap, indeks yang
      checksum-nya diubah juga error, dan `file://` lewat `curl`
      mengunduh paket yang sama.
    - **Pemeriksaan:** tes paket dan suite `hex-types` lolos, clippy
      pada `hex-types`, `hex-cli` dan `hex-lsp` lolos. Runtime tidak
      berubah, jadi penjaga statistik dan Linux tidak dijalankan.
- [x] **T105: Resolusi versi dan `hex.lock`.**
  - **Versi:** `"2.3"` berarti versi kompatibel terbaru (`>= 2.3.0, <
    3.0.0`), dan ada satu versi per paket di seluruh program.
  - **`hex.lock`:** mencatat versi persis dan checksum. Build memakai
    lock, dan hanya memperbaruinya kalau `hex.toml` berubah.
  - **Konflik:** konflik versi memberi error yang menyebut rantai
    dependency-nya.
  - **Test:** resolusi dengan graf kecil, konflik, dan lock yang tidak
    berubah saat build diulang.
  - **Catatan hasil.**
    - **Syarat:** `2.3` adalah `>= 2.3.0, < 3.0.0` (D72). `0.2` adalah
      `>= 0.2.0, < 0.3.0`, karena rilis `0.y` pecah di minor. `1.2.3`
      tetap versi itu saja. Yang dipilih adalah yang terbaru di antara
      semua syarat untuk paket yang sama. Tidak ada versi yang memenuhi
      semuanya adalah error, dan bantuannya menyebut tiap syarat,
      misalnya paket ini meminta `1.0` dan `extra` 1.0.0 meminta `2.0`.
    - **Satu versi:** syarat dari `hex.toml` dan dari indeks dependency
      digabung. Mengganti versi sebuah paket mengganti syarat yang
      dibawanya, sampai grafnya diam, paling banyak 32 putaran.
    - **`hex.lock`:** di sebelah `hex.toml`. Baris `manifest` adalah
      sha256 isi `hex.toml`. Setiap paket punya seksi dengan `version`
      dan `checksum`. Build yang `hex.toml`-nya tidak berubah memakai
      versi terkunci dan tidak menulis ulang lock, juga kalau registry
      mendapat versi kompatibel yang lebih baru. Checksum lock yang
      tidak sama dengan indeks adalah error, lock tidak diubah. Kalau
      `hex.toml` berubah, versi dihitung lagi dan lock ditulis ulang.
      Paket yang hanya punya dependency `path` tidak mendapat lock.
    - **Test:** `base` 1.0.0, 1.2.0 dan 2.0.0, `extra` 1.0.0 yang
      meminta `base` `1.0`. Program yang meminta keduanya mendapat
      1.2.0. Menerbitkan 1.3.0 tidak mengubah lock maupun program.
      Mengganti syarat menjadi `1.3` mengunci 1.3.0. `tool` yang
      meminta `base` `2.0` bentrok dengan syarat `1.0`.
    - **Pemeriksaan:** tes paket lolos, clippy pada `hex-types`,
      `hex-cli` dan `hex-lsp` lolos. Runtime tidak berubah, jadi
      penjaga statistik dan Linux tidak dijalankan.
- [x] **T106: `hex add`.**
  - **Bentuk:** `hex add hex/postgres`, `hex add name@2.3`, dan `hex add
    --path ../x`. Perintah ini menulis `hex.toml` tanpa mengubah format
    baris lain, lalu `hex.lock`.
  - **Test:** snapshot `hex.toml` sebelum dan sesudahnya, dengan paket
    yang tidak ada, versi yang tidak ada, dan paket yang sudah ada.
  - **Catatan hasil.**
    - **Bentuk:** `hex add greet` menulis syarat kompatibel dari rilis
      terbaru (`1.2` kalau rilisnya `1.2.0`). `hex add greet@1.0` menulis
      syarat itu apa adanya. `hex add --path ../side` memakai nama di
      `hex.toml` paket itu: `side = { path = "../side" }`. Id yang
      mengandung `/` dikutip (`"acme/widget"`).
    - **Penyisipan:** baris lain disalin apa adanya, termasuk komentar
      dan spasi. Kalau `[dependencies]` sudah ada, baris baru diletakkan
      setelah entri terakhir di seksi itu. Kalau belum, seksi ditambahkan
      di akhir file.
    - **Ditolak, file tidak berubah:** paket tidak ada di registry,
      syarat yang tidak cocok dengan versi mana pun, dan dependency yang
      sudah tercantum. Tanpa `[registry]`, `hex add` versi juga ditolak.
    - **Lock:** sesudah `hex.toml` tertulis, resolusi yang sama dengan
      build memperbarui `hex.lock`. Kalau resolusi gagal, `hex.toml`
      dikembalikan.
    - **Test:** snapshot sebelum dan sesudah untuk `greet`,
      `acme/widget@1.0`, dan `--path`; snapshot error untuk paket yang
      sudah ada, paket yang tidak ada, dan `greet@9.9`.
    - **Pemeriksaan:** tes paket lolos, clippy pada `hex-types`,
      `hex-cli` dan `hex-lsp` lolos. Runtime tidak berubah, jadi
      penjaga statistik dan Linux tidak dijalankan.

### F3. Jembatan Rust (reference §13, Native code from Rust)

- [x] **T107: Crate `hex-ffi` dan `#[export]`** (D74).
  - **Proc macro:** membuat fungsi C ABI untuk setiap fungsi yang
    di-export, dengan nilai sesuai tabel §13: `String`, `&str`, `Vec<T>`,
    `Option<T>`, `Result<T, E>` dan angka.
  - **Nama:** `resize_image` menjadi `resizeImage`.
  - **Salinan:** string dan array disalin di batas.
  - **Test:** unit test macro (snapshot kode yang dibuat), dan konversi
    bolak-balik setiap tipe tanpa leak.
  - **Catatan hasil.**
    - **Crate:** `hex-ffi` (`use hex_ffi::export`) dan proc macro
      `hex-ffi-macros` (`syn`, `quote`, `proc-macro2`).
      `#[export(blocking)]` ditolak di sini; pool-nya menyusul di T110.
    - **Nama:** `resize_image` menjadi `resizeImage`. Simbol C-nya
      `hex_export_<crate>_resizeImage`. `<crate>` adalah nama paket
      Cargo; selain huruf dan angka menjadi `_` (`hex-ffi` menjadi
      `hex_ffi`).
    - **ABI:** konvensi C. `String`, `Vec`, `Option`, dan `Result` adalah
      pointer ke header runtime (24 byte, tag `u64`, lalu slot). Angka
      dilewatkan sebagai tipe C-nya, termasuk `i128`. Tag `None` dan `Ok`
      adalah 0, `Some` dan `Error` adalah 1. `None` tidak punya slot.
      Slot lain 8 byte, 16 untuk bilangan 128-bit. Elemen array selebar
      alaminya: `u8` satu byte, `i32` empat, objek delapan, `i128` enam
      belas.
    - **Kepemilikan:** argumen objek dipinjam. Nilai kembali punya count
      1 dan menjadi milik pemanggil. String dan array disalin. `&str`
      hanya sebagai parameter, disalin ke `String` untuk panggilan itu.
      `bool`, `char`, `unit`, dan fungsi generik ditolak.
    - **Drop:** varian yang payload-nya objek melepas, men-share, atau
      mempromosikan slot itu.
    - **Test:** snapshot entri yang dibuat (`slugify`, `resize_image`,
      `&str`, `Option<Vec<String>>`). Bolak-balik setiap angka, `String`,
      `Vec`, `Option`, `Result`, dan yang bersarang, lalu count objek
      kembali seperti semula. Entri C diuji dari crate pemakai.
    - **Pemeriksaan:** tes kedua crate lolos, clippy `-D warnings` lolos.
      Runtime tidak berubah, jadi penjaga statistik dan Linux tidak
      dijalankan.
- [x] **T108: `[native]` di `hex build`.**
  - **Build:** `cargo build` untuk crate native sebagai staticlib, yang
    di-link dengan program; berlaku di Cranelift dan LLVM.
  - **Binding:** `src/native.hex` ditulis ulang hanya kalau isinya
    berubah.
  - **Tooling:** `hex dev` juga mengawasi `native/`.
  - **Error:** `cargo` tidak ada, atau crate gagal di-build, memberi error
    yang jelas.
  - **Paket:** paket dependency yang punya `[native]` di-build dari
    sumber (D74).
  - **Catatan hasil.**
    - **Build:** `cargo rustc --crate-type staticlib`. Arsip itu di-link
      sesudah objek program dan sebelum `libhex_runtime.a`, di Cranelift
      dan LLVM (`--release` juga membangun crate-nya dengan
      `cargo --release`). Dependency `path` dan yang dari registry
      diperlakukan sama.
    - **Binding:** `src/native.hex` diawali `// hex-native: <paket>`.
      `resize_image` menjadi `resizeImage`, dan simbol C-nya
      `hex_export_<paket>_resizeImage` seperti T107. Berkas itu ditulis
      ulang hanya kalau teksnya berubah.
    - **Panggilan:** deklarasi tanpa badan di berkas itu menjadi panggilan
      C. Argumen objek tetap milik pemanggil; nilai kembali milik
      pemanggil.
    - **Error:** tanpa `Cargo.toml`, `cargo` tidak ada, tipe yang tidak
      bisa menyeberang (misalnya `bool`), dan kegagalan `cargo` disebut
      dengan nama crate-nya.
    - **`hex dev`:** mengawasi `.rs`, `Cargo.toml`, dan `Cargo.lock` di
      direktori crate, dan melewatkan `target/`.
    - **Test:** `slugify`, `resizeImage`, dan `ping` dari dependency,
      Cranelift dan `--release`, tanpa sisa objek. `hex dev` melihat
      perubahan sumber Rust. Snapshot `hex.toml` untuk `[native]` yang
      belum lengkap.
    - **Pemeriksaan:** clippy `-D warnings` lolos. Runtime tidak berubah.
      Penjaga statistik di macOS lolos. Linux tidak dijalankan di mesin
      ini.
- [x] **T109: `#[hex::record]`, `#[hex::variant]`, `#[hex::opaque]`.**
  - **Record dan variant:** menjadi tipe Hex dengan tata letak runtime.
  - **Opaque:** menjadi tipe opaque, dan `Drop` Rust berjalan saat
    pemegang Hex terakhir selesai.
  - **Test:** e2e tanpa leak, dan `Drop` dipanggil tepat sekali.
  - **Catatan hasil.**
    - **Atribut:** `#[hex_ffi::record]`, `#[hex_ffi::variant]`, dan
      `#[hex_ffi::opaque]` (juga `#[record]` setelah
      `use hex_ffi::record`). Spec menulis `#[hex::record]`; crate-nya
      `hex_ffi` karena nama `hex` sudah dipakai (D74).
    - **Tata letak:** record tag 0, variant nomor kasus sesuai urutan
      deklarasi, lalu slot 8 byte (16 untuk bilangan 128-bit), sama
      seperti objek yang dibuat compiler. `src/native.hex` mendapat
      `pub type point = { x: float, y: float }` dan
      `pub type shape = | Circle(float) | Square(float)`.
    - **Opaque:** `pub opaque type ticket = { handle: int }`. Nilai Rust
      disimpan di `Box`. `Drop` berjalan saat `hex_dec` melepas pegangan
      terakhir, dan pointer-nya dikosongkan supaya tidak jalan dua kali.
    - **Test:** bolak-balik `Point`, `Named` (berisi string), dan
      `Shape` tanpa sisa objek. `Ticket` di-`Drop` tepat sekali. E2e
      `makePoint`, `circle`, dan `issue` mencetak `point`, `circle`,
      `once`, dengan `HEX_LEAK_CHECK`.
    - **Pemeriksaan:** clippy `-D warnings` lolos. Runtime tidak berubah,
      jadi penjaga statistik dan Linux tidak dijalankan.
- [x] **T110: Panic di batas dan `#[export(blocking)]`.**
  - **Panic:** panic Rust ditangkap di batas dan menjadi panic Hex biasa
    (D22), termasuk di dalam `Task.isolate`.
  - **Blocking:** `#[export(blocking)]` berjalan di pool thread terpisah
    dan memarkir task, jadi scheduler tidak tertahan. Pembatalan task
    menunggu panggilan Rust selesai.
  - **Test:** panic Rust tertangkap, dan banyak panggilan blocking
    berjalan bersamaan sementara task lain tetap jalan.
  - **Catatan hasil.**
    - **Panic:** wrapper menangkap panic sebelum melewati frame
      Cranelift atau LLVM. `hex_native_panic` mencatat pesannya di
      thread task (pool hanya mengirim teksnya), lalu kode Hex
      memanggil `hex_native_failed` dan `unwind`. `Task.isolate`
      melihat pesan itu, misalnya `boom`. Nilai yang tidak sempat
      jadi adalah placeholder abadi (`STATIC_RC`) untuk objek, atau
      nol untuk angka, supaya pelepasan saat unwind tidak menyentuh
      nilai sungguhan.
    - **Blocking:** `#[export(blocking)]` memakai pool yang sudah ada
      (`hex_blocking`). Task Hex parkir sampai panggilan selesai, jadi
      satu worker tetap menjalankan task lain. Pembatalan tidak
      memotong panggilan Rust: scope menunggu tasknya selesai, dan
      pool baru membangunkan task setelah pekerjaan itu beres.
    - **Test:** `boom` di dalam `Task.isolate` mencetak `boom`. Tiga
      `hold` tidur 400ms; dengan `HEX_WORKERS=1` task lain melihat
      ketiganya sudah mulai (`parallel`), lalu pembatalan scope
      menunggu sampai ketiganya selesai (`waited`). Cranelift dan
      `--release`, dengan `HEX_LEAK_CHECK`.
    - **Pemeriksaan:** clippy `-D warnings` lolos. Penjaga statistik
      di macOS lolos (+0.0%). Linux tidak dijalankan di mesin ini.

### F4. Dokumentasi dan editor

- [x] **T111: Komentar dokumentasi.**
  - `///` menempel ke item berikutnya (reference §1), disimpan di AST, dan
    dipertahankan `hex fmt`.
  - Hover di LSP menampilkannya.
  - `///` yang tidak diikuti item memberi warning.
  - **Catatan hasil.**
    - **Tempel:** beberapa baris `///` berturut-turut, tanpa baris
      kosong di antaranya atau sebelum item, menjadi satu komentar di
      `Item.doc`. Komentar itu boleh di atas decorator atau di antara
      decorator dan kata kunci. `////` tetap komentar biasa.
    - **Hover:** nama yang diikat item itu, dan pemakaiannya,
      menampilkan teks komentar tanpa `///`, di bawah tipe. Parameter
      fungsi tidak ikut. Komentar pada `impl`, `open`, dan `include`
      tersimpan di item untuk `hex doc`; item itu tidak punya nama
      untuk di-hover.
    - **Warning:** `///` di dalam fungsi, sesudah baris kosong, atau
      tanpa item di bawahnya memberi
      `this doc comment is not followed by an item`, dengan saran
      menaruhnya langsung di atas item. Warning tidak menggagalkan
      `hex fmt`.
    - **Test:** snapshot parser, `hex fmt` yang mempertahankan `///`
      termasuk yang menggantung, hover definisi dan pemakaian, dan
      sesi LSP.
    - **Pemeriksaan:** clippy `-D warnings` lolos. Runtime dan codegen
      tidak berubah, jadi penjaga statistik dan Linux tidak dijalankan.
- [x] **T112: Fungsi `example` di `hex test`** (stdlib §7).
  - Fungsi `example...` dijalankan, lalu keluarannya dibandingkan dengan
    komentar `// Output:` di akhir fungsi.
  - Ketidakcocokan menampilkan diff seperti `Test.equal`.
  - **Catatan hasil.**
    - **Nama:** `example`, lalu akhir nama atau huruf besar, angka, atau
      `_`, sama seperti `test`. Hanya `() => unit`.
    - **Output:** `// Output:` harus baris terakhir fungsi. Baris `//`
      berikutnya tanpa baris kosong ikut menjadi teks yang diharapkan.
      `Console.log` menulis ke buffer task itu, jadi contoh boleh jalan
      bersamaan. Newline di akhir tidak dihitung.
    - **Diff:** `got` dan `want` seperti `Test.equal`, dengan label
      `output` dan tempat komentarnya. `-run` menyaring nama contoh
      juga.
    - **Error:** tanpa `// Output:`, komentar yang bukan di akhir, atau
      signature yang salah, menunjuk baris dan menyarankan perbaikan.
      `hex test` tidak menjalankan programnya.
    - **Test:** `exampleSplit` dan dua baris lolos, `exampleWrong`
      gagal dengan diff, `-run Split` memilih satu contoh, tiga bentuk
      yang salah gagal saat build.
    - **Pemeriksaan:** clippy `-D warnings` lolos. Penjaga statistik
      di macOS lolos (+0.0%). Linux tidak dijalankan di mesin ini.
- [x] **T113: `hex doc`** (D75).
  - Dokumentasi dari item `pub` dengan signature, komentar `///` dan
    `example`-nya, untuk paket, dependency-nya, dan `std`.
  - **Test:** snapshot keluaran untuk paket kecil.
  - **Catatan hasil.**
    - **Keluaran:** HTML statis di `target/doc/` (D75). `index.html`
      menaut ke satu halaman per modul: paket ini dulu, lalu
      dependency, lalu `std`.
    - **Isi:** item `pub` dengan signature, teks `///`, dan fungsi
      `example...` dari `_test.hex` modul itu (`exampleHello` untuk
      `hello`). Nama tipe di signature menaut ke halamannya.
    - **Test:** snapshot `Greet.html` (dok, contoh, tautan `color`)
      dan halaman dependency. Indeks memuat `std/Array.html`.
    - **Pemeriksaan:** clippy `-D warnings` lolos. Runtime dan codegen
      tidak berubah, jadi penjaga statistik dan Linux tidak dijalankan.
      Tampilan terminal untuk satu item (opsi D75) belum dibuat.
- [x] **T114: LSP, bagian 1:** completion dan signature help.
  - **Completion:** nama di scope, anggota modul setelah `.`, field
    record, fungsi yang cocok setelah `->` (argumen pertamanya bertipe
    nilai di kiri), anggota trait, dan modul dependency.
  - **Signature help:** di dalam argumen, termasuk argumen berlabel.
  - **Catatan hasil.**
    - **Cara kerja:** kode yang sedang diketik sering tidak bisa
      di-parse, jadi konteksnya dibaca dari teks sebelum kursor: nama
      polos, `Modul.`, `nilai.`, `nilai->`, atau `(` sebuah panggilan.
      Kalau belum ada yang diketik, nama pengganti disisipkan supaya
      barisnya bisa di-parse. File lalu dicek seperti biasa, dan resolver
      mencatat nama-nama dalam scope di titik itu (`Resolution::scope_at`,
      lewat `resolve_program_at`).
    - **Completion** (`hex_types::complete`): nama dalam scope (lokal,
      parameter, item, konstruktor, modul file, stdlib dan dependency);
      anggota publik modul dan trait setelah `.`; field record setelah
      `nilai.`; setelah `->`, fungsi dalam scope dan di modul yang dimuat
      (Array, String, Option, Result, Int, Float dimuat lebih dulu) yang
      argumen pertamanya bertipe nilai di kiri.
    - **Signature help** (`hex_types::signature_help`): parameter aktif
      dari jumlah argumen posisional sebelum kursor, label `~nama` (juga
      yang baru diketik sebagian), dan sesudah argumen posisional habis,
      label pertama yang belum diisi; panggilan lewat `->` dihitung.
      Panggilan yang belum ditutup ditutup di belakang kursor.
    - **LSP:** `textDocument/completion` (pemicu `.` dan `>`) dan
      `textDocument/signatureHelp` (pemicu `(` dan `,`).
    - **Perbaikan di jalan:** loader LSP tidak meneruskan `dependency` dan
      `is_dependency` (D80, R4), jadi modul dependency tidak ditemukan di
      editor sejak R4.
    - **Test:** snapshot dan unit test untuk setiap konteks, dan sesi LSP
      pada paket dengan dependency `path`.
- [x] **T115: LSP, bagian 2:**
  - rename lintas file dan paket;
  - workspace symbol;
  - code action dari diagnostik yang saran perbaikannya pasti;
  - inlay hint untuk tipe yang disimpulkan;
  - proyek dengan dependency.
  - **Catatan hasil** (D82).
    - **Rename:** definisi di bawah kursor dikenali lewat file kanonis
      dan span-nya di file itu (`hex_types::Place`), sama di setiap
      analisis. Setiap file `.hex` di folder workspace dan di paket file
      itu dicek, dan semua binding serta pemakaiannya diganti
      (`occurrences`), juga di dependency. Nama baru harus nama yang sah,
      bukan keyword, dan berhuruf awal sama besar-kecilnya. Stdlib,
      prelude dan modul file tidak bisa di-rename.
    - **Workspace symbol:** outline setiap file workspace dari parse saja
      (`file_symbols`), dicari tanpa membedakan huruf besar.
    - **Code action:** `Diagnostic::fixes` (`with_fix`) membawa edit yang
      pasti; daftarnya di D82. LSP memberi quick fix untuk diagnostik di
      rentang yang diminta.
    - **Inlay hint:** `: tipe` sesudah nama yang tipenya disimpulkan:
      `let` lokal, parameter, nama di pola, dan nilai top-level yang bukan
      fungsi. Nama beranotasi, fungsi yang diikat `let`, dan nama dengan
      `_` tidak.
    - **Test:** unit test kemunculan lintas file, inlay hint dan quick fix;
      sesi LSP pada paket dengan dependency `path`: completion modul
      dependency, signature help berlabel, rename yang mengubah kedua
      paket (dan penolakan nama berhuruf besar), workspace symbol, quick
      fix dan inlay hint.

### F5. Penutup

- [x] **T116: Penerimaan M4.** Paket contoh `examples/m4/` jalan persis
  seperti ditulis, dengan kedua backend, di macOS dan Linux. Paket itu
  memakai:
  - trait buatan pengguna dengan `impl` generik, `where`, dan penggantian
    `Show` atau `Eq`;
  - `impl Iterable` untuk koleksinya sendiri;
  - satu dependency dari registry lokal lewat `hex add`, ditambah
    `hex.lock`;
  - crate native dengan `#[export]`, `#[export(blocking)]` dan
    `#[hex::opaque]`;
  - `hex test` dengan `example`;
  - `hex doc`.

  Suite dan penjaganya lolos. Perbarui `README.md` dan bagian milestone di
  `CLAUDE.md` menjadi M5.
  - **Catatan hasil.**
    - **Paket:** `examples/m4/tally` (diterbitkan ke `examples/m4/registry`
      dengan `hex publish`) dan `examples/m4/shelf`: trait `Describe`
      dengan `impl` untuk `book` dan `impl` generik untuk `Shelf.t<'a>`
      dengan `where 'a: Describe`, `impl Eq` untuk `book`, `impl
      Iterable` untuk `Shelf.t<'a>`, `tally` lewat `hex add` dan
      `hex.lock`, crate native dengan `#[export]`, `#[export(blocking)]`
      dan `#[opaque]` (dipinjam sebagai `&Catalog`, D79), dua test dan
      dua `example`, dan `hex doc`.
    - **Test** `m4_acceptance_shelf` bekerja di salinan contoh: `hex add
      tally` menulis `[dependencies]` dan `hex.lock` persis seperti di
      contoh; programnya mencetak teks README tanpa leak (Cranelift di run
      biasa, LLVM di run release); `hex test` dan `hex doc` lolos.
    - **Di jalan:** `hex add` kini memberi baris kosong sebelum
      `[dependencies]` yang baru, dan komentar `hex.lock` tidak lagi
      menyebut `hex build` saja.
    - `README.md` dan `CLAUDE.md` kini menyebut M5; rencana M5 belum
      disusun.
    - **Pemeriksaan akhir M4:** suite macOS lolos (576 test, kedua
      backend), clippy bersih, Linux arm64 dan x86-64 lolos (statistik
      benchmark +0,0%). Penjaga waktu di macOS menandai `compile.hex.ms`
      (4,5 → 6,1 detik) di kedua run, dengan rasio `rebuild` yang memburuk
      karena build Go lebih cepat (`rebuild.hex` sendiri −13%). Bisect
      dengan `hex` release dari T101 (yang dulu lolos penjaga), T113, R5
      dan T116 pada proyek 100.000 baris yang sama, dijalankan
      berselang-seling, memberi waktu yang sama untuk keempatnya (T101
      5.969 ms, T116 6.077 ms, median dari tiga run, +1,8%). Mesin saat itu
      terus sibuk (load 17–18, Spotlight `mds_stores` sekitar 260% CPU),
      jadi sebagian besar kenaikan itu dari mesin. Sampel yang lebih banyak
      (enam ronde, tiap commit dengan runtime-nya sendiri) menunjukkan
      sisa regresi kode sekitar 4% (median 5.904 → 6.138 ms). Profilnya:
      `mark_incomparable`, `mark_no_eq` (T102) dan `mark_lacks` (R5)
      menyisir semua tipe program di setiap kelompok item. `mark_no_eq`
      dan `mark_lacks` kini langsung selesai kalau program tidak punya
      `@noEq`, tipe yang memuat fungsi, atau `impl` Eq/Ord/Hash; sesudahnya
      HEAD sama dengan T101 (median 5.887 lawan 5.905 ms).
    - **Penjaga lolos** sesudah itu, dengan mesin yang lebih tenang (load
      awal 3,7): "no regression". Rasio `compile.hex` terhadap Go −4,8%,
      `rebuild.hex` −17,8%, `trees.hex` −11,2%, dan throughput HTTP JSON
      +27–30% (sejak `Json.parse` lewat sonic-rs, T97). Baseline tidak
      diubah.

## Belum di M4

- **Trait:** `dyn`, associated types dan specialization (reference §8),
  serta custom deriving (setelah v0.1).
- **Native:** binary jadi per platform untuk paket dengan kode native, dan
  cross-compile (M5, sesuai D74).
- **Stdlib:** `Bytes` (sesuai D74), `Bench` dan fuzz (M5).
- **Registry:** layanan registry di hex.sh. M4 membuat format, klien dan
  `hex publish` ke registry lokal (sesuai D72).
- **Tooling:** `hex prof` dan `hex html-to-hex` (M5).
- **Masih terbuka dari sebelumnya:** D25 (`Fs.open`).
- **Target Performance plan** (`docs/bench/m3.md`, D62) masuk ke spec
  (overview, Benchmarks and targets) pada 2026-11-13, disetujui pemiliknya.
  Angka akhir M4: HTTP plaintext 0,96–1,01× Go, JSON 0,94–1,03× Go;
  binary trees 0,81× Rust; JSON parse dan print 1,67× Rust; build debug
  1,49× Go; rebuild 0,77× Go. Run suite penuh sesudahnya, beserta
  pembanding Bun dan Node, ada di `docs/bench/m4.md` (Akhir M4).
- **Spec (2026-11-13):** `docs/spec/` kini memuat D63 (reference §12, "All
  or nothing"), D65 (overview, "no per-object freeing") dan target D62.
  D60 tidak mengubah teks `docs/spec/`. Doc spec di luar repo perlu isi
  yang sama.

### F5. Perbaikan setelah tinjauan T102–T113 (2026-11-12)

Tinjauan T102–T113 (dikerjakan agen lain) menemukan bug yang lolos dari
test. Keputusan baru: D79, D80, D81.

- [x] **R1: Jembatan Rust** (D79).
  - **Opaque dipinjam:** Rust menerima nilai opaque hanya sebagai `&T`
    (`HexOpaque::borrow`), juga di `#[export(blocking)]`. Mengambilnya by
    value, atau di dalam record, variant, `Vec`, `Option` atau `Result`,
    gagal saat compile lewat konstanta `HOLDS_OPAQUE`: "this holds an
    `#[opaque]` value, which Hex keeps". Sebelumnya isinya dipindahkan
    keluar: panggilan kedua panic, dan dua task bisa membebaskannya dua
    kali.
  - **Tipe opaque wajib `Send + Sync`**, karena dipinjam dan di-drop di
    thread mana pun.
  - **Heap, bukan arena:** objek opaque selalu dibuat dengan
    `hex_alloc_heap`. Di arena, promosi menyalin pointer `Box` lalu drop
    aslinya membebaskannya (use-after-free).
  - **Panic di `Drop`** ditangkap; program berhenti dengan pesan panic dan
    status 101, karena unwinding tidak bisa melewati runtime.
  - **Integer sempit:** Cranelift kini meng-extend `bool`, `i8`, `i16`,
    `u8` dan `u16` di konvensi C, seperti LLVM. Test lama tidak
    menunjukkan kesalahan (rustc meng-extend sendiri), tetapi ABI arm64
    macOS memintanya.
  - **Test:** `label(&Ticket)` dua kali, lewat panggilan blocking, dan
    untuk nilai yang keluar dari `Arena.scope`, tanpa leak; error compile
    untuk by value; `widen(-1i8, 65535u16, -2i16)` di kedua backend.
- [x] **R2: Arsip, cache dan `curl`** (T104, T106, T108).
  - **Cache diperiksa per file:** saat diekstrak (ke folder sementara,
    lalu di-rename), setiap file dicatat dengan sha256-nya di
    `.hex-files`. Setiap build memeriksa ulang: file yang diubah, hilang
    atau ditambah adalah error. Sebelumnya hanya arsipnya yang dicek,
    jadi file yang diubah di cache langsung di-compile. Symlink dan file
    khusus di arsip ditolak. Untuk paket dengan `[native]`, hanya
    `native/target/`, `native/Cargo.lock` dan `src/native.hex` (ditulis
    ulang setiap build dari crate yang sudah dicek) yang boleh
    ditambahkan.
  - **Tata letak cache:** `<id>/@<versi>/`, supaya versi tidak pernah
    bertemu id paket lain. Bagian id paket kini diawali huruf dan tanpa
    titik, jadi juga tidak bertemu `index.toml` atau arsip di registry.
  - **Arsip** memuat `hex.toml`, `src/`, dan crate `[native]` tanpa
    `target/` dan `Cargo.lock`, tanpa dotfile, dengan daftar file yang
    terurut, dan tanpa berkas `._` dari macOS. Sebelumnya `native/` tidak
    ikut, jadi paket registry dengan `[native]` tidak bisa di-build.
  - **`curl`** menulis ke stdout (tidak ada file sementara di `/tmp`
    yang bisa dijadikan link oleh pengguna lain), dengan `--proto` dan
    `--proto-redir` (registry `https://` tidak pernah diarahkan ke
    `http://`), `--globoff`, dan batas waktu.
  - **Paket dari registry** tidak boleh punya dependency `path`.
  - **`hex.lock`** hanya ditulis kalau build tidak menemukan masalah
    (sebelumnya ditulis sebelum pengecekan bentrokan nama, jadi `hex add`
    yang gagal meninggalkan lock baru), lewat rename.
  - **`hex add`** mengenali `[dependencies] # komentar` dan `[
    dependencies ]` seperti parser.
  - **`cargo`** dicari sendiri di `PATH`. Di Linux x86-64 (emulasi
    Docker), `Command::new("cargo")` tetap menemukannya walau `PATH` tidak
    memuatnya, sehingga test "cannot run `cargo`" gagal.
  - **Test:** file cache yang diubah; paket registry dengan `[native]`
    dipakai lewat versinya (arsip tanpa `target/`), dua kali build; unit
    test header `[dependencies]`.
- [x] **R3: Resolusi versi dan format lock** (T104, T105, D81).
  - **Dependency `path` boleh meminta versi.** Kebutuhan versi dari
    `hex.toml` program dan dari setiap paket yang dicapai lewat `path`
    diselesaikan bersama dan dikunci di `hex.lock` program, dengan
    registry program. Sebelumnya kebutuhan itu dilewati diam-diam, jadi
    modulnya "tidak ada". Error ditaruh di `hex.toml` yang memuatnya.
    Checksum manifest di `hex.lock` mencakup semua file itu.
  - **Solver dengan backtracking:** versi terbaru dicoba lebih dulu,
    lalu versi yang lebih lama kalau versi itu membuat kebutuhan lain
    mustahil (batas 10.000 percobaan). Sebelumnya `extra` 1.1.0 yang
    meminta `base` 2.x membuat build gagal walau `extra` 1.0.0 cocok.
  - **`hex.lock` sebagai preferensi:** kalau `hex.toml` berubah, versi
    yang terkunci tetap dipakai selama masih cocok, jadi `hex add` tidak
    menaikkan paket lain. Versi terkunci yang checksum-nya berbeda di
    registry selalu ditolak, juga saat `hex.toml` berubah.
  - **Pesan konflik** menyebut rantainya ("`app` → `mid` 1.0.0 → `tool`
    1.0.0 requires `2.0`") dan versi yang terbit, dan menunjuk dependency
    program yang membawanya (bukan baris 1). `hex add` dengan versi yang
    tidak ada menyebut versi yang terbit.
  - **TOML yang sah (D81):** `hex.lock` berisi `manifest` dan
    `[[package]]` (`name`, `version`, `checksum`); indeks berisi
    `[[release]]` (`version`, `checksum`, `dependencies = { "a/b" = "1.0"
    }`). Dibaca dengan parser kecil yang menolak field asing dan entri
    ganda. `major + 1` tidak lagi bisa overflow.
  - **Editor:** LSP memakai `hex.lock` dan cache saja; tidak mengunduh,
    tidak membaca registry, dan tidak menulis lock di setiap pengecekan.
  - **Test:** unit test kebutuhan versi (termasuk `0.y`), vektor sha256
    (kosong, 448 bit, sejuta `a`), format lock dan indeks, backtracking,
    rantai konflik, preferensi lock; e2e dependency `path` yang meminta
    versi (dan error di file-nya), dan arsip registry dengan dependency
    `path` yang ditolak.
- [x] **R4: Setiap paket melihat dependency-nya sendiri** (D80, T103).
  - **Loader:** `DepRoot::imported` mencatat paket mana yang
    mendeklarasikan sebuah dependency, dengan nama modulnya di sana.
    Resolver memetakan nama itu hanya untuk paket tersebut. Sebelumnya
    semua dependency, juga yang transitif, menjadi modul tingkat atas
    program.
  - **Nama muat:** setiap paket dimuat sekali, di bawah nama modulnya,
    atau dengan `~2` kalau nama itu sudah dipakai paket lain atau modul
    program. Jadi dua paket boleh punya dependency berbeda dengan nama
    `Logger`, dan `src/right.hex` milik app tidak bentrok dengan `right`
    milik `left`. Keterbatasan: `hex doc` menampilkan nama dengan `~2`
    itu.
  - **Bentrokan** dicek per paket, di `hex.toml` paket itu, jadi selalu
    bisa diperbaiki dengan `as`.
  - **Dependency** hanya melihat modulnya sendiri, dependency-nya dan
    stdlib, tidak pernah file program yang memakainya.
  - **Pesan:** modul yang hanya dependency paket lain memberi "`Right` is
    a dependency of another package; add it to `[dependencies]`".
  - **Test:** e2e dengan dependency transitif, modul app yang bernama sama
    dengan dependency transitif, dua `Logger` berbeda, dan error untuk
    dependency transitif yang dipakai app.
- [x] **R5: `impl` lewat field, dan `// Output:` multi-baris** (T101,
  T102, T112).
  - **Trait struktural per tipe:** `Subst::lacks` mencatat Eq, Ord dan
    Hash struktural mana yang tidak dimiliki setiap tipe, dihitung lewat
    field-fieldnya, dengan `impl` tipe yang dimuatnya ikut dihitung, dan
    dihitung ulang setelah kepala `impl` didaftarkan. Sebelumnya penanda
    `@noEq` dan "memuat fungsi" dihitung sebelum `impl` diketahui dan
    menghapus ketiganya sekaligus: `{m: money}` dengan `@noEq type money`
    yang punya `impl Eq` tidak bisa dibandingkan. Celah dari T101 juga
    tertutup: record yang memuat `user` (punya `impl Eq`, tanpa `Hash`)
    dulu tetap punya `Hash` struktural (D78 kini berlaku lewat field).
  - **Pesan:** "`team` holds `user`, which has its own `Eq` but no `Ord`
    to go with it", dengan saran `impl`.
  - **`// Output:` sendirian** di barisnya memulai teks di baris
    berikutnya (bentuk Go). Spasi di akhir baris tidak dihitung, di
    komentar maupun di keluaran.
  - **Test:** snapshot checker untuk tipe yang memuat `@noEq`, fungsi,
    dan `impl Eq` tanpa `Ord`/`Hash`; e2e perbandingannya; contoh dengan
    `// Output:` blok dan spasi di akhir baris.
