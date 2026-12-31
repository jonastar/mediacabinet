import { useEffect, useRef, useSyncExternalStore } from 'react'

/**
 * One shared connection to the server's event stream (`/api/events`, SSE).
 * Components subscribe to event types and reload their data when they arrive,
 * instead of polling. The browser reconnects by itself, resuming with
 * Last-Event-ID, so nothing is missed. When it gives up, `connect` starts over
 * and everything reloads, since what happened in between isn't known.
 */
type Listener = (type: string) => void

const listeners = new Set<Listener>()
let source: EventSource | null = null
/** Whether events may have been missed since the last connection. */
let missed = false

/** Whether the stream is up: `lost` after it drops, while the browser tries again. */
export type Connection = 'connecting' | 'open' | 'lost'
let connection: Connection = 'connecting'
const connectionListeners = new Set<() => void>()

function setConnection(next: Connection) {
  if (next !== connection) {
    connection = next
    for (const l of connectionListeners) {
      l()
    }
  }
}

/** Every event type the server emits (crates/core/src/events.rs). */
const EVENT_TYPES = [
  'acquisition.changed',
  'activity.added',
  'feedback.changed',
  'file.added',
  'file.changed',
  'file.ignored',
  'file.missing',
  'file.moved',
  'file.removed',
  'file.restored',
  'file.upgraded',
  'flag.created',
  'flag.dismissed',
  'flag.reported',
  'flag.resolved',
  'item.added',
  'item.edited',
  'item.refreshed',
  'item.unwanted',
  'item.wanted',
  'libraries.reordered',
  'library.added',
  'library.removed',
  'link.changed',
  'link.created',
  'link.removed',
  'match.needs_review',
  'request.commented',
  'request.created',
  'request.decided',
  'request.voted',
  'request.withdrawn',
  'root.added',
  'root.changed',
  'root.removed',
  'scan.finished',
  'series.moved',
  'series.refreshed',
  'server.changed',
  'update.available',
]

/** How long to wait before starting over when the browser has stopped trying. */
const RECONNECT_MS = 5000

function connect() {
  if (source || typeof EventSource === 'undefined') {
    return
  }
  const events = new EventSource('/api/events')
  source = events
  events.onopen = () => {
    setConnection('open')
    if (missed) {
      missed = false
      EVENT_TYPES.forEach(dispatch)
    }
  }
  events.onerror = () => {
    setConnection('lost')
    // The browser only retries by itself after a dropped connection. After an
    // error response (signed out, a proxy's 502) it gives up, so start over
    // while anything still listens.
    if (events.readyState === EventSource.CLOSED) {
      source = null
      missed = true
      window.setTimeout(() => {
        if (listeners.size > 0 || connectionListeners.size > 0) {
          connect()
        }
      }, RECONNECT_MS)
    }
  }
  // The stream sends named events (`event: file.added`); each name needs its own listener.
  for (const type of EVENT_TYPES) {
    events.addEventListener(type, () => dispatch(type))
  }
}

function dispatch(type: string) {
  for (const l of listeners) {
    l(type)
  }
}

/** The state of the connection to the server, for showing whether it's reachable. */
export function useLiveConnection(): Connection {
  useEffect(connect, [])
  return useSyncExternalStore(
    (onChange) => {
      connectionListeners.add(onChange)
      return () => connectionListeners.delete(onChange)
    },
    () => connection,
  )
}

/** The longest a call is put off while events keep coming, such as progress of many downloads. */
const MAX_WAIT_MS = 2000

/**
 * Calls `onEvent` (debounced) whenever an event of one of `types` arrives, until
 * the returned function is called. For use outside components; they use `useLiveEvents`.
 */
export function onLiveEvents(types: string[], onEvent: () => void, delayMs = 400): () => void {
  connect()
  const wanted = new Set(types)
  let timer: number | undefined
  /** When the first event came that `onEvent` hasn't been called for. */
  let since: number | null = null
  const listener: Listener = (type) => {
    if (wanted.has(type) || wanted.has('*')) {
      const now = Date.now()
      since ??= now
      window.clearTimeout(timer)
      timer = window.setTimeout(
        () => {
          since = null
          onEvent()
        },
        Math.max(0, Math.min(delayMs, since + MAX_WAIT_MS - now)),
      )
    }
  }
  listeners.add(listener)
  return () => {
    listeners.delete(listener)
    window.clearTimeout(timer)
  }
}

/** Calls `onEvent` (debounced) whenever an event of one of `types` arrives. */
export function useLiveEvents(types: string[], onEvent: () => void, delayMs = 400) {
  const callback = useRef(onEvent)
  useEffect(() => {
    callback.current = onEvent
  })
  const key = types.join(',')
  useEffect(() => onLiveEvents(key.split(','), () => callback.current(), delayMs), [key, delayMs])
}
