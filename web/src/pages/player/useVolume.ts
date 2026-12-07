import { useEffect, useLayoutEffect, useRef, useState, type RefObject } from 'react'

const VOLUME_KEY = 'mc:player-volume'
/** How long the volume slider stays open after a change from a key or elsewhere. */
const SHOWN_MS = 1500

/** The volume and mute last set, so they carry over to the next video. */
function savedVolume(): { volume: number; muted: boolean } {
  try {
    const saved = JSON.parse(localStorage.getItem(VOLUME_KEY) ?? 'null')
    if (typeof saved?.volume === 'number' && saved.volume >= 0 && saved.volume <= 1) {
      return { volume: saved.volume, muted: saved.muted === true }
    }
  } catch {
    // Nothing usable saved.
  }
  return { volume: 1, muted: false }
}

function setLevel(el: HTMLVideoElement, volume: number, muted: boolean) {
  el.volume = volume
  el.muted = muted
}

/**
 * The video's volume and mute: it starts at the last ones used, and saves them
 * as they change. `shown` opens the slider for a moment after a change, and
 * `onShow` is called when it does. Pass `onVolumeChange` to the video.
 */
export function useVolume(video: RefObject<HTMLVideoElement | null>, onShow: () => void) {
  const [initial] = useState(savedVolume)
  const [volume, setVolume] = useState(initial.volume)
  const [muted, setMuted] = useState(initial.muted)
  const [shown, setShown] = useState(false)
  const shownTimer = useRef<number | undefined>(undefined)

  useLayoutEffect(() => {
    const el = video.current
    if (el) {
      setLevel(el, initial.volume, initial.muted)
    }
  }, [video, initial])

  useEffect(() => () => window.clearTimeout(shownTimer.current), [])

  /** Sets the volume, unmuting unless it's set to nothing. */
  const change = (to: number) => {
    const el = video.current
    if (el) {
      const volume = Math.min(Math.max(to, 0), 1)
      setLevel(el, volume, volume === 0)
    }
  }

  /** Unmuting from nothing starts at half volume, so it can be heard. */
  const toggleMute = () => {
    const el = video.current
    if (!el) {
      return
    }
    if (el.muted && el.volume === 0) {
      change(0.5)
    } else {
      setLevel(el, el.volume, !el.muted)
    }
  }

  const onVolumeChange = (e: { currentTarget: HTMLVideoElement }) => {
    const { volume: to, muted: nowMuted } = e.currentTarget
    // The saved volume set on opening isn't a change to show.
    if (to !== volume || nowMuted !== muted) {
      onShow()
      setShown(true)
      window.clearTimeout(shownTimer.current)
      shownTimer.current = window.setTimeout(() => setShown(false), SHOWN_MS)
    }
    setVolume(to)
    setMuted(nowMuted)
    try {
      localStorage.setItem(VOLUME_KEY, JSON.stringify({ volume: to, muted: nowMuted }))
    } catch {
      // Not remembered; it still changes.
    }
  }

  /** What can be heard: nothing while muted. */
  const level = muted ? 0 : volume
  return { volume, muted, level, shown, change, toggleMute, onVolumeChange }
}
