#!/usr/bin/env bash
set -euo pipefail

# Offline self-test verifier for Project-Tycho input-config component.

SCRIPT_DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
COMP_DIR="$(cd -- "$SCRIPT_DIR/.." && pwd)"

CONF_FILE="$COMP_DIR/config/input.conf"
SERVICE_FILE="$COMP_DIR/systemd/tycho-input.service"
APPLY_BIN="$COMP_DIR/bin/tycho-input-apply"
VERIFY_BIN="$COMP_DIR/bin/tycho-input-verify.sh"
README_FILE="$COMP_DIR/README.md"

usage() {
    cat <<'EOF'
Usage: tycho-input-verify.sh --self-test | --help

Runs offline validation of the Project-Tycho input-config component:
  - Config defaults and systemd user service unit invariants
  - bash -n syntax, executable bits, and zero-eval/zero-python/hygiene checks
  - --dry-run with default (IME off) and IME on (fcitx5)
  - Exit 2 on out-of-range TYCHO_POINTER_ACCEL_SPEED (1.5, -1.5), invalid
    profile, invalid repeat rate (0), empty layout, and unknown flags
  - Mock systemctl / dbus-update-activation-environment live propagation
  - Foreground-blocking mock fcitx5 non-blocking activation (< 3s) and
    missing fcitx5 binary exit 1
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
            echo "tycho-input-verify.sh: unrecognized argument: $1" >&2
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
BG_PIDS=()
cleanup() {
    local pid
    for pid in "${BG_PIDS[@]:-}"; do
        if [[ -n "$pid" ]] && kill -0 "$pid" 2>/dev/null; then
            kill "$pid" 2>/dev/null || true
            wait "$pid" 2>/dev/null || true
        fi
    done
    rm -rf "$TMP_DIR"
}
trap cleanup EXIT

# 1. File presence and permissions
for f in "$CONF_FILE" "$SERVICE_FILE" "$APPLY_BIN" "$VERIFY_BIN" "$README_FILE"; do
    [[ -f "$f" ]] || fail "missing required file: $f"
done
[[ -x "$APPLY_BIN" ]] || fail "not executable: $APPLY_BIN"
[[ -x "$VERIFY_BIN" ]] || fail "not executable: $VERIFY_BIN"
pass "required files present and scripts executable"

# 2. Syntax and forbidden-construct checks
bash -n "$APPLY_BIN" || fail "bash -n failed on $APPLY_BIN"
bash -n "$VERIFY_BIN" || fail "bash -n failed on $VERIFY_BIN"

if grep -nE '^[[:space:]]*[^#]*\b(eval|python3?)\b' "$APPLY_BIN" >/dev/null 2>&1; then
    fail "forbidden eval/python invocation detected in $APPLY_BIN"
fi
if grep -nE '(^[[:space:]]*|[;|&(][[:space:]]*)(eval|python3?)([[:space:]]|$)' "$VERIFY_BIN" >/dev/null 2>&1; then
    fail "forbidden eval/python invocation detected in $VERIFY_BIN"
fi

for check_file in "$CONF_FILE" "$SERVICE_FILE" "$APPLY_BIN" "$README_FILE"; do
    if grep -nE '(/home/|swaymsg|\bCOSMIC\b)' "$check_file" >/dev/null 2>&1; then
        fail "forbidden hardcoded /home/, swaymsg, or COSMIC reference in $check_file"
    fi
done
pass "bash -n and zero-eval/zero-python/hygiene checks"

# 3. Validate input.conf defaults
grep -qE '^TYCHO_XKB_RULES="evdev"$' "$CONF_FILE" || fail "default TYCHO_XKB_RULES mismatch"
grep -qE '^TYCHO_XKB_MODEL="pc105"$' "$CONF_FILE" || fail "default TYCHO_XKB_MODEL mismatch"
grep -qE '^TYCHO_XKB_LAYOUT="us"$' "$CONF_FILE" || fail "default TYCHO_XKB_LAYOUT mismatch"
grep -qE '^TYCHO_XKB_VARIANT=""$' "$CONF_FILE" || fail "default TYCHO_XKB_VARIANT mismatch"
grep -qE '^TYCHO_XKB_OPTIONS=""$' "$CONF_FILE" || fail "default TYCHO_XKB_OPTIONS mismatch"
grep -qE '^TYCHO_KB_REPEAT_DELAY_MS="300"$' "$CONF_FILE" || fail "default TYCHO_KB_REPEAT_DELAY_MS mismatch"
grep -qE '^TYCHO_KB_REPEAT_RATE="30"$' "$CONF_FILE" || fail "default TYCHO_KB_REPEAT_RATE mismatch"
grep -qE '^TYCHO_POINTER_ACCEL_PROFILE="flat"$' "$CONF_FILE" || fail "default TYCHO_POINTER_ACCEL_PROFILE mismatch"
grep -qE '^TYCHO_POINTER_ACCEL_SPEED="0\.0"$' "$CONF_FILE" || fail "default TYCHO_POINTER_ACCEL_SPEED mismatch"
grep -qE '^TYCHO_POINTER_NATURAL_SCROLL="0"$' "$CONF_FILE" || fail "default TYCHO_POINTER_NATURAL_SCROLL mismatch"
grep -qE '^TYCHO_TOUCHPAD_TAP_TO_CLICK="1"$' "$CONF_FILE" || fail "default TYCHO_TOUCHPAD_TAP_TO_CLICK mismatch"
grep -qE '^TYCHO_IME_ENABLE="0"$' "$CONF_FILE" || fail "default TYCHO_IME_ENABLE mismatch"
grep -qE '^TYCHO_IME_BACKEND="fcitx5"$' "$CONF_FILE" || fail "default TYCHO_IME_BACKEND mismatch"
pass "input.conf defaults validated"

# 4. Validate systemd user unit
grep -qE '^Description=Project-Tycho Input & Keymap Configuration Init$' "$SERVICE_FILE" || fail "service Description mismatch"
grep -qE '^PartOf=tycho-session\.target$' "$SERVICE_FILE" || fail "service PartOf mismatch"
grep -qE '^After=tycho-session\.target$' "$SERVICE_FILE" || fail "service After mismatch"
grep -qE '^Type=oneshot$' "$SERVICE_FILE" || fail "service Type mismatch"
grep -qE '^RemainAfterExit=yes$' "$SERVICE_FILE" || fail "service RemainAfterExit mismatch"
grep -qE '^ExecStart=/usr/bin/tycho-input-apply$' "$SERVICE_FILE" || fail "service ExecStart mismatch"
grep -qE '^WantedBy=tycho-session\.target$' "$SERVICE_FILE" || fail "service WantedBy mismatch"
pass "tycho-input.service unit validated"

# 5. --dry-run default (IME off)
dry_default="$(env -i PATH="$PATH" TYCHO_INPUT_CONFIG="$CONF_FILE" "$APPLY_BIN" --dry-run)"
grep -qxF 'XKB_DEFAULT_RULES=evdev' <<<"$dry_default" || fail "dry-run missing XKB_DEFAULT_RULES"
grep -qxF 'XKB_DEFAULT_MODEL=pc105' <<<"$dry_default" || fail "dry-run missing XKB_DEFAULT_MODEL"
grep -qxF 'XKB_DEFAULT_LAYOUT=us' <<<"$dry_default" || fail "dry-run missing XKB_DEFAULT_LAYOUT"
grep -qxF 'TYCHO_KB_REPEAT_DELAY_MS=300' <<<"$dry_default" || fail "dry-run missing TYCHO_KB_REPEAT_DELAY_MS"
grep -qxF 'TYCHO_KB_REPEAT_RATE=30' <<<"$dry_default" || fail "dry-run missing TYCHO_KB_REPEAT_RATE"
grep -qxF 'TYCHO_POINTER_ACCEL_PROFILE=flat' <<<"$dry_default" || fail "dry-run missing TYCHO_POINTER_ACCEL_PROFILE"
grep -qxF 'TYCHO_POINTER_ACCEL_SPEED=0.0' <<<"$dry_default" || fail "dry-run missing TYCHO_POINTER_ACCEL_SPEED"
grep -qxF 'TYCHO_POINTER_NATURAL_SCROLL=0' <<<"$dry_default" || fail "dry-run missing TYCHO_POINTER_NATURAL_SCROLL"
grep -qxF 'TYCHO_TOUCHPAD_TAP_TO_CLICK=1' <<<"$dry_default" || fail "dry-run missing TYCHO_TOUCHPAD_TAP_TO_CLICK"
grep -qxF 'ime_cmd=none' <<<"$dry_default" || fail "dry-run default ime_cmd should be none"
if grep -qE '^(XKB_DEFAULT_VARIANT|XKB_DEFAULT_OPTIONS|QT_IM_MODULE|XMODIFIERS|SDL_IM_MODULE|GTK_IM_MODULE)=' <<<"$dry_default"; then
    fail "dry-run default unexpectedly emitted optional or IME vars"
fi
pass "--dry-run default (IME off) verified"

# 6. --dry-run with IME on and optional variant/options
dry_ime="$(env -i PATH="$PATH" TYCHO_INPUT_CONFIG="$CONF_FILE" \
    TYCHO_XKB_VARIANT="colemak" \
    TYCHO_XKB_OPTIONS="ctrl:nocaps" \
    TYCHO_IME_ENABLE="1" \
    TYCHO_IME_BACKEND="fcitx5" \
    "$APPLY_BIN" --dry-run)"
grep -qxF 'XKB_DEFAULT_VARIANT=colemak' <<<"$dry_ime" || fail "dry-run IME missing XKB_DEFAULT_VARIANT"
grep -qxF 'XKB_DEFAULT_OPTIONS=ctrl:nocaps' <<<"$dry_ime" || fail "dry-run IME missing XKB_DEFAULT_OPTIONS"
grep -qxF 'QT_IM_MODULE=fcitx' <<<"$dry_ime" || fail "dry-run IME missing QT_IM_MODULE=fcitx"
grep -qxF 'XMODIFIERS=@im=fcitx' <<<"$dry_ime" || fail "dry-run IME missing XMODIFIERS=@im=fcitx"
grep -qxF 'SDL_IM_MODULE=fcitx' <<<"$dry_ime" || fail "dry-run IME missing SDL_IM_MODULE=fcitx"
grep -qxF 'ime_cmd=fcitx5 -d' <<<"$dry_ime" || fail "dry-run IME missing ime_cmd=fcitx5 -d"
if grep -qE '^GTK_IM_MODULE=' <<<"$dry_ime"; then
    fail "dry-run IME must not force GTK_IM_MODULE on Wayland GTK 4"
fi
pass "--dry-run IME on (fcitx5) verified"

# 7. Validation rejection checks (expect exit 2)
expect_exit2() {
    local desc="$1"
    shift
    local rc=0
    "$@" >/dev/null 2>&1 || rc=$?
    [[ "$rc" -eq 2 ]] || fail "$desc: expected exit 2, got $rc"
}

expect_exit2 "speed > 1.0 (1.5)" env -i PATH="$PATH" TYCHO_INPUT_CONFIG="$CONF_FILE" TYCHO_POINTER_ACCEL_SPEED="1.5" "$APPLY_BIN" --dry-run
expect_exit2 "speed < -1.0 (-1.5)" env -i PATH="$PATH" TYCHO_INPUT_CONFIG="$CONF_FILE" TYCHO_POINTER_ACCEL_SPEED="-1.5" "$APPLY_BIN" --dry-run
expect_exit2 "non-numeric speed" env -i PATH="$PATH" TYCHO_INPUT_CONFIG="$CONF_FILE" TYCHO_POINTER_ACCEL_SPEED="fast" "$APPLY_BIN" --dry-run
expect_exit2 "invalid accel profile" env -i PATH="$PATH" TYCHO_INPUT_CONFIG="$CONF_FILE" TYCHO_POINTER_ACCEL_PROFILE="turbo" "$APPLY_BIN" --dry-run
expect_exit2 "invalid repeat rate 0" env -i PATH="$PATH" TYCHO_INPUT_CONFIG="$CONF_FILE" TYCHO_KB_REPEAT_RATE="0" "$APPLY_BIN" --dry-run
expect_exit2 "invalid repeat delay 0" env -i PATH="$PATH" TYCHO_INPUT_CONFIG="$CONF_FILE" TYCHO_KB_REPEAT_DELAY_MS="0" "$APPLY_BIN" --dry-run
expect_exit2 "empty XKB layout" env -i PATH="$PATH" TYCHO_INPUT_CONFIG="$CONF_FILE" TYCHO_XKB_LAYOUT="" "$APPLY_BIN" --dry-run
expect_exit2 "invalid IME backend" env -i PATH="$PATH" TYCHO_INPUT_CONFIG="$CONF_FILE" TYCHO_IME_BACKEND="ibus" "$APPLY_BIN" --dry-run
expect_exit2 "unknown flag" env -i PATH="$PATH" TYCHO_INPUT_CONFIG="$CONF_FILE" "$APPLY_BIN" --not-a-real-flag
pass "validation rejection checks (exit 2) verified"

# 8. Live propagation with mock systemctl & dbus-update-activation-environment
MOCK_BIN_DIR="$TMP_DIR/bin"
mkdir -p "$MOCK_BIN_DIR"
SYSCTL_LOG="$TMP_DIR/systemctl.log"
DBUS_LOG="$TMP_DIR/dbus.log"

cat >"$MOCK_BIN_DIR/mock-systemctl" <<EOF
#!/usr/bin/env bash
printf '%s\n' "\$*" >"$SYSCTL_LOG"
printf 'ENV_XKB_LAYOUT=%s\n' "\${XKB_DEFAULT_LAYOUT:-}" >>"$SYSCTL_LOG"
EOF
chmod +x "$MOCK_BIN_DIR/mock-systemctl"

cat >"$MOCK_BIN_DIR/mock-dbus" <<EOF
#!/usr/bin/env bash
printf '%s\n' "\$*" >"$DBUS_LOG"
EOF
chmod +x "$MOCK_BIN_DIR/mock-dbus"

live_out="$(env -i PATH="$PATH" \
    TYCHO_INPUT_CONFIG="$CONF_FILE" \
    TYCHO_SYSTEMCTL_BIN="$MOCK_BIN_DIR/mock-systemctl" \
    TYCHO_DBUS_UPDATE_BIN="$MOCK_BIN_DIR/mock-dbus" \
    "$APPLY_BIN" --print-env)"

grep -qF -- '--user import-environment XKB_DEFAULT_RULES XKB_DEFAULT_MODEL XKB_DEFAULT_LAYOUT' "$SYSCTL_LOG" || fail "mock systemctl args mismatch"
grep -qF -- 'TYCHO_POINTER_ACCEL_PROFILE TYCHO_POINTER_ACCEL_SPEED' "$SYSCTL_LOG" || fail "mock systemctl missing libinput keys"
grep -qxF 'ENV_XKB_LAYOUT=us' "$SYSCTL_LOG" || fail "mock systemctl did not receive exported XKB_DEFAULT_LAYOUT"
grep -qF -- '--systemd XKB_DEFAULT_RULES=evdev XKB_DEFAULT_MODEL=pc105 XKB_DEFAULT_LAYOUT=us' "$DBUS_LOG" || fail "mock dbus-update-activation-environment args mismatch"
grep -qxF 'TYCHO_POINTER_ACCEL_PROFILE=flat' <<<"$live_out" || fail "--print-env missing TYCHO_POINTER_ACCEL_PROFILE=flat"
pass "live systemctl and dbus-update-activation-environment propagation verified"

# 9. Foreground-blocking mock fcitx5 non-blocking activation (< 3s)
FCITX_PID_FILE="$TMP_DIR/fcitx5.pid"
FCITX_ARGS_FILE="$TMP_DIR/fcitx5.args"
cat >"$MOCK_BIN_DIR/mock-fcitx5" <<EOF
#!/usr/bin/env bash
echo "\$\$" >"$FCITX_PID_FILE"
printf '%s\n' "\$*" >"$FCITX_ARGS_FILE"
sleep 30
EOF
chmod +x "$MOCK_BIN_DIR/mock-fcitx5"

start_sec=$SECONDS
ime_live_out="$(env -i PATH="$PATH" \
    TYCHO_INPUT_CONFIG="$CONF_FILE" \
    TYCHO_IME_ENABLE="1" \
    TYCHO_IME_BACKEND="fcitx5" \
    TYCHO_FCITX5_BIN="$MOCK_BIN_DIR/mock-fcitx5" \
    TYCHO_SYSTEMCTL_BIN="$MOCK_BIN_DIR/mock-systemctl" \
    TYCHO_DBUS_UPDATE_BIN="$MOCK_BIN_DIR/mock-dbus" \
    "$APPLY_BIN" --print-env)"
elapsed_sec=$((SECONDS - start_sec))

if [[ -f "$FCITX_PID_FILE" ]]; then
    BG_PIDS+=("$(cat "$FCITX_PID_FILE")")
fi

[[ "$elapsed_sec" -lt 3 ]] || fail "fcitx5 activation blocked too long (${elapsed_sec}s >= 3s)"
[[ -f "$FCITX_ARGS_FILE" ]] || fail "mock fcitx5 was not invoked"
grep -qxF -- '-d' "$FCITX_ARGS_FILE" || fail "mock fcitx5 did not receive -d flag"
grep -qxF 'QT_IM_MODULE=fcitx' <<<"$ime_live_out" || fail "IME live --print-env missing QT_IM_MODULE=fcitx"
grep -qxF 'XMODIFIERS=@im=fcitx' <<<"$ime_live_out" || fail "IME live --print-env missing XMODIFIERS=@im=fcitx"
grep -qxF 'SDL_IM_MODULE=fcitx' <<<"$ime_live_out" || fail "IME live --print-env missing SDL_IM_MODULE=fcitx"
pass "non-blocking fcitx5 activation (< 3s) verified"

# 10. Missing fcitx5 binary exits 1 with clear stderr
missing_rc=0
missing_err="$(env -i PATH="$PATH" \
    TYCHO_INPUT_CONFIG="$CONF_FILE" \
    TYCHO_IME_ENABLE="1" \
    TYCHO_IME_BACKEND="fcitx5" \
    TYCHO_FCITX5_BIN="$TMP_DIR/nonexistent-fcitx5" \
    "$APPLY_BIN" --no-systemd 2>&1)" || missing_rc=$?
[[ "$missing_rc" -eq 1 ]] || fail "missing fcitx5 binary: expected exit 1, got $missing_rc"
grep -qiF 'fcitx5' <<<"$missing_err" || fail "missing fcitx5 stderr lacks actionable message: $missing_err"
pass "missing fcitx5 binary exit 1 verified"

echo "ALL INPUT-CONFIG SELF-TESTS PASSED"
