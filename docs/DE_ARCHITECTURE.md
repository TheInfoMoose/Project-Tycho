# Project-Tycho — Desktop Environment & Compositor Architecture

**Status:** Active baseline architecture (supersedes the earlier `river-adapter` / `panel-host` concept in `TUI_DESKTOP_SUMMARY.md`).
**Target Platforms:** `amd64` and `arm64` Linux (consumable standalone or declaratively by `NovOS`).
**Workflow:** `rktb` → `neb` → `orrery` (`**Workflow:** phased` in `STEPPED_IMPLEMENTATION_PLAN.md`).

---

## 1. Vision & Core Principles

1. **User-Owned & Pragmatic:** Full user control without vendor lock-in, permission barriers, or heavy runtimes.
2. **No Superfluous Shiny:** Zero decorative animations, spring curves, or chrome bloat. Window placement, tiling, and focus transitions execute as **instant snaps** with low latency and crisp responsiveness.
3. **Lean Memory & Process-Level Modularity:** Never compile optional desktop features into a monolithic compositor binary. Isolate responsibilities across process, Wayland protocol, D-Bus, and versioned IPC boundaries so unused tools consume zero runtime RAM.
4. **Integrate Before Inventing:** Build custom components only where existing tools do not fit the ergonomics, weight, or protocol boundary (the Smithay compositor, `tycho-tiler`, `tycho-control`, and selected lightweight shell widgets); integrate proven plumbing everywhere else (`greetd`/`ReGreet`, `PipeWire`/`WirePlumber`, XDG portals, Polkit, Keyring, clipboard/lock/idle utilities).
5. **Keyboard & Pointer First:** Optimize layouts, bars, launchers, and tiling for physical keyboard + mouse workflows across compact and ultrawide displays (`16:9`/`16:10`, `21:9`, `32:9`).
6. **Incremental UI Tooling:** Use **GTK 4** for early shell widgets and utilities where fast and proven (`ReGreet`, `xdg-desktop-portal-gtk`, initial bar/launcher/notification/OSD surfaces), while evaluating pure-Rust UI toolkits (`iced`, `egui`, `xilem`) later where single-language ergonomics or custom rendering justify migration.
7. **Zero Root Cargo Workspace & Explicit `tycho-tiler` Library Carve-Out:** Every Rust component under `components/<id>/` is an independent Cargo package with its own `Cargo.toml` and `Cargo.lock` (no root Cargo workspace). `tycho-compositor` links `tycho-tiler` (`path = "../tycho-tiler"`) directly as an in-process pure-Rust layout engine; all separate desktop processes (`bar`, `launcher`, `notifications`, `osd`, `tycho-control`, and plumbing components) interact strictly over Wayland protocols, D-Bus, versioned IPC, or `tycho-control` slot/config contracts.

---

## 2. Recorded Architectural Decisions

- **D1 — Custom Smithay Compositor (`tycho-compositor`):** Pivot fully to a custom Rust compositor built on `smithay` (Anvil-derived). Retire `river-adapter`, `cosmic-adapter`, and Spike S1 (`TASK-0026`).
- **D2 — GTK 4 First Shell Chrome (Retire `panel-host`):** Pivot shell widgets (`bar`, `launcher`, `notifications`, `osd`) to GTK 4 first (with later evaluation of `iced`/`egui`/`xilem`). Retire `panel-host` and Spike S4 (`TASK-0027`), while retaining `tycho-control` and optional `tui-suite` companion slots.
- **D3 — Pure-Rust `tycho-tiler` Without Animations:** Keep `tycho-tiler` (Slippery Tiles + Sticky Tiles per `TILER_SPEC.md`) as a pure-Rust layout engine with zero Wayland/Smithay dependencies, dropping move animations in favor of instant snaps.
- **D4 — Modular Component Granularity:** Add dedicated components for `tycho-compositor`, `greeter` (`greetd` + `ReGreet`), and `audio-media` (`PipeWire` + `WirePlumber`); split `osd` from `notifications`; fold `StatusNotifierItem` (SNI) system tray into `bar` (retiring standalone `system-tray`); keep cohesive plumbing pairs (`portals-polkit`, `lock-idle`, `display-wallpaper`, `keyring-secrets`, `clipboard`, `desktop-compat`, `input-config`, `screenshot-capture`, `removable-media`, `session-entry`, `power-session`).
- **D5 — First-Class Remote-Session, Platform & Packaging Boundaries:** Design frame/DMA-BUF capture hooks and unified virtual input/seat protocols into `tycho-compositor` early; target `amd64` + `arm64` for declarative consumption by `NovOS`.
- **D6 — Adopt & Port Existing `sway-tools` (GTK 3 → GTK 4):** Import and adapt the existing Rust `sway-tools` suite (`~/.local/src/sway-tools`, currently GTK 3 + `gtk-layer-shell` + `swayipc`): port `sway-apps-menu` (categorized App Menu + `--spotlight` App Launcher) into `components/launcher`, `sway-power-menu` into `components/power-session`, and port `sway-settings` as the GTK 4 settings UI backed by `tycho-control` alongside the `ratatui` Control Deck (dropping `sway-autotiling`, which `tycho-tiler` replaces). Port all adopted binaries from GTK 3 to GTK 4 (`gtk4` + `gtk4-layer-shell`), replace `swaymsg`/`swayipc` with `tycho-compositor` IPC, replace hardcoded paths/`OnlyShowIn=sway` with `$XDG_CURRENT_DESKTOP` and `tycho-control` slot config, and strip transition animations.
- **D7 — Replaceable Networking & Bluetooth (`network`, Debian `systemd` Baseline):** Add replaceable `components/network` defaulting to Debian's `systemd-networkd` + `iwd` + `wg-quick@` + `openvpn-client@` behind a swappable `NetworkBackend` trait, supporting WireGuard (`.conf`) and OpenVPN (`.ovpn`) manual entry or config-file upload via a minimal Polkit helper, plus `bluetui` (`bluez`) for Bluetooth; expose full settings in both `tycho-control` UIs with quick access from `bar`.
- **D8 — Replaceable Local & Remote Sharing (`sharing`):** Add replaceable `components/sharing` providing LAN discoverability (`systemd-resolved` mDNS + `wsdd`), native VNC remote desktop (`wayvnc` over `tycho-compositor` screencopy + virtual input behind a pluggable remote-desktop slot; QUIC tools such as `Perigee` remain out-of-band), SSH/SFTP (`sshd.service` / `internal-sftp`, with optional pluggable FTP/FTPS slot), SMB/Samba (`smbd.service`) enablement + declarative folder share/permission list, and `ufw` firewall updates gated on explicit user confirmation + Polkit.
- **D9 — Gaming Display, Audio & Power Baseline:** Prioritize per-output **Adaptive Sync (VRR)** on `drm-kms` and **`wp-tearing-control-v1`** tearing control in `tycho-compositor`; refine `audio-media` with dynamic PipeWire clock rates (`44.1`/`48`/`88.2`/`96 kHz`, low `min-quantum`) and `libspa-0.2-bluetooth` headset codecs (minimal built-in UI, heavy DSP user opt-in); add **Performance / Balanced / Power-Saver** profile switching to `power-session`/`tycho-control`/`bar`; pin `btop` as the `system_monitor` slot; keep CUPS printing and SANE scanning out of the base DE.
- **D10 — Pinned Default App Slots & Custom `tycho-files`:** Pin `rio` (pure Rust, GPU-accelerated, Kitty Graphics + Sixel) for the `terminal` slot, base Debian `chromium` (Wayland flags, PipeWire screencast, `keyring-secrets`, hardening policy; swappable to `ungoogled-chromium` in `NovOS`) for the `browser` slot, and a temporary lightweight `file_manager` slot during Phase 4 while building a custom stripped Yazi-inspired Rust TUI file manager (`components/tycho-files`: `ratatui` + Kitty Graphics previews, dropping Lua plugins, `ya`, DDS, and non-Linux shims) in Phase 5.
- **D11 — Dual `tycho-control` Settings UI & `.rocket/` Containment Hierarchy:** Provide full settings (Display/VRR, Audio, Power Profiles, Input, Network/VPN/BT, Sharing/SMB/Firewall, Slots) in **both** the GTK 4 settings app (`sway-settings` port, zero animations) and the `ratatui` Control Deck TUI with quick-access controls from `bar`; register all replaceable components (`network`, `sharing`, `tycho-files`) under `components/<id>/` and adopt `parent_id = "desktop"` + matching `kind = "contains"` edges in `.rocket/project.toml`.
- **D12 — Post-Stable Late Queue (Custom Terminal & Custom Browser):** Queue a custom Rust terminal built on `alacritty_terminal` (Alacritty speed + native Kitty Graphics Protocol) and a custom lightweight browser in Phase 6 after the core DE is established and stable.

---

## 3. Compositor Scope (`tycho-compositor`, Rust + `smithay`)

### In Scope (Core Responsibilities)
- **Display & Output Management:** DRM/KMS modesetting, multi-output configuration, scaling/DPI, and frame pacing (plus nested `winit`/headless backend for local development and automated testing).
- **Unified Input & Seat Routing:** `libinput` + `libseat` handling, keyboard/pointer focus, and virtual input/seat abstractions (`zwp_virtual_keyboard_v1`, virtual pointer, virtual touch injection) routed through the exact same input pipeline as physical hardware.
- **Wayland Protocol & Surface State:** Core Wayland surface lifecycle, `xdg-shell`, `wlr-layer-shell`, subsurfaces, damage tracking, clipboard/data device (`wl_data_device`, `data-control`), session lock (`ext-session-lock-v1`), idle notification (`ext-idle-notify-v1`), and optional `XWayland` integration.
- **Layout Integration (`tycho-tiler`):** Delegates workspace tiling (Slippery Tiles) and floating modifier-snap / `EdgeBond` calculations (Sticky Tiles) to `tycho-tiler` and commits resulting geometry immediately (instant snaps, zero animations).
- **Clean Integration Hooks:** Lightweight Unix-socket IPC/event stream (workspace state, focused window, outputs, layout commands, Caps Lock/modifier state for OSD) and zero-copy/SHM frame capture hooks (`zwlr_screencopy_manager_v1` / `ext-image-copy-capture-v1` + `linux-dmabuf-v1`) so external tools and remote-session daemons integrate cleanly without bloating the compositor loop.

### Out of Scope (Strictly Outside the Compositor)
- **Animations & Eye Candy:** No spring curves, slide transitions, blur shaders, or decorative shadows.
- **Media Pipelines & Remote Transport:** No GStreamer pipelines, AV1/H.264/HEVC codecs, WebRTC/RDP/VNC servers, SSH tunnels, or keyring management inside the compositor binary.
- **Shell Widgets & Login Greeter:** Status bar, launcher, notifications, OSD, wallpaper, screen locker UI, and pre-login greeter run strictly as separate processes.

---

## 4. Modular Component Catalog (24 Active Components)

| Component ID | Role | Policy | Toolkit / Stack | IPC / Protocol Boundary | Target Phase |
|---|---|---|---|---|---|
| `desktop` | Umbrella architecture, dependency matrix, RAM/VRAM baseline (`parent_id` root for `.rocket/` containment) | Docs / Meta | Markdown, `rktb` | Spec & contract authority | Phase 0 |
| `tycho-tiler` | Pure-Rust Slippery + Sticky adaptive grid layout engine (`TILER_SPEC.md`) | **Build** | Rust (zero Wayland/Smithay deps) | Direct pure-Rust library crate linked into `tycho-compositor` | Phase 1 |
| `tycho-compositor` | Custom `smithay` Wayland compositor (DRM/KMS, VRR/`wp-tearing-control-v1`, input, protocols, capture, IPC) | **Build** | Rust, `smithay`, DRM/GBM, `libinput` | Wayland, Unix-socket IPC, DMA-BUF | Phase 1–2, 3E |
| `greeter` | Decoupled pre-login greeter (`greetd` + `ReGreet`) | **Integrate** | `greetd` (Rust), `ReGreet` (GTK 4), PAM | `greetd` IPC socket, PAM, Wayland | Phase 3 |
| `session-entry` | Session manager, startup orchestrator, systemd/D-Bus env & startup profiles | **Build/Config** | POSIX/Rust, `systemd --user`, D-Bus | `XDG_RUNTIME_DIR`, `systemd`, compositor IPC | Phase 3 |
| `power-session` | Power/session lifecycle menu (adapted from `sway-power-menu`), hardware keys, and Performance/Balanced/Power-Saver profiles | **Build (Port)** | Rust, GTK 4 (`gtk4-layer-shell`), `systemd-logind` | D-Bus (`logind`/power-profiles), `tycho-compositor` IPC, OSD trigger | Phase 3 |
| `audio-media` | Gaming-tuned audio & video/media session routing (`PipeWire` dynamic clock rates + `WirePlumber` + Bluetooth SPA codecs) | **Integrate/Build** | `pipewire`, `wireplumber`, `libspa-0.2-bluetooth`, Rust (`tycho-audio-ctl`) | PipeWire socket, D-Bus, XDG screencast portal, JSON CLI | Phase 3 |
| `portals-polkit` | XDG Desktop Portals (`xdg-desktop-portal` + `gtk` + capture) & Polkit auth agent | **Integrate** | `xdg-desktop-portal-gtk` (GTK 4), Polkit | D-Bus (`org.freedesktop.portal.*`, Polkit) | Phase 3 |
| `lock-idle` | Screen locker (`ext-session-lock-v1`) & idle/DPMS daemon (`ext-idle-notify-v1`) | **Integrate** | Wayland lock/idle clients, `logind` | `ext-session-lock-v1`, `ext-idle-notify-v1`, D-Bus | Phase 3 |
| `keyring-secrets` | Secret service (`org.freedesktop.secrets`) & SSH agent unlocked via PAM/`greetd` | **Integrate** | `gnome-keyring` / `oo7`, PAM, D-Bus | D-Bus (`org.freedesktop.secrets`), `SSH_AUTH_SOCK` | Phase 3 |
| `clipboard` | Wayland clipboard persistence & history picker | **Integrate** | `wl-clipboard`, `cliphist` (or Rust equiv) | `wlr-data-control-v1` / `ext-data-control-v1` | Phase 3 |
| `display-wallpaper` | Multi-aspect output profiles (including VRR toggles) & background layer surface behind all windows | **Integrate/Config** | Wayland background client (`wlr-layer-shell`) | `wlr-layer-shell` (background layer), compositor IPC | Phase 3 |
| `input-config` | Keyboard layouts (XKB), repeat rate, pointer accel/sensitivity, optional IME | **Config/IPC** | XKB, `libinput` options, optional `fcitx5` | `tycho-control` → `tycho-compositor` config/IPC | Phase 3 |
| `desktop-compat` | `XWayland` DPI/scaling, cursor/GTK/Qt dark-mode portal, fonts, `xdg-mime` defaults (`chromium`, `rio`, `tycho-files`) | **Integrate/Config** | `XWayland` + GLAMOR, XDG MIME, portals | Wayland/X11 bridge, D-Bus settings portal | Phase 3 |
| `screenshot-capture` | Region/window/full-screen screenshots & screen recording | **Integrate** | Wayland capture clients + `clipboard` | `screencopy` / `ext-image-copy-capture`, PipeWire | Phase 3D |
| `removable-media` | Headless USB/external drive automount & safe ejection | **Integrate** | `udisks2` (`udiskie` / `gvfs`) + Polkit | D-Bus (`org.freedesktop.UDisks2`), Polkit | Phase 3D |
| `network` | Replaceable networking & Bluetooth (`systemd-networkd` + `iwd` default, WireGuard `.conf` & OpenVPN `.ovpn` manual/upload ingestion, `bluetui` / `bluez`) | **Build/Integrate** | Rust, `systemd-networkd`, `iwd`, `wg-quick`, `openvpn`, `bluez`/`bluetui`, Polkit | D-Bus, systemd units, Polkit helper, `tycho-control` & `bar` | Phase 4A |
| `sharing` | Replaceable local & remote sharing (`systemd-resolved` mDNS + `wsdd`, `wayvnc` VNC slot, SSH/SFTP + optional FTP, SMB share/permission config, user-confirmed `ufw`) | **Build/Integrate** | Rust, `systemd-resolved`, `wsdd`, `wayvnc`, OpenSSH, `smbd`, `ufw`, Polkit | D-Bus, systemd units, Polkit helper, `tycho-control` | Phase 4A |
| `tycho-control` | Declarative slot registry, config compiler (`user.d/`-preserving), and **dual** settings UI (`ratatui` Control Deck + GTK 4 `sway-settings` port) | **Build (Port)** | Rust, TOML, `ratatui`, GTK 4 | Declarative TOML slot contracts, compositor IPC & CLI | Phase 4B |
| `bar` | Panel / Status Bar: workspaces, clock, `StatusNotifierItem` (SNI) tray, and quick access to Network/`bluetui`, Audio, Power Profiles, and `btop` | **Build/Integrate** | GTK 4 (slot-swappable; eval Rust UI Phase 5) | `wlr-layer-shell` (top/bottom), compositor IPC, D-Bus SNI | Phase 4B |
| `launcher` | Categorized App Menu + Spotlight App/Command Launcher reading XDG `.desktop` files (adapted from `sway-apps-menu`) | **Build (Port)** | Rust, GTK 4 (`gtk4-layer-shell`; eval Rust UI Phase 5) | `wlr-layer-shell` (top/overlay), XDG `.desktop` spec, Unix toggle socket | Phase 4B |
| `notifications` | Custom GTK 4 notification daemon implementing `org.freedesktop.Notifications` over D-Bus (avoids external daemon repos; zero animations) | **Build** | Rust, GTK 4 (`gtk4-layer-shell`), `zbus` (eval Rust UI Phase 5) | D-Bus (`org.freedesktop.Notifications`), `wlr-layer-shell` | Phase 4B |
| `osd` | Transient On-Screen Display pop-ups for volume, brightness, Caps Lock, and power profiles | **Build/Integrate** | GTK 4 (eval Rust UI Phase 5) | `wlr-layer-shell` (overlay), PipeWire/backlight/IPC | Phase 4B |
| `tui-suite` | Replaceable app & TUI companion slots pinned via `tycho-control` (`terminal`=`rio`, `browser`=Debian `chromium`, `system_monitor`=`btop`, `bluetooth`=`bluetui`, temp `file_manager` → `tycho-files`) | **Integrate (Swappable)** | Declarative slot contracts (`rio`, `chromium`, `btop`, `bluetui`) | `tycho-control` slot contracts & `desktop-compat` MIME | Phase 4B |
| `tycho-files` | Custom stripped Yazi-inspired pure-Rust TUI file manager (async indexing, Miller columns, bulk ops, `udisks2` mounts, Kitty Graphics previews; zero Lua/DDS bloat) | **Build** | Rust, `ratatui`, Kitty Graphics Protocol | POSIX FS, `udisks2`, `tycho-control` `file_manager` slot | Phase 5A |

*(Note: `desktop` is the umbrella parent node; the 24 functional components above plus `desktop` yield 25 `.rocket/` nodes total once `network`, `sharing`, and `tycho-files` are scaffolded in Phase 3D. CUPS printing and SANE scanning remain explicitly out of base DE scope.)*

### Retired Components (Archived / Removed from Active Scope)
- **`river-adapter`:** Replaced by `tycho-compositor` (`smithay`) per D1.
- **`cosmic-adapter`:** Retired per D1.
- **`panel-host`:** Retired per D2 (shell chrome pivots to GTK 4 first, evaluating pure-Rust UI toolkits later).
- **`system-tray`:** Folded into `bar` (D-Bus `StatusNotifierItem` / `StatusNotifierWatcher` is a first-class feature of `bar`) per D4.
- **Spikes S1 (`TASK-0026`) & S4 (`TASK-0027`):** Retired along with `river-adapter` and `panel-host`.

---

## 5. Wayland Protocol & Subsystem Checklist

### Core Windowing & Graphics Requirements
- **Display & Graphics:** Kernel Mode Setting (DRM/KMS), GPU driver with GBM (Mesa open-source or NVIDIA ≥ 495) / compatible EGL path, `libpixman`, `libdisplay-info`.
- **Seat & Runtime Environment:** `seatd` or `systemd-logind` (`libseat`), valid `XDG_RUNTIME_DIR` for Wayland/IPC/PipeWire sockets, `libinput` + `libudev`, `libxkbcommon`.
- **Toolkit Compatibility:** Wayland backends for GTK 4, Qt (`qtwayland`), SDL (`SDL_VIDEODRIVER=wayland`), `libdecor` for client-side decorations where needed, plus optional `XWayland` with GLAMOR hardware acceleration for X11-only apps and games.

### Compositor Protocol Matrix (`tycho-compositor`)
| Category | Protocols / Interfaces | Consumer Components | Phase |
|---|---|---|---|
| Core surfaces | `wl_compositor`, `wl_shm`, `wl_subcompositor`, `wl_seat`, `wl_output`, `wl_data_device_manager` | All Wayland clients | Phase 1 |
| Window management | `xdg-shell` (`xdg_wm_base`), `zxdg-decoration-manager-v1` (SSD/CSD policy), `zxdg-output-manager-v1` | All GUI/TUI apps, `tycho-tiler` | Phase 1 |
| Shell layers | `zwlr_layer_shell_v1` (background, bottom, top, overlay + exclusive zones + keyboard interactivity) | `bar`, `launcher`, `notifications`, `osd`, `display-wallpaper` | Phase 1 |
| Scaling & buffers | `wp_viewporter`, `zwp_linux_dmabuf_v1`, `wp_fractional_scale_v1`, `wp_tearing_control_v1` + DRM VRR | HiDPI clients, low-latency games, capture | Phase 1–2, 3E |
| Virtual input / seat | `zwp_virtual_keyboard_v1`, `zwlr_virtual_pointer_manager_v1`, virtual touch injection | Remote-session clients, accessibility, automated tests | Phase 2 |
| Frame / buffer capture | `zwlr_screencopy_manager_v1` and/or `ext-image-copy-capture-v1` + DMA-BUF export | `screenshot-capture`, XDG screencast portal, remote-session tools | Phase 2 |
| Session security & idle | `ext-session-lock-v1`, `ext-idle-notify-v1` | `lock-idle`, `power-session` | Phase 2 |
| Clipboard persistence | `zwlr_data_control_manager_v1` / `ext-data-control-v1` | `clipboard` | Phase 2 |
| Legacy X11 | `XWayland` rootless bridge (optional runtime toggle) | `desktop-compat` (Steam/Proton, X11 apps) | Phase 2 |
| Compositor IPC | Versioned Unix-socket JSON/msgpack event & command stream (`TYCHO_COMPOSITOR_SOCK`) | `tycho-tiler`, `bar`, `osd`, `session-entry`, `tycho-control` | Phase 1–2 |

---

## 6. Per-Component System & Crate Dependency Matrix

| Subsystem | System / Runtime Dependencies | Key Rust Crates / Packages |
|---|---|---|
| **Windowing (Wayland Base)** | `libwayland` (`libwayland-client`, `libwayland-server`, `wayland-scanner`), `wayland-protocols`, `wayland-devel`/`libwayland-dev`, KMS/GBM/EGL drivers, `libseat` (`seatd`/`systemd-logind`), `xwayland` (optional) | `wayland-rs` (`wayland-server`, `wayland-client`, `wayland-protocols`) |
| **Compositor (`tycho-compositor`)** | `libwayland`, `libxkbcommon`, `libinput`, `libudev`, `libseat`, `libgbm`, `libEGL`, `libpixman`, `libdisplay-info`, `xwayland` (optional) | `smithay`, `wayland-rs`, `input`, `drm`, `gbm`, `libseat`, `calloop` |
| **Layout Engine (`tycho-tiler`)** | None (pure Rust; strictly zero Wayland/Smithay/Cosmic deps) | `serde`, `proptest` (dev) |
| **Widgets & Shell Chrome (GTK 4 Track)** | `wayland-client`, `wayland-protocols`, `wayland-cursor`, `wayland-egl`, `fontconfig`, `libiconv`, `libintl`, `shared-mime-info`, `GLib`, `GObject Introspection`, `GdkPixbuf`, `Cairo`, `Pango`, `Graphene`, `libepoxy`, `pkg-config`, optional X11/GStreamer | `gtk4-rs`, `gtk4-layer-shell`, `zbus` (D-Bus), optional `iced`/`egui`/`xilem` in Phase 5 |
| **Login (`greeter`: `greetd` + `ReGreet`)** | `greetd`: `libpam`, `systemd`, `scdoc`; `ReGreet`: `greetd`, GTK 4, GLib2, Cairo, Pango, GdkPixbuf, D-Bus, AccountsService, Wayland compositor, Glycin, GStreamer, `gettext` | `greetd`, `regreet` (upstream Rust packages) |
| **Audio & Media (`audio-media`)** | `pipewire`, `wireplumber`, `pipewire-pulse`, `pipewire-alsa`, `libspa-0.2-bluetooth` | `tycho-audio-ctl` (Rust CLI over `wpctl` JSON contract) |
| **Networking & Bluetooth (`network`)** | `systemd-networkd`, `iwd`, `wireguard-tools` (`wg-quick`), `openvpn`, `bluez`, `bluetui`, `polkit` | Rust (`serde`, `toml`, `zbus` / systemd unit & Polkit helper) |
| **Sharing & Remote (`sharing`)** | `systemd-resolved` (mDNS), `wsdd`, `wayvnc`, `openssh-server` (SSH/SFTP), optional `vsftpd`, `samba` (`smbd`), `ufw`, `polkit` | Rust (`serde`, `toml`, declarative share config & confirmed `ufw`/Polkit helper) |
| **File Manager (`tycho-files`)** | `udisks2` (via `removable-media`), Kitty Graphics Protocol terminal (`rio`) | Rust (`ratatui`, `crossterm`, async filesystem & Kitty graphics encoder) |
| **Default App Slots (`tui-suite` / `desktop-compat`)** | `rio` (`terminal`), Debian `chromium` (`browser`), `btop` (`system_monitor`), `bluetui` (`bluetooth`), temporary `file_manager` until `tycho-files` | Configured declaratively via `tycho-control` slots & `tycho-mimeapps.list` |
| **Portals, Polkit & Keyring** | `xdg-desktop-portal`, `xdg-desktop-portal-gtk` (GTK 4), `polkit`, `gnome-keyring` or `oo7`, `dbus-broker`/`dbus` | `zbus` where custom bindings are needed |
| **Lock, Idle, Clipboard & Capture** | `ext-session-lock-v1` locker, `ext-idle-notify-v1` idle daemon, `wl-clipboard` + history store, `grim`/`slurp` or capture client, `udisks2` | Upstream Wayland utilities or small Rust wrappers |
| **Control Deck (`tycho-control`)** | None beyond standard POSIX / TOML config paths (plus GTK 4 stack if `sway-settings` GUI frontend is enabled) | `serde`, `toml`, `ratatui`/`crossterm` (and/or `gtk4-rs`) |

### 6.1 Existing `sway-tools` Adoption & Adaptation Map (`~/.local/src/sway-tools`)

The existing Rust utilities in `~/.local/src/sway-tools` currently target **GTK 3** (`gtk = "0.18"`, `gtk-layer-shell = "0.8.2"`) and `swayipc = "4.0.0"`. Importing them into isolated Project-Tycho components requires the following bounded adaptations:

| Existing Binary / Module | Target Tycho Component | Required Adaptation |
|---|---|---|
| `sway-apps-menu` (default categorized App Menu + `--spotlight` App/Action/Run Launcher) + `desktop.rs`, `spotlight.rs`, `instance.rs`, `exec.rs`, `theme.rs` | `components/launcher` | Port `gtk` 0.18 + `gtk-layer-shell` → `gtk4` + `gtk4-layer-shell`; replace `OnlyShowIn`/`NotShowIn` Sway check in `desktop.rs` with `$XDG_CURRENT_DESKTOP` (`Tycho`); replace hardcoded home paths, `foot`, `swaymsg`, `waybar`, `PINNED_IDS`, and footer buttons with `tycho-control` slot/config lookup; preserve existing unit tests (`desktop`, `spotlight`) and Unix-socket toggle (`instance.rs`). |
| `sway-power-menu` + `instance.rs`, `exec.rs`, `theme.rs` | `components/power-session` | Port GTK 3 → GTK 4 (`gtk4-layer-shell`); replace `swaymsg exit` with `tycho-compositor` IPC session exit; route Lock and optional full-screen power menu through `tycho-control` slots (`lock-idle`, `power-session`); remove hardcoded home paths. |
| `sway-settings` (Display/Wallpaper, Appearance, Idle/Lock, Audio/BT, Network, Compositor pages) | `components/tycho-control` *(optional GTK 4 frontend)* | Port GTK 3 → GTK 4; remove `StackTransitionType::Crossfade` animation (zero-animations policy); replace `swaymsg -t get_outputs` / `swaymsg reload` / `sway-autotiling` / `waybar` with `tycho-compositor` IPC and `tycho-control` declarative config compiler (`user.d/`-preserving); replace `pactl` with `audio-media` (`PipeWire`/`WirePlumber`) contract. |
| `sway-autotiling` | **Dropped** | Superseded by `tycho-tiler` (Slippery + Sticky adaptive grid engine). |

---

## 7. `.rocket/` & `.tracker/` Alignment Plan (Staged in Phase 0)

To bring `.rocket/` and `.tracker/` into sync with D1–D5 (without hand-editing `.tracker/`):
1. **Add new `.rocket/components/*.toml` + `components/<id>/nebulous.component.toml`:**
   - `tycho-compositor` (Phase 1–2)
   - `greeter` (Phase 3)
   - `audio-media` (Phase 3)
   - `notifications` and `osd` (splitting existing `osd-notifications`, Phase 4)
2. **Update existing `.rocket/components/*.toml` & `.rocket/project.toml` connections:**
   - `bar`: absorb `StatusNotifierItem` (SNI) tray requirement; update tech stack from Phase 3 `panel-host`/`ratatui` to GTK 4 (slot-swappable via `tycho-control`).
   - `launcher`: update to `.desktop` launcher + GTK 4 first track.
   - `tycho-tiler`: update description to remove animation expectations and connect directly to `tycho-compositor`.
   - `session-entry`: clarify handoff from `greeter` (`greetd` + `ReGreet`) and connection to `tycho-compositor` + `audio-media`.
   - `portals-polkit`, `lock-idle`, `keyring-secrets`, `clipboard`, `display-wallpaper`, `desktop-compat`, `input-config`, `screenshot-capture`, `removable-media`, `power-session`, `tycho-control`, `tui-suite`: update descriptions/edges to reference `tycho-compositor` and GTK 4 / PipeWire interfaces.
3. **Retire obsolete components & tasks cleanly via `rktb` + `neb`:**
   - Remove/archive `river-adapter`, `cosmic-adapter`, `panel-host`, `system-tray`, and combined `osd-notifications`.
   - Close or supersede obsolete `neb` items (`TASK-0026` Spike S1, `TASK-0027` Spike S4, `river-adapter`/`cosmic-adapter`/`panel-host`/`system-tray` tasks) and push new features/tasks via `rktb push` / `neb`.

---

## 8. Key Risks & Architectural Guardrails

1. **Smithay Compositor Complexity:** Writing a production DRM/KMS + multi-protocol Wayland compositor is the highest-risk engineering effort in the project. **Guardrail:** Keep Phase 1 minimal (single-output + nested `winit` test harness, core `xdg-shell` + `layer-shell` + `tycho-tiler` instant snaps) before layering virtual input, DMA-BUF capture, lock/idle, and XWayland in Phase 2; flag `Carbon` model escalation for complex Smithay/DRM steps.
2. **Rust UI Graph Friction:** Avoid fighting borrow-checker gymnastics over mutable UI widget trees inside custom Rust UI code. **Guardrail:** Use GTK 4 where proven, isolate shell widgets into separate processes over IPC/D-Bus, and only adopt `iced`/`egui`/`xilem` where clean Elm-style/immediate-mode state pays off.
3. **Retrofitting Multi-Output & Remote Protocols Late:** Hardcoding single-monitor or physical-only input assumptions creates deep refactors later. **Guardrail:** Model multi-output state, virtual input/seat injection, and frame/DMA-BUF capture interfaces in `tycho-compositor` from Phases 1–2.
4. **Screencast Portal Integration With Custom Compositor:** `xdg-desktop-portal-gtk` covers file pickers, settings, and app chooser, but **not** Wayland screencast/screenshot capture. **Guardrail:** Decide explicitly in Phase 2/3 whether `tycho-compositor` pairs with `xdg-desktop-portal-wlr` (via `zwlr_screencopy_manager_v1`) or implements a lightweight `tycho` screencast portal backend over `ext-image-copy-capture-v1` + PipeWire.
5. **Component Isolation vs. Layout Latency:** `tycho-compositor` links `tycho-tiler` directly as a pure-Rust library crate (`path = "../tycho-tiler"`, zero root Cargo workspace) for zero-serialization instant-snap geometry, while keeping `tycho-tiler` strictly free of Wayland/Smithay dependencies and keeping all shell/plumbing components process-isolated over Wayland, D-Bus, and Unix-socket IPC (`AGENTS.md`).
