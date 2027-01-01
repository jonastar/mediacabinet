import { useState } from 'react'
import { api, type AcquisitionState, type WantedItem, type WantedQuery } from '../api/client'
import { useApi } from '../api/useApi'
import { Badge } from '../components/Badge'
import { FindButton } from '../components/Find'
import { Link } from '../components/Link'
import { FailureText } from '../components/Retry'
import { Segmented } from '../components/Segmented'
import { Failed, Loading } from '../components/Status'
import { airDate, ago, episodeLabel, resolution, seriesTone } from '../lib/format'
import { acquisitionLabel, liveAcquisition, type Badge as BadgeValue } from '../lib/wording'
import { useCanFind } from '../lib/fetchers'
import { useLiveEvents } from '../lib/live'
import { itemPath } from '../lib/router'
import { ManageFrame } from './manage/ui'
import styles from './Agenda.module.css'

type Reason = 'all' | 'requested' | NonNullable<WantedQuery['reason']>
const PAGE = 100

const REASON_BADGE: Record<string, BadgeValue> = {
  offline: { label: 'offline', tone: 'missing' },
  absent: { label: 'absent', tone: 'neutral' },
  upgrade: { label: 'upgrade', tone: 'upcoming' },
}

function statusBadge(i: WantedItem): BadgeValue | null {
  const a = liveAcquisition(i)
  if (!a) {
    return null
  }
  return {
    label: `${a.source_name ?? a.source} · ${acquisitionLabel(a)}`,
    tone: a.state === 'failed' ? 'missing' : 'upcoming',
  }
}

const IN_PROGRESS: AcquisitionState[] = ['queued', 'active', 'importing']

/** A tool is working on it: queued, downloading or importing, and not stale. */
function fetching(i: WantedItem) {
  return i.acquisitions.some((a) => !a.stale && IN_PROGRESS.includes(a.state))
}

function quality(i: WantedItem) {
  if (i.reason === 'upgrade') {
    return `${resolution(i.best_height) ?? 'unknown'} → ${resolution(i.cutoff_height) ?? '?'}${i.quality_profile ? ` (${i.quality_profile})` : ''}`
  }
  return i.quality_profile ? `target ${i.quality_profile}` : 'any quality'
}

/** Consecutive items of the same series or movie, keeping the list's order. */
function groups(items: WantedItem[]) {
  const out: { key: string; title: string; link: string; items: WantedItem[] }[] = []
  for (const i of items) {
    const key = i.series_id ? `s${i.series_id}` : `m${i.item_id}`
    const last = out[out.length - 1]
    if (last?.key === key) {
      last.items.push(i)
    } else {
      out.push({
        key,
        title: i.series_title ?? i.title,
        link: itemPath(i.series_id ?? i.item_id, i.library_id),
        items: [i],
      })
    }
  }
  return out
}

export function WantedPage() {
  const [reason, setReason] = useState<Reason>('all')
  const [shown, setShown] = useState(PAGE)
  const [hideFetching, setHideFetching] = useState(false)
  const query = {
    reason: reason === 'all' || reason === 'requested' ? undefined : reason,
    in_progress: hideFetching ? false : undefined,
    limit: shown,
  }
  const canFind = useCanFind()
  const page = useApi(`wanted:${reason}:${hideFetching}:${shown}`, () => api.wanted(query))
  useLiveEvents(['item.wanted', 'item.unwanted', 'acquisition.changed'], page.reload)

  if (page.error) {
    return <Failed error={page.error} onRetry={page.reload} />
  }
  const data = page.data
  const inProgress = data?.items.filter(fetching).length ?? 0

  return (
    <ManageFrame
      title="Wanted"
      subtitle={
        data &&
        `${data.total} ${data.total === 1 ? 'item' : 'items'}${inProgress ? ` · ${inProgress} in progress` : ''}`
      }
      actions={
        <>
          <label className={styles.toggle}>
            <input
              type="checkbox"
              checked={hideFetching}
              onChange={(e) => {
                setHideFetching(e.target.checked)
                setShown(PAGE)
              }}
            />
            Hide in progress
          </label>
          <Segmented
            label="Reason"
            variant="pills"
            value={reason}
            onChange={(r) => {
              setReason(r)
              setShown(PAGE)
            }}
            options={[
              { value: 'all', label: 'All' },
              { value: 'absent', label: 'Absent' },
              { value: 'offline', label: 'Offline' },
              { value: 'upgrade', label: 'Upgrades' },
              // TODO: filter by approved requests.
              {
                value: 'requested',
                label: 'Requested',
                disabled: true,
                title: 'Filtering by requests isn’t built yet',
              },
            ]}
          />
        </>
      }
    >
      {!data && <Loading />}
      {data && data.items.length === 0 && (
        <div className={styles.empty}>
          Nothing wanted. Monitor a series or movie to have its missing episodes show up here.
        </div>
      )}
      {data &&
        groups(data.items).map((g) => (
          <section key={g.key} className={styles.group} aria-label={g.title}>
            <h2 className={styles.groupTitle}>
              <Link to={g.link}>{g.title}</Link>
            </h2>
            <ul className={styles.list}>
              {g.items.map((i) => {
                const status = statusBadge(i)
                return (
                  <li key={i.item_id} className={styles.entry}>
                    <Link to={g.link} className={styles.row}>
                      <span className={styles.tile} style={{ background: seriesTone(g.title) }}>
                        {i.kind === 'movie' ? <small>Movie</small> : episodeLabel(i.number)}
                      </span>
                      <span className={styles.text}>
                        <span className={styles.title}>{i.title}</span>
                        <span className={styles.meta}>{airDate(i.airs_at, i.airs_time_known)}</span>
                        <span className={styles.tech}>
                          {quality(i)}
                          {i.acquisitions.some((a) => a.stale) && !status
                            ? ` · last report ${ago(i.acquisitions[0].updated_at)} (stale)`
                            : ''}
                        </span>
                        <FailureText report={liveAcquisition(i)} />
                      </span>
                      <span className={styles.badges}>
                        {status && <Badge badge={status} small />}
                        <Badge badge={REASON_BADGE[i.reason]} small />
                      </span>
                    </Link>
                    {canFind && (
                      <FindButton
                        itemId={i.item_id}
                        title={
                          i.series_title ? `${i.series_title} ${episodeLabel(i.number)}` : i.title
                        }
                        className={styles.find}
                      />
                    )}
                  </li>
                )
              })}
            </ul>
          </section>
        ))}
      {data && data.total > data.items.length && (
        <button type="button" className={styles.more} onClick={() => setShown(shown + PAGE)}>
          Show more ({data.total - data.items.length} left)
        </button>
      )}
    </ManageFrame>
  )
}
