import { useState } from 'react'
import { api, type Candidate, type TitleCandidate } from '../../api/client'
import { useApi } from '../../api/useApi'
import { withYear } from '../libraries/roots'
import { matchOf, type Match } from './match'
import { Candidates } from './parts'
import { EpisodePicker, SearchPicker } from './Pickers'
import styles from './Review.module.css'

/** The provider's results as the review queue shows candidates; IDs are positions. */
function shown(candidates: TitleCandidate[]): Candidate[] {
  return candidates.map((c, i) => ({
    id: i,
    provider: null,
    provider_value: c.provider_id,
    item_id: null,
    title: c.title,
    confidence: c.confidence,
    source: 'search',
    reason: c.reason,
    url: c.url,
    description: c.overview,
  }))
}

type Mode = 'candidates' | 'search' | 'library' | 'episodes'

/**
 * Choosing what a file is, for the import tool and inbox files in the review
 * queue: one of the provider's closest results, a search, or a title already
 * in the library. A title from the provider is added to the library when it's
 * chosen. A series whose episode the name doesn't say asks for the episodes.
 */
export function FileMatch({
  libraryId,
  kind,
  relativePath,
  hints,
  series: knownSeries,
  candidates: given,
  action,
  busy,
  onMatch,
}: {
  libraryId: number
  kind: 'tv' | 'movies'
  /** Below the folder looked at, or the inbox. */
  relativePath: string
  /** What the path says, to start a search with. */
  hints: { title: string; year?: number | null }
  /** The series it's known to be, when only the episodes are missing. */
  series?: { id: number; title: string } | null
  /** The provider's closest results, if already known; otherwise they're looked up. */
  candidates?: Candidate[]
  /** What choosing says, e.g. "Import" or "Use this". */
  action: string
  busy?: boolean
  onMatch: (match: Match) => void
}) {
  const isMovies = kind === 'movies'
  const noun = isMovies ? 'movie' : 'series'
  const [series, setSeries] = useState(knownSeries ?? null)
  const looked = useApi(
    given || series ? null : `import-identify:${libraryId}:${relativePath}`,
    () => api.identifyImport(libraryId, relativePath),
  )
  const candidates = given ?? (looked.data ? shown(looked.data) : [])
  const [mode, setMode] = useState<Mode | null>(series ? 'episodes' : null)
  const current: Mode =
    mode ?? (candidates.length > 0 ? 'candidates' : looked.loading ? 'candidates' : 'search')
  const [picked, setPicked] = useState<number | null>(null)
  const chosen = picked ?? candidates[0]?.id ?? null
  const [working, setWorking] = useState(false)
  const [error, setError] = useState<string | null>(null)

  /** Once the series or movie is known: the episodes from the name, or ask for them. */
  const use = async (title: { provider_id: string } | { item_id: number }) => {
    setWorking(true)
    setError(null)
    try {
      const guess = await api.guessImport(libraryId, title, relativePath)
      const match = matchOf(guess)
      if (match) {
        onMatch(match)
      } else {
        setSeries({ id: guess.item_id, title: withYear(guess.title, guess.year) })
        setMode('episodes')
      }
    } catch (e) {
      setError((e as Error).message)
    } finally {
      setWorking(false)
    }
  }

  const disabled = busy || working
  const switches: { mode: Mode; label: string }[] = [
    ...(candidates.length > 0 ? [{ mode: 'candidates' as Mode, label: 'Closest results' }] : []),
    { mode: 'search', label: 'Search' },
    { mode: 'library', label: `A ${noun} in the library` },
  ]

  return (
    <div className={styles.fileMatch}>
      {current === 'episodes' && series ? (
        <>
          <p className={styles.muted}>
            {series.title}: the name doesn’t say which episode. Choose it, or several for a
            multi-episode file.
          </p>
          <EpisodePicker
            seriesId={series.id}
            action={action}
            disabled={disabled}
            onPick={(items, labels) =>
              onMatch({ items, label: `${series.title} · ${labels.join(' + ')}` })
            }
          />
        </>
      ) : current === 'candidates' ? (
        looked.loading ? (
          <p className={styles.muted}>Looking it up…</p>
        ) : (
          <>
            <Candidates candidates={candidates} picked={chosen} onPick={setPicked} />
            <div className={styles.row}>
              <button
                type="button"
                className={`${styles.button} ${styles.primary}`}
                disabled={disabled || chosen == null}
                onClick={() => {
                  const c = candidates.find((x) => x.id === chosen)
                  if (c?.provider_value) {
                    use({ provider_id: c.provider_value })
                  }
                }}
              >
                {working ? 'Adding…' : action}
              </button>
              <span className={styles.muted}>
                Adds the {noun} to the library if it isn’t there.
              </span>
            </div>
          </>
        )
      ) : current === 'search' ? (
        <>
          {looked.error && <p className={styles.muted}>{looked.error.message}</p>}
          <SearchPicker
            kind={kind}
            initial={hints.title}
            year={hints.year}
            onPick={(r) => use({ provider_id: r.id })}
          />
        </>
      ) : (
        <LibraryTitle
          libraryId={libraryId}
          isMovies={isMovies}
          disabled={disabled}
          onPick={(id) => use({ item_id: id })}
        />
      )}
      {error && (
        <p className={styles.error} role="alert">
          {error}
        </p>
      )}
      <div className={styles.row}>
        {switches
          .filter((s) => s.mode !== current)
          .map((s) => (
            <button
              key={s.mode}
              type="button"
              className={styles.linkButton}
              disabled={disabled}
              onClick={() => setMode(s.mode)}
            >
              {s.label}
            </button>
          ))}
      </div>
    </div>
  )
}

/** A series or movie already in the library. */
function LibraryTitle({
  libraryId,
  isMovies,
  disabled,
  onPick,
}: {
  libraryId: number
  isMovies: boolean
  disabled?: boolean
  onPick: (id: number) => void
}) {
  const titles = useApi(`import-titles:${libraryId}`, async () =>
    isMovies
      ? (await api.movies(libraryId)).map((m) => ({ id: m.id, title: m.title, year: m.year }))
      : (await api.series(libraryId)).map((s) => ({ id: s.id, title: s.title, year: s.year })),
  )
  return (
    <select
      className={styles.input}
      aria-label={isMovies ? 'Movie' : 'Series'}
      value=""
      disabled={disabled}
      onChange={(e) => {
        const id = Number(e.target.value)
        if (id) {
          onPick(id)
        }
      }}
    >
      <option value="">
        {titles.data
          ? `Choose a ${isMovies ? 'movie' : 'series'}…`
          : titles.error
            ? titles.error.message
            : 'Loading…'}
      </option>
      {titles.data?.map((t) => (
        <option key={t.id} value={t.id}>
          {withYear(t.title, t.year)}
        </option>
      ))}
    </select>
  )
}
