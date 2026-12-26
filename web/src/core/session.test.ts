import assert from 'node:assert/strict'
import { afterEach, beforeEach, mock, test } from 'node:test'
import { PlaybackSession, type SessionApi } from './session.ts'

type Plan = NonNullable<PlaybackSession['plan']>

const calls: { name: string; at?: number; args: unknown[] }[] = []
let failing = false

/** A direct-played file, so nothing but the video element is needed. */
function plan(start: number, session = 's1'): Plan {
  return {
    session_id: session,
    mode: 'direct',
    url: `/api/sessions/${session}/1/stream`,
    offset_seconds: 0,
    start_seconds: start,
    full_length: false,
    version: { file_id: 7, duration_seconds: 1200 },
    context: { item_id: 5 },
  } as unknown as Plan
}

function answer(name: string, at: number | undefined, args: unknown[]) {
  calls.push({ name, at, args })
  // Without a start, the server continues where the viewer left off.
  return failing ? Promise.reject(new Error('offline')) : Promise.resolve(plan(at ?? 300))
}

const api: SessionApi = {
  play: (...args) => answer('play', args[3], args),
  replan: (...args) => answer('replan', args[3], args),
  stop: (...args) => {
    calls.push({ name: 'stop', args })
    return Promise.resolve()
  },
  progress: (...args) => {
    calls.push({ name: 'progress', args })
    return Promise.resolve()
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
  Object.assign(globalThis, { window: globalThis })
  calls.length = 0
  failing = false
  video = new Video()
  session = new PlaybackSession({
    video: video as unknown as HTMLVideoElement,
    itemId: 5,
    api,
    caps: {} as never,
    loadHls: () => Promise.reject(new Error('not used')),
    remember: () => undefined,
    onChange: () => undefined,
  })
})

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
