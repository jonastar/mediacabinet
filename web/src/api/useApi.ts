import { useCallback, useEffect, useRef, useState } from 'react'

export interface ApiState<T> {
  data: T | null
  error: Error | null
  loading: boolean
  /** Fetches again, keeping the current data on screen until the new data arrives. */
  reload: () => Promise<void>
}

interface Result<T> {
  key: string | null
  data: T | null
  error: Error | null
}

/**
 * Fetches with `load` whenever `key` changes; `key` names what `load` fetches.
 * Pass a null key to skip fetching. Data from the previous key stays until the
 * new one arrives, so switching views doesn't flash. Only the latest request's
 * answer is used, so a slow reply can't overwrite a newer one.
 */
export function useApi<T>(key: string | null, load: () => Promise<T>): ApiState<T> {
  const [result, setResult] = useState<Result<T>>({ key: null, data: null, error: null })
  const loadRef = useRef(load)
  useEffect(() => {
    loadRef.current = load
  })
  /** Counts requests; only the latest one's answer is kept. */
  const latest = useRef(0)

  const fetchFor = useCallback(async (forKey: string) => {
    const request = ++latest.current
    try {
      const data = await loadRef.current()
      if (request === latest.current) {
        setResult({ key: forKey, data, error: null })
      }
    } catch (error) {
      if (request === latest.current) {
        setResult((r) => ({ ...r, key: forKey, error: error as Error }))
      }
    }
  }, [])

  useEffect(() => {
    if (key === null) {
      // Drops the answer to anything still on its way.
      latest.current++
    } else {
      fetchFor(key)
    }
  }, [key, fetchFor])

  const reload = useCallback(async () => {
    if (key !== null) {
      await fetchFor(key)
    }
  }, [key, fetchFor])

  return {
    data: result.data,
    error: result.key === key ? result.error : null,
    loading: key !== null && result.key !== key,
    reload,
  }
}
