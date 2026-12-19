import { useEffect, useId, useRef, useState } from 'react'
import { createPortal } from 'react-dom'
import { api, type FolderListing, type PathEntry, type PathMark, type Place } from '../api/client'
import { useApi } from '../api/useApi'
import { bytes } from '../core/labels'
import { FolderIcon, InboxIcon, VideoFileIcon } from './Icons'
import styles from './PathPicker.module.css'

type Pick = 'folder' | 'video'

/** How a library folder or inbox reads next to its folder. */
function markText(m: PathMark): string {
  const what = m.kind === 'inbox' ? 'Inbox' : 'Library folder'
  return `${what} of ${m.library_name}${m.read_only ? ' · read-only' : ''}`
}

const GROUPS: { kinds: string[]; title: string }[] = [
  { kinds: ['volume'], title: 'Mounted into the container' },
  { kinds: ['disk'], title: 'Disks' },
  { kinds: ['home', 'root'], title: 'This server' },
  { kinds: ['library_folder'], title: 'Library folders' },
  { kinds: ['inbox'], title: 'Inboxes' },
]

function PlaceButton({
  place,
  current,
  onOpen,
}: {
  place: Place
  current: boolean
  onOpen: (path: string) => void
}) {
  // Library folders and inboxes sit on the disks above: their own name and
  // the end of the path are enough, the full path is in the title.
  const ours = place.kind === 'library_folder' || place.kind === 'inbox'
  const parts = place.path.split(/[/\\]/).filter(Boolean)
  const shown = ours && parts.length > 2 ? `…/${parts.slice(-2).join('/')}` : place.path
  const space = ours
    ? null
    : place.free != null && place.total
      ? `${bytes(place.free)} free of ${bytes(place.total)}`
      : place.free != null
        ? `${bytes(place.free)} free`
        : null
  return (
    <button
      type="button"
      className={styles.place}
      aria-current={current}
      title={place.path}
      onClick={() => onOpen(place.path)}
    >
      <span className={styles.placeName}>
        {place.kind === 'inbox' ? <InboxIcon /> : <FolderIcon />}
        {place.name}
      </span>
      <span className={styles.placePath}>{shown}</span>
      {space && <span className={styles.placeSpace}>{space}</span>}
    </button>
  )
}

/** Where to start: volumes or disks, the server's own folders, libraries' folders and inboxes. */
function PlacesList({ at, onOpen }: { at: string; onOpen: (path: string) => void }) {
  const places = useApi('folder-places', api.folderPlaces)
  const all = places.data?.places ?? []
  // The place the folder shown is in: the deepest that holds it.
  const current = all
    .filter((p) => at === p.path || at.startsWith(p.path.replace(/[/\\]?$/, '/')))
    .sort((a, b) => b.path.length - a.path.length)[0]
  return (
    <nav aria-label="Places" className={styles.places}>
      {places.error && <p className={styles.error}>{places.error.message}</p>}
      {GROUPS.map((g) => {
        const here = all.filter((p) => g.kinds.includes(p.kind))
        if (here.length === 0) {
          return null
        }
        return (
          <div key={g.title} className={styles.group}>
            <span className={styles.groupTitle}>{g.title}</span>
            {here.map((p) => (
              <PlaceButton
                key={`${p.kind}:${p.path}`}
                place={p}
                current={p === current}
                onOpen={onOpen}
              />
            ))}
          </div>
        )
      })}
      {places.data?.container && (
        <p className={styles.note}>
          Media Cabinet runs in a container, so these are the container’s folders, not your
          computer’s. A folder that isn’t here needs a line under <code>volumes:</code> in your
          compose file, then a restart.
        </p>
      )}
    </nav>
  )
}

function EntryRow({
  entry,
  selectable,
  selected,
  onOpen,
  onSelect,
}: {
  entry: PathEntry
  selectable: boolean
  selected: boolean
  onOpen: (path: string) => void
  onSelect: (path: string) => void
}) {
  const folder = entry.kind === 'folder'
  return (
    <li>
      <button
        type="button"
        className={styles.entry}
        aria-current={selected}
        disabled={!folder && !selectable}
        onClick={() => (folder ? onOpen(entry.path) : onSelect(entry.path))}
      >
        <span className={styles.entryIcon} aria-hidden="true">
          {entry.mark?.kind === 'inbox' ? (
            <InboxIcon />
          ) : folder ? (
            <FolderIcon />
          ) : (
            <VideoFileIcon />
          )}
        </span>
        <span className={styles.entryName}>{entry.name}</span>
        {entry.mark && <span className={styles.badge}>{markText(entry.mark)}</span>}
        {entry.size != null && <span className={styles.size}>{bytes(entry.size)}</span>}
      </button>
    </li>
  )
}

const parentOf = (path: string) => path.replace(/[/\\][^/\\]*[/\\]?$/, '') || '/'

/**
 * A dialog for choosing a folder on the server, or a video in one: the full
 * path at the top, which can be typed in; places to start from on the left;
 * the folder's subfolders (and videos) on the right, with library folders and
 * inboxes marked; and what will be chosen in the footer.
 */
export function PathDialog({
  title,
  start,
  pick = 'folder',
  onChoose,
  onClose,
}: {
  title: string
  /** Where to open: a folder, a video (its folder opens), or empty for the first place. */
  start: string
  pick?: Pick
  onChoose: (path: string) => void
  onClose: () => void
}) {
  const id = useId()
  const dialog = useRef<HTMLDialogElement>(null)
  const [listing, setListing] = useState<FolderListing | null>(null)
  const [typed, setTyped] = useState(start)
  const [video, setVideo] = useState<string | null>(null)
  const [error, setError] = useState<string | null>(null)
  const [loading, setLoading] = useState(false)
  const videos = pick === 'video'

  useEffect(() => {
    const el = dialog.current
    if (el && !el.open) {
      el.showModal()
    }
  }, [])

  const browse = async (at: string): Promise<boolean> => {
    setError(null)
    setLoading(true)
    try {
      const found = await api.folders(at, true)
      setListing(found)
      setTyped(found.path)
      setVideo(null)
      return true
    } catch (e) {
      setError((e as Error).message)
      return false
    } finally {
      setLoading(false)
    }
  }

  // Opens at the path given: its folder when it's a video or doesn't exist;
  // with none, in a container at what's mounted, since its own root holds no media.
  useEffect(() => {
    const open = async () => {
      const at = start.trim()
      if (!at) {
        const places = await api.folderPlaces().catch(() => null)
        const volume = places?.container
          ? places.places.find((p) => p.kind === 'volume')
          : undefined
        await browse(volume?.path ?? '')
        return
      }
      try {
        const found = await api.folders(at, true)
        setListing(found)
        setTyped(found.path)
      } catch {
        if (await browse(parentOf(at))) {
          if (videos) {
            setVideo(at)
            setTyped(at)
          }
        }
      }
    }
    void open()
    // Once: the field doesn't change while the dialog is open.
  }, [start, videos])

  const chosen = video ?? listing?.path ?? null
  const folders = listing?.entries.filter((e) => e.kind === 'folder').length ?? 0
  const files = (listing?.entries.length ?? 0) - folders

  // In a portal, so it's never inside a form of the page; React still
  // passes its events up to the page, so keys and submits stop here.
  return createPortal(
    <dialog
      ref={dialog}
      className={styles.dialog}
      aria-labelledby={id}
      onKeyDown={(e) => e.stopPropagation()}
      onCancel={(e) => {
        if (e.target === dialog.current) {
          e.preventDefault()
          onClose()
        }
      }}
      onClick={(e) => {
        if (e.target === dialog.current) {
          onClose()
        }
      }}
    >
      <div className={styles.head}>
        <h2 id={id}>{title}</h2>
        <button type="button" className={styles.close} aria-label="Close" onClick={onClose}>
          ×
        </button>
      </div>

      <form
        className={styles.pathBar}
        onSubmit={(e) => {
          e.preventDefault()
          e.stopPropagation()
          if (typed.trim()) {
            void browse(typed.trim())
          }
        }}
      >
        <button
          type="button"
          className={`${styles.button} ${styles.small}`}
          aria-label="Up one folder"
          title={listing?.parent ? `Up to ${listing.parent}` : undefined}
          disabled={!listing?.parent || loading}
          onClick={() => listing?.parent && browse(listing.parent)}
        >
          ↑
        </button>
        <label className="visually-hidden" htmlFor={`${id}-path`}>
          Path
        </label>
        <input
          id={`${id}-path`}
          className={styles.input}
          value={typed}
          spellCheck={false}
          autoComplete="off"
          onChange={(e) => setTyped(e.target.value)}
        />
        <button type="submit" className={`${styles.button} ${styles.small}`} disabled={loading}>
          Go
        </button>
      </form>

      <div className={styles.body}>
        <PlacesList at={listing?.path ?? ''} onOpen={(p) => browse(p)} />
        <div className={styles.main}>
          {listing?.within && (
            <p className={styles.within}>
              Inside the {listing.within.kind === 'inbox' ? 'inbox' : 'library folder'} of{' '}
              {listing.within.library_name}: <code>{listing.within.path}</code>
            </p>
          )}
          {error && (
            <p className={`${styles.error} ${styles.mainError}`} role="alert">
              {error}
            </p>
          )}
          {listing && (
            <ul className={styles.entries} aria-label={`In ${listing.path}`} aria-busy={loading}>
              {listing.entries.map((e) => (
                <EntryRow
                  key={e.path}
                  entry={e}
                  selectable={videos}
                  selected={e.path === video}
                  onOpen={(p) => browse(p)}
                  onSelect={(p) => {
                    setVideo(p === video ? null : p)
                    setTyped(p === video ? listing.path : p)
                  }}
                />
              ))}
              {listing.entries.length === 0 && (
                <li className={styles.empty}>
                  {videos ? 'Nothing here: no folders or videos.' : 'No folders here.'}
                </li>
              )}
            </ul>
          )}
          {listing && (
            <p className={styles.count}>
              {[
                folders ? `${folders} folder${folders === 1 ? '' : 's'}` : null,
                files ? `${files} video${files === 1 ? '' : 's'}` : null,
              ]
                .filter(Boolean)
                .join(' · ') || 'Empty'}
              {listing.truncated && ' · only the first 2,000 are listed'}
            </p>
          )}
        </div>
      </div>

      <div className={styles.foot}>
        <span className={styles.chosen}>
          {chosen && (
            <>
              {video ? 'Video' : 'Folder'}: <code>{chosen}</code>
            </>
          )}
        </span>
        <button type="button" className={`${styles.button} ${styles.small}`} onClick={onClose}>
          Cancel
        </button>
        <button
          type="button"
          className={`${styles.button} ${styles.small} ${styles.primary}`}
          disabled={!chosen || loading}
          onClick={() => chosen && onChoose(chosen)}
        >
          {video ? 'Choose this video' : 'Choose this folder'}
        </button>
      </div>
    </dialog>,
    document.body,
  )
}

/**
 * A path on the server: typed in, or chosen with Browse…, which opens the
 * picker dialog at it. Choosing in the dialog fills the field and submits it.
 */
export function PathPicker({
  id,
  label,
  value,
  placeholder,
  pick = 'folder',
  action,
  busy,
  autoFocus,
  onChange,
  onSubmit,
}: {
  id: string
  label: string
  value: string
  placeholder?: string
  /** `folder`, or `video`: a folder, or one video in it. */
  pick?: Pick
  /** The button next to the path, e.g. "List videos"; none without it. */
  action?: string
  busy?: boolean
  autoFocus?: boolean
  onChange: (path: string) => void
  /** The path is chosen: the action, Enter, or the dialog. */
  onSubmit?: (path: string) => void
}) {
  const [open, setOpen] = useState(false)
  return (
    <div className={styles.picker}>
      <label className={styles.label} htmlFor={id}>
        {label}
      </label>
      <div className={styles.row}>
        <input
          id={id}
          className={styles.input}
          value={value}
          placeholder={placeholder}
          spellCheck={false}
          autoFocus={autoFocus}
          onChange={(e) => onChange(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === 'Enter' && value && !busy) {
              e.preventDefault()
              onSubmit?.(value)
            }
          }}
        />
        <button
          type="button"
          className={`${styles.button} ${styles.small}`}
          onClick={() => setOpen(true)}
        >
          Browse…
        </button>
        {action && (
          <button
            type="button"
            className={`${styles.button} ${styles.small} ${styles.primary}`}
            disabled={!value || busy}
            onClick={() => onSubmit?.(value)}
          >
            {action}
          </button>
        )}
      </div>
      {open && (
        <PathDialog
          title={pick === 'video' ? 'Choose a folder or video' : 'Choose a folder'}
          start={value}
          pick={pick}
          onClose={() => setOpen(false)}
          onChoose={(path) => {
            setOpen(false)
            onChange(path)
            onSubmit?.(path)
          }}
        />
      )}
    </div>
  )
}
