import styles from './Review.module.css'

const pct = (c: number) => `${Math.round(c * 100)}%`

const barColor = (c: number) =>
  c >= 0.85
    ? 'var(--state-available)'
    : c >= 0.5
      ? 'var(--state-attention)'
      : 'var(--state-missing)'

/** How sure the matcher is of a candidate, as a number and a bar; `source` is where it came from. */
export function Confidence({ confidence, source }: { confidence: number; source?: string }) {
  return (
    <span className={styles.confidence}>
      <span className={styles.confidenceLine}>
        {source != null && <span>{source}</span>}
        <b>{pct(confidence)}</b>
      </span>
      <span className={styles.bar} aria-hidden="true">
        <span style={{ width: pct(confidence), background: barColor(confidence) }} />
      </span>
    </span>
  )
}
