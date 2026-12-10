# `tycho-launcher` (`components/launcher`)

Standalone Rust application launcher and Spotlight search overlay for Project-Tycho, ported from `sway-apps-menu` to GTK 4 + `gtk4-layer-shell` with zero animations, `$XDG_CURRENT_DESKTOP` filtering, layered `tycho-control` slot integration, hardened `0o600` toggle sockets, and deferred post-dismissal launching.

## Architecture & Behavior

- **Three GTK 4 + `gtk4-layer-shell` modes (`gtk4-ui` feature, enabled by default):**
  - **App Menu (default):** `Layer::Overlay` (`namespace = "tycho-launcher"`), anchored `top|left` with `(4, 4)` margins, `KeyboardMode::Exclusive`, minimum `600x560px`. Top-down layout: search header, hidden-by-default `.launcher-error` banner, left category sidebar (`All`, `Pinned`, `Development`, `Internet`, `Media`, `Games`, `Office`, `System`, `Other`), scrollable application list with recycled `ListBoxRow` widgets, empty-state placeholder (`"No matching applications"`), ellipsized labels, and footer quick buttons wired to `control` (`tycho-control gui`), `terminal`, and `power_menu` slots.
  - **Spotlight (`--spotlight`):** `Layer::Overlay` (`namespace = "tycho-spotlight"`), horizontally centered at `Edge::Top` (`margin_top = 96px`), `KeyboardMode::Exclusive`, minimum `620px` width. Live frecency-ranked search across `.desktop` applications, desktop actions, Tycho builtin actions, and `> <command>` shell runs with `App` / `Action` / `Run` badges, recycled `ListBoxRow` widgets, `.launcher-error` feedback banner, and empty-state placeholder (`"No matching results"`).
  - **Dmenu (`--dmenu`):** `Layer::Overlay` (`namespace = "tycho-dmenu"`), horizontally centered at `Edge::Top` (`margin_top = 96px`), `KeyboardMode::Exclusive`, minimum `620px` width. Reads arbitrary lines from `stdin` (without scanning `.desktop` files), filters live via `filter_dmenu_items` with optional `--prompt <TEXT>`, recycled `ListBoxRow` widgets, and empty-state placeholder (`"No matching items"`), printing the selected line to `stdout` (exit `0`) or exiting `1` with empty `stdout` on cancellation.
- **Configuration & frecency persistence:**
  - Config precedence: `--config <PATH>` -> `${XDG_CONFIG_HOME:-$HOME/.config}/tycho/launcher.toml` -> `/etc/tycho/launcher.toml` -> built-in defaults.
  - Spotlight frecency scores persist atomically (`0o600` temp-file + rename) to `${XDG_STATE_HOME:-$HOME/.local/state}/tycho/launcher-frecency.json` on successful app/action launches (best-effort, non-fatal on I/O error).
- **Zero animations:** Disables GTK animations (`gtk-enable-animations = false`) and enforces `transition: none; animation: none;` across all widgets in `LAUNCHER_CSS`.
- **XDG `.desktop` discovery & `$XDG_CURRENT_DESKTOP` filtering:** Scans `XDG_DATA_HOME/applications`, `XDG_DATA_DIRS/applications`, and Flatpak export directories in priority order (higher-priority `Hidden=true` / `NoDisplay=true` entries shadow lower-priority files). Evaluates `OnlyShowIn` / `NotShowIn` case-insensitively against `$XDG_CURRENT_DESKTOP` (defaulting to `Tycho` when unset).
- **Layered slot integration (`slots.toml` / `user.d/`):** Resolves swappable companion slots (`terminal`, `browser`, `file_manager`, `system_monitor`, `bluetooth`, `mixer`, `power_menu`, `lock`, `control`) from `/etc/tycho/slots.toml` -> `/etc/tycho/user.d/*.toml` -> `~/.config/tycho/slots.toml` -> `~/.config/tycho/user.d/*.toml` (or `--slots-dir <PATH>`). `Terminal=true` desktop entries and terminal-based Spotlight actions automatically wrap through the configured `terminal` slot.
- **Hardened `0o600` toggle sockets & deferred toggle-first startup:** Single-instance Unix domain sockets at `${XDG_RUNTIME_DIR}/tycho-launcher.sock` (App Menu), `${XDG_RUNTIME_DIR}/tycho-spotlight.sock` (Spotlight), and `${XDG_RUNTIME_DIR}/tycho-dmenu.sock` (Dmenu) with `0o600` permissions. Toggle-socket acquisition runs **before** `.desktop` scanning (`run_app_menu_with_loader` / `run_spotlight_with_loader`), so re-running to dismiss an active launcher signals `"toggle\n"` and exits immediately with zero filesystem scan. Stale sockets are verified with `symlink_metadata().file_type().is_socket()` before unlinking.
- **Deferred post-dismissal launch:** Launched commands are never spawned while holding `KeyboardMode::Exclusive`. On activation, the window closes, the GLib `MainContext` is drained, `display.sync()` flushes Wayland teardown, the `ToggleGuard` is dropped, and only then is the detached `LaunchPlan` spawned.
- **Standalone isolation:** Lives in `components/launcher/` with its own `Cargo.toml` and `Cargo.lock` (no root workspace). `--no-default-features` builds the headless XDG/Spotlight/CLI core with zero GTK dependencies.

## CLI Usage

```bash
tycho-launcher [--config PATH] [--slots-dir PATH] [--toggle-socket PATH] [--dry-run]
tycho-launcher --spotlight [--config PATH] [--slots-dir PATH] [--toggle-socket PATH] [--dry-run]
tycho-launcher --dmenu [--prompt TEXT] [--config PATH] [--toggle-socket PATH] [--dry-run]
tycho-launcher --list-apps [--config PATH] [--slots-dir PATH]
tycho-launcher --search "<QUERY>" [--config PATH] [--slots-dir PATH]
tycho-launcher --help
```

- `--dmenu` reads candidate lines from `stdin`, displays an interactive `Layer::Overlay` picker (with optional `--prompt <TEXT>`), prints the selected line to `stdout` with exit code `0`, or exits `1` with empty `stdout` on cancel.
- `--dry-run` prints the deterministic `Layer::Overlay` geometry, toggle socket path, discovered entry count, pinned IDs, and resolved slots without opening a GTK window.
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
