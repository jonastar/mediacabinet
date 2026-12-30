import { useState } from 'react'
import { api, type QualityProfile, type TitleRequest } from '../api/client'
import { useLibraryList } from '../api/shared'
import { useApi } from '../api/useApi'
import { Link } from '../components/Link'
import { RequestDialog } from '../components/RequestTitle'
import { Failed, Loading } from '../components/Status'
import { ago } from '../lib/format'
import { useLiveEvents } from '../lib/live'
import {
  commentCount,
  librariesFor,
  REQUEST_CHANGES,
  REQUEST_STATES,
  REQUEST_TONES,
  requestKind,
  requestProgress,
  requestScope,
} from '../lib/reports'
import { navigate, useQueryParam } from '../lib/router'
import { useUser } from '../lib/session'
import feedback from '../components/Feedback.module.css'
import { FilterChips } from './manage/ui'
import ui from './manage/ui.module.css'
import styles from './RequestList.module.css'
import { useApprovalProfiles } from './useApprovalProfiles'

type Show = 'pending' | 'approved' | 'available' | 'declined' | 'mine'

const SHOWS: { value: Show; label: string }[] = [
  { value: 'pending', label: 'Waiting' },
  { value: 'approved', label: 'Approved' },
  { value: 'available', label: 'Ready to watch' },
  { value: 'declined', label: 'Declined' },
  { value: 'mine', label: 'Mine' },
]

export function AskButton() {
  const [asking, setAsking] = useState(false)
  return (
    <>
      <button
        type="button"
        className={`${ui.button} ${ui.primary}`}
        onClick={() => setAsking(true)}
      >
        Request a title
      </button>
      {asking && <RequestDialog query="" onClose={() => setAsking(false)} />}
    </>
  )
}

/**
 * What everyone asked for, to vote for and talk about, and for admins to decide.
 * The Requests page and Manage show the same one; `path` is the page it's on.
 */
export function RequestList({ path }: { path: string }) {
  const param = useQueryParam('show')
  const show = SHOWS.find((s) => s.value === param)?.value ?? 'pending'
  const requests = useApi('requests', api.requests)
  const profiles = useApprovalProfiles()
  useLiveEvents(REQUEST_CHANGES, requests.reload, 500)
  const inShow = (s: Show) =>
    (requests.data ?? []).filter((r) => (s === 'mine' ? r.voted : r.state === s))
  const shown = inShow(show)
  return (
    <>
      <FilterChips
        label="Show"
        value={show}
        onChange={(s) => navigate(s === 'pending' ? path : `${path}?show=${s}`)}
        options={SHOWS.map((s) => ({ ...s, count: inShow(s.value).length }))}
      />
      {requests.error && <Failed error={requests.error} onRetry={requests.reload} />}
      {requests.loading && <Loading />}
      {requests.data && shown.length === 0 && (
        <p className={ui.muted}>
          {show === 'mine'
            ? 'You haven’t asked or voted for anything yet.'
            : show === 'pending'
              ? 'No requests are waiting.'
              : 'Nothing here.'}
        </p>
      )}
      {shown.length > 0 && (
        <ul className={feedback.list} aria-label="Requests">
          {shown.map((r) => (
            <li key={r.id} className={styles.row}>
              <VoteButton request={r} onChanged={requests.reload} />
              <Link to={`/requests/${r.id}`} className={styles.open}>
                <b>
                  {r.title}
                  {r.year && ` (${r.year})`}
                </b>
                <RequestDetails request={r} />
              </Link>
              {show === 'mine' && <StateBadge request={r} />}
              <Decide request={r} profiles={profiles} onDecided={requests.reload} />
            </li>
          ))}
        </ul>
      )}
    </>
  )
}

/** What was asked for and what came of it, in a few short lines. */
export function RequestDetails({ request: r }: { request: TitleRequest }) {
  const admin = useUser().role === 'admin'
  const libraries = useLibraryList()
  const library = libraries.data?.find((l) => l.id === (r.asked_library_id ?? r.library_id))
  return (
    <>
      <span className={styles.muted}>
        {[
          requestScope(r.scope, r.season) ?? requestKind(r.kind),
          library?.name,
          // Only admins get the name.
          [r.mine ? 'you' : r.requested_by, 'asked', ago(r.created_at)].filter(Boolean).join(' '),
          requestProgress(r),
          r.comments > 0 && commentCount(r.comments),
        ]
          .filter(Boolean)
          .join(' · ')}
      </span>
      {admin && r.decided_at != null && (
        <span className={styles.muted}>
          {r.state === 'declined' ? 'Declined' : 'Approved'} {ago(r.decided_at)}
          {r.decided_by && ` by ${r.decided_by}`}
        </span>
      )}
      {r.decline_reason && <span>“{r.decline_reason}”</span>}
    </>
  )
}

export function StateBadge({ request: r }: { request: TitleRequest }) {
  return (
    <span className={`${feedback.badge} ${feedback[REQUEST_TONES[r.state]]}`}>
      {REQUEST_STATES[r.state]}
    </span>
  )
}

/** The number of votes, and one's own. Whoever asked has theirs in the request. */
export function VoteButton({
  request: r,
  onChanged,
}: {
  request: TitleRequest
  onChanged: () => Promise<void>
}) {
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState<string | null>(null)
  const waiting = r.state === 'pending'
  const title = () => {
    if (error) {
      return error
    }
    if (!waiting) {
      return 'Voting is over'
    }
    if (r.mine) {
      return 'You asked for this'
    }
    return r.voted ? 'Take back your vote' : 'I want this too'
  }
  const toggle = async () => {
    setBusy(true)
    setError(null)
    try {
      await (r.voted ? api.withdrawRequest(r.id) : api.voteForRequest(r.id))
      await onChanged()
    } catch (e) {
      setError(`Couldn’t change your vote: ${(e as Error).message}`)
    } finally {
      setBusy(false)
    }
  }
  return (
    <button
      type="button"
      className={`${styles.vote} ${error ? styles.voteFailed : ''}`}
      aria-pressed={r.voted}
      aria-label={`Vote for ${r.title}, ${r.votes} ${r.votes === 1 ? 'vote' : 'votes'}`}
      title={title()}
      disabled={busy || !waiting || r.mine}
      onClick={toggle}
    >
      <svg viewBox="0 0 12 8" width="12" height="8" aria-hidden="true">
        <path d="M6 0 12 8H0z" fill="currentColor" />
      </svg>
      {r.votes}
    </button>
  )
}

/** An admin's part: approve into a library or decline, or say it's here. */
export function Decide({
  request: r,
  profiles,
  onDecided,
}: {
  request: TitleRequest
  profiles: QualityProfile[]
  onDecided: () => Promise<void>
}) {
  const admin = useUser().role === 'admin'
  const libraries = useLibraryList().data ?? []
  const fits = librariesFor(r.kind, libraries)
  const [picked, setPicked] = useState<number | null>(null)
  const library = picked ?? r.asked_library_id ?? r.library_id ?? fits[0]?.id
  // Approving it would add it a second time.
  const elsewhere =
    r.library_id !== library ? libraries.find((l) => l.id === r.library_id)?.name : undefined
  // Undefined until one is picked: the server then uses the library's default.
  const [profile, setProfile] = useState<number | null>()
  const [declining, setDeclining] = useState(false)
  const [reason, setReason] = useState('')
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState<string | null>(null)
  const target = fits.find((l) => l.id === library)
  const intoFolder = target?.kind === 'folders'
  const alreadyThere = r.library_id != null && r.library_id === library
  const defaultProfile = target?.quality_profile_id ?? null
  const shownProfile = profile === undefined && !alreadyThere ? defaultProfile : profile
  const defaultName = profiles.find((p) => p.id === defaultProfile)?.name
  const decide = async (state: 'approved' | 'declined' | 'available') => {
    setBusy(true)
    setError(null)
    try {
      await api.decideRequest(r.id, {
        state,
        library_id: state === 'approved' ? library : undefined,
        quality_profile_id: state === 'approved' && !intoFolder ? profile : undefined,
        reason: state === 'declined' ? reason.trim() || undefined : undefined,
      })
      await onDecided()
      setBusy(false)
    } catch (e) {
      setError(`Couldn’t change it: ${(e as Error).message}`)
      setBusy(false)
    }
  }
  // Nothing can tell by itself when something is in a folder library.
  const markable = r.state === 'approved' && r.item_id == null && r.library_id != null
  if (!admin || (r.state !== 'pending' && !markable)) {
    return null
  }
  const problem = error && (
    <p className={ui.error} role="alert">
      {error}
    </p>
  )
  if (markable) {
    return (
      <div className={styles.decide}>
        <button
          type="button"
          className={`${ui.button} ${ui.small}`}
          disabled={busy}
          title="A folder library can’t tell by itself when it’s there"
          onClick={() => decide('available')}
        >
          Mark as ready
        </button>
        {problem}
      </div>
    )
  }
  if (declining) {
    return (
      <form
        className={styles.decline}
        onSubmit={(e) => {
          e.preventDefault()
          void decide('declined')
        }}
      >
        <label className={ui.field}>
          Why? (optional) Everyone can read it.
          <input
            className={ui.input}
            maxLength={2000}
            value={reason}
            disabled={busy}
            onChange={(e) => setReason(e.target.value)}
          />
        </label>
        {problem}
        <div className={ui.row}>
          <button
            type="button"
            className={`${ui.button} ${ui.small}`}
            onClick={() => setDeclining(false)}
          >
            Cancel
          </button>
          <button
            type="submit"
            className={`${ui.button} ${ui.small} ${ui.primary}`}
            disabled={busy}
          >
            Decline
          </button>
        </div>
      </form>
    )
  }
  return (
    <div className={styles.decide}>
      <div className={styles.actions}>
        <label className={styles.addTo}>
          Add to
          <select
            className={ui.select}
            disabled={busy || fits.length === 0}
            value={library ?? ''}
            onChange={(e) => setPicked(Number(e.target.value))}
          >
            {fits.length === 0 && <option value="">No library for it</option>}
            {fits.map((l) => (
              <option key={l.id} value={l.id}>
                {l.name}
              </option>
            ))}
          </select>
        </label>
        {!intoFolder && profiles.length > 0 && (
          <label className={styles.addTo}>
            Quality profile
            <select
              className={ui.select}
              disabled={busy}
              value={shownProfile === undefined ? 'keep' : (shownProfile ?? '')}
              onChange={(e) => {
                const value = e.target.value
                if (value === 'keep') {
                  setProfile(undefined)
                } else {
                  setProfile(value === '' ? null : Number(value))
                }
              }}
            >
              {/* One a scan found gets the default, as nobody has monitored it yet. */}
              {alreadyThere && (
                <option value="keep">
                  {defaultName ? `Don’t change (${defaultName} if never set)` : 'Don’t change'}
                </option>
              )}
              <option value="">None</option>
              {profiles.map((p) => (
                <option key={p.id} value={p.id}>
                  {p.name}
                </option>
              ))}
            </select>
          </label>
        )}
        <div className={ui.row}>
          <button
            type="button"
            className={`${ui.button} ${ui.small}`}
            disabled={busy}
            onClick={() => setDeclining(true)}
          >
            Decline
          </button>
          <button
            type="button"
            className={`${ui.button} ${ui.small} ${ui.primary}`}
            disabled={busy || fits.length === 0}
            onClick={() => decide('approved')}
          >
            {busy ? 'Approving…' : 'Approve'}
          </button>
        </div>
      </div>
      {elsewhere && (
        <p className={styles.elsewhere}>
          It’s already in {elsewhere}.{!intoFolder && ' Approving this adds it a second time.'}
        </p>
      )}
      {intoFolder && (
        <p className={ui.muted}>
          A folder library has no Wanted list. Mark it as ready once it’s there.
        </p>
      )}
      {problem}
    </div>
  )
}
