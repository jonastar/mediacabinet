import { useState } from 'react'
import { api, type RequestComment } from '../api/client'
import { useApi } from '../api/useApi'
import { BackIcon } from '../components/Icons'
import { Link } from '../components/Link'
import { Failed, Loading } from '../components/Status'
import { dayTimeLabel } from '../lib/format'
import { useLiveEvents } from '../lib/live'
import { REQUEST_CHANGES } from '../lib/reports'
import { itemPath, navigate } from '../lib/router'
import { useUser } from '../lib/session'
import feedback from '../components/Feedback.module.css'
import dialogStyles from '../components/ReportProblem.module.css'
import { NotFoundPage } from './NotFoundPage'
import {
  AskButton,
  Decide,
  RequestDetails,
  RequestList,
  StateBadge,
  VoteButton,
} from './RequestList'
import styles from './RequestList.module.css'
import page from './Settings.module.css'
import { useApprovalProfiles } from './useApprovalProfiles'

/** What everyone asked for. Not for guests. */
export function RequestsPage() {
  if (useUser().role === 'guest') {
    return <NotFoundPage />
  }
  return (
    <div className={page.page}>
      <div className={`${page.inner} ${feedback.inner} ${styles.inner}`}>
        <div className={feedback.top}>
          <h1>Requests</h1>
          <AskButton />
        </div>
        <RequestList path="/requests" />
      </div>
    </div>
  )
}

/** One request, and what people say about it. */
export function RequestPage({ id }: { id: number }) {
  const guest = useUser().role === 'guest'
  const profiles = useApprovalProfiles()
  const thread = useApi(guest ? null : `request-${id}`, () => api.requestThread(id))
  const [error, setError] = useState<string | null>(null)
  useLiveEvents(REQUEST_CHANGES, thread.reload)
  if (guest) {
    return <NotFoundPage />
  }
  const r = thread.data?.request
  const takeBack = async () => {
    setError(null)
    try {
      await api.withdrawRequest(id)
      navigate('/requests')
    } catch (e) {
      setError(`Couldn’t take it back: ${(e as Error).message}`)
    }
  }
  const remove = async (comment: number) => {
    setError(null)
    try {
      await api.deleteRequestComment(id, comment)
      await thread.reload()
    } catch (e) {
      setError(`Couldn’t delete it: ${(e as Error).message}`)
    }
  }
  return (
    <div className={page.page}>
      <div className={`${page.inner} ${feedback.inner}`}>
        <Link to="/requests" className={feedback.back}>
          <BackIcon />
          Requests
        </Link>
        {/* Also when it's taken back while open. */}
        {thread.error && <Failed error={thread.error} onRetry={thread.reload} />}
        {thread.loading && <Loading />}
        {r && !thread.error && (
          <>
            <div className={styles.head}>
              <VoteButton request={r} onChanged={thread.reload} />
              <div className={styles.about}>
                <div className={feedback.threadHead}>
                  <h1>
                    {r.title}
                    {r.year && ` (${r.year})`}
                  </h1>
                  <StateBadge request={r} />
                </div>
                <RequestDetails request={r} />
                {r.item_id != null && r.library_id != null && (
                  <Link to={itemPath(r.item_id, r.library_id)} className={styles.link}>
                    Open it in the library
                  </Link>
                )}
              </div>
              {r.mine && r.state === 'pending' && (
                <button type="button" className={page.button} onClick={takeBack}>
                  {r.votes > 1 ? 'Take back my vote' : 'Take back'}
                </button>
              )}
              <Decide request={r} profiles={profiles} onDecided={thread.reload} />
            </div>
            {error && (
              <p className={dialogStyles.error} role="alert">
                {error}
              </p>
            )}
            {thread.data?.comments.length === 0 && <p className={page.muted}>No comments yet.</p>}
            <ol className={feedback.messages} aria-label="Comments">
              {thread.data?.comments.map((c) => (
                <Comment key={c.id} comment={c} onDelete={() => remove(c.id)} />
              ))}
            </ol>
            <CommentForm id={id} onSent={thread.reload} />
          </>
        )}
      </div>
    </div>
  )
}

function Comment({ comment: c, onDelete }: { comment: RequestComment; onDelete: () => void }) {
  const admin = useUser().role === 'admin'
  const side = c.mine ? feedback.user : c.admin ? feedback.developer : styles.other
  return (
    <li className={`${feedback.message} ${side}`}>
      <p className={feedback.who}>
        <b>{c.mine ? 'You' : (c.author ?? (c.asker ? 'Who asked' : 'A removed user'))}</b>
        {c.admin && !c.mine && 'Admin'}
        {c.asker && !c.mine && c.author && 'Asked for it'}
        <span>{dayTimeLabel(c.created_at)}</span>
        {(c.mine || admin) && (
          <button type="button" className={styles.delete} onClick={onDelete}>
            Delete
          </button>
        )}
      </p>
      <p className={feedback.text}>{c.text}</p>
    </li>
  )
}

function CommentForm({ id, onSent }: { id: number; onSent: () => Promise<void> }) {
  const [text, setText] = useState('')
  const [sending, setSending] = useState(false)
  const [error, setError] = useState<string | null>(null)
  const send = async () => {
    setSending(true)
    setError(null)
    try {
      await api.commentOnRequest(id, text)
      setText('')
      await onSent()
    } catch (e) {
      setError(`Couldn’t send it: ${(e as Error).message}`)
    } finally {
      setSending(false)
    }
  }
  return (
    <form
      className={dialogStyles.body}
      onSubmit={(e) => {
        e.preventDefault()
        void send()
      }}
    >
      <label className={dialogStyles.note}>
        Comment
        <textarea
          rows={3}
          maxLength={2000}
          value={text}
          disabled={sending}
          onChange={(e) => setText(e.target.value)}
        />
      </label>
      {error && (
        <p className={dialogStyles.error} role="alert">
          {error}
        </p>
      )}
      <div className={dialogStyles.foot}>
        <button
          type="submit"
          className={`${dialogStyles.button} ${dialogStyles.send}`}
          disabled={sending || !text.trim()}
        >
          {sending ? 'Sending…' : 'Send'}
        </button>
      </div>
    </form>
  )
}
