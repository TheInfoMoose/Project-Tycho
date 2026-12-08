#!/usr/bin/env bash
set -euo pipefail

# Offline self-test verifier for Project-Tycho desktop-compat component.

SCRIPT_DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
COMP_DIR="$(cd -- "$SCRIPT_DIR/.." && pwd)"

CONF_FILE="$COMP_DIR/config/desktop-compat.conf"
MIME_FILE="$COMP_DIR/config/tycho-mimeapps.list"
FONT_FILE="$COMP_DIR/config/60-tycho-fonts.conf"
SERVICE_FILE="$COMP_DIR/systemd/tycho-desktop-compat.service"
INIT_BIN="$COMP_DIR/bin/tycho-desktop-compat-init"
VERIFY_BIN="$COMP_DIR/bin/tycho-desktop-compat-verify.sh"
README_FILE="$COMP_DIR/README.md"

usage() {
    cat <<'EOF'
Usage: tycho-desktop-compat-verify.sh --self-test | --help

Runs offline validation of the Project-Tycho desktop-compat component:
  - desktop-compat.conf defaults, tycho-mimeapps.list, 60-tycho-fonts.conf
    (structural XML + xmllint --noout when installed), and systemd unit
  - bash -n syntax, executable bits, and zero-eval/zero-python/hygiene checks
  - --dry-run (with and without --no-gsettings)
  - Exit 2 on invalid color scheme, DPI, cursor size, toggles, empty cursor
    theme, and unknown flags
  - Live mock gsettings, systemctl, and dbus-update-activation-environment
    invocations verifying dark mode, zero animations, cursor size, and Qt
    Wayland environment propagation
EOF
}

SELF_TEST=0
while [[ $# -gt 0 ]]; do
    case "$1" in
        -h|--help)
            usage
            exit 0
            ;;
        --self-test)
            SELF_TEST=1
            shift
            ;;
        *)
            echo "tycho-desktop-compat-verify.sh: unrecognized argument: $1" >&2
            usage >&2
            exit 2
            ;;
    esac
done

if [[ "$SELF_TEST" -ne 1 ]]; then
    usage >&2
    exit 2
fi

fail() {
    echo "FAIL: $*" >&2
    exit 1
}

pass() {
    echo "PASS: $*"
}

TMP_DIR="$(mktemp -d)"
cleanup() {
    rm -rf "$TMP_DIR"
}
trap cleanup EXIT

# 1. Required files and executable permissions
for f in "$CONF_FILE" "$MIME_FILE" "$FONT_FILE" "$SERVICE_FILE" "$INIT_BIN" "$VERIFY_BIN" "$README_FILE"; do
    [[ -f "$f" ]] || fail "missing required file: $f"
done
[[ -x "$INIT_BIN" ]] || fail "not executable: $INIT_BIN"
[[ -x "$VERIFY_BIN" ]] || fail "not executable: $VERIFY_BIN"
pass "required files present and scripts executable"

# 2. Syntax and forbidden-construct checks
bash -n "$INIT_BIN" || fail "bash -n failed on $INIT_BIN"
bash -n "$VERIFY_BIN" || fail "bash -n failed on $VERIFY_BIN"

if grep -nE '^[[:space:]]*[^#]*\b(eval|python3?)\b' "$INIT_BIN" >/dev/null 2>&1; then
    fail "forbidden eval/python invocation detected in $INIT_BIN"
fi
if grep -nE '(^[[:space:]]*|[;|&(][[:space:]]*)(eval|python3?)([[:space:]]|$)' "$VERIFY_BIN" >/dev/null 2>&1; then
    fail "forbidden eval/python invocation detected in $VERIFY_BIN"
fi

for check_file in "$CONF_FILE" "$MIME_FILE" "$FONT_FILE" "$SERVICE_FILE" "$INIT_BIN" "$README_FILE"; do
    if grep -nE '(/home/|\bsway\b|\bCOSMIC\b)' "$check_file" >/dev/null 2>&1; then
        fail "forbidden hardcoded /home/, sway, or COSMIC reference in $check_file"
    fi
done
pass "bash -n and zero-eval/zero-python/hygiene checks"

# 3. Validate desktop-compat.conf defaults
grep -qE '^TYCHO_XWAYLAND_ENABLE="1"$' "$CONF_FILE" || fail "default TYCHO_XWAYLAND_ENABLE mismatch"
grep -qE '^TYCHO_XWAYLAND_DPI="96"$' "$CONF_FILE" || fail "default TYCHO_XWAYLAND_DPI mismatch"
grep -qE '^TYCHO_CURSOR_THEME="Adwaita"$' "$CONF_FILE" || fail "default TYCHO_CURSOR_THEME mismatch"
grep -qE '^TYCHO_CURSOR_SIZE="24"$' "$CONF_FILE" || fail "default TYCHO_CURSOR_SIZE mismatch"
grep -qE '^TYCHO_COLOR_SCHEME="prefer-dark"$' "$CONF_FILE" || fail "default TYCHO_COLOR_SCHEME mismatch"
grep -qE '^TYCHO_GTK_THEME="Adwaita-dark"$' "$CONF_FILE" || fail "default TYCHO_GTK_THEME mismatch"
grep -qE '^TYCHO_QT_QPA_PLATFORMTHEME="gtk3"$' "$CONF_FILE" || fail "default TYCHO_QT_QPA_PLATFORMTHEME mismatch"
grep -qE '^TYCHO_ENABLE_ANIMATIONS="0"$' "$CONF_FILE" || fail "default TYCHO_ENABLE_ANIMATIONS mismatch"
pass "desktop-compat.conf defaults validated"

# 4. Validate tycho-mimeapps.list
grep -qE '^\[Default Applications\]$' "$MIME_FILE" || fail "missing [Default Applications] header in $MIME_FILE"
for mime_key in \
    'text/html' \
    'x-scheme-handler/http' \
    'x-scheme-handler/https' \
    'inode/directory' \
    'application/pdf' \
    'image/png' \
    'image/jpeg' \
    'text/plain'; do
    grep -qE "^${mime_key}=[^[:space:]]+\.desktop;" "$MIME_FILE" || fail "missing or invalid MIME default for $mime_key"
done
for web_mime in 'text/html' 'x-scheme-handler/http' 'x-scheme-handler/https'; do
    grep -qE "^${web_mime}=chromium\.desktop;" "$MIME_FILE" || fail "expected chromium.desktop primary handler for $web_mime"
done
pass "tycho-mimeapps.list validated"

# 5. Validate 60-tycho-fonts.conf XML structure (and xmllint when installed)
grep -qE '<fontconfig>' "$FONT_FILE" || fail "missing <fontconfig> opening tag"
grep -qE '</fontconfig>' "$FONT_FILE" || fail "missing </fontconfig> closing tag"
for family in 'sans-serif' 'serif' 'monospace' 'Noto Sans' 'Noto Serif' 'JetBrains Mono'; do
    grep -qF "<family>${family}</family>" "$FONT_FILE" || fail "missing font family entry: $family"
done
grep -qF '<const>hintslight</const>' "$FONT_FILE" || fail "missing hintslight default"
grep -qF '<const>rgb</const>' "$FONT_FILE" || fail "missing rgb subpixel default"
if command -v xmllint >/dev/null 2>&1; then
    xmllint --noout "$FONT_FILE" || fail "xmllint --noout failed on $FONT_FILE"
fi
pass "60-tycho-fonts.conf validated"

# 6. Validate systemd user unit
grep -qE '^Description=Project-Tycho XWayland, Theming & MIME Compatibility Init$' "$SERVICE_FILE" || fail "service Description mismatch"
grep -qE '^PartOf=tycho-session\.target$' "$SERVICE_FILE" || fail "service PartOf mismatch"
grep -qE '^After=tycho-session\.target$' "$SERVICE_FILE" || fail "service After mismatch"
grep -qE '^Type=oneshot$' "$SERVICE_FILE" || fail "service Type mismatch"
grep -qE '^RemainAfterExit=yes$' "$SERVICE_FILE" || fail "service RemainAfterExit mismatch"
grep -qE '^ExecStart=/usr/bin/tycho-desktop-compat-init$' "$SERVICE_FILE" || fail "service ExecStart mismatch"
grep -qE '^WantedBy=tycho-session\.target$' "$SERVICE_FILE" || fail "service WantedBy mismatch"
pass "tycho-desktop-compat.service unit validated"

# 7. --dry-run checks (default and --no-gsettings)
dry_default="$(env -i PATH="$PATH" TYCHO_DESKTOP_COMPAT_CONFIG="$CONF_FILE" "$INIT_BIN" --dry-run)"
grep -qxF 'XCURSOR_THEME=Adwaita' <<<"$dry_default" || fail "dry-run missing XCURSOR_THEME=Adwaita"
grep -qxF 'XCURSOR_SIZE=24' <<<"$dry_default" || fail "dry-run missing XCURSOR_SIZE=24"
grep -qxF 'QT_QPA_PLATFORM=wayland;xcb' <<<"$dry_default" || fail "dry-run missing QT_QPA_PLATFORM=wayland;xcb"
grep -qxF 'QT_QPA_PLATFORMTHEME=gtk3' <<<"$dry_default" || fail "dry-run missing QT_QPA_PLATFORMTHEME=gtk3"
grep -qxF 'SDL_VIDEODRIVER=wayland' <<<"$dry_default" || fail "dry-run missing SDL_VIDEODRIVER=wayland"
grep -qxF 'MOZ_ENABLE_WAYLAND=1' <<<"$dry_default" || fail "dry-run missing MOZ_ENABLE_WAYLAND=1"
grep -qxF 'ELECTRON_OZONE_PLATFORM_HINT=auto' <<<"$dry_default" || fail "dry-run missing ELECTRON_OZONE_PLATFORM_HINT=auto"
grep -qxF 'GTK_THEME=Adwaita-dark' <<<"$dry_default" || fail "dry-run missing GTK_THEME=Adwaita-dark"
grep -qxF 'TYCHO_XWAYLAND_ENABLE=1' <<<"$dry_default" || fail "dry-run missing TYCHO_XWAYLAND_ENABLE=1"
grep -qxF 'TYCHO_XWAYLAND_DPI=96' <<<"$dry_default" || fail "dry-run missing TYCHO_XWAYLAND_DPI=96"
grep -qF 'set org.gnome.desktop.interface color-scheme prefer-dark' <<<"$dry_default" || fail "dry-run missing planned color-scheme gsettings"
grep -qF 'set org.gnome.desktop.interface enable-animations false' <<<"$dry_default" || fail "dry-run missing planned enable-animations gsettings"

dry_no_gsettings="$(env -i PATH="$PATH" TYCHO_DESKTOP_COMPAT_CONFIG="$CONF_FILE" "$INIT_BIN" --dry-run --no-gsettings)"
if grep -qF 'org.gnome.desktop.interface' <<<"$dry_no_gsettings"; then
    fail "--dry-run --no-gsettings unexpectedly emitted gsettings lines"
fi
pass "--dry-run output verified"

# 8. Validation rejection checks (expect exit 2)
expect_exit2() {
    local desc="$1"
    shift
    local rc=0
    "$@" >/dev/null 2>&1 || rc=$?
    [[ "$rc" -eq 2 ]] || fail "$desc: expected exit 2, got $rc"
}

expect_exit2 "invalid color scheme" env -i PATH="$PATH" TYCHO_DESKTOP_COMPAT_CONFIG="$CONF_FILE" TYCHO_COLOR_SCHEME="neon" "$INIT_BIN" --dry-run
expect_exit2 "invalid DPI 0" env -i PATH="$PATH" TYCHO_DESKTOP_COMPAT_CONFIG="$CONF_FILE" TYCHO_XWAYLAND_DPI="0" "$INIT_BIN" --dry-run
expect_exit2 "invalid DPI negative" env -i PATH="$PATH" TYCHO_DESKTOP_COMPAT_CONFIG="$CONF_FILE" TYCHO_XWAYLAND_DPI="-96" "$INIT_BIN" --dry-run
expect_exit2 "invalid DPI non-integer" env -i PATH="$PATH" TYCHO_DESKTOP_COMPAT_CONFIG="$CONF_FILE" TYCHO_XWAYLAND_DPI="96.5" "$INIT_BIN" --dry-run
expect_exit2 "invalid cursor size 0" env -i PATH="$PATH" TYCHO_DESKTOP_COMPAT_CONFIG="$CONF_FILE" TYCHO_CURSOR_SIZE="0" "$INIT_BIN" --dry-run
expect_exit2 "invalid cursor size text" env -i PATH="$PATH" TYCHO_DESKTOP_COMPAT_CONFIG="$CONF_FILE" TYCHO_CURSOR_SIZE="large" "$INIT_BIN" --dry-run
expect_exit2 "empty cursor theme" env -i PATH="$PATH" TYCHO_DESKTOP_COMPAT_CONFIG="$CONF_FILE" TYCHO_CURSOR_THEME="" "$INIT_BIN" --dry-run
expect_exit2 "invalid XWayland toggle" env -i PATH="$PATH" TYCHO_DESKTOP_COMPAT_CONFIG="$CONF_FILE" TYCHO_XWAYLAND_ENABLE="2" "$INIT_BIN" --dry-run
expect_exit2 "invalid animations toggle" env -i PATH="$PATH" TYCHO_DESKTOP_COMPAT_CONFIG="$CONF_FILE" TYCHO_ENABLE_ANIMATIONS="yes" "$INIT_BIN" --dry-run
expect_exit2 "unknown flag" env -i PATH="$PATH" TYCHO_DESKTOP_COMPAT_CONFIG="$CONF_FILE" "$INIT_BIN" --not-a-real-flag
pass "validation rejection checks (exit 2) verified"

# 9. Live mock gsettings, systemctl, and dbus-update-activation-environment
MOCK_BIN_DIR="$TMP_DIR/bin"
mkdir -p "$MOCK_BIN_DIR"
GSETTINGS_LOG="$TMP_DIR/gsettings.log"
SYSCTL_LOG="$TMP_DIR/systemctl.log"
DBUS_LOG="$TMP_DIR/dbus.log"

cat >"$MOCK_BIN_DIR/mock-gsettings" <<EOF
#!/usr/bin/env bash
printf '%s\n' "\$*" >>"$GSETTINGS_LOG"
EOF
chmod +x "$MOCK_BIN_DIR/mock-gsettings"

cat >"$MOCK_BIN_DIR/mock-systemctl" <<EOF
#!/usr/bin/env bash
printf '%s\n' "\$*" >"$SYSCTL_LOG"
printf 'ENV_XCURSOR_SIZE=%s\n' "\${XCURSOR_SIZE:-}" >>"$SYSCTL_LOG"
printf 'ENV_QT_QPA_PLATFORM=%s\n' "\${QT_QPA_PLATFORM:-}" >>"$SYSCTL_LOG"
EOF
chmod +x "$MOCK_BIN_DIR/mock-systemctl"

cat >"$MOCK_BIN_DIR/mock-dbus" <<EOF
#!/usr/bin/env bash
printf '%s\n' "\$*" >"$DBUS_LOG"
EOF
chmod +x "$MOCK_BIN_DIR/mock-dbus"

live_out="$(env -i PATH="$PATH" \
    TYCHO_DESKTOP_COMPAT_CONFIG="$CONF_FILE" \
    TYCHO_GSETTINGS_BIN="$MOCK_BIN_DIR/mock-gsettings" \
    TYCHO_SYSTEMCTL_BIN="$MOCK_BIN_DIR/mock-systemctl" \
    TYCHO_DBUS_UPDATE_BIN="$MOCK_BIN_DIR/mock-dbus" \
    "$INIT_BIN" --print-env)"

grep -qxF 'XCURSOR_SIZE=24' <<<"$live_out" || fail "--print-env missing XCURSOR_SIZE=24"
grep -qxF 'QT_QPA_PLATFORM=wayland;xcb' <<<"$live_out" || fail "--print-env missing QT_QPA_PLATFORM=wayland;xcb"

grep -qxF 'set org.gnome.desktop.interface color-scheme prefer-dark' "$GSETTINGS_LOG" || fail "mock gsettings missing color-scheme prefer-dark"
grep -qxF 'set org.gnome.desktop.interface cursor-theme Adwaita' "$GSETTINGS_LOG" || fail "mock gsettings missing cursor-theme Adwaita"
grep -qxF 'set org.gnome.desktop.interface cursor-size 24' "$GSETTINGS_LOG" || fail "mock gsettings missing cursor-size 24"
grep -qxF 'set org.gnome.desktop.interface gtk-theme Adwaita-dark' "$GSETTINGS_LOG" || fail "mock gsettings missing gtk-theme Adwaita-dark"
grep -qxF 'set org.gnome.desktop.interface enable-animations false' "$GSETTINGS_LOG" || fail "mock gsettings missing enable-animations false"

grep -qF -- '--user import-environment' "$SYSCTL_LOG" || fail "mock systemctl missing --user import-environment"
grep -qF 'XCURSOR_SIZE' "$SYSCTL_LOG" || fail "mock systemctl missing XCURSOR_SIZE key"
grep -qF 'QT_QPA_PLATFORM' "$SYSCTL_LOG" || fail "mock systemctl missing QT_QPA_PLATFORM key"
grep -qxF 'ENV_XCURSOR_SIZE=24' "$SYSCTL_LOG" || fail "mock systemctl env missing XCURSOR_SIZE=24"
grep -qxF 'ENV_QT_QPA_PLATFORM=wayland;xcb' "$SYSCTL_LOG" || fail "mock systemctl env missing QT_QPA_PLATFORM=wayland;xcb"

grep -qF -- '--systemd' "$DBUS_LOG" || fail "mock dbus-update-activation-environment missing --systemd"
grep -qF 'XCURSOR_SIZE=24' "$DBUS_LOG" || fail "mock dbus-update-activation-environment missing XCURSOR_SIZE=24"
grep -qF 'QT_QPA_PLATFORM=wayland;xcb' "$DBUS_LOG" || fail "mock dbus-update-activation-environment missing QT_QPA_PLATFORM=wayland;xcb"

# Verify TYCHO_ENABLE_ANIMATIONS=1 maps to true and --no-gsettings/--no-systemd skip mocks
: >"$GSETTINGS_LOG"
rm -f "$SYSCTL_LOG" "$DBUS_LOG"
env -i PATH="$PATH" \
    TYCHO_DESKTOP_COMPAT_CONFIG="$CONF_FILE" \
    TYCHO_ENABLE_ANIMATIONS="1" \
    TYCHO_GSETTINGS_BIN="$MOCK_BIN_DIR/mock-gsettings" \
    TYCHO_SYSTEMCTL_BIN="$MOCK_BIN_DIR/mock-systemctl" \
    TYCHO_DBUS_UPDATE_BIN="$MOCK_BIN_DIR/mock-dbus" \
    "$INIT_BIN" --no-systemd
grep -qxF 'set org.gnome.desktop.interface enable-animations true' "$GSETTINGS_LOG" || fail "mock gsettings missing enable-animations true"
[[ ! -f "$SYSCTL_LOG" && ! -f "$DBUS_LOG" ]] || fail "--no-systemd unexpectedly invoked systemctl/dbus mocks"

pass "live mock gsettings/systemctl/dbus-update-activation-environment verified"
echo "ALL CHECKS PASSED: desktop-compat"
