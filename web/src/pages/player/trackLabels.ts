import type { PlayChoice, PlayPlan } from '../../api/client'
import { channelLayout, codecName, language, resolution } from '../../core/labels'

type AudioTrack = PlayPlan['version']['audio'][number]
type SubtitleTrack = PlayPlan['version']['subtitles'][number]

export const audioName = (track: AudioTrack, i: number) =>
  language(track.language) ?? `Track ${i + 1}`
export const subtitleName = (track: SubtitleTrack, i: number) =>
  language(track.language) ?? `Track ${i + 1}`

export function audioDetail(track: AudioTrack): string {
  return [channelLayout(track.channels), codecName(track.codec), track.is_default && 'Default']
    .filter(Boolean)
    .join(' · ')
}

export function subtitleDetail(track: SubtitleTrack): string {
  return [
    track.forced && 'Forced',
    track.hearing_impaired && 'SDH',
    codecName(track.codec),
    track.external ? 'file' : 'embedded',
    !track.text && 'burns in',
  ]
    .filter(Boolean)
    .join(' · ')
}

/** The button's text: both picks, e.g. `English 5.1 · Subs off`. */
export function tracksLabel(plan: PlayPlan, choice: PlayChoice): string {
  const v = plan.version
  const i = v.audio.findIndex((a) => a.index === plan.audio_stream)
  const audio =
    i >= 0 && v.audio.length > 1
      ? [audioName(v.audio[i], i), channelLayout(v.audio[i].channels)].filter(Boolean).join(' ')
      : null
  const s = v.subtitles.findIndex((t) => t.id === choice.subtitle)
  const subs = s >= 0 ? subtitleName(v.subtitles[s], s) : 'Subs off'
  return [audio, subs].filter(Boolean).join(' · ')
}

/** The pill's text: the quality picked, e.g. `Original · 1080p` or `720p · 4 Mbps`. */
export function qualityLabel(plan: PlayPlan): string {
  const picked = plan.qualities.find((q) => q.id === plan.quality)
  if (picked && picked.id !== 'original') {
    return picked.label
  }
  const own = resolution(plan.version.height)
  return own ? `Original · ${own}` : 'Original'
}
