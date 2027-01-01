# Contoh browser: `rows`

Contoh penerimaan target `wasm32-browser` (WA10): penghitung, input teks,
dan daftar 1.000 baris yang bisa dicoret.

- `src/main.hex`: model, tampilannya, dan apa yang diubah sebuah event.
- `src/dom.hex`: tampilan sebagai nilai, HTML-nya, dan perubahan dari satu
  tampilan ke berikutnya.
- `native/`: crate Rust yang meneruskan perubahan ke halaman dan event ke
  program, dengan `Callback<Event>`.
- `web/rows.js`: JavaScript paket, yang mengubah halaman dan mendengar
  event.

## Menjalankan

```bash
rustup target add wasm32-unknown-unknown
hex build --release --target wasm32-browser
python3 -m http.server 8000
```

Lalu buka <http://localhost:8000>. Build menulis `rows.wasm`, `rows.js` dan
`rows.rows.js` di sebelah `index.html`.

`scripts/browsers.mjs` menjalankan contoh ini di Chrome, Firefox dan WebKit
dengan pemeriksaan yang sama seperti test di Node.
