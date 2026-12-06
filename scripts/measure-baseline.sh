#!/usr/bin/env bash
set -euo pipefail

SCRIPT_PATH="${BASH_SOURCE[0]}"

usage() {
  cat >&2 <<'EOF'
Usage:
  scripts/measure-baseline.sh --label <profile> [--out <path>] [--meminfo <path>] [--vram-file <path>]
  scripts/measure-baseline.sh --self-test

Options:
  --label <profile>     Required capture label (e.g., cosmic-steam-closed, lean-steam-open)
  --out <path>          Append Markdown capture block to <path> instead of stdout
  --meminfo <path>      Override /proc/meminfo path (for deterministic testing)
  --vram-file <path>    Override DRM mem_info_vram_used path (for deterministic testing)
  --self-test           Run built-in unit checks with synthetic fixtures
  -h, --help            Show this help message
EOF
}

parse_meminfo_field_kib() {
  local file="$1"
  local key="$2"
  awk -v k="${key}:" '$1 == k { print $2; found=1; exit } END { if (!found) print 0 }' "$file"
}

calc_mib_from_kib() {
  local kib="$1"
  awk -v v="$kib" 'BEGIN { if (v < 0) v = 0; printf "%d", int((v + 512) / 1024) }'
}

calc_mib_from_bytes() {
  local bytes="$1"
  awk -v v="$bytes" 'BEGIN { if (v < 0) v = 0; printf "%d", int((v + 524288) / 1048576) }'
}

read_vram_used_mib() {
  local vram_override="$1"
  local vram_override_set="$2"

  if [[ "$vram_override_set" == "1" ]]; then
    if [[ -n "$vram_override" && -r "$vram_override" ]]; then
      local raw
      raw="$(awk 'NR == 1 { print $1; exit }' "$vram_override" 2>/dev/null || true)"
      if [[ "$raw" =~ ^[0-9]+$ ]]; then
        calc_mib_from_bytes "$raw"
        return 0
      fi
    fi
    printf 'N/A'
    return 0
  fi

  local total_bytes=0
  local found_sysfs=0
  local drm_file
  for drm_file in /sys/class/drm/card[0-9]*/device/mem_info_vram_used; do
    if [[ -r "$drm_file" ]]; then
      local raw
      raw="$(awk 'NR == 1 { print $1; exit }' "$drm_file" 2>/dev/null || true)"
      if [[ "$raw" =~ ^[0-9]+$ ]]; then
        total_bytes="$(awk -v a="$total_bytes" -v b="$raw" 'BEGIN { printf "%.0f", a + b }')"
        found_sysfs=1
      fi
    fi
  done

  if [[ "$found_sysfs" == "1" ]]; then
    calc_mib_from_bytes "$total_bytes"
    return 0
  fi

  if command -v nvidia-smi >/dev/null 2>&1; then
    local nv_out
    nv_out="$(nvidia-smi --query-gpu=memory.used --format=csv,noheader,nounits 2>/dev/null || true)"
    if [[ -n "$nv_out" ]]; then
      local nv_sum
      nv_sum="$(printf '%s\n' "$nv_out" | awk '$1 ~ /^[0-9]+(\.[0-9]+)?$/ { sum += $1; found = 1 } END { if (found) printf "%d", int(sum + 0.5) }')"
      if [[ -n "$nv_sum" ]]; then
        printf '%s' "$nv_sum"
        return 0
      fi
    fi
  fi

  printf 'N/A'
}

collect_top_processes() {
  local uid
  uid="$(id -u)"
  local ps_out
  ps_out="$(ps -u "$uid" -o rss=,comm= 2>/dev/null || ps -eo rss=,comm= 2>/dev/null || true)"
  if [[ -z "$ps_out" ]]; then
    printf '%s\n' '- unavailable: 0 MiB'
    return 0
  fi

  printf '%s\n' "$ps_out" \
    | awk '$1 ~ /^[0-9]+$/ { print $0 }' \
    | sort -k1,1nr \
    | head -n 10 \
    | awk '{
        rss = $1
        $1 = ""
        sub(/^[[:space:]]+/, "")
        comm = $0
        mib = int((rss + 512) / 1024)
        printf "- %s: %d MiB\n", comm, mib
      }'
}

capture_report() {
  local label="$1"
  local meminfo_path="$2"
  local vram_override="$3"
  local vram_override_set="$4"

  if [[ ! -r "$meminfo_path" ]]; then
    printf 'Error: meminfo file is not readable: %s\n' "$meminfo_path" >&2
    return 1
  fi

  local arch kernel desktop wayland session timestamp
  arch="$(uname -m)"
  kernel="$(uname -r)"
  desktop="${XDG_CURRENT_DESKTOP:-unknown}"
  wayland="${WAYLAND_DISPLAY:-none}"
  session="${desktop} (${wayland})"
  timestamp="$(date -u '+%Y-%m-%dT%H:%M:%SZ')"

  local mem_total_kib mem_avail_kib ram_used_kib ram_used_mib
  mem_total_kib="$(parse_meminfo_field_kib "$meminfo_path" "MemTotal")"
  mem_avail_kib="$(parse_meminfo_field_kib "$meminfo_path" "MemAvailable")"
  ram_used_kib="$(awk -v t="$mem_total_kib" -v a="$mem_avail_kib" 'BEGIN { d = t - a; if (d < 0) d = 0; printf "%.0f", d }')"
  ram_used_mib="$(calc_mib_from_kib "$ram_used_kib")"

  local swap_total_kib swap_free_kib swap_used_kib swap_used_mib
  swap_total_kib="$(parse_meminfo_field_kib "$meminfo_path" "SwapTotal")"
  swap_free_kib="$(parse_meminfo_field_kib "$meminfo_path" "SwapFree")"
  swap_used_kib="$(awk -v t="$swap_total_kib" -v f="$swap_free_kib" 'BEGIN { d = t - f; if (d < 0) d = 0; printf "%.0f", d }')"
  swap_used_mib="$(calc_mib_from_kib "$swap_used_kib")"

  local vram_used_mib
  vram_used_mib="$(read_vram_used_mib "$vram_override" "$vram_override_set")"

  local top_procs top_one
  top_procs="$(collect_top_processes)"
  top_one="$(printf '%s\n' "$top_procs" | awk 'NR == 1 { sub(/^- /, ""); print; exit }')"
  if [[ -z "$top_one" ]]; then
    top_one="N/A"
  fi

  cat <<EOF

### Capture: ${label} (${timestamp})

- **Arch:** ${arch}
- **Kernel:** ${kernel}
- **Session:** ${session}
- **RAM Used:** ${ram_used_mib} MiB
- **Swap Used:** ${swap_used_mib} MiB
- **VRAM Used:** ${vram_used_mib} MiB

| Profile | Arch | Session | RAM Used (MiB) | Swap Used (MiB) | VRAM Used (MiB) | Top Compositor/Shell RSS | Notes |
|---|---|---|---|---|---|---|---|
| ${label} | ${arch} | ${session} | ${ram_used_mib} | ${swap_used_mib} | ${vram_used_mib} | ${top_one} | kernel ${kernel} |

Top 10 user processes by RSS:
${top_procs}
EOF
}

run_self_test() {
  local tmp_dir
  tmp_dir="$(mktemp -d)"
  trap 'rm -rf "$tmp_dir"' RETURN

  local synth_meminfo="${tmp_dir}/meminfo"
  local synth_vram="${tmp_dir}/mem_info_vram_used"
  local out_file="${tmp_dir}/report.md"
  local untouched_file="${tmp_dir}/should-not-exist.md"

  # Synthetic meminfo:
  # MemTotal = 33554432 kB (32768 MiB), MemAvailable = 30789632 kB (30068 MiB) -> RAM Used = 2700 MiB
  # SwapTotal = 8388608 kB (8192 MiB), SwapFree = 8257536 kB (8064 MiB) -> Swap Used = 128 MiB
  cat > "$synth_meminfo" <<'EOF'
MemTotal:       33554432 kB
MemFree:        24000000 kB
MemAvailable:   30789632 kB
SwapTotal:       8388608 kB
SwapFree:        8257536 kB
EOF

  # Synthetic DRM VRAM: 1782579200 bytes = 1700 MiB exactly
  printf '%s\n' "1782579200" > "$synth_vram"

  # Test 1: Synthetic RAM, Swap, VRAM math and Markdown row output via --out
  XDG_CURRENT_DESKTOP="tycho-test" WAYLAND_DISPLAY="wayland-0" \
    "$SCRIPT_PATH" \
      --label "lean-steam-closed" \
      --meminfo "$synth_meminfo" \
      --vram-file "$synth_vram" \
      --out "$out_file"

  if ! grep -q '| lean-steam-closed |' "$out_file"; then
    printf 'FAIL: missing Markdown profile row in output\n' >&2
    return 1
  fi
  if ! grep -q '| tycho-test (wayland-0) | 2700 | 128 | 1700 |' "$out_file"; then
    printf 'FAIL: expected RAM=2700, Swap=128, VRAM=1700 in Markdown row\n' >&2
    cat "$out_file" >&2
    return 1
  fi

  # Test 2: Missing VRAM file falls back to N/A and succeeds
  local na_output
  na_output="$(XDG_CURRENT_DESKTOP="COSMIC" WAYLAND_DISPLAY="wayland-1" \
    "$SCRIPT_PATH" \
      --label "cosmic-steam-closed" \
      --meminfo "$synth_meminfo" \
      --vram-file "${tmp_dir}/missing-vram")"

  if ! printf '%s\n' "$na_output" | grep -q '| COSMIC (wayland-1) | 2700 | 128 | N/A |'; then
    printf 'FAIL: expected N/A VRAM fallback in Markdown row\n' >&2
    printf '%s\n' "$na_output" >&2
    return 1
  fi

  # Test 3: Missing --label exits non-zero and does not touch --out
  if "$SCRIPT_PATH" --out "$untouched_file" >/dev/null 2>&1; then
    printf 'FAIL: missing --label should exit non-zero\n' >&2
    return 1
  fi
  if [[ -e "$untouched_file" ]]; then
    printf 'FAIL: --out file was created on missing --label error\n' >&2
    return 1
  fi

  # Test 4: Unknown flag exits non-zero and does not touch --out
  if "$SCRIPT_PATH" --label "lean-steam-open" --unknown-flag --out "$untouched_file" >/dev/null 2>&1; then
    printf 'FAIL: unknown flag should exit non-zero\n' >&2
    return 1
  fi
  if [[ -e "$untouched_file" ]]; then
    printf 'FAIL: --out file was created on unknown flag error\n' >&2
    return 1
  fi

  printf 'PASS: measure-baseline.sh --self-test (4/4 checks passed)\n'
}

main() {
  local label=""
  local out_path=""
  local meminfo_path="/proc/meminfo"
  local vram_file=""
  local vram_file_set="0"
  local self_test="0"

  while [[ $# -gt 0 ]]; do
    case "$1" in
      --label)
        if [[ $# -lt 2 || -z "$2" ]]; then
          printf 'Error: --label requires a non-empty value\n' >&2
          usage
          exit 1
        fi
        label="$2"
        shift 2
        ;;
      --out)
        if [[ $# -lt 2 || -z "$2" ]]; then
          printf 'Error: --out requires a file path\n' >&2
          usage
          exit 1
        fi
        out_path="$2"
        shift 2
        ;;
      --meminfo)
        if [[ $# -lt 2 || -z "$2" ]]; then
          printf 'Error: --meminfo requires a file path\n' >&2
          usage
          exit 1
        fi
        meminfo_path="$2"
        shift 2
        ;;
      --vram-file)
        if [[ $# -lt 2 || -z "$2" ]]; then
          printf 'Error: --vram-file requires a file path\n' >&2
          usage
          exit 1
        fi
        vram_file="$2"
        vram_file_set="1"
        shift 2
        ;;
      --self-test)
        self_test="1"
        shift
        ;;
      -h|--help)
        usage
        exit 0
        ;;
      *)
        printf 'Error: unknown argument: %s\n' "$1" >&2
        usage
        exit 1
        ;;
    esac
  done

  if [[ "$self_test" == "1" ]]; then
    run_self_test
    exit $?
  fi

  if [[ -z "$label" ]]; then
    printf 'Error: --label <profile> is required\n' >&2
    usage
    exit 1
  fi

  local report
  report="$(capture_report "$label" "$meminfo_path" "$vram_file" "$vram_file_set")"

  if [[ -n "$out_path" ]]; then
    printf '%s\n' "$report" >> "$out_path"
  else
    printf '%s\n' "$report"
  fi
}

main "$@"
