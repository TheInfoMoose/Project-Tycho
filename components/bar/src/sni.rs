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

/// Well-known D-Bus interface for `StatusNotifierItem` objects.
const SNI_ITEM_INTERFACE: &str = "org.kde.StatusNotifierItem";

/// Builds the canonical `StatusNotifierHost` well-known D-Bus service name for `pid`.
#[must_use]
pub fn local_host_service_name(pid: u32) -> String {
    format!("org.kde.StatusNotifierHost-{pid}")
}

/// Parses an SNI `Status` property string into [`SniStatus`].
#[must_use]
pub fn parse_sni_status(raw: &str) -> SniStatus {
    match raw.trim().to_ascii_lowercase().as_str() {
        "passive" => SniStatus::Passive,
        "needsattention" | "needs_attention" | "needs-attention" => SniStatus::NeedsAttention,
        _ => SniStatus::Active,
    }
}

/// Invokes `org.kde.StatusNotifierItem.Activate(x, y)` on the session D-Bus.
pub fn activate_sni_item(service: &str, object_path: &str, x: i32, y: i32) -> Result<(), BarError> {
    validate_dbus_token("service", service)?;
    validate_dbus_token("object path", object_path)?;
    if !object_path.starts_with('/') {
        return Err(BarError::Validation(format!(
            "SNI object path must start with '/': `{object_path}`"
        )));
    }

    let connection =
        zbus::blocking::Connection::session().map_err(|err| BarError::Dbus(err.to_string()))?;
    let proxy = zbus::blocking::Proxy::new(&connection, service, object_path, SNI_ITEM_INTERFACE)
        .map_err(|err| BarError::Dbus(err.to_string()))?;
    proxy
        .call_method("Activate", &(x, y))
        .map_err(|err| BarError::Dbus(err.to_string()))?;
    Ok(())
}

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

    /// Removes all items (and any host entry) owned by `bus_name`, returning removed `"<service><object_path>"` keys in sorted order.
    pub fn remove_by_owner_keys(&mut self, bus_name: &str) -> Vec<String> {
        self.hosts.remove(bus_name);
        let matching_keys: Vec<(String, String)> = self
            .items
            .keys()
            .filter(|(service, _)| service == bus_name)
            .cloned()
            .collect();
        let mut removed = Vec::with_capacity(matching_keys.len());
        for key in matching_keys {
            if self.items.remove(&key).is_some() {
                removed.push(format!("{}{}", key.0, key.1));
            }
        }
        removed.sort();
        removed
    }

    /// Removes all items (and any host entry) owned by `bus_name`, returning the count of removed items.
    pub fn remove_by_owner(&mut self, bus_name: &str) -> usize {
        self.remove_by_owner_keys(bus_name).len()
    }

    /// Registers the local bar process as a `StatusNotifierHost` and returns its service name.
    pub fn register_local_host(&mut self, pid: u32) -> String {
        let host_service = local_host_service_name(pid);
        self.hosts.insert(host_service.clone());
        host_service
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

    /// Applies fetched D-Bus SNI metadata to an existing item, preserving fallbacks when fields are empty or missing.
    pub fn apply_fetched_metadata(
        &mut self,
        service: &str,
        object_path: &str,
        id: Option<&str>,
        title: Option<&str>,
        icon_name: Option<&str>,
        status: Option<&str>,
    ) -> bool {
        let key = (service.to_owned(), object_path.to_owned());
        let Some(entry) = self.items.get_mut(&key) else {
            return false;
        };

        let normalized_id = id.map(str::trim).filter(|val| !val.is_empty());
        if let Some(new_id) = normalized_id {
            entry.id = new_id.to_owned();
        }

        let normalized_title = title.map(str::trim).filter(|val| !val.is_empty());
        if let Some(new_title) = normalized_title {
            entry.title = new_title.to_owned();
        } else if let Some(new_id) = normalized_id {
            entry.title = new_id.to_owned();
        }

        if let Some(new_icon) = icon_name {
            entry.icon_name = new_icon.trim().to_owned();
        }

        if let Some(new_status) = status {
            entry.status = parse_sni_status(new_status);
        }

        true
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

fn spawn_sni_metadata_fetch(
    connection: zbus::Connection,
    state: Arc<Mutex<SniState>>,
    service: String,
    object_path: String,
) {
    if let Err(err) = thread::Builder::new()
        .name("tycho-bar-sni-fetch".to_owned())
        .spawn(move || {
            let blocking_conn = zbus::blocking::Connection::from(connection);
            let Ok(proxy) = zbus::blocking::Proxy::new(
                &blocking_conn,
                service.as_str(),
                object_path.as_str(),
                SNI_ITEM_INTERFACE,
            ) else {
                return;
            };
            let id: Option<String> = proxy.get_property("Id").ok();
            let title: Option<String> = proxy.get_property("Title").ok();
            let icon_name: Option<String> = proxy.get_property("IconName").ok();
            let status: Option<String> = proxy.get_property("Status").ok();
            if let Ok(mut guard) = state.lock() {
                let _ = guard.apply_fetched_metadata(
                    &service,
                    &object_path,
                    id.as_deref(),
                    title.as_deref(),
                    icon_name.as_deref(),
                    status.as_deref(),
                );
            }
        })
    {
        eprintln!("warning: failed to spawn SNI metadata fetch thread: {err}");
    }
}

#[zbus::interface(name = "org.kde.StatusNotifierWatcher")]
impl StatusNotifierWatcherDbus {
    async fn register_status_notifier_item(
        &self,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] connection: &zbus::Connection,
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
        spawn_sni_metadata_fetch(
            connection.clone(),
            Arc::clone(&self.state),
            item.service,
            item.object_path,
        );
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
    let local_host = {
        let mut guard = state
            .lock()
            .map_err(|_| BarError::Dbus("SNI state lock poisoned".to_owned()))?;
        guard.register_local_host(std::process::id())
    };

    let watcher = StatusNotifierWatcherDbus::new(Arc::clone(&state));
    let connection = zbus::blocking::connection::Builder::session()
        .map_err(|err| BarError::Dbus(err.to_string()))?
        .name(WATCHER_BUS_NAME)
        .map_err(|err| BarError::Dbus(err.to_string()))?
        .serve_at(WATCHER_OBJECT_PATH, watcher)
        .map_err(|err| BarError::Dbus(err.to_string()))?
        .build()
        .map_err(|err| BarError::Dbus(err.to_string()))?;

    if let Err(err) = connection.request_name(local_host.as_str()) {
        eprintln!(
            "warning: failed to acquire SNI host bus name `{local_host}` (continuing): {err}"
        );
    }

    let handle = thread::Builder::new()
        .name("tycho-bar-sni-watcher".to_owned())
        .spawn(move || {
            let signals = match BlockingDBusProxy::new(&connection)
                .and_then(|dbus_proxy| dbus_proxy.receive_name_owner_changed())
            {
                Ok(signals) => signals,
                Err(err) => {
                    eprintln!(
                        "warning: SNI NameOwnerChanged watch unavailable (keeping watcher alive): {err}"
                    );
                    loop {
                        thread::park();
                    }
                }
            };

            for signal in signals {
                let Ok(args) = signal.args() else {
                    continue;
                };
                if args.new_owner().is_none() {
                    let vanished = args.name().as_str();
                    let removed_keys = if let Ok(mut guard) = state.lock() {
                        guard.remove_by_owner_keys(vanished)
                    } else {
                        Vec::new()
                    };
                    for key in removed_keys {
                        if let Err(err) = connection.emit_signal(
                            None::<&str>,
                            WATCHER_OBJECT_PATH,
                            WATCHER_BUS_NAME,
                            "StatusNotifierItemUnregistered",
                            &(key.as_str(),),
                        ) {
                            eprintln!(
                                "warning: failed to emit StatusNotifierItemUnregistered for `{key}`: {err}"
                            );
                        }
                    }
                }
            }
            // Keep the owned D-Bus connection alive if the signal stream terminates.
            drop(connection);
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

    #[test]
    fn sni_host_registration_metadata_and_owner_unregistration() {
        let mut state = SniState::new();
        assert!(!state.is_host_registered());

        let local_host = state.register_local_host(4242);
        assert_eq!(local_host, "org.kde.StatusNotifierHost-4242");
        assert_eq!(local_host, local_host_service_name(4242));
        assert!(state.is_host_registered());

        assert_eq!(parse_sni_status("Passive"), SniStatus::Passive);
        assert_eq!(parse_sni_status("  passive "), SniStatus::Passive);
        assert_eq!(
            parse_sni_status("NeedsAttention"),
            SniStatus::NeedsAttention
        );
        assert_eq!(
            parse_sni_status("needs_attention"),
            SniStatus::NeedsAttention
        );
        assert_eq!(
            parse_sni_status("NEEDS-ATTENTION"),
            SniStatus::NeedsAttention
        );
        assert_eq!(parse_sni_status("Active"), SniStatus::Active);
        assert_eq!(parse_sni_status("unknown-status"), SniStatus::Active);

        state
            .register_item(":1.50", "/org/ayatana/NotificationItem/beta")
            .expect("register beta item");
        state
            .register_item(":1.50", "/org/ayatana/NotificationItem/alpha")
            .expect("register alpha item");
        state
            .register_item(":1.77", "org.example.KeepAlive")
            .expect("register unrelated item");

        // Apply fetched metadata with fallback preservation.
        assert!(state.apply_fetched_metadata(
            ":1.50",
            "/org/ayatana/NotificationItem/alpha",
            Some("  alpha-app  "),
            Some("   "),
            Some("  network-wireless  "),
            Some("NeedsAttention"),
        ));
        let alpha = state
            .snapshot_items()
            .into_iter()
            .find(|item| item.object_path.ends_with("/alpha"))
            .expect("alpha item present");
        assert_eq!(alpha.id, "alpha-app");
        assert_eq!(alpha.title, "alpha-app");
        assert_eq!(alpha.icon_name, "network-wireless");
        assert_eq!(alpha.status, SniStatus::NeedsAttention);

        // Empty/None id and title preserve existing values; empty icon_name is allowed; None status preserves existing.
        assert!(state.apply_fetched_metadata(
            ":1.50",
            "/org/ayatana/NotificationItem/alpha",
            Some(""),
            None,
            Some("  "),
            None,
        ));
        let alpha_after = state
            .snapshot_items()
            .into_iter()
            .find(|item| item.object_path.ends_with("/alpha"))
            .expect("alpha item still present");
        assert_eq!(alpha_after.id, "alpha-app");
        assert_eq!(alpha_after.title, "alpha-app");
        assert_eq!(alpha_after.icon_name, "");
        assert_eq!(alpha_after.status, SniStatus::NeedsAttention);

        // Missing item returns false.
        assert!(!state.apply_fetched_metadata(
            ":1.999",
            "/StatusNotifierItem",
            Some("x"),
            Some("y"),
            Some("z"),
            Some("Active"),
        ));

        // Removing owner :1.50 returns deterministic sorted keys and preserves unrelated items + local host.
        let removed = state.remove_by_owner_keys(":1.50");
        assert_eq!(
            removed,
            vec![
                ":1.50/org/ayatana/NotificationItem/alpha".to_owned(),
                ":1.50/org/ayatana/NotificationItem/beta".to_owned(),
            ]
        );
        assert!(state.is_host_registered());
        assert_eq!(
            state.registered_items(),
            vec!["org.example.KeepAlive/StatusNotifierItem".to_owned()]
        );

        // Validation guards on activate_sni_item.
        assert!(matches!(
            activate_sni_item("", "/StatusNotifierItem", 0, 0),
            Err(BarError::Validation(_))
        ));
        assert!(matches!(
            activate_sni_item("bad service", "/StatusNotifierItem", 0, 0),
            Err(BarError::Validation(_))
        ));
        assert!(matches!(
            activate_sni_item("org.example.App", "StatusNotifierItem", 0, 0),
            Err(BarError::Validation(_))
        ));
        assert!(matches!(
            activate_sni_item("org.example.App", "", 0, 0),
            Err(BarError::Validation(_))
        ));
    }
}
