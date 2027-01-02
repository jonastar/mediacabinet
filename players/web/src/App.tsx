import { useCallback, useEffect, useState } from 'preact/hooks'
import { api, hosted, session, type Library as LibraryInfo } from './api'
import { currentPlace, returnTo, screenHandledBack, useRemote, type Place } from './focus'
import { Browse } from './screens/Browse'
import { Connect } from './screens/Connect'
import type { GoUp } from './screens/Crumbs'
import { Library } from './screens/Library'
import { Movie } from './screens/Movie'
import { Outdated } from './screens/Outdated'
import { Pair } from './screens/Pair'
import { Player } from './screens/Player'
import { Search } from './screens/Search'
import { Series } from './screens/Series'
import { Settings } from './screens/Settings'
import { Sidebar, focusSidebar, sectionOf } from './screens/Sidebar'
import { versionProblem } from './version'

export type Screen =
  | { name: 'browse' }
  | { name: 'search' }
  /** A library's shows or movies, or a folder of a folder library (`''` is its top). */
  | { name: 'library'; libraryId: number; kind: string; title: string; path: string }
  /** With `episodeId`, focus starts on that episode rather than the one up next. */
  | { name: 'series'; seriesId: number; title: string; episodeId?: number }
  /** With `folder`, a video of a folder library, opened from that folder. */
  | { name: 'movie'; movieId: number; title: string; folder?: string }
  | { name: 'player'; itemId: number; title: string }
  | { name: 'settings' }

/** A screen in the stack, and where focus was when the next one opened over it. */
type Entry = Screen & { place?: Place | null }

/** Which place a screen shows, the same however it was reached. */
function placeOf(screen: Screen): string {
  switch (screen.name) {
    case 'library':
      return `library-${screen.libraryId}/${screen.path}`
    case 'series':
      return `series-${screen.seriesId}`
    case 'movie':
      return `movie-${screen.movieId}`
    case 'player':
      return `player-${screen.itemId}`
    default:
      return screen.name
  }
}

/**
 * The stack a place opens as when it isn't below: a folder over the folders it's
 * in, so Back goes up through them as it would have on the way down.
 */
function stackFor(screen: Screen, libraries: LibraryInfo[]): Entry[] {
  if (screen.name !== 'library' || !screen.path) {
    return [screen]
  }
  const library = libraries.filter((l) => l.id === screen.libraryId)[0]
  const levels = screen.path.split('/')
  const above: Entry[] = levels.slice(0, -1).map((_, depth) => ({
    ...screen,
    title: depth === 0 ? (library?.name ?? '') : levels[depth - 1],
    path: levels.slice(0, depth).join('/'),
    place: { key: `folder-${levels.slice(0, depth + 1).join('/')}`, rail: 'grid' },
  }))
  return above.concat([screen])
}

/**
 * Connect, then pair, then a stack of screens, with Back going down it. Hosted by
 * the server, it starts at the stack: the web UI has already signed in.
 */
export function App() {
  const [server, setServer] = useState(session.server())
  const [token, setToken] = useState(session.token())
  const [stack, setStack] = useState<Entry[]>([{ name: 'browse' }])
  const [libraries, setLibraries] = useState<LibraryInfo[]>([])
  const [outdated, setOutdated] = useState<string | null>(null)
  const [checking, setChecking] = useState(false)
  const [check, setCheck] = useState(0)

  useEffect(() => {
    session.listen(() => {
      if (hosted) {
        // Signing in happens in the web UI, which hosts this app.
        location.replace('/')
      } else {
        setToken(null)
      }
    })
  }, [])

  // Either side may have been updated since connecting. Hosted, they're one version.
  // A server that can't be reached is left to the screens, which say so.
  useEffect(() => {
    if (!server || hosted) {
      return
    }
    let current = true
    setChecking(true)
    api
      .serverInfo(server)
      .then(versionProblem)
      .then(
        (problem) => {
          if (current) {
            setOutdated(problem)
            setChecking(false)
          }
        },
        () => {
          if (current) {
            setChecking(false)
          }
        },
      )
    return () => {
      current = false
    }
  }, [server, check])

  // The sidebar's libraries. Without them it still has Search and Home.
  const signedIn = Boolean(server && (token || hosted))
  useEffect(() => {
    if (signedIn) {
      api.libraries().then(setLibraries, () => undefined)
    }
  }, [signedIn])

  /** Shows a top-level screen in place of everything open, as the sidebar does. */
  const go = useCallback((screen: Screen) => {
    returnTo(null)
    setStack([screen])
  }, [])
  const open = useCallback((screen: Screen) => {
    const place = currentPlace()
    returnTo(null)
    setStack((s) => [...s.slice(0, -1), { ...s[s.length - 1], place }, screen])
  }, [])
  const replace = useCallback((screen: Screen) => {
    setStack((s) => {
      const top = s[s.length - 1]
      const below = s[s.length - 2]
      // Moving on to the next episode: coming back lands on that one, not where it began.
      if (top.name === 'player' && screen.name === 'player' && below?.place) {
        const place =
          below.place.key === `episode-${top.itemId}`
            ? { ...below.place, key: `episode-${screen.itemId}` }
            : below.place
        return [...s.slice(0, -2), { ...below, place }, screen]
      }
      return [...s.slice(0, -1), screen]
    })
  }, [])
  /**
   * To a level above, from a screen's crumbs: back down the stack if it's there,
   * keeping where focus was, or else in place of everything, landing on `focus`.
   */
  const up = useCallback<GoUp>(
    (to, focus) => {
      const at = stack.map(placeOf).lastIndexOf(placeOf(to))
      if (at >= 0) {
        returnTo(stack[at].place ?? focus)
        setStack(stack.slice(0, at + 1))
        return
      }
      returnTo(focus)
      setStack(stackFor(to, libraries))
    },
    [stack, libraries],
  )
  const section = sectionOf(stack[0])
  const top = stack[stack.length - 1]
  const showsSidebar = section !== null && sectionOf(top) !== null
  /**
   * Down the stack; on a top-level screen, to the sidebar first, so a long rail
   * isn't many presses of Left away, and from there Home.
   */
  const back = useCallback(() => {
    if (stack.length > 1) {
      returnTo(stack[stack.length - 2].place)
      setStack(stack.slice(0, -1))
      return
    }
    if (!showsSidebar) {
      return
    }
    // No `closest`: it's newer than the oldest TVs.
    let inSidebar = false
    for (let at = document.activeElement; at; at = at.parentElement) {
      inSidebar = inSidebar || at.hasAttribute('data-aside')
    }
    if (!inSidebar) {
      focusSidebar()
    } else if (section !== 'home') {
      go({ name: 'browse' })
    }
  }, [stack, showsSidebar, section, go])
  const onRemote = useCallback(
    (action: string) => {
      if (action === 'back' && !screenHandledBack()) {
        back()
      }
    },
    [back],
  )
  useRemote(onRemote)

  if (!server) {
    return (
      <Connect
        onConnected={(address) => {
          session.setServer(address)
          setServer(address)
        }}
      />
    )
  }
  const changeServer = () => {
    if (hosted) {
      location.assign('/')
      return
    }
    if (session.token()) {
      // Sent with the token before it's forgotten below.
      api.signOut().catch(() => undefined)
    }
    session.setToken(null)
    session.setServer(null)
    setToken(null)
    setServer(null)
    setOutdated(null)
    setStack([{ name: 'browse' }])
  }
  if (outdated) {
    return (
      <Outdated
        problem={outdated}
        checking={checking}
        onRetry={() => setCheck((n) => n + 1)}
        onChangeServer={changeServer}
      />
    )
  }
  if (!token && !hosted) {
    return (
      <Pair
        server={server}
        onPaired={(newToken) => {
          session.setToken(newToken)
          setToken(newToken)
          setStack([{ name: 'browse' }])
        }}
        onChangeServer={changeServer}
      />
    )
  }
  const screen = top
  let shown: preact.JSX.Element
  switch (screen.name) {
    case 'search':
      shown = <Search open={open} />
      break
    case 'library':
      shown = (
        <Library
          key={`${screen.libraryId}/${screen.path}`}
          screen={screen}
          libraries={libraries}
          open={open}
          up={up}
        />
      )
      break
    case 'series':
      shown = (
        <Series key={screen.seriesId} screen={screen} libraries={libraries} open={open} up={up} />
      )
      break
    case 'movie':
      shown = (
        <Movie key={screen.movieId} screen={screen} libraries={libraries} open={open} up={up} />
      )
      break
    case 'player':
      shown = <Player key={screen.itemId} screen={screen} onLeave={back} onReplace={replace} />
      break
    case 'settings':
      shown = <Settings onClose={back} />
      break
    default:
      shown = <Browse open={open} onChangeServer={changeServer} />
  }
  if (!showsSidebar || section === null) {
    return shown
  }
  return (
    <div className="with-sidebar">
      <Sidebar
        section={section}
        libraries={libraries}
        go={go}
        open={open}
        leaveLabel={hosted ? 'Leave TV mode' : 'Change server'}
        onLeave={changeServer}
      />
      {shown}
    </div>
  )
}
