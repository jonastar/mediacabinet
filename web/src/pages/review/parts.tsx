import type { Candidate, PathPiece } from '../../api/client'
import { Confidence } from './Confidence'
import { ProviderLink } from './ProviderLink'
import styles from './Review.module.css'

/** Pieces of the review queue's detail panel, shared with the import tool. */

export interface Fact {
  k: string
  v: string
  src: string
  /** It's why the match is uncertain. */
  warn?: boolean
}

export function PathLine({ pieces }: { pieces: PathPiece[] }) {
  return (
    <p className={styles.path}>
      {pieces.map((p, i) => (
        <span key={i}>
          {i > 0 && <span className={styles.slash}>/</span>}
          <span className={`${styles.seg} ${styles[p.role] ?? ''}`}>{p.text}</span>
        </span>
      ))}
    </p>
  )
}

export function Facts({ facts }: { facts: Fact[] }) {
  return (
    <div className={styles.facts}>
      {facts.map((f) => (
        <div key={f.k} className={`${styles.fact} ${f.warn ? styles.factWarn : ''}`}>
          <span className={styles.factKey}>{f.k}</span>
          <span className={styles.factValue}>{f.v}</span>
          <span className={styles.factSource}>{f.src}</span>
        </div>
      ))}
    </div>
  )
}

const SOURCES: Record<string, string> = {
  parser: 'parser',
  path_id: 'ID in path',
  nfo: '.nfo',
  search: 'title search',
  ai: 'ai tie-break',
}

export function Candidates({
  candidates,
  picked,
  onPick,
}: {
  candidates: Candidate[]
  picked: number | null
  onPick: (id: number) => void
}) {
  return (
    <fieldset className={styles.candidates}>
      <legend className={styles.label}>Candidates</legend>
      {candidates.map((c) => (
        <label key={c.id} className={styles.candidate}>
          <input
            type="radio"
            name="candidate"
            checked={picked === c.id}
            onChange={() => onPick(c.id)}
          />
          <span className={styles.candidateText}>
            <span className={styles.candidateTitle}>
              {c.title}
              <ProviderLink url={c.url} />
            </span>
            {c.description && <span className={styles.candidateDescription}>{c.description}</span>}
            <span className={styles.candidateReason}>{c.reason}</span>
          </span>
          <Confidence confidence={c.confidence} source={SOURCES[c.source] ?? c.source} />
        </label>
      ))}
    </fieldset>
  )
}
