import { getCurrentWindow } from '@tauri-apps/api/window'
import { icons } from './controls'
import { t } from './i18n'
import { state } from './state'
import { esc } from './ui'

const RUNNING_LINGER_MS = 1400
const START_GRACE_MS = 1800
const FADE_MS = 200
const TICK_MS = 100

let tick: number | undefined
let hideTimer: number | undefined

function overlay(): HTMLElement | null {
  return document.getElementById('launch-overlay')
}

function stopTick(): void {
  if (tick !== undefined) {
    window.clearInterval(tick)
    tick = undefined
  }
}

function ensureTick(): void {
  if (tick === undefined && typeof window !== 'undefined') {
    tick = window.setInterval(syncLaunchOverlay, TICK_MS)
  }
}

function formatElapsed(ms: number): string {
  const total = Math.max(0, Math.floor(ms / 1000))
  const minutes = String(Math.floor(total / 60)).padStart(2, '0')
  const seconds = String(total % 60).padStart(2, '0')
  return `${minutes}:${seconds}`
}

function showOverlay(node: HTMLElement): void {
  if (hideTimer !== undefined) {
    window.clearTimeout(hideTimer)
    hideTimer = undefined
  }
  node.hidden = false
  node.classList.remove('is-closing')
}

function hideOverlay(node: HTMLElement): void {
  stopTick()
  if (node.hidden || node.classList.contains('is-closing')) return
  node.classList.add('is-closing')
  hideTimer = window.setTimeout(() => {
    hideTimer = undefined
    const current = overlay()
    if (current?.classList.contains('is-closing')) {
      current.hidden = true
      current.classList.remove('is-closing')
    }
  }, FADE_MS)
}

function phase(elapsed: number, running: boolean): { index: number; text: string } {
  const active = !!state.process?.active
  const message = (state.process?.message ?? '').toLowerCase()
  if (active && (state.process?.kind === 'shaders' || message.includes('first start') || message.includes('preparing'))) {
    return { index: 1, text: t('Preparing shaders') + '…' }
  }
  if (running || (active && elapsed >= 2500) || message === 'game running') {
    return { index: 2, text: t('Waiting for game window') }
  }
  if (active) return { index: 1, text: t('Starting process') }
  return { index: 0, text: t('Preparing launch') }
}

function renderOverlay(node: HTMLElement, elapsed: number, running: boolean): void {
  const current = phase(elapsed, running)
  const phaseEl = node.querySelector<HTMLElement>('#launch-phase-text')
  if (phaseEl) phaseEl.textContent = current.text
  const elapsedEl = node.querySelector<HTMLElement>('#launch-elapsed')
  if (elapsedEl) elapsedEl.textContent = formatElapsed(elapsed)
  for (let step = 0; step < 3; step++) {
    const item = node.querySelector<HTMLElement>(`[data-launch-step="${step}"]`)
    if (!item) continue
    item.classList.toggle('is-done', step < current.index)
    item.classList.toggle('is-now', step === current.index)
  }
  const cancel = node.querySelector<HTMLButtonElement>('#launch-cancel')
  if (cancel) {
    const stopped = state.stopping
    cancel.disabled = stopped || !state.process?.active
    cancel.textContent = stopped ? t('Stopping…') : t('Cancel launch')
  }
}

export function launchOverlayHtml(): string {
  return `
    <div class="launch-overlay" id="launch-overlay" role="dialog" aria-modal="true" aria-labelledby="launch-overlay-title" hidden>
      <div class="launch-overlay-veil"></div>
      <div class="launch-beacon-wrap">
        <section class="launch-beacon">
          <div class="launch-beacon-shimmer" aria-hidden="true"></div>
          <div class="launch-emblem" aria-hidden="true">
            <span class="launch-emblem-core">${icons.logo}</span>
          </div>
          <div class="launch-beacon-main">
            <div class="launch-beacon-title" id="launch-overlay-title">${esc(t('Entering the game…'))}</div>
            <div class="launch-beacon-sub">
              <b id="launch-phase-text">${esc(t('Preparing launch'))}</b>
              <span class="launch-sep">·</span>
              <span>${esc(t('First start may take a few seconds'))}</span>
            </div>
          </div>
          <div class="launch-beacon-side">
            <div class="launch-beacon-timer">${esc(t('Elapsed'))} <b id="launch-elapsed">00:00</b></div>
            <button type="button" class="launch-cancel" id="launch-cancel" data-action="cancel-launch" disabled>${esc(t('Cancel launch'))}</button>
          </div>
        </section>
        <div class="launch-beacon-tip">${esc(t('In game: F9 performance · F10 settings'))}</div>
      </div>
    </div>`
}

export function syncLaunchOverlay(): void {
  const node = overlay()
  if (!node) return
  const startedAt = state.launchStartedAt
  if (startedAt === null || state.stopping) {
    hideOverlay(node)
    return
  }
  const elapsed = Math.max(0, Date.now() - startedAt)
  const active = !!state.process?.active
  const runningAt = state.launchRunningAt
  if (runningAt !== null) {
    if (!active) {
      state.launchStartedAt = null
      state.launchRunningAt = null
      state.launchSeenActive = false
      hideOverlay(node)
      return
    }
    if (Date.now() - runningAt >= RUNNING_LINGER_MS) {
      state.launchStartedAt = null
      state.launchRunningAt = null
      state.launchSeenActive = false
      hideOverlay(node)
      if (state.config?.launch?.autoMinimize !== false) {
        try {
          void getCurrentWindow().minimize().catch(() => {})
        } catch {
          // Ignore outside a Tauri window context.
        }
      }
      return
    }
    showOverlay(node)
    renderOverlay(node, elapsed, true)
    ensureTick()
    return
  }
  if (active || state.starting || (!state.launchSeenActive && elapsed < START_GRACE_MS)) {
    showOverlay(node)
    renderOverlay(node, elapsed, false)
    ensureTick()
    return
  }
  state.launchStartedAt = null
  state.launchSeenActive = false
  hideOverlay(node)
}
