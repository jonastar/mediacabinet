import assert from 'node:assert/strict'
import { test } from 'node:test'
import type { components } from '../api/schema.d.ts'
import { groupRetrier, retrier } from './retry.ts'

type Acquisition = components['schemas']['Acquisition']
type ItemAcquisition = components['schemas']['ItemAcquisition']
type Plugin = components['schemas']['Plugin']

const plugin = (fetcher: object, connected = true) =>
  [{ id: 4, source: 'plugin:4', connected, about: { capabilities: { fetcher } } }] as Plugin[]
const report = (over: object = {}) =>
  ({ source: 'plugin:4', state: 'failed', stale: false, ...over }) as Acquisition

test('what failed can be retried by the plugin that reported it', () => {
  const able = plugin({ retry: true })
  assert.equal(retrier(able, report())?.id, 4)
  // It failed for good, however long ago that was.
  assert.equal(retrier(able, report({ stale: true }))?.id, 4)
  assert.equal(retrier(able, report({ source: 'sonarr' })), null)
  assert.equal(retrier(plugin({ retry: true }, false), report()), null)
  assert.equal(retrier(plugin({ search: true, cancel: true }), report()), null)
  assert.equal(retrier(null, report()), null)
  assert.equal(retrier(able, null), null)
})

test('what went quiet can’t, as the plugin may still be working on it', () => {
  assert.equal(retrier(plugin({ retry: true }), report({ state: 'active', stale: true })), null)
})

test('a group can when some of it failed and the plugin does packs', () => {
  const group = { source: 'plugin:4', id: 'job-17' }
  const items = (...states: string[]) =>
    states.map((state) => ({
      acquisition: report({ state, stale: true, group }),
    })) as ItemAcquisition[]
  const able = plugin({ retry: true, packs: true })
  assert.equal(groupRetrier(able, group, items('complete', 'failed'))?.id, 4)
  assert.equal(groupRetrier(able, group, items('complete', 'active')), null)
  assert.equal(groupRetrier(able, { ...group, id: 'job-18' }, items('failed')), null)
  assert.equal(groupRetrier(plugin({ retry: true }), group, items('failed')), null)
})
