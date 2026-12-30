import { useLibraryList } from '../../api/shared'
import { useRef, useState } from 'react'
import { api, type MovePlan, type SeriesDetail } from '../../api/client'
import styles from './ManagePanels.module.css'

type Action = { kind: 'organize' } | { kind: 'move'; rootId: number }

/** Organise files to the layout, or move the series to another root, with a preview first. */
export function LocationActions({
  series,
  onDone,
}: {
  series: SeriesDetail
  onDone: () => Promise<unknown>
}) {
  const libraries = useLibraryList()
  const [action, setAction] = useState<Action | null>(null)
  const [plan, setPlan] = useState<MovePlan | null>(null)
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState<string | null>(null)
  /** Counts previews, so only the last one asked for is shown. */
  const asked = useRef(0)

  const current = new Set(series.locations.map((l) => l.root_id))
  const targets = (libraries.data ?? [])
    .filter((l) => l.kind === 'tv')
    .flatMap((l) => l.roots)
    .filter((r) => !r.read_only && r.online && !current.has(r.id))
  const writable = series.locations.some((l) => !l.read_only && l.online)

  const run = (a: Action, dryRun: boolean) =>
    a.kind === 'organize'
      ? api.organize(series.id, dryRun)
      : api.moveSeries(series.id, a.rootId, dryRun)

  const preview = async (a: Action) => {
    const request = ++asked.current
    setAction(a)
    setPlan(null)
    setError(null)
    try {
      const planned = await run(a, true)
      if (request === asked.current) {
        setPlan(planned)
      }
    } catch (e) {
      if (request === asked.current) {
        setError((e as Error).message)
      }
    }
  }

  const apply = async () => {
    if (!action) {
      return
    }
    setBusy(true)
    setError(null)
    try {
      const done = await run(action, false)
      setPlan(done)
      await onDone()
    } catch (e) {
      setError((e as Error).message)
    } finally {
      setBusy(false)
    }
  }

  const changes = plan ? plan.moves.length + plan.folders.length : 0

  const cancel = () => {
    asked.current += 1
    setPlan(null)
    setAction(null)
  }

  return (
    <>
      <div className={`${styles.buttons} ${styles.wrap}`}>
        {writable && (
          <button
            type="button"
            className={styles.button}
            onClick={() => preview({ kind: 'organize' })}
          >
            Organize files…
          </button>
        )}
        {targets.length > 0 && (
          <label className={`${styles.field} ${styles.fullWidth}`}>
            Move series to
            <select
              value={action?.kind === 'move' ? action.rootId : ''}
              onChange={(e) =>
                e.target.value && preview({ kind: 'move', rootId: Number(e.target.value) })
              }
            >
              <option value="">Choose a folder…</option>
              {targets.map((r) => (
                <option key={r.id} value={r.id}>
                  {r.path}
                </option>
              ))}
            </select>
          </label>
        )}
      </div>
      {error && <span className={styles.warning}>{error}</span>}
      {plan && (
        <div className={styles.plan}>
          {changes === 0 && plan.skipped.length === 0 && (
            <span className={styles.muted}>Nothing to do: every file is already in place.</span>
          )}
          {plan.moves.length > 0 && (
            <span className={styles.muted}>
              {plan.applied ? 'Moved' : 'Will move'} {plan.moves.length}{' '}
              {plan.moves.length === 1 ? 'file' : 'files'}:
            </span>
          )}
          <ul>
            {plan.moves.slice(0, 8).map((m) => (
              <li key={m.file_id} className={styles.mono}>
                {m.to}
              </li>
            ))}
            {plan.moves.length > 8 && (
              <li className={styles.muted}>…and {plan.moves.length - 8} more</li>
            )}
          </ul>
          {plan.folders.map((f) => (
            <span key={`${f.root_id}:${f.from}`} className={styles.muted}>
              {plan.applied ? 'Renamed' : 'Will rename'} the series folder to{' '}
              <span className={styles.mono}>{f.to}</span>
            </span>
          ))}
          {plan.skipped.map((s) => (
            <span key={s} className={styles.muted}>
              Skipped: {s}
            </span>
          ))}
          {!plan.applied && changes > 0 && (
            <div className={styles.buttons}>
              <button
                type="button"
                className={`${styles.button} ${styles.primary}`}
                disabled={busy}
                onClick={apply}
              >
                {busy ? 'Moving…' : action?.kind === 'organize' ? 'Rename' : 'Move files'}
              </button>
              <button type="button" className={styles.button} onClick={cancel}>
                Cancel
              </button>
            </div>
          )}
        </div>
      )}
    </>
  )
}
