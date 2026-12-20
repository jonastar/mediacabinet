import { useEffect, useRef, useState } from 'preact/hooks'

/** Something a screen fetches: the result, or why it couldn't, and a way to ask again. */
export interface Loaded<T> {
  data: T | null
  problem: string | null
  retry: () => void
}

/**
 * Fetches when the screen opens and whenever `key` changes. A retry keeps what's
 * showing until the new answer comes, so focus stays where it is.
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
  return { data, problem, retry: () => setAttempt((n) => n + 1) }
}
