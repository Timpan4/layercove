import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { copyFileSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { test } from 'node:test';

test('an offline HMS update preserves per-model actions and never replaces the catalog with an empty response', () => {
  const root = mkdtempSync(join(tmpdir(), 'layercove-hms-'));
  try {
    const target = join(root, 'rust/layercove-rs/src/bambu/hms_actions.json');
    const script = join(root, 'scripts/update-hms-actions.mjs');
    mkdirSync(join(root, 'rust/layercove-rs/src/bambu'), { recursive: true });
    mkdirSync(join(root, 'scripts'));
    copyFileSync(new URL('./update-hms-actions.mjs', import.meta.url), script);
    const run = data => {
      writeFileSync(join(root, 'input.json'), JSON.stringify({ data }));
      execFileSync('bun', [script, 'input.json'], { cwd: root, stdio: 'pipe' });
    };
    run([
      { device: '31B', ecode: '07008028', actions: [9, 6, 99999] },
      { device: 'OTHER', ecode: '07008028', actions: [37] },
    ]);
    const saved = readFileSync(target, 'utf8');
    assert.deepEqual(JSON.parse(saved), {
      '31B': { '07008028': ['CONTINUE', 'CHECK_ASSISTANT'] },
      OTHER: { '07008028': ['CANCLE'] },
    });
    assert.throws(() => run([]), /Empty HMS action list/);
    assert.equal(readFileSync(target, 'utf8'), saved);
  } finally {
    rmSync(root, { force: true, recursive: true });
  }
});
