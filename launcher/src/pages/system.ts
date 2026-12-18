import { backendText } from '../backend-text'
import { icons } from '../controls'
import { setNotice } from '../feedback'
import { t } from '../i18n'
import {
  compactGpuName,
  el,
  formatBytes,
  isBusyProcess,
  larpRootDir,
  selectedRuntimes,
  tx,
} from '../render'
import { state } from '../state'
import { type Package } from '../types'
import { esc } from '../ui'
import { type Page, views } from '../views'
import { invoke } from '@tauri-apps/api/core'
import { open } from '@tauri-apps/plugin-dialog'

function renderRuntimeBadgeHtml(status: string): string {
  if (state.runtimeLoading) return tx('Checking…')
  if (status === 'Verified') return tx('Verified')
  if (status === 'Downloading') return tx('Downloading')
  if (status === 'Installed') return tx('Needs repair')
  return tx('Not installed')
}

function runtimeDot(status: string): string {
  return status === 'Verified' ? 'ok' : status === 'Installed' ? 'warn' : status === 'Downloading' ? 'live' : 'hollow'
}

function renderRuntimeRow(pkg: Package): string {
  const id = esc(pkg.id)
  const status = state.runtimeBusy && state.runtimeProgress?.id === pkg.id ? 'Downloading' : pkg.status
  const unavailable = !state.config.paths.larpExe || state.runtimeLoading
  return `
    <article class="runtime-row">
      <div class="runtime-info">
        <div class="runtime-title-line">
          <span class="dot ${runtimeDot(status)}" id="rt-dot-${id}"></span>
          <h3 class="runtime-title" id="package-${id}">${tx(pkg.title)}</h3>
        </div>
        ${pkg.detail && pkg.detail !== pkg.title ? `<p class="runtime-detail">${tx(pkg.detail)}</p>` : ''}
        ${pkg.missing.length ? `<p class="runtime-files-note">${tx('Missing: {0}', pkg.missing.map(name => tx(name)).join(', '))}</p>` : ''}
        ${pkg.mismatched.length ? `<p class="runtime-files-note">${tx('SHA-256 differs: {0}', pkg.mismatched.map(name => tx(name)).join(', '))}</p>` : ''}
      </div>
      <div class="runtime-actions" role="group" aria-labelledby="package-${id}">
        <span class="component-status" id="badge-${id}" data-status="${esc(status)}">${renderRuntimeBadgeHtml(status)}</span>
        ${pkg.status !== 'Verified' ? `<button type="button" class="btn sm ${pkg.status === 'Installed' ? 'primary' : ''}" data-runtime="${id}" data-unavailable="${unavailable}">
          ${pkg.status === 'Installed' ? tx('Repair') : icons.download + tx('Install')}
        </button>` : ''}
        <button type="button" class="btn sm ghost icon-only component-more" id="more-${id}" popovertarget="actions-${id}" aria-label="${tx('More actions for {0}', t(pkg.title))}">⋯</button>
        <div popover="auto" id="actions-${id}" class="component-menu" role="group" aria-labelledby="package-${id}">
          <button type="button" class="btn sm ghost" data-runtime="import" data-package="${id}" data-unavailable="${unavailable}">${icons.upload}${tx('Import file…')}</button>
          <button type="button" class="btn sm ghost" data-open-runtime-folder="${id}"${!larpRootDir() ? ' disabled' : ''}>${icons.folder}${tx('Open folder')}</button>
        </div>
      </div>
      <div class="runtime-progress-slot" id="progress-${id}" hidden role="status">
        <div class="runtime-progress-meta">
          <span id="progress-label-${id}"></span>
          <span id="progress-pct-${id}"></span>
        </div>
        <div class="progress-track indeterminate" id="progress-track-${id}">
          <div class="progress-fill" id="progress-fill-${id}"></div>
        </div>
      </div>
    </article>`
}

function renderRuntimes(): string {
  const root = larpRootDir()
  const { recommended, optional, pending, verified } = selectedRuntimes()
  const ready = !!root && state.runtimesChecked && !state.runtimeLoading
  return `<div id="runtime-section" class="runtimes-stack">
    <div class="card-head">
      <h2 class="card-title">${tx('Runtimes')}</h2>
      <span class="component-status" data-status="${!pending.length && ready ? 'Verified' : ''}">${state.runtimeLoading ? tx('Checking…') : tx('{0}/{1} Verified', verified, recommended.length)}</span>
      ${pending.length && ready ? `<button type="button" class="btn sm primary" data-runtime="all">${icons.download}${tx('Install recommended')}</button>` : ''}
      <button type="button" class="btn sm" id="verify-runtimes" data-action="refresh-runtimes"${!root || state.runtimeBusy || state.runtimeLoading ? ' disabled' : ''}>${icons.shieldCheck}${tx('Verify all runtimes')}</button>
    </div>
    <p class="runtime-detail amd-runtime-note">${tx('AMD D3D12 runtime ships with VDL-FSR. FSR 4 is picked automatically on Radeon RX 9000 series; RX 7000 and older use FSR 3.')}</p>
    ${recommended.length ? `<section aria-labelledby="recommended-heading" class="runtime-list">${recommended.map(renderRuntimeRow).join('')}</section>` : ''}
    ${optional.length ? `<section aria-labelledby="optional-heading" class="runtime-list">
      <div class="card-head"><h2 class="card-title" id="optional-heading">${tx('Optional')}</h2></div>
      ${optional.map(renderRuntimeRow).join('')}
    </section>` : ''}
    ${!state.packages.length ? `<div class="empty-state">${state.runtimeLoading ? tx('Verifying local runtime SHA-256 digests…')
      : root ? tx('No components found. Recheck all to try again.') : tx('Check the VDL-FSR core in Settings → Folders first.')}</div>` : ''}
    ${root ? `<div class="runtimes-dir">
      <bdi dir="ltr" class="runtimes-dir-text" title="${esc(root)}">${esc(root)}</bdi>
      <button type="button" class="btn sm icon-only ghost" data-action="copy-runtime-dir" title="${tx('Copy runtime folder path')}" aria-label="${tx('Copy runtime folder path')}">${icons.copy}</button>
      <button type="button" class="btn sm" data-open-runtime-folder="">${icons.folder}${tx('Open folder')}</button>
    </div>` : ''}
  </div>`
}

function wireComponentMenus(): void {
  for (const button of document.querySelectorAll<HTMLButtonElement>('.component-more')) {
    const menu = button.popoverTargetElement as HTMLElement
    menu.addEventListener('toggle', () => {
      if (!menu.matches(':popover-open')) return
      const canvas = el('canvas')
      const close = () => { if (menu.isConnected) menu.hidePopover() }
      canvas?.addEventListener('scroll', close, { once: true })
      menu.addEventListener('beforetoggle', () => canvas?.removeEventListener('scroll', close), { once: true })
      const rect = button.getBoundingClientRect()
      const x = document.dir === 'rtl' ? rect.left : rect.right - menu.offsetWidth
      menu.style.left = Math.max(4, Math.min(x, innerWidth - menu.offsetWidth - 4)) + 'px'
      menu.style.top = (rect.bottom + menu.offsetHeight + 4 <= innerHeight
        ? rect.bottom + 4 : Math.max(4, rect.top - menu.offsetHeight - 4)) + 'px'
    })
    menu.addEventListener('click', event => {
      if ((event.target as Element).closest('button')) {
        menu.hidePopover()
        button.focus({ preventScroll: true })
      }
    })
  }
}

function drawRuntimeProgress(): void {
  const verify = el<HTMLButtonElement>('verify-runtimes')
  if (verify) verify.disabled = state.runtimeBusy || state.runtimeLoading || !larpRootDir()
  for (const pkg of state.packages) {
    const slot = el('progress-' + pkg.id)
    const badge = el('badge-' + pkg.id)
    const dot = el('rt-dot-' + pkg.id)
    if (!slot || !badge) continue

    const update = state.runtimeProgress
    const action = badge.parentElement?.querySelector<HTMLButtonElement>(':scope > [data-runtime]')
    if (action) action.hidden = pkg.status === 'Verified' || (state.runtimeBusy && update?.id === pkg.id)
    if (state.runtimeBusy && update?.id === pkg.id) {
      slot.hidden = false
      badge.dataset.status = 'Downloading'
      badge.innerHTML = renderRuntimeBadgeHtml('Downloading')
      if (dot) dot.className = 'dot live'

      const labelEl = el('progress-label-' + pkg.id)
      const pctEl = el('progress-pct-' + pkg.id)
      const track = el('progress-track-' + pkg.id)
      const fill = el('progress-fill-' + pkg.id)

      const sizeText = update.total
        ? `${formatBytes(update.bytes)} / ${formatBytes(update.total)}`
        : update.bytes > 0
          ? formatBytes(update.bytes)
          : ''
      const message = backendText(update.message)
      if (labelEl) labelEl.textContent = sizeText ? `${message} · ${sizeText}` : message

      const hasTotal = update.total != null && update.total > 0
      const pct = hasTotal ? Math.min(100, Math.round((Math.min(update.bytes, update.total!) / update.total!) * 100)) : null
      if (pctEl) pctEl.textContent = pct != null ? `${pct}%` : '…'
      if (track && fill) {
        track.classList.toggle('indeterminate', !hasTotal)
        fill.style.width = pct != null ? `${pct}%` : '34%'
      }
    } else {
      slot.hidden = true
      badge.dataset.status = pkg.status
      badge.innerHTML = renderRuntimeBadgeHtml(pkg.status)
      if (dot) dot.className = 'dot ' + runtimeDot(pkg.status)
    }
  }
}

async function refreshRuntimes(rerender = true): Promise<void> {
  const request = ++state.runtimeRequest
  state.runtimeLoading = true
  if (rerender && state.tab === 'System') views.renderPane()
  try {
    const next = await invoke<Package[]>('runtime_status', { larpExe: state.config.paths.larpExe })
    if (request === state.runtimeRequest) {
      state.packages = next
      state.runtimesChecked = true
    }
  } catch (error) {
    if (request === state.runtimeRequest && rerender) setNotice(error, true)
  } finally {
    if (request === state.runtimeRequest) {
      state.runtimeLoading = false
      if (state.tab === 'System') views.renderPane()
      else if (state.tab === 'Play') {
        views.updateQuickGraphics()
        views.updateFactsBar()
      } else if (state.tab === 'Settings' && (state.settingsTab === 'upscaling' ||
        state.changedOnly || (state.settingsTab === 'game' && state.config.launch.dsInput === 'sdl'))) {
        views.drawSettingsTabContent()
        views.updateChrome()
      } else {
        views.updateChrome()
      }
    }
  }
}

async function installRuntimeIds(ids: string[]): Promise<void> {
  if (state.runtimeBusy || state.setupBusy || isBusyProcess() || !state.config.paths.larpExe || !ids.length) return
  state.runtimeBusy = true
  state.runtimeRequest++
  state.runtimeLoading = false
  setNotice()
  views.updateChrome()

  try {
    const larpExe = state.config.paths.larpExe
    for (const id of ids) {
      state.runtimeProgress = { id, message: t('Installing {0}…', id), bytes: 0, total: null }
      views.updateChrome()
      drawRuntimeProgress()
      state.packages = await invoke<Package[]>('install_runtimes', { larpExe, id })
    }
    state.runtimesChecked = true
    setNotice(t('Runtime installation complete.'))
  } catch (error) {
    setNotice(error, true)
    await refreshRuntimes(false)
  } finally {
    state.runtimeBusy = false
    state.runtimeProgress = undefined
    if (state.tab === 'System') views.renderPane()
    else if (state.tab === 'Play') {
      views.updateQuickGraphics()
      views.updateFactsBar()
    } else if (state.tab === 'Settings') {
      views.drawSettingsTabContent()
      views.updateChrome()
    } else {
      views.updateChrome()
    }
  }
}

async function runRuntimeAction(act: string, id?: string): Promise<void> {
  if (state.runtimeBusy || state.setupBusy || isBusyProcess() || !state.config.paths.larpExe) return
  if (act === 'all') {
    await installRuntimeIds(selectedRuntimes().pending.map(pkg => pkg.id))
    return
  }
  let files: string[] = []
  if (act === 'import') {
    const selection = await open({
      title: t('Import runtime files'),
      multiple: true,
      filters: [{ name: t('Runtime files'), extensions: ['dll', 'zip', 'nupkg', 'txt'] }],
    })
    files = Array.isArray(selection) ? selection : selection ? [selection] : []
    if (!files.length || state.runtimeBusy || state.setupBusy || isBusyProcess()) return
  }

  state.runtimeBusy = true
  state.runtimeRequest++
  state.runtimeLoading = false
  state.runtimeProgress = {
    id: id ?? act,
    message: 'Preparing…',
    bytes: 0,
    total: null,
  }
  views.updateChrome()
  drawRuntimeProgress()
  setNotice()

  try {
    const larpExe = state.config.paths.larpExe
    state.packages =
      act === 'import'
        ? await invoke<Package[]>('import_runtime', { larpExe, id, files })
        : await invoke<Package[]>('install_runtimes', { larpExe, id: act })
    state.runtimesChecked = true
    setNotice(act === 'import' ? t('Verified and imported runtime files.') : t('Runtime installation complete.'))
  } catch (error) {
    setNotice(error, true)
    await refreshRuntimes(false)
  } finally {
    state.runtimeBusy = false
    state.runtimeProgress = undefined
    if (state.tab === 'System') views.renderPane()
    else if (state.tab === 'Play') {
      views.updateQuickGraphics()
      views.updateFactsBar()
    } else if (state.tab === 'Settings') {
      views.drawSettingsTabContent()
      views.updateChrome()
    } else {
      views.updateChrome()
    }
  }
}

async function openRuntimeFolder(pkgId: string): Promise<void> {
  if (!larpRootDir()) return
  await invoke<void>('open_runtime_folder', { larpExe: state.config.paths.larpExe, id: pkgId || null })
}

function renderHardware(): string {
  const hw = state.hardware
  const unknown = state.hardwarePending ? t('Detecting…') : t('Not reported')
  const facts = [
    [t('Graphics'), compactGpuName(hw?.gpu)],
    [t('Video memory'), hw?.vramBytes ? formatBytes(hw.vramBytes) : unknown],
    [t('Driver'), hw?.driver || unknown],
    [t('CPU'), hw?.logicalCores ? t('{0} threads', hw.logicalCores) : unknown],
    [t('OS'), hw?.os || unknown],
  ]
  return `<dl class="system-hardware">${facts.map(([label, value]) =>
    `<div><dt>${esc(label)}</dt><dd><bdi>${esc(value)}</bdi></dd></div>`).join('')}</dl>`
}

function renderSystem(): string {
  return `<div class="runtimes-stack system-page">
    ${renderHardware()}
    ${renderRuntimes()}
  </div>`
}

const systemPage: Page = {
  render: renderSystem,
  restoreFocus: true,
  mounted() {
    wireComponentMenus()
    drawRuntimeProgress()
  },
}

export {
  drawRuntimeProgress,
  installRuntimeIds,
  openRuntimeFolder,
  refreshRuntimes,
  runRuntimeAction,
  systemPage,
}
