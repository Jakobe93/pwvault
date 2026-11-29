NXT Vault (offline password manager for Windows)

RUN IT
  Double-click "NXT Vault.exe". No install, no account, no internet.
  First launch: Windows SmartScreen may say "Windows protected your PC"
  because the app isn't code-signed. Click "More info", then "Run anyway".
  You can put the .exe anywhere (e.g. C:\Apps\NXT Vault\) and pin it to Start/taskbar.

WHERE YOUR DATA LIVES
  Vault (encrypted):   Documents\NXT Vault\vault.nxtvault
                       (change it in Settings > Vault file > Move, e.g. to a shared folder)
  This PC's settings:  %APPDATA%\NXT Vault\config.json
  This PC's PIN:       %APPDATA%\NXT Vault\pin.json   (never travels with the vault)
  Each save keeps the previous version as vault.nxtvault.bak next to it.

SECURITY
  AES-256-GCM, key from your master password via PBKDF2-SHA256 (600,000 rounds).
  Same file format as the NXT Vault web apps: backups move between them.
  There is no password reset. Keep a backup (Settings > Backup > Save).

IMPORTING
  Settings > Import text list: paste a Notepad list (or open the .txt). One entry per line,
  e.g. "Amazon - me@email.com - password", or blocks with user: / pass: lines. Check the
  preview, then import. Afterwards DELETE the Notepad file: it is not encrypted.
  Settings > Import CSV: exports from Chrome, Edge, Firefox, Bitwarden, 1Password.

KEYS
  Ctrl+F or /  search      Up/Down  pick      Enter  open / edit
  Ctrl+N       new item    Ctrl+S   save      Esc    back / cancel
  Ctrl+L       lock        Generator tab: Space = new one, C = copy

Font: Rajdhani, SIL Open Font License 1.1 (Rajdhani-LICENSE.txt).
