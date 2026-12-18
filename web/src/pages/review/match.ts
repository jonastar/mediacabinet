import type { ImportGuess } from '../../api/client'
import { withYear } from '../libraries/roots'

/** What a file is to be imported as: episodes of one series, or a movie. */
export interface Match {
  items: number[]
  label: string
  /** The movie or one of the episodes already has a file, if known. */
  hasFile?: boolean
}

/** A guess that says which episodes or movie, as a match; null when it doesn't. */
export function matchOf(g: ImportGuess): Match | null {
  const name = withYear(g.title, g.year)
  if (g.kind === 'movie') {
    return { items: [g.item_id], label: name, hasFile: g.has_file }
  }
  if (g.episodes.length === 0) {
    return null
  }
  const eps = g.episodes.map((e) => e.label).join(' + ')
  const title = g.episodes.length === 1 && g.episodes[0].title ? ` · ${g.episodes[0].title}` : ''
  return {
    items: g.episodes.map((e) => e.id),
    label: `${name} · ${eps}${title}`,
    hasFile: g.has_file,
  }
}
