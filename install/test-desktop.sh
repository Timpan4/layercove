#!/usr/bin/env bash
# Exercise the installer against the shipped template without starting Docker.
set -euo pipefail
cd "$(dirname "$0")/.."
source install/docker-install.sh

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
cp docker-compose.yml "$work/"
cd "$work"
OS_TYPE=macos
PORT=8123
TIMEZONE=UTC
create_env_file
customize_compose
bun - <<'JS'
    import assert from "node:assert/strict"
    const template = await Bun.file("docker-compose.yml").text()
    const { layercove, spoolman } = Bun.YAML.parse(template.replaceAll("${PORT:-8000}", process.env.PORT)).services
    assert.equal(process.env.PORT, "8123")
    assert.equal(layercove.network_mode, undefined)
    assert.deepEqual(layercove.ports, ["8123:8123"])
    assert.ok(layercove.environment.includes("PORT=8123"))
    assert.deepEqual(spoolman.ports, ["127.0.0.1:7912:8000"])
JS
