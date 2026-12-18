import { type ReactNode, useState } from 'react'
import { api, type FlaggedItem, type FlagReason, type FlagState } from '../../api/client'
import { useApi } from '../../api/useApi'
import { Link } from '../../components/Link'
import { Failed, Loading } from '../../components/Status'
import { episodeLabel } from '../../core/episode'
import { clock } from '../../core/labels'
import { ago } from '../../lib/format'
import { useLiveEvents } from '../../lib/live'
import { useMode } from '../../lib/prefs'
import { FLAG_REASONS } from '../../lib/reports'
import { episodePath, itemPath, useQueryParam } from '../../lib/router'
import { FilterChips, ManageFrame, SubTabs } from './ui'
import ui from './ui.module.css'
import styles from './Requests.module.css'
import { useCounts } from './useCounts'

const TABS: { id: FlagState; label: string }[] = [
  { id: 'open', label: 'Open' },
  { id: 'resolved', label: 'Resolved' },
  { id: 'dismissed', label: 'Dismissed' },
]

const FLAG_EVENTS = ['flag.created', 'flag.reported', 'flag.resolved', 'flag.dismissed']

type Fix = 'check' | 'replace' | 'match' | 'details' | 'refresh'

const FIXES: Record<Fix, { label: string; note: string; todo?: string }> = {
  check: {
    label: 'Check the file',
    note: 'Reads it end to end and reports damage',
    todo: 'Checking files isn’t built yet',
  },
  replace: {
    label: 'Replace file',
    note: 'Puts it in Wanted so another copy is grabbed',
    todo: 'Replacing files isn’t built yet',
  },
  match: { label: 'Fix match', note: 'Opens it in Edit mode, with its files and links' },
  details: { label: 'Edit details', note: 'Opens it in Edit mode to change and lock fields' },
  refresh: { label: 'Refresh details', note: 'Fetches the metadata again from its provider' },
}

/** The suggested fix first. */
const FIXES_FOR: Record<FlagReason, Fix[]> = {
  wont_play: ['check', 'replace', 'match'],
  wrong_match: ['match', 'replace', 'details'],
  audio_subs: ['replace', 'check', 'match'],
  wrong_details: ['details', 'refresh', 'match'],
  other: ['check', 'match', 'details'],
}

function reasonClass(reason: FlagReason) {
  return `${styles.reason} ${reason === 'wont_play' ? '' : styles.reasonAmber}`
}

function flagTitle(f: FlaggedItem) {
  if (f.kind === 'episode') {
    return `${f.series_title ?? 'Unknown series'} · ${episodeLabel(f.number)} · ${f.title}`
  }
  return f.year ? `${f.title} (${f.year})` : f.title
}

function titlePath(f: FlaggedItem) {
  if (f.kind === 'episode' && f.series_id != null) {
    return episodePath(f.series_id, f.item_id, f.library_id)
  }
  return itemPath('movie', f.item_id, f.library_id)
}

/** Every reason given, the latest first. */
function reasonsOf(f: FlaggedItem): FlagReason[] {
  return [...new Set(f.reports.map((r) => r.reason))]
}

function FlagDetail({ flag, onChanged }: { flag: FlaggedItem; onChanged: () => void }) {
  const [, setMode] = useMode()
  const [note, setNote] = useState('')
  const [busy, setBusy] = useState(false)
  const [message, setMessage] = useState<string | null>(null)
  const users = [...new Set(flag.reports.map((r) => r.user ?? 'a removed user'))]
  const reason = flag.reports[0]?.reason ?? 'other'
  const path = titlePath(flag)

  const close = async (state: 'resolved' | 'dismissed') => {
    setBusy(true)
    setMessage(null)
    try {
      await api.closeFlag(flag.id, state, note.trim())
      onChanged()
    } catch (e) {
      setMessage(`Couldn’t change it: ${(e as Error).message}`)
      setBusy(false)
    }
  }
  const refresh = async () => {
    setBusy(true)
    setMessage(null)
    try {
      await api.refreshItem(flag.series_id ?? flag.item_id)
      setMessage('Details refreshed.')
    } catch (e) {
      setMessage(`Couldn’t refresh: ${(e as Error).message}`)
    } finally {
      setBusy(false)
    }
  }

  return (
    <section aria-label="Selected flag" className={ui.detail}>
      <div className={`${ui.row} ${ui.spread}`}>
        <div className={ui.grow}>
          <b className={styles.flagTitle}>{flagTitle(flag)}</b>
          <span className={ui.muted}>
            {flag.library_name ?? 'No library'} · first reported {ago(flag.created_at)}
          </span>
        </div>
        <Link to={path} className={`${ui.button} ${ui.small}`}>
          Open title
        </Link>
      </div>
      <div className={ui.section}>
        <h2 className={ui.label}>Reports</h2>
        {flag.reports.map((r) => (
          <div key={r.id} className={styles.report}>
            <span className={styles.reportHead}>
              <span>
                <b>{r.user ?? 'A removed user'}</b> · {FLAG_REASONS[r.reason].short}
              </span>
              <span className={ui.muted}>
                {ago(r.created_at)} · {r.app}
                {r.position_seconds != null && ` · stopped at ${clock(r.position_seconds)}`}
              </span>
            </span>
            {r.note ? <span>“{r.note}”</span> : <span className={ui.muted}>No note</span>}
            {r.file_path && <span className={ui.mono}>{r.file_path}</span>}
          </div>
        ))}
      </div>
      {flag.state === 'open' ? (
        <>
          <div className={ui.section}>
            <h2 className={ui.label}>Fix it</h2>
            <div className={styles.fixes}>
              {FIXES_FOR[reason].map((fix) => {
                const f = FIXES[fix]
                const body = (
                  <>
                    <b>{f.label}</b>
                    <span className={ui.muted}>{f.note}</span>
                  </>
                )
                if (f.todo) {
                  return (
                    <button key={fix} type="button" className={styles.fix} disabled title={f.todo}>
                      {body}
                    </button>
                  )
                }
                if (fix === 'refresh') {
                  return (
                    <button
                      key={fix}
                      type="button"
                      className={styles.fix}
                      disabled={busy}
                      onClick={refresh}
                    >
                      {body}
                    </button>
                  )
                }
                return (
                  <Link
                    key={fix}
                    to={path}
                    className={styles.fix}
                    onClick={() => setMode('manage')}
                  >
                    {body}
                  </Link>
                )
              })}
            </div>
          </div>
          <label className={ui.field}>
            Note (optional): what you did, or why there’s nothing to fix
            <textarea
              className={ui.input}
              rows={2}
              maxLength={2000}
              value={note}
              onChange={(e) => setNote(e.target.value)}
            />
          </label>
          {message && (
            <p className={ui.muted} role="status">
              {message}
            </p>
          )}
          <div className={styles.decide}>
            <button
              type="button"
              className={`${ui.button} ${ui.primary}`}
              disabled={busy}
              onClick={() => close('resolved')}
            >
              Mark resolved
            </button>
            <button
              type="button"
              className={ui.button}
              disabled={busy}
              onClick={() => close('dismissed')}
            >
              Dismiss
            </button>
            <label className={`${ui.check} ${styles.tell}`} title="Telling people isn’t built yet">
              <input type="checkbox" disabled />
              Tell {users.join(' and ')} it’s fixed
            </label>
          </div>
        </>
      ) : (
        <div className={ui.section}>
          <h2 className={ui.label}>{flag.state === 'resolved' ? 'Resolved' : 'Dismissed'}</h2>
          <span>
            {flag.closed_at != null && ago(flag.closed_at)}
            {flag.closed_by && ` by ${flag.closed_by}`}
          </span>
          {flag.close_note && <span>“{flag.close_note}”</span>}
        </div>
      )}
    </section>
  )
}

/** Problems people reported with movies and episodes, grouped by title. */
export function FlaggedPage() {
  const param = useQueryParam('tab')
  const tab = TABS.find((t) => t.id === param)?.id ?? 'open'
  const [reason, setReason] = useState<FlagReason | 'all'>('all')
  const [picked, setPicked] = useState<number | null>(null)
  const flags = useApi(`flags:${tab}`, () => api.flags(tab))
  const counts = useCounts()
  const reload = () => {
    flags.reload()
    counts.reload()
  }
  useLiveEvents(FLAG_EVENTS, reload, 500)

  const frame = (content: ReactNode) => (
    <ManageFrame
      title="Flagged"
      subtitle="Problems people reported with movies and episodes. Reports on the same title are grouped."
    >
      <SubTabs
        label="Flagged"
        current={tab}
        tabs={TABS.map((t) => ({
          ...t,
          to: t.id === 'open' ? '/manage/flagged' : `/manage/flagged?tab=${t.id}`,
          count: t.id === 'open' ? (counts.attention?.flagged ?? 0) : 0,
        }))}
      />
      {content}
    </ManageFrame>
  )

  if (flags.error) {
    return frame(<Failed error={flags.error} onRetry={flags.reload} />)
  }
  if (!flags.data) {
    return frame(<Loading />)
  }
  const inTab = flags.data
  const shown = inTab.filter((f) => reason === 'all' || f.reports.some((r) => r.reason === reason))
  const current = shown.find((f) => f.id === picked) ?? shown[0]

  return frame(
    <>
      <FilterChips
        label="Reason"
        value={reason}
        onChange={setReason}
        options={[
          { value: 'all', label: 'All' },
          ...(Object.keys(FLAG_REASONS) as FlagReason[]).map((value) => ({
            value,
            label: FLAG_REASONS[value].short,
            count: inTab.filter((f) => f.reports.some((r) => r.reason === value)).length,
          })),
        ]}
      />
      {current ? (
        <div className={ui.split}>
          <ul aria-label="Flagged titles" className={ui.splitList}>
            {shown.map((f) => {
              const people = new Set(f.reports.map((r) => r.user)).size
              const latest = f.reports[0]
              return (
                <li key={f.id}>
                  <button
                    type="button"
                    className={ui.splitRow}
                    aria-current={f.id === current.id}
                    onClick={() => setPicked(f.id)}
                  >
                    <span className={styles.spread}>
                      <span className={reasonClass(latest?.reason ?? 'other')}>
                        {reasonsOf(f)
                          .map((r) => FLAG_REASONS[r].short)
                          .join(', ')}
                      </span>
                      <span>
                        {people} {people === 1 ? 'person' : 'people'}
                      </span>
                    </span>
                    <b className={styles.rowTitle}>{flagTitle(f)}</b>
                    <span className={ui.muted}>
                      {f.library_name ?? 'No library'}
                      {latest && ` · latest ${ago(latest.created_at)}`}
                    </span>
                  </button>
                </li>
              )
            })}
          </ul>
          {/* Keyed so each starts with its own note. */}
          <FlagDetail key={current.id} flag={current} onChanged={reload} />
        </div>
      ) : (
        <div className={ui.empty}>{tab === 'open' ? 'Nothing reported.' : 'Nothing here.'}</div>
      )}
    </>,
  )
}
