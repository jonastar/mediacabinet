import type { LinkedFile } from '../api/client'

import { bytes, codecName, resolution } from '../core/labels'
import { LOCALE } from '../core/locale'
import { airDay } from './calendar'

export { episodeLabel } from '../core/episode'
export { minutesLeft, progress } from '../core/progress'
export { airDay, bytes, resolution }

const dateFormat = new Intl.DateTimeFormat(LOCALE, {
  day: 'numeric',
  month: 'short',
  year: 'numeric',
})
const dayTimeFormat = new Intl.DateTimeFormat(LOCALE, {
  weekday: 'short',
  day: 'numeric',
  month: 'short',
  hour: '2-digit',
  minute: '2-digit',
})
const dayFormat = new Intl.DateTimeFormat(LOCALE, {
  weekday: 'short',
  day: 'numeric',
  month: 'short',
})
const weekdayFormat = new Intl.DateTimeFormat(LOCALE, { weekday: 'short' })
const timeFormat = new Intl.DateTimeFormat(LOCALE, { hour: '2-digit', minute: '2-digit' })

const date = (seconds: number) => new Date(seconds * 1000)

/**
 * Past: `4 Apr 2019`. Future: `Fri 30 Oct, 17:30`, in the viewer's time zone, or
 * `Fri 30 Oct` when the provider only knows the date.
 */
export function airDate(
  airsAt: number | null | undefined,
  timeKnown = true,
  now = Date.now() / 1000,
): string {
  if (airsAt == null) {
    return 'No air date yet'
  }
  if (airsAt <= now) {
    return dateFormat.format(airDay(airsAt, timeKnown))
  }
  return airDayLabel(airsAt, timeKnown)
}

/** `Fri 30 Oct, 17:30`, or `Fri 30 Oct` when only the date is known. */
export const airDayLabel = (seconds: number, timeKnown: boolean) =>
  timeKnown ? dayTimeFormat.format(date(seconds)) : dayFormat.format(airDay(seconds, false))
export const airShortDay = (seconds: number, timeKnown: boolean) =>
  dayFormat.format(airDay(seconds, timeKnown))
export const airWeekday = (seconds: number, timeKnown: boolean) =>
  weekdayFormat.format(airDay(seconds, timeKnown))

export const shortDay = (seconds: number) => dayFormat.format(date(seconds))
export const dayTimeLabel = (seconds: number) => dayTimeFormat.format(date(seconds))
export const time = (seconds: number) => timeFormat.format(date(seconds))

const HDR: Record<string, string> = { hdr10: 'HDR10', hlg: 'HLG', dolby_vision: 'Dolby Vision' }

/** `HDR10`, `Dolby Vision`; null for SDR. */
export const hdrName = (format: string | null | undefined) =>
  format ? (HDR[format] ?? format) : null

/** `1080p HEVC · 1.2 GB`, or `2 versions · 2160p HDR10, 1080p`. */
export function filesSummary(files: LinkedFile[], now = Date.now() / 1000): string | null {
  const present = files.filter((f) => f.status === 'present')
  if (present.length > 1) {
    const versions = present.map((f) =>
      [resolution(f.height, f.width), hdrName(f.hdr_format)].filter(Boolean).join(' '),
    )
    return `${present.length} versions · ${versions.join(', ')}`
  }
  if (present.length === 1) {
    const f = present[0]
    return [
      [resolution(f.height, f.width), hdrName(f.hdr_format), codecName(f.video_codec)]
        .filter(Boolean)
        .join(' '),
      bytes(f.size),
    ]
      .filter(Boolean)
      .join(' · ')
  }
  const missing = files.find((f) => f.status === 'missing')
  if (missing) {
    const seen =
      now - missing.last_seen < 86400 ? time(missing.last_seen) : shortDay(missing.last_seen)
    // Only admins get the folder.
    return [missing.root_path, `last seen ${seen}`].filter(Boolean).join(' · ')
  }
  return null
}

/** `1080p · H.264`: what a file is, without its size. */
export function fileLabel(f: LinkedFile): string {
  return (
    [resolution(f.height, f.width), codecName(f.video_codec)].filter(Boolean).join(' · ') ||
    'Unknown format'
  )
}

/** `nfo 1.00 · pinned`; user links have no confidence to show. */
export function matchSummary(files: LinkedFile[]): string | null {
  const f = files.find((x) => x.status === 'present') ?? files[0]
  if (!f) {
    return null
  }
  const source = f.link_source === 'user' ? 'user' : `${f.link_source} ${f.confidence.toFixed(2)}`
  return f.pinned ? `${source} · pinned` : source
}

export function ago(seconds: number, now = Date.now() / 1000): string {
  const minutes = Math.round((now - seconds) / 60)
  if (minutes < 1) {
    return 'just now'
  }
  if (minutes < 60) {
    return `${minutes} min ago`
  }
  const hours = Math.round(minutes / 60)
  return hours < 24 ? `${hours} h ago` : `${Math.round(hours / 24)} d ago`
}

/** Placeholder artwork colours from the mockups, until real artwork arrives. */
const TONES = [
  '#3A1C20',
  '#1E3247',
  '#45391F',
  '#1E3F31',
  '#33284A',
  '#1B3C42',
  '#42263A',
  '#2B3324',
]
const EPISODE_TONES = ['#4A2329', '#3F2A22', '#2E2A44', '#23383A', '#3E2A1E', '#2C3346']

function hash(s: string): number {
  let h = 0
  for (let i = 0; i < s.length; i++) {
    h = (h * 31 + s.charCodeAt(i)) | 0
  }
  return Math.abs(h)
}

export const seriesTone = (title: string) => TONES[hash(title) % TONES.length]
export const episodeTone = (itemId: number) => EPISODE_TONES[itemId % EPISODE_TONES.length]
export const EMPTY_TONE = '#1A1D24'

/** A length for display, e.g. `1 h 42 min`. Null when it isn't known. */
export function runtime(seconds: number | null | undefined) {
  if (!seconds) {
    return null
  }
  const m = Math.round(seconds / 60)
  if (m === 0) {
    return 'Under 1 min'
  }
  return m >= 60 ? `${Math.floor(m / 60)} h ${m % 60} min` : `${m} min`
}
