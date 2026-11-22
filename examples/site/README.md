# Contoh T205: `site`

Situs kecil yang dilayani atau di-build dari satu router (D123, D164):
beranda, `/about`, daftar post, satu halaman per post, `/feed.xml`, dan
`public/style.css`. Ia memakai:

- halaman `Html` sebagai fungsi biasa (`src/pages.hex`);
- satu router (`src/app.hex`) untuk server dan untuk build;
- `/posts/:slug` yang halamannya ditulis dari daftar path: `Posts.paths`
  memberi satu path per post (`src/posts.hex`), seperti
  `generateStaticParams`;
- `Http.prerender` untuk build, lalu `Fs.copy("public", outDir)` untuk
  aset (`src/site.hex`);
- `Flag` untuk memilih `serve` atau `build` (`src/main.hex`);
- test dengan `Http.test` dan `Fs.withMemory`, jadi tidak ada yang
  menyentuh disk (`src/site.test.hex`).

## Menjalankan

```bash
hex build
./site                      # server di :8080
./site --port 3000
./site --build              # menulis dist/
./site --build --out-dir www
```

`./site --build` mencetak `wrote dist/` dan menulis:

```text
dist/about/index.html
dist/feed.xml
dist/index.html
dist/posts/hello-hex/index.html
dist/posts/index.html
dist/posts/one-router/index.html
dist/posts/plain-files/index.html
dist/style.css
```

Isi `dist/` bisa dilayani host statis mana pun. `Http.prerender` tidak
menghapus isi `outDir`; hapus dulu kalau ingin build bersih.

Server memberi file `public/` lewat route kecil (`src/public.hex`) sampai
ada `Http.static`.

```bash
hex test
```
