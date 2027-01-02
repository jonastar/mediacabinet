import type { components } from '../api/schema.d.ts'
import { without, worthRemembering, type Failure } from './fallback.ts'
import { AUDIO_TYPES, CONTAINER_TYPES, VIDEO_TYPES } from './formats.ts'
import { openGopCodecs } from './opengop.ts'
import { withSettings, type DeviceSettings } from './settings.ts'

type ClientCaps = components['schemas']['ClientCaps']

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
  const containers = CONTAINER_TYPES.filter(([, type]) => video.canPlayType(type) !== '').map(
    ([name]) => name,
  )
  const videoCodecs = pick(VIDEO_TYPES)
  const hdrScreen = window.matchMedia?.('(dynamic-range: high)').matches ?? false
  // HDR plays correctly with a codec that carries it, and either a screen that
  // shows it or a browser that converts it to SDR. Dolby Vision needs both.
  const hdrCodec = videoCodecs.includes('hevc') || videoCodecs.includes('av1')
  cached = {
    containers,
    video_codecs: videoCodecs,
    audio_codecs: pick(AUDIO_TYPES),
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

/** Forgets that one thing didn't play, to try it again. */
export function forgetFailure(failure: Failure) {
  const same = (f: Failure) =>
    f.kind === failure.kind && f.value.toLowerCase() === failure.value.toLowerCase()
  try {
    localStorage.setItem(FAILURES_KEY, JSON.stringify(rememberedFailures().filter((f) => !same(f))))
  } catch {
    // Without storage, nothing was remembered.
  }
}

export function forgetFailures() {
  try {
    localStorage.removeItem(FAILURES_KEY)
  } catch {
    // Nothing to forget without storage.
  }
}

const SETTINGS_KEY = 'mc-playback-settings'

const NO_SETTINGS: DeviceSettings = { off: [], stereo: false }

export function deviceSettings(): DeviceSettings {
  try {
    const stored: unknown = JSON.parse(localStorage.getItem(SETTINGS_KEY) ?? 'null')
    if (!stored || typeof stored !== 'object') {
      return NO_SETTINGS
    }
    const { off, stereo } = stored as Partial<DeviceSettings>
    return { off: Array.isArray(off) ? off : [], stereo: stereo === true }
  } catch {
    return NO_SETTINGS
  }
}

export function saveDeviceSettings(settings: DeviceSettings) {
  try {
    localStorage.setItem(SETTINGS_KEY, JSON.stringify(settings))
  } catch {
    // Without storage, settings can't be kept.
  }
}

const QUALITY_KEY = 'mc-playback-quality'

/** The quality last picked here, if any: the most to ask for in the next video. */
export function rememberedQuality(): string | null {
  try {
    return localStorage.getItem(QUALITY_KEY)
  } catch {
    return null
  }
}

export function rememberQuality(id: string) {
  try {
    localStorage.setItem(QUALITY_KEY, id)
  } catch {
    // Without storage, it's picked again for each video.
  }
}

/**
 * What to ask the server for: what this browser says, less what's failed here
 * and what's been turned off.
 */
export function playbackCaps(): ClientCaps {
  return withSettings(rememberedFailures().reduce(without, clientCaps()), deviceSettings())
}
