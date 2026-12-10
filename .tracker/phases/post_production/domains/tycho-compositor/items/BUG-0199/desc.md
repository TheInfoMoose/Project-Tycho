## Problem Description
KeybindConfig::apply_overlay_from_str (components/tycho-compositor/src/input.rs:299-308) accepts non-reserved W/A/S/D bindings such as Ctrl+W, Alt+D, and Meta+Ctrl+S while wasd_resize_chords = true, but InputRouter::handle_key_with_raw (components/tycho-compositor/src/input.rs:930-955) unconditionally returns early on any W/A/S/D press before reaching self.keybinds.lookup(). Fix: only early-return on W/A/S/D press when logo && !ctrl && !alt (otherwise fall through to keybinds.lookup), preserving edge release cleanup.

## Reproduction Steps
1. Inspect `components/tycho-compositor`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/tycho-compositor`
