import { runtime } from '@core/dates'
import { resolution } from '@core/labels'
import { isStarted, minutesLeft, progress } from '@core/progress'
import { useState } from 'preact/hooks'
import type { Screen } from '../App'
import { api, mediaToken, type About, type Library, type MovieDetail } from '../api'
import { useInitialFocus } from '../focus'
import { useLoad } from '../load'
import { pickArtwork } from './Card'
import { Crumbs, libraryCrumbs, type GoUp } from './Crumbs'

/** The crew in these jobs, each name once. */
function crew(about: About | null, jobs: string[]): string | null {
  const names: string[] = []
  for (const c of about?.crew ?? []) {
    if (c.role && jobs.indexOf(c.role) >= 0 && names.indexOf(c.name) < 0) {
      names.push(c.name)
    }
  }
  return names.length ? names.join(', ') : null
}

/** `Extended · 4K`, or `Main version` when nothing sets it apart. */
function versionName(f: MovieDetail['files'][number]): string {
  const parts = [f.edition, resolution(f.height, f.width), f.part ? `part ${f.part}` : null]
  return parts.filter(Boolean).join(' · ') || 'Main version'
}

/** A movie, or a video of a folder library: what it is, and playing it. */
export function Movie({
  screen,
  libraries,
  open,
  up,
}: {
  screen: { movieId: number; title: string; folder?: string }
  libraries: Library[]
  open: (screen: Screen) => void
  up: GoUp
}) {
  const loaded = useLoad(
    () =>
      Promise.all([
        api.movie(screen.movieId),
        // Cast and crew are extra: folder videos have none, and the page works without.
        api.about(screen.movieId).catch(() => null),
        mediaToken(),
      ]),
    screen.movieId,
  )
  const [movie, about, token] = loaded.data ?? [null, null, null]
  const [notice, setNotice] = useState<string | null>(null)
  // Once per movie: after Mark watched, focus stays on that button.
  useInitialFocus(movie ? movie.id : loaded.problem)
  const crumbs = (
    <Crumbs
      crumbs={libraryCrumbs(
        libraries,
        movie?.library_id,
        screen.folder ?? '',
        `movie-${screen.movieId}`,
      )}
      up={up}
    />
  )

  if (!movie) {
    return (
      <main className="center">
        {loaded.problem ? (
          <>
            {crumbs}
            <h1>Couldn't load this movie</h1>
            <p className="problem" role="alert">
              {loaded.problem}
            </p>
            <div className="actions">
              <button onClick={loaded.retry}>Try again</button>
            </div>
          </>
        ) : (
          <p className="muted">Loading…</p>
        )}
      </main>
    )
  }

  const played = movie.watch?.played ?? false
  const position = movie.watch?.position_seconds ?? 0
  const resuming = isStarted(movie.watch)
  const left = resuming ? minutesLeft(movie.runtime_seconds, position) : null
  const present = movie.files.filter((f) => f.status === 'present')
  const backdrop = pickArtwork(movie.id, movie.artwork, ['backdrop', 'thumbnail', 'poster'], token)
  const facts = [
    movie.year,
    movie.genres[0],
    runtime(movie.runtime_seconds),
    about?.content_rating,
  ].filter(Boolean)
  const credits: [string, string | null][] = [
    ['Director', crew(about, ['Director'])],
    ['Writer', crew(about, ['Screenplay', 'Writer'])],
    [
      'Starring',
      about?.cast.length
        ? about.cast
            .slice(0, 4)
            .map((c) => c.name)
            .join(', ')
        : null,
    ],
    ['Versions', present.length > 1 ? present.map(versionName).join(', ') : null],
  ]

  const togglePlayed = () => {
    setNotice(null)
    api
      .setPlayed(movie.id, !played)
      .then(loaded.retry, (err: Error) => setNotice(`Couldn't change that: ${err.message}`))
  }

  return (
    <main className="series movie">
      <header className="series-hero movie-hero">
        {backdrop && <img className="series-backdrop" src={backdrop} alt="" />}
        {crumbs}
        <h1>{movie.title}</h1>
        {facts.length > 0 && <p className="series-meta">{facts.join(' · ')}</p>}
        {about?.tagline && <p className="series-tagline">{about.tagline}</p>}
        {movie.overview && <p className="series-overview">{movie.overview}</p>}
        <dl className="credits">
          {credits
            .filter(([, value]) => value)
            .map(([label, value]) => (
              <div key={label}>
                <dt>{label}</dt>
                <dd>{value}</dd>
              </div>
            ))}
        </dl>
        {present.length > 0 ? (
          <div className="hero-actions">
            <button
              className="series-play"
              data-first=""
              data-key="play"
              onClick={() => open({ name: 'player', itemId: movie.id, title: movie.title })}
            >
              {resuming ? (left ? `Resume · ${left} min left` : 'Resume') : 'Play'}
            </button>
            <button data-key="played" onClick={togglePlayed}>
              {played ? 'Mark unwatched' : 'Mark watched'}
            </button>
          </div>
        ) : (
          <p className="muted">
            {movie.presence === 'offline' ? 'File offline' : 'Not in library'}
          </p>
        )}
        {resuming && (
          <span className="hero-progress card-progress">
            <span style={{ width: `${progress(movie.runtime_seconds, position, false) * 100}%` }} />
          </span>
        )}
        {notice && (
          <p className="problem" role="alert">
            {notice}
          </p>
        )}
      </header>
    </main>
  )
}
