import { invoke } from '@tauri-apps/api/core'
import { getLanguage, t } from './i18n'
import { state } from './state'
import { esc } from './ui'

const NR_LABEL = 'AMD Neural Rendering (Experimental)'
const NR_HINT = 'Runs Mochizuki neural rendering before FSR upscaling. Saved to OptiScaler.ini and takes effect on the next game launch.'
const NR_EXPERIMENTAL_ZH = '实验性,NR参数调节路径:游戏运行时-F10-神经'
const NR_MISSING_HINT = 'Neural Rendering runtime is missing or incomplete ({0}). Install the AMD Neural Rendering dependencies from the Runtimes page first.'

interface NrStatus {
  supported: boolean
  ready: boolean
  enabled: boolean
  missing: string[]
}

async function refreshNrState(): Promise<void> {
  try {
    const status = await invoke<NrStatus>('nr_status')
    state.nrSupported = status.supported
    state.nrAvailable = status.supported
    state.nrDepsReady = status.ready
    state.nrEnabled = status.enabled
    state.nrMissing = status.missing
  } catch {
    state.nrSupported = false
    state.nrAvailable = false
    state.nrDepsReady = false
    state.nrMissing = []
  }
}

async function setNrEnabled(enabled: boolean): Promise<void> {
  if (state.nrBusy || !state.nrDepsReady) return
  state.nrBusy = true
  try {
    state.nrEnabled = await invoke<boolean>('set_nr_enabled', { enabled })
  } finally {
    state.nrBusy = false
  }
}

function nrLabelHtml(): string {
  const raw = t(NR_LABEL)
  if (getLanguage() === 'zh-CN') {
    const base = raw.replace(/（实验性）$/, '')
    return `${esc(base)}<span class="nr-experimental">（${esc(NR_EXPERIMENTAL_ZH)}）</span>`
  }
  if (getLanguage() === 'zh-TW') {
    const base = raw.replace(/（實驗性）$/, '')
    return `${esc(base)}<span class="nr-experimental">（實驗性,NR參數調節路徑:遊戲執行時-F10-神經）</span>`
  }
  const base = raw.replace(/\s*[（(][^（）()]*[）)]$/, '')
  return `${esc(base)}<span class="nr-experimental">(Experimental · NR settings: in-game F10 → Neural)</span>`
}

function nrDepsWarning(): string {
  const names = state.nrMissing.map(name => t(name)).join(', ')
  return t(NR_MISSING_HINT, names)
}

function nrToggleHtml(): string {
  const disabled = state.nrBusy || !state.nrDepsReady
  const button = (want: boolean, label: string, id: string): string => {
    const active = state.nrEnabled === want
    return `<button type="button" class="seg-btn" role="radio" id="${id}" data-nr-toggle="${want ? 'on' : 'off'}"
      aria-checked="${active}" tabindex="${active ? 0 : -1}"${disabled ? ' disabled' : ''}>${esc(t(label))}</button>`
  }
  const title = state.nrDepsReady ? '' : ` title="${esc(nrDepsWarning())}"`
  return `<div class="segmented nr-segmented${state.nrDepsReady ? '' : ' is-disabled'}" role="radiogroup" aria-label="${esc(t(NR_LABEL))}"${title}>
    ${button(false, 'Off', 'nr-toggle-off')}${button(true, 'On', 'nr-toggle-on')}</div>`
}

export { NR_HINT, NR_LABEL, nrDepsWarning, nrLabelHtml, nrToggleHtml, refreshNrState, setNrEnabled }
