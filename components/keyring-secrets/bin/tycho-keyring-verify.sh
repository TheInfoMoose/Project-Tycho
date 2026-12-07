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
    echo "[1/7] Checking required files, permissions, config, service, and PAM alignment..."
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

    echo "[2/7] Checking bash syntax and zero-eval / zero-python invariants..."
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
            rm -rf -- "$TEST_TMP"
        fi
    }
    trap 'cleanup_verify_tmp' EXIT

    echo "[3/7] Verifying --dry-run for gnome-keyring and oo7 backends..."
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

    echo "[4/7] Verifying invalid backend, invalid flag, and --help handling..."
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

    echo "[5/7] Verifying mock gnome-keyring live execution & systemd/D-Bus propagation..."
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

    echo "[6/7] Verifying --no-systemd skips systemctl and dbus-update-activation-environment..."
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

    echo "[7/7] Verifying oo7 live mode with mock oo7-daemon and fallback ssh-agent..."
    local mock_oo7="$TEST_TMP/mock-oo7-daemon"
    local mock_ssh_agent="$TEST_TMP/mock-ssh-agent"
    local oo7_called="$TEST_TMP/oo7.called"
    local ssh_agent_argv="$TEST_TMP/ssh-agent.argv"

    cat >"$mock_oo7" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail
: >"${TYCHO_TEST_OO7_CALLED:?}"
EOF
    chmod 0755 "$mock_oo7"

    cat >"$mock_ssh_agent" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail
printf '%s\n' "$@" >"${TYCHO_TEST_SSH_AGENT_ARGV:?}"
EOF
    chmod 0755 "$mock_ssh_agent"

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
            TYCHO_TEST_OO7_CALLED="$oo7_called" \
            TYCHO_TEST_SSH_AGENT_ARGV="$ssh_agent_argv" \
            TYCHO_TEST_SYSTEMCTL_ARGV="$systemctl_log" \
            TYCHO_TEST_SYSTEMCTL_ENV="$systemctl_env_log" \
            TYCHO_TEST_DBUS_ARGV="$dbus_log" \
            "$INIT_BIN" --print-env
    )"

    local expected_fallback_sock="$mock_runtime/tycho-ssh-agent.sock"
    [[ -f "$oo7_called" ]] || fail "mock oo7-daemon was not invoked"
    [[ "$(cat "$ssh_agent_argv")" == "$(printf -- '-a\n%s' "$expected_fallback_sock")" ]] \
        || fail "fallback ssh-agent argv mismatch: $(cat "$ssh_agent_argv")"
    [[ "$oo7_env_out" == "SSH_AUTH_SOCK=${expected_fallback_sock}" ]] \
        || fail "oo7 --print-env mismatch: $oo7_env_out"
    [[ "$(cat "$dbus_log")" == "$(printf -- '--systemd\nSSH_AUTH_SOCK=%s' "$expected_fallback_sock")" ]] \
        || fail "oo7 dbus propagation mismatch: $(cat "$dbus_log")"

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
