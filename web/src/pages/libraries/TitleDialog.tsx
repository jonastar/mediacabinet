import { useEffect, useId, useRef, useState } from 'react'
import { createPortal } from 'react-dom'
import { api, type Library, type SearchResult, type TitleCandidate } from '../../api/client'
import { useApi } from '../../api/useApi'
import { withYear } from './roots'
import styles from './TitleDialog.module.css'

/** What was chosen: a series or movie of the library, or one at the provider. */
export type TitleChoice =
  | { item_id: number; label: string }
  | { provider_id: string; label: string }

/** A title for grouping: letters and digits, lower case. */
const normalize = (s: string) => s.toLowerCase().replace(/[^\p{L}\p{N}]+/gu, '')

/**
 * Which series or movie some files are: the library's titles and the metadata
 * provider's results for one search, side by side. Nothing is added here; a
 * provider's title is added when the files are imported.
 */
export function TitleDialog({
  library,
  heading,
  initial,
  year,
  candidates,
  busy,
  error,
  onChoose,
  onClose,
}: {
  library: Library
  heading: string
  initial: string
  year?: number | null
  /** What the check found at the provider, shown until a search is made. */
  candidates: TitleCandidate[]
  busy: boolean
  error: string | null
  onChoose: (choice: TitleChoice) => void
  onClose: () => void
}) {
  const id = useId()
  const dialog = useRef<HTMLDialogElement>(null)
  const movies = library.kind === 'movies'
  const [query, setQuery] = useState(initial)
  // What was searched for at the provider; none at first when the check found
  // candidates, which stand in for a first search.
  const [searched, setSearched] = useState(candidates.length ? '' : initial.trim())
  const [chosen, setChosen] = useState<TitleChoice | null>(null)
  const search = useApi(
    searched ? `metadata-search:${library.kind}:${searched}:${year ?? ''}` : null,
    () =>
      // The year the names say helps while the search is still theirs.
      api.searchMetadata(
        movies ? 'movies' : 'tv',
        searched,
        searched === initial.trim() ? year : null,
      ),
  )
  const results: SearchResult[] | null = searched ? (search.data ?? null) : null
  const searchError = search.error?.message ?? null
  const titles = useApi(`import-titles:${library.id}`, async () =>
    movies
      ? (await api.movies(library.id)).map((m) => ({ id: m.id, title: m.title, year: m.year }))
      : (await api.series(library.id)).map((s) => ({ id: s.id, title: s.title, year: s.year })),
  )

  useEffect(() => {
    const el = dialog.current
    if (el && !el.open) {
      el.showModal()
    }
  }, [])

  const words = normalize(searched || initial)
  const inLibrary = (titles.data ?? [])
    .filter((t) => words && normalize(t.title).includes(words))
    .slice(0, 8)
  const found: { id: string; label: string; note?: string | null }[] = results
    ? results.map((r) => ({ id: r.id, label: withYear(r.title, r.year), note: r.overview }))
    : candidates.map((c) => ({ id: c.provider_id, label: c.title, note: c.reason }))
  const isChosen = (c: TitleChoice) => JSON.stringify(chosen) === JSON.stringify(c)

  return createPortal(
    <dialog
      ref={dialog}
      className={styles.dialog}
      aria-labelledby={id}
      onKeyDown={(e) => e.stopPropagation()}
      onCancel={(e) => {
        if (e.target === dialog.current) {
          e.preventDefault()
          onClose()
        }
      }}
      onClick={(e) => {
        if (e.target === dialog.current) {
          onClose()
        }
      }}
    >
      <div className={styles.head}>
        <h2 id={id}>{heading}</h2>
        <button type="button" className={styles.close} aria-label="Close" onClick={onClose}>
          ×
        </button>
      </div>
      <form
        className={styles.searchRow}
        onSubmit={(e) => {
          e.preventDefault()
          e.stopPropagation()
          setSearched(query.trim())
        }}
      >
        <label className="visually-hidden" htmlFor={`${id}-q`}>
          Search
        </label>
        <input
          id={`${id}-q`}
          className={styles.input}
          value={query}
          placeholder={movies ? 'Movie title' : 'Series title'}
          onChange={(e) => setQuery(e.target.value)}
        />
        <button type="submit" className={styles.button}>
          Search
        </button>
      </form>
      <div className={styles.body} role="radiogroup" aria-label={heading}>
        <section className={styles.section}>
          <h3>In {library.name}</h3>
          {inLibrary.length === 0 && (
            <p className={styles.muted}>
              {titles.data ? 'Nothing in the library by that name.' : 'Loading…'}
            </p>
          )}
          {inLibrary.map((t) => {
            const choice = { item_id: t.id, label: withYear(t.title, t.year) }
            return (
              <label key={t.id} className={styles.option} data-chosen={isChosen(choice)}>
                <input
                  type="radio"
                  name={`${id}-title`}
                  checked={isChosen(choice)}
                  onChange={() => setChosen(choice)}
                />
                <span>{choice.label}</span>
              </label>
            )
          })}
        </section>
        <section className={styles.section}>
          <h3>At the metadata provider · added when imported</h3>
          {searchError && <p className={styles.error}>{searchError}</p>}
          {results && found.length === 0 && <p className={styles.muted}>Nothing found.</p>}
          {search.loading && <p className={styles.muted}>Searching…</p>}
          {found.map((r) => {
            const choice = { provider_id: r.id, label: r.label }
            return (
              <label key={r.id} className={styles.option} data-chosen={isChosen(choice)}>
                <input
                  type="radio"
                  name={`${id}-title`}
                  checked={isChosen(choice)}
                  onChange={() => setChosen(choice)}
                />
                <span className={styles.optionText}>
                  <span>{r.label}</span>
                  {r.note && <span className={styles.note}>{r.note}</span>}
                </span>
              </label>
            )
          })}
        </section>
      </div>
      <div className={styles.foot}>
        {error && <span className={styles.error}>{error}</span>}
        <span className={styles.spacer} />
        <button type="button" className={styles.button} onClick={onClose}>
          Cancel
        </button>
        <button
          type="button"
          className={`${styles.button} ${styles.primary}`}
          disabled={!chosen || busy}
          onClick={() => chosen && onChoose(chosen)}
        >
          {busy ? 'Checking…' : chosen ? `Use ${chosen.label}` : 'Choose one'}
        </button>
      </div>
    </dialog>,
    document.body,
  )
}
