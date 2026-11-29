//! Secret storage for SMTP passwords.
//!
//! Desktop: the OS credential store via `keyring` (Secret Service / GNOME Keyring
//! on Linux, Keychain on macOS, Credential Manager on Windows). Secrets never
//! touch the SQLite file.
//!
//! Android: there is no `keyring` backend, so secrets go to a file inside the
//! app's private data directory, which other apps cannot read.

use crate::error::{AppError, Result};

pub fn smtp_password_key(user_id: &str) -> String {
    format!("smtp-password:{user_id}")
}

#[cfg(not(target_os = "android"))]
mod imp {
    use super::*;

    const SERVICE: &str = "com.reminder.app";

    fn entry(key: &str) -> Result<keyring::Entry> {
        keyring::Entry::new(SERVICE, key).map_err(|e| AppError::Secret(e.to_string()))
    }

    pub fn set(key: &str, value: &str) -> Result<()> {
        entry(key)?.set_password(value).map_err(|e| AppError::Secret(e.to_string()))
    }

    pub fn get(key: &str) -> Result<Option<String>> {
        match entry(key)?.get_password() {
            Ok(v) => Ok(Some(v)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(AppError::Secret(e.to_string())),
        }
    }

    pub fn delete(key: &str) -> Result<()> {
        match entry(key)?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(AppError::Secret(e.to_string())),
        }
    }
}

#[cfg(target_os = "android")]
mod imp {
    use super::*;
    use std::collections::HashMap;
    use std::path::PathBuf;
    use std::sync::{Mutex, OnceLock};

    static PATH: OnceLock<PathBuf> = OnceLock::new();
    static LOCK: Mutex<()> = Mutex::new(());

    pub fn init(dir: PathBuf) {
        let _ = PATH.set(dir.join("secrets.json"));
    }

    fn load() -> Result<HashMap<String, String>> {
        let path = PATH.get().ok_or_else(|| AppError::Secret("secret store not initialised".into()))?;
        match std::fs::read_to_string(path) {
            Ok(s) => serde_json::from_str(&s).map_err(|e| AppError::Secret(e.to_string())),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(HashMap::new()),
            Err(e) => Err(e.into()),
        }
    }

    fn save(map: &HashMap<String, String>) -> Result<()> {
        let path = PATH.get().ok_or_else(|| AppError::Secret("secret store not initialised".into()))?;
        let json = serde_json::to_string(map).map_err(|e| AppError::Secret(e.to_string()))?;
        std::fs::write(path, json)?;
        Ok(())
    }

    pub fn set(key: &str, value: &str) -> Result<()> {
        let _g = LOCK.lock().unwrap();
        let mut map = load()?;
        map.insert(key.to_owned(), value.to_owned());
        save(&map)
    }

    pub fn get(key: &str) -> Result<Option<String>> {
        let _g = LOCK.lock().unwrap();
        Ok(load()?.remove(key))
    }

    pub fn delete(key: &str) -> Result<()> {
        let _g = LOCK.lock().unwrap();
        let mut map = load()?;
        if map.remove(key).is_some() {
            save(&map)?;
        }
        Ok(())
    }
}

pub use imp::*;

#[cfg(test)]
mod tests {
    /// Touches the real OS keychain, so it is opt-in: `cargo test -- --ignored`.
    #[test]
    #[ignore]
    fn keychain_roundtrip() {
        let key = "test-roundtrip";
        super::set(key, "s3cret").unwrap();
        assert_eq!(super::get(key).unwrap().as_deref(), Some("s3cret"));
        super::delete(key).unwrap();
        assert_eq!(super::get(key).unwrap(), None);
    }
}
