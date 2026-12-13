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
import { isAbsolute, resolve } from "node:path";
import { parseEnv } from "node:util";

const { env } = process;
const dotenv = Bun.file(".env");
const defaults = await dotenv.exists() ? parseEnv(await dotenv.text()) : {};
const backend = { ...defaults, ...env };
const port = env.BACKEND_PORT || env.PORT || backend.BACKEND_PORT || backend.PORT || "8000";

// Match the legacy prefix stripped by Db::connect and SQLx's two URL forms.
function databaseUrl(url) {
  const match = /^(sqlite\+aiosqlite:\/\/\/|sqlite:(?:\/\/)?)(file:)?([^?]+)(\?.*)?$/.exec(url);
  if (!match) return url;
  const [, prefix, file = "", path, options = ""] = match;
  if (isAbsolute(path) || path === ":memory:" || new URLSearchParams(options).get("mode") === "memory") {
    return url;
  }
  return prefix + file + resolve(path) + options;
}
if (backend.DATABASE_URL) backend.DATABASE_URL = databaseUrl(backend.DATABASE_URL);
const servers = [];
const interrupted = new Promise(resolve => {
  process.on("SIGINT", () => resolve(130));
  process.on("SIGTERM", () => resolve(143));
});

function start(cwd, cmd, overrides) {
  servers.push(Bun.spawn(cmd, {
    cwd, env: { ...env, ...overrides }, detached: true,
    stdout: "inherit", stderr: "inherit",
  }));
}

function signalGroup(server, signal) {
  try {
    process.kill(-server.pid, signal);
    return true;
  } catch (error) {
    if (error.code === "ESRCH") return false;
    if (signal === 0 && error.code === "EPERM") return true;
    console.error("Could not signal process group", server.pid, signal, error.code);
    process.exitCode ||= 1;
    return signal !== 0;
  }
}

async function waitForGroups(groups, timeout) {
  const deadline = performance.now() + timeout;
  while (groups.length && performance.now() < deadline) {
    await Bun.sleep(100);
    groups = groups.filter(server => signalGroup(server, 0));
  }
  return groups;
}

try {
  start("rust", ["cargo", "run", "--locked", "--bin", "layercove-rs"], {
    ...backend,
    PORT: port,
    DATA_DIR: resolve(backend.DATA_DIR || "data"),
    STATIC_DIR: resolve(backend.STATIC_DIR || "static"),
    GCODE_VIEWER_DIR: resolve(backend.GCODE_VIEWER_DIR || "gcode_viewer"),
  });
  start("frontend", ["bun", "run", "dev"], { BACKEND_PORT: port });
  console.log(`Backend at http://localhost:${port}. Press Ctrl+C to stop both servers.`);
  process.exitCode = await Promise.race([interrupted, ...servers.map(server => server.exited)]);
} finally {
  // Leaders can exit before their children. Allow Rust's 25s drain to finish.
  const groups = servers.filter(server => signalGroup(server, "SIGTERM"));
  const remaining = await waitForGroups(groups, 30_000);
  for (const server of remaining) signalGroup(server, "SIGKILL");
  for (const server of await waitForGroups(remaining, 1000)) {
    console.error("Process group still present after shutdown:", server.pid);
    process.exitCode ||= 1;
    server.unref();
  }
}
JS
