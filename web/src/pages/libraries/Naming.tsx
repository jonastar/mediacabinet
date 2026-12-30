import { useId, useRef, useState } from 'react'
import { api, type Library, type LibraryKind, type Root } from '../../api/client'
import { Link } from '../../components/Link'
import { Pill, SectionCard } from '../manage/ui'
import ui from '../manage/ui.module.css'
import { insertToken } from './insertToken'
import { draftTemplate, type LayoutDraft, layoutDraft, type Part } from './layout'
import { LayoutExamples } from './LayoutExamples'
import { Legend } from './Legend'
import { count } from './roots'
import { TemplateEditor } from './TemplateEditor'
import styles from './Naming.module.css'

/** What each part of a layout is called, per kind of library. */
function partLabel(kind: LibraryKind, part: Part) {
  if (part === 'above') {
    return kind === 'movies' ? 'Movie folder' : 'Series folder'
  }
  return kind === 'movies' ? 'File name' : 'Season folder and file name'
}

/** Provider IDs go in as whole tags, the form matching reads back. */
const ID_TAGS = ['[tmdbid-{tmdb}]', '[tvdbid-{tvdb}]', '[imdbid-{imdb}]']

const TOKENS: Record<Part, Record<LibraryKind, string[]>> = {
  above: {
    movies: ['{movie}', '{year}', '{genre}', '{letter}', '{edition}', '{resolution}', ...ID_TAGS],
    tv: ['{series}', '{year}', '{genre}', '{letter}', ...ID_TAGS],
    folders: [],
  },
  below: {
    movies: ['{movie}', '{year}', '{edition}', '{resolution}', '{filename}', '{ext}'],
    tv: [
      '{series}',
      '{season:00}',
      '{episode:00}',
      '{absolute}',
      '{title}',
      '{resolution}',
      '{filename}',
      '{ext}',
    ],
    folders: [],
  },
}

/**
 * The two parts of a layout side by side, with the tokens to put in the one
 * last typed in. A part that isn't `editable` shows its value only.
 */
export function LayoutFields({
  id,
  kind,
  draft,
  editable = { above: true, below: true },
  head,
  onChange,
}: {
  id: string
  kind: LibraryKind
  draft: LayoutDraft
  editable?: Record<Part, boolean>
  /** Beside a part's label. */
  head?: (part: Part) => React.ReactNode
  onChange: (changes: Partial<LayoutDraft>) => void
}) {
  const [active, setActive] = useState<Part>(editable.above ? 'above' : 'below')
  const fields = useRef<HTMLDivElement>(null)
  // Where to put the next token: the last editable part that had the cursor.
  const into = editable[active] ? active : active === 'above' ? 'below' : 'above'

  const set = (part: Part, value: string, valid: boolean) =>
    onChange(
      part === 'above' ? { above: value, aboveValid: valid } : { below: value, belowValid: valid },
    )

  const insert = (token: string) => {
    const input = fields.current?.querySelector<HTMLInputElement>(`#${CSS.escape(`${id}-${into}`)}`)
    if (!input) {
      return
    }
    const start = input.selectionStart ?? input.value.length
    const end = input.selectionEnd ?? start
    const { value, cursor } = insertToken(input.value, token, start, end)
    set(into, value, false)
    window.requestAnimationFrame(() => {
      input.focus()
      input.setSelectionRange(cursor, cursor)
    })
  }

  return (
    <>
      <div ref={fields} className={styles.parts}>
        {(['above', 'below'] as const).map((part) => (
          <div key={part} className={styles.part} onFocus={() => setActive(part)}>
            <div className={styles.partHead}>
              <label htmlFor={editable[part] ? `${id}-${part}` : undefined}>
                {partLabel(kind, part)}
              </label>
              {head?.(part)}
            </div>
            {editable[part] ? (
              <TemplateEditor
                id={`${id}-${part}`}
                kind={kind}
                part={part}
                value={draft[part]}
                rest={part === 'above' ? draft.below : draft.above}
                onChange={(value, valid) => set(part, value, valid)}
              />
            ) : (
              <span className={styles.inherited}>{draft[part] || 'Nothing below the folder'}</span>
            )}
          </div>
        ))}
      </div>
      {(editable.above || editable.below) && (
        <div className={styles.tokens}>
          <span>Insert</span>
          {TOKENS[into][kind].map((t) => (
            <button key={t} type="button" className={styles.token} onClick={() => insert(t)}>
              {t}
            </button>
          ))}
        </div>
      )}
    </>
  )
}

const inheritsAll = (r: Root) => r.inherits_top && r.inherits_file

/** Where a folder's layout comes from. */
export function SourcePill({ root, library }: { root: Root; library: Library }) {
  if (root.read_only) {
    return <Pill title="Sidecars go to the cache folder">Never renamed</Pill>
  }
  if (inheritsAll(root)) {
    return <Pill>From {library.name}</Pill>
  }
  return <Pill tone="amber">Overridden</Pill>
}

/**
 * A writable folder's own layout: the parts it overrides can be edited, the
 * others show what they inherit, and each can be switched on its own.
 */
export function FolderOverrides({
  library,
  root,
  draft,
  busy,
  onChange,
  onInherit,
}: {
  library: Library
  root: Root
  draft: LayoutDraft
  busy: boolean
  onChange: (changes: Partial<LayoutDraft>) => void
  onInherit: (part: Part, inherit: boolean) => void
}) {
  const id = useId()
  const kind = library.kind as LibraryKind
  const inherited = { above: root.inherits_top, below: root.inherits_file }
  return (
    <>
      <LayoutFields
        id={id}
        kind={kind}
        draft={draft}
        editable={{ above: !inherited.above, below: !inherited.below }}
        onChange={onChange}
        head={(part) => (
          <span className={ui.row}>
            {inherited[part] ? (
              <Pill>From {library.name}</Pill>
            ) : (
              <Pill tone="amber">Overridden</Pill>
            )}
            <button
              type="button"
              className={ui.textButton}
              disabled={busy}
              aria-label={`${inherited[part] ? 'Override' : 'Reset'} ${partLabel(kind, part)}`}
              onClick={() => onInherit(part, !inherited[part])}
            >
              {inherited[part] ? 'Override' : 'Reset'}
            </button>
          </span>
        )}
      />
      <div className={styles.preview}>
        <LayoutExamples
          kind={kind}
          template={draftTemplate(draft)}
          readOnly={false}
          libraryId={library.id}
          rootId={root.id}
        />
      </div>
    </>
  )
}

/** The library's layout, and which folders follow it. */
export function NamingTab({
  library,
  onChanged,
}: {
  library: Library
  onChanged: () => Promise<void>
}) {
  const id = useId()
  const kind = library.kind as LibraryKind
  const [draft, setDraft] = useState(() => layoutDraft(library.layout_template, kind))
  // Folders' edited overrides, until saved.
  const [folders, setFolders] = useState<Record<number, LayoutDraft>>({})
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState<string | null>(null)
  const [saved, setSaved] = useState(false)

  const act = async (action: () => Promise<unknown>) => {
    setBusy(true)
    setError(null)
    setSaved(false)
    try {
      await action()
      await onChanged()
      return true
    } catch (e) {
      setError((e as Error).message)
      return false
    } finally {
      setBusy(false)
    }
  }

  const writable = library.roots.filter((r) => !r.read_only)
  const following = writable.filter(inheritsAll).length
  // An inherited part is always what's saved; only an overridden one is edited.
  const draftOf = (r: Root): LayoutDraft => {
    const current = layoutDraft(r.layout_template, kind)
    const edited = folders[r.id] ?? current
    return {
      above: r.inherits_top ? current.above : edited.above,
      aboveValid: r.inherits_top || edited.aboveValid,
      below: r.inherits_file ? current.below : edited.below,
      belowValid: r.inherits_file || edited.belowValid,
    }
  }
  const forget = (rootId: number) =>
    setFolders((f) => Object.fromEntries(Object.entries(f).filter(([id]) => Number(id) !== rootId)))

  const inherit = async (r: Root, parts: Part[], on: boolean) => {
    const ok = await act(() =>
      api.updateRoot(r.id, {
        inherit_top: parts.includes('above') ? on : undefined,
        inherit_file: parts.includes('below') ? on : undefined,
      }),
    )
    if (ok) {
      forget(r.id)
    }
  }

  const changedLibrary = draftTemplate(draft) !== library.layout_template
  const changedFolders = library.roots.filter(
    (r) => !r.read_only && draftTemplate(draftOf(r)) !== r.layout_template,
  )
  const edited = [draft, ...changedFolders.map(draftOf)]
  const valid = edited.every((d) => d.aboveValid && d.belowValid)
  const changed = changedLibrary || changedFolders.length > 0

  const save = async () => {
    const ok = await act(async () => {
      for (const r of changedFolders) {
        const d = draftOf(r)
        await api.updateRoot(r.id, {
          // Only the overridden parts are the folder's to change.
          layout_template: draftTemplate(d),
          inherit_top: r.inherits_top,
          inherit_file: r.inherits_file,
        })
      }
      if (changedLibrary) {
        const changed = await api.setLibraryLayout(library.id, draftTemplate(draft))
        setDraft(layoutDraft(changed.layout_template, kind))
      }
    })
    if (ok) {
      setFolders({})
      setSaved(true)
    }
  }

  return (
    <>
      <SectionCard
        id="library-layout"
        title="Library layout"
        description={`Used by every folder in ${library.name} unless that folder overrides it. Organise and renaming imports follow it.`}
        aside={
          writable.length > 0 && (
            <Pill tone="teal">
              Used by {following} of {count(writable.length, 'folder')}
            </Pill>
          )
        }
      >
        <LayoutFields
          id={id}
          kind={kind}
          draft={draft}
          onChange={(c) => setDraft((d) => ({ ...d, ...c }))}
        />
        <div className={styles.preview}>
          <LayoutExamples
            kind={kind}
            template={draftTemplate(draft)}
            readOnly={false}
            libraryId={library.id}
          />
        </div>
        <details className={ui.muted}>
          <summary>What the tokens mean</summary>
          <Legend kind={kind} part="above" />
          <Legend kind={kind} part="below" />
        </details>
      </SectionCard>

      <section aria-labelledby="naming-folders" className={ui.section}>
        <div className={ui.cardTitle} style={{ flex: 'none' }}>
          <h2 id="naming-folders">Folders</h2>
          <p className={ui.muted}>Nothing is renamed until you run Organise.</p>
        </div>
        {library.roots.length === 0 && (
          <div className={ui.empty}>No folders in this library yet.</div>
        )}
        {library.roots.map((r) => (
          <div key={r.id} className={styles.folder}>
            <div className={`${ui.row} ${ui.spread}`}>
              <div className={ui.grow}>
                <span className={styles.path}>{r.path}</span>
                <span className={ui.muted}>
                  {[
                    r.read_only ? 'Read-only' : 'Writable',
                    count(r.files.present, 'file'),
                    r.id === library.new_items_root_id &&
                      `new ${kind === 'movies' ? 'movies' : 'series'} go here`,
                  ]
                    .filter(Boolean)
                    .join(' · ')}
                </span>
              </div>
              <SourcePill root={r} library={library} />
              {!r.read_only && (
                <button
                  type="button"
                  className={`${ui.button} ${ui.small}`}
                  disabled={busy}
                  onClick={() => inherit(r, ['above', 'below'], !inheritsAll(r))}
                >
                  {inheritsAll(r) ? 'Override' : 'Reset to library'}
                </button>
              )}
            </div>
            {!r.read_only && !inheritsAll(r) && (
              <div className={styles.overrides}>
                <FolderOverrides
                  library={library}
                  root={r}
                  draft={draftOf(r)}
                  busy={busy}
                  onChange={(c) =>
                    setFolders((f) => ({
                      ...f,
                      [r.id]: { ...(f[r.id] ?? layoutDraft(r.layout_template, kind)), ...c },
                    }))
                  }
                  onInherit={(part, on) => inherit(r, [part], on)}
                />
              </div>
            )}
          </div>
        ))}
      </section>

      {error && (
        <p className={ui.error} role="alert">
          {error}
        </p>
      )}
      <div className={ui.cardFooter}>
        {saved && !changed && (
          <span className={ui.muted} role="status">
            Saved. No file is renamed until you run Organise.
          </span>
        )}
        {writable.length > 0 && (
          <Link to={`/manage/libraries/${library.id}/organize`} className={ui.button}>
            Preview renames
          </Link>
        )}
        <button
          type="button"
          className={`${ui.button} ${ui.primary}`}
          disabled={!changed || !valid || busy}
          onClick={save}
        >
          Save layout
        </button>
      </div>
    </>
  )
}
