import type { SegmentedOption } from '../../controls'
import type { Bindings } from '../../types'

// Contract tests compare these defaults with bindings.rs `Bindings::default`.
export const bindingDefaults: Omit<Bindings, 'enabled' | 'keys'> = {
  sensitivity: 0.135, nativeAim: true, aimSensitivity: 0.0015, invertY: false,
  menuMouse: true, prompts: 'auto', keyboardDriving: true, vehicleAutoCenter: 'auto',
  nativeActions: true, autoPadLayout: true, wheelWeaponSwitch: true, sprintMode: 'tap',
}

export const defaultKeys: Bindings['keys'] = {
  MoveUp: ['W'], MoveDown: ['S'], MoveLeft: ['A'], MoveRight: ['D'], Sprint: [],
  RT: ['Mouse1'], LT: ['Mouse2'], A: ['Shift', 'Enter'], B: ['R', 'Backspace'],
  X: ['Space', 'X'], Y: ['F'], LB: ['Tab'], RB: ['Q', 'Mouse5'], LS: ['Ctrl'], RS: ['C', 'Mouse3'],
  Menu: ['Esc'], View: ['V'], DpadUp: ['Up'], DpadDown: ['Down'], DpadLeft: ['Left'], DpadRight: ['E', 'Right'],
  Headlights: ['H'], QuickThrow: ['G'], SwitchShoulder: ['X'], Dive: ['Ctrl'], VehicleAim: ['Mouse2'],
  Horn: ['N'], Handbrake: ['Space'], AircraftYawLeft: ['Q'], AircraftYawRight: ['E'],
  AircraftPitchForward: ['Shift'], AircraftPitchBack: ['Ctrl'], AircraftGear: ['G'], Focus: ['CapsLock', 'Mouse4'],
  RightStickMouse: ['Alt'], LookUp: ['I'], LookDown: ['K'], LookLeft: ['J'], LookRight: ['L'],
}

/** Settings rows shown on Controls & View; keys are `bindings.<property>` row keys. */
export const bindingSettingKeys: string[] = [
  'bindings',
  'bindings.nativeAim',
  'bindings.aimSensitivity',
  'bindings.sensitivity',
  'bindings.invertY',
  'bindings.menuMouse',
  'bindings.wheelWeaponSwitch',
  'bindings.prompts',
  'bindings.nativeActions',
  'bindings.autoPadLayout',
  'bindings.keyboardDriving',
  'bindings.vehicleAutoCenter',
  'bindings.sprintMode',
]

export function bindingChanged(b: Bindings | undefined, key: string): boolean {
  if (!b) return false
  if (Object.hasOwn(defaultKeys, key)) {
    const current = b.keys[key] ?? []
    const stock = defaultKeys[key]
    return current.length !== stock.length || current.some((k, i) => k !== stock[i])
  }
  if (!Object.hasOwn(bindingDefaults, key)) return false
  const prop = key as keyof typeof bindingDefaults
  return b[prop] !== bindingDefaults[prop]
}

export function resetBinding(b: Bindings, key: string): void {
  if (Object.hasOwn(defaultKeys, key)) b.keys[key] = [...defaultKeys[key]]
  else if (Object.hasOwn(bindingDefaults, key)) {
    Object.assign(b, { [key]: bindingDefaults[key as keyof typeof bindingDefaults] })
  }
}

export interface KeybindActionMeta {
  key: string
  label: string
  pad: string
  description: string
}

export interface KeybindGroupMeta {
  title: string
  collapsible?: boolean
  actions: KeybindActionMeta[]
}

export const sprintModeOptions: SegmentedOption[] = [
  { value: 'tap', label: 'Tap A' },
  { value: 'holda', label: 'Hold A' },
  { value: 'click', label: 'Click LS' },
  { value: 'hold', label: 'Hold LS' },
]

export const promptStyleOptions: SegmentedOption[] = [
  { value: 'auto', label: 'Auto (PC)' },
  { value: 'keys', label: 'PC Keys' },
  { value: 'xbox', label: 'Xbox' },
  { value: 'playstation', label: 'PlayStation' },
]

export const autoCenterOptions: SegmentedOption[] = [
  { value: 'auto', label: 'Auto (1.5s)' },
  { value: 'off', label: 'Off' },
  { value: 'on', label: 'Stock' },
]

// This changes how on-foot bindings are interpreted. It has no key capture.
export const autoPadLayoutControl = {
  key: 'autoPadLayout',
  label: 'Match controller layout',
  description: 'Matches keyboard keys to your in-game controller layout.',
} as const

export const keybindGroups: KeybindGroupMeta[] = [
  {
    title: 'Extra PC keys',
    actions: [
      { key: 'Headlights', label: 'Headlights', pad: 'PC key', description: 'Toggles vehicle headlights without ducking (H by default).' },
      { key: 'QuickThrow', label: 'Quick throw / Detonate', pad: 'PC key', description: 'Throws equipped throwable while aiming and detonates explosives (G by default).' },
      { key: 'SwitchShoulder', label: 'Switch shoulder', pad: 'PC key', description: 'Swaps left/right aiming shoulder without jumping (X by default).' },
      { key: 'Dive', label: 'Dive underwater', pad: 'PC key', description: 'Dives underwater while swimming (Ctrl by default).' },
      { key: 'VehicleAim', label: 'Aim from vehicle', pad: 'PC key', description: 'Aims from cars and boats without braking or opening the Weapon Wheel (RMB by default).' },
      { key: 'Focus', label: 'Focus / Special ability', pad: 'LS+RS', description: 'Single-button Focus / Special trigger (CapsLock or Mouse4 by default).' },
    ],
  },
  {
    title: 'Vehicles and aircraft',
    actions: [
      { key: 'Horn', label: 'Horn', pad: 'LS', description: '' },
      { key: 'Handbrake', label: 'Handbrake', pad: 'Car A', description: 'Car handbrake while driving; Space stays Jump on foot and boats.' },
      { key: 'AircraftYawLeft', label: 'Aircraft yaw left', pad: 'Air X', description: 'Rudder yaw left while flying planes, helicopters, or blimps (Q by default).' },
      { key: 'AircraftYawRight', label: 'Aircraft yaw right', pad: 'Air B', description: 'Rudder yaw right while flying planes, helicopters, or blimps (E by default).' },
      { key: 'AircraftPitchForward', label: 'Aircraft pitch forward', pad: 'LS Up', description: 'Lower the nose. Bind both pitch directions to use forward/back for throttle.' },
      { key: 'AircraftPitchBack', label: 'Aircraft pitch back', pad: 'LS Down', description: 'Raise the nose. Clear either pitch direction to restore forward/back for pitch.' },
      { key: 'AircraftGear', label: 'Landing gear', pad: 'LS', description: 'Toggle landing gear while piloting. This key takes priority over Quick Throw.' },
    ],
  },
  {
    title: 'Movement and sprint',
    actions: [
      { key: 'MoveUp', label: 'Move forward / Accelerate', pad: 'LS Up', description: '' },
      { key: 'MoveDown', label: 'Move backward / Brake', pad: 'LS Down', description: '' },
      { key: 'MoveLeft', label: 'Move left / Steer left', pad: 'LS Left', description: '' },
      { key: 'MoveRight', label: 'Move right / Steer right', pad: 'LS Right', description: '' },
      { key: 'Sprint', label: 'Auto-sprint (optional)', pad: 'Sprint', description: '' },
    ],
  },
  {
    title: 'Combat and actions',
    actions: [
      { key: 'RT', label: 'Fire / Attack', pad: 'RT', description: 'Fire or accelerate. Hold O (+ 9/0) for partial trigger pressure.' },
      { key: 'LT', label: 'Aim / Brake', pad: 'LT', description: 'Aim or brake. Hold U (+ 7/8) for partial trigger pressure.' },
      { key: 'A', label: 'Run / Sprint / Confirm', pad: 'A', description: 'Shift sprints. Enter confirms menus.' },
      { key: 'B', label: 'Reload / Cancel / Melee', pad: 'B', description: '' },
      { key: 'X', label: 'Jump / Climb / Boat jump', pad: 'X', description: '' },
      { key: 'Y', label: 'Enter / Exit vehicle', pad: 'Y', description: '' },
      { key: 'LB', label: 'Weapon wheel', pad: 'LB', description: 'Hold Tab for Weapon Wheel (mouse selects; scroll cycles items).' },
      { key: 'RB', label: 'Take cover / Fire from vehicle', pad: 'RB', description: '' },
      { key: 'LS', label: 'Crouch / Gear', pad: 'LS', description: 'Ctrl and Shift only lean while driving.' },
      { key: 'RS', label: 'Look behind', pad: 'RS', description: 'Look behind on foot and in vehicles (C or Middle Click).' },
    ],
  },
  {
    title: 'Phone and menus',
    actions: [
      { key: 'Menu', label: 'Pause menu', pad: 'Menu', description: '' },
      { key: 'View', label: 'Map / View', pad: 'View', description: 'Opens the map. Hold D-Pad Down + Space to cycle cameras.' },
      { key: 'DpadUp', label: 'D-Pad Up / Phone', pad: 'D-Up', description: 'Opens phone / navigates up.' },
      { key: 'DpadDown', label: 'D-Pad Down', pad: 'D-Down', description: 'Hold for Quick Navigation. Press Space while holding to cycle cameras.' },
      { key: 'DpadLeft', label: 'D-Pad Left', pad: 'D-Left', description: 'Left contextual action / radio.' },
      { key: 'DpadRight', label: 'Interact / D-Pad Right', pad: 'D-Right', description: 'Context interact, partner menu, and headlights fallback (E or Right).' },
    ],
  },
  {
    title: 'Minigame right stick controls',
    collapsible: true,
    actions: [
      { key: 'RightStickMouse', label: 'Hold for Mouse Right-Stick', pad: '360° RS', description: 'Hold to steer the right stick with mouse during minigames.' },
      { key: 'LookUp', label: 'Right stick up', pad: 'RS Up', description: 'Keyboard Right Stick up fallback (I by default).' },
      { key: 'LookDown', label: 'Right stick down', pad: 'RS Down', description: 'Keyboard Right Stick down fallback (K by default).' },
      { key: 'LookLeft', label: 'Right stick left', pad: 'RS Left', description: 'Keyboard Right Stick left fallback (J by default).' },
      { key: 'LookRight', label: 'Right stick right', pad: 'RS Right', description: 'Keyboard Right Stick right fallback (L by default).' },
    ],
  },
]

// The launcher groups by control type. Runtime dispatch in gameinput/mnk.rs
// instead depends on the seat, aiming, swimming, menus and stick overrides.
const onFoot = ['foot', 'aim']
const movement = [...onFoot, 'swim', 'vehicle', 'boat', 'aircraft']
const driving = ['vehicle', 'boat']
const gameplay = [...onFoot, ...driving]
const navigation = [...gameplay, 'menu']
export const actionContexts: Record<string, string[]> = {
  MoveUp: movement, MoveDown: movement, MoveLeft: movement, MoveRight: movement,
  Sprint: onFoot, RT: movement, LT: onFoot, A: [...onFoot, 'menu'], B: navigation,
  X: ['foot', 'boat'], Y: movement, LB: gameplay, RB: gameplay, LS: onFoot, RS: gameplay,
  Menu: [...movement, 'menu'], View: movement, DpadUp: navigation, DpadDown: navigation,
  DpadLeft: navigation, DpadRight: navigation,
  Headlights: driving, QuickThrow: onFoot, SwitchShoulder: ['aim'], Dive: ['swim'], VehicleAim: driving,
  Horn: driving, Handbrake: ['vehicle'], AircraftYawLeft: ['aircraft'], AircraftYawRight: ['aircraft'],
  AircraftPitchForward: ['aircraft'], AircraftPitchBack: ['aircraft'], AircraftGear: ['aircraft'],
  Focus: gameplay, RightStickMouse: ['stick'], LookUp: ['stick'], LookDown: ['stick'], LookLeft: ['stick'], LookRight: ['stick'],
}

// The backend canonicalizes spelling but preserves hexadecimal virtual keys.
// A generic modifier overlaps either side. Left and right remain independent.
const virtualKeys: Record<string, number> = {
  Mouse1: 1, Mouse2: 2, Mouse3: 4, Mouse4: 5, Mouse5: 6, Backspace: 8, Tab: 9, Enter: 13,
  Shift: 16, Ctrl: 17, Alt: 18, CapsLock: 20, Esc: 27, Space: 32, PageUp: 33, PageDown: 34,
  End: 35, Home: 36, Left: 37, Up: 38, Right: 39, Down: 40, Insert: 45, Delete: 46,
  LShift: 160, RShift: 161, LCtrl: 162, RCtrl: 163, LAlt: 164, RAlt: 165,
}

function codes(token: string): (number | string)[] {
  if (/^F\d+$/.test(token)) return [111 + Number(token.slice(1))]
  if (/^Num\d$/.test(token)) return [96 + Number(token.slice(3))]
  if (token.length === 1) return [token.toUpperCase().charCodeAt(0)]
  const vk = /^0x/i.test(token) ? Number(token) : virtualKeys[token]
  if (vk >= 16 && vk <= 18) return [160 + (vk - 16) * 2, 161 + (vk - 16) * 2]
  return [vk ?? token]
}

export type BindingConflict = { index: number; others: string[] }

export function bindingConflicts(keys: Bindings['keys'], single: string[]): Map<string, BindingConflict[]> {
  const result = new Map<string, BindingConflict[]>()
  const slots = Object.entries(keys).flatMap(([action, list]) =>
    (single.includes(action) ? list.slice(0, 1) : list).map((token, index) => ({
      action, index, keys: codes(token), contexts: actionContexts[action] ?? [],
    })))
  for (const slot of slots) {
    const others = slots.filter(other => other.action !== slot.action &&
      slot.keys.some(code => other.keys.includes(code)) &&
      slot.contexts.some(ctx => other.contexts.includes(ctx)))
    if (!others.length) continue
    const conflicts = result.get(slot.action) ?? []
    conflicts.push({ index: slot.index, others: [...new Set(others.map(o => o.action))] })
    result.set(slot.action, conflicts)
  }
  return result
}
