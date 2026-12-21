import { actionbar, updateActionbar, updateTopbarLiveChip } from './actionbar'
import { setPlayWhenDone } from './preparation'
import { icons, pathsReady } from './controls'
import { flashCopied, renderNotice, setNotice, updateSyncPill } from './feedback'
import { getLanguage, setLanguage, t } from './i18n'
import { launchOverlayHtml, syncLaunchOverlay } from './launchOverlay'
import { logsPage, renderLogActions, runLogAction } from './pages/logs'
import { modsPage, refreshMods, runModAction } from './pages/mods'
import { playHeading, playPage, updateFactsBar, updateQuickGraphics, updateShaderDrawer } from './pages/play'
import { refreshSaveSources, runSaveAction, savesPage } from './pages/saves'
import {
  drawSettingsTabContent,
  flushPendingWrites,
  refreshSettingsViewPreservingFocus,
  resetActiveSettingsTab,
  resetSetting,
  selectSettingsSection,
  syncSettingsCounts,
  settingsPage,
} from './pages/settings'
import {
  closeKeybinds, openKeybinds, reloadBindings, resetBindings,
} from './pages/settings/keybinds'
import {
  refreshRuntimes,
  runRuntimeAction,
  systemPage,
} from './pages/system'
import { changePath, pickPath, refreshReady } from './paths'
import { refreshSettings, saveConfig, undoConsoleProfile } from './persistence'
import { el, isBusyProcess, larpRootDir, replaceContent, selectedRuntimes, tx } from './render'
import { state } from './state'
import { type ProcessKind, type Tab } from './types'
import { esc } from './ui'
import { connectViews, type Page } from './views'
import { invoke } from '@tauri-apps/api/core'
import { onCheckUpdateClick, refreshUpdateButton, renderUpdateButton } from './update'
import { LAUNCHER_VERSION_LABEL } from './version'
import { getCurrentWindow } from '@tauri-apps/api/window'

const pages: Record<Tab, { label: string; icon: string; page: Page }> = {
  Play: { label: 'Play', icon: icons.play, page: playPage },
  Settings: { label: 'Settings', icon: icons.settings, page: settingsPage },
  Saves: { label: 'Saves', icon: icons.folder, page: savesPage },
  Mods: { label: 'Mods', icon: icons.mods, page: modsPage },
  System: { label: 'Runtimes', icon: icons.runtimes, page: systemPage },
  Logs: { label: 'Logs', icon: icons.console, page: logsPage },
}

const app = document.querySelector<HTMLDivElement>('#app')!

function getPageTitleHtml(): string {
  if (state.tab === 'Play') return renderUpdateButton()
  return esc(t(pages[state.tab].label))
}

function getTopbarSubtitle(): string {
  switch (state.tab) {
    case 'Play':
      return playHeading()[1]
    case 'System':
      return ''
    case 'Settings':
      return state.process?.active && state.process.kind === 'play' ? t('Changes here apply the next time you start the game. Press F10 in game to change settings now.') : ''
    case 'Mods':
      return t('Changes apply the next time you play.')
    case 'Saves':
      return t('VDL-FSR backs up your saves before every import or update.')
    case 'Logs':
      return ''
  }
}

function updateSystemBadge(): void {
  const badge = el('nav-badge-system')
  const tab = el('tab-System')
  if (!badge || !tab) return
  const runtimes = state.runtimesChecked ? selectedRuntimes().pending.length : 0
  badge.hidden = runtimes === 0
  badge.textContent = String(runtimes)
  if (badge.hidden) {
    tab.title = t('Runtimes')
    tab.removeAttribute('aria-description')
  } else {
    const detail = t('Runtimes pending · {0}', runtimes)
    tab.title = t('Runtimes') + ' · ' + detail
    tab.setAttribute('aria-description', detail)
  }
}

function updateChrome(): void {
  for (const btn of document.querySelectorAll<HTMLButtonElement>('.tabbar [role="tab"][data-tab]')) {
    const selected = btn.dataset.tab === state.tab
    btn.setAttribute('aria-selected', String(selected))
    btn.tabIndex = selected ? 0 : -1
  }

  updateSystemBadge()

  const consoleDot = el('nav-dot-console')
  if (consoleDot) consoleDot.hidden = !state.process?.active

  updateActionbar()
  syncLaunchOverlay()
  if (state.tab !== 'Play') el('play-facts')?.setAttribute('hidden', '')
  const titleEl = el('topbar-title')
  const metaEl = el('topbar-meta')
  if (titleEl) {
    titleEl.innerHTML = getPageTitleHtml()
    refreshUpdateButton()
  }
  if (metaEl) metaEl.textContent = getTopbarSubtitle()
  const badge = el('header-badge')
  if (badge) {
    const playing = state.process?.active
    badge.classList.toggle('is-live', !!playing)
    badge.classList.toggle('is-ready', state.ready && !playing)
    const dot = el('header-dot')
    if (dot) dot.className = 'dot ' + (playing ? 'live' : state.ready ? 'ok' : 'warn')
    const text = el('header-badge-text')
    if (text) text.textContent = playing ? t('Running') : state.ready ? t('Ready') : t('Finish setup to play')
  }

  pages[state.tab].page.update?.()
  updateSyncPill()

  for (const btn of document.querySelectorAll<HTMLButtonElement>('[data-process]')) {
    const kind = btn.dataset.process as ProcessKind
    const valid = pathsReady(kind, state.pathStates) && (kind !== 'shaders' || state.ready)
    btn.disabled = isBusyProcess() || state.runtimeBusy || !!state.setupBusy || !valid
    if (kind === 'shaders') {
      btn.title = valid ? t("Translate and cache the game's shaders ahead of play") : t('Finish setup on the Play page first')
    }
  }
  for (const btn of document.querySelectorAll<HTMLButtonElement>('[data-runtime]')) {
    btn.disabled = isBusyProcess() || state.runtimeBusy || !!state.setupBusy || btn.dataset.unavailable === 'true'
  }
}

function renderPane(): void {
  const canvas = el('canvas')
  const pane = el('pane')
  if (!canvas || !pane) return

  canvas.classList.toggle('is-console', state.tab === 'Logs')
  canvas.dataset.tab = state.tab
  pane.setAttribute('aria-labelledby', 'tab-' + state.tab)

  const { page } = pages[state.tab]
  const html = page.render()
  if (page.restoreFocus) replaceContent(pane, html)
  else pane.innerHTML = html
  page.mounted?.()

  updateChrome()
}

async function launchProcess(kind: ProcessKind, playAfter = false): Promise<void> {
  if (isBusyProcess() || state.setupBusy || state.runtimeBusy || state.modsBusy) return
  if (!pathsReady(kind, state.pathStates)) return
  if (kind === 'play') {
    state.launchStartedAt = Date.now()
    state.launchRunningAt = null
    state.launchSeenActive = false
  }
  state.starting = true
  let invoked = false
  updateChrome()

  try {
    const edit = state.cacheEdit
    if (edit && !await edit.saved) {
      if (state.cacheEdit === edit) state.cacheEdit = undefined
      return
    }
    await flushPendingWrites()
    if (edit !== state.cacheEdit) return
    if (!pathsReady(kind, state.pathStates)) return
    setNotice()
    if (kind === 'shaders') setPlayWhenDone(playAfter)
    await invoke<void>('start_process', { config: state.config, kind, changes: {} })
    invoked = true
  } catch (error) {
    if (kind === 'shaders') setPlayWhenDone(false)
    state.telemetry.startedAt = null
    setNotice(error, true)
  } finally {
    if (kind === 'play' && !invoked) {
      state.launchStartedAt = null
      state.launchRunningAt = null
      state.launchSeenActive = false
    }
    state.starting = false
    updateChrome()
  }
}

async function stopProcess(): Promise<void> {
  if (state.stopping || !state.process?.active) return
  setPlayWhenDone(false)
  state.launchStartedAt = null
  state.launchRunningAt = null
  state.launchSeenActive = false
  state.stopping = true
  updateChrome()
  try {
    await invoke<void>('stop_process')
  } catch (error) {
    state.stopping = false
    setNotice(error, true)
    updateChrome()
  }
}

function normalizeTab(value: string): Tab {
  switch (value) {
    case 'Setup':
    case 'Runtimes': return 'System'
    case 'Console': return 'Logs'
    case 'Play':
    case 'Settings':
    case 'Saves':
    case 'Mods':
    case 'System':
    case 'Logs': return value
    default: return 'Play'
  }
}

function selectTab(destination: string, focus = false): void {
  const next = normalizeTab(destination)
  if (state.tab !== next) {
    state.tab = next
    state.capturingBind = null
    if (state.tab === 'Mods') state.mods = undefined
    if (state.notice && !state.notice.error) setNotice()
    renderPane()
    const canvas = el('canvas')
    if (canvas) canvas.scrollTop = 0
    if (state.tab === 'Settings' || state.tab === 'Play') void refreshSettings()
    if (state.tab === 'System' && !state.runtimeBusy) void refreshRuntimes()
    if (state.tab === 'Saves') void refreshSaveSources()
    if (state.tab === 'Mods') void refreshMods()
  }
  if (focus) el('tab-' + next)?.focus()
}

async function runAction(name: string, triggerBtn?: HTMLButtonElement): Promise<void> {
  switch (name) {
    case 'check-update':
      onCheckUpdateClick()
      break
    case 'mods-refresh':
    case 'mods-open':
    case 'mods-clear':
    case 'mods-browse':
      await runModAction(name, triggerBtn)
      break
    case 'dismiss-shader-result':      state.shaderResult = undefined
      updateShaderDrawer()
      break
    case 'dismiss-notice':
      setNotice()
      break
    case 'notice-open-runtimes':
      selectTab('System', true)
      break
    case 'notice-open-setup':
      selectTab('System', true)
      break
    case 'notice-pick-game':
      await pickPath('gameDir')
      break
    case 'notice-open-graphics':
      selectSettingsSection('graphics', selectTab)
      break
    case 'prepare-play':
      if (!state.ready || isBusyProcess()) return
      await launchProcess('shaders', true)
      break
    case 'topbar-launch':
      if (state.process?.active) await stopProcess()
      else await launchProcess('play')
      break
    case 'stop-process':
    case 'cancel-launch':
      await stopProcess()
      break
    case 'rail-status':
      if (state.runtimeBusy) selectTab('System', true)
      else if (state.process?.active || state.process?.failed) selectTab('Logs')
      else selectTab('Play')
      break
    case 'win-min':
      await getCurrentWindow().minimize()
      break
    case 'win-max':
      await getCurrentWindow().toggleMaximize()
      await syncWindowMaxState()
      break
    case 'win-close':
      await getCurrentWindow().close()
      break
    case 'reload-settings':
      await refreshSettings(true)
      break
    case 'reset-tab':
      await resetActiveSettingsTab({ changeLanguage, changePath })
      break
    case 'reset-setting':
      if (triggerBtn?.dataset.revertKey) await resetSetting(triggerBtn.dataset.revertKey, { changeLanguage, changePath })
      break
    case 'undo-console-profile':
      undoConsoleProfile()
      break
    case 'changed-filter':
      state.changedOnly = !state.changedOnly
      state.keybindsOpen = false
      state.capturingBind = null
      drawSettingsTabContent()
      el('canvas')?.scrollTo(0, 0)
      break
    case 'open-keybinds':
      openKeybinds()
      break
    case 'close-keybinds':
      closeKeybinds()
      break
    case 'reload-bindings':
      await reloadBindings()
      break
    case 'reset-bindings':
      await resetBindings()
      break
    case 'refresh-runtimes':
      await refreshRuntimes()
      break
    case 'copy-runtime-dir': {
      const dir = larpRootDir()
      if (!dir) break
      await navigator.clipboard.writeText(dir)
      setNotice(t('Copied runtime directory path.'))
      break
    }
    case 'copy-diagnostics':
    case 'jump-latest':
    case 'copy-logs':
    case 'clear-logs':
      await runLogAction(name, triggerBtn)
      break
    case 'open-cache': {
      const edit = state.cacheEdit
      if (edit) {
        const saved = await edit.saved
        if (state.cacheEdit !== edit) return
        state.cacheEdit = undefined
        if (!saved || state.config.paths.cacheDir !== edit.value) return
      } else if (state.cacheWrite) {
        try { await state.cacheWrite.done } catch { return }
        await refreshReady()
        if (state.pathStates.cacheDir.state !== 'ok') return
        if (state.cacheEdit) return
      }
      if (triggerBtn?.isConnected === false) return
      await invoke<void>('open_cache', { path: state.config.paths.cacheDir })
      break
    }
    case 'open-logs':
      await invoke<void>('open_logs')
      break
    case 'open-game':
      try {
        await invoke<void>('open_folder', { path: state.config.paths.gameDir })
      } catch (error) {
        setNotice(String(error), true)
      }
      break
    case 'show-saves':
      if (state.pathStates.dataDir.state !== 'ok') {
        selectSettingsSection('game', selectTab, 'dataDir')
      } else {
        selectTab('Saves')
        el('saves-heading')?.focus()
        el('saves-heading')?.scrollIntoView({ block: 'start' })
      }
      break
    case 'saves-refresh':
    case 'saves-backup':
    case 'saves-restore':
    case 'saves-open':
    case 'saves-browse':
    case 'saves-import':
      await runSaveAction(name, triggerBtn)
      break
  }
}

async function syncWindowMaxState(): Promise<void> {
  try {
    const maximized = await getCurrentWindow().isMaximized()
    const frame = el('app-frame')
    if (frame) frame.classList.toggle('is-maximized', maximized)
    const btn = el<HTMLButtonElement>('win-max-btn')
    if (btn) {
      btn.innerHTML = maximized ? icons.winRestore : icons.winMax
      btn.setAttribute('aria-label', maximized ? t('Restore window') : t('Maximize window'))
      btn.title = maximized ? t('Restore') : t('Maximize')
    }
  } catch {
    // Ignore when running outside Tauri window context
  }
}

function mountShell(): void {
  state.tab = normalizeTab(state.tab)
  app.innerHTML = `
    <div class="app-frame" id="app-frame">
      <div class="titlebar" data-tauri-drag-region>
        <span class="titlebar-brand" data-tauri-drag-region><span class="brandmark" data-tauri-drag-region>${icons.logo}</span>VDL-FSR <span class="titlebar-brand-sub">AMD · FSR 4</span><span class="titlebar-version">${LAUNCHER_VERSION_LABEL}</span></span>
        <div class="win-controls" role="group" aria-label="${tx('Window controls')}">
          <button type="button" class="win-btn" data-action="win-min" title="${tx('Minimize')}" aria-label="${tx('Minimize window')}">${icons.winMin}</button>
          <button type="button" class="win-btn" id="win-max-btn" data-action="win-max" title="${tx('Maximize')}" aria-label="${tx('Maximize window')}">${icons.winMax}</button>
          <button type="button" class="win-btn close" data-action="win-close" title="${tx('Close')}" aria-label="${tx('Close window')}">${icons.winClose}</button>
        </div>
      </div>

      <nav class="tabbar" role="tablist" aria-label="${tx('Primary views')}">
        ${Object.entries(pages).map(
          ([id, item]) => `
          <button type="button" class="tab-item" id="tab-${id}" role="tab"
            data-tab="${id}" title="${tx(item.label)}" aria-controls="pane" aria-selected="${id === state.tab}">
            <span class="tab-icon">${item.icon}</span>
            <span class="tab-label">${tx(item.label)}</span>
            <span class="nav-meta">
              ${id === 'System' ? '<span class="nav-pill" id="nav-badge-system" aria-hidden="true" hidden>0</span>' : ''}
              ${id === 'Logs' ? '<span class="dot live" id="nav-dot-console" hidden></span>' : ''}
            </span>
          </button>`,
        ).join('')}
      </nav>

      <main class="canvas" id="canvas">
        <div class="canvas-inner">
          <header class="page-head">
            <div class="page-head-copy">
              <h1 class="page-title" id="topbar-title">${renderUpdateButton()}</h1>
              <p class="page-meta" id="topbar-meta"></p>
            </div>
            <div class="page-head-actions">
              ${renderLogActions()}
              <div class="header-badge" id="header-badge">
                <span class="dot" id="header-dot"></span>
                <span id="header-badge-text">AMD Radeon</span>
              </div>
            </div>
            <div class="facts-bar" id="play-facts" hidden></div>
          </header>
          <div class="notice" id="notice" role="status" hidden></div>
          <div id="pane" role="tabpanel"></div>
        </div>
      </main>

      ${actionbar()}
      ${launchOverlayHtml()}
    </div>`

  el<HTMLInputElement>('play-after')!.onchange = event => {
    setPlayWhenDone((event.target as HTMLInputElement).checked)
    updateChrome()
  }
}

async function changeLanguage(value: string): Promise<void> {
  const scroll = el('canvas')?.scrollTop ?? 0
  const preference = await setLanguage(value, state.boot.systemLanguage)
  if (!preference) return
  state.config.language = preference
  state.saveFlashText = ''
  if (state.notice && !state.notice.error) state.notice = undefined
  mountShell()
  renderPane()
  renderNotice()
  void syncWindowMaxState()
  const canvas = el('canvas')
  if (canvas) canvas.scrollTop = scroll
  el('launcher-language')?.focus({ preventScroll: true })
  void saveConfig().catch(() => { /* saveConfig already reports errors. */ })
}

connectViews({
  renderPane,
  updateChrome,
  updateTopbarLiveChip,
  updateQuickGraphics,
  updateFactsBar,
  drawSettingsTabContent,
  syncSettingsCounts,
  refreshSettingsViewPreservingFocus,
})

export {
  app,
  changeLanguage,
  getTopbarSubtitle,
  launchProcess,
  mountShell,
  renderPane,
  runAction,
  selectTab,
  syncWindowMaxState,
  updateChrome,
  updateSystemBadge,
  updateTopbarLiveChip,
}
