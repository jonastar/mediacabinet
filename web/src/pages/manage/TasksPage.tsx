import { useEffect, useState } from 'react'
import { api, ApiError, type Schedule, type TaskPage, type TaskSummary } from '../../api/client'
import { useApi } from '../../api/useApi'
import { Link } from '../../components/Link'
import { Progress } from '../../components/Progress'
import { Failed, Loading } from '../../components/Status'
import { ago, dayTimeLabel, shortDay } from '../../lib/format'
import { groupBy } from '../../lib/groupBy'
import { useQueryParam } from '../../lib/router'
import { NotFoundPage } from '../NotFoundPage'
import { groupScope, groupTasks, taskScope, worst } from './taskGroups'
import { ManageFrame, SubTabs } from './ui'
import ui from './ui.module.css'
import styles from './Tasks.module.css'
import { LOCALE } from '../../core/locale'

const KINDS: Record<string, string> = {
  scan: 'Scan',
  metadata_refresh: 'Metadata refresh',
  thumbnails: 'Thumbnails',
  artwork: 'Artwork downloads',
  inbox: 'Inbox imports',
  transcode_benchmark: 'Transcoding test',
}

const STATES: Record<string, string> = {
  queued: 'Queued',
  running: 'Running',
  ok: 'Finished',
  failed: 'Failed',
  cancelled: 'Cancelled',
}

const TRIGGERS: Record<string, string> = {
  added: 'Automatic',
  manual: 'By hand',
  scheduled: 'Schedule',
  watch: 'Folder watch',
}

const PAGE = 50
/** Quick while something's happening; otherwise just enough to notice new tasks. */
const BUSY_POLL = 1000
// Short enough that a task lasting seconds still shows as running.
const IDLE_POLL = 3000

function usePoll(reload: () => void, busy: boolean) {
  useEffect(() => {
    const timer = window.setInterval(reload, busy ? BUSY_POLL : IDLE_POLL)
    return () => window.clearInterval(timer)
  }, [reload, busy])
}

function scopeLabel(t: TaskSummary) {
  return taskScope(t)
}

function took(seconds: number) {
  if (seconds < 60) {
    return `${seconds} s`
  }
  const minutes = Math.floor(seconds / 60)
  if (minutes < 60) {
    return `${minutes} min ${seconds % 60} s`
  }
  return `${Math.floor(minutes / 60)} h ${minutes % 60} min`
}

function duration(t: TaskSummary, now = Date.now() / 1000) {
  if (!t.started_at) {
    return null
  }
  return took(Math.max(0, Math.round((t.finished_at ?? now) - t.started_at)))
}

/** A finished task with a problem says Finished, but shouldn't look like all went well. */
function stateTone(t: TaskSummary) {
  if (t.state === 'ok' && t.error) {
    return 'problem'
  }
  return t.state
}

function StateBadge({ task }: { task: TaskSummary }) {
  return (
    <span className={`${styles.badge} ${styles[stateTone(task)]}`}>
      {stateTone(task) === 'problem' ? 'With problems' : (STATES[task.state] ?? task.state)}
    </span>
  )
}

function progressText(t: TaskSummary) {
  const p = t.progress
  if (t.state === 'queued') {
    return 'Waiting for its turn'
  }
  if (!p) {
    return null
  }
  const count =
    p.total > 0 ? `${p.done.toLocaleString(LOCALE)} of ${p.total.toLocaleString(LOCALE)}` : null
  return [p.cancelling ? 'stopping' : p.phase, count].filter(Boolean).join(' · ')
}

function TaskRow({ task: t }: { task: TaskSummary }) {
  const p = t.progress
  const detail = progressText(t) ?? (t.error || null)
  return (
    <li>
      <Link to={`/manage/tasks/${t.id}`} className={styles.row}>
        <span className={styles.rowMain}>
          <span className={styles.rowTitle}>
            <StateBadge task={t} />
            <strong>{KINDS[t.kind] ?? t.kind}</strong>
            <span className={styles.scope}>{scopeLabel(t)}</span>
          </span>
          {detail && <span className={styles.detail}>{detail}</span>}
        </span>
        <span className={styles.when}>
          {TRIGGERS[t.trigger] ?? t.trigger} ·{' '}
          {ago(t.finished_at ?? t.started_at ?? t.requested_at)}
          {duration(t) && ` · ${duration(t)}`}
        </span>
        {t.state === 'running' && p && p.total > 0 && (
          <span className={styles.bar}>
            <Progress value={p.done / p.total} />
          </span>
        )}
      </Link>
    </li>
  )
}

/** One run, or several that started together, opening to each. */
export function TaskGroupRow({ group }: { group: TaskSummary[] }) {
  if (group.length === 1) {
    return <TaskRow task={group[0]} />
  }
  const t = worst(group)
  const seconds = Math.max(
    0,
    Math.max(...group.map((x) => x.finished_at ?? 0)) -
      Math.min(...group.map((x) => x.started_at ?? x.requested_at)),
  )
  return (
    <li>
      <details className={styles.group}>
        <summary className={styles.row}>
          <span className={styles.rowMain}>
            <span className={styles.rowTitle}>
              <StateBadge task={t} />
              <strong>{KINDS[t.kind] ?? t.kind}</strong>
              <span className={styles.scope}>{groupScope(group)}</span>
              <span className={styles.chevron} aria-hidden="true">
                ›
              </span>
            </span>
            {t.error && <span className={styles.detail}>{t.error}</span>}
          </span>
          <span className={styles.when}>
            {TRIGGERS[t.trigger] ?? t.trigger} ·{' '}
            {ago(group[0].finished_at ?? group[0].requested_at)} · {took(seconds)}
          </span>
        </summary>
        <ul className={styles.list}>
          {group.map((x) => (
            <TaskRow key={x.id} task={x} />
          ))}
        </ul>
      </details>
    </li>
  )
}

const dayOf = (t: TaskSummary) => new Date((t.finished_at ?? t.requested_at) * 1000).toDateString()

function dayLabel(day: string) {
  const start = new Date(new Date().toDateString()).getTime()
  const days = Math.round((start - new Date(day).getTime()) / 86_400_000)
  if (days === 0) {
    return 'Today'
  }
  return days === 1 ? 'Yesterday' : shortDay(new Date(day).getTime() / 1000)
}

function History({
  tasks,
  kind,
  setKind,
  state,
  setState,
  onMore,
}: {
  tasks: TaskPage
  kind: string
  setKind: (kind: string) => void
  state: string
  setState: (state: string) => void
  onMore: () => void
}) {
  const days = groupBy(groupTasks(tasks.finished), (g) => dayOf(g[0]))
  return (
    <section aria-label="History" className={styles.section}>
      <div className={styles.historyHead}>
        <p className={ui.muted}>Runs that started together are one row. Open it to see each.</p>
        <div className={styles.filters}>
          <select
            aria-label="Kind"
            className={ui.select}
            value={kind}
            onChange={(e) => setKind(e.target.value)}
          >
            <option value="">All kinds</option>
            {Object.entries(KINDS).map(([value, label]) => (
              <option key={value} value={value}>
                {label}
              </option>
            ))}
          </select>
          <select
            aria-label="Result"
            className={ui.select}
            value={state}
            onChange={(e) => setState(e.target.value)}
          >
            <option value="">All results</option>
            <option value="ok">Finished</option>
            <option value="failed">Failed</option>
            <option value="cancelled">Cancelled</option>
          </select>
        </div>
      </div>
      {tasks.finished.length === 0 && <div className={ui.empty}>No tasks here yet.</div>}
      {[...days.entries()].map(([day, groups]) => (
        <div key={day} className={styles.section}>
          <h2 className={styles.day}>{dayLabel(day)}</h2>
          <ul className={styles.list}>
            {groups.map((g) => (
              // By its oldest run, so an open group stays open as runs join it.
              <TaskGroupRow key={g[g.length - 1].id} group={g} />
            ))}
          </ul>
        </div>
      ))}
      {tasks.has_more && (
        <button
          type="button"
          className={`${ui.button} ${ui.small} ${styles.more}`}
          onClick={onMore}
        >
          Show more
        </button>
      )}
    </section>
  )
}

const SCHEDULE_NAMES: Record<string, string> = {
  scan: 'Scan all folders',
  inbox: 'Look in inboxes',
}

function interval(seconds: number) {
  const minutes = Math.round(seconds / 60)
  const hours = minutes / 60
  if (minutes >= 60 && Number.isInteger(hours)) {
    return hours === 1 ? 'Every hour' : `Every ${hours} h`
  }
  return minutes === 1 ? 'Every minute' : `Every ${minutes} min`
}

function runsWhen(s: Schedule) {
  switch (s.kind) {
    case 'scan':
      if (!s.interval_seconds) {
        return s.watches ? 'When a folder changes' : 'Only when asked'
      }
      return interval(s.interval_seconds) + (s.watches ? ', plus watching for changes' : '')
    case 'metadata_refresh':
      return 'Continuing shows daily, the rest weekly'
    case 'artwork':
      return s.interval_seconds
        ? `${interval(s.interval_seconds)}, when there’s any to download`
        : 'After scans'
    case 'thumbnails':
      return 'After each scan, paused while a converted stream plays'
    case 'transcode_benchmark':
      return 'When the library has a new kind of file, or ffmpeg or the encoder changes'
    default:
      return s.interval_seconds ? interval(s.interval_seconds) : '—'
  }
}

function nextRun(s: Schedule, now = Date.now() / 1000) {
  if (s.unavailable) {
    return s.unavailable.slice(0, 1).toUpperCase() + s.unavailable.slice(1)
  }
  if (s.next_at == null) {
    return '—'
  }
  const minutes = Math.round((s.next_at - now) / 60)
  if (minutes < 1) {
    return 'Any moment'
  }
  return minutes < 60 ? `In ${minutes} min` : dayTimeLabel(s.next_at)
}

/** What runs on its own, when it does next, and running it now. */
function Schedules({ onRun }: { onRun: () => void }) {
  const schedules = useApi('schedules', api.schedules)
  const [notice, setNotice] = useState<{ text: string; error?: boolean } | null>(null)
  const { reload } = schedules
  useEffect(() => {
    const timer = window.setInterval(reload, 30_000)
    return () => window.clearInterval(timer)
  }, [reload])
  if (schedules.error) {
    return <Failed error={schedules.error} onRetry={schedules.reload} />
  }
  if (!schedules.data) {
    return <Loading />
  }
  const name = (kind: string) => SCHEDULE_NAMES[kind] ?? KINDS[kind] ?? kind
  const run = async (kind: string) => {
    setNotice(null)
    try {
      const { requested } = await api.runTasks(kind)
      setNotice({
        text: requested
          ? `Started: ${name(kind)}.`
          : `${name(kind)}: there’s nothing it applies to.`,
      })
      onRun()
    } catch (e) {
      setNotice({ text: (e as Error).message, error: true })
    }
  }
  return (
    <section aria-label="Schedules" className={styles.section}>
      <p className={ui.muted}>What runs on its own, and when it runs or checks next.</p>
      {notice && (
        <p className={notice.error ? ui.error : ui.muted} role={notice.error ? 'alert' : 'status'}>
          {notice.text}
        </p>
      )}
      <div className={ui.tableWrap}>
        <table className={ui.table}>
          <thead>
            <tr>
              <th scope="col">Task</th>
              <th scope="col">Runs</th>
              <th scope="col">Next</th>
              <th scope="col">
                <span className="visually-hidden">Run now</span>
              </th>
            </tr>
          </thead>
          <tbody>
            {schedules.data.map((s) => (
              <tr key={s.kind}>
                <td>
                  <b>{name(s.kind)}</b>
                </td>
                <td>{runsWhen(s)}</td>
                <td>{nextRun(s)}</td>
                <td>
                  <button
                    type="button"
                    className={`${ui.button} ${ui.small}`}
                    disabled={!!s.unavailable}
                    title={s.unavailable ?? undefined}
                    onClick={() => run(s.kind)}
                  >
                    Run now
                  </button>
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
    </section>
  )
}

/** Everything the server does in the background: what's on now, what happened, what's next. */
export function TasksPage() {
  const tab = useQueryParam('tab') === 'schedules' ? 'schedules' : 'history'
  const [kind, setKind] = useState('')
  const [state, setState] = useState('')
  const [limit, setLimit] = useState(PAGE)
  const tasks = useApi(`tasks:${kind}:${state}:${limit}`, () =>
    api.tasks({ kind: kind || undefined, state: state || undefined, limit }),
  )
  usePoll(tasks.reload, (tasks.data?.open.length ?? 0) > 0)

  if (tasks.error) {
    return <Failed error={tasks.error} onRetry={tasks.reload} />
  }
  if (!tasks.data) {
    return <Loading />
  }
  const { open } = tasks.data
  const running = open.filter((t) => t.state === 'running').length
  return (
    <ManageFrame
      title="Tasks & schedules"
      subtitle={
        open.length === 0
          ? 'Nothing is running right now.'
          : `${running} running${open.length > running ? ` · ${open.length - running} waiting` : ''}`
      }
    >
      {open.length > 0 && (
        <ul className={styles.list} aria-label="Running now">
          {open.map((t) => (
            <TaskRow key={t.id} task={t} />
          ))}
        </ul>
      )}
      <SubTabs
        label="Tasks"
        current={tab}
        tabs={[
          { id: 'history', label: 'History', to: '/manage/tasks' },
          { id: 'schedules', label: 'Schedules', to: '/manage/tasks?tab=schedules' },
        ]}
      />
      {tab === 'history' ? (
        <History
          tasks={tasks.data}
          kind={kind}
          setKind={setKind}
          state={state}
          setState={setState}
          onMore={() => setLimit(limit + PAGE)}
        />
      ) : (
        <Schedules onRun={tasks.reload} />
      )}
    </ManageFrame>
  )
}

interface Failure {
  path?: string
  title?: string
  error?: string
}

function failuresOf(outcome: unknown): Failure[] {
  const failures = (outcome as { failures?: unknown } | null | undefined)?.failures
  return Array.isArray(failures) ? (failures as Failure[]) : []
}

/** One task: where it stands, what went wrong, and what it logged. */
export function TaskInspector({ id }: { id: number }) {
  const task = useApi(`task:${id}`, () => api.task(id))
  const [cancelError, setCancelError] = useState<string | null>(null)
  const [cancelling, setCancelling] = useState(false)
  const open = task.data?.state === 'queued' || task.data?.state === 'running'
  usePoll(task.reload, open)

  if (task.error instanceof ApiError && task.error.status === 404) {
    return <NotFoundPage />
  }
  if (task.error) {
    return <Failed error={task.error} onRetry={task.reload} />
  }
  if (!task.data) {
    return <Loading />
  }
  const t = task.data

  const cancel = async () => {
    setCancelling(true)
    setCancelError(null)
    try {
      await api.cancelTask(id)
      await task.reload()
    } catch (e) {
      setCancelError((e as Error).message)
    } finally {
      setCancelling(false)
    }
  }

  const failures = failuresOf(t.outcome)
  const facts: [string, string][] = [
    ['Scope', scopeLabel(t)],
    ['Asked for by', TRIGGERS[t.trigger] ?? t.trigger],
    ['Requested', dayTimeLabel(t.requested_at)],
  ]
  if (t.started_at) {
    facts.push(['Started', dayTimeLabel(t.started_at)])
  }
  if (t.finished_at) {
    facts.push(['Finished', dayTimeLabel(t.finished_at)])
  }
  const ran = duration(t)
  if (ran) {
    facts.push(['Took', ran])
  }
  const progress = progressText(t)
  if (open && progress) {
    facts.push(['Progress', progress])
  }

  return (
    <ManageFrame
      title={`${KINDS[t.kind] ?? t.kind} #${t.id}`}
      back={{ to: '/manage/tasks', label: 'Tasks & schedules' }}
      subtitle={<StateBadge task={t} />}
      actions={
        open && (
          <button
            type="button"
            className={ui.button}
            disabled={!t.cancellable || cancelling || t.progress?.cancelling}
            title={t.cancellable ? undefined : 'A running scan can’t be stopped'}
            onClick={cancel}
          >
            {t.progress?.cancelling ? 'Stopping…' : 'Stop'}
          </button>
        )
      }
    >
      {cancelError && (
        <p className={styles.errorBox} role="alert">
          {cancelError}
        </p>
      )}
      <dl className={styles.facts}>
        {facts.map(([label, value]) => (
          <div key={label}>
            <dt>{label}</dt>
            <dd>{value}</dd>
          </div>
        ))}
      </dl>
      {t.error && (
        <p className={styles.errorBox} role="status">
          {t.error}
        </p>
      )}

      {failures.length > 0 && (
        <section aria-labelledby="task-failures" className={styles.section}>
          <h2 id="task-failures">What went wrong</h2>
          <ul className={styles.failures}>
            {failures.map((f, i) => (
              <li key={i}>
                <code>{f.path ?? f.title ?? 'Unknown'}</code>
                <span>{f.error}</span>
              </li>
            ))}
          </ul>
        </section>
      )}

      <section aria-labelledby="task-log" className={styles.section}>
        <h2 id="task-log">Log</h2>
        {t.log.length > 0 ? (
          <ol className={styles.log}>
            {t.log.map((line, i) => (
              <li key={i} className={styles[`log_${line.level}`]}>
                <span className={styles.logTime}>{dayTimeLabel(line.at)}</span>
                <span className={styles.logLevel}>{line.level}</span>
                <span className={styles.logMessage}>
                  {line.message}
                  {line.fields != null && (
                    <span className={styles.logFields}> {JSON.stringify(line.fields)}</span>
                  )}
                </span>
              </li>
            ))}
          </ol>
        ) : (
          <p className={styles.muted}>Nothing logged.</p>
        )}
      </section>

      {t.outcome != null && (
        <details className={styles.outcome}>
          <summary>Outcome data</summary>
          <pre>{JSON.stringify(t.outcome, null, 2)}</pre>
        </details>
      )}
    </ManageFrame>
  )
}
