import assert from 'node:assert/strict'
import { afterEach, beforeEach, mock, test } from 'node:test'
import { PlaybackSession, type SessionApi, type SessionOptions } from './session.ts'

type Plan = NonNullable<PlaybackSession['plan']>

const calls: { name: string; at?: number; args: unknown[] }[] = []
let failing = false
/** The sessions the server no longer has. */
let gone: string[] = []
/** Answers to saved delays wait for this. */
let holding: Promise<void> | null = null
let nextPlan: (at: number) => Plan

/** A direct-played file, so nothing but the video element is needed. */
function plan(start: number, session = 's1'): Plan {
  return {
    session_id: session,
    mode: 'direct',
    url: `/api/sessions/${session}/1/stream`,
    offset_seconds: 0,
    start_seconds: start,
    full_length: false,
    version: { file_id: 7, duration_seconds: 1200, subtitles: [] },
    tracks_for_title: false,
    subtitles: [],
    context: { item_id: 5 },
  } as unknown as Plan
}

function answer(name: string, at: number | undefined, args: unknown[]) {
  calls.push({ name, at, args })
  // Without a start, the server continues where the viewer left off.
  return failing ? Promise.reject(new Error('offline')) : Promise.resolve(nextPlan(at ?? 300))
}

const notFound = () => Object.assign(new Error('not found'), { status: 404 })

const api: SessionApi = {
  play: (...args) => answer('play', args[3], args),
  replan: (...args) => {
    const answered = answer('replan', args[3], args)
    return gone.includes(args[0]) ? Promise.reject(notFound()) : answered
  },
  saveTracks: (...args) => {
    calls.push({ name: 'saveTracks', args })
    return failing ? Promise.reject(new Error('offline')) : Promise.resolve()
  },
  saveSubtitleDelay: (...args) => {
    calls.push({ name: 'saveSubtitleDelay', args })
    return holding ?? (failing ? Promise.reject(new Error('offline')) : Promise.resolve())
  },
  stop: (...args) => {
    calls.push({ name: 'stop', args })
    return Promise.resolve()
  },
  progress: (...args) => {
    calls.push({ name: 'progress', args })
    return gone.includes(args[0]) ? Promise.reject(notFound()) : Promise.resolve()
  },
}

class Video extends EventTarget {
  readyState = 0
  currentTime = 0
  paused = false
  seekable = { length: 0 }
  played = { length: 0 }
  buffered = { length: 0 }
  src = ''
  play() {
    return Promise.resolve()
  }
  pause() {}
  load() {}
  setAttribute() {}
  removeAttribute() {}
}

let video: Video
let session: PlaybackSession

const settled = () => new Promise((resolve) => setImmediate(resolve))
const last = (name: string) => calls.findLast((c) => c.name === name)

beforeEach(() => {
  mock.timers.enable({ apis: ['setTimeout', 'setInterval'] })
  Object.assign(globalThis, { window: globalThis, document: { hidden: false } })
  calls.length = 0
  failing = false
  gone = []
  holding = null
  nextPlan = (at) => plan(at)
  video = new Video()
  session = new PlaybackSession(options())
})

function options(): SessionOptions {
  return {
    video: video as unknown as HTMLVideoElement,
    itemId: 5,
    api,
    caps: {} as never,
    loadHls: () => Promise.reject(new Error('not used')),
    remember: () => undefined,
    onChange: () => undefined,
  }
}

afterEach(() => {
  session.destroy()
  mock.timers.reset()
})

test('trying again after a failed start still continues where the viewer left off', async () => {
  failing = true
  session.start()
  await settled()
  assert.equal(session.error, 'offline')
  failing = false
  session.retry({} as never)
  await settled()
  assert.equal(last('play')?.at, undefined)
  assert.equal(session.position(), 300)
})

test('the quality last picked is the limit, and only a new pick is remembered', async () => {
  const picked: string[] = []
  session = new PlaybackSession({
    ...options(),
    qualityLimit: '1080p',
    rememberQuality: (id) => picked.push(id),
  })
  session.start()
  await settled()
  const asked = () => calls.findLast((c) => c.name === 'play' || c.name === 'replan')?.args[1]
  assert.deepEqual(asked(), { quality_limit: '1080p' })
  session.choose({ ...session.choice, quality: '720p' })
  session.choose({ file_id: 8, quality: '720p' })
  session.choose({ ...session.choice, subtitle: 'stream:3' })
  assert.deepEqual(picked, ['720p'])
  assert.deepEqual(asked(), { file_id: 8, quality: '720p', quality_limit: '1080p' })
})

test('audio and subtitles are remembered when picked, for the library or the title', async () => {
  nextPlan = (at) => ({ ...plan(at), audio_stream: 1, subtitle: 'stream:3' })
  const saved = () => calls.filter((c) => c.name === 'saveTracks').map((c) => c.args[1])
  session.start()
  await settled()
  assert.equal(session.choice.subtitle, 'stream:3')
  session.choose({ ...session.choice, subtitle: 'off' })
  session.choose({ ...session.choice, quality: '720p' })
  // Another version starts from what's remembered, so nothing was picked.
  session.choose({ file_id: 8 })
  await settled()
  assert.deepEqual(saved(), [{ for_title: false, subtitle: 'off' }])
  session.rememberForTitle(true)
  session.choose({ ...session.choice, audio_stream: 2 })
  session.rememberForTitle(false)
  assert.deepEqual(saved().slice(1), [
    { for_title: true, audio_stream: 1, subtitle: 'stream:3' },
    { for_title: true, audio_stream: 2 },
    { for_title: false },
  ])
  failing = true
  session.rememberForTitle(true)
  await settled()
  assert.equal(session.forTitle, false)
})

test('trying again keeps the start that was asked for', async () => {
  failing = true
  session.start(0)
  await settled()
  failing = false
  session.retry({} as never)
  await settled()
  assert.equal(last('play')?.at, 0)
  assert.equal(session.position(), 0)
})

test('trying again later continues where playback was, while the video has nothing', async () => {
  session.start()
  await settled()
  video.readyState = 4
  video.currentTime = 450
  assert.equal(session.position(), 450)
  video.readyState = 0
  video.currentTime = 0
  session.retry({} as never)
  await settled()
  assert.equal(last('replan')?.at, 450)
})

test('leaving saves the position, and leaves ending the session to that report', async () => {
  session.start()
  await settled()
  video.readyState = 4
  video.currentTime = 450
  session.destroy()
  assert.deepEqual(last('progress')?.args, ['s1', 450, 1200, 'stopped'])
  assert.equal(last('stop'), undefined)
})

test('pausing and playing are reported at once, and the rest every 30 seconds', async () => {
  const states = () => calls.filter((c) => c.name === 'progress').map((c) => c.args[3])
  session.start()
  await settled()
  // Not started: it may not be at its start position yet.
  video.dispatchEvent(new Event('play'))
  assert.deepEqual(states(), [])
  video.readyState = 4
  video.currentTime = 301
  video.played = { length: 1, start: () => 300, end: () => 301 } as never
  mock.timers.tick(1000)
  assert.deepEqual(states(), ['playing'])
  video.paused = true
  video.dispatchEvent(new Event('pause'))
  assert.deepEqual(last('progress')?.args, ['s1', 301, 1200, 'paused'])
  video.paused = false
  video.dispatchEvent(new Event('play'))
  assert.deepEqual(states(), ['playing', 'paused', 'playing'])
  mock.timers.tick(28000)
  assert.equal(states().length, 3)
  mock.timers.tick(1000)
  assert.equal(states().length, 4)
})

/** Plays a stream that grows, converted from 300 s on, 60 s so far. */
async function growing() {
  nextPlan = (at) => ({ ...plan(at), mode: 'transcode', offset_seconds: at }) as Plan
  session.start()
  await settled()
  video.readyState = 4
  video.seekable = { length: 1, end: () => 60 } as never
  video.currentTime = 20
  calls.length = 0
}

test('seeking within what is converted moves the video', async () => {
  await growing()
  session.seekTo(350)
  assert.equal(video.currentTime, 50)
  mock.timers.tick(1000)
  assert.equal(last('replan'), undefined)
})

test('seeks past what is converted add up, and ask once they stop', async () => {
  await growing()
  session.seekBy(100)
  mock.timers.tick(300)
  session.seekBy(100)
  assert.equal(session.position(), 520)
  mock.timers.tick(300)
  assert.equal(last('replan'), undefined)
  mock.timers.tick(300)
  await settled()
  assert.deepEqual(
    calls.filter((c) => c.name === 'replan').map((c) => c.at),
    [520],
  )
  assert.equal(session.loading, false)
})

test('seeking back before the new stream is asked for stays with this one', async () => {
  await growing()
  session.seekTo(900)
  assert.equal(session.loading, true)
  session.seekTo(310)
  assert.equal(session.loading, false)
  mock.timers.tick(1000)
  assert.equal(last('replan'), undefined)
  assert.equal(session.position(), 310)
})

test('seeking back while the new stream is on its way ends up there', async () => {
  await growing()
  session.seekTo(900)
  mock.timers.tick(600)
  // The server is already replacing the stream playing here.
  session.seekTo(310)
  await settled()
  mock.timers.tick(600)
  await settled()
  assert.equal(last('replan')?.at, 310)
  assert.equal(session.loading, false)
})

test('another quality goes where a seek was going', async () => {
  await growing()
  session.seekTo(900)
  session.choose({ ...session.choice, quality: '480p' })
  await settled()
  mock.timers.tick(1000)
  await settled()
  assert.deepEqual(
    calls.filter((c) => c.name === 'replan').map((c) => c.at),
    [900],
  )
})

test('a stream that keeps breaking is given up on, and can be tried again', async () => {
  session.start()
  await settled()
  video.readyState = 4
  video.currentTime = 450
  Object.assign(video, { error: { code: 2 } })
  for (let i = 0; i < 3; i++) {
    session.videoFailed()
    await settled()
    video.currentTime = 450
  }
  assert.deepEqual(
    calls.filter((c) => c.name === 'replan').map((c) => c.at),
    [450, 450],
  )
  assert.equal(session.broke, true)
  session.retry({} as never)
  assert.equal(session.error, null)
  await settled()
  assert.equal(last('replan')?.at, 450)
})

test('a plan that arrives after leaving is ended', async () => {
  session.start()
  session.destroy()
  await settled()
  assert.deepEqual(last('stop')?.args, ['s1'])
})

test('starts with the version asked for', async () => {
  const other = new PlaybackSession({ ...options(), choice: { file_id: 9 } })
  other.start()
  await settled()
  assert.deepEqual(last('play')?.args[1], { file_id: 9 })
  other.destroy()
})

/** A stream from 100 seconds in, with text subtitles moved before, and pictures if chosen. */
function withSubtitles(subtitle: string) {
  return (at: number) =>
    ({
      ...plan(at),
      offset_seconds: 100,
      subtitle,
      subtitles: [
        { id: 'stream:2', url: '/subs/2', delay_ms: 500 },
        { id: 'sidecar:2', url: '/subs/s2', delay_ms: 0 },
        // Listed only while it's drawn onto the video.
        ...(subtitle === 'stream:3' ? [{ id: 'stream:3', url: null, delay_ms: 0 }] : []),
      ],
    }) as unknown as Plan
}

const delays = () => calls.filter((c) => c.name === 'saveSubtitleDelay').map((c) => c.args[0])

test('text subtitles move at once, each track by its own delay, and it is saved once', async () => {
  nextPlan = withSubtitles('stream:2')
  session.start()
  await settled()
  assert.equal(session.subtitleDelay(), 500)
  assert.equal(session.subtitleShift(), -99.5)
  session.delaySubtitles(600)
  session.delaySubtitles(700)
  assert.equal(session.subtitleDelay(), 700)
  assert.deepEqual(delays(), [])
  mock.timers.tick(600)
  assert.deepEqual(delays(), [{ file_id: 7, subtitle: 'stream:2', delay_ms: 700 }])
  await settled()
  assert.equal(last('replan'), undefined)

  // Another track has its own, and a change not saved yet isn't lost.
  session.delaySubtitles(800)
  session.choose({ ...session.choice, subtitle: 'sidecar:2' })
  assert.deepEqual(delays().at(-1), { file_id: 7, subtitle: 'stream:2', delay_ms: 800 })
  assert.equal(session.subtitleDelay(), 0)
  session.choose({ ...session.choice, subtitle: 'stream:2' })
  assert.equal(session.subtitleDelay(), 800)
  session.choose({ ...session.choice, subtitle: 'off' })
  assert.equal(session.canDelaySubtitles(), false)
  session.delaySubtitles(900)
  mock.timers.tick(600)
  assert.equal(delays().length, 2)
})

test('moving picture subtitles starts a new stream, after the delay is saved', async () => {
  nextPlan = withSubtitles('stream:3')
  session.start()
  await settled()
  session.delaySubtitles(100)
  session.delaySubtitles(1100)
  mock.timers.tick(600)
  assert.equal(last('replan'), undefined)
  await settled()
  const names = calls.map((c) => c.name).filter((n) => n !== 'progress')
  assert.deepEqual(names, ['play', 'saveSubtitleDelay', 'replan'])
  assert.equal(session.subtitleDelay(), 1100)
})

test('a delay set right before leaving is saved, within the limit', async () => {
  nextPlan = withSubtitles('stream:2')
  session.start()
  await settled()
  session.delaySubtitles(99_999_999)
  session.destroy()
  assert.deepEqual(delays(), [{ file_id: 7, subtitle: 'stream:2', delay_ms: 600_000 }])
})

/** Plays from 300 seconds on, far enough to have started. */
async function playing() {
  session.start()
  await settled()
  video.readyState = 4
  video.currentTime = 450
  video.played = { length: 1, start: () => 300, end: () => 301 } as never
  mock.timers.tick(1000)
}

const plays = () => calls.filter((c) => c.name === 'play').map((c) => c.at)

test('a session the server has ended is replaced, where playback is', async () => {
  await playing()
  gone = ['s1']
  nextPlan = (at) => plan(at, 's2')
  mock.timers.tick(30000)
  await settled()
  assert.deepEqual(plays(), [undefined, 450])
  mock.timers.tick(30000)
  assert.equal(last('progress')?.args[0], 's2')
  await settled()
  assert.equal(plays().length, 2)
})

test('a session that ended while paused is replaced once it plays again', async () => {
  await playing()
  video.paused = true
  video.dispatchEvent(new Event('pause'))
  gone = ['s1']
  nextPlan = (at) => plan(at, 's2')
  mock.timers.tick(60000)
  await settled()
  assert.equal(plays().length, 1)
  video.paused = false
  video.dispatchEvent(new Event('play'))
  await settled()
  assert.deepEqual(plays(), [undefined, 450])
})

test('players ending each other’s sessions stop after two tries, and leaving starts none', async () => {
  await playing()
  let n = 1
  gone = ['s1']
  nextPlan = (at) => {
    n += 1
    gone.push(`s${n}`)
    return plan(at, `s${n}`)
  }
  for (let i = 0; i < 5; i++) {
    mock.timers.tick(30000)
    await settled()
    video.currentTime = 450
  }
  assert.equal(plays().length, 3)
  session.destroy()
  await settled()
  assert.equal(plays().length, 3)
})

test('subtitles picked while a new stream is on its way are kept', async () => {
  nextPlan = withSubtitles('stream:2')
  session.start()
  await settled()
  session.choose({ ...session.choice, quality: '720p' })
  session.choose({ ...session.choice, subtitle: 'sidecar:2' })
  await settled()
  assert.equal(calls.filter((c) => c.name === 'replan').length, 1)
  assert.equal(session.choice.subtitle, 'sidecar:2')
  session.choose({ ...session.choice, quality: '480p' })
  session.choose({ ...session.choice, subtitle: 'off' })
  await settled()
  assert.equal(session.choice.subtitle, 'off')
  // Nothing picked meanwhile: what the server says counts.
  session.choose({ ...session.choice, quality: '720p' })
  await settled()
  assert.equal(session.choice.subtitle, 'stream:2')
})

test('text subtitles picked while picture ones are on their way get a stream without', async () => {
  const pictures = [
    { id: 'stream:2', text: true },
    { id: 'stream:3', text: false },
  ]
  nextPlan = (at) => {
    const made = withSubtitles('stream:2')(at)
    return { ...made, version: { ...made.version, subtitles: pictures } } as Plan
  }
  session.start()
  await settled()
  session.choose({ ...session.choice, subtitle: 'stream:3' })
  session.choose({ ...session.choice, subtitle: 'stream:2' })
  const asked = calls.filter((c) => c.name === 'replan').map((c) => c.args[1])
  assert.deepEqual(
    asked.map((c) => (c as { subtitle: string }).subtitle),
    ['stream:3', 'stream:2'],
  )
})

test('leaving while a delay is saved asks for nothing more', async () => {
  let saved = () => {}
  holding = new Promise((resolve) => {
    saved = resolve
  })
  nextPlan = withSubtitles('stream:3')
  session.start()
  await settled()
  session.delaySubtitles(100)
  mock.timers.tick(600)
  calls.length = 0
  session.destroy()
  saved()
  await settled()
  assert.deepEqual(
    calls.map((c) => c.name),
    ['progress'],
  )
})

test('leaving while a new plan is asked for starts no new session', async () => {
  session.start()
  await settled()
  gone = ['s1']
  session.choose({ ...session.choice, quality: '720p' })
  session.destroy()
  await settled()
  assert.equal(plays().length, 1)
})
