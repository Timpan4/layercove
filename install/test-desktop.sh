#!/usr/bin/env bash
# Exercise the installer against the shipped template without starting Docker.
set -euo pipefail
cd "$(dirname "$0")/.."
source install/docker-install.sh

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
for name in compose.yaml compose.yml docker-compose.yaml docker-compose.yml .env .git; do
    existing="$work/existing-$name"
    mkdir "$existing"
    printf 'preserve me\n' > "$existing/$name"
    if (INSTALL_PATH="$existing"; create_install_dir) > "$work/result" 2>&1; then
        echo "Installer accepted an existing $name" >&2
        exit 1
    fi
    grep -q 'Existing installation found' "$work/result"
    grep -Fxq 'preserve me' "$existing/$name"
done
INSTALL_PATH="$work/fresh"
(create_install_dir)
test -d "$INSTALL_PATH"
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
