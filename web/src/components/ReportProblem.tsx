import { useEffect, useId, useRef, useState } from 'react'
import { api, type FlagReason, type Problem } from '../api/client'
import { clock } from '../core/labels'
import { FLAG_REASONS, problemLine } from '../lib/reports'
import styles from './ReportProblem.module.css'

/** Where in which file, when reporting from the player. */
export interface Playing {
  fileId: number
  positionSeconds: number
}

/**
 * Asks what's wrong with a movie or episode and flags it for an admin. From the
 * player it sends the file and the position too; the server adds the app.
 */
export function ReportDialog({
  itemId,
  title,
  playing,
  onClose,
  onSent,
}: {
  itemId: number
  title: string
  playing?: Playing
  onClose: () => void
  onSent?: (problem: Problem) => void
}) {
  const id = useId()
  const dialog = useRef<HTMLDialogElement>(null)
  const [reason, setReason] = useState<FlagReason>('wont_play')
  const [note, setNote] = useState('')
  const [sending, setSending] = useState(false)
  const [sent, setSent] = useState(false)
  const [error, setError] = useState<string | null>(null)
  useEffect(() => {
    const el = dialog.current
    if (el && !el.open) {
      el.showModal()
    }
  }, [])
  const send = async () => {
    setSending(true)
    setError(null)
    try {
      const problem = await api.reportProblem(itemId, {
        reason,
        note: note.trim() || undefined,
        file_id: playing?.fileId,
        position_seconds: playing?.positionSeconds,
      })
      setSent(true)
      onSent?.(problem)
    } catch (e) {
      setError(`Couldn’t send it: ${(e as Error).message}`)
    } finally {
      setSending(false)
    }
  }
  return (
    <dialog
      ref={dialog}
      className={styles.dialog}
      aria-labelledby={id}
      // Keys here aren't for the player behind it.
      onKeyDown={(e) => e.stopPropagation()}
      onCancel={(e) => {
        e.preventDefault()
        onClose()
      }}
    >
      {sent ? (
        <div className={styles.body}>
          <h2 id={id}>Thanks, it’s reported</h2>
          <p className={styles.sent}>An admin will take a look at {title}.</p>
          <div className={styles.foot}>
            <button type="button" className={`${styles.button} ${styles.send}`} onClick={onClose}>
              Close
            </button>
          </div>
        </div>
      ) : (
        <form
          className={styles.body}
          onSubmit={(e) => {
            e.preventDefault()
            void send()
          }}
        >
          <h2 id={id}>What’s wrong with {title}?</h2>
          <fieldset className={styles.reasons} disabled={sending}>
            <legend className="visually-hidden">Reason</legend>
            {(Object.keys(FLAG_REASONS) as FlagReason[]).map((r) => (
              <label key={r} className={styles.reason}>
                <input
                  type="radio"
                  name="report-reason"
                  checked={reason === r}
                  onChange={() => setReason(r)}
                />
                {FLAG_REASONS[r].long}
              </label>
            ))}
          </fieldset>
          <label className={styles.note}>
            What happened? (optional)
            <textarea
              rows={3}
              maxLength={2000}
              value={note}
              disabled={sending}
              onChange={(e) => setNote(e.target.value)}
            />
          </label>
          {error && (
            <p className={styles.error} role="alert">
              {error}
            </p>
          )}
          <div className={styles.foot}>
            <span>
              {playing
                ? `Sends where you stopped (${clock(playing.positionSeconds)}) and which app.`
                : 'Sends which app you’re using.'}
            </span>
            <button type="button" className={styles.button} onClick={onClose}>
              Cancel
            </button>
            <button type="submit" className={`${styles.button} ${styles.send}`} disabled={sending}>
              {sending ? 'Sending…' : 'Send'}
            </button>
          </div>
        </form>
      )}
    </dialog>
  )
}

/** Opens the dialog for a movie or episode. */
export function ReportButton({
  itemId,
  title,
  className,
  onSent,
}: {
  itemId: number
  title: string
  className: string
  onSent?: () => void
}) {
  const [open, setOpen] = useState(false)
  return (
    <>
      <button type="button" className={className} onClick={() => setOpen(true)}>
        Report a problem
      </button>
      {open && (
        <ReportDialog
          itemId={itemId}
          title={title}
          onClose={() => setOpen(false)}
          onSent={onSent}
        />
      )}
    </>
  )
}

/** Shows that someone reported a problem with the item and it isn't fixed yet. */
export function ProblemNotice({ problem }: { problem: Problem }) {
  const { what, who } = problemLine(problem)
  return (
    <p className={styles.notice} role="status">
      <WarningIcon />
      <span>
        <b>{what}</b> · {who}. An admin will take a look.
      </span>
    </p>
  )
}

function WarningIcon() {
  return (
    <svg viewBox="0 0 24 24" width="18" height="18" aria-hidden="true">
      <path
        d="M12 3 2 21h20L12 3Zm0 6v5m0 3v.5"
        fill="none"
        stroke="currentColor"
        strokeWidth="2"
        strokeLinecap="round"
        strokeLinejoin="round"
      />
    </svg>
  )
}
