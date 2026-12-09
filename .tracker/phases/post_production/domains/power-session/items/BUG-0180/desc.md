## Problem Description
Confirmed pre-release audit findings (with nuance).

- `components/power-session/src/actions.rs:355-358,603-607,703-705` performs raw unprivileged `fs::write` to `/sys/firmware/acpi/platform_profile` in `Sysfs` mode (or `Auto` fallback) with no udev/Polkit rule.
- `components/power-session/src/main.rs:315-324` only loads config when `--config` is explicitly passed (no default config auto-load).
- `components/power-session/src/ui.rs:407-423` ignores `NavigateNext`/`NavigatePrev`/`ActivateFocused` returned by `handle_menu_key` (nuance: returns `Propagation::Proceed` so GTK 4 default button focus/activation handles `Up`/`Down`/`Return`/`Space`, leaving those match arms dead code). (Note: UID->PID fallback is in BUG-0069.)

## Reproduction Steps
1. Inspect `components/power-session`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/power-session`
