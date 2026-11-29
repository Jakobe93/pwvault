# NXT Vault (pwvault)

A small offline password manager for Windows, written in Rust with egui.
One `.exe`, no installer, no account, no internet.

- **Encryption:** AES-256-GCM; key from the master password via PBKDF2-SHA256 (600,000 rounds).
- **Storage:** one encrypted file, `Documents\NXT Vault\vault.nxtvault` by default. It can be moved
  anywhere (e.g. a shared folder on another PC); two copies saving to the same file are merged.
- **PIN unlock:** per PC, stored in `%APPDATA%\NXT Vault\pin.json`; removed after 5 wrong tries.
- **Items:** logins (with 2FA codes), cards, Wi-Fi, secure notes. Health check for weak, reused and old passwords.
- **Generator:** passwords or passphrases (EFF word list), one or up to 50 at a time.
- **Import:** CSV from browsers/other managers, or a plain text list (pasted or `.txt`) with a preview.
- **Format:** the same as the NXT Vault web apps, so backups open in either.

## Download

Every push builds the app in GitHub Actions (Actions tab → latest run → *NXT-Vault-windows*).
Tagging a version (`git tag v0.2.0 && git push --tags`) attaches the zip to a GitHub Release.

## Build it yourself

```
cargo build --release      # on Windows: target\release\nxt-vault.exe
cargo test --release
```

## Layout

- `src/core.rs`: vault format, crypto, PIN, generator, strength, TOTP, CSV and text import (unit-tested)
- `src/store.rs`: files on disk
- `src/ui.rs`: the interface
- `assets/`: Rajdhani font (SIL OFL), EFF word list, icon
