//! The remote-control secret in the Windows Credential Manager (spec §8.2):
//! never in `settings.json`, never in the log.

use super::crypto::Secret;
use crate::credentials::Credential;

/// Credential Manager target of the secret.
pub const TARGET: &str = "ADBHelper Remote Control";
/// `user` field of the credential; the secret itself is the blob.
const USER: &str = "remote";

/// Where the secret is kept; the system store, or memory in tests.
pub trait Store {
    fn save(&self, target: &str, credential: &Credential) -> Result<(), String>;
    fn load(&self, target: &str) -> Option<Credential>;
}

/// The Windows Credential Manager through `crate::credentials`.
struct SystemStore;

impl Store for SystemStore {
    fn save(&self, target: &str, credential: &Credential) -> Result<(), String> {
        crate::credentials::save(target, credential)
    }

    fn load(&self, target: &str) -> Option<Credential> {
        crate::credentials::load(target)
    }
}

/// The saved secret, if there is a valid one.
#[allow(dead_code)] // the app goes through `load_or_create`
pub fn load() -> Option<Secret> {
    load_from(&SystemStore)
}

/// A new secret, saved over the old one: every paired phone is locked out.
pub fn create() -> Result<Secret, String> {
    create_in(&SystemStore)
}

/// The saved secret, or a new one when there is none yet.
pub fn load_or_create() -> Result<Secret, String> {
    load_or_create_in(&SystemStore)
}

pub fn load_from(store: &dyn Store) -> Option<Secret> {
    store
        .load(TARGET)
        .filter(|credential| credential.user == USER)
        .and_then(|credential| Secret::from_b64(&credential.secret))
}

pub fn create_in(store: &dyn Store) -> Result<Secret, String> {
    let secret = Secret::generate();
    store.save(
        TARGET,
        &Credential {
            user: USER.into(),
            secret: secret.to_b64(),
        },
    )?;
    Ok(secret)
}

pub fn load_or_create_in(store: &dyn Store) -> Result<Secret, String> {
    match load_from(store) {
        Some(secret) => Ok(secret),
        None => create_in(store),
    }
}

/// A store in memory, for tests; never touches the Credential Manager.
#[cfg(test)]
#[derive(Default)]
pub struct MemoryStore {
    saved: std::cell::RefCell<std::collections::HashMap<String, Credential>>,
}

#[cfg(test)]
impl MemoryStore {
    pub fn put(&self, target: &str, credential: Credential) {
        self.saved.borrow_mut().insert(target.into(), credential);
    }
}

#[cfg(test)]
impl Store for MemoryStore {
    fn save(&self, target: &str, credential: &Credential) -> Result<(), String> {
        self.put(target, credential.clone());
        Ok(())
    }

    fn load(&self, target: &str) -> Option<Credential> {
        self.saved.borrow().get(target).cloned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secret_is_saved_under_the_remote_target() {
        let store = MemoryStore::default();
        let secret = create_in(&store).unwrap();
        let saved = store.load(TARGET).unwrap();
        assert_eq!(TARGET, "ADBHelper Remote Control");
        assert_eq!(saved.user, "remote");
        assert_eq!(saved.secret, secret.to_b64());
    }

    #[test]
    fn a_broken_or_foreign_entry_is_replaced() {
        let store = MemoryStore::default();
        store.put(
            TARGET,
            Credential {
                user: USER.into(),
                secret: "not base64!".into(),
            },
        );
        assert!(load_from(&store).is_none());
        let created = load_or_create_in(&store).unwrap();
        assert_eq!(load_from(&store).unwrap().to_b64(), created.to_b64());
        store.put(
            TARGET,
            Credential {
                user: "someone else".into(),
                secret: created.to_b64(),
            },
        );
        assert!(load_from(&store).is_none());
    }
}
