import type { DiagnosticLogLine, DiagnosticStatus } from './api/diagnostics'
import { listenForProcessStatus } from './api/launcherShell'
import { finishBootSplash, setBootPhase } from './bootSplash'
import { fovSetting, percentageKeys, titleSwitchOff } from './controls'
import { setNotice } from './feedback'
import { setLanguage } from './i18n'
import { type ModChange } from './mods'
import { editShortcut, setWindowPreference } from './pages/settings-launcher-rows'
import { appendLogs, refreshLogs, setAutoScroll, showProcessResult } from './pages/logs'
import { changeMods, refreshMods, setMod } from './pages/mods'
import {
  ingestLogMetrics,
  resetLiveMetrics,
  updateFactsBar,
  updateQuickGraphics,
  updateShaderDrawer,
} from './pages/play'
import { refreshSaveSources } from './pages/saves'
import {
  selectSettingsSection,
  drawSettingsTabContent,
  flushPendingWrites,
  syncSettingsCounts,
  handleLaunchInput,
  refreshSettingsViewPreservingFocus,
  setLaunchOptionValue,
  syncSliderInPlace,
} from './pages/settings'
import {
  drawRuntimeProgress,
  openRuntimeFolder,
  refreshRuntimes,
  runRuntimeAction,
} from './pages/system'
import {
  handleBindingChange, handleBindingClick, handleBindingKeydown, handleBindingMousedown,
  handleBindingRange, handleBindingToggle, handleBindingWheel, refreshBindings,
  suppressCapturedButton,
} from './pages/settings/keybinds'
import { changePath, pickPath, refreshReady } from './paths'
import { refreshNrState, setNrEnabled } from './nr'
import { refreshSettings, saveConfig, saveTitleSetting, applyConsoleProfile } from './persistence'
import { el, formatTimestamp, isRx9000, settingValue } from './render'
import { beginPreparation, finishPreparation } from './preparation'
import { applyUiScale, writeUiScale } from './scale'
import {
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
  updateTopbarLiveChip,
} from './shell'
import { state } from './state'
import {
  type Bootstrap,
  type Config,
  type Hardware,
  type LaunchOptions,
  type LogFilter,
  type Paths,
  type RuntimeProgress,
  type SettingsTab,
} from './types'
import { navigationIndex } from './ui'
import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import './theme.css'
import './app.css'

function wireEvents(): void {
  app.addEventListener('click', async event => {
    const target = event.target as HTMLElement

    const button = target.closest<HTMLButtonElement>('button')
    if (!button) return

    if (button.dataset.externalUrl) {
      void invoke('open_url', { url: button.dataset.externalUrl }).catch(error => setNotice(error, true))
      return
    }

    try {
      if (handleBindingClick(button)) return
      if (button.dataset.uiScale) {
        writeUiScale(button.dataset.uiScale)
        for (const b of document.querySelectorAll<HTMLButtonElement>('[data-ui-scale]')) {
          const selected = b.dataset.uiScale === button.dataset.uiScale
          b.setAttribute('aria-checked', String(selected))
          b.tabIndex = selected ? 0 : -1
        }
        if (state.changedOnly) drawSettingsTabContent()
        else syncSettingsCounts()
        await applyUiScale()
        return
      } else if (button.dataset.jumpSettings || button.dataset.settingsTab) {
        selectSettingsSection((button.dataset.jumpSettings || button.dataset.settingsTab) as SettingsTab, selectTab, button.dataset.focusPath)
        if (button.hasAttribute('data-show-overrides')) {
          const pins = document.querySelector<HTMLDetailsElement>('.runner-pins')
          if (pins) {
            pins.open = true
            pins.querySelector('summary')?.focus()
            pins.scrollIntoView({ block: 'center' })
          }
        }
      } else if (button.dataset.tab) {
        selectTab(button.dataset.tab, button.getAttribute('role') !== 'tab')
      } else if (button.dataset.shortcut) {
        await editShortcut(button.dataset.shortcut, flushPendingWrites)
      } else if (button.dataset.action) {
        await runAction(button.dataset.action, button)
      } else if (button.dataset.pick) {
        await pickPath(button.dataset.pick as keyof Paths)
      } else if (button.dataset.clearPath) {
        await changePath(button.dataset.clearPath as keyof Paths, '')
      } else if (button.dataset.process) {
        await launchProcess(button.dataset.process as 'play' | 'shaders')
      } else if (button.dataset.runtime) {
        await runRuntimeAction(button.dataset.runtime, button.dataset.package)
      } else if (button.dataset.openRuntimeFolder !== undefined) {
        await openRuntimeFolder(button.dataset.openRuntimeFolder)
      } else if (button.dataset.nrToggle) {
        if (!state.nrDepsReady) return
        const want = button.dataset.nrToggle === 'on'
        if (want !== state.nrEnabled) {
          await setNrEnabled(want)
          if (state.tab === 'Play') updateQuickGraphics()
          else if (state.tab === 'Settings') drawSettingsTabContent()
          else if (state.tab === 'System') renderPane()
        }
      } else if (button.dataset.segKind && button.dataset.segKey && button.dataset.segValue !== undefined) {
        const kind = button.dataset.segKind
        const key = button.dataset.segKey
        const val = button.dataset.segValue
        if (kind === 'setting') {
          saveTitleSetting(key, val)
          ensureLegacyXessGenerator(key, val)
          refreshSettingsViewPreservingFocus()
        } else if (key === 'console') {
          applyConsoleProfile(val)
        } else {
          setLaunchOptionValue(key as keyof LaunchOptions, val)
        }
      } else if (button.dataset.revertKind && button.dataset.revertKey) {
        const kind = button.dataset.revertKind
        const key = button.dataset.revertKey
        if (kind === 'setting') {
          saveTitleSetting(key, 'default')
          refreshSettingsViewPreservingFocus()
        } else if (key === 'console') {
          applyConsoleProfile(state.boot.defaultLaunch.console)
        } else {
          const defVal = state.boot.defaultLaunch[key as keyof LaunchOptions]
          setLaunchOptionValue(key as keyof LaunchOptions, defVal)
        }
      } else if (button.dataset.logFilter) {
        state.logFilter = button.dataset.logFilter as LogFilter
        for (const b of document.querySelectorAll<HTMLButtonElement>('[data-log-filter]')) {
          const selected = b.dataset.logFilter === state.logFilter
          b.setAttribute('aria-checked', String(selected))
          b.tabIndex = selected ? 0 : -1
        }
        refreshLogs()
      }
    } catch (error) {
      setNotice(error, true)
    }
  })

  app.addEventListener('change', event => {
    const target = event.target as HTMLInputElement | HTMLSelectElement
    if (handleBindingChange(target)) return
    if (target.dataset.mod && target instanceof HTMLInputElement) {
      const action: ModChange = JSON.parse(decodeURIComponent(target.dataset.mod))
      const checked = target.checked
      void changeMods(() => setMod(action, checked))
    } else if (target.dataset.autoscroll && target instanceof HTMLInputElement) {
      setAutoScroll(target.checked)
    } else if (target.dataset.launcher === 'rememberWindowState' && target instanceof HTMLInputElement) {
      void setWindowPreference(target).then(() => {
        if (state.tab !== 'Settings') return
        if (state.changedOnly) drawSettingsTabContent()
        else syncSettingsCounts()
      })
    } else if (target.dataset.launcherLanguage) {
      void changeLanguage(target.value).catch(error => setNotice(error, true))
    } else if (target.dataset.hotkeyLanguage) {
      state.config.hotkeyLanguage = target.value as Config['hotkeyLanguage']
      void saveConfig().catch(error => setNotice(error, true))
    } else if (target.dataset.path) {
      void changePath(target.dataset.path as keyof Paths, target.value.trim())
    } else if (target.dataset.titleSwitch && target instanceof HTMLInputElement) {
      const key = target.dataset.titleSwitch
      const off = titleSwitchOff[key]
      if (off) {
        saveTitleSetting(key, target.checked ? 'on' : off)
        refreshSettingsViewPreservingFocus()
      }
    } else if (target.dataset.setting) {
      const key = target.dataset.setting
      // FSR frame generation is limited to 2x: drop an old 3x/4x/6x choice.
      if (key === 'frame_generator' && target.value === 'fsr4' && ['3x', '4x', '6x'].includes(settingValue('frame_generation'))) {
        saveTitleSetting('frame_generation', '2x')
      }
      saveTitleSetting(key, target.value)
      ensureLegacyXessGenerator(target.dataset.setting, target.value)
      refreshSettingsViewPreservingFocus()
    } else if (target.dataset.option) {
      handleLaunchInput(target, target.dataset.option as keyof LaunchOptions)
    }
  })

  app.addEventListener('input', event => {
    const target = event.target as HTMLInputElement

    if (handleBindingRange(target)) return
    if (target.dataset.path === 'cacheDir') {
      state.cacheEdit = { value: target.value }
    } else if (target.dataset.slider) {
      const key = target.dataset.slider
      const idx = Number.parseInt(target.value, 10)
      if (key === 'upscaler_sharpening') {
        const steps = ['off', '0.1', '0.2', '0.3', '0.4', '0.5', '0.6', '0.7', '0.8', '0.9', '1']
        saveTitleSetting(key, steps[idx] ?? 'default', undefined, 180)
        syncSliderInPlace(key)
      } else if (key === 'first_person_fov') {
        saveTitleSetting(key, fovSetting(state.definitions.get(key)?.choices ?? [], idx), undefined, 180)
        syncSliderInPlace(key)
      } else if (percentageKeys.has(key)) {
        const choice = state.definitions.get(key)?.choices[idx]
        if (choice) saveTitleSetting(key, choice, undefined, 180)
        syncSliderInPlace(key)
      } else if (key === 'gamma') {
        saveTitleSetting(key, String(idx), undefined, 180)
        syncSliderInPlace(key)
      }
    }
  })

  document.addEventListener(
    'keydown',
    event => {
      if (handleBindingKeydown(event)) return
      if (event.target instanceof Element && event.target.closest('dialog')) return
      if (event.altKey || event.ctrlKey || event.metaKey || event.shiftKey) return
      const current = event.target
      if (!(current instanceof HTMLButtonElement)) return
      const group = current.closest('[role="tablist"], [role="radiogroup"]')
      if (!group) return
      const items = [...group.querySelectorAll<HTMLButtonElement>('button:not(:disabled)')]
      const next = navigationIndex(event.key, items.indexOf(current), items.length, document.documentElement.dir === 'rtl')
      if (next === null) return
      event.preventDefault()
      if (items[next] !== current) {
        items[next].focus()
        items[next].click()
      }
    },
    true,
  )

  app.addEventListener(
    'toggle',
    event => handleBindingToggle(event.target as HTMLElement),
    true,
  )

  document.addEventListener(
    'mousedown',
    event => {
      handleBindingMousedown(event)
    },
    true,
  )

  // Capture completes on mousedown. Its follow-up events must not activate
  // whichever control appears under the pointer after the row is redrawn.
  for (const type of ['click', 'auxclick', 'contextmenu'] as const) {
    document.addEventListener(type, event => {
      suppressCapturedButton(type, event)
    }, true)
  }

  document.addEventListener(
    'wheel',
    event => {
      handleBindingWheel(event)
    },
    { capture: true, passive: false },
  )

  window.addEventListener('focus', () => {
    if (state.tab === 'Mods') void refreshMods()
    void refreshSettings()
    void syncNrState()
  })

  // Vertical mouse wheel over the settings category strip scrolls it sideways.
  app.addEventListener('wheel', event => {
    const strip = (event.target as HTMLElement | null)?.closest<HTMLElement>('.settings-sections')
    if (!strip || strip.scrollWidth <= strip.clientWidth + 1) return
    if (Math.abs(event.deltaY) <= Math.abs(event.deltaX)) return
    strip.scrollLeft += event.deltaY
    event.preventDefault()
  }, { passive: false })

  window.setInterval(() => {
    if (!document.hidden && (state.tab === 'Settings' || state.tab === 'Play')) {
      void refreshSettings()
      void syncNrState()
    }
  }, 2500)

  window.setInterval(() => {
    if (!state.process?.active || !state.telemetry.startedAt) return
    updateTopbarLiveChip()
    updateShaderDrawer()
  }, 1000)
}

function handleProcessStatus(payload: DiagnosticStatus): void {
  const wasActive = !!state.process?.active
  state.process = payload
  if (state.launchStartedAt != null) {
    if (payload.active) {
      state.launchSeenActive = true
      if (payload.kind === 'play' && payload.message === 'Game running' && state.launchRunningAt == null) {
        state.launchRunningAt = Date.now()
      }
    } else {
      state.launchStartedAt = null
      state.launchRunningAt = null
      state.launchSeenActive = false
    }
  }
  if (state.tab === 'Mods' && wasActive !== state.process.active) renderPane()
  if (state.process.active && !wasActive) {
    resetLiveMetrics(state.process.kind)
    if (state.process.kind === 'shaders') beginPreparation()
  }
  const autoPlay = wasActive && !state.process.active && state.process.kind === 'shaders' && finishPreparation()
  if (!state.process.active) {
    state.stopping = false
    if (state.process.kind === 'shaders') {
      state.shaderStats.compileLimit = null
      state.shaderResult = { interrupted: state.process.cancelled || state.process.failed }
    }
    state.telemetry.startedAt = null
    const hasSummary = state.process.kind === 'shaders' && state.tab === 'Play' &&
      !state.process.failed && !state.process.cancelled && state.shaderStats.newlyTranslated != null
    if (!hasSummary) showProcessResult(state.process)
    if (state.process.kind === 'play') {
      if (state.tab === 'Saves') void refreshSaveSources()
      void refreshSettings()
    }
  }
  updateChrome()
  updateFactsBar()
  if (autoPlay) void launchProcess('play')
}

async function syncNrState(): Promise<void> {
  const enabled = state.nrEnabled
  const available = state.nrAvailable
  const ready = state.nrDepsReady
  const missing = state.nrMissing.join('|')
  await refreshNrState()
  if (enabled === state.nrEnabled && available === state.nrAvailable &&
      ready === state.nrDepsReady && missing === state.nrMissing.join('|')) return
  if (state.tab === 'Play') updateQuickGraphics()
  else if (state.tab === 'Settings') {
    drawSettingsTabContent()
    syncSettingsCounts()
  }
}

async function main(): Promise<void> {
  setBootPhase(0)
  // Quick play can already be running or finishing as the UI opens.
  const deliverStartupStatus = await listenForProcessStatus(handleProcessStatus)
  state.boot = await invoke<Bootstrap>('bootstrap')
  state.config = state.boot.config
  state.config.rememberWindowState ??= true
  await setLanguage(state.config.language, state.boot.systemLanguage).catch(() => setLanguage('en', null))
  setBootPhase(1)
  mountShell()
  state.definitions = new Map(state.boot.definitions.map(def => [def.key, def]))

  await Promise.all([
    listen<DiagnosticLogLine[]>('process-log', ({ payload }) => {
      for (const line of payload) ingestLogMetrics(line)
      appendLogs(payload, formatTimestamp())
    }),
    listen<RuntimeProgress>('runtime-progress', ({ payload }) => {
      state.runtimeProgress = payload
      updateTopbarLiveChip()
      if (state.tab === 'System') drawRuntimeProgress()
    }),
  ])

  await refreshNrState()
  setBootPhase(2)
  wireEvents()
  renderPane()
  void syncWindowMaxState()
  void applyUiScale()
  window.addEventListener('resize', () => {
    void syncWindowMaxState()
    void applyUiScale()
  })
  finishBootSplash()

  if (state.boot.notice) {
    setNotice(state.boot.notice + '\n' + state.boot.configPath, true)
  }
  const repair = state.boot.platform?.messages.find(([id]) => id === 'repairInstall' || id === 'repairPaths' || id === 'coreConflict')
  if (repair && !state.boot.notice) setNotice(repair[1], true)
  deliverStartupStatus(state.boot.startupStatus)

  void refreshReady().then(() => {
    if (state.config.paths.larpExe) void refreshRuntimes(false)
  })
  void refreshSettings()
  void refreshBindings()

  void detectHardware().catch(error => setNotice(error, true))
}

// RX 7000 and older can only use XeSS frame generation; keep the INI in step
// once frame generation is switched on there.
function ensureLegacyXessGenerator(key: string, value: string): void {
  if (key !== 'frame_generation' || ['default', 'off'].includes(value)) return
  if (state.hardwarePending || isRx9000()) return
  if (settingValue('frame_generator') !== 'xess') saveTitleSetting('frame_generator', 'xess')
}

async function detectHardware(): Promise<void> {
  try {
    state.hardware = await invoke<Hardware>('hardware_info')
  } finally {
    state.hardwarePending = false
    if (state.tab === 'Play') {
      updateFactsBar()
      updateQuickGraphics()
    } else if (state.tab === 'Settings') {
      drawSettingsTabContent()
    } else if (state.tab === 'System') renderPane()
    updateChrome()
    const meta = el('topbar-meta')
    if (meta && state.tab === 'Play') meta.textContent = getTopbarSubtitle()
    if (!isRx9000() && state.config.paths.dataDir) {
      void refreshSettings().then(() => {
        if (!['default', 'off'].includes(settingValue('frame_generation')) && settingValue('frame_generator') !== 'xess') {
          saveTitleSetting('frame_generator', 'xess')
          refreshSettingsViewPreservingFocus()
        }
      })
    }
  }
}

void main().catch(error => {
  if (!el('notice')) mountShell()
  setNotice(error, true)
})
