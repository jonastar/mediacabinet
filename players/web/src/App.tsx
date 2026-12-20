import { useCallback, useEffect, useState } from 'preact/hooks'
import { api, hosted, session, type Library as LibraryInfo } from './api'
import { currentPlace, returnTo, screenHandledBack, useRemote, type Place } from './focus'
import { Browse } from './screens/Browse'
import { Connect } from './screens/Connect'
import { Diagnostics } from './screens/Diagnostics'
import { Library } from './screens/Library'
import { Movie } from './screens/Movie'
import { Pair } from './screens/Pair'
import { Player } from './screens/Player'
import { Search } from './screens/Search'
import { Series } from './screens/Series'
import { Sidebar, focusSidebar, sectionOf } from './screens/Sidebar'

export type Screen =
  | { name: 'browse' }
  | { name: 'search' }
  /** A library's shows or movies, or a folder of a folder library (`''` is its top). */
  | { name: 'library'; libraryId: number; kind: string; title: string; path: string }
  /** With `episodeId`, focus starts on that episode rather than the one up next. */
  | { name: 'series'; seriesId: number; title: string; episodeId?: number }
  | { name: 'movie'; movieId: number; title: string }
  | { name: 'player'; itemId: number; title: string }
  | { name: 'diagnostics' }

/** A screen in the stack, and where focus was when the next one opened over it. */
type Entry = Screen & { place?: Place | null }

/**
 * Connect, then pair, then a stack of screens, with Back going down it. Hosted by
 * the server, it starts at the stack: the web UI has already signed in.
 */
export function App() {
  const [server, setServer] = useState(session.server())
  const [token, setToken] = useState(session.token())
  const [stack, setStack] = useState<Entry[]>([{ name: 'browse' }])
  const [libraries, setLibraries] = useState<LibraryInfo[]>([])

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
    session.setToken(null)
    session.setServer(null)
    setToken(null)
    setServer(null)
    setStack([{ name: 'browse' }])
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
      shown = <Library key={`${screen.libraryId}/${screen.path}`} screen={screen} open={open} />
      break
    case 'series':
      shown = <Series key={screen.seriesId} screen={screen} open={open} />
      break
    case 'movie':
      shown = <Movie key={screen.movieId} screen={screen} open={open} />
      break
    case 'player':
      shown = <Player key={screen.itemId} screen={screen} onLeave={back} onReplace={replace} />
      break
    case 'diagnostics':
      shown = <Diagnostics />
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
