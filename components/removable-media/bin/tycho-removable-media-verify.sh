#!/usr/bin/env bash
set -euo pipefail

# Offline verification script for Project-Tycho removable-media component.

usage() {
    cat <<'EOF'
Usage: tycho-removable-media-verify.sh [--self-test] [--help|-h]

Validates the Project-Tycho removable-media configuration, systemd user unit,
headless automount daemon launcher, and safe udisksctl CLI wrapper offline.

Options:
  --self-test  Run all offline verification checks and exit 0 on success.
  -h, --help   Show this help message and exit.
EOF
}

RUN_SELF_TEST=0
while [[ $# -gt 0 ]]; do
    case "$1" in
        -h|--help)
            usage
            exit 0
            ;;
        --self-test)
            RUN_SELF_TEST=1
            shift
            ;;
        *)
            echo "tycho-removable-media-verify.sh: unrecognized argument: $1" >&2
            usage >&2
            exit 2
            ;;
    esac
done

if [[ "$RUN_SELF_TEST" -ne 1 ]]; then
    usage >&2
    exit 2
fi

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
COMP_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"

README_FILE="$COMP_DIR/README.md"
CONF_FILE="$COMP_DIR/config/removable-media.conf"
SERVICE_FILE="$COMP_DIR/systemd/tycho-removable-media.service"
DAEMON_BIN="$COMP_DIR/bin/tycho-removable-media-daemon"
CTL_BIN="$COMP_DIR/bin/tycho-removable-media-ctl"
VERIFY_BIN="$COMP_DIR/bin/tycho-removable-media-verify.sh"

FAILURES=0

pass() {
    printf '[PASS] %s\n' "$1"
}

fail() {
    printf '[FAIL] %s\n' "$1" >&2
    FAILURES=$((FAILURES + 1))
}

assert_grep() {
    local label="$1"
    local pattern="$2"
    local target="$3"
    if grep -qE "$pattern" "$target"; then
        pass "$label"
    else
        fail "$label (pattern '$pattern' not found in $target)"
    fi
}

assert_exit_code() {
    local label="$1"
    local expected_rc="$2"
    shift 2
    local actual_rc=0
    "$@" >/dev/null 2>&1 || actual_rc=$?
    if [[ "$actual_rc" -eq "$expected_rc" ]]; then
        pass "$label"
    else
        fail "$label (expected exit $expected_rc, got $actual_rc)"
    fi
}

# 1. File existence & executable permissions.
for f in "$README_FILE" "$CONF_FILE" "$SERVICE_FILE" "$DAEMON_BIN" "$CTL_BIN" "$VERIFY_BIN"; do
    if [[ -f "$f" ]]; then
        pass "file exists: ${f#"$COMP_DIR/"}"
    else
        fail "missing file: $f"
    fi
done

for exe in "$DAEMON_BIN" "$CTL_BIN" "$VERIFY_BIN"; do
    if [[ -x "$exe" ]]; then
        pass "executable bit set: ${exe#"$COMP_DIR/"}"
    else
        fail "not executable: $exe"
    fi
done

# 2. Config defaults check.
assert_grep "conf default TYCHO_AUTOMOUNT_BIN=udiskie" '^TYCHO_AUTOMOUNT_BIN="udiskie"$' "$CONF_FILE"
assert_grep "conf default TYCHO_AUTOMOUNT_ENABLE=1" '^TYCHO_AUTOMOUNT_ENABLE="1"$' "$CONF_FILE"
assert_grep "conf default TYCHO_AUTOMOUNT_NOTIFY=1" '^TYCHO_AUTOMOUNT_NOTIFY="1"$' "$CONF_FILE"
assert_grep "conf default TYCHO_AUTOMOUNT_SMART_TRAY=0" '^TYCHO_AUTOMOUNT_SMART_TRAY="0"$' "$CONF_FILE"
assert_grep "conf default TYCHO_UDISKSCTL_BIN=udisksctl" '^TYCHO_UDISKSCTL_BIN="udisksctl"$' "$CONF_FILE"
assert_grep "conf default TYCHO_MOUNT_ROOT=/run/media" '^TYCHO_MOUNT_ROOT="/run/media"$' "$CONF_FILE"

# 3. Systemd user service directives check.
assert_grep "unit Description" '^Description=Project-Tycho Headless Removable Media Automount Daemon$' "$SERVICE_FILE"
assert_grep "unit PartOf" '^PartOf=tycho-session\.target$' "$SERVICE_FILE"
assert_grep "unit After" '^After=tycho-session\.target tycho-polkit-agent\.service$' "$SERVICE_FILE"
assert_grep "service Type" '^Type=simple$' "$SERVICE_FILE"
assert_grep "service ExecStart" '^ExecStart=/usr/bin/tycho-removable-media-daemon$' "$SERVICE_FILE"
assert_grep "service Restart" '^Restart=on-failure$' "$SERVICE_FILE"
assert_grep "service RestartSec" '^RestartSec=2$' "$SERVICE_FILE"
assert_grep "install WantedBy" '^WantedBy=tycho-session\.target$' "$SERVICE_FILE"

# 4. Bash syntax & zero-eval / zero-python checks.
for script in "$DAEMON_BIN" "$CTL_BIN" "$VERIFY_BIN"; do
    if bash -n "$script"; then
        pass "bash -n clean: ${script#"$COMP_DIR/"}"
    else
        fail "bash -n failed: $script"
    fi
done

for script in "$DAEMON_BIN" "$CTL_BIN"; do
    if grep -vE '^[[:space:]]*#' "$script" | grep -qE '(^|[^[:alnum:]_])(eval|python|python3)([^[:alnum:]_]|$)'; then
        fail "prohibited eval/python invocation found in $script"
    else
        pass "zero eval/python in ${script#"$COMP_DIR/"}"
    fi
done

# 5. Daemon --dry-run checks (defaults + env overrides).
DAEMON_DRY="$(
    env -u TYCHO_AUTOMOUNT_BIN -u TYCHO_AUTOMOUNT_ENABLE -u TYCHO_AUTOMOUNT_NOTIFY \
        -u TYCHO_AUTOMOUNT_SMART_TRAY -u TYCHO_MOUNT_ROOT \
        TYCHO_REMOVABLE_MEDIA_CONFIG="$CONF_FILE" \
        "$DAEMON_BIN" --dry-run
)"
if printf '%s\n' "$DAEMON_DRY" | grep -qxF 'automount_cmd=udiskie --automount --notify --no-tray --no-file-manager' &&
   printf '%s\n' "$DAEMON_DRY" | grep -qxF 'mount_root=/run/media'; then
    pass "daemon --dry-run defaults"
else
    fail "daemon --dry-run defaults unexpected output: $DAEMON_DRY"
fi

DAEMON_DRY_OVR="$(
    TYCHO_REMOVABLE_MEDIA_CONFIG="$CONF_FILE" \
    TYCHO_AUTOMOUNT_ENABLE=0 \
    TYCHO_AUTOMOUNT_NOTIFY=0 \
    TYCHO_AUTOMOUNT_SMART_TRAY=1 \
    TYCHO_MOUNT_ROOT="/media" \
        "$DAEMON_BIN" --dry-run
)"
if printf '%s\n' "$DAEMON_DRY_OVR" | grep -qxF 'automount_cmd=udiskie --no-automount --no-notify --smart-tray --no-file-manager' &&
   printf '%s\n' "$DAEMON_DRY_OVR" | grep -qxF 'mount_root=/media'; then
    pass "daemon --dry-run env overrides"
else
    fail "daemon --dry-run env overrides unexpected output: $DAEMON_DRY_OVR"
fi

# 6. Ctl --dry-run checks (list, mount, unmount, eject).
CTL_LIST_DRY="$(
    env -u TYCHO_UDISKSCTL_BIN TYCHO_REMOVABLE_MEDIA_CONFIG="$CONF_FILE" \
        "$CTL_BIN" list --dry-run
)"
if [[ "$CTL_LIST_DRY" == "ctl_cmd=udisksctl status" ]]; then
    pass "ctl list --dry-run"
else
    fail "ctl list --dry-run unexpected output: $CTL_LIST_DRY"
fi

CTL_MOUNT_DRY="$(
    env -u TYCHO_UDISKSCTL_BIN TYCHO_REMOVABLE_MEDIA_CONFIG="$CONF_FILE" \
        "$CTL_BIN" mount /dev/sdb1 --dry-run
)"
if [[ "$CTL_MOUNT_DRY" == "ctl_cmd=udisksctl mount -b /dev/sdb1" ]]; then
    pass "ctl mount --dry-run"
else
    fail "ctl mount --dry-run unexpected output: $CTL_MOUNT_DRY"
fi

CTL_MOUNT_NI_DRY="$(
    env -u TYCHO_UDISKSCTL_BIN TYCHO_REMOVABLE_MEDIA_CONFIG="$CONF_FILE" \
        "$CTL_BIN" mount /dev/sdb1 --no-user-interaction --dry-run
)"
if [[ "$CTL_MOUNT_NI_DRY" == "ctl_cmd=udisksctl mount --no-user-interaction -b /dev/sdb1" ]]; then
    pass "ctl mount --no-user-interaction --dry-run"
else
    fail "ctl mount --no-user-interaction --dry-run unexpected output: $CTL_MOUNT_NI_DRY"
fi

CTL_UNMOUNT_DRY="$(
    env -u TYCHO_UDISKSCTL_BIN TYCHO_REMOVABLE_MEDIA_CONFIG="$CONF_FILE" \
        "$CTL_BIN" unmount /dev/sdb1 --dry-run
)"
if [[ "$CTL_UNMOUNT_DRY" == "ctl_cmd=udisksctl unmount -b /dev/sdb1" ]]; then
    pass "ctl unmount --dry-run"
else
    fail "ctl unmount --dry-run unexpected output: $CTL_UNMOUNT_DRY"
fi

CTL_EJECT_DRY="$(
    env -u TYCHO_UDISKSCTL_BIN TYCHO_REMOVABLE_MEDIA_CONFIG="$CONF_FILE" \
        "$CTL_BIN" eject /dev/sdb1 --no-user-interaction --dry-run
)"
if printf '%s\n' "$CTL_EJECT_DRY" | grep -qxF 'unmount_cmd=udisksctl unmount --no-user-interaction -b /dev/sdb1' &&
   printf '%s\n' "$CTL_EJECT_DRY" | grep -qxF 'power_off_cmd=udisksctl power-off --no-user-interaction -b /dev/sdb1'; then
    pass "ctl eject --dry-run"
else
    fail "ctl eject --dry-run unexpected output: $CTL_EJECT_DRY"
fi

BY_ID_DEV="/dev/disk/by-id/usb-SanDisk_Ultra-0:0-part1"
CTL_BY_ID_MOUNT_DRY="$(
    env -u TYCHO_UDISKSCTL_BIN TYCHO_REMOVABLE_MEDIA_CONFIG="$CONF_FILE" \
        "$CTL_BIN" mount "$BY_ID_DEV" --dry-run
)"
if [[ "$CTL_BY_ID_MOUNT_DRY" == "ctl_cmd=udisksctl mount -b $BY_ID_DEV" ]]; then
    pass "ctl mount by-id colon path --dry-run"
else
    fail "ctl mount by-id colon path --dry-run unexpected output: $CTL_BY_ID_MOUNT_DRY"
fi

BY_PATH_DEV="/dev/disk/by-path/pci-0000:00:14.0-usb-0:1:1.0-scsi-0:0:0:0-part1"
CTL_BY_PATH_UNMOUNT_DRY="$(
    env -u TYCHO_UDISKSCTL_BIN TYCHO_REMOVABLE_MEDIA_CONFIG="$CONF_FILE" \
        "$CTL_BIN" unmount "$BY_PATH_DEV" --dry-run
)"
if [[ "$CTL_BY_PATH_UNMOUNT_DRY" == "ctl_cmd=udisksctl unmount -b $BY_PATH_DEV" ]]; then
    pass "ctl unmount by-path colon path --dry-run"
else
    fail "ctl unmount by-path colon path --dry-run unexpected output: $CTL_BY_PATH_UNMOUNT_DRY"
fi

CTL_BY_PATH_EJECT_DRY="$(
    env -u TYCHO_UDISKSCTL_BIN TYCHO_REMOVABLE_MEDIA_CONFIG="$CONF_FILE" \
        "$CTL_BIN" eject "$BY_PATH_DEV" --dry-run
)"
if printf '%s\n' "$CTL_BY_PATH_EJECT_DRY" | grep -qxF "unmount_cmd=udisksctl unmount -b $BY_PATH_DEV" &&
   printf '%s\n' "$CTL_BY_PATH_EJECT_DRY" | grep -qxF "power_off_cmd=udisksctl power-off -b $BY_PATH_DEV"; then
    pass "ctl eject by-path colon path --dry-run"
else
    fail "ctl eject by-path colon path --dry-run unexpected output: $CTL_BY_PATH_EJECT_DRY"
fi

# 7. Exit 2 validation checks (invalid flags, booleans, device paths).
assert_exit_code "daemon unknown flag exits 2" 2 "$DAEMON_BIN" --bogus-flag
assert_exit_code "daemon invalid TYCHO_AUTOMOUNT_ENABLE exits 2" 2 \
    env TYCHO_REMOVABLE_MEDIA_CONFIG="$CONF_FILE" TYCHO_AUTOMOUNT_ENABLE=yes "$DAEMON_BIN" --dry-run
assert_exit_code "daemon invalid TYCHO_AUTOMOUNT_NOTIFY exits 2" 2 \
    env TYCHO_REMOVABLE_MEDIA_CONFIG="$CONF_FILE" TYCHO_AUTOMOUNT_NOTIFY=2 "$DAEMON_BIN" --dry-run
assert_exit_code "daemon invalid TYCHO_AUTOMOUNT_SMART_TRAY exits 2" 2 \
    env TYCHO_REMOVABLE_MEDIA_CONFIG="$CONF_FILE" TYCHO_AUTOMOUNT_SMART_TRAY=true "$DAEMON_BIN" --dry-run
assert_exit_code "daemon unreadable config exits 2" 2 \
    env TYCHO_REMOVABLE_MEDIA_CONFIG="/nonexistent/removable-media.conf" "$DAEMON_BIN" --dry-run

assert_exit_code "ctl missing subcommand exits 2" 2 "$CTL_BIN"
assert_exit_code "ctl unknown subcommand exits 2" 2 "$CTL_BIN" bogus
assert_exit_code "ctl unknown flag exits 2" 2 "$CTL_BIN" list --bogus-flag
assert_exit_code "ctl missing device exits 2" 2 "$CTL_BIN" mount
assert_exit_code "ctl traversal device path exits 2" 2 "$CTL_BIN" mount /dev/../etc/passwd --dry-run
assert_exit_code "ctl bare device name exits 2" 2 "$CTL_BIN" mount sdb1 --dry-run
assert_exit_code "ctl non-/dev path exits 2" 2 "$CTL_BIN" unmount /tmp/sdb1 --dry-run
assert_exit_code "ctl shell metachar device exits 2" 2 "$CTL_BIN" eject '/dev/sdb1;id' --dry-run

# 8. Temporary sandbox for binary path checks and live mock tests.
TMP_ROOT="$(mktemp -d)"
trap 'rm -rf "$TMP_ROOT"' EXIT

assert_exit_code "daemon missing slash binary exits 1" 1 \
    env TYCHO_REMOVABLE_MEDIA_CONFIG="$CONF_FILE" TYCHO_AUTOMOUNT_BIN="$TMP_ROOT/missing-udiskie" "$DAEMON_BIN"
assert_exit_code "daemon directory binary exits 1" 1 \
    env TYCHO_REMOVABLE_MEDIA_CONFIG="$CONF_FILE" TYCHO_AUTOMOUNT_BIN="$TMP_ROOT" "$DAEMON_BIN"
assert_exit_code "daemon missing PATH binary exits 1" 1 \
    env TYCHO_REMOVABLE_MEDIA_CONFIG="$CONF_FILE" TYCHO_AUTOMOUNT_BIN="tycho_nonexistent_udiskie_xyz" "$DAEMON_BIN"

assert_exit_code "ctl missing slash binary exits 1" 1 \
    env TYCHO_REMOVABLE_MEDIA_CONFIG="$CONF_FILE" TYCHO_UDISKSCTL_BIN="$TMP_ROOT/missing-udisksctl" "$CTL_BIN" list
assert_exit_code "ctl directory binary exits 1" 1 \
    env TYCHO_REMOVABLE_MEDIA_CONFIG="$CONF_FILE" TYCHO_UDISKSCTL_BIN="$TMP_ROOT" "$CTL_BIN" list
assert_exit_code "ctl missing PATH binary exits 1" 1 \
    env TYCHO_REMOVABLE_MEDIA_CONFIG="$CONF_FILE" TYCHO_UDISKSCTL_BIN="tycho_nonexistent_udisksctl_xyz" "$CTL_BIN" list

# 9. Mock live udiskie invocation check.
MOCK_UDISKIE="$TMP_ROOT/mock-udiskie"
UDISKIE_LOG="$TMP_ROOT/udiskie.log"
cat >"$MOCK_UDISKIE" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail
printf '%s\n' "$*" >"$MOCK_LOG"
EOF
chmod 0755 "$MOCK_UDISKIE"

env -u TYCHO_AUTOMOUNT_ENABLE -u TYCHO_AUTOMOUNT_NOTIFY -u TYCHO_AUTOMOUNT_SMART_TRAY \
    TYCHO_REMOVABLE_MEDIA_CONFIG="$CONF_FILE" \
    TYCHO_AUTOMOUNT_BIN="$MOCK_UDISKIE" \
    MOCK_LOG="$UDISKIE_LOG" \
    "$DAEMON_BIN"

if [[ "$(cat "$UDISKIE_LOG")" == "--automount --notify --no-tray --no-file-manager" ]]; then
    pass "mock live udiskie argv verification"
else
    fail "mock live udiskie unexpected argv: $(cat "$UDISKIE_LOG")"
fi

# 10. Mock live udisksctl verification (mount, unmount, eject success, busy-eject abort).
MOCK_UDISKSCTL="$TMP_ROOT/mock-udisksctl"
UDISKSCTL_LOG="$TMP_ROOT/udisksctl.log"
cat >"$MOCK_UDISKSCTL" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail
printf '%s\n' "$*" >>"$MOCK_LOG"
if [[ "${1:-}" == "unmount" && -n "${MOCK_UNMOUNT_RC:-}" ]]; then
    exit "$MOCK_UNMOUNT_RC"
fi
EOF
chmod 0755 "$MOCK_UDISKSCTL"

: >"$UDISKSCTL_LOG"
TYCHO_REMOVABLE_MEDIA_CONFIG="$CONF_FILE" TYCHO_UDISKSCTL_BIN="$MOCK_UDISKSCTL" MOCK_LOG="$UDISKSCTL_LOG" \
    "$CTL_BIN" mount /dev/sdb1
if [[ "$(cat "$UDISKSCTL_LOG")" == "mount -b /dev/sdb1" ]]; then
    pass "mock live udisksctl mount"
else
    fail "mock live udisksctl mount unexpected log: $(cat "$UDISKSCTL_LOG")"
fi

: >"$UDISKSCTL_LOG"
TYCHO_REMOVABLE_MEDIA_CONFIG="$CONF_FILE" TYCHO_UDISKSCTL_BIN="$MOCK_UDISKSCTL" MOCK_LOG="$UDISKSCTL_LOG" \
    "$CTL_BIN" unmount /dev/sdb1 --no-user-interaction
if [[ "$(cat "$UDISKSCTL_LOG")" == "unmount --no-user-interaction -b /dev/sdb1" ]]; then
    pass "mock live udisksctl unmount"
else
    fail "mock live udisksctl unmount unexpected log: $(cat "$UDISKSCTL_LOG")"
fi

: >"$UDISKSCTL_LOG"
TYCHO_REMOVABLE_MEDIA_CONFIG="$CONF_FILE" TYCHO_UDISKSCTL_BIN="$MOCK_UDISKSCTL" MOCK_LOG="$UDISKSCTL_LOG" \
    "$CTL_BIN" eject /dev/sdb1
EXPECTED_EJECT_LOG=$'unmount -b /dev/sdb1\npower-off -b /dev/sdb1'
if [[ "$(cat "$UDISKSCTL_LOG")" == "$EXPECTED_EJECT_LOG" ]]; then
    pass "mock live udisksctl eject (unmount then power-off)"
else
    fail "mock live udisksctl eject unexpected log: $(cat "$UDISKSCTL_LOG")"
fi

: >"$UDISKSCTL_LOG"
BUSY_RC=0
TYCHO_REMOVABLE_MEDIA_CONFIG="$CONF_FILE" TYCHO_UDISKSCTL_BIN="$MOCK_UDISKSCTL" \
    MOCK_LOG="$UDISKSCTL_LOG" MOCK_UNMOUNT_RC=16 \
    "$CTL_BIN" eject /dev/sdb1 || BUSY_RC=$?
if [[ "$BUSY_RC" -eq 16 && "$(cat "$UDISKSCTL_LOG")" == "unmount -b /dev/sdb1" ]]; then
    pass "mock live udisksctl busy eject aborts power-off and propagates exit code"
else
    fail "mock live udisksctl busy eject failed (rc=$BUSY_RC, log=$(cat "$UDISKSCTL_LOG"))"
fi

if [[ "$FAILURES" -ne 0 ]]; then
    echo "tycho-removable-media-verify.sh: $FAILURES check(s) failed" >&2
    exit 1
fi

echo "tycho-removable-media-verify.sh: all self-tests passed"
