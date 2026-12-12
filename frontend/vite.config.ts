import { defineConfig } from 'vite'
import { svelte } from '@sveltejs/vite-plugin-svelte'
import path from 'path'
import fs from 'fs'
import type { Connect } from 'vite'

// Backend target for dev server proxy. BACKEND_URL allows the frontend to
// run locally against a remote LayerCove instance; BACKEND_PORT preserves the
// existing local-backend workflow.
const backendPort = process.env.BACKEND_PORT || '8000'
const backendUrl = process.env.BACKEND_URL || `http://localhost:${backendPort}`
// The local API compares the browser's Origin with the forwarded Host on
// writes. Preserve both, including the dev server's port. A remote virtual
// host still needs its own Host header for routing.
const remote = new URL(backendUrl)
const changeOrigin = !['localhost', '127.0.0.1', '[::1]'].includes(remote.hostname)

// Absolute path to the gcode_viewer directory at the repo root
const gcodeViewerDir = path.resolve(__dirname, '../gcode_viewer')

// MIME types for static files served from gcode_viewer/
const MIME: Record<string, string> = {
  '.html': 'text/html; charset=utf-8',
  '.js':   'application/javascript',
  '.css':  'text/css',
  '.obj':  'model/obj',
  '.mtl':  'model/mtl',
  '.png':  'image/png',
  '.jpg':  'image/jpeg',
  '.svg':  'image/svg+xml',
  '.json': 'application/json',
  '.woff': 'font/woff',
  '.woff2':'font/woff2',
}

/**
 * Map a request URL to a file inside `dir`. Returns null when the URL is not
 * under /gcode-viewer (segment boundary required) or when the resolved path
 * escapes `dir`.
 */
export function resolveGcodeViewerPath(url: string, dir: string): string | null {
  const pathname = url.split('?')[0]
  if (pathname !== '/gcode-viewer' && !pathname.startsWith('/gcode-viewer/')) return null
  let rel = pathname.slice('/gcode-viewer'.length)
  if (rel === '' || rel === '/') rel = '/index.html'
  try {
    rel = decodeURIComponent(rel)
  } catch {
    return null
  }
  const absPath = path.resolve(dir, '.' + rel)
  return absPath.startsWith(dir + path.sep) ? absPath : null
}

// The bare path belongs to the Svelte route. Its iframe loads the standalone
// viewer from /gcode-viewer/ so relative scripts resolve under that directory.
function serveGcodeViewer() {
  function configure(server: { middlewares: Connect.Server }) {
    server.middlewares.use((req, res, next) => {
      // Check the browser-facing authority before translating a same-origin
      // request for a remote virtual host. Never bless a foreign Origin.
      if (changeOrigin && req.headers.origin && /^\/api(?:\/|\?|$)/.test(req.url ?? '')) {
        const protocol = 'encrypted' in req.socket && req.socket.encrypted ? 'https' : 'http'
        if (req.headers.origin !== `${protocol}://${req.headers.host}`) {
          res.writeHead(403).end()
          return
        }
        req.headers.origin = remote.origin
      }
      if (req.url && /^\/docs\/?(?:\?|$)/.test(req.url)) {
        req.url = req.url.replace(/^\/docs\/?/, '/docs.html')
        return next()
      }
      if (!req.url?.startsWith('/gcode-viewer/')) return next()
      const absPath = resolveGcodeViewerPath(req.url, gcodeViewerDir)
      if (!absPath) return next()

      let file = path.join(gcodeViewerDir, 'index.html')
      try {
        if (!absPath.includes('\0') && fs.statSync(absPath, { throwIfNoEntry: false })?.isFile()) file = absPath
      } catch {
        // A malformed or unavailable viewer path falls back to the entry page.
      }
      if (!fs.existsSync(file)) return next()
      res.setHeader('Content-Type', MIME[path.extname(file).toLowerCase()] ?? 'application/octet-stream')
      fs.createReadStream(file).on('error', next).pipe(res)
    })
  }
  return {
    name: 'serve-standalone-pages',
    configureServer: configure,
    configurePreviewServer: configure,
  }
}

export default defineConfig({
  plugins: [
    svelte(),
    serveGcodeViewer(),
    {
      name: 'swagger-ui-notices',
      generateBundle() {
        const notices = ['NOTICE', 'LICENSE', 'swagger-ui-es-bundle.js.LICENSE.txt']
          .map(file => fs.readFileSync(path.resolve(__dirname, 'node_modules/swagger-ui-dist', file), 'utf8'))
        this.emitFile({
          type: 'asset',
          fileName: 'assets/swagger-ui-es-bundle.js.LICENSE.txt',
          source: notices.join('\n\n'),
        })
      },
    },
  ],
  build: {
    // Keep the interactive documentation and its dependencies out of the app.
    rolldownOptions: {
      input: {
        index: path.resolve(__dirname, 'index.html'),
        docs: path.resolve(__dirname, 'docs.html'),
      },
    },
    outDir: '../static',
    emptyOutDir: true,
    chunkSizeWarningLimit: 3000,
  },
  server: {
    host: '0.0.0.0',
    proxy: {
      '/openapi.json': {
        target: backendUrl,
        changeOrigin,
      },
      '/api/v1/ws': {
        target: backendUrl,
        ws: true,
        changeOrigin,
      },
      '/api': {
        target: backendUrl,
        changeOrigin,
      },
    },
  },
  resolve: {
    alias: {
      '@': path.resolve(__dirname, './src'),
    },
  },
})
