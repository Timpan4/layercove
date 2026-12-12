#!/usr/bin/env bash
# Run independent checks in parallel and keep the summary in request order.
set -uo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")" || exit 1

usage() {
    cat <<'HELP'
Usage: ./test_security.sh [--full | SCAN ...]
  No arguments    Run cargo-audit and bun-audit
  --full          Include CodeQL and Trivy
  cargo-audit     Rust dependencies (requires cargo-audit)
  bun-audit       Frontend production dependencies
  codeql          All CodeQL checks, using codeql or gh codeql
  codeql-actions  GitHub Actions
  codeql-rust     Rust
  codeql-js       JavaScript and TypeScript
  codeql-python   Python companion and tools
  trivy           Both Trivy checks
  trivy-image     Production image (requires Docker)
  trivy-config    Dockerfile and deployment configuration
HELP
}

case "${1:-}" in
    --help|-h) usage; exit 0 ;;
    --full) set -- cargo-audit bun-audit codeql trivy ;;
    "") set -- cargo-audit bun-audit ;;
esac
scans=()
for scan in "$@"; do
    case "$scan" in
        codeql) scans+=(codeql-actions codeql-rust codeql-js codeql-python) ;;
        trivy) scans+=(trivy-image trivy-config) ;;
        cargo-audit|bun-audit|codeql-actions|codeql-rust|codeql-js|codeql-python|trivy-image|trivy-config)
            scans+=("$scan") ;;
        *) echo "Unknown scan: $scan" >&2; usage >&2; exit 2 ;;
    esac
done

work_dir=$(mktemp -d) || exit 1
trap 'rm -rf -- "$work_dir"' EXIT

# Keep skipped tools distinct from a checker returning a nonzero status.
require_tool() {
    if ! command -v "$1" >/dev/null; then
        echo "Skipping because $1 is unavailable."
        exit 77
    fi
}

scan_codeql() {
    local language=$1 database="$work_dir/$2" report="$work_dir/$2.sarif"
    local cli=(codeql)
    if ! command -v codeql >/dev/null; then
        require_tool gh
        if ! gh codeql version >/dev/null 2>&1; then
            echo "Skipping because the CodeQL CLI is unavailable."
            exit 77
        fi
        cli=(gh codeql)
    fi
    require_tool bun
    local suite="codeql/$language-queries"
    if [[ "$language" == javascript ]]; then
        suite="$suite:codeql-suites/javascript-security-and-quality.qls"
    fi
    "${cli[@]}" database create "$database" --language="$language" --build-mode=none \
        --codescanning-config=.codeql/codeql-config.yml --threads=0 || return 1
    "${cli[@]}" database analyze "$database" "$suite" \
        --threads=0 --format=sarifv2.1.0 --output="$report" || return 1
    bun -e '
      const report = await Bun.file(process.argv[1]).json();
      const results = report.runs.flatMap(run => run.results ?? []);
      for (const result of results) {
        const loc = result.locations?.[0]?.physicalLocation;
        const path = loc?.artifactLocation?.uri ?? "";
        const line = loc?.region?.startLine ?? "";
        console.log(result.ruleId, path + ":" + line, result.message.text);
      }
      console.log(results.length + " findings.");
    ' "$report"
}

run_scan() {
    case "$1" in
        cargo-audit)
            require_tool cargo-audit
            cd rust && cargo audit ;;
        bun-audit)
            require_tool bun
            cd frontend && bun audit --prod --audit-level=high ;;
        codeql-js) scan_codeql javascript "$2" ;;
        codeql-*) scan_codeql "${1#codeql-}" "$2" ;;
        trivy-image)
            require_tool trivy
            require_tool docker
            local iidfile="$work_dir/$2.iid" image
            docker build --iidfile "$iidfile" . || return 1
            image=$(<"$iidfile") || return 1
            [[ "$image" =~ ^sha256:[0-9a-f]{64}$ ]] || return 1
            trivy image --severity CRITICAL,HIGH,MEDIUM "$image" ;;
        trivy-config)
            require_tool trivy
            trivy config --severity CRITICAL,HIGH,MEDIUM \
                --skip-dirs frontend/node_modules --skip-dirs rust/target . ;;
    esac
}

pids=()
for i in "${!scans[@]}"; do
    (
        run_scan "${scans[$i]}" "$i" 2>&1 | sed "s/^/[${scans[$i]}] /"
    ) &
    pids+=("$!")
done

passed=0
failed=0
skipped=0
for i in "${!pids[@]}"; do
    wait "${pids[$i]}"
    case $? in
        0)  result=PASS; passed=$((passed + 1)) ;;
        77) result=SKIP; skipped=$((skipped + 1)) ;;
        *)  result=FAIL; failed=$((failed + 1)) ;;
    esac
    printf '[%s] %s\n' "$result" "${scans[$i]}"
done
printf '%d passed, %d failed, %d skipped\n' "$passed" "$failed" "$skipped"
(( failed == 0 && passed > 0 ))
