import { api, type EpisodeRef } from '../../api/client'
import { useApi } from '../../api/useApi'
import { Link } from '../../components/Link'
import { Failed, Loading } from '../../components/Status'
import { airDate, episodeLabel } from '../../lib/format'
import { useLiveEvents } from '../../lib/live'
import { itemPath, seasonPath } from '../../lib/router'
import { count } from '../libraries/roots'
import { ManageFrame, SectionCard } from './ui'
import ui from './ui.module.css'

/** Episodes listed per series before the rest are only counted. */
const SHOWN = 12

function EpisodeRow({ episode: e, path }: { episode: EpisodeRef; path: string }) {
  return (
    <li>
      <Link to={`${path}/${e.item_id}`} className={ui.listRow} style={{ textDecoration: 'none' }}>
        <span className={ui.mono}>{episodeLabel(e.number)}</span>
        <span className={ui.grow} style={{ color: 'var(--text)' }}>
          {e.title}
        </span>
        <span className={ui.muted}>{airDate(e.airs_at, e.airs_time_known)}</span>
      </Link>
    </li>
  )
}

/** Missing episodes that come before ones a series has. */
export function GapsPage() {
  const gaps = useApi('gaps', api.gaps)
  useLiveEvents(['file.added', 'file.missing', 'link.created', 'scan.finished'], gaps.reload, 1000)
  if (gaps.error) {
    return <Failed error={gaps.error} onRetry={gaps.reload} />
  }
  if (!gaps.data) {
    return <Loading />
  }
  const episodes = gaps.data.reduce((n, s) => n + s.episodes.length, 0)
  return (
    <ManageFrame
      title="Gaps"
      subtitle={
        gaps.data.length
          ? `${count(episodes, 'episode')} missing before ones you have, in ${gaps.data.length} series. Specials don’t count.`
          : 'Episodes missing before ones you have. Specials don’t count.'
      }
    >
      {gaps.data.length === 0 && <div className={ui.empty}>No series is missing episodes.</div>}
      {gaps.data.map((s) => {
        const path = itemPath('series', s.series_id, s.library_id)
        const season = s.episodes[0].number?.season
        const shown = s.episodes.slice(0, SHOWN)
        return (
          <SectionCard
            key={s.series_id}
            id={`gaps-${s.series_id}`}
            title={s.year ? `${s.title} (${s.year})` : s.title}
            description={`${count(s.episodes.length, 'episode')} missing`}
            aside={
              <Link
                to={season != null ? seasonPath(path, season) : path}
                className={`${ui.button} ${ui.small}`}
              >
                Open series
              </Link>
            }
          >
            <ul className={ui.rows}>
              {shown.map((e) => (
                <EpisodeRow key={e.item_id} episode={e} path={path} />
              ))}
            </ul>
            {s.episodes.length > shown.length && (
              <p className={ui.muted}>And {s.episodes.length - shown.length} more.</p>
            )}
          </SectionCard>
        )
      })}
    </ManageFrame>
  )
}
