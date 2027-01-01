import { useState } from 'react'
import { api, type Acquisition } from '../api/client'
import { useApi } from '../api/useApi'
import { retrier } from '../lib/retry'
import { failureOf } from '../lib/wording'
import styles from './Retry.module.css'

/** Has a plugin try again. Show it when `retrier` or `groupRetrier` finds one. */
export function RetryButton({
  title,
  className,
  retry,
  onError,
}: {
  title: string
  className?: string
  retry: () => Promise<void>
  /** Null when it starts, to clear the last one. */
  onError: (message: string | null) => void
}) {
  const [busy, setBusy] = useState(false)
  const start = async () => {
    setBusy(true)
    onError(null)
    try {
      await retry()
    } catch (e) {
      onError((e as Error).message)
    } finally {
      setBusy(false)
    }
  }
  return (
    <button
      type="button"
      className={className}
      aria-label={`Retry ${title}`}
      disabled={busy}
      onClick={start}
    >
      Retry
    </button>
  )
}

/** Retry for the episode or movie of a page, if its report can be. Only for admins. */
export function RetryItemButton({
  itemId,
  report,
  title,
  className,
  onError,
}: {
  itemId: number
  report: Acquisition | null
  title: string
  className?: string
  onError: (message: string | null) => void
}) {
  const plugins = useApi(report?.state === 'failed' ? 'plugins' : null, api.plugins)
  const plugin = retrier(plugins.data, report)
  return (
    plugin && (
      <RetryButton
        title={title}
        className={className}
        retry={() => api.fetcherRetry(itemId, plugin.id)}
        onError={onError}
      />
    )
  )
}

/** Why getting something failed, in full. */
export function FailureText({ report }: { report: Acquisition | null }) {
  const why = failureOf(report)
  return why && <span className={styles.failure}>{why}</span>
}
