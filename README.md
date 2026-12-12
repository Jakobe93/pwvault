# NXT Vault (pwvault)

A small offline password manager for Windows, written in Rust with egui.
One `.exe`, no installer, no account. Nothing goes online except the optional breach check and the update check (once a day, can be turned off).

![NXT Vault: vault list, item with a 2FA code, generator making 5 at once, health with a breach check](docs/screenshots/hero.png)

![Lock screen, quick search, password history, settings](docs/screenshots/more.png)

<sub>Left to right, top row: the vault, an item with its 2FA code, the generator with the *Bank* preset making 5,
the Health tab after a breach check. Bottom row: the lock screen, quick search (`Ctrl+Shift+Space`), password history,
settings. Every name and password shown is made-up demo data (see below).</sub>

## Try it with the demo vault

[`docs/demo/demo.nxtvault`](docs/demo/demo.nxtvault) is the vault in the screenshots. In the app, press
**Open a vault file…** on the lock screen, pick it, and unlock with **`demo-demo-demo-42`**. It has
nine made-up items: a login with a 2FA code, a bank login with two old passwords in its history, two
logins sharing the weak password `summer2024` (so Health and the breach check have something to flag),
an old one, a Wi-Fi network, the `4111…` test card, a note, and two generator presets.
`node docs/demo/make-demo.mjs out.nxtvault` makes a fresh copy.

Switch back to your own vault the same way: *Open a vault file…* and pick
`Documents\NXT Vault\vault.nxtvault`. Trying the demo doesn't touch your own vault: this PC's PIN and
Windows Hello stay tied to the vault they were set up for and come back when you switch back, and
automatic backups of the demo get their own file names (`nxt-vault-demo-auto-…`), so they never push out yours.

## Features

- **Encryption:** AES-256-GCM; key from the master password via PBKDF2-SHA256 (600,000 rounds).
- **Storage:** one encrypted file, `Documents\NXT Vault\vault.nxtvault` by default. It can be moved
  anywhere (e.g. a shared folder on another PC); two copies saving to the same file are merged.
- **PIN unlock:** per PC, stored in `%APPDATA%\NXT Vault\pin.json`; removed after 5 wrong tries.
- **Windows Hello unlock:** per PC; a Hello key signs a stored challenge, and the signature unwraps the vault key.
- **One window, one copy:** no Windows title bar (the header is the title bar); launching again focuses the open copy.
- **Quick search:** `Ctrl+Shift+Space` from anywhere, type, `Enter` copies the password. Lives in the tray.
- **Updates:** Settings → Updates installs new releases in one click; each download is checked against its SHA-256 before the exe is swapped.
- **Clipboard:** copies are kept out of Windows clipboard history and cloud sync, and clear after 30 s.
- **Backup reminder:** Health warns when there's been no backup in 30 days.
- **Password history:** the last 10 passwords of each item.
- **Automatic backups:** encrypted copies to a folder you pick, at most hourly, last 10 kept.
- **Breach check (optional):** Have I Been Pwned range API (k-anonymity: only 5 hex characters of each SHA-1 leave the PC).
- **Items:** logins (with 2FA codes), cards, Wi-Fi, secure notes. Health check for weak, reused and old passwords.
- **Generator:** passwords or passphrases (EFF word list), one or up to 50 at a time, with saved presets.
- **Import:** CSV from browsers/other managers, or a plain text list (pasted or `.txt`) with a preview.
- **Format:** the same as the NXT Vault web apps, so backups open in either.

## Download

Get **`NXT-Vault-windows.zip`** from the [latest release](../../releases/latest), unzip, run `NXT Vault.exe`.

Every push to `main` builds the app on GitHub Actions and attaches the zip to the release named
after the `version` in `Cargo.toml` (`.github/workflows/build.yml`). Bump the version for a new
release; the same version again just replaces the zip. Each run's zip is also under
Actions → the run → *Artifacts*.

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
