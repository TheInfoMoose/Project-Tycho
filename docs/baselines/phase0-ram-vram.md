# Phase 0 RAM & VRAM Baseline (TASK-0022)

This report tracks reproducible idle RAM and GPU VRAM measurements comparing a stock COSMIC desktop session against a lean Wayland tiling session (with Steam closed and open) on target `amd64` and `arm64` Linux hardware. Measurements establish an empirical baseline before Phase 1–4 implementation of `tycho-compositor` and GTK 4 shell chrome.

## 1. Test Matrix

| Profile | Arch | Session | RAM Used (MiB) | Swap Used (MiB) | VRAM Used (MiB) | Top Compositor/Shell RSS | Notes |
|---|---|---|---|---|---|---|---|
| `cosmic-steam-closed` | `x86_64` | `COSMIC (wayland-1)` | 9483 | 0 | 856 | `cosmic-comp: 356 MiB` | `kernel 7.2.15-76070215-generic`; `2026-12-09T11:54:30Z` active non-idle dev session (`antigravity`, 5× `chrome`, `language_server`, `lamco-rdp-serve`) |
| `cosmic-steam-open` | `x86_64` | `COSMIC (wayland-1)` | 9655 | 4 | 1192 | `cosmic-comp: 356 MiB` | `kernel 7.2.15-76070215-generic`; `2026-12-09T11:55:15Z` active dev session with `steam` (`488 MiB`) + top `steamwebhelper` (`472`, `373 MiB`) active |
| `lean-steam-closed` | `x86_64` | `sway (wayland-1)` | 6305 | 216 | 633 | `sway: 148 MiB` | `kernel 7.2.15-76070215-generic`; active dev session (non-idle: `antigravity`, `language_server`, `github-desktop`, `cosmic-term`, `cosmic-files` open) |
| `lean-steam-open` | `x86_64` | `sway (wayland-1)` | 6820 | 216 | 885 | `sway: 148 MiB` | `kernel 7.2.15-76070215-generic`; `05:02:28Z` raw capture (logged under `--label cosmic-steam-open` while in `sway`) with `steam` + 4 `steamwebhelper` active |

## 2. Capture Protocol

Run captures on a clean boot for each desktop session on the target test host (for example `test-host`, `amd64` or `arm64`, user `testuser`).

1. **Record display and host conditions** in the `Notes` column for each run:
   - Display resolution, refresh rate, and fractional/integer scale (for example `2560x1440@144Hz scale=1.0` or `3440x1440@120Hz scale=1.25`).
   - GPU vendor/driver (for example AMD `amdgpu` DRM sysfs or NVIDIA `nvidia-smi`).
2. **Idle settle period:**
   - After logging into the target session, close any extraneous apps and wait **60 seconds** at idle before capturing.
3. **Steam closed condition (`*-steam-closed`):**
   - Confirm no `steam` or `steamwebhelper` processes are running (`pgrep -a steam` returns nothing).
   - Capture:
     ```bash
     # Stock COSMIC session (Steam closed)
     scripts/measure-baseline.sh --label cosmic-steam-closed --out docs/baselines/phase0-ram-vram.md

     # Lean Wayland tiling session (Steam closed)
     scripts/measure-baseline.sh --label lean-steam-closed --out docs/baselines/phase0-ram-vram.md
     ```
4. **Steam open condition (`*-steam-open`):**
   - Launch Steam, allow it to reach the main Library view, then leave the system untouched for **60 seconds** before capturing.
   - Capture:
     ```bash
     # Stock COSMIC session (Steam open)
     scripts/measure-baseline.sh --label cosmic-steam-open --out docs/baselines/phase0-ram-vram.md

     # Lean Wayland tiling session (Steam open)
     scripts/measure-baseline.sh --label lean-steam-open --out docs/baselines/phase0-ram-vram.md
     ```
5. **Update the matrix:**
   - Copy the measured summary values from `## 4. Raw Captures` into `## 1. Test Matrix` and record any observations in `## 3. Takeaways & Budget Thresholds`.

## 3. Takeaways & Budget Thresholds

- **Measured delta (Stock COSMIC vs. Lean Wayland Tiling):** Under active dev workloads, `cosmic-comp` used **356 MiB** RSS vs. `sway` at **148 MiB** RSS (**+208 MiB** / ~2.4× higher compositor RSS). Both sets of captures (`2026-12-06` `sway` and `2026-12-09` `COSMIC`) ran on non-idle active dev sessions (the COSMIC session also had 5× `chrome` and `lamco-rdp-serve` open), so compositor RSS (`356 MiB` vs. `148 MiB`) is the primary apples-to-apples metric while total session RAM/VRAM reflects active workstation load.
- **Steam open overhead (RAM & VRAM, `COSMIC` `11:55:15Z` vs. `11:54:30Z`):** **+172 MiB RAM** (`9483 → 9655 MiB`), **+4 MiB swap** (`0 → 4 MiB`), **+336 MiB VRAM** (`856 → 1192 MiB`), **+0 MiB compositor RSS** (`cosmic-comp: 356 MiB`), with `steam` (`488 MiB`) and top `steamwebhelper` (`472`, `373 MiB`) active.
- **Steam open overhead (RAM & VRAM, `sway` `05:02:28Z` vs. `05:00:48Z`):** **+515 MiB RAM** (`6305 → 6820 MiB`), **+0 MiB swap** (`216 MiB`), **+252 MiB VRAM** (`633 → 885 MiB`), **+0 MiB compositor RSS** (`sway: 148 MiB`). Top Steam processes accounted for `steam` (`442 MiB`) + 4 `steamwebhelper` instances (`452 + 382 + 175 + 171 = 1180 MiB` RSS; note overlapping shared pages make process RSS sum exceed system `MemAvailable` delta).
- **Phase 1–4 regression budget (`tycho-compositor` + GTK 4 shell chrome):** Use `sway: 148 MiB` RSS (under an active multi-window dev session, vs. `cosmic-comp: 356 MiB`) as an initial upper ceiling for `tycho-compositor` RSS; target `≤ 150 MiB` compositor RSS under active workloads and re-measure clean-boot idle RAM/VRAM on both `tycho-compositor` and stock COSMIC during release validation.

## 4. Raw Captures

<!-- Operator appends raw capture blocks below via `scripts/measure-baseline.sh --out docs/baselines/phase0-ram-vram.md` -->

### Capture: cosmic-steam-closed (2026-12-06T05:00:48Z)

- **Arch:** x86_64
- **Kernel:** 7.2.15-76070215-generic
- **Session:** sway (wayland-1)
- **RAM Used:** 6306 MiB
- **Swap Used:** 216 MiB
- **VRAM Used:** 633 MiB

| Profile | Arch | Session | RAM Used (MiB) | Swap Used (MiB) | VRAM Used (MiB) | Top Compositor/Shell RSS | Notes |
|---|---|---|---|---|---|---|---|
| cosmic-steam-closed | x86_64 | sway (wayland-1) | 6306 | 216 | 633 | sway: 148 MiB | kernel 7.2.15-76070215-generic |

Top 10 user processes by RSS:
- antigravity: 562 MiB
- language_server: 493 MiB
- antigravity: 278 MiB
- github-desktop: 233 MiB
- github-desktop: 181 MiB
- sway: 148 MiB
- cosmic-term: 143 MiB
- antigravity: 141 MiB
- cosmic-files: 131 MiB
- cosmic-term: 125 MiB

### Capture: lean-steam-closed (2026-12-06T05:00:48Z)

- **Arch:** x86_64
- **Kernel:** 7.2.15-76070215-generic
- **Session:** sway (wayland-1)
- **RAM Used:** 6305 MiB
- **Swap Used:** 216 MiB
- **VRAM Used:** 633 MiB

| Profile | Arch | Session | RAM Used (MiB) | Swap Used (MiB) | VRAM Used (MiB) | Top Compositor/Shell RSS | Notes |
|---|---|---|---|---|---|---|---|
| lean-steam-closed | x86_64 | sway (wayland-1) | 6305 | 216 | 633 | sway: 148 MiB | kernel 7.2.15-76070215-generic |

Top 10 user processes by RSS:
- antigravity: 562 MiB
- language_server: 493 MiB
- antigravity: 278 MiB
- github-desktop: 233 MiB
- github-desktop: 181 MiB
- sway: 148 MiB
- cosmic-term: 143 MiB
- antigravity: 141 MiB
- cosmic-files: 131 MiB
- cosmic-term: 125 MiB

### Capture: cosmic-steam-open (2026-12-06T05:01:07Z)

- **Arch:** x86_64
- **Kernel:** 7.2.15-76070215-generic
- **Session:** sway (wayland-1)
- **RAM Used:** 6319 MiB
- **Swap Used:** 216 MiB
- **VRAM Used:** 631 MiB

| Profile | Arch | Session | RAM Used (MiB) | Swap Used (MiB) | VRAM Used (MiB) | Top Compositor/Shell RSS | Notes |
|---|---|---|---|---|---|---|---|
| cosmic-steam-open | x86_64 | sway (wayland-1) | 6319 | 216 | 631 | sway: 148 MiB | kernel 7.2.15-76070215-generic |

Top 10 user processes by RSS:
- antigravity: 576 MiB
- language_server: 487 MiB
- antigravity: 278 MiB
- github-desktop: 233 MiB
- github-desktop: 181 MiB
- sway: 148 MiB
- cosmic-term: 143 MiB
- antigravity: 141 MiB
- cosmic-files: 131 MiB
- cosmic-term: 125 MiB

### Capture: lean-steam-open (2026-12-06T05:01:07Z)

- **Arch:** x86_64
- **Kernel:** 7.2.15-76070215-generic
- **Session:** sway (wayland-1)
- **RAM Used:** 6320 MiB
- **Swap Used:** 216 MiB
- **VRAM Used:** 631 MiB

| Profile | Arch | Session | RAM Used (MiB) | Swap Used (MiB) | VRAM Used (MiB) | Top Compositor/Shell RSS | Notes |
|---|---|---|---|---|---|---|---|
| lean-steam-open | x86_64 | sway (wayland-1) | 6320 | 216 | 631 | sway: 148 MiB | kernel 7.2.15-76070215-generic |

Top 10 user processes by RSS:
- antigravity: 576 MiB
- language_server: 487 MiB
- antigravity: 278 MiB
- github-desktop: 233 MiB
- github-desktop: 181 MiB
- sway: 148 MiB
- cosmic-term: 143 MiB
- antigravity: 141 MiB
- cosmic-files: 131 MiB
- cosmic-term: 125 MiB

### Capture: cosmic-steam-open (2026-12-06T05:02:28Z)

- **Arch:** x86_64
- **Kernel:** 7.2.15-76070215-generic
- **Session:** sway (wayland-1)
- **RAM Used:** 6820 MiB
- **Swap Used:** 216 MiB
- **VRAM Used:** 885 MiB

| Profile | Arch | Session | RAM Used (MiB) | Swap Used (MiB) | VRAM Used (MiB) | Top Compositor/Shell RSS | Notes |
|---|---|---|---|---|---|---|---|
| cosmic-steam-open | x86_64 | sway (wayland-1) | 6820 | 216 | 885 | sway: 148 MiB | kernel 7.2.15-76070215-generic |

Top 10 user processes by RSS:
- antigravity: 569 MiB
- language_server: 487 MiB
- steamwebhelper: 452 MiB
- steam: 442 MiB
- steamwebhelper: 382 MiB
- antigravity: 278 MiB
- github-desktop: 233 MiB
- github-desktop: 181 MiB
- steamwebhelper: 175 MiB
- steamwebhelper: 171 MiB

### Capture: cosmic-steam-closed (2026-12-09T11:54:30Z)

- **Arch:** x86_64
- **Kernel:** 7.2.15-76070215-generic
- **Session:** COSMIC (wayland-1)
- **RAM Used:** 9483 MiB
- **Swap Used:** 0 MiB
- **VRAM Used:** 856 MiB

| Profile | Arch | Session | RAM Used (MiB) | Swap Used (MiB) | VRAM Used (MiB) | Top Compositor/Shell RSS | Notes |
|---|---|---|---|---|---|---|---|
| cosmic-steam-closed | x86_64 | COSMIC (wayland-1) | 9483 | 0 | 856 | cosmic-comp: 356 MiB | kernel 7.2.15-76070215-generic |

Top 10 user processes by RSS:
- antigravity: 553 MiB
- chrome: 477 MiB
- chrome: 473 MiB
- language_server: 454 MiB
- lamco-rdp-serve: 439 MiB
- chrome: 434 MiB
- chrome: 397 MiB
- chrome: 369 MiB
- cosmic-comp: 356 MiB
- antigravity: 302 MiB

### Capture: cosmic-steam-open (2026-12-09T11:55:15Z)

- **Arch:** x86_64
- **Kernel:** 7.2.15-76070215-generic
- **Session:** COSMIC (wayland-1)
- **RAM Used:** 9655 MiB
- **Swap Used:** 4 MiB
- **VRAM Used:** 1192 MiB

| Profile | Arch | Session | RAM Used (MiB) | Swap Used (MiB) | VRAM Used (MiB) | Top Compositor/Shell RSS | Notes |
|---|---|---|---|---|---|---|---|
| cosmic-steam-open | x86_64 | COSMIC (wayland-1) | 9655 | 4 | 1192 | cosmic-comp: 356 MiB | kernel 7.2.15-76070215-generic |

Top 10 user processes by RSS:
- antigravity: 604 MiB
- steam: 488 MiB
- chrome: 480 MiB
- chrome: 478 MiB
- steamwebhelper: 472 MiB
- language_server: 454 MiB
- chrome: 445 MiB
- lamco-rdp-serve: 439 MiB
- chrome: 402 MiB
- steamwebhelper: 373 MiB
