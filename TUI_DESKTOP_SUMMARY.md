# TUI Desktop: Concept Summary (Historical / Companion Context)

Status: **Partially superseded by `docs/DE_ARCHITECTURE.md`** (Project-Tycho pivoted to a custom `smithay` compositor `tycho-compositor`, GTK 4 first shell chrome with later pure-Rust UI evaluation, decoupled `greetd`+`ReGreet`, and `PipeWire`+`WirePlumber`; `river-adapter`, `cosmic-adapter`, and `panel-host` are retired). The keyboard/mouse-first principles, feature budget, `tycho-control` slot registry, and optional `tui-suite` companion tools remain active.

## 1. What it is

A light, keyboard- and mouse-driven desktop where everyday tasks run as terminal (TUI) applications on top of a Wayland compositor. The compositor stays underneath, so graphical apps and games still launch normally when needed.

## 2. Why build it

- **Interface fatigue.** Modern desktops ship features nobody asked for. This is a light, functional, friendly baseline.
- **Aesthetics.** A retro/modern fusion. TUIs look good and are very customizable within a minimal design.
- **Side benefit: resources.** Less RAM and VRAM used at idle. On a 16 GB VRAM / 32 GB RAM machine the earlier estimate (about 1.7 GB VRAM, 2.7 GB RAM) would be roughly 10% and 8%. Those figures are estimates and must be measured before anyone relies on them.

## 3. Principles

1. **Integrate before inventing.** Build only what has no existing tool in the niche.
2. **Feature budget.** Anything not on a short written list does not ship.
3. **Every component stands alone.** Each piece works without the rest, on any compatible compositor.
4. **Keyboard and mouse parity** for every widget.
5. **No surprises.** Nothing goes fullscreen unless the user toggles it or the app asks (movies, games). Startup apps land where the user configured them.
6. **Side-by-side install.** Runs as its own session next to the existing desktop.

## 4. Components

Concrete default tools inside `tui-suite` and off-the-shelf Phase 1–2 shell slots are intentionally **kept unpinned at the architecture level**—only **slot roles and interface contracts** are fixed here, and specific default packages/binaries are selected per component during Rocket Bench staging.

| Component | Plan |
|---|---|
| **Tiler** (`tycho-tiler`: Slippery Tiles tiled workspace with adaptive multi-aspect lattices + Sticky Tiles floating snap & optional edge-bonded resize, startup layout) | **Build.** Standalone pure-Rust crate, zero Wayland/Smithay/Cosmic dependencies, swappable compositor adapters. Spec: `TILER_SPEC.md`. |
| **Control Deck & Slot Registry** (`tycho-control`: declarative slot map, zero-dotfile `ratatui` settings TUI + config compiler with `user.d/` overrides) | **Build.** Standalone component managing off-the-shelf Phase 1–2 slots (`bar`, `launcher`, `notifications`, `terminal`, `wallpaper`, `greeter`, `tui-suite`) and cleanly swapping in custom Phase 3 Tycho components as they mature. |
| **TUI panel host** (`panel-host`: renders TUIs as layer-shell surfaces for the bar, launcher, popovers, notifications) | **Build (Phase 3, gated by spike).** The riskiest piece and the one that makes this a native TUI desktop. Needs its own scope doc and rendering spike before committing. |
| Bar, launcher, OSD, notifications | **Off-the-shelf slots first (Phase 1–2), thin `ratatui` apps on `panel-host` later (Phase 3).** Swapped cleanly via `tycho-control` slot contracts. |
| Terminal, file manager, audio, network, Bluetooth, system monitor, editor, git, media, browsers (`tui-suite`) | **Integrate via unpinned slot contracts.** Off-the-shelf TUI/minimal tools are selected per component in Rocket Bench staging (prior candidates such as `foot --server`, `Yazi`, `wiremix`/`ncpamixer`, `impala`/`nmtui`, `bluetui`, `bottom`, `Neovim`/`Helix`, `Lazygit`, `mpv`, `Chawan`, and `qutebrowser` serve as non-binding reference examples). |
| Compositor | **Provisional Phase 1 default: `river` (`river-adapter`), gated by a tiler-requirements protocol spike.** `cosmic-comp` and other compositors remain optional adapters (COSMIC is no longer assumed as the primary base due to `amd64`-only packaging, `cosmic-greeter` friction, RDP issues, and weight). `tycho-tiler` keeps the compositor swappable. |
| Game hub and VRAM governor | **Optional, later (Phase 4).** Compositor-agnostic, out of the base desktop core. |
| Custom terminal and shell | **Separate future project.** See section 6. |

## 5. Phasing

0. **Measure & Spike.** Baseline RAM and VRAM on real hardware; run the **Compositor & Tiler Protocol Spike** (verifying `river 0.3`/`0.4` vs. alternatives against Slippery + Sticky requirements) and stage components in Rocket Bench (`rktb`) → Nebulous (`neb`) → Orrery.
1. **Tiler crate (`tycho-tiler`)** with property/unit tests, plus the validated Phase 1 compositor adapter (`river-adapter` candidate).
2. **Session entry, `tycho-control` slot registry/deck, and unpinned off-the-shelf `tui-suite` / shell slots** (providing a complete daily-driver desktop consumable by NovOS on `amd64` and `arm64`).
3. **Panel host spike & build**, then swap `bar`, `launcher`, and `osd-notifications` slots to thin `ratatui` apps on `panel-host`.
4. **Optional modules:** VRAM/LLM governor and game hub.

## 6. Deferred: terminal and shell

Personal project, out of scope for the desktop. Goal: combine what the user likes about Alacritty (speed), Ghostty (design) and fish (predictive ghost text, but not POSIX). Before building anything, check whether existing shells (zsh with autosuggestions, bash with ble.sh) already cover the ghost-text need. The renderer core would be reusable by the panel host.

## 7. Corrections to the earlier proposal

- **"0 MB VRAM" for TUI windows is misleading.** A GPU compositor uploads shared-memory buffers as textures, so the cost moves into the compositor. It is small (bounded by screen area) but not zero.
- **"Headless" Steam launching still starts the full Steam client** and its web helper. Only the game hub's UI is lightweight.
- **Runtime font resizing in foot via IPC** is likely not available. Per-tile scaling needs another approach.
- **Rendering ratatui into layer-shell surfaces is a real component,** not a footnote. It is the panel host.
- **The measured table has no method.** Treat every figure as an estimate.
- **The custom Phase 2 terminal and the cosmic-comp fork** are dropped from the core plan. The tiler is the portable replacement for the fork.

## 8. Risks

- Panel host scope. A mini terminal renderer is a large piece of work.
- Maintaining a compositor adapter against upstream changes.
- Scope creep. The feature budget is the defence.
- The resource gain may turn out smaller than estimated. The project is justified by design and simplicity first, so this is acceptable, but measure it.

## 9. Open decisions

1. **Compositor base (Provisional — gated by protocol spike):** `river` (`river-adapter`) is the working Phase 1 primary default candidate across `amd64` and `arm64`, pending an explicit compositor/tiler requirements spike (`river 0.3` vs. `river 0.4` WM protocol vs. alternatives). `cosmic-comp` is downgraded from primary base to an optional secondary adapter pending dependency/compatibility review (due to `amd64`-only Debian packaging, `cosmic-greeter` friction, RDP issues, and desktop weight).
2. **Panel host rendering (Deferred to spike):** Staged as a placeholder with an explicit architecture spike before committing to a custom VT/cell-grid renderer, to avoid maintenance debt if a custom terminal is never built.
3. **Project, umbrella & OS consumer structure (Resolved):** Hybrid model—`Project-Tycho` (`tycho-*`) is the desktop umbrella repo holding independent, non-workspace component packages under `components/` (zero shared internal crate coupling; versioned IPC/config contracts so any piece can be swapped or extracted). `NovOS` remains a separate OS/ISO distribution repo consuming Project Tycho releases declaratively (see [`NovOS/docs/NOVOS_PIVOT_SPEC.md`](../NovOS/docs/NOVOS_PIVOT_SPEC.md)).
4. **Control Deck & unpinned slots (Resolved):** Add a standalone `tycho-control` component (declarative slot registry + zero-dotfile `ratatui` Control Deck) to configure Phase 1–2 off-the-shelf slots and swap in Phase 3 `panel-host` components cleanly. Concrete default tools inside `tui-suite` and off-the-shelf shell slots remain intentionally unpinned until per-component Rocket Bench staging.
5. **Workflow & plumbing (Resolved):** Compartmentalized planning and execution follow **Rocket Bench (`rktb`) → Nebulous (`neb`) → Orrery**. Core desktop plumbing (`portals-polkit`, `lock-idle`, `clipboard`, `display-wallpaper`) stays staged in `.rocket/components/` alongside the core components.
