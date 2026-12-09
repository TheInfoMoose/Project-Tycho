# Phase 5A Pure-Rust UI Evaluation Report (`TASK-0148`, `TASK-0149`, `D2`)

This report records offline empirical measurements comparing the default GTK 4 backend (`gtk4-ui`) against the opt-in pure-Rust `smithay-client-toolkit` + `tiny-skia` backend (`rust-ui`) in `components/osd` (`tycho-osd`), followed by a comparative engineering assessment of `GTK 4`, `sctk + tiny-skia`, `iced`, `egui`, and `xilem` across Project-Tycho's shell slots. Results inform Phase 5B and Phase 6 UI decisions under architectural decision **D2** (`docs/DE_ARCHITECTURE.md`).

## Scope & Methodology

- **Host architecture:** `x86_64` Linux (`uname -m`)
- **Rust toolchain:** `rustc 1.100.1 (20ddd0171 2026-11-25)` / `cargo 1.100.1 (3acc79c0c 2026-11-05)`
- **Subject crate:** `components/osd` (`tycho-osd` v0.1.0), built in `--release --locked` profile under two mutually exclusive feature sets:
  - `gtk4-ui` (default): `gtk4 = "0.9"`, `gtk4-layer-shell = "0.5"`
  - `rust-ui` (opt-in): `smithay-client-toolkit = "0.19"` (`default-features = false`), `wayland-client = "0.31"`, `tiny-skia = "0.12"` (`default-features = false`, `features = ["std", "simd"]`)
- **Exact commands run (from `components/osd/`):**
  ```bash
  # Default GTK 4 release build
  cargo build --release --locked
  stat -c%s <target>/release/tycho-osd
  ldd <target>/release/tycho-osd

  # Opt-in pure-Rust release build
  cargo build --release --locked --no-default-features --features rust-ui
  stat -c%s <target>/release/tycho-osd
  ldd <target>/release/tycho-osd

  # Cold --dry-run peak RSS (VmHWM via fork + execv + wait4 rusage.ru_maxrss)
  tycho-osd --dry-run --once '{"version":1,"event":{"kind":"volume","volume_pct":75,"muted":false}}'

  # Pure-Rust software rasterization benchmark (200 frames at 240x64 and 320x64)
  tycho-osd --config <width_240.toml> --benchmark-frames 200 \
    --once '{"version":1,"event":{"kind":"volume","volume_pct":75,"muted":false}}'
  tycho-osd --config <width_320.toml> --benchmark-frames 200 \
    --once '{"version":1,"event":{"kind":"volume","volume_pct":75,"muted":false}}'
  ```
- **Peak RSS (`VmHWM`) measurement note:** Cold `--dry-run` peak RSS was captured using a minimal compiled C `fork`/`execv`/`wait4` harness (`/bin/true` baseline `1,280 KiB`) so parent-process RSS does not pollute `ru_maxrss`.
- **Offline vs. live Wayland boundary:** All measurements below are **offline headless measurements**. In `--dry-run` mode, neither backend connects to a Wayland compositor or initializes an EGL/Vulkan/GSK GPU context. Live Wayland `zwlr_layer_shell_v1` surface mapping, live daemon idle RSS after `gtk4::init()` vs. `wl_shm` buffer commit, and GPU VRAM delta under a running `tycho-compositor` session require interactive hardware/VM verification in Phase 5B (`TASK-0022`).

## Empirical Measurements (tycho-osd: gtk4-ui vs. rust-ui)

### Build, Linking & Cold Peak RSS Comparison

| Metric | `gtk4-ui` (Default) | `rust-ui` (`sctk` + `tiny-skia`) | Delta (`rust-ui` vs. `gtk4-ui`) |
|---|---|---|---|
| Release binary size | `1,413,048` bytes (`1.35 MiB`) | `2,483,968` bytes (`2.37 MiB`) | `+1,070,920` bytes (`+1.02 MiB` / `+75.8%`) |
| `ldd` total entries | `71` (`69` resolved `.so` + `vdso` + `ld-linux`) | `5` (`3` resolved `.so` + `vdso` + `ld-linux`) | `-66` entries (`-93.0%`) |
| Key dynamic libraries | `libgtk-4.so.1`, `libgtk4-layer-shell.so.0`, `libglib-2.0.so.0`, `libgobject-2.0.so.0`, `libgio-2.0.so.0`, `libcairo.so.2`, `libpango-1.0.so.0`, `libpangocairo-1.0.so.0`, `libharfbuzz.so.0`, `libgdk_pixbuf-2.0.so.0`, `libgraphene-1.0.so.0`, `libepoxy.so.0`, `libvulkan.so.1`, `libwayland-client.so.0`, `libwayland-egl.so.1`, `libX11.so.6` | `libc.so.6`, `libm.so.6`, `libgcc_s.so.1` | Zero C UI, Wayland-C, GLib/GTK, Cairo/Pango, X11, EGL, or Vulkan `.so` deps |
| Cold `--dry-run` `VmHWM` | `13,556 KiB` (`13.24 MiB`) | `3,120 KiB` (`3.05 MiB`) | `-10,436 KiB` (`-10.19 MiB` / `-77.0%`) |
| Offline CPU rasterization (`--benchmark-frames 200`) | N/A (deferred to GTK 4/GSK runtime) | `37.39 µs/frame` (`240x64`), `43.58 µs/frame` (`320x64`) | Sub-50 µs CPU-only SHM rasterization; zero GPU context |

### `rust-ui` Software Rasterization Benchmark (`--benchmark-frames 200`)

Measured against sample event `{"version":1,"event":{"kind":"volume","volume_pct":75,"muted":false}}` (ARGB8888 `wl_shm` pixel buffer):

| Surface Size | Pixel Buffer (`pixel_bytes`) | Frames | Total Time (`total_us`) | Avg Latency (`avg_us_per_frame`) |
|---|---|---|---|---|
| `240x64` | `61,440` bytes (`60.0 KiB`) | `200` | `7,478 µs` (`7.48 ms`) | `37.39 µs` (`0.037 ms`) |
| `320x64` | `81,920` bytes (`80.0 KiB`) | `200` | `8,715 µs` (`8.72 ms`) | `43.58 µs` (`0.044 ms`) |

### Key Empirical Takeaways

1. **Dynamic-loader RSS floor:** Even without calling `gtk4::init()` or allocating a GPU surface, linking the GTK 4 stack (`71` `ldd` entries) imposes a `13.24 MiB` `VmHWM` floor versus `3.05 MiB` for `rust-ui` (`-77.0%`). Under a live Wayland session, GTK 4 additionally opens a GSK GL/Vulkan context (consuming GPU VRAM and extra RSS), whereas `rust-ui` commits a single `60–80 KiB` `wl_shm` buffer directly to `tycho-compositor` with **0 MiB GPU VRAM** allocated by the client.
2. **Disk vs. memory trade-off:** Static Rust dependencies add `+1.02 MiB` to the `rust-ui` ELF binary (`2.37 MiB` vs. `1.35 MiB`), which is negligible relative to the `-10.19 MiB` cold RSS savings and elimination of 66 dynamic library dependencies.
3. **Instant-snap latency:** At `37.39–43.58 µs` per frame on CPU, `tiny-skia` software rasterization is over two orders of magnitude faster than a single `16.6 ms` (`60 Hz`) or `6.9 ms` (`144 Hz`) refresh interval, matching Project-Tycho's zero-animation instant-snap policy without GPU initialization latency.

## Toolkit Evaluation Matrix (GTK 4 vs. sctk+tiny-skia vs. iced vs. egui vs. xilem)

| Criterion | **GTK 4** (`gtk4-rs` + `gtk4-layer-shell`) | **`sctk` + `tiny-skia`** (`rust-ui` prototype) | **`iced`** (Elm-style / `libcosmic` lineage) | **`egui`** (Immediate-mode) | **`xilem`** (Reactive / `vello` + `masonry`) |
|---|---|---|---|---|---|
| **Wayland `zwlr_layer_shell_v1` maturity** | **Mature:** `gtk4-layer-shell` is production-proven across Wayland desktops with full anchor, exclusive zone, and keyboard interactivity support. | **Direct & mature:** Native `smithay-client-toolkit` `wlr_layer` protocol support; full low-level control over configure/commit lifecycles. | **Moderate:** Requires community/forked `iced_layershell` or `libcosmic` fork; upstream `winit` does not natively expose `zwlr_layer_shell_v1`. | **Low:** `eframe`/`winit` lacks native `zwlr_layer_shell_v1` support; requires custom `sctk` + `wgpu`/`glow` host glue. | **Experimental:** `winit`-backed shell; no first-class `zwlr_layer_shell_v1` integration yet. |
| **Idle RAM / VRAM & GPU context cost** | **Moderate-High:** `13.24 MiB` cold floor (`71` `.so` libs); live session adds GSK OpenGL/Vulkan context VRAM per process unless `GSK_RENDERER=cairo`. | **Minimal:** `3.05 MiB` cold floor (`5` `ldd` entries); `wl_shm` CPU rasterization uses **0 MiB client GPU VRAM** and `60–80 KiB` buffer. | **High per-process:** `wgpu` backend initializes a GPU device/swapchain per shell process (notable VRAM overhead across 4–5 isolated daemons); `tiny-skia` software fallback exists but still carries heavy runtime deps. | **High per-process:** `wgpu`/`glow` GPU context per daemon; immediate-mode redraw model is awkward for idle-zero-CPU desktop daemons without careful repaint gating. | **Moderate-High:** `vello` compute-shader renderer requires Vulkan/WebGPU (`wgpu`) per process; CPU fallback (`vello_cpu`) is still maturing. |
| **Font, HiDPI, IME & accessibility (AT-SPI)** | **Complete:** Pango/HarfBuzz complex script shaping, system Fontconfig fallback, fractional scaling, `fcitx5`/IBus IME, and AT-SPI accessibility out of the box. | **Minimal (manual):** Built-in 5x7 ASCII bitmap font in `tycho-osd` has zero Unicode/CJK/RTL, no IME, no AT-SPI, and requires manual integer/fractional buffer scaling. | **Good (partial a11y/IME):** `cosmic-text` provides strong font shaping and HiDPI; IME and `accesskit` integration continue to improve. | **Limited:** Basic font shaping (`ab_glyph`), weak complex-script/RTL support, limited Wayland IME; `accesskit` available but desktop-chrome ergonomics lag GTK 4. | **Promising (early):** `parley` + `accesskit` are architecturally sound, but Wayland IME and fractional HiDPI edge cases remain under active churn. |
| **Dependency & offline-cache footprint** | **System-shared:** Reuses Debian/OS GTK 4 libs already required by `ReGreet` and `xdg-desktop-portal-gtk`; fast incremental Rust builds. | **Lean & offline-ready:** Built cleanly offline in this environment with zero C UI dependencies (`sctk`, `wayland-client`, `tiny-skia`). | **Heavy (not offline-cached):** Large crate graph (`wgpu`, `naga`, `cosmic-text`, `iced_*`); **not pre-cached offline** in this environment. | **Heavy (not offline-cached):** `egui`/`eframe`/`wgpu` graph is **not pre-cached offline** in this environment. | **Heavy & fast-moving (not offline-cached):** `xilem`/`masonry`/`vello`/`parley` ecosystem is **not pre-cached offline** and lacks stable semver releases. |
| **Borrow-checker & maintenance risk (`DE_ARCHITECTURE.md` §8.2)** | **Low-Moderate:** `glib` reference-counted handles avoid Rust borrow-checker widget-tree fights, at the cost of `glib::clone!` boilerplate and C FFI safety boundaries. | **Low (for stateless pills), High (for full apps):** Trivially clean for single-surface stateless overlays (`osd`), but writing interactive layout/focus/input widgets from scratch does not scale to `launcher` or `tycho-control`. | **Low (Elm TEA):** Pure `Message` + `update` + `view` avoids mutable widget-tree borrow fights, but `iced` major-version API churn and `layer-shell` fork maintenance add upgrade risk. | **Low (immediate mode):** Zero retained widget-tree lifetime friction, but poorly suited to OS-native text input, focus navigation, and idle-zero-CPU shell chrome. | **Moderate-High (API churn):** Functional reactive architecture cleanly solves Rust ownership, but pre-1.0 breaking API churn is too high for a stable v1.0 desktop baseline. |

## Per-Slot Recommendation (Phase 5B / Phase 6)

Retain **GTK 4** as Project-Tycho's default interactive shell toolkit for v1.0 (preserving **D2** and avoiding redundant GPU contexts across process-isolated daemons), while keeping **`rust-ui` (`sctk` + `tiny-skia`)** as an opt-in low-footprint backend for non-interactive `osd` pending live Phase 5B hardware verification.

| Shell Slot | Recommendation (Phase 5B / v1.0) | Rationale |
|---|---|---|
| **`osd` (`tycho-osd`)** | **GO (Opt-in `rust-ui`, default `gtk4-ui` until Phase 5B live sign-off)** | Non-interactive, stateless overlay pill with bounded ASCII/numeric presentation. Measured `-77.0%` cold RSS (`3.05 MiB` vs. `13.24 MiB`), `-66` dynamic libs, zero GPU VRAM, and `37–44 µs/frame` rasterization. Candidate to flip default to `rust-ui` in Phase 5B/6 after live `tycho-compositor` hardware testing (`TASK-0022`) and optional HiDPI buffer-scale verification. |
| **`bar`** | **NO-GO for migration — Keep GTK 4** | Needs multi-widget layout, `StatusNotifierItem` (SNI) icon/menu rendering, HiDPI font shaping, and quick-access popovers. `sctk + tiny-skia` would require building a custom widget/text/menu toolkit; `iced`/`egui`/`xilem` add per-process `wgpu` VRAM overhead and lack upstream `zwlr_layer_shell_v1` stability. |
| **`launcher`** | **NO-GO for migration — Keep GTK 4** | Interactive keyboard-driven search requires full Unicode/IME input (`fcitx5`), XDG icon theme loading, accessible list navigation, and `gtk4-layer-shell` exclusive keyboard grab. GTK 4 already delivers instant-snap behavior with zero animations. |
| **`notifications`** | **NO-GO for migration — Keep GTK 4** | Arbitrary third-party `org.freedesktop.Notifications` payloads contain arbitrary Unicode/RTL/emoji text, markup, action buttons, and app icons—areas where Pango/HarfBuzz and `gdk-pixbuf` are essential and `sctk + tiny-skia` would regress fidelity. |
| **`tycho-control`** | **NO-GO for migration — Keep dual `ratatui` TUI + GTK 4 GUI** | Complex multi-page forms (Display/VRR, Audio, Network/VPN, Sharing/SMB, Slots) benefit from mature GTK 4 form widgets alongside the zero-GPU `ratatui` Control Deck TUI. |

### Concrete Triggers to Revisit `iced` or `xilem` Post-v1.0

Re-evaluating a pure-Rust interactive toolkit for `bar`, `launcher`, `notifications`, or `tycho-control` is justified only if **all** of the following hold post-v1.0:

1. **First-class `zwlr_layer_shell_v1` support:** Upstream `iced` or `xilem`/`winit` ships maintained, non-forked `zwlr_layer_shell_v1` support (anchors, exclusive zones, keyboard interactivity, fractional scaling).
2. **Low-VRAM software/shared rendering:** A lightweight CPU/SHM or shared-renderer path keeps per-daemon idle RSS `≤ 15 MiB` and client GPU VRAM `≤ 4 MiB` under live `tycho-compositor` captures (`TASK-0022`), avoiding a separate `wgpu` swapchain per shell process.
3. **Full desktop input & text parity:** Production-ready Wayland IME (`zwp_text_input_v3`), system Fontconfig + complex script shaping, and AT-SPI accessibility (`accesskit`) without regressions versus GTK 4.
4. **Stable API & offline-packable dependency graph:** Stable semver releases packaged cleanly for Debian/`NovOS` offline builds (`amd64` + `arm64`).
