import { useState } from 'react'
import type { NowPlayingStream } from '../../api/client'
import { Link } from '../../components/Link'
import { episodeLabel } from '../../core/episode'
import { bitrate, channelLayout, clock, codecName, MODE_NAMES, resolution } from '../../core/labels'
import styles from './NowPlaying.module.css'

type Detail = NonNullable<NowPlayingStream['detail']>

function itemLink(item: NowPlayingStream['item']) {
  if (item.kind === 'episode' && item.series_id) {
    return `/tv/${item.series_id}/${item.id}`
  }
  return `/movies/${item.id}`
}

/** The series' poster for an episode, the movie's own otherwise. */
function Poster({ item }: { item: NowPlayingStream['item'] }) {
  const [failed, setFailed] = useState(false)
  const id = item.series_id ?? item.id
  if (failed) {
    return <div className={styles.poster} aria-hidden="true" />
  }
  return (
    <img
      className={styles.poster}
      src={`/api/artwork/${id}/poster`}
      alt=""
      loading="lazy"
      onError={() => setFailed(true)}
    />
  )
}

function videoLine(d: Detail): [string, string] | null {
  const s = d.source
  if (!s) {
    return null
  }
  const hdr = s.hdr_format ? s.hdr_format.toUpperCase().replace('_', ' ') : null
  const from = [resolution(s.height), hdr, codecName(s.video_codec)].filter(Boolean).join(' ')
  const out = d.output
  let to: string = MODE_NAMES.direct
  if (out && out.video_encoder) {
    const notes = [out.tonemap && 'tone-mapped', out.burned_subtitle && 'subtitles burned in']
    const note = notes.filter(Boolean).join(', ')
    to = `${resolution(out.height)} ${codecName(out.video_codec)} (${out.video_encoder})`
    to += note ? `, ${note}` : ''
  } else if (out) {
    to = 'Copied'
  }
  return [from || 'Unknown', to]
}

function audioLine(d: Detail): [string, string] | null {
  const s = d.source
  if (!s || !s.audio_codec) {
    return null
  }
  const from = [codecName(s.audio_codec), channelLayout(s.audio_channels)].filter(Boolean).join(' ')
  const out = d.output
  let to: string = MODE_NAMES.direct
  if (out && out.audio_bitrate_kbps) {
    to = [codecName(out.audio_codec), channelLayout(out.audio_channels)].filter(Boolean).join(' ')
  } else if (out) {
    to = 'Copied'
  }
  return [from, to]
}

/** How the stream is sent, for admins. */
function StreamRows({ detail: d }: { detail: Detail }) {
  const mode = d.mode ? MODE_NAMES[d.mode] : 'Unknown'
  const where = d.local ? 'Local' : 'Remote'
  const rows: [string, string, string?][] = [
    [
      'Stream',
      `${mode} · ${where}${d.address ? ` ${d.address}` : ''} · ${bitrate(
        d.bitrate_kbps === null || d.bitrate_kbps === undefined ? null : d.bitrate_kbps * 1000,
      )}`,
      d.reasons.join('\n') || undefined,
    ],
  ]
  const video = videoLine(d)
  if (video) {
    rows.push(['Video', `${video[0]} → ${video[1]}`])
  }
  const audio = audioLine(d)
  if (audio) {
    rows.push(['Audio', `${audio[0]} → ${audio[1]}`])
  }
  const t = d.transcode
  if (t) {
    const parts = [
      t.speed ? `${t.speed.toFixed(1)}× real time` : null,
      t.fps ? `${Math.round(t.fps)} fps` : null,
      t.finished ? 'finished' : t.throttled ? 'resting, far enough ahead' : null,
    ]
    rows.push(['ffmpeg', parts.filter(Boolean).join(' · ') || 'Starting'])
  }
  return (
    <dl className={styles.detail}>
      {rows.map(([label, value, title]) => (
        <div key={label} className={styles.row} title={title}>
          <dt>{label}</dt>
          <dd>{value}</dd>
        </div>
      ))}
    </dl>
  )
}

function StreamCard({ stream: s }: { stream: NowPlayingStream }) {
  const { item } = s
  const heading = item.series_title ?? item.title
  const sub =
    item.kind === 'episode'
      ? `${episodeLabel(item.number)} · ${item.title}`
      : item.year
        ? String(item.year)
        : null
  const duration = s.duration_seconds ?? 0
  const done = duration > 0 ? Math.min(1, s.position_seconds / duration) : 0
  return (
    <li className={styles.card}>
      <div className={styles.top}>
        <Poster item={item} />
        <div className={styles.what}>
          <Link to={itemLink(item)} className={styles.title}>
            {heading}
          </Link>
          {sub && <span className={styles.sub}>{sub}</span>}
          <span className={styles.who}>
            {s.user.name}
            {s.incognito && (
              <span className={styles.tag} title="Hidden from other users">
                Incognito
              </span>
            )}
          </span>
          <span className={styles.meta}>{s.client}</span>
          <span className={styles.meta}>
            {s.paused ? 'Paused' : 'Playing'} · {clock(s.position_seconds)}
            {duration > 0 && ` / ${clock(duration)}`}
          </span>
        </div>
      </div>
      <div
        className={styles.progress}
        role="progressbar"
        aria-label="Position"
        aria-valuemin={0}
        aria-valuemax={100}
        aria-valuenow={Math.round(done * 100)}
      >
        <div
          className={s.paused ? `${styles.bar} ${styles.pausedBar}` : styles.bar}
          style={{ width: `${done * 100}%` }}
        />
      </div>
      {s.detail && <StreamRows detail={s.detail} />}
    </li>
  )
}

/** One card per stream; admins also see how each one is sent. */
export function NowPlayingList({ streams }: { streams: NowPlayingStream[] }) {
  if (streams.length === 0) {
    return <p className={styles.empty}>Nothing is playing.</p>
  }
  return (
    <ul className={styles.list}>
      {streams.map((s) => (
        <StreamCard key={s.id} stream={s} />
      ))}
    </ul>
  )
}
