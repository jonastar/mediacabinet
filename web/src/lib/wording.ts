import type { Acquisition, AcquisitionState, Episode, Presence, ReleaseState } from '../api/client'
import type { Mode } from './prefs'
import { airShortDay } from './format'

/** Badge tones map to the state colours in index.css. */
export type Tone = 'ready' | 'watched' | 'next' | 'available' | 'missing' | 'upcoming' | 'neutral'

export interface Badge {
  label: string
  tone: Tone
}

const ACQUISITION_STATE: Record<AcquisitionState, string> = {
  queued: 'Queued',
  active: 'Downloading',
  importing: 'Importing',
  complete: 'Done',
  failed: 'Failed',
}

/** A tool's report in a few words: its own message, or the state, and the progress. */
export function acquisitionLabel(a: Acquisition): string {
  const p = (a.detail as { progress?: number } | null)?.progress
  const name = a.message ?? ACQUISITION_STATE[a.state]
  return typeof p === 'number' && a.state === 'active' ? `${name} ${Math.round(p * 100)}%` : name
}

/** The newest report that isn't stale, e.g. "Downloading 40%". */
export function liveAcquisition(e: { acquisitions: Acquisition[] }): Acquisition | null {
  return e.acquisitions.find((a) => !a.stale) ?? null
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
      const live = liveAcquisition(e)
      return live
        ? { label: acquisitionLabel(live), tone: live.state === 'failed' ? 'missing' : 'upcoming' }
        : { label: 'Not in library', tone: 'neutral' }
    }
    case 'upcoming':
      return { label: `Airs ${airShortDay(e.airs_at ?? 0, e.airs_time_known)}`, tone: 'upcoming' }
    case 'unannounced':
      return { label: 'Date TBA', tone: 'neutral' }
  }
}
