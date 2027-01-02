import { useInitialFocus } from '../focus'

/** Shown instead of the app when it and the server are too far apart to work together. */
export function Outdated({
  problem,
  checking,
  onRetry,
  onChangeServer,
}: {
  problem: string
  checking: boolean
  onRetry: () => void
  onChangeServer: () => void
}) {
  useInitialFocus(true)

  return (
    <main className="center">
      <h1>Time to update</h1>
      <p className="muted" role="alert">
        {problem}
      </p>
      <div className="actions">
        <button data-first onClick={onRetry}>
          {checking ? 'Checking…' : 'Try again'}
        </button>
        <button onClick={onChangeServer}>Change server</button>
      </div>
    </main>
  )
}
