/** The player's icons, from design A2. Decorative: always aria-hidden. */
const props = (size: number, strokeWidth = 2) =>
  ({
    width: size,
    height: size,
    viewBox: '0 0 24 24',
    fill: 'none',
    stroke: 'currentColor',
    strokeWidth,
    strokeLinecap: 'round',
    strokeLinejoin: 'round',
    'aria-hidden': true,
  }) as const

export const ChevronLeft = ({ size = 20 }: { size?: number }) => (
  <svg {...props(size)}>
    <path d="M15 18l-6-6 6-6" />
  </svg>
)

export const ChevronRight = ({ size = 18 }: { size?: number }) => (
  <svg {...props(size)}>
    <path d="M9 18l6-6-6-6" />
  </svg>
)

export const ChevronUp = () => (
  <svg {...props(14)}>
    <path d="M6 15l6-6 6 6" />
  </svg>
)

export const Play = () => (
  <svg {...props(24)}>
    <path
      d="M8 5.5v13a1 1 0 0 0 1.5.9l10.2-6.5a1 1 0 0 0 0-1.7L9.5 4.6A1 1 0 0 0 8 5.5z"
      fill="currentColor"
      stroke="none"
    />
  </svg>
)

export const Pause = () => (
  <svg {...props(24)}>
    <rect x="6" y="5" width="4" height="14" rx="1" fill="currentColor" stroke="none" />
    <rect x="14" y="5" width="4" height="14" rx="1" fill="currentColor" stroke="none" />
  </svg>
)

export const Next = () => (
  <svg {...props(22)}>
    <path d="M5 5l10 7-10 7z" fill="currentColor" />
    <path d="M19 5v14" />
  </svg>
)

export const Volume = ({ muted, low = false }: { muted: boolean; low?: boolean }) => (
  <svg {...props(22)}>
    <path d="M11 5L6 9H2v6h4l5 4z" />
    {muted ? (
      <path d="M22 9l-6 6M16 9l6 6" />
    ) : (
      <>
        <path d="M15.5 8.5a5 5 0 0 1 0 7" />
        {!low && <path d="M19 5a10 10 0 0 1 0 14" />}
      </>
    )}
  </svg>
)

/** A waveform, so the audio track button isn't read as the mute button. */
export const AudioTrack = () => (
  <svg {...props(22)}>
    <path d="M4 10v4M8 6v12M12 9v6M16 4v16M20 10v4" />
  </svg>
)

export const Subtitles = () => (
  <svg {...props(22)}>
    <rect x="3" y="5" width="18" height="14" rx="2" />
    <path d="M7 13h4M13 13h4M7 16h7" />
  </svg>
)

export const Panel = () => (
  <svg {...props(22)}>
    <rect x="3" y="4" width="18" height="16" rx="2" />
    <path d="M15 4v16" />
  </svg>
)

export const Gear = () => (
  <svg {...props(22)}>
    <circle cx="12" cy="12" r="3" />
    <path d="M19.4 15a1.7 1.7 0 0 0 .3 1.8l.1.1a2 2 0 1 1-2.8 2.8l-.1-.1a1.7 1.7 0 0 0-1.8-.3 1.7 1.7 0 0 0-1 1.5V21a2 2 0 1 1-4 0v-.1a1.7 1.7 0 0 0-1.1-1.5 1.7 1.7 0 0 0-1.8.3l-.1.1a2 2 0 1 1-2.8-2.8l.1-.1a1.7 1.7 0 0 0 .3-1.8 1.7 1.7 0 0 0-1.5-1H3a2 2 0 1 1 0-4h.1a1.7 1.7 0 0 0 1.5-1.1 1.7 1.7 0 0 0-.3-1.8l-.1-.1a2 2 0 1 1 2.8-2.8l.1.1a1.7 1.7 0 0 0 1.8.3H9a1.7 1.7 0 0 0 1-1.5V3a2 2 0 1 1 4 0v.1a1.7 1.7 0 0 0 1 1.5 1.7 1.7 0 0 0 1.8-.3l.1-.1a2 2 0 1 1 2.8 2.8l-.1.1a1.7 1.7 0 0 0-.3 1.8V9a1.7 1.7 0 0 0 1.5 1H21a2 2 0 1 1 0 4h-.1a1.7 1.7 0 0 0-1.5 1z" />
  </svg>
)

export const Fullscreen = ({ on }: { on: boolean }) => (
  <svg {...props(22)}>
    {on ? (
      <path d="M9 4v5H4M15 4v5h5M9 20v-5H4M15 20v-5h5" />
    ) : (
      <path d="M4 9V4h5M20 9V4h-5M4 15v5h5M20 15v5h-5" />
    )}
  </svg>
)

export const Check = () => (
  <svg {...props(16, 2.5)}>
    <path d="M5 12l5 5 9-10" />
  </svg>
)

export const Flag = () => (
  <svg {...props(16)}>
    <path d="M4 22V4" />
    <path d="M4 4h12l-2 4 2 4H4" />
  </svg>
)
