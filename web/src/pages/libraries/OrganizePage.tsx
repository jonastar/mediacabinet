import { useState } from 'react'
import {
  api,
  type FolderRename,
  type Library,
  type OrganizeGroup,
  type OrganizePreview,
  type PlannedMove,
} from '../../api/client'
import { useApi } from '../../api/useApi'
import { Failed, Loading } from '../../components/Status'
import { LOCALE } from '../../core/locale'
import { navigate, useQueryParam } from '../../lib/router'
import { ManageFrame } from '../manage/ui'
import { NotFoundPage } from '../NotFoundPage'
import { count, withYear } from './roots'
import { useLibraries } from './useLibraries'
import styles from './Libraries.module.css'
import own from './OrganizePage.module.css'

/** Moves sent per request, so a big library shows progress and no request runs long. */
const BATCH = 100

/** Where a file is and where it goes, sharing the start of the path they have in common. */
function MoveLine({ move }: { move: { from: string; to: string } }) {
  const from = move.from.split('/')
  const to = move.to.split('/')
  let same = 0
  while (same < from.length - 1 && same < to.length - 1 && from[same] === to[same]) {
    same += 1
  }
  const prefix = same > 0 ? `${from.slice(0, same).join('/')}/` : ''
  return (
    <span className={own.paths}>
      <span className={own.from}>
        {prefix && <span className={own.prefix}>{prefix}</span>}
        {from.slice(same).join('/')}
      </span>
      <span className={own.to}>
        <span aria-hidden="true">→ </span>
        <span className="visually-hidden">to </span>
        {prefix && <span className={own.prefix}>{prefix}</span>}
        {to.slice(same).join('/')}
      </span>
    </span>
  )
}

/** What's ticked: files by ID, series folders by [`folderKey`]. */
type Choice = number | string

const folderKey = (f: { root_id: number; from: string }) => `${f.root_id}:${f.from}`

const choicesOf = (group: OrganizeGroup): Choice[] => [
  ...(group.folder ? [folderKey(group.folder)] : []),
  ...group.moves.map((m) => m.file_id),
]

/** "3 files and 1 folder", leaving out what there's none of. */
const filesAndFolders = (files: number, folders: number) =>
  [files || !folders ? count(files, 'file') : null, folders ? count(folders, 'folder') : null]
    .filter(Boolean)
    .join(' and ')

function Change({
  id,
  move,
  note,
  chosen,
  failed,
  disabled,
  onToggle,
}: {
  id: Choice
  move: { from: string; to: string }
  note?: string
  chosen: Set<Choice>
  failed: Map<Choice, string>
  disabled: boolean
  onToggle: (ids: Choice[], on: boolean) => void
}) {
  return (
    <li>
      <label className={own.move}>
        <input
          type="checkbox"
          checked={chosen.has(id)}
          disabled={disabled}
          onChange={(e) => onToggle([id], e.target.checked)}
        />
        <span>
          {note && <span className={styles.muted}>{note}</span>}
          <MoveLine move={move} />
        </span>
      </label>
      {failed.has(id) && <span className={styles.error}>{failed.get(id)}</span>}
    </li>
  )
}

function Group({
  group,
  chosen,
  failed,
  disabled,
  onToggle,
}: {
  group: OrganizeGroup
  chosen: Set<Choice>
  failed: Map<Choice, string>
  disabled: boolean
  onToggle: (ids: Choice[], on: boolean) => void
}) {
  const ids = choicesOf(group)
  const picked = ids.filter((id) => chosen.has(id)).length
  const label = withYear(group.title, group.year)
  return (
    <li className={own.group}>
      <div className={own.groupHead}>
        {ids.length > 0 ? (
          <label className={styles.check}>
            <input
              type="checkbox"
              checked={picked === ids.length}
              ref={(el) => {
                if (el) {
                  el.indeterminate = picked > 0 && picked < ids.length
                }
              }}
              disabled={disabled}
              onChange={(e) => onToggle(ids, e.target.checked)}
            />
            <b>{label}</b>
          </label>
        ) : (
          <b className={own.title}>{label}</b>
        )}
        <span className={styles.muted}>
          {[group.root_path, ids.length ? count(ids.length, 'change') : null]
            .filter(Boolean)
            .join(' · ')}
        </span>
      </div>
      {ids.length > 0 && (
        <ul className={own.moves}>
          {group.folder && (
            <Change
              id={folderKey(group.folder)}
              move={group.folder}
              note="Series folder, with everything in it"
              {...{ chosen, failed, disabled, onToggle }}
            />
          )}
          {group.moves.map((m) => (
            <Change
              key={m.file_id}
              id={m.file_id}
              move={m}
              {...{ chosen, failed, disabled, onToggle }}
            />
          ))}
        </ul>
      )}
      {group.skipped.length === 1 && (
        <span className={own.skipped}>Left as is: {group.skipped[0]}</span>
      )}
      {group.skipped.length > 1 && (
        <details className={own.skipped}>
          <summary>{group.skipped.length.toLocaleString(LOCALE)} left as is</summary>
          <ul className={own.moves}>
            {group.skipped.map((s) => (
              <li key={s}>{s}</li>
            ))}
          </ul>
        </details>
      )}
    </li>
  )
}

function Plan({ library, rootId }: { library: Library; rootId: number | null }) {
  const scope = rootId ? { root_id: rootId } : { library_id: library.id }
  // Each round is a fresh preview, after changes were applied.
  const [round, setRound] = useState(0)
  const preview = useApi(`organize:${library.id}:${rootId ?? 'all'}:${round}`, () =>
    api.previewOrganize(scope),
  )
  if (preview.error) {
    return <Failed error={preview.error} onRetry={preview.reload} />
  }
  if (!preview.data || preview.loading) {
    return <Loading />
  }
  // Keyed by round, so a new preview starts with everything chosen again.
  return <Changes key={round} preview={preview.data} onDone={() => setRound((n) => n + 1)} />
}

function Changes({ preview, onDone }: { preview: OrganizePreview; onDone: () => void }) {
  const moves = preview.groups.flatMap((g) => g.moves)
  const folders = preview.groups.flatMap((g) => (g.folder ? [g.folder] : []))
  const all = preview.groups.flatMap(choicesOf)
  const [chosen, setChosen] = useState(() => new Set(all))
  const [progress, setProgress] = useState<{ done: number; total: number } | null>(null)
  const [failed, setFailed] = useState<Map<Choice, string>>(new Map())
  const [result, setResult] = useState<{ files: number; folders: number; failed: number } | null>(
    null,
  )
  const [error, setError] = useState<string | null>(null)
  const busy = progress != null

  const toggle = (ids: Choice[], on: boolean) => {
    setChosen((current) => {
      const next = new Set(current)
      for (const id of ids) {
        if (on) {
          next.add(id)
        } else {
          next.delete(id)
        }
      }
      return next
    })
  }

  const apply = async () => {
    const todo = moves.filter((m) => chosen.has(m.file_id))
    setError(null)
    setResult(null)
    // Folders last: the files' paths are in the folders as they're named now.
    const todoFolders = folders.filter((f) => chosen.has(folderKey(f)))
    const total = todo.length + todoFolders.length
    setProgress({ done: 0, total })
    const renamed = { files: 0, folders: 0 }
    const failures = new Map<Choice, string>()
    const send = async (moves: PlannedMove[], folders: FolderRename[]) => {
      const done = await api.applyOrganize(moves, folders)
      renamed.files += done.moved.length
      renamed.folders += done.renamed_folders.length
      done.failed.forEach((f) => failures.set(f.file_id, f.error))
      done.failed_folders.forEach((f) => failures.set(folderKey(f), f.error))
    }
    let stopped = false
    try {
      for (let i = 0; i < todo.length; i += BATCH) {
        await send(todo.slice(i, i + BATCH), [])
        setProgress({ done: Math.min(i + BATCH, todo.length), total })
      }
      for (let i = 0; i < todoFolders.length; i += BATCH) {
        await send([], todoFolders.slice(i, i + BATCH))
        setProgress({ done: Math.min(todo.length + i + BATCH, total), total })
      }
    } catch (e) {
      stopped = true
      setError((e as Error).message)
    }
    setProgress(null)
    setFailed(failures)
    setResult({ ...renamed, failed: failures.size })
    // A fresh preview replaces this one, so stay when there's an error to read.
    if (failures.size === 0 && !stopped) {
      onDone()
    }
  }

  const skipped = preview.groups.reduce((n, g) => n + g.skipped.length, 0)
  const summary = [
    count(preview.files, 'file'),
    `${preview.in_place.toLocaleString(LOCALE)} already in place`,
    all.length ? `${filesAndFolders(moves.length, folders.length)} to rename` : null,
    skipped ? `${skipped.toLocaleString(LOCALE)} left as is` : null,
  ]
    .filter(Boolean)
    .join(' · ')

  return (
    <>
      <p className={styles.muted} role="status">
        {summary}
      </p>
      {all.length === 0 && skipped === 0 && (
        <div className={`${styles.fit} ${styles.fitOk}`} role="status">
          <strong>Everything is already where the layout puts it.</strong>
        </div>
      )}
      {result && (
        <div
          className={`${styles.fit} ${result.failed ? styles.fitPartial : styles.fitOk}`}
          role="status"
        >
          <strong>
            Renamed {filesAndFolders(result.files, result.folders)}.
            {result.failed > 0 && ` ${result.failed.toLocaleString(LOCALE)} couldn’t be.`}
          </strong>
          {result.failed > 0 && (
            <span>
              Each is marked below.{' '}
              <button type="button" className={styles.link} onClick={onDone}>
                Preview again
              </button>
            </span>
          )}
        </div>
      )}
      {error && (
        <p className={styles.error} role="alert">
          {error}
        </p>
      )}

      {all.length > 0 && (
        <div className={own.bar}>
          <button
            type="button"
            className={`${styles.button} ${styles.primary}`}
            disabled={busy || chosen.size === 0}
            onClick={apply}
          >
            {progress
              ? `Renaming… ${progress.done.toLocaleString(LOCALE)} of ${progress.total.toLocaleString(LOCALE)}`
              : `Rename ${filesAndFolders(
                  moves.filter((m) => chosen.has(m.file_id)).length,
                  folders.filter((f) => chosen.has(folderKey(f))).length,
                )}`}
          </button>
          <button
            type="button"
            className={`${styles.button} ${styles.small}`}
            disabled={busy}
            onClick={() => setChosen(chosen.size === all.length ? new Set() : new Set(all))}
          >
            {chosen.size === all.length ? 'Choose none' : 'Choose all'}
          </button>
          <span className={styles.muted}>
            Sidecars move with their video. Nothing is overwritten.
          </span>
        </div>
      )}

      {preview.groups.length > 0 && (
        <ul className={own.groups}>
          {preview.groups.map((g) => (
            <Group
              key={`${g.item_id}:${g.root_id}`}
              group={g}
              chosen={chosen}
              failed={failed}
              disabled={busy}
              onToggle={toggle}
            />
          ))}
        </ul>
      )}
    </>
  )
}

/**
 * Organise: rename and move a library's files to their folder's layout. Shows every
 * change first, each with a checkbox, and applies only what's chosen.
 */
export function OrganizePage({ libraryId }: { libraryId: number }) {
  const libraries = useLibraries()
  const root = useQueryParam('root')
  if (libraries.error) {
    return <Failed error={libraries.error} onRetry={libraries.reload} />
  }
  if (!libraries.data) {
    return <Loading />
  }
  const library = libraries.data.find((l) => l.id === libraryId)
  if (!library || library.kind === 'folders') {
    return <NotFoundPage />
  }
  const writable = library.roots.filter((r) => !r.read_only)
  const rootId = writable.some((r) => String(r.id) === root) ? Number(root) : null
  const base = `/manage/libraries/${library.id}/organize`

  return (
    <ManageFrame
      title="Organise"
      back={{ to: `/manage/libraries/${library.id}`, label: library.name }}
      subtitle="Rename files and series folders to match the layout. Read-only folders are never changed."
    >
      {writable.length === 0 ? (
        <p className={styles.muted}>
          Every folder of {library.name} is read-only, so there’s nothing Organise may change.
        </p>
      ) : (
        <>
          <label className={styles.field} htmlFor="organize-scope">
            Look at
            <select
              id="organize-scope"
              className={styles.input}
              value={rootId ?? ''}
              onChange={(e) =>
                navigate(e.target.value ? `${base}?root=${e.target.value}` : base, {
                  replace: true,
                })
              }
            >
              <option value="">Every folder of {library.name}</option>
              {writable.map((r) => (
                <option key={r.id} value={r.id}>
                  {r.path}
                </option>
              ))}
            </select>
          </label>
          <Plan key={rootId ?? 'all'} library={library} rootId={rootId} />
        </>
      )}
    </ManageFrame>
  )
}
