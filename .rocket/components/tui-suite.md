# Integrated TUI Suite (`tui-suite`)

## Scope
Defines **unpinned slot roles and contracts** compiled by `tycho-control` rather than hardcoding specific binaries at the architecture level. Concrete tool selections are finalized per component during Rocket Bench staging (prior candidates listed as non-binding reference examples):
- `terminal` (e.g., `foot --server`)
- `file_manager` (e.g., `Yazi`)
- `audio` (e.g., `wiremix` or `ncpamixer`)
- `network` & `bluetooth` (e.g., `impala` / `nmtui`, `bluetui`)
- `monitor` (e.g., `bottom`)
- `editor` & `git` (e.g., `Neovim` or `Helix`, `Lazygit`)
- `media` & `browser` (e.g., `mpv`, `Chawan`, `qutebrowser`)

## Connections
- **Configured by:** `tycho-control`
- **Launched by:** `session-entry`, `bar`, `launcher`
