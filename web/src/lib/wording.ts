import type { Episode, Presence, ReleaseState } from '../api/client'
import type { Mode } from './prefs'
import { airShortDay } from './format'

/** Badge tones map to the state colours in index.css. */
export type Tone = 'ready' | 'watched' | 'next' | 'available' | 'missing' | 'upcoming' | 'neutral'

export interface Badge {
  label: string
  tone: Tone
}

/** An external tool's live status, e.g. "Downloading 40%". Stale statuses are hidden. */
export function liveStatus(e: Episode): { text: string; failed: boolean } | null {
  const s = e.statuses.find((x) => !x.stale)
  if (!s) {
    return null
  }
  const name = s.status.charAt(0).toUpperCase() + s.status.slice(1)
  const p = (s.detail as { progress?: number } | null)?.progress
  const text = typeof p === 'number' ? `${name} ${Math.round(p * 100)}%` : name
  return { text, failed: s.phase === 'failed' }
}

/**
 * One state from presence and release, as the counts group them: anything with a
 * file is `present` or `offline`; without one, it's `absent` once it's out, else
 * `upcoming` or `unannounced`.
 */
export type ItemState = 'present' | 'offline' | 'absent' | 'upcoming' | 'unannounced'

export function stateOf(i: { presence: Presence; release: ReleaseState }): ItemState {
  if (i.presence !== 'absent') {
    return i.presence
  }
  if (i.release === 'released') {
    return 'absent'
  }
  return i.release
}

/** The design's wording per state: friendly in Watch mode, system states in Manage. */
export function episodeBadge(e: Episode, mode: Mode, isUpNext: boolean): Badge {
  const state = stateOf(e)
  if (mode === 'manage') {
    switch (state) {
      case 'present':
        return { label: 'present', tone: 'available' }
      case 'offline':
        return { label: 'offline', tone: 'missing' }
      case 'absent':
        return { label: 'absent', tone: 'neutral' }
      case 'upcoming':
        return { label: 'upcoming', tone: 'upcoming' }
      case 'unannounced':
        return { label: 'no date', tone: 'neutral' }
    }
  }
  if (isUpNext) {
    return { label: 'Up next', tone: 'next' }
  }
  switch (state) {
    case 'present':
      return e.watch?.played
        ? { label: 'Watched', tone: 'watched' }
        : { label: 'Ready', tone: 'ready' }
    case 'offline':
      return { label: 'File offline', tone: 'missing' }
    case 'absent': {
      const status = liveStatus(e)
      return status
        ? { label: status.text, tone: status.failed ? 'missing' : 'upcoming' }
        : { label: 'Not in library', tone: 'neutral' }
    }
    case 'upcoming':
      return { label: `Airs ${airShortDay(e.airs_at ?? 0, e.airs_time_known)}`, tone: 'upcoming' }
    case 'unannounced':
      return { label: 'Date TBA', tone: 'neutral' }
  }
}
