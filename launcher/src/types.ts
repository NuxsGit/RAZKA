export type Values = Record<string, string>
export type Language =
  | 'auto'
  | 'ar'
  | 'en'
  | 'zh-CN'
  | 'zh-TW'
  | 'es'
  | 'pt-BR'
  | 'fr'
  | 'de'
  | 'ru'
  | 'it'
  | 'pl'
  | 'tr'
  | 'ko'
export type Tab = 'Play' | 'Radeon' | 'Setup' | 'Settings' | 'Mods' | 'Runtimes' | 'Console'
export type ProcessKind = 'play' | 'shaders' | 'profile'
export type SettingsTab = 'graphics' | 'upscaling' | 'radeon' | 'keybinds' | 'game' | 'advanced'
export type SprintMode = 'click' | 'hold' | 'tap' | 'holda'
export type PromptStyle = 'auto' | 'keys' | 'xbox' | 'playstation'
export type AutoCenterMode = 'auto' | 'off' | 'on'
export type LogFilter = 'all' | 'info' | 'warn' | 'error' | 'shaders'
export type FsrVersion = 'auto' | '3.1' | '4'
export type PresetId = 'radeon' | 'ember' | 'obsidian' | 'paper' | 'zinc' | 'chalk' | 'ink'
export type BackendPresetId = 'radeon' | 'ember' | 'obsidian' | 'paper' | 'zinc' | 'chalk'

export interface Paths {
  gameDir: string
  larpExe: string
  dataDir: string
  cacheDir: string
  bindings: string
  shaderReplace: string
  modsDir: string
}

export interface LaunchOptions {
  console: string
  resolution: string
  fsrVersion: FsrVersion
  gpuProfile: 'auto' | 'rdna3' | 'rdna4'
  skipIntro: boolean
  streamBudget: number | null
  cardBudget: number | null
  keptMipsMb: number | null
  ultimateEdition: boolean
  viceCityPack: boolean
  dlssPreset: string
  dlssInt8: string
  rt: string
  mipBias: number | null
  subrenderWorkers: number
  lazyPipelines: boolean
  prepareMode: 'full' | 'balanced' | 'fast'
  perfOverlay: boolean
  hidePipelineBanner: boolean
  autoMinimize: boolean
  gameLanguage: string
  ultrawide: boolean
  disableNativeMods: boolean
  allowTearing: boolean
  vsync: boolean
  asyncCompute: boolean
  weatherFix: boolean
  gpuCrashDiagnostics: boolean
  dsInput: 'auto' | 'native' | 'sdl'
  dsTriggers: boolean
  dsTriggerStrength: string
  dsLightbar: string
  dsHaptics: boolean
  dstorageCacheGb: number | null
  useMfgUnlocker: boolean
  mfgUnlocker: string
}

export interface Theme {
  preset: string
  colors: Values
}

export interface RadeonGuide {
  antiLag2: boolean
  chill: boolean
  chillMin: number
  chillMax: number
  boost: boolean
}

export interface Config {
  paths: Paths
  launch: LaunchOptions
  radeon: RadeonGuide
  theme: Theme
  language: Language
}

export interface Definition {
  key: string
  label: string
  description: string
  choices: string[]
  defaultDetail: string | null
  advanced: boolean
  launchOnly: boolean
}

export interface Bootstrap {
  appVersion: string
  systemLanguage: string | null
  config: Config
  configPath: string
  defaultLaunch: LaunchOptions
  singleKeyActions: string[]
  definitions: Definition[]
  notice: string | null
}

export interface UpdateInfo {
  currentVersion: string
  latestVersion: string
  updateAvailable: boolean
  releaseName: string
  releaseUrl: string
  notes: string
  assetUrl: string | null
  assetSize: number | null
  checksumsUrl: string | null
  source?: string
}

export interface UpdateProgress {
  stage: string
  message: string
  bytes: number
  total: number | null
}

export interface VideoMemory {
  usedBytes: number
  budgetBytes: number
}

export interface Hardware {
  gpu: string | null
  vendorId: number | null
  /** PCI device id from DXGI (native AMD generation / RDNA 4 detection). */
  deviceId?: number | null
  vramBytes: number | null
  memory?: VideoMemory | null
  logicalCores: number
  os: string
}

export interface ProcessStatus {
  kind: ProcessKind
  active: boolean
  message: string
  done: number | null
  total: number | null
  failed: boolean
  cancelled: boolean
  startupError: 'agility' | 'gameBuild' | null
}

export interface LogLine {
  source: string
  text: string
}

export interface StoredLogLine extends LogLine {
  category: 'game' | 'shaders'
  level: 'info' | 'warn' | 'error'
  timestamp: string
}

export interface Package {
  id: string
  title: string
  detail: string
  folder: string
  status: 'Verified' | 'Installed' | 'Missing'
  missing: string[]
  mismatched: string[]
}

export interface RuntimeProgress {
  id: string
  message: string
  bytes: number
  total: number | null
}

export interface PathCheckState {
  state: 'ok' | 'missing' | 'optional' | 'error'
  detail: string
}

export interface LiveTelemetry {
  startedAt: number | null
  fps: number | null
  frameMs: number | null
  hasIntervalTotal?: boolean
  /** Number of presents in the full reporting window. */
  frameSamples?: number
  shortestMs?: number
  p50Ms?: number
  p95Ms?: number
  p99Ms?: number
  longestMs?: number
  /** Most recent one-second runtime sample, independent of the window above. */
  cpuMs?: number
  gpuMs?: number
}

export interface Bindings {
  /** bindings.ini `Enabled`; false when the user turned RAZKA's mouse & keyboard off (e.g. for TrueKeys). Not editable in the UI, only round-tripped. */
  enabled: boolean
  sensitivity: number
  nativeAim: boolean
  aimSensitivity: number
  invertY: boolean
  menuMouse: boolean
  prompts: PromptStyle
  keyboardDriving: boolean
  vehicleAutoCenter: AutoCenterMode
  nativeActions: boolean
  wheelWeaponSwitch: boolean
  sprintMode: SprintMode
  keys: Record<string, string[]>
}

export interface BindingsPayload {
  path: string
  exists: boolean
  bindings: Bindings
}

export interface SetupCheck {
  id: string
  title: string
  status: 'ok' | 'warn' | 'bad' | 'info'
  detail: string
  fix?: string | null
  admin: boolean
  reboot: boolean
}

export interface SaveSource {
  dataDir: string
  label: string
  slots: number
  newest: number
}

export type LegacyCacheMode = 'copy' | 'link'

export interface LegacyFileStats {
  files: number
  bytes: number
}

export interface LegacyInstall {
  id: string
  root: string
  kind: string
  family: string
  version: string | null
  portable: boolean
  canReplace: boolean
  chosen: boolean
  configs: LegacyFileStats
  saves: LegacyFileStats
  shaderCache: LegacyFileStats
  mods: LegacyFileStats
}

export interface LegacyMigrationOptions {
  source: string
  configs: boolean
  saves: boolean
  shaderCache: boolean
  cacheMode: LegacyCacheMode
  mods: boolean
  replaceLauncher: boolean
}

export interface LegacyMigrationReport {
  backupDir: string
  legacyBackupDir: string | null
  importedFiles: number
  importedBytes: number
  retainedFiles: number
  deployedFiles: number
  categories: string[]
  adjustments: string[]
  warnings: string[]
  cacheMode: LegacyCacheMode | null
  replacedLauncher: boolean
  installDir: string
  config: Config
}
