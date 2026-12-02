# Control Deck & Slot Registry (`tycho-control`)

## Scope
Standalone component owning the declarative slot registry (`bar`, `launcher`, `notifications`, `terminal`, `wallpaper`, `greeter`, `tui-suite`), a zero-dotfile `ratatui` settings/Control Deck TUI, and a config compiler that preserves `user.d/` overrides.

## Responsibilities
- Compile declarative slot selections and settings into target config outputs without overwriting user `user.d/` drop-in overrides.
- Manage Phase 1–2 unpinned off-the-shelf slot implementations cleanly.
- Swap in Phase 3 custom `ratatui` / `panel-host` components (`bar`, `launcher`, `osd-notifications`) through the same slot contracts with zero session rewrite.

## Constraints
- Standalone `Cargo.toml` under `components/tycho-control/` (zero shared workspace coupling).
- Keyboard and mouse parity in the Control Deck TUI.

## Connections
- **Consumed by:** `session-entry`
- **Coordinates:** `tui-suite`, `bar`, `launcher`, `osd-notifications`, `display-wallpaper`, `input-config`, `desktop-compat`
