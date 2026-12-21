import {
  advancedEngineFields, advancedOverrideFields, cameraFields, dualsenseFields, gameTabLaunchFields,
  gameTabPathKeys, graphicsTabFields, postfxFields, settingsTabs, uiFields, upscalingTabFields, worldFields,
} from '../../controls'
import type { Definition, SettingsTab } from '../../types'
import { bindingSettingKeys } from './bindings'

export type Section = { id: SettingsTab; label: string; keys: string[] }

export function settingsSections(definitions: Iterable<Definition>, _overrides: readonly string[] = []): Section[] {
  const experimental = [...definitions].filter(def => def.advanced).map(def => def.key)
  const sections: Record<SettingsTab, string[]> = {
    graphics: graphicsTabFields,
    upscaling: upscalingTabFields,
    quality: worldFields,
    effects: postfxFields,
    controls: [...cameraFields, ...dualsenseFields, ...bindingSettingKeys],
    ui: [...uiFields, 'ui_font_size', 'uiScale'],
    game: [...gameTabLaunchFields, ...gameTabPathKeys],
    advanced: [...advancedEngineFields, ...advancedOverrideFields, 'shaderReplace', ...experimental],
  }
  // A key belongs to exactly one page: anything promoted to a themed page leaves Advanced.
  const assigned = new Set(
    (Object.keys(sections) as SettingsTab[])
      .filter(id => id !== 'advanced')
      .flatMap(id => sections[id]),
  )
  sections.advanced = sections.advanced.filter(key => !assigned.has(key))
  return settingsTabs.map(tab => ({ ...tab, keys: sections[tab.id] }))
}

// Only When::Start settings must wait for another launch. When::Reset
// settings can also take effect when the game recreates its renderer.
export const startOnly = new Set([
  'resolution', 'hdr', 'depth_of_field', 'vignette', 'aim_vignette', 'dark_edges',
  'heat_haze', 'reflection_quality', 'prompts',
])
