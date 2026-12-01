import { type ReactNode, useEffect, useId, useRef, useState } from 'react'
import { api, type NowPlayingStream, type TaskSummary } from '../api/client'
import { useApi } from '../api/useApi'
import { episodeLabel } from '../core/episode'
import { LOCALE } from '../core/locale'
import { ago } from '../lib/format'
import { useLiveEvents } from '../lib/live'
import { usePoll } from '../lib/poll'
import { useUser } from '../lib/session'
import { itemLink } from '../pages/activity/itemLink'
import { useNowPlaying } from '../pages/activity/useNowPlaying'
import { TASK_DOING, TASK_KINDS, taskScope } from '../pages/manage/taskGroups'
import { ActivityIcon, WarningIcon } from './Icons'
import { Link } from './Link'
import styles from './ActivityStatus.module.css'

/** Failures from before this page was opened are old news; the Tasks page has them. */
const OPENED_AT = Date.now() / 1000

/** How often what's playing is checked: often while the popover shows it. */
const PLAYING_EVERY_MS = 15_000
const PLAYING_OPEN_EVERY_MS = 5000
/** How often tasks are checked: often while one runs, to show its progress. */
const TASKS_BUSY_MS = 2000
const TASKS_IDLE_MS = 10_000
/** Enough to find this session's failures among the newest finished tasks. */
const TASKS_LIMIT = 50

const noop = () => {}

function percent(t: TaskSummary) {
  const p = t.progress
  return t.state === 'running' && p && p.total > 0 ? Math.round((p.done / p.total) * 100) : null
}

/** One line on what tasks are doing: a failure first, since it waits to be seen. */
function tasksLine(open: TaskSummary[], unseenFailures: TaskSummary[]) {
  if (unseenFailures.length === 1) {
    return `${TASK_KINDS[unseenFailures[0].kind] ?? 'Task'} failed`
  }
  if (unseenFailures.length > 1) {
    return `${unseenFailures.length} tasks failed`
  }
  if (open.length > 1) {
    return `${open.length} tasks`
  }
  if (open.length === 1) {
    const t = open[0]
    if (t.state === 'queued') {
      return '1 task waiting'
    }
    const pct = percent(t)
    const doing = TASK_DOING[t.kind] ?? TASK_KINDS[t.kind] ?? t.kind
    return pct === null ? doing : `${doing} · ${pct}%`
  }
  return null
}

/**
 * The top bar's view of what's happening: what's playing and, for admins, tasks
 * running and any that failed since the page was opened. Quiet, it's the Activity
 * icon; busy, a chip that says what's going on. Either opens a popover with more.
 */
export function ActivityStatus({ path }: { path: string }) {
  const user = useUser()
  // Going somewhere closes it.
  const [openAt, setOpenAt] = useState<string | null>(null)
  const open = openAt === path
  const wrap = useRef<HTMLDivElement>(null)
  const button = useRef<HTMLButtonElement>(null)
  const popoverId = useId()

  const playing = useNowPlaying(open ? PLAYING_OPEN_EVERY_MS : PLAYING_EVERY_MS)
  useLiveEvents(['activity.added'], playing.reload)
  const tasks = useApi(user.is_admin ? 'top-bar-tasks' : null, () =>
    api.tasks({ limit: TASKS_LIMIT }),
  )
  const openTasks = tasks.data?.open ?? []
  usePoll(user.is_admin ? tasks.reload : noop, openTasks.length ? TASKS_BUSY_MS : TASKS_IDLE_MS)

  const failures = (tasks.data?.finished ?? []).filter(
    (t) => t.state === 'failed' && (t.finished_at ?? 0) >= OPENED_AT,
  )
  // Seen once the popover has shown them: marked when it opens and when it closes,
  // for any that came in while it was open.
  const [seenUpTo, setSeenUpTo] = useState(0)
  const unseen = open ? [] : failures.filter((t) => t.id > seenUpTo)
  const newestFailure = failures.length ? Math.max(...failures.map((t) => t.id)) : 0
  const toggle = (show: boolean) => {
    setSeenUpTo((seen) => Math.max(seen, newestFailure))
    setOpenAt(show ? path : null)
  }
  const close = useRef(() => toggle(false))
  useEffect(() => {
    close.current = () => toggle(false)
  })

  useEffect(() => {
    if (!open) {
      return
    }
    const outside = (e: PointerEvent) => {
      if (!wrap.current?.contains(e.target as Node)) {
        close.current()
      }
    }
    document.addEventListener('pointerdown', outside)
    return () => document.removeEventListener('pointerdown', outside)
  }, [open])

  const streams = playing.data?.streams ?? []
  const taskText = tasksLine(openTasks, unseen)
  const playText = streams.length ? `${streams.length} playing` : null
  const busy = Boolean(taskText || playText)
  const label = busy ? `Activity: ${[taskText, playText].filter(Boolean).join(', ')}` : 'Activity'
  const count = unseen.length + openTasks.length + streams.length

  return (
    <div
      ref={wrap}
      className={styles.wrap}
      onKeyDown={(e) => {
        if (open && e.key === 'Escape') {
          toggle(false)
          button.current?.focus()
        }
      }}
    >
      <button
        ref={button}
        type="button"
        className={busy ? `${styles.chip} ${unseen.length ? styles.warning : ''}` : styles.icon}
        aria-label={label}
        title={busy ? undefined : 'Activity'}
        aria-haspopup="dialog"
        aria-expanded={open}
        aria-controls={open ? popoverId : undefined}
        onClick={() => toggle(!open)}
      >
        {unseen.length > 0 && <WarningIcon />}
        {taskText && !unseen.length && <span className={styles.spinner} aria-hidden="true" />}
        {!busy && <ActivityIcon />}
        {taskText && <span className={styles.text}>{taskText}</span>}
        {taskText && playText && <span className={styles.sep} aria-hidden="true" />}
        {playText && (
          <span className={styles.text}>
            <span className={styles.dot} aria-hidden="true" />
            {playText}
          </span>
        )}
        {count > 0 && (
          <span className={styles.count} aria-hidden="true">
            {count}
          </span>
        )}
      </button>
      {open && (
        <div
          id={popoverId}
          role="dialog"
          aria-label="Activity"
          className={styles.popover}
          // Following a link closes it by navigating; what it showed counts as seen.
          onClick={() => setSeenUpTo((seen) => Math.max(seen, newestFailure))}
        >
          {failures.length > 0 && (
            <Section title="Failed">
              {failures.map((t) => (
                <FailedRow key={t.id} task={t} />
              ))}
            </Section>
          )}
          <Section title="Playing now">
            {streams.length === 0 ? (
              <p className={styles.empty}>Nothing is playing.</p>
            ) : (
              streams.map((s) => <StreamRow key={s.id} stream={s} />)
            )}
          </Section>
          {user.is_admin && (
            <Section title="Tasks">
              {openTasks.length === 0 ? (
                <p className={styles.empty}>Nothing running.</p>
              ) : (
                openTasks.map((t) => <TaskRow key={t.id} task={t} />)
              )}
            </Section>
          )}
          <div className={styles.footer}>
            <Link to="/activity">Activity</Link>
            {user.is_admin && <Link to="/manage/tasks">All tasks</Link>}
          </div>
        </div>
      )}
    </div>
  )
}

function Section({ title, children }: { title: string; children: ReactNode }) {
  return (
    <section className={styles.section}>
      <h2 className={styles.heading}>{title}</h2>
      <ul className={styles.list}>{children}</ul>
    </section>
  )
}

function Bar({ value, dim = false }: { value: number; dim?: boolean }) {
  return (
    <span className={styles.track} aria-hidden="true">
      <span
        className={dim ? `${styles.fill} ${styles.dim}` : styles.fill}
        style={{ width: `${Math.round(value * 100)}%` }}
      />
    </span>
  )
}

function StreamRow({ stream: s }: { stream: NowPlayingStream }) {
  const { item } = s
  const sub =
    item.kind === 'episode' ? `${episodeLabel(item.number)} · ${item.title}` : item.year?.toString()
  const duration = s.duration_seconds ?? 0
  return (
    <li>
      <Link to={itemLink(item)} className={styles.row}>
        <span className={styles.rowHead}>
          <strong className={styles.title}>{item.series_title ?? item.title}</strong>
          {s.paused && <span className={styles.aside}>Paused</span>}
        </span>
        {sub && <span className={styles.meta}>{sub}</span>}
        <span className={styles.meta}>
          {s.user.name} · {s.client}
        </span>
        {duration > 0 && <Bar value={Math.min(1, s.position_seconds / duration)} dim={s.paused} />}
      </Link>
    </li>
  )
}

function TaskRow({ task: t }: { task: TaskSummary }) {
  const pct = percent(t)
  const p = t.progress
  return (
    <li>
      <Link to={`/manage/tasks/${t.id}`} className={styles.row}>
        <span className={styles.rowHead}>
          <strong className={styles.title}>{TASK_KINDS[t.kind] ?? t.kind}</strong>
          <span className={styles.aside}>
            {t.state === 'queued' ? 'Waiting' : pct === null ? 'Running' : `${pct}%`}
          </span>
        </span>
        <span className={styles.meta}>{taskScope(t)}</span>
        {p && p.total > 0 && t.state === 'running' && (
          <>
            <Bar value={p.done / p.total} />
            <span className={styles.meta}>
              {p.cancelling ? 'Stopping' : p.phase} · {p.done.toLocaleString(LOCALE)} of{' '}
              {p.total.toLocaleString(LOCALE)}
            </span>
          </>
        )}
      </Link>
    </li>
  )
}

function FailedRow({ task: t }: { task: TaskSummary }) {
  return (
    <li>
      <Link to={`/manage/tasks/${t.id}`} className={styles.row}>
        <span className={styles.rowHead}>
          <strong className={styles.title}>{TASK_KINDS[t.kind] ?? t.kind}</strong>
          <span className={styles.aside}>{ago(t.finished_at ?? t.requested_at)}</span>
        </span>
        <span className={styles.meta}>{taskScope(t)}</span>
        {t.error && <span className={styles.error}>{t.error}</span>}
      </Link>
    </li>
  )
}
