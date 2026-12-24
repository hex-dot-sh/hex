# Aurelle untuk Hex: `aurelle`

Design system situs hex.sh (D290, tampilan D369): hitam, putih dan
abu-abu, garis 1px, tanpa warna aksen; warna hanya untuk sintaks kode dan
status sukses, peringatan dan error. Semua huruf dari sistem pembaca: judul serif, teks
sans, kode mono; tidak ada font yang diunduh. Struktur paketnya berasal
dari Aurelle (`~/Code/elegant-design-system`), tampilannya tidak lagi.
Seluruh stylesheet-nya ditulis dengan `Html.Css` (D289); tidak ada file CSS
yang ditulis tangan.

Dipakai `site/web` lewat `aurelle = { path = "../aurelle" }`, jadi di kode
modulnya `Aurelle.Button`, `Aurelle.Theme`, dan seterusnya.

| Modul | Isi |
| --- | --- |
| `Tokens` | nilai Hex: keluarga font, skala tipe (`Clamp` untuk judul besar), jarak 4px, radius, garis, gerak, lebar |
| `Theme` | warna sebagai variabel CSS, terang dan gelap (`prefers-color-scheme`, atau `data-theme` di `html`), dasar halaman |
| `Text` | display, heading, lead, small, kicker, eyebrow, overline, link, `kbd`, kode inline |
| `Button` | `Primary`, `Outline`, `Soft`, `Ghost`; `Compact`, `Regular`, `Roomy` |
| `Nav` | header lengket yang datar, dengan garis di bawahnya, `aria-current` untuk halaman yang terbuka |
| `Card` | card bergaris tipis, card yang seluruhnya tautan, panel |
| `Tag` | label: netral, ink, dan satu per status |
| `Callout` | catatan berwarna status |
| `Code` | blok kode dengan kepala (nama file, bahasa); `Code.tokens` memberi warna ke class pewarna mana pun |
| `Table` | tabel dengan bingkai yang bisa digeser |
| `Prose` | teks panjang tanpa class (keluaran `Markdown.toHtml`) di bawah `.au-prose` |
| `Page` | container, section, hero, grid, split, stack, row, footer |
| `Field` | kotak teks |
| `Sheet` | semua aturan berurutan; `Sheet.text()` adalah isi file `.css` |

Setiap komponen punya nama class sebagai konstanta yang dipakai markup dan
selector-nya, fungsi yang memberi `Html.t`, dan `rules()`. Warna dipakai
bertipe lewat `Var("ink")`; nilainya string di `Theme.colors`, karena
`Html.Css` belum bisa menulis warna bertipe sebagai nilai variabel (temuan
WEB7 di `docs/plan-web.md`).

```bash
cd site/aurelle
hex test            # golden seluruh stylesheet (src/testdata/aurelle.golden) dan markup
hex test -update    # menulis ulang golden sesudah perubahan yang disengaja
```

Semua komponen tampil di `/design` situs (`site/web`).
