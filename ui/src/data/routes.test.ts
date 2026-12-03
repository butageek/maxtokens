import assert from 'node:assert/strict'
import { test } from 'node:test'
import { routeOf } from './routes.ts'

test('the settings window is the ?view=settings route; everything else is the flyout', () => {
  assert.equal(routeOf('?view=settings'), 'settings')
  assert.equal(routeOf('?view=Settings'), 'settings')
  assert.equal(routeOf('?'), 'flyout')
  assert.equal(routeOf('?view=flyout'), 'flyout')
  assert.equal(routeOf('?view='), 'flyout')
  assert.equal(routeOf('?x=1&view=other'), 'flyout')
  assert.equal(routeOf(''), 'flyout')
})
