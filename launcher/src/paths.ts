import { gameTabPathKeys, pathFields, pathsReady } from './controls'
import { setNotice } from './feedback'
import { t } from './i18n'
import { refreshSaveSources } from './pages/saves'
import { drawSettingsTabContent, flushPendingWrites } from './pages/settings'
import { refreshRuntimes } from './pages/system'
import { refreshSettings, saveConfig } from './persistence'
import { el, pathIndicator } from './render'
import { state, type CacheEdit } from './state'
import { type Paths } from './types'
import { views } from './views'
import { invoke } from '@tauri-apps/api/core'
import { open } from '@tauri-apps/plugin-dialog'

async function refreshReady(): Promise<void> {
  const allKeys: (keyof Paths)[] = ['gameDir', 'larpExe', 'dataDir', 'cacheDir', 'bindings', 'shaderReplace']
  const snapshot = allKeys.map(k => state.config.paths[k])

  const game = state.config.paths.gameDir
  const results = await Promise.allSettled(
    allKeys.map((key, i) => key === 'gameDir' && snapshot[i] && !state.ready
      ? invoke<string | null>('inspect_game_dir', { path: game })
      : invoke<void>('check_path', { key, path: snapshot[i] })),
  )

  if (allKeys.some((k, i) => state.config.paths[k] !== snapshot[i])) return

  const wasReady = state.ready
  allKeys.forEach((key, i) => {
    const field = pathFields.find(f => f.key === key)!
    const raw = snapshot[i]
    const res = results[i]
    if (res.status === 'fulfilled') {
      if (field.optional && !raw) {
        state.pathStates[key] = { state: 'optional', detail: key === 'shaderReplace' ? 'Auto' : 'Optional' }
      } else {
        state.pathStates[key] = { state: 'ok', detail: field.optional ? 'Active' : 'Ready' }
        if (key === 'gameDir' && res.value) state.pathStates[key].version = res.value
      }
    } else {
      const reason = String(res.reason ?? 'Invalid path')
      state.pathStates[key] = {
        state: raw ? 'error' : 'missing',
        detail: raw ? reason : 'Not set',
      }
    }
  })

  state.ready = pathsReady('play', state.pathStates)
  if (state.tab === 'Play' && wasReady !== state.ready) {
    views.renderPane()
  } else if (state.tab === 'Play') {
    // The setup card stays mounted while paths are missing, so update its rows in place.
    if (!state.ready) syncPathRows()
    views.updateFactsBar()
    views.updateChrome()
  } else {
    if (state.tab === 'Settings' && state.settingsTab === 'advanced') drawSettingsTabContent()
    if (state.tab === 'Settings' && (state.settingsTab === 'game' || state.changedOnly)) {
      syncPathRows()
    }
    views.updateChrome()
  }
}

function syncPathRows(): void {
  for (const key of gameTabPathKeys) {
    const status = pathIndicator(key)
    const dot = el('path-dot-' + key)
    const label = el('path-state-' + key)
    if (dot) dot.className = status.dot
    if (label) {
      label.className = status.label
      label.textContent = status.detail
    }
    el('path-' + key)?.setAttribute('aria-invalid', String(status.invalid))
  }
}

function changePath(key: keyof Paths, value: string): Promise<boolean> {
  if (key !== 'cacheDir') return savePath(key, value)
  // The input's change event runs on blur, before Open receives its click.
  const edit: CacheEdit = { value }
  state.cacheEdit = edit
  edit.saved = savePath(key, value, edit)
  return edit.saved
}

async function savePath(key: keyof Paths, value: string, edit?: CacheEdit): Promise<boolean> {
  const previous = state.config.paths[key]
  const original = el<HTMLInputElement>('path-' + key)
  const syncInput = (next: string) => {
    const input = edit ? el<HTMLInputElement>('path-cacheDir') : original
    if (input) input.value = input.title = next
  }
  const pending = edit && state.cacheWrite
  if (edit && pending) {
    try {
      await pending.done
    } catch {
      if (edit !== state.cacheEdit) return false
      if (value === pending.value) {
        syncInput(edit.value = state.config.paths.cacheDir)
        return false
      }
    }
    if (edit !== state.cacheEdit) return false
  }
  if (value === (edit ? state.config.paths.cacheDir : previous)) {
    if (edit) {
      syncInput(value)
      await refreshReady()
      return edit === state.cacheEdit && state.pathStates.cacheDir.state === 'ok'
    }
    return true
  }
  let saved = false
  try {
    await invoke<void>('check_path', { key, path: value })
    if (edit && edit !== state.cacheEdit) return false
    if ((key === 'dataDir' || key === 'gameDir') && !edit) {
      await flushPendingWrites()
    }
    if (!edit && key !== 'larpExe' && key !== 'gameDir') state.config.paths[key] = value
    if (key === 'dataDir') {
      state.saveSourcesRequest++
      state.saveSources = null
      if (state.tab === 'Saves') {
        views.renderPane()
        void refreshSaveSources()
      }
    }
    syncInput(value)
    setNotice()
    const label = pathFields.find(f => f.key === key)?.label
    if (edit) {
      const done = saveConfig(label, { key: 'cacheDir', value })
      state.cacheWrite = { value, done }
      try {
        await done
      } finally {
        state.cacheWrite = undefined
        if (!state.cacheEdit) syncInput(state.config.paths.cacheDir)
      }
    } else if (key === 'larpExe' || key === 'gameDir') {
      await saveConfig(label, { key, value })
    } else {
      await saveConfig(label)
    }
    saved = true
    if (edit && edit !== state.cacheEdit) return false

    if (key === 'dataDir') {
      state.settingsRequest++
      state.values = {}
      await refreshSettings()
      if (previous) {
        setNotice(t('Data folder changed. Your saves remain in "{0}". Open Saves to import them here.', previous))
      }
    }
    if (key === 'larpExe') {
      state.packages = []
      state.runtimesChecked = false
      state.runtimeRequest++
      void refreshRuntimes(state.tab === 'System')
    }
    if (state.tab === 'Settings' && !edit) drawSettingsTabContent()
    await refreshReady()
    return !edit || state.pathStates.cacheDir.state === 'ok'
  } catch (error) {
    if (edit && edit !== state.cacheEdit) return false
    if (edit && !saved) syncInput(edit.value = state.config.paths.cacheDir)
    else if (!edit && state.config.paths[key] === previous) syncInput(previous)
    setNotice(error, true)
    return false
  }
}

async function pickPath(key: keyof Paths): Promise<boolean | undefined> {
  if (key === 'larpExe' && state.boot?.platform && !state.boot.platform.pickers.some(([id]) => id === key)) return
  const before = key === 'cacheDir' ? state.cacheEdit : undefined
  const field = pathFields.find(f => f.key === key)
  const ext = field?.ext
  const current = state.config.paths[key]
  const chosen = await open({
    title: t('Select {0}', t(field?.label ?? '')),
    directory: !ext,
    multiple: false,
    defaultPath: current || undefined,
    filters: ext ? [{ name: t('{0} files', ext.toUpperCase()), extensions: [ext] }] : undefined,
  })
  if (key === 'cacheDir' && state.cacheEdit !== before) return
  if (typeof chosen !== 'string') return
  if (chosen === current && (key === 'gameDir' || key === 'larpExe')) {
    await refreshReady()
    return state.pathStates[key].state === 'ok'
  }
  return changePath(key, chosen)
}

export { changePath, pickPath, refreshReady }
