import assert from 'node:assert/strict'
import { test } from 'node:test'
import type { components } from '../api/schema.d.ts'
import { runtime } from './dates.ts'
import {
  failureOf,
  liveAcquisition,
  moviePosterLine,
  seriesIsEmpty,
  seriesPosterLine,
  stateOf,
  unavailableBadge,
  watchBadge,
} from './wording.ts'

type Episode = components['schemas']['Episode']

const episode = (over: Partial<Episode>): Episode =>
  ({
    item_id: 1,
    title: 'Pilot',
    artwork: [],
    acquisitions: [],
    files: [],
    presence: 'present',
    release: 'released',
    airs_time_known: false,
    ...over,
  }) as Episode

test('stateOf groups presence and release', () => {
  assert.equal(stateOf({ presence: 'offline', release: 'released' }), 'offline')
  assert.equal(stateOf({ presence: 'absent', release: 'released' }), 'absent')
  assert.equal(stateOf({ presence: 'absent', release: 'unannounced' }), 'unannounced')
})

test('watchBadge says what a viewer can do with an episode', () => {
  assert.equal(watchBadge(episode({}), true).label, 'Up next')
  assert.equal(watchBadge(episode({}), false).label, 'Ready')
  assert.equal(
    watchBadge(episode({ watch: { played: true, position_seconds: 0 } }), false).label,
    'Watched',
  )
  assert.equal(watchBadge(episode({ presence: 'absent' }), false).label, 'Not in library')
  const failed = watchBadge(
    episode({
      presence: 'absent',
      acquisitions: [
        { source: 'sonarr', state: 'failed', stale: false, updated_at: 0 },
      ] as Episode['acquisitions'],
    }),
    false,
  )
  assert.deepEqual(failed, { label: 'Failed', tone: 'missing' })
  assert.equal(
    watchBadge(episode({ presence: 'absent', release: 'unannounced' }), false).label,
    'Date TBA',
  )
})

test('something without a file says how getting it is going', () => {
  const report = (over: object) =>
    [
      { source: 'sonarr', state: 'active', stale: false, updated_at: 0, ...over },
    ] as Episode['acquisitions']
  const label = (presence: Episode['presence'], acquisitions: Episode['acquisitions']) =>
    unavailableBadge({ presence, acquisitions }).label
  assert.equal(label('absent', []), 'Not in library')
  assert.equal(label('absent', report({ detail: { progress: 0.4 } })), 'In progress 40%')
  assert.equal(label('absent', report({ stale: true })), 'Not in library')
  assert.equal(label('offline', report({})), 'File offline')
})

test('a badge says only that it failed, and why is kept apart', () => {
  const why = "/downloads/A.Film.2013.1080p/A.Film.2013.1080p.mkv isn't a file the server can read."
  const report = (over: object) =>
    [
      { source: 'plugin:1', stale: false, updated_at: 0, message: why, ...over },
    ] as Episode['acquisitions']
  const failed = report({ state: 'failed' })
  assert.deepEqual(unavailableBadge({ presence: 'absent', acquisitions: failed }), {
    label: 'Failed',
    tone: 'missing',
  })
  assert.equal(failureOf(liveAcquisition({ acquisitions: failed })), why)
  assert.equal(failureOf(report({ state: 'failed', message: null })[0]), null)
  assert.equal(failureOf(null), null)
  // The other states keep the tool's words.
  const active = report({ state: 'active', message: 'No seeds', detail: { progress: 0.4 } })
  assert.equal(unavailableBadge({ presence: 'absent', acquisitions: active }).label, 'No seeds 40%')
  assert.equal(failureOf(active[0]), null)
})

test('a poster says when nothing is here yet', () => {
  const counts = { absent: 4, offline: 0, present: 0, total: 4, unannounced: 0, upcoming: 0 }
  const show = (over: object) => ({ counts: { ...counts, wanted: 0, ...over } })
  assert.equal(seriesPosterLine(show({})), 'No episodes yet')
  assert.equal(seriesPosterLine(show({ present: 1, absent: 3 })), '1 episode ready')
  // A disk that's gone isn't the same as never having had it.
  assert.equal(seriesIsEmpty(show({ offline: 4, absent: 0 })), false)
  const film = { year: 1999, runtime_seconds: 136 * 60 }
  assert.equal(moviePosterLine({ ...film, presence: 'present' }), '1999 · 2 h 16 min')
  assert.equal(moviePosterLine({ ...film, presence: 'offline' }), '1999 · 2 h 16 min')
  assert.equal(moviePosterLine({ ...film, presence: 'absent' }), '1999 · Not here yet')
})

test('runtime is in hours and minutes', () => {
  assert.equal(runtime(null), null)
  assert.equal(runtime(20), 'Under 1 min')
  assert.equal(runtime(45 * 60), '45 min')
  assert.equal(runtime(112 * 60), '1 h 52 min')
})
