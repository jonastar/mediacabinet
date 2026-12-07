import { useState } from 'react'
import { clock } from '../../core/labels'
import { ago } from '../../lib/format'
import {
  FLAG_REASONS,
  FLAGS_TODO,
  type FlaggedItem,
  type FlagReason,
  type FlagState,
  SAMPLE_FLAGS,
} from '../../lib/reports'
import { useQueryParam } from '../../lib/router'
import { FilterChips, ManageFrame, PlaceholderNotice, SubTabs } from './ui'
import ui from './ui.module.css'
import styles from './Requests.module.css'

const TABS: { id: FlagState; label: string }[] = [
  { id: 'open', label: 'Open' },
  { id: 'resolved', label: 'Resolved' },
  { id: 'dismissed', label: 'Dismissed' },
]

const FIXES = {
  check: { label: 'Check the file', note: 'Reads it end to end and reports damage' },
  replace: { label: 'Replace file', note: 'Puts it in Wanted so another copy is grabbed' },
  match: { label: 'Fix match', note: 'Same search as the review queue' },
  details: { label: 'Edit details', note: 'Change the metadata and lock it' },
}

/** The suggested fix first. */
const FIXES_FOR: Record<FlagReason, (keyof typeof FIXES)[]> = {
  wont_play: ['check', 'replace', 'match'],
  wrong_match: ['match', 'replace', 'details'],
  audio_subs: ['replace', 'check', 'match'],
  wrong_details: ['details', 'match'],
  other: ['check', 'match', 'details'],
}

function reasonClass(reason: FlagReason) {
  return `${styles.reason} ${reason === 'wont_play' ? '' : styles.reasonAmber}`
}

function FlagDetail({ flag }: { flag: FlaggedItem }) {
  const [tell, setTell] = useState(true)
  const users = [...new Set(flag.reports.map((r) => r.user))]
  const reason = flag.reports[0].reason
  return (
    <section aria-label="Selected flag" className={ui.detail}>
      <div className={`${ui.row} ${ui.spread}`}>
        <div className={ui.grow}>
          <b className={styles.flagTitle}>{flag.title}</b>
          <span className={ui.mono}>{flag.path}</span>
        </div>
        <button type="button" className={`${ui.button} ${ui.small}`} disabled title={FLAGS_TODO}>
          Open title
        </button>
      </div>
      <div className={ui.section}>
        <h2 className={ui.label}>Reports</h2>
        {flag.reports.map((r) => (
          <div key={`${r.user}:${r.created_at}`} className={styles.report}>
            <span className={styles.reportHead}>
              <span>
                <b>{r.user}</b> · {FLAG_REASONS[r.reason].short}
              </span>
              <span className={ui.muted}>
                {ago(r.created_at)} · {r.app}
                {r.position_seconds != null && ` · stopped at ${clock(r.position_seconds)}`}
              </span>
            </span>
            {r.note ? <span>“{r.note}”</span> : <span className={ui.muted}>No note</span>}
          </div>
        ))}
      </div>
      {flag.state === 'open' && (
        <>
          <div className={ui.section}>
            <h2 className={ui.label}>Fix it</h2>
            <div className={styles.fixes}>
              {FIXES_FOR[reason].map((fix) => (
                <button key={fix} type="button" className={styles.fix} disabled title={FLAGS_TODO}>
                  <b>{FIXES[fix].label}</b>
                  <span className={ui.muted}>{FIXES[fix].note}</span>
                </button>
              ))}
            </div>
          </div>
          <div className={styles.decide}>
            <button
              type="button"
              className={`${ui.button} ${ui.primary}`}
              disabled
              title={FLAGS_TODO}
            >
              Mark resolved
            </button>
            <button type="button" className={ui.button} disabled title={FLAGS_TODO}>
              Dismiss…
            </button>
            <label className={`${ui.check} ${styles.tell}`}>
              <input type="checkbox" checked={tell} onChange={(e) => setTell(e.target.checked)} />
              Tell {users.join(' and ')} it’s fixed
            </label>
          </div>
        </>
      )}
    </section>
  )
}

/** Problems people reported. A placeholder: it shows samples, and fixing does nothing yet. */
export function FlaggedPage() {
  const param = useQueryParam('tab')
  const tab = TABS.find((t) => t.id === param)?.id ?? 'open'
  const [reason, setReason] = useState<FlagReason | 'all'>('all')
  const [picked, setPicked] = useState<number | null>(null)
  const inTab = SAMPLE_FLAGS.filter((f) => f.state === tab)
  const shown = inTab.filter((f) => reason === 'all' || f.reports.some((r) => r.reason === reason))
  const current = shown.find((f) => f.id === picked) ?? shown[0]

  return (
    <ManageFrame
      title="Flagged"
      subtitle="Problems people reported while watching. Flags on the same title are grouped."
    >
      <PlaceholderNotice>
        These flags are examples, to show the page. Nobody can report problems yet.
      </PlaceholderNotice>
      <SubTabs
        label="Flagged"
        current={tab}
        tabs={TABS.map((t) => ({
          ...t,
          to: t.id === 'open' ? '/manage/flagged' : `/manage/flagged?tab=${t.id}`,
          count: t.id === 'open' ? SAMPLE_FLAGS.filter((f) => f.state === 'open').length : 0,
        }))}
      />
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
            {shown.map((f) => (
              <li key={f.id}>
                <button
                  type="button"
                  className={ui.splitRow}
                  aria-current={f.id === current.id}
                  onClick={() => setPicked(f.id)}
                >
                  <span className={styles.spread}>
                    <span className={reasonClass(f.reports[0].reason)}>
                      {FLAG_REASONS[f.reports[0].reason].short}
                    </span>
                    <span>
                      {f.reports.length} {f.reports.length === 1 ? 'person' : 'people'}
                    </span>
                  </span>
                  <b className={styles.rowTitle}>{f.title}</b>
                  <span className={ui.muted}>
                    {f.library} · latest {ago(f.reports[0].created_at)}
                  </span>
                </button>
              </li>
            ))}
          </ul>
          {/* Keyed so each starts with its own choices. */}
          <FlagDetail key={current.id} flag={current} />
        </div>
      ) : (
        <div className={ui.empty}>Nothing flagged here.</div>
      )}
    </ManageFrame>
  )
}
