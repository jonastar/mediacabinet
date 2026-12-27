import { useEffect, useState } from 'react'
import { api, type FeedbackMessage, type FeedbackThread } from '../api/client'
import { useMyFeedback, useServerInfo } from '../api/shared'
import { useApi } from '../api/useApi'
import { BackIcon } from '../components/Icons'
import { Link } from '../components/Link'
import { SendFeedback } from '../components/SendFeedback'
import { Failed, Loading } from '../components/Status'
import {
  type Draft,
  EMPTY_DRAFT,
  FEEDBACK_KINDS,
  feedbackBadge,
  isFinished,
  statusLine,
} from '../lib/feedback'
import { ago, dayTimeLabel } from '../lib/format'
import { useLiveEvents } from '../lib/live'
import dialogStyles from '../components/ReportProblem.module.css'
import styles from '../components/Feedback.module.css'
import page from './Settings.module.css'

/** What you've sent to the developers of Media Cabinet, and what they answered. */
export function FeedbackPage() {
  const feedback = useMyFeedback()
  const server = useServerInfo()
  const [draft, setDraft] = useState<Draft>(EMPTY_DRAFT)
  const [sending, setSending] = useState(false)
  useRefresh()
  return (
    <div className={page.page}>
      <div className={`${page.inner} ${styles.inner}`}>
        <div className={styles.top}>
          <h1>My feedback</h1>
          {server.data?.feedback && (
            <button
              type="button"
              className={`${page.button} ${page.primary}`}
              onClick={() => setSending(true)}
            >
              Send feedback
            </button>
          )}
        </div>
        {feedback.error && <Failed error={feedback.error} onRetry={feedback.reload} />}
        {feedback.loading && <Loading />}
        {feedback.data?.length === 0 && (
          <p className={page.muted}>You haven’t sent any feedback yet.</p>
        )}
        {feedback.data && feedback.data.length > 0 && (
          <ul className={styles.list}>
            {feedback.data.map((t) => (
              <li key={t.id}>
                <Row thread={t} />
              </li>
            ))}
          </ul>
        )}
      </div>
      {sending && (
        <SendFeedback draft={draft} onDraft={setDraft} onClose={() => setSending(false)} />
      )}
    </div>
  )
}

/** Has the server ask for news now; `feedback.changed` tells when there is some. */
function useRefresh() {
  useEffect(() => {
    // Without it, news comes a little later.
    api.refreshFeedback().catch(() => {})
  }, [])
}

function Row({ thread: t }: { thread: FeedbackThread }) {
  return (
    <Link to={`/feedback/${t.id}`} className={`${styles.row} ${t.unread ? styles.unread : ''}`}>
      {t.unread && <span className={styles.new} role="img" aria-label="New" />}
      <span className={styles.rowText}>
        <span className={styles.title}>{t.title}</span>
        <span className={styles.meta}>
          {FEEDBACK_KINDS[t.kind]} · {t.sent ? ago(t.updated_at) : 'the server will try again soon'}
        </span>
      </span>
      <StatusBadge thread={t} />
    </Link>
  )
}

function StatusBadge({ thread }: { thread: FeedbackThread }) {
  const badge = feedbackBadge(thread)
  return badge && <span className={`${styles.badge} ${styles[badge.tone]}`}>{badge.label}</span>
}

/** One thread, with a box to reply in. */
export function FeedbackThreadPage({ id }: { id: number }) {
  const conversation = useApi(`feedback-${id}`, () => api.feedbackThread(id))
  const server = useServerInfo()
  const unread = conversation.data?.thread.unread
  useRefresh()
  useLiveEvents(['feedback.changed'], conversation.reload)
  useEffect(() => {
    if (unread) {
      api.feedbackSeen(id).catch(() => {})
    }
  }, [id, unread])
  const data = conversation.data
  return (
    <div className={page.page}>
      <div className={`${page.inner} ${styles.inner}`}>
        <Link to="/feedback" className={styles.back}>
          <BackIcon />
          My feedback
        </Link>
        {conversation.error && <Failed error={conversation.error} onRetry={conversation.reload} />}
        {conversation.loading && <Loading />}
        {data && (
          <>
            <div className={styles.threadHead}>
              <h1>{data.thread.title}</h1>
              <StatusBadge thread={data.thread} />
            </div>
            <ol className={styles.messages}>
              {data.messages.map((m) => (
                <Message key={m.id} message={m} thread={data.thread} />
              ))}
            </ol>
            {data.thread.gone ? (
              <p className={page.muted}>
                The developers have deleted this thread, so you can’t reply to it.
              </p>
            ) : (
              server.data?.feedback && <Reply thread={data.thread} onSent={conversation.reload} />
            )}
          </>
        )}
      </div>
    </div>
  )
}

function Message({ message: m, thread }: { message: FeedbackMessage; thread: FeedbackThread }) {
  if (m.author === 'status') {
    return (
      <li className={styles.status}>
        {statusLine(thread.kind, m)} · {dayTimeLabel(m.created_at)}
      </li>
    )
  }
  return (
    <li className={`${styles.message} ${styles[m.author]}`}>
      <p className={styles.who}>
        <b>{m.author === 'user' ? 'You' : 'Developer'}</b>
        {m.sent ? dayTimeLabel(m.created_at) : 'Not sent yet'}
      </p>
      <p className={styles.text}>{m.text}</p>
    </li>
  )
}

function Reply({ thread, onSent }: { thread: FeedbackThread; onSent: () => Promise<void> }) {
  const [text, setText] = useState('')
  const [sending, setSending] = useState(false)
  const [error, setError] = useState<string | null>(null)
  const send = async () => {
    setSending(true)
    setError(null)
    try {
      await api.replyToFeedback(thread.id, text)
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
        Reply
        <textarea
          rows={3}
          maxLength={5000}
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
        {isFinished(thread.state) && <span>Replying opens it again.</span>}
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
