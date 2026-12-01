# Perubahan: guest mengisi keranjang, lalu login

## Kenapa

Guest boleh punya keranjang sebelum login. Setelah login, keranjang itu
harus menjadi milik member-nya.

## Actor

### Ubah

- `Guest` menjadi `Guest(sessionId)`

## Session (baru)

### Tambah

- status `Anonymous`, `LoggedIn(member)`
- aksi `Login(member)`, `Logout`
- `actor`: pelaku dihitung dari session, tidak dikirim dari luar

## Order

### Tambah

- pemilik `BySession(sessionId)` atau `ByMember(member)`, dulu selalu member
- aksi `Claim(member)`, oleh Guest pemilik: pemiliknya berganti, statusnya
  tetap. Hanya terjadi saat login; dari luar selalu ditolak
- error `LoginRequired`: guest menekan Checkout pada keranjangnya sendiri
- aturan `guestsNeverCheckOut`

### Ubah

- `Cancel`: guest boleh membatalkan keranjang session-nya sendiri
- aturan `guestChangesNothing` menjadi `guestsTouchOnlyTheirOwn`

## App (baru)

### Tambah

- satu `step` untuk semua session dan pesanan, dari `source`
  (`Browser(sessionId)`, `System`, `Provider`)
- aturan `loggedInSessionsOwnNoGuestOrder`
- aturan `oneOpenOrderPerMember`: terbuka berarti `Cart` atau
  `AwaitingPayment`
- bisa dicapai: `aGuestCartCanBePaidAfterLogin`

## Pertanyaan untuk produk

Pemeriksa menemukan dua urutan. Yang pertama, dengan login yang hanya
menyerahkan keranjang:

1. Browser("s1"): Login(7)
2. Browser("s2"): Login(7)

Member 7 jadi punya dua keranjang. Setelah login dibuat membatalkan
keranjang lama, pemeriksa menemukan yang kedua:

1. Browser("s1"): Login(7)
2. Browser("s1"): Checkout pesanan 1
3. Browser("s2"): Login(7)
4. Provider: PaymentFailed pesanan 1

Pesanan 1 sedang ditagih saat login kedua, jadi tidak dianggap keranjang;
tagihannya lalu gagal dan ia kembali menjadi keranjang kedua.

Yang dipasang sekarang adalah keputusan sementara: pesanan yang dibawa
login menang, dan pesanan lama yang masih terbuka dibatalkan, termasuk
yang sedang ditagih (uangnya kembali lewat `RefundDue`). Ini perlu
diputuskan produk. Pilihan lain: pesanan lama menang, pesanan yang sedang
ditagih tidak pernah dibatalkan otomatis, atau isinya digabung (belum bisa
dimodelkan, karena pesanan di sini belum punya isi).
