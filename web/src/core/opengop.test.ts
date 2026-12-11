import assert from 'node:assert/strict'
import { test } from 'node:test'
import { openGopCodecs } from './opengop.ts'

const ALL = ['h264', 'hevc', 'av1']

test('open-GOP copies go to the browsers that start on them', () => {
  const firefox = (v: number) => `Mozilla/5.0 (X11; Linux x86_64; rv:${v}.0) Firefox/${v}.0`
  assert.deepEqual(openGopCodecs(ALL, firefox(163)), [])
  assert.deepEqual(openGopCodecs(ALL, firefox(164)), ALL)
  const chrome = (v: number) =>
    `Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/${v}.0.0.0 Safari/537.36`
  assert.deepEqual(openGopCodecs(ALL, chrome(148)), ['hevc', 'av1'])
  assert.deepEqual(openGopCodecs(ALL, chrome(149)), ALL)
  const safari =
    'Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/19.1 Safari/605.1.15'
  assert.deepEqual(openGopCodecs(ALL, safari), ALL)
})
