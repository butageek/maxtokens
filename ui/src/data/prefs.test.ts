import assert from 'node:assert/strict'
import test from 'node:test'

import { parseFlyoutMode, parseQuotaMetric } from './prefs.ts'

test('parseFlyoutMode accepts detailed/compact and defaults to detailed', () => {
  assert.equal(parseFlyoutMode('detailed'), 'detailed')
  assert.equal(parseFlyoutMode('compact'), 'compact')
  assert.equal(parseFlyoutMode(null), 'detailed')
  assert.equal(parseFlyoutMode(undefined), 'detailed')
  assert.equal(parseFlyoutMode('grid'), 'detailed')
})

test('parseQuotaMetric accepts left/used and defaults to left', () => {
  assert.equal(parseQuotaMetric('left'), 'left')
  assert.equal(parseQuotaMetric('used'), 'used')
  assert.equal(parseQuotaMetric(null), 'left')
  assert.equal(parseQuotaMetric(undefined), 'left')
  assert.equal(parseQuotaMetric('total'), 'left')
})
