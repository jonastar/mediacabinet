import type { components } from '../api/schema.d.ts'
import { without, worthRemembering, type Failure } from './fallback.ts'
import { openGopCodecs } from './opengop.ts'

type ClientCaps = components['schemas']['ClientCaps']

/** Codec names as the server knows them, with a MIME type to test each. */
const VIDEO: [string, string][] = [
  ['h264', 'video/mp4; codecs="avc1.640028"'],
  // Main 10: most HEVC files are 10-bit, and browsers that only decode 8-bit
  // would otherwise be sent a copy they can't play.
  ['hevc', 'video/mp4; codecs="hvc1.2.4.L153.B0"'],
  ['av1', 'video/mp4; codecs="av01.0.08M.08"'],
  ['vp9', 'video/mp4; codecs="vp09.00.10.08"'],
]

const AUDIO: [string, string][] = [
  ['aac', 'audio/mp4; codecs="mp4a.40.2"'],
  ['mp3', 'audio/mpeg'],
  ['opus', 'audio/mp4; codecs="opus"'],
  ['flac', 'audio/mp4; codecs="flac"'],
  ['ac3', 'audio/mp4; codecs="ac-3"'],
  ['eac3', 'audio/mp4; codecs="ec-3"'],
]

const CONTAINERS: [string, string][] = [
  ['mp4', 'video/mp4'],
  ['webm', 'video/webm'],
  ['mkv', 'video/x-matroska'],
]

function supported(type: string, video: HTMLVideoElement): boolean {
  // Where Media Source exists, HLS (fMP4) goes through it, so it has the final
  // say; a codec only a plain <video> plays would break when copied into HLS.
  const source =
    window.MediaSource ?? (window as { ManagedMediaSource?: typeof MediaSource }).ManagedMediaSource
  if (source) {
    return source.isTypeSupported(type)
  }
  return video.canPlayType(type) === 'probably'
}

/**
 * Whether the browser converts HDR video to SDR itself on an SDR screen.
 * Chromium and Safari do; Firefox shows it washed out. To be confirmed per
 * browser with the HDR10 and HLG samples (`docs/transcoding.md`).
 */
function tonemapsHdr(): boolean {
  return !/firefox/i.test(navigator.userAgent)
}

let cached: ClientCaps | null = null

/** What this browser can play, for the server to decide how to send a file. */
export function clientCaps(): ClientCaps {
  if (cached) {
    return cached
  }
  const video = document.createElement('video')
  const pick = (list: [string, string][]) =>
    list.filter(([, type]) => supported(type, video)).map(([name]) => name)
  const containers = CONTAINERS.filter(([, type]) => video.canPlayType(type) !== '').map(
    ([name]) => name,
  )
  const videoCodecs = pick(VIDEO)
  const hdrScreen = window.matchMedia?.('(dynamic-range: high)').matches ?? false
  // HDR plays correctly with a codec that carries it, and either a screen that
  // shows it or a browser that converts it to SDR. Dolby Vision needs both.
  const hdrCodec = videoCodecs.includes('hevc') || videoCodecs.includes('av1')
  cached = {
    containers,
    video_codecs: videoCodecs,
    audio_codecs: pick(AUDIO),
    hdr: hdrCodec && hdrScreen,
    hdr_formats: hdrCodec && !hdrScreen && tonemapsHdr() ? ['hdr10', 'hlg'] : [],
    open_gop: openGopCodecs(videoCodecs, navigator.userAgent),
  }
  return cached
}

const FAILURES_KEY = 'mc-playback-failures'

/** What's been found not to play here, despite what the browser says. */
export function rememberedFailures(): Failure[] {
  try {
    const stored: unknown = JSON.parse(localStorage.getItem(FAILURES_KEY) ?? '[]')
    return Array.isArray(stored) ? (stored as Failure[]) : []
  } catch {
    return []
  }
}

/** Keeps failures for next time, so another file skips the failed attempt. */
export function rememberFailures(failures: Failure[]) {
  const known = rememberedFailures()
  const fresh = failures
    .filter(worthRemembering)
    .filter((f) => !known.some((k) => k.kind === f.kind && k.value === f.value))
  if (fresh.length === 0) {
    return
  }
  try {
    localStorage.setItem(FAILURES_KEY, JSON.stringify([...known, ...fresh]))
  } catch {
    // Without storage, the next file fails over again by itself.
  }
}

export function forgetFailures() {
  try {
    localStorage.removeItem(FAILURES_KEY)
  } catch {
    // Nothing to forget without storage.
  }
}

/** What to ask the server for: what this browser says, less what's failed here. */
export function playbackCaps(): ClientCaps {
  return rememberedFailures().reduce(without, clientCaps())
}
