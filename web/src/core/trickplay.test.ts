import assert from 'node:assert/strict'
import { test } from 'node:test'
import { previewFrame, sheetUrls, type Trickplay } from './trickplay.ts'

const film: Trickplay = {
  interval_seconds: 10,
  width: 320,
  height: 180,
  columns: 10,
  rows: 10,
  frames: 721,
  url: '/api/files/7/trickplay/{n}.jpg?v=5',
}

const at = (seconds: number, t = film) => {
  const f = previewFrame(t, seconds)
  return f && { url: f.url, x: f.x, y: f.y }
}

test('finds the nearest frame on its sheet', () => {
  assert.deepEqual(at(0), { url: '/api/files/7/trickplay/0.jpg?v=5', x: 0, y: 0 })
  // 124 s is nearest frame 12: second row, third column; 126 s is frame 13.
  assert.deepEqual(at(124), { url: '/api/files/7/trickplay/0.jpg?v=5', x: 640, y: 180 })
  assert.deepEqual(at(126), { url: '/api/files/7/trickplay/0.jpg?v=5', x: 960, y: 180 })
  // Frame 100 starts the second sheet.
  assert.deepEqual(at(1000), { url: '/api/files/7/trickplay/1.jpg?v=5', x: 0, y: 0 })
})

test('stays within the frames there are', () => {
  // The last, frame 720: sheet 7, third row.
  assert.deepEqual(at(99999), { url: '/api/files/7/trickplay/7.jpg?v=5', x: 0, y: 360 })
  assert.deepEqual(at(-5), { url: '/api/files/7/trickplay/0.jpg?v=5', x: 0, y: 0 })
  assert.equal(previewFrame(film, Number.NaN), null)
  assert.equal(previewFrame({ ...film, frames: 0 }, 10), null)
})

test('gives the size of a frame and of the sheet', () => {
  const f = previewFrame(film, 0)
  assert.deepEqual(f && [f.width, f.height, f.sheetWidth, f.sheetHeight], [320, 180, 3200, 1800])
})

test('lists each sheet', () => {
  assert.equal(sheetUrls(film).length, 8)
  assert.deepEqual(sheetUrls({ ...film, frames: 100 }), ['/api/files/7/trickplay/0.jpg?v=5'])
})
