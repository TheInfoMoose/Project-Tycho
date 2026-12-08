#!/usr/bin/env bash
set -euo pipefail

# Project-Tycho keyring-secrets configuration, PAM handoff alignment,
# systemd user unit, and mock SSH_AUTH_SOCK / GNOME_KEYRING_CONTROL
# propagation self-test verifier (zero Python).

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
COMPONENT_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"
REPO_ROOT="$(cd "$COMPONENT_DIR/../.." && pwd)"

CONF_FILE="$COMPONENT_DIR/config/keyring.conf"
PAM_HANDOFF_FILE="$COMPONENT_DIR/pam/tycho-keyring-handoff.conf"
GREETD_PAM_FILE="$REPO_ROOT/components/greeter/pam/greetd"
SERVICE_FILE="$COMPONENT_DIR/systemd/tycho-keyring.service"
INIT_BIN="$COMPONENT_DIR/bin/tycho-keyring-init"
VERIFY_BIN="$COMPONENT_DIR/bin/tycho-keyring-verify.sh"
README_FILE="$COMPONENT_DIR/README.md"

usage() {
    cat <<'EOF'
Usage: tycho-keyring-verify.sh --self-test | --help

Validates keyring.conf, tycho-keyring.service, tycho-keyring-handoff.conf
alignment with components/greeter/pam/greetd, bash syntax, --dry-run for both
gnome-keyring and oo7 backends, exit 2 on invalid backend/flags, and end-to-end
mock propagation of SSH_AUTH_SOCK and GNOME_KEYRING_CONTROL to systemctl and
dbus-update-activation-environment without eval.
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
    echo "[1/8] Checking required files, permissions, config, service, and PAM alignment..."
    require_file "$CONF_FILE"
    require_file "$PAM_HANDOFF_FILE"
    require_file "$GREETD_PAM_FILE"
    require_file "$SERVICE_FILE"
    require_file "$INIT_BIN"
    require_file "$VERIFY_BIN"
    require_file "$README_FILE"
    [[ -x "$INIT_BIN" ]] || fail "$INIT_BIN is not executable"
    [[ -x "$VERIFY_BIN" ]] || fail "$VERIFY_BIN is not executable"

    # Validate keyring.conf defaults
    require_pattern "$CONF_FILE" '^TYCHO_KEYRING_BACKEND="gnome-keyring"$' 'TYCHO_KEYRING_BACKEND default'
    require_pattern "$CONF_FILE" '^TYCHO_KEYRING_COMPONENTS="secrets,ssh"$' 'TYCHO_KEYRING_COMPONENTS default'
    require_pattern "$CONF_FILE" '^TYCHO_SSH_AGENT_ENABLE="1"$' 'TYCHO_SSH_AGENT_ENABLE default'
    require_pattern "$CONF_FILE" '^TYCHO_SSH_AGENT_SOCK_NAME="tycho-ssh-agent\.sock"$' 'TYCHO_SSH_AGENT_SOCK_NAME default'

    # Validate tycho-keyring.service
    require_pattern "$SERVICE_FILE" '^\[Unit\]$' '[Unit] section'
    require_pattern "$SERVICE_FILE" '^Description=Project-Tycho Keyring & SSH Agent Session Init$' 'Description'
    require_pattern "$SERVICE_FILE" '^PartOf=tycho-session\.target$' 'PartOf=tycho-session.target'
    require_pattern "$SERVICE_FILE" '^After=tycho-session\.target$' 'After=tycho-session.target'
    require_pattern "$SERVICE_FILE" '^\[Service\]$' '[Service] section'
    require_pattern "$SERVICE_FILE" '^Type=oneshot$' 'Type=oneshot'
    require_pattern "$SERVICE_FILE" '^RemainAfterExit=yes$' 'RemainAfterExit=yes'
    require_pattern "$SERVICE_FILE" '^ExecStart=/usr/bin/tycho-keyring-init$' 'ExecStart=/usr/bin/tycho-keyring-init'
    require_pattern "$SERVICE_FILE" '^\[Install\]$' '[Install] section'
    require_pattern "$SERVICE_FILE" '^WantedBy=tycho-session\.target$' 'WantedBy=tycho-session.target'

    # Validate PAM handoff alignment with components/greeter/pam/greetd
    local auth_pat='^-auth[[:space:]]+optional[[:space:]]+pam_gnome_keyring\.so$'
    local session_pat='^-session[[:space:]]+optional[[:space:]]+pam_gnome_keyring\.so[[:space:]]+auto_start$'
    require_pattern "$PAM_HANDOFF_FILE" "$auth_pat" 'PAM auth gnome-keyring handoff line'
    require_pattern "$PAM_HANDOFF_FILE" "$session_pat" 'PAM session gnome-keyring auto_start line'
    require_pattern "$GREETD_PAM_FILE" "$auth_pat" 'greetd PAM auth gnome-keyring line'
    require_pattern "$GREETD_PAM_FILE" "$session_pat" 'greetd PAM session gnome-keyring auto_start line'

    echo "[2/8] Checking bash syntax and zero-eval / zero-python invariants..."
    bash -n "$INIT_BIN"
    bash -n "$VERIFY_BIN"
    if grep -Eq '(^|[^[:alnum:]_])eval([[:space:]]|$)' "$INIT_BIN"; then
        fail "$INIT_BIN must not use eval"
    fi
    if grep -Eq '(^|[^[:alnum:]_])python3?([[:space:]]|$)' "$INIT_BIN"; then
        fail "$INIT_BIN must not invoke python"
    fi

    TEST_TMP="$(mktemp -d "${TMPDIR:-/tmp}/tycho-keyring-verify.XXXXXX")"
    cleanup_verify_tmp() {
        if [[ -n "${TEST_TMP:-}" ]]; then
            if [[ -f "$TEST_TMP/oo7.pid" ]]; then
                local bg_pid=""
                bg_pid="$(cat "$TEST_TMP/oo7.pid" 2>/dev/null || true)"
                if [[ -n "$bg_pid" ]]; then
                    kill -TERM "$bg_pid" 2>/dev/null || true
                    kill -KILL "$bg_pid" 2>/dev/null || true
                fi
            fi
            rm -rf -- "$TEST_TMP"
        fi
    }
    trap 'cleanup_verify_tmp' EXIT

    echo "[3/8] Verifying --dry-run for gnome-keyring and oo7 backends..."
    local dry_runtime="$TEST_TMP/runtime-dry"
    mkdir -p "$dry_runtime"

    local dry_gnome_out
    dry_gnome_out="$(
        env -u TYCHO_KEYRING_BACKEND -u TYCHO_KEYRING_COMPONENTS \
            -u TYCHO_SSH_AGENT_ENABLE -u TYCHO_SSH_AGENT_SOCK_NAME \
            -u SSH_AUTH_SOCK -u GNOME_KEYRING_CONTROL \
            XDG_RUNTIME_DIR="$dry_runtime" \
            TYCHO_KEYRING_CONFIG="$CONF_FILE" \
            "$INIT_BIN" --dry-run
    )"
    [[ "$dry_gnome_out" == *'backend=gnome-keyring'* ]] \
        || fail "gnome-keyring dry-run missing backend=gnome-keyring: $dry_gnome_out"
    [[ "$dry_gnome_out" == *'init_cmd=gnome-keyring-daemon --start --components=secrets,ssh'* ]] \
        || fail "gnome-keyring dry-run missing expected init_cmd: $dry_gnome_out"
    [[ "$dry_gnome_out" == *'propagate_keys=SSH_AUTH_SOCK,GNOME_KEYRING_CONTROL'* ]] \
        || fail "gnome-keyring dry-run missing expected propagate_keys: $dry_gnome_out"

    local dry_oo7_out
    dry_oo7_out="$(
        env -u TYCHO_KEYRING_COMPONENTS -u TYCHO_SSH_AGENT_ENABLE \
            -u TYCHO_SSH_AGENT_SOCK_NAME -u SSH_AUTH_SOCK -u GNOME_KEYRING_CONTROL \
            XDG_RUNTIME_DIR="$dry_runtime" \
            TYCHO_KEYRING_CONFIG="$CONF_FILE" \
            TYCHO_KEYRING_BACKEND="oo7" \
            "$INIT_BIN" --dry-run
    )"
    [[ "$dry_oo7_out" == *'backend=oo7'* ]] \
        || fail "oo7 dry-run missing backend=oo7: $dry_oo7_out"
    [[ "$dry_oo7_out" == *'init_cmd=oo7-daemon'* ]] \
        || fail "oo7 dry-run missing expected init_cmd: $dry_oo7_out"
    [[ "$dry_oo7_out" == *'propagate_keys=SSH_AUTH_SOCK'* ]] \
        || fail "oo7 dry-run missing expected propagate_keys: $dry_oo7_out"

    [[ -z "$(ls -A "$dry_runtime")" ]] \
        || fail "--dry-run must not create files or sockets in XDG_RUNTIME_DIR"

    echo "[4/8] Verifying invalid backend, invalid flag, and --help handling..."
    "$INIT_BIN" --help >/dev/null
    "$INIT_BIN" -h >/dev/null

    local bad_backend_rc=0
    TYCHO_KEYRING_CONFIG="$CONF_FILE" TYCHO_KEYRING_BACKEND="invalid-backend" \
        "$INIT_BIN" --dry-run >/dev/null 2>&1 || bad_backend_rc=$?
    [[ "$bad_backend_rc" -eq 2 ]] \
        || fail "expected exit 2 for invalid TYCHO_KEYRING_BACKEND, got $bad_backend_rc"

    local bad_ssh_rc=0
    TYCHO_KEYRING_CONFIG="$CONF_FILE" TYCHO_SSH_AGENT_ENABLE="yes" \
        "$INIT_BIN" --dry-run >/dev/null 2>&1 || bad_ssh_rc=$?
    [[ "$bad_ssh_rc" -eq 2 ]] \
        || fail "expected exit 2 for invalid TYCHO_SSH_AGENT_ENABLE, got $bad_ssh_rc"

    local bad_flag_rc=0
    "$INIT_BIN" --unknown-flag >/dev/null 2>&1 || bad_flag_rc=$?
    [[ "$bad_flag_rc" -eq 2 ]] \
        || fail "expected exit 2 for unknown flag, got $bad_flag_rc"

    echo "[5/8] Verifying mock gnome-keyring live execution & systemd/D-Bus propagation..."
    local mock_runtime="$TEST_TMP/runtime-mock"
    mkdir -p "$mock_runtime"
    local expected_ssh_sock="$mock_runtime/keyring/ssh"
    local expected_ctrl="$mock_runtime/keyring"

    local mock_gkd="$TEST_TMP/mock-gnome-keyring-daemon"
    local mock_systemctl="$TEST_TMP/mock-systemctl"
    local mock_dbus="$TEST_TMP/mock-dbus-update"
    local gkd_argv_log="$TEST_TMP/gkd.argv"
    local systemctl_log="$TEST_TMP/systemctl.argv"
    local systemctl_env_log="$TEST_TMP/systemctl.env"
    local dbus_log="$TEST_TMP/dbus.argv"

    cat >"$mock_gkd" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail
printf '%s\n' "$@" >"${TYCHO_TEST_GKD_ARGV:?}"
printf '\n'
printf 'IGNORED_VAR=should-not-propagate\n'
printf 'SSH_AUTH_SOCK=%s\n' "${TYCHO_TEST_SSH_SOCK:?}"
printf 'GNOME_KEYRING_CONTROL=%s\n' "${TYCHO_TEST_CTRL:?}"
EOF
    chmod 0755 "$mock_gkd"

    cat >"$mock_systemctl" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail
printf '%s\n' "$@" >"${TYCHO_TEST_SYSTEMCTL_ARGV:?}"
printf 'SSH_AUTH_SOCK=%s\nGNOME_KEYRING_CONTROL=%s\n' "${SSH_AUTH_SOCK:-}" "${GNOME_KEYRING_CONTROL:-}" >"${TYCHO_TEST_SYSTEMCTL_ENV:?}"
EOF
    chmod 0755 "$mock_systemctl"

    cat >"$mock_dbus" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail
printf '%s\n' "$@" >"${TYCHO_TEST_DBUS_ARGV:?}"
EOF
    chmod 0755 "$mock_dbus"

    local print_env_out
    print_env_out="$(
        env -u TYCHO_KEYRING_BACKEND -u TYCHO_KEYRING_COMPONENTS \
            -u TYCHO_SSH_AGENT_ENABLE -u TYCHO_SSH_AGENT_SOCK_NAME \
            -u TYCHO_KEYRING_NO_SYSTEMD -u SSH_AUTH_SOCK -u GNOME_KEYRING_CONTROL \
            XDG_RUNTIME_DIR="$mock_runtime" \
            TYCHO_KEYRING_CONFIG="$CONF_FILE" \
            TYCHO_GNOME_KEYRING_BIN="$mock_gkd" \
            TYCHO_SYSTEMCTL_BIN="$mock_systemctl" \
            TYCHO_DBUS_UPDATE_BIN="$mock_dbus" \
            TYCHO_TEST_GKD_ARGV="$gkd_argv_log" \
            TYCHO_TEST_SSH_SOCK="$expected_ssh_sock" \
            TYCHO_TEST_CTRL="$expected_ctrl" \
            TYCHO_TEST_SYSTEMCTL_ARGV="$systemctl_log" \
            TYCHO_TEST_SYSTEMCTL_ENV="$systemctl_env_log" \
            TYCHO_TEST_DBUS_ARGV="$dbus_log" \
            "$INIT_BIN" --print-env
    )"

    local expected_gkd_argv
    expected_gkd_argv="$(printf -- '--start\n--components=secrets,ssh')"
    [[ "$(cat "$gkd_argv_log")" == "$expected_gkd_argv" ]] \
        || fail "gnome-keyring-daemon argv mismatch: $(cat "$gkd_argv_log")"

    local expected_systemctl_argv
    expected_systemctl_argv="$(printf -- '--user\nimport-environment\nSSH_AUTH_SOCK\nGNOME_KEYRING_CONTROL')"
    [[ "$(cat "$systemctl_log")" == "$expected_systemctl_argv" ]] \
        || fail "systemctl argv mismatch: $(cat "$systemctl_log")"

    local expected_env_lines
    expected_env_lines="$(printf 'SSH_AUTH_SOCK=%s\nGNOME_KEYRING_CONTROL=%s' "$expected_ssh_sock" "$expected_ctrl")"
    [[ "$(cat "$systemctl_env_log")" == "$expected_env_lines" ]] \
        || fail "systemctl exported env mismatch: $(cat "$systemctl_env_log")"

    local expected_dbus_argv
    expected_dbus_argv="$(printf -- '--systemd\nSSH_AUTH_SOCK=%s\nGNOME_KEYRING_CONTROL=%s' "$expected_ssh_sock" "$expected_ctrl")"
    [[ "$(cat "$dbus_log")" == "$expected_dbus_argv" ]] \
        || fail "dbus-update-activation-environment argv mismatch: $(cat "$dbus_log")"

    [[ "$print_env_out" == "$expected_env_lines" ]] \
        || fail "--print-env output mismatch: $print_env_out"

    echo "[6/8] Verifying --no-systemd skips systemctl and dbus-update-activation-environment..."
    rm -f "$systemctl_log" "$dbus_log"
    env -u SSH_AUTH_SOCK -u GNOME_KEYRING_CONTROL \
        XDG_RUNTIME_DIR="$mock_runtime" \
        TYCHO_KEYRING_CONFIG="$CONF_FILE" \
        TYCHO_GNOME_KEYRING_BIN="$mock_gkd" \
        TYCHO_SYSTEMCTL_BIN="$mock_systemctl" \
        TYCHO_DBUS_UPDATE_BIN="$mock_dbus" \
        TYCHO_TEST_GKD_ARGV="$gkd_argv_log" \
        TYCHO_TEST_SSH_SOCK="$expected_ssh_sock" \
        TYCHO_TEST_CTRL="$expected_ctrl" \
        TYCHO_TEST_SYSTEMCTL_ARGV="$systemctl_log" \
        TYCHO_TEST_SYSTEMCTL_ENV="$systemctl_env_log" \
        TYCHO_TEST_DBUS_ARGV="$dbus_log" \
        "$INIT_BIN" --no-systemd >/dev/null
    [[ ! -e "$systemctl_log" && ! -e "$dbus_log" ]] \
        || fail "--no-systemd must not invoke systemctl or dbus-update-activation-environment"

    echo "[7/8] Verifying oo7 live mode (non-blocking foreground daemon, missing binary, crash)..."
    local mock_oo7="$TEST_TMP/mock-oo7-daemon"
    local mock_oo7_crash="$TEST_TMP/mock-oo7-crash"
    local mock_ssh_agent="$TEST_TMP/mock-ssh-agent"
    local oo7_pid_file="$TEST_TMP/oo7.pid"
    local ssh_agent_argv="$TEST_TMP/ssh-agent.argv"

    cat >"$mock_oo7" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail
printf '%s\n' "$$" >"${TYCHO_TEST_OO7_PID_FILE:?}"
exec sleep 60
EOF
    chmod 0755 "$mock_oo7"

    cat >"$mock_oo7_crash" <<'EOF'
#!/usr/bin/env bash
exit 1
EOF
    chmod 0755 "$mock_oo7_crash"

    cat >"$mock_ssh_agent" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail
if [[ "${1:-}" == "-a" && -n "${2:-}" && -e "$2" ]]; then
    echo "mock-ssh-agent: target socket path still exists: $2" >&2
    exit 99
fi
printf '%s\n' "$@" >"${TYCHO_TEST_SSH_AGENT_ARGV:?}"
EOF
    chmod 0755 "$mock_ssh_agent"

    local oo7_start_sec=$SECONDS
    local oo7_env_out
    oo7_env_out="$(
        env -u SSH_AUTH_SOCK -u GNOME_KEYRING_CONTROL -u TYCHO_KEYRING_NO_SYSTEMD \
            XDG_RUNTIME_DIR="$mock_runtime" \
            TYCHO_KEYRING_CONFIG="$CONF_FILE" \
            TYCHO_KEYRING_BACKEND="oo7" \
            TYCHO_OO7_BIN="$mock_oo7" \
            TYCHO_SSH_AGENT_BIN="$mock_ssh_agent" \
            TYCHO_SYSTEMCTL_BIN="$mock_systemctl" \
            TYCHO_DBUS_UPDATE_BIN="$mock_dbus" \
            TYCHO_TEST_OO7_PID_FILE="$oo7_pid_file" \
            TYCHO_TEST_SSH_AGENT_ARGV="$ssh_agent_argv" \
            TYCHO_TEST_SYSTEMCTL_ARGV="$systemctl_log" \
            TYCHO_TEST_SYSTEMCTL_ENV="$systemctl_env_log" \
            TYCHO_TEST_DBUS_ARGV="$dbus_log" \
            "$INIT_BIN" --print-env
    )"
    local oo7_elapsed=$((SECONDS - oo7_start_sec))
    (( oo7_elapsed < 3 )) || fail "oo7 foreground daemon caused tycho-keyring-init to hang (${oo7_elapsed}s)"

    local expected_fallback_sock="$mock_runtime/tycho-ssh-agent.sock"
    [[ -f "$oo7_pid_file" ]] || fail "mock oo7-daemon did not write PID file"
    local oo7_bg_pid
    oo7_bg_pid="$(cat "$oo7_pid_file")"
    kill -0 "$oo7_bg_pid" 2>/dev/null || fail "mock oo7-daemon should still be running in background (pid=$oo7_bg_pid)"
    [[ "$(cat "$ssh_agent_argv")" == "$(printf -- '-a\n%s' "$expected_fallback_sock")" ]] \
        || fail "fallback ssh-agent argv mismatch: $(cat "$ssh_agent_argv")"
    [[ "$oo7_env_out" == "SSH_AUTH_SOCK=${expected_fallback_sock}" ]] \
        || fail "oo7 --print-env mismatch: $oo7_env_out"
    [[ "$(cat "$dbus_log")" == "$(printf -- '--systemd\nSSH_AUTH_SOCK=%s' "$expected_fallback_sock")" ]] \
        || fail "oo7 dbus propagation mismatch: $(cat "$dbus_log")"

    # Clean up the foreground mock oo7-daemon before further checks.
    kill -TERM "$oo7_bg_pid" 2>/dev/null || true
    kill -KILL "$oo7_bg_pid" 2>/dev/null || true
    rm -f "$oo7_pid_file"

    # (a) Missing TYCHO_OO7_BIN must fail non-zero (exit 1) with diagnostic.
    local missing_oo7_rc=0
    local missing_oo7_err=""
    missing_oo7_err="$(
        env -u SSH_AUTH_SOCK -u GNOME_KEYRING_CONTROL \
            XDG_RUNTIME_DIR="$mock_runtime" \
            TYCHO_KEYRING_CONFIG="$CONF_FILE" \
            TYCHO_KEYRING_BACKEND="oo7" \
            TYCHO_OO7_BIN="$TEST_TMP/nonexistent-oo7-daemon" \
            TYCHO_SSH_AGENT_BIN="$mock_ssh_agent" \
            "$INIT_BIN" --no-systemd 2>&1 >/dev/null
    )" || missing_oo7_rc=$?
    [[ "$missing_oo7_rc" -eq 1 ]] \
        || fail "expected exit 1 for missing TYCHO_OO7_BIN, got $missing_oo7_rc"
    [[ "$missing_oo7_err" == *"nonexistent-oo7-daemon"* ]] \
        || fail "missing TYCHO_OO7_BIN stderr should name binary, got: $missing_oo7_err"

    # (b) Immediately crashing mock oo7-daemon must fail non-zero (exit 1).
    local crash_oo7_rc=0
    env -u SSH_AUTH_SOCK -u GNOME_KEYRING_CONTROL \
        XDG_RUNTIME_DIR="$mock_runtime" \
        TYCHO_KEYRING_CONFIG="$CONF_FILE" \
        TYCHO_KEYRING_BACKEND="oo7" \
        TYCHO_OO7_BIN="$mock_oo7_crash" \
        TYCHO_SSH_AGENT_BIN="$mock_ssh_agent" \
        "$INIT_BIN" --no-systemd >/dev/null 2>&1 || crash_oo7_rc=$?
    [[ "$crash_oo7_rc" -eq 1 ]] \
        || fail "expected exit 1 for crashing mock oo7-daemon, got $crash_oo7_rc"

    echo "[8/8] Verifying fallback ssh-agent stale socket recovery, live reuse, and file/symlink refusal..."
    local mock_oo7_ok="$TEST_TMP/mock-oo7-ok"
    cat >"$mock_oo7_ok" <<'EOF'
#!/usr/bin/env bash
exit 0
EOF
    chmod 0755 "$mock_oo7_ok"

    local mock_ssh_add_live="$TEST_TMP/mock-ssh-add-live"
    cat >"$mock_ssh_add_live" <<'EOF'
#!/usr/bin/env bash
exit 1
EOF
    chmod 0755 "$mock_ssh_add_live"

    # Helper to create a genuine stale Unix socket without Python using ssh-agent + SIGKILL.
    create_stale_unix_socket() {
        local sock_path="$1"
        rm -f -- "$sock_path"
        local agent_out agent_pid
        agent_out="$(ssh-agent -s -a "$sock_path")"
        agent_pid="$(printf '%s\n' "$agent_out" | sed -n 's/^SSH_AGENT_PID=\([0-9][0-9]*\);.*/\1/p')"
        [[ -n "$agent_pid" ]] || fail "failed to parse SSH_AGENT_PID from ssh-agent output"
        kill -KILL "$agent_pid" 2>/dev/null || true
        local tries=0
        while kill -0 "$agent_pid" 2>/dev/null && (( tries < 20 )); do
            sleep 0.05
            tries=$((tries + 1))
        done
        [[ -S "$sock_path" ]] || fail "failed to create stale Unix socket at $sock_path"
    }

    # (c) Stale Unix socket is unlinked and replaced by mock-ssh-agent -a.
    local stale_runtime="$TEST_TMP/runtime-stale"
    mkdir -p "$stale_runtime"
    local stale_sock="$stale_runtime/tycho-ssh-agent.sock"
    create_stale_unix_socket "$stale_sock"
    rm -f "$ssh_agent_argv"

    local stale_env_out
    stale_env_out="$(
        env -u SSH_AUTH_SOCK -u GNOME_KEYRING_CONTROL \
            XDG_RUNTIME_DIR="$stale_runtime" \
            TYCHO_KEYRING_CONFIG="$CONF_FILE" \
            TYCHO_KEYRING_BACKEND="oo7" \
            TYCHO_OO7_BIN="$mock_oo7_ok" \
            TYCHO_SSH_AGENT_BIN="$mock_ssh_agent" \
            TYCHO_TEST_SSH_AGENT_ARGV="$ssh_agent_argv" \
            "$INIT_BIN" --no-systemd --print-env
    )"
    [[ -f "$ssh_agent_argv" ]] \
        || fail "stale fallback socket did not trigger mock-ssh-agent respawn"
    [[ "$(cat "$ssh_agent_argv")" == "$(printf -- '-a\n%s' "$stale_sock")" ]] \
        || fail "stale socket respawn argv mismatch: $(cat "$ssh_agent_argv")"
    [[ "$stale_env_out" == "SSH_AUTH_SOCK=${stale_sock}" ]] \
        || fail "stale socket --print-env mismatch: $stale_env_out"

    # (d) Live socket (mock-ssh-add returning 1) is reused without spawning mock-ssh-agent.
    local live_runtime="$TEST_TMP/runtime-live"
    mkdir -p "$live_runtime"
    local live_sock="$live_runtime/tycho-ssh-agent.sock"
    create_stale_unix_socket "$live_sock"
    rm -f "$ssh_agent_argv"

    local live_env_out
    live_env_out="$(
        env -u SSH_AUTH_SOCK -u GNOME_KEYRING_CONTROL \
            XDG_RUNTIME_DIR="$live_runtime" \
            TYCHO_KEYRING_CONFIG="$CONF_FILE" \
            TYCHO_KEYRING_BACKEND="oo7" \
            TYCHO_OO7_BIN="$mock_oo7_ok" \
            TYCHO_SSH_AGENT_BIN="$mock_ssh_agent" \
            TYCHO_SSH_ADD_BIN="$mock_ssh_add_live" \
            TYCHO_TEST_SSH_AGENT_ARGV="$ssh_agent_argv" \
            "$INIT_BIN" --no-systemd --print-env
    )"
    [[ ! -e "$ssh_agent_argv" ]] \
        || fail "live fallback socket must be reused without spawning mock-ssh-agent"
    [[ -S "$live_sock" ]] \
        || fail "live fallback socket should remain intact"
    [[ "$live_env_out" == "SSH_AUTH_SOCK=${live_sock}" ]] \
        || fail "live socket --print-env mismatch: $live_env_out"

    # (e) Pre-existing regular file and symlink at fallback socket path fail non-zero without deleting them.
    local reg_runtime="$TEST_TMP/runtime-regfile"
    mkdir -p "$reg_runtime"
    local reg_file="$reg_runtime/tycho-ssh-agent.sock"
    printf 'keep-me\n' >"$reg_file"
    local reg_rc=0
    env -u SSH_AUTH_SOCK -u GNOME_KEYRING_CONTROL \
        XDG_RUNTIME_DIR="$reg_runtime" \
        TYCHO_KEYRING_CONFIG="$CONF_FILE" \
        TYCHO_KEYRING_BACKEND="oo7" \
        TYCHO_OO7_BIN="$mock_oo7_ok" \
        TYCHO_SSH_AGENT_BIN="$mock_ssh_agent" \
        "$INIT_BIN" --no-systemd >/dev/null 2>&1 || reg_rc=$?
    [[ "$reg_rc" -eq 1 ]] \
        || fail "expected exit 1 for regular file at fallback socket path, got $reg_rc"
    [[ -f "$reg_file" && "$(cat "$reg_file")" == "keep-me" ]] \
        || fail "regular file at fallback socket path must not be deleted or modified"

    local sym_runtime="$TEST_TMP/runtime-symlink"
    mkdir -p "$sym_runtime"
    local sym_target="$sym_runtime/target.txt"
    printf 'target-intact\n' >"$sym_target"
    local sym_path="$sym_runtime/tycho-ssh-agent.sock"
    ln -s "$sym_target" "$sym_path"
    local sym_rc=0
    env -u SSH_AUTH_SOCK -u GNOME_KEYRING_CONTROL \
        XDG_RUNTIME_DIR="$sym_runtime" \
        TYCHO_KEYRING_CONFIG="$CONF_FILE" \
        TYCHO_KEYRING_BACKEND="oo7" \
        TYCHO_OO7_BIN="$mock_oo7_ok" \
        TYCHO_SSH_AGENT_BIN="$mock_ssh_agent" \
        "$INIT_BIN" --no-systemd >/dev/null 2>&1 || sym_rc=$?
    [[ "$sym_rc" -eq 1 ]] \
        || fail "expected exit 1 for symlink at fallback socket path, got $sym_rc"
    [[ -L "$sym_path" && -f "$sym_target" ]] \
        || fail "symlink at fallback socket path must not be deleted"

    # (f) Missing (exit 127) and non-executable (exit 126) TYCHO_SSH_ADD_BIN preserve existing fallback socket.
    local preserve_runtime="$TEST_TMP/runtime-preserve"
    mkdir -p "$preserve_runtime"
    local preserve_sock="$preserve_runtime/tycho-ssh-agent.sock"
    create_stale_unix_socket "$preserve_sock"
    local orig_inode
    orig_inode="$(stat -c '%i' "$preserve_sock")"

    rm -f "$ssh_agent_argv"
    local missing_add_stderr="$TEST_TMP/missing-ssh-add.stderr"
    local missing_add_out
    missing_add_out="$(
        env -u SSH_AUTH_SOCK -u GNOME_KEYRING_CONTROL \
            XDG_RUNTIME_DIR="$preserve_runtime" \
            TYCHO_KEYRING_CONFIG="$CONF_FILE" \
            TYCHO_KEYRING_BACKEND="oo7" \
            TYCHO_OO7_BIN="$mock_oo7_ok" \
            TYCHO_SSH_AGENT_BIN="$mock_ssh_agent" \
            TYCHO_SSH_ADD_BIN="$TEST_TMP/nonexistent-ssh-add" \
            TYCHO_TEST_SSH_AGENT_ARGV="$ssh_agent_argv" \
            "$INIT_BIN" --no-systemd --print-env 2>"$missing_add_stderr"
    )"
    [[ ! -e "$ssh_agent_argv" ]] \
        || fail "missing TYCHO_SSH_ADD_BIN must not spawn mock-ssh-agent"
    [[ -S "$preserve_sock" && "$(stat -c '%i' "$preserve_sock")" == "$orig_inode" ]] \
        || fail "missing TYCHO_SSH_ADD_BIN must preserve fallback socket inode"
    [[ "$missing_add_out" == "SSH_AUTH_SOCK=${preserve_sock}" ]] \
        || fail "missing TYCHO_SSH_ADD_BIN --print-env mismatch: $missing_add_out"
    grep -qF "preserving existing fallback ssh-agent socket" "$missing_add_stderr" \
        || fail "missing TYCHO_SSH_ADD_BIN must warn on stderr, got: $(cat "$missing_add_stderr")"

    local nonexec_ssh_add="$TEST_TMP/nonexec-ssh-add"
    cat >"$nonexec_ssh_add" <<'EOF'
#!/usr/bin/env bash
exit 0
EOF
    chmod 0644 "$nonexec_ssh_add"
    rm -f "$ssh_agent_argv"
    local nonexec_add_stderr="$TEST_TMP/nonexec-ssh-add.stderr"
    local nonexec_add_out
    nonexec_add_out="$(
        env -u SSH_AUTH_SOCK -u GNOME_KEYRING_CONTROL \
            XDG_RUNTIME_DIR="$preserve_runtime" \
            TYCHO_KEYRING_CONFIG="$CONF_FILE" \
            TYCHO_KEYRING_BACKEND="oo7" \
            TYCHO_OO7_BIN="$mock_oo7_ok" \
            TYCHO_SSH_AGENT_BIN="$mock_ssh_agent" \
            TYCHO_SSH_ADD_BIN="$nonexec_ssh_add" \
            TYCHO_TEST_SSH_AGENT_ARGV="$ssh_agent_argv" \
            "$INIT_BIN" --no-systemd --print-env 2>"$nonexec_add_stderr"
    )"
    [[ ! -e "$ssh_agent_argv" ]] \
        || fail "non-executable TYCHO_SSH_ADD_BIN must not spawn mock-ssh-agent"
    [[ -S "$preserve_sock" && "$(stat -c '%i' "$preserve_sock")" == "$orig_inode" ]] \
        || fail "non-executable TYCHO_SSH_ADD_BIN must preserve fallback socket inode"
    [[ "$nonexec_add_out" == "SSH_AUTH_SOCK=${preserve_sock}" ]] \
        || fail "non-executable TYCHO_SSH_ADD_BIN --print-env mismatch: $nonexec_add_out"
    grep -qF "preserving existing fallback ssh-agent socket" "$nonexec_add_stderr" \
        || fail "non-executable TYCHO_SSH_ADD_BIN must warn on stderr, got: $(cat "$nonexec_add_stderr")"

    echo "PASS: keyring-secrets self-test completed."
}

if [[ $# -eq 0 ]]; then
    usage >&2
    exit 2
fi

case "$1" in
    --self-test)
        shift
        if [[ $# -ne 0 ]]; then
            echo "tycho-keyring-verify.sh: unexpected extra arguments: $*" >&2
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
        echo "tycho-keyring-verify.sh: unrecognized argument: $1" >&2
        usage >&2
        exit 2
        ;;
esac
