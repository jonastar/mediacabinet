/**
 * What requests and flags will look like, until they're built. TODO: replace the
 * samples with the API's types and data (Manage → Requests and Flagged, and the
 * request and report controls viewers see).
 */

export const REQUESTS_TODO = 'Requests aren’t built yet'
export const FLAGS_TODO = 'Reporting problems isn’t built yet'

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

export type FlagReason = 'wont_play' | 'wrong_match' | 'audio_subs' | 'wrong_details' | 'other'
export type FlagState = 'open' | 'resolved' | 'dismissed'

export const FLAG_REASONS: Record<FlagReason, { short: string; long: string }> = {
  wont_play: { short: 'Won’t play', long: 'Won’t play or freezes' },
  wrong_match: { short: 'Wrong match', long: 'Wrong movie or episode' },
  audio_subs: { short: 'Audio & subtitles', long: 'Audio or subtitles' },
  wrong_details: { short: 'Wrong details', long: 'Wrong details or artwork' },
  other: { short: 'Other', long: 'Something else' },
}

export interface FlagReport {
  user: string
  reason: FlagReason
  note: string | null
  app: string
  position_seconds: number | null
  created_at: number
}

/** Every open flag on one title. */
export interface FlaggedItem {
  id: number
  title: string
  library: string
  path: string
  state: FlagState
  reports: FlagReport[]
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

export const SAMPLE_FLAGS: FlaggedItem[] = [
  {
    id: 1,
    title: 'Example Movie (2016)',
    library: 'Movies',
    path: '/media/movies/Example Movie (2016)/Example.Movie.2016.2160p.mkv',
    state: 'open',
    reports: [
      {
        user: 'robin',
        reason: 'wont_play',
        note: 'Freezes at the same spot every time.',
        app: 'TV app',
        position_seconds: 41 * 60 + 20,
        created_at: now - 3 * HOUR,
      },
      {
        user: 'sam',
        reason: 'wont_play',
        note: null,
        app: 'web',
        position_seconds: 41 * 60 + 18,
        created_at: now - 2 * DAY,
      },
    ],
  },
  {
    id: 2,
    title: 'Example Show · S08E19',
    library: 'Shows',
    path: '/media/tv/Example Show/Season 8/Example Show - S08E19.mkv',
    state: 'open',
    reports: [
      {
        user: 'alex',
        reason: 'wrong_match',
        note: 'This is a different episode.',
        app: 'web',
        position_seconds: 95,
        created_at: now - DAY,
      },
    ],
  },
  {
    id: 3,
    title: 'Another Movie (2009)',
    library: 'Movies',
    path: '/media/movies/Another Movie (2009)/Another.Movie.2009.mkv',
    state: 'resolved',
    reports: [
      {
        user: 'sam',
        reason: 'audio_subs',
        note: 'Audio is out of sync.',
        app: 'Android app',
        position_seconds: 600,
        created_at: now - 6 * DAY,
      },
    ],
  },
]
