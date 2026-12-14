import { useState } from 'react'
import { api, type Library } from '../../api/client'
import { useApi } from '../../api/useApi'
import { Link } from '../../components/Link'
import ui from '../manage/ui.module.css'
import { FolderBrowser } from './FolderBrowser'
import { PlacementPanel } from './PlacementPanel'
import styles from './Libraries.module.css'

/** Which writable folder new series or movies go to: imports land there. */
function NewItems({ library, onChanged }: { library: Library; onChanged: () => void }) {
  const [error, setError] = useState<string | null>(null)
  const [busy, setBusy] = useState(false)
  const things = library.kind === 'movies' ? 'movies' : 'series'
  const writable = library.roots.filter((r) => !r.read_only)
  const current = library.roots.find((r) => r.id === library.new_items_root_id)

  const choose = async (rootId: number) => {
    setBusy(true)
    setError(null)
    try {
      await api.setNewItemsRoot(library.id, rootId)
      onChanged()
    } catch (e) {
      setError((e as Error).message)
    } finally {
      setBusy(false)
    }
  }

  return (
    <section
      aria-labelledby="library-new-items"
      className={`${styles.panel} ${current ? '' : styles.warning}`}
    >
      <h2 id="library-new-items">New items</h2>
      {writable.length === 0 ? (
        <p className={styles.muted} role="alert">
          Every folder here is read-only, so {library.name} can’t import new {things}. Make a folder
          writable, or add one Media Cabinet may write to.
        </p>
      ) : (
        <>
          <label className={styles.field} htmlFor="library-new-items-root">
            New {things} go to
          </label>
          <select
            id="library-new-items-root"
            className={styles.input}
            value={current?.id ?? ''}
            disabled={busy}
            onChange={(e) => e.target.value && choose(Number(e.target.value))}
          >
            {!current && <option value="">Choose a folder…</option>}
            {writable.map((r) => (
              <option key={r.id} value={r.id}>
                {r.path}
              </option>
            ))}
          </select>
          <p className={styles.muted} role={current ? undefined : 'alert'}>
            {current
              ? `Imports of ${things} already here go to their own folder, unless it’s read-only.`
              : `Choose a folder, or ${library.name} can’t import new ${things}.`}
          </p>
        </>
      )}
      {error && (
        <p className={styles.error} role="alert">
          {error}
        </p>
      )}
    </section>
  )
}

/** A folder whose finished videos are imported on their own, and what in it needs a person. */
function InboxPanel({ library, onChanged }: { library: Library; onChanged: () => void }) {
  const [path, setPath] = useState(library.inbox_path ?? '')
  const [error, setError] = useState<string | null>(null)
  const [busy, setBusy] = useState(false)
  const [checking, setChecking] = useState(false)
  const inbox = useApi(
    library.inbox_path ? `inbox:${library.id}:${library.inbox_path}` : null,
    () => api.inbox(library.id),
  )

  const save = async (next: string) => {
    setBusy(true)
    setError(null)
    try {
      await api.setInbox(library.id, next)
      onChanged()
    } catch (e) {
      setError((e as Error).message)
    } finally {
      setBusy(false)
    }
  }

  const check = async () => {
    setError(null)
    try {
      await api.checkInbox(library.id)
      setChecking(true)
    } catch (e) {
      setError((e as Error).message)
    }
  }

  const held = inbox.data?.attention ?? []
  return (
    <section aria-labelledby="library-inbox" className={styles.panel}>
      <h2 id="library-inbox">Inbox</h2>
      <p className={styles.muted}>
        A folder Media Cabinet owns: finished videos that land in it are imported into{' '}
        {library.name} by the layout. Point a download client’s “move completed downloads to” folder
        here. Files are hard linked when they’re on the same disk as the library, so the client
        keeps seeding, and moved otherwise. Anything that can’t be placed stays in the inbox for you
        to look at.
      </p>
      <FolderBrowser
        id="inbox-path"
        label="Inbox folder"
        value={path}
        placeholder="/downloads/complete/tv"
        action={busy ? 'Saving…' : library.inbox_path ? 'Change' : 'Use this folder'}
        busy={busy || path.trim() === (library.inbox_path ?? '')}
        onChange={setPath}
        onSubmit={save}
      />
      {error && (
        <p className={styles.error} role="alert">
          {error}
        </p>
      )}
      {library.inbox_path && (
        <>
          <span
            className={`${styles.status} ${styles[inbox.data?.online === false ? 'bad' : 'ok']}`}
            role="status"
          >
            <span className={styles.dot} aria-hidden="true" />
            {inbox.data?.online === false
              ? 'The folder can’t be reached'
              : `Looked at every minute${held.length ? ` · ${held.length} need${held.length === 1 ? 's' : ''} you` : ''}`}
          </span>
          {held.length > 0 && (
            <ul className={styles.inboxList}>
              {held.map((f) => (
                <li key={f.path}>
                  <span className={styles.mono}>{f.relative_path}</span>
                  <span className={styles.muted}>{f.reason}</span>
                </li>
              ))}
            </ul>
          )}
          <div className={styles.actions}>
            {held.length > 0 && (
              <Link
                to={`/manage/libraries/${library.id}/import?path=${encodeURIComponent(library.inbox_path)}`}
                className={`${styles.button} ${styles.small} ${styles.buttonLink}`}
              >
                Import by hand
              </Link>
            )}
            <button type="button" className={`${styles.button} ${styles.small}`} onClick={check}>
              Look again now
            </button>
            <button
              type="button"
              className={`${styles.button} ${styles.small} ${styles.danger}`}
              disabled={busy}
              onClick={() => {
                setPath('')
                save('')
              }}
            >
              Stop using it
            </button>
            {checking && <Link to="/manage/tasks">See how it’s going in Tasks</Link>}
          </div>
        </>
      )}
    </section>
  )
}

/** Where new things go, and the folder they can arrive in. */
export function NewItemsTab({ library, onChanged }: { library: Library; onChanged: () => void }) {
  if (library.roots.length === 0) {
    return <div className={ui.empty}>Add a folder first.</div>
  }
  // Changes to roots change the placement example; refetch it when they do.
  const version = library.roots.map((r) => `${r.id}:${r.read_only}:${r.layout_template}`).join('|')
  return (
    <>
      <NewItems library={library} onChanged={onChanged} />
      {library.roots.some((r) => !r.read_only) && (
        <InboxPanel key={library.inbox_path ?? ''} library={library} onChanged={onChanged} />
      )}
      <PlacementPanel libraryId={library.id} version={version} />
    </>
  )
}
