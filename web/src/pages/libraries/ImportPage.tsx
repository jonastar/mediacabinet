import { useState } from 'react'
import {
  api,
  type ImportCandidate,
  type ImportListing,
  type ImportResult,
  type Library,
  type Naming,
  type TransferMode,
} from '../../api/client'
import { useApi } from '../../api/useApi'
import { Link } from '../../components/Link'
import { Failed, Loading } from '../../components/Status'
import { bytes } from '../../core/labels'
import { LOCALE } from '../../core/locale'
import { useQueryParam } from '../../lib/router'
import { ManageFrame } from '../manage/ui'
import ui from '../manage/ui.module.css'
import { NotFoundPage } from '../NotFoundPage'
import { lastPart } from '../review/entries'
import { FileMatch } from '../review/FileMatch'
import { matchOf, type Match } from '../review/match'
import { Facts, PathLine, type Fact } from '../review/parts'
import review from '../review/Review.module.css'
import { PathPicker } from '../../components/PathPicker'
import local from './ImportPage.module.css'
import { count, withYear } from './roots'
import { useLibraries } from './useLibraries'
import styles from './Libraries.module.css'
import own from './OrganizePage.module.css'

/** One file's state on the page. */
interface Row {
  file: ImportCandidate
  chosen: boolean
  match: Match | null
  /** The series it's known to be, when the name doesn't say which episode. */
  series: { id: number; title: string } | null
  /** Remove the items' existing files instead of keeping both. */
  replace: boolean
  /** What a dry run or the import said. */
  result?: ImportResult
  done?: boolean
  error?: string
}

const MODES: { mode: TransferMode; label: string; note: string }[] = [
  {
    mode: 'copy',
    label: 'Copy',
    note: 'Needs space for a second copy.',
  },
  {
    mode: 'hardlink',
    label: 'Hard link',
    note: 'No extra space, and a download client keeps seeding. Only on the same disk; elsewhere it copies.',
  },
  {
    mode: 'move',
    label: 'Move',
    note: 'A download client loses it.',
  },
]

/** What was done to a file, or would be. */
const DONE: Record<TransferMode, [string, string]> = {
  hardlink: ['Hard linked', 'Will be hard linked'],
  copy: ['Copied', 'Will be copied'],
  move: ['Moved', 'Will be moved'],
}

const NAMINGS: { naming: Naming; label: string; note?: string }[] = [
  {
    naming: 'layout',
    label: 'Rename to the layout',
  },
  {
    naming: 'keep',
    label: 'Keep original names',
    note: 'Next to the season’s other files if there are any, otherwise in a folder made by the layout.',
  },
]

/** How a row reads in the list. */
function status(row: Row): { text: string; tone?: 'muted' | 'warn' | 'ok' } {
  if (row.done) {
    return { text: `✓ ${row.match?.label ?? 'Imported'}`, tone: 'ok' }
  }
  if (row.error) {
    return { text: row.error, tone: 'warn' }
  }
  if (!row.match) {
    return row.series
      ? { text: `${row.series.title}: which episode?`, tone: 'warn' }
      : { text: 'Not recognised: choose what it is', tone: 'warn' }
  }
  if (row.file.waiting) {
    return { text: `Not finished yet? ${row.match.label}`, tone: 'warn' }
  }
  if (row.replace) {
    return { text: `${row.match.label} · replaces its file` }
  }
  return row.match.hasFile
    ? { text: `${row.match.label} · already has a file`, tone: 'warn' }
    : { text: row.match.label }
}

/** The selected file: what it is, and where it goes. */
function FileDetail({
  row,
  library,
  disabled,
  onChange,
  onMatched,
}: {
  row: Row
  library: Library
  disabled: boolean
  onChange: (change: Partial<Row>) => void
  /** A match was chosen: on to the next file that needs one. */
  onMatched: () => void
}) {
  const [changing, setChanging] = useState(row.match == null)
  const f = row.file
  const facts: Fact[] = [
    { k: 'Title', v: f.hints.title || '—', src: 'from the name' },
    {
      k: 'Year hint',
      v: f.hints.year ? String(f.hints.year) : 'none',
      src: f.hints.year ? 'from the name' : '',
    },
    { k: 'Size', v: bytes(f.size), src: '' },
    {
      k: 'Disk',
      v: f.same_disk ? 'Same as the library' : 'Another than the library',
      src: f.same_disk ? 'a hard link works' : 'a hard link copies',
    },
  ]
  const r = row.result
  return (
    <section aria-labelledby="import-detail" className={review.detail}>
      <div className={review.detailHead}>
        <h2 id="import-detail" className={review.label}>
          File
        </h2>
        <PathLine
          pieces={f.relative_path.split('/').map((text, i, all) => ({
            text,
            role: i === all.length - 1 ? 'file' : 'below',
          }))}
        />
      </div>
      <Facts facts={facts} />
      {f.waiting && <div className={review.why}>Not finished yet? {f.waiting}.</div>}

      {row.done ? (
        <p>
          <b>{row.match?.label}</b> is imported.
        </p>
      ) : changing || !row.match ? (
        <FileMatch
          key={row.match ? 'change' : 'choose'}
          libraryId={library.id}
          kind={library.kind === 'movies' ? 'movies' : 'tv'}
          relativePath={f.relative_path}
          hints={f.hints}
          series={row.match ? null : row.series}
          action="Use this"
          busy={disabled}
          onMatch={(match) => {
            setChanging(false)
            onChange({ match, chosen: true, replace: false, result: undefined, error: undefined })
            onMatched()
          }}
        />
      ) : (
        <div className={review.picker}>
          <div className={review.row}>
            <span>
              Imports as <b>{row.match.label}</b>
            </span>
            <button
              type="button"
              className={review.linkButton}
              disabled={disabled}
              onClick={() => setChanging(true)}
            >
              Change
            </button>
          </div>
          {(row.match.hasFile || (r?.existing.length ?? 0) > 0 || row.replace) && (
            <label className={review.row}>
              <input
                type="checkbox"
                checked={row.replace}
                disabled={disabled}
                onChange={(e) => onChange({ replace: e.target.checked, result: undefined })}
              />
              <span>
                It already has a file: replace it (the old file is deleted). Otherwise both are
                kept, as versions.
              </span>
            </label>
          )}
        </div>
      )}

      {r && (
        <div className={own.paths}>
          <span className={own.to}>
            <span aria-hidden="true">{row.done ? '✓ ' : '→ '}</span>
            {r.path}
          </span>
          <span className={own.from}>{DONE[r.transfer][row.done ? 0 : 1]}</span>
          {r.note && <span className={own.from}>{r.note}</span>}
          {r.existing.map((p) => (
            <span key={p} className={own.from}>
              Kept as another version: {p}
            </span>
          ))}
          {r.replaced.map((p) => (
            <span key={p} className={own.from}>
              {row.done ? 'Replaced' : 'Replaces'}: {p}
            </span>
          ))}
        </div>
      )}
      {row.error && (
        <p className={review.error} role="alert">
          {row.error}
        </p>
      )}
    </section>
  )
}

function Files({ library, listing }: { library: Library; listing: ImportListing }) {
  const [rows, setRows] = useState<Row[]>(() =>
    listing.files.map((file) => {
      const g = file.guess
      const match = g ? matchOf(g) : null
      const series =
        g && !match && g.kind === 'series'
          ? { id: g.item_id, title: withYear(g.title, g.year) }
          : null
      return { file, match, series, chosen: match != null && !file.waiting, replace: false }
    }),
  )
  const [selected, setSelected] = useState(0)
  const [mode, setMode] = useState<TransferMode>('copy')
  const [naming, setNaming] = useState<Naming>('layout')
  const [progress, setProgress] = useState<{ done: number; total: number } | null>(null)
  const [previewed, setPreviewed] = useState(false)
  const busy = progress != null
  const chosen = rows.filter((r) => r.chosen && r.match && !r.done)
  const anySameDisk = listing.files.some((f) => f.same_disk)

  const update = (i: number, change: Partial<Row>) => {
    setRows((current) => current.map((r, j) => (j === i ? { ...r, ...change } : r)))
    if ('match' in change || 'replace' in change) {
      setPreviewed(false)
    }
  }
  const reset = () => {
    setPreviewed(false)
    setRows((current) =>
      current.map((r) => (r.done ? r : { ...r, result: undefined, error: undefined })),
    )
  }
  /** The next file after `i` that still needs a match, if any. */
  const nextUnmatched = (i: number) => {
    const after = rows.findIndex((r, j) => j > i && !r.match && !r.done)
    if (after >= 0) {
      setSelected(after)
    }
  }

  /** Each chosen file in turn: a dry run to preview, or the import itself. */
  const run = async (dryRun: boolean) => {
    const todo = rows.map((r, i) => ({ r, i })).filter(({ r }) => r.chosen && r.match && !r.done)
    setProgress({ done: 0, total: todo.length })
    let failed = false
    for (const [n, { r, i }] of todo.entries()) {
      try {
        const result = await api.importFile({
          path: r.file.path,
          items: r.match?.items ?? [],
          mode,
          naming,
          replace: r.replace,
          dry_run: dryRun,
        })
        update(i, {
          result,
          error: undefined,
          ...(dryRun ? {} : { done: true, chosen: false }),
        })
      } catch (e) {
        failed = true
        update(i, { error: (e as Error).message, result: undefined })
      }
      setProgress({ done: n + 1, total: todo.length })
    }
    setProgress(null)
    setPreviewed(dryRun && !failed)
  }

  const imported = rows.filter((r) => r.done).length
  const unknown = rows.filter((r) => !r.match && !r.series).length
  const episode = rows.filter((r) => !r.match && r.series).length
  const current = rows[selected]
  return (
    <>
      <p className={styles.muted} role="status">
        {[
          count(listing.files.length, 'video'),
          unknown ? `${unknown.toLocaleString(LOCALE)} not recognised` : null,
          episode ? `${count(episode, 'file')} without an episode number` : null,
          listing.unfinished ? `${count(listing.unfinished, 'unfinished file')} skipped` : null,
          imported ? `${imported.toLocaleString(LOCALE)} imported` : null,
        ]
          .filter(Boolean)
          .join(' · ')}
        {listing.truncated && ' · only the first 1,000 are listed'}
      </p>

      {listing.files.length > 0 && (
        <>
          <div className={styles.block}>
            <span className={styles.label}>How</span>
            <div role="radiogroup" aria-label="How" className={styles.policyOptions}>
              {MODES.map((m) => (
                <label key={m.mode} className={styles.policyOption}>
                  <input
                    type="radio"
                    name="import-mode"
                    checked={mode === m.mode}
                    disabled={busy || (m.mode === 'hardlink' && !anySameDisk)}
                    onChange={() => {
                      setMode(m.mode)
                      reset()
                    }}
                  />
                  <span className={styles.policyText}>
                    <b>{m.label}</b>
                    <span>
                      {m.mode === 'hardlink' && !anySameDisk
                        ? 'Not possible here: these files are on another disk than the library.'
                        : m.note}
                    </span>
                  </span>
                </label>
              ))}
            </div>
          </div>
          <div className={styles.block}>
            <span className={styles.label}>Names</span>
            <div role="radiogroup" aria-label="Names" className={styles.policyOptions}>
              {NAMINGS.map((n) => (
                <label key={n.naming} className={styles.policyOption}>
                  <input
                    type="radio"
                    name="import-naming"
                    checked={naming === n.naming}
                    disabled={busy}
                    onChange={() => {
                      setNaming(n.naming)
                      reset()
                    }}
                  />
                  <span className={styles.policyText}>
                    <b>{n.label}</b>
                    {n.note && <span>{n.note}</span>}
                  </span>
                </label>
              ))}
            </div>
          </div>

          <div className={own.bar}>
            {previewed ? (
              <button
                type="button"
                className={`${styles.button} ${styles.primary}`}
                disabled={busy || chosen.length === 0}
                onClick={() => run(false)}
              >
                {progress
                  ? `Importing… ${progress.done} of ${progress.total}`
                  : `Import ${count(chosen.length, 'file')}`}
              </button>
            ) : (
              <button
                type="button"
                className={`${styles.button} ${styles.primary}`}
                disabled={busy || chosen.length === 0}
                onClick={() => run(true)}
              >
                {progress
                  ? `Checking… ${progress.done} of ${progress.total}`
                  : `Preview ${count(chosen.length, 'file')}`}
              </button>
            )}
            <span className={styles.muted}>
              {previewed
                ? 'Sidecars come along. Nothing is overwritten.'
                : 'Ticked files are imported. Select one to check or change what it is.'}
            </span>
          </div>

          <div className={ui.split}>
            <ul aria-label="Videos" className={`${ui.splitList} ${local.list}`}>
              {rows.map((row, i) => {
                const s = status(row)
                return (
                  <li key={row.file.path} className={local.item}>
                    <input
                      type="checkbox"
                      className={local.check}
                      aria-label={`Import ${row.file.relative_path}`}
                      checked={row.chosen}
                      disabled={busy || !row.match || row.done}
                      onChange={(e) => update(i, { chosen: e.target.checked })}
                    />
                    <button
                      type="button"
                      className={ui.splitRow}
                      aria-current={i === selected}
                      onClick={() => setSelected(i)}
                    >
                      <span className={local.name}>{lastPart(row.file.relative_path)}</span>
                      <span className={`${local.status} ${s.tone ? local[s.tone] : ''}`}>
                        {s.text}
                      </span>
                    </button>
                  </li>
                )
              })}
            </ul>
            {current && (
              <FileDetail
                key={current.file.path}
                row={current}
                library={library}
                disabled={busy}
                onChange={(change) => update(selected, change)}
                onMatched={() => nextUnmatched(selected)}
              />
            )}
          </div>
        </>
      )}
    </>
  )
}

/**
 * The import tool: pick a folder, check what each video is, and bring them into
 * the library. Laid out like the review queue, and choosing what a file is
 * works the same way, adding a series or movie from the provider if need be.
 */
export function ImportPage({ libraryId }: { libraryId: number }) {
  const libraries = useLibraries()
  const given = useQueryParam('path')
  const [path, setPath] = useState(given ?? '')
  // The folder looked at, and how many times: each look is listed afresh. A
  // folder given in the link, such as the inbox, is looked at straight away.
  const [looking, setLooking] = useState(given ? { at: given, n: 0 } : null)
  const listing = useApi(looking && `imports:${libraryId}:${looking.n}:${looking.at}`, () =>
    api.listImports(libraryId, looking?.at ?? ''),
  )
  const look = (at: string) => setLooking((l) => ({ at, n: (l?.n ?? 0) + 1 }))
  const busy = listing.loading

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
  const target = library.roots.find((r) => r.id === library.new_items_root_id)

  return (
    <ManageFrame
      title="Import"
      back={{ to: `/manage/libraries/${library.id}`, label: library.name }}
    >
      {!target && (
        <div className={`${styles.panel} ${styles.warning}`} role="alert">
          <strong>{library.name} has no folder for new items.</strong>
          <p className={styles.muted}>
            Files for {library.kind === 'movies' ? 'movies' : 'series'} already in a writable folder
            can still be imported. Choose a folder for new items on{' '}
            <Link to={`/manage/libraries/${library.id}/new-items`}>New items & inbox</Link>.
          </p>
        </div>
      )}
      <section aria-label="Folder" className={styles.panel}>
        <PathPicker
          id="import-path"
          label="Folder or video on the server"
          pick="video"
          value={path}
          placeholder="/downloads/complete"
          action={busy ? 'Looking…' : 'List videos'}
          busy={busy}
          onChange={setPath}
          onSubmit={look}
        />
        {listing.error && (
          <p className={styles.error} role="alert">
            {listing.error.message}
          </p>
        )}
        <p className={styles.muted}>
          Videos are matched to what’s in {library.name} first. For anything else, select it to look
          it up: choosing a series or movie adds it to {library.name}.
        </p>
      </section>
      {listing.data && !listing.loading && !listing.error && (
        <Files key={looking?.n} library={library} listing={listing.data} />
      )}
    </ManageFrame>
  )
}
