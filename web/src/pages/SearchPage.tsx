import { useState } from 'react'
import { api } from '../api/client'
import { useApi } from '../api/useApi'
import { Link } from '../components/Link'
import { RequestDialog } from '../components/RequestTitle'
import { MoviePoster, Poster } from '../components/Poster'
import { Failed, Loading } from '../components/Status'
import { episodeLabel } from '../lib/format'
import { useMode } from '../lib/prefs'
import { episodePath, navigate, useQueryParam } from '../lib/router'
import { useUser } from '../lib/session'
import styles from './Page.module.css'

export function SearchPage() {
  const [mode] = useMode()
  const q = useQueryParam('q') ?? ''
  const guest = useUser().role === 'guest'
  const [asking, setAsking] = useState(false)
  const [draft, setDraft] = useState(q)
  // A search from the top bar changes `q` without remounting this page.
  const [searched, setSearched] = useState(q)
  if (q !== searched) {
    setSearched(q)
    setDraft(q)
  }
  const results = useApi(q ? `search:${q}` : null, () => api.search(q))
  const r = results.data
  const empty = r && r.series.length + r.movies.length + r.episodes.length === 0

  return (
    <div className={styles.page}>
      <h1 className={styles.title}>Search</h1>
      <form
        role="search"
        onSubmit={(e) => {
          e.preventDefault()
          navigate(`/search?q=${encodeURIComponent(draft.trim())}`)
        }}
      >
        <label htmlFor="search-q" className="visually-hidden">
          Search
        </label>
        <input
          id="search-q"
          type="search"
          className={styles.searchInput}
          value={draft}
          placeholder="Shows, movies, episodes…"
          onChange={(e) => setDraft(e.target.value)}
        />
      </form>
      {results.error && <Failed error={results.error} onRetry={results.reload} />}
      {q && !r && !results.error && <Loading label="Searching…" />}
      {empty && <p className={styles.muted}>Nothing in the library matches “{q}”.</p>}
      {r && !guest && (
        <section className={styles.request} aria-label="Request">
          <span>
            <b>Not what you’re looking for?</b>
            <span className={styles.muted}>
              Ask for a title that isn’t on this server. An admin decides.
            </span>
          </span>
          <button type="button" className={styles.more} onClick={() => setAsking(true)}>
            Request a title
          </button>
        </section>
      )}
      {asking && <RequestDialog query={q} onClose={() => setAsking(false)} />}
      {r && r.series.length > 0 && (
        <section className={styles.section}>
          <h2>TV Shows</h2>
          <div className={styles.posterGrid}>
            {r.series.map((s) => (
              <Poster key={s.id} series={s} mode={mode} />
            ))}
          </div>
        </section>
      )}
      {r && r.movies.length > 0 && (
        <section className={styles.section}>
          <h2>Movies</h2>
          <div className={styles.posterGrid}>
            {r.movies.map((m) => (
              <MoviePoster key={m.id} movie={m} mode={mode} />
            ))}
          </div>
        </section>
      )}
      {r && r.episodes.length > 0 && (
        <section className={styles.section}>
          <h2>Episodes</h2>
          <ul className={styles.hits}>
            {r.episodes.map((e) => (
              <li key={e.item_id}>
                <Link to={episodePath(e.series_id, e.item_id, e.library_id)} className={styles.hit}>
                  <b>{e.title}</b>
                  <span className={styles.muted}>
                    {e.series_title} · {episodeLabel(e.number)}
                  </span>
                </Link>
              </li>
            ))}
          </ul>
        </section>
      )}
    </div>
  )
}
