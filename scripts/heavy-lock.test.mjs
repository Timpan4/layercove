import assert from 'node:assert/strict'
import { spawn } from 'node:child_process'
import { mkdtemp, readFile, rm, writeFile } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { test } from 'node:test'

const helper = new URL('heavy-lock.sh', import.meta.url).pathname

test('heavy scripts take turns and keep their arguments and exit code', { skip: process.platform !== 'linux' }, async () => {
  const dir = await mkdtemp(join(tmpdir(), 'heavy-lock-'))
  try {
    const log = join(dir, 'log')
    const script = join(dir, 'job.sh')
    await writeFile(script, `set -euo pipefail\nsource "${helper}"\necho "start $*" >> "${log}"\nsleep 0.3\necho "end $*" >> "${log}"\nexit 7\n`)
    const env = { ...process.env, XDG_RUNTIME_DIR: dir }
    delete env.CI
    delete env.LAYERCOVE_NO_QUEUE
    const run = (...args) => new Promise(done => spawn('bash', [script, ...args], { env, stdio: 'ignore' }).on('close', done))
    assert.deepEqual(await Promise.all([run('--test', 'a b'), run('--test', 'a b')]), [7, 7])
    const turn = ['start --test a b', 'end --test a b']
    assert.deepEqual((await readFile(log, 'utf8')).trim().split('\n'), [...turn, ...turn])
  } finally {
    await rm(dir, { recursive: true, force: true })
  }
})
