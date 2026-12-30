import { moviePosterLine, seriesIsEmpty, seriesPosterBadge, seriesPosterLine } from '@core/wording'
import { useLayoutEffect, useRef, useState } from 'preact/hooks'
import type { Screen } from '../App'
import {
  api,
  mediaToken,
  type FolderPage,
  type Library as LibraryInfo,
  type MovieSummary,
  type SeriesSummary,
} from '../api'
import { returningKey, useInitialFocus } from '../focus'
import { useLoad } from '../load'
import { layout, space } from '../tokens'
import { Card, pickArtwork } from './Card'
import { Crumbs, libraryCrumbs, type GoUp } from './Crumbs'

/** A poster and the space after it; the last in a row needs no space after. */
const COLUMN_WIDTH = layout.posterWidth + space.space32
/** A row of posters with their two lines, and the space under it. */
const ROW_HEIGHT = 520
/** How many rows exist around the ones in use, on the way past the screen's edges. */
const ROWS_BEFORE = 2
const ROWS_AFTER = 3

/** One poster in the grid, whatever kind of thing it stands for. */
interface Tile {
  key: string
  title: string
  detail?: string | null
  badge?: string | null
  image: string | null
  onSelect: () => void
  /** Nothing to watch yet. */
  empty?: boolean
}

type LibraryScreen = Extract<Screen, { name: 'library' }>

type Shelf =
  | { kind: 'shows'; shows: SeriesSummary[] }
  | { kind: 'movies'; movies: MovieSummary[] }
  | { kind: 'folder'; page: FolderPage }

function fetchShelf(screen: LibraryScreen): Promise<Shelf> {
  if (screen.kind === 'movies') {
    return api.movies(screen.libraryId).then((movies) => ({ kind: 'movies', movies }))
  }
  if (screen.kind === 'folders') {
    return api.browse(screen.libraryId, screen.path).then((page) => ({ kind: 'folder', page }))
  }
  return api.shows(screen.libraryId).then((shows) => ({ kind: 'shows', shows }))
}

/** Everything in a library, as a grid of posters; a folder library a folder at a time. */
export function Library({
  screen,
  libraries,
  open,
  up,
}: {
  screen: LibraryScreen
  libraries: LibraryInfo[]
  open: (screen: Screen) => void
  up: GoUp
}) {
  const loaded = useLoad(
    () => Promise.all([fetchShelf(screen), mediaToken()]),
    `${screen.libraryId}/${screen.path}`,
  )
  const [shelf, token] = loaded.data ?? [null, null]
  /** The row focus is on or last went to, which has to stay in existence. */
  const [focusRow, setFocusRow] = useState<number | null>(null)
  /** The row at the top of the screen, for a pointer scrolling away from focus. */
  const [topRow, setTopRow] = useState(0)
  const gridRef = useRef<HTMLDivElement>(null)
  /**
   * As many posters across as fit, so none is ever cut off: 6 beside the sidebar
   * at 1920 wide, and fewer in a narrower window that isn't zoomed to fit.
   */
  const [columns, setColumns] = useState(6)
  useLayoutEffect(() => {
    const measure = () => {
      const width = gridRef.current?.clientWidth ?? 0
      if (width > 0) {
        setColumns(Math.max(1, Math.floor((width + space.space32) / COLUMN_WIDTH)))
      }
    }
    measure()
    window.addEventListener('resize', measure)
    return () => window.removeEventListener('resize', measure)
  }, [])
  useInitialFocus(shelf ?? loaded.problem)

  const poster = (id: number, kinds: string[]) =>
    pickArtwork(id, kinds, ['poster', 'thumbnail'], token)
  const tiles: Tile[] = []
  if (shelf?.kind === 'shows') {
    for (const show of shelf.shows) {
      tiles.push({
        key: `series-${show.id}`,
        title: show.title,
        detail: seriesPosterLine(show),
        empty: seriesIsEmpty(show),
        badge: seriesPosterBadge(show),
        image: poster(show.id, show.artwork),
        onSelect: () => open({ name: 'series', seriesId: show.id, title: show.title }),
      })
    }
  }
  const movies =
    shelf?.kind === 'movies' ? shelf.movies : shelf?.kind === 'folder' ? shelf.page.videos : []
  if (shelf?.kind === 'folder') {
    for (const folder of shelf.page.folders) {
      tiles.push({
        key: `folder-${folder.path}`,
        title: folder.name,
        detail: folder.videos === 1 ? '1 video' : `${folder.videos} videos`,
        image: null,
        onSelect: () => open({ ...screen, title: folder.name, path: folder.path }),
      })
    }
  }
  for (const movie of movies) {
    tiles.push({
      key: `movie-${movie.id}`,
      title: movie.title,
      detail: moviePosterLine(movie),
      empty: movie.presence === 'absent',
      badge: movie.watch?.played ? 'Watched' : null,
      image: poster(movie.id, movie.artwork),
      onSelect: () =>
        open({
          name: 'movie',
          movieId: movie.id,
          title: movie.title,
          folder: shelf?.kind === 'folder' ? screen.path : undefined,
        }),
    })
  }

  // Coming back, the row of the poster focus returns to has to be there to take it.
  const rows = Math.ceil(tiles.length / columns)
  let around = focusRow
  if (around === null) {
    const returning = returningKey()
    const index = tiles.findIndex((t) => t.key === returning)
    around = index >= 0 ? Math.floor(index / columns) : 0
  }
  const near = (row: number, at: number) => row >= at - ROWS_BEFORE && row <= at + ROWS_AFTER

  const onScroll = () => {
    const top = gridRef.current?.getBoundingClientRect().top ?? 0
    setTopRow(Math.max(0, Math.floor(-top / ROW_HEIGHT)))
  }

  const shown: preact.JSX.Element[] = []
  for (let row = 0; row < rows; row++) {
    if (!near(row, around) && !near(row, topRow)) {
      continue
    }
    const inRow = tiles.slice(row * columns, (row + 1) * columns)
    shown.push(
      <div key={row} className="grid-row" style={{ top: `${row * ROW_HEIGHT}px` }}>
        {inRow.map((tile, column) => (
          <div key={tile.key} className="grid-cell" onFocusCapture={() => setFocusRow(row)}>
            <Card
              first={row === 0 && column === 0}
              focusKey={tile.key}
              title={tile.title}
              detail={tile.detail}
              badge={tile.badge}
              empty={tile.empty}
              image={tile.image}
              onSelect={tile.onSelect}
            />
          </div>
        ))}
      </div>,
    )
  }

  const empty =
    screen.kind === 'folders' ? 'Nothing in this folder.' : 'Nothing in this library yet.'
  return (
    <main className="library" onScroll={onScroll}>
      {screen.path && (
        <Crumbs
          crumbs={libraryCrumbs(
            libraries,
            screen.libraryId,
            screen.path.split('/').slice(0, -1).join('/'),
            `folder-${screen.path}`,
          )}
          up={up}
        />
      )}
      <h1>{screen.title}</h1>
      {loaded.problem && (
        <div>
          <p className="problem" role="alert">
            {loaded.problem}
          </p>
          <div className="actions">
            <button data-first="" onClick={loaded.retry}>
              Try again
            </button>
          </div>
        </div>
      )}
      {!shelf && !loaded.problem && <p className="muted">Loading…</p>}
      {shelf && tiles.length === 0 && <p className="muted">{empty}</p>}
      <div
        className="grid"
        ref={gridRef}
        data-rail="grid"
        style={{ height: `${rows * ROW_HEIGHT}px` }}
      >
        {shown}
      </div>
    </main>
  )
}
