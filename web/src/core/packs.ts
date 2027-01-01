import type { components } from '../api/schema.d.ts'
import { episodeLabel, seasonName } from './episode.ts'

type Schemas = components['schemas']
type Covers = Schemas['FetcherCovers']
type FoundEpisode = Schemas['FoundEpisode']
type PickedEpisode = Schemas['PickedEpisode']

export const plural = (n: number, one: string) => `${n} ${one}${n === 1 ? '' : 's'}`

/** `[1, 2, 3, 5]` → `Seasons 1–3 and 5`. Specials (0) come last. */
export function seasonsLabel(seasons: number[]): string {
  const runs: [number, number][] = []
  for (const s of seasons.filter((n) => n !== 0).sort((a, b) => a - b)) {
    const last = runs.at(-1)
    if (last && s === last[1] + 1) {
      last[1] = s
    } else {
      runs.push([s, s])
    }
  }
  const names = runs.map(([a, b]) => (a === b ? `${a}` : `${a}–${b}`))
  const numbered = names.length > 1 || (runs[0] && runs[0][0] !== runs[0][1])
  const parts = [
    names.length > 0 &&
      (numbered
        ? `Seasons ${names.slice(0, -1).join(', ')}${names.length > 1 ? ' and ' : ''}${names.at(-1)}`
        : seasonName(runs[0][0])),
    seasons.includes(0) && seasonName(0),
  ]
  return parts.filter(Boolean).join(' and ')
}

/** What a pack has: `Season 2 · 8 episodes, 3 missing`. */
export function packLabel(covers: Covers, episodes: FoundEpisode[]): string {
  if (episodes.length === 1) {
    return episodeLabel(episodes[0].number)
  }
  const missing = episodes.filter((e) => !e.has_file).length
  const count = `${plural(episodes.length, 'episode')}, ${missing === 0 ? 'none' : missing} missing`
  const seasons = covers.seasons ?? []
  const name = covers.series
    ? 'Whole series'
    : seasons.length > 0
      ? seasonsLabel(seasons)
      : episodes.length <= 3
        ? episodes.map((e) => episodeLabel(e.number)).join(', ')
        : null
  return [name, count].filter(Boolean).join(' · ')
}

export interface PackChoice {
  key: 'only' | 'missing' | 'all'
  label: string
  episodes: PickedEpisode[]
}

export interface PackChoices {
  choices: PackChoice[]
  /** Chosen from the start: never one that replaces files nobody asked about. */
  initial: PackChoice['key'] | null
  /** Left out, as something is getting them already. */
  underWay: number
}

/**
 * What can be got from a pack. `asked` is the episode Find was on: it's in every
 * choice, and a file it has is replaced, since getting it again is the point.
 */
export function packChoices(episodes: FoundEpisode[], asked: number | null): PackChoices {
  const target = episodes.find((e) => e.item_id === asked)
  const others = episodes.filter((e) => e !== target)
  const free = others.filter((e) => !e.in_progress)
  const missing = free.filter((e) => !e.has_file)
  const owned = free.filter((e) => e.has_file)
  const pick = (list: FoundEpisode[]): PickedEpisode[] =>
    // In the pack's order.
    episodes
      .filter((e) => e === target || list.includes(e))
      .map((e) => ({ item_id: e.item_id, replace: e.has_file }))

  const choices: PackChoice[] = []
  if (target) {
    const name = episodeLabel(target.number)
    choices.push({
      key: 'only',
      label: target.has_file ? `Only ${name}, and replace the one you have` : `Only ${name}`,
      episodes: pick([]),
    })
  }
  if (missing.length > 0) {
    const label =
      target?.has_file === true
        ? `${episodeLabel(target.number)} and the missing episodes (${missing.length + 1})`
        : `Missing episodes (${missing.length + (target ? 1 : 0)})`
    choices.push({ key: 'missing', label, episodes: pick(missing) })
  }
  if (owned.length > 0) {
    const all = pick(free)
    const replaced = all.filter((e) => e.replace).length
    choices.push({
      key: 'all',
      label:
        all.length === 1
          ? `Replace the one you have`
          : replaced === all.length
            ? `All ${all.length}, and replace the ones you have`
            : `All ${all.length}, and replace the ${replaced} you have`,
      episodes: all,
    })
  }
  const initial = choices.find((c) => c.key === 'missing') ?? choices.find((c) => c.key === 'only')
  return { choices, initial: initial?.key ?? null, underWay: others.length - free.length }
}

/** How many files a choice replaces that are better than the pack says it is. */
export function betterReplaced(
  picked: PickedEpisode[],
  episodes: FoundEpisode[],
  height: number | null | undefined,
): number {
  if (!height) {
    return 0
  }
  const replaced = new Set(picked.filter((p) => p.replace).map((p) => p.item_id))
  // Some room, as the same resolution can be a few lines more or less.
  return episodes.filter((e) => replaced.has(e.item_id) && (e.best_height ?? 0) > height * 1.1)
    .length
}
