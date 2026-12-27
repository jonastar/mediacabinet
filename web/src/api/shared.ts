import { useSyncExternalStore } from 'react'
import { onLiveEvents } from '../lib/live'
import { api } from './client'
import type { ApiState } from './useApi'

interface Snapshot<T> {
  data: T | null
  error: Error | null
}

const EMPTY = { data: null, error: null }

/** Every shared value, for clearing them all on sign-out. */
const all: { clear(): void }[] = []

/**
 * Data that most pages need, such as the list of libraries: fetched once and
 * shared by every component that uses it, instead of each fetching its own copy.
 * It's fetched again when one of `events` arrives; with nothing on screen using
 * it then, it's only marked out of date and fetched when next used.
 */
class Shared<T> {
  private snapshot: Snapshot<T> = EMPTY
  private stale = true
  private pending: Promise<void> | null = null
  /** Counts requests; only the latest one's answer is kept. */
  private latest = 0
  private readonly listeners = new Set<() => void>()
  private stopWatching: (() => void) | null = null

  private readonly load: () => Promise<T>
  private readonly events: string[]

  constructor(load: () => Promise<T>, events: string[]) {
    this.load = load
    this.events = events
    all.push(this)
  }

  subscribe = (onChange: () => void) => {
    this.listeners.add(onChange)
    if (!this.stopWatching) {
      this.stopWatching = onLiveEvents(this.events, this.changed)
    }
    if (this.stale && !this.pending) {
      this.reload()
    }
    return () => {
      this.listeners.delete(onChange)
    }
  }

  get = () => this.snapshot

  /** Fetches now, even if a request is on its way: something may have changed since it left. */
  reload = (): Promise<void> => {
    const request = ++this.latest
    this.stale = false
    const pending = this.load().then(
      (data) => this.settle(request, { data, error: null }),
      (error: Error) => this.settle(request, { ...this.snapshot, error }),
    )
    this.pending = pending
    return pending
  }

  /** Forgets everything, so the next user doesn't see this one's data. */
  clear() {
    this.latest++
    this.pending = null
    this.stale = true
    this.set(EMPTY)
  }

  private changed = () => {
    if (this.listeners.size > 0) {
      this.reload()
    } else {
      this.stale = true
    }
  }

  private settle(request: number, next: Snapshot<T>) {
    if (request === this.latest) {
      this.pending = null
      this.set(next)
    }
  }

  private set(next: Snapshot<T>) {
    this.snapshot = next
    for (const l of this.listeners) {
      l()
    }
  }
}

function useShared<T>(shared: Shared<T>): ApiState<T> {
  const { data, error } = useSyncExternalStore(shared.subscribe, shared.get)
  return { data, error, loading: data === null && error === null, reload: shared.reload }
}

const libraries = new Shared(api.libraries, [
  'libraries.reordered',
  'library.added',
  'library.removed',
  'root.added',
  'root.changed',
  'root.removed',
  'scan.finished',
])

const serverInfo = new Shared(api.serverInfo, ['server.changed'])

const myFeedback = new Shared(api.myFeedback, ['feedback.changed'])

/** Every library, with its folders. */
export function useLibraryList() {
  return useShared(libraries)
}

/** The server's name and what it shows everyone (`/api/server-info`). */
export function useServerInfo() {
  return useShared(serverInfo)
}

/** What you've sent to the developers of Media Cabinet. */
export function useMyFeedback() {
  return useShared(myFeedback)
}

/** Drops all shared data; called on sign-out. */
export function clearShared() {
  for (const shared of all) {
    shared.clear()
  }
}
