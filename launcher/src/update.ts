import { invoke } from '@tauri-apps/api/core'
import { icons } from './controls'
import { tx } from './render'
import { LAUNCHER_VERSION } from './version'

type UpdateInfo = {
  has_update: boolean
  current: string
  latest: string
  tag: string
  url: string
  published_at: string
  prerelease: boolean
}

const CACHE_KEY = 'vdl-fsr:update-check'
const CACHE_TTL = 6 * 60 * 60 * 1000

let result: UpdateInfo | undefined
let checking = false
let scheduled = false

function readCache(): UpdateInfo | undefined {
  try {
    const raw = localStorage.getItem(CACHE_KEY)
    if (!raw) return undefined
    const cached = JSON.parse(raw) as { at: number; info: UpdateInfo }
    if (!cached?.info || Date.now() - cached.at > CACHE_TTL) return undefined
    return cached.info
  } catch {
    return undefined
  }
}

function writeCache(info: UpdateInfo): void {
  try {
    localStorage.setItem(CACHE_KEY, JSON.stringify({ at: Date.now(), info }))
  } catch {
    // 缓存不可用不影响检查本身。
  }
}

function paint(): void {
  const button = document.getElementById('check-update') as HTMLButtonElement | null
  const label = document.getElementById('check-update-label')
  if (!button || !label) return
  button.classList.remove('is-checking', 'is-latest', 'is-update', 'is-error')
  if (checking) {
    button.classList.add('is-checking')
    button.disabled = true
    button.title = ''
    label.textContent = tx('Checking…')
    return
  }
  button.disabled = false
  if (!result) {
    button.title = ''
    label.textContent = tx('Check for updates')
    return
  }
  const latestLabel = result.latest.replace('-p', 'p')
  if (result.has_update) {
    const channel = result.prerelease ? tx('Beta') : tx('Stable')
    button.classList.add('is-update')
    button.title = tx('Open the release page')
    label.textContent = tx('Update {0} · {1}', latestLabel, channel)
    return
  }
  button.classList.add('is-latest')
  button.title = ''
  label.textContent = tx('Up to date · {0}', latestLabel)
}

export function refreshUpdateButton(): void {
  paint()
}

export function renderUpdateButton(): string {
  if (!scheduled) {
    scheduled = true
    setTimeout(() => void checkForUpdates(), 4000)
  }
  return `<button type="button" class="update-btn" id="check-update" data-action="check-update">${icons.refresh}<span id="check-update-label">${tx('Check for updates')}</span></button>`
}

export async function checkForUpdates(options: { force?: boolean } = {}): Promise<void> {
  if (checking) return
  if (!options.force) {
    const cached = readCache()
    if (cached) {
      result = cached
      paint()
      return
    }
  }
  checking = true
  paint()
  try {
    result = await invoke<UpdateInfo>('check_update', { current: LAUNCHER_VERSION })
    writeCache(result)
  } catch {
    checking = false
    const button = document.getElementById('check-update') as HTMLButtonElement | null
    const label = document.getElementById('check-update-label')
    if (button) {
      button.disabled = false
      button.classList.add('is-error')
    }
    if (label) label.textContent = tx('Check failed · Retry')
    return
  }
  checking = false
  paint()
}

export function onCheckUpdateClick(): void {
  if (checking) return
  if (result?.has_update) {
    void invoke('open_url', { url: result.url }).catch(() => undefined)
    return
  }
  void checkForUpdates({ force: true })
}
