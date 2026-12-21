import { advancedEngineFields, advancedGroup, advancedGroups, advancedOverrideFields, icons } from '../../controls'
import { LAUNCHER_LANGUAGES, t } from '../../i18n'
import { cameraFields, dualsenseFields, gameTabLaunchFields, uiFields } from '../../controls'
import { NR_HINT, nrDepsWarning, nrLabelHtml, nrToggleHtml } from '../../nr'
import { renderFieldByKey, renderPathSettingRow, tx } from '../../render'
import { renderUiScaleControl } from '../../scale'
import { state } from '../../state'
import { esc } from '../../ui'
import { renderLauncherRows } from '../settings-launcher-rows'
import { renderBindingSettings } from './keybinds'
import type { Section } from './sections'

function renderAppearanceSection(): string {
  const currentLang = state.config.language
  const langSelectHtml = `
    <div class="select-wrap">
      <select id="launcher-language" class="select-native" data-launcher-language="1">
        ${LAUNCHER_LANGUAGES.map(([code, label]) => `<option value="${esc(code)}"${currentLang === code ? ' selected' : ''}>${esc(code === 'auto' ? t(label) : label)}</option>`).join('')}
      </select>
      <span class="select-chevron">${icons.chevron}</span>
    </div>`
  const currentHotkeyLang = state.config.hotkeyLanguage ?? 'auto'
  const hotkeyOptions: [string, string][] = [
    ['auto', t('Follow launcher')],
    ['zh-CN', '简体中文'],
    ['en', 'English'],
  ]
  const hotkeySelectHtml = `
    <div class="select-wrap">
      <select id="hotkey-language" class="select-native" data-hotkey-language="1">
        ${hotkeyOptions.map(([code, label]) => `<option value="${esc(code)}"${currentHotkeyLang === code ? ' selected' : ''}>${esc(label)}</option>`).join('')}
      </select>
      <span class="select-chevron">${icons.chevron}</span>
    </div>`

  return `
    <div class="adv-section">
      <h3 class="adv-section-title">${esc(t('Language & Scale'))}</h3>
      <div class="flat-rows">
        <div class="setting-row" data-row-key="language">
          <div class="setting-info">
            <div class="setting-label-row">
              <label class="setting-label" for="launcher-language">${esc(t('Launcher Language'))}</label>
            </div>
          </div>
          <div class="setting-control-cell wide">${langSelectHtml}</div>
        </div>
        <div class="setting-row" data-row-key="hotkeyLanguage">
          <div class="setting-info">
            <div class="setting-label-row">
              <label class="setting-label" for="hotkey-language">${esc(t('Hotkey Language'))}</label>
            </div>
            <p class="setting-desc">${esc(t('Language of the in-game F9/F10 menus and pipeline preparation prompts.'))}</p>
          </div>
          <div class="setting-control-cell wide">${hotkeySelectHtml}</div>
        </div>
        ${renderFieldByKey('ui_font_size')}
        <div class="setting-row" data-row-key="uiScale">
          <div class="setting-info">
            <div class="setting-label-row">
              <span class="setting-label">${esc(t('Interface size'))}</span>
            </div>
          </div>
          <div class="setting-control-cell">${renderUiScaleControl()}</div>
        </div>
      </div>
    </div>`
}

function folderRows(): string {
  return `<div class="flat-rows">
      ${['gameDir', 'larpExe', 'dataDir', 'cacheDir'].map(key => renderPathSettingRow(key as Parameters<typeof renderPathSettingRow>[0])).join('')}
    </div>`
}

function fields(keys: string[]): string {
  return `<div class="flat-rows">${keys.map(renderFieldByKey).join('')}</div>`
}

function group(label: string, contents: string): string {
  return `<div class="adv-section"><h3 class="adv-section-title">${tx(label)}</h3>${contents}</div>`
}

function nrSettingRow(): string {
  const warning = state.nrDepsReady ? '' : `<p class="setting-warn">${esc(nrDepsWarning())}</p>`
  return `<div class="setting-row" data-row-key="nrEnabled">
    <div class="setting-info">
      <div class="setting-label-row">
        <span class="setting-label">${nrLabelHtml()}</span>
      </div>
      <p class="setting-desc">${esc(t(NR_HINT))}</p>
      ${warning}
    </div>
    <div class="setting-control-cell">${nrToggleHtml()}</div>
  </div>`
}

export function renderSection(section: Section, filtering: boolean): string {
  switch (section.id) {
    case 'graphics':
      return `${group('Console Profile', fields(['console']))}${group('Display Output', fields(['display_mode', 'resolution', 'ultrawide']))}${group('Color & HDR', fields(['hdr', 'gamma']))}${group('Frame Sync', fields(['vsync', 'allowTearing', 'frame_rate']))}`
    case 'upscaling':
      return `${group('Upscaling', fields(['upscaler', 'upscaler_mode', 'upscaler_sharpening']))}${group('Frame Generation', fields(['frame_generation', 'frame_generator']))}${state.nrSupported ? nrSettingRow() : ''}`
    case 'quality':
      return `${group('Graphics Quality', fields(['texture_detail', 'draw_scale']))}${group('World Density', fields(['crowd_density', 'traffic_density']))}`
    case 'effects':
      return `${group('Lens', fields(['motion_blur', 'depth_of_field']))}${group('Screen', fields(['vignette', 'aim_vignette', 'dark_edges', 'heat_haze']))}`
    case 'controls':
      return `${group('Camera & View', fields(cameraFields))}${group('Controller', fields(dualsenseFields))}${renderBindingSettings()}`
    case 'ui':
      return `${renderAppearanceSection()}${group('Overlay', fields(uiFields))}${group('Launcher', renderLauncherRows())}`
    case 'game':
      return `${group('Game', fields(gameTabLaunchFields))}${group('Paths', folderRows())}`
    case 'advanced': {
      const engineKeys = new Set(advancedEngineFields)
      const overrideKeys = new Set(advancedOverrideFields)
      const experimentalKeys = section.keys.filter(key => !engineKeys.has(key) && !overrideKeys.has(key) && key !== 'shaderReplace')
      const experimentalGroups = advancedGroups.map(label => {
        const keys = experimentalKeys.filter(key => state.definitions.get(key) && advancedGroup(state.definitions.get(key)!) === label)
        return keys.length ? group(label, fields(keys)) : ''
      }).join('')
      return `${filtering ? '' : `<button type="button" class="btn sm ghost reload-ini" data-action="reload-settings"
          title="${tx('Reload settings.ini from disk')}">${icons.refresh}<span>${tx('Reload INI')}</span></button>`}
        ${group('Performance', fields(advancedEngineFields))}
        ${group('Overrides & Entitlements', fields(advancedOverrideFields) + renderPathSettingRow('shaderReplace'))}
        ${experimentalKeys.length ? `<div class="experimental-warning" role="note">
          <strong>${tx('Untested engine settings')}</strong>
          ${tx('Untested on PC. May cause rendering errors.')}
        </div>${experimentalGroups}` : ''}`
    }
    default:
      return fields(section.keys)
  }
}
