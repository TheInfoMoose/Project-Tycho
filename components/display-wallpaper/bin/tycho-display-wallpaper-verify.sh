#!/usr/bin/env bash
set -euo pipefail

# Offline self-test verifier for Project-Tycho display-wallpaper component.

SCRIPT_DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
COMP_DIR="$(cd -- "$SCRIPT_DIR/.." && pwd)"

CONF_FILE="$COMP_DIR/config/display-wallpaper.conf"
OUTPUTS_FILE="$COMP_DIR/config/outputs.toml"
SERVICE_FILE="$COMP_DIR/systemd/tycho-wallpaper.service"
DAEMON_BIN="$COMP_DIR/bin/tycho-wallpaper-daemon"
VERIFY_BIN="$COMP_DIR/bin/tycho-display-wallpaper-verify.sh"
README_FILE="$COMP_DIR/README.md"

usage() {
    cat <<'EOF'
Usage: tycho-display-wallpaper-verify.sh --self-test | --help

Runs offline validation of the Project-Tycho display-wallpaper component:
  - Config defaults, outputs.toml multi-aspect profiles, and systemd unit
  - bash -n syntax, executable bits, and zero-eval/zero-python checks
  - --dry-run in solid-color and image modes
  - Exit 2 on invalid mode, invalid hex color, empty required fields, unknown flags
  - Exit 1 on missing image file or missing wallpaper binary in live mode
  - Live mock swaybg exec argv capture (including image paths with spaces)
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
            echo "tycho-display-wallpaper-verify.sh: unrecognized argument: $1" >&2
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

# 1. File presence and permissions
for f in "$CONF_FILE" "$OUTPUTS_FILE" "$SERVICE_FILE" "$DAEMON_BIN" "$VERIFY_BIN" "$README_FILE"; do
    [[ -f "$f" ]] || fail "missing required file: $f"
done
[[ -x "$DAEMON_BIN" ]] || fail "not executable: $DAEMON_BIN"
[[ -x "$VERIFY_BIN" ]] || fail "not executable: $VERIFY_BIN"
pass "required files present and scripts executable"

# 2. Syntax and forbidden-construct checks (zero eval, zero python, zero hardcoded /home/, swaymsg, COSMIC)
bash -n "$DAEMON_BIN" || fail "bash -n failed on $DAEMON_BIN"
bash -n "$VERIFY_BIN" || fail "bash -n failed on $VERIFY_BIN"

if grep -nE '^[[:space:]]*[^#]*\b(eval|python3?)\b' "$DAEMON_BIN" >/dev/null 2>&1; then
    fail "forbidden eval/python invocation detected in $DAEMON_BIN"
fi
if grep -nE '(^[[:space:]]*|[;|&(][[:space:]]*)(eval|python3?)([[:space:]]|$)' "$VERIFY_BIN" >/dev/null 2>&1; then
    fail "forbidden eval/python invocation detected in $VERIFY_BIN"
fi

for check_file in "$CONF_FILE" "$OUTPUTS_FILE" "$SERVICE_FILE" "$DAEMON_BIN" "$README_FILE"; do
    if grep -nE '(/home/|swaymsg|\bCOSMIC\b)' "$check_file" >/dev/null 2>&1; then
        fail "forbidden hardcoded /home/, swaymsg, or COSMIC reference in $check_file"
    fi
done
pass "bash -n and zero-eval/zero-python/hygiene checks"

# 3. Validate display-wallpaper.conf defaults
grep -qE '^TYCHO_WALLPAPER_BIN="swaybg"$' "$CONF_FILE" || fail "default TYCHO_WALLPAPER_BIN mismatch"
grep -qE '^TYCHO_WALLPAPER_OUTPUT="[*]"$' "$CONF_FILE" || fail "default TYCHO_WALLPAPER_OUTPUT mismatch"
grep -qE '^TYCHO_WALLPAPER_MODE="fill"$' "$CONF_FILE" || fail "default TYCHO_WALLPAPER_MODE mismatch"
grep -qE '^TYCHO_WALLPAPER_COLOR="#1a1d24"$' "$CONF_FILE" || fail "default TYCHO_WALLPAPER_COLOR mismatch"
grep -qE '^TYCHO_WALLPAPER_IMAGE=""$' "$CONF_FILE" || fail "default TYCHO_WALLPAPER_IMAGE mismatch"
grep -qE '^TYCHO_OUTPUT_PROFILES_FILE="/etc/tycho/outputs\.toml"$' "$CONF_FILE" || fail "default TYCHO_OUTPUT_PROFILES_FILE mismatch"
pass "display-wallpaper.conf defaults validated"

# 4. Validate outputs.toml schema and multi-aspect profiles (32:9, 21:9, 16:9)
grep -qE '^\[\[outputs\]\]$' "$OUTPUTS_FILE" || fail "outputs.toml missing active [[outputs]] table"
grep -qE 'connector[[:space:]]*=' "$OUTPUTS_FILE" || fail "outputs.toml missing connector field"
grep -qE 'physical_px[[:space:]]*=[[:space:]]*\[5120,[[:space:]]*1440\]' "$OUTPUTS_FILE" || fail "outputs.toml missing 32:9 5120x1440 profile"
grep -qE 'physical_px[[:space:]]*=[[:space:]]*\[3440,[[:space:]]*1440\]' "$OUTPUTS_FILE" || fail "outputs.toml missing 21:9 3440x1440 profile"
grep -qE 'physical_px[[:space:]]*=[[:space:]]*\[2560,[[:space:]]*1440\]' "$OUTPUTS_FILE" || fail "outputs.toml missing 16:9 2560x1440 profile"
grep -qE 'physical_px[[:space:]]*=[[:space:]]*\[1920,[[:space:]]*1080\]' "$OUTPUTS_FILE" || fail "outputs.toml missing 16:9 1920x1080 profile"
grep -qE 'refresh_mhz[[:space:]]*=' "$OUTPUTS_FILE" || fail "outputs.toml missing refresh_mhz field"
grep -qE 'scale[[:space:]]*=' "$OUTPUTS_FILE" || fail "outputs.toml missing scale field"
grep -qE 'position[[:space:]]*=' "$OUTPUTS_FILE" || fail "outputs.toml missing position field"
grep -qE '^vrr[[:space:]]*=[[:space:]]*"(off|on|fullscreen-only)"$' "$OUTPUTS_FILE" || fail "outputs.toml missing active vrr field (off|on|fullscreen-only)"
grep -qE '^allow_tearing[[:space:]]*=[[:space:]]*(true|false)$' "$OUTPUTS_FILE" || fail "outputs.toml missing active allow_tearing field (true|false)"
pass "outputs.toml multi-aspect profiles and OutputProfileConfig fields validated"

# 5. Validate systemd unit
grep -qE '^Description=Project-Tycho Wayland Background Wallpaper Daemon$' "$SERVICE_FILE" || fail "service Description mismatch"
grep -qE '^PartOf=tycho-session\.target$' "$SERVICE_FILE" || fail "service PartOf mismatch"
grep -qE '^After=tycho-session\.target$' "$SERVICE_FILE" || fail "service After mismatch"
grep -qE '^Type=simple$' "$SERVICE_FILE" || fail "service Type mismatch"
grep -qE '^ExecStart=/usr/bin/tycho-wallpaper-daemon$' "$SERVICE_FILE" || fail "service ExecStart mismatch"
grep -qE '^Restart=on-failure$' "$SERVICE_FILE" || fail "service Restart mismatch"
grep -qE '^RestartSec=2$' "$SERVICE_FILE" || fail "service RestartSec mismatch"
grep -qE '^WantedBy=tycho-session\.target$' "$SERVICE_FILE" || fail "service WantedBy mismatch"
pass "tycho-wallpaper.service unit directives validated"

# 6. --help exits 0
"$DAEMON_BIN" --help >/dev/null || fail "--help exited non-zero"
pass "--help exits 0"

# 7. --dry-run solid-color mode (default config)
DRY_SOLID="$(env -i PATH="$PATH" TYCHO_DISPLAY_WALLPAPER_CONFIG="$CONF_FILE" "$DAEMON_BIN" --dry-run)"
printf '%s\n' "$DRY_SOLID" | grep -qxF 'wallpaper_cmd=swaybg -o * -c #1a1d24' || fail "unexpected solid-color dry-run cmd: $DRY_SOLID"
printf '%s\n' "$DRY_SOLID" | grep -qxF 'output_profiles=/etc/tycho/outputs.toml' || fail "unexpected solid-color dry-run output_profiles: $DRY_SOLID"

# solid_color mode ignores TYCHO_WALLPAPER_IMAGE
DRY_FORCE_SOLID="$(env -i PATH="$PATH" TYCHO_DISPLAY_WALLPAPER_CONFIG="$CONF_FILE" \
    TYCHO_WALLPAPER_MODE="solid_color" \
    TYCHO_WALLPAPER_IMAGE="/tmp/ignored.png" \
    "$DAEMON_BIN" --dry-run)"
printf '%s\n' "$DRY_FORCE_SOLID" | grep -qxF 'wallpaper_cmd=swaybg -o * -c #1a1d24' || fail "solid_color mode should omit -i/-m: $DRY_FORCE_SOLID"
pass "--dry-run solid-color mode validated"

# 8. --dry-run image mode & precedence (config file + env override)
CUSTOM_CONF="$TMP_DIR/custom.conf"
cat >"$CUSTOM_CONF" <<'EOF'
TYCHO_WALLPAPER_BIN="custom-bg"
TYCHO_WALLPAPER_OUTPUT="DP-1"
TYCHO_WALLPAPER_MODE="fit"
TYCHO_WALLPAPER_COLOR="#102030"
TYCHO_WALLPAPER_IMAGE="/usr/share/backgrounds/tycho.png"
TYCHO_OUTPUT_PROFILES_FILE="/etc/tycho/custom-outputs.toml"
UNRELATED_IGNORED_KEY="should-be-ignored"
EOF

DRY_IMG="$(env -i PATH="$PATH" TYCHO_DISPLAY_WALLPAPER_CONFIG="$CUSTOM_CONF" \
    TYCHO_WALLPAPER_MODE="fill" \
    "$DAEMON_BIN" --dry-run)"
printf '%s\n' "$DRY_IMG" | grep -qxF 'wallpaper_cmd=custom-bg -o DP-1 -i /usr/share/backgrounds/tycho.png -m fill -c #102030' || fail "unexpected image dry-run cmd: $DRY_IMG"
printf '%s\n' "$DRY_IMG" | grep -qxF 'output_profiles=/etc/tycho/custom-outputs.toml' || fail "unexpected image dry-run output_profiles: $DRY_IMG"
pass "--dry-run image mode and config/env precedence validated"

# 9. Invalid inputs exit 2
expect_exit() {
    local expected_rc="$1"
    local label="$2"
    shift 2
    local actual_rc=0
    if "$@" >/dev/null 2>&1; then
        actual_rc=0
    else
        actual_rc=$?
    fi
    if [[ "$actual_rc" -ne "$expected_rc" ]]; then
        fail "$label: expected exit $expected_rc, got $actual_rc"
    fi
}

expect_exit 2 "unknown flag" env -i PATH="$PATH" "$DAEMON_BIN" --unknown-flag
expect_exit 2 "invalid mode" env -i PATH="$PATH" TYCHO_DISPLAY_WALLPAPER_CONFIG="$CONF_FILE" TYCHO_WALLPAPER_MODE="diagonal" "$DAEMON_BIN" --dry-run
expect_exit 2 "invalid hex missing hash" env -i PATH="$PATH" TYCHO_DISPLAY_WALLPAPER_CONFIG="$CONF_FILE" TYCHO_WALLPAPER_COLOR="1a1d24" "$DAEMON_BIN" --dry-run
expect_exit 2 "invalid hex short" env -i PATH="$PATH" TYCHO_DISPLAY_WALLPAPER_CONFIG="$CONF_FILE" TYCHO_WALLPAPER_COLOR="#12345" "$DAEMON_BIN" --dry-run
expect_exit 2 "invalid hex non-hex" env -i PATH="$PATH" TYCHO_DISPLAY_WALLPAPER_CONFIG="$CONF_FILE" TYCHO_WALLPAPER_COLOR="#zzzzzz" "$DAEMON_BIN" --dry-run
expect_exit 2 "empty binary" env -i PATH="$PATH" TYCHO_DISPLAY_WALLPAPER_CONFIG="$CONF_FILE" TYCHO_WALLPAPER_BIN="" "$DAEMON_BIN" --dry-run
expect_exit 2 "empty output" env -i PATH="$PATH" TYCHO_DISPLAY_WALLPAPER_CONFIG="$CONF_FILE" TYCHO_WALLPAPER_OUTPUT="" "$DAEMON_BIN" --dry-run
expect_exit 2 "missing explicit config" env -i PATH="$PATH" TYCHO_DISPLAY_WALLPAPER_CONFIG="$TMP_DIR/does-not-exist.conf" "$DAEMON_BIN" --dry-run
pass "invalid input exit 2 checks passed"

# 10. Live mode exit 1 on missing image file or missing wallpaper binary
MOCK_SWAYBG="$TMP_DIR/mock-swaybg"
cat >"$MOCK_SWAYBG" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail
: "${MOCK_ARGV_OUT:?}"
: >"$MOCK_ARGV_OUT"
for arg in "$@"; do
    printf '%s\n' "$arg" >>"$MOCK_ARGV_OUT"
done
EOF
chmod +x "$MOCK_SWAYBG"

expect_exit 1 "missing image file" env -i PATH="$PATH" \
    TYCHO_DISPLAY_WALLPAPER_CONFIG="$CONF_FILE" \
    TYCHO_WALLPAPER_BIN="$MOCK_SWAYBG" \
    TYCHO_WALLPAPER_MODE="fill" \
    TYCHO_WALLPAPER_IMAGE="$TMP_DIR/nonexistent wallpaper.png" \
    "$DAEMON_BIN"

expect_exit 1 "missing wallpaper binary in PATH" env -i PATH="$PATH" \
    TYCHO_DISPLAY_WALLPAPER_CONFIG="$CONF_FILE" \
    TYCHO_WALLPAPER_BIN="tycho-nonexistent-wallpaper-bin-999" \
    "$DAEMON_BIN"

expect_exit 1 "missing wallpaper binary by path" env -i PATH="$PATH" \
    TYCHO_DISPLAY_WALLPAPER_CONFIG="$CONF_FILE" \
    TYCHO_WALLPAPER_BIN="$TMP_DIR/no-such-bin" \
    "$DAEMON_BIN"
pass "missing image and missing binary exit 1 checks passed"

# 11. Live mock swaybg exec argv capture (solid-color and spaced image path)
ARGV_SOLID_OUT="$TMP_DIR/argv-solid.txt"
env -i PATH="$PATH" \
    MOCK_ARGV_OUT="$ARGV_SOLID_OUT" \
    TYCHO_DISPLAY_WALLPAPER_CONFIG="$CONF_FILE" \
    TYCHO_WALLPAPER_BIN="$MOCK_SWAYBG" \
    "$DAEMON_BIN"

EXPECTED_SOLID="$TMP_DIR/expected-solid.txt"
printf '%s\n' "-o" "*" "-c" "#1a1d24" >"$EXPECTED_SOLID"
diff -u "$EXPECTED_SOLID" "$ARGV_SOLID_OUT" || fail "live solid-color exec argv mismatch"

SPACED_IMG="$TMP_DIR/tycho bg 32x9.png"
printf 'PNG' >"$SPACED_IMG"
ARGV_IMG_OUT="$TMP_DIR/argv-img.txt"
env -i PATH="$PATH" \
    MOCK_ARGV_OUT="$ARGV_IMG_OUT" \
    TYCHO_DISPLAY_WALLPAPER_CONFIG="$CONF_FILE" \
    TYCHO_WALLPAPER_BIN="$MOCK_SWAYBG" \
    TYCHO_WALLPAPER_OUTPUT="DP-1" \
    TYCHO_WALLPAPER_MODE="fill" \
    TYCHO_WALLPAPER_COLOR="#223344" \
    TYCHO_WALLPAPER_IMAGE="$SPACED_IMG" \
    "$DAEMON_BIN"

EXPECTED_IMG="$TMP_DIR/expected-img.txt"
printf '%s\n' "-o" "DP-1" "-i" "$SPACED_IMG" "-m" "fill" "-c" "#223344" >"$EXPECTED_IMG"
diff -u "$EXPECTED_IMG" "$ARGV_IMG_OUT" || fail "live spaced-image exec argv mismatch"
pass "live mock swaybg exec argv capture (including spaced image path) passed"

echo "ALL display-wallpaper self-tests PASSED"
