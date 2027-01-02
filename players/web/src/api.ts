import type { SessionApi } from '@core/session'
import type { components, paths } from '../../../web/src/api/schema.d.ts'

type Schemas = components['schemas']
export type ClientCaps = Schemas['ClientCaps']
export type Home = Schemas['Home']
export type Episode = Schemas['Episode']
export type EpisodeList = Schemas['EpisodeList']
export type SeriesDetail = Schemas['SeriesDetail']
export type PlayPlan = Schemas['PlayPlan']
export type PairingStarted = Schemas['PairingStarted']
export type PairingStatus = Schemas['PairingStatus']
export type ServerInfo = Schemas['ServerInfo']
export type MediaToken = Schemas['MediaToken']
export type Version = Schemas['Version']
export type Library = Schemas['Library']
export type MovieSummary = Schemas['MovieSummary']
export type MovieDetail = Schemas['MovieDetail']
export type SeriesSummary = Schemas['SeriesSummary']
export type FolderPage = Schemas['FolderPage']
export type SearchResults = Schemas['SearchResults']
export type About = Schemas['About']

/** Where the server hosts this app for TV browsers, beside the web UI. */
export const HOSTED_PATH = '/tv-mode/'

/**
 * Opened from the server at `HOSTED_PATH`, not packaged: the server is this page's
 * origin, and the web UI's session cookie signs requests in, so there's nothing
 * to connect or pair.
 */
export const hosted =
  /^https?:$/.test(location.protocol) && location.pathname.indexOf(HOSTED_PATH) === 0

const SERVER_KEY = 'mc-server'
const TOKEN_KEY = 'mc-token'

function read(key: string): string | null {
  try {
    return localStorage.getItem(key)
  } catch {
    return null
  }
}

function write(key: string, value: string | null) {
  try {
    if (value === null) {
      localStorage.removeItem(key)
    } else {
      localStorage.setItem(key, value)
    }
  } catch {
    // Without storage, this just lasts until the app closes.
  }
}

let server = hosted ? location.origin : read(SERVER_KEY)
let token = hosted ? null : read(TOKEN_KEY)
let media: MediaToken | null = null
let onSignedOut = () => {}

export const session = {
  server: () => server,
  token: () => token,
  setServer(address: string | null) {
    server = address
    write(SERVER_KEY, address)
  },
  setToken(value: string | null) {
    token = value
    media = null
    write(TOKEN_KEY, value)
  },
  /** Called when the server no longer accepts the token. */
  listen(handler: () => void) {
    onSignedOut = handler
  },
}

export class ApiError extends Error {
  status: number
  constructor(status: number, message: string) {
    super(message)
    this.status = status
  }
}

/** `tv.local:8420` as `http://tv.local:8420`, without a trailing slash. */
export function normaliseAddress(typed: string): string {
  const trimmed = typed.trim().replace(/\/+$/, '')
  return /^https?:\/\//i.test(trimmed) ? trimmed : `http://${trimmed}`
}

async function send(method: string, path: string, body?: unknown, base = server) {
  const headers: Record<string, string> = {}
  if (body !== undefined) {
    headers['content-type'] = 'application/json'
  }
  const auth = authorization()
  if (auth) {
    headers.authorization = auth
  }
  const res = await fetch(`${base}${path}`, {
    method,
    headers,
    body: body === undefined ? undefined : JSON.stringify(body),
  })
  // Not for a token that has been forgotten or replaced meanwhile.
  if (res.status === 401 && (token || hosted) && auth === authorization()) {
    session.setToken(null)
    onSignedOut()
  }
  if (!res.ok) {
    const detail = await res.json().catch(() => null)
    throw new ApiError(res.status, detail?.error ?? `${method} ${path}: ${res.status}`)
  }
  return res
}

type Method = 'get' | 'post' | 'put' | 'delete'
/** The methods a path has: the schema marks the others as `never`. */
type MethodOf<P extends keyof paths> = {
  [M in Method]: [NonNullable<paths[P][M]>] extends [never] ? never : M
}[Method]
type Json<T> = { content: { 'application/json': T } }

/** What an operation in the generated schema takes and gives back. */
type PathArgs<Op> = Op extends { parameters: { path: infer Params } } ? { path: Params } : unknown
type QueryArgs<Op> = Op extends { parameters: { query?: infer Query } }
  ? [Query] extends [undefined]
    ? unknown
    : { query?: Query }
  : unknown
type BodyArgs<Op> = Op extends { requestBody: Json<infer Body> } ? { body: Body } : unknown
type Result<Op> = Op extends { responses: { 200: Json<infer Body> } } ? Body : void
type Args<Op> = PathArgs<Op> & QueryArgs<Op> & BodyArgs<Op> & { base?: string }

/** `?a=1&b=two`, leaving out what's null; no `URLSearchParams`, which old TVs lack. */
function queryString(query: Record<string, unknown> | undefined): string {
  const pairs: string[] = []
  for (const name in query) {
    const value = query[name]
    if (value != null) {
      pairs.push(`${encodeURIComponent(name)}=${encodeURIComponent(String(value))}`)
    }
  }
  return pairs.length ? `?${pairs.join('&')}` : ''
}

/**
 * Calls the API, with the path, parameters, body and result all checked against
 * the generated schema. Compiles away to a plain request.
 */
async function call<P extends keyof paths, M extends MethodOf<P>>(
  method: M,
  path: P,
  ...[args]: Record<string, never> extends Args<paths[P][M]>
    ? [args?: Args<paths[P][M]>]
    : [args: Args<paths[P][M]>]
): Promise<Result<paths[P][M]>> {
  const {
    path: params,
    query,
    body,
    base,
  } = (args ?? {}) as {
    path?: Record<string, unknown>
    query?: Record<string, unknown>
    body?: unknown
    base?: string
  }
  const url =
    (path as string).replace(/\{(\w+)\}/g, (_, name: string) => String(params?.[name])) +
    queryString(query)
  const res = await send(method.toUpperCase(), url, body, base)
  return (res.status === 204 ? undefined : res.json()) as Promise<Result<paths[P][M]>>
}

export const api = {
  serverInfo: (address: string) => call('get', '/api/server-info', { base: address }),
  startPairing: (deviceName: string) =>
    call('post', '/api/auth/pair', { body: { device_name: deviceName } }),
  pollPairing: (secret: string) => call('post', '/api/auth/pair/poll', { body: { secret } }),
  /** Signs in as a new guest, on a server that lets guests in. */
  guest: (deviceName: string) =>
    call('post', '/api/auth/device/guest', { body: { device_name: deviceName } }),
  home: () => call('get', '/api/home'),
  series: (seriesId: number) => call('get', '/api/series/{id}', { path: { id: seriesId } }),
  episodes: (seriesId: number) =>
    call('get', '/api/series/{id}/episodes', { path: { id: seriesId } }),
  versions: (itemId: number) => call('get', '/api/items/{id}/versions', { path: { id: itemId } }),
  libraries: () => call('get', '/api/libraries'),
  movies: (library: number) => call('get', '/api/movies', { query: { library } }),
  shows: (library: number) => call('get', '/api/series', { query: { library } }),
  /** A folder of a folder library; `''` is its top. */
  browse: (library: number, path: string) =>
    call('get', '/api/libraries/{id}/browse', { path: { id: library }, query: { path } }),
  movie: (id: number) => call('get', '/api/movies/{id}', { path: { id } }),
  /** Cast, crew, ratings and tagline. */
  about: (id: number) => call('get', '/api/items/{id}/about', { path: { id } }),
  search: (q: string) => call('get', '/api/search', { query: { q } }),
  /** Marks a movie or episode watched or not. */
  setPlayed: (id: number, played: boolean) =>
    call('put', '/api/items/{id}/played', { path: { id }, body: { played } }),
  /** Ends this TV's session, so it leaves Account → Devices. */
  signOut: () => call('post', '/api/auth/logout'),
  /** Subtitles as WebVTT, from the URL in a play plan. */
  subtitles: (url: string) => send('GET', url).then((res) => res.text()),
}

/** The bearer header for what can send one; hosted, the cookie goes instead. */
export function authorization(): string | null {
  return token ? `Bearer ${token}` : null
}

/** A media token that's still good for a while; for what can't send a header. */
export async function mediaToken(): Promise<string> {
  const hourFromNow = Date.now() / 1000 + 3600
  if (!media || media.expires_at < hourFromNow) {
    media = await call('post', '/api/me/media-token')
  }
  return media.token
}

/** A server URL for an `<img>` or `<video>`, with the media token in it. */
export function mediaUrl(path: string, withToken: string): string {
  const separator = path.indexOf('?') >= 0 ? '&' : '?'
  return `${server}${path}${separator}media_token=${withToken}`
}

/** An item's artwork of one kind (`poster`, `backdrop`, `still`), for an `<img>`. */
export function artworkUrl(itemId: number, kind: string, withToken: string): string {
  return mediaUrl(`/api/artwork/${itemId}/${kind}`, withToken)
}

export const sessionApi: SessionApi = {
  play: (itemId, choice, caps, startSeconds) =>
    call('post', '/api/items/{id}/play', {
      path: { id: itemId },
      body: { ...choice, caps, start_seconds: startSeconds },
    }),
  replan: (sessionId, choice, caps, startSeconds) =>
    call('put', '/api/sessions/{id}/plan', {
      path: { id: sessionId },
      body: { ...choice, caps, start_seconds: startSeconds },
    }),
  saveTracks: (sessionId, picked) =>
    call('put', '/api/sessions/{id}/tracks', { path: { id: sessionId }, body: picked }),
  saveSubtitleDelay: (delay) => call('put', '/api/me/subtitle-delay', { body: delay }),
  stop: (sessionId) => call('delete', '/api/sessions/{id}', { path: { id: sessionId } }),
  progress: (sessionId, position, duration, state) =>
    call('put', '/api/sessions/{id}/progress', {
      path: { id: sessionId },
      body: { position_seconds: position, duration_seconds: duration, state },
    }),
}
