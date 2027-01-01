import type { components } from '../api/schema.d.ts'
import { airShortDay, airWeekday, runtime } from './dates.ts'

type Schemas = components['schemas']
type Acquisition = Schemas['Acquisition']
type AcquisitionState = Schemas['AcquisitionState']
type Episode = Schemas['Episode']
type Presence = Schemas['Presence']
type ReleaseState = Schemas['ReleaseState']
type SeriesSummary = Schemas['SeriesSummary']

/** Badge tones map to the state colours in the tokens. */
export type Tone = 'ready' | 'watched' | 'next' | 'available' | 'missing' | 'upcoming' | 'neutral'

export interface Badge {
  label: string
  tone: Tone
}

const ACQUISITION_STATE: Record<AcquisitionState, string> = {
  queued: 'Queued',
  active: 'In progress',
  importing: 'Importing',
  complete: 'Done',
  failed: 'Failed',
}

/**
 * A tool's report in a few words: its own message, or the state, and the progress.
 * Why it failed can be long, so that's left to `failureOf`.
 */
export function acquisitionLabel(a: Acquisition): string {
  if (a.state === 'failed') {
    return ACQUISITION_STATE.failed
  }
  const p = (a.detail as { progress?: number } | null)?.progress
  const name = a.message ?? ACQUISITION_STATE[a.state]
  return typeof p === 'number' && a.state === 'active' ? `${name} ${Math.round(p * 100)}%` : name
}

/** The newest report that isn't stale, e.g. "In progress 40%". */
export function liveAcquisition(e: { acquisitions: Acquisition[] }): Acquisition | null {
  return e.acquisitions.filter((a) => !a.stale)[0] ?? null
}

/** Why getting it failed, in the tool's words. Only admins are told. */
export function failureOf(a: Acquisition | null): string | null {
  return a?.state === 'failed' ? (a.message ?? null) : null
}

/**
 * For something without a file to play: that the file is offline, how getting it
 * is going, or that it isn't here.
 */
export function unavailableBadge(i: { presence: Presence; acquisitions: Acquisition[] }): Badge {
  if (i.presence === 'offline') {
    return { label: 'File offline', tone: 'missing' }
  }
  const live = liveAcquisition(i)
  return live
    ? { label: acquisitionLabel(live), tone: live.state === 'failed' ? 'missing' : 'upcoming' }
    : { label: 'Not in library', tone: 'neutral' }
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

/** What an episode's badge says to a viewer. */
export function watchBadge(e: Episode, isUpNext: boolean): Badge {
  if (isUpNext) {
    return { label: 'Up next', tone: 'next' }
  }
  switch (stateOf(e)) {
    case 'present':
      return e.watch?.played
        ? { label: 'Watched', tone: 'watched' }
        : { label: 'Ready', tone: 'ready' }
    case 'offline':
    case 'absent':
      return unavailableBadge(e)
    case 'upcoming':
      return { label: `Airs ${airShortDay(e.airs_at ?? 0, e.airs_time_known)}`, tone: 'upcoming' }
    case 'unannounced':
      return { label: 'Date TBA', tone: 'neutral' }
  }
}

const WEEK = 7 * 24 * 3600

/** On a series poster: "1 new", or "New season Wed" when a season premiere airs this week. */
export function seriesPosterBadge(s: SeriesSummary, now = Date.now() / 1000): string | null {
  const next = s.next_airing
  if (
    next?.airs_at &&
    next.airs_at - now < WEEK &&
    next.number?.number === 1 &&
    next.number.season
  ) {
    return `New season ${airWeekday(next.airs_at, next.airs_time_known)}`
  }
  return s.new_episodes > 0 ? `${s.new_episodes} new` : null
}

/** Whether a series never had a file: added or approved, and still on its way. Its poster is grey. */
export function seriesIsEmpty(s: Pick<SeriesSummary, 'counts'>): boolean {
  return s.counts.present + s.counts.offline === 0
}

/** Under a series poster: "24 episodes", or "20 episodes ready" while some aren't there. */
export function seriesPosterLine(s: Pick<SeriesSummary, 'counts'>): string {
  const c = s.counts
  if (seriesIsEmpty(s)) {
    return 'No episodes yet'
  }
  const episodes = `${c.present} ${c.present === 1 ? 'episode' : 'episodes'}`
  return c.present === c.total ? episodes : `${episodes} ready`
}

/** Under a movie poster: "1999 · 2 h 16 min", or "1999 · Not here yet" before it has a file. */
export function moviePosterLine(m: {
  year?: number | null
  runtime_seconds?: number | null
  presence: Presence
}): string {
  return [m.year, m.presence === 'absent' ? 'Not here yet' : runtime(m.runtime_seconds)]
    .filter(Boolean)
    .join(' · ')
}
