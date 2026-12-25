#!/usr/bin/env bash
set -euo pipefail
source "$(dirname "$0")/scripts/heavy-lock.sh"

cd "$(dirname "$0")/rust"
case "${1:-}" in
  -h|--help)
    echo "Usage: $0 [--full | cargo test arguments]"
    echo "Set LAYERCOVE_TEST_POSTGRES to an empty, disposable database to include the PostgreSQL rollout with --full."
    exit 0 ;;
  --full)
    shift
    if (( $# )); then echo "--full cannot be combined with a test filter" >&2; exit 2; fi
    full=true ;;
  *) full=false ;;
esac

cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked "$@"

if "$full"; then
  if [[ -n "${LAYERCOVE_TEST_POSTGRES:-}" ]]; then
    cargo test --locked --test replicas postgres_rollout -- --ignored
  else
    echo "Skipping PostgreSQL rollout. Set LAYERCOVE_TEST_POSTGRES to an empty, disposable database." >&2
  fi
fi
