import assert from 'node:assert/strict'
import { describe, it } from 'node:test'
import { browserLabel, feedbackBadge, screenLabel } from './feedback.ts'

describe('feedbackBadge', () => {
  const thread = { kind: 'bug', state: 'done', sent: true } as const

  it('says what finished means for each kind', () => {
    assert.equal(feedbackBadge(thread)?.label, 'Fixed')
    assert.equal(feedbackBadge({ ...thread, kind: 'idea' })?.label, 'Implemented')
    assert.equal(feedbackBadge({ ...thread, kind: 'other' })?.label, 'Done')
  })

  it('has none for an open thread, and says first that one is unsent', () => {
    assert.equal(feedbackBadge({ ...thread, state: 'open' }), null)
    assert.equal(feedbackBadge({ ...thread, sent: false })?.label, 'Not sent yet')
  })
})

describe('technical details', () => {
  it('names the browser and system', () => {
    const edge =
      'Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/160.0.0.0 Safari/537.36 Edg/160.0.0.0'
    assert.equal(browserLabel(edge), 'Edge 160 on Windows')
    const iphone =
      'Mozilla/5.0 (iPhone; CPU iPhone OS 26_1 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/26.1 Mobile/15E148 Safari/604.1'
    assert.equal(browserLabel(iphone), 'Safari 26 on iOS')
    assert.equal(browserLabel('curl/8'), 'Unknown browser')
  })

  it('leaves out which title a page is about', () => {
    assert.equal(screenLabel('/library/3/45'), '/library/:id/:id')
    assert.equal(screenLabel('/manage/general'), '/manage/general')
  })
})
