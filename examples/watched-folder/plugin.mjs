#!/usr/bin/env node
// An example Media Cabinet plugin: looks in a folder, and imports the
// videos that match a wanted episode or movie. No dependencies.
// The protocol is in docs/plugins.md.

import { readdirSync, statSync } from 'node:fs'
import { dirname, extname, isAbsolute, join } from 'node:path'

const server = process.env.CABINET_URL?.replace(/\/+$/, '')
const token = process.env.CABINET_PLUGIN_TOKEN
if (!server || !token) {
  console.error('Set CABINET_URL and CABINET_PLUGIN_TOKEN.')
  process.exit(2)
}

const HELLO = {
  protocol: 1,
  name: 'Watched folder',
  version: '0.5.0',
  capabilities: { fetcher: { search: true, cancel: true } },
  settings: [
    {
      key: 'folder',
      type: 'text',
      label: 'Folder',
      help: 'The server must see it at the same path as the plugin.',
    },
    { key: 'auto', type: 'switch', label: 'Import matching files', default: true },
    {
      key: 'mode',
      type: 'choice',
      label: 'How to import',
      default: 'hardlink',
      options: [
        { value: 'hardlink', label: 'Hard link, or copy to another disk' },
        { value: 'copy', label: 'Copy' },
        { value: 'move', label: 'Move' },
      ],
    },
    { key: 'every', type: 'number', label: 'Seconds between checks', default: 30 },
    {
      key: 'mock',
      type: 'switch',
      label: 'Add made-up results to Find',
      help: 'For trying it out: they pretend to download, then fail.',
      default: true,
    },
  ],
}

const VIDEO = new Set(['.mkv', '.mp4', '.m4v', '.avi', '.webm', '.ts'])
/** A file changed this recently may still be on its way in. */
const SETTLE_MS = 10_000

/** What the server says we have: our source and settings. Null while away. */
let state = null
let timer = null
let checking = false
/** Files that failed, so they aren't tried again until they change. */
const failed = new Set()
/** Pretend downloads under way, by item: how to stop each. */
const jobs = new Map()

const log = (...text) => console.log(new Date().toLocaleTimeString(), ...text)

// ── The connection ──────────────────────────────────────────────────────────

/** An error the admin gets to read. The codes are in docs/plugins.md. */
class PluginError extends Error {
  constructor(code, message) {
    super(message)
    this.code = code
  }
}

/** What the server may ask. Without the method, it gets "method not found". */
const methods = {
  'settings.check': ({ settings }) => {
    const errors = {}
    if (settings.folder && !isFolder(settings.folder)) {
      errors.folder = 'There’s no such folder.'
    }
    if (settings.every < 5) {
      errors.every = 'At least 5 seconds.'
    }
    return { errors }
  },

  'fetcher.search': ({ item }) => {
    const results = videos()
      .filter((f) => matches(f.name, item))
      .map((f) => ({
        id: `file:${f.path}`,
        title: f.name,
        size: f.size,
        height: heightIn(f.name),
        note: `In ${dirname(f.path)}`,
      }))
    if (state.settings.mock) {
      results.push(...mockResults(item))
    }
    return { results }
  },

  'fetcher.pick': ({ item, result_id: id }) => {
    if (jobs.has(item.item_id)) {
      // Already on it, perhaps asked twice.
      return {}
    }
    const mock = mockResults(item).find((r) => r.id === id)
    if (mock && state.settings.mock) {
      void pretend(item)
      return {}
    }
    // Looked up again, never taken from the ID: it may have gone since.
    const file = videos().find((f) => `file:${f.path}` === id)
    if (!file) {
      throw new PluginError(1, 'That file is gone. Search again.')
    }
    void importFile(file, item)
    return {}
  },

  'fetcher.cancel': ({ item_id: id }) => {
    const stop = jobs.get(id)
    if (!stop) {
      throw new PluginError(1, 'There’s nothing to cancel.')
    }
    stop()
    return {}
  },
}

function connect(wait = 1000) {
  const url = `${server.replace(/^http/, 'ws')}/api/plugin/connect`
  // Node's own WebSocket takes headers; a browser's doesn't.
  const socket = new WebSocket(url, { headers: { authorization: `Bearer ${token}` } })
  const send = (message) => socket.send(JSON.stringify({ jsonrpc: '2.0', ...message }))

  socket.onopen = () => send({ id: 1, method: 'hello', params: HELLO })

  socket.onmessage = ({ data }) => {
    const message = JSON.parse(data)
    if (message.method === 'plugin.updated') {
      update(message.params)
    } else if (message.method && message.id !== undefined) {
      const method = methods[message.method]
      if (!method) {
        send({ id: message.id, error: { code: -32601, message: 'method not found' } })
        return
      }
      try {
        send({ id: message.id, result: method(message.params) })
      } catch (e) {
        send({ id: message.id, error: { code: e instanceof PluginError ? e.code : -32603, message: e.message } })
      }
    } else if (message.id === 1 && message.error) {
      console.error(`The server refused the plugin: ${message.error.message}`)
      process.exit(1)
    } else if (message.id === 1) {
      wait = 1000
      log('connected')
      update(message.result)
    }
  }

  // Also called when connecting fails.
  socket.onclose = ({ code, reason }) => {
    state = null
    clearTimeout(timer)
    if (code === 4001 || code === 4003) {
      console.error(`Stopped: ${reason}`)
      process.exit(1)
    }
    log(`not connected${reason ? ` (${reason})` : ''}; trying again in ${wait / 1000} s`)
    setTimeout(() => connect(Math.min(wait * 2, 60_000)), wait)
  }
}

function update(next) {
  state = next
  if (!state.settings.folder) {
    log('no folder yet: set one in Manage → Integrations')
  }
  failed.clear()
  clearTimeout(timer)
  timer = setTimeout(check, 0)
}

// ── The work ────────────────────────────────────────────────────────────────

async function api(method, path, body) {
  const response = await fetch(`${server}/api${path}`, {
    method,
    headers: { authorization: `Bearer ${token}`, 'content-type': 'application/json' },
    body: body && JSON.stringify(body),
  })
  const text = await response.text()
  if (!response.ok) {
    let reason = `${response.status}`
    try {
      reason = JSON.parse(text).error
    } catch {
      // Not from Media Cabinet, such as a proxy's error page.
    }
    throw new Error(reason)
  }
  return text ? JSON.parse(text) : null
}

/** Lower case, without accents, and everything but letters and digits as one space. */
const plain = (text) =>
  text
    .normalize('NFKD')
    .replace(/\p{M}/gu, '')
    .toLowerCase()
    .replace(/['’]/g, '')
    .replace(/[^\p{L}\p{N}]+/gu, ' ')
    .trim()

/** Whether a file's name says it's this item. Strict: a wrong import is worse than none. */
function matches(name, item) {
  const file = plain(name)
  if (item.kind === 'movie') {
    const title = plain(item.title)
    const rest = file.slice(title.length)
    const year = rest.match(/^ ((?:19|20)\d\d)\b/)?.[1]
    if (!file.startsWith(title) || !year || item.airs_at == null) {
      return false
    }
    return Math.abs(new Date(item.airs_at * 1000).getUTCFullYear() - year) <= 1
  }
  const { season, number } = item.number ?? {}
  if (season == null || number == null) {
    return false
  }
  // The title, perhaps a year, then S01E02; not S01E02E03 or S01E02-03, which hold two.
  const series = plain(item.series_title)
  const found = file.startsWith(series)
    ? file.slice(series.length).match(/^(?: (?:19|20)\d\d)? s(\d+) ?e(\d+)(?!\d| ?e?\d{1,3}\b)/)
    : null
  return found !== null && Number(found[1]) === season && Number(found[2]) === number
}

/** Absolute, as the server gets paths in it. */
function isFolder(path) {
  return isAbsolute(path) && (statSync(path, { throwIfNoEntry: false })?.isDirectory() ?? false)
}

/** The videos in our folder that have finished arriving. */
function videos() {
  const folder = state.settings.folder
  if (!folder) {
    return []
  }
  let entries = []
  try {
    entries = readdirSync(folder, { recursive: true, withFileTypes: true })
  } catch (e) {
    log(`can't read ${folder}: ${e.message}`)
  }
  const found = []
  for (const entry of entries) {
    if (
      !entry.isFile() ||
      entry.name.startsWith('.') ||
      !VIDEO.has(extname(entry.name).toLowerCase())
    ) {
      continue
    }
    const path = join(entry.parentPath, entry.name)
    try {
      const { mtimeMs, size } = statSync(path)
      if (Date.now() - mtimeMs > SETTLE_MS) {
        found.push({ path, name: entry.name, size, key: `${path} ${mtimeMs}` })
      }
    } catch {
      // Gone since the folder was read.
    }
  }
  return found
}

const heightIn = (name) => Number(name.match(/\b(480|720|1080|2160)p\b/i)?.[1]) || null

// ── Made-up results ─────────────────────────────────────────────────────────

function mockResults(item) {
  const number = item.number
  const pad = (n) => String(n ?? 0).padStart(2, '0')
  const name = item.series_title
    ? `${item.series_title} S${pad(number?.season)}E${pad(number?.number)}`
    : item.title
  // Where a result came from; the server shows it as a link.
  const url = `https://example.com/?q=${encodeURIComponent(name)}`
  return [
    {
      id: 'mock:2160',
      title: `${name} 2160p`,
      size: 18.4e9,
      height: 2160,
      audio_languages: ['en', 'fr'],
      subtitle_languages: ['en', 'fr', 'de', 'es', 'it', 'nl', 'no', 'sv', 'da', 'fi'],
      note: 'Made up · HDR10',
      url,
    },
    {
      id: 'mock:1080',
      title: `${name} 1080p`,
      size: 6.2e9,
      height: 1080,
      audio_languages: ['en'],
      subtitle_languages: ['en', 'no'],
      note: 'Made up',
      url,
    },
    {
      id: 'mock:720',
      title: `${name} 720p`,
      size: 1.9e9,
      height: 720,
      note: 'Made up · languages not known',
      url,
    },
  ]
}

/** Reports like a download would, then fails, as there's nothing to import. */
async function pretend(item) {
  const path = `/items/${item.item_id}/acquisition/${state.source}`
  let stopped = false
  let wake = () => {}
  const pause = (ms) =>
    new Promise((resolve) => {
      wake = resolve
      setTimeout(resolve, ms)
    })
  jobs.set(item.item_id, () => {
    stopped = true
    wake()
  })
  try {
    await api('PUT', path, { state: 'queued' })
    for (let step = 0; step <= 10 && !stopped; step++) {
      await pause(1000)
      if (!stopped) {
        await api('PUT', path, { state: 'active', detail: { progress: step / 10 } })
      }
    }
    if (stopped) {
      await api('DELETE', path)
    } else {
      await api('PUT', path, { state: 'failed', message: 'Made up, so nothing to import' })
    }
  } catch (e) {
    log(`pretending failed: ${e.message}`)
  } finally {
    jobs.delete(item.item_id)
  }
}

// ── Importing ───────────────────────────────────────────────────────────────

async function wanted() {
  const items = []
  for (;;) {
    const page = await api(
      'GET',
      `/wanted?reason=absent&in_progress=false&limit=200&offset=${items.length}`,
    )
    items.push(...page.items)
    if (page.items.length === 0 || items.length >= page.total) {
      return items
    }
  }
}

async function importFile(file, item) {
  const report = (body) => api('PUT', `/items/${item.item_id}/acquisition/${state?.source}`, body)
  const what = item.series_title ? `${item.series_title}: ${item.title}` : item.title
  try {
    await report({ state: 'importing', message: file.name })
    const done = await api('POST', '/imports', {
      path: file.path,
      item: `item:${item.item_id}`,
      mode: state?.settings.mode,
    })
    await report({ state: 'complete' })
    log(`imported ${what} to ${done.path}`)
  } catch (e) {
    failed.add(file.key)
    log(`couldn't import ${file.path}: ${e.message}`)
    await report({ state: 'failed', message: e.message }).catch(() => {})
  }
}

async function check() {
  if (!state || checking) {
    return
  }
  checking = true
  try {
    if (state.settings.folder && state.settings.auto) {
      const files = videos().filter((f) => !failed.has(f.key))
      const items = files.length > 0 ? await wanted() : []
      for (const item of items) {
        const at = files.findIndex((f) => matches(f.name, item))
        if (at >= 0 && state) {
          await importFile(files.splice(at, 1)[0], item)
        }
      }
    }
  } catch (e) {
    log(`checking failed: ${e.message}`)
  } finally {
    checking = false
    if (state) {
      clearTimeout(timer)
      timer = setTimeout(check, state.settings.every * 1000)
    }
  }
}

connect()
