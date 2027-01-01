import { useState } from 'react'
import {
  api,
  type AcquisitionGroupCounts,
  type ItemAcquisition,
  type Plugin,
} from '../../api/client'
import { useApi } from '../../api/useApi'
import { Badge } from '../../components/Badge'
import { FindButton } from '../../components/Find'
import { Link } from '../../components/Link'
import { FailureText, RetryButton } from '../../components/Retry'
import { Failed, Loading } from '../../components/Status'
import { groupLabel, groupState, searchers } from '../../lib/fetchers'
import { ago, episodeLabel, seriesTone } from '../../lib/format'
import { useLiveEvents } from '../../lib/live'
import { usePoll } from '../../lib/poll'
import { groupRetrier, retrier } from '../../lib/retry'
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

const GROUP_TONE = { progress: 'upcoming', failed: 'missing', done: 'ready' } as const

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
  const retryWith = retrier(plugins, a)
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
          <FailureText report={a} />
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
      {retryWith && (
        <RetryButton
          title={name}
          className={agenda.find}
          retry={() => api.fetcherRetry(item.item_id, retryWith.id)}
          onError={(e) => onError(e && `${name}: ${e}`)}
        />
      )}
      {group === 'failed' && item.kind !== 'series' && searchers(plugins).length > 0 && (
        <FindButton itemId={item.item_id} title={name} className={agenda.find} />
      )}
    </li>
  )
}

/** Several episodes from one download: one row, which opens to them. */
function GroupRow({
  group: g,
  items,
  plugins,
  onError,
}: {
  group: AcquisitionGroupCounts
  /** Those on this page. */
  items: ItemAcquisition[]
  plugins: Plugin[] | null
  onError: (message: string | null) => void
}) {
  const [open, setOpen] = useState(false)
  const [busy, setBusy] = useState(false)
  const plugin = plugins?.find((p) => p.source === g.source)
  const canCancel = plugin?.connected && plugin.about?.capabilities.fetcher?.cancel
  const state = groupState(g)
  const retryWith = state === 'failed' ? groupRetrier(plugins, g, items) : null
  const newest = Math.max(...items.map((i) => i.acquisition.updated_at))
  const cancel = async (id: number) => {
    setBusy(true)
    onError(null)
    try {
      await api.fetcherCancelGroup(id, g.id)
    } catch (e) {
      onError(`${g.title}: ${(e as Error).message}`)
    } finally {
      setBusy(false)
    }
  }
  return (
    <li className={agenda.pack}>
      <div className={agenda.entry}>
        <button
          type="button"
          className={agenda.row}
          aria-expanded={open}
          onClick={() => setOpen(!open)}
        >
          <span
            className={agenda.tile}
            style={{ background: seriesTone(items[0].series_title ?? items[0].title) }}
          >
            {g.total}
            <small>Episodes</small>
          </span>
          <span className={agenda.text}>
            <span className={agenda.title}>{g.title}</span>
            <span className={agenda.meta}>
              {items[0].acquisition.source_name ?? g.source} · {ago(newest)}
            </span>
          </span>
          <span className={agenda.badges}>
            <Badge badge={{ label: groupLabel(g), tone: GROUP_TONE[state] }} small />
          </span>
        </button>
        {state === 'progress' && plugin && canCancel && (
          <button
            type="button"
            className={agenda.find}
            aria-label={`Cancel ${g.title}`}
            disabled={busy}
            onClick={() => cancel(plugin.id)}
          >
            Cancel
          </button>
        )}
        {retryWith && (
          <RetryButton
            title={g.title}
            className={agenda.find}
            retry={() => api.fetcherRetryGroup(retryWith.id, g.id)}
            onError={(e) => onError(e && `${g.title}: ${e}`)}
          />
        )}
      </div>
      {open && (
        <ul className={agenda.list}>
          {items.map((i) => (
            <Row key={i.item_id} item={i} plugins={plugins} onError={onError} />
          ))}
        </ul>
      )}
    </li>
  )
}

/** A report by itself, or a group with those of its reports that are here. */
type Entry =
  | { key: string; item: ItemAcquisition }
  | { key: string; group: AcquisitionGroupCounts; items: ItemAcquisition[] }

function entriesOf(items: ItemAcquisition[], groups: AcquisitionGroupCounts[]): Entry[] {
  const packs = new Map<
    string,
    { key: string; group: AcquisitionGroupCounts; items: ItemAcquisition[] }
  >()
  const entries: Entry[] = []
  for (const item of items) {
    const { source, group } = item.acquisition
    const counts = group && groups.find((g) => g.source === source && g.id === group.id)
    if (!counts) {
      entries.push({ key: `${item.item_id}:${source}`, item })
      continue
    }
    const key = `group:${source}:${counts.id}`
    const pack = packs.get(key)
    if (pack) {
      pack.items.push(item)
    } else {
      const added = { key, group: counts, items: [item] }
      packs.set(key, added)
      entries.push(added)
    }
  }
  return entries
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
  const all = data ? entriesOf(data.items, data.groups) : []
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
          const entries = all.filter(
            (e) => ('group' in e ? groupState(e.group) : groupOf(e.item)) === key,
          )
          return (
            entries.length > 0 && (
              <section key={key} className={agenda.group} aria-label={title}>
                <h2 className={agenda.groupTitle}>{title}</h2>
                <ul className={agenda.list}>
                  {entries.map((e) =>
                    'group' in e ? (
                      <GroupRow
                        key={e.key}
                        group={e.group}
                        items={e.items}
                        plugins={plugins.data}
                        onError={setError}
                      />
                    ) : (
                      <Row key={e.key} item={e.item} plugins={plugins.data} onError={setError} />
                    ),
                  )}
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
