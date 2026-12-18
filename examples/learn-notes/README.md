# Contoh: Notes (proyek terpandu di /learn/project)

Paket utuh dari proyek terpandu situs: halaman catatan dengan `Html`, route
bertipe, SQLite lewat `Query`, form, htmx, test dengan `Http.test` dan satu
binary untuk server (LRN9, D305 (c)).

Pelajaran di `site/web/content/project/` menulis file-file ini dalam tujuh
langkah, dengan pagar ` ```hex file=src/x.hex `. Test e2e `learn_project`
(`crates/hex-cli/tests/learn_examples.rs`) merakit paket tiap langkah dari
pagar-pagar sampai langkah itu, menjalankan `hex build`, `hex test` dan
program yang keluarannya dijanjikan halaman (` ```text run `), dan
mencocokkan paket langkah terakhir dengan folder ini, file demi file.
`migrations/notes/snapshot.json` tidak ditampilkan; test menjalankan
`hex db generate --check` pada folder ini.

Mengubah satu file di sini berarti mengubah pagar di pelajaran, dan
sebaliknya.

    hex test            # empat test
    hex build && ./notes
    hex build --release # satu binary; PORT dan NOTES_DB mengatur pengaturannya
