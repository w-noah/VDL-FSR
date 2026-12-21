import { t } from './i18n'

const MIN_PHASE_MS = 230
const MIN_SHOW_MS = 1900
const DONE_HOLD_MS = 240
const FADE_MS = 300

const shownAt = typeof performance !== 'undefined' ? performance.now() : Date.now()
let requestedStep = 0
let shownStep = 0
let lastPaintAt = shownAt
let allDone = false
let finishing = false
let phaseTimer: number | null = null

function now(): number {
  return typeof performance !== 'undefined' ? performance.now() : Date.now()
}

function splash(): HTMLElement | null {
  return document.getElementById('boot-splash')
}

const PHASE_KEYS = [
  'Starting launcher',
  'Loading launcher configuration',
  'Initializing runtime environment',
  'Preparing workspace and interface',
] as const

function setStatus(step: number): void {
  const node = splash()
  if (!node) return
  const label = node.querySelector<HTMLElement>('[data-boot-status]')
  if (label) label.textContent = t(PHASE_KEYS[Math.max(0, Math.min(3, step))])
}

export function localizeBootSplash(): void {
  setStatus(shownStep)
}

function setProgress(step: number): void {
  const node = splash()
  if (!node) return
  const values = [12, 42, 72, 100]
  const percent = values[Math.max(0, Math.min(3, step))]
  const fill = node.querySelector<HTMLElement>('[data-boot-progress]')
  const bar = node.querySelector<HTMLElement>('[data-boot-progress-bar]')
  if (fill) fill.style.width = `${percent}%`
  if (bar) bar.setAttribute('aria-valuenow', String(percent))
}

function paint(step: number): void {
  const node = splash()
  if (!node) return
  setProgress(step)
  setStatus(step)
  shownStep = step
  lastPaintAt = now()
  if (step >= 3) scheduleFade()
}

function scheduleFade(): void {
  const elapsed = now() - shownAt
  const hold = Math.max(DONE_HOLD_MS, MIN_SHOW_MS - elapsed)
  window.setTimeout(() => {
    finishing = true
    const node = splash()
    if (!node) return
    node.classList.add('is-leaving')
    window.setTimeout(() => node.remove(), FADE_MS)
  }, hold)
}

function pump(): void {
  if (finishing) return
  const goal = allDone ? 3 : requestedStep
  if (shownStep >= goal) return
  const wait = MIN_PHASE_MS - (now() - lastPaintAt)
  if (wait > 0) {
    if (phaseTimer === null) {
      phaseTimer = window.setTimeout(() => {
        phaseTimer = null
        pump()
      }, wait)
    }
    return
  }
  let next = shownStep + 1
  if (!allDone && next > requestedStep) return
  if (allDone && shownStep < 2) next = shownStep + 1
  paint(next)
  pump()
}

export function setBootPhase(step: number): void {
  if (finishing || allDone) return
  requestedStep = Math.max(requestedStep, Math.min(step, 2))
  pump()
}

function endBootSplash(): void {
  if (finishing || allDone) return
  allDone = true
  pump()
}

export function finishBootSplash(): void {
  requestedStep = 2
  endBootSplash()
}

setProgress(0)
