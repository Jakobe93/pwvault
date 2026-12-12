**Download:** `NXT-Vault-windows.zip` below. Unzip it anywhere and run `NXT Vault.exe`. There's nothing to install.

The first time you run it, Windows SmartScreen may warn you because the app isn't code-signed. Click **More info**, then **Run anyway**.

Your vault stays in `Documents\NXT Vault\`. From 0.4 on, updates install from **Settings → Updates**; replacing the .exe by hand also keeps your vault and settings.

New in 0.4.0:
- **Updates from inside the app:** Settings → Updates shows your version. *Update now* downloads the new version from this page, checks it against its published SHA-256 (it refuses a download that doesn't match), swaps it in and restarts. A quiet check runs once a day, and the Settings tab gets a dot when there's an update. You can turn the daily check off.
- This is the last version you need to download by hand.

New in 0.3.3:
- **Copied passwords stay out of Windows clipboard history (Win+V) and cloud clipboard sync.** Only the place you paste into ever sees them.
- **Backup reminder:** the Health tab warns when the vault hasn't been backed up in 30 days, with a button to turn on automatic backups.
- **Fixed:** when the app started with a PIN set, the lock screen could redraw nonstop. That wasted CPU and, on some systems, ignored your typing.

New in 0.3.2:
- **Opening another vault file keeps your PIN and Windows Hello.** They stay with the vault they were set up for, and switching back brings them back.
- Automatic backups of a different vault file get their own names, so they can't push out your vault's last 10.
- The Notes card now lines up with the cards above it.

New in 0.3.1:
- **NXT title bar:** the Windows title strip is gone. Drag the NXT VAULT header to move the window, and double-click it to maximise. A lock dot shows whether the vault is locked. Window buttons match the app.
- **One copy at a time:** opening NXT Vault while it's already running (even in the tray) brings that copy forward instead of starting a second one.

New in 0.3:
- **Quick search:** Ctrl+Shift+Space from anywhere, type, and Enter copies the password. The app stays in the tray.
- **Windows Hello unlock** (Settings > Security).
- **Password history:** each item keeps its last 10 passwords.
- **Automatic backups:** hourly encrypted copies to a folder you choose, keeping the last 10.
- **Breach check:** an optional check on the Health tab, using HIBP k-anonymity. Your passwords are never sent.
- **Generator presets:** save settings such as "Bank: no symbols".
