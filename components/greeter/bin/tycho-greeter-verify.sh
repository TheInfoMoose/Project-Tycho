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
    echo "[1/6] Checking required config and PAM files..."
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

    echo "[2/6] Checking bash syntax..."
    bash -n "$SESSION_BIN"
    bash -n "$VERIFY_BIN"

    echo "[3/6] Verifying tycho-greeter-session --dry-run..."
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

    echo "[4/6] Verifying greeter socket safety (--dry-run, regular file, symlink, live socket)..."
    local test_tmp
    test_tmp="$(mktemp -d "${TMPDIR:-/tmp}/tycho-greeter-verify.XXXXXX")"
    local live_listener_pid=""
    cleanup_verify_tmp() {
        if [[ -n "${live_listener_pid:-}" ]] && kill -0 "$live_listener_pid" 2>/dev/null; then
            kill -TERM "$live_listener_pid" 2>/dev/null || true
            wait "$live_listener_pid" 2>/dev/null || true
        fi
        rm -rf -- "$test_tmp"
    }
    trap 'cleanup_verify_tmp' EXIT

    # 4a. --dry-run with XDG_RUNTIME_DIR set must not delete a pre-existing regular file at GREETER_SOCK.
    local dry_runtime="$test_tmp/dry-runtime"
    mkdir -p "$dry_runtime"
    chmod 0700 "$dry_runtime"
    local dry_sock="$dry_runtime/tycho-greeter-compositor.sock"
    printf '%s\n' "preexisting-dry-run-sentinel" >"$dry_sock"
    local dry_existing_out
    dry_existing_out="$(XDG_RUNTIME_DIR="$dry_runtime" "$SESSION_BIN" --dry-run)"
    grep -Fq "socket_path=$dry_sock" <<<"$dry_existing_out" \
        || fail "dry-run with XDG_RUNTIME_DIR missing expected socket_path: $dry_existing_out"
    [[ -f "$dry_sock" && ! -L "$dry_sock" ]] \
        || fail "dry-run deleted or altered pre-existing regular file at $dry_sock"
    [[ "$(cat "$dry_sock")" == "preexisting-dry-run-sentinel" ]] \
        || fail "dry-run modified contents of pre-existing file at $dry_sock"

    # 4b. Live launch with a pre-existing regular file at GREETER_SOCK must exit non-zero and leave it untouched.
    local reg_runtime="$test_tmp/reg-runtime"
    mkdir -p "$reg_runtime"
    chmod 0700 "$reg_runtime"
    local reg_sock="$reg_runtime/tycho-greeter-compositor.sock"
    printf '%s\n' "preexisting-regular-sentinel" >"$reg_sock"
    if XDG_RUNTIME_DIR="$reg_runtime" \
        TYCHO_GREETER_COMPOSITOR="/bin/true" \
        TYCHO_GREETER_BACKEND="headless" \
        TYCHO_GREETER_REGREET="/bin/true" \
        TYCHO_GREETER_CONFIG="$REGREET_CONF" \
        TYCHO_GREETER_SESSION_CLI="/nonexistent/tycho-session" \
        TYCHO_GREETER_TIMEOUT_SECS="2" \
        "$SESSION_BIN" >/dev/null 2>&1; then
        fail "live launch unexpectedly succeeded with pre-existing regular file at $reg_sock"
    fi
    [[ -f "$reg_sock" && ! -L "$reg_sock" ]] \
        || fail "live launch deleted pre-existing regular file at $reg_sock"
    [[ "$(cat "$reg_sock")" == "preexisting-regular-sentinel" ]] \
        || fail "live launch modified pre-existing regular file at $reg_sock"

    # 4c. Live launch with a pre-existing symlink at GREETER_SOCK must exit non-zero and leave both untouched.
    local sym_runtime="$test_tmp/sym-runtime"
    mkdir -p "$sym_runtime"
    chmod 0700 "$sym_runtime"
    local sym_target="$test_tmp/symlink-target"
    printf '%s\n' "symlink-target-sentinel" >"$sym_target"
    local sym_sock="$sym_runtime/tycho-greeter-compositor.sock"
    ln -s "$sym_target" "$sym_sock"
    if XDG_RUNTIME_DIR="$sym_runtime" \
        TYCHO_GREETER_COMPOSITOR="/bin/true" \
        TYCHO_GREETER_BACKEND="headless" \
        TYCHO_GREETER_REGREET="/bin/true" \
        TYCHO_GREETER_CONFIG="$REGREET_CONF" \
        TYCHO_GREETER_SESSION_CLI="/nonexistent/tycho-session" \
        TYCHO_GREETER_TIMEOUT_SECS="2" \
        "$SESSION_BIN" >/dev/null 2>&1; then
        fail "live launch unexpectedly succeeded with pre-existing symlink at $sym_sock"
    fi
    [[ -L "$sym_sock" ]] || fail "live launch deleted pre-existing symlink at $sym_sock"
    [[ "$(readlink "$sym_sock")" == "$sym_target" ]] \
        || fail "live launch altered pre-existing symlink target at $sym_sock"
    [[ -f "$sym_target" && "$(cat "$sym_target")" == "symlink-target-sentinel" ]] \
        || fail "live launch altered symlink target file $sym_target"

    # 4d. Live launch with a pre-existing listening Unix socket and failing compositor (SocketInUse)
    # must exit non-zero and leave the pre-existing Unix socket intact on disk.
    local live_runtime="$test_tmp/live-runtime"
    mkdir -p "$live_runtime"
    chmod 0700 "$live_runtime"
    local live_sock="$live_runtime/tycho-greeter-compositor.sock"
    perl -MIO::Socket::UNIX -e '
        my $path = shift @ARGV;
        my $srv = IO::Socket::UNIX->new(
            Type   => SOCK_STREAM,
            Local  => $path,
            Listen => 5,
        ) or die "bind $path failed: $!";
        $SIG{TERM} = sub { unlink $path; exit 0; };
        $SIG{INT}  = sub { unlink $path; exit 0; };
        while (1) { select(undef, undef, undef, 1); }
    ' "$live_sock" &
    live_listener_pid=$!

    local wait_ticks=0
    while [[ ! -S "$live_sock" && "$wait_ticks" -lt 50 ]]; do
        sleep 0.05
        wait_ticks=$((wait_ticks + 1))
    done
    [[ -S "$live_sock" ]] || fail "failed to bind pre-existing test Unix socket at $live_sock"

    local failing_compositor="$test_tmp/failing-compositor"
    cat >"$failing_compositor" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail
echo "mock compositor: SocketInUse" >&2
exit 1
EOF
    chmod +x "$failing_compositor"

    if XDG_RUNTIME_DIR="$live_runtime" \
        TYCHO_GREETER_COMPOSITOR="$failing_compositor" \
        TYCHO_GREETER_BACKEND="headless" \
        TYCHO_GREETER_REGREET="/bin/true" \
        TYCHO_GREETER_CONFIG="$REGREET_CONF" \
        TYCHO_GREETER_SESSION_CLI="/nonexistent/tycho-session" \
        TYCHO_GREETER_TIMEOUT_SECS="2" \
        "$SESSION_BIN" >/dev/null 2>&1; then
        fail "live launch unexpectedly succeeded when compositor exited with SocketInUse"
    fi
    [[ -S "$live_sock" && ! -L "$live_sock" ]] \
        || fail "live launch deleted pre-existing listening Unix socket at $live_sock"
    kill -0 "$live_listener_pid" 2>/dev/null \
        || fail "pre-existing Unix socket listener died unexpectedly"
    kill -TERM "$live_listener_pid" 2>/dev/null || true
    wait "$live_listener_pid" 2>/dev/null || true
    live_listener_pid=""

    echo "[5/6] Running end-to-end mock compositor + mock regreet lifecycle test..."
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
greeter_sock=""
while [[ \$# -gt 0 ]]; do
    case "\$1" in
        --socket)
            greeter_sock="\$2"
            shift 2
            ;;
        *)
            shift
            ;;
    esac
done
sock_path="\${XDG_RUNTIME_DIR}/wayland-9"
exec perl -MIO::Socket::UNIX -e '
    my (\$wl_path, \$ipc_path) = @ARGV;
    unlink \$wl_path if -e \$wl_path;
    my \$wl_srv = IO::Socket::UNIX->new(
        Type   => SOCK_STREAM,
        Local  => \$wl_path,
        Listen => 5,
    ) or die "bind \$wl_path failed: \$!";
    my \$ipc_srv;
    if (defined \$ipc_path && length \$ipc_path) {
        \$ipc_srv = IO::Socket::UNIX->new(
            Type   => SOCK_STREAM,
            Local  => \$ipc_path,
            Listen => 5,
        ) or die "bind \$ipc_path failed: \$!";
    }
    \$SIG{TERM} = sub { unlink \$wl_path; exit 0; };
    \$SIG{INT}  = sub { unlink \$wl_path; exit 0; };
    while (1) { select(undef, undef, undef, 1); }
' "\$sock_path" "\$greeter_sock"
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
if [[ ! -S "\$expected_sock" ]]; then
    echo "fake-regreet: expected bound Unix socket at \$expected_sock" >&2
    exit 13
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

    echo "[6/6] Verifying mock invocation records and clean teardown..."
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

    cleanup_verify_tmp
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
