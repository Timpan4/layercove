import assert from 'node:assert/strict'
import { readFileSync, readdirSync, statSync } from 'node:fs'
import { test } from 'node:test'
import { inflateSync } from 'node:zlib'
import { JSDOM } from 'jsdom'
import { generateIcons } from './generate-brand-assets.mjs'

const frontend = new URL('../', import.meta.url)
const built = new URL('../static/', frontend)
const assets = new URL('public/', frontend)
const svgs = ['mark', 'wordmark'].flatMap(type =>
  ['', '-light', '-dark'].map(theme => `img/layercove-${type}${theme}.svg`))
const pngs = {
  'favicon-16x16.png': 16, 'favicon-32x32.png': 32, 'favicon.png': 64, 'apple-touch-icon.png': 180,
  'layercove-icon-192.png': 192, 'layercove-icon-512.png': 512,
  'layercove-icon-maskable-192.png': 192, 'layercove-icon-maskable-512.png': 512,
}
const read = (root, path) => readFileSync(new URL(path, root))
const source = path => read(assets, path)

function dimensions(data) {
  assert.equal(data.toString('hex', 0, 16), '89504e470d0a1a0a0000000d49484452')
  return [data.readUInt32BE(16), data.readUInt32BE(20)]
}

// The generator writes 8-bit RGBA with no interlace or scanline filtering.
// Compare the uncompressed rows so different zlib builds give identical results.
function rows(data, size) {
  assert.deepEqual(dimensions(data), [size, size])
  assert.deepEqual([...data.subarray(24, 29)], [8, 6, 0, 0, 0])
  const chunks = []
  for (let offset = 8; offset < data.length;) {
    const length = data.readUInt32BE(offset)
    if (data.toString('ascii', offset + 4, offset + 8) === 'IDAT') {
      chunks.push(data.subarray(offset + 8, offset + 8 + length))
    }
    offset += length + 12
  }
  const stride = 1 + 4 * size
  const pixels = inflateSync(Buffer.concat(chunks), { maxOutputLength: stride * size })
  assert.equal(pixels.length, stride * size)
  for (let row = 0; row < size; row++) assert.equal(pixels[row * stride], 0)
  return pixels
}

test('marks and wordmarks are self-contained monochrome SVGs with accessible names', () => {
  for (const path of svgs) {
    const text = source(path).toString()
    const { document } = new JSDOM(text, { contentType: 'image/svg+xml' }).window
    const svg = document.documentElement
    assert.equal(svg.namespaceURI, 'http://www.w3.org/2000/svg', path)
    assert.equal(svg.getAttribute('role'), 'img', path)
    for (const tag of ['title', 'desc']) assert.ok(svg.querySelector(tag)?.textContent.trim(), path)
    assert.ok(svg.querySelector('path[d]'), path)
    assert.equal(svg.querySelector('text, image'), null, path)
    assert.doesNotMatch(text, /font-|@import/, path)
    assert.match(text, /currentColor/, path)
    if (path.endsWith('-light.svg')) assert.equal(svg.getAttribute('color'), '#f8fafc', path)
    if (path.endsWith('-dark.svg')) assert.equal(svg.getAttribute('color'), '#0d2430', path)
  }
})

test('generator reproduces every checked-in icon pixel at the expected size', () => {
  const icons = generateIcons()
  assert.deepEqual(Object.keys(icons).sort(), Object.keys(pngs).sort())
  for (const [name, size] of Object.entries(pngs)) {
    assert.ok(rows(icons[name], size).equals(rows(source('img/' + name), size)), name)
  }
})

test('manifest icons, shortcuts and screenshots resolve to PNGs of the declared size', () => {
  const manifest = JSON.parse(source('manifest.json'))
  const files = [...manifest.icons, ...manifest.screenshots, ...manifest.shortcuts.flatMap(s => s.icons)]
  const maskable = new Set()
  for (const asset of files) {
    assert.equal(asset.type, 'image/png', asset.src)
    assert.equal(dimensions(source(asset.src.slice(1))).join('x'), asset.sizes, asset.src)
    if (asset.purpose === 'maskable') maskable.add(asset.src)
  }
  assert.deepEqual(maskable, new Set(['/img/layercove-icon-maskable-192.png', '/img/layercove-icon-maskable-512.png']))
})

test('maskable marks have a 10% safe margin on every edge', () => {
  for (const size of [192, 512]) {
    const pixels = rows(source(`img/layercove-icon-maskable-${size}.png`), size)
    const margin = size * 0.1
    let hasMark = false
    for (let y = 0; y < size; y++) {
      for (let x = 0; x < size; x++) {
        if (pixels.readUInt32BE(y * (1 + size * 4) + 1 + x * 4) === 0x0d2430ff) continue
        hasMark = true
        assert.ok(x >= margin && x < size - margin && y >= margin && y < size - margin, `${size}px at ${x},${y}`)
      }
    }
    assert.ok(hasMark)
  }
})

test('production build copies public assets and serves the app from root-relative URLs on deep links', () => {
  for (const path of ['manifest.json', 'sw.js', 'sw-register.js', ...svgs, ...Object.keys(pngs).map(name => 'img/' + name)]) {
    assert.ok(source(path).equals(read(built, path)), path)
  }
  const original = new JSDOM(read(frontend, 'index.html')).window.document
  const page = new JSDOM(read(built, 'index.html'), { url: 'https://example.test/camera/7' }).window.document
  assert.ok(page.querySelector('#root'))
  assert.match(page.querySelector('script[type=module]').getAttribute('src'), /^\/assets\/.+\.js$/)
  const references = doc => [...doc.querySelectorAll('[src],[href]')].map(el => el.getAttribute('src') ?? el.getAttribute('href'))
  const output = references(page)
  for (const path of references(original)) {
    if (!path.startsWith('/src/')) assert.ok(output.includes(path), path)
  }
  for (const path of output) {
    assert.match(path, /^\/[^/]/)
    assert.ok(statSync(new URL(path.slice(1), built)).isFile(), path)
  }
})

test('the installed worker precaches all marks used by the production bundle', async () => {
  const files = readdirSync(new URL('assets/', built)).filter(name => name.endsWith('.js'))
  assert.ok(files.length > 0)
  const rendered = new Set()
  for (const file of files) {
    const code = read(built, 'assets/' + file).toString()
    assert.doesNotMatch(code, /bambuddy_logo/, file)
    for (const path of code.match(/\/img\/layercove-[\w-]+\.svg/g) ?? []) rendered.add(path)
  }
  for (const path of svgs.filter(path => /-(light|dark)\.svg/.test(path))) {
    assert.ok(rendered.has('/' + path), path)
  }

  const cached = new Set()
  let install
  globalThis.self = {
    addEventListener(type, handler) { if (type === 'install') install = handler },
    skipWaiting() {},
  }
  globalThis.caches = {
    async open() {
      return { async addAll(paths) {
        for (const path of paths) {
          assert.ok(statSync(new URL(path === '/' ? 'index.html' : path.slice(1), built)).isFile(), path)
          cached.add(path)
        }
      } }
    },
  }
  try {
    await import(new URL('sw.js', built))
    let installed
    install({ waitUntil(promise) { installed = promise } })
    await installed
    for (const path of rendered) assert.ok(cached.has(path), path)
  } finally {
    delete globalThis.self
    delete globalThis.caches
  }
})

test('the preview server serves the documentation entry at the same URLs as Rust', async () => {
  const { preview } = await import('vite')
  const server = await preview({ preview: { host: '127.0.0.1', port: 0, open: false } })
  try {
    const base = server.resolvedUrls.local[0]
    const viewer = await fetch(new URL('/gcode-viewer/%00', base))
    assert.equal(viewer.status, 200)
    assert.match(await viewer.text(), /prettygcode\.css/)
    for (const path of ['/docs', '/docs/?page=1']) {
      const response = await fetch(new URL(path, base))
      assert.equal(response.status, 200)
      const html = await response.text()
      assert.ok(html.includes('id="swagger-ui"'), path)
    }
  } finally {
    await server.close()
  }
})

test('dev proxy forwards only the local browser origin to the configured virtual host', async () => {
  const {createServer} = await import('vite')
  const { createServer: httpServer } = await import('node:http')
  const received = []
  const upstream = httpServer((req, res) => {
    received.push([req.headers.host, req.headers.origin])
    res.statusCode = req.headers.origin === 'http://' + req.headers.host ? 204 : 403
    res.end()
  })
  await new Promise(resolve => upstream.listen(0, '127.0.0.2', resolve))
  const remote = '127.0.0.2:' + upstream.address().port
  const previous = process.env.BACKEND_URL
  let dev
  try {
    process.env.BACKEND_URL = 'http://' + remote
    dev = await createServer({ server: { host: '127.0.0.1', port: 0, open: false, hmr: false },
      optimizeDeps: { noDiscovery: true, include: [] } })
    await dev.listen()
    const base = new URL(dev.resolvedUrls.local[0])
    const send = origin => fetch(new URL('/api/v1/auth/status',base),{method:'POST',headers:{origin}})
    assert.equal((await send(base.origin)).status,204)
    assert.deepEqual(received,[[remote, 'http://' + remote]])
    assert.equal((await send('https://unrelated.invalid')).status,403)
    assert.equal(received.length,1)
  } finally {
    if (previous === undefined) delete process.env.BACKEND_URL
    else process.env.BACKEND_URL = previous
    await dev?.close()
    upstream.closeAllConnections()
    await new Promise(resolve => upstream.close(resolve))
  }
})
