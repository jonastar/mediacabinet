import { useState } from 'react'
import { api, type Library, type LibraryKind } from '../../api/client'
import { Link } from '../../components/Link'
import { Failed, Loading } from '../../components/Status'
import { navigate, useQueryParam } from '../../lib/router'
import { ActionMenu, ManageFrame, SectionCard, SubTabs } from '../manage/ui'
import ui from '../manage/ui.module.css'
import { NotFoundPage } from '../NotFoundPage'
import { AddFolder } from './AddFolder'
import { GeneralTab } from './GeneralTab'
import { NamingTab } from './Naming'
import { NewItemsTab } from './NewItemsTab'
import { count, librarySummary, refreshStatus } from './roots'
import { RootRow } from './RootRow'
import { useLibraries } from './useLibraries'
import { type LibraryTab, TABS } from './tabs'
import styles from './Libraries.module.css'

/** A folder library takes its folders as they are: nothing is named or imported. */
const tabsFor = (kind: string) =>
  TABS.filter((t) => kind !== 'folders' || (t.id !== 'naming' && t.id !== 'new-items'))

function FoldersTab({
  library,
  openRoot,
  onChanged,
}: {
  library: Library
  openRoot?: number
  onChanged: () => Promise<void>
}) {
  const adding = useQueryParam('add') === '1'
  const base = `/manage/libraries/${library.id}/folders`
  const setAdding = (on: boolean) => navigate(on ? `${base}?add=1` : base, { replace: true })
  return (
    <section aria-label="Folders" className={styles.section}>
      {library.roots.length > 0 ? (
        <ul className={styles.rootList}>
          {library.roots.map((r) => (
            <RootRow
              key={r.id}
              root={r}
              library={library}
              startOpen={r.id === openRoot}
              onChanged={onChanged}
            />
          ))}
        </ul>
      ) : (
        <div className={ui.empty}>No folders in this library yet.</div>
      )}
      {adding ? (
        <AddFolder
          library={library}
          onAdded={() => {
            setAdding(false)
            onChanged()
          }}
          onCancel={() => setAdding(false)}
        />
      ) : (
        <button
          type="button"
          className={`${ui.button} ${library.roots.length === 0 ? ui.primary : ui.small}`}
          style={{ alignSelf: 'flex-start' }}
          onClick={() => setAdding(true)}
        >
          Add a folder
        </button>
      )}
    </section>
  )
}

/** How metadata and artwork are kept up to date; the jobs are in the header's More menu. */
function MetadataTab({ library }: { library: Library }) {
  const status = refreshStatus(library)
  return (
    <>
      {library.kind !== 'folders' && (
        <SectionCard
          id="library-metadata"
          title="Metadata"
          description="Details, episodes, artwork, cast and ratings refresh on a schedule: continuing shows daily, everything else weekly."
        >
          <span className={`${ui.status} ${ui[status.tone]}`} role="status">
            <span className={ui.dot} aria-hidden="true" />
            {status.text}
          </span>
          <p className={ui.muted}>
            Locked fields are kept when metadata refreshes. Lock them in Edit mode on a title’s
            page.
          </p>
        </SectionCard>
      )}
      <SectionCard
        id="library-thumbnails"
        title="Thumbnails from video"
        description={
          library.kind === 'tv'
            ? 'Episodes with no picture from the metadata provider show a frame from the video.'
            : 'Videos with no artwork show a frame from the video. Scans make these for new files, waiting while anyone is watching a converted stream. Generate thumbnails also tries again the files that failed.'
        }
      />
    </>
  )
}

function useJobs(library: Library | undefined, reload: () => void) {
  const [notice, setNotice] = useState<{ text: string; error?: boolean } | null>(null)
  const [busy, setBusy] = useState(false)
  const run = async (text: string, job: (library: Library) => Promise<unknown>) => {
    if (!library) {
      return
    }
    setBusy(true)
    setNotice(null)
    try {
      await job(library)
      setNotice({ text })
      reload()
    } catch (e) {
      setNotice({ text: (e as Error).message, error: true })
    } finally {
      setBusy(false)
    }
  }
  return { notice, busy, run }
}

/** One library: what it can be asked to do in the header, and a tab per part of its settings. */
export function LibraryPage({
  id,
  tab,
  openRoot,
}: {
  id: number
  tab: LibraryTab
  /** The folder whose settings show from the start, on the Folders tab. */
  openRoot?: number
}) {
  const libraries = useLibraries()
  const library = libraries.data?.find((l) => l.id === id)
  const jobs = useJobs(library, libraries.reload)

  if (libraries.error) {
    return <Failed error={libraries.error} onRetry={libraries.reload} />
  }
  if (!libraries.data) {
    return <Loading />
  }
  if (!library) {
    return <NotFoundPage />
  }
  const kind = library.kind as LibraryKind
  const tabs = tabsFor(kind)
  if (!tabs.some((t) => t.id === tab)) {
    return <NotFoundPage />
  }
  const named = kind !== 'folders'
  const base = `/manage/libraries/${library.id}`
  const writable = library.roots.some((r) => !r.read_only)
  const scanning = library.roots.some((r) => r.scanning)
  const empty = library.roots.length === 0
  const readOnlyTitle = empty
    ? 'Add a folder first'
    : writable
      ? undefined
      : 'Every folder here is read-only'

  const scan = async (l: Library) => {
    for (const r of l.roots) {
      await api.scanRoot(r.id)
    }
  }

  const more = [
    ...(named
      ? [
          {
            label: 'Organise…',
            to: `${base}/organize`,
            disabled: !writable,
            title: readOnlyTitle,
          },
          {
            label: library.refreshing ? 'Refresh again after this' : 'Refresh metadata',
            disabled: jobs.busy || library.refreshing?.queued_again,
            title: 'Fetches every title again, beyond the schedule. Locked fields are kept.',
            onClick: () =>
              jobs.run('Refreshing metadata.', (l: Library) => api.refreshLibrary(l.id)),
          },
        ]
      : []),
    {
      label: 'Generate thumbnails',
      disabled: jobs.busy || kind === 'tv',
      title:
        kind === 'tv'
          ? 'Episode frames are made with each scan'
          : 'For videos with no artwork, including those that failed before',
      onClick: () =>
        jobs.run('Generating thumbnails.', (l: Library) => api.generateThumbnails(l.id)),
    },
  ]

  return (
    <ManageFrame
      title={library.name}
      subtitle={librarySummary(library)}
      actions={
        <>
          <button
            type="button"
            className={ui.button}
            disabled={jobs.busy || empty}
            title={empty ? 'Add a folder first' : undefined}
            onClick={() =>
              jobs.run(`Scanning ${count(library.roots.length, 'folder')}.`, (l) => scan(l))
            }
          >
            {scanning ? 'Scan again after this' : 'Scan'}
          </button>
          {named &&
            (writable ? (
              <Link to={`${base}/import`} className={ui.button}>
                Import files…
              </Link>
            ) : (
              <button type="button" className={ui.button} disabled title={readOnlyTitle}>
                Import files…
              </button>
            ))}
          <ActionMenu label="More ▾" name="More actions" actions={more} />
        </>
      }
    >
      <SubTabs
        label={`${library.name} settings`}
        current={tab}
        tabs={tabs.map((t) => ({ ...t, to: `${base}/${t.id}` }))}
      />
      {jobs.notice && (
        <p
          className={jobs.notice.error ? ui.error : ui.muted}
          role={jobs.notice.error ? 'alert' : 'status'}
        >
          {jobs.notice.text}{' '}
          {!jobs.notice.error && <Link to="/manage/tasks">See how it’s going</Link>}
        </p>
      )}
      {tab === 'folders' && (
        <FoldersTab library={library} openRoot={openRoot} onChanged={libraries.reload} />
      )}
      {tab === 'naming' && <NamingTab library={library} onChanged={libraries.reload} />}
      {tab === 'new-items' && <NewItemsTab library={library} onChanged={libraries.reload} />}
      {tab === 'metadata' && <MetadataTab library={library} />}
      {tab === 'general' && (
        <GeneralTab key={library.name} library={library} onChanged={libraries.reload} />
      )}
    </ManageFrame>
  )
}
