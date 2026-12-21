import { icons, launchFields, settingsTabs } from '../controls'
import { setNotice, updateSyncPill } from '../feedback'
import { t } from '../i18n'
import { flushSettingWrites, saveConfig } from '../persistence'
import {
  el, focusPath, formatChoiceLabel, formatSliderReadout, launchChoiceLabel, replaceContent, settingValue, tx,
} from '../render'
import { state } from '../state'
import type { LaunchOptions, SettingsTab } from '../types'
import { esc } from '../ui'
import { type Page, views } from '../views'
import { renderKeybindsPage } from './settings/keybinds'
import { renderSection } from './settings/rows'
import { settingsSections } from './settings/sections'
import { changedSettings } from './settings/defaults'

export { resetActiveSettingsTab, resetSetting } from './settings/defaults'

async function flushPendingWrites(): Promise<void> {
  const previousFailure = state.lastSaveFailure
  while (true) {
    void flushSettingWrites()
    const pending = [state.configQueue, state.settingsQueue]
    await Promise.all(pending)
    if (pending[0] === state.configQueue && pending[1] === state.settingsQueue &&
        state.settingFlushTimer === undefined) break
  }
  if (state.lastSaveFailure && state.lastSaveFailure !== previousFailure) throw state.lastSaveFailure.error
}

function syncSliderInPlace(key: string): void {
  const current = settingValue(key)
  const slider = document.querySelector<HTMLInputElement>(`input[data-slider="${CSS.escape(key)}"]`)
  if (!slider) return
  const sl = formatSliderReadout(key, current)
  slider.value = String(sl.index)
  slider.setAttribute('aria-valuetext', sl.text)
  slider.style.setProperty('--fill', `${sl.pct}%`)
  slider.classList.toggle('is-default', sl.isDefault)
  const readout = el('slider-readout-' + key)
  if (readout) {
    readout.textContent = sl.text
    readout.classList.toggle('is-default', sl.isDefault)
  }
  syncSettingsCounts()
}

function refreshSettingsViewPreservingFocus(): void {
  if (state.tab === 'Play') {
    views.updateQuickGraphics()
    return
  }
  if (state.tab !== 'Settings') return
  drawSettingsTabContent()
}

function setLaunchOptionValue(key: keyof LaunchOptions, value: string | boolean | number | null): void {
  Object.assign(state.config.launch, { [key]: value })
  const field = launchFields.find(f => f.key === key)
  const label = key === 'resolution' ? t('Resolution') : t(field?.label ?? key)
  const choice = field?.choices?.find(([id]) => id === String(value))
  const valStr = choice ? launchChoiceLabel(choice[1])
    : typeof value === 'boolean' ? (value ? t('On') : t('Off'))
    : value == null ? t('Default') : formatChoiceLabel(String(value))
  void saveConfig(`${label}: ${valStr}`).catch(() => undefined)
  refreshSettingsViewPreservingFocus()
}

function handleLaunchInput(target: HTMLInputElement | HTMLSelectElement, key: keyof LaunchOptions): void {
  if (!target.reportValidity()) return
  const field = launchFields.find(f => f.key === key)
  let value: string | boolean | number | null = target.value
  if (target instanceof HTMLInputElement) {
    if (target.type === 'checkbox') value = target.checked
    else if (target.type === 'number') value = target.value === '' ? null : target.valueAsNumber
  } else if (key === 'subrenderWorkers') {
    value = Number(target.value)
  }
  if (
    typeof value === 'number' &&
    (!Number.isFinite(value) || (field?.control === 'integer' && !Number.isSafeInteger(value)))
  ) {
    setNotice(t('Enter a valid number for {0}.', t(field?.label ?? key)), true)
    return
  }
  setLaunchOptionValue(key, value)
}

function renderSettings(): string {
  return `<div class="settings-shell">
    <div class="settings-tools">
      <button type="button" class="btn sm" id="changed-filter" data-action="changed-filter" aria-pressed="${state.changedOnly}">
        ${tx('Changed')} <b id="changed-count"></b>
      </button>
      <button type="button" class="btn sm ghost" id="reset-tab-btn" data-action="reset-tab"
        title="${tx('Reset section')}" aria-label="${tx('Reset section')}">
        ${icons.revert}<span>${tx('Reset section')}</span>
      </button>
      <span class="sync-pill" id="settings-sync-pill" role="status"></span>
    </div>
    <div class="settings-layout">
      <div class="settings-sections" role="tablist" aria-orientation="vertical" aria-label="${tx('Settings categories')}">
        ${settingsTabs.map(({ id, label }) => `<button type="button" role="tab" id="category-${id}"
          aria-controls="settings-content" data-settings-tab="${id}">
          <span>${tx(label)}</span>
          <b id="changed-${id}"></b>
        </button>`).join('')}
      </div>
      <div class="settings-content" id="settings-content"></div>
    </div>
  </div>`
}

export function syncSettingsCounts(): void {
  if (!el('settings-content')) return
  const sections = settingsSections(state.definitions.values())
  const changed = changedSettings(sections)
  const filtering = state.changedOnly
  el('changed-count')!.textContent = String(changed.size)
  el('changed-filter')!.setAttribute('aria-pressed', String(state.changedOnly))
  const reset = el<HTMLButtonElement>('reset-tab-btn')!
  reset.hidden = filtering
  for (const { id, keys } of sections) {
    const btn = el('category-' + id)!
    const count = keys.filter(key => changed.has(key)).length
    const active = id === state.settingsTab
    btn.tabIndex = active ? 0 : -1
    btn.setAttribute('aria-selected', String(active && !filtering))
    const badge = el('changed-' + id)!
    badge.textContent = String(count)
    badge.hidden = count === 0
    badge.setAttribute('aria-label', t('{0} changed', count))
    if (active) reset.disabled = !count
  }
  for (const row of document.querySelectorAll<HTMLElement>('#settings-content [data-row-key]')) {
    row.classList.toggle('is-modified', changed.has(row.dataset.rowKey!))
  }
}

function decorateRow(row: HTMLElement, key: string): void {
  const cell = row.querySelector<HTMLElement>('.setting-control-cell')
  if (!cell || ['desktopShortcut', 'version', 'importSaves', 'nrEnabled', 'bindings'].includes(key)) return
  const existing = cell.querySelector<HTMLButtonElement>('.revert-btn')
  if (existing) {
    if (key !== 'frame_generator' || !state.hardwarePending) existing.disabled = false
    return
  }
  const label = row.querySelector<HTMLElement>('.setting-label')
  const title = tx('Reset {0}', label?.textContent ?? key)
  cell.insertAdjacentHTML('afterbegin', `<button type="button" class="btn sm icon-only ghost revert-btn"
    data-action="reset-setting" data-revert-key="${esc(key)}" title="${title}" aria-label="${title}">${icons.revert}</button>`)
}

function drawSettingsTabContent(): void {
  const host = el('settings-content')
  if (!host) return
  if (state.keybindsOpen) {
    // The keybinds subpage replaces the section list but keeps the tools and
    // category strip so the player can leave without losing the tab.
    host.setAttribute('role', 'region')
    host.setAttribute('aria-label', t('Keybinds'))
    const wasEditing = host.contains(document.activeElement)
    replaceContent(host, renderKeybindsPage())
    if (wasEditing && document.activeElement === document.body) {
      el('keybinds-back')?.focus({ preventScroll: true })
    }
    syncSettingsCounts()
    updateSyncPill()
    return
  }
  const filtering = state.changedOnly
  const sections = settingsSections(state.definitions.values())
  const changed = state.changedOnly ? changedSettings(sections) : undefined
  const fragment = document.createDocumentFragment()
  for (const section of sections) {
    if (!filtering && section.id !== state.settingsTab) continue
    if (changed && !section.keys.some(key => changed.has(key))) continue
    const block = document.createElement('section')
    block.className = 'settings-group'
    block.innerHTML = renderSection(section, filtering)
    for (const row of block.querySelectorAll<HTMLElement>('.setting-row')) {
      const key = row.dataset.rowKey ?? row.dataset.pathRow!
      if (changed && !changed.has(key)) {
        row.remove()
        continue
      }
      row.dataset.rowKey = key
      decorateRow(row, key)
    }
    if (filtering) {
      if (!block.querySelector('.setting-row')) continue
      for (const group of block.querySelectorAll('.adv-section, details, .flat-rows')) {
        if (!group.querySelector('.setting-row')) group.remove()
      }
      for (const details of block.querySelectorAll('details')) details.open = true
      block.insertAdjacentHTML('afterbegin', `<h2>${esc(t(section.label))}</h2>`)
    }
    fragment.append(block)
  }
  if (!fragment.childElementCount) {
    const empty = document.createElement('div')
    empty.className = 'empty-state'
    empty.setAttribute('role', 'status')
    empty.textContent = t('All settings are at default.')
    fragment.append(empty)
  }
  host.setAttribute('role', filtering ? 'region' : 'tabpanel')
  host.setAttribute('aria-labelledby', filtering ? 'changed-filter' : 'category-' + state.settingsTab)
  const wasEditing = host.contains(document.activeElement)
  replaceContent(host, fragment)
  if (wasEditing && document.activeElement === document.body) {
    const fallback = filtering ? 'changed-filter' : 'category-' + state.settingsTab
    el(fallback)?.focus({ preventScroll: true })
  }
  syncSettingsCounts()
  updateSyncPill()
  if (host.querySelector('[data-process], [data-runtime]')) views.updateChrome()
}

export function selectSettingsSection(section: SettingsTab, selectTab: (tab: 'Settings') => void, path?: string): void {
  state.changedOnly = false
  state.keybindsOpen = false
  state.capturingBind = null
  state.settingsTab = path ? 'game' : section
  if (state.tab === 'Settings') drawSettingsTabContent()
  else selectTab('Settings')
  const canvas = el('canvas')
  if (canvas) canvas.scrollTop = 0
  el('category-' + state.settingsTab)?.scrollIntoView({ block: 'nearest', inline: 'center' })
  if (path) focusPath(path)
  else el('category-' + section)?.focus()
}

const settingsPage: Page = {
  render: renderSettings, mounted: drawSettingsTabContent,
}

export {
  drawSettingsTabContent,
  flushPendingWrites,
  handleLaunchInput,
  refreshSettingsViewPreservingFocus,
  setLaunchOptionValue,
  settingsPage,
  syncSliderInPlace,
}
