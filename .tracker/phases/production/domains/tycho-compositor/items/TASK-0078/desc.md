## Problem Description
STEP 2R spec gap / environment blocker: `POST_GATE` runs `cargo test --workspace --features xwayland` and `cargo test --workspace --all-features` with a real rootless `XWayland` + `X11Wm` + `x11rb` lifecycle test (`xwayland_managed_floating_override_redirect_and_disconnect_lifecycle`) that must fail loudly if `Xwayland` does not become ready. In the Orrery Debian 12 container, the `xwayland` package (`Xwayland` binary) is not installed and `/tmp/.X11-unix` does not exist, causing `XWayland::spawn` to fail with `"Could not find a free socket for the XServer."` (and `Xwayland` would fail `ENOENT` even if `/tmp/.X11-unix` existed). Location: `components/tycho-compositor/src/xwayland_bridge.rs:804`.
Lapse: L4 other (missing Xwayland binary and /tmp/.X11-unix in container environment)
Kind: scope-lapse
Found during: STEP 2R (Neon)

## Reproduction Steps
1. `which Xwayland` (exit 1; `dpkg -l | grep -i xwayland` empty)
2. `ls -ld /tmp/.X11-unix` (`No such file or directory`)
3. `(cd components/tycho-compositor && CARGO_NET_OFFLINE=true XDG_RUNTIME_DIR=/tmp cargo test --workspace --features xwayland)` -> fails with `spawn_xwayland should succeed: "failed to spawn XWayland: Could not find a free socket for the XServer."`

## Fix Log & Agent Notes
