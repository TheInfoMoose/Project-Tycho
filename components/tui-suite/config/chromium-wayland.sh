# Project-Tycho Debian Chromium Wayland, PipeWire & Keyring Drop-In
#
# Install target: /etc/chromium.d/tycho-wayland
# Sourced by Debian's /usr/bin/chromium wrapper via POSIX `.` to append
# native Wayland (Ozone), PipeWire WebRTC screen capture, and
# org.freedesktop.secrets keyring flags to CHROMIUM_FLAGS without clobbering
# any pre-existing CHROMIUM_FLAGS value.

export CHROMIUM_FLAGS="${CHROMIUM_FLAGS:+${CHROMIUM_FLAGS} }--ozone-platform-hint=auto --enable-features=UseOzonePlatform,WebRTCPipeWireCapturer --password-store=gnome-libsecret"
