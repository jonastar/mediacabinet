import assert from 'node:assert/strict'
import { test } from 'node:test'
import { betterReplaced, packChoices, packLabel, picked, seasonsLabel } from './packs.ts'

const episode = (id: number, has_file = false, more = {}) => ({
  item_id: id,
  number: { style: 'season' as const, season: 2, number: id },
  has_file,
  best_height: has_file ? 1080 : null,
  in_progress: false,
  ...more,
})
const summary = (c: ReturnType<typeof packChoices>) =>
  c.choices.map((x) => [x.key, x.label, x.episodes.map((e) => e.item_id).join(' ')])

test('packs are named by their seasons, or by their episodes', () => {
  assert.equal(seasonsLabel([2]), 'Season 2')
  assert.equal(seasonsLabel([3, 1, 2]), 'Seasons 1–3')
  assert.equal(seasonsLabel([1, 2, 5]), 'Seasons 1–2 and 5')
  assert.equal(seasonsLabel([1, 3, 5]), 'Seasons 1, 3 and 5')
  assert.equal(seasonsLabel([0, 1]), 'Season 1 and Specials')
  assert.equal(seasonsLabel([0]), 'Specials')
  const list = [episode(1, true), episode(2), episode(3)]
  assert.equal(packLabel({ seasons: [2] }, list), 'Season 2 · 3 episodes, 2 missing')
  assert.equal(
    packLabel({ series: true }, [list[0], list[0]]),
    'Whole series · 2 episodes, none missing',
  )
  assert.equal(packLabel({}, list.slice(0, 2)), 'S02E01, S02E02 · 2 episodes, 1 missing')
  assert.equal(packLabel({}, [list[1]]), 'S02E02')
})

test('a pack gets what is missing unless told otherwise', () => {
  const choices = packChoices([episode(1, true), episode(2), episode(3)], 2)
  assert.equal(choices.initial, 'missing')
  assert.deepEqual(summary(choices), [
    ['only', 'Only S02E02', '2'],
    ['missing', 'Missing episodes (2)', '2 3'],
    ['all', 'All 3 episodes, also the 1 you have', '1 2 3'],
  ])
})

test('the episode asked for is in every choice, also when it has a file', () => {
  const choices = packChoices([episode(1, true), episode(2, true), episode(3)], 2)
  assert.deepEqual(summary(choices), [
    ['only', 'Only S02E02', '2'],
    ['missing', 'S02E02 and the missing episodes (2)', '2 3'],
    ['all', 'All 3 episodes, also the 2 you have', '1 2 3'],
  ])
})

test('with nothing missing, all of it can be got again', () => {
  const choices = packChoices([episode(1, true), episode(2, true)], null)
  assert.equal(choices.initial, 'all')
  assert.deepEqual(summary(choices), [['all', 'All 2 episodes', '1 2']])
})

test('episodes on their way are left out', () => {
  const on = { in_progress: true }
  const choices = packChoices([episode(1), episode(2, false, on), episode(3, true, on)], null)
  assert.equal(choices.underWay, 2)
  assert.deepEqual(summary(choices), [['missing', 'Missing episodes (1)', '1']])
  assert.deepEqual(packChoices([episode(2, false, on)], null).choices, [])
})

test('files are kept unless replacing them was asked', () => {
  const list = [episode(1, true), episode(2)]
  assert.deepEqual(
    picked(list, false).map((e) => e.replace),
    [false, false],
  )
  assert.deepEqual(
    picked(list, true).map((e) => e.replace),
    [true, false],
  )
})

test('replacing better files is counted', () => {
  const list = [episode(1, true), episode(2, true, { best_height: 720 }), episode(3)]
  assert.equal(betterReplaced(list, 720), 1)
  assert.equal(betterReplaced(list, 1080), 0)
  assert.equal(betterReplaced(list, null), 0)
})
