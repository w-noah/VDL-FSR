import { activeConsoleProfile, consoleProfileEdit } from '../../console-profiles'
import { flashSaved } from '../../feedback'
import { t } from '../../i18n'
import { flushSettingWrites, saveConfig } from '../../persistence'
import { isFieldModified, tx } from '../../render'
import { applyUiScale, readUiScale, writeUiScale } from '../../scale'
import { state } from '../../state'
import { views } from '../../views'
import { bindingChanged } from './bindings'
import { resetBindingKey, resetBindings } from './keybinds'
import { settingsSections, type Section } from './sections'

export function changedSettings(sections: Section[]): Set<string> {
  const changed = new Set<string>()
  for (const section of sections) {
    for (const key of section.keys) {
      if (key === 'language') {
        if (state.config.language !== 'en') changed.add(key)
      } else if (key === 'hotkeyLanguage') {
        if (state.config.hotkeyLanguage !== 'auto') changed.add(key)
      } else if (key === 'uiScale') {
        if (readUiScale() !== 'auto') changed.add(key)
      } else if (key === 'rememberWindowState') {
        if (state.config.rememberWindowState === false) changed.add(key)
      } else if (key === 'shaderReplace') {
        if (state.config.paths[key]) changed.add(key)
      } else if (key === 'desktopShortcut') {
        // Action row, not a stored preference.
      } else if (key === 'bindings') {
        // Entry row, not a stored preference.
      } else if (key.startsWith('bindings.')) {
        if (bindingChanged(state.bindingsState, key.slice('bindings.'.length))) changed.add(key)
      } else if ((state.definitions.has(key) || Object.hasOwn(state.boot.defaultLaunch, key)) && isFieldModified(key)) {
        changed.add(key)
      }
    }
  }
  return changed
}

type ResetHooks = {
  changeLanguage: (value: string) => Promise<void>
  changePath: (key: 'bindings' | 'shaderReplace', value: string) => Promise<boolean>
}

function confirmSection(label: string): Promise<boolean> {
  const dialog = document.createElement('dialog')
  dialog.className = 'version-picker reset-section-dialog'
  dialog.setAttribute('aria-labelledby', 'reset-heading')
  dialog.innerHTML = `<form method="dialog">
    <h2 id="reset-heading">${tx('Reset {0} to defaults?', t(label))}</h2>
    <div class="version-actions">
      <button type="submit" value="cancel" class="btn" autofocus>${tx('Cancel')}</button>
      <button type="submit" value="reset" class="btn primary">${tx('Reset section')}</button>
    </div>
  </form>`
  document.body.append(dialog)
  return new Promise(resolve => {
    dialog.addEventListener('close', () => {
      dialog.remove()
      resolve(dialog.returnValue === 'reset')
    }, { once: true })
    dialog.showModal()
  })
}

export async function resetActiveSettingsTab(hooks: ResetHooks): Promise<void> {
  const sections = settingsSections(state.definitions.values())
  const section = sections.find(item => item.id === state.settingsTab)!
  if (state.changedOnly || !await confirmSection(section.label)) return
  if (state.tab !== 'Settings' || state.settingsTab !== section.id) return
  const changed = changedSettings(sections)
  const keys = section.keys.filter(key => changed.has(key))
  const bindingReset = keys.some(key => key.startsWith('bindings.'))
  if (section.id === 'graphics' && activeConsoleProfile() === 'ps5-pro') {
    // Restore curated Pro overrides before clearing the Graphics section.
    const { settings } = consoleProfileEdit(state.boot.defaultLaunch.console)
    for (const [key, value] of Object.entries(settings)) {
      if (value === 'default') delete state.values[key]
      else state.values[key] = value
      state.pendingSettingWrites[key] = value
    }
  }
  let launchChanged = false
  for (const key of keys) {
    if (Object.hasOwn(state.boot.defaultLaunch, key)) {
      Object.assign(state.config.launch, { [key]: state.boot.defaultLaunch[key as keyof typeof state.boot.defaultLaunch] })
      launchChanged = true
    } else if (state.definitions.has(key)) {
      delete state.values[key]
      state.pendingSettingWrites[key] = 'default'
    }
  }
  const label = t('{0} reset', t(section.label))
  const writes: Promise<void>[] = [flushSettingWrites(label)]
  if (launchChanged) writes.push(saveConfig(label))
  views.drawSettingsTabContent()
  await Promise.all(writes)
  if (bindingReset) await resetBindings()
  for (const key of keys) {
    if (key.startsWith('bindings.')) continue
    if (!state.definitions.has(key) && !Object.hasOwn(state.boot.defaultLaunch, key)) await resetSetting(key, hooks)
  }
}

export async function resetSetting(key: string, hooks: ResetHooks): Promise<void> {
  if (key.startsWith('bindings.')) {
    await resetBindingKey(key.slice('bindings.'.length))
    return
  }
  if (key === 'language') return hooks.changeLanguage('en')
  if (key === 'hotkeyLanguage') {
    state.config.hotkeyLanguage = 'auto'
    await saveConfig()
    flashSaved(t('Saved'))
  }
  if (key === 'shaderReplace') {
    await hooks.changePath(key, '')
    return
  }
  if (key === 'rememberWindowState') {
    await saveConfig(undefined, { key, value: true })
    flashSaved(t('Saved'))
  } else if (key === 'uiScale') {
    writeUiScale('auto')
    await applyUiScale()
    flashSaved(t('Saved'))
  }
  views.drawSettingsTabContent()
}
