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
// 只用于启动时先显示上次结果；每次启动仍会在后台重新校验。
const CACHE_TTL = 10 * 60 * 1000

let result: UpdateInfo | undefined
let checking = false
let inflight: Promise<UpdateInfo | undefined> | undefined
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

async function fetchUpdate(showProgress: boolean): Promise<UpdateInfo | undefined> {
  if (inflight) return inflight
  checking = true
  if (showProgress) paint()
  inflight = (async () => {
    try {
      const fresh = await invoke<UpdateInfo>('check_update', { current: LAUNCHER_VERSION })
      result = fresh
      writeCache(fresh)
      checking = false
      paint()
      return fresh
    } catch {
      checking = false
      if (!showProgress && result) {
        paint()
        return undefined
      }
      const button = document.getElementById('check-update') as HTMLButtonElement | null
      const label = document.getElementById('check-update-label')
      if (button) {
        button.disabled = false
        button.classList.add('is-error')
      }
      if (label) label.textContent = tx('Check failed · Retry')
      return undefined
    } finally {
      inflight = undefined
    }
  })()
  return inflight
}

export async function checkForUpdates(options: { force?: boolean } = {}): Promise<UpdateInfo | undefined> {
  if (!options.force) {
    const cached = readCache()
    if (cached) {
      result = cached
      paint()
      // 启动时先显示缓存，同时在后台静默刷新，避免新版本被缓存拖住。
      void fetchUpdate(false)
      return cached
    }
  }
  return fetchUpdate(true)
}

export function onCheckUpdateClick(): void {
  void (async () => {
    const fresh = await fetchUpdate(true)
    const target = fresh ?? result
    if (target?.has_update) {
      void invoke('open_url', { url: target.url }).catch(() => undefined)
    }
  })()
}
