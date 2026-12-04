import assert from 'node:assert/strict'
import test from 'node:test'

import { parseThemePreference, resolveTheme } from './theme.ts'

test('parseThemePreference accepts system/light/dark and falls back to system', () => {
  assert.equal(parseThemePreference('light'), 'light')
  assert.equal(parseThemePreference('dark'), 'dark')
  assert.equal(parseThemePreference('system'), 'system')
  assert.equal(parseThemePreference(null), 'system')
  assert.equal(parseThemePreference(undefined), 'system')
  assert.equal(parseThemePreference('sepia'), 'system')
})

test('resolveTheme respects explicit overrides and otherwise follows the OS', () => {
  assert.equal(resolveTheme('light', true), 'light')
  assert.equal(resolveTheme('dark', false), 'dark')
  assert.equal(resolveTheme('system', true), 'dark')
  assert.equal(resolveTheme('system', false), 'light')
})
