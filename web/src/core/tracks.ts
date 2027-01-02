import type { components } from '../api/schema.d.ts'

type PlayPlan = components['schemas']['PlayPlan']

export type PlayChoice = components['schemas']['Choice']

/** The choice for no subtitles. Leaving them out asks for what was last picked. */
export const NO_SUBTITLES = 'off'

/** The tracks that changed, to remember them; none when neither did. */
export function pickedTracks(
  from: PlayChoice,
  to: PlayChoice,
): { audio_stream?: number; subtitle?: string } | null {
  const picked: { audio_stream?: number; subtitle?: string } = {}
  if (typeof to.audio_stream === 'number' && to.audio_stream !== from.audio_stream) {
    picked.audio_stream = to.audio_stream
  }
  if (to.subtitle && to.subtitle !== from.subtitle) {
    picked.subtitle = to.subtitle
  }
  return picked.audio_stream === undefined && !picked.subtitle ? null : picked
}

const same = <T>(a: T | null | undefined, b: T | null | undefined) => (a ?? null) === (b ?? null)

/**
 * Whether a change needs a new stream. Text subtitles are drawn over the video,
 * so only they can change without one; picture subtitles are burned in, both
 * when turning them on and when turning them off.
 */
export function needsNewStream(plan: PlayPlan, from: PlayChoice, to: PlayChoice): boolean {
  const sameStream =
    same(to.file_id, from.file_id) &&
    same(to.audio_stream, from.audio_stream) &&
    same(to.quality, from.quality) &&
    same(to.audio_quality, from.audio_quality) &&
    same(to.max_height, from.max_height)
  const track = plan.version.subtitles.filter((t) => t.id === to.subtitle)[0]
  const burning = plan.subtitles.some((s) => !s.url)
  return !sameStream || !(track?.text ?? true) || burning
}

/** The most subtitles can be moved either way, in milliseconds; the server's limit. */
export const MAX_SUBTITLE_DELAY_MS = 10 * 60 * 1000

/** How subtitles are moved: `+1.5 s`, `−0.3 s`, or `0 s` when they aren't. */
export function delayLabel(ms: number): string {
  const sign = ms > 0 ? '+' : '−'
  return ms === 0 ? '0 s' : `${sign}${(Math.abs(ms) / 1000).toFixed(1)} s`
}

/** Where the chosen subtitles are, when they're drawn over the video. */
export function subtitleUrl(plan: PlayPlan, choice: PlayChoice): string | null {
  return plan.subtitles.filter((s) => s.id === choice.subtitle)[0]?.url ?? null
}
