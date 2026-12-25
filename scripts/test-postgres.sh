#!/usr/bin/env bash
# Run the Rust suites against PostgreSQL. Advisory locks for workers and
# restores span a whole database, so the tests in one suite run serially. Each
# suite gets a database of its own, which lets several suites run at once.
set -euo pipefail
source "$(dirname "$0")/heavy-lock.sh"

base=${LAYERCOVE_TEST_PG_SCHEMAS:?Set it to the URL of a disposable PostgreSQL database}
jobs=${LAYERCOVE_TEST_PG_JOBS:-4}
command -v psql >/dev/null || { echo "psql is required" >&2; exit 1; }
cd "$(dirname "$0")/../rust"

cargo test --locked --tests --no-run
logs=$(mktemp -d)
trap 'rm -rf "$logs"' EXIT

run_suite() {
    local suite=$1 target=(--test "$1") start=$SECONDS status=0
    if [[ $suite == lib ]]; then target=(--lib); fi
    local database="lc_${RUN_ID}_$suite" query=
    if [[ $BASE == *\?* ]]; then query="?${BASE#*\?}"; fi
    local url=${BASE%%\?*}
    {
        psql --no-psqlrc --quiet --set ON_ERROR_STOP=1 "$BASE" -c "CREATE DATABASE $database" &&
            LAYERCOVE_TEST_PG_SCHEMAS="${url%/*}/$database$query" \
                cargo test --locked "${target[@]}" -- --test-threads=1
    } > "$LOGS/$suite" 2>&1 || status=$?
    psql --no-psqlrc --quiet "$BASE" -c "DROP DATABASE IF EXISTS $database WITH (FORCE)" >> "$LOGS/$suite" 2>&1 || true
    # One write per suite keeps the output of concurrent suites apart.
    printf '%s\n' "== $suite: exit $status after $((SECONDS - start))s"$'\n'"$(< "$LOGS/$suite")"
    return "$status"
}
export -f run_suite
export BASE=$base LOGS=$logs RUN_ID="$$_$RANDOM"

# Start the longest suites first so that none of them is left running alone.
# File size is a good enough estimate, and new suites are picked up by name.
{
    echo lib
    ls -S layercove-rs/tests/*.rs | xargs -n1 basename -s .rs
} | xargs -P "$jobs" -I{} bash -c 'run_suite "$1"' _ {}
