import { useEffect, useRef, useState } from 'preact/hooks'
import type { Screen } from '../App'
import { hosted, type Library } from '../api'
import { usingPointer } from '../focus'
import { HomeIcon, InfoIcon, LibraryIcon, SearchIcon, SignOutIcon } from '../icons'

/** Which top-level screen a stack is in, to light it in the sidebar. */
export function sectionOf(screen: Screen): string | null {
  switch (screen.name) {
    case 'browse':
      return 'home'
    case 'search':
      return 'search'
    case 'library':
      return `library-${screen.libraryId}`
    default:
      return null
  }
}

/** Moves focus to the sidebar, onto the section showing. */
export function focusSidebar() {
  const current = document.querySelector('[data-aside] [data-current]') as HTMLElement | null
  current?.focus()
}

/**
 * Search, Home and the libraries down the left of every top-level screen: icons
 * while focus is elsewhere, widening over the screen, with names, when it comes
 * in. Arriving by remote lands on the section showing, and Right goes back to
 * where focus was.
 */
export function Sidebar({
  section,
  libraries,
  go,
  open,
  leaveLabel,
  onLeave,
}: {
  section: string
  libraries: Library[]
  /** Shows a top-level screen in place of everything open. */
  go: (screen: Screen) => void
  open: (screen: Screen) => void
  leaveLabel: string
  onLeave: () => void
}) {
  const asideRef = useRef<HTMLElement>(null)
  /** Where focus was on the screen, to go back to with Right. */
  const lastOnScreenRef = useRef<HTMLElement | null>(null)
  const [expanded, setExpanded] = useState(false)

  useEffect(() => {
    const onFocus = (event: FocusEvent) => {
      const aside = asideRef.current
      const target = event.target as HTMLElement
      const inside = !!aside && aside.contains(target)
      // Focus put here by code, as when coming back from About, stays where it's put.
      const from = event.relatedTarget as HTMLElement | null
      const cameFromScreen = !!from && !aside?.contains(from)
      if (!inside) {
        lastOnScreenRef.current = target
      } else if (cameFromScreen && !usingPointer() && !target.hasAttribute('data-current')) {
        // From the screen, start on the section showing, wherever focus came in.
        const current = aside?.querySelector('[data-current]') as HTMLElement | null
        if (current && current !== target) {
          current.focus()
          return
        }
      }
      setExpanded(inside)
    }
    document.addEventListener('focusin', onFocus)
    return () => document.removeEventListener('focusin', onFocus)
  }, [])

  const onKeyDown = (event: KeyboardEvent) => {
    const back = lastOnScreenRef.current
    // Right goes back where it came from, not to whatever is nearest.
    if (event.keyCode === 39 && back && document.body.contains(back)) {
      event.preventDefault()
      event.stopPropagation()
      back.focus()
    }
  }

  const item = (key: string, label: string, icon: preact.JSX.Element, onSelect: () => void) => (
    <button
      key={key}
      className={key === section ? 'side-item current' : 'side-item'}
      data-key={`side-${key}`}
      data-current={key === section ? '' : undefined}
      onClick={onSelect}
    >
      {icon}
      <span className="side-label">{label}</span>
    </button>
  )

  return (
    <nav
      ref={asideRef}
      className={expanded ? 'sidebar open' : 'sidebar'}
      data-aside=""
      data-rail="sidebar"
      onKeyDown={onKeyDown}
    >
      {item('search', 'Search', <SearchIcon />, () => go({ name: 'search' }))}
      {item('home', 'Home', <HomeIcon />, () => go({ name: 'browse' }))}
      {libraries.map((library) =>
        item(`library-${library.id}`, library.name, <LibraryIcon kind={library.kind} />, () =>
          go({
            name: 'library',
            libraryId: library.id,
            kind: library.kind,
            title: library.name,
            path: '',
          }),
        ),
      )}
      <span className="side-end" />
      {item('about', hosted ? 'About this browser' : 'About this TV', <InfoIcon />, () =>
        open({ name: 'diagnostics' }),
      )}
      {item('leave', leaveLabel, <SignOutIcon />, onLeave)}
    </nav>
  )
}
