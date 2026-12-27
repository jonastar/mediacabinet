import type { components } from '../api/schema.d.ts'

type FeedbackKind = components['schemas']['FeedbackKind']
type FeedbackMessage = components['schemas']['FeedbackMessage']
type FeedbackState = components['schemas']['FeedbackState']
type FeedbackThread = components['schemas']['FeedbackThread']

export const FEEDBACK_KINDS: Record<FeedbackKind, string> = {
  bug: 'Bug',
  idea: 'Idea',
  other: 'Something else',
}

/** What's written so far. Whoever opens the dialog keeps it, so closing doesn't lose it. */
export interface Draft {
  kind: FeedbackKind
  message: string
}

export const EMPTY_DRAFT: Draft = { kind: 'bug', message: '' }

/** Colours in Feedback.module.css. */
export type FeedbackTone = 'waiting' | 'planned' | 'progress' | 'done' | 'closed'

const DONE: Record<FeedbackKind, string> = { bug: 'Fixed', idea: 'Implemented', other: 'Done' }

/** Finished, one way or the other; a reply opens it again. */
export const isFinished = (state: FeedbackState) => state === 'done' || state === 'closed'

/** Where a thread is; an open one that has arrived has no badge. */
export function feedbackBadge(
  t: Pick<FeedbackThread, 'kind' | 'state' | 'sent'>,
): { label: string; tone: FeedbackTone } | null {
  if (!t.sent) {
    return { label: 'Not sent yet', tone: 'waiting' }
  }
  switch (t.state) {
    case 'planned':
      return { label: 'Planned', tone: 'planned' }
    case 'in_progress':
      return { label: 'In progress', tone: 'progress' }
    case 'done':
      return { label: DONE[t.kind], tone: 'done' }
    case 'closed':
      return { label: 'Closed', tone: 'closed' }
    default:
      return null
  }
}

/** `Fixed in 2026.4.0`: a change of status, as a line in the thread. */
export function statusLine(kind: FeedbackKind, m: FeedbackMessage): string {
  const badge = feedbackBadge({ kind, state: m.state ?? 'open', sent: true })
  const label = badge?.label ?? 'Opened again'
  return m.version ? `${label} in ${m.version}` : label
}

/** `Firefox 148 on Windows`, from a user agent; no more, as the rest says little. */
export function browserLabel(agent: string): string {
  const [name, version] = [
    ['Edge', /Edg\/(\d+)/],
    ['Opera', /OPR\/(\d+)/],
    ['Firefox', /Firefox\/(\d+)/],
    ['Chrome', /Chrome\/(\d+)/],
    ['Safari', /Version\/(\d+).*Safari/],
  ].reduce<[string, string]>(
    (found, [browser, pattern]) => {
      const version = found[1] ? null : agent.match(pattern as RegExp)
      return version ? [browser as string, version[1]] : found
    },
    ['Unknown browser', ''],
  )
  const systems: [string, RegExp][] = [
    ['Android', /Android/],
    ['iOS', /iPhone|iPad/],
    ['Windows', /Windows/],
    ['macOS', /Mac OS X/],
    ['ChromeOS', /CrOS/],
    ['Linux', /Linux/],
  ]
  const system = systems.find(([, pattern]) => pattern.test(agent))?.[0]
  return [name, version, system && `on ${system}`].filter(Boolean).join(' ')
}

/** Which page someone was on, without which show or movie: `/library/:id`. */
export const screenLabel = (path: string) => path.replace(/\/\d+(?=\/|$)/g, '/:id')
