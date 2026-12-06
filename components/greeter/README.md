# `greeter`

Decoupled pre-login greeter integrating `greetd` and `ReGreet` (GTK 4) for Project-Tycho.

- **Target Phase:** Phase 3 (`docs/DE_ARCHITECTURE.md`)
- **Isolation:** Standalone component inside `components/greeter/` (zero root Cargo workspace, zero cross-component path dependencies).

## Responsibilities

- Provide a pre-login Wayland greeter session using `greetd` + `ReGreet` (GTK 4).
- Authenticate users via PAM and hand off the authenticated session and keyring unlock state cleanly to `session-entry` and `keyring-secrets`.
- Launch the selected desktop session (`tycho-compositor` via `session-entry`) without coupling login UI into the user compositor process.

## Out of Scope

- **No In-Compositor Login UI:** Login handling stays strictly outside `tycho-compositor` (which maintains zero animations and zero media codecs).
- **No Active Session Locking:** Screen locking during an active session belongs to `lock-idle` (`ext-session-lock-v1`), not `greeter`.
- **No Shell Chrome:** Status bar, launcher, notifications, and OSD are separate user-session processes.

## Protocol & IPC Interfaces

- `greetd` IPC socket
- PAM authentication and session/keyring handoff to `session-entry` and `keyring-secrets`
- Wayland client surface for the pre-login greeter session

## Dependencies

- **System:** `greetd` (`libpam`, `systemd`, `scdoc`), `ReGreet` (GTK 4, GLib2, Cairo, Pango, GdkPixbuf, D-Bus, AccountsService, Wayland compositor, Glycin, GStreamer, `gettext`)
- **Packages / Crates:** `greetd`, `regreet` (upstream Rust packages)
