import { useLibraryList } from '../../api/shared'
import { useEffect } from 'react'

/**
 * All libraries, kept current: by live events (in `api/shared`), and every second
 * while anything scans or refreshes.
 */
export function useLibraries() {
  const libraries = useLibraryList()
  const reload = libraries.reload
  const busy = libraries.data?.some((l) => l.refreshing || l.roots.some((r) => r.scanning)) ?? false
  useEffect(() => {
    if (!busy) {
      return
    }
    const timer = window.setInterval(reload, 1000)
    return () => window.clearInterval(timer)
  }, [busy, reload])
  return libraries
}
