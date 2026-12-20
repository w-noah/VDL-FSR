import { backendText } from './backend-text'
import {
  FSR4_UNSUPPORTED_NOTE,
  FSR4_UNSUPPORTED_TITLE,
  allowsNative,
  automaticSwitchOptions,
  fovSlider,
  percentageKeys,
  percentageSlider,
  friendlyDescriptions,
  icons,
  isBinarySwitchDef,
  launchFields,
  pathFields,
  renderDimensions,
  segmentedTitleControls,
  titleSwitchOff,
  type LaunchFieldMeta,
  type SegmentedOption,
} from './controls'
import { activeConsoleProfile, consoleUndoAvailable, needsMoreVram } from './console-profiles'
import { getLanguage, t } from './i18n'
import { runtimePlan } from './runtimePlan'
import { state } from './state'
import { type Definition, type LaunchOptions, type Paths, type SetupCheck, type Values } from './types'
import { esc, renderChoices, renderSwitch } from './ui'

const TITLE_CASE: Values = {
  default: 'Auto',
  borderless: 'Borderless',
  windowed: 'Windowed',
  fsr: 'FSR',
  fsr4: 'FSR 4',
  fsr3: 'FSR 3',
  rcas: 'RCAS',
  cas: 'CAS',
  off: 'Off',
  on: 'On',
  boost: 'Boost',
  hardware: 'Hardware',
  native: 'Native',
  quality: 'Quality',
  balanced: 'Balanced',
  performance: 'Performance',
  'ultra quality': 'Ultra Quality',
  'ultra performance': 'Ultra Performance',
  '2x': '2×',
  '3x': '3×',
  '4x': '4×',
  '6x': '6×',
  low: 'Low',
  medium: 'Medium',
  high: 'High',
  ultra: 'Ultra',
  full: 'Full',
}

function el<T extends HTMLElement = HTMLElement>(id: string): T | null {
  return document.getElementById(id) as T | null
}

function tx(source: string, ...args: (string | number)[]): string {
  return esc(t(source, ...args))
}

function baseName(path: string): string {
  const clean = path.replace(/[\\/]+$/, '')
  return clean.split(/[\\/]/).pop() || clean
}

function formatBytes(bytes: number): string {
  if (bytes >= 1024 ** 3) return t('{0} GiB', (bytes / 1024 ** 3).toFixed(1).replace(/\.0$/, ''))
  if (bytes >= 1024 ** 2) return t('{0} MiB', (bytes / 1024 ** 2).toFixed(1).replace(/\.0$/, ''))
  if (bytes >= 1024) return t('{0} KiB', Math.round(bytes / 1024))
  return t('{0} B', bytes)
}

function formatDuration(ms: number): string {
  const totalSec = Math.max(0, Math.floor(ms / 1000))
  const hours = Math.floor(totalSec / 3600)
  const mins = Math.floor((totalSec % 3600) / 60)
  const secs = totalSec % 60
  const pad = (n: number) => String(n).padStart(2, '0')
  return hours > 0 ? `${pad(hours)}:${pad(mins)}:${pad(secs)}` : `${pad(mins)}:${pad(secs)}`
}

function formatTimestamp(): string {
  const d = new Date()
  const pad = (n: number) => String(n).padStart(2, '0')
  return `${pad(d.getHours())}:${pad(d.getMinutes())}:${pad(d.getSeconds())}`
}

function compactGpuName(gpu: string | null | undefined): string {
  if (!gpu) return state.hardwarePending ? t('Detecting…') : t('No GPU reported')
  return gpu
    .replace(/\bAMD\s+Radeon\s+/i, 'Radeon ')
    .replace(/\(TM\)|\(R\)/g, '')
    .replace(/\s+/g, ' ')
    .trim()
}

function selectedRuntimes() {
  return runtimePlan(state.packages, {
    upscaler: displayChoice('upscaler'), generator: displayChoice('frame_generator'),
    generation: settingValue('frame_generation'),
  }, state.boot?.platform?.agility)
}

function larpRootDir(): string {
  const facts = state.boot?.platform
  if (facts && (facts.core === state.config.paths.larpExe || !facts.pickers.some(([key]) => key === 'larpExe'))) {
    return facts.runtimeDir ?? ''
  }
  return state.config.paths.larpExe.replace(/[\\/][^\\/]+$/, '')
}

function isBusyProcess(): boolean {
  return state.starting || !!state.process?.active
}

function settingValue(key: string): string {
  const pins = state.config?.linux?.pins
  const value = pins?.[key as keyof typeof pins] ?? state.pendingSettingWrites[key] ?? state.values[key] ?? 'default'
  // VDL: FSR 4 / FSR 3 are no longer separate choices; old INI values and
  // pending writes mean Auto now.
  if (key === 'upscaler' && ['fsr', 'fsr4', 'fsr3'].includes(value)) return 'default'
  return value
}

function isTitleModified(key: string): boolean {
  if (state.config?.linux?.pins && Object.hasOwn(state.config.linux.pins, key)) return false
  return settingValue(key) !== 'default'
}

function isLaunchModified(key: keyof LaunchOptions): boolean {
  return state.config.launch[key] !== state.boot.defaultLaunch[key]
}

function isFieldModified(key: string): boolean {
  if (key === 'resolution') return state.config.launch.resolution !== state.boot.defaultLaunch.resolution
  if (key === 'console') return activeConsoleProfile() !== state.boot.defaultLaunch.console
  const def = state.definitions.get(key)
  if (def && !def.launchOnly) return isTitleModified(key)
  return isLaunchModified(key as keyof LaunchOptions)
}

/** Contextual dimming rules inspired by Downhill Revived (`when` + `offHint`). */
function getFieldDimState(key: string): { disabled: boolean; offHint?: string } {
  if (state.config?.linux?.pins && Object.hasOwn(state.config.linux.pins, key)) {
    return { disabled: true, offHint: t('Pinned in Settings → Game & Launcher') }
  }
  if (state.config.launch.dsInput === 'sdl' && ['dsTriggers', 'dsTriggerStrength', 'dsLightbar'].includes(key)) {
    return { disabled: true }
  }
  const up = settingValue('upscaler')
  const fg = settingValue('frame_generation')
  const fgOff = fg === 'default' || fg === 'off'

  if (key === 'upscaler_mode' || key === 'upscaler_sharpening') {
    if (up === 'off') return { disabled: true, offHint: t('Choose FSR to adjust this.') }
  }
  if (key === 'frame_generator') {
    if (fgOff) return { disabled: true, offHint: t('Turn on Frame Generation above to choose the generator.') }
    if (state.hardwarePending) return { disabled: true, offHint: t('Detecting…') }
  }
  return { disabled: false }
}

function formatChoiceLabel(value: string): string {
  if (TITLE_CASE[value]) return t(TITLE_CASE[value])
  if (/^\d+x\d+$/.test(value)) return value.replace('x', '×')
  return t(value.charAt(0).toUpperCase() + value.slice(1))
}

function renderSegmentedHtml(
  kind: 'setting' | 'option',
  key: string,
  current: string,
  options: SegmentedOption[],
  disabled = false,
): string {
  const label = kind === 'setting' ? state.definitions.get(key)?.label : launchFields.find(f => f.key === key)?.label
  const pinned = !!state.config?.linux?.pins && Object.hasOwn(state.config.linux.pins, key)
  return renderChoices(kind, key, label ?? key, current, options, disabled || pinned)
}

function formatSliderReadout(
  key: string,
  val: string,
): { text: string; isDefault: boolean; index: number; min: number; max: number; pct: number } {
  if (percentageKeys.has(key)) {
    const def = state.definitions.get(key)
    return percentageSlider(def?.choices ?? [], val, def?.defaultDetail ?? '100%')
  }
  if (key === 'first_person_fov') {
    return fovSlider(state.definitions.get(key)?.choices ?? [], val, t('Default'))
  }
  if (key === 'upscaler_sharpening') {
    const steps = ['off', '0.1', '0.2', '0.3', '0.4', '0.5', '0.6', '0.7', '0.8', '0.9', '1']
    if (val === 'default') return { text: t('Auto (0.2)'), isDefault: true, index: 2, min: 0, max: 10, pct: 20 }
    if (val === 'off') return { text: t('Off'), isDefault: false, index: 0, min: 0, max: 10, pct: 0 }
    const idx = Math.max(0, steps.indexOf(val))
    const numeric = Number.parseFloat(val)
    return {
      text: Number.isFinite(numeric) ? numeric.toFixed(1) : val,
      isDefault: false,
      index: idx,
      min: 0,
      max: 10,
      pct: (idx / 10) * 100,
    }
  }
  if (val === 'default') {
    return { text: t('Auto (2.40)'), isDefault: true, index: 15, min: 0, max: 30, pct: 50 }
  }
  const num = Number.parseInt(val, 10)
  const clamped = Number.isFinite(num) ? Math.min(30, Math.max(0, num)) : 15
  const gammaVal = (clamped * 0.0533 + 1.6).toFixed(2)
  return {
    text: `${clamped} · ${gammaVal}γ`,
    isDefault: false,
    index: clamped,
    min: 0,
    max: 30,
    pct: (clamped / 30) * 100,
  }
}

function defaultResolutionLabel(): string {
  return isSeriesS()
    ? t('Default ({0} · {1})', '1920×1080', 'Series S')
    : t('Default ({0} · {1})', '3840×2160', 'Series X')
}

function renderResolutionSelectHtml(id: string): string {
  const resDef = state.definitions.get('resolution')
  const choices = resDef?.choices ?? ['1280x720', '1600x900', '1920x1080', '2560x1440', '3840x2160']
  const current = state.config.launch.resolution
  const opts: [string, string][] = [
    ['default', defaultResolutionLabel()],
    ...choices.map(c => [c, formatChoiceLabel(c)] as [string, string]),
  ]
  return `
    <div class="select-wrap">
      <select id="${id}" class="select-native" aria-label="${tx('Resolution')}" data-option="resolution">
        ${opts.map(([v, l]) => `<option value="${esc(v)}"${current === v ? ' selected' : ''}>${tx(l)}</option>`).join('')}
      </select>
      <span class="select-chevron">${icons.chevron}</span>
    </div>`
}

function isSeriesS(): boolean {
  return state.config.launch.console === 'series-s'
}

function nativeAvailable(): boolean {
  return allowsNative(state.config.launch.console)
}

// Keep a saved Native preference when changing profile or resolution. Display
// the effective fallback without silently overwriting the player's INI.
function displayChoice(key: string): string {
  const value = settingValue(key)
  if (key === 'frame_generator') {
    if (state.hardwarePending) return value === 'xess' ? 'xess' : 'fsr4'
    // RX 7000 and older cannot run FSR4 frame generation; they use XeSS.
    if (!isRx9000()) return 'xess'
    return value === 'xess' ? 'xess' : 'fsr4'
  }
  // FSR frame generation tops out at 2x; higher XeSS-only choices fall back to it.
  if (key === 'frame_generation' && (value === '3x' || value === '4x' || value === '6x') && displayChoice('frame_generator') !== 'xess') return '2x'
  return key === 'upscaler_mode' && value === 'native' && !nativeAvailable() ? 'quality' : value
}

/** Whether the detected GPU is a Radeon RX 9000 (RDNA 4) card. */
function isRx9000(): boolean {
  const gpu = state.hardware?.gpu ?? ''
  return /RX\s*9\d{3}/i.test(gpu) || /Radeon\s+RX\s*9/i.test(gpu)
}

/** RX 7000 and older: frame generation is XeSS only and FSR4 is greyed out. */
function frameGeneratorLocked(): boolean {
  return !state.hardwarePending && !isRx9000()
}

function frameGeneratorOptions(): SegmentedOption[] {
  const locked = frameGeneratorLocked()
  return segmentedTitleControls.frame_generator.map(option =>
    option.value === 'fsr4' && locked
      ? { ...option, disabled: true, title: FSR4_UNSUPPORTED_TITLE }
      : option)
}

/** 3×/4×/6× frame generation is XeSS only; FSR frame generation stays at 2×. */
function frameGenerationOptions(): SegmentedOption[] {
  const generator = displayChoice('frame_generator')
  return segmentedTitleControls.frame_generation.map(option =>
    (option.value === '3x' || option.value === '4x' || option.value === '6x') && generator !== 'xess'
      ? { ...option, disabled: true, title: t('3×, 4× and 6× frame generation require XeSS (FSR is limited to 2×).') }
      : option)
}

function choicesFor(key: string, choices: string[]): string[] {
  return key === 'upscaler_mode' && !nativeAvailable() ? choices.filter(c => c !== 'native') : choices
}

function renderUpscalerModeSelectHtml(id: string, disabled = false): string {
  const def = state.definitions.get('upscaler_mode')
  disabled ||= !!state.config?.linux?.pins.upscaler_mode
  const choices = choicesFor('upscaler_mode', def?.choices ?? ['native', 'ultra quality', 'quality', 'balanced', 'performance', 'ultra performance'])
  const current = displayChoice('upscaler_mode')
  const { console: profile, resolution } = state.config.launch
  const backend = settingValue('upscaler')
  const opts = ['default', ...choices].map(mode => {
    const label = mode === 'default' ? t('Auto') : formatChoiceLabel(mode)
    const size = renderDimensions(profile, resolution, mode, backend)
    return [mode, size ? `${label} · \u2066${size}\u2069` : label]
  })
  return `
    <div class="select-wrap">
      <select id="${id}" class="select-native" aria-label="${tx(def?.label ?? 'Upscaler mode')}" data-setting="upscaler_mode"${disabled ? ' disabled' : ''}>
        ${opts.map(([v, l]) => `<option value="${esc(v)}"${current === v ? ' selected' : ''}>${esc(l)}</option>`).join('')}
      </select>
      <span class="select-chevron">${icons.chevron}</span>
    </div>`
}

function renderTitleSettingRow(def: Definition): string {
  const isRes = def.launchOnly && def.key === 'resolution'
  const current = isRes ? state.config.launch.resolution : displayChoice(def.key)
  const modified = isRes ? isLaunchModified('resolution') : isTitleModified(def.key)
  const dim = getFieldDimState(def.key)
  const id = 'setting-' + def.key
  const desc = dim.disabled && dim.offHint ? dim.offHint
    : def.key === 'upscaler_mode' && isSeriesS() && !nativeAvailable()
      ? 'Native is unavailable on the Series S profile.'
      : friendlyDescriptions[def.key] ?? def.description

  let controlHtml = ''
  let cellClass = 'setting-control-cell'

  if (!isRes && (def.key === 'upscaler_sharpening' || def.key === 'gamma' || def.key === 'first_person_fov' || percentageKeys.has(def.key))) {
    const sl = formatSliderReadout(def.key, current)
    controlHtml = `
      <div class="slider-control">
        <input type="range" id="${id}" class="slider-input ${sl.isDefault ? 'is-default' : ''}"
          data-slider="${esc(def.key)}" min="${sl.min}" max="${sl.max}" step="1" value="${sl.index}"
          style="--fill:${sl.pct}%" aria-label="${tx(def.label)}" aria-valuetext="${esc(sl.text)}"${dim.disabled ? ' disabled' : ''}>
        <span class="slider-readout ${sl.isDefault ? 'is-default' : ''}" id="slider-readout-${esc(def.key)}">${esc(sl.text)}</span>
      </div>`
  } else if (def.key === 'upscaler_mode') {
    cellClass += ' wide'
    controlHtml = renderUpscalerModeSelectHtml(id, dim.disabled)
  } else if (!isRes && titleSwitchOff[def.key]) {
    controlHtml = renderSwitch('title-switch', def.key, def.label, current === 'on', dim.disabled)
  } else if (!isRes && def.key === 'frame_generator') {
    controlHtml = renderSegmentedHtml('setting', def.key, current, frameGeneratorOptions(), dim.disabled)
  } else if (!isRes && def.key === 'frame_generation') {
    controlHtml = renderSegmentedHtml('setting', def.key, current, frameGenerationOptions(), dim.disabled)
  } else if (!isRes && segmentedTitleControls[def.key]) {
    const segOptions = segmentedTitleControls[def.key]
    controlHtml = renderSegmentedHtml('setting', def.key, current, segOptions, dim.disabled)
  } else if (!isRes && isBinarySwitchDef(def)) {
    controlHtml = renderSegmentedHtml('setting', def.key, current, automaticSwitchOptions, dim.disabled)
  } else {
    cellClass += ' wide'
    const defaultLabel = isRes
      ? defaultResolutionLabel()
      : def.defaultDetail
        ? t('Auto ({0})', formatChoiceLabel(def.defaultDetail))
        : t('Auto')
    const opts: [string, string][] = [
      ['default', defaultLabel],
      ...def.choices.map(choice => [choice, formatChoiceLabel(choice)] as [string, string]),
    ]
    const attr = isRes ? 'data-option="resolution"' : `data-setting="${esc(def.key)}"`
    controlHtml = `
      <div class="select-wrap">
        <select id="${id}" class="select-native" ${attr}${dim.disabled ? ' disabled' : ''}>
          ${opts.map(([v, l]) => `<option value="${esc(v)}"${current === v ? ' selected' : ''}>${tx(l)}</option>`).join('')}
        </select>
        <span class="select-chevron">${icons.chevron}</span>
      </div>`
  }

  const warn = !isRes && def.key === 'frame_generator' && frameGeneratorLocked()
    ? `<p class="setting-warn">${tx(FSR4_UNSUPPORTED_NOTE)}</p>` : ''
  return `
    <div class="setting-row ${modified ? 'is-modified' : ''} ${dim.disabled ? 'is-dimmed' : ''}" data-row-key="${esc(def.key)}">
      <div class="setting-info">
        <div class="setting-label-row">
          ${!isRes && !titleSwitchOff[def.key] && (segmentedTitleControls[def.key] || isBinarySwitchDef(def))
            ? `<span class="setting-label">${tx(def.label)}</span>`
            : `<label class="setting-label" for="${id}">${tx(def.label)}</label>`}
          <span class="mod-dot" title="${esc(t('Modified from default'))}"></span>
        </div>
        ${def.advanced || !desc ? '' : '<p class="setting-desc">' + tx(desc) + '</p>'}${warn}
      </div>
      <div class="${cellClass}">
        <button type="button" class="btn sm icon-only ghost revert-btn"
          data-revert-kind="${isRes ? 'option' : 'setting'}" data-revert-key="${esc(def.key)}"
          title="${tx('Reset {0}', t(def.label))}" aria-label="${tx('Reset {0}', t(def.label))}"${dim.disabled ? ' disabled' : ''}>${icons.revert}</button>
        ${controlHtml}
      </div>
    </div>`
}

// Some catalogs use "Native" for display resolution. Give controller input
// its own translation key while keeping the English selector compact.
function launchChoiceLabel(label: string): string {
  return label === 'Native input' && getLanguage() === 'en' ? 'Native' : t(label)
}

function renderLaunchFieldRow(field: LaunchFieldMeta): string {
  const id = 'option-' + field.key
  const isConsole = field.key === 'console'
  const val = isConsole ? activeConsoleProfile() : state.config.launch[field.key]
  const modified = isConsole ? val !== state.boot.defaultLaunch.console : isLaunchModified(field.key)
  const dim = getFieldDimState(field.key)
  const lowVram = isConsole && needsMoreVram('ps5-pro')

  let desc = dim.disabled && dim.offHint ? dim.offHint : field.description

  if (field.key === 'dsInput' && val === 'native') {
    desc = t('Other controllers pause while a PlayStation controller is connected.')
  }
  if (field.key === 'dsInput' && val === 'sdl') {
    desc = t('SDL requires SDL3.dll. Trigger and light bar settings are saved for Auto or Native. USB haptics remain available.')
    // Runtime checks cover the executable folder only. A custom LARP_SDL_PATH
    // can still work, and a missing license alone does not prevent SDL loading.
    const sdl = state.runtimesChecked && state.packages.find(pkg => pkg.id === 'sdl')
    if (sdl && (sdl.missing.includes('SDL3.dll') || sdl.mismatched.includes('SDL3.dll'))) {
      desc += ' ' + t('Check SDL3.dll in Runtimes or in your custom SDL folder.')
    }
  }

  let controlHtml = ''
  let cellClass = 'setting-control-cell'

  if (field.control === 'segmented' && field.choices) {
    controlHtml = renderSegmentedHtml(
      'option',
      field.key,
      String(val),
      field.choices.map(([v, l]) => ({
        value: v,
        label: l,
        title: lowVram && v === 'ps5-pro' ? 'Needs 12 GB VRAM' : undefined,
      })),
      dim.disabled,
    )
  } else if (field.control === 'select' && field.choices) {
    cellClass += ' wide'
    controlHtml = `
      <div class="select-wrap">
        <select id="${id}" class="select-native" data-option="${esc(field.key)}"${dim.disabled ? ' disabled' : ''}>
          ${field.choices.map(([v, l]) => `<option value="${esc(v)}"${String(val) === v ? ' selected' : ''}>${esc(launchChoiceLabel(l))}</option>`).join('')}
        </select>
        <span class="select-chevron">${icons.chevron}</span>
      </div>`
  } else if (field.control === 'toggle') {
    controlHtml = renderSwitch('option', field.key, field.label, Boolean(val), dim.disabled)
  } else {
    cellClass += ' num-cell'
    controlHtml = `
      <div class="num-wrap ${field.unit ? 'has-unit' : ''}">
        <input id="${id}" class="input" type="number" data-option="${esc(field.key)}"
          value="${val == null ? '' : esc(val)}"
          ${field.min != null ? `min="${field.min}"` : ''}
          ${field.max != null ? `max="${field.max}"` : ''}
          step="${field.control === 'integer' ? '1' : 'any'}"
          placeholder="${esc(t(field.placeholder ?? ''))}"${dim.disabled ? ' disabled' : ''}>
        ${field.unit ? `<span class="num-unit">${esc(field.unit)}</span>` : ''}
      </div>`
  }

  return `
    <div class="setting-row ${modified ? 'is-modified' : ''} ${dim.disabled ? 'is-dimmed' : ''}" data-row-key="${esc(field.key)}">
      <div class="setting-info">
        <div class="setting-label-row">
          ${field.control === 'segmented'
            ? `<span class="setting-label">${tx(field.label)}</span>`
            : `<label class="setting-label" for="${id}">${tx(field.label)}</label>`}
          <span class="mod-dot" title="${esc(t('Modified from default'))}"></span>
        </div>
        ${desc ? '<p class="setting-desc">' + tx(desc) + '</p>' : ''}
        ${lowVram && val === 'ps5-pro' ? `<p class="setting-warn">${tx('Needs 12 GB VRAM')}</p>` : ''}
        ${isConsole && consoleUndoAvailable()
          ? `<button type="button" class="link-btn" data-action="undo-console-profile">${tx('Undo')}</button>` : ''}
      </div>
      <div class="${cellClass}">
        <button type="button" class="btn sm icon-only ghost revert-btn"
          data-revert-kind="option" data-revert-key="${esc(field.key)}"
          title="${tx('Reset {0}', t(field.label))}" aria-label="${tx('Reset {0}', t(field.label))}"${dim.disabled ? ' disabled' : ''}>${icons.revert}</button>
        ${controlHtml}
      </div>
    </div>`
}

function pathIndicator(key: keyof Paths) {
  const { state: status, detail } = state.pathStates[key]
  return {
    dot: 'dot ' + (status === 'ok' ? 'ok' : status === 'optional' ? 'hollow' : 'warn'),
    label: 'path-state-inline ' + (status === 'ok' ? 'ok' : status === 'optional' ? '' : 'warn'),
    invalid: status === 'error' || status === 'missing',
    detail: backendText(detail),
  }
}

function renderPathSettingRow(key: keyof Paths): string {
  const field = pathFields.find(f => f.key === key)!
  const facts = state.boot?.platform
  const fixed = key === 'larpExe' && facts && !facts.pickers.some(([id]) => id === key)
  const file = key === 'gameDir' && facts?.pickers.some(([id, type]) => id === key && type === 'fileOrDirectory')
  const help = fixed ? t('The core is bundled with the launcher.') : file ? t('Choose the game executable or its folder') : t(field.help)
  const val = key === 'cacheDir' && state.cacheEdit ? state.cacheEdit.value : state.config.paths[key]
  const status = pathIndicator(key)
  const clearBtn =
    field.optional && val
      ? `<button type="button" class="btn sm icon-only ghost" data-clear-path="${field.key}" title="${tx('Clear {0}', t(field.label))}" aria-label="${tx('Clear {0}', t(field.label))}">${icons.close}</button>`
      : ''

  return `
    <div class="setting-row is-path-row" data-path-row="${field.key}">
      <div class="setting-path-head">
        <div class="setting-info">
          <div class="setting-label-row">
            <span class="${status.dot}" id="path-dot-${field.key}"></span>
            <label class="setting-label" for="path-${field.key}">${tx(field.label)}</label>
            <span class="${status.label}" id="path-state-${field.key}">${esc(status.detail)}</span>
          </div>
          <p class="setting-desc">${esc(help)}</p>
        </div>
      </div>
      <div class="path-input-group">
        <input class="input" dir="ltr" id="path-${field.key}" ${fixed ? 'readonly' : `data-path="${field.key}"`} spellcheck="false"
          aria-describedby="path-state-${field.key}" aria-invalid="${status.invalid}"
          value="${esc(val)}" placeholder="${esc(help)}" title="${esc(val)}">
        ${clearBtn}
        ${field.key === 'cacheDir' ? `<button type="button" class="btn sm" id="open-cache" data-action="open-cache">${tx('Open shader cache')}</button>` : ''}
        ${file ? `<button type="button" class="btn sm" data-runner-action="gameFile">${tx('Choose file')}</button>` : ''}
        ${fixed ? (status.invalid && facts.runtimeDir ? `<button type="button" class="btn sm" data-runner-action="repair">${tx('Use bundled core')}</button>` : '')
          : `<button type="button" class="btn sm" id="browse-${field.key}" data-pick="${field.key}">${icons.folder}<span>${file ? tx('Choose folder') : tx('Browse')}</span></button>`}
      </div>
    </div>`
}

function renderFieldByKey(key: string): string {
  const def = state.definitions.get(key)
  if (def) return renderTitleSettingRow(def)
  const lf = launchFields.find(f => f.key === key)
  if (lf) return renderLaunchFieldRow(lf)
  return ''
}

// Keep the same keyboard target through synchronous UI redraws. A reset button
// disappears when the value returns to its default, so focus its control instead.
function replaceContent(host: HTMLElement, html: string | DocumentFragment): void {
  const active = document.activeElement
  const previous = active instanceof HTMLElement && host.contains(active) ? active : null
  const rowKey = previous?.dataset.revertKey ?? previous?.dataset.clearPath
  if (typeof html === 'string') host.innerHTML = html
  else host.replaceChildren(html)
  if (!previous) return
  const next = rowKey
    ? el('path-' + rowKey) ?? host.querySelector<HTMLElement>(`[data-row-key="${CSS.escape(rowKey)}"] :is(input, select, [role="radio"][tabindex="0"])`)
    : previous.id ? el(previous.id) : null
  next?.focus({ preventScroll: true })
}

// Opening links and removing files require an explicit click on their own row.
function isBulkSetupFix(check: SetupCheck): boolean {
  return Boolean(check.fix) && !['gpu', 'driver', 'shaders'].includes(check.id)
}

function focusPath(key: string): void {
  const input = el('path-' + key)
  input?.focus({ preventScroll: true })
  input?.closest('.setting-row')?.scrollIntoView({ block: 'center' })
}

export {
  baseName,
  compactGpuName,
  displayChoice,
  el,
  focusPath,
  formatBytes,
  frameGenerationOptions,
  frameGeneratorLocked,
  frameGeneratorOptions,
  isRx9000,
  formatChoiceLabel,
  formatDuration,
  formatSliderReadout,
  formatTimestamp,
  getFieldDimState,
  isBulkSetupFix,
  isBusyProcess,
  isFieldModified,
  isTitleModified,
  larpRootDir,
  launchChoiceLabel,
  pathIndicator,
  renderFieldByKey,
  renderLaunchFieldRow,
  renderPathSettingRow,
  renderResolutionSelectHtml,
  renderSegmentedHtml,
  renderTitleSettingRow,
  renderUpscalerModeSelectHtml,
  replaceContent,
  selectedRuntimes,
  settingValue,
  tx,
}
