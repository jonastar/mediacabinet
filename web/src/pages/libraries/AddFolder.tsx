import { useState } from 'react'
import {
  api,
  type FolderListing,
  type FolderProposal,
  type Library,
  type LibraryKind,
} from '../../api/client'
import { useApi } from '../../api/useApi'
import { LOCALE } from '../../core/locale'
import { FolderLayout } from './FolderLayout'
import styles from './Libraries.module.css'

interface Props {
  library: Library
  onAdded: () => void
  onCancel: () => void
}

/** A template with its placeholders coloured, for reading rather than editing. */
function TemplateText({ template }: { template: string }) {
  return (
    <code className={styles.templateText}>
      {template.split(/(\{[^}]*\})/).map((part, i) =>
        part.startsWith('{') ? (
          <span key={i} className={styles.item}>
            {part}
          </span>
        ) : (
          part
        ),
      )}
    </code>
  )
}

/** How well the folder fits the proposed layout, and what happens to what doesn't. */
function Fit({ proposal, isFolders }: { proposal: FolderProposal; isFolders: boolean }) {
  const files = proposal.files.toLocaleString(LOCALE)
  const examples = proposal.examples.slice(0, 3).join(', ')
  if (proposal.files === 0) {
    return (
      <div className={styles.fit} role="status">
        <strong>No videos here yet.</strong>
        <span>{proposal.reason}</span>
      </div>
    )
  }
  if (isFolders) {
    return (
      <div className={`${styles.fit} ${styles.fitOk}`} role="status">
        <strong>
          {files} video{proposal.files === 1 ? '' : 's'} found
        </strong>
        <span>{proposal.reason}</span>
      </div>
    )
  }
  const all = proposal.grouped === proposal.files
  const tone = all ? styles.fitOk : proposal.grouped === 0 ? styles.fitBad : styles.fitPartial
  return (
    <div className={`${styles.fit} ${tone}`} role="status">
      <strong>
        {all && proposal.files === 1
          ? 'The video fits this layout'
          : all
            ? `All ${files} videos fit this layout`
            : `${proposal.grouped.toLocaleString(LOCALE)} of ${files} videos fit this layout`}
      </strong>
      <span>
        {examples && `Found ${examples}. `}
        {proposal.reason}
      </span>
      {!all && (
        <span>
          You can still add it. Files it can’t place with confidence wait in Manage → Review queue,
          and Organise can move them into the layout later.
        </span>
      )}
    </div>
  )
}

/** In a container the paths are the container's: say so, and offer what's mounted. */
function ContainerHelp({ onPick, current }: { onPick: (path: string) => void; current: string }) {
  const mounts = useApi('folder-mounts', api.folderMounts)
  if (!mounts.data?.container) {
    return null
  }
  return (
    <div className={styles.containerHelp} role="note">
      <strong>Media Cabinet is running in a container</strong>
      <span>
        It sees the folders mounted into the container, not your computer’s. A folder that isn’t
        listed here needs a line under <code>volumes:</code> in your compose file, then a restart.
      </span>
      {mounts.data.folders.length > 0 && (
        <div className={styles.mounts} role="group" aria-label="Mounted folders">
          {mounts.data.folders.map((folder) => (
            <button
              key={folder}
              type="button"
              className={styles.mount}
              aria-pressed={current === folder}
              onClick={() => onPick(folder)}
            >
              {folder}
            </button>
          ))}
        </div>
      )}
    </div>
  )
}

/**
 * Adding a folder to a library: pick it, Check folder to see what's there and
 * how it's laid out, then Add folder, which adds and scans it. The same button
 * does both, outlined while it only reads and solid once it will add.
 */
export function AddFolder({ library, onAdded, onCancel }: Props) {
  const kind = library.kind as LibraryKind
  const isFolders = kind === 'folders'
  const [path, setPath] = useState('')
  const [browser, setBrowser] = useState<FolderListing | null>(null)
  const [proposal, setProposal] = useState<FolderProposal | null>(null)
  const [template, setTemplate] = useState({ value: '', valid: false })
  const [editLayout, setEditLayout] = useState(false)
  const [readOnly, setReadOnly] = useState(isFolders)
  const [error, setError] = useState<string | null>(null)
  const [busy, setBusy] = useState(false)
  const firstWritable = !library.roots.some((r) => !r.read_only)

  const changePath = (next: string) => {
    setPath(next)
    setProposal(null)
    setEditLayout(false)
  }

  const browse = async (at: string) => {
    setError(null)
    try {
      setBrowser(await api.folders(at || '/'))
    } catch (e) {
      setError((e as Error).message)
    }
  }

  const check = async (at = path) => {
    setBusy(true)
    setError(null)
    setProposal(null)
    try {
      const p = await api.propose(at, kind)
      setProposal(p)
      setPath(p.path)
      setTemplate({ value: p.template, valid: true })
      setBrowser(null)
    } catch (e) {
      setError((e as Error).message)
    } finally {
      setBusy(false)
    }
  }

  const add = async () => {
    if (!proposal) {
      return
    }
    setBusy(true)
    setError(null)
    try {
      await api.addRoot(library.id, {
        path: proposal.path,
        read_only: readOnly,
        layout_template: template.value,
        // The first writable folder takes new items; change it later in the folder's settings.
        is_import_target: !readOnly && !library.roots.some((r) => r.is_import_target),
      })
      onAdded()
    } catch (e) {
      setError((e as Error).message)
    } finally {
      setBusy(false)
    }
  }

  const layoutNote = firstWritable
    ? `Becomes ${library.name}’s layout`
    : template.value === library.layout_template
      ? `Follows ${library.name}’s layout`
      : 'Its own layout'

  return (
    <section
      aria-label={`Add a folder to ${library.name}`}
      className={styles.addFolder}
      onKeyDown={(e) => e.key === 'Escape' && onCancel()}
    >
      <ContainerHelp
        current={path}
        onPick={(folder) => {
          changePath(folder)
          check(folder)
        }}
      />
      <div className={styles.field}>
        <label htmlFor={`add-path-${library.id}`}>
          {library.roots.length ? 'Another folder' : 'Folder on the server'}
        </label>
        <div className={styles.row}>
          <input
            id={`add-path-${library.id}`}
            className={styles.input}
            value={path}
            placeholder={
              isFolders ? '/media/videos' : kind === 'movies' ? '/media/movies' : '/media/tv'
            }
            spellCheck={false}
            autoFocus
            onChange={(e) => changePath(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === 'Enter' && path && !busy) {
                if (proposal) {
                  add()
                } else {
                  check()
                }
              }
            }}
          />
          <button
            type="button"
            className={`${styles.button} ${styles.small}`}
            onClick={() => (browser ? setBrowser(null) : browse(path))}
          >
            Browse…
          </button>
        </div>
      </div>

      {browser && (
        <div className={styles.browser} role="listbox" aria-label={`Folders in ${browser.path}`}>
          {browser.parent && (
            <button type="button" onClick={() => browse(browser.parent ?? '/')}>
              ..
            </button>
          )}
          {browser.folders.map((name) => {
            const full = `${browser.path.replace(/\/$/, '')}/${name}`
            return (
              <button
                key={name}
                type="button"
                onClick={() => {
                  changePath(full)
                  browse(full)
                }}
              >
                {name}/
              </button>
            )
          })}
          {browser.folders.length === 0 && (
            <p className={styles.muted} style={{ padding: 12 }}>
              No subfolders.
            </p>
          )}
        </div>
      )}

      {proposal && <Fit proposal={proposal} isFolders={isFolders} />}

      {proposal && !isFolders && (
        <div className={styles.settingsTable}>
          <div className={styles.settingsRow}>
            <span className={styles.settingsLabel}>Layout</span>
            {editLayout ? (
              <div className={styles.settingsValue}>
                <FolderLayout
                  key={proposal.path}
                  id={`add-template-${library.id}`}
                  kind={kind}
                  readOnly={readOnly}
                  value={template.value}
                  onChange={(value, valid) => setTemplate({ value, valid })}
                />
              </div>
            ) : (
              <>
                <TemplateText template={template.value} />
                <span className={styles.muted}>{layoutNote}</span>
                <button
                  type="button"
                  className={styles.linkButton}
                  onClick={() => setEditLayout(true)}
                >
                  Change
                </button>
              </>
            )}
          </div>
          <div className={styles.settingsRow}>
            <span className={styles.settingsLabel}>Files</span>
            <label className={styles.check}>
              <input
                type="checkbox"
                checked={readOnly}
                onChange={(e) => setReadOnly(e.target.checked)}
              />
              Read-only
            </label>
            <span className={styles.muted}>
              Disables features that would write to this folder, as a safeguard. In most cases this
              can be left off.
            </span>
          </div>
        </div>
      )}

      {error && (
        <p className={styles.error} role="alert">
          {error}
        </p>
      )}
      <div className={styles.actions}>
        {proposal ? (
          <button
            type="button"
            className={`${styles.button} ${styles.primary}`}
            disabled={!template.valid || busy}
            onClick={add}
          >
            {busy ? 'Adding…' : 'Add folder'}
          </button>
        ) : (
          <button
            type="button"
            className={`${styles.button} ${styles.outline}`}
            disabled={!path || busy}
            onClick={() => check()}
          >
            {busy ? 'Checking…' : 'Check folder'}
          </button>
        )}
        <button type="button" className={`${styles.button} ${styles.quiet}`} onClick={onCancel}>
          Cancel
        </button>
        {proposal && <span className={styles.muted}>Scanning starts straight away.</span>}
      </div>
    </section>
  )
}
