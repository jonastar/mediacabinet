import { useEffect, useRef, type RefObject } from 'react'

type CueTimes = WeakMap<TextTrackCue, [number, number]>

/** Moves every cue `by` seconds from where the file has it, remembering those times in `original`. */
function shiftCues(el: HTMLVideoElement, by: number, original: CueTimes) {
  for (const track of Array.from(el.textTracks)) {
    for (const cue of Array.from(track.cues ?? [])) {
      let times = original.get(cue)
      if (!times) {
        times = [cue.startTime, cue.endTime]
        original.set(cue, times)
      }
      cue.startTime = Math.max(0, times[0] + by)
      cue.endTime = Math.max(0, times[1] + by)
    }
  }
}

/**
 * Keeps text subtitles, which are timed as the file, `by` seconds from there:
 * for a stream that starts partway in, and the viewer's own delay. `url` is the
 * track's, whose cues are moved once they've loaded.
 */
export function useSubtitleShift(
  video: RefObject<HTMLVideoElement | null>,
  by: number,
  url: string | null,
) {
  /** Each cue's times as the file has them. */
  const original = useRef<CueTimes>(new WeakMap())

  useEffect(() => {
    const el = video.current
    const shift = () => {
      if (el) {
        shiftCues(el, by, original.current)
      }
    }
    shift()
    // React has no `onLoad` for tracks.
    const track = el?.querySelector('track')
    track?.addEventListener('load', shift)
    return () => track?.removeEventListener('load', shift)
  }, [video, by, url])
}
