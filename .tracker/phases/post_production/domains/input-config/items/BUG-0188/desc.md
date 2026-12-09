## Problem Description
Confirmed pre-release audit findings.

- `components/input-config/bin/tycho-input-apply:321-325` omits `GTK_IM_MODULE` assuming native `zwp_text_input_v3`, which `tycho-compositor` does not implement yet.
- `components/input-config/systemd/tycho-input.service:7-9` is `Type=oneshot` while `tycho-input-apply:345` backgrounds `fcitx5 -d &` with no service supervision. (Compositor-side `input-config` wiring is tracked in `tycho-compositor`.)

## Reproduction Steps
1. Inspect `components/input-config`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/input-config`
