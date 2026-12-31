import { useState } from 'react'
import styles from '../Settings.module.css'

/** A secret shown once, with a copy button. */
export function Secret({
  label,
  value,
  onDone,
}: {
  label: string
  value: string
  onDone: () => void
}) {
  const [copied, setCopied] = useState(false)
  return (
    <div className={styles.secret} role="status">
      <p className={styles.muted}>{label} It won't be shown again.</p>
      <code className={styles.code}>{value}</code>
      <div className={styles.row}>
        <button
          type="button"
          className={styles.button}
          onClick={() => navigator.clipboard?.writeText(value).then(() => setCopied(true))}
        >
          {copied ? 'Copied' : 'Copy'}
        </button>
        <button type="button" className={styles.button} onClick={onDone}>
          Done
        </button>
      </div>
    </div>
  )
}
