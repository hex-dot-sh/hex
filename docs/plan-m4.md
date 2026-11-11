# Rencana M4: ekosistem

**Status: draf** (belum disetujui). Tugas dari roadmap M4 belum disusun;
yang ada baru tugas yang dibawa dari M3. Rencana M3 ada di
`docs/plan-m3.md`.

Sumber: `CLAUDE.md`, `docs/roadmap.md` (M4), dan `docs/bench/m3.md`.

Penomoran tugas melanjutkan M3 (T97 dan seterusnya). Nomornya diberikan
saat rencana ini disusun lengkap.

## Belum disusun

Dari roadmap M4:

- trait dan `impl` buatan pengguna;
- `hex add` dan registry;
- jembatan Rust `#[hex::export]` untuk pengguna;
- LSP lengkap (dasarnya sudah ada, D53) dan `hex doc`.

## Dibawa dari M3

- [ ] **`Json.parse` di runtime** (Performance plan: JSON parse dan print,
  data layout).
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
  - **Rencana.**
    - `Json.parse` memanggil fungsi runtime, seperti `Json.print`
      (`hex_json_print`, T91). Fungsi itu mem-parse langsung dari byte
      string dan membangun `node` dengan tata letak yang sudah dipakai
      `hex_json_print`.
    - Satu alokasi per nilai JSON, dan string tanpa salinan perantara.
    - Pesan error tetap sama persis: baris, kolom dan teks yang sama
      (D48), termasuk batas kedalaman 128.
    - Parser Hex yang lama dihapus, atau disimpan sebagai pembanding di
      test.
  - **Test.**
    - Semua test `Json` yang ada tetap lolos tanpa mengubah snapshot,
      termasuk pesan error dan `@deriving(json)`.
    - Test baru: hasil parser runtime sama dengan parser Hex untuk
      `bench/json` dan kasus-kasus tepi (escape `\u`, surrogate pair,
      angka besar, `-0`, kedalaman 128 dan 129).
    - Penerimaan M2 (`todo-api`) tetap lolos.
  - **Target.**
    - JSON dalam 2× Rust, di bawah usulan 3× di `docs/bench/m3.md`;
    - alokasi per putaran sekitar satu per nilai;
    - `json.hex.*` di baseline diperbarui;
    - HTTP JSON diukur lagi, karena `Http.Request.json` memakai
      `Json.parse`.
