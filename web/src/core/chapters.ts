/** A chapter as the API gives it, on the player's timeline. */
export interface Chapter {
  start_seconds: number
  end_seconds: number
  title?: string | null
}

/** Within this many seconds of a chapter's start, "previous" goes to the one before. */
const RESTART_WINDOW = 3

/** The chapter playing at `seconds`, or -1 before the first or with none. */
export function chapterAt(chapters: Chapter[], seconds: number): number {
  for (let i = chapters.length - 1; i >= 0; i--) {
    if (seconds >= chapters[i].start_seconds) {
      return i
    }
  }
  return -1
}

/** Its title, or its number when the file only numbers it. */
export function chapterName(chapters: Chapter[], i: number): string {
  return chapters[i]?.title ?? `Chapter ${i + 1}`
}

/** Where the next chapter starts, if there's one after `seconds`. */
export function nextChapter(chapters: Chapter[], seconds: number): number | null {
  return chapters[chapterAt(chapters, seconds) + 1]?.start_seconds ?? null
}

/**
 * Where "previous chapter" goes from `seconds`: the start of this one, or
 * the one before when this one has only just started, as with tracks.
 */
export function previousChapter(chapters: Chapter[], seconds: number): number | null {
  const i = chapterAt(chapters, seconds)
  if (i < 0) {
    return null
  }
  if (seconds - chapters[i].start_seconds > RESTART_WINDOW || i === 0) {
    return chapters[i].start_seconds
  }
  return chapters[i - 1].start_seconds
}
