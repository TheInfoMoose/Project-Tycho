#!/usr/bin/env bash
set -euo pipefail

SCRIPT_PATH="${BASH_SOURCE[0]}"
SCRIPT_DIR="$(cd "$(dirname "$SCRIPT_PATH")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"

usage() {
  cat <<'EOF'
Usage:
  scripts/verify-release.sh [--manifest <path>] --check-manifest
  scripts/verify-release.sh [--manifest <path>] --check-scripts
  scripts/verify-release.sh [--manifest <path>] --check-rust
  scripts/verify-release.sh --self-test

Options:
  --manifest <path>   Manifest path to validate (default: packaging/novos-manifest.toml)
  --check-manifest    Validate manifest schema, architectures, paths, crates, and verify scripts
  --check-scripts     Run rktb strict audit, measure-baseline.sh, and all manifest verify scripts
  --check-rust        Run cargo fmt/clippy/test across all crates declared in the manifest
  --self-test         Run synthetic manifest rejection tests plus live --check-manifest and --check-scripts
  -h, --help          Show this help message
EOF
}

resolve_manifest_path() {
  local raw="$1"
  if [[ "$raw" == /* ]]; then
    printf '%s\n' "$raw"
  else
    printf '%s/%s\n' "$REPO_ROOT" "$raw"
  fi
}

is_safe_relative_path() {
  local p="$1"
  if [[ -z "$p" ]]; then
    return 1
  fi
  if [[ "$p" == /* ]]; then
    return 1
  fi
  if [[ "$p" == ".." || "$p" == ../* || "$p" == */.. || "$p" == */../* ]]; then
    return 1
  fi
  return 0
}

extract_section_field() {
  local manifest_file="$1"
  local target_section="$2"
  local target_key="$3"

  awk -v sec="$target_section" -v key="$target_key" '
    /^[[:space:]]*#/ || /^[[:space:]]*$/ { next }
    /^[[:space:]]*\[\[[^]]+\]\]/ {
      line = $0
      sub(/^[[:space:]]*\[\[/, "", line)
      sub(/\]\].*$/, "", line)
      current = line
      next
    }
    /^[[:space:]]*\[[^]]+\]/ {
      line = $0
      sub(/^[[:space:]]*\[/, "", line)
      sub(/\].*$/, "", line)
      current = line
      next
    }
    current == sec {
      pattern = "^[[:space:]]*" key "[[:space:]]*=[[:space:]]*\"[^\"]*\""
      if ($0 ~ pattern) {
        val = $0
        sub("^[[:space:]]*" key "[[:space:]]*=[[:space:]]*\"", "", val)
        sub("\".*$", "", val)
        print val
      }
    }
  ' "$manifest_file"
}

extract_all_path_fields() {
  local manifest_file="$1"

  awk '
    /^[[:space:]]*#/ || /^[[:space:]]*$/ { next }
    /^[[:space:]]*(manifest_path|source)[[:space:]]*=[[:space:]]*"[^"]*"/ {
      key = $0
      sub(/^[[:space:]]*/, "", key)
      sub(/[[:space:]]*=.*$/, "", key)
      val = $0
      sub(/^[[:space:]]*(manifest_path|source)[[:space:]]*=[[:space:]]*"/, "", val)
      sub(/".*$/, "", val)
      print key "\t" val
    }
  ' "$manifest_file"
}

check_manifest() {
  local manifest_file="$1"
  local errors=0

  if [[ ! -f "$manifest_file" ]]; then
    echo "FAIL: manifest file not found: $manifest_file" >&2
    return 1
  fi

  # 1. Validate top-level schema_version = 1
  if ! awk '
    /^[[:space:]]*#/ || /^[[:space:]]*$/ { next }
    /^[[:space:]]*\[/ { exit found ? 0 : 1 }
    /^[[:space:]]*schema_version[[:space:]]*=[[:space:]]*1([[:space:]]*(#.*)?)?$/ { found = 1 }
    END { exit found ? 0 : 1 }
  ' "$manifest_file"; then
    echo "FAIL: manifest missing top-level schema_version = 1" >&2
    errors=$((errors + 1))
  fi

  # 2. Validate top-level architectures includes both "amd64" and "arm64"
  local arch_line
  arch_line="$(awk '
    /^[[:space:]]*#/ || /^[[:space:]]*$/ { next }
    /^[[:space:]]*\[/ { exit }
    /^[[:space:]]*architectures[[:space:]]*=/ { print; exit }
  ' "$manifest_file")"

  if [[ -z "$arch_line" ]]; then
    echo "FAIL: manifest missing top-level architectures list" >&2
    errors=$((errors + 1))
  else
    if ! printf '%s\n' "$arch_line" | grep -q '"amd64"'; then
      echo "FAIL: manifest architectures missing \"amd64\"" >&2
      errors=$((errors + 1))
    fi
    if ! printf '%s\n' "$arch_line" | grep -q '"arm64"'; then
      echo "FAIL: manifest architectures missing \"arm64\"" >&2
      errors=$((errors + 1))
    fi
  fi

  # 3. Validate every manifest_path and source is strictly relative and exists
  local path_count=0
  local key val
  while IFS=$'\t' read -r key val; do
    [[ -z "$key" ]] && continue
    path_count=$((path_count + 1))
    if ! is_safe_relative_path "$val"; then
      echo "FAIL: invalid non-relative or traversal ${key}: ${val}" >&2
      errors=$((errors + 1))
      continue
    fi
    if [[ ! -f "$REPO_ROOT/$val" ]]; then
      echo "FAIL: missing ${key} file in repo: ${val}" >&2
      errors=$((errors + 1))
    fi
  done < <(extract_all_path_fields "$manifest_file")

  if [[ "$path_count" -eq 0 ]]; then
    echo "FAIL: manifest declares no manifest_path or source entries" >&2
    errors=$((errors + 1))
  fi

  # 4. Validate every components/*/Cargo.toml in the repo is declared in [[rust_crates]]
  local declared_crates
  declared_crates="$(extract_section_field "$manifest_file" "rust_crates" "manifest_path")"

  local crate_file rel_crate
  shopt -s nullglob
  for crate_file in "$REPO_ROOT"/components/*/Cargo.toml; do
    rel_crate="${crate_file#"$REPO_ROOT/"}"
    if ! printf '%s\n' "$declared_crates" | grep -Fxq "$rel_crate"; then
      echo "FAIL: repo crate not declared in [[rust_crates]]: ${rel_crate}" >&2
      errors=$((errors + 1))
    fi
  done

  # 5. Validate every components/*/bin/*-verify.sh in the repo is declared in [[verify_scripts]]
  local declared_verify
  declared_verify="$(extract_section_field "$manifest_file" "verify_scripts" "source")"

  local verify_file rel_verify
  for verify_file in "$REPO_ROOT"/components/*/bin/*-verify.sh; do
    rel_verify="${verify_file#"$REPO_ROOT/"}"
    if ! printf '%s\n' "$declared_verify" | grep -Fxq "$rel_verify"; then
      echo "FAIL: repo verify script not declared in [[verify_scripts]]: ${rel_verify}" >&2
      errors=$((errors + 1))
    fi
  done
  shopt -u nullglob

  if [[ "$errors" -ne 0 ]]; then
    return 1
  fi

  echo "PASS: manifest check succeeded ($manifest_file)"
  return 0
}

check_scripts() {
  local manifest_file="$1"

  if [[ ! -f "$manifest_file" ]]; then
    echo "FAIL: manifest file not found: $manifest_file" >&2
    return 1
  fi

  # 1. rktb strict audit (fail on non-zero exit or HierarchyDrift)
  local audit_out audit_rc=0
  audit_out="$(rktb --path "$REPO_ROOT" audit --strict 2>&1)" || audit_rc=$?
  if [[ "$audit_rc" -ne 0 ]]; then
    echo "FAIL: rktb audit --strict exited with code $audit_rc" >&2
    printf '%s\n' "$audit_out" >&2
    return 1
  fi
  if printf '%s\n' "$audit_out" | grep -q "HierarchyDrift"; then
    echo "FAIL: rktb audit --strict reported HierarchyDrift" >&2
    printf '%s\n' "$audit_out" >&2
    return 1
  fi

  # 2. Baseline harness self-test
  "$REPO_ROOT/scripts/measure-baseline.sh" --self-test

  # 3. Every component *-verify.sh declared in [[verify_scripts]]
  local ran=0
  local script_rel
  while IFS= read -r script_rel; do
    [[ -z "$script_rel" ]] && continue
    case "$script_rel" in
      components/*/bin/*-verify.sh)
        if ! is_safe_relative_path "$script_rel"; then
          echo "FAIL: unsafe verify script path: $script_rel" >&2
          return 1
        fi
        "$REPO_ROOT/$script_rel" --self-test
        ran=$((ran + 1))
        ;;
    esac
  done < <(extract_section_field "$manifest_file" "verify_scripts" "source")

  if [[ "$ran" -eq 0 ]]; then
    echo "FAIL: no component *-verify.sh scripts found in [[verify_scripts]]" >&2
    return 1
  fi

  echo "PASS: check-scripts succeeded (rktb audit + measure-baseline.sh + $ran component verify scripts)"
  return 0
}

check_rust() {
  local manifest_file="$1"

  if [[ ! -f "$manifest_file" ]]; then
    echo "FAIL: manifest file not found: $manifest_file" >&2
    return 1
  fi

  local checked=0
  local mp crate_dir
  while IFS= read -r mp; do
    [[ -z "$mp" ]] && continue
    if ! is_safe_relative_path "$mp"; then
      echo "FAIL: unsafe manifest_path: $mp" >&2
      return 1
    fi
    crate_dir="$REPO_ROOT/$(dirname "$mp")"
    echo "Checking Rust crate: $mp"
    (
      cd "$crate_dir"
      cargo fmt --all -- --check
      cargo clippy --workspace --all-targets -- -D warnings
      cargo test --workspace
    )
    checked=$((checked + 1))
  done < <(extract_section_field "$manifest_file" "rust_crates" "manifest_path")

  if [[ "$checked" -eq 0 ]]; then
    echo "FAIL: no crates found in [[rust_crates]]" >&2
    return 1
  fi

  echo "PASS: check-rust succeeded ($checked crates)"
  return 0
}

SELF_TEST_TMP_DIR=""

cleanup_self_test_tmp() {
  if [[ -n "$SELF_TEST_TMP_DIR" && -d "$SELF_TEST_TMP_DIR" ]]; then
    rm -rf "$SELF_TEST_TMP_DIR"
    SELF_TEST_TMP_DIR=""
  fi
}

run_self_test() {
  local base_manifest="$REPO_ROOT/packaging/novos-manifest.toml"
  SELF_TEST_TMP_DIR="$(mktemp -d)"
  trap cleanup_self_test_tmp EXIT
  local tmp_dir="$SELF_TEST_TMP_DIR"

  local passed=0
  local total=6

  # Test 1: Missing source file fails --check-manifest
  local m_missing="$tmp_dir/missing-source.toml"
  cp "$base_manifest" "$m_missing"
  cat >>"$m_missing" <<'EOF'

[[install_files]]
source = "components/nonexistent/missing-asset.conf"
target = "/etc/tycho/missing-asset.conf"
mode = "0644"
EOF
  if "$SCRIPT_PATH" --manifest "$m_missing" --check-manifest >/dev/null 2>&1; then
    echo "FAIL: self-test 1 (missing source file should have failed)" >&2
    return 1
  fi
  passed=$((passed + 1))

  # Test 2: Manifest omitting "arm64" fails --check-manifest
  local m_no_arm64="$tmp_dir/missing-arm64.toml"
  sed 's/architectures = \["amd64", "arm64"\]/architectures = ["amd64"]/' "$base_manifest" >"$m_no_arm64"
  if "$SCRIPT_PATH" --manifest "$m_no_arm64" --check-manifest >/dev/null 2>&1; then
    echo "FAIL: self-test 2 (missing arm64 should have failed)" >&2
    return 1
  fi
  passed=$((passed + 1))

  # Test 3: Manifest containing absolute /etc/... source path fails --check-manifest
  local m_abs="$tmp_dir/abs-source.toml"
  cp "$base_manifest" "$m_abs"
  cat >>"$m_abs" <<'EOF'

[[install_files]]
source = "/etc/tycho/absolute.conf"
target = "/etc/tycho/absolute.conf"
mode = "0644"
EOF
  if "$SCRIPT_PATH" --manifest "$m_abs" --check-manifest >/dev/null 2>&1; then
    echo "FAIL: self-test 3 (absolute source path should have failed)" >&2
    return 1
  fi
  passed=$((passed + 1))

  # Test 4: Manifest containing .. traversal source path fails --check-manifest
  local m_trav="$tmp_dir/traversal-source.toml"
  cp "$base_manifest" "$m_trav"
  cat >>"$m_trav" <<'EOF'

[[install_files]]
source = "components/../packaging/novos-manifest.toml"
target = "/etc/tycho/traversal.conf"
mode = "0644"
EOF
  if "$SCRIPT_PATH" --manifest "$m_trav" --check-manifest >/dev/null 2>&1; then
    echo "FAIL: self-test 4 (traversal source path should have failed)" >&2
    return 1
  fi
  passed=$((passed + 1))

  # Test 5: Live repository --check-manifest passes
  if ! check_manifest "$base_manifest"; then
    echo "FAIL: self-test 5 (live --check-manifest failed)" >&2
    return 1
  fi
  passed=$((passed + 1))

  # Test 6: Live repository --check-scripts passes
  if ! check_scripts "$base_manifest"; then
    echo "FAIL: self-test 6 (live --check-scripts failed)" >&2
    return 1
  fi
  passed=$((passed + 1))

  echo "PASS: verify-release.sh --self-test ($passed/$total checks passed)"
  return 0
}

main() {
  local manifest_arg="packaging/novos-manifest.toml"
  local do_check_manifest=0
  local do_check_scripts=0
  local do_check_rust=0
  local do_self_test=0

  if [[ $# -eq 0 ]]; then
    usage >&2
    exit 2
  fi

  while [[ $# -gt 0 ]]; do
    case "$1" in
      --manifest)
        if [[ $# -lt 2 || -z "$2" ]]; then
          echo "Error: --manifest requires a file path argument" >&2
          usage >&2
          exit 2
        fi
        manifest_arg="$2"
        shift 2
        ;;
      --check-manifest)
        do_check_manifest=1
        shift
        ;;
      --check-scripts)
        do_check_scripts=1
        shift
        ;;
      --check-rust)
        do_check_rust=1
        shift
        ;;
      --self-test)
        do_self_test=1
        shift
        ;;
      -h|--help)
        usage
        exit 0
        ;;
      *)
        echo "Error: unknown option: $1" >&2
        usage >&2
        exit 2
        ;;
    esac
  done

  if [[ "$do_check_manifest" -eq 0 && "$do_check_scripts" -eq 0 && "$do_check_rust" -eq 0 && "$do_self_test" -eq 0 ]]; then
    usage >&2
    exit 2
  fi

  local manifest_file
  manifest_file="$(resolve_manifest_path "$manifest_arg")"

  if [[ "$do_self_test" -eq 1 ]]; then
    run_self_test
  fi
  if [[ "$do_check_manifest" -eq 1 ]]; then
    check_manifest "$manifest_file"
  fi
  if [[ "$do_check_scripts" -eq 1 ]]; then
    check_scripts "$manifest_file"
  fi
  if [[ "$do_check_rust" -eq 1 ]]; then
    check_rust "$manifest_file"
  fi
}

main "$@"
