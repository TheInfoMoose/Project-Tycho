# `tycho-files` — Tycho Files (TUI File Manager)

Custom stripped Yazi-inspired pure-Rust TUI file manager for Project-Tycho (`D10`, `docs/DE_ARCHITECTURE.md`).

- **Target Phase:** Phase 5A (`docs/DE_ARCHITECTURE.md`)
- **Isolation:** Standalone component inside `components/tycho-files/` (zero root Cargo workspace; owns an independent `Cargo.toml` and `Cargo.lock` once implemented; interacts with `removable-media` via `udisks2`/mount-root contracts and with `tycho-control` via the swappable `file_manager` slot contract).

## Responsibilities

- Provide a fast, pure-Rust `ratatui` TUI file manager with asynchronous directory indexing, Miller columns, and bulk file operations.
- Integrate `udisks2` removable-media mounts (`/run/media/<user>/<label>` via `removable-media`).
- Render inline media previews using the Kitty Graphics Protocol (paired with the `rio` terminal slot).
- Fulfill the replaceable `tycho-control` `file_manager` slot contract.

## Out of Scope

- **Zero Plugin / DDS Bloat:** Explicitly drops Lua plugin runtimes, `ya` CLI daemons, Data Distribution Service (DDS), and non-Linux portability shims.
- **No Compositor Coupling:** Runs strictly as an unprivileged terminal application with zero Wayland/Smithay/compositor dependencies.
- **Swappable Slot:** Users may replace `tycho-files` with any other file manager via the `tycho-control` `file_manager` slot contract.
