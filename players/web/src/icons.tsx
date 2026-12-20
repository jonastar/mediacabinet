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

/** The web UI's settings cog. */
export const GearIcon = () => (
  <svg {...line}>
    <path
      stroke-linejoin="round"
      d="M15.8 7.82l2.01.43v3.5l-2.01.43-.15.38 1.11 1.73-2.47 2.47-1.73-1.11-.38.15-.43 2.01h-3.5l-.43-2.01-.38-.15-1.73 1.11-2.47-2.47 1.11-1.73-.15-.38-2.01-.43v-3.5l2.01-.43.15-.38-1.11-1.73 2.47-2.47 1.73 1.11.38-.15.43-2.01h3.5l.43 2.01.38.15 1.73-1.11 2.47 2.47-1.11 1.73z"
    />
    <circle cx="10" cy="10" r="2.6" />
  </svg>
)

export const PlayIcon = () => (
  <svg {...line}>
    <rect x="2.5" y="4" width="15" height="12" rx="2" />
    <path d="M8.5 7.5v5l4-2.5z" />
  </svg>
)

export const LockIcon = () => (
  <svg {...line}>
    <rect x="4" y="9" width="12" height="8.5" rx="1.5" />
    <path d="M6.5 9V6.5a3.5 3.5 0 0 1 7 0V9" />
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

/* The player's controls */

const sized = (size: number, width = 1.8) => ({
  ...line,
  width: size,
  height: size,
  'stroke-width': width,
})

export const PlayFilledIcon = ({ size = 40 }: { size?: number }) => (
  <svg {...sized(size)} fill="currentColor" stroke="none">
    <path d="M5.5 3.5l11 6.5-11 6.5z" />
  </svg>
)

export const PauseIcon = () => (
  <svg {...sized(40)} fill="currentColor" stroke="none">
    <rect x="5" y="4" width="3.4" height="12" rx="1" />
    <rect x="11.6" y="4" width="3.4" height="12" rx="1" />
  </svg>
)

/** Back or forward 10 seconds: the number sits inside the arrow. */
export const SkipIcon = ({ forward }: { forward?: boolean }) => (
  <svg {...sized(40, 1.5)}>
    {forward ? (
      <path d="M15.8 7.5A6.5 6.5 0 1 0 16.5 10M16 3.8v3.9h-3.9" />
    ) : (
      <path d="M4.2 7.5A6.5 6.5 0 1 1 3.5 10M4 3.8v3.9h3.9" />
    )}
  </svg>
)

export const PreviousChapterIcon = () => (
  <svg {...sized(26)} stroke-linejoin="round">
    <path d="M15 4.5l-8 5.5 8 5.5z" fill="currentColor" />
    <path d="M4.5 4.5v11" />
  </svg>
)

export const NextChapterIcon = () => (
  <svg {...sized(26)} stroke-linejoin="round">
    <path d="M5 4.5l8 5.5-8 5.5z" fill="currentColor" />
    <path d="M15.5 4.5v11" />
  </svg>
)

export const NextEpisodeIcon = () => (
  <svg {...sized(24)} fill="currentColor" stroke="none">
    <path d="M3.5 5l6 5-6 5zM10.5 5l6 5-6 5z" />
  </svg>
)

export const ChevronUpIcon = () => (
  <svg {...sized(18, 2)}>
    <path d="M5 12.5l5-5 5 5" />
  </svg>
)

export const AudioIcon = () => (
  <svg {...sized(26)} stroke-linecap="round">
    <path d="M4 8v4M7.3 5v10M10.6 7v6M13.9 4v12M17 8.5v3" />
  </svg>
)

export const CaptionsIcon = () => (
  <svg {...sized(26, 1.7)}>
    <rect x="2.5" y="4.5" width="15" height="11" rx="2" />
    <path d="M5.5 11.5h3.5M11 11.5h3.5M5.5 8.5h9" />
  </svg>
)

export const CheckIcon = () => (
  <svg {...sized(26, 2.2)}>
    <path d="M4.5 10.5l3.5 3.5 7.5-8" />
  </svg>
)

export const AlertIcon = () => (
  <svg {...sized(72, 1.6)} stroke-linecap="round">
    <circle cx="10" cy="10" r="7.5" />
    <path d="M10 6v5M10 13.8v.01" />
  </svg>
)

export const Spinner = ({ size = 96 }: { size?: number }) => (
  <svg className="spinner" width={size} height={size} viewBox="0 0 48 48" fill="none" aria-hidden>
    <circle cx="24" cy="24" r="20" stroke="rgba(232,230,225,0.2)" stroke-width="4" />
    <path
      d="M24 4a20 20 0 0 1 20 20"
      stroke="currentColor"
      stroke-width="4"
      stroke-linecap="round"
    />
  </svg>
)
