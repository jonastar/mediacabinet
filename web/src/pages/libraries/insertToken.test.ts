import assert from 'node:assert/strict'
import { test } from 'node:test'
import { insertToken } from './insertToken.ts'

/** Inserts at the `|`. */
function insert(marked: string, token: string) {
  const at = marked.indexOf('|')
  const { value, cursor } = insertToken(marked.replace('|', ''), token, at, at)
  return `${value.slice(0, cursor)}|${value.slice(cursor)}`
}

test('a token is spaced from the ones beside it', () => {
  assert.equal(insert('{series}|', '[tmdbid-{tmdb}]'), '{series} [tmdbid-{tmdb}]|')
  assert.equal(insert('{series} |', '[tmdbid-{tmdb}]'), '{series} [tmdbid-{tmdb}]|')
  assert.equal(insert('{movie} ({year})|', '{edition}'), '{movie} ({year}) {edition}|')
  assert.equal(insert('|{series}', '{year}'), '{year}| {series}')
  assert.equal(insert('Show|', '[tmdbid-{tmdb}]'), 'Show [tmdbid-{tmdb}]|')
})

test('no space at the start of a level, or beside text and punctuation', () => {
  assert.equal(insert('|', '{series}'), '{series}|')
  assert.equal(insert('{genre}/|', '[tmdbid-{tmdb}]'), '{genre}/[tmdbid-{tmdb}]|')
  assert.equal(insert('{series}|/{title}', '[tmdbid-{tmdb}]'), '{series} [tmdbid-{tmdb}]|/{title}')
  assert.equal(insert('S{season:00}E|', '{episode:00}'), 'S{season:00}E{episode:00}|')
  assert.equal(insert('{movie} (|)', '{year}'), '{movie} ({year}|)')
  assert.equal(insert('{title}.|', '{ext}'), '{title}.{ext}|')
  assert.equal(insert('{title}|.{ext}', '{resolution}'), '{title} {resolution}|.{ext}')
})

test('a selection is replaced', () => {
  assert.deepEqual(insertToken('{series} old', '{year}', 9, 12), {
    value: '{series} {year}',
    cursor: 15,
  })
})
