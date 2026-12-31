import assert from 'node:assert/strict'
import { test } from 'node:test'
import { clock, language, languageList, resolution } from './labels.ts'

test('languages have names, and unknown or missing ones are handled', () => {
  assert.equal(language('eng'), 'English')
  assert.equal(language('und'), null)
  assert.equal(language(null), null)
  assert.equal(language('zzz'), 'zzz')
})

test('language lists name each once and cut long ones short', () => {
  assert.equal(languageList(null), null)
  assert.equal(languageList(['und']), null)
  assert.equal(languageList(['eng', 'en', 'pt-br']), 'English, Brazilian Portuguese')
  const many = ['eng', 'nor', 'swe', 'dan', 'fin', 'ger', 'fre', 'spa']
  assert.equal(languageList(many.slice(0, 3), 2), 'English, Norwegian, Swedish')
  assert.equal(languageList(many, 2), 'English, Norwegian and 6 more')
})

test('times are written with hours only when there are some', () => {
  assert.equal(clock(245), '4:05')
  assert.equal(clock(3723), '1:02:03')
})

test('sizes count the width too, so wide films and portrait video get their usual name', () => {
  assert.equal(resolution(1600, 3840), '4K')
  assert.equal(resolution(2160, 3840), '4K')
  assert.equal(resolution(800, 1920), '1080p')
  assert.equal(resolution(1440, 2560), '1440p')
  assert.equal(resolution(1920, 1080), '1080p')
  assert.equal(resolution(576, 720), '576p')
  assert.equal(resolution(1080), '1080p')
  assert.equal(resolution(null, 1920), null)
})
