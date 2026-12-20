import type { Screen } from '../App'
import type { Library } from '../api'
import type { Place } from '../focus'
import { BackIcon } from '../icons'

/** One level above a screen, and where focus lands when going up to it. */
export interface Crumb {
  key: string
  label: string
  to: Screen
  focus?: Place
}

/** Goes up to a level above the screen showing, landing on `focus` there. */
export type GoUp = (to: Screen, focus?: Place) => void

/**
 * A library and each folder down to `path`, as crumbs. `focusKey` is what
 * focus lands on in the deepest one; going up further lands on the folder
 * leading back down. Home stands in when the library isn't known, so there's
 * always a way out.
 */
export function libraryCrumbs(
  libraries: Library[],
  libraryId: number | null | undefined,
  path: string,
  focusKey: string | null,
): Crumb[] {
  const library = libraries.filter((l) => l.id === libraryId)[0]
  if (!library) {
    return [{ key: 'home', label: 'Home', to: { name: 'browse' } }]
  }
  const levels = path ? path.split('/') : []
  const crumbs: Crumb[] = []
  for (let depth = 0; depth <= levels.length; depth++) {
    const at = levels.slice(0, depth).join('/')
    const below =
      depth < levels.length ? `folder-${levels.slice(0, depth + 1).join('/')}` : focusKey
    crumbs.push({
      key: `library-${library.id}/${at}`,
      label: depth === 0 ? library.name : levels[depth - 1],
      to: {
        name: 'library',
        libraryId: library.id,
        kind: library.kind,
        title: depth === 0 ? library.name : levels[depth - 1],
        path: at,
      },
      focus: below ? { key: below, rail: 'grid' } : undefined,
    })
  }
  return crumbs
}

/**
 * Where this screen is, as a button per level above it: `‹ TV Shows › Some
 * Folder`. The screen's own name is its heading, so it isn't repeated here.
 * It's the place, not the way here: Back already retraces that.
 */
export function Crumbs({ crumbs, up }: { crumbs: Crumb[]; up: GoUp }) {
  return (
    <nav className="crumbs" aria-label="Where this is">
      {crumbs.map((crumb, i) => (
        <span key={crumb.key} className="crumb">
          {i > 0 && (
            <span className="crumb-between" aria-hidden="true">
              ›
            </span>
          )}
          <button data-key={`crumb-${crumb.key}`} onClick={() => up(crumb.to, crumb.focus)}>
            {i === 0 && <BackIcon />}
            {crumb.label}
          </button>
        </span>
      ))}
    </nav>
  )
}
