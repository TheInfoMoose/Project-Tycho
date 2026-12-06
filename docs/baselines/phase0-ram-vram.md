# Phase 0 RAM & VRAM Baseline (TASK-0022)

This report tracks reproducible idle RAM and GPU VRAM measurements comparing a stock COSMIC desktop session against a lean Wayland tiling session (with Steam closed and open) on target `amd64` and `arm64` Linux hardware. Measurements establish an empirical baseline before Phase 1–4 implementation of `tycho-compositor` and GTK 4 shell chrome.

## 1. Test Matrix

| Profile | Arch | Session | RAM Used (MiB) | Swap Used (MiB) | VRAM Used (MiB) | Top Compositor/Shell RSS | Notes |
|---|---|---|---|---|---|---|---|
| `cosmic-steam-closed` | TBD | TBD | TBD | TBD | TBD | TBD | TBD |
| `cosmic-steam-open` | TBD | TBD | TBD | TBD | TBD | TBD | TBD |
| `lean-steam-closed` | TBD | TBD | TBD | TBD | TBD | TBD | TBD |
| `lean-steam-open` | TBD | TBD | TBD | TBD | TBD | TBD | TBD |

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
   - Copy the measured summary values from `## 3. Raw Captures` into `## 1. Test Matrix` and record any observations in `## 4. Takeaways & Budget Thresholds`.

## 3. Raw Captures

<!-- Operator appends raw capture blocks below via `scripts/measure-baseline.sh --out docs/baselines/phase0-ram-vram.md` -->

## 4. Takeaways & Budget Thresholds

- **Measured delta (Stock COSMIC vs. Lean Wayland Tiling):** TBD
- **Steam open overhead (RAM & VRAM):** TBD
- **Phase 1–4 regression budget (`tycho-compositor` + GTK 4 shell chrome):** TBD
