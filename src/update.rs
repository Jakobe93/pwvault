//! Updates from this app's GitHub releases (github.com/Jakobe93/pwvault).
//!
//! Check: ask GitHub for the latest release and compare its tag with this build's version.
//! Install: download the release zip, refuse it unless its SHA-256 matches the checksum the
//! release build published, take `NXT Vault.exe` out of it, and swap it in next to this exe.
//! The running exe can't be overwritten on Windows but it can be renamed, so it becomes
//! `NXT Vault.exe.old`; the new copy deletes that on its next start.
//! Nothing about the vault is sent: these are plain downloads from GitHub.

use sha2::{Digest, Sha256};
use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};
use std::time::Duration;

const REPO: &str = "Jakobe93/pwvault";
const ASSET: &str = "NXT-Vault-windows.zip";
const EXE: &str = "NXT Vault.exe";

#[derive(Clone, Debug)]
pub struct Release {
    pub version: String,
    /// The release's page on GitHub, for "What's new".
    pub page: String,
    zip_url: String,
    /// SHA-256 from GitHub's own asset digest, if it reports one.
    digest: Option<String>,
    /// The `.sha256` file the release build uploads next to the zip.
    sha_url: Option<String>,
}

pub fn current() -> &'static str { env!("CARGO_PKG_VERSION") }

/// Installing replaces a Windows exe, so it only runs on Windows (or in tests).
pub fn can_install() -> bool { cfg!(windows) || std::env::var("NXT_UPDATE_TEST").is_ok() }

fn api() -> String { std::env::var("NXT_UPDATE_URL").unwrap_or_else(|_| format!("https://api.github.com/repos/{REPO}")) }
fn agent(secs: u64) -> ureq::Agent { ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(secs))).build().into() }

fn parts(v: &str) -> Vec<u64> { v.trim().trim_start_matches(['v', 'V']).split('.').map(|p| p.parse().unwrap_or(0)).collect() }
/// True when version `a` is newer than `b` ("0.4.0" > "0.3.10").
pub fn newer(a: &str, b: &str) -> bool { parts(a) > parts(b) }

/// The latest release, when it is newer than this build.
pub fn check() -> Result<Option<Release>, String> {
    let net = |_| "COULDN'T REACH GITHUB · CHECK YOUR INTERNET".to_string();
    let body = agent(20).get(&format!("{}/releases/latest", api()))
        .header("User-Agent", "NXT-Vault").header("Accept", "application/vnd.github+json")
        .call().map_err(net)?.body_mut().read_to_string().map_err(net)?;
    let j: serde_json::Value = serde_json::from_str(&body).map_err(|_| "GITHUB GAVE A BAD ANSWER".to_string())?;
    let tag = j["tag_name"].as_str().unwrap_or_default();
    if tag.is_empty() || !newer(tag, current()) { return Ok(None); }
    let assets = j["assets"].as_array().cloned().unwrap_or_default();
    let find = |name: &str| assets.iter().find(|a| a["name"].as_str() == Some(name)).cloned();
    let zip = find(ASSET).ok_or("THE NEW VERSION HAS NO WINDOWS DOWNLOAD YET · TRY AGAIN IN A FEW MINUTES")?;
    Ok(Some(Release {
        version: tag.trim_start_matches(['v', 'V']).to_string(),
        page: j["html_url"].as_str().unwrap_or_default().to_string(),
        zip_url: zip["browser_download_url"].as_str().unwrap_or_default().to_string(),
        digest: zip["digest"].as_str().and_then(|d| d.strip_prefix("sha256:")).map(|d| d.to_lowercase()),
        sha_url: find(&format!("{ASSET}.sha256")).and_then(|a| a["browser_download_url"].as_str().map(String::from)),
    }))
}

fn get_bytes(url: &str, limit: u64) -> Result<Vec<u8>, String> {
    let net = |_| "DOWNLOAD FAILED · CHECK YOUR INTERNET · NOTHING CHANGED".to_string();
    agent(300).get(url).header("User-Agent", "NXT-Vault").call().map_err(net)?
        .body_mut().with_config().limit(limit).read_to_vec().map_err(net)
}

/// Downloads, verifies and swaps in the new version. Returns the exe to start.
pub fn install(r: &Release) -> Result<PathBuf, String> {
    let zip = get_bytes(&r.zip_url, 64 << 20)?;
    let want = match (&r.digest, &r.sha_url) {
        (Some(d), _) => d.clone(),
        (None, Some(u)) => String::from_utf8_lossy(&get_bytes(u, 4096)?).split_whitespace().next().unwrap_or_default().to_lowercase(),
        (None, None) => return Err("THE DOWNLOAD HAS NO CHECKSUM TO VERIFY · NOTHING CHANGED".into()),
    };
    let got: String = Sha256::digest(&zip).iter().map(|b| format!("{b:02x}")).collect();
    if want.len() != 64 || got != want { return Err("THE DOWNLOAD DIDN'T MATCH ITS CHECKSUM · NOTHING CHANGED".into()); }
    let exe = exe_from_zip(&zip)?;
    swap_in(&std::env::current_exe().map_err(|e| e.to_string())?, &exe)
}

fn exe_from_zip(zip: &[u8]) -> Result<Vec<u8>, String> {
    fn bad<E>(_: E) -> String { "THE DOWNLOAD IS DAMAGED · NOTHING CHANGED".to_string() }
    let mut a = zip::ZipArchive::new(Cursor::new(zip)).map_err(bad)?;
    for i in 0..a.len() {
        let mut f = a.by_index(i).map_err(bad)?;
        let name = f.name().map_err(bad)?.replace('\\', "/");
        if name.rsplit('/').next() == Some(EXE) {
            let mut out = Vec::with_capacity(f.size() as usize);
            f.read_to_end(&mut out).map_err(bad)?;
            if out.len() < 100_000 || (cfg!(windows) && !out.starts_with(b"MZ")) { return Err("THE DOWNLOAD IS DAMAGED · NOTHING CHANGED".into()); }
            return Ok(out);
        }
    }
    Err("THE DOWNLOAD HAS NO NXT VAULT.EXE · NOTHING CHANGED".into())
}

fn old_of(exe: &Path) -> PathBuf { let mut s = exe.as_os_str().to_owned(); s.push(".old"); PathBuf::from(s) }

/// Puts `new` in place of `exe`; the old one is kept as `.old` until the next start.
fn swap_in(exe: &Path, new: &[u8]) -> Result<PathBuf, String> {
    let cant = "CAN'T WRITE NEXT TO NXT VAULT.EXE · MOVE THE APP TO A FOLDER YOU OWN, E.G. DOCUMENTS";
    let tmp = { let mut s = exe.as_os_str().to_owned(); s.push(".new"); PathBuf::from(s) };
    std::fs::write(&tmp, new).map_err(|_| cant.to_string())?;
    #[cfg(unix)]
    { use std::os::unix::fs::PermissionsExt; let _ = std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o755)); }
    let old = old_of(exe);
    let _ = std::fs::remove_file(&old);
    if std::fs::rename(exe, &old).is_err() { let _ = std::fs::remove_file(&tmp); return Err(cant.into()); }
    if std::fs::rename(&tmp, exe).is_err() {
        let _ = std::fs::rename(&old, exe); // put the running version back
        let _ = std::fs::remove_file(&tmp);
        return Err(cant.into());
    }
    Ok(exe.to_path_buf())
}

/// Removes the previous version left behind by an update (it may still be closing).
pub fn cleanup() {
    let Ok(exe) = std::env::current_exe() else { return };
    let old = old_of(&exe);
    if !old.exists() { return; }
    std::thread::spawn(move || for _ in 0..20 { if std::fs::remove_file(&old).is_ok() || !old.exists() { break; } std::thread::sleep(Duration::from_millis(500)); });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn versions() {
        assert!(newer("v0.4.0", "0.3.3"));
        assert!(newer("0.3.10", "0.3.9"));
        assert!(newer("1.0", "0.9.9"));
        assert!(!newer("0.3.3", "0.3.3"));
        assert!(!newer("v0.3.2", "0.3.3"));
    }
    #[test]
    fn swap_keeps_old_and_writes_new() {
        let d = std::env::temp_dir().join(format!("nxt-upd-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let exe = d.join(EXE);
        std::fs::write(&exe, b"old").unwrap();
        swap_in(&exe, b"new").unwrap();
        assert_eq!(std::fs::read(&exe).unwrap(), b"new");
        assert_eq!(std::fs::read(old_of(&exe)).unwrap(), b"old");
        let _ = std::fs::remove_dir_all(&d);
    }
}
