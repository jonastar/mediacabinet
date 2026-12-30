import { useEffect, useRef, useState } from 'preact/hooks'

/** Something a screen fetches: the result, or why it couldn't, and a way to ask again. */
export interface Loaded<T> {
  data: T | null
  problem: string | null
  retry: () => void
}

/** The network can take a moment to come back when a TV wakes, so a refresh tries again. */
const RETURN_TRIES = 4
const RETURN_RETRY_MS = 3000

/**
 * Fetches again when the app comes back to the front, as when the TV is turned
 * on again, since something may have been watched on another device meanwhile.
 * If that fails, what's showing stays.
 */
export function useReturn<T>(load: () => Promise<T>, onLoaded: (loaded: T) => void) {
  const latestRef = useRef({ load, onLoaded })
  useEffect(() => {
    latestRef.current = { load, onLoaded }
  })
  useEffect(() => {
    /** Counts returns, so leaving again or closing the screen drops the one under way. */
    const returns = { count: 0 }
    let timer: number | undefined
    const attempt = (id: number, triesLeft: number) => {
      latestRef.current.load().then(
        (loaded) => {
          if (id === returns.count) {
            latestRef.current.onLoaded(loaded)
          }
        },
        () => {
          if (id === returns.count && triesLeft > 1) {
            timer = window.setTimeout(() => attempt(id, triesLeft - 1), RETURN_RETRY_MS)
          }
        },
      )
    }
    const onChange = () => {
      returns.count++
      window.clearTimeout(timer)
      if (!document.hidden) {
        attempt(returns.count, RETURN_TRIES)
      }
    }
    document.addEventListener('visibilitychange', onChange)
    return () => {
      returns.count++
      window.clearTimeout(timer)
      document.removeEventListener('visibilitychange', onChange)
    }
  }, [])
}

/**
 * Fetches when the screen opens and whenever `key` changes. A retry keeps what's
 * showing until the new answer comes, so focus stays where it is. Coming back to
 * the app fetches again too.
 */
export function useLoad<T>(load: () => Promise<T>, key: string | number): Loaded<T> {
  const [data, setData] = useState<T | null>(null)
  const [problem, setProblem] = useState<string | null>(null)
  const [attempt, setAttempt] = useState(0)
  // `load` is a new function each render; `key` says when it means something new.
  // Kept up to date first, as effects run in order.
  const loadRef = useRef(load)
  useEffect(() => {
    loadRef.current = load
  })
  /** Counts requests. */
  const latestRef = useRef(0)
  useEffect(() => {
    // Only the latest request's answer is used, so a slow reply can't overwrite a newer one.
    const request = ++latestRef.current
    setProblem(null)
    loadRef.current().then(
      (loaded) => {
        if (request === latestRef.current) {
          setData(loaded)
        }
      },
      (err: Error) => {
        if (request === latestRef.current) {
          setProblem(err.message)
        }
      },
    )
  }, [key, attempt])
  useReturn(load, (loaded) => {
    // Newer than anything still on its way.
    latestRef.current++
    setProblem(null)
    setData(loaded)
  })
  return { data, problem, retry: () => setAttempt((n) => n + 1) }
}
