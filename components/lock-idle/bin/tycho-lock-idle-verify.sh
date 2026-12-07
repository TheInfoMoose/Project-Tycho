#!/usr/bin/env bash
set -euo pipefail

# Project-Tycho lock-idle configuration, flock locker deduplication, and
# idle/DPMS daemon self-test verifier (zero Python).

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
COMPONENT_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"

CONF_FILE="$COMPONENT_DIR/config/lock-idle.conf"
SERVICE_FILE="$COMPONENT_DIR/systemd/tycho-idle.service"
LOCK_BIN="$COMPONENT_DIR/bin/tycho-lock"
IDLE_BIN="$COMPONENT_DIR/bin/tycho-idle-daemon"
VERIFY_BIN="$COMPONENT_DIR/bin/tycho-lock-idle-verify.sh"
README_FILE="$COMPONENT_DIR/README.md"

usage() {
    cat <<'EOF'
Usage: tycho-lock-idle-verify.sh --self-test | --help

Validates lock-idle.conf, tycho-idle.service, script syntax, tycho-lock
--dry-run non-destructiveness, tycho-idle-daemon --dry-run (defaults, DPMS
hooks, invalid timeout rejection), concurrent flock deduplication, and mock
tycho-idle-daemon live exec argv capture.
EOF
}

fail() {
    echo "FAIL: $*" >&2
    exit 1
}

require_file() {
    local path="$1"
    [[ -f "$path" ]] || fail "missing required file: $path"
}

require_pattern() {
    local file="$1"
    local pattern="$2"
    local desc="$3"
    grep -Eq -- "$pattern" "$file" || fail "$file missing $desc (pattern: $pattern)"
}

run_self_test() {
    echo "[1/7] Checking required files, permissions, and config/service invariants..."
    require_file "$CONF_FILE"
    require_file "$SERVICE_FILE"
    require_file "$LOCK_BIN"
    require_file "$IDLE_BIN"
    require_file "$VERIFY_BIN"
    require_file "$README_FILE"
    [[ -x "$LOCK_BIN" ]] || fail "$LOCK_BIN is not executable"
    [[ -x "$IDLE_BIN" ]] || fail "$IDLE_BIN is not executable"
    [[ -x "$VERIFY_BIN" ]] || fail "$VERIFY_BIN is not executable"

    # Validate lock-idle.conf defaults
    require_pattern "$CONF_FILE" '^TYCHO_LOCK_BIN="swaylock"$' 'TYCHO_LOCK_BIN default'
    require_pattern "$CONF_FILE" '^TYCHO_LOCK_ARGS="-f"$' 'TYCHO_LOCK_ARGS default'
    require_pattern "$CONF_FILE" '^TYCHO_IDLE_BIN="swayidle"$' 'TYCHO_IDLE_BIN default'
    require_pattern "$CONF_FILE" '^TYCHO_LOCK_TIMEOUT_SECS="300"$' 'TYCHO_LOCK_TIMEOUT_SECS default'
    require_pattern "$CONF_FILE" '^TYCHO_DPMS_TIMEOUT_SECS="420"$' 'TYCHO_DPMS_TIMEOUT_SECS default'
    require_pattern "$CONF_FILE" '^TYCHO_SUSPEND_TIMEOUT_SECS="900"$' 'TYCHO_SUSPEND_TIMEOUT_SECS default'
    require_pattern "$CONF_FILE" '^TYCHO_DPMS_OFF_CMD=""$' 'TYCHO_DPMS_OFF_CMD default'
    require_pattern "$CONF_FILE" '^TYCHO_DPMS_ON_CMD=""$' 'TYCHO_DPMS_ON_CMD default'

    # Validate tycho-idle.service
    require_pattern "$SERVICE_FILE" '^\[Unit\]$' '[Unit] section'
    require_pattern "$SERVICE_FILE" '^Description=Project-Tycho Idle & Session Lock Daemon$' 'Description'
    require_pattern "$SERVICE_FILE" '^PartOf=tycho-session\.target$' 'PartOf=tycho-session.target'
    require_pattern "$SERVICE_FILE" '^After=tycho-session\.target$' 'After=tycho-session.target'
    require_pattern "$SERVICE_FILE" '^\[Service\]$' '[Service] section'
    require_pattern "$SERVICE_FILE" '^Type=simple$' 'Type=simple'
    require_pattern "$SERVICE_FILE" '^ExecStart=/usr/bin/tycho-idle-daemon$' 'ExecStart=/usr/bin/tycho-idle-daemon'
    require_pattern "$SERVICE_FILE" '^Restart=on-failure$' 'Restart=on-failure'
    require_pattern "$SERVICE_FILE" '^RestartSec=2$' 'RestartSec=2'
    require_pattern "$SERVICE_FILE" '^\[Install\]$' '[Install] section'
    require_pattern "$SERVICE_FILE" '^WantedBy=tycho-session\.target$' 'WantedBy=tycho-session.target'

    echo "[2/7] Checking bash syntax..."
    bash -n "$LOCK_BIN"
    bash -n "$IDLE_BIN"
    bash -n "$VERIFY_BIN"

    TEST_TMP="$(mktemp -d "${TMPDIR:-/tmp}/tycho-lock-idle-verify.XXXXXX")"
    cleanup_verify_tmp() {
        if [[ -n "${TEST_TMP:-}" ]]; then
            rm -rf -- "$TEST_TMP"
        fi
    }
    trap 'cleanup_verify_tmp' EXIT

    echo "[3/7] Verifying tycho-lock --dry-run (non-destructive on XDG_RUNTIME_DIR)..."
    local dry_runtime="$TEST_TMP/runtime-dry"
    mkdir -p "$dry_runtime"
    printf 'keep\n' >"$dry_runtime/existing.sentinel"
    local before_list after_list lock_dry_out
    before_list="$(ls -A "$dry_runtime")"
    lock_dry_out="$(
        env -u TYCHO_LOCK_BIN -u TYCHO_LOCK_ARGS \
            XDG_RUNTIME_DIR="$dry_runtime" \
            TYCHO_LOCK_IDLE_CONFIG="$CONF_FILE" \
            "$LOCK_BIN" --dry-run
    )"
    after_list="$(ls -A "$dry_runtime")"
    [[ "$lock_dry_out" == "lock_cmd=swaylock -f" ]] \
        || fail "unexpected tycho-lock --dry-run output: '$lock_dry_out'"
    [[ "$before_list" == "$after_list" ]] \
        || fail "tycho-lock --dry-run mutated XDG_RUNTIME_DIR: before='$before_list' after='$after_list'"
    [[ -f "$dry_runtime/existing.sentinel" && ! -e "$dry_runtime/tycho-lock.lock" ]] \
        || fail "tycho-lock --dry-run created or deleted files in XDG_RUNTIME_DIR"

    "$LOCK_BIN" --help >/dev/null
    "$LOCK_BIN" -h >/dev/null
    local lock_bad_rc=0
    "$LOCK_BIN" --unknown-flag >/dev/null 2>&1 || lock_bad_rc=$?
    [[ "$lock_bad_rc" -eq 2 ]] \
        || fail "tycho-lock expected exit 2 on unknown flag, got $lock_bad_rc"

    echo "[4/7] Verifying tycho-idle-daemon --dry-run (defaults & DPMS hooks)..."
    local idle_dry_out
    idle_dry_out="$(
        env -u TYCHO_IDLE_BIN -u TYCHO_LOCK_CMD \
            -u TYCHO_LOCK_TIMEOUT_SECS -u TYCHO_DPMS_TIMEOUT_SECS \
            -u TYCHO_SUSPEND_TIMEOUT_SECS -u TYCHO_DPMS_OFF_CMD -u TYCHO_DPMS_ON_CMD \
            TYCHO_LOCK_IDLE_CONFIG="$CONF_FILE" \
            "$IDLE_BIN" --dry-run
    )"
    [[ "$idle_dry_out" == *'idle_cmd=swayidle -w'* ]] \
        || fail "missing swayidle -w in dry-run: $idle_dry_out"
    [[ "$idle_dry_out" == *'lock /usr/bin/tycho-lock'* ]] \
        || fail "missing lock hook in dry-run: $idle_dry_out"
    [[ "$idle_dry_out" == *'before-sleep /usr/bin/tycho-lock'* ]] \
        || fail "missing before-sleep hook in dry-run: $idle_dry_out"
    [[ "$idle_dry_out" == *'timeout 300 /usr/bin/tycho-lock'* ]] \
        || fail "missing timeout 300 in dry-run: $idle_dry_out"
    [[ "$idle_dry_out" == *'timeout 900'* ]] \
        || fail "missing timeout 900 in dry-run: $idle_dry_out"
    [[ "$idle_dry_out" != *'timeout 420'* ]] \
        || fail "unexpected DPMS timeout 420 when TYCHO_DPMS_OFF_CMD is empty: $idle_dry_out"

    local idle_dpms_out
    idle_dpms_out="$(
        env -u TYCHO_IDLE_BIN -u TYCHO_LOCK_CMD \
            -u TYCHO_LOCK_TIMEOUT_SECS -u TYCHO_DPMS_TIMEOUT_SECS \
            -u TYCHO_SUSPEND_TIMEOUT_SECS \
            TYCHO_LOCK_IDLE_CONFIG="$CONF_FILE" \
            TYCHO_DPMS_OFF_CMD="wlopm --off *" \
            TYCHO_DPMS_ON_CMD="wlopm --on *" \
            "$IDLE_BIN" --dry-run
    )"
    [[ "$idle_dpms_out" == *'timeout 420 "wlopm --off *"'* ]] \
        || fail "missing DPMS off hook in dry-run: $idle_dpms_out"
    [[ "$idle_dpms_out" == *'resume "wlopm --on *"'* ]] \
        || fail "missing DPMS resume hook in dry-run: $idle_dpms_out"

    echo "[5/7] Verifying tycho-idle-daemon rejects invalid timeouts and unknown args with exit 2..."
    local bad_timeout_rc=0
    TYCHO_LOCK_IDLE_CONFIG="$CONF_FILE" TYCHO_LOCK_TIMEOUT_SECS="abc" \
        "$IDLE_BIN" --dry-run >/dev/null 2>&1 || bad_timeout_rc=$?
    [[ "$bad_timeout_rc" -eq 2 ]] \
        || fail "expected exit 2 for non-numeric TYCHO_LOCK_TIMEOUT_SECS, got $bad_timeout_rc"

    local neg_timeout_rc=0
    TYCHO_LOCK_IDLE_CONFIG="$CONF_FILE" TYCHO_DPMS_TIMEOUT_SECS="-5" \
        "$IDLE_BIN" --dry-run >/dev/null 2>&1 || neg_timeout_rc=$?
    [[ "$neg_timeout_rc" -eq 2 ]] \
        || fail "expected exit 2 for negative TYCHO_DPMS_TIMEOUT_SECS, got $neg_timeout_rc"

    local bad_suspend_rc=0
    TYCHO_LOCK_IDLE_CONFIG="$CONF_FILE" TYCHO_SUSPEND_TIMEOUT_SECS="10s" \
        "$IDLE_BIN" --dry-run >/dev/null 2>&1 || bad_suspend_rc=$?
    [[ "$bad_suspend_rc" -eq 2 ]] \
        || fail "expected exit 2 for invalid TYCHO_SUSPEND_TIMEOUT_SECS, got $bad_suspend_rc"

    "$IDLE_BIN" --help >/dev/null
    "$IDLE_BIN" -h >/dev/null
    local idle_bad_rc=0
    "$IDLE_BIN" --unknown-flag >/dev/null 2>&1 || idle_bad_rc=$?
    [[ "$idle_bad_rc" -eq 2 ]] \
        || fail "tycho-idle-daemon expected exit 2 on unknown flag, got $idle_bad_rc"

    echo "[6/7] Verifying concurrent flock deduplication in tycho-lock..."
    local live_runtime="$TEST_TMP/runtime-live"
    mkdir -p "$live_runtime"
    local mock_locker="$TEST_TMP/mock-locker"
    local locker_started="$TEST_TMP/locker.started"
    local locker_release="$TEST_TMP/locker.release"
    local locker_log="$TEST_TMP/locker.invocations"
    : >"$locker_log"

    cat >"$mock_locker" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail
printf 'run:%s:%s\n' "$$" "$*" >>"${TYCHO_TEST_LOG:?}"
: >"${TYCHO_TEST_STARTED:?}"
for _ in $(seq 1 100); do
    if [[ -f "${TYCHO_TEST_RELEASE:?}" ]]; then
        exit 0
    fi
    sleep 0.05
done
exit 0
EOF
    chmod 0755 "$mock_locker"

    XDG_RUNTIME_DIR="$live_runtime" \
        TYCHO_LOCK_IDLE_CONFIG="$CONF_FILE" \
        TYCHO_LOCK_BIN="$mock_locker" \
        TYCHO_LOCK_ARGS="--mock-flag" \
        TYCHO_TEST_LOG="$locker_log" \
        TYCHO_TEST_STARTED="$locker_started" \
        TYCHO_TEST_RELEASE="$locker_release" \
        "$LOCK_BIN" &
    local first_pid=$!

    local waited=0
    while [[ ! -f "$locker_started" && "$waited" -lt 100 ]]; do
        sleep 0.02
        waited=$((waited + 1))
    done
    [[ -f "$locker_started" ]] || fail "first mock locker did not start in time"

    local second_rc=0
    XDG_RUNTIME_DIR="$live_runtime" \
        TYCHO_LOCK_IDLE_CONFIG="$CONF_FILE" \
        TYCHO_LOCK_BIN="$mock_locker" \
        TYCHO_LOCK_ARGS="--mock-flag" \
        TYCHO_TEST_LOG="$locker_log" \
        TYCHO_TEST_STARTED="$locker_started" \
        TYCHO_TEST_RELEASE="$locker_release" \
        "$LOCK_BIN" || second_rc=$?
    [[ "$second_rc" -eq 0 ]] \
        || fail "second concurrent tycho-lock expected exit 0, got $second_rc"

    : >"$locker_release"
    wait "$first_pid"

    local run_count
    run_count="$(wc -l <"$locker_log" | tr -d '[:space:]')"
    [[ "$run_count" -eq 1 ]] \
        || fail "flock deduplication failed: mock locker ran $run_count times (expected 1)"

    echo "[7/7] Verifying mock tycho-idle-daemon live exec argv capture..."
    local mock_idle="$TEST_TMP/mock-swayidle"
    local argv_file="$TEST_TMP/swayidle.argv"
    cat >"$mock_idle" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail
: >"${TYCHO_TEST_ARGV:?}"
for arg in "$@"; do
    printf '%s\n' "$arg" >>"${TYCHO_TEST_ARGV:?}"
done
EOF
    chmod 0755 "$mock_idle"

    env -u TYCHO_LOCK_TIMEOUT_SECS -u TYCHO_DPMS_TIMEOUT_SECS -u TYCHO_SUSPEND_TIMEOUT_SECS \
        TYCHO_LOCK_IDLE_CONFIG="$CONF_FILE" \
        TYCHO_IDLE_BIN="$mock_idle" \
        TYCHO_LOCK_CMD="/usr/bin/tycho-lock" \
        TYCHO_DPMS_OFF_CMD="wlopm --off *" \
        TYCHO_DPMS_ON_CMD="wlopm --on *" \
        TYCHO_TEST_ARGV="$argv_file" \
        "$IDLE_BIN"

    local expected_argv
    expected_argv="$(cat <<'EOF'
-w
lock
/usr/bin/tycho-lock
before-sleep
/usr/bin/tycho-lock
timeout
300
/usr/bin/tycho-lock
timeout
420
wlopm --off *
resume
wlopm --on *
timeout
900
systemctl suspend
EOF
)"
    local actual_argv
    actual_argv="$(cat "$argv_file")"
    [[ "$actual_argv" == "$expected_argv" ]] \
        || fail "captured swayidle argv mismatch:\n--- expected ---\n$expected_argv\n--- actual ---\n$actual_argv"

    echo "PASS: lock-idle self-test completed."
}

if [[ $# -eq 0 ]]; then
    usage >&2
    exit 2
fi

case "$1" in
    --self-test)
        shift
        if [[ $# -ne 0 ]]; then
            echo "tycho-lock-idle-verify.sh: unexpected extra arguments: $*" >&2
            usage >&2
            exit 2
        fi
        run_self_test
        ;;
    -h|--help)
        usage
        exit 0
        ;;
    *)
        echo "tycho-lock-idle-verify.sh: unrecognized argument: $1" >&2
        usage >&2
        exit 2
        ;;
esac
