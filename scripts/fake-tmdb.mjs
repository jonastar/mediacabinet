// Stands in for TMDB: invented titles from catalog files, and real ones from
// recorded responses. With `record`, what isn't recorded yet is fetched from TMDB
// with the key the server sends, and kept. The key itself is never kept. Images are
// always drawn here: TMDB's are neither recorded nor fetched.

import { createHash } from 'node:crypto'
import { appendFileSync, existsSync, mkdirSync, readFileSync, renameSync, writeFileSync } from 'node:fs'
import { createServer } from 'node:http'
import { basename, join } from 'node:path'
import { placeholder, placeholderPath } from './placeholder.mjs'

const API = 'https://api.themoviedb.org/3'
const DAY = 86400

/** Lower case words, so "Night.Harbor" finds "Night Harbor". */
function normalize(text) {
  return text
    .toLowerCase()
    .replaceAll('&', ' and ')
    .replace(/[^\p{L}\p{N}]+/gu, ' ')
    .trim()
}

function date(entry) {
  if (entry?.airs_in_days !== undefined) {
    return new Date(Date.now() + entry.airs_in_days * DAY * 1000).toISOString().slice(0, 10)
  }
  const at = (entry?.airs ?? entry?.release)?.at
  // The catalog has the end of the day, which is the next midnight.
  return at === undefined ? null : new Date((at - DAY) * 1000).toISOString().slice(0, 10)
}

const genres = (item) => (item.genres ?? []).map((name, i) => ({ id: i + 1, name }))

function externalIds(item) {
  const ids = Object.fromEntries(item.external_ids ?? [])
  return { imdb_id: ids.imdb ?? null, tvdb_id: ids.tvdb ? Number(ids.tvdb) : null }
}

const art = (item, kind) => item[kind] ?? `invented-${item.id}`

function seriesResult(s) {
  return {
    id: Number(s.id),
    name: s.title,
    original_name: s.original_title ?? s.title,
    first_air_date: date(s) ?? (s.year ? `${s.year}-01-01` : null),
    overview: s.overview ?? null,
    poster_path: art(s, 'poster'),
    backdrop_path: art(s, 'backdrop'),
  }
}

function movieResult(m) {
  return {
    id: Number(m.id),
    title: m.title,
    original_title: m.original_title ?? m.title,
    release_date: date(m) ?? (m.year ? `${m.year}-01-01` : null),
    overview: m.overview ?? null,
    poster_path: art(m, 'poster'),
    backdrop_path: art(m, 'backdrop'),
  }
}

const GROUP_TYPES = { absolute: 2, dvd: 3, story: 5, custom: 4 }
const STATUSES = { continuing: 'Returning Series', ended: 'Ended', cancelled: 'Canceled' }

function seriesDetail(s) {
  return {
    ...seriesResult(s),
    status: STATUSES[s.status] ?? null,
    genres: genres(s),
    seasons: (s.seasons ?? []).map((n) => ({ season_number: n.number })),
    external_ids: externalIds(s),
    episode_groups: {
      results: (s.orderings ?? []).map((o, i) => ({
        id: `${s.id}-${i}`,
        type: GROUP_TYPES[o.kind],
      })),
    },
    aggregate_credits: { cast: [] },
    content_ratings: { results: [] },
  }
}

function seasonDetail(s, number) {
  const season = (s.seasons ?? []).find((n) => n.number === number)
  return (
    season && {
      season_number: number,
      name: season.title ?? null,
      overview: season.overview ?? null,
      poster_path: season.poster ?? null,
      episodes: (s.episodes ?? [])
        .filter((e) => e.season === number)
        .map((e) => ({
          id: Number(e.id),
          name: e.title,
          overview: e.overview ?? null,
          air_date: date(e),
          runtime: e.runtime_minutes ?? null,
          season_number: number,
          episode_number: e.number,
          still_path: art(e, 'still'),
          guest_stars: [],
          crew: [],
        })),
    }
  )
}

function groupDetail(s, index) {
  const ordering = s.orderings?.[index]
  if (!ordering) {
    return undefined
  }
  const parts = Map.groupBy(ordering.entries, (e) => e.season ?? 1)
  return {
    name: ordering.name,
    groups: [...parts].map(([order, entries]) => ({
      order,
      episodes: entries.map((e) => ({ id: Number(e.episode_id), order: e.number - 1 })),
    })),
  }
}

function movieDetail(m) {
  return {
    ...movieResult(m),
    runtime: m.runtime_minutes ?? null,
    imdb_id: externalIds(m).imdb_id,
    genres: genres(m),
    external_ids: externalIds(m),
    credits: { cast: [], crew: [] },
    release_dates: { results: [] },
  }
}

/** The answer for an invented title; for a search, the hits among them. */
function invented(catalog, path, query) {
  const find = (items, id) => items.find((i) => i.id === id)
  const [, what, id, sub, number] = path.split('/')
  if (what === 'search') {
    const items = id === 'tv' ? catalog.series : catalog.movies
    const text = normalize(query.get('query') ?? '')
    const year = Number(query.get('first_air_date_year') ?? query.get('year')) || null
    const hits = items.filter(
      (i) =>
        [i.title, i.original_title].some((t) => t && normalize(t).includes(text)) &&
        (!year || !i.year || i.year === year),
    )
    return { results: hits.map(id === 'tv' ? seriesResult : movieResult) }
  }
  if (what === 'find') {
    const source = query.get('external_source')
    const has = (i) => String(externalIds(i)[source] ?? '') === id
    const tv = catalog.series.filter(has)
    const movies = catalog.movies.filter(has)
    return tv.length + movies.length > 0
      ? { tv_results: tv.map(seriesResult), movie_results: movies.map(movieResult) }
      : undefined
  }
  if (what === 'tv' && id === 'episode_group') {
    const [series, index] = (sub ?? '').split('-')
    const found = find(catalog.series, series)
    return found && groupDetail(found, Number(index))
  }
  if (what === 'tv') {
    const series = find(catalog.series, id)
    return series && (sub === 'season' ? seasonDetail(series, Number(number)) : seriesDetail(series))
  }
  if (what === 'movie') {
    const movie = find(catalog.movies, id)
    return movie && movieDetail(movie)
  }
  return undefined
}

/** Swaps every image in an answer for a placeholder; what has none keeps none. */
function withPlaceholders(value, title) {
  if (Array.isArray(value)) {
    return value.map((v) => withPlaceholders(v, title))
  }
  if (value === null || typeof value !== 'object') {
    return value
  }
  const label = value.name ?? value.title ?? title
  return Object.fromEntries(
    Object.entries(value).map(([key, v]) => {
      const kind = /^([a-z]+)_path$/.exec(key)?.[1]
      return kind && typeof v === 'string'
        ? [key, placeholderPath(kind, label, v)]
        : [key, withPlaceholders(v, label)]
    }),
  )
}

/** The file a response is kept in: readable, unique, and without the key. */
export function recordingName(path, query) {
  const kept = [...query].filter(([k]) => k !== 'api_key').sort()
  const key = path + (kept.length > 0 ? `?${new URLSearchParams(kept)}` : '')
  const readable = key.replace(/[^a-zA-Z0-9]+/g, '_').replace(/^_|_$/g, '')
  const digest = createHash('sha256').update(key).digest('hex').slice(0, 8)
  return `${readable.slice(0, 80)}-${digest}.json`
}

function keep(file, bytes) {
  mkdirSync(join(file, '..'), { recursive: true })
  writeFileSync(`${file}.part`, bytes)
  renameSync(`${file}.part`, file)
}

/**
 * Starts it. `missing` collects what it had no answer for, `failed` what TMDB
 * didn't give when recording.
 */
export async function start({ port, host = '127.0.0.1', catalogs, recordings, log, record = false }) {
  const catalog = { series: [], movies: [] }
  for (const file of catalogs) {
    const { series = [], movies = [] } = JSON.parse(readFileSync(file, 'utf8'))
    catalog.series.push(...series)
    catalog.movies.push(...movies)
  }
  const missing = new Set()
  const failed = new Set()
  let recorded = 0

  async function fetchReal(url, headers = {}, retries = 2) {
    const response = await fetch(url, { headers, signal: AbortSignal.timeout(20000) })
    if (response.ok) {
      return Buffer.from(await response.arrayBuffer())
    }
    if (response.status === 404) {
      return undefined
    }
    if (retries > 0 && (response.status === 429 || response.status >= 500)) {
      await new Promise((r) => setTimeout(r, 2000))
      return fetchReal(url, headers, retries - 1)
    }
    const text = (await response.text()).slice(0, 200).replace(/\s+/g, ' ')
    appendFileSync(log, `TMDB answered ${response.status}: ${text}\n`)
    throw Object.assign(new Error(`TMDB answered ${response.status}`), { status: response.status })
  }

  async function api(path, query, request) {
    const own = invented(catalog, path, query)
    const search = path.startsWith('/search/')
    // An invented title needs no real results beside it.
    if (own && (!search || own.results.length > 0)) {
      return own
    }
    const file = join(recordings, recordingName(path, query))
    if (!existsSync(file) && record) {
      const auth = request.headers.authorization
      const bytes = await fetchReal(`${API}${path}?${query}`, auth ? { authorization: auth } : {})
      if (bytes) {
        keep(file, `${JSON.stringify(JSON.parse(bytes), null, 1)}\n`)
        recorded++
      }
    }
    if (existsSync(file)) {
      return JSON.parse(readFileSync(file, 'utf8'))
    }
    missing.add(`${path}${search ? ` "${query.get('query')}"` : ''}`)
    return search ? own : undefined
  }

  const server = createServer(async (request, response) => {
    const send = (status, type, body) => {
      const asked = new URL(request.url, 'http://localhost')
      asked.searchParams.delete('api_key')
      appendFileSync(log, `${status} ${asked.pathname}${asked.search}\n`)
      response.writeHead(status, { 'content-type': type })
      response.end(body)
    }
    try {
      const url = new URL(request.url, 'http://localhost')
      if (url.pathname.startsWith('/images/')) {
        const bytes = placeholder(basename(url.pathname))
        return bytes ? send(200, 'image/png', bytes) : send(404, 'text/plain', '')
      }
      const path = url.pathname.replace(/^\/3/, '')
      const body = await api(path, url.searchParams, request)
      return send(body ? 200 : 404, 'application/json', JSON.stringify(withPlaceholders(body ?? {}, '')))
    } catch (e) {
      failed.add(`${request.url.split('?')[0]}: ${e.message}`)
      return send(e.status ?? 502, 'application/json', JSON.stringify({ error: e.message }))
    }
  })
  await new Promise((resolve, reject) => {
    server.once('error', reject)
    server.listen(port, host, resolve)
  })
  return {
    missing,
    failed,
    recorded: () => recorded,
    close: () => {
      server.closeAllConnections()
      server.close()
    },
  }
}
