import type { FlagReason, Problem } from '../api/client'

/**
 * What requests will look like, until they're built. TODO: replace the samples
 * with the API's types and data (Manage → Requests and the request controls
 * viewers see). Also the wording of problem reports.
 */

export const REQUESTS_TODO = 'Requests aren’t built yet'

export type RequestState = 'pending' | 'approved' | 'available' | 'declined'

export interface MediaRequest {
  id: number
  type: 'movie' | 'show'
  title: string
  year: number | null
  /** `Season 2`, `All seasons`; null for a movie. */
  scope: string | null
  requested_by: string[]
  note: string | null
  /** The part that's in a library already. */
  have: string | null
  state: RequestState
  created_at: number
  decided_by: string | null
  decline_reason: string | null
}

/** How each reason reads: short in lists, long in the report dialog. */
export const FLAG_REASONS: Record<FlagReason, { short: string; long: string }> = {
  wont_play: { short: 'Won’t play', long: 'Won’t play or freezes' },
  wrong_match: { short: 'Wrong match', long: 'Wrong movie or episode' },
  audio_subs: { short: 'Audio & subtitles', long: 'Audio or subtitles' },
  wrong_details: { short: 'Wrong details', long: 'Wrong details or artwork' },
  other: { short: 'Other', long: 'Something else' },
}

const now = Math.floor(Date.now() / 1000)
const HOUR = 3600
const DAY = 24 * HOUR

const request = (
  id: number,
  title: string,
  age: number,
  rest: Partial<MediaRequest> = {},
): MediaRequest => ({
  id,
  type: 'movie',
  title,
  year: null,
  scope: null,
  requested_by: ['sample user'],
  note: null,
  have: null,
  state: 'pending',
  created_at: now - age,
  decided_by: null,
  decline_reason: null,
  ...rest,
})

export const SAMPLE_REQUESTS: MediaRequest[] = [
  request(1, 'Example Show', 2 * DAY, {
    type: 'show',
    scope: 'Season 2',
    requested_by: ['robin', 'sam'],
    have: 'Season 1 is already in Shows',
  }),
  request(2, 'Example Movie', DAY, {
    year: 2024,
    requested_by: ['sam'],
    note: 'The 4K one if possible',
  }),
  request(3, 'Another Show', 5 * HOUR, {
    type: 'show',
    scope: 'All seasons',
    requested_by: ['robin'],
  }),
  request(4, 'Approved Movie', 3 * DAY, {
    year: 2023,
    state: 'approved',
    requested_by: ['alex'],
    decided_by: 'admin',
  }),
  request(5, 'Available Movie', 9 * DAY, {
    year: 2021,
    state: 'available',
    requested_by: ['robin'],
    decided_by: 'admin',
  }),
  request(6, 'Declined Show', 12 * DAY, {
    type: 'show',
    scope: 'All seasons',
    state: 'declined',
    requested_by: ['alex'],
    decided_by: 'admin',
    decline_reason: 'Not available anywhere yet',
  }),
]

/** An item's open problem in a line: "Reported: Won’t play · 2 reports, including yours". */
export function problemLine(p: Problem): { what: string; who: string } {
  const what = `Reported: ${p.reasons.map((r) => FLAG_REASONS[r].short).join(', ')}`
  const count = p.reports === 1 ? '1 report' : `${p.reports} reports`
  const who = p.mine ? (p.reports === 1 ? 'you reported it' : `${count}, including yours`) : count
  return { what, who }
}
