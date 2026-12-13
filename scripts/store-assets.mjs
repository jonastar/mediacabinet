#!/usr/bin/env node
// Makes the pictures for store listings in store-assets/ (gitignored): screenshots
// of the TV app, and the icons, banners and feature graphic each store asks for.
// What each store needs is in docs/store/README.md.
//
//   scripts/store-assets.mjs              build, then make everything
//   scripts/store-assets.mjs --no-build   use the server and TV app as last built
//   scripts/store-assets.mjs --serve      then keep the demo server running, to take
//                                         screenshots of other apps by hand
//
//   CABINET_STORE_PORT   8523; the stand-in for TMDB's images gets the next one
//   CABINET_STORE_HOST   127.0.0.1; 0.0.0.0 lets a phone reach it, on a network you trust
//
// The screenshots are of the real TV app, hosted by a throwaway server with
// seed-demo's made-up shows. Their artwork is drawn by store-art.mjs, so no one's
// real posters end up in a listing. Needs Node, pnpm and cargo; Playwright comes
// from web/.

import { spawn, spawnSync } from 'node:child_process'
import { randomBytes } from 'node:crypto'
import { mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { createServer } from 'node:http'
import { createRequire } from 'node:module'
import { connect } from 'node:net'
import { networkInterfaces, tmpdir } from 'node:os'
import { dirname, join } from 'node:path'
import { fileURLToPath } from 'node:url'
import { KITSUNE_EPISODES, SHOWS, SIZES, artPage } from './store-art.mjs'

const root = join(dirname(fileURLToPath(import.meta.url)), '..')
const out = join(root, 'store-assets')
const data = join(root, 'data-test', 'store')
const brand = join(root, 'docs', 'brand')

const flags = process.argv.slice(2)
if (flags.some((f) => !['--no-build', '--serve'].includes(f))) {
  console.error('usage: store-assets.mjs [--no-build] [--serve]')
  process.exit(2)
}
const port = Number(process.env.CABINET_STORE_PORT ?? 8523)
const url = `http://127.0.0.1:${port}`
const host = process.env.CABINET_STORE_HOST ?? '127.0.0.1'

// node:sqlite still warns that it's experimental.
process.removeAllListeners('warning')
const { DatabaseSync } = await import('node:sqlite')
const { chromium } = createRequire(join(root, 'web', 'package.json'))('playwright')

const step = (text) => console.log(`store-assets: ${text}`)

function sh(program, args, options = {}) {
  const done = spawnSync(program, args, { cwd: root, stdio: 'inherit', ...options })
  if (done.status !== 0) {
    throw new Error(`${program} ${args.join(' ')} failed`)
  }
}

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

async function until(what, seconds, check) {
  const end = Date.now() + seconds * 1000
  while (Date.now() < end) {
    if (await check()) {
      return
    }
    await new Promise((r) => setTimeout(r, 250))
  }
  throw new Error(`${what} took over ${seconds} seconds`)
}

const dataUrl = (file, type) => `data:${type};base64,${readFileSync(file).toString('base64')}`
/**
 * Gives the demo's shows what a provider would: overviews, genres, and artwork
 * paths for the stand-in to draw. Returns what each path is a picture of.
 */
function dressDemo(db) {
  const pictures = new Map()
  const series = db.prepare("SELECT id, title FROM item WHERE kind = 'series'").all()
  const addArtwork = db.prepare(
    "INSERT INTO item_artwork (item_id, kind, provider, path) VALUES (?, ?, 'tmdb', ?)",
  )
  const picture = (id, kind, title, variant) => {
    const path = `/store-${id}-${kind}.png`
    addArtwork.run(id, kind, path)
    pictures.set(path, { title, kind, variant })
  }
  for (const { id, title } of series) {
    const show = SHOWS[title]
    if (!show) {
      throw new Error(`seed-demo has a show store-art.mjs doesn't know: ${title}`)
    }
    if (show.overview) {
      db.prepare('UPDATE item SET overview = ? WHERE id = ?').run(show.overview, id)
    }
    for (const genre of show.genres) {
      db.prepare("INSERT INTO item_tag (item_id, tag, source) VALUES (?, ?, 'tmdb')").run(
        id,
        `genre:${genre}`,
      )
    }
    picture(id, 'poster', title, 0)
    picture(id, 'backdrop', title, 0)
    const episodes = db
      .prepare("SELECT id FROM item WHERE parent_id = ? AND kind = 'episode' ORDER BY id")
      .all(id)
    episodes.forEach((episode, n) => {
      picture(episode.id, 'still', title, n + 1)
      if (title === 'Kitsune Road' && KITSUNE_EPISODES[n]) {
        db.prepare('UPDATE item SET overview = ? WHERE id = ?').run(KITSUNE_EPISODES[n], episode.id)
      }
    })
  }
  return pictures
}

/** Draws pictures one at a time on one page, as they're asked for. */
function painter(browser) {
  let queue = Promise.resolve()
  const pagePromise = browser.newPage()
  return (spec) => {
    const done = queue.then(async () => {
      const page = await pagePromise
      const [width, height] = SIZES[spec.kind]
      await page.setViewportSize({ width, height })
      await page.setContent(artPage(spec.title, spec.kind, spec.variant))
      return page.screenshot({ type: 'png' })
    })
    queue = done.catch(() => {})
    return done
  }
}

/** Stands in for TMDB: draws the pictures, and has nothing else. */
async function imageHost(pictures, paint) {
  const server = createServer(async (req, res) => {
    const path = new URL(req.url, 'http://x').pathname.replace(/^\/w\d+/, '')
    const spec = pictures.get(path)
    if (!spec) {
      res.writeHead(404).end()
      return
    }
    try {
      const png = await paint(spec)
      res.writeHead(200, { 'content-type': 'image/png' }).end(png)
    } catch (e) {
      res.writeHead(500).end(String(e))
    }
  })
  await new Promise((resolve) => server.listen(port + 1, '127.0.0.1', resolve))
  return server
}

/** Waits until the page has stopped loading and every picture on it is drawn. */
async function settle(page) {
  await page.waitForLoadState('networkidle')
  const loaded = () =>
    Array.prototype.every.call(document.images, (img) => img.complete && img.naturalWidth > 0)
  await page.waitForFunction(loaded, null, { timeout: 30000 }).catch(async (e) => {
    const broken = await page.evaluate(() =>
      Array.prototype.filter
        .call(document.images, (img) => !(img.complete && img.naturalWidth > 0))
        .map((img) => img.src.replace(/\?.*/, '')),
    )
    await page.screenshot({ path: join(out, 'failed.png') })
    throw new Error(
      `pictures didn't load: ${broken.join(', ')} (store-assets/failed.png): ${e.message}`,
    )
  })
  // Focus moves and scrolls ease in.
  await page.waitForTimeout(600)
}

const SAMSUNG_LIMIT = 500 * 1024

/** A JPEG, under Samsung's 500 KB if the quality allows. */
async function jpeg(page, file, options = {}) {
  let bytes
  for (const quality of [92, 88, 84, 80, 75]) {
    bytes = await page.screenshot({ type: 'jpeg', quality, ...options })
    if (bytes.length <= SAMSUNG_LIMIT) {
      break
    }
  }
  writeFileSync(file, bytes)
  return bytes
}

/** Presses a key until `key` (a data-key) has focus. */
async function focusKey(page, key, press, tries = 30) {
  for (let i = 0; i < tries; i++) {
    const at = await page.evaluate(() => document.activeElement?.getAttribute('data-key'))
    if (at === key) {
      return
    }
    await page.keyboard.press(press)
    await page.waitForTimeout(120)
  }
  throw new Error(`couldn't move focus to ${key}`)
}

async function screenshots(browser, password, ids) {
  const context = await browser.newContext({ viewport: { width: 1920, height: 1080 } })
  const setup = await context.request.post(`${url}/api/auth/setup`, {
    data: { name: 'demo', password },
  })
  if (!setup.ok()) {
    throw new Error(`setting up the account answered ${setup.status()}`)
  }
  const page = await context.newPage()
  const dir = join(out, 'screenshots', 'tv')
  mkdirSync(dir, { recursive: true })
  const shoot = async (name) => {
    await settle(page)
    const bytes = await jpeg(page, join(dir, `${name}.jpg`))
    step(`screenshots/tv/${name}.jpg (${Math.round(bytes.length / 1024)} KB)`)
    return bytes
  }

  await page.goto(`${url}/tv-mode/`)
  const home = await shoot('1-home')

  await page.keyboard.press('ArrowDown')
  await focusKey(page, `series-${ids.get('The Long Orbit')}`, 'ArrowRight')
  await shoot('2-shows')

  await focusKey(page, `series-${ids.get('Kitsune Road')}`, 'ArrowLeft')
  await page.keyboard.press('Enter')
  await shoot('3-series')

  // From the play button down to the episode up next.
  await page.keyboard.press('ArrowDown')
  await shoot('4-episodes')

  await context.close()
  return home
}

/** Renders `html` at a size, as PNG or JPEG. */
async function render(browser, file, width, height, html) {
  const page = await browser.newPage({ viewport: { width, height } })
  await page.setContent(`<!DOCTYPE html><html><head><style>
    html, body { margin: 0; width: ${width}px; height: ${height}px; overflow: hidden; background: #121214; }
    </style></head><body>${html}</body></html>`)
  await page.waitForFunction(() =>
    Array.prototype.every.call(document.images, (img) => img.complete && img.naturalWidth > 0),
  )
  const type = file.endsWith('.png') ? 'png' : 'jpeg'
  const bytes = await page.screenshot({ type, quality: type === 'jpeg' ? 95 : undefined })
  writeFileSync(join(out, file), bytes)
  await page.close()
  step(`${file}`)
}

async function graphics(browser, home) {
  for (const store of ['play', 'samsung', 'lg']) {
    mkdirSync(join(out, store), { recursive: true })
  }
  const lockup = dataUrl(join(brand, 'lockup/media-cabinet-lockup-on-dark.svg'), 'image/svg+xml')
  const mark = dataUrl(join(brand, 'mark/media-cabinet-mark-tight.svg'), 'image/svg+xml')
  const icon = dataUrl(join(brand, 'icons/app-icon-1024.png'), 'image/png')
  const shot = `data:image/jpeg;base64,${home.toString('base64')}`
  const centred = (src, width) =>
    `<div style="display: flex; align-items: center; justify-content: center; width: 100%; height: 100%">
      <img src="${src}" style="width: ${width}"></div>`
  const scaled = (src) => `<img src="${src}" style="display: block; width: 100%; height: 100%">`

  // Play: no alpha in the feature graphic or the TV banner, so JPEG.
  await render(
    browser,
    'play/feature-graphic-1024x500.jpg',
    1024,
    500,
    `<img src="${lockup}" style="position: absolute; left: 64px; top: 50%; width: 340px; transform: translateY(-50%)">
     <img src="${shot}" style="position: absolute; left: 470px; top: 70px; width: 640px; border-radius: 12px;
       box-shadow: 0 24px 60px rgba(0, 0, 0, 0.6), 0 0 0 1px rgba(242, 238, 230, 0.08)">`,
  )
  await render(browser, 'play/icon-512.png', 512, 512, scaled(icon))
  await render(browser, 'play/tv-banner-1280x720.jpg', 1280, 720, centred(lockup, '62%'))
  await render(browser, 'samsung/icon-1920x1080.png', 1920, 1080, centred(lockup, '50%'))
  await render(browser, 'samsung/icon-512x423.png', 512, 423, centred(mark, '46%'))
  await render(browser, 'lg/icon-400.png', 400, 400, scaled(icon))
}

/** Cleaned up in reverse, however this ends. */
const closing = []

async function main() {
  for (const p of [port, port + 1]) {
    if (await taken(p)) {
      throw new Error(`port ${p} is in use; set CABINET_STORE_PORT to another`)
    }
  }
  if (!flags.includes('--no-build')) {
    step('building the TV app')
    const tv = join(root, 'players', 'web')
    sh('pnpm', ['install', '--frozen-lockfile', '--silent'], { cwd: tv })
    sh('pnpm', ['build', '--logLevel', 'warn'], { cwd: tv })
    step('building the server')
    sh('cargo', ['build', '-q', '-p', 'media-cabinet'])
  }

  rmSync(data, { recursive: true, force: true })
  rmSync(out, { recursive: true, force: true })
  mkdirSync(data, { recursive: true })
  mkdirSync(out, { recursive: true })

  // As in test-server.mjs: nothing from a real server's environment or .env.
  const env = Object.fromEntries(
    Object.entries(process.env).filter(([k]) => !k.startsWith('CABINET_')),
  )
  Object.assign(env, {
    CABINET_DATA_DIR: data,
    CABINET_BIND: `${host}:${port}`,
    CABINET_TMDB_KEY: 'store',
    CABINET_TMDB_URL: `http://127.0.0.1:${port + 1}/3`,
    CABINET_TMDB_IMAGES_URL: `http://127.0.0.1:${port + 1}`,
    CABINET_OMDB_KEY: '',
  })
  const cwd = tmpdir()
  const target = process.env.CARGO_TARGET_DIR ?? join(root, 'target')
  const binary = join(target, 'debug', 'media-cabinet')

  step('seeding the demo')
  sh(binary, ['seed-demo'], { env, cwd, stdio: ['ignore', 'ignore', 'inherit'] })
  const db = new DatabaseSync(join(data, 'cabinet.db'))
  const pictures = dressDemo(db)
  const ids = new Map(
    db
      .prepare("SELECT title, id FROM item WHERE kind = 'series'")
      .all()
      .map((r) => [r.title, r.id]),
  )
  db.close()

  const browser = await chromium.launch()
  closing.push(() => browser.close())
  const images = await imageHost(pictures, painter(browser))
  closing.push(() => new Promise((resolve) => images.close(resolve)))

  const log = join(data, 'server.log')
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
  step('starting the server')
  await until('starting', 30, async () => {
    if (stopped) {
      throw new Error(`the server stopped; see ${log}`)
    }
    const response = await fetch(`${url}/api/health`).catch(() => null)
    return response?.ok
  })

  const password = randomBytes(6).toString('hex')
  const home = await screenshots(browser, password, ids)
  await graphics(browser, home)
  step(`done: ${out}`)
  if (flags.includes('--serve')) {
    // The addresses a phone on this network could use.
    const addresses =
      host === '0.0.0.0'
        ? Object.entries(networkInterfaces())
            // Docker's bridges aren't reachable from a phone.
            .filter(([name]) => !/^(docker|br-|veth)/.test(name))
            .flatMap(([, list]) => list)
            .filter((a) => a.family === 'IPv4' && !a.internal)
            .map((a) => `http://${a.address}:${port}`)
        : [url]
    step(`serving the demo on ${addresses.join(', ')}`)
    step(`sign in as demo / ${password}; Ctrl-C stops it`)
    await exited
    throw new Error(`the server stopped; see ${log}`)
  }
}

async function close() {
  for (const end of closing.reverse()) {
    await end()
  }
  closing.length = 0
}
for (const signal of ['SIGINT', 'SIGTERM']) {
  process.on(signal, async () => {
    await close()
    process.exit(1)
  })
}

let status = 1
try {
  await main()
  status = 0
} catch (e) {
  console.error(`store-assets: ${e.message}`)
}
await close()
process.exit(status)
