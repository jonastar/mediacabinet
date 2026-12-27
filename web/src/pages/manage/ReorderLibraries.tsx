import { useEffect, useRef, useState } from 'react'
import { api, type Library } from '../../api/client'
import { ArrowDownIcon, ArrowUpIcon } from '../../components/Icons'
import styles from './ManageSidebar.module.css'

/**
 * The libraries with buttons to move each up and down. Every move is saved at
 * once, one after the other so that the last one wins.
 */
export function ReorderLibraries({
  libraries,
  reload,
}: {
  libraries: Library[]
  reload: () => void
}) {
  const [order, setOrder] = useState(libraries)
  const [error, setError] = useState<string | null>(null)
  const [moved, setMoved] = useState<{ id: number; by: -1 | 1 } | null>(null)
  const list = useRef<HTMLUListElement>(null)
  const saving = useRef<Promise<void>>(Promise.resolve())

  // Moving a row can take the focus off its button, and the first can't go up.
  useEffect(() => {
    if (moved) {
      const buttons = [
        ...(list.current?.querySelectorAll<HTMLButtonElement>(`[data-library="${moved.id}"]`) ??
          []),
      ]
      const [up, down] = buttons
      const same = moved.by < 0 ? up : down
      const other = moved.by < 0 ? down : up
      ;(same?.disabled ? other : same)?.focus()
    }
  }, [moved])

  const move = (index: number, by: -1 | 1) => {
    const next = [...order]
    const [library] = next.splice(index, 1)
    next.splice(index + by, 0, library)
    setOrder(next)
    setMoved({ id: library.id, by })
    setError(null)
    saving.current = saving.current
      .then(() => api.reorderLibraries(next.map((l) => l.id)))
      .catch(async (e: Error) => {
        setError(e.message)
        setOrder(await api.libraries().catch(() => libraries))
      })
      .finally(reload)
  }

  const at = moved ? order.findIndex((l) => l.id === moved.id) : -1
  return (
    <>
      <ul className={styles.reorderList} ref={list} aria-label="Order of the libraries">
        {order.map((l, i) => (
          <li key={l.id} className={styles.reorder}>
            <span className={styles.label} title={l.name}>
              {l.name}
            </span>
            <button
              type="button"
              className={styles.move}
              data-library={l.id}
              aria-label={`Move ${l.name} up`}
              title="Move up"
              disabled={i === 0}
              onClick={() => move(i, -1)}
            >
              <ArrowUpIcon />
            </button>
            <button
              type="button"
              className={styles.move}
              data-library={l.id}
              aria-label={`Move ${l.name} down`}
              title="Move down"
              disabled={i === order.length - 1}
              onClick={() => move(i, 1)}
            >
              <ArrowDownIcon />
            </button>
          </li>
        ))}
      </ul>
      {error && (
        <p className={styles.reorderError} role="alert">
          {error}
        </p>
      )}
      <span className="visually-hidden" role="status">
        {at >= 0 && `${order[at].name} is now ${at + 1} of ${order.length}`}
      </span>
    </>
  )
}
