/**
 * Line icons, drawn like the web UI's (`web/src/components/Icons.tsx`) so the
 * sidebars match. Decorative: the text beside them says what they are.
 */
const line = {
  width: 40,
  height: 40,
  viewBox: '0 0 20 20',
  fill: 'none',
  stroke: 'currentColor',
  'stroke-width': 1.7,
  'aria-hidden': true,
} as const

export const HomeIcon = () => (
  <svg {...line}>
    <path d="M3 9.5L10 3.5l7 6V17h-5v-4.5H8V17H3z" />
  </svg>
)

export const SearchIcon = () => (
  <svg {...line}>
    <circle cx="9" cy="9" r="5.5" />
    <path d="M13 13l4 4" />
  </svg>
)

export const MoviesIcon = () => (
  <svg {...line}>
    <rect x="3" y="3" width="14" height="14" rx="2" />
    <path d="M7 3v14M13 3v14M3 7h4M3 13h4M13 7h4M13 13h4" />
  </svg>
)

export const TvIcon = () => (
  <svg {...line}>
    <rect x="2.5" y="5" width="15" height="10.5" rx="2" />
    <path d="M7 2.5l3 2.5 3-2.5M7 18h6" />
  </svg>
)

export const FolderIcon = () => (
  <svg {...line}>
    <path d="M2.5 6V15.5h15V7.5H9.5L8 5.5H3z" />
  </svg>
)

export const InfoIcon = () => (
  <svg {...line}>
    <circle cx="10" cy="10" r="7" />
    <path d="M10 9v5M10 6.5v.01" />
  </svg>
)

export const SignOutIcon = () => (
  <svg {...line}>
    <path d="M8 3.5H5a1.5 1.5 0 0 0-1.5 1.5v10A1.5 1.5 0 0 0 5 16.5h3M12.5 6.5L16 10l-3.5 3.5M16 10H8" />
  </svg>
)

/** The icon for a library, by its kind, as in the web UI's sidebar. */
export function LibraryIcon({ kind }: { kind: string }) {
  if (kind === 'movies') {
    return <MoviesIcon />
  }
  if (kind === 'folders') {
    return <FolderIcon />
  }
  return <TvIcon />
}

export const BackIcon = () => (
  <svg {...line}>
    <path d="M12.5 4.5L7 10l5.5 5.5" />
  </svg>
)
