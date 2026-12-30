import { useState } from 'react'
import { api, type Library, type TransferMode } from '../../api/client'
import { LOCALE } from '../../core/locale'
import { useApi } from '../../api/useApi'
import { Link } from '../../components/Link'
import ui from '../manage/ui.module.css'
import { PathPicker } from '../../components/PathPicker'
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

/** The quality profile titles get when they're requested or added by hand. */
function DefaultProfile({ library, onChanged }: { library: Library; onChanged: () => void }) {
  const profiles = useApi('quality-profiles', api.qualityProfiles)
  const [error, setError] = useState<string | null>(null)
  const [busy, setBusy] = useState(false)
  const things = library.kind === 'movies' ? 'movies' : 'series'

  const choose = async (profile: number | null) => {
    setBusy(true)
    setError(null)
    try {
      await api.setLibraryQualityProfile(library.id, profile)
      onChanged()
    } catch (e) {
      setError((e as Error).message)
    } finally {
      setBusy(false)
    }
  }

  const problem = error ?? profiles.error?.message
  return (
    <section aria-labelledby="library-quality" className={styles.panel}>
      <h2 id="library-quality">Default quality profile</h2>
      <label className={styles.field} htmlFor="library-quality-profile">
        For {things} that are requested or added by hand
      </label>
      <select
        id="library-quality-profile"
        className={styles.input}
        value={library.quality_profile_id ?? ''}
        disabled={busy || !profiles.data}
        onChange={(e) => choose(e.target.value === '' ? null : Number(e.target.value))}
      >
        <option value="">None: any file will do</option>
        {profiles.data?.map((p) => (
          <option key={p.id} value={p.id}>
            {p.name}
          </option>
        ))}
      </select>
      <p className={styles.muted}>
        You can pick another when you approve or add one. Changing this leaves {things} already in{' '}
        {library.name} as they are.
      </p>
      {problem && (
        <p className={styles.error} role="alert">
          {problem}
        </p>
      )}
    </section>
  )
}

/** The inbox's transfer choices: the import tool's, worded for files that land in a folder. */
const TRANSFERS: { mode: TransferMode; label: string; note: string }[] = [
  {
    mode: 'hardlink',
    label: 'Hard link',
    note: 'No extra space, and the file stays in the inbox, so a download client keeps seeding. When the inbox is on another disk than the library, it’s copied instead.',
  },
  {
    mode: 'copy',
    label: 'Copy',
    note: 'The file stays in the inbox. Needs space for a second copy.',
  },
  {
    mode: 'move',
    label: 'Move',
    note: 'The file leaves the inbox. A download client that seeds from it loses it.',
  },
]

const DONE: Record<TransferMode, string> = {
  hardlink: 'hard linked',
  copy: 'copied',
  move: 'moved',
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
  const things = library.kind === 'movies' ? 'movies' : 'series'

  const change = async (action: () => Promise<unknown>) => {
    setBusy(true)
    setError(null)
    try {
      await action()
      onChanged()
    } catch (e) {
      setError((e as Error).message)
    } finally {
      setBusy(false)
    }
  }
  const save = (next: string) => change(() => api.setInbox(library.id, next))

  const check = async () => {
    setError(null)
    try {
      await api.checkInbox(library.id)
      setChecking(true)
    } catch (e) {
      setError((e as Error).message)
    }
  }

  const held = inbox.data?.attention.length ?? 0
  const recent = inbox.data?.recent ?? []
  return (
    <section aria-labelledby="library-inbox" className={styles.panel}>
      <h2 id="library-inbox">Inbox</h2>
      <p className={styles.muted}>
        A folder Media Cabinet owns: finished videos that land in it are imported into{' '}
        {library.name} by the layout. Point a download client’s “move completed downloads to” folder
        here. What can’t be placed waits in the review queue.
      </p>
      <PathPicker
        id="inbox-path"
        label="Inbox folder"
        value={path}
        placeholder="/downloads/complete/tv"
        action={busy ? 'Saving…' : library.inbox_path ? 'Change' : 'Use this folder'}
        busy={busy || path.trim() === (library.inbox_path ?? '')}
        onChange={setPath}
        onSubmit={save}
      />
      {library.inbox_path && (
        <>
          <div className={styles.block}>
            <span className={styles.label}>How files are imported</span>
            <div
              role="radiogroup"
              aria-label="How files are imported"
              className={styles.policyOptions}
            >
              {TRANSFERS.map((t) => (
                <label key={t.mode} className={styles.policyOption}>
                  <input
                    type="radio"
                    name="inbox-transfer"
                    checked={library.inbox_transfer === t.mode}
                    disabled={busy}
                    onChange={() =>
                      change(() => api.setInboxOptions(library.id, { inbox_transfer: t.mode }))
                    }
                  />
                  <span className={styles.policyText}>
                    <b>{t.label}</b>
                    <span>{t.note}</span>
                  </span>
                </label>
              ))}
            </div>
          </div>
          <label className={styles.policyOption}>
            <input
              type="checkbox"
              checked={library.inbox_adds}
              disabled={busy}
              onChange={(e) =>
                change(() => api.setInboxOptions(library.id, { inbox_adds: e.target.checked }))
              }
            />
            <span className={styles.policyText}>
              <b>Add new {things}</b>
              <span>
                When a video is of {library.kind === 'movies' ? 'a movie' : 'a series'} not in{' '}
                {library.name} yet, and the metadata provider is sure which, it’s added and the
                video imported. Otherwise it waits in the review queue.
              </span>
            </span>
          </label>
        </>
      )}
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
              : 'Looked at every minute'}
            {held > 0 && (
              <>
                {' · '}
                <Link to="/manage/review">{held} waiting in the review queue</Link>
              </>
            )}
          </span>
          {recent.length > 0 && (
            <div className={styles.block}>
              <span className={styles.label}>Last imported</span>
              <ul className={styles.inboxList}>
                {recent.map((r) => (
                  <li key={`${r.relative_path}:${r.seen_at}`}>
                    <span className={styles.mono}>{r.relative_path}</span>
                    <span className={styles.muted}>
                      {r.transfer ? `${DONE[r.transfer]} ` : ''}
                      {r.destination ? `to ${r.destination}` : 'into the library'} ·{' '}
                      {new Date(r.seen_at * 1000).toLocaleString(LOCALE)}
                    </span>
                  </li>
                ))}
              </ul>
            </div>
          )}
          <div className={styles.actions}>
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

/** Where new things go, the quality they should have, and the folder they can arrive in. */
export function NewItemsTab({ library, onChanged }: { library: Library; onChanged: () => void }) {
  if (library.roots.length === 0) {
    return (
      <>
        <div className={ui.empty}>Add a folder first.</div>
        <DefaultProfile library={library} onChanged={onChanged} />
      </>
    )
  }
  // Changes to roots change the placement example; refetch it when they do.
  const version = library.roots.map((r) => `${r.id}:${r.read_only}:${r.layout_template}`).join('|')
  return (
    <>
      <NewItems library={library} onChanged={onChanged} />
      <DefaultProfile library={library} onChanged={onChanged} />
      {library.roots.some((r) => !r.read_only) && (
        <InboxPanel key={library.inbox_path ?? ''} library={library} onChanged={onChanged} />
      )}
      <PlacementPanel libraryId={library.id} version={version} />
    </>
  )
}
