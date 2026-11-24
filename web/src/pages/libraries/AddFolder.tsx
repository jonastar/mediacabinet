import { useState } from 'react'
import {
  api,
  type FolderListing,
  type FolderProposal,
  type Library,
  type LibraryKind,
} from '../../api/client'
import { AccessPicker } from './AccessPicker'
import { FolderLayout } from './FolderLayout'
import styles from './Libraries.module.css'
import { LOCALE } from '../../core/locale'

interface Props {
  library: Library
  onAdded: () => void
  onCancel: () => void
}

/** How well the folder fits the proposed layout: green when every video does. */
function Fit({ proposal }: { proposal: FolderProposal }) {
  const examples =
    proposal.examples.length > 0 ? `, e.g. ${proposal.examples.slice(0, 3).join(', ')}` : ''
  if (proposal.files === 0) {
    return <p className={styles.muted}>No videos here yet. {proposal.reason}</p>
  }
  const all = proposal.grouped === proposal.files
  const tone = all ? styles.fitOk : proposal.grouped === 0 ? styles.fitBad : styles.fitPartial
  return (
    <div className={`${styles.fit} ${tone}`} role="status">
      <strong>
        {all
          ? `All ${proposal.files.toLocaleString(LOCALE)} videos fit this layout. Nothing to change.`
          : `${proposal.grouped.toLocaleString(LOCALE)} of ${proposal.files.toLocaleString(LOCALE)} videos fit this layout.`}
      </strong>
      <span>
        {examples && `Found${examples.slice(1)}. `}
        {proposal.reason}
      </span>
    </div>
  )
}

/** Pick a folder, see the proposed template, confirm it as writable or read-only. */
export function AddFolder({ library, onAdded, onCancel }: Props) {
  const kind = library.kind as LibraryKind
  const isFolders = kind === 'folders'
  const [path, setPath] = useState('')
  const [browser, setBrowser] = useState<FolderListing | null>(null)
  const [proposal, setProposal] = useState<FolderProposal | null>(null)
  const [template, setTemplate] = useState({ value: '', valid: false })
  const [readOnly, setReadOnly] = useState(isFolders)
  const [importTarget, setImportTarget] = useState(!library.roots.some((r) => r.is_import_target))
  const [error, setError] = useState<string | null>(null)
  const [busy, setBusy] = useState(false)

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
        is_import_target: importTarget && !readOnly,
      })
      onAdded()
    } catch (e) {
      setError((e as Error).message)
    } finally {
      setBusy(false)
    }
  }

  return (
    <section aria-labelledby="add-folder" className={styles.panel}>
      <h2 id="add-folder">Add a folder to {library.name}</h2>
      <label className={styles.field} htmlFor="add-path">
        Folder on the server
      </label>
      <div className={styles.row}>
        <input
          id="add-path"
          className={styles.input}
          value={path}
          placeholder="/media/tv"
          spellCheck={false}
          onChange={(e) => {
            setPath(e.target.value)
            setProposal(null)
          }}
          onKeyDown={(e) => e.key === 'Enter' && path && check()}
        />
        <button
          type="button"
          className={`${styles.button} ${styles.small}`}
          onClick={() => browse(path)}
        >
          Browse…
        </button>
        <button
          type="button"
          className={`${styles.button} ${styles.small} ${proposal ? '' : styles.primary}`}
          disabled={!path || busy}
          onClick={() => check()}
        >
          {busy && !proposal ? 'Looking…' : 'Look at folder'}
        </button>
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
                  setPath(full)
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

      {proposal && isFolders && (
        <p className={styles.muted} role="status">
          {proposal.files.toLocaleString(LOCALE)} video{proposal.files === 1 ? '' : 's'} found.{' '}
          {proposal.reason}
        </p>
      )}

      {proposal && !isFolders && (
        <>
          <Fit proposal={proposal} />
          <div className={styles.block}>
            <span className={styles.label}>Folder layout</span>
            <FolderLayout
              // Remounted for each folder looked at, so the checkbox follows its proposal.
              key={proposal.path}
              id="add-template"
              kind={kind}
              readOnly={readOnly}
              value={template.value}
              onChange={(value, valid) => setTemplate({ value, valid })}
            />
            {!readOnly && (
              <p className={styles.muted}>
                {!library.roots.some((r) => !r.read_only)
                  ? `This becomes ${library.name}’s layout, which folders added later can follow.`
                  : template.value === library.layout_template
                    ? `Same as ${library.name}’s layout, so the folder follows it.`
                    : `Differs from ${library.name}’s layout (${library.layout_template}), so the folder keeps its own where they differ.`}
              </p>
            )}
          </div>
          <div className={styles.block}>
            <span className={styles.label}>Writing</span>
            <AccessPicker name="add-access" readOnly={readOnly} onChange={setReadOnly} />
          </div>
          <label className={styles.check}>
            <input
              type="checkbox"
              checked={importTarget && !readOnly}
              disabled={readOnly}
              onChange={(e) => setImportTarget(e.target.checked)}
            />
            New {kind === 'movies' ? 'movies' : 'series'} go here
          </label>
        </>
      )}

      {error && (
        <p className={styles.error} role="alert">
          {error}
        </p>
      )}
      <div className={styles.actions}>
        <button
          type="button"
          className={`${styles.button} ${styles.primary}`}
          disabled={!proposal || !template.valid || busy}
          onClick={add}
        >
          Add and scan
        </button>
        <button type="button" className={styles.button} onClick={onCancel}>
          Cancel
        </button>
        {!proposal && !busy && (
          <span className={styles.muted}>
            {isFolders
              ? 'Pick a folder, then Look at folder to see what’s in it.'
              : 'Pick a folder, then Look at folder to see how it’s laid out.'}
          </span>
        )}
      </div>
    </section>
  )
}
