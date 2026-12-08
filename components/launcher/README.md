# `tycho-launcher` (`components/launcher`)

Standalone Rust application launcher and Spotlight search overlay for Project-Tycho, ported from `sway-apps-menu` to GTK 4 + `gtk4-layer-shell` with zero animations, `$XDG_CURRENT_DESKTOP` filtering, layered `tycho-control` slot integration, hardened `0o600` toggle sockets, and deferred post-dismissal launching.

## Architecture & Behavior

- **Two GTK 4 + `gtk4-layer-shell` modes (`gtk4-ui` feature, enabled by default):**
  - **App Menu (default):** `Layer::Top` (`namespace = "tycho-launcher"`), anchored `top|left` with `(4, 4)` margins, `KeyboardMode::Exclusive`, minimum `600x560px`. Top-down layout: search header, left category sidebar (`All`, `Pinned`, `Development`, `Internet`, `Media`, `Games`, `Office`, `System`, `Other`), scrollable application list with ellipsized labels, and footer quick buttons wired to `control` (`tycho-control gui`), `terminal`, and `power_menu` slots.
  - **Spotlight (`--spotlight`):** `Layer::Top` (`namespace = "tycho-spotlight"`), horizontally centered at `Edge::Top` (`margin_top = 96px`), `KeyboardMode::Exclusive`, minimum `620px` width. Live ranked search across `.desktop` applications, Tycho builtin actions, and `> <command>` shell runs with `App` / `Action` / `Run` badges.
- **Zero animations:** Disables GTK animations (`gtk-enable-animations = false`) and enforces `transition: none; animation: none;` across all widgets in `LAUNCHER_CSS`.
- **XDG `.desktop` discovery & `$XDG_CURRENT_DESKTOP` filtering:** Scans `XDG_DATA_HOME/applications`, `XDG_DATA_DIRS/applications`, and Flatpak export directories in priority order (higher-priority `Hidden=true` / `NoDisplay=true` entries shadow lower-priority files). Evaluates `OnlyShowIn` / `NotShowIn` case-insensitively against `$XDG_CURRENT_DESKTOP` (defaulting to `Tycho` when unset).
- **Layered slot integration (`slots.toml` / `user.d/`):** Resolves swappable companion slots (`terminal`, `browser`, `file_manager`, `system_monitor`, `bluetooth`, `mixer`, `power_menu`, `lock`, `control`) from `/etc/tycho/slots.toml` -> `/etc/tycho/user.d/*.toml` -> `~/.config/tycho/slots.toml` -> `~/.config/tycho/user.d/*.toml` (or `--slots-dir <PATH>`). `Terminal=true` desktop entries and terminal-based Spotlight actions automatically wrap through the configured `terminal` slot.
- **Hardened `0o600` toggle sockets:** Single-instance Unix domain sockets at `${XDG_RUNTIME_DIR}/tycho-launcher.sock` (App Menu) and `${XDG_RUNTIME_DIR}/tycho-spotlight.sock` (Spotlight) with `0o600` permissions. Re-running signals the active instance with `"toggle\n"` and exits cleanly; stale sockets are verified with `symlink_metadata().file_type().is_socket()` before unlinking.
- **Deferred post-dismissal launch:** Launched commands are never spawned while holding `KeyboardMode::Exclusive`. On activation, the window closes, the GLib `MainContext` is drained, `display.sync()` flushes Wayland teardown, the `ToggleGuard` is dropped, and only then is the detached `LaunchPlan` spawned.
- **Standalone isolation:** Lives in `components/launcher/` with its own `Cargo.toml` and `Cargo.lock` (no root workspace). `--no-default-features` builds the headless XDG/Spotlight/CLI core with zero GTK dependencies.

## CLI Usage

```bash
tycho-launcher [--config PATH] [--slots-dir PATH] [--toggle-socket PATH] [--dry-run]
tycho-launcher --spotlight [--config PATH] [--slots-dir PATH] [--toggle-socket PATH] [--dry-run]
tycho-launcher --list-apps [--config PATH] [--slots-dir PATH]
tycho-launcher --search "<QUERY>" [--config PATH] [--slots-dir PATH]
tycho-launcher --help
```

- `--dry-run` prints the deterministic layer-shell geometry, toggle socket path, discovered entry count, pinned IDs, and resolved slots without opening a GTK window.
- `--list-apps` outputs discovered `.desktop` entries as a JSON array.
- `--search <QUERY>` outputs ranked Spotlight results (including `> <cmd>` shell items) as a JSON array.

## Verification

```bash
cd components/launcher
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo clippy --no-default-features --all-targets -- -D warnings
cargo test --workspace
cargo test --no-default-features
```
