import { useState } from 'react'
import { api, type Motd } from '../api/client'
import { useApi } from '../api/useApi'
import { useLiveEvents } from './live'

/** When the dismissed banner last changed; a newer one shows again. */
const DISMISSED_KEY = 'motd.dismissed'

function dismissedAt(): number {
  try {
    return Number(window.localStorage.getItem(DISMISSED_KEY)) || 0
  } catch {
    return 0
  }
}

/** The server's message of the day while it isn't dismissed, and how to dismiss it. */
export function useMotd(): { motd: Motd | null; dismiss: () => void } {
  const motd = useApi('motd', api.motd)
  useLiveEvents(['server.changed'], motd.reload)
  const [dismissed, setDismissed] = useState(dismissedAt)
  const current = motd.data?.motd
  if (!current || current.changed_at <= dismissed) {
    return { motd: null, dismiss: () => {} }
  }
  const dismiss = () => {
    try {
      window.localStorage.setItem(DISMISSED_KEY, String(current.changed_at))
    } catch {
      // Blocked storage: it stays dismissed until the page reloads.
    }
    setDismissed(current.changed_at)
  }
  return { motd: current, dismiss }
}
