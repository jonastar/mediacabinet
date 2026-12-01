import assert from 'node:assert/strict'
import { test } from 'node:test'
import { groupScope, groupTasks, worst } from './taskGroups.ts'

const task = (id: number, requested_at: number, rest: object = {}) => ({
  id,
  kind: 'scan',
  trigger: 'scheduled',
  state: 'ok',
  requested_at,
  root_id: id,
  root_path: `/media/${id}`,
  ...rest,
})

test('runs asked for together are one group', () => {
  const groups = groupTasks([
    task(5, 5000),
    task(4, 1010),
    task(3, 1005, { kind: 'artwork', root_path: null, library_name: 'Shows' }),
    task(2, 1000),
    task(1, 1000, { trigger: 'manual' }),
  ])
  assert.deepEqual(
    groups.map((g) => g.map((t) => t.id)),
    [[5], [4, 2], [3], [1]],
  )
})

test('a group says what it worked on', () => {
  assert.equal(groupScope([task(1, 0)]), '/media/1')
  assert.equal(groupScope([task(1, 0), task(2, 0)]), '2 folders')
  assert.equal(groupScope([task(1, 0), task(1, 0)]), '/media/1 · 2 runs')
  const library = (name: string) =>
    task(1, 0, { root_id: null, root_path: null, library_id: 1, library_name: name })
  assert.equal(
    groupScope([library('Shows'), library('Movies'), library('Shows')]),
    'Shows, Movies · 3 runs',
  )
  const server = task(1, 0, { kind: 'transcode_benchmark', root_id: null, root_path: null })
  assert.equal(groupScope([server]), 'Server')
})

test('a group is as bad as its worst run', () => {
  const failed = task(2, 0, { state: 'failed' })
  assert.equal(worst([task(1, 0), failed, task(3, 0, { error: 'some' })]), failed)
})
