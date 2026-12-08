pub mod bridge;
pub mod compiler;
pub mod gui;
pub mod slots;
pub mod tui;

use thiserror::Error;

pub const CONTROL_CONTRACT_VERSION: u32 = 1;

#[derive(Debug, Error)]
pub enum ControlError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("TOML deserialization error: {0}")]
    TomlDe(#[from] toml::de::Error),
    #[error("TOML serialization error: {0}")]
    TomlSer(#[from] toml::ser::Error),
    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("validation error: {0}")]
    Validation(String),
    #[error("not found: {0}")]
    NotFound(String),
    #[error("failed to spawn command '{program}': {source}")]
    CommandSpawn {
        program: String,
        #[source]
        source: std::io::Error,
    },
    #[error("command '{command}' failed (exit code: {code:?}): {stderr}")]
    CommandFailed {
        command: String,
        code: Option<i32>,
        stderr: String,
    },
    #[error("IPC error: {0}")]
    Ipc(String),
}

pub use bridge::{
    build_sharing_firewall_apply_args, AudioStatusView, ControlBackend, ControlSnapshot,
    DisplayOutputView, NetworkSummaryView, PowerProfileView, SharingSummaryView,
    SystemControlBackend, VpnProfilesView, COMPOSITOR_IPC_VERSION, IPC_SOCKET_ENV,
    MAX_IPC_LINE_BYTES,
};
pub use compiler::{
    compile_configs, load_effective_slots, CompileReport, ControlConfig, InputSettings, OutputEntry,
};
pub use slots::{validate_slot_id, validate_slot_spec, SlotCategory, SlotRegistry, SlotSpec};
