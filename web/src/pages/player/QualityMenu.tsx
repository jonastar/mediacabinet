import { Fragment } from 'react'
import type { PlayChoice, PlayPlan, Version } from '../../api/client'
import { channelLayout, codecName, MODE_NAMES, resolution, versionLabel } from '../../core/labels'
import { Option } from './Option'
import type { ServerView } from './useStats'
import styles from './Player.module.css'

const join = (parts: (string | null | false | undefined)[], by = ' · ') =>
  parts.filter(Boolean).join(by)

/** What happens to the video or the audio: copied as it is, or converted. */
interface Stream {
  name: string
  what: string
  copied: boolean
}

/** What the server sends, the video and the audio each, for the menu's footer. */
function streams(plan: PlayPlan): Stream[] {
  const out = plan.output
  if (!out) {
    return []
  }
  const v = plan.version
  const videoCopied = !out.video_encoder
  const video: Stream = {
    name: 'Video',
    what: videoCopied
      ? join([codecName(v.video_codec), resolution(v.height, v.width)])
      : join([
          join([codecName(v.video_codec), codecName(out.video_codec)], ' → '),
          resolution(out.height, out.width),
        ]),
    copied: videoCopied,
  }
  if (!out.audio_codec) {
    return [video]
  }
  const track = v.audio.find((a) => a.index === plan.audio_stream)
  const source = join([codecName(track?.codec), channelLayout(track?.channels)], ' ')
  const audioCopied = !out.audio_bitrate_kbps
  const sent = join(
    [
      codecName(out.audio_codec),
      out.audio_channels !== track?.channels && channelLayout(out.audio_channels),
    ],
    ' ',
  )
  const audio: Stream = {
    name: 'Audio',
    what: audioCopied ? source || sent : join([source, sent], ' → '),
    copied: audioCopied,
  }
  return [video, audio]
}

/** `42 s`, or `3 min` once it's over a minute and a half. */
function duration(seconds: number): string {
  const s = Math.max(Math.round(seconds), 0)
  if (s < 90) {
    return `${s} s`
  }
  return `${Math.round(s / 60)} min`
}

/** How ffmpeg is keeping up: one line for the session, warning when it falls behind. */
function progress(plan: PlayPlan, view: ServerView): { text: string; behind: boolean } {
  const { stats } = view
  if (stats.finished) {
    return { text: 'Finished', behind: false }
  }
  const ahead = `${duration(stats.converted_seconds - view.time)} ahead`
  if (stats.throttled) {
    return { text: join(['Resting', ahead]), behind: false }
  }
  const speed = stats.speed ?? null
  if (speed === null) {
    return { text: 'Starting', behind: false }
  }
  const behind = speed < 1
  return {
    text: join([
      `${MODE_NAMES[plan.mode]} at ${speed < 10 ? speed.toFixed(1) : Math.round(speed)}×`,
      ahead,
      behind && 'falling behind',
    ]),
    behind,
  }
}

function title(plan: PlayPlan): string {
  if (plan.mode !== 'transcode') {
    return MODE_NAMES[plan.mode]
  }
  const encoder = plan.encoder === 'software' ? 'in software' : `on the GPU (${plan.encoder})`
  return `${MODE_NAMES.transcode} ${encoder}`
}

/** Picking a version and quality, and what the server does to send it. */
export function QualityMenu({
  plan,
  versions,
  choice,
  server,
  onChange,
}: {
  plan: PlayPlan
  versions: Version[]
  choice: PlayChoice
  /** The server's view of the session, while it's polled. */
  server: ServerView | null
  onChange: (next: PlayChoice) => void
}) {
  const v = plan.version
  const sent = streams(plan)
  const running = sent.length > 0 && server ? progress(plan, server) : null
  const mbps = v.duration_seconds ? (v.size * 8) / v.duration_seconds / 1e6 : null
  const original = join([
    resolution(v.height, v.width),
    codecName(v.video_codec),
    !!mbps && `${mbps < 10 ? mbps.toFixed(1) : Math.round(mbps)} Mbps`,
  ])
  return (
    <div className={`${styles.menu} ${styles.menuQuality}`} role="menu" aria-label="Quality">
      {versions.length > 1 && (
        <div className={styles.menuCol} role="group" aria-label="Version">
          <div className={styles.menuLabel}>Version</div>
          {versions.map((option) => (
            <Option
              key={option.file_id}
              selected={option.file_id === v.file_id}
              label={versionLabel(option)}
              detail={option.file_name}
              // Tracks differ between files; start from the new file's defaults.
              onSelect={() =>
                onChange({
                  file_id: option.file_id,
                  quality: choice.quality,
                  audio_quality: choice.audio_quality,
                })
              }
            />
          ))}
        </div>
      )}
      <div className={styles.menuCol} role="group" aria-label="Quality">
        <div className={styles.menuLabel}>Quality</div>
        {plan.qualities.map((option) => (
          <Option
            key={option.id}
            selected={plan.quality === option.id}
            label={option.label}
            detail={
              option.unavailable
                ? 'Too slow to convert on this server'
                : option.id === 'original'
                  ? original
                  : 'Converted by the server'
            }
            disabled={!!option.unavailable && plan.quality !== option.id}
            title={option.unavailable ?? undefined}
            onSelect={() => onChange({ ...choice, quality: option.id, max_height: null })}
          />
        ))}
      </div>
      <div className={styles.menuStatus}>
        <span
          className={styles.dot}
          data-tone={plan.mode === 'transcode' ? 'warn' : undefined}
          aria-hidden="true"
        />
        <span>
          <b>{title(plan)}</b>
          {sent.length === 0 ? (
            <small>Your browser plays the file as it is</small>
          ) : (
            <span className={styles.streams}>
              {sent.map((s) => (
                <Fragment key={s.name}>
                  <small>{s.name}</small>
                  <span>{s.what}</span>
                  <span className={styles.streamTag} data-copied={s.copied}>
                    {s.copied ? 'Copy' : 'Converted'}
                  </span>
                </Fragment>
              ))}
              {running && (
                <span className={styles.streamProgress} data-behind={running.behind}>
                  {running.text}
                </span>
              )}
            </span>
          )}
        </span>
      </div>
    </div>
  )
}
