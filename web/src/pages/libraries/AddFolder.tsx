import { useState } from 'react'
import { api, type FolderProposal, type Library, type LibraryKind } from '../../api/client'
import { LOCALE } from '../../core/locale'
import { PathPicker } from '../../components/PathPicker'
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

/**
 * Adding a folder to a library: pick it, Check folder to see what's there and
 * how it's laid out, then Add folder, which adds and scans it. The same button
 * does both, outlined while it only reads and solid once it will add.
 */
export function AddFolder({ library, onAdded, onCancel }: Props) {
  const kind = library.kind as LibraryKind
  const isFolders = kind === 'folders'
  const [path, setPath] = useState('')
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

  const check = async (at = path) => {
    setBusy(true)
    setError(null)
    setProposal(null)
    try {
      const p = await api.propose(at, kind)
      setProposal(p)
      setPath(p.path)
      setTemplate({ value: p.template, valid: true })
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
        new_items: !readOnly && library.new_items_root_id == null,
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
      <PathPicker
        id={`add-path-${library.id}`}
        label={library.roots.length ? 'Another folder' : 'Folder on the server'}
        value={path}
        placeholder={
          isFolders ? '/media/videos' : kind === 'movies' ? '/media/movies' : '/media/tv'
        }
        autoFocus
        busy={busy}
        onChange={changePath}
        onSubmit={(at) => {
          if (proposal && at === proposal.path) {
            add()
          } else {
            check(at)
          }
        }}
      />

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
