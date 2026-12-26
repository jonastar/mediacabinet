import { useEffect, useRef } from 'react'

/** A call that takes longer than this has likely been lost, so it isn't waited for. */
const GIVE_UP_MS = 60_000

/**
 * Calls `reload` every `everyMs` while the tab is visible, and once when it
 * becomes visible again; with `now`, also right away. For what has no event to
 * wait for, such as what's playing right now. A `reload` that returns a promise
 * isn't called again until it's done, so on a slow connection the answers still arrive.
 */
export function usePoll(reload: () => unknown, everyMs: number, { now = false } = {}) {
  const callback = useRef(reload)
  useEffect(() => {
    callback.current = reload
  })
  /** When the call still running began. */
  const running = useRef<number | null>(null)
  useEffect(() => {
    const tick = () => {
      const now = Date.now()
      if (document.hidden || (running.current !== null && now - running.current < GIVE_UP_MS)) {
        return
      }
      running.current = now
      const done = () => {
        if (running.current === now) {
          running.current = null
        }
      }
      Promise.resolve(callback.current()).then(done, done)
    }
    if (now) {
      tick()
    }
    const timer = window.setInterval(tick, everyMs)
    document.addEventListener('visibilitychange', tick)
    return () => {
      window.clearInterval(timer)
      document.removeEventListener('visibilitychange', tick)
    }
  }, [everyMs, now])
}
