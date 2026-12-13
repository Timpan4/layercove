import { test } from 'bun:test'
import assert from 'node:assert/strict'
import { spawnSync } from 'node:child_process'
import { mkdtempSync, writeFileSync, rmSync, mkdirSync, copyFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'

const root = join(import.meta.dir, '..')
const frontend = join(root, 'frontend')
const workflow = async name => Bun.YAML.parse(await Bun.file(join(root, '.github/workflows/' + name + '.yml')).text())

function fixture(t, parent = tmpdir()) {
  const dir = mkdtempSync(join(parent, 'lc-tools-'))
  t.push(() => rmSync(dir, { recursive: true, force: true }))
  return dir
}

function script(dir, name, source) {
  writeFileSync(join(dir, name), '#!/bin/bash\nset -eu\n' + source, { mode: 0o755 })
}

function launch(dir, args, extra = {}) {
  const result = spawnSync('bash', args, {
    cwd: dir,
    env: { PATH: dir + ':' + process.env.PATH, TMPDIR: dir, ...extra },
    encoding: 'utf8',
    timeout: 5000,
  })
  assert.ifError(result.error)
  return result
}

function isolated(name, check) {
  test(name, async () => {
    const cleanup = []
    try { await check(cleanup) } finally { cleanup.reverse().forEach(fn => fn()) }
  })
}

function launcher(t) {
  const dir = fixture(t)
  copyFileSync(join(root, 'test_security.sh'), join(dir, 'test_security.sh'))
  mkdirSync(join(dir, 'rust'))
  mkdirSync(join(dir, 'frontend'))
  script(dir, 'codeql', `
    for arg in "$@"; do
      case "$arg" in
        --output=*) echo '{"runs":[]}' > "\${arg#--output=}" ;;
        --language=*) echo "\${arg#--language=}" ;;
      esac
    done`)
  script(dir, 'trivy', 'echo "image=${!#}"')
  script(dir, 'docker', `
    while [ "$#" -gt 0 ]; do
      if [ "$1" = --iidfile ]; then printf 'sha256:%064d' "$$" > "$2"; break; fi
      shift
    done`)
  script(dir, 'cargo', 'exit 0')
  script(dir, 'cargo-audit', 'exit 0')
  script(dir, 'bun', '[ "$1" = audit ] && exit 0; exec "$REAL_BUN" "$@"')
  return (...args) => launch(dir, ['test_security.sh', ...args], { REAL_BUN: process.execPath })
}

for (const selection of ['codeql-python', 'codeql', '--full']) {
  isolated('Python companion is included in ' + selection, t => {
    const result = launcher(t)(selection)
    assert.equal(result.status, 0, result.stderr)
    assert.match(result.stdout, /\[codeql-python\] python/)
  })
}

isolated('two concurrent image checks each use their own immutable output', t => {
  const result = launcher(t)('trivy-image', 'trivy-image')
  assert.equal(result.status, 0, result.stderr)
  const ids = result.stdout.match(/image=sha256:[0-9a-f]{64}/g) ?? []
  assert.equal(new Set(ids).size, 2, result.stdout)
})

isolated('Cargo reports surface findings and fail on incomplete results', async t => {
  const dir = fixture(t)
  const steps = (await workflow('security')).jobs['backend-audit'].steps
  const report = steps.find(s => s.name === 'Check the Cargo lockfile').run
  script(dir, 'cargo', 'printf "%s" "$REPORT"; exit "$STATUS"')
  for (const event of ['push', 'pull_request']) {
    const result = launch(dir, ['-ec', report], { GITHUB_EVENT_NAME: event, REPORT: '{"vulnerabilities":{"list":[{}]}}', STATUS: '1' })
    assert.equal(result.status, 0, result.stderr)
    assert.match(result.stdout, /::warning.*1 Cargo/)
  }
  for (const input of ['{}', 'broken', '{"vulnerabilities":{"list":[]}}']) {
    const result = launch(dir, ['-ec', report], { REPORT: input, STATUS: '2' })
    assert.notEqual(result.status, 0)
  }
})

isolated('the JS workflow receives executable Svelte component scripts and templates', async t => {
  const dir = fixture(t, frontend)
  mkdirSync(join(dir, 'src'))
  writeFileSync(join(dir, 'src/Counter.svelte'), `<script lang="ts">let count: number = $state(7);</script>
    <button onclick={() => count++}>{count}</button>`)
  const steps = (await workflow('codeql')).jobs.analyze.steps
  const prepare = steps.find(s => s.name === 'Prepare Svelte components')
  if (prepare) {
    mkdirSync(join(dir, 'scripts'))
    copyFileSync(join(frontend, 'scripts/prepare-components.mjs'), join(dir, 'scripts/prepare-components.mjs'))
    const build = launch(dir, ['-ec', prepare.run], { GITHUB_WORKSPACE: dir, PATH: process.env.PATH })
    assert.equal(build.status, 0, build.stderr)
  }
  writeFileSync(join(dir, 'exercise.mjs'), `
    import { JSDOM } from 'jsdom'
    import assert from 'node:assert/strict'
    const { window } = new JSDOM('<body></body>')
    for (const key of ['window','document','navigator','Element','Text','Node','HTMLElement','Event']) {
      Object.defineProperty(globalThis, key, { value: window[key], configurable: true })
    }
    const { mount, flushSync } = await import('svelte')
    const { default: Counter } = await import('./src/Counter.svelte.js')
    mount(Counter, { target: document.body })
    const button = document.querySelector('button')
    assert.equal(button.textContent,'7')
    button.click()
    flushSync()
    assert.equal(button.textContent,'8')
  `)
  const result = spawnSync('node', ['--conditions=browser', 'exercise.mjs'], { cwd: dir, encoding: 'utf8', timeout: 8000 })
  assert.equal(result.status, 0, result.stderr)
})
