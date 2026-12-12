import { test } from 'bun:test'
import assert from 'node:assert/strict'
import { copyFile, mkdir, mkdtemp, readFile, rm, writeFile } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'

async function fixture(run) {
  const root = await mkdtemp(join(tmpdir(), 'layercove-tools-'))
  const env = { HOME: root, PATH: root + ':/usr/bin:/bin', REAL_BUN: process.execPath, TMPDIR: root }
  const write = (name, body) => writeFile(join(root, name), body, { mode: 0o755 })
  try {
    for (const dir of ['scripts', 'rust/target/debug', 'frontend/node_modules']) {
      await mkdir(join(root, dir), { recursive: true })
    }
    for (const file of ['dev.sh', 'test-calibration.mjs']) {
      await copyFile(join(import.meta.dir, file), join(root, 'scripts', file))
    }
    await run({ root, env, write })
  } finally {
    await rm(root, { recursive: true, force: true })
  }
}

async function launch({ root, env, write }, backend, frontend) {
  await write('cargo', '#!/bin/bash\n' + backend)
  // Exercise the real package script even when Bun resolves itself before PATH.
  await write('frontend/package.json', JSON.stringify({ scripts: { dev: 'exec bash ./fixture.sh' } }))
  await write('frontend/fixture.sh', '#!/bin/bash\n' + frontend)
  await write('bun', `#!/bin/bash
if [[ $1 == --no-env-file && -f fault.mjs ]]; then
  exec "$REAL_BUN" --preload ./fault.mjs "$@"
fi
exec "$REAL_BUN" "$@"`)
  const child = Bun.spawn(['bash', 'scripts/dev.sh'], { cwd: root, env, stdout: 'ignore', stderr: 'inherit' })
  return child.exited
}

async function settings(f) {
  const status = await launch(f, `
    printf '%s\\n' "$PORT" "$DATA_DIR" "$SECRET" "$DATABASE_URL" > ../backend
    while [[ ! -f ../frontend-ready ]]; do sleep .02; done
  `, `
    printf '%s\\n' "$BACKEND_PORT" "$SECRET" "$VITE_PRIVATE" > ../vite
    touch ../frontend-ready
    exec sleep 4
  `)
  assert.equal(status, 0)
  const values = async name => (await readFile(join(f.root, name), 'utf8')).split('\n').slice(0, -1)
  return { backend: await values('backend'), vite: await values('vite') }
}

test('root dotenv configures only the backend and exported settings win', () => fixture(async f => {
  await f.write('.env', 'PORT=8111\nDATA_DIR="local data"\nSECRET="private value"\nVITE_PRIVATE=hidden\n')
  assert.deepEqual(await settings(f), {
    backend: ['8111', join(f.root, 'local data'), 'private value', ''],
    vite: ['8111', '', ''],
  })
  Object.assign(f.env, { PORT: '8222', DATA_DIR: 'override' })
  assert.deepEqual((await settings(f)).backend, ['8222', join(f.root, 'override'), 'private value', ''])
}))

test('SQLite files resolve from the project with URL options and memory databases intact', () => fixture(async f => {
  for (const prefix of ['sqlite:', 'sqlite://', 'sqlite+aiosqlite:///']) {
    f.env.DATABASE_URL = prefix + 'db/test%20file.db?mode=rwc&cache=shared'
    assert.equal((await settings(f)).backend[3], prefix + f.root + '/db/test%20file.db?mode=rwc&cache=shared')
  }
  for (const url of ['sqlite:///tmp/a.db', 'sqlite::memory:', 'sqlite://:memory:?cache=shared',
    'sqlite:file:shared?cache=shared&mode=memory', 'sqlite+aiosqlite:///:memory:', 'postgres://localhost/example']) {
    f.env.DATABASE_URL = url
    assert.equal((await settings(f)).backend[3], url)
  }
}))

test('one failed signal does not prevent the other group shutting down', () => fixture(async f => {
  await f.write('fault.mjs', `
    const kill = process.kill
    let failed = false
    process.kill = (pid, signal) => {
      if (!failed && signal === 'SIGTERM') {
        failed = true
        throw Object.assign(Error('simulated failure'), { code: 'EPERM' })
      }
      return kill.call(process, pid, signal)
    }
  `)
  await launch(f, 'while [[ ! -f ../ready ]]; do sleep .02; done; exit 1', `
    trap 'touch ../stopped; exit' TERM
    touch ../ready
    for ((i=0;i<30;i++)); do sleep .05; done
  `)
  assert(await Bun.file(join(f.root, 'stopped')).exists())
}))

test('shutdown waits for a draining child and kills a stubborn descendant after grace', () => fixture(async f => {
  const started = performance.now()
  const status = await launch(f, `
    (trap '' TERM; exec sleep 45) &
    echo $! > ../pid
    (trap 'sleep .2; touch ../drained; exit' TERM; touch ../ready; while :; do sleep .1; done) &
    wait
  `, `
    while [[ ! -f ../ready ]]; do sleep .02; done
    exit 7
  `)
  const pid = Number(await readFile(join(f.root, 'pid'), 'utf8'))
  try {
    assert.equal(status, 7)
    assert(performance.now() - started >= 25000, 'cut short the Rust shutdown window')
    assert(await Bun.file(join(f.root, 'drained')).exists(), 'returned before drain')
    assert.throws(() => process.kill(pid, 0), { code: 'ESRCH' })
  } finally {
    try { process.kill(pid, 'SIGKILL') } catch (e) { if (e.code !== 'ESRCH') throw e }
  }
}), 40000)

test('calibration keeps consuming logs while setup runs', () => fixture(async f => {
  await f.write('rust/target/debug/layercove-rs', `#!/bin/bash
if [[ $LAYERCOVE_ROLE == migrate ]]; then
  exec "$REAL_BUN" --no-env-file -e 'new (require("bun:sqlite").Database)(process.env.DATA_DIR+"/layercove.db").run("CREATE TABLE printers(name,provider,nozzle_count,is_active,auto_archive,print_hours_offset,runtime_seconds,external_camera_enabled,camera_rotation,plate_detection_enabled,awaiting_plate_clear)")'
fi
echo 'address=127.0.0.1:12345 '
while [[ ! -f setup ]]; do sleep .01; done
dd if=/dev/zero bs=1048576 count=8 2>/dev/null && touch flushed
exec sleep 5`)
  await f.write('bun', '#!/bin/bash\nexit 0')
  await f.write('fake.mjs', `
    globalThis.fetch = async url => {
      if (String(url).endsWith('/profiles/bundled')) {
        return Response.json(Object.fromEntries(Object.entries({
          printer: 'Voron 2.4 250 0.4 nozzle', process: '0.20mm Standard @Voron', filament: 'Generic PLA @System'
        }).map(([kind, name]) => [kind, [{ name, content: {} }]])))
      }
      if (String(url).endsWith('/auth/setup')) {
        await Bun.write('setup', '')
        const deadline = Date.now() + 2000
        while (!await Bun.file('flushed').exists()) {
          if (Date.now() > deadline) throw Error('server blocked writing logs')
          await Bun.sleep(10)
        }
      }
      return Response.json({})
    }
  `)
  const child = Bun.spawn([process.execPath, '--no-env-file', '--preload', './fake.mjs', 'scripts/test-calibration.mjs'],
    { cwd: f.root, env: f.env, stderr: 'inherit' })
  assert.equal(await child.exited, 0)
}))
