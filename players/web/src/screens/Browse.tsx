import { episodeLine } from '@core/episode'
import { progress } from '@core/progress'
import { moviePosterLine, seriesIsEmpty, seriesPosterBadge, seriesPosterLine } from '@core/wording'
import { useEffect, useState } from 'preact/hooks'
import type { Screen } from '../App'
import { api, hosted, mediaToken, type Home } from '../api'
import { useInitialFocus } from '../focus'
import { Card, pickArtwork } from './Card'
import { Rail } from './Rail'

type ContinueItem = Home['keep_watching'][number]
type SeriesSummary = Home['libraries'][number]['series'][number]

/** Every library's series, in one list. */
function allSeries(home: Home) {
  return home.libraries.reduce<SeriesSummary[]>((all, l) => all.concat(l.series), [])
}

/** What's on the server: keep watching, and a rail per library. */
export function Browse({
  open,
  onChangeServer,
}: {
  open: (screen: Screen) => void
  onChangeServer: () => void
}) {
  const [home, setHome] = useState<Home | null>(null)
  const [token, setToken] = useState<string | null>(null)
  const [problem, setProblem] = useState<string | null>(null)
  const [attempt, setAttempt] = useState(0)
  useInitialFocus(home ?? problem)

  useEffect(() => {
    let current = true
    setProblem(null)
    Promise.all([api.home(), mediaToken()]).then(
      ([loaded, media]) => {
        if (current) {
          setToken(media)
          setHome(loaded)
        }
      },
      (err: Error) => {
        if (current) {
          setProblem(err.message)
        }
      },
    )
    return () => {
      current = false
    }
  }, [attempt])

  const artwork = (id: number, kinds: string[], wanted: string[]) =>
    pickArtwork(id, kinds, wanted, token)
  const poster = (id: number, kinds: string[]) => artwork(id, kinds, ['poster', 'thumbnail'])

  /** The episode's own picture, or else the show's. */
  const episodeImage = ({ episode, series_id }: ContinueItem) => {
    // A server older than this app doesn't send `artwork` on episodes.
    if (episode.artwork?.length) {
      return artwork(episode.item_id, episode.artwork, ['still'])
    }
    const show = home && allSeries(home).filter((s) => s.id === series_id)[0]
    return show ? artwork(show.id, show.artwork, ['backdrop', 'poster']) : null
  }

  const leaveLabel = hosted ? 'Leave TV mode' : 'Change server'
  const empty =
    home &&
    !home.keep_watching.length &&
    home.libraries.every((l) => !l.series.length && !l.movies.length)
  const railLibraries = home
    ? home.libraries.filter((l) => l.series.length > 0 || l.movies.length > 0)
    : []
  // Focus starts on the first thing to watch, not on the row of libraries above it.
  const firstRail = home?.keep_watching.length ? 'keep-watching' : `library-${railLibraries[0]?.id}`

  return (
    <main className="browse">
      {problem && (
        <div className="center">
          <h1>Couldn't load your library</h1>
          <p className="problem" role="alert">
            {problem}
          </p>
          <div className="actions">
            <button onClick={() => setAttempt((n) => n + 1)}>Try again</button>
            <button onClick={onChangeServer}>{leaveLabel}</button>
          </div>
        </div>
      )}
      {!problem && !home && <p className="muted center">Loading…</p>}
      {empty && <p className="muted">There's nothing to watch here yet.</p>}
      {home && home.keep_watching.length > 0 && (
        <Rail name="keep-watching" title="Keep watching">
          {home.keep_watching.map((item, i) => (
            <Card
              key={item.episode.item_id}
              first={i === 0 && firstRail === 'keep-watching'}
              focusKey={`continue-${item.series_id}`}
              landscape
              title={item.series_title}
              detail={episodeLine(item.episode)}
              image={episodeImage(item)}
              watched={progress(item.episode.runtime_seconds, item.position_seconds, false)}
              onSelect={() =>
                open({ name: 'player', itemId: item.episode.item_id, title: item.series_title })
              }
            />
          ))}
        </Rail>
      )}
      {railLibraries.map((library) => {
        const first = firstRail === `library-${library.id}`
        return (
          <Rail key={library.id} name={`library-${library.id}`} title={library.name}>
            {library.series.map((show, i) => (
              <Card
                key={show.id}
                first={first && i === 0}
                focusKey={`series-${show.id}`}
                title={show.title}
                detail={seriesPosterLine(show)}
                empty={seriesIsEmpty(show)}
                badge={seriesPosterBadge(show)}
                image={poster(show.id, show.artwork)}
                onSelect={() => open({ name: 'series', seriesId: show.id, title: show.title })}
              />
            ))}
            {library.movies.map((movie, i) => (
              <Card
                key={movie.id}
                first={first && i === 0}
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
        )
      })}
    </main>
  )
}
