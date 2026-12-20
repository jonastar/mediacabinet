import assert from 'node:assert/strict'
import { test } from 'node:test'
import type { components } from '../api/schema.d.ts'
import { playbackGroups, turned, withSettings } from './settings.ts'

type ClientCaps = components['schemas']['ClientCaps']

const caps: ClientCaps = {
  containers: ['mp4', 'webm', 'mkv'],
  video_codecs: ['h264', 'hevc', 'av1'],
  audio_codecs: ['aac', 'ac3', 'eac3'],
  hdr: true,
  hdr_formats: [],
}

test('nothing turned off leaves the capabilities alone', () => {
  assert.deepEqual(withSettings(caps, { off: [], stereo: false }), caps)
})

test('turned-off codecs and containers are left out', () => {
  const result = withSettings(caps, {
    off: [
      { kind: 'video_codecs', value: 'hevc' },
      { kind: 'audio_codecs', value: 'eac3' },
      { kind: 'containers', value: 'mkv' },
    ],
    stereo: false,
  })
  assert.deepEqual(result.video_codecs, ['h264', 'av1'])
  assert.deepEqual(result.audio_codecs, ['aac', 'ac3'])
  assert.deepEqual(result.containers, ['mp4', 'webm'])
})

test('turning off one HDR format keeps the others', () => {
  const result = withSettings(caps, { off: [{ kind: 'hdr_formats', value: 'hlg' }], stereo: false })
  assert.deepEqual(result.hdr_formats, ['hdr10', 'dolby_vision'])
  assert.equal(result.hdr, true)
})

test('turning off every HDR format has the server convert it', () => {
  const off = ['hdr10', 'hlg', 'dolby_vision'].map((value) => ({
    kind: 'hdr_formats' as const,
    value,
  }))
  const result = withSettings(caps, { off, stereo: false })
  assert.deepEqual(result.hdr_formats, [])
  assert.equal(result.hdr, false)
})

test('stereo caps the audio at two channels', () => {
  assert.equal(withSettings(caps, { off: [], stereo: true }).max_audio_channels, 2)
})

test('the settings list everything, what plays first', () => {
  const groups = playbackGroups(
    caps,
    { off: [{ kind: 'video_codecs', value: 'av1' }], stereo: false },
    [{ kind: 'video_codecs', value: 'hevc' }],
  )
  const video = groups[0].options.map((o) => [o.name, o.state])
  assert.deepEqual(video, [
    ['H.264', 'always'],
    ['HEVC', 'failed'],
    ['AV1', 'off'],
    ['VP9', 'unsupported'],
  ])
  assert.deepEqual(
    groups[1].options.filter((o) => o.state === 'unsupported').map((o) => o.name),
    ['MP3', 'Opus', 'FLAC'],
  )
  assert.deepEqual(
    groups[3].options.map((o) => o.name),
    ['HDR10', 'HLG', 'Dolby Vision'],
  )
})

test('HDR the server converts is listed as unsupported', () => {
  const sdr = { ...caps, hdr: false, hdr_formats: [] }
  const hdr = playbackGroups(sdr, { off: [], stereo: false }, [])[3]
  assert.ok(hdr.options.every((o) => o.state === 'unsupported'))
})

test('turning something back on takes it off the list', () => {
  const item = { kind: 'containers' as const, value: 'mkv' }
  const off = turned({ off: [], stereo: false }, item, false)
  assert.deepEqual(off.off, [item])
  assert.deepEqual(turned(off, item, true).off, [])
})
