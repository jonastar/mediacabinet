import { Fragment, useState } from 'react'
import {
  api,
  type Extra,
  type ImportGroup,
  type ImportListing,
  type ImportResult,
  type Library,
  type Naming,
  type PlannedEpisode,
  type TransferMode,
} from '../../api/client'
import { useApi } from '../../api/useApi'
import { Link } from '../../components/Link'
import { PathPicker } from '../../components/PathPicker'
import { Failed, Loading } from '../../components/Status'
import { bytes } from '../../core/labels'
import { useQueryParam } from '../../lib/router'
import { ManageFrame } from '../manage/ui'
import { NotFoundPage } from '../NotFoundPage'
import sheet from './ImportPage.module.css'
import { count, withYear } from './roots'
import { TitleDialog, type TitleChoice } from './TitleDialog'
import { useLibraries } from './useLibraries'
import styles from './Libraries.module.css'

const MODES: { mode: TransferMode; label: string; verb: string; note: string }[] = [
  { mode: 'copy', label: 'Copy', verb: 'Copy', note: 'Needs space for a second copy.' },
  {
    mode: 'hardlink',
    label: 'Hard link',
    verb: 'Hard link',
    note: 'No extra space, and a download client keeps seeding. Only on the same disk; elsewhere it copies.',
  },
  { mode: 'move', label: 'Move', verb: 'Move', note: 'A download client loses it.' },
]

const NAMINGS: { naming: Naming; label: string; note?: string }[] = [
  { naming: 'layout', label: 'Rename to the layout' },
  {
    naming: 'keep',
    label: 'Keep original names',
    note: 'Next to the season’s other files if there are any, otherwise in a folder made by the layout.',
  },
]

const STATUS: Record<string, { text: string; tone: string }> = {
  library: { text: 'In the library', tone: 'neutral' },
  new: { text: 'New · added when imported', tone: 'new' },
  unsure: { text: 'Not sure', tone: 'warn' },
  unknown: { text: 'Not recognised', tone: 'warn' },
}

type Filter = 'all' | 'look' | 'ready'
type Replace = 'replace' | 'keep' | null

const EXTRAS: Record<Extra, string> = {
  sample: 'Sample',
  trailer: 'Trailer',
  featurette: 'Featurette',
  behind_the_scenes: 'Behind the scenes',
  deleted_scene: 'Deleted scene',
  interview: 'Interview',
  short: 'Short',
  other: 'Extra',
}

/** Parts a movie file can be. */
const PARTS = [1, 2, 3, 4, 5, 6]

/** A subtitle's state: imported with its video, if chosen. */
interface Sub {
  /** Its index in the listing's `subtitles`. */
  index: number
  chosen: boolean
  /** ISO 639-2/B, or '' when it isn't known. */
  language: string
  forced: boolean
}

/** One file's state on the sheet. */
interface Row {
  file: number
  group: number
  chosen: boolean
  episodes: PlannedEpisode[]
  /** What the check said, before anything was changed here. */
  issue: { code: string; message: string } | null
  /** For a file whose episode or movie has one already. */
  replace: Replace
  /** The episode was chosen here, so a new title keeps it. */
  handSet: boolean
  /** An extra isn't imported: the library doesn't keep them. */
  extra: boolean
  /** Which part of a movie split over files. */
  part: number | null
  result?: ImportResult
  error?: string
}

interface Problem {
  code: string
  message: string
}

/** What a row still needs, now: the check's issue, less what's been decided on the sheet. */
function problem(
  row: Row,
  rows: Row[],
  groups: ImportGroup[],
  name: (i: number) => string,
): Problem | null {
  if (row.result || row.extra) {
    return null
  }
  const group = groups[row.group]
  const issue = row.issue
  if (group.status === 'unknown' || group.status === 'unsure') {
    return issue
  }
  if (issue?.code === 'waiting' && !row.chosen) {
    return issue
  }
  if (group.kind === 'series' && row.episodes.length === 0) {
    return { code: 'no_episode', message: 'Which episode? Choose it' }
  }
  if (row.chosen) {
    const labels = row.episodes.map((e) => e.label)
    const other = rows.find(
      (r) =>
        r !== row &&
        r.group === row.group &&
        r.chosen &&
        !r.result &&
        r.episodes.some((e) => labels.includes(e.label)),
    )
    if (other) {
      return {
        code: 'duplicate',
        message: `Same episode as ${name(other.file)}: untick one`,
      }
    }
    const samePart =
      group.kind === 'movie' &&
      row.part != null &&
      rows.find(
        (r) =>
          r !== row &&
          r.group === row.group &&
          r.chosen &&
          !r.result &&
          !r.extra &&
          r.part === row.part,
      )
    if (samePart) {
      return {
        code: 'duplicate',
        message: `Same part as ${name(samePart.file)}: untick one`,
      }
    }
  }
  if (issue?.code === 'has_file' && row.replace == null) {
    return issue
  }
  return null
}

const lastPart = (p: string) => p.split('/').pop() ?? p

/** `S01E02` from an episode's number, as the check writes it. */
function labelOf(n: { style: string; season?: number | null; number?: number | null }) {
  if (n.number == null) {
    return null
  }
  const pad = (x: number) => String(x).padStart(2, '0')
  return n.style === 'season' && n.season != null
    ? `S${pad(n.season)}E${pad(n.number)}`
    : `E${pad(n.number)}`
}

function EpisodeCell({
  row,
  group,
  disabled,
  onPick,
}: {
  row: Row
  group: ImportGroup
  disabled: boolean
  onPick: (episodes: PlannedEpisode[]) => void
}) {
  const current = row.episodes.map((e) => e.label).join('+')
  const several = row.episodes.length > 1
  return (
    <select
      className={sheet.cellSelect}
      aria-label="Episode"
      value={current}
      disabled={disabled || group.episodes.length === 0}
      onChange={(e) => {
        const found = group.episodes.find((x) => x.label === e.target.value)
        onPick(found ? [found] : [])
      }}
    >
      <option value="">—</option>
      {several && <option value={current}>{current}</option>}
      {group.episodes.map((e) => (
        <option key={e.label} value={e.label}>
          {e.label} · {e.title}
        </option>
      ))}
    </select>
  )
}

/** Episode or movie (or which part of one), or an extra, which is left out. */
function TypeCell({
  row,
  group,
  extra,
  disabled,
  onPick,
}: {
  row: Row
  group: ImportGroup
  extra: Extra | null | undefined
  disabled: boolean
  onPick: (change: Pick<Row, 'extra' | 'part'>) => void
}) {
  const movie = group.kind === 'movie'
  const value = row.extra ? 'extra' : row.part != null && movie ? `part:${row.part}` : 'main'
  return (
    <select
      className={sheet.cellSelect}
      aria-label="Type"
      value={value}
      disabled={disabled}
      onChange={(e) => {
        const v = e.target.value
        onPick({
          extra: v === 'extra',
          part: v.startsWith('part:') ? Number(v.slice(5)) : null,
        })
      }}
    >
      <option value="main">{movie ? 'Movie' : 'Episode'}</option>
      {movie &&
        PARTS.map((n) => (
          <option key={n} value={`part:${n}`}>
            Part {n}
          </option>
        ))}
      <option value="extra">{EXTRAS[extra ?? 'other']}</option>
    </select>
  )
}

/** Who the title dialog is choosing for: a whole group, or the selected files. */
type Choosing = { group: number } | { files: number[] }

function Sheet({ library, listing }: { library: Library; listing: ImportListing }) {
  const [groups, setGroups] = useState<ImportGroup[]>(listing.groups)
  const series = library.kind !== 'movies'
  const [rows, setRows] = useState<Row[]>(() =>
    groups.flatMap((g, gi) =>
      g.rows.map((r) => {
        const file = listing.files[r.file]
        const extra = file.extra != null
        return {
          file: r.file,
          group: gi,
          chosen: !extra && !['waiting', 'unknown', 'unsure'].includes(r.issue?.code ?? ''),
          episodes: r.episodes,
          issue: r.issue ?? null,
          replace: null,
          handSet: false,
          extra,
          part: file.part ?? null,
        }
      }),
    ),
  )
  const [subs, setSubs] = useState<Sub[]>(() =>
    listing.subtitles.map((s, index) => ({
      index,
      chosen: s.video != null,
      language: s.language ?? '',
      forced: s.forced,
    })),
  )
  const strays = subs.filter((s) => listing.subtitles[s.index].video == null)
  // A new title, once added for the import: its item, and its episodes by label.
  const [added, setAdded] = useState<Record<number, { item: number; ids: Map<string, number> }>>({})
  const [mode, setMode] = useState<TransferMode>('copy')
  const [naming, setNaming] = useState<Naming>('layout')
  const [settings, setSettings] = useState(false)
  const [filter, setFilter] = useState<Filter>('all')
  const [progress, setProgress] = useState<{ done: number; total: number } | null>(null)
  const [failure, setFailure] = useState<string | null>(null)
  const [selected, setSelected] = useState<Set<number>>(new Set())
  const [anchor, setAnchor] = useState<number | null>(null)
  const [choosing, setChoosing] = useState<Choosing | null>(null)
  const [planning, setPlanning] = useState(false)
  const [planError, setPlanError] = useState<string | null>(null)
  const busy = progress != null
  const anySameDisk = listing.files.some((f) => f.same_disk)
  const name = (i: number) => lastPart(listing.files[i].relative_path)

  const problems = new Map(rows.map((r) => [r, problem(r, rows, groups, name)] as const))
  const ready = rows.filter((r) => r.chosen && !r.extra && !r.result && !problems.get(r))
  const look = rows.filter((r) => !r.result && problems.get(r))
  const imported = rows.filter((r) => r.result).length
  const shown = (r: Row) =>
    filter === 'all' ||
    (filter === 'look' && !r.result && problems.get(r) != null) ||
    (filter === 'ready' && r.chosen && !r.result && problems.get(r) == null)

  const update = (row: Row, change: Partial<Row>) =>
    setRows((all) => all.map((r) => (r === row ? { ...r, ...change } : r)))
  const selectable = (r: Row) =>
    !r.result && !r.extra && !['unknown', 'unsure'].includes(groups[r.group].status)
  const subsOf = (r: Row) => subs.filter((s) => listing.subtitles[s.index].video === r.file)
  const updateSub = (sub: Sub, change: Partial<Sub>) =>
    setSubs((all) => all.map((s) => (s === sub ? { ...s, ...change } : s)))

  /**
   * Files as another series or movie: the server reads their episodes for it
   * (keeping those chosen here, by number), and they join its group, or a new
   * one. The groups they leave keep their place, emptied.
   */
  const reassign = async (files: number[], choice: TitleChoice) => {
    setPlanning(true)
    setPlanError(null)
    try {
      const moving = rows.filter((r) => files.includes(r.file) && !r.result)
      const planned = await api.planImportAs({
        library_id: library.id,
        ...('item_id' in choice
          ? { item_id: choice.item_id }
          : { provider_id: choice.provider_id }),
        relative_paths: moving.map((r) => listing.files[r.file].relative_path),
      })
      const same = (g: ImportGroup) =>
        (planned.item_id != null && g.item_id === planned.item_id) ||
        (planned.provider_id != null && g.provider_id === planned.provider_id)
      // An emptied group can take it in, so a group changed whole keeps its place.
      const left = new Set(moving.map((r) => r.group))
      let target = groups.findIndex(
        (g, gi) =>
          same(g) || (left.has(gi) && rows.every((r) => r.group !== gi || files.includes(r.file))),
      )
      const next = [...groups]
      if (target < 0) {
        target = next.length
        next.push(planned)
      } else if (!same(next[target])) {
        next[target] = planned
        // The place was another title's, which may have been added already.
        setAdded((all) => {
          const { [target]: _, ...rest } = all
          return rest
        })
      }
      setGroups(next)
      const waiting = (i: number) => listing.files[i].waiting
      setRows((all) =>
        all.map((r) => {
          const k = moving.findIndex((m) => m.file === r.file)
          if (k < 0) {
            return r
          }
          const row = planned.rows.find((x) => x.file === k)
          const episodes = r.handSet
            ? r.episodes.flatMap((e) => planned.episodes.find((x) => x.label === e.label) ?? [])
            : (row?.episodes ?? [])
          const w = waiting(r.file)
          return {
            ...r,
            group: target,
            episodes,
            issue: w
              ? { code: 'waiting', message: `Doesn’t look finished: ${w}` }
              : (row?.issue ?? null),
            chosen: !w,
            replace: null,
          }
        }),
      )
      setSelected(new Set())
      setChoosing(null)
    } catch (e) {
      setPlanError((e as Error).message)
    } finally {
      setPlanning(false)
    }
  }

  /** Selects a row, or with Shift the rows from the last one selected, as shown. */
  const select = (file: number, range: boolean) => {
    const order = groups.flatMap((_, gi) => rows.filter((r) => r.group === gi && shown(r)))
    const at = order.findIndex((r) => r.file === file)
    const from = anchor == null ? -1 : order.findIndex((r) => r.file === anchor)
    const next = new Set(selected)
    if (range && from >= 0 && at >= 0) {
      const [a, b] = from < at ? [from, at] : [at, from]
      for (const r of order.slice(a, b + 1)) {
        if (!r.result) {
          next.add(r.file)
        }
      }
    } else if (next.has(file)) {
      next.delete(file)
    } else {
      next.add(file)
    }
    setSelected(next)
    setAnchor(file)
  }

  /** The ready rows in turn: a new title is added first, then each file imported. */
  const run = async () => {
    const todo = ready
    setFailure(null)
    setProgress({ done: 0, total: todo.length })
    const known = { ...added }
    for (const [n, row] of todo.entries()) {
      const group = groups[row.group]
      const file = listing.files[row.file]
      try {
        let items: number[]
        if (group.status === 'new') {
          if (!known[row.group]) {
            const guess = await api.guessImport(
              library.id,
              { provider_id: group.provider_id ?? '' },
              file.relative_path,
            )
            const ids = new Map<string, number>()
            if (group.kind === 'series') {
              const list = await api.episodes(guess.item_id)
              for (const e of list.entries) {
                const label = e.number ? labelOf(e.number) : null
                if (label) {
                  ids.set(label, e.item_id)
                }
              }
            }
            known[row.group] = { item: guess.item_id, ids }
            setAdded({ ...known })
          }
          const title = known[row.group]
          items =
            group.kind === 'movie'
              ? [title.item]
              : row.episodes.flatMap((e) => title.ids.get(e.label) ?? [])
        } else {
          items =
            group.kind === 'movie'
              ? [group.item_id ?? 0]
              : row.episodes.flatMap((e) => (e.id != null ? [e.id] : []))
        }
        if (items.length === 0) {
          throw new Error('Its episode isn’t in the library')
        }
        const result = await api.importFile({
          path: file.path,
          items,
          mode,
          naming,
          replace: row.replace === 'replace',
          dry_run: false,
          subtitles: subsOf(row)
            .filter((s) => s.chosen)
            .map((s) => {
              const found = listing.subtitles[s.index]
              return {
                path: found.path,
                language: s.language || null,
                forced: s.forced,
                hearing_impaired: found.hearing_impaired,
              }
            }),
          part: group.kind === 'movie' ? (row.part ?? 0) : undefined,
        })
        setRows((all) =>
          all.map((r) => (r.file === row.file ? { ...r, result, error: undefined } : r)),
        )
      } catch (e) {
        const message = (e as Error).message
        setRows((all) => all.map((r) => (r.file === row.file ? { ...r, error: message } : r)))
        if (group.status === 'new' && !known[row.group]) {
          setFailure(`${withYear(group.title, group.year)} couldn’t be added: ${message}`)
        }
      }
      setProgress({ done: n + 1, total: todo.length })
    }
    setProgress(null)
  }

  const languages = listing.languages

  if (listing.files.length === 0) {
    return (
      <p className={styles.muted} role="status">
        No videos here
        {listing.unfinished ? `; ${count(listing.unfinished, 'unfinished file')} skipped` : ''}.
      </p>
    )
  }

  const modeInfo = MODES.find((m) => m.mode === mode) ?? MODES[0]
  const columns = series ? 7 : 5
  return (
    <>
      <div className={sheet.settings}>
        <span>
          <b>{modeInfo.verb}</b> into {library.name} ·{' '}
          {NAMINGS.find((n) => n.naming === naming)?.label.toLowerCase()}
        </span>
        <button
          type="button"
          className={sheet.linkButton}
          aria-expanded={settings}
          onClick={() => setSettings(!settings)}
        >
          {settings ? 'done' : 'change'}
        </button>
      </div>
      {settings && (
        <div className={`${styles.panel} ${sheet.settingsPanel}`}>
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
                    onChange={() => setMode(m.mode)}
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
                    onChange={() => setNaming(n.naming)}
                  />
                  <span className={styles.policyText}>
                    <b>{n.label}</b>
                    {n.note && <span>{n.note}</span>}
                  </span>
                </label>
              ))}
            </div>
          </div>
        </div>
      )}

      {selected.size > 0 && (
        <div role="toolbar" aria-label="Selected files" className={sheet.selection}>
          <b>{count(selected.size, 'file')} selected</b>
          <span className={sheet.spacer} />
          <button
            type="button"
            className={sheet.smallButton}
            disabled={busy}
            onClick={() => {
              setPlanError(null)
              setChoosing({ files: [...selected] })
            }}
          >
            Move to {series ? 'show' : 'movie'}…
          </button>
          <button
            type="button"
            className={sheet.smallButton}
            disabled={busy}
            onClick={() => {
              setRows((all) => all.map((r) => (selected.has(r.file) ? { ...r, chosen: false } : r)))
              setSelected(new Set())
            }}
          >
            Leave out
          </button>
          <button
            type="button"
            className={sheet.smallButton}
            onClick={() => setSelected(new Set())}
          >
            Clear
          </button>
        </div>
      )}

      <div role="toolbar" aria-label="Show" className={sheet.filters}>
        {(
          [
            ['all', 'All', rows.length],
            ['look', 'Needs a look', look.length],
            ['ready', 'Ready', ready.length],
          ] as const
        ).map(([f, label, n]) => (
          <button
            key={f}
            type="button"
            className={sheet.filter}
            aria-pressed={filter === f}
            onClick={() => setFilter(f)}
          >
            {label} <span className={sheet[`count_${f}`]}>{n}</span>
          </button>
        ))}
        <span className={sheet.filterNote}>
          {[
            imported ? `${imported} imported` : null,
            listing.unfinished ? `${count(listing.unfinished, 'unfinished file')} skipped` : null,
            listing.truncated ? 'only the first 1,000 are listed' : null,
          ]
            .filter(Boolean)
            .join(' · ')}
        </span>
      </div>

      <div className={sheet.frame}>
        <table className={sheet.sheet}>
          <colgroup>
            <col className={sheet.colCheck} />
            <col />
            <col className={sheet.colType} />
            {series && <col className={sheet.colEpisode} />}
            {series && <col className={sheet.colTitle} />}
            <col className={sheet.colSize} />
            <col className={sheet.colIssue} />
          </colgroup>
          <thead>
            <tr>
              <th>
                <input
                  type="checkbox"
                  aria-label="Select every file"
                  checked={rows.some(selectable) && rows.filter(selectable).every((r) => r.chosen)}
                  disabled={busy || !rows.some(selectable)}
                  onChange={(e) =>
                    setRows((all) =>
                      all.map((r) => (selectable(r) ? { ...r, chosen: e.target.checked } : r)),
                    )
                  }
                />
              </th>
              <th>File</th>
              <th>Type</th>
              {series && <th>Episode</th>}
              {series && <th>Title</th>}
              <th className={sheet.right}>Size</th>
              <th>Check</th>
            </tr>
          </thead>
          {groups.map((group, gi) => {
            const mine = rows.filter((r) => r.group === gi)
            const visible = mine.filter(shown)
            if (visible.length === 0) {
              return null
            }
            const pick = mine.filter(selectable)
            const status = STATUS[group.status] ?? STATUS.unknown
            const isNew = group.status === 'new' && !added[gi]
            return (
              <tbody key={gi}>
                <tr className={sheet.groupRow}>
                  <td>
                    <input
                      type="checkbox"
                      aria-label={`Select every file of ${group.title}`}
                      checked={pick.length > 0 && pick.every((r) => r.chosen)}
                      disabled={busy || pick.length === 0}
                      onChange={(e) =>
                        setRows((all) =>
                          all.map((r) =>
                            r.group === gi && selectable(r)
                              ? { ...r, chosen: e.target.checked }
                              : r,
                          ),
                        )
                      }
                    />
                  </td>
                  <td colSpan={columns - 2}>
                    <div className={sheet.groupHead}>
                      <b className={sheet.groupTitle}>{withYear(group.title, group.year)}</b>
                      <span className={`${sheet.tag} ${sheet[status.tone]}`}>
                        {isNew || group.status !== 'new' ? status.text : 'Added'}
                      </span>
                      <span className={sheet.muted}>{count(mine.length, 'file')}</span>
                    </div>
                    {group.folder ? (
                      <div className={sheet.folder}>
                        {group.folder}/{!group.folder_exists && isNew ? ' · new folder' : ''}
                      </div>
                    ) : (
                      group.note && <div className={sheet.note}>{group.note}</div>
                    )}
                  </td>
                  <td className={sheet.right}>
                    {mine.some((r) => !r.result) && (
                      <button
                        type="button"
                        className={sheet.smallButton}
                        disabled={busy}
                        onClick={() => {
                          setPlanError(null)
                          setChoosing({ group: gi })
                        }}
                      >
                        {group.status === 'unknown' || group.status === 'unsure'
                          ? 'Choose'
                          : 'Change'}{' '}
                        {group.kind === 'movie' ? 'movie' : 'show'}…
                      </button>
                    )}
                  </td>
                </tr>
                {visible.map((row) => {
                  const file = listing.files[row.file]
                  const p = problems.get(row)
                  const title = row.episodes.map((e) => e.title).join(' · ')
                  const videoLeftOut = !row.result && (!row.chosen || row.extra)
                  return (
                    <Fragment key={row.file}>
                      <tr
                        className={
                          selected.has(row.file)
                            ? sheet.selectedRow
                            : row.result
                              ? sheet.doneRow
                              : p && row.chosen
                                ? sheet.lookRow
                                : undefined
                        }
                      >
                        <td>
                          <input
                            type="checkbox"
                            aria-label={`Import ${file.relative_path}`}
                            checked={row.chosen && !row.result}
                            disabled={busy || !selectable(row)}
                            onChange={(e) => update(row, { chosen: e.target.checked })}
                          />
                        </td>
                        <td className={sheet.file}>
                          <button
                            type="button"
                            className={sheet.fileButton}
                            title={`${file.path}\nClick to select; Shift-click for a range`}
                            aria-pressed={selected.has(row.file)}
                            disabled={busy || !!row.result}
                            onClick={(e) => select(row.file, e.shiftKey)}
                          >
                            {file.relative_path}
                          </button>
                        </td>
                        <td>
                          <TypeCell
                            row={row}
                            group={group}
                            extra={file.extra}
                            disabled={busy || !!row.result}
                            onPick={(change) =>
                              update(row, {
                                ...change,
                                chosen:
                                  !change.extra &&
                                  !['unknown', 'unsure'].includes(groups[row.group].status),
                              })
                            }
                          />
                        </td>
                        {series && (
                          <td>
                            <EpisodeCell
                              row={row}
                              group={group}
                              disabled={busy || !!row.result || row.extra}
                              onPick={(episodes) =>
                                update(row, { episodes, chosen: true, handSet: true })
                              }
                            />
                          </td>
                        )}
                        {series && (
                          <td className={sheet.muted} title={title}>
                            {title}
                          </td>
                        )}
                        <td className={`${sheet.right} ${sheet.muted}`}>{bytes(file.size)}</td>
                        <td className={sheet.check}>
                          {row.result ? (
                            <span className={sheet.ok} title={row.result.path}>
                              ✓ Imported
                            </span>
                          ) : row.error ? (
                            <span className={sheet.bad}>{row.error}</span>
                          ) : !row.extra &&
                            (p?.code === 'has_file' || (row.issue?.code === 'has_file' && !p)) ? (
                            <select
                              className={sheet.cellSelect}
                              aria-label="It has a file already"
                              value={row.replace ?? ''}
                              disabled={busy}
                              onChange={(e) =>
                                update(row, { replace: (e.target.value || null) as Replace })
                              }
                            >
                              <option value="">Has a file: choose…</option>
                              <option value="replace">Replace its file</option>
                              <option value="keep">Keep both</option>
                            </select>
                          ) : p ? (
                            <span className={sheet.warn} title={p.message}>
                              {p.message}
                            </span>
                          ) : row.extra ? (
                            <span
                              className={sheet.muted}
                              title="The library doesn’t keep extras yet. If it’s the episode or movie, change its type."
                            >
                              Left out: an extra
                            </span>
                          ) : !row.chosen ? (
                            <span className={sheet.muted}>Not imported</span>
                          ) : null}
                        </td>
                      </tr>
                      {subsOf(row).map((sub) => {
                        const found = listing.subtitles[sub.index]
                        const brought = row.result != null && sub.chosen
                        return (
                          <tr key={`sub${sub.index}`} className={sheet.subRow}>
                            <td>
                              <input
                                type="checkbox"
                                aria-label={`Import ${found.relative_path}`}
                                checked={sub.chosen}
                                disabled={busy || !!row.result || videoLeftOut}
                                onChange={(e) => updateSub(sub, { chosen: e.target.checked })}
                              />
                            </td>
                            <td className={sheet.file} title={found.path}>
                              <span className={sheet.subName}>{found.relative_path}</span>
                            </td>
                            <td className={sheet.muted}>Subtitle</td>
                            {series && <td colSpan={2} />}
                            <td className={`${sheet.right} ${sheet.muted}`}>{bytes(found.size)}</td>
                            <td className={sheet.check}>
                              {row.result ? (
                                brought ? (
                                  <span className={sheet.ok}>✓ With its video</span>
                                ) : (
                                  <span className={sheet.muted}>Not imported</span>
                                )
                              ) : (
                                <span className={sheet.subControls}>
                                  <select
                                    className={sheet.cellSelect}
                                    aria-label={`Language of ${found.relative_path}`}
                                    value={sub.language}
                                    disabled={busy || !sub.chosen || videoLeftOut}
                                    onChange={(e) => updateSub(sub, { language: e.target.value })}
                                  >
                                    <option value="">No language</option>
                                    {sub.language &&
                                      !languages.some((l) => l.code === sub.language) && (
                                        <option value={sub.language}>{sub.language}</option>
                                      )}
                                    {languages.map((l) => (
                                      <option key={l.code} value={l.code}>
                                        {l.name}
                                      </option>
                                    ))}
                                  </select>
                                  <label className={sheet.forced}>
                                    <input
                                      type="checkbox"
                                      checked={sub.forced}
                                      disabled={busy || !sub.chosen || videoLeftOut}
                                      onChange={(e) => updateSub(sub, { forced: e.target.checked })}
                                    />
                                    Forced
                                  </label>
                                </span>
                              )}
                            </td>
                          </tr>
                        )
                      })}
                    </Fragment>
                  )
                })}
              </tbody>
            )
          })}
          {filter === 'all' && strays.length > 0 && (
            <tbody>
              <tr className={sheet.groupRow}>
                <td />
                <td colSpan={columns - 1}>
                  <div className={sheet.groupHead}>
                    <b className={sheet.groupTitle}>Subtitles without a video</b>
                    <span className={sheet.muted}>{count(strays.length, 'file')}</span>
                  </div>
                  <div className={sheet.note}>
                    Their names don’t say which video they belong to, so they aren’t imported.
                  </div>
                </td>
              </tr>
              {strays.map((sub) => {
                const found = listing.subtitles[sub.index]
                return (
                  <tr key={`sub${sub.index}`} className={sheet.subRow}>
                    <td />
                    <td className={sheet.file} title={found.path}>
                      {found.relative_path}
                    </td>
                    <td className={sheet.muted}>Subtitle</td>
                    {series && <td colSpan={2} />}
                    <td className={`${sheet.right} ${sheet.muted}`}>{bytes(found.size)}</td>
                    <td className={sheet.muted}>Not imported</td>
                  </tr>
                )
              })}
            </tbody>
          )}
        </table>
      </div>

      <div className={sheet.bar}>
        <span className={sheet.barText}>
          <b>{count(ready.length, 'file')} ready</b>
          {look.length > 0 && (
            <>
              {' · '}
              <span className={sheet.warn}>{look.length} need a look</span> and stay here after the
              import
            </>
          )}
          {failure && <span className={sheet.bad}> · {failure}</span>}
        </span>
        <button
          type="button"
          className={`${styles.button} ${styles.primary}`}
          disabled={busy || ready.length === 0}
          onClick={run}
        >
          {progress
            ? `Importing… ${progress.done} of ${progress.total}`
            : `Import ${count(ready.length, 'ready file')}`}
        </button>
      </div>

      {choosing && (
        <ChooseTitle
          choosing={choosing}
          library={library}
          groups={groups}
          rows={rows}
          listing={listing}
          busy={planning}
          error={planError}
          onChoose={(files, choice) => reassign(files, choice)}
          onClose={() => setChoosing(null)}
        />
      )}
    </>
  )
}

/** The title dialog for a group or the selected files, started from what their names say. */
function ChooseTitle({
  choosing,
  library,
  groups,
  rows,
  listing,
  busy,
  error,
  onChoose,
  onClose,
}: {
  choosing: Choosing
  library: Library
  groups: ImportGroup[]
  rows: Row[]
  listing: ImportListing
  busy: boolean
  error: string | null
  onChoose: (files: number[], choice: TitleChoice) => void
  onClose: () => void
}) {
  const files =
    'group' in choosing
      ? rows.filter((r) => r.group === choosing.group && !r.result).map((r) => r.file)
      : choosing.files
  const first = rows.find((r) => r.file === files[0])
  const group = 'group' in choosing ? groups[choosing.group] : first ? groups[first.group] : null
  const hints = listing.files[files[0]]?.hints
  const unknown = group?.status === 'unknown' || group?.status === 'unsure'
  const what = library.kind === 'movies' ? 'movie' : 'series'
  return (
    <TitleDialog
      library={library}
      heading={`Which ${what} ${files.length === 1 ? 'is this file' : `are these ${files.length} files`}?`}
      initial={unknown || !group ? (hints?.title ?? '') : group.title}
      year={unknown || !group ? hints?.year : group.year}
      candidates={group?.candidates ?? []}
      busy={busy}
      error={error}
      onChoose={(choice) => onChoose(files, choice)}
      onClose={onClose}
    />
  )
}

/**
 * The import tool: pick a folder, and its videos are checked straight away and
 * shown as a sheet, grouped by series or movie, with where each goes and what
 * needs a look. Importing brings in the ready rows; the rest stay.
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
          action={busy ? 'Checking…' : 'Check'}
          busy={busy}
          onChange={setPath}
          onSubmit={look}
        />
        {listing.error && (
          <p className={styles.error} role="alert">
            {listing.error.message}
          </p>
        )}
      </section>
      {listing.loading && <p className={styles.muted}>Checking the videos…</p>}
      {listing.data && !listing.loading && !listing.error && (
        <Sheet key={looking?.n} library={library} listing={listing.data} />
      )}
    </ManageFrame>
  )
}
