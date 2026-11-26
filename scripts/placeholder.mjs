// Draws labelled placeholder images, so tests need no one's artwork.

import { createHash } from 'node:crypto'
import { crc32, deflateSync } from 'node:zlib'

/** The sizes the server asks TMDB for. */
const SIZES = {
  poster: [500, 750],
  backdrop: [1280, 720],
  still: [780, 439],
  profile: [342, 513],
  logo: [500, 200],
}

// 5x7 letters: seven rows of five bits each, as two-digit hex.
const FONT = {
  A: '0e11111f111111', B: '1e11111e11111e', C: '0e11101010110e', D: '1e11111111111e',
  E: '1f10101e10101f', F: '1f10101e101010', G: '0e11101711110f', H: '1111111f111111',
  I: '0e04040404040e', J: '0702020202120c', K: '11121418141211', L: '1010101010101f',
  M: '111b1515111111', N: '11191513111111', O: '0e11111111110e', P: '1e11111e101010',
  Q: '0e11111115120d', R: '1e11111e141211', S: '0f10100e01011e', T: '1f040404040404',
  U: '1111111111110e', V: '11111111110a04', W: '1111111515150a', X: '11110a040a1111',
  Y: '1111110a040404', Z: '1f01020408101f', 0: '0e11131519110e', 1: '040c040404040e',
  2: '0e11010204081f', 3: '1f02040201110e', 4: '02060a121f0202', 5: '1f101e0101110e',
  6: '0608101e11110e', 7: '1f010204080808', 8: '0e11110e11110e', 9: '0e11110f01020c',
}

/** Upper case letters, digits and single spaces: all the font has. */
function plain(text) {
  const words = text.normalize('NFKD').replace(/\p{M}/gu, '').toUpperCase()
  return words.replace(/[^A-Z0-9]+/g, ' ').trim()
}

/**
 * An image path that says what to draw. TMDB's own (`original`) keeps two images
 * with the same label apart.
 */
export function placeholderPath(kind, label, original) {
  const name = plain(label).slice(0, 40).trim().replaceAll(' ', '_') || 'UNTITLED'
  const hash = createHash('sha256').update(original).digest('hex').slice(0, 8)
  return `/${kind}.${name}.${hash}.png`
}

function wrap(text, width) {
  const lines = ['']
  for (const word of text.split(' ')) {
    const line = lines.at(-1)
    if (line && line.length + 1 + word.length > width) {
      lines.push(word)
    } else {
      lines[lines.length - 1] = line ? `${line} ${word}` : word
    }
  }
  return lines
}

/** The PNG for a path from `placeholderPath`, or undefined for any other. */
export function placeholder(path) {
  const [, kind, label] = /^\/?([a-z]+)\.([A-Z0-9_]+)\.[0-9a-f]{8}\.png$/.exec(path) ?? []
  if (!SIZES[kind]) {
    return undefined
  }
  const [width, height] = SIZES[kind]
  const hash = createHash('sha256').update(path).digest()
  const colours = [0, 3].map((i) => [0, 1, 2].map((c) => 30 + (hash[i + c] >> 1)))
  const stride = width * 3 + 1
  const pixels = Buffer.alloc(stride * height)
  const set = (x, y, colour) => {
    if (x >= 0 && x < width && y >= 0 && y < height) {
      pixels.set(colour, y * stride + 1 + x * 3)
    }
  }
  for (let y = 0; y < height; y++) {
    for (let x = 0; x < width; x++) {
      set(x, y, colours[x / width + y / height > 1 ? 1 : 0])
    }
  }
  const lines = [...wrap(label.replaceAll('_', ' '), 14), '', kind.toUpperCase()]
  const longest = Math.max(...lines.map((l) => l.length))
  // Letters are 6 dots apart, lines 9.
  const dot = Math.max(
    1,
    Math.floor(Math.min((width * 0.85) / (longest * 6), (height * 0.8) / (lines.length * 9))),
  )
  const top = Math.floor((height - lines.length * 9 * dot) / 2)
  lines.forEach((line, row) => {
    const left = Math.floor((width - line.length * 6 * dot) / 2)
    for (const [column, letter] of [...line].entries()) {
      for (let at = 0; at < 35; at++) {
        const bits = parseInt(FONT[letter]?.slice(Math.floor(at / 5) * 2).slice(0, 2) ?? '0', 16)
        if (bits & (16 >> (at % 5))) {
          const x0 = left + (column * 6 + (at % 5)) * dot
          const y0 = top + (row * 9 + Math.floor(at / 5)) * dot
          for (let i = 0; i < dot * dot; i++) {
            set(x0 + (i % dot), y0 + Math.floor(i / dot), [255, 255, 255])
          }
        }
      }
    }
  })
  const chunk = (type, data) => {
    const body = Buffer.concat([Buffer.from(type), data])
    const out = Buffer.alloc(body.length + 8)
    out.writeUInt32BE(data.length, 0)
    body.copy(out, 4)
    out.writeUInt32BE(crc32(body), body.length + 4)
    return out
  }
  const header = Buffer.alloc(13)
  header.writeUInt32BE(width, 0)
  header.writeUInt32BE(height, 4)
  header.set([8, 2, 0, 0, 0], 8)
  return Buffer.concat([
    Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]),
    chunk('IHDR', header),
    chunk('IDAT', deflateSync(pixels)),
    chunk('IEND', Buffer.alloc(0)),
  ])
}
