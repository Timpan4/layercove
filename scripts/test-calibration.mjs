// A disconnected, disposable catalog for the existing calibration browser flow.
// Run after cargo build and bun run build. A local pinned Orca API is required.
import assert from 'node:assert/strict'
import { mkdtemp, rm } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join, resolve } from 'node:path'
import { Database } from 'bun:sqlite'

const root = resolve(import.meta.dir, '..')
const executable = join(root, 'rust/target/debug/layercove-rs')
const sidecar = new URL(process.env.SLICER_API_URL || 'http://127.0.0.1:3003')
assert(['127.0.0.1', 'localhost', '[::1]'].includes(sidecar.hostname), 'Use a local Orca API')
const bundle = await fetch(new URL('/profiles/bundled', sidecar), {signal: AbortSignal.timeout(20000)})
assert.equal(bundle.status, 200, 'Could not load the bundled profiles')
const profiles = await bundle.json()
const directory = await mkdtemp(join(tmpdir(), 'layercove-calibration-preview-'))
const env = { ...process.env, HOST: '127.0.0.1', PORT: '0', DATA_DIR: directory,
  SLICER_API_URL: sidecar.origin, STATIC_DIR: join(root, 'static'), NO_COLOR: '1', RUST_LOG: 'info' }
for (const name of ['DATABASE_URL','MFA_ENCRYPTION_KEY','JWT_SECRET_KEY','LAYERCOVE_SECRET_ENCRYPTION_KEY']) delete env[name]
let server
let logs
try {
  const migrate = Bun.spawn([executable], { cwd: root, env: {...env, LAYERCOVE_ROLE:'migrate'}, stderr:'inherit' })
  assert.equal(await migrate.exited, 0, 'Migration failed')
  // Seed the only printer without any device address, connection attempt or network worker.
  const db = new Database(join(directory, 'layercove.db'), { readwrite: true })
  try {
    db.run(`INSERT INTO printers (name,provider,nozzle_count,is_active,auto_archive,
      print_hours_offset,runtime_seconds,external_camera_enabled,camera_rotation,
      plate_detection_enabled,awaiting_plate_clear)
      VALUES ('Preview printer','moonraker',1,0,0,0,0,0,0,0,0)`)
  } finally { db.close() }

  server = Bun.spawn([executable], { cwd:root,env:{...env, LAYERCOVE_ROLE:'web'}, stdout:'pipe', stderr:'inherit' })
  let address
  const startup = setTimeout(() => server.kill(), 20000)
  try {
    const reader=server.stdout.getReader()
    let text=''
    while (!address) {
      const { value, done } = await reader.read()
      assert(!done, 'Preview exited before binding a port')
      text += new TextDecoder().decode(value)
      address = text.match(/address=(127\.0\.0\.1:\d+)\s/)?.[1]
    }
    reader.releaseLock()
    // Keep the pipe flowing during setup and Playwright without retaining logs.
    logs = server.stdout.pipeTo(new WritableStream()).catch(error => {
      console.error('Could not drain calibration logs', error)
      server.kill()
      process.exitCode = 1
    })
  } finally { clearTimeout(startup) }
  const base = 'http://' + address
  async function post(path, payload) {
    const result = await fetch(base + '/api/v1/' + path,{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify(payload)})
    assert(result.ok, path+' failed with HTTP '+result.status)
    return result.json()
  }
  await post('auth/setup', {auth_enabled:false})
  const names = { printer:'Voron 2.4 250 0.4 nozzle', process:'0.20mm Standard @Voron', filament:'Generic PLA @System' }
  for(const [kind,name] of Object.entries(names)) {
    const preset=profiles[kind].find(entry=>entry.name===name)
    assert(preset?.content, 'Missing bundled '+name)
    const setting={...preset.content}
    // Bundled profiles are already fully resolved by the sidecar.
    delete setting.inherits
    if (kind !== 'printer') setting.compatible_printers = [names.printer]
    if(kind==='filament') {
      setting.nozzle_temperature=['210']
      setting.nozzle_temperature_initial_layer=['210']
    }
    await post('local-presets', {name:'Preview '+(kind==='filament'?'PLA':kind),preset_type:kind,setting})
  }
  const contract=await fetch(base+'/api/v1/slicer/schema/filament')
  assert.equal(contract.status,200,'Invalid sidecar schema')
  const browser = Bun.spawn(['bun','run','test:e2e','calibration.spec.ts', '--output=test-results/calibration'],{cwd:join(root,'frontend'),env:{...env, LAYERCOVE_URL:base, CALIBRATION_E2E:'1'},stdout:'inherit',stderr:'inherit'})
  assert.equal(await browser.exited,0,'Calibration preview failed')
} finally {
  if (server) {server.kill('SIGTERM');await server.exited}
  await logs
  await rm(directory,{recursive:true,force:true})
}
