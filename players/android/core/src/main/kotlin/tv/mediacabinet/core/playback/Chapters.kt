package tv.mediacabinet.core.playback

import tv.mediacabinet.core.api.Chapter

// The same rules as web/src/core/chapters.ts.

/** Within this many seconds of a chapter's start, "previous" goes to the one before. */
private const val RESTART_WINDOW = 3.0

/** The chapter playing at [seconds], or -1 before the first or with none. */
fun chapterAt(chapters: List<Chapter>, seconds: Double): Int =
    chapters.indexOfLast { seconds >= it.startSeconds }

/** Its title, or its number when the file only numbers it. */
fun chapterName(chapters: List<Chapter>, i: Int): String =
    chapters.getOrNull(i)?.title ?: "Chapter ${i + 1}"

/** Where the next chapter starts, if there's one after [seconds]. */
fun nextChapter(chapters: List<Chapter>, seconds: Double): Double? =
    chapters.getOrNull(chapterAt(chapters, seconds) + 1)?.startSeconds

/**
 * Where "previous chapter" goes from [seconds]: the start of this one, or the one
 * before when this one has only just started, as with tracks.
 */
fun previousChapter(chapters: List<Chapter>, seconds: Double): Double? {
    val i = chapterAt(chapters, seconds)
    if (i < 0) {
        return null
    }
    if (seconds - chapters[i].startSeconds > RESTART_WINDOW || i == 0) {
        return chapters[i].startSeconds
    }
    return chapters[i - 1].startSeconds
}
