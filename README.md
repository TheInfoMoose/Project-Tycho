# Project-Tycho

Project-Tycho is a lean, modular, keyboard- and mouse-driven Wayland desktop environment built around a custom `smithay` Rust compositor (`tycho-compositor`), a pure-Rust adaptive grid tiler (`tycho-tiler`), decoupled login (`greetd` + `ReGreet`), and process-isolated shell/plumbing components (`docs/DE_ARCHITECTURE.md`, `TILER_SPEC.md`). Zero animations, instant snaps, and low idle RAM; `NovOS` consumes Project-Tycho releases declaratively on `amd64` and `arm64`.

## Topology & Component Isolation

- **Zero root `Cargo.toml` workspace:** Components live independently under `components/<id>/` with standalone `Cargo.toml` and `Cargo.lock` files where Rust is used. `tycho-compositor` links pure-Rust `tycho-tiler` (`path = "../tycho-tiler"`) directly as an in-process layout library; there is no root Cargo workspace.
- **Versioned contracts across processes:** All separate desktop processes interact exclusively over Wayland protocols, D-Bus, versioned IPC, or declarative `tycho-control` slot and configuration contracts.

## Core Architecture

Project-Tycho organizes its v1.0 desktop into 24 functional components under the `desktop` umbrella (`packaging/novos-manifest.toml` declares `amd64` and `arm64` artifacts for `NovOS` consumption):

- **`tycho-compositor` (`components/tycho-compositor`):** Custom Rust `smithay` Wayland compositor (DRM/KMS with Phase 3E per-output Adaptive Sync / VRR and `wp-tearing-control-v1`, `libinput`, unified virtual input/seat, `xdg-shell`, `wlr-layer-shell`, `wp_fractional_scale_v1`, frame/DMA-BUF capture hooks, lock/idle/data-control protocols, optional `XWayland`, lightweight IPC; zero animations or media codecs inside the compositor).
- **`tycho-tiler` (`components/tycho-tiler`):** Standalone pure-Rust adaptive grid layout engine implementing **Slippery Tiles** (`32:9` `12x6` + Cockpit/Triple/Dual presets, `21:9`, `16:9`/`16:10` HiDPI) and **Sticky Tiles** (floating modifier-snap + optional `EdgeBond` coupled resize) with instant snaps. Strictly zero Wayland, Smithay, or Cosmic dependencies.
- **Greeter, Session & Plumbing:** Decoupled `greeter` (`greetd` + `ReGreet`), `session-entry`, `power-session` (GTK 4 power menu + Performance/Balanced/Power-Saver profiles), `audio-media` (gaming-tuned `PipeWire` dynamic clock rates + `WirePlumber` + `libspa-0.2-bluetooth` + `tycho-audio-ctl`), `portals-polkit` (`xdg-desktop-portal-gtk` + Polkit), `lock-idle`, `keyring-secrets`, `clipboard`, `display-wallpaper` (multi-output profiles including VRR toggles), `input-config`, `desktop-compat`, `screenshot-capture`, and `removable-media`.
- **Replaceable Connectivity & Sharing (Phase 4A):** `network` (swappable `NetworkBackend` trait defaulting to `systemd-networkd` + `iwd` + `wg-quick@` + `openvpn-client@` + `bluetui`/`bluez` via Polkit helper) and `sharing` (`systemd-resolved` mDNS + `wsdd`, `wayvnc` remote desktop slot, SSH/SFTP, SMB/Samba share config, and user-confirmed `ufw` rules).
- **Shell Chrome, Dual Control & App Slots (Phase 4B & Phase 5A):** `bar` (workspaces, clock, D-Bus SNI tray, quick controls), `launcher` (categorized App Menu + Spotlight `.desktop` launcher), `notifications` (`org.freedesktop.Notifications`), `osd` (volume, brightness, Caps Lock, power profiles), `tycho-control` (declarative slot registry, `user.d/`-preserving config compiler, and dual settings UIs: `ratatui` Control Deck + GTK 4 settings app), pinned `tui-suite` slots (`rio`, Debian `chromium`, `btop`, `bluetui`), and custom pure-Rust `tycho-files` (`file_manager` slot using `ratatui` + Kitty Graphics previews). Phase 5A also evaluated an opt-in pure-Rust `sctk` + `tiny-skia` UI backend (`rust-ui`) against default GTK 4 (`gtk4-ui`) in `tycho-osd` (see [`docs/baselines/phase5a-rust-ui-eval.md`](docs/baselines/phase5a-rust-ui-eval.md)).

See [`docs/DE_ARCHITECTURE.md`](docs/DE_ARCHITECTURE.md) for the full component catalog, Wayland protocol checklist, and dependency matrix.

## Resolved Architecture Research

- **`TASK-0023` (Network & Audio backend compatibility):** `components/network` isolates Debian `systemd-networkd` + `iwd` behind a swappable `NetworkBackend` trait (avoiding `NetworkManager`/`iwd` conflicts), and `components/audio-media` standardizes on `PipeWire` + `WirePlumber` 0.5 with `tycho-audio-ctl`.
- **`TASK-0024` (Per-tile scaling & terminal font sizing):** `tycho-compositor` provides per-output HiDPI and `wp_fractional_scale_v1` scaling with `rio` pinned as the v1.0 `terminal` slot (dropping `foot` IPC resize workarounds); a custom `alacritty_terminal`-based terminal is queued for Phase 6.

## Planning & Development Workflow

Project-Tycho uses the **Rocket Bench (`rktb`) -> Nebulous (`neb`) -> Orrery (`orrery`)** phased workflow (`**Workflow:** phased`, `STEPPED_IMPLEMENTATION_PLAN.md` with `### STEP ` markers).

### Verification Gates

- Architecture & component audit:
  ```bash
  rktb --path . audit --strict
  ```
- Per-component Rust CI (run inside each modified Rust component `components/<id>/`):
  ```bash
  cargo fmt --all -- --check
  cargo clippy --workspace --all-targets -- -D warnings
  cargo test --workspace
  ```
