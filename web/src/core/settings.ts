import type { components } from '../api/schema.d.ts'
import { hdrFormats, without, worthRemembering, type Failure } from './fallback.ts'
import { AUDIO_TYPES, CONTAINER_TYPES, HDR_FORMATS, VIDEO_TYPES } from './formats.ts'
import { codecName } from './labels.ts'

type ClientCaps = components['schemas']['ClientCaps']

/**
 * Playback choices for this device, made by hand: for hardware that says it
 * plays something but plays it badly. What's turned off is converted by the
 * server instead. Stored by `caps.ts`.
 */
export interface DeviceSettings {
  /** Codecs, containers and HDR formats not to play here. */
  off: Failure[]
  /** Surround audio is converted to stereo. */
  stereo: boolean
}

/** `caps` with this device's settings applied. */
export function withSettings(caps: ClientCaps, settings: DeviceSettings): ClientCaps {
  const reduced = settings.off.reduce(without, caps)
  if (settings.stereo) {
    return { ...reduced, max_audio_channels: 2 }
  }
  return reduced
}

const NAMES: Record<string, string> = {
  mp4: 'MP4',
  webm: 'WebM',
  mkv: 'MKV',
  hdr10: 'HDR10',
  hlg: 'HLG',
  dolby_vision: 'Dolby Vision',
}

export type OptionState = 'on' | 'off' | 'always' | 'unsupported' | 'failed'

/**
 * One format, and its state here: on or off by choice; always on (H.264, AAC:
 * everything else is converted to them); not played by this device; or found
 * not to play, which turning it on tries again.
 */
export interface PlaybackOption {
  item: Failure
  name: string
  state: OptionState
}

export interface PlaybackGroup {
  title: string
  options: PlaybackOption[]
}

const same = (a: Failure, b: Failure) =>
  a.kind === b.kind && a.value.toLowerCase() === b.value.toLowerCase()

const names = (types: [string, string][]) => types.map(([name]) => name)

/**
 * What a settings screen lists: every format the apps know, against `caps`,
 * what the device says it plays before anything's taken away. What it plays
 * comes first.
 */
export function playbackGroups(
  caps: ClientCaps,
  settings: DeviceSettings,
  failures: Failure[],
): PlaybackGroup[] {
  const group = (
    title: string,
    kind: Failure['kind'],
    known: string[],
    plays: string[],
  ): PlaybackGroup => {
    const options = known.map((value): PlaybackOption => {
      const item = { kind, value }
      let state: OptionState = 'on'
      if (!plays.some((p) => p.toLowerCase() === value)) {
        state = 'unsupported'
      } else if (!worthRemembering(item)) {
        state = 'always'
      } else if (failures.some((f) => same(f, item))) {
        state = 'failed'
      } else if (settings.off.some((o) => same(o, item))) {
        state = 'off'
      }
      return { item, name: NAMES[value] ?? codecName(value) ?? value, state }
    })
    return {
      title,
      options: options
        .filter((o) => o.state !== 'unsupported')
        .concat(options.filter((o) => o.state === 'unsupported')),
    }
  }
  return [
    group('Video', 'video_codecs', names(VIDEO_TYPES), caps.video_codecs ?? []),
    group('Audio', 'audio_codecs', names(AUDIO_TYPES), caps.audio_codecs ?? []),
    group(
      'Played without repackaging',
      'containers',
      names(CONTAINER_TYPES),
      caps.containers ?? [],
    ),
    group('HDR', 'hdr_formats', HDR_FORMATS, hdrFormats(caps)),
  ]
}

/** `settings` with `item` turned on or off. */
export function turned(settings: DeviceSettings, item: Failure, on: boolean): DeviceSettings {
  const off = settings.off.filter((o) => !same(o, item))
  return { ...settings, off: on ? off : off.concat([item]) }
}
