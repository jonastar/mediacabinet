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
    <path d="M5 16V10M10 16V4M15 16V8" strokeLinecap="round" />
  </svg>
)

export const FolderIcon = () => (
  <svg width="18" height="18" viewBox="0 0 20 20" {...line}>
    <path d="M2.5 6V15.5h15V7.5H9.5L8 5.5H3z" />
  </svg>
)

export const VideoFileIcon = () => (
  <svg width="18" height="18" viewBox="0 0 20 20" {...line}>
    <path d="M5 2.5h7l3.5 3.5v11.5H5zM12 2.5V6h3.5M8.5 9v5l4-2.5z" />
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

export const SettingsIcon = () => (
  <svg width="18" height="18" viewBox="0 0 20 20" {...line}>
    <path
      strokeLinejoin="round"
      d="M15.8 7.82l2.01.43v3.5l-2.01.43-.15.38 1.11 1.73-2.47 2.47-1.73-1.11-.38.15-.43 2.01h-3.5l-.43-2.01-.38-.15-1.73 1.11-2.47-2.47 1.11-1.73-.15-.38-2.01-.43v-3.5l2.01-.43.15-.38-1.11-1.73 2.47-2.47 1.73 1.11.38-.15.43-2.01h3.5l.43 2.01.38.15 1.73-1.11 2.47 2.47-1.11 1.73z"
    />
    <circle cx="10" cy="10" r="2.6" />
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

export const SendFeedbackIcon = () => (
  <svg width="18" height="18" viewBox="0 0 20 20" {...line}>
    <path d="M3 4.5h14V14H9.5L6 17v-3H3z" strokeLinejoin="round" />
    <path d="M10 6.5v3.2M10 11.6v.1" strokeLinecap="round" />
  </svg>
)

export const RequestsIcon = () => (
  <svg width="18" height="18" viewBox="0 0 20 20" {...line}>
    <path d="M10 4v12M4 10h12" />
  </svg>
)

export const MyFeedbackIcon = () => (
  <svg width="18" height="18" viewBox="0 0 20 20" {...line}>
    <path d="M3 3.5h11v8H8L5 14v-2.5H3zM8.5 14.5H12l3 2.5v-2.5h2V7" strokeLinejoin="round" />
  </svg>
)

export const SearchIcon = () => (
  <svg width="18" height="18" viewBox="0 0 20 20" {...line}>
    <circle cx="9" cy="9" r="5.5" />
    <path d="M13 13l4 4" />
  </svg>
)

export const IncognitoIcon = () => (
  <svg width="18" height="18" viewBox="0 0 20 20" {...line} strokeLinecap="round">
    <path d="M2.5 10s2.8-5 7.5-5 7.5 5 7.5 5-2.8 5-7.5 5-7.5-5-7.5-5z" />
    <circle cx="10" cy="10" r="2.3" />
    <path d="M3.5 3.5l13 13" />
  </svg>
)

export const CastIcon = () => (
  <svg width="18" height="18" viewBox="0 0 20 20" {...line}>
    <path d="M2.5 13.5a4 4 0 0 1 4 4M2.5 10.5a7 7 0 0 1 7 7M2.5 7.5V5A1.5 1.5 0 0 1 4 3.5h12A1.5 1.5 0 0 1 17.5 5v10a1.5 1.5 0 0 1-1.5 1.5h-3.5" />
  </svg>
)

export const WarningIcon = () => (
  <svg width="18" height="18" viewBox="0 0 20 20" {...line} strokeLinejoin="round">
    <path d="M10 3l7.5 13h-15z" />
    <path d="M10 8v3.5M10 13.8v.2" />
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

export const CloseIcon = () => (
  <svg width="20" height="20" {...stroke}>
    <path d="M6 6l12 12M18 6L6 18" />
  </svg>
)

export const ChevronDownIcon = () => (
  <svg width="16" height="16" {...stroke}>
    <path d="M6 9l6 6 6-6" />
  </svg>
)

export const ReorderIcon = () => (
  <svg width="16" height="16" {...stroke}>
    <path d="M7 20V4M3 8l4-4 4 4M17 4v16M13 16l4 4 4-4" />
  </svg>
)

export const ArrowUpIcon = () => (
  <svg width="16" height="16" {...stroke}>
    <path d="M12 20V4M6 10l6-6 6 6" />
  </svg>
)

export const ArrowDownIcon = () => (
  <svg width="16" height="16" {...stroke}>
    <path d="M12 4v16M6 14l6 6 6-6" />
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
