#!/usr/bin/env bash
set -euo pipefail

# Project-Tycho decoupled greeter configuration & lifecycle self-test verifier.

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
GREETER_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"

GREETD_CONF="$GREETER_DIR/config/greetd.toml"
REGREET_CONF="$GREETER_DIR/config/regreet.toml"
PAM_CONF="$GREETER_DIR/pam/greetd"
SESSION_BIN="$GREETER_DIR/bin/tycho-greeter-session"
VERIFY_BIN="$GREETER_DIR/bin/tycho-greeter-verify.sh"

usage() {
    cat <<'EOF'
Usage: tycho-greeter-verify.sh --self-test | --help

Validates greetd/ReGreet/PAM configuration invariants, script syntax, dry-run output,
and an end-to-end mock compositor + mock regreet session lifecycle.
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
    echo "[1/5] Checking required config and PAM files..."
    require_file "$GREETD_CONF"
    require_file "$REGREET_CONF"
    require_file "$PAM_CONF"
    require_file "$SESSION_BIN"
    require_file "$VERIFY_BIN"
    [[ -x "$SESSION_BIN" ]] || fail "$SESSION_BIN is not executable"
    [[ -x "$VERIFY_BIN" ]] || fail "$VERIFY_BIN is not executable"

    # Validate greetd.toml
    require_pattern "$GREETD_CONF" '^\[terminal\]$' '[terminal] section'
    require_pattern "$GREETD_CONF" '^vt[[:space:]]*=[[:space:]]*1$' 'vt = 1'
    require_pattern "$GREETD_CONF" '^\[default_session\]$' '[default_session] section'
    require_pattern "$GREETD_CONF" '^command[[:space:]]*=[[:space:]]*"/usr/bin/tycho-greeter-session"$' 'tycho-greeter-session command'
    require_pattern "$GREETD_CONF" '^user[[:space:]]*=[[:space:]]*"greeter"$' 'greeter user'

    # Validate regreet.toml
    require_pattern "$REGREET_CONF" '^\[GTK\]$' '[GTK] section'
    require_pattern "$REGREET_CONF" '^gtk_enable_animations[[:space:]]*=[[:space:]]*false$' 'gtk_enable_animations = false'
    require_pattern "$REGREET_CONF" '^application_prefer_dark_theme[[:space:]]*=[[:space:]]*true$' 'application_prefer_dark_theme = true'
    require_pattern "$REGREET_CONF" '^\[env\]$' '[env] section'
    require_pattern "$REGREET_CONF" '^GDK_BACKEND[[:space:]]*=[[:space:]]*"wayland"$' 'GDK_BACKEND = "wayland"'
    require_pattern "$REGREET_CONF" '^\[commands\]$' '[commands] section'
    require_pattern "$REGREET_CONF" '^reboot[[:space:]]*=[[:space:]]*\["systemctl",[[:space:]]*"reboot"\]$' 'reboot command'
    require_pattern "$REGREET_CONF" '^poweroff[[:space:]]*=[[:space:]]*\["systemctl",[[:space:]]*"poweroff"\]$' 'poweroff command'
    require_pattern "$REGREET_CONF" '/usr/share/wayland-sessions' 'wayland-sessions discovery path'

    # Validate PAM stack
    require_pattern "$PAM_CONF" '^auth[[:space:]]+.*pam_unix\.so' 'auth pam_unix.so'
    require_pattern "$PAM_CONF" '^-auth[[:space:]]+optional[[:space:]]+pam_gnome_keyring\.so' 'optional auth pam_gnome_keyring.so'
    require_pattern "$PAM_CONF" '^account[[:space:]]+.*pam_unix\.so' 'account pam_unix.so'
    require_pattern "$PAM_CONF" '^password[[:space:]]+.*pam_unix\.so' 'password pam_unix.so'
    require_pattern "$PAM_CONF" '^session[[:space:]]+.*pam_unix\.so' 'session pam_unix.so'
    require_pattern "$PAM_CONF" '^session[[:space:]]+.*pam_systemd\.so' 'session pam_systemd.so'
    require_pattern "$PAM_CONF" '^-session[[:space:]]+optional[[:space:]]+pam_gnome_keyring\.so[[:space:]]+auto_start' 'optional session pam_gnome_keyring.so auto_start'

    echo "[2/5] Checking bash syntax..."
    bash -n "$SESSION_BIN"
    bash -n "$VERIFY_BIN"

    echo "[3/5] Verifying tycho-greeter-session --dry-run..."
    local dry_out
    dry_out="$(env -u XDG_RUNTIME_DIR "$SESSION_BIN" --dry-run)"
    grep -Fq 'compositor_cmd=tycho-compositor --backend drm --socket ' <<<"$dry_out" \
        || fail "dry-run missing compositor_cmd: $dry_out"
    grep -Fq 'socket_path=' <<<"$dry_out" \
        || fail "dry-run missing socket_path: $dry_out"
    grep -Fq 'tycho-greeter-compositor.sock' <<<"$dry_out" \
        || fail "dry-run missing greeter socket filename: $dry_out"
    grep -Fq 'regreet_cmd=regreet --config /etc/greetd/regreet.toml' <<<"$dry_out" \
        || fail "dry-run missing regreet_cmd: $dry_out"

    echo "[4/5] Running end-to-end mock compositor + mock regreet lifecycle test..."
    local test_tmp
    test_tmp="$(mktemp -d "${TMPDIR:-/tmp}/tycho-greeter-verify.XXXXXX")"
    trap 'rm -rf -- "'"$test_tmp"'"' EXIT

    local runtime_dir="$test_tmp/runtime"
    mkdir -p "$runtime_dir"
    chmod 0700 "$runtime_dir"

    local fake_compositor="$test_tmp/fake-compositor"
    local fake_regreet="$test_tmp/fake-regreet"
    local comp_pid_file="$test_tmp/compositor.pid"
    local comp_args_file="$test_tmp/compositor.args"
    local regreet_args_file="$test_tmp/regreet.args"

    cat >"$fake_compositor" <<EOF
#!/usr/bin/env bash
set -euo pipefail
printf '%s\n' "\$$" >"$comp_pid_file"
printf '%s\n' "\$*" >"$comp_args_file"
sock_path="\${XDG_RUNTIME_DIR}/wayland-9"
exec perl -MIO::Socket::UNIX -e '
    my \$path = shift @ARGV;
    unlink \$path if -e \$path;
    my \$srv = IO::Socket::UNIX->new(
        Type   => SOCK_STREAM,
        Local  => \$path,
        Listen => 5,
    ) or die "bind \$path failed: \$!";
    \$SIG{TERM} = sub { unlink \$path; exit 0; };
    \$SIG{INT}  = sub { unlink \$path; exit 0; };
    while (1) { select(undef, undef, undef, 1); }
' "\$sock_path"
EOF
    chmod +x "$fake_compositor"

    cat >"$fake_regreet" <<EOF
#!/usr/bin/env bash
set -euo pipefail
if [[ "\${WAYLAND_DISPLAY:-}" != "wayland-9" ]]; then
    echo "fake-regreet: expected WAYLAND_DISPLAY=wayland-9, got '\${WAYLAND_DISPLAY:-}'" >&2
    exit 11
fi
expected_sock="\${XDG_RUNTIME_DIR}/tycho-greeter-compositor.sock"
if [[ "\${TYCHO_COMPOSITOR_SOCK:-}" != "\$expected_sock" ]]; then
    echo "fake-regreet: expected TYCHO_COMPOSITOR_SOCK=\$expected_sock, got '\${TYCHO_COMPOSITOR_SOCK:-}'" >&2
    exit 12
fi
printf '%s\n' "\$*" >"$regreet_args_file"
exit 0
EOF
    chmod +x "$fake_regreet"

    XDG_RUNTIME_DIR="$runtime_dir" \
    TYCHO_GREETER_COMPOSITOR="$fake_compositor" \
    TYCHO_GREETER_BACKEND="headless" \
    TYCHO_GREETER_REGREET="$fake_regreet" \
    TYCHO_GREETER_CONFIG="$REGREET_CONF" \
    TYCHO_GREETER_SESSION_CLI="/nonexistent/tycho-session" \
    TYCHO_GREETER_TIMEOUT_SECS="5" \
        "$SESSION_BIN"

    echo "[5/5] Verifying mock invocation records and clean teardown..."
    [[ -f "$comp_pid_file" ]] || fail "mock compositor did not record its PID"
    local comp_pid
    comp_pid="$(cat "$comp_pid_file")"
    if kill -0 "$comp_pid" 2>/dev/null; then
        kill -KILL "$comp_pid" 2>/dev/null || true
        fail "mock compositor PID $comp_pid leaked after tycho-greeter-session exited"
    fi

    local expected_comp_args="--backend headless --socket ${runtime_dir}/tycho-greeter-compositor.sock"
    [[ "$(cat "$comp_args_file")" == "$expected_comp_args" ]] \
        || fail "unexpected compositor args: $(cat "$comp_args_file")"

    local expected_regreet_args="--config ${REGREET_CONF}"
    [[ "$(cat "$regreet_args_file")" == "$expected_regreet_args" ]] \
        || fail "unexpected regreet args: $(cat "$regreet_args_file")"

    [[ ! -e "${runtime_dir}/tycho-greeter-compositor.sock" ]] \
        || fail "greeter IPC socket was not cleaned up"

    rm -rf -- "$test_tmp"
    trap - EXIT

    echo "PASS: tycho-greeter-verify.sh --self-test succeeded."
}

case "${1:-}" in
    --self-test)
        run_self_test
        ;;
    -h|--help)
        usage
        exit 0
        ;;
    *)
        usage >&2
        exit 2
        ;;
esac
