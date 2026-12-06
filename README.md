# Project-Tycho

Project-Tycho is a lean, modular, keyboard- and mouse-driven Wayland desktop environment built around a custom `smithay` Rust compositor (`tycho-compositor`), a pure-Rust adaptive grid tiler (`tycho-tiler`), decoupled login (`greetd` + `ReGreet`), and process-isolated shell/plumbing components (`docs/DE_ARCHITECTURE.md`, `TILER_SPEC.md`). Zero animations, instant snaps, and low idle RAM; `NovOS` consumes Project-Tycho releases declaratively on `amd64` and `arm64`.

## Topology & Component Isolation

- **Zero root `Cargo.toml` workspace:** Components live independently under `components/<id>/` with standalone `Cargo.toml` and `Cargo.lock` files where Rust is used. `tycho-compositor` links pure-Rust `tycho-tiler` (`path = "../tycho-tiler"`) directly as an in-process layout library; there is no root Cargo workspace.
- **Versioned contracts across processes:** All separate desktop processes interact exclusively over Wayland protocols, D-Bus, versioned IPC, or declarative `tycho-control` slot and configuration contracts.

## Core Architecture

- **`tycho-compositor` (`components/tycho-compositor`):** Custom Rust `smithay` Wayland compositor (DRM/KMS, `libinput`, unified virtual input/seat, `xdg-shell`, `wlr-layer-shell`, frame/DMA-BUF capture hooks, lock/idle/data-control protocols, optional `XWayland`, lightweight IPC; zero animations or media codecs inside the compositor).
- **`tycho-tiler` (`components/tycho-tiler`):** Standalone pure-Rust adaptive grid layout engine implementing **Slippery Tiles** (`32:9` `12x6` + Cockpit/Triple/Dual presets, `21:9`, `16:9`/`16:10` HiDPI) and **Sticky Tiles** (floating modifier-snap + optional `EdgeBond` coupled resize) with instant snaps. Strictly zero Wayland, Smithay, or Cosmic dependencies.
- **Greeter, Session & Plumbing:** Decoupled `greeter` (`greetd` + `ReGreet`), `session-entry`, `power-session`, `audio-media` (`PipeWire` + `WirePlumber`), `portals-polkit` (`xdg-desktop-portal-gtk` + Polkit), `lock-idle`, `keyring-secrets`, `clipboard`, `display-wallpaper`, `input-config`, `desktop-compat`, `screenshot-capture`, and `removable-media`.
- **Shell Chrome & Control (`GTK 4` First, Pure-Rust UI Evaluated Later):** `bar` (workspaces, clock, D-Bus SNI system tray), `launcher` (`.desktop` launcher), `notifications` (`org.freedesktop.Notifications`), `osd` (volume, brightness, Caps Lock), `tycho-control` (declarative slot registry & `user.d/`-preserving config compiler), and optional `tui-suite` companion slots.

See [`docs/DE_ARCHITECTURE.md`](docs/DE_ARCHITECTURE.md) for the full component catalog, Wayland protocol checklist, and dependency matrix.

## Planning & Development Workflow

Project-Tycho uses the **Rocket Bench (`rktb`) -> Nebulous (`neb`) -> Orrery (`orrery`)** phased workflow (`**Workflow:** phased`, `STEPPED_IMPLEMENTATION_PLAN.md` with `### STEP ` markers).

### Verification Gates

- Architecture & component audit:
  ```bash
  rktb --path /srv/devshare/Project-Tycho audit --strict
  ```
- Per-component Rust CI (run inside each modified Rust component `components/<id>/`):
  ```bash
  cargo fmt --all -- --check
  cargo clippy --workspace --all-targets -- -D warnings
  cargo test --workspace
  ```
