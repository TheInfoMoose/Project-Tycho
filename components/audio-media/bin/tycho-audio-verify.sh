#!/usr/bin/env bash
set -euo pipefail

# Project-Tycho audio-media SPA-JSON configuration & D9 gaming/Bluetooth verifier.

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
COMPONENT_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"

PIPEWIRE_CONF="$COMPONENT_DIR/config/pipewire-tycho.conf"
PIPEWIRE_CLIENT_CONF="$COMPONENT_DIR/config/pipewire-client-tycho.conf"
WIREPLUMBER_CONF="$COMPONENT_DIR/config/wireplumber-tycho.conf"
WIREPLUMBER_BT_CONF="$COMPONENT_DIR/config/wireplumber-bluetooth-tycho.conf"
SYSTEMD_TARGET="$COMPONENT_DIR/systemd/tycho-audio.target"
README_FILE="$COMPONENT_DIR/README.md"

ALL_CONFS=(
    "$PIPEWIRE_CONF"
    "$PIPEWIRE_CLIENT_CONF"
    "$WIREPLUMBER_CONF"
    "$WIREPLUMBER_BT_CONF"
)

usage() {
    cat <<'EOF'
Usage: tycho-audio-verify.sh --self-test | -h | --help

Validates Project-Tycho audio-media PipeWire/WirePlumber 0.5 SPA-JSON drop-ins,
balanced {} and [] delimiters, D9 gaming dynamic clock rates (44.1-96 kHz,
min-quantum = 64), aligned ALSA quantum ("256/48000"), WirePlumber 0.5 Bluetooth
codec configuration, and absence of legacy WirePlumber 0.4 node.rules syntax.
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

check_spa_json_balance() {
    local file="$1"
    awk -v fname="$file" '
    BEGIN {
        top = 0
        seen_delim = 0
        err = 0
    }
    {
        in_str = 0
        escaped = 0
        n = length($0)
        for (i = 1; i <= n; i++) {
            ch = substr($0, i, 1)
            if (in_str) {
                if (escaped) {
                    escaped = 0
                } else if (ch == "\\") {
                    escaped = 1
                } else if (ch == "\"") {
                    in_str = 0
                }
                continue
            }
            if (ch == "#") {
                break
            }
            if (ch == "\"") {
                in_str = 1
                continue
            }
            if (ch == "{" || ch == "[") {
                seen_delim = 1
                top++
                stack[top] = ch
                line_stack[top] = NR
            } else if (ch == "}" || ch == "]") {
                expected = (ch == "}") ? "{" : "["
                if (top == 0 || stack[top] != expected) {
                    printf("SPA-JSON delimiter mismatch in %s:%d: unexpected %s\n", fname, NR, ch) > "/dev/stderr"
                    err = 1
                    exit 1
                }
                top--
            }
        }
        if (in_str) {
            printf("SPA-JSON unterminated string in %s:%d\n", fname, NR) > "/dev/stderr"
            err = 1
            exit 1
        }
    }
    END {
        if (err) {
            exit 1
        }
        if (!seen_delim) {
            printf("SPA-JSON structure missing delimiters in %s\n", fname) > "/dev/stderr"
            exit 1
        }
        if (top != 0) {
            printf("SPA-JSON unclosed %s opened at %s:%d\n", stack[top], fname, line_stack[top]) > "/dev/stderr"
            exit 1
        }
    }
    ' "$file" || fail "SPA-JSON balance check failed for $file"
}

run_self_test() {
    echo "[1/5] Checking required audio-media files..."
    for conf in "${ALL_CONFS[@]}"; do
        require_file "$conf"
    done
    require_file "$SYSTEMD_TARGET"
    require_file "$README_FILE"

    echo "[2/5] Verifying SPA-JSON structural delimiter balance across all 4 drop-ins..."
    for conf in "${ALL_CONFS[@]}"; do
        check_spa_json_balance "$conf"
    done

    echo "[3/5] Verifying PipeWire gaming dynamic clock rates and low-latency quantum (D9)..."
    require_pattern "$PIPEWIRE_CONF" '^context\.properties = \{' 'context.properties block'
    require_pattern "$PIPEWIRE_CONF" 'default\.clock\.rate = 48000' 'default.clock.rate = 48000'
    require_pattern "$PIPEWIRE_CONF" 'default\.clock\.allowed-rates = \[ 44100 48000 88200 96000 \]' 'dynamic clock rates 44.1/48/88.2/96 kHz'
    require_pattern "$PIPEWIRE_CONF" 'default\.clock\.quantum = 256' 'default.clock.quantum = 256'
    require_pattern "$PIPEWIRE_CONF" 'default\.clock\.min-quantum = 64' 'default.clock.min-quantum = 64'
    require_pattern "$PIPEWIRE_CONF" 'default\.clock\.max-quantum = 2048' 'default.clock.max-quantum = 2048'

    echo "[4/5] Verifying WirePlumber 0.5 ALSA quantum alignment and Bluetooth headset codecs..."
    require_pattern "$WIREPLUMBER_CONF" '^monitor\.alsa\.rules = \[' 'monitor.alsa.rules section'
    require_pattern "$WIREPLUMBER_CONF" 'node\.latency = "256/48000"' 'aligned ALSA node.latency = "256/48000"'
    require_pattern "$WIREPLUMBER_CONF" 'node\.pause-on-idle = false' 'node.pause-on-idle = false'
    require_pattern "$WIREPLUMBER_CONF" 'session\.suspend-timeout-seconds = 0' 'session.suspend-timeout-seconds = 0'
    require_pattern "$WIREPLUMBER_CONF" '^stream\.rules = \[' 'screencast stream.rules section'
    require_pattern "$PIPEWIRE_CLIENT_CONF" '^stream\.rules = \[' 'client stream.rules section'

    require_pattern "$WIREPLUMBER_BT_CONF" '^monitor\.bluez\.properties = \{' 'monitor.bluez.properties section'
    require_pattern "$WIREPLUMBER_BT_CONF" 'bluez5\.enable-sbc-xq = true' 'bluez5.enable-sbc-xq'
    require_pattern "$WIREPLUMBER_BT_CONF" 'bluez5\.enable-msbc = true' 'bluez5.enable-msbc'
    require_pattern "$WIREPLUMBER_BT_CONF" 'bluez5\.enable-hw-volume = true' 'bluez5.enable-hw-volume'
    require_pattern "$WIREPLUMBER_BT_CONF" 'bluez5\.hfphsp-backend = "native"' 'bluez5.hfphsp-backend = "native"'
    require_pattern "$WIREPLUMBER_BT_CONF" 'bluez5\.roles = \[ a2dp_sink a2dp_source hfp_hf hfp_ag hsp_hs hsp_ag \]' 'bluez5.roles'
    require_pattern "$WIREPLUMBER_BT_CONF" 'bluez5\.codecs = \[ ldac aptx_hd aptx aac sbc_xq sbc \]' 'bluez5.codecs'
    require_pattern "$WIREPLUMBER_BT_CONF" '^monitor\.bluez\.rules = \[' 'monitor.bluez.rules section'
    require_pattern "$WIREPLUMBER_BT_CONF" 'device\.name = "~bluez_card\.\*"' 'bluez_card match rule'
    require_pattern "$WIREPLUMBER_BT_CONF" 'bluez5\.auto-connect = \[ a2dp_sink hfp_hf \]' 'bluez5.auto-connect'
    require_pattern "$WIREPLUMBER_BT_CONF" 'bluez5\.hw-volume = \[ a2dp_sink hfp_hf \]' 'bluez5.hw-volume'

    echo "[5/5] Verifying absence of legacy WirePlumber 0.4 node.rules syntax..."
    for conf in "${ALL_CONFS[@]}"; do
        if grep -Eq '^[[:space:]]*node\.rules[[:space:]]*=' "$conf"; then
            fail "legacy WirePlumber 0.4 'node.rules =' found in $conf"
        fi
    done

    echo "PASS: audio-media SPA-JSON configs, gaming clock rates, Bluetooth codecs, and WirePlumber 0.5 rules verified."
}

if [[ $# -ne 1 ]]; then
    usage >&2
    exit 2
fi

case "$1" in
    --self-test)
        run_self_test
        ;;
    -h|--help)
        usage
        ;;
    *)
        echo "Error: unknown argument: $1" >&2
        usage >&2
        exit 2
        ;;
esac
