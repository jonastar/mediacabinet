#!/usr/bin/env node
// Runs a throwaway server with test media, accounts and metadata, apart from any
// real one: own ports, own data. See docs/testing.md.
//
//   scripts/test-server.mjs                  run until Ctrl-C
//   scripts/test-server.mjs -- pnpm test     run a command against it, then stop
//
//   --keep      keep the previous run's database and files
//   --record    record missing TMDB responses, with CABINET_TMDB_KEY (or .env)
//   --no-web    don't build the web UI
//
//   CABINET_TEST_PORT   8521; the stand-in for TMDB gets the next one
//   CABINET_TEST_HOST   127.0.0.1; 0.0.0.0 lets phones and TVs reach it

import { spawn, spawnSync } from 'node:child_process'
import { createHash } from 'node:crypto'
import {
  constants,
  cpSync,
  existsSync,
  mkdirSync,
  readFileSync,
  renameSync,
  rmSync,
  writeFileSync,
} from 'node:fs'
import { connect } from 'node:net'
import { constants as os, tmpdir } from 'node:os'
import { dirname, join } from 'node:path'
import { fileURLToPath } from 'node:url'
import { parseEnv } from 'node:util'
import { start as startTmdb } from './fake-tmdb.mjs'

const root = join(dirname(fileURLToPath(import.meta.url)), '..')
const data = join(root, 'data-test')

const args = process.argv.slice(2)
const split = args.indexOf('--')
const flags = split < 0 ? args : args.slice(0, split)
const command = split < 0 ? [] : args.slice(split + 1)
const unknown = flags.filter((f) => !['--keep', '--record', '--no-web'].includes(f))
if (unknown.length > 0 || (split >= 0 && command.length === 0)) {
  console.error('usage: test-server.mjs [--keep] [--record] [--no-web] [-- command...]')
  process.exit(2)
}
const keep = flags.includes('--keep')
const record = flags.includes('--record')

const port = Number(process.env.CABINET_TEST_PORT ?? 8521)
// Each port has its own, so that runs side by side don't clear each other's.
const run = join(data, port === 8521 ? 'run' : `run-${port}`)
const host = process.env.CABINET_TEST_HOST ?? '127.0.0.1'
const url = `http://127.0.0.1:${port}`
const { users } = JSON.parse(readFileSync(join(root, 'testing/settings.json'), 'utf8'))
const admin = users.find((u) => u.admin)

const step = (text) => console.log(`test-server: ${text}`)

/** Cleaned up in reverse, however this ends. */
const closing = []
let closed
function close() {
  closed ??= (async () => {
    for (const end of closing.reverse()) {
      await end()
    }
  })()
  return closed
}
for (const signal of ['SIGINT', 'SIGTERM']) {
  process.on(signal, async () => {
    await close()
    // As a shell reports it: 128 and the signal's number.
    process.exit(128 + os.signals[signal])
  })
}

function sh(program, programArgs, options = {}) {
  const done = spawnSync(program, programArgs, { cwd: root, stdio: 'inherit', ...options })
  if (done.status !== 0) {
    throw new Error(`${program} ${programArgs.join(' ')} failed`)
  }
}

/** Whether something answers on a port here. */
function taken(number) {
  return new Promise((resolve) => {
    const socket = connect(number, '127.0.0.1')
    socket.once('connect', () => {
      socket.destroy()
      resolve(true)
    })
    socket.once('error', () => resolve(false))
  })
}

/** Makes a script's media once, and again only when the script changes. */
function media(name, script) {
  const dir = join(data, 'media', name)
  const stamp = join(data, 'media', `${name}.stamp`)
  const hash = createHash('sha256').update(readFileSync(join(root, script))).digest('hex')
  if (existsSync(dir) && existsSync(stamp) && readFileSync(stamp, 'utf8') === hash) {
    return dir
  }
  step(`generating ${name} (once)`)
  const part = `${dir}.part`
  rmSync(part, { recursive: true, force: true })
  mkdirSync(dirname(dir), { recursive: true })
  sh(join(root, script), [part])
  rmSync(dir, { recursive: true, force: true })
  renameSync(part, dir)
  writeFileSync(stamp, hash)
  return dir
}

async function until(what, seconds, check) {
  const end = Date.now() + seconds * 1000
  while (Date.now() < end) {
    const value = await check()
    if (value) {
      return value
    }
    await new Promise((r) => setTimeout(r, 250))
  }
  throw new Error(`${what} took over ${seconds} seconds`)
}

async function main() {
  // Before anything is removed: another run may be using it.
  for (const p of [port, port + 1]) {
    if (await taken(p)) {
      throw new Error(`port ${p} is in use; set CABINET_TEST_PORT to another`)
    }
  }
  const mediaDir = media('media', 'scripts/make-fixtures.sh')
  const playbackDir = media('playback', 'scripts/make-playback-media.sh')

  if (!flags.includes('--no-web')) {
    step('building the web UI')
    sh('pnpm', ['install', '--frozen-lockfile', '--silent'], { cwd: join(root, 'web') })
    sh('pnpm', ['build', '--logLevel', 'warn'], { cwd: join(root, 'web') })
  }
  step('building the server')
  sh('cargo', ['build', '-q', '-p', 'media-cabinet'])

  const fresh = !keep || !existsSync(join(run, 'cabinet.db'))
  if (fresh) {
    rmSync(run, { recursive: true, force: true })
    mkdirSync(join(run, 'inbox'), { recursive: true })
    // Copies, since a test may rename, move or delete files.
    // Sharing their blocks where the file system can.
    const copy = { recursive: true, preserveTimestamps: true, mode: constants.COPYFILE_FICLONE }
    cpSync(mediaDir, join(run, 'media'), copy)
    cpSync(playbackDir, join(run, 'playback'), copy)
    cpSync(join(root, 'testing/settings.json'), join(run, 'settings.json'))
  }

  const tmdb = await startTmdb({
    port: port + 1,
    catalogs: [
      join(root, 'crates/core/tests/data/catalog.json'),
      join(root, 'testing/catalog.json'),
    ],
    recordings: join(root, 'testing/tmdb'),
    log: join(run, 'tmdb.log'),
    record,
  })
  closing.push(() => tmdb.close())

  // Nothing from the real server's environment may reach this one, nor its .env:
  // the server looks for that in the folder it's started in and those above.
  const cwd = tmpdir()
  const env = Object.fromEntries(
    Object.entries(process.env).filter(([k]) => !k.startsWith('CABINET_')),
  )
  Object.assign(env, {
    CABINET_DATA_DIR: run,
    CABINET_BIND: `${host}:${port}`,
    CABINET_SERVER_NAME: 'Media Cabinet (test)',
    CABINET_TMDB_URL: `http://127.0.0.1:${port + 1}/3`,
    CABINET_TMDB_IMAGES_URL: `http://127.0.0.1:${port + 1}/images`,
    CABINET_TMDB_REGION: 'US',
    CABINET_OMDB_KEY: '',
    CABINET_FEEDBACK_URL: process.env.CABINET_FEEDBACK_URL ?? 'off',
    CABINET_IMPORT_SETTLE_SECONDS: '2',
  })
  env.CABINET_TMDB_KEY = 'test'
  if (record) {
    const file = join(root, '.env')
    const saved = existsSync(file) ? parseEnv(readFileSync(file, 'utf8')) : {}
    const key = process.env.CABINET_TMDB_KEY ?? saved.CABINET_TMDB_KEY
    if (!key) {
      throw new Error('--record needs CABINET_TMDB_KEY, in the environment or .env')
    }
    env.CABINET_TMDB_KEY = key
  }
  for (const name of ['CABINET_FFMPEG', 'CABINET_FFPROBE', 'CABINET_HWACCEL', 'CABINET_TONEMAP']) {
    if (process.env[name]) {
      env[name] = process.env[name]
    }
  }
  const target = process.env.CARGO_TARGET_DIR ?? join(root, 'target')
  const binary = join(target, 'debug', 'media-cabinet')
  if (fresh) {
    sh(binary, ['import-settings', join(run, 'settings.json')], { env, cwd, stdio: ['ignore', 'ignore', 'inherit'] })
  }
  // In the run's folder, with its log beside its data.
  const log = join(run, 'server.log')
  const server = spawn('sh', ['-c', 'exec "$0" > "$1" 2>&1', binary, log], { env, cwd })
  const exited = new Promise((resolve) => server.once('exit', resolve))
  let stopped = false
  exited.then(() => {
    stopped = true
  })
  closing.push(async () => {
    server.kill('SIGTERM')
    await exited
  })

  step('starting')
  await until('starting', 30, async () => {
    if (stopped) {
      throw new Error(`the server stopped; see ${log}`)
    }
    const response = await fetch(`${url}/api/health`).catch(() => null)
    return response?.ok
  })
  const login = await fetch(`${url}/api/auth/login`, {
    method: 'POST',
    headers: { 'content-type': 'application/json' },
    body: JSON.stringify({ name: admin.name, password: admin.password }),
  })
  if (!login.ok) {
    throw new Error(`signing in answered ${login.status}`)
  }
  const cookie = login.headers.getSetCookie()[0].split(';')[0]
  step('scanning')
  // Scans start others as they end, so quiet has to last.
  let quiet = 0
  await until('scanning', record ? 600 : 180, async () => {
    const { open } = await (await fetch(`${url}/api/tasks`, { headers: { cookie } })).json()
    quiet = open.length === 0 ? quiet + 1 : 0
    return quiet >= 6
  })
  const tasks = await (await fetch(`${url}/api/tasks?limit=1000`, { headers: { cookie } })).json()
  // One that's done may have had a problem too.
  for (const task of tasks.finished.filter((t) => t.error)) {
    step(`problem in a task (${task.kind}): ${task.error}`)
  }
  if (record) {
    step(`recorded ${tmdb.recorded()} responses in testing/tmdb`)
    for (const failure of tmdb.failed) {
      step(`not recorded, ${failure}`)
    }
  }
  // Searching for the title nothing knows is part of the test media.
  const missing = [...tmdb.missing].filter((m) => !m.includes('Unmatched Show'))
  if (missing.length > 0 && !record) {
    step(`no TMDB recording for ${missing.join(', ')}; --record makes them`)
  }

  step(`ready on ${url}`)
  step(`sign in as ${users.map((u) => `${u.name} / ${u.password}`).join(' or ')}`)
  if (command.length === 0) {
    step(`log: ${log}; Ctrl-C stops it`)
    await exited
    throw new Error('the server stopped')
  }
  const child = spawn(command[0], command.slice(1), {
    stdio: 'inherit',
    env: {
      ...process.env,
      CABINET_TEST_SERVER: url,
      CABINET_TEST_NAME: admin.name,
      CABINET_TEST_PASSWORD: admin.password,
    },
  })
  closing.push(() => {
    child.kill('SIGTERM')
  })
  return new Promise((resolve, reject) => {
    child.once('error', reject)
    child.once('exit', (code) => resolve(code ?? 1))
  })
}

let status = 1
try {
  status = await main()
} catch (e) {
  if (!closed) {
    console.error(`test-server: ${e.message}`)
  }
}
await close()
process.exit(status)
