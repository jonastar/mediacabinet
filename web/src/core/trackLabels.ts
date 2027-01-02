import type { components } from '../api/schema.d.ts'
import { channelLayout, codecName, language, resolution } from './labels'
import type { PlayChoice } from './tracks'

type PlayPlan = components['schemas']['PlayPlan']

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

/** The audio button's text: the track playing, e.g. `English 5.1`. */
export function audioLabel(plan: PlayPlan): string {
  const audio = plan.version.audio
  const i = audio.findIndex((a) => a.index === plan.audio_stream)
  if (i < 0) {
    return audio.length > 0 ? audioName(audio[0], 0) : 'No audio'
  }
  // The channels sent, so 5.1 converted to stereo says Stereo.
  const channels = plan.output?.audio_channels ?? audio[i].channels
  return [audioName(audio[i], i), channelLayout(channels)].filter(Boolean).join(' ')
}

/** The subtitles button's text: the track shown, or `Off`. */
export function subtitlesLabel(plan: PlayPlan, choice: PlayChoice): string {
  const subs = plan.version.subtitles
  const i = subs.findIndex((t) => t.id === choice.subtitle)
  return i >= 0 ? subtitleName(subs[i], i) : 'Off'
}

/** The checkbox that keeps the audio and subtitles for this title only. */
export function rememberLabel(plan: PlayPlan): string {
  const titles: Record<string, string> = { episode: 'show', movie: 'movie' }
  return `Remember for this ${titles[plan.context.kind] ?? 'video'}`
}

/** The pill's text: the quality picked, e.g. `Original · 1080p` or `720p · 4 Mbps`. */
export function qualityLabel(plan: PlayPlan): string {
  const picked = plan.qualities.find((q) => q.id === plan.quality)
  if (picked && picked.id !== 'original') {
    return picked.label
  }
  const own = resolution(plan.version.height, plan.version.width)
  return own ? `Original · ${own}` : 'Original'
}
