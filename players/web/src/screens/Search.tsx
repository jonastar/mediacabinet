import { episodeLabel } from '@core/episode'
import { moviePosterLine, seriesIsEmpty, seriesPosterBadge, seriesPosterLine } from '@core/wording'
import { useEffect, useState } from 'preact/hooks'
import type { Screen } from '../App'
import { api, mediaToken } from '../api'
import { useInitialFocus } from '../focus'
import { useLoad } from '../load'
import { Card, pickArtwork } from './Card'
import { Rail } from './Rail'

/** How long typing has to pause before searching; on-screen keyboards are slow. */
const TYPING_PAUSE_MS = 500

/** The last search, so coming back from a result shows the same results. */
let lastQuery = ''

/** Shows, movies and episodes in the library, as you type. */
export function Search({ open }: { open: (screen: Screen) => void }) {
  const [draft, setDraft] = useState(lastQuery)
  const [query, setQuery] = useState(lastQuery)
  // Earlier results stay while the next ones load, so the screen doesn't jump as you type.
  const loaded = useLoad(
    () => (query ? Promise.all([api.search(query), mediaToken()]) : Promise.resolve(null)),
    query,
  )
  const [results, token] = (query && loaded.data) || [null, null]
  const problem = loaded.problem
  // Coming back, nothing shows until the results do, so focus can return to one.
  const restoring = lastQuery !== '' && loaded.data === null && problem === null
  useInitialFocus(restoring ? null : 'ready')

  useEffect(() => {
    const timer = setTimeout(() => setQuery(draft.trim()), TYPING_PAUSE_MS)
    return () => clearTimeout(timer)
  }, [draft])

  useEffect(() => {
    lastQuery = query
  }, [query])

  if (restoring) {
    return <main className="search muted">Searching…</main>
  }

  const poster = (id: number, kinds: string[]) =>
    pickArtwork(id, kinds, ['poster', 'thumbnail'], token)
  const nothing =
    results && results.series.length + results.movies.length + results.episodes.length === 0

  return (
    <main className="search above-keyboard">
      <form onSubmit={(e) => e.preventDefault()}>
        <input
          aria-label="Search"
          data-first=""
          data-key="query"
          placeholder="Shows, movies, episodes…"
          value={draft}
          onInput={(e) => setDraft(e.currentTarget.value)}
          autoComplete="off"
          spellcheck={false}
        />
      </form>
      {problem && (
        <p className="problem" role="alert">
          {problem}
        </p>
      )}
      {nothing && <p className="muted">Nothing in the library matches “{query}”.</p>}
      {results && results.series.length > 0 && (
        <Rail name="search-shows" title="TV Shows">
          {results.series.map((show) => (
            <Card
              key={show.id}
              focusKey={`series-${show.id}`}
              title={show.title}
              detail={seriesPosterLine(show)}
              empty={seriesIsEmpty(show)}
              badge={seriesPosterBadge(show)}
              image={poster(show.id, show.artwork)}
              onSelect={() => open({ name: 'series', seriesId: show.id, title: show.title })}
            />
          ))}
        </Rail>
      )}
      {results && results.movies.length > 0 && (
        <Rail name="search-movies" title="Movies">
          {results.movies.map((movie) => (
            <Card
              key={movie.id}
              focusKey={`movie-${movie.id}`}
              title={movie.title}
              detail={moviePosterLine(movie)}
              empty={movie.presence === 'absent'}
              badge={movie.watch?.played ? 'Watched' : null}
              image={poster(movie.id, movie.artwork)}
              onSelect={() => open({ name: 'movie', movieId: movie.id, title: movie.title })}
            />
          ))}
        </Rail>
      )}
      {results && results.episodes.length > 0 && (
        <Rail name="search-episodes" title="Episodes">
          {results.episodes.map((hit) => (
            <Card
              key={hit.item_id}
              landscape
              focusKey={`episode-${hit.item_id}`}
              title={hit.title}
              detail={`${hit.series_title} · ${episodeLabel(hit.number)}`}
              image={pickArtwork(hit.item_id, hit.artwork, ['still'], token)}
              onSelect={() =>
                open({
                  name: 'series',
                  seriesId: hit.series_id,
                  title: hit.series_title,
                  episodeId: hit.item_id,
                })
              }
            />
          ))}
        </Rail>
      )}
    </main>
  )
}
