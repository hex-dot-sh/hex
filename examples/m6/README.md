# Contoh M6: `htmx`

Aplikasi contoh htmx 4 (T218, D133–D135): satu halaman "ruang" untuk
pengunjung yang sudah masuk, berisi catatan yang bisa dicari, file yang
diunggah, dan obrolan. Ia memakai:

- route bertipe (`@deriving(Http.Route)`, `src/routes.hex`): route ditulis
  sekali untuk router (`Http.routes`), tautan (`Http.href`) dan atribut
  htmx (`Htmx.request`, `Htmx.Sse.connect`, `Htmx.Ws.connect`);
- login dengan form biasa (tanpa htmx) yang menjawab `303` dan cookie
  sesi bertanda tangan (`Http.Cookie.setSigned`/`getSigned`, kunci dari
  `HTMX_COOKIE_KEY`, atau kunci acak untuk tiap jalannya server), dan
  `Http.Middleware.csrf`: token di field `_csrf` untuk form biasa, dan di
  header `x-csrf-token` untuk setiap request htmx, lewat
  `Htmx.inherited(Htmx.headers(...))` di `body` (`src/pages.hex`,
  `src/app.hex`);
- pencarian catatan saat mengetik (`Htmx.trigger(Input, ~delay)`), dengan
  tautan yang dimuat lebih dulu saat pointer di atasnya
  (`Htmx.Preload.on(~event=Mouseover)`); tanpa htmx, pencarian dan catatan
  tetap halaman biasa (`Htmx.Request.isHtmx`);
- upload file lewat form multipart (`Http.Request.formData`,
  `Form.getFile`, paling banyak 1 MB); jawabannya membuka aliran
  server-sent events (`Http.sse`) yang mengirim progres pekerjaan pada
  file itu (menghitung barisnya, sepuluh langkah) sampai event `done`
  menutupnya (`Htmx.Sse.close`); browser yang tersambung ulang
  melanjutkan dari `Last-Event-ID` (`Http.Sse.lastEventId`). Error-nya
  HTML yang dikirim `Htmx.status` ke `#upload-error`, dan upload yang
  berhasil mengosongkannya lewat `Htmx.partial`;
- obrolan lewat WebSocket (`Http.WebSocket.upgrade`, `Htmx.Ws.connect`,
  `Htmx.Ws.send`): pesan dibaca dengan `Htmx.Ws.read` ke record
  `@deriving(Json)`, dan dikirim ke setiap halaman sebagai
  `Htmx.Ws.message`; halaman yang datang belakangan mendapat sepuluh
  pesan terakhir (`src/chat.hex`, dengan `Shared`, `Channel` dan `Task`);
- file statis dari `public/` di bawah `/assets` (`Http.static`);
- `Http.Middleware.logger`, `requestId` dan `recover`, dan halaman untuk
  alamat yang tidak ada (`Http.notFound`);
- test lewat `Http.test` untuk setiap bagian, tanpa socket
  (`src/app.test.hex`, `src/uploads.test.hex`).

htmx dan ekstensinya dimuat dari jsDelivr dengan hash-nya (`Htmx.script`,
`Htmx.Preload.script`, `Htmx.Sse.script`, `Htmx.Ws.script`).

## Menjalankan

Di `htmx/`:

```bash
hex build && ./htmx 8080
```

```bash
hex build --release && ./htmx 8080
```

Lalu buka `http://localhost:8080/`. Server menulis `listening on :8080`,
lalu satu baris log untuk tiap request, dengan id-nya. File `public/`
dibaca dari folder kerja, jadi jalankan dari `htmx/`.

- `HTMX_COOKIE_KEY`: kunci yang menandatangani cookie sesi dan CSRF (32
  byte atau lebih; beberapa kunci dipisah koma, yang pertama
  menandatangani dan semuanya memeriksa). Tanpa itu, kunci acak, jadi
  semua orang keluar saat server dimulai ulang.
- `HTMX_STEP_MS`: lama tiap langkah pekerjaan pada file yang diunggah,
  supaya progresnya terlihat (100 kalau tidak diberikan).

Server ini melayani HTTP biasa, jadi cookie-nya tanpa `Secure`; di
belakang TLS, beri `~secure=true` ke `Http.Cookie.setSigned` dan
`Http.Middleware.csrf`.

## Test

```bash
hex test
```

Test e2e `m6_htmx_example` (`crates/hex-cli/tests/e2e.rs`) mem-build
salinan contoh ini dengan kedua backend, menjalankan server-nya, dan
mencoba setiap bagian lewat HTTP sungguhan: login dengan token CSRF,
file statis, halaman 404, pencarian, upload multipart dengan progres SSE
(juga sesudah `Last-Event-ID`), dan obrolan dengan dua WebSocket.
