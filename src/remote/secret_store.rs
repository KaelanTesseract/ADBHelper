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
    /// `Ok(None)` only when nothing is saved; a read failure is an error.
    fn load(&self, target: &str) -> Result<Option<Credential>, String>;
}

/// The Windows Credential Manager through `crate::credentials`.
struct SystemStore;

impl Store for SystemStore {
    fn save(&self, target: &str, credential: &Credential) -> Result<(), String> {
        crate::credentials::save(target, credential)
    }

    fn load(&self, target: &str) -> Result<Option<Credential>, String> {
        crate::credentials::load_checked(target)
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

/// The saved secret, or a new one when none is saved yet (`true` when it
/// was created). A read failure is returned as an error and never replaces
/// the saved secret, which would unpair every phone.
pub fn load_or_create() -> Result<(Secret, bool), String> {
    load_or_create_in(&SystemStore)
}

/// The saved secret; an entry that is not ours or not a valid key counts as
/// missing (it cannot pair any phone).
fn read(store: &dyn Store) -> Result<Option<Secret>, String> {
    Ok(store
        .load(TARGET)?
        .filter(|credential| credential.user == USER)
        .and_then(|credential| Secret::from_b64(&credential.secret)))
}

pub fn load_from(store: &dyn Store) -> Option<Secret> {
    read(store).ok().flatten()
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

pub fn load_or_create_in(store: &dyn Store) -> Result<(Secret, bool), String> {
    match read(store)? {
        Some(secret) => Ok((secret, false)),
        None => Ok((create_in(store)?, true)),
    }
}

/// A store in memory, for tests; never touches the Credential Manager.
#[cfg(test)]
#[derive(Default)]
pub struct MemoryStore {
    saved: std::cell::RefCell<std::collections::HashMap<String, Credential>>,
    /// Every read fails, like a Credential Manager that is not ready yet.
    pub fail_reads: std::cell::Cell<bool>,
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

    fn load(&self, target: &str) -> Result<Option<Credential>, String> {
        if self.fail_reads.get() {
            return Err("read failed".into());
        }
        Ok(self.saved.borrow().get(target).cloned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secret_is_saved_under_the_remote_target() {
        let store = MemoryStore::default();
        let secret = create_in(&store).unwrap();
        let saved = store.load(TARGET).unwrap().unwrap();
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
        let (created, new) = load_or_create_in(&store).unwrap();
        assert!(new);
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

    #[test]
    fn a_missing_entry_creates_a_secret() {
        let store = MemoryStore::default();
        let (created, new) = load_or_create_in(&store).unwrap();
        assert!(new, "first start creates the code");
        assert_eq!(load_from(&store).unwrap().to_b64(), created.to_b64());
        let (again, new) = load_or_create_in(&store).unwrap();
        assert!(!new, "a saved code is kept");
        assert_eq!(again.to_b64(), created.to_b64());
    }

    #[test]
    fn a_read_error_never_replaces_the_secret() {
        let store = MemoryStore::default();
        let saved = create_in(&store).unwrap();
        store.fail_reads.set(true);
        let error = load_or_create_in(&store).err();
        assert_eq!(error.as_deref(), Some("read failed"));
        store.fail_reads.set(false);
        assert_eq!(
            load_from(&store).unwrap().to_b64(),
            saved.to_b64(),
            "no new secret was written"
        );
        let empty = MemoryStore::default();
        empty.fail_reads.set(true);
        assert!(load_or_create_in(&empty).is_err());
        empty.fail_reads.set(false);
        assert!(load_from(&empty).is_none(), "nothing was created");
    }
}
