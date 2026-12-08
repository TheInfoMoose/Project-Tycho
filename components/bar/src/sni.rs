use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};

use serde::{Deserialize, Serialize};
use zbus::blocking::fdo::DBusProxy as BlockingDBusProxy;
use zbus::fdo;
use zbus::message::Header;
use zbus::object_server::SignalEmitter;

use crate::BarError;

/// Default object path used when an SNI item registers by D-Bus service name.
const DEFAULT_SNI_OBJECT_PATH: &str = "/StatusNotifierItem";

/// Well-known D-Bus name owned by the StatusNotifierWatcher service.
const WATCHER_BUS_NAME: &str = "org.kde.StatusNotifierWatcher";

/// Well-known D-Bus object path for the StatusNotifierWatcher interface.
const WATCHER_OBJECT_PATH: &str = "/StatusNotifierWatcher";

/// Status reported by a `StatusNotifierItem` (SNI) tray entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SniStatus {
    Passive,
    #[default]
    Active,
    NeedsAttention,
}

/// Snapshot metadata for a single registered `StatusNotifierItem`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SniItemSummary {
    pub service: String,
    pub object_path: String,
    pub id: String,
    pub title: String,
    pub icon_name: String,
    pub status: SniStatus,
}

/// Pure-Rust registry for `org.kde.StatusNotifierWatcher` items and hosts.
#[derive(Debug, Default, Clone)]
pub struct SniState {
    items: BTreeMap<(String, String), SniItemSummary>,
    hosts: BTreeSet<String>,
}

fn validate_dbus_token(label: &str, value: &str) -> Result<(), BarError> {
    if value.is_empty()
        || value
            .chars()
            .any(|ch| ch.is_ascii_control() || ch.is_whitespace())
    {
        return Err(BarError::Validation(format!(
            "invalid SNI {label}: `{value}`"
        )));
    }
    Ok(())
}

impl SniState {
    /// Creates an empty SNI registry.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers a `StatusNotifierItem` using either bus-name or object-path convention.
    ///
    /// - Bus-name form (e.g. `"org.example.Tray"`): sets `object_path = "/StatusNotifierItem"`.
    /// - Object-path form (e.g. `"/StatusNotifierItem"` or `"/org/ayatana/NotificationItem/app"`):
    ///   uses `sender` as the owning D-Bus service name.
    pub fn register_item(
        &mut self,
        sender: &str,
        service_or_path: &str,
    ) -> Result<SniItemSummary, BarError> {
        validate_dbus_token("item identifier", service_or_path)?;

        let (service, object_path) = if service_or_path.starts_with('/') {
            if sender.is_empty() {
                return Err(BarError::Validation(
                    "missing D-Bus sender for object-path SNI registration".to_owned(),
                ));
            }
            validate_dbus_token("sender", sender)?;
            (sender.to_owned(), service_or_path.to_owned())
        } else {
            if !sender.is_empty() {
                validate_dbus_token("sender", sender)?;
            }
            (
                service_or_path.to_owned(),
                DEFAULT_SNI_OBJECT_PATH.to_owned(),
            )
        };

        let key = (service.clone(), object_path.clone());
        if let Some(existing) = self.items.get(&key) {
            return Ok(existing.clone());
        }

        let summary = SniItemSummary {
            service: service.clone(),
            object_path,
            id: service.clone(),
            title: service,
            icon_name: String::new(),
            status: SniStatus::Active,
        };
        self.items.insert(key, summary.clone());
        Ok(summary)
    }

    /// Unregisters an item by `"<service><object_path>"` key or bare service name.
    pub fn unregister_item(&mut self, key: &str) -> bool {
        if let Some(slash_idx) = key.find('/') {
            let service = &key[..slash_idx];
            let object_path = &key[slash_idx..];
            if self
                .items
                .remove(&(service.to_owned(), object_path.to_owned()))
                .is_some()
            {
                return true;
            }
        }
        self.items
            .remove(&(key.to_owned(), DEFAULT_SNI_OBJECT_PATH.to_owned()))
            .is_some()
    }

    /// Removes all items (and any host entry) owned by `bus_name`, returning the count of removed items.
    pub fn remove_by_owner(&mut self, bus_name: &str) -> usize {
        self.hosts.remove(bus_name);
        let before = self.items.len();
        self.items.retain(|(service, _), _| service != bus_name);
        before - self.items.len()
    }

    /// Registers a `StatusNotifierHost` D-Bus service name.
    pub fn register_host(&mut self, host_service: &str) -> Result<bool, BarError> {
        validate_dbus_token("host service", host_service)?;
        Ok(self.hosts.insert(host_service.to_owned()))
    }

    /// Returns `true` if at least one `StatusNotifierHost` is registered.
    #[must_use]
    pub fn is_host_registered(&self) -> bool {
        !self.hosts.is_empty()
    }

    /// Returns the SNI `ProtocolVersion` (`0` per KDE/Freedesktop SNI specification).
    #[must_use]
    pub fn protocol_version(&self) -> i32 {
        0
    }

    /// Returns registered item identifiers in sorted deterministic `"<service><object_path>"` form.
    #[must_use]
    pub fn registered_items(&self) -> Vec<String> {
        self.items
            .keys()
            .map(|(service, object_path)| format!("{service}{object_path}"))
            .collect()
    }

    /// Updates cached presentation metadata for an existing registered item.
    pub fn update_metadata(
        &mut self,
        service: &str,
        object_path: &str,
        id: String,
        title: String,
        icon_name: String,
        status: SniStatus,
    ) -> bool {
        let key = (service.to_owned(), object_path.to_owned());
        if let Some(entry) = self.items.get_mut(&key) {
            entry.id = id;
            entry.title = title;
            entry.icon_name = icon_name;
            entry.status = status;
            true
        } else {
            false
        }
    }

    /// Returns a deterministic snapshot of all registered SNI items.
    #[must_use]
    pub fn snapshot_items(&self) -> Vec<SniItemSummary> {
        self.items.values().cloned().collect()
    }
}

/// D-Bus `org.kde.StatusNotifierWatcher` interface backed by shared [`SniState`].
pub struct StatusNotifierWatcherDbus {
    state: Arc<Mutex<SniState>>,
}

impl StatusNotifierWatcherDbus {
    /// Creates a new D-Bus watcher interface wrapping `state`.
    #[must_use]
    pub fn new(state: Arc<Mutex<SniState>>) -> Self {
        Self { state }
    }
}

#[zbus::interface(name = "org.kde.StatusNotifierWatcher")]
impl StatusNotifierWatcherDbus {
    async fn register_status_notifier_item(
        &self,
        #[zbus(header)] header: Header<'_>,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
        service: &str,
    ) -> fdo::Result<()> {
        let sender = header.sender().map(|name| name.as_str()).unwrap_or("");
        let item = {
            let mut guard = self
                .state
                .lock()
                .map_err(|_| fdo::Error::Failed("SNI state lock poisoned".to_owned()))?;
            guard
                .register_item(sender, service)
                .map_err(|err| fdo::Error::InvalidArgs(err.to_string()))?
        };
        let key = format!("{}{}", item.service, item.object_path);
        Self::status_notifier_item_registered(&emitter, &key)
            .await
            .map_err(|err| fdo::Error::Failed(err.to_string()))?;
        Ok(())
    }

    async fn register_status_notifier_host(
        &self,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
        service: &str,
    ) -> fdo::Result<()> {
        {
            let mut guard = self
                .state
                .lock()
                .map_err(|_| fdo::Error::Failed("SNI state lock poisoned".to_owned()))?;
            guard
                .register_host(service)
                .map_err(|err| fdo::Error::InvalidArgs(err.to_string()))?;
        }
        Self::status_notifier_host_registered(&emitter)
            .await
            .map_err(|err| fdo::Error::Failed(err.to_string()))?;
        Ok(())
    }

    #[zbus(property)]
    async fn registered_status_notifier_items(&self) -> Vec<String> {
        self.state
            .lock()
            .map(|guard| guard.registered_items())
            .unwrap_or_default()
    }

    #[zbus(property)]
    async fn is_status_notifier_host_registered(&self) -> bool {
        self.state
            .lock()
            .map(|guard| guard.is_host_registered())
            .unwrap_or(false)
    }

    #[zbus(property)]
    async fn protocol_version(&self) -> i32 {
        self.state
            .lock()
            .map(|guard| guard.protocol_version())
            .unwrap_or(0)
    }

    #[zbus(signal)]
    async fn status_notifier_item_registered(
        emitter: &SignalEmitter<'_>,
        service: &str,
    ) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn status_notifier_item_unregistered(
        emitter: &SignalEmitter<'_>,
        service: &str,
    ) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn status_notifier_host_registered(emitter: &SignalEmitter<'_>) -> zbus::Result<()>;
}

/// Starts the `org.kde.StatusNotifierWatcher` D-Bus service on a background thread.
///
/// Connects to the session bus before returning so environments without an active D-Bus
/// session fail cleanly with [`BarError::Dbus`].
pub fn spawn_sni_watcher(state: Arc<Mutex<SniState>>) -> Result<JoinHandle<()>, BarError> {
    let watcher = StatusNotifierWatcherDbus::new(Arc::clone(&state));
    let connection = zbus::blocking::connection::Builder::session()
        .map_err(|err| BarError::Dbus(err.to_string()))?
        .name(WATCHER_BUS_NAME)
        .map_err(|err| BarError::Dbus(err.to_string()))?
        .serve_at(WATCHER_OBJECT_PATH, watcher)
        .map_err(|err| BarError::Dbus(err.to_string()))?
        .build()
        .map_err(|err| BarError::Dbus(err.to_string()))?;

    let handle = thread::Builder::new()
        .name("tycho-bar-sni-watcher".to_owned())
        .spawn(move || {
            let Ok(dbus_proxy) = BlockingDBusProxy::new(&connection) else {
                return;
            };
            let Ok(signals) = dbus_proxy.receive_name_owner_changed() else {
                return;
            };
            for signal in signals {
                let Ok(args) = signal.args() else {
                    continue;
                };
                if args.new_owner().is_none() {
                    let vanished = args.name().as_str();
                    if let Ok(mut guard) = state.lock() {
                        let _ = guard.remove_by_owner(vanished);
                    }
                }
            }
        })?;

    Ok(handle)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sni_registry_register_dedup_metadata_and_owner_cleanup() {
        let mut state = SniState::new();
        assert_eq!(state.protocol_version(), 0);
        assert!(!state.is_host_registered());
        assert!(state.registered_items().is_empty());

        // Bus-name registration uses /StatusNotifierItem default path.
        let bus_item = state
            .register_item(":1.42", "org.example.App")
            .expect("bus-name registration should succeed");
        assert_eq!(bus_item.service, "org.example.App");
        assert_eq!(bus_item.object_path, "/StatusNotifierItem");
        assert_eq!(bus_item.status, SniStatus::Active);

        // Duplicate bus-name registration is suppressed.
        let dup_item = state
            .register_item(":1.42", "org.example.App")
            .expect("duplicate registration should succeed idempotently");
        assert_eq!(dup_item, bus_item);
        assert_eq!(state.snapshot_items().len(), 1);

        // Object-path registration uses sender as owning service.
        let path_item = state
            .register_item(":1.99", "/org/ayatana/NotificationItem/example")
            .expect("object-path registration should succeed");
        assert_eq!(path_item.service, ":1.99");
        assert_eq!(
            path_item.object_path,
            "/org/ayatana/NotificationItem/example"
        );
        assert_eq!(state.snapshot_items().len(), 2);

        // Deterministic sorted registered_items output.
        assert_eq!(
            state.registered_items(),
            vec![
                ":1.99/org/ayatana/NotificationItem/example".to_owned(),
                "org.example.App/StatusNotifierItem".to_owned(),
            ]
        );

        // Invalid registrations are rejected.
        assert!(state.register_item(":1.42", "").is_err());
        assert!(state.register_item(":1.42", "bad\nname").is_err());
        assert!(state.register_item("", "/StatusNotifierItem").is_err());
        assert!(state
            .register_item("bad sender", "/StatusNotifierItem")
            .is_err());

        // Host registration and duplicate suppression.
        assert!(state
            .register_host("org.example.StatusNotifierHost-1")
            .expect("host registration should succeed"));
        assert!(!state
            .register_host("org.example.StatusNotifierHost-1")
            .expect("duplicate host registration should return false"));
        assert!(state.is_host_registered());
        assert!(state.register_host("").is_err());

        // Metadata update for existing vs missing item.
        assert!(state.update_metadata(
            "org.example.App",
            "/StatusNotifierItem",
            "example-id".to_owned(),
            "Example Tray".to_owned(),
            "application-x-executable".to_owned(),
            SniStatus::NeedsAttention,
        ));
        assert!(!state.update_metadata(
            "org.example.Missing",
            "/StatusNotifierItem",
            "missing".to_owned(),
            "Missing".to_owned(),
            String::new(),
            SniStatus::Passive,
        ));

        let updated = state
            .snapshot_items()
            .into_iter()
            .find(|item| item.service == "org.example.App")
            .expect("updated item must exist");
        assert_eq!(updated.id, "example-id");
        assert_eq!(updated.title, "Example Tray");
        assert_eq!(updated.icon_name, "application-x-executable");
        assert_eq!(updated.status, SniStatus::NeedsAttention);

        // Unregister by full key and remove_by_owner cleanup.
        assert!(state.unregister_item("org.example.App/StatusNotifierItem"));
        assert!(!state.unregister_item("org.example.App/StatusNotifierItem"));
        assert_eq!(state.remove_by_owner(":1.99"), 1);
        assert_eq!(state.remove_by_owner(":1.99"), 0);
        assert!(state.snapshot_items().is_empty());
    }
}
