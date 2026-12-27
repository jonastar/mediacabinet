import { useEffect, useId, useRef, useState } from 'react'
import { api, type FeedbackKind, type FeedbackThread } from '../api/client'
import { useServerInfo } from '../api/shared'
import { browserLabel, type Draft, EMPTY_DRAFT, FEEDBACK_KINDS, screenLabel } from '../lib/feedback'
import { navigate, usePath } from '../lib/router'
import { useUser } from '../lib/session'
import { Segmented } from './Segmented'
import dialogStyles from './ReportProblem.module.css'
import styles from './Feedback.module.css'

const MESSAGE_MAX = 5000

const KINDS = (Object.keys(FEEDBACK_KINDS) as FeedbackKind[]).map((value) => ({
  value,
  label: FEEDBACK_KINDS[value],
}))

/** Asks for a bug or an idea and sends it to the developers of Media Cabinet. */
export function SendFeedback({
  draft,
  onDraft,
  onClose,
}: {
  draft: Draft
  onDraft: (draft: Draft) => void
  onClose: () => void
}) {
  const id = useId()
  const user = useUser()
  const path = usePath()
  const server = useServerInfo()
  const dialog = useRef<HTMLDialogElement>(null)
  const [include, setInclude] = useState(true)
  const [showDetails, setShowDetails] = useState(false)
  const [sending, setSending] = useState(false)
  const [sent, setSent] = useState<FeedbackThread | null>(null)
  const [error, setError] = useState<string | null>(null)
  useEffect(() => {
    const el = dialog.current
    if (el && !el.open) {
      el.showModal()
    }
  }, [])

  const version = server.data?.version ?? ''
  const browser = browserLabel(navigator.userAgent)
  const screen = screenLabel(path)
  const send = async () => {
    if (!draft.message.trim()) {
      setError('Write a message first.')
      return
    }
    setSending(true)
    setError(null)
    try {
      const { thread } = await api.sendFeedback({
        kind: draft.kind,
        message: draft.message,
        details: include ? { app: 'web', app_version: version, browser, screen } : {},
      })
      setSent(thread)
      onDraft(EMPTY_DRAFT)
    } catch (e) {
      setError(`Couldn’t send it: ${(e as Error).message}`)
    } finally {
      setSending(false)
    }
  }

  return (
    <dialog
      ref={dialog}
      className={`${dialogStyles.dialog} ${styles.dialog}`}
      aria-labelledby={id}
      // Keys here aren't for the menu it was opened from.
      onKeyDown={(e) => e.stopPropagation()}
      onCancel={(e) => {
        e.preventDefault()
        onClose()
      }}
    >
      {sent ? (
        <div className={dialogStyles.body}>
          <h2 id={id}>Thanks, it’s sent</h2>
          <p className={dialogStyles.sent}>
            {user.role === 'guest'
              ? 'You’re a guest here, so you won’t see a reply.'
              : 'If the developers reply, you’ll see it in My feedback.'}
          </p>
          <div className={dialogStyles.foot}>
            {user.role !== 'guest' && (
              <button
                type="button"
                className={dialogStyles.button}
                onClick={() => {
                  onClose()
                  navigate(`/feedback/${sent.id}`)
                }}
              >
                View it
              </button>
            )}
            <button
              type="button"
              className={`${dialogStyles.button} ${dialogStyles.send}`}
              onClick={onClose}
            >
              Close
            </button>
          </div>
        </div>
      ) : (
        <form
          className={dialogStyles.body}
          noValidate
          onSubmit={(e) => {
            e.preventDefault()
            void send()
          }}
        >
          <h2 id={id}>Send feedback</h2>
          <p className={dialogStyles.sent}>
            This goes to the developers of Media Cabinet. For a problem with a movie or episode, use{' '}
            <b>Report a problem</b> on its page.
          </p>
          <Segmented
            variant="pills"
            label="What is it?"
            options={KINDS}
            value={draft.kind}
            onChange={(kind) => onDraft({ ...draft, kind })}
          />
          <label className={dialogStyles.note}>
            Message
            <textarea
              rows={5}
              maxLength={MESSAGE_MAX}
              value={draft.message}
              disabled={sending}
              onChange={(e) => {
                setError(null)
                onDraft({ ...draft, message: e.target.value })
              }}
            />
          </label>
          <div className={styles.include}>
            <label>
              <input
                type="checkbox"
                checked={include}
                onChange={(e) => setInclude(e.target.checked)}
              />
              Include technical details
            </label>
            <button
              type="button"
              className={styles.show}
              aria-expanded={showDetails}
              aria-label={showDetails ? 'Hide technical details' : 'Show technical details'}
              onClick={() => setShowDetails(!showDetails)}
            >
              {showDetails ? 'Hide' : 'Show'}
            </button>
          </div>
          {showDetails && (
            <dl className={styles.details}>
              <dt>App</dt>
              <dd>Web, {version}</dd>
              <dt>Server</dt>
              <dd>{version}</dd>
              <dt>Browser</dt>
              <dd>{browser}</dd>
              <dt>Page</dt>
              <dd>{screen}</dd>
            </dl>
          )}
          {error && (
            <p className={dialogStyles.error} role="alert">
              {error}
            </p>
          )}
          <div className={dialogStyles.foot}>
            <button type="button" className={dialogStyles.button} onClick={onClose}>
              Cancel
            </button>
            <button
              type="submit"
              className={`${dialogStyles.button} ${dialogStyles.send}`}
              disabled={sending}
            >
              {sending ? 'Sending…' : 'Send'}
            </button>
          </div>
        </form>
      )}
    </dialog>
  )
}
