#!/usr/bin/env bash
set -euo pipefail
source "$(dirname "$0")/scripts/heavy-lock.sh"

cd "$(dirname "$0")/frontend"
bun install --frozen-lockfile
exec bun run check
