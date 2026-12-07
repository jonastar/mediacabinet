import { useEffect, useRef } from 'react'

/**
 * Calls `reload` every `everyMs` while the tab is visible, and once when it
 * becomes visible again; with `now`, also right away. For what has no event to
 * wait for, such as what's playing right now.
 */
export function usePoll(reload: () => void, everyMs: number, { now = false } = {}) {
  const callback = useRef(reload)
  useEffect(() => {
    callback.current = reload
  })
  useEffect(() => {
    const tick = () => {
      if (!document.hidden) {
        callback.current()
      }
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
