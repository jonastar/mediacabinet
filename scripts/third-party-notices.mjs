#!/usr/bin/env node
// Writes THIRD-PARTY-NOTICES.txt: the licences of everything built into the
// server, which has the web UI and the TV app inside. It goes in the release
// archives and the Docker image. ffmpeg comes with its own.
//
//   node scripts/third-party-notices.mjs [--check]
//
// Run it after changing dependencies, with those of web/ and players/web/
// installed. With --check it only says whether the file is up to date.

import { execFileSync } from 'node:child_process'
import { existsSync, readdirSync, readFileSync, realpathSync, writeFileSync } from 'node:fs'
import { dirname, join } from 'node:path'
import { fileURLToPath } from 'node:url'

const root = join(dirname(fileURLToPath(import.meta.url)), '..')
const out = join(root, 'THIRD-PARTY-NOTICES.txt')

/** Build tools that leave code of their own in the TV app, for old TVs. */
const LEFT_BY_TOOLS = ['core-js', 'regenerator-runtime', 'systemjs']

/** What the server is built for: release-server.yml, and the Dockerfile. */
const TARGETS = [
  'x86_64-unknown-linux-gnu',
  'aarch64-unknown-linux-gnu',
  'x86_64-unknown-linux-musl',
  'aarch64-unknown-linux-musl',
  'x86_64-apple-darwin',
  'aarch64-apple-darwin',
  'x86_64-pc-windows-msvc',
]

const MIT = `Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.`

const compare = (a, b) => (a < b ? -1 : a > b ? 1 : 0)
const readJson = (path) => JSON.parse(readFileSync(path, 'utf8'))

/** Every crate that's compiled into the server, for any of its targets. */
function crates() {
  const targets = TARGETS.flatMap((t) => ['--filter-platform', t])
  const args = ['metadata', '--format-version=1', '--locked', ...targets]
  const options = { cwd: root, maxBuffer: 1 << 28, encoding: 'utf8', stdio: ['ignore', 'pipe', 'inherit'] }
  const { packages, resolve, workspace_members: ours } = JSON.parse(
    execFileSync('cargo', args, options),
  )
  const nodes = new Map(resolve.nodes.map((n) => [n.id, n]))
  const seen = new Set(ours)
  for (const id of seen) {
    for (const dep of nodes.get(id).deps) {
      // Not what only tests and build scripts use.
      if (dep.dep_kinds.some((k) => k.kind === null)) {
        seen.add(dep.pkg)
      }
    }
  }
  return packages
    .filter((p) => seen.has(p.id) && !ours.includes(p.id))
    .map((p) => ({
      name: p.name,
      version: p.version,
      licence: p.license ?? 'see below',
      url: p.repository ?? `https://crates.io/crates/${p.name}`,
      authors: p.authors,
      dir: dirname(p.manifest_path),
    }))
}

/** Where `name` is, as `from` would import it. */
function resolvePackage(name, from) {
  for (let dir = from; ; dir = dirname(dir)) {
    const found = join(dir, 'node_modules', name)
    if (existsSync(join(found, 'package.json'))) {
      return realpathSync(found)
    }
    if (dir === dirname(dir)) {
      return null
    }
  }
}

/** The packages in a web app's bundle. */
function npmPackages(app) {
  const dir = join(root, app)
  const found = new Map()
  const add = (name, from) => {
    const at = resolvePackage(name, from)
    if (!at) {
      throw new Error(`${name} isn't installed. Run pnpm install in ${app}.`)
    }
    if (found.has(at)) {
      return
    }
    const info = readJson(join(at, 'package.json'))
    const { author, repository } = info
    found.set(at, {
      name,
      version: info.version,
      licence: info.license ?? 'see below',
      url: (repository?.url ?? repository ?? `https://www.npmjs.com/package/${name}`)
        .replace(/^git\+/, '')
        .replace(/\.git$/, '')
        .replace(/^(github:)?(?=[\w-]+\/[\w.-]+$)/, 'https://github.com/'),
      authors: author ? [author.name ?? author] : [],
      dir: at,
    })
    Object.keys(info.dependencies ?? {}).forEach((dep) => add(dep, at))
  }
  const { dependencies, devDependencies } = readJson(join(dir, 'package.json'))
  Object.keys(dependencies).forEach((name) => add(name, dir))
  if (devDependencies['@vitejs/plugin-legacy']) {
    const legacy = resolvePackage('@vitejs/plugin-legacy', dir)
    for (const name of LEFT_BY_TOOLS) {
      add(name, legacy)
    }
  }
  return [...found.values()]
}

/** The licence and notice files of a package, as texts. */
function texts(pkg) {
  let files = readdirSync(pkg.dir, { withFileTypes: true })
    .filter((f) => f.isFile() && /^(licen[cs]e|copying|copyright|notice|unlicense|ofl)/i.test(f.name))
    .map((f) => f.name)
    .sort(compare)
  // Of a choice of licences, MIT is the one used. Notices stay.
  if (/\bMIT\b/.test(pkg.licence) && /\bOR\b|\//.test(pkg.licence) && !/\bAND\b/.test(pkg.licence)) {
    const mit = files.filter((f) => /mit/i.test(f))
    if (mit.length > 0) {
      files = files.filter((f) => mit.includes(f) || /^notice/i.test(f))
    }
  }
  return files
    .map((f) => readFileSync(join(pkg.dir, f), 'utf8').replace(/\r/g, '').replace(/[ \t]+$/gm, '').trim())
    .filter(Boolean)
}

const packages = new Map()
for (const pkg of [...crates(), ...npmPackages('web'), ...npmPackages('players/web')]) {
  packages.set(`${pkg.name} ${pkg.version}`, pkg)
}

/** Packages by licence text, as many have the same. */
const byText = new Map()
for (const [id, pkg] of [...packages].sort(([a], [b]) => compare(a, b))) {
  const own = texts(pkg)
  if (own.length === 0) {
    // Some leave the file out. They all have to be looked at, apart from MIT.
    if (!/\bMIT\b/.test(pkg.licence) || /\bAND\b/.test(pkg.licence)) {
      throw new Error(`${id} (${pkg.licence}) has no licence file. Look for it at ${pkg.url}.`)
    }
    const names = pkg.authors.map((a) => a.replace(/ *<.*>/, '')).join(', ')
    own.push(`MIT License\n\nCopyright (c) ${names || `the ${pkg.name} authors`}\n\n${MIT}`)
  }
  for (const text of own) {
    byText.set(text, [...(byText.get(text) ?? []), `${id} (${pkg.licence}), ${pkg.url}`])
  }
}

const line = '='.repeat(78)
const content = `Third-party notices for Media Cabinet

Media Cabinet's own licence is in LICENSE. The server, with the web UI and the
TV app inside it, contains the software and fonts below, under these licences.
Where there's a choice of licences that includes MIT, MIT is used.

Made by scripts/third-party-notices.mjs; don't edit it.
${[...byText].map(([text, users]) => `\n${line}\n${users.join('\n')}\n${line}\n\n${text}\n`).join('')}`

if (process.argv.includes('--check')) {
  if (!existsSync(out) || readFileSync(out, 'utf8') !== content) {
    console.error(
      'THIRD-PARTY-NOTICES.txt is out of date. Run node scripts/third-party-notices.mjs and commit it.',
    )
    process.exit(1)
  }
} else {
  writeFileSync(out, content)
  console.log(`THIRD-PARTY-NOTICES.txt: ${packages.size} packages, ${byText.size} licence texts`)
}
