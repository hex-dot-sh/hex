# Rencana M5: web lengkap

**Status: selesai (2026-11-19, T146; T207 menyusul hari itu juga
sesudah D130 c diputuskan).** F12 selesai: T200, T201 dan T202 pada
2026-11-19 (array record datar dari T202 pindah ke M6, D132), T203 pada
2026-11-20. T142–T144 ditunda (D113). **Cek penuh akhir fase F12
lolos (2026-11-20):** `bench/check.sh` penuh di macOS tanpa regresi,
dan Linux penuh di arm64 dan x86-64 (lihat "Cek akhir fase F12" di
`docs/bench/m5.md`). Disetujui
2026-11-13 (D83–D92), lalu ditulis ulang
2026-11-14 setelah D93–D95: API M5 mengikuti Node dan web, dengan Turso
untuk `Sql` dan nama pendek sendiri untuk `Crypto`. F0 (T147–T152) dan
T117 sudah selesai. Rencana M4 ada di `docs/plan-m4.md`.

Sumber:

- `CLAUDE.md` dan `docs/roadmap.md` (M5);
- stdlib §3 (`Bytes`), §5 (Network modules, HTML pages), §6 (`Crypto`,
  `Sql`, `Flag`, `Bench`), §7 (Testing: `bench`, `fuzz`, test overrides)
  dan §8 (Official packages);
- reference §13 (Native code from Rust: `Bytes`, binary jadi);
- overview (`hex build --target`, `hex prof`, `hex html-to-hex`,
  Benchmarks and targets);
- D39 (sisa `Flag`), D44 (klien HTTP), D74 (binary jadi, `Bytes`);
- D92 (stdlib primitif ala JS), D94 (F1 seperti Node) dan D95 (`Crypto`,
  `Tls`, `Http.fetch`, `Sql`).

## Keadaan sekarang (2026-11-14)

- **Stdlib primitif:** selesai (F0, D92). Nama dan perilaku JS untuk
  `Int`/`I8`…`U128`/`Float`/`F32`, `Math`, `Char`, `String`, `Array`,
  `Option`, `Result`, `Map` dan `Set`. Semuanya lolos di macOS dan Linux.
- **Byte:** `Bytes` ada sebagai objek runtime (T117, D90). API-nya masih
  bentuk lama (`Bytes.Builder`, `slice` yang panik) sampai T118.
- **Server HTTP:** HTTP/1.1 di atas `httparse` (D38), router, middleware,
  `~onError`, `Http.json`, `Http.test`, arena per request. Body masih
  `string`. Belum ada TLS, HTTP/2, body streaming, atau parsing form.
- **Jaringan:** socket hanya di dalam server. Belum ada `Net`, `Dns`,
  `Dgram`, `Url` atau `Tls`, dan belum ada klien HTTP (D44).
- **Stdlib lain:** `Html`, `Attr`, `Htmx`, `Sql`, `Crypto`, `Bench`
  baru berupa nama modul yang dikenal resolver, tanpa isi. `Encoding`
  masih dikenal resolver, tetapi dihapus di T118 (D94).
- **Test:** `hex test` menjalankan `test...` dan `example...`; `bench` dan
  `fuzz` belum ada.
- **Platform:** runtime hanya untuk Unix (stack `mmap`, signal, pergantian
  konteks System V/AAPCS), dan program di-link dengan `cc` milik host.
  Belum ada `--target`.
- **Paket:** registry lokal, `hex add`, `hex.lock`, dan crate native yang
  di-build dari sumber (M4).

## Kapan M5 selesai

M5 selesai kalau:

- semua yang ada di roadmap M5 sudah dibuat: `Html`/`Attr`/`Htmx`,
  `Sql` dengan `hex/postgres` dan `hex/sqlite`, TLS, HTTP/2,
  cross-compile antar macOS dan Linux (Windows ditunda, D113), klien
  `Http`, sisa `Flag`, `Crypto`, `hex prof`, fuzz dan bench, binary
  jadi untuk paket native, `Bytes`, dan `Date`;
- API-nya mengikuti D92, D94 dan D95: orang yang datang dari Node
  mengenali nama dan perilakunya, dan nama lama memberi error yang
  menunjuk ke nama baru;
- aplikasi contoh `examples/m5/` jalan persis seperti ditulis (T146), dengan
  kedua backend, di macOS dan Linux, dan binary silangnya jalan di macOS
  dan Linux;
- benchmark database (single dan multiple query) ada di suite, dan
  target di overview (Benchmarks and targets) dibandingkan dengan angka
  akhir;
- F12 sampai T199 selesai, dengan angkanya di `docs/bench/m5.md` (D122);
- penerimaan M1–M4 tetap lolos, dan penjaga regresi (T81) tidak
  menemukan regresi.

Penomoran tugas melanjutkan M4 (T117 dan seterusnya). Nomor tidak diubah
saat rencana ditulis ulang, jadi urutannya mengikuti fase, bukan nomor.

## Cara kerja

Sama dengan M4, ditambah:

- **Nama dari Node dan web.** Modul baru mengikuti padanannya
  (`Buffer`, `net`, `dns`, `dgram`, `tls`, WHATWG `URL` dan `fetch`), dan
  `Sql` mengikuti klien Turso. Pengecualiannya `Crypto`, yang memakai nama
  pendek sendiri (D95). Bentuk callback, event dan promise diganti
  panggilan yang menunda task (stdlib §1, prinsip 4). Kalau ada yang tidak
  bisa ditiru, dicatat di `docs/decisions.md` dulu.
- **Pengganti untuk test ikut modulnya** (stdlib §1, prinsip 2): modul io
  baru datang dengan override-nya di tugas yang sama (`Http.withMock`,
  `Crypto.withSeed`).
- **Tanpa jaringan di test.** Server TLS, server HTTP/2, dan PostgreSQL
  dijalankan secara lokal di test (PostgreSQL di Docker, seperti D47).
  Test tidak bergantung pada internet.
- **Keamanan lebih dulu.** TLS dan `Crypto` tidak ditulis sendiri.
  Verifikasi sertifikat selalu aktif. Mematikannya lewat
  `~rejectUnauthorized=false` mencetak peringatan (D95).
- **Platform baru diuji sungguhan.** Setiap tugas runtime diuji di macOS
  dan Linux (arm64 dan x86-64). Windows ditunda (D113).

## Keputusan

Sudah diputuskan (lihat `docs/decisions.md`; yang tugasnya sudah selesai
dipindah ke `docs/decisions/m5.md`):

| Keputusan | Isi | Tugas |
| --- | --- | --- |
| D83 | TLS lewat `rustls` dengan `ring`, akar sertifikat dari sistem | T122–T123 |
| D84 | HTTP/2 lewat `h2` dengan adaptor ke reactor Hex, tanpa runtime tokio | T126–T127 |
| D85 | `Crypto` lewat `ring`; `Crypto.withSeed` di test | T121 |
| D86 | `hex/postgres` ditulis dalam Hex, `hex/sqlite` lewat `rusqlite`; paket di `packages/` | T134–T135 |
| D87 | `Sql.connect` memilih driver saat build dari `[sql] schemes`; driver juga bisa dipanggil langsung | T133 |
| D88 | Build silang lewat `zig cc`; Linux silang statis dengan musl. Windows ditunda (D113) | T141 |
| D113 | Hanya macOS dan Linux di semua milestone; T142–T144 ditunda | T141–T146 |
| D89 | Binary jadi paket native di dalam arsip paket, per target | T145 |
| D90 | `Bytes` sebagai objek runtime sendiri, tanpa salinan di jembatan | T117 |
| D91 | Fuzz berbasis generator dengan shrinking | T138 |
| D92 | Stdlib primitif dengan nama dan perilaku JS; `Map`/`Set` seperti JS; `Date` seperti JS | T147–T153 |
| D93 | Pad dihitung dalam karakter; teks pengganti `replace` dipakai apa adanya | T151 |
| D94 | `Bytes` seperti `Buffer` (tanpa `Bytes.Builder`), encoding dengan nama JS di `Bytes`, `Net`/`Dns`/`Dgram` seperti Node, `Url` seperti WHATWG | T118–T120 |
| D95 | `Crypto` dengan nama pendek, `Tls` seperti Node (`~rejectUnauthorized`), `Http.fetch` seperti WHATWG, `Sql` seperti klien Turso | T121–T125, T131–T135 |
| D96 | Kunci `Crypto` bertipe sendiri, dengan `keyBytes`, `publicKeyBytes` dan `privateKeyBytes` | T121 |
| D97 | `Crypto.seal` dan `unseal`, karena `open` adalah kata kunci | T121 |
| D100 | Satu `Http.Response.t` untuk server, klien dan mock; `httpError` dengan error klien; `Http.withMock` per URL | T124–T125 |

Diputuskan di tugasnya, dengan pertanyaan kalau perlu:

- sisa `Flag` di luar subset D39;
- bentuk argumen `Sql` dan aturan `@deriving(sql)` (nama kolom, `option`,
  tipe angka);
- format keluaran `hex prof`;
- daftar persis atribut di `Attr` dan helper di `Htmx`.

Diputuskan 2026-11-14:

| Keputusan | Isi | Tugas |
| --- | --- | --- |
| D101 | Web interaktif: htmx dan `Alpine` bertipe di M5, island yang ditulis dalam Hex dan dikompilasi ke WASM di M6, `Http.live` dihapus | T128, T130, T146 |
| D104 | Atribut juga di `Html`, `Http.Request.formData`, body `Full(bytes) \| Html(Html.t)` | T128, T129 |

Diputuskan 2026-11-15, dari tinjauan kode (F11):

| Keputusan | Isi | Tugas |
| --- | --- | --- |
| D119 | `Cargo.lock` ikut di arsip paket native dan crate registry dibuild `--locked`; arsip lama dengan peringatan | R14 |
| D120 | Batas koneksi server dari `RLIMIT_NOFILE`; koneksi baru dalam batas header (10 detik) | R10 |
| D121 | `Http.fetch` tanpa `~timeout`: 300 detik seperti undici; body paling besar 64 MB | R11 |

Masih terbuka, diusulkan 2026-11-14 (lihat `docs/decisions.md`):

| Keputusan | Isi | Tugas |
| --- | --- | --- |
| D102 | SQL bertipe yang ditulis dalam Hex: `@deriving(table)`, `Query` dan `hex db`, sesudah M5; `Sql` di F6 menjadi lapisan bawahnya | sesudah M5 |

## Arsitektur M5

```
hex-runtime
  bytes     objek Bytes (D90), angka biner, base64/hex/UTF-16 (D94)
  date      zona lokal dari TZ dan database zona sistem (D92)
  net       TCP, UDP, DNS di atas mio (Net, Dgram, Dns)
  tls       rustls di atas socket Net (D83)
  http      klien fetch: pool per host, redirect, timeout; server dan
            klien HTTP/2 lewat h2 (D84); body streaming; form
  crypto    ring (D85)
  prof      sampler untuk hex prof
lib/std
  int dan float  satu template untuk Int, I8…U128, Float, F32 (D92)
  math, char, string, array, option, result, map, set (D92)
  bytes, net, dns, dgram, url (D94)
  tls, crypto, http (fetch), sql (D95)
  date, html, attr, htmx, bench
hex-types
  deriving  @deriving(sql); sisa @deriving(flags)
hex-codegen
  target    sistem objek, konvensi panggilan dan ABI per target (D88)
hex-cli
  target    --target, linker zig cc, runtime per target (D88)
  test      -bench, -fuzz dan korpus testdata/fuzz/ (D91)
  prof      hex prof
  html      hex html-to-hex
  native    binary jadi per target (D89)
packages/
  postgres  hex/postgres, dalam Hex (D86)
  sqlite    hex/sqlite, rusqlite dengan SQLite bawaan (D86)
  registry  registry lokal tempat keduanya diterbitkan
```

## Tugas

### F0. Stdlib core ala JS (D92)

Dikerjakan pertama, sebelum tugas lain di M5: semua kode M5 sesudahnya
(`Bytes`, `Crypto`, `Http`, `Sql`, contoh) langsung ditulis dengan
nama baru, dan encoding (T118) serta `Crypto` (T121) memakai operasi
bit dan `Map` baru. Nama dan perilaku mengikuti JS (stdlib §1 prinsip 5,
§3 "JavaScript names"); daftar lengkap per modul ada di D92. Setiap tugas
menjaga pesan error untuk nama lama: memakai `HashMap`, `Float.sqrt`,
`Array.sortBy` atau `Math.random` menunjuk ke penggantinya. Nomor tugas
mengikuti urutan keputusan, bukan urutan kerja.

**Status F0 (2026-11-14): selesai.** T147–T152 lolos di macOS (kedua
backend, test, clippy, penjaga) dan di Linux (D47) dari e093b95:
`scripts/linux.sh` (arm64) dan `scripts/linux.sh --platform linux/amd64`
sama-sama lolos fmt, clippy, 604 test tanpa gagal, contoh T56 dengan kedua
backend, dan statistik suite T80 tanpa regresi terhadap baseline
`linux-aarch64` dan `linux-x86_64`. Docker Desktop sempat mati setelah disk
penuh dan dihidupkan ulang dulu. D93 (satuan pad dan `$` di `replace`)
diputuskan sesuai usulan.

Tanda `compile.hex.ms` dan rasio `rebuild.hex.ms` di penjaga T150–T152
diperiksa dengan A/B langsung, binary T148 (sebelum modul angka F0)
melawan HEAD, bergantian di mesin yang sama dengan proyek 100.000 baris:
build dingin 5.705–5.794 ms melawan 5.728–5.747 ms, rebuild 2.987–3.045 ms
melawan 2.993–3.022 ms. F0 tidak memperlambat compile; baseline 4.544 ms
diambil saat mesin lebih tenang dan perlu diambil ulang.

- [x] **T147: `Map` dan `Set` seperti JS** (stdlib §3, reference §7, D92).
  - **Ganti nama:** `HashMap` → `Map` dan `HashSet` → `Set`, dengan API JS:
    `make`, `fromEntries`, `get`, `set`, `has`, `delete`, `clear`, `size`,
    `keys`, `values`, `entries` dan `forEach`; untuk `Set` juga `add`,
    `union`, `intersection`, `difference` dan `isSubsetOf`.
  - **Hapus:** `Map` terurut yang sekarang (`lib/std/map.hex`) dihapus,
    dan `Fs.withMemory` pindah ke `Map` baru.
  - **Ikut diubah:** contoh, bench dan snapshot.
  - **Test:** urutan sisip, kunci float (NaN, `-0.0`), copy-on-write, dan
    pesan error untuk nama lama.
  - **Catatan hasil** (commit `b90ba3e`).
    - **Modul:** `lib/std/hashmap.hex` dan `hashset.hex` menjadi
      `lib/std/map.hex` dan `set.hex`. `Map` terurut yang persisten
      dihapus; `Map` kini tabel hash dengan urutan sisip, seperti `Map`
      di JS.
    - **API `Map`:** `make`, `fromEntries`, `get`, `set`, `has`, `delete`,
      `clear`, `size`, `keys`, `values`, `entries`, `forEach` (callback
      menerima `(value, key)`, seperti JS).
    - **API `Set`:** `make`, `add`, `has`, `delete`, `clear`, `size`,
      `values`, `forEach`, `union`, `intersection`, `difference`,
      `isSubsetOf`.
    - **Mengubah di tempat:** `set`, `delete` dan `clear` (juga `Set.add`)
      mengubah tempat `let mut` milik pemanggil, seperti `set` sebelumnya
      (D9). Lowering-nya ada di `lower/collections.rs` (`update`,
      `without`, `cleared`).
    - **Pemakai lain:** `Fs.withMemory` dan `Json` memakai `Map` baru;
      `examples/todo-api` ikut diubah.
    - **Nama lama:** `HashMap`, `HashSet` dan `List` sebagai modul, serta
      `Map.fromArray`, `length`, `remove`, `toArray`, `empty` dan
      padanannya di `Set`, memberi error "renamed to" atau "removed"
      dengan quick fix (D82) ke nama barunya.
    - **Test:** snapshot checker untuk tanda tangan dan error nama lama;
      e2e yang dulu menguji `Map` terurut kini menguji urutan sisip,
      `has`, `forEach`, `clear` dengan copy-on-write, dan operasi `Set`.
    - **Pemeriksaan:** jumlah alokasi sama dengan baseline. A/B dengan
      commit sebelumnya: json −1%, compile sama, rebuild +3,9% (di bawah
      batas 5%). Runtime tidak berubah, jadi Linux tidak dijalankan.
- [x] **T148: Pattern di `for` dan parameter lambda** (reference §5, §6,
  D92): `for (k, v) in m->Map.entries` dan `((k, v)) => ...`. Yang
  diterima hanya pattern yang selalu cocok (tuple, record); pattern lain
  ditolak dengan pesan yang menyarankan `switch`.
  - **Test:** snapshot parser dan pesan error, serta kedua backend.
  - **Catatan hasil.**
    - **Sudah ada sejak M1:** parser menerima pattern di `for` dan di
      parameter (`patterns.rs`: `((a, b), {x}: point, [first, ..._]) =>
      a`), checker menolak pattern yang bisa gagal dengan "this pattern
      might not match" atau "this parameter pattern might not match" dan
      saran `switch` (snapshot `check__pattern_errors`), dan lowering
      mengikat bagian-bagiannya. T148 tidak perlu kode baru.
    - **Test baru:** e2e `patterns_take_apart_loop_items_and_parameters`:
      `for (k, v) in m->Map.entries`, `((n, s)) => ...`, `({x, y}) =>
      ...`, `for {x, y} in ...` dan pattern bersarang, di Cranelift dan
      LLVM, tanpa leak.
- [x] **T149: Integer dan float berlebar tetap** (reference §2, stdlib §3,
  D92). Satu template di `lib/std/` dibangkitkan untuk `Int`,
  `I8`…`I128`, `U8`…`U128` (dan `Float`/`F32` untuk bagian float):
  - **Konstanta:** `minValue`, `maxValue`.
  - **Teks:** `parse(s, ~radix=?)`, `toString(n, ~radix=?)`.
  - **Aritmetika:** `checkedAdd`/`Sub`/`Mul`/`Div`, `abs`, `pow`, `sum`.
  - **Bit:** `bitAnd`, `bitOr`, `bitXor`, `bitNot`, `shiftLeft`,
    `shiftRight`.
  - **Konversi:** `toInt`/`fromInt`, total atau `option` sesuai lebar.
  - **Test:** batas setiap lebar, overflow, dan radix 2–36.
  - Bench (T81) dijalankan sebelum commit.
  - **Catatan hasil.**
    - **Template:** `lib/std/integer.hex`, dengan placeholder `{t}`, `{z}`,
      `{o}`, `{min}`, `{max}`, `{bits}` dan penanda baris (`#signed`,
      `#unsigned`, `#int`, `#fixed`, `#to-total`/`#to-option`,
      `#from-total`/`#from-option`). `stdlib::integer_module` menulis
      sebelas modul (`Int`, `I8`…`I128`, `U8`…`U128`); baris yang tidak
      berlaku menjadi baris kosong, jadi nomor baris sama dengan template
      dan error menunjuk ke `std/integer.hex`. `lib/std/int.hex` dihapus.
      `F32` dan bagian float pindah ke T150 bersama `Float`.
    - **Ditulis dalam Hex:** `minValue`/`maxValue`, `abs` (panic untuk
      `minValue`), `pow` (kuadrat berulang, panic saat overflow atau
      eksponen negatif), `sum`, `checkedAdd`/`Sub`/`Mul`/`Div`, konversi
      `toInt`/`fromInt` (total atau `option` menurut lebar, lewat
      `wrapToInt`/`wrapFromInt` dan uji bolak-balik), dan pemeriksaan
      radix 2–36 serta jarak geser (panic, seperti `RangeError` di JS).
    - **Intrinsic generik** untuk semua modul integer
      (`integer_intrinsic`): `bitAnd`, `bitOr`, `bitXor`, `bitNot` (XOR
      dengan semua bit 1), geser, dan konversi yang menjaga bit. IR
      mendapat `ArithOp::BitAnd`/`BitOr`/`BitXor`/`ShiftLeft`/
      `ShiftRight` (aritmetik untuk tipe bertanda, logis untuk tak
      bertanda), di Cranelift dan LLVM; `ArithOp::total` menandai
      operasi yang tidak pernah panic.
    - **Runtime:** `hex_int_parses`, `hex_int_parsed` dan
      `hex_int_format`, yang membawa setiap lebar sebagai bit `i128`.
      Parse ketat: digit radix, tanda opsional (`-` hanya untuk tipe
      bertanda), tanpa spasi atau awalan; `"42px"` memberi `None`.
    - **Parameter opsional sebagai nilai:** dengan `~radix=?`,
      `Option.flatMap(Int.parse)` tidak lagi cocok dengan `string => ...`.
      Pemakainya (bench, test) ditulis `Int.parse(_)`, dan error tipenya
      kini menyarankan bentuk itu ("this function also takes `~radix`,
      which is optional").
    - **Test:** unit test template (semua placeholder terisi, jumlah baris
      sama) dan runtime (radix, batas `i128`/`u128`); snapshot checker
      untuk tanda tangan dan error; e2e semua lebar di kedua backend,
      dan lima panic.
    - **Penjaga (T81):** jumlah alokasi sama dengan baseline setelah bench
      memakai `Int.parse` tanpa closure. Satu-satunya tanda adalah rasio
      `rebuild.hex.ms`: Hex sendiri 13,8% lebih cepat (3.798 → 3.275 ms),
      tetapi acuan Go 23,8% lebih cepat, jadi bukan regresi Hex.
- [x] **T150: `Math`, `Float` dan `Char`** (stdlib §3, D92).
  - **`Math`:** fungsi float seperti JS (`round` setengah ke arah +∞),
    `min`/`max`/`clamp` lewat `Ord`, `pi` dan `e`. `Float.sqrt` dan
    `Float.pi` pindah ke `Math`, dan pemakainya diperbarui.
  - **`Float`:** `infinity`, `epsilon`, `isFinite`, `isInteger`,
    `toString`, `toFixed`, `toPrecision`, `toExponential` (teks sama
    dengan JS), `toInt -> option`, `sum` (penjumlahan teliti), dan
    `F32.toFloat`/`F32.fromFloat`.
  - **`Char`:** `codePoint`, `fromCodePoint`, kategori dan kasus, dari
    `char` milik Rust.
  - **Test:** keluaran `toFixed`/`toPrecision` dibandingkan dengan Node,
    serta NaN dan `-0.0`.
  - **Catatan hasil:**
    - **`Math` (`lib/std/math.hex`):** `pi`, `e`, `floor`, `ceil`, `round`,
      `trunc`, `abs`, `sign`, `sqrt`, `cbrt`, `pow`, `exp`, `log`, `log2`,
      `log10`, trigonometri, `atan2`, `hypot` lewat runtime. `round` seperti
      JS: seri ke arah +∞ dan tanda nol dijaga (`Math.round(-0.4)` adalah
      `-0.0`); `pow` memberi NaN untuk `1 ** NaN` dan `(-1) ** ∞`.
      `min`/`max`/`clamp` generik lewat `Ord`, jadi NaN dianggap paling
      besar (`Math.max(Float.nan, 1.0)` adalah NaN, `Math.min` memberi
      `1.0`); `clamp` panic kalau batas bawah di atas batas atas.
    - **Nama lama:** `Float.pi` dan `Float.sqrt` memberi error dengan
      perbaikan ke `Math.pi`/`Math.sqrt` (tabel nama lama dari T147
      sekarang bisa memindahkan nama ke modul lain); `Math.random`
      menunjuk ke `Crypto`. `examples/m1/shapes.hex` dan test diperbarui.
    - **`Float` dan `F32` dari satu template** (`lib/std/float.hex`,
      penanda `#float`/`#f32`, mekanisme yang sama dengan
      `integer.hex`): `nan`, `infinity`, `epsilon`, `isNaN`, `isFinite`,
      `isInteger`, `parse`, `toString` (sama dengan `${x}`), `toFixed`
      (0–100), `toPrecision` (1–100), `toExponential(~digits=?)`,
      `toInt -> option<int>` (dipotong ke arah nol; `None` untuk NaN, ∞
      dan di luar jangkauan), dan `sum` (Shewchuk, seperti
      `Math.sumPrecise`: `Float.sum([0.1, 0.2, 0.3])` adalah `0.6`).
      Digit di luar jangkauan panic seperti `RangeError`. `F32` bekerja
      lewat `Float` (`toFloat`/`fromFloat` di runtime), kecuali `nan`,
      `infinity`, `epsilon`, `ieeeEqual` dan `parse` (dibaca langsung
      sebagai `f32`).
    - **Teks angka:** nilai desimal tepat (`{:.1100}`) dibulatkan setengah
      menjauhi nol seperti spesifikasi JS, jadi `Float.toFixed(1.005, 2)`
      adalah `"1.00"`; mulai 1e21 `toFixed` memakai teks `toString` JS
      (`"1e+21"`). 35 angka × 10 bentuk dibandingkan dengan keluaran
      Node 24, termasuk NaN, ±∞, `-0.0`, subnormal dan `MAX_VALUE`.
    - **`Char` (`lib/std/char.hex`):** `codePoint`, `fromCodePoint ->
      option` (surrogate dan di atas 0x10FFFF memberi `None`),
      `toUpperCase`/`toLowerCase` satu-ke-satu (`'ß'` tetap `'ß'`), dan
      `isLetter`, `isDigit` (ASCII), `isNumeric`, `isAlphanumeric`,
      `isWhitespace`, `isUpperCase`, `isLowerCase`, `isControl`,
      `isAscii`, dari `char` milik Rust.
    - **Editor:** template yang dibuka di editor (dan `float.hex` yang
      dibaca sebagai modul tetangga dari `lib/std`) diperiksa sebagai
      modul tipe pertamanya, `Int` atau `Float`, dengan nomor baris yang
      sama.
    - **Perbaikan dari T149:** beberapa test ternyata gagal setelah T149
      dan diperbaiki di sini: snapshot modul dan IR (`std/integer.hex`,
      global `Int.minValue`/`maxValue`), test formatter dan LSP yang
      membaca template sebagai Hex biasa, dan test format integer di
      runtime yang tidak membebaskan string-nya sehingga hitungan objek
      test lain kadang meleset.
    - **Penjaga (T81):** waktu run dan jumlah alokasi tidak berubah.
      `compile.hex.ms` ditandai +26% di kedua putaran, tetapi A/B langsung
      di mesin yang sama (binary T149 dan T150 bergantian, proyek
      100.000 baris) memberi ~5,7 detik untuk keduanya: mesin sedang
      sibuk (load 17), bukan regresi. `rebuild.hex.ms` sendiri 21% lebih
      cepat; hanya rasionya terhadap Go yang naik.

- [x] **T151: `String` seperti JS** (stdlib §3, D92):
  - `trimStart`, `trimEnd`, `includes`, `indexOf`, `lastIndexOf`.
  - `replace`, `replaceAll`, `toUpperCase`, `toLowerCase` (Unicode penuh),
    `repeat`, `padStart`, `padEnd`, `fromCodePoint`.
  - `slice` dengan indeks negatif dan rentang yang dipotong; tetap panic
    di tengah karakter.
  - **Test:** teks non-ASCII dan offset byte.
  - **Catatan hasil:**
    - **Runtime:** `trimStart`, `trimEnd`, `replace` (yang pertama),
      `replaceAll` (pola kosong menyisip di antara setiap karakter, seperti
      JS), `toUpperCase`/`toLowerCase` dengan pemetaan Unicode penuh
      (`"straße"` menjadi `"STRASSE"`, sigma akhir menjadi `ς`), `repeat`,
      pad, dan pencarian offset.
    - **Ditulis dalam Hex:** `includes`, `indexOf`/`lastIndexOf` (offset
      byte, `None` menggantikan `-1`), `repeat` (panic untuk jumlah
      negatif), `padStart`/`padEnd`, `fromCodePoint -> option<string>`
      (lewat `Char.fromCodePoint`).
    - **D93 (diputuskan sesuai usulan):** panjang target pad
      dihitung dalam karakter, sehingga `"é"->String.padStart(3, " ")`
      memberi `"  é"`; teks pengganti `replace` dipakai apa adanya, tanpa
      pola `$&` JS. Argumen pad wajib diberikan, karena argumen opsional
      di Hex selalu berlabel (`"7"->String.padStart(3, "0")` tetap sama
      dengan JS).
    - **`slice` seperti JS:** indeks negatif dihitung dari belakang,
      rentang dipotong, dan `start >= end` memberi `""`. Resolusi indeks
      ada di runtime, jadi panic untuk batas di tengah karakter tetap
      menunjuk baris pemanggil, dengan offset yang sudah diresolusi
      (`slice 0..2 cuts the character at byte 2` untuk `slice(0, -4)`).
      Panic "out of bounds" dan "starts after it ends" hilang. D344
      memindahkan panic itu ke `String.unsafeSlice`; `String.slice`
      mengembalikan `option`, `None` di tengah karakter.
    - **Test:** unit test runtime (offset byte non-ASCII, pad dengan
      karakter dua byte, pola kosong) dan e2e untuk semuanya.
    - **Penjaga (T81):** sama dengan T150: hanya `compile.hex.ms`
      (5.735 ms, sama dengan 5.730 ms di T150 yang A/B-nya sama dengan
      T149) dan rasio `rebuild.hex.ms` (Hex sendiri 21% lebih cepat)
      ditandai. Baseline 4.544 ms tidak cocok lagi dengan keadaan mesin.

- [x] **T152: `Array`, `Option` dan `Result` seperti JS** (stdlib §3,
  reference §7, D92).
  - **Mengubah `let mut` (D9):** `pop`, `shift`, `unshift`,
    `sort(xs, cmp)`, `reverse`, `fill`.
  - **Mengembalikan array baru:** `toSorted`, `toReversed`, `with`,
    `slice`, `flat`, `flatMap`.
  - **Lainnya:** `at`, `entries`, `fromInitializer`, `findIndex`,
    `findLast`, `findLastIndex`, `indexOf`, `lastIndexOf`, `includes`,
    `some`, `every`, `reduceRight`, `mapWithIndex`, `forEachWithIndex`,
    `zip`, `chunk`, `filterMap`.
  - **Dihapus:** `Array.sort(xs)` dan `sortBy`.
  - **`Option`/`Result`:** `isSome`, `isNone`, `filter`, `orElse`,
    `isOk`, `isError`, `forEach`.
  - **Test:** setiap fungsi yang mengubah, dipanggil pada `let` biasa,
    memberi error yang menyarankan `let mut` atau bentuk `to...`.
  - Bench (T81) dijalankan sebelum commit.
  - **Catatan hasil:**
    - **Di tempat (`@inout(0)`, D9):** `pop` dan `shift` membaca elemen
      lewat `Array.get` (jadi `option`), lalu runtime
      `hex_array_remove` membuangnya dari array yang sudah unik (`pop`
      O(1)); `unshift` memakai `hex_array_unshift_slot`; `sort`,
      `reverse` dan `fill` memanggil `toSorted`, `toReversed` dan
      `filled` lalu menyimpan hasilnya ke tempat asal, seperti `Map.set`.
      Semua bekerja lewat tempat apa pun (`s.items->Array.unshift(...)`)
      dengan copy-on-write; comparator `sort` boleh mengubah `let mut`.
    - **Fungsi baru (Hex):** `at`, `fromInitializer`, `mapWithIndex`,
      `forEachWithIndex`, `entries`, `filterMap`, `reduceRight`, `flat`,
      `flatMap`, `findIndex`, `findLast`, `findLastIndex`, `indexOf`,
      `lastIndexOf`, `includes` (NaN ditemukan, karena `==`), `some`,
      `every`, `toSorted`, `toReversed`, `with` (indeks negatif; panic di
      luar array seperti `RangeError`), `slice` (indeks negatif dan
      dipotong), `zip` dan `chunk` (panic untuk ukuran ≤ 0).
    - **Dihapus:** `Array.sortBy` (error nama lama dengan perbaikan ke
      `toSorted`) dan `Array.sort(xs)`: dengan satu argumen, error
      jumlah argumen menjelaskan bentuk baru. Pemakainya (`map.hex`,
      `examples/todo-api`, test) diperbarui.
    - **Error `let mut`:** `sort` dan `reverse` pada `let` biasa atau
      nilai sementara menyarankan `let mut` atau `Array.toSorted`/
      `Array.toReversed`.
    - **`Option`/`Result`:** `isSome`, `isNone`, `filter`, `orElse`,
      `forEach`, `isOk`, `isError`, `forEach`.
    - **Label error trait:** dengan `xs->Array.toSorted(compare)`, error
      Ord dulu berbunyi "found `(_, _) => int`" (tipe `compare` itu
      sendiri). Kalau tipe yang kurang trait hanya bagian dari tipe
      ekspresi, label sekarang menyebut bagian itu: "this needs `user` to
      implement `Ord`". Tujuh snapshot lain ikut lebih jelas.
    - **Test:** unit test runtime (`remove` dan `unshift` untuk elemen
      objek dan bukan objek, tanpa bocor), snapshot checker untuk
      error-nya, dan e2e untuk semua fungsi dengan pemeriksa kebocoran
      (`HEX_LEAK_CHECK`) dan copy-on-write.
    - **Penjaga (T81), sebelum commit:** jumlah alokasi dan waktu run
      tidak berubah; `compile.hex.ms` 5.747 ms (T150: 5.730, T151: 5.735)
      dan rasio `rebuild.hex.ms` (Hex sendiri 20% lebih cepat) ditandai
      seperti di T150, jadi bukan regresi tugas ini. Baseline compile
      perlu diambil ulang di mesin yang tenang.

### F1. Byte dan jaringan, seperti Node (D94)

Nama, bentuk data dan perilaku mengikuti Node (`Buffer`, `net`, `dns`,
`dgram`, WHATWG `URL`), dengan panggilan yang menunda task sebagai ganti
callback dan event.

- [x] **T117: `Bytes` dan `Bytes.Builder`** (stdlib §3, D90).
  - **Tipe:** objek runtime sendiri; `slice` tanpa salinan, `length`,
    `get`, `concat`, `fromString`, `toString` (UTF-8, `result`),
    `fromArray`, `toArray`. `Bytes.Builder` lewat `let mut`, dengan
    copy-on-write seperti array.
  - **Trait:** Eq, Ord, Hash dan Show struktural (Show sebagai hex
    singkat).
  - **Jembatan:** `&[u8]` dan `hex_ffi::Bytes` tanpa salinan (reference
    §13); `Vec<u8>` tetap `array<u8>`.
  - **Test:** e2e di kedua backend tanpa leak, dan statistik yang
    menunjukkan slice tidak menyalin.
  - **Catatan hasil.**
    - **Objek:** `bytes` menyimpan header, panjang, kapasitas, alamat
      byte, pemilik, dan penanda alokator. Byte-nya di buffer sendiri
      (mimalloc, seperti array). `slice` menunjuk ke dalam buffer
      pemiliknya dan menahan pemilik itu, jadi yang dialokasikan hanya
      objek slice yang kecil. Ukuran payload buffer yang baru
      ditambahkan ke hitungan `bytes` di `HEX_STATS`, supaya tes bisa
      melihat bahwa slice tidak menyalin.
    - **Modul:** `length`, `get` (`option<int>`, 0–255 atau `None` di
      luar rentang), `unsafeGet` (panic di luar rentang, D344), `slice`
      (berbagi buffer; di luar rentang dijepit), `concat`, `fromString`,
      `toString` (`result<string, string>`, pesan
      `invalid UTF-8 at byte N`), `fromArray`, dan `toArray`.
    - **Builder:** `Bytes.Builder.withCapacity`, `push`, dan `append`
      mengubah tempat lewat `@inout`. `push` panik kalau angkanya di
      luar 0–255, dengan pesan `byte N is outside 0 to 255`. Perubahan
      di tempat hanya kalau objek itu pemilik buffernya dan tidak ada
      referensi lain; kalau tidak, disalin dulu. `append` ke diri
      sendiri menyalin sumbernya lebih dulu, supaya buffer yang tumbuh
      tidak merusak byte yang sedang disalin.
    - **Trait:** `Eq`, `Ord`, dan `Hash` mengikuti byte. `Show` hex
      kecil tanpa spasi (`hi` menjadi `6869`).
    - **Jembatan:** parameter `&[u8]` dipinjam lewat `bytes_of`, tanpa
      salinan. `hex_ffi::Bytes` menyerahkan alokasi `Vec`-nya lewat
      `hex_bytes_adopt`, juga tanpa salinan; membacanya kembali
      menyalin, karena pemanggil tetap memegang objek Hex. `Vec<u8>`
      tetap `array<u8>`. Nama `Bytes` yang dideklarasikan crate itu
      sendiri (record, variant, atau opaque) tidak tertimpa.
    - **Test:** unit runtime (slice berbagi pointer yang sama, builder
      tumbuh, append ke diri sendiri, adopt mempertahankan alokasi,
      UTF-8, array, urutan, dan salinan saat promosi keluar dari
      arena). FFI: pointer `into_abi` sama dengan `Vec`-nya, dan
      peminjaman `&[u8]` tidak menambah objek. E2e `bytebuf` (termasuk
      copy-on-write dan `HashMap`), panic untuk slice dan `push`, serta
      50 slice dari satu buffer 8000 byte: hitungan `bytes` di bawah
      100.000 dan `freed` sama dengan `allocated`. Cranelift dan
      `--release`, dengan `HEX_LEAK_CHECK`.
    - **Pemeriksaan:** clippy `-D warnings` lolos. Penjaga statistik
      dan Linux tidak dijalankan di mesin ini.
    - **Linux:** lolos di arm64 dan amd64 bersama F0 (dari e093b95).
- [x] **T118: `Bytes` seperti `Buffer`, dan encoding** (stdlib §3, D94):
  - **Perubahan dari T117:**
    - `slice` seperti JS (indeks negatif dari belakang, rentang
      dipotong, mundur menjadi kosong), tetap tanpa salinan;
    - `at -> option<int>`; `concat(array<bytes>)`;
    - `indexOf(b, needle) -> option<int>` dan `includes`;
    - `Bytes.Builder` dihapus: `alloc(n)`, `withCapacity(n)`, lalu
      `push` dan `append` mengubah `let mut` di tempat, seperti
      `Array.push`. Nama lama memberi error yang menunjuk ke nama baru.
  - **Angka biner:**
    - `readUInt8/16/32/64BE/LE` dan `readInt...` memberi `option`;
    - `writeUInt...`/`writeInt...(b, offset, value)` mengubah di tempat
      dan panik di luar buffer.
  - **Encoding:**
    - `toBase64(b, ~alphabet=?, ~omitPadding=?)` dan
      `fromBase64(s, ~alphabet=?) -> result<bytes, encodingError>`;
    - `toHex` dan `fromHex -> result`;
    - `~encoding` (`Utf8 | Utf16le | Latin1`) di `fromString` dan
      `toString`.
    - Modul `Encoding` dihapus dari resolver.
  - **Test:** vektor RFC 4648, input yang rusak (snapshot error), angka
    biner di kedua urutan byte, dan e2e di kedua backend tanpa leak.
  - **Catatan hasil.**
    - **Modul:** `lib/std/bytes.hex` ditulis ulang. Yang ditulis dalam
      Hex: `get`, `at`, `slice` (indeks seperti `Array.slice`, lalu
      `view` di runtime tanpa salinan), `indexOf`, `includes`, `alloc`
      (panik untuk ukuran negatif), `concat` (lewat `withCapacity` dan
      `append`), `fromString`/`toString` dengan `~encoding`, `read...`,
      `toBase64`, `fromBase64`, dan `fromHex`.
    - **Tipe baru:** `Bytes.encoding` (`Utf8 | Utf16le | Latin1`),
      `Bytes.alphabet` (`Base64 | Base64Url`), dan
      `Bytes.encodingError`: `InvalidCharacter(offset)` untuk karakter
      pertama yang tidak cocok, dan `InvalidLength(panjang)` untuk teks
      yang berhenti di tengah byte.
    - **Angka biner:** `read...` memberi `option<int>`, kecuali
      `readUInt64BE/LE` yang memberi `option<u64>`. `write...` (14
      fungsi) diturunkan di `lower/bytes.rs` lewat `write_shape`, yang
      membaca lebar dan urutan byte dari nama fungsinya. Buffer dibuat
      unik, ditulis di tempat, lalu panik di tempat panggilan kalau
      offset di luar buffer (`cannot write 2 bytes at offset 1 of bytes
      of length 2`) atau nilainya tidak muat (`value 256 is outside 0 to
      255`).
    - **Runtime:** `codec.rs` baru: angka biner, base64 seperti
      `Uint8Array.fromBase64` (spasi dilewati, padding boleh tidak ada,
      sisa bit tidak dicek), hex, UTF-16LE (surrogate yang tidak
      berpasangan ditolak), Latin-1 (byte rendah setiap unit UTF-16,
      seperti Node), dan pencarian. `hex_bytes_slice_ok` dan pesannya
      dihapus.
    - **Nama lama:** `Bytes.Builder` memberi error dengan quick fix yang
      menghapus `.Builder`. `Encoding` memberi error "renamed to
      `Bytes`" dengan daftar nama barunya.
    - **Test:**
      - unit runtime: vektor RFC 4648 di kedua alfabet, input rusak,
        hex, rentang nilai, dan pencarian;
      - e2e `bytes_like_node_buffer` (Cranelift dan LLVM, dengan
        `HEX_LEAK_CHECK`) dan `bytes_check_writes_and_sizes` untuk empat
        panic;
      - snapshot checker `bytes_signatures_like_node_buffer`;
      - e2e T117 diperbarui ke nama baru.
    - **Pemeriksaan:**
      - clippy `-D warnings` lolos di kedua konfigurasi, dan `cargo test`
        lolos (612 test).
      - Penjaga hanya menandai `compile.hex.ms` (5.774 ms) dan rasio
        `rebuild.hex.ms` (3.056 ms). Keduanya setara A/B F0 (5,7 s dan
        3,0 s), jadi yang menandainya baseline lama 4.544 ms.
      - Jumlah alokasi turun satu.
      - Linux: lihat status F1 di bawah T120.
- [x] **T119: `Net`, `Dns` dan `Dgram`** (stdlib §5, D94):
  - **TCP (`Net`):**
    - `Net.listen(~port, ~host=?)`, `Net.Server.address` dan
      `Net.Server.accept`;
    - `Net.serve(handler, ~port, ~host=?)`, satu task per koneksi;
    - `Net.connect(~host, ~port, ~timeout=?)`;
    - `Net.Socket.read -> result<option<bytes>, netError>` (`None` di
      akhir), `write`, dan `end` (half-close);
    - `remoteAddress`, `localAddress`, `setNoDelay`, `setKeepAlive`, dan
      `setTimeout`.
  - **`netError`:** variant `ConnectionRefused`, `ConnectionReset`,
    `TimedOut`, `AddressInUse`, `NotFound(host)`, `BrokenPipe`,
    `Unreachable` dan `Other(string)`. `Show` mencetak seperti Node
    (`connect ECONNREFUSED 127.0.0.1:8080`), dan `Net.code(e)` memberi
    kodenya.
  - **`Dns`:** `Dns.lookup` dan `Dns.lookupAll` lewat resolver sistem di
    pool blocking.
  - **`Dgram`:** `Dgram.createSocket(Udp4 | Udp6)`, `bind`, `send`, dan
    `receive -> (bytes, remoteInfo)`.
  - Socket ditutup saat referensi terakhir hilang (stdlib §1, prinsip 3).
    `Net.withMock` tidak ada; test memakai server lokal di port 0.
  - **Test:** echo server lokal di port 0, UDP lokal, `localhost` lewat
    `Dns`, timeout, koneksi ditolak, dan pembatalan task saat membaca.
  - **Catatan hasil.**
    - **Modul:** `lib/std/net.hex`, `dns.hex` dan `dgram.hex`, di atas
      `crates/hex-runtime/src/net.rs`. Setiap panggilan runtime mencatat
      status dan pesan per thread, yang dibaca Hex tepat sesudahnya,
      seperti `Fs`. Pembatalan task saat menunggu membuat Hex berhenti
      lewat `stop`.
    - **Beda dari D94, ditulis di sini:**
      - `netError` ada di `Net` (`Net.netError`), bukan di prelude,
        karena prelude sudah punya constructor `NotFound` dan `Other`
        milik `fsError`.
      - Setiap variant membawa pesan Node, termasuk alamatnya, misalnya
        `ConnectionRefused("connect ECONNREFUSED 127.0.0.1:8080")`.
        `impl Show` mencetak pesan itu saja, `Net.message` memberinya,
        dan `Net.code` memberi kodenya.
      - Tipe socket bernama `Net.socket` dan `Net.server`, dengan alias
        `Net.Socket.t` dan `Net.Server.t`; UDP memakai `Dgram.socket`.
        Ketiganya opaque, dan menyimpan fungsi supaya Eq menolaknya.
      - `family` berupa angka 4 atau 6, seperti `dns.lookup` di Node.
    - **`Net.serve`:**
      - handler memberi `result<unit, 'e>`, dan `Error` dicatat di log
        (`connection failed`);
      - panic satu koneksi juga dicatat dan tidak mengganggu yang lain;
      - SIGTERM/SIGINT berhenti menerima koneksi lewat jalur sinyal yang
        sama dengan `Http.serve`, menunggu koneksi yang masih terbuka
        sampai 10 detik, lalu membatalkannya.
    - **`Dgram`:**
      - `send` mengikat socket ke port bebas kalau belum terikat, seperti
        Node;
      - `receive` sebelum terikat memberi
        `ERR_SOCKET_DGRAM_NOT_RUNNING`, dan `bind` kedua kali memberi
        `ERR_SOCKET_ALREADY_BOUND`.
    - **Runtime:**
      - SIGPIPE diabaikan begitu socket pertama dibuka, seperti di Node,
        supaya menulis ke koneksi yang sudah ditutup memberi `EPIPE`.
      - Dua task yang membaca, atau menulis, satu socket bersamaan
        ditolak dengan `EBUSY`.
      - Tunggu tanpa tenggat dipecah per jam, karena timeout poll di
        reactor terbatas.
    - **Test:**
      - unit runtime untuk pesan error dan alamat;
      - e2e `net_dns_and_dgram_like_node`: echo TCP, `EADDRINUSE`,
        `ECONNREFUSED`, `Dns.lookup`/`lookupAll`, `ENOTFOUND`, UDP,
        `ETIMEDOUT` lewat `setTimeout`, pembatalan lewat `Task.timeout`;
      - e2e `net_serve_runs_a_task_per_connection`: tiga koneksi
        paralel, `Error` yang dicatat, dan SIGTERM;
      - snapshot checker `net_dns_and_dgram_signatures`.
    - **Pemeriksaan:**
      - clippy bersih, dan `cargo test` lolos (617 test).
      - Penjaga hanya menandai `compile.hex.ms` (5.843 ms, diukur sambil
        build lain berjalan) dan rasio `rebuild.hex.ms` (3.018 ms),
        sama dengan T118.
      - Linux: lihat status F1 di bawah T120.
- [x] **T120: `Url`** (stdlib §5, D94), murni dalam Hex:
  - `Url.parse(input, ~base=?) -> result<Url.t, urlError>` dan
    `Url.canParse`.
  - **Getter** bernama properti JS: `href`, `protocol`, `username`,
    `password`, `host`, `hostname`, `port` (`option<int>`), `pathname`,
    `search`, `hash`, `origin` dan `toString`.
  - **Setter** `set...` mengubah `let mut` di tempat dan menjaga
    normalisasi.
  - **`Url.SearchParams`**, seperti `URLSearchParams`: `fromString`,
    `get -> option`, `getAll`, `has`, `size`, `entries`, `toString`;
    `append`, `set`, `delete` dan `sort` mengubah di tempat.
  - **Percent-encoding:** `encodeURIComponent`, `decodeURIComponent`
    (`result`), `encodeURI` dan `decodeURI`.
  - **Test:** vektor WHATWG yang relevan, dan snapshot error.
  - **Catatan hasil.**
    - **Modul:** `lib/std/url.hex`, seluruhnya dalam Hex, tanpa runtime
      baru. Teks dibaca sebagai byte UTF-8: semua pemisah adalah ASCII,
      jadi memotong di sana tidak pernah memotong karakter.
    - **Parser** mengikuti parser WHATWG:
      - skema khusus dan skema lain, `file:`, path opaque (`mailto:`), dan
        URL relatif terhadap `~base`;
      - host IPv4 (desimal, hex `0x`, oktal), IPv6 dengan `::` dan IPv4
        di dalamnya, dan nama dengan huruf non-ASCII lewat Punycode
        (`xn--`);
      - `.` dan `..` (juga `%2e`), port bawaan dihapus, dan
        percent-encoding dengan set WHATWG (fragment, query, query
        khusus, path, userinfo).
      Pemetaan Unicode UTS 46 di luar huruf kecil tidak dikerjakan.
    - **API:**
      - getter bernama properti JS, kecuali `port` yang memberi
        `option<int>`;
      - `impl Show` mencetak `href`;
      - setter `setProtocol` sampai `setHash`, dan `setSearchParams`,
        mengubah `let mut` di tempat dan, seperti JS, tidak mengubah
        apa pun kalau nilainya tidak cocok;
      - `setHref` tidak ada: `Url.parse` sudah memberi `result`.
      - `Url.searchParams(u)` memberi salinan; JS memberi objek yang
        tersambung ke URL-nya.
    - **`Url.SearchParams`:** `make`, `fromString`, `fromEntries`, `get`,
      `getAll`, `has`, `size`, `entries`, `keys`, `values`, `toString`;
      `append`, `set`, `delete` dan `sort` mengubah di tempat. Byte
      `%XX` yang bukan UTF-8 dibaca sebagai Latin-1, padahal WHATWG
      memakai U+FFFD.
    - **Mengubah di tempat:** `replace_array` di `lower/arrays.rs` menjadi
      `replace_with(module, ...)`. Setter `Url` dan fungsi `SearchParams`
      memakainya dengan helper murni dari tabel `URL_INOUT`, seperti
      `Array.sort` dengan `toSorted`.
    - **Test:**
      - e2e `url_like_whatwg`: 44 URL, 18 URL relatif (termasuk contoh
        RFC 3986), setter, `SearchParams` dan percent-encoding. Hasil
        yang diharapkan adalah keluaran Node 24 untuk panggilan yang
        sama; keduanya sama persis.
      - snapshot checker `url_signatures_like_whatwg`.
    - **Pemeriksaan:**
      - clippy bersih, dan `cargo test` lolos (619 test).
      - Penjaga hanya menandai `compile.hex.ms` (5.768 ms) dan rasio
        `rebuild.hex.ms` (3.006 ms), sama dengan F0.

**Status F1 (2026-11-14): selesai.** T117–T120 lolos di macOS (kedua
backend, test, clippy, penjaga) dan di Linux (D47) dari 6d299f9:
`scripts/linux.sh` (arm64) dan `scripts/linux.sh --platform linux/amd64`
sama-sama lolos fmt, clippy, 619 test tanpa gagal, contoh T56 dengan kedua
backend, dan statistik suite T80 tanpa regresi terhadap baseline
`linux-aarch64` dan `linux-x86_64`.

Image Docker sempat hilang semuanya dan perlu ditarik ulang. Penarikannya
macet di `docker-credential-desktop`, jadi run ini memakai `DOCKER_CONFIG`
sementara tanpa credential helper, dengan plugin buildx dari
`~/.docker/cli-plugins`, ke socket Docker Desktop yang sama.

### F2. Keamanan (D95)

- [x] **T121: `Crypto`** (stdlib §6, D85, D95), nama pendek:
  - **Hash:** `sha256`, `sha512`, `hmacSha256`, `hmacSha512` dan
    `pbkdf2Sha256(password, salt, ~iterations, ~length)`, dari `bytes`
    ke `bytes`.
  - **Random:** `randomBytes(n)`, `randomInt(min, max)`, `uuid()`.
  - **Perbandingan:** `equal(a, b)`, constant-time; panjang berbeda
    memberi `false`.
  - **AES-256-GCM:** `generateKey()`, `key(bytes) -> result`,
    `seal(key, data, ~additionalData=?)` dengan IV acak di depan, dan
    `unseal(key, sealed) -> result<bytes, cryptoError>` (D97: `open`
    adalah kata kunci).
  - **Ed25519:** `ed25519KeyPair()`, `ed25519PrivateKey(bytes)` dan
    `ed25519PublicKey(bytes)` (`result`), `sign(privateKey, data)` dan
    `verify(publicKey, data, signature) -> bool`.
  - `Crypto.withSeed(n, f)` (stdlib §7). Petunjuk untuk `Math.random`
    menunjuk ke `Crypto.randomInt`.
  - **Test:** vektor NIST, RFC 4231 (HMAC), RFC 6070/7914 (PBKDF2) dan
    RFC 8032 (Ed25519); `unseal` menolak data yang diubah satu byte.
  - **Catatan hasil.**
    - **Runtime:** `crates/hex-runtime/src/crypto.rs` di atas `ring`
      0.17 (D85), dependency baru satu-satunya. Hash, HMAC, PBKDF2,
      AES-256-GCM dan Ed25519 dari `ring`; perbandingan constant-time
      ditulis sendiri (XOR yang dilipat, tanpa keluar lebih awal).
    - **Modul:** `lib/std/crypto.hex` memeriksa argumen dulu, lalu
      memanggil runtime:
      - `pbkdf2Sha256`, `randomBytes` dan `randomInt` panik dengan
        nilainya kalau Node melempar RangeError (`iterations` di luar 1
        sampai 2^32−1, ukuran negatif, `max <= min`);
      - `randomInt(min, max)` seperti Node: `max` tidak termasuk, setiap
        nilai sama peluangnya (rejection sampling), dan seluruh rentang
        `int` boleh;
      - `uuid()` memberi UUID versi 4 huruf kecil.
    - **Kunci (D96):** `Crypto.key`, `publicKey` dan `privateKey` adalah
      tipe opaque, jadi kunci publik tidak bisa dipakai untuk `sign`.
      `keyBytes`, `publicKeyBytes` dan `privateKeyBytes` memberi 32 byte
      mentah; `Show` tidak mencetak isinya. `ed25519KeyPair()` memberi
      `Crypto.keyPair` (`{publicKey, privateKey}`); kunci privat Ed25519
      disimpan sebagai seed 32 byte, seperti kunci mentah Node.
    - **AES-GCM:** `seal` memberi IV 12 byte, ciphertext, lalu tag 16
      byte. `unseal` juga menerima `~additionalData`, karena data yang
      disegel dengan additional data hanya bisa dibuka dengan data yang
      sama. Kegagalannya `DecryptionFailed`; kunci yang salah panjang
      `InvalidKey` dengan pesan.
    - **`Crypto.withSeed(n, f)`:** seperti `Fs.withMemory`, scope yang
      menjalankan `f` membawa generator, jadi task yang dimulai `f` ikut
      memakainya. Generatornya SHA-256 dari seed dan penghitung (D85
      hanya meminta yang bisa diulang); `generateKey`, `ed25519KeyPair`,
      `uuid` dan IV `seal` juga lewat generator ini.
    - **`Math.random`:** petunjuknya sekarang menyebut
      `Crypto.randomInt(min, max)` dan `Crypto.randomBytes(n)`.
    - **Test:**
      - unit test runtime: vektor NIST (SHA-256, SHA-512), RFC 4231
        (HMAC), RFC 7914 (PBKDF2) dan RFC 8032 (Ed25519), AES-GCM, dan
        seed yang berulang;
      - e2e `crypto_with_short_names` dengan nilai yang sama dan
        PBKDF2 80.000 putaran (dicek dengan Node 24). `unseal` menolak
        satu byte yang diubah, additional data lain, dan kunci lain.
        `withSeed` memberi nilai yang sama juga di task lain;
      - e2e `crypto_checks_its_arguments` untuk panik;
      - snapshot checker `crypto_signatures_with_short_names`, termasuk
        kunci publik yang dipakai untuk `sign`.
    - **Pemeriksaan:**
      - clippy bersih, dan `cargo test` lolos (627 test).
      - Penjaga menandai `compile.hex.ms` (6.179 ms) dan rasio
        `rebuild.hex.ms`, seperti di F0 dan F1. Karena `ring` menambah
        sekitar 1,2 MB pada `libhex_runtime.a`, build bersih dan rebuild
        proyek benchmark dibandingkan dengan compiler dari 26d086f,
        bergantian empat kali: sama (sekitar 6,2 s dan 3,3 s).
      - Linux (D47) dari 193f52b: `scripts/linux.sh` (arm64) dan
        `--platform linux/amd64` lolos fmt, clippy, 627 test, contoh
        dengan kedua backend, dan statistik tanpa regresi. `ring`
        di-build dengan compiler C di image yang sama.
- [x] **T122: `Tls` untuk klien** (stdlib §5, D83, D95):
  - `Tls.connect(~host, ~port, ~servername=?, ~ca=?, ~alpnProtocols=?,
    ~socket=?, ~rejectUnauthorized=?)` memberi `Tls.Socket`, dengan
    `read`, `write` dan `end` yang sama dengan `Net.Socket`, plus
    `alpnProtocol` dan `getPeerCertificate`.
  - `~socket` meng-upgrade `Net.Socket` yang sudah terbuka, seperti
    `tls.connect({socket})`.
  - TLS 1.2 dan 1.3, akar sertifikat dari sistem, SNI dan ALPN.
  - `~rejectUnauthorized=false` mencetak peringatan sekali ke stderr.
  - `tlsError` dengan pesan yang jelas (sertifikat kedaluwarsa, nama
    tidak cocok, CA tidak dikenal).
  - **Test:** server TLS lokal dengan CA buatan test, termasuk
    sertifikat yang salah dan upgrade dari `Net.Socket`.
  - **Catatan hasil.**
    - **Runtime:** `crates/hex-runtime/src/tls.rs` di atas `rustls` 0.23
      dengan `ring` dan `rustls-native-certs` (D83). Koneksi TLS adalah
      mesin keadaan rustls di atas socket non-blocking `Net`: `read`,
      `write` dan `handshake` jalan sampai socket akan memblokir, lalu
      memberi tahu arah tunggunya, jadi `Tls.Socket` dan HTTPS (T123)
      memakai kode yang sama. `net.rs` membuka sebagian isinya ke crate,
      dan `Net.connect` dan `Net.serve` dipecah supaya bisa dipakai ulang
      (`connect_to`, `serve_with`).
    - **Modul:** `lib/std/tls.hex`.
      - `Tls.connect(~host, ~port, ~servername=?, ~ca=?,
        ~alpnProtocols=?, ~socket=?, ~rejectUnauthorized=?)` seperti di
        rencana. `~ca` (teks PEM) menggantikan akar dari sistem, seperti
        Node. Akar sistem dibaca sekali di pool blocking.
      - `Tls.Socket`: `read`, `write`, `end` (dengan `close_notify`),
        `alpnProtocol`, `getPeerCertificate`, serta `remoteAddress`,
        `localAddress` dan `setTimeout` lewat socket `Net` di bawahnya.
      - `tlsError`: `CertificateExpired`, `HostnameMismatch`,
        `UnknownAuthority`, `HandshakeFailed`, `InvalidCertificate`, dan
        `Network(Net.netError)`. Pesannya pesan Node ("certificate has
        expired", "Hostname/IP does not match certificate's altnames:
        ...", "unable to verify the first certificate").
      - `~rejectUnauthorized=false` masih memeriksa tanda tangan
        handshake, dan mencetak satu peringatan ke stderr per proses.
    - **`getPeerCertificate`** seperti Node: `subject` dan `issuer`
      sebagai `Map`, `subjectAltName`, `validFrom`, `validTo`,
      `serialNumber`, `fingerprint256` dan `raw`. Pembaca X.509 kecil di
      runtime cukup untuk field ini; hasilnya sama dengan Node 24 untuk
      sertifikat test.
    - **Server ikut di T122:** test klien butuh server TLS, jadi
      `Tls.createSecureContext`, `Tls.fromFiles` dan `Tls.serve` (T123)
      sudah dibuat di sini. Handshake jalan di task milik koneksi dengan
      batas 10 detik, dan koneksi yang gagal handshake ditutup. `~ca` di
      server melengkapi rantai yang dikirim, seperti OpenSSL membangunnya
      dari `ca` untuk Node.
    - **Link di macOS:** program sekarang di-link dengan framework
      Security dan CoreFoundation (akar sertifikat dari keychain),
      dengan `-dead_strip_dylibs`, jadi program tanpa `Tls` tidak
      memuatnya.
    - **Test:**
      - sertifikat test di `crates/hex-cli/tests/tls/`, dibuat ulang
        dengan `make.sh` (OpenSSL 3.4+), berlaku sampai 2126;
      - e2e `tls_clients_check_certificates`: tiga server Hex
        (sertifikat baik, kedaluwarsa, dan dengan intermediate dari
        `~ca`), lalu nama yang salah, CA lain, akar sistem, sertifikat
        kedaluwarsa, `~rejectUnauthorized=false` (peringatan sekali),
        port tertutup, `~ca` yang bukan PEM, upgrade dari `Net.Socket`,
        dan `getPeerCertificate`. Server tetap melayani setelah
        handshake yang gagal, dan berhenti rapi dengan SIGTERM;
      - unit test runtime untuk pembaca sertifikat dan pemeriksaan PEM;
      - snapshot checker `tls_signatures_like_node`.
    - **Pemeriksaan:** clippy bersih, `cargo test` lolos (632 test), dan
      penjaga hanya menandai `compile.hex.ms` (5.830 ms) dan rasio
      `rebuild.hex.ms`, seperti sebelumnya; throughput HTTP tidak
      berubah.
- [x] **T123: `Tls` untuk server dan `Http.serve(~tls)`** (D95):
  - `Tls.createSecureContext(~key, ~cert, ~ca=?)` dari teks PEM, dan
    `Tls.fromFiles(cert, key)` sebagai singkatan.
  - `Tls.serve(handler, ~port, ~context)`, seperti `tls.createServer`.
  - `Http.serve(app, ~port, ~tls)`. Handshake di task milik koneksi,
    dengan ALPN `http/1.1`.
  - **Test:** `Http.serve` lewat TLS, sertifikat yang salah, dan
    shutdown rapi.
  - **Catatan hasil.**
    - `Tls.createSecureContext`, `Tls.fromFiles` dan `Tls.serve` sudah
      dibuat di T122 untuk test klien. `Tls.fromFiles` memberi
      `InvalidCertificate("cannot read cert.pem: not found")` kalau
      berkasnya tidak bisa dibaca.
    - **`Http.serve(app, ~port, ~tls=?)`** menerima `Tls.context`. Server
      HTTP (`http/mod.rs`) memakai `read`, `write` dan `close` TLS yang
      sama dengan `Tls.Socket`: `Conn` menyimpan koneksi rustls kalau
      ada. Handshake jalan di task milik koneksi dalam batas waktu idle
      (60 detik), dengan ALPN `http/1.1`. Sebelum menutup, server
      mengirim `close_notify`. Jalur HTTP biasa tidak berubah.
    - **Test:** e2e `http_serves_over_tls`. Klien HTTP biasa ke port TLS
      tidak mendapat jawaban HTTP, klien dengan CA lain ditolak,
      kemudian permintaan keep-alive dan `connection: close` lewat TLS
      dengan ALPN `http/1.1`, dan `Tls.fromFiles` untuk berkas yang tidak
      ada. Setelah itu server berhenti rapi dengan SIGTERM.
    - **Pemeriksaan:**
      - clippy bersih, dan `cargo test` lolos (633 test). Satu kali
        `a_version_is_fetched_from_the_local_registry` (test paket) gagal
        dengan "already published with a different checksum", lalu lolos
        saat diulang, sendiri maupun dengan seluruh suite. Test itu tidak
        menyentuh TLS; kemungkinan flaky.
      - Penjaga hanya menandai `compile.hex.ms` (5.791 ms) dan rasio
        `rebuild.hex.ms`. Throughput HTTP biasa tetap (plaintext
        173–178 ribu req/s).

**Status F2 (2026-11-14): selesai.** T121–T123 lolos di macOS (kedua
backend, test, clippy, penjaga). Di Linux (D47), dari ee1ad69,
`scripts/linux.sh` (arm64) dan `--platform linux/amd64` sama-sama lolos
fmt, clippy, 633 test tanpa gagal, contoh dengan kedua backend, dan
statistik tanpa regresi. `ring` di-build dengan compiler C di image,
dan `rustls-native-certs` membaca akar dari berkas sistem di Linux.

### F3. Klien HTTP, seperti `fetch` (D95)

- [x] **T124: `Http.fetch`** (stdlib §5, D44, D95):
  - `Http.fetch(url, ~method=?, ~headers=?, ~body=?, ~redirect=?,
    ~timeout=?) -> result<Http.Response.t, httpError>`, untuk HTTP/1.1
    dan `https://`.
  - Status 4xx/5xx tetap `Ok`, dicek lewat `ok`. `Error` untuk jaringan,
    TLS, timeout dan redirect.
  - **`Http.Response`:** `status`, `ok`, `statusText`, `url`,
    `redirected`, `headers` (`Http.Headers.get -> option`, tidak peka
    huruf besar-kecil; `has`, `entries`), lalu `text`, `json` dan
    `bytes`.
  - **`~headers`:** array pasangan.
  - **`~body`:** `Text | Bytes | Json | Form(Url.SearchParams.t)`, dengan
    content-type seperti JS.
  - **`~redirect`:** `Follow | Manual | Error`, dengan batas 20.
  - Pool koneksi per host. Pembatalan lewat task.
  - **Test:** server lokal, redirect berulang dan terlalu banyak,
    timeout, body tiap jenis, dan koneksi yang dipakai ulang (statistik
    pool).
  - **Catatan hasil (2026-11-14):**
    - **Keputusan D100:** satu tipe respons untuk server, klien dan
      mock: `Http.response` = `Http.Response.t` dengan `status`,
      `statusText`, `headers: Http.Headers.t`, `body: bytes`, `url` dan
      `redirected`.
      - `Http.Response.ok`, `text` (U+FFFD untuk byte yang bukan UTF-8,
        seperti JS), `json` dan `bytes` membaca respons dari ketiganya.
      - `Http.Headers` seperti `Headers` JS: `fromArray`, `get` (nilai
        digabung `, `), `has`, `entries` (urut nama, `set-cookie`
        terpisah), lalu `append`, `set` dan `delete` di tempat
        (`@inout`, lewat helper murni seperti `Url`).
      - Kode yang membaca `.body` sebagai `string` atau menyusun
        `headers` sebagai array diubah (dua test e2e).
    - **`httpError`** ditambah `Network(Net.netError)`,
      `Tls(Tls.tlsError)`, `TimedOut`, `TooManyRedirects`,
      `RedirectNotAllowed`, `InvalidUrl` dan `InvalidResponse`.
      - `TimedOut`, bukan `Timeout` seperti di D100, karena `Timeout`
        sudah milik `taskError` di prelude yang sama.
      - Agar prelude bisa menyebut `Net` dan `Tls`, resolver sekarang
        memberi modul yang dimuat dari prelude bagian prelude di atasnya,
        dan checker memeriksa prelude lebih dulu. `httpError` pindah ke
        akhir prelude.
    - **`~redirect`** ditulis `Http.Redirect.Follow | Manual | Error`:
      konstruktor `Error` di tingkat atas `Http` akan menutupi `Error`
      milik `result` di seluruh `http.hex`. Body:
      `Http.Text | Bytes | Json | Form`.
    - **Pembagian kerja:**
      - Hex (`lib/std/http.hex`) mengurai URL lewat `Url`, menormalkan
        method seperti JS (enam method diubah ke huruf besar, `patch`
        tidak), dan mengikuti redirect seperti standar fetch: 303, atau
        301/302 dari POST, menjadi GET tanpa body; origin lain tidak
        mendapat `authorization`, `cookie` dan `proxy-authorization`.
      - Runtime (`hex-runtime/src/http/client.rs`) mengirim satu request
        dan membaca seluruh jawabannya (panjang, chunked, atau sampai
        koneksi ditutup) dengan `httparse`.
    - **Pool:** koneksi disimpan per skema, host dan port, paling banyak
      16, masing-masing 4 detik seperti agent Node. Koneksi yang ditutup
      server dikenali (`peek`) sebelum dipakai. Koneksi simpanan yang
      gagal sebelum byte pertama jawaban diganti sekali untuk method
      idempoten.
    - **TLS:** HTTPS memakai akar sistem, termasuk `SSL_CERT_FILE` dari
      `rustls-native-certs`; test memakai CA test lewat variabel itu.
    - **Header bawaan:** `host`, `accept: */*` dan `user-agent: hex`,
      kecuali `~headers` punya sendiri. `content-length` ditulis runtime.
    - **Timeout dan pembatalan:** `~timeout` membatasi semuanya,
      termasuk redirect, dan memberi `TimedOut`. Task yang dibatalkan
      (`Task.timeout`) menghentikan fetch-nya.
    - **Panic, bukan error, untuk kesalahan program**, seperti `TypeError`
      di JS: GET atau HEAD dengan body, method yang bukan token, dan nama
      atau nilai header yang tidak sah. Nilai dengan baris baru ditolak,
      jadi tidak bisa menyisipkan header atau request lain.
    - **Stdlib dan modul program:** file stdlib sekarang selalu mendapat
      modul stdlib (`Net`), juga saat program punya `net.hex` atau
      direktori `net/` sendiri. Masalah ini sudah ada untuk `Tls`, tetapi
      sekarang setiap program memuat `Net` lewat prelude. Saran nama di
      editor menampilkan modul dan konstruktor bernama sama (`Tls`).
    - **Biaya prelude:** setiap program sekarang memeriksa 11 modul
      stdlib yang dipakai `Net` dan `Tls`. Build `examples/todo-api` naik
      sekitar 10 ms (sekitar 6%) dibanding HEAD.
    - **Penjaga:** menandai `compile.hex.ms` (6.214 ms, dalam rentang
      run sebelumnya), rasio `rebuild.hex.ms`, dan `json.hex.ms` (+5%).
      A/B `json` bergantian dengan HEAD di mesin yang sama: keduanya
      sekitar 200 ms, jadi tanpa regresi. Mesin sedang lebih lambat dari
      saat baseline diambil. Throughput HTTP biasa tetap (159–170 ribu
      req/s).
    - **Test:**
      - `fetch_like_whatwg`, dengan server di proses test yang menghitung
        koneksi: lebih dari 80 request memakai 6 koneksi, karena koneksi
        baru hanya dibuka setelah jawaban yang menutup koneksi, setelah
        timeout, atau untuk host lain (`localhost`);
      - `fetch_over_https`, dengan `Http.serve(~tls)`;
      - snapshot `fetch_signatures_like_whatwg`;
      - unit test penulisan request.
- [x] **T125: `Http.withMock`** (stdlib §7): respons tetap per URL dan log
  request, hanya di task yang sedang berjalan, jadi test paralel tidak
  saling melihat. Respons mock dibuat dengan bentuk yang sama dengan
  `Http.Response`. Test: dua test paralel dengan mock berbeda.
  - **Catatan hasil (2026-11-14):**
    - **Bentuk (D100):** `Http.withMock(routes, f)` dengan `routes:
      array<(string, Http.Response.t)>`, dan hasilnya `('a,
      array<Http.sent>)`, dengan `sent = {method, url, headers, body}`.
    - **Cara kerja:** mock dipasang sebagai konteks scope, seperti
      `Fs.withMemory`, jadi berlaku di task itu dan task yang dimulainya.
      Runtime menjawab dari mock sebelum membuka koneksi.
    - **URL:** dinormalkan lewat `Url` (`https://a.com` sama dengan
      `https://a.com/`). Redirect di mock diikuti seperti biasa.
    - **URL tanpa mock:** `panic` yang menyebut URL itu dan daftar URL
      mock.
    - **Test:** `http_with_mock_is_per_task`, dengan dua test paralel
      untuk URL yang sama, redirect, URL tanpa mock, dan jaringan lagi di
      luar mock.

### F4. HTTP/2

- [x] **T126: Server HTTP/2** (stdlib §5, D84): lewat ALPN `h2` di atas
  TLS; setiap stream di task sendiri, seperti request HTTP/1.1; header dan
  batas ukuran yang sama dengan HTTP/1.1; shutdown rapi (GOAWAY). Test:
  klien `h2` di test, banyak stream paralel, flow control, dan
  benchmark plaintext lewat TLS.
  - **Catatan hasil (2026-11-14):**
    - **Adaptor (D84), `hex-runtime/src/http/h2.rs`:**
      - Dependency `h2`, `http`, `bytes`, dan `tokio` dengan fitur
        `io-util` saja, tanpa runtime tokio.
      - `block_on` menjalankan future `h2` di task Hex: poll, lalu parkir
        sampai waker future, kesiapan socket, deadline, atau pembatalan
        membangunkannya.
      - `Io` adalah socket polos atau TLS sebagai `AsyncRead` dan
        `AsyncWrite`. Baca atau tulis yang akan memblokir meninggalkan
        task di reactor lewat `Registration::poll_ready`, yang baru.
    - **Server:**
      - `Http.serve(~tls)` menawarkan ALPN `h2` lalu `http/1.1`. Koneksi
        yang memilih `h2` dilayani `h2::serve` setelah byte pertama.
        Handler, router dan middleware sama.
      - Setiap stream di task sendiri, dihitung sibuk seperti request
        HTTP/1.1.
      - Batas sama dengan HTTP/1.1: header 16 KB, body 1 MB (413), body
        dalam 30 detik (408), koneksi diam 60 detik, paling banyak 256
        stream sekaligus.
      - `:authority` menjadi `host` untuk handler. Header khusus koneksi
        HTTP/1.1 dibuang, dan header yang tidak sah menjadi 500 seperti
        di HTTP/1.1.
      - Shutdown, atau koneksi diam: GOAWAY. Stream yang sedang jalan
        selesai dalam masa tenggang.
      - Body jawaban dikirim sesuai flow control (`h2` menyimpannya).
    - **Test:** unit test di runtime dengan klien `h2`:
      - 20 stream 300 ms paralel di satu koneksi;
      - body 3 MB, melewati window 64 KB;
      - POST 900 KB, 2 MB menjadi 413, HEAD;
      - GOAWAY membiarkan stream yang berjalan selesai.
    - **Benchmark:** `throughput_over_tls` (diabaikan kecuali `--ignored`,
      build release) dengan 4 koneksi × 64 stream memberi sekitar 125
      ribu req/s lewat TLS di macOS, dengan pembangkit beban di
      scheduler yang sama.
- [x] **T127: Klien HTTP/2** (D84): `Http.fetch` memilih HTTP/2 lewat ALPN
  dan memakai ulang satu koneksi untuk banyak stream (stdlib §5). Test:
  request paralel ke satu host membuka satu koneksi.
  - **Catatan hasil (2026-11-14):**
    - **ALPN:** HTTPS menawarkan `h2` lalu `http/1.1`. Host yang memilih
      `h2` mendapat satu koneksi untuk semua request-nya. Saat koneksi
      pertama dibuka, request lain ke host itu menunggu, jadi request
      paralel tetap memakai satu koneksi. Host HTTP/1.1 diingat dan
      memakai pool T124.
    - **Task pengendali:** koneksi dikendalikan oleh satu task selama ada
      stream yang berjalan, lalu task itu berhenti. Koneksi yang disimpan
      tidak menahan program dari keluar (scheduler menunggu semua task).
    - **Koneksi yang ditutup:** koneksi yang menolak stream (sudah
      ditutup atau GOAWAY) diganti sekali.
    - **`statusText`** kosong untuk HTTP/2, seperti di browser, karena
      HTTP/2 tidak punya reason phrase.
    - Tanpa TLS tetap HTTP/1.1. h2c dari D84 tidak dibuat, karena belum
      ada cara memintanya di `fetch`.
    - **Test:** `http2_serves_and_fetches_over_one_connection`.
      - Server Hex dengan `Http.serve(~tls)`.
      - Proxy di proses test menghitung koneksi TCP: 20 `fetch` paralel
        (masing-masing 500 ms, selesai dalam 5 detik; berurutan butuh 10
        detik), body 1 MB dan POST JSON memakai satu koneksi.
      - Klien yang hanya menawarkan `http/1.1` tetap mendapat HTTP/1.1.
      - `http_serves_over_tls` sekarang menawarkan `http/1.1` saja, karena
        ia menulis HTTP/1.1 sendiri.
    - **Kecepatan checker:** setelah T124, penjaga menandai
      `compile.hex.ms` (6.567 ms). A/B dengan HEAD sebelum T124 pada
      proyek 100 ribu baris: 6,48 detik dibanding 6,05 detik. Profilnya
      menunjuk dua hal di checker yang sudah ada sebelumnya, tetapi baru
      terpicu karena prelude sekarang membawa tipe yang memegang fungsi
      dan lebih banyak variabel tipe:
      - `mark_lacks` menghitung ulang Eq/Ord/Hash untuk semua tipe di
        setiap file. Sekarang hanya tipe baru yang dihitung, kecuali ada
        `impl` baru.
      - Unifikasi coba-coba (`hint_after`, `try_unify`, dan konversi `?`)
        menyalin seluruh `Subst`. Sekarang memakai snapshot dengan jurnal
        perubahan, yang dibatalkan dengan `rollback`.
      - Hasilnya proyek besar 5,45–5,59 detik, dibanding 6,12–6,17 detik
        sebelum T124. `examples/todo-api` tetap sekitar +12 ms karena
        modul prelude.


**Status F3 dan F4 (2026-11-14): selesai.** T124–T127 lolos di macOS:
643 test, clippy, dan penjaga tanpa regresi. Penjaga lolos untuk
pertama kali sejak F0, karena checker kini lebih cepat dari baseline
(`compile.hex.ms` 5.529 ms). Di Linux (D47), `scripts/linux.sh` arm64
lolos dari 4d90f9d dan `--platform linux/amd64` dari e4ef945: fmt,
clippy, 643 test tanpa gagal, contoh dengan kedua backend, dan
statistik tanpa regresi. Di amd64 lewat QEMU, dua test HTTP/2 ternyata
bergantung pada timing; keduanya diperbaiki (e4ef945 dan commit
sebelumnya). Perbaikan itu hanya menyentuh test, jadi arm64 tidak
diulang.

### F5. Halaman HTML

- [x] **T128: `Html`, `Attr`, `Htmx`** (stdlib §5): elemen sebagai fungsi
  `name(attributes, children)`, `text` yang selalu di-escape, `Html.raw`,
  `Attr` (termasuk `type_` dan `Attr.custom`), helper `Htmx` bertipe
  (`swap(BeforeEnd)`); `Html.t` mengimplementasikan Eq. Ditulis dalam Hex.
  Test: snapshot render, escape (XSS), dan `Test.equal` pada `Html.t`.
  - **Dengan D101:** ditambah modul `Alpine` bertipe. Pengguna
    tidak menulis ekspresi JS: `Alpine.state(v)` memberi
    `Alpine.var<'a>`, dan atribut dibuat dari kosakata kecil yang bertipe
    (`toggle` untuk `var<bool>`, `model` untuk `var<string>`, `show`,
    `set`, `class`); sisanya lewat `Alpine.unchecked(expr)`. `Htmx`
    menerima route dan id target sebagai nilai, bukan string bebas.
    Daftar persisnya ditulis di sini. Test tambahan: snapshot atribut
    `x-*` dan `hx-*`, dan escape nilai di dalamnya.
  - **Catatan hasil (2026-11-14):** empat modul ditulis dalam Hex
    (`lib/std/attr.hex`, `html.hex`, `htmx.hex`, `alpine.hex`), ditambah
    `Http.Route` dan `Http.on`.
    - **`Html` (D104):**
      - `Html.t` opaque dan rekursif: elemen, elemen tanpa isi, teks,
        `raw`, dan `fragment`. Eq dan Show-nya (HTML yang dirender)
        otomatis, jadi `Test.equal` menunjukkan kedua halaman.
      - Elemen biasa `name(attrs, children)`, elemen tanpa isi (`br`,
        `img`, `input`, `meta`, `link`, `hr`, ...) `name(attrs)`.
      - `Html.node(name, attrs, children)` untuk elemen lain, termasuk
        custom element; nama yang tidak sah membuat panic.
      - `Html.toString` menulis `<!DOCTYPE html>` di depan halaman yang
        akarnya `html`.
      - `include Attr.Standard`: `open Html` membawa atribut juga. Elemen
        menang di `title`, `style`, `form`, `label`, `span`, `cite` dan
        `summary`.
    - **Escape:**
      - teks dan nilai atribut di-escape (`& < > " '`);
      - di `script` dan `style`, teks ditulis apa adanya, tetapi `</`
        menjadi `<\/`;
      - URL `javascript:` dan `vbscript:` di `href`, `src`, `action`,
        `formaction`, `poster` dan `cite` menjadi `about:invalid`, seperti
        `html/template` di Go;
      - nama atribut di `Attr.custom` dan `Attr.flag` diperiksa.
    - **`Attr`:**
      - Atribut standar ada di `Attr.Standard`, yang di-`include` oleh
        `Attr` dan `Html`. Nama yang bentrok dengan kata kunci ditulis
        `type_`, `for_`, `open_` dan `as_`.
      - Atribut boolean menerima `bool` dan hilang saat `false`.
      - `data`, `aria`, `classList` (seperti Elm), `custom`, `flag` dan
        `none`.
    - **`Http.Route` (D101):**
      - `Http.Route.get/post/patch/delete(pattern)` adalah route sebagai
        nilai, dan `Http.on(router, route, handler)` memasangnya di router.
      - `Http.Route.path(route, ~params)` mengisi `:name` dengan
        percent-encoding. Parameter yang kurang atau lebih membuat panic.
    - **`Htmx`:**
      - `request(route, ~params)` memberi `hx-get`, `hx-post`, dan
        seterusnya, menurut method route itu.
      - `target` dan `indicator` menerima `This | Id | Closest | Find |
        Next | Previous`; `Id` yang tidak bisa dipakai di selector membuat
        panic.
      - `swap(InnerHTML | OuterHTML | BeforeBegin | AfterBegin | BeforeEnd
        | AfterEnd | Delete | NoSwap)`, `trigger(Click | Submit | Change |
        Input | Load | Revealed | Intersect | Every(d) | Event(name),
        ~delay)`.
      - Juga `select`, `pushUrl`, `confirm`, `vals(Json.t)`, `headers`,
        `boost` dan `swapOob`.
      - Konstruktor ditulis dengan `Htmx.` (`Htmx.BeforeEnd`): Hex mencari
        konstruktor menurut nama, jadi contoh spec diperbaiki.
    - **`Alpine`:**
      - `state(name, v)` memberi `var<'a>` untuk `bool`, `int`, `float`
        dan `string`, lewat trait `Alpine.Literal`. Nama yang bukan nama
        JavaScript, atau kata kunci JavaScript, membuat panic.
      - `data([declare(v), ...])` menulis `x-data`.
      - `toggle(var<bool>, ~on)`, `set(var<'a>, 'a, ~on)`,
        `show(var<bool>)`, `model(var<string>)`, `text(var<'a>)`,
        `class(name, var<bool>)` dan `cloak`.
      - `unchecked(directive, expr)` hanya untuk `x-…`, `@…` dan `:…`.
      - Tipe yang salah (`toggle` pada `var<string>`, `set` dengan nilai
        lain) adalah error compile.
    - **Perbaikan compiler yang ikut:**
      - File test sekarang punya id paket, jadi `pub(package)` stdlib
        bekerja saat modul stdlib pertama kali dimuat dari file test.
      - Tumpukan modul bersarang dikosongkan saat file lain dimuat
        (sebelumnya `encodingError` bisa tercatat di `Net.Socket`).
      - Tipe di modul bersarang dicetak lengkap (`Http.Route.t`) di pesan,
        hover dan `hex doc`.
      - LSP tidak memeriksa `main` di file stdlib (`Html.main` adalah
        elemen).
    - **Doc comment:** memakai `///`. D103 (`/** */` dengan contoh) belum
      dibuat di lexer, jadi komentar ini nanti diubah bersama stdlib
      lainnya.
    - **Test:**
      - `html_pages_render_and_escape`: snapshot halaman dengan htmx,
        Alpine, escape, `javascript:`, script, custom element, dan panic
        untuk nama yang salah;
      - `html_values_in_tests`: `Test.equal` pada `Html.t`;
      - `html_htmx_and_alpine_are_typed`: tipe dan error compile.
- [x] **T129: `Http.html`, body streaming, dan form** (stdlib §5): render
  langsung ke respons dengan chunked transfer, jadi browser mulai
  menggambar sebelum halaman selesai. Form dibaca seperti `FormData`:
  `Http.Request.formData` memberi `Form.t` dengan `get -> option`,
  `getAll` dan `has` (`application/x-www-form-urlencoded`, dan
  `multipart/form-data` untuk field teks). Body request dan respons
  menjadi `bytes` atau stream, tidak lagi `string`. Test: halaman besar yang mulai terkirim sebelum selesai
  dirender, dan form dengan karakter khusus.
  - **Catatan hasil (2026-11-14):**
    - **Body (D104):** `Http.Response.t` memakai `body: Http.Body.t =
      Full(bytes) | Html(Html.t)`.
      - `Http.text`, `json`, `noContent` dan `fetch` memberi `Full`;
        `Http.html(page, ~status=?)` memberi `Html` dengan
        `text/html; charset=utf-8`.
      - `Http.Response.bytes`, `text` dan `json` merender halaman;
        `withMock` juga.
    - **Streaming:**
      - Server menaruh tempat menulis (`http::Stream`) sebagai konteks
        scope request, seperti `Fs.withMemory`, jadi tipe `Handler` tetap
        dan tempat itu ikut task ke worker mana pun.
      - `Http.serve` merender halaman lewat `Html.stream` per sekitar 16 KB
        dan menulis tiap potongan begitu siap.
      - HTTP/1.1 memakai chunked transfer; HTTP/2 mengirim tiap potongan
        sebagai frame data.
      - HTTP/1.0 dan `Http.test` mendapat halaman utuh; `HEAD` mendapat
        kepalanya saja.
      - Body yang berhenti di tengah, misalnya karena panic, memutus
        koneksi HTTP/1.1 tanpa chunk terakhir, atau me-reset stream
        HTTP/2. Klien jadi tahu halamannya terpotong.
      - `toString` dan `stream` memakai satu fungsi render.
    - **Form:** `Http.Request.formData` memberi `result<Form.t,
      httpError>`.
      - `Form.t` seperti `FormData`: `get -> option`, `getAll`, `has`,
        `entries`, `keys`, `values`, dan `Form.fromEntries`.
      - Dibaca di runtime (`http/form.rs`): urlencoded (`+` menjadi spasi,
        `%XX`), dan field teks multipart. Field file dilewati.
      - Content-type lain, atau multipart yang rusak, memberi
        `InvalidForm(pesan)`. Ini varian baru di `httpError`, padanan
        `TypeError` di JS.
    - **Request:** ditambah `Http.Request.bytes`, `text` dan `headers`.
      Request untuk `Http.test` menerima `~headers`, jadi form bisa diuji
      tanpa socket.
    - **Test:**
      - `html_pages_stream_and_forms_read`: halaman 30.000 baris datang
        dalam lebih dari 50 chunk, dan lebih dari separuh waktunya
        berjalan setelah kepala tiba. Kalau dirender utuh, semua byte
        tiba hampir bersamaan. Juga HTTP/1.0, `HEAD`, form urlencoded dan multipart
        dengan `& < > é ✓` dan baris baru, dan JSON yang ditolak.
      - `html_and_forms_in_http_test`.
      - Unit test runtime: streaming HTTP/1.1 (chunk, body yang terpotong,
        HTTP/1.0) dan HTTP/2 (frame data, reset), dan parser form.
- [x] **T130: `hex html-to-hex`** (stdlib §5, overview): potongan HTML
  menjadi kode Hex yang memakai `Html`/`Attr`/`Htmx`, sudah di-format.
  Test: snapshot untuk elemen, atribut htmx, teks, dan HTML yang rusak.
  Dengan D101, atribut `x-*` Alpine menjadi `Alpine.*`, atau
  `Alpine.unchecked` kalau tidak ada padanannya.
  - **Catatan hasil (2026-11-14):**
    - **Perintah:** `hex html-to-hex [file.html]` membaca file atau
      standard input, lalu mencetak `let view = ...` yang sudah di-format
      `hex fmt`, untuk dipakai sesudah `open Html`
      (`hex-cli/src/html_to_hex.rs`).
    - **Parser:** kecil, toleran, dan tanpa dependency baru.
      - Komentar dan doctype dibuang; entity HTML umum dan angka
        di-decode.
      - Isi `script` dan `style` diambil apa adanya.
      - Teks yang hanya spasi di antara elemen dibuang, kecuali di `pre`,
        `textarea`, `script` dan `style`.
      - HTML rusak: elemen yang tidak ditutup ditutup di akhir induknya,
        dan tag penutup yang tidak menutup apa pun dibuang. Keduanya
        dilaporkan di standard error dengan nomor barisnya.
    - **Pemetaan:**
      - Elemen yang ada di `Html` memakai fungsinya; elemen lain menjadi
        `Html.node`.
      - Atribut menjadi fungsi `Attr` dengan tipe nilainya (`required(true)`,
        `maxlength(80)`). Nama yang bentrok menjadi `Attr.title`, dst.
        `data-*` dan `aria-*` menjadi `data`/`aria`, dan sisanya
        `Attr.custom` atau `Attr.flag`.
      - htmx: `hx-get`/`post`/`patch`/`delete` menjadi
        `Htmx.request(Http.Route.get("/x"))`. `hx-target`, `hx-indicator`,
        `hx-swap`, `hx-trigger` (termasuk `delay:` dan `every`),
        `hx-select`, `hx-confirm`, `hx-push-url`, `hx-boost` dan
        `hx-swap-oob` menjadi bentuk bertipenya bila nilainya cocok; sisanya
        `Attr.custom`.
      - Alpine (D101): `x-data` dengan nilai sederhana menjadi
        `let x = Alpine.state(...)` di atas `view` dan `Alpine.data`.
        `x-show`, `x-model`, `x-text`, `x-cloak`, `@event`/`x-on:event`
        dengan `v = !v` atau `v = literal`, dan `:class` dengan satu
        class menjadi fungsi `Alpine`. Sisanya menjadi `Alpine.unchecked`.
        Nama yang bentrok dengan kata kunci Hex mendapat `_` (`open_`).
    - **Test:** `html_to_hex_turns_snippets_into_code`.
      - Snapshot keluaran dan peringatan untuk satu potongan HTML yang
        rusak dengan htmx, Alpine, custom element dan script; dari stdin
        dan dari file hasilnya sama.
      - Kode itu di-build dan dijalankan, dan snapshot HTML-nya sama
        dengan aslinya.
      - Juga unit test entity, string dan nama.


**Status F5 (2026-11-15): selesai.** T128–T130 lolos di macOS: 654 test,
clippy, dan penjaga tanpa regresi (T129 menyentuh runtime). Di Linux
(D47), dari 9797656, `scripts/linux.sh --all` menjalankan arm64 dan amd64
bersamaan dan keduanya lolos: fmt, clippy, 654 test, contoh dengan kedua
backend, dan statistik tanpa regresi, dalam 573 detik.
- **Skrip:** `scripts/linux.sh` sekarang memakai job sebanyak CPU Docker
  (setengahnya per platform dengan `--all`). `--quick` melewati ulangan
  e2e dengan `--release`, contoh `--release` dan statistik.
- **Emulasi:** Docker di sini menjalankan amd64 lewat Rosetta. Di bawah
  beban, tiga test ternyata bergantung pada timing atau pada `read` yang
  diputus sinyal; ketiganya diperbaiki (9797656).

### F6. Database, seperti klien Turso (D95)

- [x] **T131: Antarmuka `Sql`** (stdlib §6, D95):
  - `Sql.t` adalah record fungsi milik driver.
  - `Sql.execute(db, sql, args) -> result<Sql.resultSet, sqlError>`,
    dengan `columns`, `rowsAffected` dan `lastInsertRowid: option<int>`.
  - `Sql.executeMultiple(db, sql)` untuk banyak statement tanpa
    argumen.
  - `Sql.batch(db, statements)`: beberapa statement dalam satu transaksi.
  - `Sql.transaction(db, tx => ...)`, yang di-rollback saat `Error` atau
    panic.
  - Pool koneksi, prepared statement yang di-cache per koneksi, dan
    `sqlError`.
  - Argumen ditulis `[Sql.Int(id), Sql.Text(name)]`. Bentuk persisnya
    diputuskan di sini. Placeholder mengikuti driver.
  - `Sql.dialect(db): Sql.dialect` (`Postgres | Sqlite`), diisi driver,
    untuk `Query` di M6 (D102).
  - **Catatan hasil (2026-11-15):** `lib/std/sql.hex`, dengan bentuk D115.
    - **Nilai:** `Sql.value = Null | Int | Float | Text | Blob | Bool`
      untuk argumen dan isi baris.
    - **Error:** `Sql.sqlError = Connection | Database({code, message}) |
      Decode | NoDriver`, dengan `Sql.message` dan Show.
    - **Hasil:** `Sql.resultSet = {columns, rows: array<array<value>>,
      rowsAffected, lastInsertRowid: option<int>}`; `Sql.get(rs, i,
      column)` membaca satu sel.
    - **Driver (D87):** `Sql.t` adalah record fungsi milik driver:
      - `dialect` (`"sqlite"`, `"postgres"`), yang dipakai D102 di M6;
      - `execute(sql, args, named)` dan `executeMultiple`;
      - `begin()`, yang memberi `Sql.t` pada satu koneksi di dalam
        transaksi, dan fungsi untuk mengakhirinya (`true` untuk commit);
      - `close`.
    - **Ditulis sekali di `Sql` untuk semua driver:**
      - `execute(db, sql, args, ~named=?)`, dengan `~named` untuk
        placeholder `:name`;
      - `transaction(db, tx => ...)`, yang memberi `result<result<'a, 'e>,
        sqlError>`: commit saat `Ok`, rollback saat `Error`, dan rollback
        lalu panic diteruskan saat panic;
      - `batch(db, [Sql.statement(sql, ~args, ~named)])`, semua atau tidak
        sama sekali, di atas `transaction`.
    - **Pool:** `Sql.Pool.make(~max, connect)` dan `Sql.Pool.use(pool, c =>
      ...)`, generik di atas `Channel`.
      - Koneksi dibuka saat dibutuhkan, paling banyak `~max`; task lain
        menunggu.
      - Koneksi yang gagal dengan `Connection`, atau panic, dibuang dan
        dibuka ulang nanti.
      - Dipakai driver yang membuka koneksi sendiri (`hex/postgres`).
        Cache prepared statement per koneksi ada di driver (T135), karena
        bentuknya milik protokolnya.
    - **Test:**
      - `sql_runs_statements_through_a_driver`, dengan driver Hex di
        memori: argumen urut dan bernama, error database, `batch`,
        `transaction` dengan `Error` dan panic, `Sql.get`, dan pool (10
        task, paling banyak 2 koneksi sekaligus, 3 dibuka karena satu
        rusak);
      - snapshot `sql_signatures_like_turso`.
- [x] **T132: `@deriving(sql)`** (stdlib §6): `Sql.rows(rs)` memetakan
  baris ke record, dan argumen bisa dibuat dari record. Aturan kolomnya
  sama dengan `@deriving(table)` di M6 (D102): tipe dasar, `option`
  sebagai `null`, `Date.t` sebagai `timestamptz` di Postgres dan teks ISO
  UTC di SQLite, dan varian tanpa data sebagai teks nama konstruktornya.
  Sisanya diputuskan di tugas ini. Test: snapshot error untuk tipe yang tidak bisa
  jadi kolom, dan kolom yang hilang saat dibaca.
  - **Catatan hasil (2026-11-15):** aturannya D115.
    - **Fungsi:** pada record, resolver membuat `userToSql` dan
      `userFromSql` (`toSql` dan `fromSql` untuk tipe `t`), seperti
      `@deriving(json)`.
      - `toSql(record)` memberi `array<(string, Sql.value)>` untuk
        `~named`; `None` ditulis `Null`.
      - `fromSql(columns, row)` membaca satu baris.
    - **Kolom:** bernama seperti field, dengan `@sql.case` di tipe dan
      `@sql.column` di field.
      - Isinya `int`, `float`, `string`, `bool`, `bytes`, `option`
        salah satunya, atau varian tanpa payload (nama konstruktornya
        sebagai teks). Field lain adalah error compile yang menunjuk
        fieldnya dan menyarankan teks JSON.
      - `bool` juga dibaca dari `0`/`1` SQLite, dan `float` dari `Int`.
    - **`Sql.rows(rs)`:** intrinsik yang memanggil `Sql.rowsWith` dengan
      `fromSql` tipe baris dari tipe hasilnya. Seperti `Flag.parse`,
      checker meminta tipenya diketahui di tempat panggilan, record dengan
      `@deriving(sql)`, dan `Sql.rows` dipanggil langsung.
    - **Error baca:** kolom yang hilang (dengan daftar kolom yang ada),
      `NULL` di field yang bukan `option` (dengan saran), dan nama varian
      yang tidak dikenal memberi `Decode` yang menyebut kolomnya.
    - **Implementasi:** seperti JSON. Checker
      (`hex-types/src/check/sql.rs`) memeriksa field dan memberi tipe;
      codegen (`hex-codegen/src/lower/sql.rs`) menulis badan fungsinya dari
      fungsi kecil `pub(package)` di `std/sql.hex`.
    - **Dua derive sekaligus:** tipe dengan `@deriving(json)` dan
      `@deriving(sql)` membiarkan masing-masing memeriksa atribut field
      miliknya.
    - **Test:**
      - `sql_rows_read_into_derived_records`: kedua arah, `option`,
        field opsional, `bytes`, varian, dan ketiga error baca;
      - snapshot `sql_deriving_checks_its_columns`: field yang tidak bisa
        jadi kolom, varian yang menurunkan `sql`, atribut yang salah,
        atribut tanpa derive, dan `Sql.rows` pada tipe tanpa derive atau
        sebagai nilai.
    - **Penjaga:** tanpa regresi (T132 menyentuh codegen).
- [x] **T133: `Sql.connect` dan driver** (D87): `[sql] schemes` di
  `hex.toml` paket driver; `hex build` meneruskan skema URL ke driver
  dependency yang cocok. Skema tanpa driver memberi error yang menyarankan
  `hex add`. Test: dua driver palsu dalam paket `path`.
  - **Catatan hasil (2026-11-15):** `connect` sebuah driver ada di
    `src/driver.hex` (D116), jadi dipanggil langsung sebagai
    `Postgres.Driver.connect(url)`.
    - **Manifest:** bagian `[sql]` dengan `schemes = ["postgres",
      "postgresql"]`.
      - Daftarnya harus berisi string huruf kecil tanpa `:` atau `//`.
      - Field lain, atau `[sql]` tanpa `schemes`, adalah error yang
        menunjuk barisnya.
      - `DepRoot.sql_schemes` membawanya ke loader.
    - **Resolver:** kalau program memakai `Sql`, setiap dependency
      langsung dengan `schemes` dimuat `Driver`-nya (`sql_drivers`).
    - **Checker:** `Driver.connect` harus `string => result<Sql.t,
      Sql.sqlError>`. Kalau hilang atau tipenya lain, ada error yang
      menunjuk paketnya.
    - **Codegen:** `Sql.connect` adalah intrinsic. Ia dibuat sekali
      sebagai fungsi yang mengambil skema URL (`schemeOf`, huruf kecil)
      dan memanggil `connect` driver pertama yang cocok.
      - Tanpa driver, ia memberi `NoDriver`, dengan saran
        `hex add hex/postgres`, `hex/sqlite` atau `hex/mysql` menurut
        skemanya.
      - URL tanpa skema diberi pesan tersendiri.
    - **Test** (`package.rs`):
      - `sql_connect_finds_drivers_by_scheme`: dua driver palsu dalam
        paket `path`, skema yang tidak dikenal, URL tanpa skema, dan
        driver tanpa `Driver.connect` atau dengan tipe yang lain;
      - snapshot `sql_section_needs_schemes`: `[sql]` tanpa `schemes`,
        nilai yang bukan daftar, dan skema dengan `:`.
- [x] **T134: `hex/sqlite`** (stdlib §8, D86): `rusqlite` dengan SQLite
  bawaan lewat `#[export(blocking)]`, di `packages/sqlite`, diterbitkan ke
  `packages/registry`. Skema `sqlite:` dan `file:`, seperti Turso. Test:
  CRUD, `batch`, transaksi, error constraint, tanpa leak.
  - **Catatan hasil (2026-11-15):** `packages/sqlite` 0.1.0, diterbitkan
    sebagai `hex/sqlite` ke `packages/registry`.
    - **Crate** (`native/`, `rusqlite` 0.42 dengan `bundled`): opaque
      `database` dan `transaction`, varian `value` tanpa `Bool` (dikirim
      sebagai 0 dan 1, karena `bool` tidak menyeberang), dan record
      `answer` dan `failure`. Semua panggilan memakai
      `#[export(blocking)]`, kecuali `close`.
      - **Koneksi:** database file punya pool berisi 2–8 koneksi
        (menurut jumlah CPU), dengan `busy_timeout` 5 detik.
        `:memory:` hanya punya satu koneksi, karena setiap koneksi
        adalah database sendiri. Panggilan menunggu selama koneksinya
        dipakai transaksi.
      - **Transaksi:** dimulai dengan `BEGIN IMMEDIATE`, seperti
        transaksi tulis Turso. Kalau dibuang tanpa `finish`, ia
        di-rollback dan koneksinya kembali ke pool.
      - **Tulis di luar transaksi** (0.1.2, ditemukan saat verifikasi F6
        di Linux): pernyataan yang menulis dibungkus `BEGIN IMMEDIATE`
        dan `COMMIT`. Tanpa itu, ia mulai sebagai pembaca. Saat koneksi
        lain sedang menulis, SQLite langsung menolak naiknya ke penulis
        dengan `SQLITE_BUSY`, tanpa menunggu `busy_timeout`. Test-nya
        kini 8 task × 50 insert ke satu file.
      - **Giliran menulis** (0.1.3): di bawah beban penuh di Linux,
        `busy_timeout` SQLite masih membiarkan beberapa penulis menunggu
        lebih dari 5 detik, karena ia mengecek berulang dengan jeda yang
        makin panjang dan tidak adil. Sekarang setiap database punya
        giliran tulis dalam proses (`Mutex` dan `Condvar`). Pernyataan
        tulis, `executeMultiple`, dan transaksi dari `begin` sampai
        `finish` (atau sampai dibuang) memegangnya, jadi penulis antre
        sesuai urutan. Menunggu lebih dari 30 detik memberi `SQLITE_BUSY`
        dengan saran, alih-alih deadlock, misalnya kalau menulis lewat
        database di luar transaksi milik task itu sendiri.
      - **Argumen:** posisi untuk `?`. Argumen bernama mengisi `:name`,
        `@name` atau `$name`, dan nama yang tidak dipakai pernyataan
        dilewati, jadi satu `toSql` cukup untuk setiap pernyataan.
        Jumlah argumen posisi yang salah memberi `SQLITE_RANGE`.
      - **`lastInsertRowid`:** ada kalau pernyataan diawali `INSERT`
        atau `REPLACE` dan mengubah baris.
      - **Error:** kode diperpanjang SQLite, seperti
        `SQLITE_CONSTRAINT_UNIQUE`, menjadi `Database`. File yang tidak
        bisa dibuka atau database yang sudah ditutup menjadi
        `Connection`.
      - **URL:** `sqlite:app.db`, `file:app.db`, `file:///abs/a.db`,
        dan `sqlite::memory:`. Query seperti `?mode=ro` diteruskan
        sebagai URI ke SQLite.
    - **`src/driver.hex`:** `connect` membungkus fungsi crate menjadi
      `Sql.t` dan mengubah nilai antara `Native.value` dan `Sql.value`.
      Di dalam transaksi, `begin` memberi error.
    - **`hex-ffi` dari registry (D117):** crate menulis
      `hex-ffi = "0.0.1"`. `hex build` menambah `--config
      patch.crates-io.hex-ffi.path=...` hanya untuk crate seperti itu,
      dengan jalur dari `HEX_FFI_DIR`, `hex-ffi/` di samping `hex`, atau
      sumber compiler. Reference §13 mencatatnya.
    - **Perbaikan `[native]`:**
      - Koma setelah parameter terakhir (gaya rustfmt) dibaca.
      - Fungsi yang namanya kata kunci Hex (`open`) ditolak dengan
        saran mengganti namanya, alih-alih membuat `native.hex` rusak.
    - **Test** (`package.rs`):
      - `sqlite_driver_runs_statements`: CRUD dengan argumen posisi dan
        bernama, `Sql.rows` ke record `@deriving(sql)`, error
        constraint, tabel yang tidak ada, jumlah argumen yang salah,
        `batch` dan `transaction` semua atau tidak sama sekali,
        transaksi bersarang, database yang ditutup, delapan task
        menulis satu file, dan URL yang salah, dengan
        `HEX_LEAK_CHECK`;
      - `sqlite_driver_from_the_registry`: `hex add hex/sqlite` dari
        `packages/registry`, lalu build dari cache;
      - unit test crate (URL, `INSERT`), `split_params`, dan deteksi
        `hex-ffi` tanpa jalur.
      - Crate dibangun di `target/hex-sqlite`, supaya SQLite tidak
        dikompilasi ulang setiap kali test jalan.
- [x] **T135: `hex/postgres`** (stdlib §8, D86): protokol wire v3 dalam
  Hex di atas `Net` dan `Tls` (upgrade lewat `Tls.connect(~socket)`),
  autentikasi SCRAM-SHA-256 (`Crypto.pbkdf2Sha256`, `hmacSha256`),
  prepared statement, pool. Test: PostgreSQL di Docker, query paralel dari
  banyak task, koneksi putus.
  - **Catatan hasil (2026-11-15):** `packages/postgres` 0.1.0, ditulis
    seluruhnya dalam Hex, diterbitkan sebagai `hex/postgres` ke
    `packages/registry`.
    - **`Sql.Pool` (D118):** `connect` dan `release(~broken)`, seperti
      `pool.connect()` dan `client.release(err)` node-postgres. `use`
      ditulis di atas keduanya.
    - **Modul:**
      - `Wire`: pesan protokol 3.0 dan pembacanya. Sisa data yang belum
        dibaca dibawa sebagai nilai (`inbox`) dari pesan ke pesan.
      - `Scram`: SCRAM-SHA-256 tanpa channel binding. Tanda tangan
        server diperiksa dengan `Crypto.equal`.
      - `Config`: URL seperti `pg-connection-string`.
        - `sslmode=disable` (atau tidak ada) memakai TCP biasa.
        - `prefer`, `require`, `verify-ca` dan `verify-full` memakai TLS
          dengan sertifikat yang diperiksa, seperti node-postgres.
          `no-verify` memakai TLS tanpa memeriksa sertifikat.
        - `sslrootcert`, `max` (10 secara default), `application_name`
          dan `connect_timeout` juga dibaca.
      - `Named`: `:name` menjadi `$n` setelah argumen posisi. Teks dalam
        kutip, komentar, dollar quote dan cast `::` dilewati.
      - `Connection`: buka koneksi, TLS lewat `SSLRequest` lalu
        `Tls.connect(~socket)`, autentikasi (SCRAM atau password biasa;
        md5 ditolak dengan saran), query extended dan simple.
      - `Driver`: `connect` memberi `Sql.t` di atas pool. Koneksi pertama
        dibuka saat itu juga, jadi alamat atau password yang salah
        langsung menjadi error.
    - **Statement:** disiapkan sekali per koneksi, dengan kunci teks SQL
      dan tipe argumennya, paling banyak 256. Statement berikutnya
      disiapkan tanpa nama setiap kali.
      - Statement baru dikirim sebagai `Parse`, `Describe`, `Bind`,
        `Execute` dan `Sync` dalam satu round trip. Statement yang sudah
        ada hanya `Bind`, `Execute` dan `Sync`.
      - SQLSTATE `0A000` atau `26000` menghapus statement itu dari cache.
    - **Nilai:**
      - Argumen dikirim sebagai teks tanpa tipe, seperti node-postgres,
        supaya server memakai tipe yang dibutuhkan pernyataannya (`int4`
        untuk `pg_terminate_backend($1)`, `timestamptz`, `jsonb`).
        Pengecualiannya `Blob`, yang dikirim biner sebagai `bytea`.
        Dengan `int8`, fungsi yang menerima `int4` tidak ditemukan.
      - Kolom dibaca sebagai teks. `int2`, `int4`, `int8` dan `oid`
        menjadi `Int`; `float4` dan `float8` menjadi `Float`; `bool`
        menjadi `Bool`; `bytea` menjadi `Blob`; tipe lain, termasuk
        `numeric`, menjadi `Text`, seperti node-postgres.
      - `rowsAffected` diambil dari tag `INSERT`, `UPDATE`, `DELETE`,
        `MERGE` dan `COPY`. `lastInsertRowid` selalu `None`; pakai
        `returning`.
    - **Error:** `ErrorResponse` menjadi `Database` dengan SQLSTATE
      sebagai kodenya dan `detail` di pesannya. Jaringan, TLS dan
      autentikasi yang tidak didukung menjadi `Connection`, yang membuat
      pool membuang koneksi itu.
    - **Transaksi:** `begin` meminjam koneksi dengan `Sql.Pool.connect`
      dan menjalankan `BEGIN`. `finish` menjalankan `COMMIT` atau
      `ROLLBACK`, lalu mengembalikan koneksinya. Di dalam transaksi,
      `begin` memberi `25001`.
    - **`close`:** panggilan berikutnya memberi `Connection`. Koneksi
      yang menganggur ditutup saat pool dilepas, karena `Sql.Pool` belum
      punya `close`.
    - **Test:** `postgres_driver_runs_statements` (`package.rs`) jalan
      kalau `HEX_TEST_POSTGRES` berisi URL server. Kalau tidak, ia
      dilewati. `scripts/postgres.sh` menjalankan PostgreSQL 17 di
      Docker dengan TLS (sertifikat self-signed image itu), lalu
      menjalankan test itu. Isinya:
      - CRUD dengan `$n` dan `:name` (`toSql`), `Sql.rows`, dan
        tipe-tipe kolom;
      - SQLSTATE `23505`, `42601`, `22P02` dan `23502`;
      - `batch` dan `transaction`, termasuk error di dalam transaksi
        dan transaksi bersarang;
      - 20 task di atas 4 koneksi (`pg_stat_activity` menunjukkan 4);
      - koneksi yang diputus server (`pg_terminate_backend`): satu error
        `Connection`, lalu koneksi baru;
      - TLS tanpa pemeriksaan, sertifikat yang tidak dipercaya, password
        yang salah (`28P01`), port yang tertutup, `close`, dan
        `HEX_LEAK_CHECK`;
      - `:name` di dalam kutip dan komentar, dan cast `:a::int`.
      - `postgres_driver_from_the_registry` jalan tanpa server:
        `hex add hex/postgres`, build dari cache, dan port yang tertutup
        menjadi `Connection`.
    - `Sql.Pool` diuji di `sql_runs_statements_through_a_driver`:
      koneksi dipegang di luar `use`, lalu dikembalikan dan dibuang.
    - **`hex fmt`:** sumber kedua paket sekarang mengikuti `hex fmt`,
      seperti `sql.hex` dan `http.hex`. Karena itu `hex/sqlite` terbit
      lagi sebagai 0.1.1; isinya sama dengan 0.1.0.
- [x] **T136: Benchmark database** (overview, Benchmarks and targets):
  single dan multiple query gaya TechEmpower, Hex lawan Go dengan
  PostgreSQL yang sama, masuk `bench/suite.sh` dan penjaganya.
  - **Catatan hasil (2026-11-15):** `bench/db/run.sh`.
    - **Database:** PostgreSQL 17 di kontainer sendiri
      (`hex-bench-postgres`, port 55433), dengan tabel `World` berisi
      10.000 baris. Kontainernya dihapus di akhir.
    - **Server:**
      - `bench/db/hex`: `hex/postgres` lewat dependency `path`, dengan
        `@deriving(json, sql)`.
      - `bench/db/go`: net/http dengan pgx v5 (dipilih pengguna). Ia
        modul Go tersendiri (`go 1.25`), supaya server HTTP di
        `bench/http/go` tetap jalan dengan Go 1.19 di image Linux.
      - Kedua server memakai 32 koneksi.
    - **Test:**
      - `/db` mengambil satu baris acak.
      - `/queries/20` mengambil 20 baris. Jumlahnya ada di path, karena
        handler Hex belum bisa membaca query string (`Http.Request` tidak
        punya URL-nya).
      - Beban: 64 koneksi, Hex dan Go bergantian, seperti `bench/http/run.sh`.
    - **`bench/suite.sh`:** menjalankannya setelah HTTP, dengan nama
      `db.<test>.64.<server>.rps`. Penjaga menilai Hex dari rasionya
      terhadap Go. Baris-barisnya ditambahkan ke baseline macOS dari satu
      run `ROUNDS=3`, tanpa mengganti angka lain. Linux tetap
      `--stats-only`, jadi tidak butuh Docker.
    - **Hasil di mesin ini (req/s, Hex/Go):**
      - single: 22.635 lawan 26.290 (0,86);
      - 20 query: 1.176 lawan 1.552 (0,76).
      - Run lain memberi 0,82 dan 0,97; angka database lebih berisik
        daripada HTTP.
    - **Yang bisa dipercepat nanti:** `Sql.Pool.use` memakai `Channel`
      dan `Task.isolate` untuk setiap statement, dan p99 Hex lebih tinggi
      pada test single.

**Status F6 (2026-11-15): selesai.** T131–T136 lolos di macOS: 666 test,
clippy, dan penjaga tanpa regresi (penjaga kini ikut mengukur database).
Test PostgreSQL jalan lewat `scripts/postgres.sh`. Di Linux (D47), amd64
lolos penuh (666 test) dan arm64 lolos penuh dari 8cba5b7 (666 test,
statistik tanpa regresi). Test `hex/sqlite` 0.1.3 juga lolos di amd64.
- **Ditemukan di Linux:**
  - `hex/sqlite` bisa kena `SQLITE_BUSY` saat banyak task menulis ke satu
    file. Diperbaiki di 0.1.2 (`BEGIN IMMEDIATE`) dan 0.1.3 (giliran
    tulis dalam proses); lihat catatan T134.
  - Test `Sql.Pool` mencetak nomor koneksi yang bergantung pada urutan
    task. Sekarang ia mencetak hal yang benar di urutan mana pun.
- **Masih rapuh di emulasi amd64** (bukan dari F6, dan lolos saat diulang
  sendiri): `cancelled_tasks_stop_and_release_what_they_hold` (batas
  waktu) dan `bytes::tests::text_array_and_order` (hitungan objek hidup,
  karena test lain di crate itu tidak mengambil `test_lock`).
- **Verifikasi:** dijalankan dari git worktree commit-nya, supaya pekerjaan
  yang belum di-commit di checkout utama tidak ikut terbaca.

### F7. Test, profil dan CLI

- [x] **T137: `Bench` dan `hex test -bench`** (stdlib §6–7): fungsi
  `bench...` dengan `Bench.loop`, waktu per iterasi dan alokasi per
  iterasi (dari `HEX_STATS`), seperti Go. Test: snapshot keluaran dengan
  waktu yang disamarkan.
  - **Catatan hasil (2026-11-15):**
    - **Nama:** fungsi `bench...` di file `_test.hex` dikumpulkan seperti
      `test...` dan `example...` (`is_bench_name`, `res.benches`). Ia
      harus `() => unit`; kalau tidak, ada error yang menyarankan
      `() => Bench.loop(() => ...)`.
    - **`Bench.loop(f)`** (`lib/std/bench.hex`): bertanya ke runtime
      (`hex_bench_next`) berapa iterasi untuk ronde berikutnya. Panic di
      luar benchmark.
    - **Ronde** (`hex-runtime/src/bench.rs`), seperti Go:
      - Mulai dari 1, lalu prediksi dari ronde sebelumnya ditambah 20%,
        paling sedikit satu lebih dan paling banyak 100 kali, sampai satu
        ronde selama `-benchtime` (1 detik).
      - `-benchtime 100x` menjalankan satu ronde berisi 100.
      - Ronde terakhir adalah ukurannya: ns, byte dan alokasi heap per
        iterasi dari semua thread. Penghitung `HEX_STATS` dinyalakan
        tanpa laporannya di akhir program (`enable_quietly`).
    - **Runner:** dengan `-bench pola` (`.` untuk semua), benchmark jalan
      setelah test, satu per satu, masing-masing di task sendiri dengan
      konteks `Case`, jadi `Test.equal` di dalamnya juga bisa gagal.
      - Satu baris per benchmark dicetak begitu ia selesai, rata kiri
        seperti `go test -bench`.
      - Benchmark yang tidak memanggil `Bench.loop`, atau gagal cek,
        menjadi `--- FAIL`.
      - Baris akhir menyebut benchmark-nya: `ok    pkg  1 test, 2
        benchmarks`, atau `1 of 4 benchmarks failed`.
    - **CLI:** `hex test -bench <pola> -benchtime <waktu>`. Waktunya
      `1s`, `500ms`, `2m` atau `100x`; nilai lain adalah error pemakaian.
      Spec §7 kini menyebut `-benchtime` dan bentuk keluarannya.
    - **Test:**
      - `hex_test_runs_benchmarks` (e2e), dengan snapshot yang waktunya
        disamarkan. Isinya `-benchtime 100x` (iterasi dan alokasi
        tetap), waktu `20ms` yang membuat ronde tumbuh, tanpa `-bench`,
        `-benchtime` yang salah, tanda tangan yang salah, benchmark tanpa
        `Bench.loop` atau yang gagal cek, `Bench.loop` di dalam test, dan
        `HEX_LEAK_CHECK`;
      - unit test runtime untuk `-benchtime`, prediksi ronde, dan baris
        laporan.
    - Benchmark dibangun seperti test, dengan Cranelift; `--release`
      untuk `hex test` belum ada.
- [x] **T138: `hex test -fuzz`** (stdlib §7, D91): input dari tipe
  parameter, shrinking, korpus di `testdata/fuzz/` yang dijalankan ulang
  sebagai test biasa. Test: target yang gagal untuk string tertentu
  ditemukan dan diperkecil, lalu korpusnya dijalankan ulang.
  - **Catatan hasil (2026-11-15):** bentuk korpus D124 (JSON).
    - **Target:** fungsi `fuzz...` di file `_test.hex`, dengan parameter
      posisi dan hasil `unit`.
      - Tipe parameternya angka (`int`, `float`), `bool`, `char`,
        `string`, `bytes`, `array`, `option`, `result`, tuple, serta
        record dan varian (rekursif juga) yang tersusun dari itu.
      - Tipe lain adalah error compile yang menyebut bagian yang tidak
        bisa dibuat. Angka lebar tetap (`i32`, `u8`) dan tipe generik
        belum didukung.
    - **Generator** (`hex-runtime/src/fuzz.rs`), seperti Hypothesis:
      - Compiler memberi deskripsi tipe parameter sebagai JSON
        (`lower/fuzz.rs`). Runtime menulis input sebagai JSON dari
        deretan pilihan.
      - Pilihan 0 selalu nilai paling sederhana: 0, `""`, `[]`, `None`,
        dan kasus varian yang tidak butuh dirinya lagi. Array bersarang
        makin pendek, dan kedalaman dibatasi 8.
    - **Menjalankan:** `Fuzz.register` (stdlib) membaca JSON itu dengan
      reader `@deriving(json)`, yang kini juga bisa membaca record dan
      varian tanpa derive, tuple, `bytes`, `char` dan `result`. Lalu ia
      memanggil target; target dengan beberapa parameter lewat adapter
      tuple.
    - **Shrinking:** memendekkan dan menurunkan pilihan, tanpa logika per
      tipe:
      - menghapus potongan (separuh, seperempat, … sampai 1);
      - binary search per pilihan, lalu dikurangi dua (karena zigzag);
      - panjang dikurangi satu sambil satu elemen dihapus.
      - Batasnya 30 detik. Contoh di test selalu sampai ke input minimal
        `[Rect({w: 51, h: -1})], None` dalam kurang dari 1 detik.
    - **Korpus:** `testdata/fuzz/<nama>/<16 hex sha256>` di samping file
      test, berisi `hex fuzz v1` lalu satu nilai JSON per parameter.
      - Tanpa `-fuzz`, setiap file jalan sebagai subtest
        `<nama>/<file>`. File yang rusak gagal dengan nama dan
        alasannya.
    - **CLI:** `-fuzz pola` harus cocok dengan tepat satu target.
      `-fuzztime 30s` atau `10000x`; tanpa itu, jalan sampai gagal atau
      dihentikan.
      - Kemajuan ditulis ke stderr setiap 3 detik.
      - `HEX_FUZZ_SEED` mengulang run yang sama.
    - **Test:**
      - `hex_test_fuzzes_targets` (e2e), dengan snapshot: target yang
        lolos dengan `3000x`, target yang gagal lalu disimpan dan
        diperkecil, korpus sebagai subtest, file korpus yang rusak,
        `-fuzz` yang tidak cocok atau cocok dengan banyak target,
        parameter fungsi, dan `HEX_LEAK_CHECK`;
      - unit test runtime: pilihan 0, nilai dari pilihan, nilai acak
        yang selalu JSON valid, shrinking sampai minimal, dan bentuk
        file korpus.
    - **Penjaga:** dua kali menandai `compile.hex.ms` (rasio +14%) dan
      HTTP plaintext 256 (rasio -5%). Saat itu mesin sedang sibuk (load
      15–18), dan waktu Go juga naik 46%. A/B langsung pada build debug
      proyek 100.000 baris, bergantian dengan `hex` dari HEAD, memberi
      7,6 detik untuk keduanya. T138 hanya mengubah runner test, bukan
      jalur server.
- [x] **T139: `hex prof`** (overview, Performance plan): sampler di runtime
  (timer per worker, stack Hex lewat frame pointer dan tabel kode), fungsi
  terpanas, dan salinan besar yang tidak terduga dari statistik
  copy-on-write. Format keluaran diputuskan di tugas ini. Test: program
  dengan satu fungsi panas yang muncul di urutan pertama.
  - **Catatan hasil (2026-11-15):** bentuk D125.
    - **Cara pakai:** `hex prof [--release] [-o <file>] [<file.hex>]
      [-- argumen...]` membangun program ke direktori sementara,
      menjalankannya dengan `HEX_PROF`, lalu menulis `hex.pprof`
      (protobuf `profile.proto` tanpa gzip) dan ringkasan di stderr.
      - Ringkasan: fungsi Hex terpanas (`self` dan `total`), tempat
        alokasi heap, dan salinan copy-on-write per tempat, masing-masing
        10 teratas.
      - `go tool pprof` membacanya: tipe sampel `cpu`, `alloc_space`,
        `copy_space` dan lainnya, dengan nama fungsi yang sudah terisi.
      - Status keluar sama dengan program. Ctrl-C ke server menutupnya
        dengan rapi, dan profilnya tetap ditulis; `hex prof` memasang
        handler kosong untuk SIGINT, yang tidak diwariskan ke program.
    - **Runtime** (`hex-runtime/src/prof.rs`):
      - Thread `hex-prof` mengirim `SIGPROF` (`pthread_kill`) 1000 kali
        per detik (`HEX_PROF_HZ`) ke thread yang sedang menjalankan task.
        `task::resume` mencatat region stack task-nya.
      - Handler membaca pc/fp/sp (dan lr di arm64) dari `ucontext`.
        Ia berjalan di rantai frame pointer, hanya di dalam stack task
        itu, maksimal 64 frame. Hasilnya masuk ring per thread, tanpa
        alokasi atau lock.
      - Alokasi heap disampel di `alloc::object` dan `alloc::buffer`:
        jarak acak eksponensial dengan rata-rata 512 KiB, dan bobot
        seperti `scaleHeapSample` Go.
      - Salinan dicatat di `hex_array_copy` dan `hex_bytes_copy`.
      - Saat profiling mati, biayanya satu load dan branch di alokasi
        dan di setiap pergantian task.
    - **Nama:** CLI membaca tabel simbol binary dengan crate `object`
      (fitur baca ELF dan Mach-O; crate-nya sudah ada lewat Cranelift).
      - Simbol `hx<i>_...` dipetakan ke nama IR fungsi ke-i
        (`Hot.spin`, `Array.make<int>`). Simbol Rust lama (`_ZN`)
        di-demangle.
      - Jarak geser ASLR dihitung dari alamat `hex_start` yang ditulis
        runtime.
    - **Frame pointer di runtime:** di x86-64 Linux Rust tidak
      menyimpannya secara bawaan. Akibatnya walk dari dalam runtime
      kehilangan fungsi Hex pemanggilnya: salinan tercatat di `Hot.main`,
      bukan `Hot.grow`. Karena itu `.cargo/config.toml` memasang
      `-C force-frame-pointers=yes` untuk target itu. macOS dan arm64
      sudah menyimpannya.
    - **Linux** (arm64 dan amd64, dari worktree commit): `hex_prof` lulus
      di debug dan release. Yang gagal saat kedua platform jalan
      bersamaan, karena load: `m2_acceptance_todo_api` (batas 60 detik
      `hex dev`), `shared_updates_run_one_at_a_time`, `http2` "parallel"
      dan hitungan `Sql.Pool`. Dijalankan sendiri, semuanya lulus.
    - **`--release`:** LLVM meng-inline fungsi kecil, jadi waktunya
      tercatat di pemanggilnya, sampai ke `hex_main`. Ini dijelaskan di
      `--help` dan di spec (stdlib §7, Profiling).
    - **Test:**
      - Unit runtime: ring, walk frame pointer palsu, `HEX_PROF_HZ`, dan
        rata-rata jarak sampel.
      - Unit CLI: snapshot ringkasan, isi pesan pprof, file mentah,
        nama simbol, ukuran.
      - e2e `hex_prof_shows_the_hot_function_first`: `Hot.spin` di
        urutan pertama, dan 50 salinan 38,1 MiB di `Hot.main >
        Hot.grow`. Di run release, keduanya di `hex_main`. Program yang
        gagal tetap diprofil dan status keluarnya diteruskan.
      - Dicoba manual: `go tool pprof -top` pada profil debug dan
        release, dan `examples/todo-api` yang dihentikan dengan SIGINT.
      - Overhead pada program contoh di bawah 3% (0,37 detik vs 0,38
        detik).
    - **Penjaga:** menandai `rebuild.hex.ms` saat load mesin 15–19.
      A/B bergantian binary HEAD dan T139, rebuild proyek 100.000 baris
      setelah satu perubahan, lima kali: median 3,51 detik vs 3,46 detik;
      `trees` juga sama. Nama fungsi untuk `hex prof` hanya dikumpulkan
      saat `hex prof`, bukan di setiap build.
- [x] **T140: Sisa `Flag`** (stdlib §6, D39): yang di luar subset D39,
  diputuskan di tugas ini. Test: snapshot `--help` dan error.
  - **Catatan hasil (2026-11-15):** isi D126, ketujuhnya.
    - **Fitur:**
      - `-h`/`--help` memberi `Error(Help(text))`. `main` yang
        mengembalikannya (langsung atau sebagai cause) mencetak teksnya
        ke stdout dan keluar dengan 0.
      - `flagError` tampil sebagai kalimat, dengan "did you mean" (jarak
        edit ≤ 2) untuk flag panjang yang tidak dikenal.
        `UnknownFlag` sekarang `{flag, suggestion}`.
      - Atribut `@flag.short`, `@flag.name`, `@flag.help` dan
        `@flag.rest`.
      - `--no-x` untuk `bool`; field `array` untuk flag berulang; pilihan
        dari varian tanpa payload, ditulis kebab-case.
    - **Bentuk baru:** parser yang dulu ditulis tangan di IR (688 baris,
      `lower/flags.rs`) sekarang Hex: `Flag.run` di `std/flag.hex`.
      - Compiler hanya memberi `Flag.addSpec` per field, writer JSON
        record (untuk `~defaults`), `Json.objectAt`, dan reader JSON
        record.
      - `run` membaca argumen ke bentuk JSON record di atas field
        default, lalu reader membangun record-nya.
      - Writer JSON sekarang juga menulis record tanpa
        `@deriving(json)` dengan nama field-nya sendiri.
    - **Runtime:** `hex_flag_program` (nama `argv[0]` tanpa direktori,
      untuk baris usage), `hex_flag_asked`/`hex_flag_pending` (teks
      bantuan yang diminta). `hex_main` memanggil `Flag.reportMain`
      hanya kalau program memuat `Flag`.
    - **Checker** (`check/flags.rs`): tipe yang boleh, atribut, nama
      atau short yang dipakai dua field, dan `--help`/`-h` yang
      dicadangkan. `@flag.*` tanpa `@deriving(flags)` adalah error.
    - **Spec:** stdlib §6, subbagian Command-line flags.
    - **Test:**
      - checker `flag_attributes_and_types`;
      - e2e `flags_from_the_command_line`: binary sungguhan dengan 13
        baris perintah, termasuk `--help` dan semua error, sebagai
        snapshot, dengan `HEX_LEAK_CHECK`;
      - `flags_parse_without_a_server` sekarang snapshot dengan pesan
        baru. Perilakunya sama.
    - **Penjaga:** menandai compile, rebuild dan HTTP plaintext saat load
      mesin 21; Go juga melambat. A/B binary HEAD dan T140: compile dari
      nol median 7,96 vs 8,01 detik, rebuild 3,60 vs 3,62 detik. Tidak ada
      program benchmark yang memakai `Flag`.

**Status F7 (2026-11-15): selesai.** T137–T140 lolos di macOS (semua test,
clippy, dan penjaga: yang ditandai saat load tinggi sama besar di A/B
dengan HEAD). Di Linux, `--quick` lolos penuh di arm64 dan amd64 (690
test). Pemeriksaan penuh di akhir fase lolos kecuali dua test database
dari F6 yang bergantung waktu; keduanya lolos saat diulang sendiri:
- `sqlite_driver_runs_statements` (arm64): 1 dari 400 tulisan serentak
  kena `SQLITE_BUSY` saat kedua platform jalan bersamaan.
- `sql_runs_statements_through_a_driver` (amd64): hitungan koneksi
  `Sql.Pool` "opened 3" kadang 2.
- **Cara kerja baru:** per tugas `scripts/linux.sh --all --quick`;
  pemeriksaan penuh sekali di akhir fase.
- **Test yang distabilkan** (2026-11-16): lima test yang lolos sendiri
  tetapi gagal saat mesin sibuk (load 15–21) atau di emulasi amd64 kini
  tidak bergantung waktu, dan tetap memeriksa hal yang sama:
  - `sql_runs_statements_through_a_driver`: urutan `Sql.Pool` dibuat pasti
    lewat channel. Pemakaian pertama menunggu pemakaian kedua masuk, lalu
    rusak; yang kedua menunggu koneksi rusak itu kembali, jadi pemakaian
    yang masih antre selalu membuka penggantinya ("opened 3, at most 2 at
    once", snapshot tidak berubah).
  - `sqlite_driver_runs_statements`: bug sungguhan di `hex/sqlite`,
    diperbaiki di 0.1.4. Bacaan, termasuk `prepare` yang membaca skema di
    koneksi baru, mengambil kunci baca SQLite tanpa giliran menulis; saat
    penulis lain menulis beruntun, busy handler SQLite bisa terus meleset
    sampai `busy_timeout` habis. Direproduksi dengan `busy_timeout` 30 ms
    di bawah beban: 5 dari 15 run kehilangan tulisan, semuanya di
    `prepare`. Kini bacaan di luar transaksi yang kena `SQLITE_BUSY`
    menunggu giliran lalu diulang (ia belum mengubah apa pun); argumen
    di-bind dengan pinjaman supaya bisa dipakai lagi. Setelahnya 25 dari
    25 run lolos, juga dengan pembaca serentak.
  - `shared_updates_run_one_at_a_time`: kunci ditahan lewat channel sampai
    update yang menunggu kena timeout; update yang dihentikan saat `f`
    berjalan kini tidur semenit, jauh di atas batas 30 detik untuk seluruh
    run (dulu 5 detik melawan batas 3 detik).
  - `m2_acceptance_todo_api`: menunggu `listening on` dan soketnya sampai
    server hilang (pipa tertutup, atau `hex dev` menunggu perubahan),
    bukan 60 dan 5 detik; batas 600 detik hanya penjaga kalau hang. Di run
    `--release` pipa dibaca sampai habis, bukan `sleep` 200 ms.
  - `http2_serves_and_fetches_over_one_connection`: tiap permintaan
    dijawab setelah ke-20-nya tiba di server, dan yang menunggu sia-sia
    menjawab `alone`; `parallel` dihitung dari jawaban, bukan stopwatch.
  Kelimanya lolos di macOS pada load sampai 64. Di Linux, `--quick` lolos
  penuh di arm64 dan amd64 (690 test masing-masing).

### F8. Platform

- [x] **T141: `hex build --target` untuk macOS dan Linux** (overview, D88):
  triple target, codegen per target (Cranelift dan LLVM), `zig cc` sebagai
  linker silang, runtime per target, Linux silang dengan musl statis.
  Error yang jelas kalau `zig` atau runtime target tidak ada. Test: build
  silang ke keempat target Unix, dijalankan di Docker dan macOS.
  - **Catatan hasil (2026-11-16):** rincian di D127.
    - **Target:** `x86_64-linux`, `aarch64-linux`, `x86_64-macos` dan
      `aarch64-macos` (`arm64` = `aarch64`).
      - `hex-codegen/src/target.rs` memberi triple Rust, LLVM dan zig.
      - Tanpa `--target`, build tetap untuk prosesor host sendiri. Dengan
        `--target`, untuk baseline prosesor target itu.
    - **Codegen:**
      - Cranelift memakai `isa::lookup_by_name`; fitur `x86` dan `arm64`
        sekarang ikut dikompilasi.
      - LLVM memakai `object_for` dengan semua target diinisialisasi.
      - Nama section kode Hex dipilih menurut OS target, bukan host.
        inkwell, di host macOS, menambah koma ke nama section ELF
        (`,hex_code`), jadi section-nya kini dipasang lewat
        `LLVMSetSection` langsung.
      - Cache Cranelift per target: `target/cache/<nama>-<target>`.
    - **Link** (`hex-cli/src/link.rs`):
      - macOS → macOS lain: `cc -arch`, `-mmacosx-version-min=11.0`.
      - Linux dari mana pun: `zig cc -target <arch>-linux-musl -static
        -lunwind`. musl Rust tidak membawa unwinder; zig membangunnya.
      - macOS dari Linux: `zig cc` dengan `SDKROOT`; tanpanya, error.
      - Runtime dan alat dicek sebelum kompilasi, dengan pesan yang
        menyebut letaknya atau cara memasang `zig`.
    - **Runtime per target:**
      - `scripts/runtimes.sh` membangun keempatnya ke
        `<dir hex>/runtimes/<target>/`, dengan `scripts/zig-cc` (membuang
        `--target=` yang ditambahkan cc-rs) dan `scripts/zig-ar`.
      - Crate `[native]` di-build dengan `cargo --target` dan wrapper yang
        sama, ditulis ke `target/hex-tools` milik crate itu. Dicoba dengan
        `hex/sqlite`, yang membawa C SQLite, untuk `aarch64-linux`, dan
        dijalankan di Docker.
    - **Docker:** image `hex-linux` mendapat zig 0.17.1 dan target musl
      Rust. Pemeriksaan penuh (`linux-check.sh`) menjalankan
      `scripts/cross.sh --no-docker`.
    - **Test:**
      - `cross_build_errors_say_what_is_missing` (snapshot, selalu
        jalan);
      - `cross_builds_for_every_target` (dengan `HEX_TEST_CROSS`, lewat
        `scripts/cross.sh`): `fib.hex` untuk keempat target, debug dan
        `--release`. Binary macOS dijalankan di sini (x86-64 lewat
        Rosetta), binary Linux di Docker arm64 dan amd64.
      - Dicoba manual di Docker: `examples/todo-api` (HTTP, epoll) untuk
        `aarch64-linux --release`, dan panic dengan unwinding di debug
        dan release pada kedua arsitektur.
    - **Linux:** `--quick` lolos di arm64 dan amd64 (696 test), dengan
      image baru yang membawa zig. `scripts/cross.sh` di dalam kedua
      container membangun runtime musl kedua arsitektur, membangun
      `fib.hex` untuk kedua target Linux, dan menjalankan yang sesuai
      dengan arsitektur container-nya.
    - **Penjaga:** menandai HTTP plaintext 256 (−9% terhadap Go) saat load
      18,5. Server benchmark dibangun dengan binary HEAD dan T141: section
      `__hexcode` dan `__text`-nya identik byte per byte, jadi itu noise.
- [ ] **T142: Lapisan platform di runtime** (D88). **Ditunda (D113)**
  bersama Windows, karena lapisan ini hanya menyiapkan port Windows.
  Isinya: stack, guard page, pergantian konteks, signal dan path di
  balik satu modul `platform`, tanpa mengubah perilaku Unix. Test: suite
  lengkap dan penjaga di macOS dan Linux.
- [ ] **T143: Runtime untuk Windows x86-64** (D88). **Ditunda (D113).**
  Isinya: stack `VirtualAlloc` dengan guard page, pergantian konteks
  Windows x64, Ctrl+C dan penutupan konsol sebagai pengganti SIGTERM,
  `mio` dengan IOCP, path.
  Test: suite runtime di bawah Wine di Docker.
- [ ] **T144: Program untuk Windows** (D88). **Ditunda (D113).** Isinya:
  `hex build --target x86_64-windows`, konvensi panggilan dan objek COFF
  di kedua backend, unwinding panic, `examples/m1` dan
  `examples/todo-api` di bawah Wine.
- [x] **T145: Binary jadi untuk paket native** (reference §13, D89):
  `hex publish --native-targets`, prebuilt per target di arsip, dipakai
  tanpa toolchain Rust, dicek checksum-nya seperti file lain. Test: paket
  native dipakai di Docker tanpa `cargo`.
  - **Catatan hasil (2026-11-16):** rincian di D128.
    - **Publish:** `hex publish --native-targets all` (atau daftar dengan
      koma) membangun crate `[native]` dalam mode release untuk enam
      target: keempat target `--target` (Linux musl), ditambah
      `x86_64-linux-gnu` dan `aarch64-linux-gnu` (glibc 2.28 lewat zig)
      untuk build Linux biasa.
      - Hasilnya disiapkan di `target/hex-publish/` paket, jadi working
        tree tidak berubah. Lalu ditaruh di arsip sebagai
        `<crate>/prebuilt/<target>/lib.a`, dengan `prebuilt/hex.toml` yang
        mencatat versi `hex`.
      - Arsip memakai checksum dan pemeriksaan file yang sama
        (`.hex-files`). `tar` di macOS kini memakai `--no-xattrs`, supaya
        GNU tar tidak memperingatkan `com.apple.provenance`.
    - **Pemakaian:** `native::prepare` memakai `prebuilt/<target>/lib.a`
      untuk target build-nya kalau dibuat oleh versi `hex` yang sama.
      Itu didahulukan walaupun `cargo` terpasang.
      - Kalau tidak ada, crate dibangun dari sumber.
      - Tanpa `cargo`: error yang menyebut target yang tersedia, atau
        versi `hex` yang membuatnya.
      - Binding `src/native.hex` tetap dibuat `hex` dari sumber crate,
        tanpa `cargo`.
    - **Ukuran:** library tanpa LTO sekitar 6 MB terkompresi per target,
      karena std Rust ikut. Paket kecil dengan enam target: arsip 37 MB.
      - LTO sempat dicoba (1,4 MB per target). Hasilnya: std tergabung ke
        satu object yang simbolnya bentrok dengan runtime di GNU ld.
        Duplikat tidak bisa diizinkan lewat zig.
      - Sesuai D128, `hex/sqlite` di `packages/registry/` tetap tanpa
        binary jadi.
    - **Test:** `a_prebuilt_native_package_needs_no_cargo` (package.rs):
      - publish dengan binary jadi untuk host ke registry sementara;
      - isi arsip dicek;
      - program pemakai di-build dengan `PATH=/usr/bin:/bin` (tanpa
        `cargo`) dan dijalankan;
      - versi tanpa binary jadi gagal dengan pesan yang jelas.
      Test ini lolos di macOS dan Linux arm64.
    - **Dicoba manual:** paket yang di-publish di macOS dengan keenam
      target dipakai di Docker arm64 dan amd64 tanpa `cargo` (glibc). Dari
      macOS, ia di-build dengan `--target aarch64-linux` (musl) dan
      dijalankan di Docker.

**Status F8 (2026-11-17): selesai.** T141 dan T145 lolos di macOS, dan
pemeriksaan penuh Linux lolos di amd64 (700 test) dan arm64 dari ef00b6d.
Di arm64, kedua platform yang dibangun bersamaan membuat linker kehabisan
memori VM Docker (signal 9), jadi arm64 diulang sendiri. T142–T144
ditunda bersama Windows (D113).

### F9. `Date` (D92)

- [x] **T153: `Date`** (stdlib §4, D92), di `std`:
  - **Fungsi:** `now`, `make`, `fromTime`, `fromString` (ISO 8601,
    `option`), `local`, `utc`, getter dan setter lokal dan UTC (setter
    lewat D9, nilai dinormalkan seperti JS), `getTimezoneOffset`,
    `toISOString`, dan `Time.toDate`.
  - **Zona lokal:** dibaca dari `TZ` dan database zona sistem. Crate
    (mis. `tz-rs`) atau parser TZif sendiri ditanyakan dulu sebelum
    mulai.
  - **Test:** dibandingkan dengan `Date` di Node untuk beberapa zona
    (`TZ=...`), di macOS dan Linux.
  - **Catatan hasil (2026-11-16):** zona lokal lewat `tz-rs` (D129).
    - **`std/date.hex`:** `Date.t` adalah milidetik sejak 1970 dalam batas
      ±8,64e15, seperti JS. Kalender (Gregorian proleptik, algoritma
      Hinnant) dan normalisasi `MakeDay`/`MakeTime` ditulis di Hex.
      - `now`, `make`, `fromTime`, `local` dan `utc` (`~day`, `~hours`,
        … dengan default). Tahun 0–99 dibaca 1900–1999, seperti JS.
      - Getter lokal dan UTC, `getTimezoneOffset` (menit, dibulatkan ke
        nol), `toISOString` (juga ±YYYYYY), dan Show = `toISOString`.
      - Setter `set...` dan `setUTC...` mengubah `let mut` lewat D9, dengan
        tabel `DATE_INOUT` seperti `Url`.
      - `fromString` membaca bentuk ISO 8601 yang dibaca V8: tanggal saja
        berarti UTC, waktu tanpa offset berarti lokal, offset `±HH:mm`
        atau `±HHmm`, `T`/`t`/spasi, dan tanggal 31 di bulan mana pun
        dinormalkan. Bentuk lama V8 di luar ISO menjadi `None`.
      - Nilai di luar batas: `fromString` memberi `None`; konstruktor dan
        setter panic.
      - `Time.toDate` ada di `time.hex`.
    - **Runtime** (`date.rs`):
      - `hex_date_offset` dan `hex_date_local_to_utc`, dengan aturan
        `UTC(t)` ECMAScript: waktu yang muncul dua kali memakai yang lebih
        awal; waktu yang dilompati memakai offset dari sebelum lompatan.
      - `TZ` dibaca sendiri seperti glibc dan Node: nama zona, `:nama`,
        aturan POSIX; kosong atau tidak dikenal berarti UTC. `local()`
        milik tz-rs hanya membaca `/etc/localtime`.
    - **Test:**
      - unit runtime: DST New York, lompatan dan ulangan, `TZ`;
      - e2e `dates_match_javascript`: `tests/date_cases.hex`, 59 baris,
        di lima zona. Snapshot-nya persis keluaran Node 24 untuk
        `tests/date_cases.js`.
      - Dicoba juga di London dan Jakarta, dan hasilnya sama dengan Node.


### F11. Perbaikan setelah tinjauan kode (2026-11-15)

Tinjauan seluruh kode yang sudah ditulis (runtime, codegen, CLI dan
paket) menemukan bug yang lolos dari test. Temuan R6 dan R7 sudah
direproduksi; yang lain dicek dengan membaca kode. Keputusan baru: D119,
D120, D121. F11 selesai sebelum T146.

Cara kerja F11:

- **Berurutan, satu R per kali, satu commit per R**, di checkout utama
  atau paling banyak satu worktree. Setiap worktree membawa `target/`
  sendiri (3 GB, sampai 26 GB dengan build Linux dan sanitizer), dan
  empat worktree paralel menghabiskan disk.
- **Docker:** pakai volume target Linux bersama
  (`hex-linux-target-arm64`); jangan menyalinnya ke volume baru, karena
  disk VM Docker ikut penuh.
- R6–R13 menyentuh codegen atau runtime: `bench/check.sh` dijalankan, dan
  test-nya lolos di macOS dan Linux (arm64 dan x86-64).

- [x] **R6: Panic saat bagian sebuah place sedang diambil keluar**
  (codegen, kedua backend). Paling berat: satu indeks yang salah
  menghentikan seluruh proses, bukan hanya task-nya.
  - **Masalah:** `take_all` (`hex-codegen/src/lower.rs`) membaca bagian
    lalu melepas referensi induknya (`DecField`, `DecElement`). Slot induk
    masih menunjuk ke bagian itu sampai `put_back` menyimpannya lagi. Di
    antaranya ada kode yang bisa panic: `check_bounds` langkah berikutnya,
    callback `change` di `modify` (termasuk `replace_with` yang memanggil
    kode Hex: comparator `Array.sort`, `toReversed`, `filled`, setter
    `Url` dan `Headers`), dan titik budget tempat task yang dibatalkan
    berhenti. Saat unwind, `OnPanic` melepas bagian itu, lalu drop
    induknya melepas field yang sama lagi.
  - **Gejala:** `x.items[n] = ...` dengan `n` di luar batas berhenti
    dengan `null reference produced` (`object.rs:103`, status 134), bukan
    `panic: index...` dan status 101. `grid[0][n] = ...` segfault di
    `--release`.
  - **Perbaikan:** semua `check_bounds` sebelum `DecField`/`DecElement`
    pertama; untuk `modify`, lubangnya tetap memegang referensi (cek
    unik terhadap hitungan 2) atau diisi penanda yang dilewati drop dan
    `dec`. Hati-hati dengan `make_unique` yang menukar salinan.
  - **Test (kedua backend, `HEX_LEAK_CHECK` bersih):** field array di
    luar batas; hal yang sama di dalam `Task.isolate` (task lain jalan
    terus); `grid[0][n]`; `let mut` yang ditangkap closure
    (`[1]->Array.forEach(_ => xs[n] = "q")`); comparator `Array.sort` yang
    panic; `Task.timeout` di sekitar sort dengan comparator yang tidak
    berhenti.
  - **Catatan hasil (2026-11-17):**
    - **Indeks dulu:** `check_place` (`lower.rs`) mengecek semua indeks
      sebuah place, termasuk langkah terakhir `assign`, sebelum `take_all`
      mengambil bagian mana pun. Bagian-bagian dibaca biasa di situ (RC
      pass melepasnya), hanya untuk menemukan array-nya.
    - **Lubang berisi null:** `take_all` mengisi slot induk dengan null
      (U64 nol, tidak dihitung RC) setelah `DecField`/`DecElement`, dan
      `hex_dec` melewati null. Jadi panic di callback `modify`
      (comparator, `replace_with`), task yang dibatalkan di titik budget,
      atau kehabisan memori melepas bagian itu sekali saja, lewat
      variabelnya, bukan lagi bersama induknya. `put_back` menimpa null
      seperti sebelumnya.
    - **Test (`a_panic_while_a_place_changes_stops_only_its_task`, kedua
      backend, `HEX_LEAK_CHECK`):** `x.items[n]` di `Task.isolate`,
      `x.grid[1][n]`, `let mut` yang diubah closure, comparator yang panic
      saat `x.items->Array.sort`, `Task.timeout` yang membatalkan sort
      dengan comparator yang tidak berhenti, serta jalur biasa yang tetap
      di tempat. Di `main`, hasilnya pesan panic dan status 101.
    - **Penjaga** (juga untuk T153): menandai HTTP plaintext 256 saat load
      16–20, seperti di T139–T141. `trees`, yang paling banyak memanggil
      `hex_dec`, malah lebih cepat. A/B server benchmark antara binary
      sebelum T153 dan sesudah R6, empat ronde bergantian: median sekitar
      146 rb req/s untuk keduanya.

- [x] **R7: Ukuran objek yang overflow** (runtime).
  - **Array:** `buffer` (`array.rs:61`), `own_buffer` dan
    `hex_array_copy` menghitung `cap * size` tanpa cek.
    `Array.make(2^61+1, "x")` membuat proses abort (runtime debug), atau
    di runtime release menjadi buffer 8 byte lalu menulis melewati
    batasnya. Perbaikan: `checked_mul`, overflow menjadi panic
    `out of memory` yang sama dengan `Array.make(2^60, "x")`.
  - **`String.repeat`:** `hex_string_repeat` memakai `str::repeat`, yang
    panic di dalam fungsi `extern "C"` kalau `len * count` overflow, dan
    proses abort. Menjadi panic Hex biasa.
  - Ukuran lain di runtime dicek dengan pola yang sama.
  - **Test:** kedua nilai `Array.make` di atas, dan `String.repeat`
    raksasa di dalam `Task.isolate`.
  - **Catatan hasil (2026-11-17):**
    - **Array:** `buffer` memakai `checked_mul`; overflow menjadi
      `panic: out of memory` dengan status 101, sama dengan alokasi yang
      ditolak mimalloc. `hex_array_push_slot` memakai `saturating_mul`.
      Ukuran yang lain dihitung dari buffer yang sudah ada, jadi tidak
      bisa overflow.
    - **String:** `new_uninit` memakai `checked_add`. `hex_string_repeat`
      tidak lagi memakai `str::repeat` (panic di fungsi `extern "C"` dan
      abort); ia memakai `new_uninit` dan `copy_nonoverlapping`.
      `String.repeat` di Hex sudah panic sebelum memanggilnya kalau
      `length * count` bisa melewati 2^61 karakter, jadi
      `Task.isolate` bisa menangkapnya.
    - **Bytes:** `reserve` memakai `checked_add` dan
      `checked_next_power_of_two` dengan batas `isize::MAX`, sebelum
      `Vec::reserve` sempat panic di dalam `extern "C"`.
    - **Test (`sizes_too_big_are_out_of_memory_not_corruption`, kedua
      backend):** `Array.make(2^61+1, "x")` dan `Array.make(2^60, "x")`
      keduanya `panic: out of memory` dengan status 101; `String.repeat`
      raksasa di `Task.isolate` menjadi `Error` dan program jalan terus.
    - **Penjaga** (R7 dan R8, load 21–27): semua angka ditandai, Go juga.
      A/B bergantian dengan binary sebelum T153: `trees` median 3,17 vs
      2,81 detik, JSON 0,22 vs 0,23 detik, HTTP plaintext 256 baru sama
      atau lebih cepat di keempat ronde.

- [x] **R8: Waker dipanggil setelah task-nya dibebaskan** (runtime,
  race).
  - **Masalah:** job di `blocking.rs` menulis `finished = true` lalu
    memanggil `waker.wake()`. Task bisa melihat `done` tanpa park,
    selesai, dan dibebaskan di antara kedua langkah itu; `Waker::wake`
    (`task.rs`) lalu membaca `task.state` dari memori yang sudah bebas
    dan bisa mengantrekan pointer yang menggantung. Sama di `reactor.rs`:
    `fire_due` menulis `timer.fired` di luar mutex waker, dan
    `sleep_unless_cancelled` kembali tanpa mengambil mutex itu.
  - **Perbaikan:** tanda dan wake di bawah satu mutex, dan task mengambil
    mutex itu sebelum lanjut, seperti `Channel` dan `Shared`.
  - **Test:** stres dengan banyak task pendek yang memanggil
    `Task.sleep(0)` dan `Fs`, dengan sanitizer kalau bisa.
  - **Catatan hasil (2026-11-17):**
    - **`blocking.rs`:** hasil job dan `wake()` sekarang di bawah satu
      mutex, dan task mengambil hasilnya lewat mutex itu. `AtomicBool`
      `done` dihapus. Task tidak bisa melihat hasilnya, lanjut, lalu
      dibebaskan sebelum `wake()` selesai.
    - **`reactor.rs`:** `fire_due` menulis `fired` dan memanggil `wake`
      di bawah mutex waker timer. `sleep_unless_cancelled` selalu
      mengambil mutex itu sebelum lanjut, baik timer sudah berbunyi
      maupun dibatalkan. Dengan itu, wake yang sedang berjalan ditunggu
      sampai selesai.
    - **Test:** `many_short_tasks_that_sleep_and_read_files`, 3000 task
      dengan `Task.sleep(~ms=0)` dan `Fs.readText` di 8 worker, tiga kali.
      Sanitizer tidak dipakai: target thread-sanitizer Rust butuh
      nightly.
    - **Penjaga** (lihat R7): semua angka ditandai, Go juga.
      A/B bergantian dengan binary sebelum T153: `trees` median 3,17 vs
      2,81 detik, JSON 0,22 vs 0,23 detik, HTTP plaintext 256 baru sama
      atau lebih cepat di keempat ronde.

- [x] **R9: HTTP/2: rapid reset dan backpressure** (`http/h2.rs`).
  - **Rapid reset:** setiap stream mendapat task, handler jalan sampai
    selesai walau stream di-reset, dan `active` hanya dipakai untuk cek
    idle. h2 membebaskan slot stream saat stream ditutup, jadi
    HEADERS lalu RST_STREAM berulang menjalankan handler tanpa batas di
    satu koneksi. Perbaikan: paling banyak `MAX_STREAMS` handler per
    koneksi (berhenti `accept` sampai ada yang selesai), dan scope
    handler dibatalkan saat `poll_reset` menyala.
  - **Backpressure:** `Chunks::write` memanggil `send_data` tanpa
    `reserve_capacity`/`poll_capacity`, jadi klien dengan window 0
    membuat server menampung seluruh body. Menulis menunggu window dalam
    batas waktu menulis, seperti HTTP/1.1; `answer()` juga mendapat batas
    waktu menulis.
  - **Test:** klien h2 yang menerima-lalu-reset berulang (jumlah handler
    tetap terbatas), dan klien dengan window 0.
  - **Catatan hasil (2026-11-17):**
    - **Rapid reset:** task koneksi menyimpan daftar stream yang
      handlernya jalan (`Open`, paling banyak `MAX_STREAMS`).
      - Setiap kali ia di-poll, ia melihat `poll_reset` setiap stream.
        Stream yang di-reset klien dibatalkan lewat scope miliknya
        (`Cancel::inside`, di dalam `state.work`).
      - Selama ada `MAX_STREAMS` handler, koneksi hanya digerakkan
        (`poll_closed`) tanpa `accept`. Handler yang selesai membangunkan
        task koneksi.
      - Respons stream yang dibatalkan tidak dikirim.
    - **Backpressure:** `send_body` menulis sebesar window yang diberikan
      (`reserve_capacity`/`poll_capacity`), menunggu paling lama
      `write_time`. Dipakai oleh `Chunks` dan `answer()`; kalau waktunya
      habis, stream di-reset.
    - **Waker bersama:** h2 menyimpan satu waker untuk sisi kirim sebuah
      stream, dipakai `poll_reset` maupun `poll_capacity`. Jadi task
      koneksi menggantikan waker task stream, dan body 3 MB macet setelah
      65.535 byte. `Fanout` didaftarkan oleh keduanya dan membangunkan
      keduanya.
    - **Test (`h2.rs`):**
      - `reset_streams_cancel_their_handlers_and_stay_bounded`: 400 kali,
        stream dibuka, ditunggu sampai handlernya jalan, lalu di-reset;
        semua handler dibatalkan, dan tanpa pembatalan 144 masih jalan
        setelah 3 detik.
      - `a_client_that_reads_nothing_times_out_the_write`: klien dengan
        window 0 mendapat RST_STREAM(CANCEL) setelah `write_time`.
    - **Penjaga:** menandai HTTP plaintext dan `db.queries20` saat load
      26–31, sementara test lain jalan. R9 hanya mengubah jalur HTTP/2,
      yang tidak dipakai benchmark mana pun. A/B HTTP/1.1 di R6–R8 sudah
      menunjukkan angka yang sama.

- [x] **R10: Batas koneksi server** (D120): batas dari `RLIMIT_NOFILE`
  dikurangi cadangan (10%, paling sedikit 64); saat penuh server berhenti
  `accept` dan koneksi idle terlama ditutup. Handshake TLS dan head
  request pertama dalam batas header (10 detik). `Net.serve` dan
  `Tls.serve` memakai batas yang sama, dan `accept` yang gagal karena
  EMFILE menunggu koneksi tertutup, bukan tidur 10 ms. Dicatat di stdlib
  §5. **Test:** batas descriptor kecil (`setrlimit`), koneksi lebih banyak
  dari batas, dan klien yang diam setelah TCP.
  - **Catatan hasil (2026-11-17):** `hex-runtime/src/conns.rs`.
    - **Batas:** `limit()` adalah `RLIMIT_NOFILE` soft dikurangi cadangan
      (sepersepuluh, paling sedikit 64), dihitung sekali. `Slot` menghitung
      koneksi terbuka di `Http.serve`, `Net.serve` dan `Tls.serve`
      bersama-sama.
    - **Saat penuh:** loop `accept` memanggil `wait_for_room`. HTTP lebih
      dulu menutup koneksi idle terlama (`evict_idlest`), lalu menunggu
      ada `Slot` yang dilepas, dengan park dan bukan tidur; pembatalan saat
      shutdown tetap berlaku.
    - **EMFILE:** `accept` yang gagal menunggu sampai ada koneksi tertutup
      atau satu detik, bukan tidur 10 ms.
    - **Koneksi idle:** setiap koneksi HTTP/1.1 didaftarkan sekali saat
      dibuka (`Idle`), dengan scope miliknya di dalam `state.idle`.
      Menunggu request hanya menulis cap waktu atomik, jadi jalur
      keep-alive tidak mendapat mutex atau alokasi baru per request.
    - **Batas waktu koneksi baru:** handshake TLS dan head request
      pertama sejak koneksi dibuka dalam `header_time` (10 detik),
      demikian juga handshake dan stream pertama HTTP/2. Request
      berikutnya tetap memakai idle 60 detik.
    - **Spec:** stdlib §5, butir Connection limit.
    - **Test:**
      - unit `the_limit_leaves_a_reserve`;
      - e2e `a_server_at_its_connection_limit_closes_idle_ones`:
        `ulimit -n 128` (batas 64), 150 klien diam, request baru tetap
        dijawab, klien diam pertama langsung ditutup, dan yang terakhir
        ditutup setelah sekitar 10 detik.
    - **Penjaga:** jalur keep-alive HTTP/1.1 berubah, jadi diukur A/B
      bergantian dengan binary sebelum T153. 256 koneksi, tiga ronde:
      median baru 156 rb vs 137 rb req/s. 64 koneksi, enam ronde: median
      baru sekitar 153 rb vs 141 rb req/s. Tidak lebih lambat.
    - **Ditemukan di Linux amd64 (di bawah load):** koneksi terbaru
      ditutup setelah 2,5 detik. Urutan "idle terlama" dihitung sejak
      task koneksi mulai menunggu, dan di bawah load task mulai tidak
      berurutan. Sekarang `Idle` didaftarkan di loop `accept`, jadi
      urutannya menurut waktu koneksi diterima.

- [x] **R11: Batas bawaan `Http.fetch`** (D121): tanpa `~timeout`, head
  jawaban dalam 300 detik dan jeda body paling lama 300 detik
  (`Error(TimedOut)`); body paling besar 64 MB
  (`Error(InvalidResponse(...))`) untuk content-length, sampai koneksi
  ditutup, chunked dan HTTP/2. Rangkaian jawaban 1xx dibatasi. Dicatat di
  stdlib §5. **Test:** server yang tidak menjawab, body tanpa akhir, dan
  1xx tanpa akhir, dengan waktu yang dipendekkan lewat konfigurasi test.
  - **Catatan hasil (2026-11-17):**
    - **Batas:** `client::patience()`: head 300 detik, jeda body 300
      detik, body 64 MB, dan 32 jawaban 1xx. Berlaku dengan atau tanpa
      `~timeout`; yang lebih cepat yang dipakai (`sooner`). Test bisa
      memendekkannya lewat `HEX_FETCH_HEAD_MS`, `HEX_FETCH_GAP_MS` dan
      `HEX_FETCH_MAX_BODY`.
    - **HTTP/1.1:** head dibaca sampai `head_deadline`, setiap `fill`
      body sampai jeda berikutnya. Content-length di atas batas langsung
      ditolak. Body sampai koneksi ditutup dicek setiap `fill`, dan
      chunked lewat `Limits.body_bytes` (`Reject::TooLarge`).
    - **HTTP/2:** `exchange` dipecah menjadi kirim, head (sampai batas
      head) dan body (satu `block_on` per potongan dengan batas jeda),
      dengan batas ukuran yang sama.
    - **Spec:** stdlib §5, butir Client.
    - **Test (e2e):**
      - `fetch_gives_up_on_answers_without_end`: server Rust yang diam,
        yang berhenti di tengah body, yang mengirim body terlalu besar
        (content-length, chunked, sampai ditutup), dan yang mengirim
        103 tanpa akhir;
      - `fetch_over_http2_keeps_the_body_limit`: batas body lewat HTTP/2.

- [x] **R12: Direktori sementara yang bisa ditebak** (CLI). `hex dev`
  (`dev.rs`), `hex test` (`test.rs`) dan `build.rs` memakai
  `/tmp/hex-dev-<pid>`, `hex-test-<pid>-<nama>` dan `hex-<pid>-<stem>.o`.
  `create_dir_all` tidak gagal kalau direktorinya sudah dibuat pengguna
  lain, yang lalu bisa menukar binary sebelum dijalankan. Perbaikan:
  direktori privat (mode 0700, nama acak, gagal kalau sudah ada) atau di
  bawah `target/`, dan dihapus sesudahnya. Crate baru (mis. `tempfile`)
  ditanyakan dulu. **Test:** direktori yang sudah ada tidak dipakai.
  - **Catatan hasil (2026-11-17):** tanpa crate baru.
    - `cli::TempDir` membuat direktori di temp sistem dengan nama acak
      (kunci hash acak std, dicampur waktu), mode 0700 lewat
      `DirBuilderExt`, dan gagal kalau nama itu sudah ada (dicoba lagi
      dengan nama lain). Direktorinya dihapus saat `TempDir` di-drop.
    - Dipakai `hex dev` (binary yang dijalankan), `hex test` (binary
      test), `build` (file objek, sebelum di-link) dan `hex prof`.
    - **Test:** unit `temporary_directories_are_private_and_new`: dua nama
      berbeda, mode 0700, direktori yang sudah ada ditolak
      (`AlreadyExists`), dan terhapus saat drop.

- [x] **R13: Reactor, scope dan arena** (runtime).
  - **Timer yang dihentikan** tetap di heap `due` sampai tenggatnya
    (`remove_timer` hanya menghapus dari `pending`). Setiap tunggu
    `accept` menambah entri 1 jam, jadi heap tumbuh dengan banyaknya
    koneksi, di bawah satu mutex global. Perbaikan: entri dibuang
    (pemadatan saat heap jauh lebih besar dari `pending`, atau timer
    wheel).
  - **Tunggu di scope bersama O(N²):** `park_until` (`scope.rs`)
    menjalankan `retain` di bawah mutex scope untuk setiap tunggu socket,
    dan semua koneksi berbagi satu scope; `Scope::with_context` juga
    `retain` per request. Perbaikan: waiter dengan id di slab atau map.
  - **Scope yang sudah selesai:** task yang memegang handle scope bisa
    menambah anak setelah `wait` melihat `running == 0` (hasil anak
    bocor, panic-nya hilang). Perbaikan: tanda `closed` di bawah lock
    state, dicek di `hex_task_spawn`.
  - **Tag arena berulang** setelah 2^31 arena (`arena.rs`,
    `% (1<<31)`), jadi arena dalam bisa mendapat tag arena luar yang
    masih hidup. Perbaikan: tag lebih lebar, atau tidak memberi tag yang
    sedang dipakai task itu.
  - **Test:** ukuran heap timer tetap terbatas saat koneksi datang dan
    pergi; angka `bench/` sebelum dan sesudah untuk tunggu socket; spawn
    ke scope yang sudah selesai ditolak.
  - **Catatan hasil (2026-11-17):**
    - **Timer:** `remove_timer` memadatkan heap `due` saat isinya lebih
      dari dua kali `pending` ditambah 64 (`BinaryHeap::retain`), jadi
      biayanya teramortisasi O(1) per timer yang dihentikan.
    - **Tunggu di scope:** `waiting` dan `inner` menjadi `HashMap` dengan
      kunci, jadi menambah dan menghapus O(1). Setiap `Scope` menghapus
      dirinya dari induknya saat di-drop, menggantikan `retain` per
      request.
    - **Scope yang selesai:** `State.closed` dipasang di bawah lock yang
      melihat `running == 0`. `hex_task_spawn` mengeceknya di bawah lock
      yang sama; kalau sudah tertutup, closure dilepas dan hasilnya -1,
      seperti scope yang sudah tidak ada di tabel.
    - **Tag arena:** `enter` mengulang mengambil nomor selama tag-nya
      dipakai arena di sekelilingnya pada task itu.
    - **Test (unit runtime):**
      - `stopped_timers_do_not_pile_up`: 10.000 timer satu jam yang
        dihentikan, dan heap tetap kecil;
      - `scopes_take_themselves_out_of_the_one_around`;
      - `a_scope_that_has_ended_takes_no_more_tasks`: spawn ditolak dan
        closure tidak bocor;
      - `a_tag_that_comes_round_is_not_one_of_an_arena_around`.
    - **Angka** (HTTP plaintext, A/B bergantian dengan binary sebelum
      T153, empat ronde, load mesin 5–6): 1024 koneksi median 157 rb vs
      139 rb req/s (sekitar 13% lebih cepat); 256 koneksi 164 rb vs 160 rb
      req/s.

- [x] **R14: Crate native dari registry** (D119).
  - `hex publish` menyertakan `Cargo.lock` crate native dan menolak paket
    native tanpa itu; crate dari registry dibuild dengan `cargo --locked`
    (crate sendiri dan paket `path` tidak). Arsip lama tanpa
    `Cargo.lock` dibuild seperti sekarang dengan peringatan. `hex/sqlite`
    diterbitkan ulang sebagai 0.1.1 dengan `Cargo.lock`.
  - `generated()` (`registry.rs`) mengizinkan `native/target/` dan
    `native/Cargo.lock` saja, jadi paket dengan `[native] crate = "ffi"`
    gagal di build kedua ("was changed after it was downloaded"). Memakai
    jalur crate dari manifest.
  - Jalur `[native] crate` paket yang diunduh diperiksa saat dimuat (tanpa
    `..` atau jalur absolut), tidak hanya saat `hex publish`.
  - **Test:** publish dan build dua kali dari registry lokal, dengan
    crate di `native/` dan di folder lain; arsip tanpa `Cargo.lock`
    memberi peringatan; snapshot error untuk jalur crate yang keluar.
  - **Catatan hasil (2026-11-17):**
    - **Publish:** `package_files` menyertakan `Cargo.lock` crate native
      dan menolak paket native tanpa itu. Lock-nya ditulis saat paket itu
      di-build sekali, misalnya sebagai dependency path.
    - **Build:** `registry::locked_native` melihat `.hex-files` paket
      yang diekstrak. Kalau arsipnya membawa lock, `cargo --locked`
      dipakai. Kalau tidak, build seperti dulu dengan peringatan. Paket
      sendiri dan paket path tidak dikunci. Kegagalan `--locked` diberi
      petunjuk bahwa lock paket tidak cocok dengan versi `hex` ini.
    - **`generated()`** memakai jalur crate dari manifest, jadi
      `[native] crate = "ffi"` tidak lagi gagal di build kedua. Lock yang
      dibawa arsip ikut dicek checksum-nya; hanya lock arsip lama yang
      boleh ditulis cargo.
    - **Jalur crate** paket yang diunduh dicek di `fetch` dan `cached`
      (`native_crate`): tanpa `..` atau jalur absolut.
    - **`hex/sqlite` 0.1.5** diterbitkan dengan `Cargo.lock` (0.1.1–0.1.4
      sudah terpakai). `packages/sqlite/native/Cargo.lock` sekarang ikut
      di git, dan baris `.gitignore`-nya dihapus.
    - **Spec:** reference §13, butir Locked versions.
    - **Test:** `native_crates_from_a_registry_build_locked`
      (package.rs):
      - publish tanpa lock ditolak;
      - dua paket (crate di `native/` dan di `ffi/`) dipublish, lalu
        di-build dua kali dari registry tanpa peringatan;
      - arsip buatan tangan tanpa lock tetap bisa di-build, dengan
        peringatan;
      - arsip dengan `crate = "../../outside"` ditolak (snapshot).
      `sqlite_driver_from_the_registry` kini memakai 0.1.5 tanpa
      peringatan.

- [x] **R15: Cache, `hex.lock` dan LSP** (CLI, `hex-types`).
  - **Tanpa jaringan:** `fetch` membaca `index.toml` sebelum melihat cache
    dan `solve` memuat semua katalog di `Pins::Exact`, jadi setiap build
    memanggil `curl` dan build offline gagal. Dengan `hex.lock` yang cocok
    dan cache lengkap (dicek dengan sha256 di lock), build tanpa
    registry.
  - **`hex.lock` diperiksa:** `parse_lock` tidak memeriksa nama dan versi,
    dan `cached()` (jalur editor) tidak menolak `/` atau `..` seperti
    `fetch`. Error yang jelas dengan baris.
  - **LSP:** setiap pemeriksaan ulang menjalankan `check_tree` atas semua
    dependency di cache, termasuk `native/target/` cargo, dengan sha256
    setiap file; `rename` mengulanginya per file. `target/` dilewati dan
    hasilnya disimpan sampai pohonnya berubah.
  - **Test:** build offline dengan cache lengkap; snapshot error lock
    dengan versi `1.0.0/../x`.
  - **Catatan hasil (2026-11-17):**
    - **Tanpa jaringan:** kalau `hex.lock` cocok dengan `hex.toml` dan
      `registry::cache_is_complete` benar (setiap arsip di cache punya
      sha256 yang sama dengan lock, dan pohon hasil ekstraknya utuh),
      `resolve_versions` tidak memanggil `solve`, dan paket diambil lewat
      `cached()`. Tidak ada `index.toml` yang dibaca. Kalau ada yang
      kurang atau berubah, jalur lama (registry) dipakai.
      - Registry berupa direktori tetap dicek keberadaannya di awal;
        yang diuji adalah registry URL.
    - **`hex.lock` diperiksa:** `parse_lock` menolak nama yang bukan id
      paket, versi yang bukan `x.y.z` dan checksum yang bukan sha256,
      dengan nomor barisnya. `cached()` menolak versi seperti itu juga.
    - **Pemeriksaan pohon:** `check_tree` tidak lagi menelusuri
      `<crate>/target/`. Pohon yang sudah lolos diingat lewat ukuran dan
      waktu ubah tiap file; selama itu sama, file tidak dibaca ulang. Ini
      berlaku untuk LSP (setiap pemeriksaan ulang dan `rename`) dan CLI.
    - **Test:**
      - `a_current_lock_and_a_full_cache_need_no_registry` (package.rs):
        build kedua jalan setelah registry dihapus; lock dengan versi
        `0.1.0/../x` ditolak (snapshot); file cache yang diubah membuat
        build kembali bertanya ke registry.
      - unit `an_extracted_tree_is_checked_without_cargos_output`.
    - **Perubahan perilaku:** versi di registry yang checksum-nya diubah
      tidak lagi ditolak selama lock cocok dan cache lengkap, karena
      registry tidak ditanya sama sekali (seperti Cargo). Begitu registry
      ditanya, misalnya dengan cache kosong, versi itu tetap ditolak.
      Test `a_version_is_fetched_from_the_local_registry` disesuaikan.

- [x] **R16: Stdlib dikenali dari akarnya, bukan dari jalurnya**
  (`stdlib::is_source`, dipakai `resolve.rs`). Sekarang file apa pun di
  `.../lib/std/<nama>.hex` mendapat aturan stdlib: `pub let` tanpa isi
  lolos, cek decorator dilewati, dan `template_instance` menulis ulang
  `lib/std/float.hex` milik pengguna. Modul dependency
  `Foo.Lib.Std.Array` juga kena. **Test:** modul pengguna
  `Lib.Std.String` diperiksa seperti modul biasa.
  - **Catatan hasil (2026-11-17):**
    - `stdlib::is_source` sekarang membandingkan direktori file (setelah
      `canonicalize`) dengan `lib/std` milik source tree compiler
      (`CARGO_MANIFEST_DIR/../../lib/std`). `hex` yang tidak dijalankan
      dari source tree tidak punya sumber stdlib di disk, jadi tidak ada
      file yang mendapat aturan stdlib.
    - `is_prelude_source` dan `template_instance` memakai `is_source`,
      jadi ikut benar.
    - **Test:**
      - unit `only_the_compilers_lib_std_is_the_stdlib`;
      - `a_programs_own_lib_std_is_an_ordinary_module` (package.rs):
        `Lib.Std.String` dan `Lib.Std.Float` milik program dan
        `Tools.Lib.Std.Array` milik dependency jalan sebagai modul biasa;
        deklarasi tanpa isi di sana adalah error.
      - Test LSP `stdlib_sources_are_not_errors` dan hover di
        `lib/std/array.hex` tetap lolos.

- [x] **R17: Performa** (sesudah R6–R16; angka `bench/` sebelum dan
  sesudah).
  - **Append string kuadratik:** ``s = `${s}ab` `` membuat string baru
    sepanjang semuanya setiap kali, walau `s` unik (320 ribu append
    sekitar 9 detik di release). Template lebih dari empat bagian
    merangkai `concat4`/`concat3`, dan setiap `${i}` non-string membuat
    string sendiri dulu. Minimal satu join n-ary per template dengan
    angka diformat langsung ke dalamnya. Append di tempat untuk string
    unik butuh kapasitas di tata letak string; kalau itu perubahan besar,
    dicatat di `docs/decisions.md` dulu.
  - **inc/dec per elemen** saat array milik sendiri hanya dibaca di loop
    (`rc.rs` `insert_block`: hanya `cx.borrowed` yang mendapat `Peek`).
    `for x in xs { String.length(x) }` memberi 1000 inc untuk 1000
    elemen. Elemen di-peek kalau array tetap hidup selama loop dan
    elemennya hanya dibaca. Dicek dengan `HEX_STATS` dan leak check.
  - **Body HTTP disalin 3–4 kali per request:** `new_raw` menyalin
    seluruh `Request` (`http/hex.rs`), `hex_http_body` menyalin lagi,
    `render` HTTP/1 menyalin body ke buffer head (pakai write vektor), dan
    `answer` HTTP/2 menyalin body jawaban.
  - **Catatan hasil, string dan loop baca (2026-11-17):**
    - **Append di tempat tanpa mengubah tata letak string.** Kapasitas
      string adalah `size` di header objeknya, yang sudah ada: ruang
      sesudah teks sampai `size`. Tata letak (header, panjang, byte) tetap,
      jadi tidak ada keputusan baru. `size` hanya dipakai untuk statistik
      dan untuk menyalin objek keluar dari arena.
    - **Runtime (`string.rs`):** `hex_string_append`/`append3`/`append4`
      mengambil alih argumen pertama. Kalau string itu hanya dipegang
      pemanggil (`rc` 1, atau `SHARED` + 1) dan ruangnya cukup, teks
      ditulis di tempat. Kalau ruangnya habis, string baru dibuat dengan
      ruang lebih: seperdelapan (minimal 16 byte) pada kali pertama,
      setengah pada kali berikutnya. Literal, string yang dipegang pihak
      lain dan string yang masih dibagi antar task disalin seperti dulu,
      dengan ukuran pas.
    - **Codegen:** `rc.rs` mengganti `hex_string_concat*` dan
      `hex_string_start` dengan versi yang mengambil alih (`append*`,
      `reserve`) kalau argumen pertama dimiliki fungsi, dipakai terakhir
      kali di situ, dan tidak muncul lagi di argumen lain
      (`ir::in_place`, `TAKES_OVER_FIRST`). Parameter pinjaman dan nilai
      top-level tidak pernah diambil alih.
    - **Template:** sampai empat bagian string tetap satu `concat` berukuran
      pas. Template dengan angka, bool atau char, atau lebih dari empat
      bagian, ditulis ke satu string: `hex_string_start(pertama, ruang)`
      atau `hex_string_with(ruang)`, lalu `append` per bagian. Angka
      ditulis langsung dengan `hex_string_append_i64`/`u64`/`f64`/`f32`/
      `bool`/`char`. `i128`, `u128` dan unit masih lewat `hex_show_*`.
      Perkiraan ruang: panjang literal, 16 byte per string, 8 per angka.
    - `hex_show_i64`/`u64`/`f64`/`f32` tidak lagi membuat `String` Rust
      dulu.
    - **Loop baca (`rc.rs` `lend_reads`):** variabel yang dibaca dari field
      atau elemen variabel milik fungsi dibaca dengan `peek` dan tidak
      dihitung, kalau:
      - variabel itu diisi sekali, tidak diubah di tempat, dan hanya
        dipinjam (atau disalin ke variabel yang juga memenuhi syarat);
      - pemiliknya masih hidup sesudah setiap pemakaian, karena pemakaian
        pemilik itu sendiri; dan
      - selama variabel itu hidup, pemiliknya tidak diisi ulang, tidak
        diambil alih dan tidak diubah di tempat.
      Pemilik dilepas di tempat yang sama seperti sebelumnya, jadi tidak
      ada objek yang hidup lebih lama. Elemen yang dipakai sesudah
      pemakaian terakhir pemiliknya (misalnya dipakai lalu `break`) tetap
      dihitung.
    - **Angka (macOS arm64, `--release`, tiga kali jalan):**
      | Program | Sebelum | Sesudah |
      |---|---|---|
      | 320 ribu ``s = `${s}ab` `` + 80 ribu ``t = `${t}${i},` `` | 4,95 s; 480 007 alokasi, 120 GB | 0,01 s; 62 alokasi, 3,8 MB |
      | 3 juta kali template 9 bagian + template 3 bagian | 0,99 s; 27 juta alokasi | 0,39 s; 6 juta alokasi |
      | 20 ribu kali `for x in xs` atas 1000 string | 0,06 s; 20,5 juta inc | 0,02 s; 0,5 juta inc |
    - **Test:**
      - unit runtime `a_string_nothing_else_holds_grows_in_place` dan
        `a_string_something_else_holds_is_copied`;
      - snapshot IR `templates_are_written_into_one_string` dan
        `reads_from_an_owned_object_are_lent`;
      - e2e `a_string_a_variable_alone_holds_grows_in_place` dan
        `elements_only_read_are_not_counted`, dengan `HEX_STATS` dan leak
        check, di kedua backend.
      - `arena_scope_frees_in_one_step` sekarang mengharapkan lebih dari
        4000 objek arena, bukan 6000: setiap template membuat satu string.
  - **Catatan hasil, body HTTP (2026-11-17):**
    - **Request tidak disalin lagi.** `Handler` menerima `Request` sebagai
      nilai, dan `new_raw` memindahkannya ke raw request. Sebelumnya
      seluruh request disalin per request: method, target, setiap header
      dan body.
    - **Body request besar (HTTP/1.1):** body dari 4096 byte yang
      sendirian di buffer koneksi menjadi body request apa adanya.
    - **Jawaban besar (HTTP/1.1):** body dari 4096 byte ditulis sesudah
      head dengan satu write vektor (`Conn::write_both`), tidak disalin
      ke belakang head. Jawaban kecil dan TLS tetap satu buffer.
    - **HTTP/2:** `answer` memindahkan body jawaban ke `Bytes`, dan
      `send_body` mengirim potongannya dengan `split_to`. Sebelumnya body
      disalin dua kali.
    - **Yang tetap:** `hex_http_body` menyalin body sekali ke string Hex,
      dan `hex_http_set_body` sekali dari bytes Hex, karena objek request
      ada di arena yang dibebaskan sebelum jawaban ditulis.
    - **Angka (A/B langsung, macOS arm64, 64 koneksi, tiga putaran):**
      | Path | Sebelum | Sesudah |
      |---|---|---|
      | `/plaintext` | 160–163 ribu req/s | 160–164 ribu req/s |
      | jawaban 64 KB | 98–104 ribu req/s, p99 3,0–3,4 ms | 106–111 ribu req/s, p99 2,3–2,5 ms |
    - **Test:** `large_bodies_are_handed_on_whole` (tests/http.rs): body
      900 kB bolak-balik dengan klien yang lambat membaca, body yang
      diikuti request berikutnya, dan body yang datang dalam dua bagian.

**Status F11 (2026-11-18): selesai.** R6–R17 lolos di macOS dari c09c3e7
(semua test, fmt, clippy, dan `bench/check.sh` tanpa regresi), dan
pemeriksaan penuh Linux lolos di arm64 dan amd64 (731 test masing-masing,
build silang, dan statistik suite tanpa regresi).
- Di amd64, `zig cc` pada langkah build silang sekali macet empat jam
  (deadlock di emulasi, semua thread menunggu mutex; fmt, clippy, test dan
  contoh sudah lolos sebelumnya). Proses itu dihentikan, lalu build silang
  dan statistik suite diulang sendiri dan lolos (build silang 7 menit).
  Kalau terulang: hentikan `zig` di container dan ulang dua langkah itu
  saja, jangan seluruh pemeriksaan.
- c09c3e7 juga membawa prototipe antrean pool blocking tanpa kunci dan
  worker yang mencari kerja sebentar sebelum tidur (`blocking.rs`,
  `sched.rs`), yang ikut ter-commit di 3f25563 sebelum diuji. Penghitung
  antreannya overflow di build debug; itu diperbaiki di c09c3e7. Test
  khususnya, keputusan soal mencari kerja sebelum tidur, dan panggilan
  `#[export(blocking)]` yang pendek masuk ke F12.

### F12. Performa: setara Rust, lalu melampauinya (2026-11-15)

Angka sekarang (`docs/bench/m5.md`, T194):

- **Binary trees:** 0,80× Rust dengan malloc sistem, dan 2,40× Rust dengan
  mimalloc. Rasio 0,84× yang lama sebagian besar beda alokator (T90).
- **JSON:** 1,76× Rust dengan malloc sistem, dan 2,25× Rust dengan
  mimalloc.
- **HTTP JSON:** 0,96–1,03× Go di macOS.
- **Record update:** 0,88–0,91× Rust (`clone`) di macOS, dan 0,42–0,55×
  di Linux arm64.

Membaca backend LLVM menemukan biaya yang belum disentuh M3:

- Setiap `inc` dan `dec` adalah panggilan ke runtime.
- Setiap alloc dan free mengubah satu counter atomik global.
- Setiap awal fungsi dan setiap putaran loop menulis budget ke header
  task.
- Pipeline masih `default<O2>`, dan fungsi hampir tanpa atribut.

F12 menghapus biaya itu dulu. Sesudahnya, F12 mengerjakan butir
Performance plan yang belum ada: closure inlining, data layout dan
eliminasi cek.

Target di overview tidak berubah. "Melampaui Rust" adalah arah, diukur
terhadap pembanding Rust yang adil (T194). Target baru diusulkan dari
angka sesudah F12 (D122).

T146 menunggu T194–T199 saja. T200–T203 boleh pindah ke M6 kalau bagian
lain M5 sudah selesai (D122). Jalur panas runtime ditulis sebagai IR di
codegen, dan backend tetap memakai LLVM 19 (D122).

Cara kerja F12:

- **Sesudah F11, berurutan, satu T per commit**, di checkout utama atau
  paling banyak satu worktree, seperti F11. R7, R13 dan R17 menyentuh
  `object.rs`, `arena.rs`, `rc.rs`, `lower.rs` dan tata letak string,
  yang juga disentuh F12.
- **Setiap tugas diukur:** `bench/check.sh` sebelum dan sesudah. Angkanya
  dicatat di bagian Perubahan `docs/bench/m5.md`, seperti di
  `docs/bench/m3.md`, lalu baseline diperbarui dengan `--update`.
  `HEX_STATS` tidak boleh naik.
- **Perilaku tidak berubah:** test lolos dengan kedua backend, di macOS
  dan Linux (arm64 dan x86-64). Suite e2e `--release` (T94) menjaga
  optimasi yang hanya ada di LLVM.
- **Yang keluar dari keputusan lama dicatat dulu:** perubahan di luar D30,
  D46, D60 atau tata letak objek ditulis di `docs/decisions.md` sebelum
  dikerjakan.

- [x] **T194: Pembanding yang adil dan `docs/bench/m5.md`** (overview,
  Benchmarks and targets).
  - **Rust dengan mimalloc:** binary trees dan JSON versi Rust kedua
    dengan mimalloc (`#[global_allocator]`), karena rasio 0,84× sekarang
    sebagian besar datang dari beda alokator. Penjaga T81 tetap
    membandingkan dengan versi biasa; versi mimalloc dicatat sebagai baris
    tambahan.
  - **Benchmark yang memakai semantik Hex:** handler yang membaca JSON,
    mengubah record lalu menjawab. Di sini arena (T87) dan reuse
    (T84, T85) bekerja. Pembandingnya Rust idiomatis (`serde`, `clone()`)
    dan Go, di `bench/<kasus>/{hex,go,rust,node,bun,ocaml}`.
  - `docs/bench/m5.md` dibuka dengan baseline sebelum F12, di macOS dan
    Linux.
  - **Catatan hasil (2026-11-18):** angka di `docs/bench/m5.md`. Baseline
    macOS (`darwin-arm64.tsv` dan `darwin-arm64-stats.tsv`) diganti dengan
    run ini. Statistik Linux arm64 ikut diperbarui; waktu Linux dicatat
    di dokumen, bukan sebagai baseline penjaga, karena run-nya di Docker
    dengan Go 1.19 dan tanpa database.
    - **mimalloc:** binary `trees` dan `json` tetap malloc sistem.
      `trees-mimalloc` dan `json-mimalloc` memasang mimalloc. Penjaga
      menilai `trees.hex.ms` terhadap `trees.rust.ms`; nama
      `trees.rust.mimalloc.ms` hanya referensi.
    - **macOS:** binary trees 0,80× Rust malloc dan 2,40× Rust mimalloc
      (2.247 / 2.822 / 937 ms). JSON 1,76× dan 2,25× (192 / 109 / 85 ms).
      Record update 166 ribu req/s, 0,88–0,91× Rust (`clone`) dan
      0,98–1,09× Go.
    - **Linux arm64 (Docker, M3 yang sama):** binary trees 1,41× Rust
      malloc dan 2,24× mimalloc. Record update 0,42–0,55× Rust dan
      1,07–1,18× Go. malloc glibc lebih cepat dari malloc macOS, jadi
      rasio terhadap Rust malloc berbalik; rasio terhadap mimalloc tetap
      sekitar 2,2–2,4×.
    - **`HEX_STATS`:** dua run macOS sama. Binary trees 137.013.949
      alokasi, 37 di bawah baseline 11 November. JSON satu objek lebih
      sedikit. Bukan perubahan kode T194; baseline lama belum mencatat
      compiler sekarang.
    - **Dune:** `bench/db/run.sh` membangun OCaml dengan `dune build
      --root .`, supaya proyek di dalam `bench/db/ocaml` tidak ikut
      proyek `bench/`. Tanpa itu suite berhenti begitu `dune` ada di PATH.
- [x] **T206: Pool blocking tanpa berputar** (runtime, D130).
  - **Masalah:** prototipe yang ikut ter-commit di 3f25563 membuat worker
    dan thread pool blocking berputar mencari kerja 50 µs sebelum tidur.
    sqlite dua kali lebih cepat, tetapi server HTTP dengan beban ringan
    memakai CPU 3–5 kali lebih banyak, dan lebih lambat di 4 koneksi.
  - **Perbaikan:** `sched.rs` kembali seperti sebelum prototipe. Pool
    (`blocking.rs`) tetap memakai antrean tanpa kunci
    (`crossbeam_deque::Injector`), tetapi thread yang tidak punya kerja
    langsung tidur. Penghitung `waiting` dan `looking` dihapus: thread
    yang akan tidur melihat antreannya sendiri, sesudah menghitung
    dirinya di `asleep`, dan pengirim melihat `asleep` sesudah push,
    jadi salah satu pasti melihat yang lain.
  - **Catatan hasil (2026-11-19):** selesai.
    - **Angka (macOS arm64, release, `/plaintext`, 4 detik):**
      | Koneksi | Sebelum prototipe | Berputar | Sekarang |
      |---|---|---|---|
      | 1 | 37 ribu req/s, CPU user 1,25 s | 44 ribu, 5,4 s | 36–37 ribu, 1,25 s |
      | 4 | 81–85 ribu, 3,7 s | 66 ribu, 19,5 s | 83–84 ribu, 3,6 s |
      | 8 | 101–104 ribu, 6,2 s | 96–108 ribu, 17–19 s | 99–104 ribu, 6 s |
      | 64 | 164–166 ribu | 159 ribu | 162–166 ribu |
    - **Database (penjaga, 8 worker):** Postgres 21,2 → 24,9 ribu
      query/detik. sqlite 250 → 157 ribu (0,28 → 0,16× Go); itu harga
      yang dipilih di D130, dan dua baris sqlite Hex di baseline diganti.
      Baris lain penjaga tanpa regresi.
    - **Test:** tiga test baru di `tests/io.rs`: 64 task dengan 300
      panggilan pendek masing-masing di empat worker (wake yang hilang
      membuatnya menggantung), panggilan yang datang satu-satu saat pool
      tidur, dan 40 panggilan 30 ms yang jalan paling banyak 16
      sekaligus. Berkas test itu lolos 40 kali berturut-turut.
    - **Platform:** macOS 733 test; Linux `--quick` lolos di arm64 dan
      amd64 (732 test masing-masing) dari 4fc1a3d.
    - **Sisa untuk sqlite:** T195 dan T196, lalu pool koneksi
      `hex/sqlite` tanpa satu mutex bersama. Menjalankan panggilan
      `blocking` di worker dengan thread penjaga (D130 opsi c) ditanyakan
      lagi sesudah T196.
- [x] **T195: Hitungan objek hidup tanpa atomik global** (runtime).
  - **Masalah:** `LIVE` (`object.rs`) di-`fetch_add` dan `fetch_sub` di
    setiap alloc dan free. Satu cache line diperebutkan semua worker,
    padahal `LIVE` hanya dipakai `HEX_LEAK_CHECK` dan `count_kept` arena.
  - **Perbaikan:** hitungan per thread, seperti `stats::MINE`, yang
    dijumlahkan saat dibaca. Hitungan satu thread bisa negatif kalau
    objeknya dibebaskan di thread lain, tapi jumlahnya tetap benar.
    Alternatifnya, hanya menghitung saat leak check aktif.
  - **Test:** leak check e2e tetap menemukan leak, termasuk objek arena
    yang dipertahankan dan objek yang dibebaskan di thread lain. Angka
    HTTP 64 dan 256 koneksi sebelum dan sesudah.
  - **Catatan hasil (2026-11-19):** selesai, dengan alternatifnya: objek
    hidup hanya dihitung saat diminta.
    - **Yang dibuat:** `object::count_live_objects()` menyalakan
      hitungan. `hex_start` memanggilnya saat `HEX_LEAK_CHECK` diset,
      sebelum objek pertama (argumen program) dibuat. Tanpa itu
      `live_objects()` nol dan `LIVE` tidak pernah ditulis.
    - **Satu pemeriksaan:** `WATCHED` benar kalau hitungan objek hidup
      atau `HEX_STATS` menyala. Jalur alloc dan free heap membaca itu
      sekali; hitungannya sendiri ada di fungsi dingin `made` dan
      `freed`.
    - **Kenapa bukan hitungan per thread:** di macOS setiap akses
      thread-local adalah panggilan `_tlv_get_addr`. Binary trees satu
      task menjadi 8% lebih lambat (instruksi +8%), padahal `ldadd` yang
      tidak diperebutkan hampir gratis di Apple Silicon.
    - **Kenapa satu pemeriksaan, bukan dua:** dengan pemeriksaan
      terpisah untuk `LIVE` dan `HEX_STATS`, binary trees memakai 5–8%
      lebih banyak siklus dengan jumlah instruksi yang sama, dan
      selisihnya ada di sisi alloc. Dengan satu pemeriksaan selisihnya
      +1,2%.
    - **Angka (macOS arm64, release):**
      | Program | Sebelum | Sesudah |
      |---|---|---|
      | 8 task, masing-masing 4.000 pohon berkedalaman 10 | 13,1 s, CPU user 103 s | 0,38 s, CPU user 2,9 s |
      | Binary trees depth 18, satu task | 8,27 miliar siklus, 2,24 s | 8,37 miliar, 2,27 s |
      | HTTP `/plaintext` 64 koneksi | 168,7 ribu req/s | 169–170 ribu |
      | HTTP `/plaintext` 256 koneksi | 171–172 ribu req/s | 169–173 ribu |
      | sqlite `single`, 8 worker | 135 ribu query/s, CPU user 9,3 s | 137 ribu, 8,3 s |
      HTTP tidak berubah karena request memakai arena (satu alokasi heap
      per request). Yang untung adalah task yang mengalokasi di heap
      bersamaan.
    - **Penjaga:** tanpa regresi; binary trees +3,1%, JSON −4,0%,
      `HEX_STATS` sama persis. Dua baris sqlite Hex ditandai terhadap
      nilai yang ditulis T206 (157 dan 155 ribu), yang ternyata dari
      satu run yang tinggi: A/B langsung dengan runtime T206 memberi 135
      ribu, dan dengan T195 137 ribu. Baseline dikoreksi ke 140 dan 138
      ribu.
    - **Test:** `tests/live.rs`, satu test di prosesnya sendiri: sebelum
      diminta tidak ada yang dihitung; sesudahnya tiga objek terhitung,
      satu dibebaskan thread lain, dan `finish` melaporkan dua yang
      tersisa dengan status 1. Test yang membandingkan `live_objects()`
      menyalakan hitungan lewat kunci test-nya (`test_lock` di runtime
      dan `hex-ffi`, `lock()` di `tests/share.rs`, `channel.rs`,
      `shared.rs`). Objek arena yang dipertahankan tetap diuji
      `an_arena_left_with_live_objects_is_kept_as_a_leak`.
    - **Platform:** macOS 734 test; Linux `--quick` lolos di arm64 dan
      amd64 (733 test masing-masing) dari c3f51bb.
- [x] **T196: Jalur cepat RC di kode LLVM** (codegen, D122).
  - **Masalah:** `inc` dan `dec` di `llvm.rs` selalu memanggil `hex_inc`
    dan `hex_dec`, dan LLVM tidak bisa meng-inline runtime Rust.
  - **Jalur cepat sebagai IR:**
    - baca count, lalu lewati `STATIC_RC`;
    - kalau tidak `SHARED`, tambah atau kurangi tanpa atomik.
  - **Runtime tetap dipanggil** untuk:
    - objek `SHARED`;
    - count yang menjadi 0 (drop);
    - saat `HEX_STATS` aktif. Kode membaca satu flag global, supaya
      statistik tetap persis.
  - Konstanta tata letak tetap diambil dari `hex_runtime::object`, seperti
    sekarang.
  - **Test:** e2e `--release` dan leak check lolos, `HEX_STATS` sama
    persis dengan baseline, snapshot IR satu fungsi kecil, angka JSON dan
    HTTP.
  - **Catatan hasil (2026-11-19):** selesai.
    - **Yang dibuat:** `inc` dan `dec` di `llvm.rs` menulis jalur cepatnya
      sebagai blok IR di setiap tempat pakai, seperti `is_unique`.
      - `inc`: baca count; kalau di bawah `SHARED` (jadi bukan shared dan
        bukan statis, karena `STATIC_RC` adalah nilai terbesar) dan
        statistik mati, tulis count + 1. Objek statis dilewati. Sisanya
        memanggil `hex_inc`.
      - `dec`: null dilewati (lubang R6); kalau count dari 2 sampai di
        bawah `SHARED` (satu perbandingan atas count − 2) dan statistik
        mati, tulis count − 1. Objek statis dilewati. Referensi terakhir,
        objek shared, dan semuanya saat statistik menyala memanggil
        `hex_dec`.
    - **Flag statistik:** `stats::ENABLED` menjadi `HEX_STATS_ON`,
      simbol yang diekspor runtime (`#[no_mangle]`, satu byte). Kode
      membacanya di setiap `inc` dan `dec`, jadi `HEX_STATS` tetap persis,
      juga kalau dinyalakan di tengah jalan (`hex test -bench`).
    - **Backend Cranelift tidak berubah:** build debug tetap memanggil
      runtime.
    - **Angka (macOS arm64, release, A/B dengan runtime yang sama):**
      | Program | Sebelum | Sesudah |
      |---|---|---|
      | Binary trees depth 18 | 8,44 miliar siklus, 2,29 s | 7,76 miliar (−8,1%), 2,10 s |
      | JSON 5.000 record × 20 | 0,691 miliar siklus, 177 ms | 0,677 miliar (−2,0%), 170 ms |
      | HTTP `/json` 64 koneksi | 168–170 ribu req/s | 165–170 ribu |
      Instruksi binary trees naik 4,5%, tetapi siklusnya turun. Di sana
      hampir setiap `dec` adalah referensi terakhir, yang tetap ke
      runtime; untungnya datang dari `dec` yang tidak lagi memanggil
      runtime untuk objek statis dan null (dugaan dari hitungan
      `HEX_STATS`, tidak diukur terpisah). Ukuran binary: server HTTP
      +1,3%, server record update +3,1%, JSON +1,6%.
    - **Penjaga:** tanpa regresi terhadap baseline T194: binary trees
      2.247 → 2.135 ms (−5,0%), JSON 191,7 → 182,1 ms (−5,0%), record
      update +1,5–2,0%, HTTP dalam noise; `HEX_STATS` sama persis.
      Baseline macOS diperbarui dengan run sesudah T196.
    - **Test:** `tests/llvm.rs` (baru, saat feature `llvm` menyala):
      snapshot IR satu `inc` dan satu `dec` sebelum optimasi, dengan nama
      nilai dan blok yang dinormalkan supaya tidak berubah oleh kode di
      sekitarnya; `llvm::ir` mengembalikan IR itu. Suite e2e `--release`
      dan leak check lolos.
    - **Platform:** macOS 735 test. Linux arm64: cek penuh lolos (736
      test, suite e2e `--release`, cross build, `HEX_STATS` sama dengan
      baseline). Linux amd64: `--quick` lolos (734 test). Suite e2e
      `--release` di amd64 tidak selesai: `cargo` di dalam emulasi macet
      menunggu `rustc` yang sudah mati (bukan kode Hex), jadi bagian itu
      dicek bersama T197, dan lolos di sana.
- [x] **T197: Budget dan cek stack yang lebih murah** (codegen, D30, D46).
  - **Budget:** `budget_check` memuat, mengurangi dan menyimpan budget di
    header task di setiap awal fungsi dan setiap putaran loop. Simpanan ke
    memori itu juga menghalangi vektorisasi. Perbaikan:
    - loop tanpa panggilan menyimpan budget di register dan menulisnya
      kembali saat keluar atau saat budget habis;
    - atau budget dikurangi per beberapa putaran sekaligus.

    Waktu terlama sebelum task lain jalan tetap dalam batas D30. Ini
    berlaku di kedua backend.
  - **Cek stack (D46, opsi A):** fungsi yang tidak memanggil fungsi Hex
    dan punya frame kecil tidak perlu cek. Syaratnya, batas stack task
    menyisakan ruang yang cukup untuk frame itu dan untuk panggilan
    runtime terdalam dari fungsi itu.
  - **Test:**
    - test preemption dan stack overflow yang ada lolos di kedua backend;
    - loop numerik kecil (jumlah array `int`) terlihat divektorisasi di
      IR;
    - angka sebelum dan sesudah.
  - **Catatan hasil (2026-11-19):** selesai, dengan satu penyimpangan
    dari rencana (budget per chunk hanya di `--release`, lihat di bawah).
    - **Budget per chunk:** lowering menulis loop `for` sebagai satu loop
      yang ditandai (`Charge::Chunks`): rentang `to`/`downto` dengan
      counter 64-bit, dan `for x in array`. Backend LLVM memecahnya
      (`chunks.rs`, baru) menjadi dua loop:
      - loop luar, satu putaran per chunk paling banyak 1.024 putaran. Di
        budget point-nya seluruh chunk dibayar sekaligus;
      - loop dalam, putaran satu chunk, tanpa budget point. Tidak ada
        yang menulis budget atau memanggil runtime di sana, jadi LLVM
        boleh memvektorkannya.

      `break` keluar dari kedua loop lewat blok berlabel. `dec` yang
      disisipkan RC di ujung loop (saat loop selesai dan saat lanjut)
      dipertahankan. Kalau bentuk step loop tidak dikenali, loop
      dibiarkan satu, dengan budget point per putaran.
    - **Yang tetap satu budget point per putaran:** `while`, `for` atas
      channel, loop di fungsi turunan (`each_index`), dan rentang dengan
      counter lebih sempit dari 64 bit.
    - **Batas D30:** task paling terlambat satu chunk memberi giliran:
      1.024 putaran, dari budget 20.000.
    - **Penyimpangan: hanya `--release`.** Rencana menyebut kedua
      backend. Yang terukur pada build debug proyek 100.000 baris
      (penjaga `compile.hex.ms`):
      | Cara | Instruksi | Waktu |
      |---|---|---|
      | T196 | 86,7 miliar | 5,5 s |
      | Dua loop ditulis lowering, sebelum RC | 133 miliar (+54%) | 8,2 s |
      | Dua loop sesudah RC, di kedua backend | 95,8 miliar (+10%) | 6,2 s |
      | Dua loop hanya di LLVM (yang dipakai) | 87,8 miliar (+1,2%) | 5,7 s |
      - Baris kedua: analisis liveness di `rc.rs` mengulang isi loop
        sampai tidak berubah, sekali lagi untuk setiap loop di luarnya,
        jadi satu tingkat loop tambahan di setiap `for` mahal. Ini sudah
        begitu sebelum T197 untuk loop bersarang di kode pengguna, dan
        belum diperbaiki.
      - Baris ketiga: sisanya adalah Cranelift yang mengompilasi dua
        loop. Build debug dibuat untuk kompilasi cepat (D60), jadi di
        sana loop `for` tetap satu loop dengan budget point per putaran,
        seperti sebelum T197.
    - **Cek stack (kedua backend):** fungsi mulai tanpa cek kalau tidak
      memanggil apa pun dan punya paling banyak 64 variabel
      (`Function::checks_stack`). "Tidak memanggil apa pun" lebih ketat
      dari rencana: bukan hanya fungsi Hex dan closure, tetapi juga
      fungsi runtime, karena fungsi runtime yang menerima closure
      memanggil balik kode Hex. `RED_ZONE` (64 KB) tidak berubah; ruang
      itu sekarang juga untuk frame fungsi kecil tanpa cek.
    - **Angka (macOS arm64, release, A/B dengan runtime yang sama):**
      | Program | T196 | T197 |
      |---|---|---|
      | Jumlah array `int` dengan `+%` | 2,25 miliar instruksi, 0,145 s | 0,63 miliar, 0,035 s |
      | `for` dengan `+` (overflow dicek) | 4,78 miliar instruksi, 0,88 miliar siklus | 3,27 miliar, 0,71 miliar |
      | `while` yang memanggil fungsi kecil | sama | sama (LLVM sudah meng-inline) |
      | Binary trees, JSON | sama | sama |
      | HTTP `/json` 64 koneksi | 149–156 ribu req/s | 160–163 ribu |
      | Record update 64 dan 256 koneksi | 147–156 ribu req/s | 146–161 ribu |
      Hanya `+%` yang divektorkan: `+` panik saat overflow di semua
      build (spec), jadi putarannya tidak bisa digabung.
    - **Penjaga:** `HEX_STATS` sama persis; `compile.hex.ms` dan
      `rebuild.hex.ms` dalam batas sesudah perbaikan di atas. Baris HTTP
      dan record update turun 7–10% di kedua run, tetapi mesin sedang
      sibuk (load 13–17; baris Go ikut turun): A/B langsung, dua server
      bergantian, ada di tabel di atas dan tidak menunjukkan regresi.
      Baseline macOS **tidak** diperbarui, karena waktu yang terukur
      sekarang lebih rendah dari mesin yang tenang.
    - **Test:**
      - `tests/llvm.rs`: IR sesudah optimasi berisi vektor `i64` untuk
        jumlah dengan `+%` dan tidak untuk `+`; fungsi kecil yang tidak
        memanggil apa pun tidak berisi cek stack.
      - `tests/lower.rs`: snapshot dua loop hasil `chunks::split`, dengan
        `break` dan `downto`.
      - e2e `for_loops_run_every_round_whatever_the_chunks`: batas
        chunk (0, 1, 1.023, 1.024, 1.025 putaran), `downto`, ujung
        rentang `int`, `break` dan `continue`, loop bersarang, di debug
        dan `--release`.
      - Test preemption dan stack overflow yang ada lolos di kedua
        backend. macOS: 739 test.
    - **Platform:** Linux arm64 dan amd64, satu per satu: `--quick`
      lolos (738 test), lalu suite e2e `--release` dan `bench/check.sh
      --stats-only` (`HEX_STATS` sama dengan baseline). Seluruhnya 15
      menit, setiap langkah dengan batas waktu di dalam container.
- [x] **T198: Atribut dan metadata LLVM** (codegen).
  - **Objek:** `nonnull`, `noundef`, `align 8` dan
    `dereferenceable(HEADER_SIZE)` di parameter dan hasil berupa objek,
    selama objek tidak pernah null (sebelum T202).
  - **Rentang:** `!range` di panjang string dan array, dan di tag variant.
  - **Aritmetika:** `nsw`/`nuw` di operasi yang overflow-nya sudah dicek.
  - **Deklarasi runtime:** `hex_alloc` mengembalikan `noalias nonnull`.
    Fungsi runtime yang tidak pernah unwind diberi `nounwind`.
  - **`!invariant.load` tidak dipakai**, karena reuse (T84) dan perubahan
    di tempat (T85) menulis ulang memori objek.
  - **Test:** snapshot IR, e2e `--release`, angka.
  - **Catatan hasil (2026-11-19):** selesai. Atributnya benar dan
    terpasang, tetapi **tidak ada perubahan kecepatan yang terukur**.
    - **Objek:** parameter dan hasil bertipe objek di fungsi Hex
      (`tailcc`) diberi `nonnull noundef align 8 dereferenceable(24)`.
      Fungsi yang dipanggil runtime (`hex_main`, fungsi drop, jembatan
      closure) tidak diberi: argumennya datang dari runtime. Slot objek
      bisa berisi null sementara (lubang R6), tetapi variabel tidak
      pernah.
    - **Rentang:** `!range` di panjang array (0 sampai di bawah 2^63) dan
      di tag (0 sampai di bawah 2^31). Backend tidak tahu jumlah
      constructor sebuah tipe, jadi batas tag tidak lebih sempit dari
      itu. Panjang string tidak dibaca langsung oleh kode hasil kompilasi
      (lewat runtime), jadi tidak ada yang ditandai di sana.
    - **Aritmetika:** alamat elemen array ditulis `mul nuw nsw` dan
      `getelementptr inbounds`, karena indeksnya sudah dicek. Hasil
      `+`, `-`, `*` yang dicek tetap lewat `llvm.*.with.overflow`: LLVM
      sudah tahu cabang tanpa overflow dari sana, jadi tidak ada flag
      yang ditambah.
    - **Deklarasi runtime:** semua fungsi runtime dan fungsi paket native
      diberi `nounwind`, kecuali `hex_raise`. Dasarnya: semuanya
      `extern "C"`, yang tidak bisa dilewati unwind; hanya `hex_raise`
      yang `extern "C-unwind"`. `hex_alloc` dan `hex_alloc_heap`
      mengembalikan `noalias nonnull`.
    - **Angka (macOS arm64, release, A/B kompiler T197 dan T198, runtime
      sama):**
      | Program | T197 | T198 |
      |---|---|---|
      | Binary trees depth 18 | 38,14 miliar instruksi | 38,14 miliar |
      | JSON 5.000 record × 20 | 3,438 miliar instruksi | 3,431 miliar (−0,2%) |
      | Jumlah array, `for` dengan `+` | sama | sama |
      Kode mesinnya berubah (urutan dan register), jumlah instruksinya
      tidak; ukuran binary sama persis. Atribut ini tetap dipasang
      sebagai dasar untuk T199 dan T200, dan harus ditinjau lagi saat
      T202 membuat objek bisa null.
    - **Penjaga:** `HEX_STATS` sama persis (`bench/check.sh
      --stats-only`). Penjaga waktu tidak dijalankan: mesin sedang
      dipakai cek Linux teremulasi, dan A/B di atas sudah menunjukkan
      tidak ada perubahan.
    - **Test:** `tests/llvm.rs`
      `objects_lengths_and_the_runtime_are_described_to_llvm` (snapshot
      baris IR yang membawa atribut, rentang dan flag); suite e2e
      `--release` lolos. macOS: 740 test.
    - **Platform:** cek Linux penuh akhir F12 (di commit T199, yang
      memuat T198) lolos di arm64 dan amd64: 741 test, suite e2e
      `--release`, cross build, `HEX_STATS` sama dengan baseline. Run
      amd64 pertama gagal di `timers_fire_in_order` (urutan timer 20 ms)
      saat mesin dipakai test lain; run kedua di mesin yang tenang
      lolos.
- [x] **T199: Pipeline `--release`** (codegen, D60, D122).
  - `default<O2>` diganti `default<O3>` kalau terukur lebih cepat tanpa
    build yang jauh lebih lama. Sekarang build `--release` program JSON
    0,38 detik.
  - Panggilan runtime yang panas tapi tidak di-inline (string, array,
    `Map`) dicari dengan `hex prof` (T139) atau `perf`. Yang layak ditulis
    sebagai IR seperti T196 (D122: tanpa LTO dengan runtime).
  - **Test:** e2e `--release`; waktu build `--release` dicatat.
  - **Catatan hasil (2026-11-19):** selesai, tanpa perubahan kode:
    kedua hal diukur dan tidak ada yang layak diubah.
    - **`O3` tidak dipakai.** A/B kompiler yang sama dengan
      `default<O2>` dan `default<O3>` (macOS arm64, instruksi, dua run):
      | Program | O2 | O3 |
      |---|---|---|
      | Binary trees depth 18 | 39,06 dan 39,19 miliar | 38,70 dan 38,38 miliar (−1,3%) |
      | JSON 5.000 record × 20 | 3,437 dan 3,440 miliar | 3,431 dan 3,432 miliar (−0,2%) |
      | `for` dengan `+` | 3,12 dan 3,15 miliar | 3,19 dan 3,17 miliar (+1,4%) |
      | Build `--release` program JSON | 0,93–0,99 s | 0,89–0,95 s |
      Ukuran binary sama persis. Selisihnya kecil dan dua arah, jadi
      `O2` tetap. Waktu build di atas diukur saat mesin sibuk (cek Linux
      teremulasi berjalan); di mesin tenang build program JSON 0,38 s.
    - **Panggilan runtime yang panas:** profil (`sample`, 4 detik) pada
      benchmark JSON dan server record update tidak menemukan fungsi
      string, array atau `Map` yang dipanggil kode hasil kompilasi di
      daftar teratas.
      - JSON: waktunya di dalam runtime sendiri: parser (`sonic_rs`),
        `json::quote`, format float, lalu `hex_dec` saat pohon hasil
        parse dilepas (referensi terakhir, yang memang harus ke runtime)
        dan `hex_alloc`.
      - Record update: `read`, `sendto`, `recvfrom`, lalu `malloc` dan
        `memset`. Fungsi Hex hasil kompilasi sekitar 5% dari sampel yang
        tidak sedang menunggu.

      Jadi tidak ada yang ditulis sebagai IR. Yang terlihat dan belum
      dikerjakan: `memset` dan `malloc` di jalur alokasi server (objek
      di-nol-kan saat dibuat).
    - **Test:** tidak ada kode yang berubah; suite e2e `--release` lolos
      di T198 (740 test).
- [x] **T207: Panggilan blocking di worker, dengan penjaga** (runtime,
  D130 opsi c, reference §13). Dikerjakan sesudah T146, setelah (c)
  diputuskan 2026-11-19.
  - **Masalah:** setiap panggilan blocking (file, DNS, dan setiap
    `#[export(blocking)]`, jadi setiap query `hex/sqlite`) pindah ke
    thread pool dan kembali: dua kali membangunkan thread untuk query
    yang hanya beberapa mikrodetik. SQLite 0,16× Go sejak T206.
  - **Catatan hasil (2026-11-19):** selesai.
    - **Panggilan di stack worker:** task menitipkan panggilannya
      (`task::call_on_worker`) lalu pindah kembali ke worker-nya; worker
      menjalankannya di stack thread-nya sendiri dan langsung
      melanjutkan task itu. Panggilan pendek tidak membangunkan thread
      mana pun. Bagi waker, task tetap "runnable" selama panggilan, jadi
      wake yang datang saat itu membuat `park` berikutnya langsung
      kembali. Pool 16 thread dihapus.
    - **Penjaga (`hex-monitor`, seperti `sysmon` Go):** thread yang
      dimulai pada panggilan blocking pertama. Ia melihat slot setiap
      worker; worker yang masih di panggilan yang sama pada dua kali
      lihat, saat ada task menunggu dan tidak ada worker menganggur,
      diganti worker cadangan. Worker yang diganti menyerahkan task-nya
      ke antrean bersama saat panggilannya kembali, lalu menunggu
      sebagai cadangan.
      - Jeda lihat 50 µs sesudah ia mengganti worker, lalu melambat
        sampai 10 ms kalau tidak ada yang dikerjakan. Task yang masuk
        antrean saat ada worker tertahan dan tidak ada yang menganggur
        membangunkan penjaga.
      - Paling banyak 16 worker cadangan. Saat semuanya terpakai,
        panggilan baru menunggu sampai satu panggilan lama kembali,
        seperti antrean pool sebelumnya; worker yang ada tetap
        menjalankan task.
    - **Spec:** kalimat `#[export(blocking)]` di reference §13 diganti:
      panggilan jalan di stack thread worker, dan worker lain mengambil
      alih kalau panggilannya lama.
    - **Yang berubah bagi pengguna:** task lain di antrean worker yang
      sama bisa menunggu sampai penjaga melihat panggilan itu lama
      (paling lama sekitar dua jeda lihat, 20 ms), kalau semua worker
      lain sibuk. Sebelumnya tidak ada jeda itu, tetapi setiap panggilan
      membayar pindah thread.
    - **Angka (macOS arm64, 8 worker, A/B runtime sebelum dan
      sesudah):**
      | Benchmark | Sebelum | Sesudah |
      |---|---|---|
      | SQLite, satu query | 138–141 ribu query/s (0,16× Go) | 610–616 ribu (0,70× Go) |
      | SQLite, 20 query | 140–145 ribu query/s | 597–614 ribu (0,70× Go) |
      | Postgres | 24 ribu query/s | sama (dalam noise) |
      | HTTP `/json` 64 koneksi, enam putaran | rata-rata 158,5 ribu req/s | 158,6 ribu |
      | HTTP `/plaintext` 256 koneksi | 158,8 ribu req/s | 160,0 ribu |
      | Program yang diam 5 detik sesudah satu `Fs.readText` | 40,5 juta instruksi | 45,5 juta (penjaga) |
      Versi pertama membuat HTTP sekitar 1% lebih lambat: worker yang
      kehabisan kerja mencoba mencuri dari 16 antrean cadangan yang
      kosong. Sekarang hanya antrean yang punya thread yang dilihat.
    - **Penjaga benchmark:** tanpa regresi; `HEX_STATS` sama persis. Dua
      baris SQLite Hex di baseline macOS diganti dengan angka run
      penjaga (555 dan 591 ribu); baris lain tidak diubah karena mesin
      sedang sibuk.
    - **Test** (`tests/io.rs`): task yang dibangunkan timer saat kedua
      worker ada di panggilan 300 ms tetap jalan lebih dulu; panggilan
      jalan di stack thread, bukan di stack task; 40 panggilan 30 ms di
      dua worker jalan paling banyak 18 sekaligus dan semuanya selesai;
      test lama (satu worker, panic di dalam panggilan, 64 task dengan
      300 panggilan pendek) tetap lolos. macOS: 745 test.
    - **Platform:** cek Linux penuh di commit T207, arm64 lalu amd64,
      lolos: 747 test di masing-masing, suite e2e `--release`, cross
      build, `HEX_STATS` sama dengan baseline.
    - **Dikerjakan sesudahnya (T208):** pool koneksi `hex/sqlite` tanpa
      satu mutex, dan `hex-ffi` tanpa channel per panggilan blocking.
- [x] **T208: Sisa jarak SQLite ke Go** (`hex-ffi`, `hex/sqlite`).
  Dua hal yang terlihat di T207, dikerjakan sesudahnya atas permintaan.
  - **Catatan hasil (2026-11-19):** selesai.
    - **Profil sesudah T207** (8 worker, `sample`): waktu tunggu ada di
      mutex memori bersama WAL milik SQLite sendiri (`unixShmLock`, di
      awal dan akhir setiap transaksi baca) dan di mutex pool driver,
      yang dikunci dua kali per query.
    - **`hex/sqlite` 0.1.6:** koneksi disimpan di slot, masing-masing
      diambil dengan satu flag atomik, dan thread melihat dulu slot yang
      terakhir dipakainya. Panggilan yang menemukan slotnya bebas tidak
      mengunci apa pun, dan memakai koneksi yang statement dan halamannya
      sudah hangat di thread itu. Hanya panggilan yang menemukan semua
      slot terpakai yang menunggu di condition variable. Versi ini juga
      membawa cache statement dari 3f25563, yang belum pernah
      diterbitkan. `examples/m5/links/hex.lock` ditulis ulang oleh
      `hex add`.
    - **`hex-ffi`:** hasil panggilan blocking disimpan di job-nya
      sendiri; channel per panggilan dihapus, karena runtime sudah
      menyelesaikan panggilan sebelum `hex_blocking` kembali.
    - **Angka (macOS arm64, 8 worker, mesin agak sibuk):** SQLite satu
      query 583–616 → 707–719 ribu query/detik, 20 query 586–614 →
      740–747 ribu. Go pada run yang sama 793–891 ribu: 0,83–0,94× Go,
      dari 0,70×. Dua baris SQLite Hex di baseline macOS diganti.
    - **Test:** `sqlite_calls_share_the_connections` (package.rs): 16
      task bergantian di satu koneksi database dalam memori dan
      berdampingan di database berkas, setiap jawaban milik
      pemanggilnya; database yang ditutup saat satu panggilan menunggu
      koneksi menolak panggilan itu. macOS: 746 test.
    - **Platform:** cek Linux penuh di commit T208, arm64 lalu amd64,
      lolos: 748 test di masing-masing, suite e2e `--release`, cross
      build, `HEX_STATS` sama dengan baseline.
    - **Yang terlihat, belum diperiksa:** dengan `CARGO_TARGET_DIR` yang
      dipakai bersama oleh dua salinan crate native bernama sama (salinan
      registry dan salinan `path`), satu build me-link pustaka salinan
      yang lain. Ini hanya terjadi kalau variabel itu diset, seperti di
      test; sekarang kedua salinan `hex/sqlite` berisi kode yang sama.
    - **Sisa jarak ke Go:** mutex WAL milik SQLite, yang juga dipakai
      Go, dan konversi nilai di batas Rust dan Hex.
- [x] **T200: Inlining dan closure inlining di IR Hex** (Performance plan
  prioritas 2: closure inlining).
  - **Apa:** di `--release`, fungsi kecil dan closure yang langsung
    diberikan ke `Array.map`, `filter`, `reduce` dan `forEach` di-inline.
    Ini dikerjakan sebelum borrow inference, escape analysis dan reuse.
  - **Hasilnya:** konstruktor lokal bisa turun ke stack, padahal T86
    mencatat "tanpa inlining tidak ada konstruktor lokal". Closure juga
    tidak lagi dialokasikan. `Iter` (T156) memakai jalur yang sama di M6.
  - **Batas ukuran:** build `--release` tidak boleh membengkak, dan build
    debug tetap tanpa inlining.
  - **Test:** `HEX_STATS` program `map`/`filter` tanpa alokasi closure,
    snapshot IR, angka.
  - **Catatan hasil (2026-11-19):** selesai. Pass baru
    `crates/hex-codegen/src/inline.rs` jalan di `--release` saja
    (`hex_codegen::lower_release`), pada IR yang belum menghitung
    referensi, sebelum reuse, borrow inference dan escape analysis.
    - **Yang diganti dengan isinya:**
      - fungsi kecil (paling banyak 12 pernyataan IR);
      - fungsi yang memanggil parameternya, kalau argumennya closure
        yang dibuat di pemanggil (paling banyak 64 pernyataan):
        `Array.map`, `filter`, `reduce`, `forEach` dan sejenisnya, juga
        `Shared.update`, dan fungsi yang meneruskan parameternya ke
        salah satunya;
      - kode closure yang dibuat di pemanggil, di tempat ia dipanggil
        (paling banyak 64 pernyataan). Kode yang lebih besar dipanggil
        dengan namanya, bukan lewat alamat.

      Satu fungsi bertambah paling banyak 256 pernyataan ditambah
      ukurannya sendiri, sedalam 8 tingkat.
    - **Closure tidak dibuat lagi:** bacaan nilai tangkapan memakai
      variabel aslinya, lalu closure yang tidak dibaca siapa pun
      dihapus bersama alamat kodenya. `let mut` yang diubah closure
      tetap di box-nya, dan box itu sekarang bisa di stack.
    - **Konstruktor lokal turun ke stack:** escape analysis sekarang
      jalan dua kali. Yang pertama, sebelum reuse, menaruh di stack
      objek yang pasti tidak keluar apa pun yang dilakukan fungsi yang
      dipanggil; reuse tidak menyentuh objek itu. Tanpa ini reuse
      mengambil objek yang mati untuk konstruktor berikutnya, dan
      keduanya ke heap. Ini berlaku juga di build debug: satu snapshot
      IR berubah (`try_and_conversions`: objek lokal ke stack, objek
      hasilnya dialokasikan sendiri; jumlah alokasinya sama).
    - **Yang dijaga supaya perilaku tidak berubah:**
      - **Tail call (§5):** panggilan di posisi ekor diganti dengan
        isi fungsi yang `return`-nya dibiarkan, jadi tail call di
        dalamnya tetap tail call.
      - **Rekursi, budget dan cek stack (D30, D46):** fungsi yang
        sampai ke dirinya sendiri, lewat panggilan atau lewat closure
        yang dibuatnya, tetap fungsi. Tidak ada fungsi yang ditaruh di
        dalam dirinya, jadi setiap siklus panggilan tetap masuk ke
        satu fungsi.
      - **Kapan nilai dilepas (D31):** tidak pernah sebelum
        panggilannya. Parameter yang tidak dibaca tetap diikat ke
        argumennya, jadi `Console.log(tx)` masih menahan sender sampai
        di situ. Closure hanya dihapus kalau kodenya sudah di tempat
        panggilannya, tempat tangkapannya dibaca.
      - **`Arena.scope` tetap fungsi sendiri:** saat panic, frame
        closure melepas isi arena sebelum guard-nya mengakhiri arena.
        Dalam satu frame urutan itu tidak terjamin, dan test arena
        gagal dengan 5 objek bocor sebelum ini dijaga.
      - **Copy-on-write:** parameter yang hanya dibaca memakai
        variabel pemanggil; yang lain menjadi variabel sendiri yang
        mengambil alih argumennya, jadi salinan tetap dibuat kalau
        pemanggil masih memegang nilainya.
    - **Angka (macOS arm64, A/B `hex` sebelum dan sesudah, dua run):**
      | Program | Sebelum | Sesudah |
      |---|---|---|
      | `map`, `filter`, `reduce`, `forEach` atas 1 juta `int`, 50 putaran | 35,44 miliar instruksi, 1,53 s, 225 juta `inc` | 7,20 miliar (4,9×), 0,37 s, 100 `inc` |
      | `add` dan `dot` atas record dua field, 50 juta putaran | 22,68 miliar instruksi, 1,20 s, 50.000.005 alokasi | 6,82 miliar (3,3×), 0,31 s, 5 alokasi |
      | Binary trees depth 16 | 10,853 miliar instruksi | 10,854 miliar |
      | JSON 5.000 record × 20 | 3,813 miliar instruksi | 3,798 miliar (−0,4%) |
      - **Ukuran binary `--release` tidak membengkak:** binary trees
        868.552 → 867.368 byte, JSON 1.057.352 → 1.055.992,
        `examples/todo-api` 2.957.464 → 2.937.816; build `--release`
        `todo-api` 3,0 → 2,6 s.
      - **`HEX_STATS` suite:** alokasi sama; `inc` binary trees 2 → 1
        dan JSON 26 → 24, `dec` turun sebanyak itu.
    - **Penjaga (`bench/check.sh`):** `HEX_STATS` tidak naik (`inc`
      dan `dec` turun, empat baris di baseline diganti), build debug
      5.415 → 5.367 ms. Penjaga menandai `update.256.hex.rps` −13,9%
      di dua run, saat Go di baris yang sama juga −13,9% (mesin
      sibuk). A/B langsung server record update, compiler lama dan
      baru bergantian: 64 koneksi 165,2 dan 165,1 ribu req/s
      (rata-rata empat putaran), 256 koneksi 154,2 dan 159,2 ribu
      (tiga putaran). Tidak ada regresi; baseline waktu tidak diubah.
    - **Test:** `calls_put_in_place_change_nothing` (e2e, kedua build:
      tangkapan yang diisi di dua jalur, `let mut` yang diubah closure,
      closure yang dikembalikan fungsi, rekursi lewat closure, lewat
      dua fungsi di posisi ekor dan lewat `let rec` lokal,
      copy-on-write di fungsi kecil, sender yang ditahan sampai
      pemakaian terakhirnya, panic di dalam arena);
      `release_builds_no_closure_for_an_array_function` (e2e:
      seratus putaran tambahan mengalokasikan paling tidak 500 objek
      lebih sedikit di `--release` daripada di debug); tiga snapshot
      IR `a_release_build_*` (lower.rs). macOS: 751 test.
    - **Platform:** cek Linux di commit T200 (`--quick`, lalu suite
      e2e `--release` dan `HEX_STATS`), arm64 lalu amd64, lolos: 750
      test di masing-masing, `HEX_STATS` tidak naik. Baris yang turun
      di kedua baseline stats Linux diganti. Di amd64 alokasi binary
      trees dan JSON juga turun (137.013.986 → 137.013.949, sama
      dengan arm64 dan macOS, yang tidak berubah di baris itu), jadi
      itu bukan dari T200: baseline amd64 tampaknya tertinggal, dan
      sejak tugas mana belum ditelusuri.
    - **Yang perlu diketahui:** di dalam isi fungsi yang ditaruh di
      tempat panggilannya, argumen yang hanya dibaca dilepas sesudah
      bacaan terakhirnya (D31), bukan sesudah panggilan selesai seperti
      di build debug, tempat pemanggil memegangnya selama panggilan
      (T82). Ini hanya terlihat kalau fungsi kecil membaca sender lalu
      menunggu channel yang sama; tidak ada test yang bergantung
      padanya.
- [x] **T201: String pendek inline** (Performance plan, data layout).
  - **Apa:** string sampai 15 byte disimpan tanpa alokasi, seperti di
    spec. Nilai string menjadi lebih lebar dari satu pointer, jadi
    runtime, kedua backend, `hex-ffi` dan `Json` ikut berubah.
  - **Keputusan dulu:** tata letak string diputuskan sekali di
    `docs/decisions.md`, bersama kapasitas untuk append di tempat dari
    R17, baru dikerjakan.
  - **Test:** e2e kedua backend, alokasi JSON di `HEX_STATS` turun, angka
    JSON.
  - **Catatan hasil (2026-11-19):** selesai, dengan tata letak D131 (b):
    nilai string tetap 8 byte, dan string sampai **7 byte** disimpan di
    nilainya sendiri. Kalimat di overview diganti.
    - **Tata letak:** bit terendah nilai 1 (alamat objek selalu rata 8
      byte, jadi bit itu 0), tiga bit berikutnya panjang, tujuh byte di
      atasnya isi string, sisanya nol. Dua string pendek sama kalau
      nilainya sama. String panjang tetap objek seperti sebelumnya;
      kapasitas untuk append (R17) tetap sisa `size` objeknya.
    - **Yang membuat string pendek:** `hex_string_new` dan `build` di
      runtime, jadi hasil parse JSON, `split`, `slice`, `trim`,
      `Int.toString`, argumen program, dan literal sampai 7 byte (kedua
      backend menulisnya sebagai konstanta). Append yang hasilnya masih
      7 byte tetap tanpa objek. Template (`hex_string_with`) tetap
      membuat objek walau hasilnya pendek, jadi teks pendek tidak selalu
      dalam bentuk nilai; `==`, urutan dan hash membaca byte-nya, jadi
      kedua bentuk sama.
    - **Runtime:** `string::bytes` menerima nilai lewat referensi dan
      membaca teks pendek dari variabel yang memegangnya (sekitar 110
      pemanggil disesuaikan). `hex_inc`, `hex_dec`, `hex_is_unique`,
      `hex_share` dan salinan keluar arena melewati nilai bertanda.
    - **Codegen:** `inc`/`dec` yang ditulis sebagai IR (T196) mengecek
      bit tanda dulu. `dec` tetap satu tes: lubang yang ditinggalkan
      bagian yang sedang diubah (R6) sekarang berisi nilai string
      kosong (1), bukan null, jadi tes null di kode hasil kompilasi
      diganti tes bit itu. Atribut `align 8 dereferenceable(24)` di
      parameter dan hasil fungsi Hex (T198) dicabut, karena nilai
      string pendek bukan alamat; `nonnull noundef` tetap.
    - **`hex-ffi`:** `String` dari Hex membaca kedua bentuk; ke Hex lewat
      `hex_string_new`. ABI tidak berubah.
    - **Angka (macOS arm64, A/B sebelum dan sesudah, tiga run):**
      | Program | Sebelum | Sesudah |
      |---|---|---|
      | JSON 5.000 record × 20, alokasi | 4.600.092 (216,4 MB) | 3.200.091 (165,9 MB), −30% |
      | JSON, instruksi dan siklus | 3,41–3,45 miliar; 692–710 juta | 3,08–3,10 miliar (−10%); 615–629 juta (−11%) |
      | `hex test -bench`, `split` atas `"a,b,c,d"` | 5 alokasi, 196 B per putaran | 1 alokasi, 64 B |
      | Binary trees depth 16, instruksi | 8,351 miliar | 8,413 miliar (+0,7%) |
      | Binary trees depth 16, siklus (median enam run) | 1,68 miliar | 1,75 miliar (+4%) |
    - **Penjaga (`bench/check.sh`):** lolos. JSON 181,3 → 161,3 ms
      (−11,0%), binary trees 2.154 → 2.182 ms (+1,3%), `HEX_STATS` JSON
      −30% alokasi; baris stats yang turun diganti di baseline. HTTP,
      record update dan database turun 7–15% bersama pembandingnya
      (mesin sibuk); terhadap pembanding +1 sampai +4%. Satu
      runner pembanding (`bun:sqlite`) macet 16 menit dan dihentikan
      dengan tangan; ia bukan baris yang dijaga.
    - **Biaya di binary trees dan tata letak kode.** Run penjaga yang
      pertama gagal: binary trees +6,8%. Yang ditemukan:
      - Cek tanda sendiri murah (+0,7% instruksi sesudah tes null
        digabung). Sisanya tata letak: letak `hex_dec` dan fungsi hasil
        kompilasi bergeser karena ukuran kode lain berubah, dan kode
        yang sama jalan sampai 7% lebih lambat atau lebih cepat.
      - **Fungsi panas runtime** (`hex_alloc`, `hex_alloc_heap`,
        `hex_inc`, `hex_dec`, `free`) sekarang masing-masing di section
        sendiri yang rata 64 byte, jadi letaknya tidak lagi bergantung
        pada kode lain. Ukuran binary tidak berubah.
      - **Fungsi hasil kompilasi `--release`** diratakan 64 byte
        (`FUNCTION_ALIGN` di llvm.rs). Dengan 16 byte binary trees
        masih +6%; dengan 32 dan 64 byte +1 sampai +3%.
      - D131 mengusulkan cek hanya untuk nilai bertipe string kalau
        biayanya lebih dari 1%. Hasil ukurnya di perbatasan: instruksi
        +0,7%, penjaga +1,3%, A/B siklus +4%. **Diputuskan tidak
        dikerjakan sekarang** (Damaera, 2026-11-19): tipe baru di IR
        menyentuh 226 tempat di codegen, dan ditinjau lagi saat T202.
    - **Platform:** Linux arm64 di commit T201 lolos: `--quick` (752
      test), suite e2e `--release` dan `HEX_STATS` (tidak naik; baris
      yang turun diganti di baseline stats). Di amd64 teremulasi suite
      e2e `--release` dan `HEX_STATS` lolos; run `--quick`-nya
      menggantung sekali di `m2_acceptance_todo_api`, yang lolos saat
      dijalankan sendiri, dan run ulangnya dihentikan di 509 test tanpa
      kegagalan: amd64 penuh menunggu akhir fase, sesuai aturan
      verifikasi di `CLAUDE.md`.
    - **Ukuran binary `--release`:** JSON 1.055.992 → 1.072.584 byte
      (+1,6%), binary trees +80 byte.
    - **Test:** `string::tests::a_short_string_is_held_in_its_value`
      (runtime); `short_strings_are_held_in_their_values` (e2e, kedua
      build: tumbuh melewati 7 byte, bentuk objek dan nilai yang sama
      sebagai kunci `Map`, `switch` atas string, JSON, `Shared`,
      `Channel`, task lain, arena; seribu `split` tambahan
      mengalokasikan paling banyak seribu objek). Snapshot
      `hex_test_runs_benchmarks`, `llvm_counts` dan `llvm_described`
      berubah. macOS: 753 test.
- [x] **T202: Array record datar dan `option` tanpa ruang tambahan**
  (Performance plan, data layout).
  - `array` berisi record menyimpan record-nya secara datar, bukan
    pointer.
  - `option` dari pointer memakai null; tata letak sekarang dicek dulu.
  - **Keputusan dulu:** tata letaknya diputuskan dulu, seperti T201.
  - **Ditinjau di sini (D131):** tipe sendiri di IR untuk string, supaya
    cek tanda string pendek hanya dipasang untuk nilai string.
  - **Keputusan (D132, 2026-11-19):** dua bagian dikerjakan di sini:
    konstruktor tanpa isi menjadi nilai, dan `Some(x)` dari objek
    menjadi `x` sendiri. Array record datar menjadi tugas sendiri di M6,
    dengan benchmark array record dibuat lebih dulu. Tipe string di IR
    tetap tidak dibutuhkan: nilai bukan-objek yang baru dilewati tes bit
    yang sama.
  - **Test:** e2e, `HEX_STATS`, angka JSON dan benchmark T194.
  - **Catatan hasil, bagian 1 (2026-11-19):** konstruktor tanpa isi
    (`None`, `Ok()`, kasus enum, `Leaf`) sekarang nilai, bukan objek.
    - **Tata letak:** bit terendah 1, byte terendah `0x11`, tag di
      atasnya (`hex_runtime::object::no_fields`). Tidak ada alokasi dan
      tidak ada hitungan: `inc`, `dec`, share dan salinan arena sudah
      melewati nilai berbit terendah 1 sejak T201.
    - **Yang berubah:** kedua backend menulis konstanta untuk
      `construct` tanpa field dan membaca tag dengan satu tes bit lebih
      dulu; `rc` tidak lagi memakai bentuk kosong untuk melepas tanpa
      drop function; `json.rs` (`Null`) dan `hex-ffi` (`None`, `Ok(())`,
      kasus `#[variant]` tanpa field) membuat dan membaca nilai itu.
      IR tidak berubah, jadi tidak ada snapshot yang berubah.
    - **Angka (macOS arm64, A/B, median lima run):**
      | Program | Sebelum | Sesudah |
      |---|---|---|
      | Binary trees depth 18, alokasi | 137.013.948 | 68.332.219 (−50%) |
      | Binary trees depth 18, instruksi | 38,38 miliar | 22,61 miliar (−41%) |
      | Binary trees depth 18, siklus | 7,99 miliar | 5,10 miliar (−36%) |
      | JSON 5.000 record × 20, alokasi | 3.200.091 | 3.100.089 (`Null`) |
    - **Penjaga:** `bench/check.sh --stats-only` lolos; baris stats yang
      turun diganti di kedua baseline macOS.
    - **Test:** `constructors_without_fields_are_values` (e2e, kedua
      build: enum sebagai kunci `Map`, urutan, `==`, cetak, varian
      campuran, `Shared`, `Channel`, JSON `null`; seribu putaran yang
      membuat `Leaf`, `None`, `Ok()` dan `Red` mengalokasikan paling
      banyak seribu objek); `a_constructor_without_fields_is_its_value`
      (runtime). macOS: 755 test.
  - **Catatan hasil, bagian 2 (2026-11-19):** `option` dari apa yang
    disimpan sebagai objek (string, record, array, varian, closure,
    `option` lain) tidak lagi punya objek sendiri: `Some(x)` adalah `x`.
    - **Tata letak:** `None` adalah nilai bertanda dengan byte terendah
      `0x21` dan kedalaman sarang di atasnya
      (`hex_runtime::object::bare_none`), jadi `Some(None)`,
      `Some(Leaf)` dan `Some("")` tetap berbeda dari `None`. `option`
      dari angka tetap seperti sebelumnya: `Some` satu objek, `None`
      nilai dari bagian 1.
    - **Yang berubah:** nilai IR baru `bare tag` (0 kalau variabel
      berisi `None` tipenya, selain itu 1), dan empat helper di lowering
      (`tag_of`, `some_of`, `none_of`, `payload_of`) yang dipakai semua
      tempat yang membuat atau membongkar `option`: konstruktor,
      `switch`, field dan parameter opsional, nilai default, `Some`
      sebagai fungsi, `for` atas channel, fungsi turunan (`==`, urutan,
      hash, cetak), field JSON yang dilewati. Codec JSON dan SQL memakai
      fungsi generik stdlib, jadi ikut tanpa perubahan. `hex-ffi`:
      `Option<T>` dari tipe objek memakai tata letak yang sama.
    - **Angka (macOS arm64, A/B, median tiga run):** mencari record di
      array dan menyimpan hasilnya (`option<user>`), 3 juta putaran:
      | | Sebelum (bagian 1) | Sesudah |
      |---|---|---|
      | Alokasi | 2.296.884 | 46.884 (−98%) |
      | Instruksi | 1,563 miliar | 0,904 miliar (−42%) |
      | Siklus | 322,6 juta | 209,2 juta (−35%) |
      Benchmark suite tidak berubah (alokasi JSON dan binary trees
      masing-masing turun 2 dan 1), karena tidak ada yang menyimpan
      `option` dari objek.
    - **Penjaga:** `bench/check.sh --stats-only` lolos.
    - **Test:** `an_option_of_an_object_is_what_it_holds` (e2e, kedua
      build: `option` bersarang, `option<tree>` dengan `Some(Leaf)`,
      kunci `Map`, field dan parameter opsional, `Array.map(Some)`,
      `@deriving(json)`, `Shared`, `Channel`; seribu putaran yang
      memegang dua `Some` tidak mengalokasikan `option`); test
      `Option` di `hex-ffi` diperluas. Tiga snapshot IR berubah. macOS:
      756 test.
  - **Platform:** Linux arm64 `--quick` di commit bagian 2 lolos (755
    test). Baseline stats Linux belum diganti: angkanya turun (binary
    trees separuh), dan `--stats-only` di Linux baru dijalankan di cek
    penuh akhir fase.
  - **Tidak dikerjakan di sini:** array record datar (D132), yang
    menjadi tugas sendiri di M6 dengan benchmark array record lebih
    dulu.
- [x] **T203: Eliminasi cek di loop** (Performance plan prioritas 3).
  - **Apa:** cek bounds dan overflow dihapus di IR Hex kalau terbukti
    aman, misalnya akses elemen dengan indeks dari loop yang dibatasi
    panjang array, dan penghitung loop `for`. LLVM tidak tahu bahwa
    panjang array tidak berubah selama loop, jadi ini dikerjakan di IR
    Hex.
  - **Test:** snapshot IR. Loop yang tidak terbukti aman tetap memberi
    panic dan pesan yang sama. Angka sebelum dan sesudah.
  - **Catatan hasil (2026-11-20):** selesai untuk cek batas. Pass baru
    `crates/hex-codegen/src/checks.rs` jalan di `--release` saja,
    sesudah inlining (T200) dan sebelum referensi dihitung.
    - **Yang dihapus:** tes `i < length a` untuk penghitung `i` sebuah
      loop `for`, kalau tiga hal terbukti:
      - penghitung tidak pernah di bawah konstanta yang tidak negatif
        (awalnya kalau menghitung naik, akhirnya kalau `downto`);
      - penghitung tidak pernah di atas `length a - k` dengan `k`
        konstanta paling sedikit 1 (akhirnya kalau naik, awalnya kalau
        `downto`), juga lewat `let n = Array.length(xs)`;
      - `a` di batas itu dan di tesnya satu variabel yang diisi sekali
        (atau salinannya yang diisi sekali), dan tidak ada yang mengubah
        array-nya di tempat. Panjang array hanya berubah lewat variabel
        yang lalu diisi salinan, jadi variabel yang diisi sekali
        memegang array dengan satu panjang; `for x in xs` sudah
        bergantung pada hal yang sama.
    - **Yang tetap dites:** indeks yang dihitung dari penghitung
      (`xs[i + 1]`), loop `while`, panjang dari array lain, array yang
      diubah atau diganti di dalam loop, awal yang negatif.
    - **Overflow:** tidak ada yang diubah. Penghitung loop `for` sudah
      dihitung tanpa cek sejak T197; aritmetika pengguna tetap dicek,
      karena jangkauannya tidak terbukti dari bentuk loop saja.
    - **Angka (macOS arm64, A/B, median tiga run):** tiga loop
      berindeks atas 1 juta `int`, 300 putaran (jumlah dengan `+%`,
      jumlah dengan `+` dan `%`, dan `downto`): 7,85 → 5,76 miliar
      instruksi (−27%), 1,73 → 1,51 miliar siklus (−12%), 0,53 → 0,45
      s. `bench/check.sh --stats-only` lolos, tanpa perubahan.
    - **Test:** `a_release_build_drops_the_bounds_checks_that_cannot_fail`
      (snapshot IR: `xs[i]` tanpa tes di loop naik dan turun, `ys[i]`
      dan array yang tumbuh tetap dites);
      `bounds_checks_that_can_fail_still_panic` (e2e, kedua build: akhir
      yang kelebihan satu, array yang menyusut atau diganti di dalam
      loop, panjang array lain, awal negatif, semuanya panic dengan
      pesan yang sama). macOS: 758 test; satu kegagalan di run penuh,
      `fetch_over_https` ("Address already in use", tabrakan port antar
      test), lolos tiga kali saat dijalankan sendiri.
    - **Platform:** tidak ada cek Linux untuk tugas ini: perubahannya
      hanya di codegen `--release`, yang tidak dijalankan `--quick`;
      ikut cek penuh akhir fase.

### F10. Penutup

- [x] **T146: Penerimaan M5.** Aplikasi contoh `examples/m5/` jalan persis
  seperti ditulis, dengan kedua backend, di macOS dan Linux, dan binary
  silangnya jalan di macOS dan Linux. Aplikasi itu memakai:
  - halaman `Html`/`Htmx` dengan form, dirender lewat `Http.html`, dan
    `Alpine` bertipe (D101);
  - `Http.serve` lewat TLS dengan HTTP/2;
  - `hex/sqlite` lewat `hex add`, dan `hex/postgres` di test yang memakai
    Docker;
  - `Http.fetch` ke layanan lain, dengan `Http.withMock` di test;
  - `Crypto` untuk token sesi, dan `Url`/`Bytes` untuk link dan
    encoding;
  - test dengan `bench` dan `fuzz`, dan satu pemakaian `hex prof`;
  - stdlib dengan nama JS dan Node (D92, D94, D95), termasuk `Map`,
    `Array.toSorted` dan `Date`.

  Suite dan penjaganya lolos, angka akhir dibandingkan dengan target di
  overview, dan `README.md` serta bagian milestone di `CLAUDE.md`
  diperbarui.
  - **Catatan hasil (2026-11-19):** selesai.
    - **Aplikasi:** `examples/m5/links`, satu halaman tautan yang
      disimpan, dengan form untuk menambah tautan
      (`examples/m5/README.md`):
      - `pages.hex`: halaman `Html`; form dengan `Htmx.request`,
        `Htmx.target` dan `Htmx.swap` (route dan target ditulis sekali
        untuk halaman dan router); state `Alpine` bertipe untuk
        membuka form.
      - `app.hex`: router dengan `~onError`; `Http.html` untuk halaman
        dan fragmen; `Http.Request.formData`; sesi lewat cookie.
      - `main.hex`: `Http.serve` dengan `~tls` dari `Tls.fromFiles`
        (HTTP/2 untuk klien yang menawarkan `h2`), dan `links report`
        yang mencetak isi contoh.
      - `store.hex`: `Sql` dengan `@deriving(sql)` dan argumen `:name`,
        sama untuk `hex/sqlite` dan `hex/postgres`; `Map` dan
        `Array.toSorted` untuk mengelompokkan per host; `Date` untuk
        waktu simpan.
      - `titles.hex`: `Http.fetch` ke halaman yang ditautkan untuk
        judulnya.
      - `session.hex`: token sesi dengan `Crypto.hmacSha256` dan
        `Crypto.equal`, `Bytes` untuk base64url; `Url.parse` untuk
        tautan.
      - Test: `Http.test` atas router, `Http.withMock`, SQLite dalam
        memori, PostgreSQL saat `HEX_TEST_POSTGRES` ada, satu `bench`
        dan dua `fuzz`.
    - **Bug yang ditemukan contoh ini:** di `hex test`, `Sql.connect`
      menjawab `no driver for sqlite: URLs` walau paketnya punya
      dependency driver. `resolve_tests` tidak mendaftarkan driver
      paket; `resolve_program` sudah. Diperbaiki di `resolve.rs`, dengan
      test `tests_reach_the_packages_drivers` (package.rs).
    - **Test penerimaan** `m5_acceptance_links` (e2e.rs), di salinan
      contoh:
      - `hex add hex/sqlite` dan `hex add hex/postgres` menulis
        `[dependencies]` dan `hex.lock` persis seperti di contoh;
      - `links report` mencetak teks README tanpa leak (Cranelift di run
        biasa, LLVM di run release);
      - server jalan lewat TLS; klien Hex mengambil halaman dengan
        `Http.fetch`, ditolak tanpa sesi (403), menyimpan tautan dengan
        sesi, dan server sendiri mengambil judul halaman yang ditautkan
        lewat `Http.fetch`; ALPN `h2`; server berhenti rapi tanpa leak;
      - `hex test` (10 test), `hex test -bench`, `hex test -fuzz`, dan
        `hex prof -- report` yang menulis `hex.pprof`.
    - **Binary silang** `m5_cross_builds_run` (e2e.rs, lewat
      `scripts/cross.sh`): contoh ini, dengan driver SQLite native,
      di-build untuk `x86_64-linux`, `aarch64-linux`, `x86_64-macos` dan
      `aarch64-macos`, debug dan `--release`. Dari macOS, kedelapan
      binary jalan dan mencetak laporannya tanpa leak: yang macOS di
      mesin ini (x86-64 lewat Rosetta), yang Linux di Docker.
    - **PostgreSQL:** `scripts/postgres.sh` sekarang juga menjalankan
      `m5_acceptance_links` dengan `HEX_TEST_POSTGRES`; `testPostgres`
      contoh menulis dan membaca di server PostgreSQL 17 di Docker.
    - **Suite dan penjaga:** macOS 743 test; `bench/check.sh` tanpa
      regresi, `HEX_STATS` sama persis; baseline macOS diperbarui.
    - **Angka akhir terhadap target overview** (tabel lengkap di
      `docs/bench/m5.md`, bagian "Angka akhir M5"):
      | Target | Angka akhir | Tercapai |
      |---|---|---|
      | HTTP: paling tidak Go | 1,01× di 64 koneksi, 0,96× di 256 | sebagian |
      | Database: paling tidak Go | Postgres 0,84–0,85×, SQLite 0,16× | belum |
      | Binary trees: tidak lebih lambat dari Rust | 0,76× (malloc sistem), 2,30× (mimalloc) | ya terhadap malloc sistem |
      | JSON: dalam 3× Rust | 1,75× (2,35× terhadap mimalloc) | ya |
      | Build debug: dalam 1,5× Go | 1,64× | belum |
      | Build ulang: tidak lebih lambat dari Go | 0,80× | ya |
    - **Platform:** cek Linux penuh di commit T146, arm64 lalu amd64,
      lolos (745 test di masing-masing, suite e2e `--release`, contoh
      M1, `HEX_STATS` sama dengan baseline). Di dalamnya
      `m5_acceptance_links` jalan dengan kedua backend, dan
      `m5_cross_builds_run` mem-build kedua target Linux dan menjalankan
      binary untuk arsitektur container itu. Binary macOS tidak di-build
      di Linux (butuh `SDKROOT`).
    - **Dokumen:** `README.md` dan bagian milestone di `CLAUDE.md`
      diperbarui. T200–T203 tidak dikerjakan di M5 (D122 mengizinkan
      pindah ke M6); T142–T144 ditunda (D113).

## Belum di M5

- **Stdlib:** `Path`, `Process`, `Toml`, `Regex`, `Compress`, `Iter`
  (stdlib §3, §4, §6), zona waktu bernama di `Date` (stdlib §9), dan `Fs.open` dengan
  handle file (D25 masih terbuka). Apakah `Fs`, `Path` dan `Process`
  juga mengikuti nama Node (`readFile`, `child_process`) diputuskan saat
  modul itu dikerjakan.
- **Test:** `Test.golden`, `Test.serial`, `hex test -cover`, `hex test
  ./sub/...`, dan override `Time.withFixed`, `Env.withVars`, `Log.collect`
  (stdlib §7).
- **Tooling:** reload browser di `hex dev` (overview) dan layanan registry
  hex.sh (D72).
- **Platform:** Windows, x86-64 dan arm64 (T142–T144, D113).
- **Setelah v0.1:** WebSocket, HTTP/3, `select`, `dyn`, associated
  types, custom deriving. `Http.live` dihapus (D101).
- **M6:** island yang ditulis dalam Hex dan dikompilasi ke WASM lewat
  LLVM (D101; eksperimen ukuran: sekitar 10 KB gzip untuk dua island).
- **Usulan sesudah M5:** SQL bertipe dengan `@deriving(table)`, `Query`
  dan `hex db` (D102).
