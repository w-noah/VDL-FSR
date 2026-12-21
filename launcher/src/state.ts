import type { DiagnosticStatus } from './api/diagnostics'
import type { CurrentSaves, SaveBackup } from './api/saves'
import { type ModList } from './mods'
import { ShaderStats } from './shaderStats'
import {
  type Bindings,
  type Bootstrap,
  type Config,
  type Definition,
  type Hardware,
  type LiveTelemetry,
  type LogFilter,
  type Package,
  type PathCheckState,
  type Paths,
  type RuntimeProgress,
  type SaveSource,
  type SettingsTab,
  type Tab,
  type Values,
} from './types'

type CacheEdit = { value: string; saved?: Promise<boolean> }

type NoticeAction = { label: string; action: string; primary?: boolean }

// Bootstrap supplies boot and config before any page is mounted.
class LauncherState {
  boot!: Bootstrap
  config!: Config
  tab: Tab = 'Play'
  hardware: Hardware | undefined
  hardwarePending = true
  values: Values = {}
  definitions = new Map<string, Definition>()
  process: DiagnosticStatus | undefined
  starting = false
  stopping = false
  launchStartedAt: number | null = null
  launchRunningAt: number | null = null
  launchSeenActive = false
  runtimeBusy = false
  runtimeLoading = false
  runtimeProgress: RuntimeProgress | undefined
  packages: Package[] = []
  runtimesChecked = false
  runtimeRequest = 0
  settingsRequest = 0
  cacheEdit: CacheEdit | undefined
  cacheWrite: { value: string; done: Promise<void> } | undefined
  configQueue: Promise<void> = Promise.resolve()
  settingsQueue: Promise<void> = Promise.resolve()
  pendingSettingWrites: Values = {}
  settingFlushTimer: number | undefined
  savingCount = 0
  saveError: { message: string; retry?: () => Promise<void> } | undefined
  saveFlashText = ''
  saveFlashTimer: number | undefined
  ready = false
  nrAvailable = false
  nrSupported = false
  nrDepsReady = false
  nrMissing: string[] = []
  nrEnabled = false
  nrBusy = false
  pathStates: Record<keyof Paths, PathCheckState> = {
    gameDir: { state: 'missing', detail: 'Checking…' },
    larpExe: { state: 'missing', detail: 'Checking…' },
    dataDir: { state: 'missing', detail: 'Checking…' },
    cacheDir: { state: 'missing', detail: 'Checking…' },
    bindings: { state: 'optional', detail: 'Optional' },
    shaderReplace: { state: 'optional', detail: 'Auto' },
    modsDir: { state: 'optional', detail: 'Optional' },
  }
  notice: { text: string; error: boolean; actions?: NoticeAction[] } | undefined
  logSearch = ''
  logFilter: LogFilter = 'all'
  autoScroll = true
  settingsTab: SettingsTab = 'graphics'
  changedOnly = false
  lastSaveFailure: { error: unknown } | undefined
  telemetry: LiveTelemetry = { startedAt: null, fps: null, frameMs: null }
  shaderStats = new ShaderStats()
  shaderResult: { interrupted: boolean; notice?: LauncherState['notice'] } | undefined
  mods: ModList | undefined
  modsBusy = false
  modsRequest = 0
  setupBusy: string | null = null
  setupResults: Record<string, string> = {}
  saveOverview?: {
    dataDir: string
    current?: CurrentSaves
    currentError?: string
    backups?: SaveBackup[]
    backupsError?: string
    sourcesError?: string
  }
  saveUndo?: { dataDir: string; backupId: string }
  saveSources: SaveSource[] | null = null
  savesExtra: string | null = null
  saveSourcesRequest = 0
  saveSourcesNotice: LauncherState['notice']
  bindingsState: Bindings | undefined
  bindingsSource: { path: string; digest: string | null } | undefined
  bindingsError: string | undefined
  bindingsLoading = false
  bindingsRevision = 0
  bindingsQueue: Promise<void> = Promise.resolve()
  bindingsSaveTimer: number | undefined
  capturingBind: { action: string; index: number | null } | null = null
  capturedButton: number | null = null
  keybindsOpen = false
  lookKeysOpen = false
}

const state = new LauncherState()

export { state, type CacheEdit, type NoticeAction }
