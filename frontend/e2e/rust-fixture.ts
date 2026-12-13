import { execFile, spawn } from 'node:child_process';
import { once } from 'node:events';
import { resolve } from 'node:path';
import { createInterface } from 'node:readline';
import { promisify } from 'node:util';
import { expect, test as base } from './test';

export { expect };

const rust = resolve(import.meta.dirname, '../../rust');
type Scenario = 'archives' | 'maintenance' | 'notifications' | 'notifications-empty' | 'stats';

async function fixtureBinary() {
  const override = process.env.LAYERCOVE_FIXTURE_BIN;
  if (override) return resolve(override);

  // Let Cargo own the target directory, including workspace-specific caches
  // and symlinks. It reports the executable even on an up-to-date build.
  const { stdout } = await promisify(execFile)('cargo', [
    'build', '--locked', '--example', 'browser-fixture', '--message-format=json-render-diagnostics',
  ], { cwd: rust, maxBuffer: 8 * 1024 * 1024 });
  for (const line of stdout.trim().split('\n').reverse()) {
    const artifact = JSON.parse(line);
    if (artifact.reason === 'compiler-artifact' && artifact.target?.name === 'browser-fixture'
      && typeof artifact.executable === 'string') return artifact.executable as string;
  }
  throw new Error('Cargo completed without a browser-fixture executable');
}

async function withFixture(binary: string, scenario: Scenario, use: (url: string) => Promise<void>) {
  // Only the build needs the developer's environment. Keep application settings
  // and secrets out of the disposable server.
  const child = spawn(binary, [scenario], {
    cwd: rust,
    env: { TMPDIR: process.env.TMPDIR },
    stdio: ['pipe', 'pipe', 'inherit'],
  });
  const lines = createInterface({ input: child.stdout });
  const closed = once(child, 'close');
  try {
    const [line] = await Promise.race([
      once(lines, 'line', { signal: AbortSignal.timeout(15_000) }),
      closed.then(() => { throw new Error(`${scenario} fixture exited before announcing its port`); }),
    ]);
    const port = Number(line);
    if (!Number.isInteger(port) || port < 1 || port > 65535) {
      throw new Error(`Invalid port from ${scenario} fixture: ${line}`);
    }
    const host = '127.0.0.1';
    const url = `http://${host}:${port}`;
    const health = await fetch(url + '/health', { redirect: 'error', signal: AbortSignal.timeout(5000) });
    expect(health.ok).toBe(true);
    expect(await health.json()).toMatchObject({ bind_host: host, writes: [] });
    await use(url);
  } finally {
    lines.close();
    child.stdin.end();
    const forceStop = setTimeout(() => child.kill('SIGKILL'), 5000);
    await closed.finally(() => clearTimeout(forceStop));
  }
  if (child.exitCode !== 0) {
    throw new Error(`${scenario} fixture exited with ${child.signalCode ?? child.exitCode}`);
  }
}

export const test = base.extend<
  { notificationFixture: string; emptyLogs: boolean },
  { binary: string; archiveFixture: string; providerFixture: string; exportFixture: string }
>({
  binary: [async ({ launchOptions: _launchOptions }, use) => use(await fixtureBinary()), {
    scope: 'worker', timeout: 600_000,
  }],
  archiveFixture: [async ({ binary }, use) => withFixture(binary, 'archives', use), { scope: 'worker' }],
  providerFixture: [async ({ binary }, use) => withFixture(binary, 'maintenance', use), { scope: 'worker' }],
  exportFixture: [async ({ binary }, use) => withFixture(binary, 'stats', use), { scope: 'worker' }],
  // Cleanup writes to SQLite, so every notification test needs its own database.
  emptyLogs: [false, { option: true }],
  notificationFixture: async ({ binary, emptyLogs }, use) =>
    withFixture(binary, emptyLogs ? 'notifications-empty' : 'notifications', use),
});
