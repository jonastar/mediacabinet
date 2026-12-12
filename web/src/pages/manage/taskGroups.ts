/** Each kind of task, by name. */
export const TASK_KINDS: Record<string, string> = {
  scan: 'Scan',
  metadata_refresh: 'Metadata refresh',
  thumbnails: 'Thumbnails',
  trickplay: 'Preview frames',
  index: 'Video index',
  artwork: 'Artwork downloads',
  inbox: 'Inbox imports',
  transcode_benchmark: 'Transcoding test',
}

/** What a running task is doing, for a status line. */
export const TASK_DOING: Record<string, string> = {
  scan: 'Scanning',
  metadata_refresh: 'Refreshing metadata',
  thumbnails: 'Making thumbnails',
  trickplay: 'Making preview frames',
  index: 'Indexing video',
  artwork: 'Downloading artwork',
  inbox: 'Importing',
  transcode_benchmark: 'Testing transcoding',
}

/** What grouping needs of a task; structural, so tests run without the API client. */
interface Task {
  kind: string
  trigger: string
  state: string
  requested_at: number
  error?: string | null
  root_path?: string | null
  library_name?: string | null
  root_id?: number | null
  library_id?: number | null
}

/** What a task worked on: a folder, a library, or the whole server. */
export function taskScope(t: Task): string {
  if (t.root_id == null && t.library_id == null) {
    return 'Server'
  }
  return t.root_path ?? t.library_name ?? 'Removed'
}

/** Tasks asked for this close together, in seconds, count as one go. */
const TOGETHER = 60

/** Runs of one kind, asked for the same way at about the same time, newest first. */
export function groupTasks<T extends Task>(tasks: T[]): T[][] {
  const groups: T[][] = []
  for (const t of tasks) {
    const group = groups.find(
      (g) =>
        g[0].kind === t.kind &&
        g[0].trigger === t.trigger &&
        // From the group's newest, so a chain of runs doesn't add up.
        Math.abs(g[0].requested_at - t.requested_at) <= TOGETHER,
    )
    if (group) {
      group.push(t)
    } else {
      groups.push([t])
    }
  }
  return groups
}

/** What a group as a whole came to: its worst. */
export function worst<T extends Task>(group: T[]): T {
  const rank = (t: Task) =>
    t.state === 'failed' ? 3 : t.error ? 2 : t.state === 'cancelled' ? 1 : 0
  return group.reduce((a, b) => (rank(b) > rank(a) ? b : a))
}

/** `3 folders`, `Shows, Movies · 3 runs`, or the one thing it worked on. */
export function groupScope(group: Task[]): string {
  const scopes = [...new Set(group.map(taskScope))]
  if (scopes.length === 1) {
    return group.length > 1 ? `${scopes[0]} · ${group.length} runs` : scopes[0]
  }
  if (group.every((t) => t.root_path)) {
    const runs = group.length > scopes.length ? ` · ${group.length} runs` : ''
    return `${scopes.length} folders${runs}`
  }
  return `${scopes.join(', ')} · ${group.length} runs`
}
