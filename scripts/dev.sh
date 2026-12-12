#!/usr/bin/env bash
set -euo pipefail

cd "$(dirname "${BASH_SOURCE[0]}")/.."
export PATH="$PATH:$HOME/.bun/bin"
for tool in bun cargo; do
  if ! command -v "$tool" >/dev/null; then
    echo "$tool is required to run the LayerCove development servers." >&2
    exit 1
  fi
done
if [[ ! -d frontend/node_modules ]]; then
  (cd frontend && bun install --frozen-lockfile)
fi

# Use Bun to watch both processes, including on macOS where the system
# Bash lacks wait -n. Each group owns the children of its build tool.
exec bun --no-env-file - <<'JS'
import { resolve } from "node:path";

const { env } = process;
const port = env.BACKEND_PORT || env.PORT || "8000";
const servers = [];
const interrupted = new Promise(resolve => {
  process.once("SIGINT", () => resolve(130));
  process.once("SIGTERM", () => resolve(143));
});

function start(cwd, cmd, overrides) {
  servers.push(Bun.spawn(cmd, {
    cwd, env: { ...env, ...overrides }, detached: true,
    stdout: "inherit", stderr: "inherit",
  }));
}

try {
  start("rust", ["cargo", "run", "--locked", "--bin", "layercove-rs"], {
    PORT: port,
    DATA_DIR: resolve(env.DATA_DIR || "data"),
    STATIC_DIR: resolve(env.STATIC_DIR || "static"),
    GCODE_VIEWER_DIR: resolve(env.GCODE_VIEWER_DIR || "gcode_viewer"),
  });
  start("frontend", ["bun", "run", "dev"], { BACKEND_PORT: port });
  console.log(`Backend at http://localhost:${port}. Press Ctrl+C to stop both servers.`);
  process.exitCode = await Promise.race([interrupted, ...servers.map(server => server.exited)]);
} finally {
  for (const server of servers) {
    try { process.kill(-server.pid, "SIGTERM"); }
    catch (error) { if (error.code !== "ESRCH") throw error; }
  }
  await Promise.all(servers.map(server => server.exited));
}
JS
