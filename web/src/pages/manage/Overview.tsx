import { useState } from 'react'
import { api, type Library, type LibraryStats, type WatchStats } from '../../api/client'
import { useApi } from '../../api/useApi'
import { Link } from '../../components/Link'
import { Failed, Loading } from '../../components/Status'
import { LOCALE } from '../../core/locale'
import { ago, bytes, totalRuntime } from '../../lib/format'
import { useLiveEvents } from '../../lib/live'
import { count, filesOf, kindLabel, lastScan, libraryStatus } from '../libraries/roots'
import { useLibraries } from '../libraries/useLibraries'
import { entries } from '../review/entries'
import { groupTasks } from './taskGroups'
import { TaskGroupRow } from './TasksPage'
import tasks from './Tasks.module.css'
import { ManageFrame } from './ui'
import ui from './ui.module.css'
import { useCounts } from './useCounts'
import styles from './Overview.module.css'

const WATCH_DAYS = 30

/** What changes the libraries' stats. */
const STATS_EVENTS = [
  'file.added',
  'file.missing',
  'file.restored',
  'link.created',
  'library.added',
  'library.removed',
  'root.removed',
  'scan.finished',
]

interface Card {
  to: string
  value: number
  color?: string
  label: string
  note: string
  /** In place of `note` when there's nothing. */
  none: string
}

function CountCard({ card: c }: { card: Card }) {
  const note = c.value > 0 ? c.note : c.none
  const body = (
    <>
      <span className={styles.value} style={c.value > 0 ? { color: c.color } : undefined}>
        {c.value.toLocaleString(LOCALE)}
      </span>
      <span className={styles.about}>
        <span className={styles.label}>{c.label}</span>
        {note && (
          <span className={styles.note} title={note}>
            {note}
          </span>
        )}
      </span>
    </>
  )
  if (c.value === 0) {
    return <div className={`${styles.card} ${styles.none}`}>{body}</div>
  }
  return (
    <Link to={c.to} className={styles.card}>
      {body}
    </Link>
  )
}

function cards(counts: ReturnType<typeof useCounts>): Card[] {
  const a = counts.attention
  const first = counts.queue ? entries(counts.queue).find((e) => e.kind !== 'group') : undefined
  return [
    {
      // TODO: the pending requests, once requests are built.
      to: '/manage/requests',
      value: 0,
      color: 'var(--accent-hover)',
      label: 'Requests',
      note: '',
      none: 'Requests aren’t built yet',
    },
    {
      to: '/manage/flagged',
      value: a?.flagged ?? 0,
      color: 'var(--state-missing-text)',
      label: 'Flagged by users',
      note: '',
      none: 'Nothing reported',
    },
    {
      to: '/manage/review',
      value: counts.review,
      color: 'var(--state-attention)',
      label: 'Matches to review',
      note: first ? `Next: ${first.label}, ${first.chip.toLowerCase()}` : '',
      none: 'Every file is matched',
    },
    {
      to: '/manage/gaps',
      value: a?.gap_series ?? 0,
      label: 'Gaps',
      note: `${count(a?.gaps ?? 0, 'episode')} missing in ${a?.gap_series ?? 0} series`,
      none: 'No series is missing episodes',
    },
    {
      to: '/manage/missing',
      value: a?.missing_files ?? 0,
      color: 'var(--state-missing-text)',
      label: 'Files missing',
      note: a?.offline_roots.length
        ? `${count(a.offline_roots.length, 'folder')} offline · nothing removed`
        : 'Not found on the last scan',
      none: 'All files found on the last scan',
    },
    {
      to: '/manage/wanted',
      value: counts.wanted,
      label: 'Wanted',
      note:
        [
          a?.in_progress
            ? `${a.in_progress} in progress via ${a.in_progress_sources.join(', ')}`
            : '',
          a?.failed ? `${a.failed} failed` : '',
        ]
          .filter(Boolean)
          .join(' · ') || 'Monitored and not in the library',
      none: 'Nothing monitored is missing',
    },
  ]
}

function Figures({ figures }: { figures: { label: string; value: string }[] }) {
  return (
    <dl className={styles.totals}>
      {figures.map((f) => (
        <div key={f.label}>
          <dt>{f.label}</dt>
          <dd>{f.value}</dd>
        </div>
      ))}
    </dl>
  )
}

/** What all libraries hold together. Kinds there are none of are left out. */
function Totals({ libraries, stats }: { libraries: Library[]; stats: LibraryStats[] }) {
  const folders = new Set(libraries.filter((l) => l.kind === 'folders').map((l) => l.id))
  const sum = (of: (s: LibraryStats) => number) => stats.reduce((n, s) => n + of(s), 0)
  const counts = [
    { label: 'Series', value: sum((s) => s.series) },
    { label: 'Episodes', value: sum((s) => s.episodes) },
    { label: 'Movies', value: sum((s) => (folders.has(s.library_id) ? 0 : s.movies)) },
    { label: 'Videos', value: sum((s) => (folders.has(s.library_id) ? s.movies : 0)) },
  ].filter((c) => c.value > 0)
  const size = sum((s) => s.size)
  if (size === 0) {
    return null
  }
  const all = [
    ...counts.map((c) => ({ label: c.label, value: c.value.toLocaleString(LOCALE) })),
    { label: 'Total runtime', value: totalRuntime(sum((s) => s.runtime_seconds)) },
    { label: 'Total size', value: bytes(size) },
  ]
  return <Figures figures={all} />
}

/** How much everyone watched lately. */
function Watching({ stats }: { stats: WatchStats }) {
  if (stats.users === 0) {
    return <div className={ui.empty}>Nobody has watched anything.</div>
  }
  return (
    <Figures
      figures={[
        { label: 'Active users', value: stats.users.toLocaleString(LOCALE) },
        { label: 'Watch time', value: totalRuntime(stats.watched_seconds) },
        { label: 'Series and movies watched', value: stats.titles.toLocaleString(LOCALE) },
      ]}
    />
  )
}

function LibraryRow({ library, review, size }: { library: Library; review: number; size: number }) {
  const status = libraryStatus(library)
  const readOnly = library.roots.length > 0 && library.roots.every((r) => r.read_only)
  return (
    <Link to={`/manage/libraries/${library.id}`} className={styles.library}>
      <span className={styles.name}>
        <b>{library.name}</b>
        <span className={styles.note}>
          {kindLabel(library)} · {count(library.roots.length, 'folder')}
          {readOnly && ' · read-only'}
        </span>
      </span>
      <span className={styles.note}>
        {count(filesOf(library), 'file')}
        {size > 0 && ` · ${bytes(size)}`}
        {review > 0 && ` · ${review} to review`}
      </span>
      <span className={`${ui.status} ${ui[status.tone]}`}>
        <span className={ui.dot} aria-hidden="true" />
        {status.text}
      </span>
      <span className={styles.chevron} aria-hidden="true">
        ›
      </span>
    </Link>
  )
}

/** The Manage landing page: what needs an admin, each count leading to where it's dealt with. */
export function Overview() {
  const counts = useCounts()
  const libraries = useLibraries()
  const stats = useApi('library-stats', api.libraryStats)
  useLiveEvents(STATS_EVENTS, stats.reload, 1000)
  const watching = useApi('watch-stats', () => api.watchStats(WATCH_DAYS))
  const recent = useApi('tasks:recent', () => api.tasks({ limit: 30 }))
  const [notice, setNotice] = useState<{ text: string; error?: boolean } | null>(null)

  const error = counts.error ?? libraries.error
  if (error) {
    return (
      <Failed
        error={error}
        onRetry={() => {
          counts.reload()
          libraries.reload()
        }}
      />
    )
  }
  if (!counts.attention || !counts.queue || !libraries.data) {
    return <Loading />
  }
  const all = libraries.data
  const sizes = new Map(stats.data?.map((s) => [s.library_id, s.size]))
  const scanned = all.map(lastScan).reduce((a, b) => Math.max(a, b), 0)
  const queue = counts.queue
  const reviewIn = (l: Library) => {
    const roots = new Set(l.roots.map((r) => r.id))
    return (
      [...queue.folders, ...queue.files, ...queue.unmatched].filter((x) => roots.has(x.root_id))
        .length + queue.inbox.filter((x) => x.library_id === l.id).length
    )
  }
  const groups = groupTasks(recent.data?.finished ?? []).slice(0, 3)

  const scan = async () => {
    try {
      const { requested } = await api.runTasks('scan')
      setNotice({ text: `Scanning ${count(requested, 'folder')}.` })
      libraries.reload()
    } catch (e) {
      setNotice({ text: (e as Error).message, error: true })
    }
  }

  return (
    <ManageFrame
      title="Overview"
      subtitle={[
        count(all.length, 'library', 'libraries'),
        count(
          all.reduce((n, l) => n + filesOf(l), 0),
          'file',
        ),
        scanned ? `last scan ${ago(scanned)}` : 'not scanned yet',
      ].join(' · ')}
      actions={
        <button
          type="button"
          className={ui.button}
          disabled={!all.some((l) => l.roots.length > 0)}
          onClick={scan}
        >
          Scan all libraries
        </button>
      }
    >
      {notice && (
        <p className={notice.error ? ui.error : ui.muted} role={notice.error ? 'alert' : 'status'}>
          {notice.text} {!notice.error && <Link to="/manage/tasks">See how it’s going</Link>}
        </p>
      )}
      <section aria-labelledby="overview-attention" className={ui.section}>
        <h2 id="overview-attention">Needs attention</h2>
        <div className={styles.cards}>
          {cards(counts).map((c) => (
            <CountCard key={c.label} card={c} />
          ))}
        </div>
      </section>

      {watching.data && (
        <section aria-labelledby="overview-watching" className={ui.section}>
          <h2 id="overview-watching">Last {WATCH_DAYS} days</h2>
          <Watching stats={watching.data} />
        </section>
      )}

      <section aria-labelledby="overview-libraries" className={ui.section}>
        <h2 id="overview-libraries">Libraries</h2>
        {stats.data && <Totals libraries={all} stats={stats.data} />}
        {all.length > 0 ? (
          <ul className={ui.rows}>
            {all.map((l) => (
              <li key={l.id}>
                <LibraryRow library={l} review={reviewIn(l)} size={sizes.get(l.id) ?? 0} />
              </li>
            ))}
          </ul>
        ) : (
          <div className={ui.empty}>
            No libraries yet. <Link to="/manage/libraries/new">Make the first one</Link>
          </div>
        )}
      </section>

      <section aria-labelledby="overview-tasks" className={ui.section}>
        <div className={ui.sectionHead}>
          <h2 id="overview-tasks">Recent tasks</h2>
          <Link to="/manage/tasks" className={ui.textButton}>
            All tasks
          </Link>
        </div>
        {groups.length > 0 ? (
          <ul className={tasks.list}>
            {groups.map((g) => (
              <TaskGroupRow key={g[0].id} group={g} />
            ))}
          </ul>
        ) : (
          <div className={ui.empty}>Nothing has run yet.</div>
        )}
      </section>
    </ManageFrame>
  )
}
