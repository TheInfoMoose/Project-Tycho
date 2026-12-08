## Problem Description
Imported from roadmap step `STEP 3AD`: Add VrrMode, VrrSupportState, allow_tearing, and outputs.toml parser (load_output_profiles_from_str, load_output_profiles_file) in output_config.rs, extend OutputInfo (#[serde(default)]) + session-lock-gated IpcCommand::{SetOutputVrr, SetOutputTearing} in ipc.rs, and update drm_backend.rs profile test literal (D9)
- Step ID: `STEP 3AD`
- Command: `/goal`
- Roadmap order: 4
- Target files:
  - `components/tycho-compositor/{Cargo.toml`
  - `Cargo.lock`
  - `src/{lib`
  - `output_config`
  - `ipc`
  - `drm_backend}.rs}`

## Reproduction Steps
1. Inspect `.`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `.`
