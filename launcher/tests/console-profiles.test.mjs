import assert from 'node:assert/strict'
import { registerHooks } from 'node:module'
import test from 'node:test'

registerHooks({
  resolve(specifier, context, next) {
    return next(specifier.startsWith('.') && !specifier.endsWith('.ts') ? specifier + '.ts' : specifier, context)
  },
})

const {
  PS5_PRO_DETAIL, activeConsoleProfile, needsMoreVram, consoleProfileEdit,
  captureConsoleUndo, consoleUndoAvailable, takeConsoleUndo,
} = await import('../src/console-profiles.ts')
const { state } = await import('../src/state.ts')
const { launchFields } = await import('../src/controls.ts')

function reset({ console = 'series-x', values = {} } = {}) {
  state.config = { launch: { console }, paths: {} }
  state.values = { ...values }
  state.pendingSettingWrites = {}
  state.hardware = { vramBytes: 16 * 2 ** 30 }
}

test('console selector offers PS5 Pro and its preset uses Series X plus title overrides', () => {
  const field = launchFields.find(f => f.key === 'console')
  assert.deepEqual(field.choices.map(([id]) => id), ['series-s', 'series-x', 'ps5-pro'])
  assert.equal(Object.keys(PS5_PRO_DETAIL).length, 47)
  assert.equal(PS5_PRO_DETAIL.bvh_quality, 'ultra')
  assert.equal(PS5_PRO_DETAIL.vehicle_max_texture_quality, 'ultra')
  assert.equal(PS5_PRO_DETAIL.texture_streaming_quality, 'medium')
  reset()
  const edit = consoleProfileEdit('ps5-pro')
  assert.equal(edit.launch.console, 'series-x')
  assert.deepEqual(edit.settings, { ...PS5_PRO_DETAIL })
})

test('PS5 Pro is detected by majority match and stored as series-x', () => {
  reset({ console: 'series-x', values: { ...PS5_PRO_DETAIL } })
  assert.equal(activeConsoleProfile(), 'ps5-pro')
  state.values.bvh_quality = 'high'
  state.values.vehicle_hd_count = '4'
  assert.equal(activeConsoleProfile(), 'ps5-pro')
  state.values = {}
  assert.equal(activeConsoleProfile(), 'series-x')
  state.config.launch.console = 'series-s'
  state.values = { ...PS5_PRO_DETAIL }
  assert.equal(activeConsoleProfile(), 'series-s')
})

test('leaving PS5 Pro clears untouched preset values and keeps manual tweaks', () => {
  reset({ console: 'series-x', values: { ...PS5_PRO_DETAIL, vehicle_hd_count: '4' } })
  const edit = consoleProfileEdit('series-x')
  assert.equal(edit.launch.console, 'series-x')
  assert.equal(Object.keys(edit.settings).length, 46)
  assert.equal(edit.settings.bvh_quality, 'default')
  assert.equal(edit.settings.vehicle_hd_count, undefined)
})

test('PS5 Pro warns below 12 GB VRAM', () => {
  reset()
  state.hardware.vramBytes = 11 * 2 ** 30
  assert.equal(needsMoreVram('ps5-pro'), true)
  assert.equal(needsMoreVram('series-x'), false)
  state.hardware.vramBytes = 12 * 2 ** 30
  assert.equal(needsMoreVram('ps5-pro'), false)
  state.hardware.vramBytes = null
  assert.equal(needsMoreVram('ps5-pro'), false)
})

test('undo restores the previous console and changed settings once', () => {
  reset({ console: 'series-x', values: { bvh_quality: 'high', vehicle_hd_count: '4', custom_note: 'x' } })
  captureConsoleUndo()
  assert.equal(consoleUndoAvailable(), true)
  const edit = consoleProfileEdit('ps5-pro')
  Object.assign(state.values, edit.settings)
  state.values.custom_note = 'x'
  state.config.launch.console = edit.launch.console
  const undo = takeConsoleUndo()
  assert.equal(consoleUndoAvailable(), false)
  assert.equal(undo.launch.console, 'series-x')
  assert.equal(undo.settings.bvh_quality, 'high')
  assert.equal(undo.settings.vehicle_hd_count, '4')
  assert.equal(Object.keys(undo.settings).length, 47)
  assert.equal(takeConsoleUndo(), undefined)
})
