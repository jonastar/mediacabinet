import { useState } from 'react'
import { api, type FolderProposal, type Library, type LibraryKind } from '../../api/client'
import { LOCALE } from '../../core/locale'
import { PathPicker } from '../../components/PathPicker'
import { FolderLayout } from './FolderLayout'
import { splitTemplate } from './layout'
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
      {template.split(/(\{[^{}]*\})/).map((part, i) =>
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

const count = (n: number, word: string) =>
  `${n.toLocaleString(LOCALE)} ${word}${n === 1 ? '' : 's'}`

/** What the folder holds, and what happens to videos that can't be placed. */
function Found({ proposal, kind }: { proposal: FolderProposal; kind: LibraryKind }) {
  const { files, grouped, titles, seasons, examples } = proposal
  if (files === 0) {
    return (
      <div className={styles.fit} role="status">
        <strong>No videos here yet.</strong>
        <span>{proposal.reason}</span>
      </div>
    )
  }
  if (kind === 'folders') {
    return (
      <div className={`${styles.fit} ${styles.fitOk}`} role="status">
        <strong>{count(files, 'video')} found</strong>
        <span>{proposal.reason}</span>
      </div>
    )
  }
  const loose = files - grouped
  const isTv = kind === 'tv'
  // Loose movies are matched by name; loose episodes have no show to go to.
  const stuck = isTv && loose > 0
  const tone = titles === 0 ? styles.fitBad : stuck ? styles.fitPartial : styles.fitOk
  const names = examples.slice(0, 3)
  const more = titles - names.length
  return (
    <div className={`${styles.fit} ${tone}`} role="status">
      <strong>
        {titles === 0
          ? `No ${isTv ? 'show folders' : 'movies'} found`
          : `Found ${count(titles, isTv ? 'show' : 'movie')}`}
      </strong>
      <span>
        {seasons > 0 && `${count(seasons, 'season')} · `}
        {count(files, 'video')}
      </span>
      {names.length > 0 && (
        <span className={styles.muted}>
          {names.join(', ')}
          {more > 0 && ` and ${more.toLocaleString(LOCALE)} more`}
        </span>
      )}
      {stuck && (
        <span>
          {count(loose, 'video')} {loose === 1 ? 'isn’t' : 'aren’t'} in a show’s folder. You can
          still add this folder, then match {loose === 1 ? 'it' : 'them'} in Manage → Review queue.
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

  const changeLayout = (
    <button type="button" className={styles.linkButton} onClick={() => setEditLayout(true)}>
      Change
    </button>
  )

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

      {proposal && <Found proposal={proposal} kind={kind} />}

      {proposal && !isFolders && (
        <div className={styles.settingsTable}>
          {editLayout ? (
            <div className={styles.settingsRow}>
              <span className={styles.settingsLabel}>Layout</span>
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
            </div>
          ) : (
            <>
              <div className={styles.settingsRow}>
                <span className={styles.settingsLabel}>Matching</span>
                <TemplateText template={`${splitTemplate(template.value, kind).above}/…`} />
                {readOnly && changeLayout}
                <span className={styles.settingsNote}>
                  {kind === 'movies'
                    ? 'Movies can be in their own folder or loose, and are recognised however the files are named.'
                    : 'Only the show’s folder has to be in this place. Inside it, seasons and episodes are recognised however they’re named.'}
                </span>
              </div>
              {!readOnly && (
                <div className={styles.settingsRow}>
                  <span className={styles.settingsLabel}>Naming</span>
                  <TemplateText template={template.value} />
                  <span className={styles.muted}>{layoutNote}</span>
                  {changeLayout}
                  <span className={styles.settingsNote}>
                    Used for new files, and for existing ones when you run Organise.
                  </span>
                </div>
              )}
            </>
          )}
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
