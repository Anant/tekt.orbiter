//! OS secret storage for the user's own API keys (#224, #340).
//!
//! Linux uses the Secret Service (gnome-keyring, KWallet), which keeps keys across a reboot.
//! The kernel keyring does not, so it is not used. When no Secret Service daemon is running
//! the call fails and names that; the key is not written to a file, the environment, or
//! the kernel keyring.

/// Service name shared with every platform keychain entry.
pub const SERVICE: &str = "orbiter.model-key";

/// What the UI and commands see when Linux has no Secret Service daemon (headless CI, a
/// session without gnome-keyring or KWallet). Named so a missing daemon is not mistaken
/// for a missing key.
#[cfg_attr(not(any(test, target_os = "linux")), allow(dead_code))]
pub const SECRET_SERVICE_UNAVAILABLE: &str = "Linux Secret Service is not available. Start gnome-keyring, KWallet, or another Secret Service daemon. Keys are not stored anywhere else.";

/// The daemon is running, but there is no default collection to put a new key in.
#[cfg_attr(not(any(test, target_os = "linux")), allow(dead_code))]
pub const SECRET_SERVICE_NO_DEFAULT: &str = "Linux Secret Service has no default keyring collection. Unlock or create the login keyring, then save the key again. Keys are not stored anywhere else.";

pub fn set(account: &str, secret: &str) -> Result<(), String> {
    entry(account)?.set_password(secret).map_err(describe_error)
}

pub fn get(account: &str) -> Result<Option<String>, String> {
    match entry(account)?.get_password() {
        Ok(k) => Ok(Some(k)),
        Err(keyring::Error::NoEntry) => Ok(None),
        Err(e) => Err(describe_error(e)),
    }
}

pub fn delete(account: &str) -> Result<(), String> {
    match entry(account)?.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(e) => Err(describe_error(e)),
    }
}

fn entry(account: &str) -> Result<keyring::Entry, String> {
    keyring::Entry::new(SERVICE, account).map_err(describe_error)
}

pub fn describe_error(err: keyring::Error) -> String {
    describe_error_text(&err.to_string())
}

pub fn describe_error_text(raw: &str) -> String {
    let raw = raw.replace("\r\n", "\n");
    #[cfg(target_os = "linux")]
    {
        if secret_service_missing_default(&raw) {
            return format!("{SECRET_SERVICE_NO_DEFAULT} ({raw})");
        }
        if secret_service_unavailable(&raw) {
            return format!("{SECRET_SERVICE_UNAVAILABLE} ({raw})");
        }
    }
    raw
}

#[cfg(target_os = "linux")]
fn secret_service_missing_default(raw: &str) -> bool {
    let lower = raw.to_ascii_lowercase();
    lower.contains("collection/login")
        || lower.contains("default collection")
        || lower.contains("no default collection")
}

#[cfg(target_os = "linux")]
fn secret_service_unavailable(raw: &str) -> bool {
    let lower = raw.to_ascii_lowercase();
    lower.contains("secret service")
        || lower.contains("org.freedesktop.secrets")
        || lower.contains("dbus")
        || lower.contains("d-bus")
        || lower.contains("no such interface")
        || lower.contains("connection refused")
        || lower.contains("could not connect")
        || lower.contains("no session bus")
        || lower.contains("failed to connect")
        || lower.contains("object does not exist")
        || lower.contains("platform secure storage")
}

/// In-memory stand-in used by tests. `Persistent` keeps values after the writer is dropped,
/// which is what Secret Service does across a reboot. `Session` forgets them, which is what
/// the kernel keyring does.
#[cfg(test)]
pub struct MemoryStore {
    inner: std::sync::Arc<std::sync::Mutex<std::collections::HashMap<String, String>>>,
    unavailable: bool,
}

#[cfg(test)]
impl MemoryStore {
    pub fn persistent() -> Self {
        Self {
            inner: std::sync::Arc::new(std::sync::Mutex::new(std::collections::HashMap::new())),
            unavailable: false,
        }
    }

    pub fn session() -> Self {
        Self::persistent()
    }

    pub fn unavailable() -> Self {
        Self {
            inner: std::sync::Arc::new(std::sync::Mutex::new(std::collections::HashMap::new())),
            unavailable: true,
        }
    }

    pub fn share(&self) -> Self {
        Self {
            inner: self.inner.clone(),
            unavailable: self.unavailable,
        }
    }

    /// Drop every value, as a reboot does to the kernel keyring.
    pub fn reboot_session(&self) {
        self.inner.lock().unwrap().clear();
    }

    fn missing() -> String {
        SECRET_SERVICE_UNAVAILABLE.to_string()
    }

    pub fn set(&self, account: &str, secret: &str) -> Result<(), String> {
        if self.unavailable {
            return Err(Self::missing());
        }
        self.inner
            .lock()
            .unwrap()
            .insert(account.to_string(), secret.to_string());
        Ok(())
    }

    pub fn get(&self, account: &str) -> Result<Option<String>, String> {
        if self.unavailable {
            return Err(Self::missing());
        }
        Ok(self.inner.lock().unwrap().get(account).cloned())
    }

    pub fn delete(&self, account: &str) -> Result<(), String> {
        if self.unavailable {
            return Err(Self::missing());
        }
        self.inner.lock().unwrap().remove(account);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_read_write_delete() {
        let store = MemoryStore::persistent();
        store.set("openai", "sk-test-round-trip").unwrap();
        assert_eq!(
            store.get("openai").unwrap().as_deref(),
            Some("sk-test-round-trip")
        );
        store.delete("openai").unwrap();
        assert_eq!(store.get("openai").unwrap(), None);
        store.delete("openai").unwrap();
    }

    #[test]
    fn persistent_store_keeps_keys_after_the_writer_is_gone() {
        let vault = MemoryStore::persistent();
        vault.set("anthropic", "sk-persist").unwrap();
        let restarted = vault.share();
        drop(vault);
        assert_eq!(
            restarted.get("anthropic").unwrap().as_deref(),
            Some("sk-persist")
        );
        restarted.delete("anthropic").unwrap();
        assert_eq!(restarted.get("anthropic").unwrap(), None);
    }

    #[test]
    fn session_store_forgets_keys_on_reboot() {
        let kernel = MemoryStore::session();
        kernel.set("openai", "sk-session").unwrap();
        kernel.reboot_session();
        assert_eq!(kernel.get("openai").unwrap(), None);
    }

    #[test]
    fn missing_daemon_fails_loudly_and_stores_nothing() {
        let store = MemoryStore::unavailable();
        let set = store.set("openai", "sk-nope").unwrap_err();
        let get = store.get("openai").unwrap_err();
        let delete = store.delete("openai").unwrap_err();
        for err in [&set, &get, &delete] {
            let text = err.replace("\r\n", "\n");
            assert!(
                text.contains("Linux Secret Service is not available"),
                "{text}"
            );
            assert!(text.contains("not stored anywhere else"), "{text}");
        }
        let recovered = MemoryStore::persistent();
        assert_eq!(recovered.get("openai").unwrap(), None);
    }

    #[test]
    fn linux_errors_that_mean_no_daemon_are_named() {
        for raw in [
            "Platform secure storage failure: DBus error: org.freedesktop.secrets was not provided by any .service files",
            "Couldn't access platform storage: connection refused",
            "No session bus\r\n",
            "failed to connect to Secret Service",
        ] {
            let text = describe_error_text(raw).replace("\r\n", "\n");
            #[cfg(target_os = "linux")]
            {
                assert!(
                    text.contains("Linux Secret Service is not available"),
                    "{raw} -> {text}"
                );
            }
            #[cfg(not(target_os = "linux"))]
            {
                assert_eq!(text, raw.replace("\r\n", "\n"));
            }
        }
    }

    #[test]
    fn missing_default_collection_is_named() {
        let raw = "Platform secure storage failure: DBus error: Object does not exist at path “/org/freedesktop/secrets/collection/login”";
        let text = describe_error_text(raw).replace("\r\n", "\n");
        #[cfg(target_os = "linux")]
        {
            assert!(text.contains("no default keyring collection"), "{text}");
            assert!(text.contains("not stored anywhere else"), "{text}");
        }
        #[cfg(not(target_os = "linux"))]
        {
            assert_eq!(text, raw.replace("\r\n", "\n"));
        }
    }

    #[test]
    fn cargo_toml_selects_secret_service_on_linux() {
        let toml = include_str!("../Cargo.toml").replace("\r\n", "\n");
        assert!(
            toml.contains("sync-secret-service"),
            "Linux keys must use Secret Service so they survive a reboot"
        );
        assert!(
            !toml.contains("\"linux-native\""),
            "the kernel keyutils store does not survive a reboot"
        );
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn live_secret_service_round_trip_or_reports_missing_daemon() {
        let account = format!("n21-test-{}", std::process::id());
        match set(&account, "sk-live-round-trip") {
            Ok(()) => {
                assert_eq!(
                    get(&account).unwrap().as_deref(),
                    Some("sk-live-round-trip")
                );
                // A second reader is a new process-side handle on the same Secret Service item.
                assert_eq!(
                    get(&account).unwrap().as_deref(),
                    Some("sk-live-round-trip")
                );
                delete(&account).unwrap();
                assert_eq!(get(&account).unwrap(), None);
            }
            Err(e) => {
                let text = e.replace("\r\n", "\n");
                assert!(
                    text.contains("Linux Secret Service is not available")
                        || text.contains("no default keyring collection"),
                    "missing daemon or default collection must be named, got: {text}"
                );
                let get_err = get(&account).unwrap_err().replace("\r\n", "\n");
                assert!(
                    get_err.contains("Linux Secret Service is not available")
                        || get_err.contains("no default keyring collection"),
                    "{get_err}"
                );
            }
        }
    }
}
