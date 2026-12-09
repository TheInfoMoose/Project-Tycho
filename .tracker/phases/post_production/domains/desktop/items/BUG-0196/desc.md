## Problem Description
Confirmed pre-release audit findings.

- `packaging/novos-manifest.toml:41-67` declares unused `libpixman-1-*` (`:53,64`) and `libdisplay-info*` (`:54,65`) on `tycho-compositor` while omitting required `libdrm-dev`/`libdrm2` (`drm-ffi`/`drm-sys` in `Cargo.lock:374,390`) and `default_features = false` (pulling `winit-backend`).
- `bar` (`:191`) omits `dbus-user-session` despite `zbus` SNI (`components/bar/src/sni.rs:455`).
- Omits runtime package dependencies for integrated/slot components (`greetd`, `regreet` + `greeter` user/`/var/cache/regreet`, `swaylock`, `swayidle`, `swaybg`, `grim`, `slurp`, `wf-recorder`, `wl-clipboard`, `cliphist`, `xdg-desktop-portal`, `xdg-desktop-portal-gtk`, `xdg-desktop-portal-wlr`, Polkit agent `lxqt-policykit`/`mate-polkit`, `gnome-keyring`, `openssh-client`, `udiskie`, `rio`, `chromium`, `btop`, `bluetui`, `wiremix`, `vsftpd`, `fcitx5`, `fonts-noto`, `fonts-jetbrains-mono`, `adwaita-icon-theme`, `xdg-utils`, `libglib2.0-bin`, `qtwayland`).
- Lacks `wants_symlinks` / user-unit enablement schema for `tycho-session.target.wants/` and lacks shell daemon units/configs/`.desktop` entries.

## Reproduction Steps
1. Inspect `.`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `.`
