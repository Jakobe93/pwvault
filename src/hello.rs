//! Windows Hello unlock.
//! A TPM-held key (KeyCredentialManager) signs a fixed random challenge; the signature
//! (RSA PKCS#1 v1.5, so the same every time) is hashed into the key that wraps the vault key.
//! Without the PC's TPM and your face, fingerprint or Windows PIN, the wrapped key can't be opened.

pub const NAME: &str = "NXT Vault";

#[cfg(windows)]
mod imp {
    use windows::core::{Array, HSTRING};
    use windows::Security::Credentials::{KeyCredentialCreationOption, KeyCredentialManager, KeyCredentialStatus};
    use windows::Security::Cryptography::CryptographicBuffer;
    use windows::Win32::System::WinRT::{RoInitialize, RO_INIT_MULTITHREADED};

    fn init() { unsafe { let _ = RoInitialize(RO_INIT_MULTITHREADED); } }
    fn status_text(s: KeyCredentialStatus) -> String {
        match s {
            KeyCredentialStatus::UserCanceled => "WINDOWS HELLO WAS CANCELLED".into(),
            KeyCredentialStatus::NotFound => "WINDOWS HELLO KEY NOT FOUND · TURN IT ON AGAIN IN SETTINGS".into(),
            KeyCredentialStatus::UserPrefersPassword => "WINDOWS HELLO WAS SKIPPED".into(),
            KeyCredentialStatus::SecurityDeviceLocked => "THE SECURITY CHIP IS LOCKED · TRY AGAIN LATER".into(),
            _ => "WINDOWS HELLO DIDN'T WORK".into(),
        }
    }
    pub fn supported() -> bool {
        init();
        KeyCredentialManager::IsSupportedAsync().and_then(|op| op.join()).unwrap_or(false)
    }
    fn sign_with(cred: &windows::Security::Credentials::KeyCredential, challenge: &[u8]) -> Result<Vec<u8>, String> {
        let buf = CryptographicBuffer::CreateFromByteArray(challenge).map_err(|e| e.message().to_string())?;
        let r = cred.RequestSignAsync(&buf).and_then(|op| op.join()).map_err(|e| e.message().to_string())?;
        let st = r.Status().map_err(|e| e.message().to_string())?;
        if st != KeyCredentialStatus::Success { return Err(status_text(st)); }
        let sig = r.Result().map_err(|e| e.message().to_string())?;
        let mut out = Array::<u8>::new();
        CryptographicBuffer::CopyToByteArray(&sig, &mut out).map_err(|e| e.message().to_string())?;
        Ok(out.to_vec())
    }
    /// Creates (or replaces) the Hello key and signs `challenge` with it.
    pub fn create_and_sign(challenge: &[u8]) -> Result<Vec<u8>, String> {
        init();
        if !supported() { return Err("WINDOWS HELLO ISN'T SET UP ON THIS PC".into()); }
        let r = KeyCredentialManager::RequestCreateAsync(&HSTRING::from(super::NAME), KeyCredentialCreationOption::ReplaceExisting)
            .and_then(|op| op.join()).map_err(|e| e.message().to_string())?;
        let st = r.Status().map_err(|e| e.message().to_string())?;
        if st != KeyCredentialStatus::Success { return Err(status_text(st)); }
        sign_with(&r.Credential().map_err(|e| e.message().to_string())?, challenge)
    }
    /// Opens the existing Hello key and signs `challenge` (this is what shows the Hello prompt).
    pub fn sign(challenge: &[u8]) -> Result<Vec<u8>, String> {
        init();
        let r = KeyCredentialManager::OpenAsync(&HSTRING::from(super::NAME)).and_then(|op| op.join()).map_err(|e| e.message().to_string())?;
        let st = r.Status().map_err(|e| e.message().to_string())?;
        if st != KeyCredentialStatus::Success { return Err(status_text(st)); }
        sign_with(&r.Credential().map_err(|e| e.message().to_string())?, challenge)
    }
    pub fn delete() { init(); let _ = KeyCredentialManager::DeleteAsync(&HSTRING::from(super::NAME)).and_then(|op| op.join()); }
}

#[cfg(not(windows))]
mod imp {
    pub fn supported() -> bool { false }
    pub fn create_and_sign(_: &[u8]) -> Result<Vec<u8>, String> { Err("WINDOWS HELLO NEEDS WINDOWS".into()) }
    pub fn sign(_: &[u8]) -> Result<Vec<u8>, String> { Err("WINDOWS HELLO NEEDS WINDOWS".into()) }
    pub fn delete() {}
}

pub use imp::*;
