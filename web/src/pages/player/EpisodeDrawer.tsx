import { useState, type MouseEvent } from 'react'
import { api, artworkUrl, type Episode } from '../../api/client'
import { useApi } from '../../api/useApi'
import { Link } from '../../components/Link'
import { episodeLabel, seasonName, seasonOf } from '../../core/episode'
import { runtime } from '../../lib/format'
import { navigate } from '../../lib/router'
import { episodeBadge } from '../../lib/wording'
import { ChevronRight } from './icons'
import styles from './Player.module.css'

const minutesLeft = (seconds: number) => `${Math.max(1, Math.round(seconds / 60))} min left`

/** What to say under an episode: playing, how far in, or its state. */
function stateLine(e: Episode, current: boolean, position: number, upNext: boolean): string {
  const length = e.runtime_seconds ?? 0
  if (current) {
    return length > position ? `Playing · ${minutesLeft(length - position)}` : 'Playing'
  }
  const at = e.watch?.position_seconds ?? 0
  if (e.availability === 'available' && !e.watch?.played && at > 0 && length > at) {
    return minutesLeft(length - at)
  }
  return episodeBadge(e, 'watch', upNext).label
}

/**
 * The series' episodes, by season, beside the video. Picking one plays it in
 * place of this one.
 */
export function EpisodeDrawer({
  seriesId,
  seriesTitle,
  currentId,
  position,
  open,
  onClose,
}: {
  seriesId: number
  seriesTitle: string
  currentId: number
  /** Where the current episode is, in seconds. */
  position: number
  open: boolean
  onClose: () => void
}) {
  // In the ordering the user picked for the series, as on its page.
  const list = useApi(`episodes:${seriesId}:`, () => api.episodes(seriesId))
  const entries = list.data?.entries ?? []
  const upNext = list.data?.up_next ?? null
  const current = entries.find((e) => e.item_id === currentId)
  const seasons = [...new Set(entries.map((e) => seasonOf(e.number)))]
  const [picked, setPicked] = useState<number | null | undefined>(undefined)
  const season = picked !== undefined ? picked : current ? seasonOf(current.number) : seasons[0]
  const shown = entries.filter((e) => seasonOf(e.number) === season)

  const play = (e: MouseEvent<HTMLAnchorElement>, to: string) => {
    if (e.button !== 0 || e.metaKey || e.ctrlKey || e.shiftKey || e.altKey) {
      return
    }
    // Back from the next episode still goes to the series.
    e.preventDefault()
    navigate(to, { replace: true })
  }

  return (
    <aside className={styles.drawer} aria-label="Episodes" aria-hidden={!open} inert={!open}>
      <div className={styles.drawerHead}>
        <div>
          <b>Episodes</b>
          <small>{seriesTitle}</small>
        </div>
        <button
          type="button"
          className={`${styles.icon} ${styles.glass}`}
          aria-label="Hide episodes"
          onClick={onClose}
        >
          <ChevronRight />
        </button>
      </div>
      {seasons.length > 1 && (
        <div className={styles.seasons} role="tablist" aria-label="Season">
          {seasons.map((s) => (
            <button
              key={s ?? 'none'}
              type="button"
              role="tab"
              aria-selected={s === season}
              onClick={() => setPicked(s)}
            >
              {s === null ? 'Other' : seasonName(s)}
            </button>
          ))}
        </div>
      )}
      <div className={styles.episodes}>
        {list.error && <p className={styles.menuNote}>Couldn’t load the episodes.</p>}
        {shown.map((e) => {
          const index = entries.indexOf(e)
          const isCurrent = e.item_id === currentId
          const length = e.runtime_seconds ?? 0
          const at = isCurrent ? position : e.watch?.played ? 0 : (e.watch?.position_seconds ?? 0)
          const progress = length > 0 ? Math.min(100, (at / length) * 100) : 0
          const still = artworkUrl({ id: e.item_id, artwork: e.artwork }, 'still')
          const minutes = runtime(e.runtime_seconds)
          const body = (
            <>
              <div
                className={styles.epThumb}
                style={still ? { backgroundImage: `url('${still}')` } : undefined}
              >
                {progress > 0 && <i style={{ width: `${progress}%` }} />}
                {isCurrent && <em>NOW</em>}
              </div>
              <div className={styles.epMeta}>
                <div className={styles.epCode}>
                  {episodeLabel(e.number)}
                  {minutes && ` · ${minutes}`}
                </div>
                <div className={styles.epTitle}>{e.title}</div>
                <div className={styles.epState}>
                  {stateLine(e, isCurrent, position, index === upNext)}
                </div>
              </div>
            </>
          )
          if (e.availability !== 'available' || isCurrent) {
            return (
              <div
                key={e.item_id}
                className={styles.episode}
                data-current={isCurrent || undefined}
                data-unavailable={e.availability !== 'available' || undefined}
                aria-current={isCurrent || undefined}
              >
                {body}
              </div>
            )
          }
          const to = `/play/${e.item_id}`
          return (
            <Link key={e.item_id} to={to} className={styles.episode} onClick={(ev) => play(ev, to)}>
              {body}
            </Link>
          )
        })}
      </div>
    </aside>
  )
}
