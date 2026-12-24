#!/usr/bin/env bash
# Build and test a separate Compose project. Never stop the production stack.
set -euo pipefail
source "$(dirname "$0")/scripts/heavy-lock.sh"
cd "$(dirname "$0")"

build=true
backend=true
frontend=true
integration=true
fresh=false
for option in "$@"; do
    case "$option" in
        --build-only)       backend=false; frontend=false; integration=false ;;
        --backend-only)     build=false; frontend=false; integration=false ;;
        --frontend-only)    build=false; backend=false; integration=false ;;
        --integration-only) build=false; backend=false; frontend=false ;;
        --skip-build)       build=false ;;
        --skip-integration) integration=false ;;
        --fresh)            fresh=true ;;
        -h|--help)
            echo "Usage: $0 [--build-only|--backend-only|--frontend-only|--integration-only]"
            echo "          [--skip-build] [--skip-integration] [--fresh]"
            echo "  --skip-build skips production-image verification. Compose still builds the selected test services."
            exit 0 ;;
        *) echo "Unknown option: $option" >&2; exit 2 ;;
    esac
done

services=()
if $build || $integration; then services+=(integration); fi
if $backend; then services+=(backend-test); fi
if $frontend; then services+=(frontend-test); fi
if $integration; then services+=(integration-test-runner); fi
if (( ${#services[@]} == 0 )); then
    echo "Select at least one test." >&2
    exit 2
fi

compose=(docker compose --project-name "layercove-test-$$" -f docker-compose.test.yml)
cleanup() {
    if (( $? != 0 )) && $integration; then
        "${compose[@]}" logs integration >&2 || true
    fi
    "${compose[@]}" down --rmi local || true
}
trap cleanup EXIT

options=()
if $fresh; then options=(--no-cache); fi
# Compose would build these together, with two full Rust compiles at once.
for service in "${services[@]}"; do
    "${compose[@]}" build "${options[@]}" "$service"
done
if $build; then
    "${compose[@]}" run --rm --no-deps -T integration sh -es <<'CHECK'
        test -x /app/layercove-rs
        test -s "$STATIC_DIR/index.html"
        test -s "$GCODE_VIEWER_DIR/index.html"
        test -w "$DATA_DIR"
        test "$(id -u)" != 0
        for tool in ffmpeg ffprobe ssh ssh-keygen openssl; do command -v "$tool"; done
CHECK
    "${compose[@]}" run --rm --no-deps -e LAYERCOVE_ROLE=migrate integration
fi
if $backend; then "${compose[@]}" run --rm backend-test; fi
if $frontend; then "${compose[@]}" run --rm frontend-test; fi
if $integration; then
    "${compose[@]}" up --no-build --wait --wait-timeout 120 integration
    "${compose[@]}" run --rm --no-deps integration-test-runner
fi
