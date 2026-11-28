import { useState } from 'react'
import { api, type Library, type LibraryKind, type Root } from '../../api/client'
import { Link } from '../../components/Link'
import { SectionCard } from '../manage/ui'
import ui from '../manage/ui.module.css'
import { AccessPicker } from './AccessPicker'
import { FolderLayout } from './FolderLayout'
import { draftTemplate, layoutDraft } from './layout'
import { FolderOverrides, SourcePill } from './Naming'
import styles from './Libraries.module.css'

/** Where a writable folder's layout comes from, and its own where it overrides. */
function Naming({
  library,
  root,
  busy,
  act,
}: {
  library: Library
  root: Root
  busy: boolean
  act: (action: () => Promise<unknown>) => Promise<boolean>
}) {
  const kind = library.kind as LibraryKind
  const [draft, setDraft] = useState(() => layoutDraft(root.layout_template, kind))
  const follows = root.inherits_top && root.inherits_file
  const changed = draftTemplate(draft) !== root.layout_template
  const inherit = (changes: { inherit_top?: boolean; inherit_file?: boolean }) =>
    act(() => api.updateRoot(root.id, changes))

  return (
    <SectionCard
      id={`root-naming-${root.id}`}
      title="Naming"
      description={
        follows ? (
          <>
            Uses the <Link to={`/manage/libraries/${library.id}/naming`}>library layout</Link>:{' '}
            <code>{root.layout_template}</code>
          </>
        ) : (
          `This folder has its own layout where it differs from ${library.name}.`
        )
      }
      aside={
        <>
          <SourcePill root={root} library={library} />
          <button
            type="button"
            className={`${ui.button} ${ui.small}`}
            disabled={busy}
            onClick={() => inherit({ inherit_top: !follows, inherit_file: !follows })}
          >
            {follows ? 'Override for this folder' : 'Reset'}
          </button>
        </>
      }
      footer={
        !follows && (
          <button
            type="button"
            className={`${ui.button} ${ui.primary}`}
            disabled={!changed || !draft.aboveValid || !draft.belowValid || busy}
            onClick={() =>
              act(() =>
                api.updateRoot(root.id, {
                  layout_template: draftTemplate(draft),
                  inherit_top: root.inherits_top,
                  inherit_file: root.inherits_file,
                }),
              )
            }
          >
            Save layout
          </button>
        )
      }
    >
      {!follows && (
        <FolderOverrides
          library={library}
          root={root}
          draft={draft}
          busy={busy}
          onChange={(c) => setDraft((d) => ({ ...d, ...c }))}
          onInherit={(part, on) =>
            inherit(part === 'above' ? { inherit_top: on } : { inherit_file: on })
          }
        />
      )}
    </SectionCard>
  )
}

/** A read-only folder is never renamed; its layout only says where its titles are found. */
function ReadOnlyNaming({
  library,
  root,
  busy,
  act,
}: {
  library: Library
  root: Root
  busy: boolean
  act: (action: () => Promise<unknown>) => Promise<boolean>
}) {
  const [draft, setDraft] = useState({ value: root.layout_template, valid: true })
  const changed = draft.value !== root.layout_template
  return (
    <SectionCard
      id={`root-naming-${root.id}`}
      title="Naming"
      description={`Never renamed. This only says where each ${library.kind === 'movies' ? 'movie' : 'series'} folder is.`}
      aside={<SourcePill root={root} library={library} />}
      footer={
        changed && (
          <button
            type="button"
            className={`${ui.button} ${ui.primary}`}
            disabled={busy || !draft.valid}
            onClick={() => act(() => api.updateRoot(root.id, { layout_template: draft.value }))}
          >
            Save
          </button>
        )
      }
    >
      <FolderLayout
        id={`template-${root.id}`}
        kind={library.kind as LibraryKind}
        readOnly
        value={draft.value}
        onChange={(value, valid) => setDraft({ value, valid })}
      />
    </SectionCard>
  )
}

/** One folder's settings and jobs, shown under its row. */
export function RootSettings({
  library,
  root,
  onChanged,
}: {
  library: Library
  root: Root
  onChanged: () => Promise<void>
}) {
  const [error, setError] = useState<string | null>(null)
  const [busy, setBusy] = useState(false)
  const named = library.kind !== 'folders'
  const hasOtherWritable = library.roots.some((r) => r.id !== root.id && !r.read_only)

  const act = async (action: () => Promise<unknown>) => {
    setBusy(true)
    setError(null)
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

  const remove = async () => {
    if (
      window.confirm(`Remove ${root.path} from Media Cabinet? Its files stay on disk, untouched.`)
    ) {
      await act(() => api.removeRoot(root.id))
    }
  }

  // Keyed so what was saved becomes the new starting point.
  const key = `${root.layout_template}:${root.inherits_top}:${root.inherits_file}`
  return (
    <div className={styles.rootSettings}>
      <div className={ui.row}>
        <button
          type="button"
          className={`${ui.button} ${ui.small}`}
          disabled={busy}
          title="Folders are also watched for changes and scanned on a schedule"
          onClick={() => act(() => api.scanRoot(root.id))}
        >
          {root.scanning ? 'Scan again after this' : 'Scan'}
        </button>
        {named && !root.read_only && (
          <Link
            to={`/manage/libraries/${library.id}/organize?root=${root.id}`}
            className={`${ui.button} ${ui.small}`}
          >
            Organise…
          </Link>
        )}
      </div>
      {error && (
        <p className={ui.error} role="alert">
          {error}
        </p>
      )}
      {named && (
        <>
          <SectionCard
            id={`root-writing-${root.id}`}
            title="Writing"
            description="Organising renames and moves files and adds sidecars. Nothing is organised automatically, only when you ask."
          >
            <AccessPicker
              name={`access-${root.id}`}
              readOnly={root.read_only}
              disabled={busy || (root.is_import_target && hasOtherWritable)}
              onChange={(readOnly) =>
                act(() =>
                  api.updateRoot(root.id, {
                    read_only: readOnly,
                    // With nowhere else to send them, new items stop until a folder is writable.
                    ...(readOnly && root.is_import_target ? { is_import_target: false } : {}),
                  }),
                )
              }
            />
            {root.is_import_target && hasOtherWritable && (
              <p className={ui.hint}>
                New {library.kind === 'movies' ? 'movies' : 'series'} go here. To make it read-only,
                choose another folder on{' '}
                <Link to={`/manage/libraries/${library.id}/new-items`}>New items & inbox</Link>{' '}
                first.
              </p>
            )}
          </SectionCard>
          {root.read_only ? (
            <ReadOnlyNaming key={key} library={library} root={root} busy={busy} act={act} />
          ) : (
            <Naming key={key} library={library} root={root} busy={busy} act={act} />
          )}
        </>
      )}
      <SectionCard
        id={`root-remove-${root.id}`}
        title="Remove folder"
        description="Removes the folder from Media Cabinet. Its files stay on disk, untouched."
        aside={
          <button
            type="button"
            className={`${ui.button} ${ui.danger}`}
            disabled={busy || root.scanning != null}
            title={root.scanning ? 'Wait for the scan to finish' : undefined}
            onClick={remove}
          >
            Remove folder
          </button>
        }
      />
    </div>
  )
}
