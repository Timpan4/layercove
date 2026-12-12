import { writeFileSync } from 'node:fs'
import { crc32, deflateSync } from 'node:zlib'

const background = [13, 36, 48, 255]
const mark = [148, 227, 188, 255]
const outline = [
  [48, 16], [28, 16], [25, 16.3], [22, 17.5], [19.5, 19.5], [17.5, 22],
  [15.5, 26], [14, 32], [15.5, 38], [17.5, 42], [19.5, 44.5], [22, 46.5],
  [25, 47.7], [28, 48], [48, 48],
]
const shelves = [[[18, 24], [42, 24]], [[14, 32], [47, 32]], [[18, 40], [42, 40]]]
const clamp = value => Math.max(0, Math.min(1, value))

function render(size, inset) {
  const scale = size * inset / 64
  const offset = (size - 64 * scale) / 2
  const segments = [outline, ...shelves].flatMap(points => {
    const scaled = points.map(([x, y]) => [offset + x * scale, offset + y * scale])
    return scaled.slice(1).map(([x, y], i) => {
      const [sx, sy] = scaled[i]
      const dx = x - sx
      const dy = y - sy
      return { sx, sy, dx, dy, lengthSquared: dx * dx + dy * dy }
    })
  })

  function coverage(x, y) {
    let nearest = Infinity
    for (const { sx, sy, dx, dy, lengthSquared } of segments) {
      const t = clamp(((x - sx) * dx + (y - sy) * dy) / lengthSquared)
      const distanceSquared = (x - (sx + t * dx)) ** 2 + (y - (sy + t * dy)) ** 2
      nearest = Math.min(nearest, distanceSquared)
    }
    return clamp(3 * scale + 0.5 - Math.sqrt(nearest))
  }

  // Four samples per pixel. Clamped bytes use ties-to-even rounding.
  const rows = new Uint8ClampedArray(size * (1 + size * 4))
  let index = 0
  for (let y = 0; y < size; y++) {
    rows[index++] = 0 // Scanline filter: none
    for (let x = 0; x < size; x++) {
      const amount = (coverage(x + 0.25, y + 0.25) + coverage(x + 0.75, y + 0.25)
        + coverage(x + 0.25, y + 0.75) + coverage(x + 0.75, y + 0.75)) / 4
      for (let channel = 0; channel < 4; channel++) {
        rows[index++] = background[channel] * (1 - amount) + mark[channel] * amount
      }
    }
  }
  return Buffer.from(rows.buffer)
}

function chunk(name, data) {
  const buffer = Buffer.alloc(12 + data.length)
  buffer.writeUInt32BE(data.length)
  buffer.write(name, 4)
  data.copy(buffer, 8)
  buffer.writeUInt32BE(crc32(buffer.subarray(4, -4)), 8 + data.length)
  return buffer
}

function png(size, inset) {
  const header = Buffer.alloc(13)
  header.writeUInt32BE(size)
  header.writeUInt32BE(size, 4)
  header[8] = 8
  header[9] = 6 // RGBA
  return Buffer.concat([
    Buffer.from('89504e470d0a1a0a', 'hex'),
    chunk('IHDR', header),
    chunk('IDAT', deflateSync(render(size, inset), { level: 9 })),
    chunk('IEND', Buffer.alloc(0)),
  ])
}

export function generateIcons() {
  return {
    'favicon-16x16.png': png(16, 1),
    'favicon-32x32.png': png(32, 1),
    'favicon.png': png(64, 1),
    'apple-touch-icon.png': png(180, 0.82),
    'layercove-icon-192.png': png(192, 0.82),
    'layercove-icon-512.png': png(512, 0.82),
    'layercove-icon-maskable-192.png': png(192, 0.70),
    'layercove-icon-maskable-512.png': png(512, 0.70),
  }
}

if (import.meta.main) {
  for (const [name, data] of Object.entries(generateIcons())) {
    writeFileSync(new URL('../public/img/' + name, import.meta.url), data)
  }
}
