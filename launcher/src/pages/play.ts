import { backendText } from '../backend-text'
import { FSR4_UNSUPPORTED_NOTE, icons, segmentedTitleControls } from '../controls'
import { activeConsoleProfile, consoleUndoAvailable, needsMoreVram } from '../console-profiles'
import { updateFrameMetrics } from '../frameMetrics'
import { getLanguage, t } from '../i18n'
import { NR_HINT, nrDepsWarning, nrLabelHtml, nrToggleHtml } from '../nr'
import {
  compactGpuName,
  displayChoice,
  el,
  formatBytes,
  formatDuration,
  frameGenerationOptions,
  frameGeneratorLocked,
  frameGeneratorOptions,
  getFieldDimState,
  renderPathSettingRow,
  renderResolutionSelectHtml,
  renderSegmentedHtml,
  renderUpscalerModeSelectHtml,
  replaceContent,
  selectedRuntimes,
  settingValue,
  tx,
} from '../render'
import { playWhenDone, shadersReady } from '../preparation'
import { ShaderStats } from '../shaderStats'
import { state } from '../state'
import { type LogLine, type ProcessKind } from '../types'
import { esc } from '../ui'
import { type Page, views } from '../views'

function resetLiveMetrics(kind: ProcessKind): void {
  state.telemetry = { startedAt: Date.now(), fps: null, frameMs: null }
  if (kind === 'play') state.shaderResult = undefined
  if (kind === 'shaders') {
    state.shaderStats = new ShaderStats()
    state.shaderResult = undefined
  }
}

function ingestLogMetrics(line: LogLine): void {
  const text = line.text
  if (state.process?.active && state.process.kind === 'play') {
    updateFrameMetrics(state.telemetry, text)
  }
  if (state.process?.active && state.process.kind === 'shaders' && state.shaderStats.ingest(text)) updateShaderDrawer()
}

function updateShaderDrawer(): void {
  const result = el('shader-result')
  const summary = el('shader-result-text')
  if (result && summary) {
    result.hidden = !state.shaderResult || !!state.process?.active
    if (state.shaderResult) summary.textContent = state.shaderStats.summary(state.shaderResult.interrupted, t, getLanguage())
  }
  const drawer = el('shader-drawer')
  const show = !!state.process?.active && state.process.kind === 'shaders'
  if (drawer) drawer.hidden = !show
  const limitEl = el('shader-compile-limit')
  if (limitEl) {
    const limit = show ? state.shaderStats.compileLimit : null
    const notice = !limit ? '' : limit.reason === 'commit'
      ? t('Windows is near its commit limit. Worker limit reduced to {0}.', limit.workers)
      : t('Available RAM is low. Worker limit reduced to {0}.', limit.workers)
    limitEl.hidden = !notice
    if (limitEl.textContent !== notice) limitEl.textContent = notice
  }
  if (!show || !state.process) return

  const msgEl = el('shader-msg')
  const pctEl = el('shader-pct')
  const track = el('shader-track')
  const fill = el('shader-fill')
  const cTrans = el('shader-c-translated')
  const cCached = el('shader-c-cached')
  const cPipes = el('shader-c-pipelines')
  const cElapsed = el('shader-c-elapsed')

  const label = el('shader-counter-label')
  if (label) label.textContent = t(state.shaderStats.label)
  const done = state.process.done ?? state.shaderStats.done
  const total = state.process.total ?? state.shaderStats.total
  const hasDeterminate = done != null && total != null && total > 0
  const pct = hasDeterminate ? Math.min(100, Math.round((Math.min(done, total) / total) * 100)) : null

  if (msgEl) {
    if (hasDeterminate) {
      msgEl.textContent = state.shaderStats.compatibility ? t('Translating shaders in compatibility mode')
        : done >= total ? t('Finishing…') : t('Translating shaders')
    } else if (!state.process.message || /^preparing shaders$/i.test(state.process.message.trim()) || /^starting/i.test(state.process.message.trim())) {
      msgEl.textContent = t('Scanning game shader archives (~1–2 min on first pass)…')
    } else {
      msgEl.textContent = backendText(state.process.message)
    }
  }

  if (pctEl) pctEl.textContent = pct != null ? `${pct}%` : '…'
  const eta = el('shader-eta')
  if (eta) {
    const elapsed = state.telemetry.startedAt ? Date.now() - state.telemetry.startedAt : 0
    eta.textContent = hasDeterminate && done > 0 && done < total && elapsed > 0
      ? t('About {0} left', formatDuration(Math.ceil(elapsed * (total - done) / done / 1000) * 1000))
      : hasDeterminate && done >= total ? t('Finishing…') : t('Estimating…')
  }
  if (track && fill) {
    if (pct == null) track.removeAttribute('aria-valuenow')
    else track.setAttribute('aria-valuenow', String(pct))
    track.classList.toggle('indeterminate', !hasDeterminate)
    fill.style.width = pct != null ? `${pct}%` : '34%'
  }

  if (cTrans) {
    cTrans.textContent =
      done != null && total != null ? t('{0} / {1}', done.toLocaleString(getLanguage()), total.toLocaleString(getLanguage())) : done != null ? done.toLocaleString(getLanguage()) : '—'
  }
  if (cCached) cCached.textContent = state.shaderStats.cached != null ? state.shaderStats.cached.toLocaleString(getLanguage()) : '—'
  if (cPipes) cPipes.textContent = state.shaderStats.pipelines != null ? state.shaderStats.pipelines.toLocaleString(getLanguage()) : '—'
  if (cElapsed) {
    cElapsed.textContent = state.telemetry.startedAt ? formatDuration(Date.now() - state.telemetry.startedAt) : '00:00'
  }
}

function isPlaying(): boolean {
  return !!state.process?.active && state.process.kind === 'play'
}

function isPreparing(): boolean {
  return !!state.process?.active && state.process.kind === 'shaders'
}

function playHeading(): [string, string] {
  if (isPlaying()) return [t('Playing'), t('Changes here apply the next time you start the game. Press F10 in game to change settings now.')]
  if (isPreparing()) {
    return [t('Preparing shaders'), playWhenDone()
      ? t('The game starts when preparation finishes.')
      : t('You can change settings while shaders are prepared.')]
  }
  const gpu = compactGpuName(state.hardware?.gpu)
  const vram = state.hardware?.vramBytes
  return [shadersReady() ? t('Ready to play') : t('Play'), vram ? t('{0} · {1} video memory', gpu, formatBytes(vram)) : gpu]
}

function renderFactsBarInner(): string {
  const { recommended, pending } = selectedRuntimes()
  const checked = state.runtimesChecked && !!recommended.length
  const ready = shadersReady()
  const fact = (id: string, dot: string, label: string, value: string, action: string): string => `
    <button type="button" class="fact-item clickable" id="fact-${id}" ${action}>
      <span class="fact-k">${esc(label)}</span>
      <span class="fact-v"><span class="dot ${dot}"></span><span>${esc(value)}</span></span>
    </button>`
  const gameDir = state.config.paths.gameDir.replace(/[\\/]+$/, '')
  const gameName = gameDir.split(/[\\/]/).pop() || gameDir || '—'
  const profile = activeConsoleProfile()
  const consoleName = profile === 'ps5-pro' ? 'PS5 Pro' : profile === 'series-s' ? 'Series S' : 'Series X'
  const resolution = state.config.launch.resolution === 'default'
    ? (state.config.launch.console === 'series-s' ? '1920×1080' : '3840×2160')
    : state.config.launch.resolution.replace('x', '×')
  const runtimeValue = !checked ? t('Checking…')
    : pending.length ? t('Runtimes · {0} pending', pending.length) : t('Runtimes verified')
  const shaderValue = isPreparing() ? t('Shaders · Preparing')
    : ready ? t('Shaders ready') : t('Shaders · Not checked')
  return [
    fact('game', state.pathStates.gameDir.state === 'ok' ? 'ok' : 'warn', t('Game folder'), gameName,
      `data-jump-settings="folders" data-focus-path="gameDir" title="${esc(state.config.paths.gameDir)}"`),
    fact('runtimes', !checked ? 'hollow' : pending.length ? 'warn' : 'ok', t('Runtimes'), runtimeValue,
      'data-tab="System"'),
    fact('shaders', isPreparing() ? 'live' : ready ? 'ok' : 'hollow', t('Shaders'), shaderValue,
      isPreparing() || ready ? 'data-tab="Logs"' : 'data-tab="Play"'),
    fact('graphics', 'hollow', t('Graphics'), `${consoleName} · ${resolution}`,
      'data-jump-settings="graphics"'),
  ].join('')
}

const lastFacts = new WeakMap<HTMLElement, string>()

function updateFactsBar(): void {
  const bar = el('play-facts')
  if (!bar) return
  bar.hidden = state.tab !== 'Play' || !state.ready || isPlaying()
  if (bar.hidden) return
  const html = renderFactsBarInner()
  if (lastFacts.get(bar) !== html) {
    replaceContent(bar, html)
    lastFacts.set(bar, html)
  }
}

function generatorSelect(disabled: boolean): string {
  const options = frameGeneratorOptions()
  const current = displayChoice('frame_generator')
  return `<div class="select-wrap generator-select">
    <select class="select-native" id="quick-generator" aria-label="${tx('Frame generator')}" data-setting="frame_generator"${disabled ? ' disabled' : ''}>
      ${options.map(option => `<option value="${esc(option.value)}"${current === option.value ? ' selected' : ''}${option.disabled ? ` disabled title="${tx(option.title ?? '')}"` : ''}>${tx(option.label)}</option>`).join('')}
    </select><span class="select-chevron">${icons.chevron}</span>
  </div>`
}

function renderQuickGraphicsInner(): string {
  const up = displayChoice('upscaler')
  const fg = settingValue('frame_generation')
  const generatorDisabled = getFieldDimState('frame_generator').disabled
  const generatorNote = frameGeneratorLocked()
    ? `<small class="quick-warn">${tx(FSR4_UNSUPPORTED_NOTE)}</small>` : ''
  const row = (label: string, hint: string, control: string, note = '', labelHtml = false): string => `
    <div class="quick-item">
      <div class="quick-copy">
        <span class="quick-label">${labelHtml ? label : esc(label)}</span>
        ${hint ? `<small class="quick-hint">${esc(hint)}</small>` : ''}
      </div>
      <div class="quick-pair">${control}</div>
      ${note}
    </div>`
  const profile = activeConsoleProfile()
  const lowVram = needsMoreVram('ps5-pro')
  const undoConsole = consoleUndoAvailable()
    ? `<button type="button" class="link-btn" data-action="undo-console-profile">${tx('Undo')}</button>` : ''
  return `<div class="quick-grid">
    ${row(t('Console profile'), t('Series S saves VRAM. Series X adds detail. PS5 Pro maxes visuals (12 GB+ VRAM).'),
      renderSegmentedHtml('option', 'console', profile, [
        { value: 'series-s', label: 'Series S' },
        { value: 'series-x', label: 'Series X' },
        { value: 'ps5-pro', label: 'PS5 Pro', title: lowVram ? 'Needs 12 GB VRAM' : undefined },
      ]) + undoConsole,
      lowVram && profile === 'ps5-pro' ? `<small class="quick-warn">${tx('Needs 12 GB VRAM')}</small>` : '')}
    ${row(t('Resolution'), '', renderResolutionSelectHtml('quick-resolution'))}
    ${row(t('Upscaler'), displayChoice('upscaler_mode') !== settingValue('upscaler_mode') && up !== 'off'
      ? t('Native is unavailable with these settings. Using Quality.') : '',
      renderSegmentedHtml('setting', 'upscaler', up, segmentedTitleControls.upscaler) +
        renderUpscalerModeSelectHtml('quick-upscaler-mode', up === 'off'))}
    ${row(t('Frame generation'), '',
      renderSegmentedHtml('setting', 'frame_generation', fg, frameGenerationOptions()) + generatorSelect(generatorDisabled),
      generatorNote)}
    ${row(t('FPS cap'), '', renderSegmentedHtml('setting', 'frame_rate', settingValue('frame_rate'), segmentedTitleControls.frame_rate))}
    ${state.nrSupported ? row(nrLabelHtml(), t(NR_HINT), nrToggleHtml(),
      state.nrDepsReady ? '' : `<small class="quick-warn">${esc(nrDepsWarning())}</small>`, true) : ''}
  </div>`
}

function updateQuickGraphics(): void {
  const hero = el('play-hero')
  if (hero && state.ready) hero.innerHTML = renderHero()
  const host = el('quick-graphics-body')
  if (host) replaceContent(host, renderQuickGraphicsInner())
  views.updateChrome()
}

function fsrLabel(): string {
  const gpu = state.hardware?.gpu ?? ''
  if (/RX\s*9[0-9]{3}/i.test(gpu) || /Radeon\s+RX\s*9/i.test(gpu)) return 'FSR 4'
  if (/Radeon|AMD/i.test(gpu)) return 'FSR 3 / FSR 4'
  return 'FSR'
}

function renderHero(): string {
  const hw = state.hardware
  const runtime = selectedRuntimes()
  const ready = state.runtimesChecked && runtime.recommended.length > 0 && runtime.pending.length === 0
  const prepared = shadersReady()
  const title = tx('Credits:')
  const gpu = compactGpuName(hw?.gpu)
  const sub = tx('Upscaling notes: RX 9000 uses FSR4 FP8 by default; RX 6000/7000 and older use FSR4 INT8 when supported, otherwise FSR3.')
  return `<section class="hero-card" aria-labelledby="hero-title">
    <div class="hero-main">
      <span class="hero-kicker">${icons.brand}<span>AMD Radeon · ${esc(fsrLabel())}</span></span>
      <div class="hero-title-row">
        <h2 class="hero-title" id="hero-title">${title}</h2>
        <button type="button" class="hero-link" data-external-url="https://github.com/skuza-oss/vodka">${tx('Upstream vd-git')}</button>
        <button type="button" class="hero-link" data-external-url="https://github.com/VGLALALA/vodka-rdna/releases">${tx('Upstream vdr-git')}</button>
        <button type="button" class="hero-link" data-external-url="https://github.com/3zwr1/AMD-NR---OptiScaler">${tx('AMD-NR')}</button>
      </div>
      <p class="hero-sub">${sub}</p>
      <div class="hero-chips">
        <span class="hero-chip">${esc(gpu)}</span>
        ${hw?.driver ? `<span class="hero-chip">${tx('Driver')} · ${esc(hw.driver)}</span>` : ''}
        <span class="hero-chip ${ready ? 'is-ok' : 'is-warn'}"><span class="dot ${ready ? 'ok' : 'warn'}"></span>${ready ? tx('Runtimes verified') : !state.runtimesChecked ? tx('Checking…') : tx('Runtimes · {0} pending', runtime.pending.length)}</span>
        <span class="hero-chip ${prepared ? 'is-ok' : ''}"><span class="dot ${prepared ? 'ok' : 'hollow'}"></span>${prepared ? tx('Shaders ready') : tx('Shaders · Not checked')}</span>
      </div>
    </div>
    <aside class="hero-side">
      <span class="hero-side-title">${tx('Special notice')}</span>
      <span>${tx('Free to use and share · Never pay')}</span>
      <span class="hero-side-credit">${tx('Builder:')} <b>hajiyang</b></span>
      <button type="button" class="hero-link hero-side-link" data-external-url="https://github.com/HJY-hajiyang/VDL-FSR">VDL-FSR</button>
    </aside>
    <div class="hero-stats">
      <div><span class="hero-stat-label">${esc(t('Game folder'))}</span><bdi dir="ltr" class="hero-stat-path" title="${esc(state.config.paths.gameDir)}">${esc(state.config.paths.gameDir)}</bdi></div>
    </div>
  </section>`
}

function renderPathSetup(): string {
  return `<section class="card path-setup" aria-labelledby="path-setup-title">
    <div class="section-head">
      <h2 class="section-title" id="path-setup-title">${tx('Choose the game folder and VDL-FSR paths before playing.')}</h2>
    </div>
    <p class="setting-desc">${tx('VDL-FSR finds most things on its own. Pick the game folder and VDL-FSR core if anything is missing.')}</p>
    <div class="flat-rows">
      ${['gameDir', 'larpExe', 'dataDir', 'cacheDir'].map(key => renderPathSettingRow(key as Parameters<typeof renderPathSettingRow>[0])).join('')}
    </div>
  </section>`
}

function renderPlay(): string {
  const ready = state.ready
  return `
    <div class="play-stack">
      <div id="play-hero">${ready ? renderHero() : renderPathSetup()}</div>
      <div class="callout" id="shader-result" hidden>
        <p class="callout-text" id="shader-result-text" role="status"></p>
        <button type="button" class="btn sm ghost" data-action="dismiss-shader-result">${tx('Dismiss')}</button>
      </div>
      <div class="shader-drawer" id="shader-drawer" aria-label="${tx('Shader preparation')}" hidden>
        <div class="shader-drawer-top">
          <div class="shader-drawer-title">
            <span class="shader-drawer-msg" id="shader-msg">${tx('Starting…')}</span>
          </div>
        </div>
        <p class="callout-text" id="shader-compile-limit" role="status" hidden></p>
        <dl class="shader-counters">
          <div class="shader-counter"><dt id="shader-counter-label">${tx('Processed')}</dt><dd id="shader-c-translated">—</dd></div>
          <div class="shader-counter"><dt>${tx('Cached')}</dt><dd id="shader-c-cached">—</dd></div>
          <div class="shader-counter"><dt>${tx('Pipelines')}</dt><dd id="shader-c-pipelines">—</dd></div>
          <div class="shader-counter"><dt>${tx('Elapsed')}</dt><dd id="shader-c-elapsed">00:00</dd></div>
        </dl>
      </div>

      ${ready ? `<section class="quick-card" aria-label="${tx('Quick graphics settings')}">
        <div class="section-head">
          <h2 class="section-title">${tx('Graphics')}</h2>
          <span id="settings-sync-pill" class="sync-pill" role="status" hidden></span>
        </div>
        <div id="quick-graphics-body">${renderQuickGraphicsInner()}</div>
      </section>` : ''}

      ${ready ? `<section class="hint-cards" aria-label="${tx('Tips')}">
        <div class="hint-card">
          <span class="hint-ico">${icons.console}</span>
          <div class="hint-copy">
            <strong class="hint-title">${tx('Performance Overlay')} <span class="keycap">F9</span></strong>
            <span class="hint-desc">${tx('Press F9 to show FPS, frame time and video memory use.')}</span>
          </div>
        </div>
        <div class="hint-card">
          <span class="hint-ico">${icons.settings}</span>
          <div class="hint-copy">
            <strong class="hint-title">${tx('In-game settings')} <span class="keycap">F10</span></strong>
            <span class="hint-desc">${tx('Press F10 in game to change graphics and overlays.')}</span>
          </div>
        </div>
        <button type="button" class="hint-card clickable" data-tab="Logs">
          <span class="hint-ico">${icons.runtimes}</span>
          <div class="hint-copy">
            <strong class="hint-title">${tx('Logs')} <span class="keycap">→</span></strong>
            <span class="hint-desc">${tx('Review launch output and runtime status.')}</span>
          </div>
        </button>
      </section>` : ''}
    </div>`
}

const playPage: Page = {
  render: renderPlay, restoreFocus: true,
  update() {
    updateFactsBar()
    const quick = el('quick-graphics-body')
    if (quick) quick.classList.toggle('playing', isPlaying())
    if (!state.process?.active || state.process.kind !== 'shaders') updateShaderDrawer()
  },
}

export {
  ingestLogMetrics,
  playPage,
  resetLiveMetrics,
  updateFactsBar,
  playHeading,
  updateQuickGraphics,
  updateShaderDrawer,
}
