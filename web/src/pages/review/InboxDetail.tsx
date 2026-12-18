import { useState } from 'react'
import { api, type InboxReview, type PathPiece } from '../../api/client'
import { bytes } from '../../core/labels'
import { withYear } from '../libraries/roots'
import { TRANSFER_NOTE } from '../libraries/transfer'
import { FileMatch } from './FileMatch'
import type { Match } from './match'
import { Facts, PathLine, type Fact } from './parts'
import styles from './Review.module.css'

/** The series or movie and episodes the inbox took it to be, if it said. */
function thought(f: InboxReview): Match | null {
  if (f.item_id == null || !f.item_title) {
    return null
  }
  const name = withYear(f.item_title, f.item_year)
  if (f.kind === 'movies') {
    return { items: [f.item_id], label: name }
  }
  if (f.episodes.length === 0) {
    return null
  }
  const eps = f.episodes.map((e) => e.label).join(' + ')
  const title = f.episodes.length === 1 && f.episodes[0].title ? ` · ${f.episodes[0].title}` : ''
  return { items: f.episodes.map((e) => e.id), label: `${name} · ${eps}${title}` }
}

function pieces(relativePath: string): PathPiece[] {
  const parts = relativePath.split('/')
  return parts.map((text, i) => ({ text, role: i === parts.length - 1 ? 'file' : 'below' }))
}

/** An inbox file the inbox couldn't import alone: import it as something, or ignore it. */
export function InboxDetail({ file: f, onDone }: { file: InboxReview; onDone: () => void }) {
  const guess = thought(f)
  const [choosing, setChoosing] = useState(guess == null)
  /** A match whose items already have a file: replace it, or keep both? */
  const [pending, setPending] = useState<Match | null>(
    f.issue === 'has_file' && guess ? { ...guess, hasFile: true } : null,
  )
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState<string | null>(null)

  const act = async (action: () => Promise<unknown>) => {
    setBusy(true)
    setError(null)
    try {
      await action()
      onDone()
    } catch (e) {
      setError((e as Error).message)
    } finally {
      setBusy(false)
    }
  }
  const importAs = (m: Match, replace: boolean) =>
    act(() => api.importInboxFile(f.id, m.items, replace))
  const chosen = (m: Match) => {
    if (m.hasFile) {
      setPending(m)
      setChoosing(false)
    } else {
      importAs(m, false)
    }
  }

  const facts: Fact[] = [
    { k: 'Title', v: f.hints.title || '—', src: 'from the name' },
    {
      k: 'Year hint',
      v: f.hints.year ? String(f.hints.year) : 'none',
      src: f.hints.year ? 'from the name' : '',
    },
    { k: 'Size', v: bytes(f.size), src: '' },
  ]
  if (f.hints.season != null) {
    facts.splice(2, 0, { k: 'Season', v: String(f.hints.season), src: 'from the name' })
  }
  const anyway = f.issue === 'short' || f.issue === 'unreadable' || f.issue === 'failed'
  const series =
    f.issue === 'episode' && f.item_id != null && f.item_title
      ? { id: f.item_id, title: withYear(f.item_title, f.item_year) }
      : null

  return (
    <section aria-labelledby="review-detail" className={styles.detail}>
      <div className={styles.detailHead}>
        <h2 id="review-detail" className={styles.label}>
          Inbox file
        </h2>
        <PathLine pieces={pieces(f.relative_path)} />
        <p className={styles.context}>
          Inbox of {f.library_name} <code>{f.inbox_path}</code>
        </p>
      </div>
      <Facts facts={facts} />
      <div className={styles.why}>
        {f.reason} {TRANSFER_NOTE[f.transfer]}
      </div>

      {pending ? (
        <div className={styles.picker}>
          <p>
            <b>{pending.label}</b> already has a file.
          </p>
          <div className={styles.row}>
            <button
              type="button"
              className={`${styles.button} ${styles.primary}`}
              disabled={busy}
              onClick={() => importAs(pending, false)}
            >
              Keep both
            </button>
            <button
              type="button"
              className={styles.button}
              disabled={busy}
              title="The existing file is deleted."
              onClick={() => importAs(pending, true)}
            >
              Replace it
            </button>
            <button
              type="button"
              className={styles.linkButton}
              disabled={busy}
              onClick={() => {
                setPending(null)
                setChoosing(true)
              }}
            >
              It’s something else
            </button>
          </div>
        </div>
      ) : choosing ? (
        <FileMatch
          libraryId={f.library_id}
          kind={f.kind === 'movies' ? 'movies' : 'tv'}
          relativePath={f.relative_path}
          hints={f.hints}
          series={series}
          candidates={f.candidates.length > 0 ? f.candidates : undefined}
          action="Import"
          busy={busy}
          onMatch={chosen}
        />
      ) : (
        guess && (
          <div className={styles.picker}>
            <p>
              Probably <b>{guess.label}</b>.
            </p>
            <div className={styles.row}>
              <button
                type="button"
                className={`${styles.button} ${styles.primary}`}
                disabled={busy}
                onClick={() => importAs(guess, false)}
              >
                {anyway ? 'Import anyway' : 'Import'}
              </button>
              <button
                type="button"
                className={styles.linkButton}
                disabled={busy}
                onClick={() => setChoosing(true)}
              >
                It’s something else
              </button>
            </div>
          </div>
        )
      )}
      {error && (
        <p className={styles.error} role="alert">
          {error}
        </p>
      )}
      <div className={styles.actions}>
        <button
          type="button"
          className={styles.button}
          disabled={busy}
          title="It stays in the inbox, and isn’t offered again."
          onClick={() => act(() => api.ignoreInboxFile(f.id))}
        >
          Ignore
        </button>
      </div>
    </section>
  )
}
