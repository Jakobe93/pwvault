//! Where things live on disk.
//! - The vault: one encrypted file, by default `Documents\NXT Vault\vault.nxtvault`.
//!   It can live anywhere, including a shared folder on another PC.
//! - This PC's settings and PIN: `%APPDATA%\NXT Vault\`. The PIN never travels with the vault.

use crate::core::{Blob, HelloWrap, PinWrap};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

fn home() -> PathBuf {
    std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."))
}
pub fn app_dir() -> PathBuf {
    if let Some(d) = std::env::var_os("NXT_VAULT_APPDIR") { return PathBuf::from(d); }
    match std::env::var_os("APPDATA") {
        Some(a) => PathBuf::from(a).join("NXT Vault"),
        None => home().join(".config").join("nxt-vault"),
    }
}
pub fn default_vault_path() -> PathBuf { home().join("Documents").join("NXT Vault").join("vault.nxtvault") }

fn yes() -> bool { true }

#[derive(Serialize, Deserialize, Clone)]
pub struct Config {
    #[serde(default)]
    pub vault_path: Option<PathBuf>,
    /// Automatic backups go here (this PC only); None = off.
    #[serde(default)]
    pub backup_dir: Option<PathBuf>,
    /// Ctrl+Shift+Space quick search; keeps the app in the tray when the window is closed.
    #[serde(default = "yes")]
    pub quick: bool,
    /// When a backup was last saved by hand (Settings → Backup), unix seconds.
    #[serde(default)]
    pub last_manual_backup: Option<u64>,
    /// Look for a new version once a day.
    #[serde(default = "yes")]
    pub auto_update: bool,
    /// When updates were last checked, unix seconds.
    #[serde(default)]
    pub update_checked: Option<u64>,
}
impl Default for Config {
    fn default() -> Self { Config { vault_path: None, backup_dir: None, quick: true, last_manual_backup: None, auto_update: true, update_checked: None } }
}
impl Config {
    pub fn path(&self) -> PathBuf { self.vault_path.clone().unwrap_or_else(default_vault_path) }
}
pub fn load_config() -> Config {
    fs::read(app_dir().join("config.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}
pub fn save_config(c: &Config) {
    let d = app_dir();
    let _ = fs::create_dir_all(&d);
    let _ = write_atomic(&d.join("config.json"), &serde_json::to_vec_pretty(c).unwrap_or_default());
}

pub fn read_blob(path: &Path) -> Result<Option<Blob>, String> {
    match fs::read(path) {
        Ok(b) => serde_json::from_slice::<Blob>(&b).map(Some).map_err(|_| "THAT FILE IS NOT AN NXT VAULT".into()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("CAN'T READ THE VAULT FILE: {e}").to_uppercase()),
    }
}
pub fn write_blob(path: &Path, blob: &Blob) -> Result<(), String> {
    if let Some(d) = path.parent() { fs::create_dir_all(d).map_err(|e| format!("CAN'T CREATE THE FOLDER: {e}").to_uppercase())?; }
    if path.exists() { let _ = fs::copy(path, path.with_extension("nxtvault.bak")); }
    write_atomic(path, &serde_json::to_vec(blob).map_err(|e| e.to_string())?).map_err(|e| format!("CAN'T SAVE THE VAULT: {e}").to_uppercase())
}
fn write_atomic(path: &Path, data: &[u8]) -> std::io::Result<()> {
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, data)?;
    fs::rename(&tmp, path)
}

fn pin_path() -> PathBuf { app_dir().join("pin.json") }
pub fn read_pin() -> Option<PinWrap> { fs::read(pin_path()).ok().and_then(|b| serde_json::from_slice(&b).ok()) }
pub fn write_pin(w: &PinWrap) {
    let _ = fs::create_dir_all(app_dir());
    let _ = write_atomic(&pin_path(), &serde_json::to_vec(w).unwrap_or_default());
}
pub fn clear_pin() { let _ = fs::remove_file(pin_path()); }

fn hello_path() -> PathBuf { app_dir().join("hello.json") }
pub fn read_hello() -> Option<HelloWrap> { fs::read(hello_path()).ok().and_then(|b| serde_json::from_slice(&b).ok()) }
pub fn write_hello(w: &HelloWrap) {
    let _ = fs::create_dir_all(app_dir());
    let _ = write_atomic(&hello_path(), &serde_json::to_vec(w).unwrap_or_default());
}
pub fn clear_hello() { let _ = fs::remove_file(hello_path()); }

/// Writes a timestamped copy into `dir` at most once an hour; keeps the newest `keep`.
/// Backups of the default vault are `nxt-vault-auto-<time>`; any other vault file gets its own
/// name (`nxt-vault-<file>-auto-<time>`), so opening a second vault never pushes out the first's.
pub fn auto_backup(dir: &Path, vault: &Path, blob: &Blob, keep: usize) -> Result<bool, String> {
    let prefix = backup_prefix(vault);
    fs::create_dir_all(dir).map_err(|e| format!("BACKUP FOLDER: {e}").to_uppercase())?;
    let mut files = auto_backups(dir, &prefix).map_err(|e| e.to_string())?;
    if let Some((t, _)) = files.last() {
        if t.elapsed().map(|e| e.as_secs() < 3600).unwrap_or(false) { return Ok(false); }
    }
    let stamp: String = blob.saved.clone().unwrap_or_default().chars().take(19).map(|c| if c == ':' || c == 'T' { '-' } else { c }).collect();
    let name = dir.join(format!("{prefix}{stamp}.nxtvault"));
    write_atomic(&name, &serde_json::to_vec(blob).unwrap_or_default()).map_err(|e| format!("AUTO-BACKUP FAILED: {e}").to_uppercase())?;
    files.push((std::time::SystemTime::now(), name));
    while files.len() > keep { let (_, p) = files.remove(0); let _ = fs::remove_file(p); }
    Ok(true)
}

fn backup_prefix(vault: &Path) -> String {
    let stem: String = vault.file_stem().and_then(|s| s.to_str()).unwrap_or("vault").chars().filter(|c| c.is_alphanumeric() || *c == '-' || *c == '_').collect();
    if stem.is_empty() || stem == "vault" { "nxt-vault-auto-".to_string() } else { format!("nxt-vault-{stem}-auto-") }
}
/// This vault's automatic backups in `dir`, oldest first.
fn auto_backups(dir: &Path, prefix: &str) -> std::io::Result<Vec<(std::time::SystemTime, PathBuf)>> {
    let mut files: Vec<(std::time::SystemTime, PathBuf)> = fs::read_dir(dir)?
        .filter_map(|e| e.ok()).map(|e| e.path())
        .filter(|p| p.file_name().and_then(|n| n.to_str()).map(|n| n.starts_with(prefix) && n.ends_with(".nxtvault")).unwrap_or(false))
        .filter_map(|p| fs::metadata(&p).and_then(|m| m.modified()).ok().map(|t| (t, p))).collect();
    files.sort();
    Ok(files)
}
/// Time of this vault's newest automatic backup in `dir` (None if there is none or the folder is unreachable).
pub fn newest_auto_backup(dir: &Path, vault: &Path) -> Option<std::time::SystemTime> {
    auto_backups(dir, &backup_prefix(vault)).ok()?.last().map(|(t, _)| *t)
}

pub fn open_folder(path: &Path) {
    let dir = if path.is_dir() { path } else { path.parent().unwrap_or(path) };
    #[cfg(windows)]
    { let _ = std::process::Command::new("explorer").arg(dir).spawn(); }
    #[cfg(not(windows))]
    { let _ = std::process::Command::new("xdg-open").arg(dir).spawn(); }
}
