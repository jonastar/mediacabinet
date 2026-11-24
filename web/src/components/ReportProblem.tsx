import { useEffect, useId, useRef, useState } from 'react'
import { FLAG_REASONS, FLAGS_TODO, type FlagReason } from '../lib/reports'
import styles from './ReportProblem.module.css'

/**
 * Asks what's wrong with a title, to flag it for an admin. A placeholder: it can
 * be filled in but not sent yet. TODO: send it, with the position and the app.
 */
export function ReportDialog({
  title,
  position,
  onClose,
}: {
  title: string
  /** Where they stopped, as a clock; only while playing. */
  position?: string
  onClose: () => void
}) {
  const id = useId()
  const dialog = useRef<HTMLDialogElement>(null)
  const [reason, setReason] = useState<FlagReason>('wont_play')
  useEffect(() => {
    const el = dialog.current
    if (el && !el.open) {
      el.showModal()
    }
  }, [])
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
      <div className={styles.body}>
        <h2 id={id}>What’s wrong with {title}?</h2>
        <fieldset className={styles.reasons}>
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
          Anything else? (optional)
          <textarea rows={2} />
        </label>
        <div className={styles.foot}>
          <span>
            {position
              ? `Sends where you stopped (${position}) and which app.`
              : 'Sends which app you’re using.'}
          </span>
          <button type="button" className={styles.button} onClick={onClose}>
            Cancel
          </button>
          <button
            type="button"
            className={`${styles.button} ${styles.send}`}
            disabled
            title={FLAGS_TODO}
          >
            Send
          </button>
        </div>
      </div>
    </dialog>
  )
}

/** Opens the dialog for a title. */
export function ReportButton({ title, className }: { title: string; className: string }) {
  const [open, setOpen] = useState(false)
  return (
    <>
      <button type="button" className={className} onClick={() => setOpen(true)}>
        Report a problem
      </button>
      {open && <ReportDialog title={title} onClose={() => setOpen(false)} />}
    </>
  )
}
