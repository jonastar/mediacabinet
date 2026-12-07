import type { Library, LibraryKind, RefreshProgress, Root, ScanProgress } from '../../api/client'
import { ago, dayTimeLabel, time } from '../../lib/format'
import { LOCALE } from '../../core/locale'

/** A root's two states. Nothing is ever written on its own: only when asked. */
export const ACCESS = [
  {
    readOnly: false,
    label: 'Writable',
    note: 'Turn on library organisation for this folder (recommended).',
  },
  {
    readOnly: true,
    label: 'Read-only',
    note: 'Turn off library organisation for this folder. Media Cabinet never writes here.',
  },
]

export const count = (n: number, noun: string, plural = `${noun}s`) =>
  `${n.toLocaleString(LOCALE)} ${n === 1 ? noun : plural}`

/** `Title (2004)`, or the title alone when the year isn't known. */
export const withYear = (title: string, year?: number | null) =>
  year ? `${title} (${year})` : title

/** The colour of a status line. */
export type StatusTone = 'ok' | 'busy' | 'bad' | 'idle'

function since(seconds: number) {
  return Date.now() / 1000 - seconds < 86400 ? time(seconds) : dayTimeLabel(seconds)
}

const ofTotal = (s: ScanProgress | RefreshProgress) =>
  `${s.done.toLocaleString(LOCALE)} of ${s.total.toLocaleString(LOCALE)}`

function scanStep(s: ScanProgress) {
  switch (s.phase) {
    case 'walking':
      return s.done > 0
        ? `Looking for files · ${count(s.done, 'video')} found`
        : 'Looking for files…'
    case 'hashing':
      return s.total > 0 ? `Fingerprinting new files · ${ofTotal(s)}` : 'Fingerprinting new files…'
    case 'probing':
      return s.total > 0 ? `Reading streams · ${ofTotal(s)}` : 'Reading streams…'
    case 'matching':
      return s.total > 0 ? `Matching folders · ${ofTotal(s)}` : 'Matching folders…'
  }
}

/** One line on how the root is doing, and its colour. */
export function rootStatus(r: Root): { text: string; tone: StatusTone } {
  const files = r.files
  if (r.scanning) {
    const s = r.scanning
    const step = scanStep(s)
    return { text: s.queued_again ? `${step} · another scan queued` : step, tone: 'busy' }
  }
  if (!r.online) {
    const when = r.offline_since ? ` since ${since(r.offline_since)}` : ''
    const known = files.present + files.missing
    return { text: `Offline${when} · ${count(known, 'file')} kept, nothing removed`, tone: 'bad' }
  }
  const last = r.last_scan
  if (last?.state === 'failed') {
    return { text: `Last scan failed · ${last.error ?? 'unknown error'}`, tone: 'bad' }
  }
  if (!last) {
    return {
      text: files.present
        ? `Online · ${count(files.present, 'file')} · never scanned`
        : 'Online · not scanned yet',
      tone: 'idle',
    }
  }
  const missing = files.missing ? ` · ${count(files.missing, 'file')} missing` : ''
  const scanned = last.finished_at ? ` · scanned ${ago(last.finished_at)}` : ''
  return { text: `Online · ${count(files.present, 'file')}${missing}${scanned}`, tone: 'ok' }
}

/** One line on the library's last or running metadata refresh, and its colour. */
export function refreshStatus(library: Library): { text: string; tone: StatusTone } {
  const r = library.refreshing
  if (r) {
    const step = r.total > 0 ? `Refreshing · ${ofTotal(r)}` : 'Refreshing…'
    return { text: r.queued_again ? `${step} · another refresh queued` : step, tone: 'busy' }
  }
  const last = library.last_refresh
  if (!last) {
    return { text: 'Refreshed on the schedule only', tone: 'idle' }
  }
  if (last.state === 'failed') {
    return { text: `Last refresh failed · ${last.error ?? 'unknown error'}`, tone: 'bad' }
  }
  const when = last.finished_at ? ` ${ago(last.finished_at)}` : ''
  if (last.error) {
    return { text: `Refreshed${when} · ${last.error}`, tone: 'bad' }
  }
  const n = Number((last.report as { refreshed?: number } | null)?.refreshed ?? 0)
  return { text: `Refreshed ${count(n, 'title')}${when}`, tone: 'ok' }
}

export const filesOf = (library: Library) => library.roots.reduce((n, r) => n + r.files.present, 0)

export const kindLabel = (library: Library) =>
  ({ movies: 'Movies', tv: 'TV shows', folders: 'Plain folders' })[library.kind as LibraryKind]

/** When any of its folders was last scanned; 0 when none was. */
export const lastScan = (library: Library) =>
  library.roots.reduce((t, r) => Math.max(t, r.last_scan?.finished_at ?? 0), 0)

/** What a library holds, in a line. */
export function librarySummary(library: Library) {
  const parts = [
    kindLabel(library),
    count(library.roots.length, 'folder'),
    count(filesOf(library), 'file'),
  ]
  const scanned = lastScan(library)
  if (scanned) {
    parts.push(`scanned ${ago(scanned)}`)
  }
  return parts.join(' · ')
}

/** How a library's folders are doing together, in a word or two. */
export function libraryStatus(library: Library): { text: string; tone: StatusTone } {
  const roots = library.roots
  if (roots.length === 0) {
    return { text: 'No folders', tone: 'idle' }
  }
  const offline = roots.filter((r) => !r.online).length
  if (offline > 0) {
    return { text: offline === roots.length ? 'Offline' : `${offline} offline`, tone: 'bad' }
  }
  if (roots.some((r) => r.scanning)) {
    return { text: 'Scanning…', tone: 'busy' }
  }
  if (library.refreshing) {
    return { text: 'Refreshing…', tone: 'busy' }
  }
  if (roots.some((r) => r.last_scan?.state === 'failed')) {
    return { text: 'Last scan failed', tone: 'bad' }
  }
  return { text: 'Online', tone: 'ok' }
}

/** Where a folder's layout comes from, as its row says it. */
export function namingSource(root: Root) {
  if (root.read_only) {
    return 'never renamed'
  }
  return root.inherits_top && root.inherits_file ? 'library naming' : 'own naming'
}
