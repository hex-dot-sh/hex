# Perubahan: konfirmasi pembayaran yang datang terlambat

## Kenapa

Pemeriksa menemukan urutan ini di model pertama:

1. Member(1): Checkout, ke AwaitingPayment
2. Member(1): Cancel, ke Cancelled
3. Provider: PaymentConfirmed, ditolak: Closed

Provider sudah mengambil uangnya, tetapi pesanan menolak kabarnya, jadi
uang itu tidak tercatat di mana pun. Hal yang sama terjadi kalau pesanan
kedaluwarsa lebih dulu.

## Order

### Tambah

- status `RefundDue`: uang sudah diambil untuk pesanan yang sudah ditutup,
  dan sedang dikembalikan
- status `Refunded`: uangnya sudah kembali
- aksi `RefundDone`, oleh Provider: dari `RefundDue` ke `Refunded`
- efek `PayBack(jumlah)`
- error `NoRefundRunning`
- aturan `moneyCanComeBack`: uang yang terlanjur diambil bisa kembali
  sampai habis

### Ubah

- `PaymentConfirmed` pada `Cancelled` atau `Expired` yang tagihannya masih
  berjalan: dulu ditolak, sekarang ke `RefundDue` dengan efek `PayBack`
- `PaymentFailed` pada `Cancelled` atau `Expired` yang tagihannya masih
  berjalan: dulu ditolak, sekarang diterima dan tagihannya ditutup
- aturan `moneyHasAPurpose`: `RefundDue` juga tujuan yang sah
- aturan `providerNewsIsNeverRefused`: berlaku juga untuk `RefundDone`

### Hapus

- tidak ada

## Contoh

- Checkout, Expire, PaymentConfirmed: status `RefundDue`, efek
  `PayBack(100)`; lalu RefundDone: status `Refunded`
  (`testALateConfirmationIsPaidBack`)
