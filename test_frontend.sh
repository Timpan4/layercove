#!/usr/bin/env bash
set -euo pipefail

cd "$(dirname "$0")/frontend"
bun install --frozen-lockfile
exec bun run check
