## Problem Description
`components/tycho-compositor/src/drm_backend.rs:210` — `run_drm_compositor` passes `config.ipc_socket_path` (`Option<PathBuf>`) to `init_headless_compositor` (which expects `PathBuf`), accesses nonexistent `bootstrap.display` on lines 271-278 instead of `bootstrap.state.display_handle.flush_clients()`, and never calls `bootstrap.state.poll_ipc()` in the DRM loop — suggested fix: unwrap/default `ipc_socket_path`, flush via `bootstrap.state.display_handle`, and call `bootstrap.state.poll_ipc()` in `run_drm_compositor`.
Kind: bug
Found during: STEP 1F (Neon)

## Reproduction Steps
1. `cd components/tycho-compositor && cargo check --all-targets --all-features` (after installing libinput-dev/libseat-dev/libdisplay-info-dev)
2. Observe: type mismatch on `init_headless_compositor(..., config.ipc_socket_path)` and missing field `display` on `HeadlessBootstrap`.

## Fix Log & Agent Notes
