//! An in-memory OS credential store installed as keyring's default builder.
//!
//! The builder is process-wide, so every scenario profile uses its own
//! service name; entries and injected failures are keyed by service and user.

use std::any::Any;
use std::collections::{HashMap, HashSet};
use std::sync::{LazyLock, Mutex, Once};

use keyring::credential::{Credential, CredentialApi, CredentialBuilderApi};

type Key = (String, String);

static ENTRIES: LazyLock<Mutex<HashMap<Key, Vec<u8>>>> = LazyLock::new(Default::default);
static LOCKED: LazyLock<Mutex<HashSet<Key>>> = LazyLock::new(Default::default);
static ATTEMPTS: LazyLock<Mutex<HashMap<Key, usize>>> = LazyLock::new(Default::default);
static INSTALL: Once = Once::new();

pub fn install() {
    INSTALL.call_once(|| keyring::set_default_credential_builder(Box::new(MemoryVault)));
}

pub fn set(service: &str, user: &str, value: &str) {
    ENTRIES
        .lock()
        .unwrap()
        .insert(key(service, user), value.as_bytes().to_vec());
}

pub fn get(service: &str, user: &str) -> Option<String> {
    ENTRIES
        .lock()
        .unwrap()
        .get(&key(service, user))
        .map(|value| String::from_utf8(value.clone()).unwrap())
}

/// Make every operation on one credential fail, as a locked keychain does.
pub fn lock(service: &str, user: &str) {
    LOCKED.lock().unwrap().insert(key(service, user));
}

pub fn unlock(service: &str, user: &str) {
    LOCKED.lock().unwrap().remove(&key(service, user));
}

/// How many operations the application attempted on one credential.
pub fn attempts(service: &str, user: &str) -> usize {
    ATTEMPTS
        .lock()
        .unwrap()
        .get(&key(service, user))
        .copied()
        .unwrap_or(0)
}

fn key(service: &str, user: &str) -> Key {
    (service.to_owned(), user.to_owned())
}

struct MemoryVault;

impl CredentialBuilderApi for MemoryVault {
    fn build(
        &self,
        _: Option<&str>,
        service: &str,
        user: &str,
    ) -> keyring::Result<Box<Credential>> {
        Ok(Box::new(MemoryEntry(key(service, user))))
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

#[derive(Debug)]
struct MemoryEntry(Key);

impl MemoryEntry {
    fn access(&self) -> keyring::Result<()> {
        *ATTEMPTS.lock().unwrap().entry(self.0.clone()).or_default() += 1;
        if LOCKED.lock().unwrap().contains(&self.0) {
            return Err(keyring::Error::NoStorageAccess("locked".into()));
        }
        Ok(())
    }
}

impl CredentialApi for MemoryEntry {
    fn set_secret(&self, secret: &[u8]) -> keyring::Result<()> {
        self.access()?;
        ENTRIES
            .lock()
            .unwrap()
            .insert(self.0.clone(), secret.to_vec());
        Ok(())
    }

    fn get_secret(&self) -> keyring::Result<Vec<u8>> {
        self.access()?;
        ENTRIES
            .lock()
            .unwrap()
            .get(&self.0)
            .cloned()
            .ok_or(keyring::Error::NoEntry)
    }

    fn delete_credential(&self) -> keyring::Result<()> {
        self.access()?;
        ENTRIES
            .lock()
            .unwrap()
            .remove(&self.0)
            .map(|_| ())
            .ok_or(keyring::Error::NoEntry)
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}
