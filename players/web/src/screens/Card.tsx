import { artworkUrl } from '../api'

/** A poster, or with `landscape` a 16:9 card, with its title and a line under it. */
export function Card({
  title,
  detail,
  image,
  badge,
  empty,
  first,
  focusKey,
  landscape,
  watched,
  onSelect,
}: {
  title: string
  detail?: string | null
  image: string | null
  /** On the picture, such as "Watched" or "2 new". */
  badge?: string | null
  /** Nothing to watch yet: the picture is grey. */
  empty?: boolean
  first?: boolean
  focusKey: string
  landscape?: boolean
  /** How far through it someone is, from 0 to 1. */
  watched?: number
  onSelect: () => void
}) {
  return (
    <button
      className={landscape ? 'card landscape' : 'card'}
      data-first={first ? '' : undefined}
      data-key={focusKey}
      onClick={onSelect}
    >
      <span className={empty ? 'poster empty' : 'poster'}>
        {image ? <img src={image} alt="" /> : <span className="poster-title">{title}</span>}
        {badge && <span className="card-badge">{badge}</span>}
        {!!watched && (
          <span className="card-progress">
            <span style={{ width: `${watched * 100}%` }} />
          </span>
        )}
      </span>
      <span className="card-title">{title}</span>
      {detail && <span className="card-detail">{detail}</span>}
    </button>
  )
}

/** The first of `wanted` an item has, as an image URL; null without a media token yet. */
export function pickArtwork(
  id: number,
  kinds: string[],
  wanted: string[],
  token: string | null,
): string | null {
  const kind = wanted.filter((k) => kinds.indexOf(k) >= 0)[0]
  return kind && token ? artworkUrl(id, kind, token) : null
}
