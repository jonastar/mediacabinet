import { useEffect, useRef, useState, type RefObject } from 'react'

type CueTimes = WeakMap<TextTrackCue, [number, number]>

/** Moves every cue `delayMs` from where the file has it, remembering those times in `original`. */
function shiftCues(el: HTMLVideoElement, delayMs: number, original: CueTimes) {
  const d = delayMs / 1000
  for (const track of Array.from(el.textTracks)) {
    for (const cue of Array.from(track.cues ?? [])) {
      let times = original.get(cue)
      if (!times) {
        times = [cue.startTime, cue.endTime]
        original.set(cue, times)
      }
      cue.startTime = Math.max(0, times[0] + d)
      cue.endTime = Math.max(0, times[1] + d)
    }
  }
}

/**
 * Moves text subtitles later (positive) or earlier, in milliseconds: each cue
 * moves from where the file has it. Call `shift` once a track's cues have loaded.
 */
export function useSubtitleDelay(video: RefObject<HTMLVideoElement | null>) {
  const [delay, setDelay] = useState(0)
  /** Each cue's times as the file has them. */
  const original = useRef<CueTimes>(new WeakMap())

  useEffect(() => {
    if (video.current) {
      shiftCues(video.current, delay, original.current)
    }
  }, [video, delay])

  const shift = () => {
    if (video.current) {
      shiftCues(video.current, delay, original.current)
    }
  }

  return { delay, setDelay, shift }
}
