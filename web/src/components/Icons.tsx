/** Line icons from the mockups. Decorative: always aria-hidden. */
const line = {
  fill: 'none',
  stroke: 'currentColor',
  strokeWidth: 1.7,
  'aria-hidden': true,
} as const

export const HomeIcon = () => (
  <svg width="18" height="18" viewBox="0 0 20 20" {...line}>
    <path d="M3 9.5L10 3.5l7 6V17h-5v-4.5H8V17H3z" />
  </svg>
)

export const MoviesIcon = () => (
  <svg width="18" height="18" viewBox="0 0 20 20" {...line}>
    <rect x="3" y="3" width="14" height="14" rx="2" />
    <path d="M7 3v14M13 3v14M3 7h4M3 13h4M13 7h4M13 13h4" />
  </svg>
)

export const TvIcon = () => (
  <svg width="18" height="18" viewBox="0 0 20 20" {...line}>
    <rect x="2.5" y="5" width="15" height="10.5" rx="2" />
    <path d="M7 2.5l3 2.5 3-2.5M7 18h6" />
  </svg>
)

export const RemoteIcon = () => (
  <svg width="18" height="18" viewBox="0 0 20 20" {...line}>
    <rect x="6.5" y="2.5" width="7" height="15" rx="2.5" />
    <circle cx="10" cy="7" r="1.5" />
    <path d="M8.5 11.5h3M8.5 14h3" />
  </svg>
)

export const CalendarIcon = () => (
  <svg width="18" height="18" viewBox="0 0 20 20" {...line}>
    <rect x="3" y="4" width="14" height="13" rx="2" />
    <path d="M3 8h14M7 2.5v3M13 2.5v3" />
  </svg>
)

export const ActivityIcon = () => (
  <svg width="18" height="18" viewBox="0 0 20 20" {...line}>
    <path d="M2.5 10h3.5l2-5 4 10 2-5h3.5" />
  </svg>
)

export const WantedIcon = () => (
  <svg width="18" height="18" viewBox="0 0 20 20" {...line}>
    <circle cx="10" cy="10" r="7" />
    <circle cx="10" cy="10" r="3" />
  </svg>
)

export const FlagIcon = () => (
  <svg width="22" height="22" viewBox="0 0 20 20" {...line}>
    <path d="M5 17.5v-15M5 3.5h10l-2.5 3.5L15 10.5H5" />
  </svg>
)

export const ReviewIcon = () => (
  <svg width="18" height="18" viewBox="0 0 20 20" {...line}>
    <path d="M4 10.5l3.5 3.5L16 5.5" />
  </svg>
)

export const FolderIcon = () => (
  <svg width="18" height="18" viewBox="0 0 20 20" {...line}>
    <path d="M2.5 6V15.5h15V7.5H9.5L8 5.5H3z" />
  </svg>
)

export const InboxIcon = () => (
  <svg width="18" height="18" viewBox="0 0 20 20" {...line}>
    <path d="M2.5 11l2.5-7h10l2.5 7v5.5h-15zM2.5 11h4.5l1 2h4l1-2h4.5" />
  </svg>
)

export const ServerIcon = () => (
  <svg width="18" height="18" viewBox="0 0 20 20" {...line}>
    <rect x="3" y="3" width="14" height="6" rx="1.5" />
    <rect x="3" y="11" width="14" height="6" rx="1.5" />
    <path d="M6 6h.01M6 14h.01" />
  </svg>
)

export const BackIcon = () => (
  <svg
    width="16"
    height="16"
    viewBox="0 0 20 20"
    fill="none"
    stroke="currentColor"
    strokeWidth="2"
    aria-hidden="true"
  >
    <path d="M12.5 4L6.5 10l6 6" />
  </svg>
)

export const PlayIcon = () => (
  <svg width="13" height="13" viewBox="0 0 14 14" aria-hidden="true">
    <path d="M3 1.5l9 5.5-9 5.5z" fill="currentColor" />
  </svg>
)

export const ListIcon = () => (
  <svg width="16" height="16" viewBox="0 0 16 16" {...line}>
    <path d="M2 3.5h12M2 8h12M2 12.5h12" />
  </svg>
)

export const GridIcon = () => (
  <svg width="16" height="16" viewBox="0 0 16 16" {...line}>
    <rect x="2" y="2" width="5" height="5" rx="1" />
    <rect x="9" y="2" width="5" height="5" rx="1" />
    <rect x="2" y="9" width="5" height="5" rx="1" />
    <rect x="9" y="9" width="5" height="5" rx="1" />
  </svg>
)

export const MoreIcon = () => (
  <svg width="16" height="16" viewBox="0 0 16 16" fill="currentColor" aria-hidden="true">
    <circle cx="3" cy="8" r="1.5" />
    <circle cx="8" cy="8" r="1.5" />
    <circle cx="13" cy="8" r="1.5" />
  </svg>
)

export const SettingsIcon = () => (
  <svg width="18" height="18" viewBox="0 0 20 20" {...line}>
    <circle cx="10" cy="10" r="2.6" />
    <path d="M10 2.5v2.2M10 15.3v2.2M2.5 10h2.2M15.3 10h2.2M4.7 4.7l1.6 1.6M13.7 13.7l1.6 1.6M4.7 15.3l1.6-1.6M13.7 6.3l1.6-1.6" />
  </svg>
)

export const UserIcon = () => (
  <svg width="18" height="18" viewBox="0 0 20 20" {...line}>
    <circle cx="10" cy="7" r="3.5" />
    <path d="M3.5 17c.8-3.2 3.4-5 6.5-5s5.7 1.8 6.5 5" />
  </svg>
)

export const SignOutIcon = () => (
  <svg width="18" height="18" viewBox="0 0 20 20" {...line}>
    <path d="M8 3.5H5a1.5 1.5 0 0 0-1.5 1.5v10A1.5 1.5 0 0 0 5 16.5h3M12.5 6.5L16 10l-3.5 3.5M16 10H8" />
  </svg>
)

// ── Player ──────────────────────────────────────────────────────────────────

const player = { width: 24, height: 24, viewBox: '0 0 24 24', 'aria-hidden': true } as const

export const PlayLargeIcon = () => (
  <svg {...player}>
    <path d="M7 4.5l13 7.5-13 7.5z" fill="currentColor" />
  </svg>
)

export const PauseIcon = () => (
  <svg {...player}>
    <path d="M6.5 4.5h4v15h-4zM13.5 4.5h4v15h-4z" fill="currentColor" />
  </svg>
)

export const SkipBackIcon = () => (
  <svg {...player} {...line} strokeWidth={1.8}>
    <path d="M4 5v5h5" />
    <path d="M4.6 14a8 8 0 1 0 1.9-7.3L4 10" />
    <text x="12" y="15.5" fontSize="7" textAnchor="middle" fill="currentColor" stroke="none">
      10
    </text>
  </svg>
)

export const SkipForwardIcon = () => (
  <svg {...player} {...line} strokeWidth={1.8}>
    <path d="M20 5v5h-5" />
    <path d="M19.4 14a8 8 0 1 1-1.9-7.3L20 10" />
    <text x="12" y="15.5" fontSize="7" textAnchor="middle" fill="currentColor" stroke="none">
      30
    </text>
  </svg>
)

export const VolumeIcon = ({ muted }: { muted: boolean }) => (
  <svg {...player} {...line} strokeWidth={1.8}>
    <path d="M4 9.5h3.5L12 5.5v13l-4.5-4H4z" />
    {muted ? (
      <path d="M16 9.5l5 5M21 9.5l-5 5" />
    ) : (
      <path d="M15.5 9a4 4 0 0 1 0 6M18 6.5a7.5 7.5 0 0 1 0 11" />
    )}
  </svg>
)

export const FullscreenIcon = ({ on }: { on: boolean }) => (
  <svg {...player} {...line} strokeWidth={1.8}>
    {on ? (
      <path d="M9 4v5H4M15 4v5h5M9 20v-5H4M15 20v-5h5" />
    ) : (
      <path d="M4 9V4h5M20 9V4h-5M4 15v5h5M20 15v5h-5" />
    )}
  </svg>
)

export const TracksIcon = () => (
  <svg {...player} {...line} strokeWidth={1.8}>
    <rect x="3" y="5" width="18" height="14" rx="2.5" />
    <path d="M7 12.5h4M13 12.5h4M7 15.5h7" />
  </svg>
)

export const WatchedIcon = ({ watched }: { watched: boolean }) => (
  <svg width="20" height="20" viewBox="0 0 20 20" aria-hidden="true">
    <circle
      cx="10"
      cy="10"
      r="8"
      fill={watched ? 'currentColor' : 'none'}
      stroke="currentColor"
      strokeWidth="1.7"
    />
    <path
      d="M6.5 10.2l2.4 2.4 4.6-5"
      fill="none"
      stroke={watched ? 'var(--bg)' : 'currentColor'}
      strokeWidth="1.8"
      strokeLinecap="round"
      strokeLinejoin="round"
    />
  </svg>
)

/** Icons from the detail pages' design, drawn on a 24 grid and sized by the caller. */
const stroke = {
  viewBox: '0 0 24 24',
  fill: 'none',
  stroke: 'currentColor',
  strokeWidth: 2,
  strokeLinecap: 'round',
  strokeLinejoin: 'round',
  'aria-hidden': true,
} as const

export const PlusIcon = () => (
  <svg width="20" height="20" {...stroke}>
    <path d="M12 5v14M5 12h14" />
  </svg>
)

export const ChevronDownIcon = () => (
  <svg width="16" height="16" {...stroke}>
    <path d="M6 9l6 6 6-6" />
  </svg>
)

export const ArrowLeftIcon = () => (
  <svg width="20" height="20" {...stroke}>
    <path d="M20 12H4M10 6l-6 6 6 6" />
  </svg>
)

export const ArrowRightIcon = () => (
  <svg width="20" height="20" {...stroke}>
    <path d="M4 12h16M14 6l6 6-6 6" />
  </svg>
)

export const PencilIcon = () => (
  <svg width="18" height="18" {...stroke}>
    <path d="M4 20h4L19 9l-4-4L4 16z" />
  </svg>
)

export const CheckIcon = () => (
  <svg width="16" height="16" {...stroke}>
    <path d="M5 12.5l4.5 4.5L19 7.5" />
  </svg>
)

export const SelectIcon = () => (
  <svg width="16" height="16" {...stroke}>
    <rect x="4" y="4" width="16" height="16" rx="4" />
    <path d="M8.5 12l2.5 2.5 4.5-5" />
  </svg>
)

export const AirDateIcon = () => (
  <svg width="24" height="24" {...stroke}>
    <rect x="4" y="5" width="16" height="15" rx="3" />
    <path d="M8 3v4M16 3v4M4 10h16" />
  </svg>
)
