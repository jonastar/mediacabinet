import { useState } from 'react'
import { api, type ItemAcquisition, type Plugin } from '../../api/client'
import { useApi } from '../../api/useApi'
import { Badge } from '../../components/Badge'
import { FindButton } from '../../components/Find'
import { Link } from '../../components/Link'
import { Failed, Loading } from '../../components/Status'
import { searchers } from '../../lib/fetchers'
import { ago, episodeLabel, seriesTone } from '../../lib/format'
import { useLiveEvents } from '../../lib/live'
import { usePoll } from '../../lib/poll'
import { episodePath, itemPath } from '../../lib/router'
import { acquisitionLabel, type Badge as BadgeValue } from '../../lib/wording'
import agenda from '../Agenda.module.css'
import { ManageFrame } from './ui'
import ui from './ui.module.css'

const PAGE = 100
/** Reports go stale without an event. */
const POLL_MS = 60_000

type Group = 'progress' | 'failed' | 'done'

const GROUPS: { key: Group; title: string }[] = [
  { key: 'progress', title: 'In progress' },
  { key: 'failed', title: 'Failed' },
  { key: 'done', title: 'Done in the last day' },
]

function groupOf({ acquisition: a }: ItemAcquisition): Group {
  if (a.state === 'complete') {
    return 'done'
  }
  return a.state === 'failed' || a.stale ? 'failed' : 'progress'
}

function badge(i: ItemAcquisition): BadgeValue {
  const a = i.acquisition
  switch (groupOf(i)) {
    case 'done':
      return { label: acquisitionLabel(a), tone: 'ready' }
    case 'failed':
      return {
        label: a.state === 'failed' ? acquisitionLabel(a) : 'Stopped reporting',
        tone: 'missing',
      }
    default:
      return { label: acquisitionLabel(a), tone: 'upcoming' }
  }
}

function pageOf(i: ItemAcquisition) {
  return i.kind === 'episode' && i.series_id
    ? episodePath(i.series_id, i.item_id, i.library_id)
    : itemPath(i.item_id, i.library_id)
}

function Row({
  item,
  plugins,
  onError,
}: {
  item: ItemAcquisition
  plugins: Plugin[] | null
  onError: (message: string | null) => void
}) {
  const [busy, setBusy] = useState(false)
  const { acquisition: a } = item
  const group = groupOf(item)
  const name = item.series_title
    ? `${item.series_title} ${episodeLabel(item.number)}`.trim()
    : item.title
  const plugin = plugins?.find((p) => p.source === a.source)
  const canCancel = plugin?.connected && plugin.about?.capabilities.fetcher?.cancel
  const cancel = async (id: number) => {
    setBusy(true)
    onError(null)
    try {
      await api.fetcherCancel(item.item_id, id)
    } catch (e) {
      onError(`${name}: ${(e as Error).message}`)
    } finally {
      setBusy(false)
    }
  }
  return (
    <li className={agenda.entry}>
      <Link to={pageOf(item)} className={agenda.row}>
        <span
          className={agenda.tile}
          style={{ background: seriesTone(item.series_title ?? item.title) }}
        >
          {item.kind === 'episode' ? (
            episodeLabel(item.number)
          ) : (
            <small>{item.kind === 'movie' ? 'Movie' : 'Series'}</small>
          )}
        </span>
        <span className={agenda.text}>
          <span className={agenda.title}>{item.title}</span>
          {item.series_title && <span className={agenda.meta}>{item.series_title}</span>}
          <span className={agenda.meta}>
            {a.source_name ?? a.source} · {ago(a.updated_at)}
          </span>
        </span>
        <span className={agenda.badges}>
          <Badge badge={badge(item)} small />
        </span>
      </Link>
      {group === 'progress' && plugin && canCancel && (
        <button
          type="button"
          className={agenda.find}
          aria-label={`Cancel ${name}`}
          disabled={busy}
          onClick={() => cancel(plugin.id)}
        >
          Cancel
        </button>
      )}
      {group === 'failed' && item.kind !== 'series' && searchers(plugins).length > 0 && (
        <FindButton itemId={item.item_id} title={name} className={agenda.find} />
      )}
    </li>
  )
}

/** Everything plugins and other tools say they're getting, wanted or not. */
export function IncomingPage() {
  const [shown, setShown] = useState(PAGE)
  const [error, setError] = useState<string | null>(null)
  const page = useApi(`acquisitions:${shown}`, () => api.acquisitions(shown))
  const plugins = useApi('plugins', api.plugins)
  useLiveEvents(['acquisition.changed'], page.reload)
  usePoll(() => Promise.all([page.reload(), plugins.reload()]), POLL_MS)

  if (page.error && !page.data) {
    return <Failed error={page.error} onRetry={page.reload} />
  }
  const data = page.data
  return (
    <ManageFrame title="Incoming">
      {error && (
        <p className={ui.error} role="alert">
          {error}
        </p>
      )}
      {!data && <Loading />}
      {data && data.items.length === 0 && (
        <div className={agenda.empty}>Nothing is on its way.</div>
      )}
      {data &&
        GROUPS.map(({ key, title }) => {
          const items = data.items.filter((i) => groupOf(i) === key)
          return (
            items.length > 0 && (
              <section key={key} className={agenda.group} aria-label={title}>
                <h2 className={agenda.groupTitle}>{title}</h2>
                <ul className={agenda.list}>
                  {items.map((i) => (
                    <Row
                      key={`${i.item_id}:${i.acquisition.source}`}
                      item={i}
                      plugins={plugins.data}
                      onError={setError}
                    />
                  ))}
                </ul>
              </section>
            )
          )
        })}
      {data && data.total > data.items.length && (
        <button type="button" className={agenda.more} onClick={() => setShown(shown + PAGE)}>
          Show more ({data.total - data.items.length} left)
        </button>
      )}
    </ManageFrame>
  )
}
