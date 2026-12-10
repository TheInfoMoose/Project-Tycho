//! Project-Tycho compositor core: `smithay` Wayland server state (`state`, `shell`),
//! `tycho-tiler` workspace/overflow/fullscreen orchestration (`layout_bridge`), and
//! versioned Unix-socket IPC (`ipc`).

pub mod capture;
pub mod drm_backend;
pub mod ime;
pub mod input;
pub mod ipc;
pub mod layout_bridge;
pub mod output_config;
pub mod output_power;
pub mod session;
pub mod shell;
pub mod state;
pub mod tearing;
pub mod virtual_input;
pub mod wlr_output_management;
pub mod xwayland_bridge;

pub use capture::ScreencopyManagerState;
pub use drm_backend::{
    plan_drm_outputs_for_connectors, run_drm_compositor, select_best_drm_mode, DrmBackendConfig,
    DrmBackendError, DrmModeCandidate,
};
pub use ime::TychoImeState;
pub use input::{
    load_effective_keybinds, load_keybinds_file, load_keybinds_from_str,
    resolve_effective_input_config, CompositorAction, CompositorInputConfig, InputConfigError,
    InputOutcome, InputRouter, KeybindConfig, KeybindConfigError, ModifierState,
    PointerAccelProfile,
};
pub use ipc::{
    send_ipc_request, CompositorStateSnapshot, IpcCommand, IpcError, IpcEvent, IpcPayload,
    IpcRequest, IpcResponse, IpcServer, OutputDisplayState, OutputInfo, TouchAction,
    WorkspaceSummary, IPC_PROTOCOL_VERSION, IPC_SOCKET_ENV, MAX_IPC_LINE_BYTES,
};
pub use layout_bridge::{
    BridgeError, OverflowPolicy, SavedMode, WindowMode, WorkspaceSet, DEFAULT_OUTPUT_HEIGHT,
    DEFAULT_OUTPUT_WIDTH,
};
pub use output_config::{
    arrange_outputs, load_output_profiles_file, load_output_profiles_from_str,
    resolve_effective_output_profiles, resolve_effective_output_profiles_with_paths,
    CommitDecision, FramePacer, OutputConfigError, OutputProfileConfig, ResolvedOutput, VrrMode,
    VrrSupportState, MIN_REFRESH_MHZ, OUTPUTS_CONFIG_ENV, SYSTEM_OUTPUTS_CONFIG_PATH,
};
pub use output_power::{OutputPowerManagerState, OutputPowerMode};
pub use session::SessionLockStatus;
pub use state::{
    check_init_headless, init_headless_compositor, ClientState, CompositorInitError,
    HeadlessBootstrap, TychoCompositorState, DEFAULT_REFRESH_MHZ,
};
pub use tearing::{
    evaluate_tearing_active, surface_tearing_hint, TearingControlManagerState, TearingHint,
};
pub use virtual_input::VirtualInputState;
pub use wlr_output_management::{
    WlrOutputHeadDescriptor, WlrOutputManagerState, WlrOutputReconfigure,
};
pub use xwayland_bridge::xft_dpi_for_scale;

#[cfg(test)]
mod tests {
    use std::path::Path;

    #[test]
    fn claude_md_removed_and_agents_self_contained() {
        let repo_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..");
        let claude_path = repo_root.join("CLAUDE.md");
        let agents_path = repo_root.join("AGENTS.md");

        assert!(
            !claude_path.exists(),
            "CLAUDE.md must be retired and removed at {}",
            claude_path.display()
        );
        assert!(
            agents_path.exists(),
            "AGENTS.md must exist at {}",
            agents_path.display()
        );

        let agents_contents =
            std::fs::read_to_string(&agents_path).expect("failed to read AGENTS.md");
        assert!(
            !agents_contents.contains("CLAUDE.md"),
            "AGENTS.md must be self-contained and must not mention CLAUDE.md"
        );
    }
}
