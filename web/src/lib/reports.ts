import type {
  FlagReason,
  Library,
  Problem,
  RequestScope,
  RequestState,
  TitleRequest,
} from '../api/client'

/** The wording of requests and problem reports. */

export const REQUEST_RULES_TODO = 'Request rules aren’t built yet'

export const REQUEST_EVENTS = [
  'request.commented',
  'request.created',
  'request.decided',
  'request.voted',
  'request.withdrawn',
]

/** Links and files too: they decide when something is here. */
export const REQUEST_CHANGES = [...REQUEST_EVENTS, 'link.created', 'file.added', 'file.missing']

export const REQUEST_STATES: Record<RequestState, string> = {
  pending: 'Waiting',
  approved: 'Approved',
  available: 'Ready to watch',
  declined: 'Declined',
}

/** The badge colours in Feedback.module.css. */
export const REQUEST_TONES: Record<RequestState, string> = {
  pending: 'waiting',
  approved: 'progress',
  available: 'done',
  declined: 'closed',
}

export const requestKind = (kind: TitleRequest['kind']) =>
  ({ movie: 'Movie', series: 'Show', other: 'Video' })[kind]

const LIBRARY_KINDS = { movie: 'movies', series: 'tv', other: 'folders' }

/** Where a title can go: libraries for its kind first, then folder libraries, which take anything. */
export function librariesFor(kind: TitleRequest['kind'], libraries: Library[]): Library[] {
  const own = libraries.filter((l) => l.kind === LIBRARY_KINDS[kind])
  return kind === 'other' ? own : [...own, ...libraries.filter((l) => l.kind === 'folders')]
}

export const commentCount = (n: number) => `${n} ${n === 1 ? 'comment' : 'comments'}`

/** How much of a show was asked for; null for a movie. */
export function requestScope(scope?: RequestScope | null, season?: number | null): string | null {
  switch (scope) {
    case 'all':
      return 'All seasons'
    case 'future':
      return 'New episodes'
    case 'season':
      return season === 0 ? 'Specials' : `Season ${season}`
    default:
      return null
  }
}

/** "3 of 10 episodes here", when a show is in a library. */
export function requestProgress(r: TitleRequest): string | null {
  if (r.kind !== 'series' || r.total === 0) {
    return null
  }
  return `${r.present} of ${r.total} ${r.total === 1 ? 'episode' : 'episodes'} here`
}

/** How each reason reads: short in lists, long in the report dialog. */
export const FLAG_REASONS: Record<FlagReason, { short: string; long: string }> = {
  wont_play: { short: 'Won’t play', long: 'Won’t play or freezes' },
  wrong_match: { short: 'Wrong match', long: 'Wrong movie or episode' },
  audio_subs: { short: 'Audio & subtitles', long: 'Audio or subtitles' },
  wrong_details: { short: 'Wrong details', long: 'Wrong details or artwork' },
  other: { short: 'Other', long: 'Something else' },
}

/** An item's open problem in a line: "Reported: Won’t play · 2 reports, including yours". */
export function problemLine(p: Problem): { what: string; who: string } {
  const what = `Reported: ${p.reasons.map((r) => FLAG_REASONS[r].short).join(', ')}`
  const count = p.reports === 1 ? '1 report' : `${p.reports} reports`
  const who = p.mine ? (p.reports === 1 ? 'you reported it' : `${count}, including yours`) : count
  return { what, who }
}
