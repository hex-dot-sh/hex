# Hex untuk Cursor dan VS Code

Pewarnaan sintaks untuk file `.hex`.

Pasang sekali per mesin, dari root repo Hex:

```sh
ln -sfn "$PWD/editors/vscode" ~/.cursor/extensions/hex.hex-language-0.1.0
```

VS Code memakai folder yang sama di `~/.vscode/extensions/`.

Lalu jalankan **Developer: Reload Window**. Nama folder wajib
`hex.hex-language-0.1.0` (publisher, nama, versi dari `package.json`).
