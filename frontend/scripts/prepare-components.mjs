// Run only in a disposable checkout. A separate JS module beside each original
// keeps relative imports intact and avoids a minified, bundled view of the app.
import { readFile, writeFile } from 'node:fs/promises'
import { compile } from 'svelte/compiler'

let count = 0
for await (const filename of new Bun.Glob('src/**/*.svelte').scan({ onlyFiles: true })) {
  const component = await readFile(filename, 'utf8')
  const { js } = compile(component, { filename, generate: 'client', css: 'external' })
  await writeFile(filename + '.js', js.code + '\n', { flag: 'wx' })
  count++
}

if (!count) throw new Error('No Svelte components were found in src/')
console.log('Prepared ' + count + ' Svelte components')
