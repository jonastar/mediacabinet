import { useState } from 'react'
import { api, type Library } from '../../api/client'
import { useApi } from '../../api/useApi'
import { Link } from '../../components/Link'
import { ago, seriesTone } from '../../lib/format'
import {
  type MediaRequest,
  REQUESTS_TODO,
  type RequestState,
  SAMPLE_REQUESTS,
} from '../../lib/reports'
import { useQueryParam } from '../../lib/router'
import { ManageFrame, Pill, PlaceholderNotice, SectionCard, SubTabs } from './ui'
import ui from './ui.module.css'
import styles from './Requests.module.css'

type Tab = RequestState | 'rules'

const TABS: { id: Tab; label: string }[] = [
  { id: 'pending', label: 'Pending' },
  { id: 'approved', label: 'Approved' },
  { id: 'available', label: 'Available' },
  { id: 'declined', label: 'Declined' },
  { id: 'rules', label: 'Rules' },
]

function people(names: string[]) {
  const others = names.length - 1
  return others > 0 ? `${names[0]} and ${others} other${others === 1 ? '' : 's'}` : names[0]
}

function RequestRow({
  request: r,
  libraries,
  selected,
  onSelect,
}: {
  request: MediaRequest
  libraries: Library[]
  selected: boolean
  onSelect: (on: boolean) => void
}) {
  const fits = libraries.filter((l) => l.kind === (r.type === 'movie' ? 'movies' : 'tv'))
  return (
    <li className={styles.request}>
      {r.state === 'pending' && (
        <input
          type="checkbox"
          aria-label={`Select ${r.title}`}
          checked={selected}
          onChange={(e) => onSelect(e.target.checked)}
        />
      )}
      <span
        className={styles.poster}
        style={{ background: seriesTone(r.title) }}
        aria-hidden="true"
      >
        {r.title.slice(0, 1)}
      </span>
      <div className={styles.text}>
        <span className={styles.title}>
          <b>{r.title}</b>
          {r.year && <span className={ui.muted}>{r.year}</span>}
          <Pill tone={r.type === 'movie' ? 'amber' : 'blue'}>
            {r.type === 'movie' ? 'Movie' : 'Show'}
          </Pill>
        </span>
        <span className={ui.muted}>
          {[r.scope, people(r.requested_by), ago(r.created_at)].filter(Boolean).join(' · ')}
        </span>
        {r.have && <span className={styles.have}>{r.have}</span>}
        {r.note && <span className={styles.note}>“{r.note}”</span>}
        {r.decided_by && (
          <span className={ui.muted}>
            {r.state === 'declined' ? 'Declined' : 'Approved'} by {r.decided_by}
            {r.decline_reason && `: ${r.decline_reason}`}
          </span>
        )}
      </div>
      {r.state === 'pending' && (
        <>
          <label className={styles.addTo}>
            Add to
            <select className={ui.select} disabled={fits.length === 0}>
              {fits.length === 0 && <option>No library for it</option>}
              {fits.map((l) => (
                <option key={l.id}>{l.name}</option>
              ))}
            </select>
          </label>
          <div className={ui.row}>
            <button
              type="button"
              className={`${ui.button} ${ui.small}`}
              disabled
              title={REQUESTS_TODO}
            >
              Decline
            </button>
            <button
              type="button"
              className={`${ui.button} ${ui.small} ${ui.primary}`}
              disabled
              title={REQUESTS_TODO}
            >
              Approve
            </button>
          </div>
        </>
      )}
    </li>
  )
}

function RulesCard() {
  const rules = [
    ['Who can request', 'Everyone except guests'],
    ['Approved without asking', 'Admins'],
    ['Limit', 'Not decided yet'],
    ['Declining', 'Asks for a reason the requester sees'],
  ]
  return (
    <aside className={styles.rules}>
      <SectionCard
        id="request-rules"
        title="Request rules"
        aside={
          <Link to="/manage/requests?tab=rules" className={ui.textButton}>
            Edit
          </Link>
        }
      >
        <dl className={styles.ruleList}>
          {rules.map(([label, value]) => (
            <div key={label} className={styles.rule}>
              <dt>{label}</dt>
              <dd>{value}</dd>
            </div>
          ))}
        </dl>
        <p className={ui.muted}>You can override these for one person under Users & sign-in.</p>
      </SectionCard>
    </aside>
  )
}

/** TODO: load and save these once requests are built. */
function Rules() {
  return (
    <SectionCard
      id="edit-request-rules"
      title="Request rules"
      description="You can override these for one person under Users & sign-in."
      footer={
        <button
          type="button"
          className={`${ui.button} ${ui.primary}`}
          disabled
          title={REQUESTS_TODO}
        >
          Save
        </button>
      }
    >
      <label className={ui.field}>
        Who can request
        <select className={ui.select} disabled title={REQUESTS_TODO}>
          <option>Everyone except guests</option>
        </select>
      </label>
      <label className={ui.field}>
        Approved without asking
        <select className={ui.select} disabled title={REQUESTS_TODO}>
          <option>Admins</option>
        </select>
      </label>
      <label className={ui.field}>
        Limit per user per week
        <input
          type="number"
          className={ui.input}
          placeholder="No limit"
          disabled
          title={REQUESTS_TODO}
        />
      </label>
      <label className={ui.check} title={REQUESTS_TODO}>
        <input type="checkbox" checked disabled readOnly />
        <span>
          Declining asks for a reason
          <span className={ui.muted}>The requester sees it.</span>
        </span>
      </label>
    </SectionCard>
  )
}

/** What people asked for. A placeholder: it shows samples, and deciding does nothing yet. */
export function RequestsPage() {
  const param = useQueryParam('tab')
  const tab = TABS.find((t) => t.id === param)?.id ?? 'pending'
  const libraries = useApi('libraries', api.libraries)
  const [selected, setSelected] = useState<Set<number>>(new Set())
  const inState = (state: Tab) => SAMPLE_REQUESTS.filter((r) => r.state === state)
  const shown = inState(tab)
  const all = shown.length > 0 && shown.every((r) => selected.has(r.id))
  const select = (ids: number[], on: boolean) =>
    setSelected((old) => {
      const next = new Set(old)
      for (const id of ids) {
        if (on) {
          next.add(id)
        } else {
          next.delete(id)
        }
      }
      return next
    })

  return (
    <ManageFrame
      title="Requests"
      subtitle="What people asked for. Approving adds it to Wanted in the library you pick, where Sonarr and Radarr pick it up."
    >
      <PlaceholderNotice>
        These requests are examples, to show the page. Nobody can make requests yet.
      </PlaceholderNotice>
      <SubTabs
        label="Requests"
        current={tab}
        tabs={TABS.map((t) => ({
          ...t,
          to: t.id === 'pending' ? '/manage/requests' : `/manage/requests?tab=${t.id}`,
          count: t.id === 'pending' || t.id === 'approved' ? inState(t.id).length : undefined,
        }))}
      />
      {tab === 'rules' ? (
        <Rules />
      ) : (
        <div className={styles.columns}>
          <div className={styles.list}>
            {tab === 'pending' && shown.length > 0 && (
              <div className={styles.bulk}>
                <label className={styles.selectAll}>
                  <input
                    type="checkbox"
                    checked={all}
                    onChange={(e) =>
                      select(
                        shown.map((r) => r.id),
                        e.target.checked,
                      )
                    }
                  />
                  Select all
                </label>
                <div className={ui.row}>
                  <button
                    type="button"
                    className={`${ui.button} ${ui.small}`}
                    disabled
                    title={REQUESTS_TODO}
                  >
                    Decline selected
                  </button>
                  <button
                    type="button"
                    className={`${ui.button} ${ui.small} ${ui.primary}`}
                    disabled
                    title={REQUESTS_TODO}
                  >
                    Approve selected
                  </button>
                </div>
              </div>
            )}
            <ul className={styles.requests} aria-label={`${tab} requests`}>
              {shown.map((r) => (
                <RequestRow
                  key={r.id}
                  request={r}
                  libraries={libraries.data ?? []}
                  selected={selected.has(r.id)}
                  onSelect={(on) => select([r.id], on)}
                />
              ))}
              {shown.length === 0 && <li className={styles.request}>Nothing here.</li>}
            </ul>
          </div>
          <RulesCard />
        </div>
      )}
    </ManageFrame>
  )
}
