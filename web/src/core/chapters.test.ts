import assert from 'node:assert/strict'
import { test } from 'node:test'
import { chapterAt, chapterName, nextChapter, previousChapter } from './chapters.ts'

const chapters = [
  { start_seconds: 0, end_seconds: 300, title: null },
  { start_seconds: 300, end_seconds: 900, title: 'The Heist' },
  { start_seconds: 900, end_seconds: 1500 },
]

test('finds and names the chapter playing', () => {
  assert.equal(chapterAt(chapters, 0), 0)
  assert.equal(chapterAt(chapters, 899.9), 1)
  assert.equal(chapterAt(chapters, 1400), 2)
  assert.equal(chapterAt([], 10), -1)
  assert.equal(chapterName(chapters, 0), 'Chapter 1')
  assert.equal(chapterName(chapters, 1), 'The Heist')
})

test('steps between chapters', () => {
  assert.equal(nextChapter(chapters, 10), 300)
  assert.equal(nextChapter(chapters, 1000), null)
  // Well into a chapter goes back to its start; just after it, to the one before.
  assert.equal(previousChapter(chapters, 400), 300)
  assert.equal(previousChapter(chapters, 302), 0)
  assert.equal(previousChapter(chapters, 1), 0)
  assert.equal(previousChapter([], 50), null)
})
