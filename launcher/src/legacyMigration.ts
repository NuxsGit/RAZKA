import { backendText } from './backend-text'
import { icons } from './controls'
import { t } from './i18n'
import type {
  Config,
  Hardware,
  LegacyCacheMode,
  LegacyFileStats,
  LegacyInstall,
  LegacyMigrationOptions,
  LegacyMigrationReport,
} from './types'
import { esc } from './ui'
import './legacy-migration.css'

export interface LegacySelection {
  configs: boolean
  saves: boolean
  shaderCache: boolean
  cacheMode: LegacyCacheMode
  mods: boolean
  replaceLauncher: boolean
}

export interface LegacyMigrationHost {
  invoke<T>(command: string, args?: Record<string, unknown>): Promise<T>
  pickFolder(): Promise<string | null>
  hardware?: Hardware
  flushPendingWrites(): Promise<void>
  applyMigration(config: Config, report: LegacyMigrationReport): Promise<void>
}

export interface LegacyMigrationDeps {
  invoke<T>(command: string, args?: Record<string, unknown>): Promise<T>
  flushPendingWrites(): Promise<void>
  onReport?(report: LegacyMigrationReport): void
  applyMigration(config: Config, report: LegacyMigrationReport): Promise<void>
}

export interface LegacyMigrationResult {
  report: LegacyMigrationReport
  reloadError?: unknown
}

/** Requested defaults: mods and in-place replacement are opt-in. */
export function defaultLegacySelection(): LegacySelection {
  return {
    configs: true,
    saves: true,
    shaderCache: true,
    cacheMode: 'copy',
    mods: false,
    replaceLauncher: false,
  }
}

export function isRadeon(hardware?: Hardware | null): boolean {
  return hardware?.vendorId === 0x1002
}

/** Empty categories are omitted rather than sent as failing import requests. */
export function legacyMigrationOptions(
  install: LegacyInstall,
  selected: LegacySelection,
): LegacyMigrationOptions {
  const replaceLauncher = selected.replaceLauncher && install.canReplace
  return {
    source: install.root,
    configs: selected.configs && install.configs.files > 0,
    saves: selected.saves && install.saves.files > 0,
    shaderCache: selected.shaderCache && install.shaderCache.files > 0,
    // An in-place cache is already at its destination and cannot link to itself.
    cacheMode: replaceLauncher ? 'copy' : selected.cacheMode,
    mods: selected.mods && install.mods.files > 0,
    replaceLauncher,
  }
}

export function hasLegacySelection(options: LegacyMigrationOptions): boolean {
  return options.configs || options.saves || options.shaderCache || options.mods || options.replaceLauncher
}

/** IPC, report publication and full state reload, independently DOM-testable. */
export async function executeLegacyMigration(
  install: LegacyInstall,
  selected: LegacySelection,
  deps: LegacyMigrationDeps,
): Promise<LegacyMigrationResult> {
  const options = legacyMigrationOptions(install, selected)
  if (!hasLegacySelection(options)) throw new Error(t('Select at least one item to import'))
  await deps.flushPendingWrites()
  const report = await deps.invoke<LegacyMigrationReport>('migrate_legacy_install', { options })
  // Publish the report before remounting the launcher shell. The dialog is
  // attached to document.body and therefore remains visible throughout reload.
  deps.onReport?.(report)
  let reloadError: unknown
  try {
    await deps.applyMigration(report.config, report)
  } catch (error) {
    reloadError = error
  }
  return { report, reloadError }
}

function tx(source: string, ...args: (string | number)[]): string {
  return esc(t(source, ...args))
}

function formatBytes(bytes: number): string {
  if (bytes >= 1024 ** 3) return t('{0} GiB', (bytes / 1024 ** 3).toFixed(1).replace(/\.0$/, ''))
  if (bytes >= 1024 ** 2) return t('{0} MiB', (bytes / 1024 ** 2).toFixed(1).replace(/\.0$/, ''))
  if (bytes >= 1024) return t('{0} KiB', Math.round(bytes / 1024))
  return t('{0} B', bytes)
}

function errorText(error: unknown): string {
  return backendText(error instanceof Error ? error.message : String(error))
}

interface DialogState {
  installs: LegacyInstall[]
  selectedId: string
  selection: LegacySelection
  amd: boolean
  scanning: boolean
  busy: boolean
  error?: unknown
  linkFailed: boolean
  report?: LegacyMigrationReport
  reloading: boolean
  reloadError?: unknown
}

function selectedInstall(state: DialogState): LegacyInstall | undefined {
  return state.installs.find(install => install.id === state.selectedId)
}

function renderInstallRows(state: DialogState): string {
  if (!state.installs.length) {
    return `<div class="legacy-empty">${state.scanning
      ? tx('Looking for VODKA, LarpCity and CNF/VIctory…')
      : tx('No old installation found automatically. Browse for its folder to inspect it.')}</div>`
  }
  return state.installs.map(install => {
    const checked = install.id === state.selectedId
    return `<label class="legacy-install${checked ? ' selected' : ''}${install.chosen ? ' chosen' : ''}">
      <input type="radio" name="legacy-install" value="${esc(install.id)}" data-legacy-install
        ${checked ? 'checked' : ''} ${state.busy || state.scanning ? 'disabled' : ''}>
      <span class="legacy-install-copy">
        <span class="legacy-install-title">
          <strong>${tx(install.kind)}</strong>
          ${install.version ? `<span class="legacy-tag">v${esc(install.version)}</span>` : ''}
          ${install.chosen ? `<span class="legacy-tag">${tx('Chosen folder')}</span>` : ''}
        </span>
        <bdi dir="ltr" class="legacy-path">${esc(install.root)}</bdi>
        <span class="legacy-install-sizes">
          <span>${tx('Configuration')} · ${esc(formatBytes(install.configs.bytes))}</span>
          <span>${tx('Saves')} · ${esc(formatBytes(install.saves.bytes))}</span>
          <span>${tx('Shader cache')} · ${esc(formatBytes(install.shaderCache.bytes))}</span>
          <span>${tx('Mods')} · ${esc(formatBytes(install.mods.bytes))}</span>
        </span>
      </span>
    </label>`
  }).join('')
}

interface OptionRow {
  key: 'configs' | 'saves' | 'shaderCache' | 'mods' | 'replaceLauncher'
  label: string
  description: string
  stat?: LegacyFileStats
  available: boolean
  badge?: string
  badgeActive?: boolean
}

function renderOptionRows(state: DialogState, install: LegacyInstall): string {
  const replace = state.selection.replaceLauncher && install.canReplace
  const rows: OptionRow[] = [
    {
      key: 'configs',
      label: 'Configuration & Keybinds',
      description: state.amd
        ? 'Only incompatible NVIDIA options change on Radeon. Keys, mouse sensitivity, FOV and post-processing stay intact.'
        : 'NVIDIA → AMD adaptation runs only when an AMD Radeon GPU is detected. Keybinds and visual preferences are preserved.',
      stat: install.configs,
      available: install.configs.files > 0,
      badge: 'AMD auto-adaptation',
      badgeActive: state.amd,
    },
    {
      key: 'saves',
      label: 'Saves',
      description: 'Story profiles and save containers, validated before the current saves are replaced.',
      stat: install.saves,
      available: install.saves.files > 0,
    },
    {
      key: 'shaderCache',
      label: 'Shader cache',
      description: 'Reuse compiled shaders to avoid a long first preparation.',
      stat: install.shaderCache,
      available: install.shaderCache.files > 0,
      badge: 'Recommended',
      badgeActive: true,
    },
    {
      key: 'mods',
      label: 'Mods & Scripts',
      description: 'ASI/DLL mods and VISE configuration. Reserved RAZKA runtime files are never overwritten.',
      stat: install.mods,
      available: install.mods.files > 0,
    },
    {
      key: 'replaceLauncher',
      label: 'Replace old launcher',
      description: install.canReplace
        ? 'Install the current RAZKA runtime and launcher in this portable folder. Old executables move to backups\\legacy-launcher, never deleted.'
        : 'Available only for a separate VODKA Portable folder with vodka.exe.',
      available: install.canReplace,
    },
  ]
  return rows.map(row => {
    const checked = row.available && state.selection[row.key]
    const disabled = state.busy || !row.available
    return `<div class="legacy-option-wrap">
      <label class="legacy-option${checked ? ' checked' : ''}${!row.available ? ' unavailable' : ''}">
        <input id="legacy-option-${row.key}" type="checkbox" data-legacy-option="${row.key}"
          ${checked ? 'checked' : ''} ${disabled ? 'disabled' : ''}>
        <span class="legacy-option-copy">
          <span class="legacy-option-title">
            <strong>${tx(row.label)}</strong>
            ${row.badge ? `<span class="legacy-badge${row.badgeActive ? ' active' : ''}">${tx(row.badge)}</span>` : ''}
            ${row.stat && row.available ? `<span class="legacy-option-size" title="${tx('{0} files', row.stat.files)}">${esc(formatBytes(row.stat.bytes))}</span>` : ''}
            ${!row.available && row.stat ? `<span class="legacy-option-size">${tx('Empty')}</span>` : ''}
          </span>
          <span class="legacy-option-desc">${tx(row.description)}</span>
        </span>
      </label>
      ${row.key === 'configs' && state.amd && checked ? `<p class="legacy-runtime-note">${tx('Adds rebar_zero_copy = auto and rt_mode = hybrid_quarter when absent. hybrid_quarter is a RAZKA roadmap setting and is not consumed by the current runtime yet.')}</p>` : ''}
      ${row.key === 'shaderCache' && checked ? `<div class="legacy-cache-mode" role="radiogroup" aria-label="${tx('Shader cache import mode')}">
        <label><input type="radio" name="legacy-cache-mode" value="copy" data-legacy-cache-mode
          ${state.selection.cacheMode === 'copy' || replace ? 'checked' : ''} ${state.busy ? 'disabled' : ''}>
          <span><strong>${tx('Copy cache')}</strong><small>${tx('Independent copy; works without special permission.')}</small></span></label>
        <label title="${replace ? tx('Already in place for a portable replacement') : ''}">
          <input type="radio" name="legacy-cache-mode" value="link" data-legacy-cache-mode
            ${state.selection.cacheMode === 'link' && !replace ? 'checked' : ''} ${state.busy || replace ? 'disabled' : ''}>
          <span><strong>${tx('Link cache')}</strong><small>${tx('Saves disk space. Windows may require Developer Mode or administrator approval.')}</small></span></label>
      </div>` : ''}
    </div>`
  }).join('')
}

const CATEGORY_LABELS: Record<string, () => string> = {
  configs: () => t('Configuration & Keybinds'),
  saves: () => t('Saves'),
  shaderCache: () => t('Shader cache'),
  mods: () => t('Mods & Scripts'),
  launcher: () => t('RAZKA launcher & runtime'),
}

export function renderLegacyReport(
  report: LegacyMigrationReport,
  reloading: boolean,
  reloadError?: unknown,
): string {
  const categories = report.categories
    .map(category => CATEGORY_LABELS[category]?.())
    .filter((label): label is string => Boolean(label))
  return `<div class="legacy-report">
    <div class="legacy-report-hero">
      <span class="legacy-report-check">${icons.check}</span>
      <div><h3>${tx('Migration complete')}</h3><p>${tx('Your previous RAZKA files were backed up before any replacement.')}</p></div>
    </div>
    <div class="legacy-report-stats">
      <span><strong>${tx('{0} files imported', report.importedFiles)}</strong><small>${esc(formatBytes(report.importedBytes))}</small></span>
      ${report.retainedFiles ? `<span><strong>${tx('{0} already in place', report.retainedFiles)}</strong><small>${tx('Kept intact')}</small></span>` : ''}
      ${report.deployedFiles ? `<span><strong>${tx('{0} RAZKA files deployed', report.deployedFiles)}</strong><small>${tx('Verified payload only')}</small></span>` : ''}
    </div>
    ${categories.length ? `<div class="legacy-report-tags">${categories.map(label => `<span class="legacy-tag">${tx(label)}</span>`).join('')}</div>` : ''}
    <dl class="legacy-report-paths">
      <div><dt>${tx('Pre-migration backup')}</dt><dd><bdi dir="ltr">${esc(report.backupDir)}</bdi></dd></div>
      ${report.legacyBackupDir ? `<div><dt>${tx('Archived legacy executables')}</dt><dd><bdi dir="ltr">${esc(report.legacyBackupDir)}</bdi></dd></div>` : ''}
    </dl>
    ${report.adjustments.length ? `<section class="legacy-adjustments">
      <h3>${tx('NVIDIA → AMD adaptations')}</h3>
      <ul>${report.adjustments.map(change => `<li><bdi dir="ltr">${esc(change)}</bdi></li>`).join('')}</ul>
      <p>${tx('Keybinds, mouse sensitivity, FOV and post-processing were left unchanged.')}</p>
      ${report.adjustments.some(change => change.startsWith('rt_mode:')) ? `<p>${tx('Note: hybrid_quarter was written to settings.ini as requested, but current runtime support is still pending.')}</p>` : ''}
    </section>` : ''}
    ${report.replacedLauncher ? `<p class="legacy-replaced-note">${tx('Open vodka-launcher.exe in {0} to use the converted portable installation.', report.installDir)}</p>` : ''}
    ${report.warnings.length ? `<details class="legacy-warnings" open><summary>${tx('Notes ({0})', report.warnings.length)}</summary>
      <ul>${report.warnings.map(warning => `<li>${esc(backendText(warning))}</li>`).join('')}</ul></details>` : ''}
    ${reloading ? `<p class="legacy-reload" role="status"><span class="legacy-spinner"></span>${tx('Reloading launcher settings, paths, mods and PC Setup…')}</p>`
      : reloadError !== undefined ? `<div class="legacy-error" role="alert"><strong>${tx('Import succeeded, but the launcher could not finish refreshing.')}</strong><p>${esc(errorText(reloadError))}</p><p>${tx('Close and reopen RAZKA to reload every view.')}</p></div>`
        : `<p class="legacy-reload done" role="status">${icons.check}${tx('Launcher state reloaded.')}</p>`}
  </div>`
}

function renderDialog(state: DialogState): string {
  const install = selectedInstall(state)
  const options = install ? legacyMigrationOptions(install, state.selection) : undefined
  const error = state.error !== undefined
    ? `<div class="legacy-error" role="alert"><p>${esc(errorText(state.error))}</p>
      ${state.linkFailed ? `<button type="button" class="btn sm" data-legacy-action="retry-copy">${icons.refresh}<span>${tx('Retry with cache copy')}</span></button>` : ''}</div>`
    : ''
  return `<header class="legacy-dialog-head">
      <div><h2 id="legacy-migration-title">${tx(state.report ? 'Migration complete' : 'Import or replace an old launcher')}</h2>
      <p>${tx(state.report ? 'Import report and safety copies' : 'VODKA, LarpCity and CNF/VIctory → RAZKA')}</p></div>
      <button type="button" class="btn sm icon-only ghost" data-legacy-action="close" aria-label="${tx('Close')}"
        ${state.busy || state.reloading ? 'disabled' : ''}>${icons.close}</button>
    </header>
    <div class="legacy-dialog-body" ${state.busy ? 'aria-busy="true"' : ''}>
      ${state.report ? renderLegacyReport(state.report, state.reloading, state.reloadError) : `
        ${error}
        <div class="legacy-toolbar">
          <button type="button" class="btn sm primary" data-legacy-action="browse" ${state.busy || state.scanning ? 'disabled' : ''}>
            ${icons.folder}<span>${tx('Browse for a folder...')}</span></button>
          <button type="button" class="btn sm ghost" data-legacy-action="rescan" ${state.busy || state.scanning ? 'disabled' : ''}>
            ${icons.refresh}<span>${tx(state.scanning ? 'Scanning…' : 'Scan again')}</span></button>
        </div>
        <div class="legacy-columns">
          <section class="legacy-installs" aria-label="${tx('Detected installations')}">
            <h3>${tx('Detected installations')}</h3>
            <div class="legacy-install-list">${renderInstallRows(state)}</div>
          </section>
          <section class="legacy-options" aria-label="${tx('Items to import')}">
            <h3>${tx('Items to import')}</h3>
            ${install ? `${renderOptionRows(state, install)}
              <p class="legacy-safety">${icons.shieldCheck}<span>${tx('A timestamped backups\\pre-migration-* copy of current RAZKA settings, keybinds and saves is always created first.')}</span></p>`
              : `<div class="legacy-empty">${tx('Select or browse for an installation to choose what to import.')}</div>`}
          </section>
        </div>`}
    </div>
    <footer class="legacy-dialog-foot">
      ${state.report ? `<button type="button" class="btn primary" data-legacy-action="close" ${state.reloading ? 'disabled' : ''}>${tx('Done')}</button>` : `
        <button type="button" class="btn" data-legacy-action="close" ${state.busy ? 'disabled' : ''}>${tx('Cancel')}</button>
        <button type="button" class="btn primary" data-legacy-action="migrate"
          ${state.busy || state.scanning || !options || !hasLegacySelection(options) ? 'disabled' : ''}>
          ${state.busy ? '<span class="legacy-spinner dark"></span>' : icons.download}
          <span>${tx(state.busy ? 'Backing up and importing…' : options?.replaceLauncher ? 'Replace and import' : 'Import selected')}</span>
        </button>`}
    </footer>`
}

let activeDialog: HTMLDialogElement | null = null

export function legacyMigrationDialogOpen(): boolean {
  return Boolean(activeDialog?.open)
}

export function legacyCacheLinkFailed(mode: LegacyCacheMode, error: unknown): boolean {
  const text = String(error)
  return mode === 'link' && /symbolic link|symlink|developer mode|required privilege|1314/i.test(text)
}

export async function openLegacyMigrationDialog(host: LegacyMigrationHost): Promise<void> {
  if (activeDialog?.open) {
    activeDialog.focus()
    return
  }
  const dialog = document.createElement('dialog')
  dialog.className = 'legacy-migration'
  dialog.setAttribute('aria-labelledby', 'legacy-migration-title')
  const state: DialogState = {
    installs: [],
    selectedId: '',
    selection: defaultLegacySelection(),
    amd: isRadeon(host.hardware),
    scanning: true,
    busy: false,
    linkFailed: false,
    reloading: false,
  }
  activeDialog = dialog

  const render = (focusSelector?: string) => {
    if (!dialog.isConnected) return
    const active = document.activeElement as HTMLElement | null
    const fallback = active && dialog.contains(active)
      ? active.id ? `#${CSS.escape(active.id)}`
        : active.dataset.legacyAction ? `[data-legacy-action="${active.dataset.legacyAction}"]`
          : active.dataset.legacyOption ? `#legacy-option-${active.dataset.legacyOption}` : undefined
      : undefined
    dialog.innerHTML = renderDialog(state)
    const selector = focusSelector ?? fallback
    if (selector) dialog.querySelector<HTMLElement>(selector)?.focus({ preventScroll: true })
  }

  let scanSerial = 0
  const hardware = host.hardware
    ? Promise.resolve(host.hardware)
    : host.invoke<Hardware>('hardware_info').catch(() => undefined)
  const scan = async (extra?: string) => {
    const serial = ++scanSerial
    state.scanning = true
    state.error = undefined
    state.linkFailed = false
    render()
    try {
      const [installs, detected] = await Promise.all([
        host.invoke<LegacyInstall[]>('detect_legacy_installs', { extra: extra ?? null }),
        hardware,
      ])
      if (serial !== scanSerial || !dialog.open) return
      state.amd = isRadeon(detected ?? host.hardware)
      state.installs = Array.isArray(installs) ? installs : []
      const chosen = extra ? state.installs.find(install => install.chosen) : undefined
      const retained = state.installs.find(install => install.id === state.selectedId)
      const next = chosen ?? retained ?? state.installs[0]
      state.selectedId = next?.id ?? ''
      if (!next?.canReplace) state.selection.replaceLauncher = false
      if (extra && !chosen) {
        state.error = t('No VODKA, LarpCity or CNF/VIctory installation was recognized in {0}.', extra)
      }
    } catch (error) {
      if (serial !== scanSerial || !dialog.open) return
      state.error = error
    } finally {
      if (serial === scanSerial && dialog.open) {
        state.scanning = false
        render('[data-legacy-install]:checked')
      }
    }
  }

  const migrate = async () => {
    const install = selectedInstall(state)
    if (!install || state.busy || state.scanning) return
    state.busy = true
    state.error = undefined
    state.linkFailed = false
    render('[data-legacy-action="migrate"]')
    try {
      const result = await executeLegacyMigration(install, state.selection, {
        invoke: <T>(command: string, args?: Record<string, unknown>) => host.invoke<T>(command, args),
        flushPendingWrites: host.flushPendingWrites,
        onReport(report) {
          state.report = report
          state.reloading = true
          state.busy = false
          render()
        },
        applyMigration: host.applyMigration,
      })
      if (!dialog.open) return
      state.reloading = false
      state.reloadError = result.reloadError
      render('[data-legacy-action="close"]')
    } catch (error) {
      if (!dialog.open) return
      state.busy = false
      state.error = error
      state.linkFailed = legacyCacheLinkFailed(state.selection.cacheMode, error)
      render(state.linkFailed ? '[data-legacy-action="retry-copy"]' : '[data-legacy-action="migrate"]')
    }
  }

  dialog.addEventListener('cancel', event => {
    if (state.busy || state.reloading) event.preventDefault()
  })
  dialog.addEventListener('close', () => {
    dialog.remove()
    if (activeDialog === dialog) activeDialog = null
  })
  dialog.addEventListener('keydown', event => {
    if (event.repeat && (event.key === 'Enter' || event.key === ' ')) event.preventDefault()
  })
  dialog.addEventListener('change', event => {
    if (state.busy) return
    const input = event.target as HTMLInputElement
    if (input.matches('[data-legacy-install]')) {
      state.selectedId = input.value
      const install = selectedInstall(state)
      if (!install?.canReplace) state.selection.replaceLauncher = false
      state.error = undefined
      render('[data-legacy-install]:checked')
    } else if (input.dataset.legacyOption) {
      const key = input.dataset.legacyOption as keyof Pick<LegacySelection, 'configs' | 'saves' | 'shaderCache' | 'mods' | 'replaceLauncher'>
      state.selection[key] = input.checked
      if (key === 'replaceLauncher' && input.checked) state.selection.cacheMode = 'copy'
      state.error = undefined
      state.linkFailed = false
      render(`#legacy-option-${key}`)
    } else if (input.matches('[data-legacy-cache-mode]')) {
      state.selection.cacheMode = input.value === 'link' ? 'link' : 'copy'
      state.error = undefined
      state.linkFailed = false
      render(`[data-legacy-cache-mode][value="${state.selection.cacheMode}"]`)
    }
  })
  dialog.addEventListener('click', event => {
    const button = (event.target as HTMLElement).closest<HTMLButtonElement>('[data-legacy-action]')
    if (!button || state.busy || (state.reloading && button.dataset.legacyAction === 'close')) return
    switch (button.dataset.legacyAction) {
      case 'close':
        dialog.close()
        break
      case 'browse':
        void host.pickFolder().then(chosen => {
          if (typeof chosen === 'string' && chosen && dialog.open) void scan(chosen)
        }).catch(error => {
          state.error = error
          render('[data-legacy-action="browse"]')
        })
        break
      case 'rescan':
        void scan()
        break
      case 'migrate':
        void migrate()
        break
      case 'retry-copy':
        state.selection.cacheMode = 'copy'
        void migrate()
        break
    }
  })

  document.body.append(dialog)
  dialog.showModal()
  render()
  await scan()
}
