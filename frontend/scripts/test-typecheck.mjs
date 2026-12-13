import assert from 'node:assert/strict'
import { spawnSync } from 'node:child_process'
import { copyFileSync, mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { test } from 'node:test'
import { fileURLToPath } from 'node:url'

const frontend = fileURLToPath(new URL('../', import.meta.url))

test('typecheck checks both referenced projects and Svelte templates', (t) => {
  // The fixture resolves installed types from the parent without sharing build state.
  // Svelte Check skips Svelte files under node_modules.
  const fixture = mkdtempSync(join(frontend, '.typecheck-'))
  t.after(() => rmSync(fixture, { recursive: true, force: true }))
  for (const file of ['package.json', 'tsconfig.json', 'tsconfig.app.json', 'tsconfig.node.json']) {
    copyFileSync(join(frontend, file), join(fixture, file))
  }

  mkdirSync(join(fixture, 'src'))
  const sources = ['src/app.ts', 'vite.config.ts', 'vitest.config.ts']
  const component = join(fixture, 'src', 'App.svelte')
  const typecheck = () => {
    const result = spawnSync('bun', ['run', 'typecheck'], { cwd: fixture, encoding: 'utf8' })
    assert.ifError(result.error)
    return { status: result.status, output: result.stdout + result.stderr }
  }

  for (const file of sources) {
    writeFileSync(join(fixture, file), 'export const value: number = 42\nexport default {}\n')
  }
  writeFileSync(component, '<script lang="ts">let value = $state(42)</script>{value.toFixed()}')
  const valid = typecheck()
  assert.equal(valid.status, 0, valid.output)

  writeFileSync(component, '<script lang="ts">let value = $state(42)</script>{value.toUpperCase()}')
  const invalidTemplate = typecheck()
  assert.ok(invalidTemplate.status > 0, invalidTemplate.output)
  assert.match(invalidTemplate.output, /App\.svelte[\s\S]*toUpperCase/)

  for (const file of sources) {
    writeFileSync(join(fixture, file), 'export const value: string = 42\n')
  }
  const invalid = typecheck()
  assert.ok(invalid.status > 0, invalid.output)
  assert.match(invalid.output, /src\/app\.ts.*TS2322/)
  assert.match(invalid.output, /vite\.config\.ts.*TS2322/)
  assert.match(invalid.output, /vitest\.config\.ts.*TS2322/)
})
