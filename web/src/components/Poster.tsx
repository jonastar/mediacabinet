import { artworkUrl, type MovieSummary, type SeriesSummary } from '../api/client'
import { CoverImage } from './Artwork'
import { seriesTone } from '../lib/format'
import {
  moviePosterLine,
  seriesIsEmpty,
  seriesPosterBadge,
  seriesPosterLine,
} from '../core/wording'
import type { Mode } from '../lib/prefs'
import { itemPath } from '../lib/router'
import { stateOf } from '../lib/wording'
import { Link } from './Link'
import styles from './Poster.module.css'

/** The picture's box: grey until the title has something to watch. */
function art(title: string, empty: boolean) {
  if (empty) {
    return { className: `${styles.art} ${styles.empty}` }
  }
  return { className: styles.art, style: { background: seriesTone(title) } }
}

export function Poster({ series: s, mode }: { series: SeriesSummary; mode: Mode }) {
  const c = s.counts
  const badge = seriesPosterBadge(s)
  const line =
    mode === 'manage'
      ? `${c.present} of ${c.total}${c.offline ? ` · ${c.offline} offline` : ''}`
      : seriesPosterLine(s)
  const width = (n: number) => `${c.total ? (n / c.total) * 100 : 0}%`
  return (
    <Link to={itemPath(s.id, s.library_id)} className={styles.poster}>
      <div {...art(s.title, seriesIsEmpty(s))}>
        <CoverImage src={artworkUrl(s, 'poster')} alt={s.title} />
        {badge && <span className={styles.badge}>{badge}</span>}
        {!s.artwork.includes('poster') && <span className={styles.title}>{s.title}</span>}
      </div>
      {mode === 'manage' && (
        <div className={styles.bar} aria-hidden="true">
          <div style={{ width: width(c.present), background: 'var(--state-available)' }} />
          <div style={{ width: width(c.offline), background: 'var(--state-missing)' }} />
        </div>
      )}
      <span className={styles.line}>{line}</span>
    </Link>
  )
}

export function MoviePoster({ movie: m, mode }: { movie: MovieSummary; mode: Mode }) {
  const line =
    mode === 'manage'
      ? [stateOf(m), m.versions > 1 ? `${m.versions} versions` : null].filter(Boolean).join(' · ')
      : moviePosterLine(m)
  const available = m.presence === 'present'
  return (
    <Link to={itemPath(m.id, m.library_id)} className={styles.poster}>
      <div {...art(m.title, m.presence === 'absent')}>
        <CoverImage src={artworkUrl(m, 'poster') ?? artworkUrl(m, 'thumbnail')} alt={m.title} />
        {m.watch?.played && <span className={styles.badge}>Watched</span>}
        {!m.artwork.includes('poster') && <span className={styles.title}>{m.title}</span>}
      </div>
      {mode === 'manage' && (
        <div className={styles.bar} aria-hidden="true">
          <div
            style={{
              width: '100%',
              background: available
                ? 'var(--state-available)'
                : m.presence === 'offline'
                  ? 'var(--state-missing)'
                  : 'transparent',
            }}
          />
        </div>
      )}
      <span className={styles.line}>{line || '\u00a0'}</span>
    </Link>
  )
}
