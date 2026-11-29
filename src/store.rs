//! Where things live on disk.
//! - The vault: one encrypted file, by default `Documents\NXT Vault\vault.nxtvault`.
//!   It can live anywhere, including a shared folder on another PC.
//! - This PC's settings and PIN: `%APPDATA%\NXT Vault\`. The PIN never travels with the vault.

use crate::core::{Blob, PinWrap};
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

#[derive(Serialize, Deserialize, Default, Clone)]
pub struct Config {
    #[serde(default)]
    pub vault_path: Option<PathBuf>,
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

pub fn open_folder(path: &Path) {
    let dir = path.parent().unwrap_or(path);
    #[cfg(windows)]
    { let _ = std::process::Command::new("explorer").arg(dir).spawn(); }
    #[cfg(not(windows))]
    { let _ = std::process::Command::new("xdg-open").arg(dir).spawn(); }
}
