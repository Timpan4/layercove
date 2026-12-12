// Exercise the production image over HTTP, including assets the SPA fallback
// could otherwise mask by returning index.html with a successful status.
import assert from 'node:assert/strict'

const base = process.env.LAYERCOVE_URL || 'http://integration:8000'

async function get(path, type) {
  let response
  try {
    response = await fetch(new URL(path, base), {
      redirect: 'manual',
      signal: AbortSignal.timeout(10000),
    })
  } catch (cause) {
    throw new Error(`Request failed for ${path}`, { cause })
  }
  assert.equal(response.status, 200, path)
  assert.match(response.headers.get('content-type') || '', type, path)
  return response
}

async function json(path) {
  const response = await get(path, /application\/json/)
  try {
    return await response.json()
  } catch (cause) {
    throw new Error(`Invalid JSON from ${path}`, { cause })
  }
}

assert.equal((await json('/health')).status, 'healthy')
assert.equal((await json('/ready')).status, 'ready')
assert.ok((await json('/openapi.json')).openapi)
const settings = await json('/api/v1/settings')
assert.equal(settings.currency, 'USD')
const ffmpeg = await json('/api/v1/settings/check-ffmpeg')
assert.equal(ffmpeg.installed, true)

const index = await (await get('/', /text\/html/)).text()
const script = index.match(/<script[^>]+src="(\/assets\/[^"]+\.js)"/)
assert.ok(script, 'missing built application script')
await get(script[1], /javascript/)
const viewer = await (await get('/gcode-viewer/', /text\/html/)).text()
assert.match(viewer, /css\/prettygcode\.css/)
await get('/gcode-viewer/css/prettygcode.css', /text\/css/)
console.log('LayerCove HTTP, database, ffmpeg, Svelte and G-code viewer checks passed.')
