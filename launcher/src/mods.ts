import { icons } from './controls'
import { t } from './i18n'
import { esc, renderSwitch } from './ui'

type ModFile = { name: string; enabled: boolean; conflict: boolean; size?: number }
type NativeMod = ModFile & { path: string; folder: string; shadowed: boolean; viaViceHook: boolean; kind?: string }
type Vise = {
  enabled: boolean; canToggle: boolean; pluginsDir: string; scriptsDir: string
  watch: boolean; plugins: ModFile[]; scripts: ModFile[]
}
export interface ModList {
  folders: { path: string; exists: boolean; default: boolean; fromEnv: boolean }[]
  mods: NativeMod[]
  noMods: boolean
  warnings: string[]
  vise: Vise | null
}

export interface CatalogMod {
  name: string; repo: string; category: string; description: string; licence: string; stars: number
}
export interface ModCatalog { items?: CatalogMod[]; loading: boolean; error: boolean }

// Each card is bound to the exact file shown. A rescan or reordering never
// retargets a click to another file at the same position.
export type ModChange =
  | { kind: 'native' | 'vise' }
  | { kind: 'file'; path: string }
  | { kind: 'plugin' | 'script'; name: string }

function formatSize(bytes?: number): string {
  if (!bytes) return ''
  return bytes >= 1024 ** 2 ? `${(bytes / 1024 ** 2).toFixed(1)} MB` : `${Math.max(1, Math.round(bytes / 1024))} KB`
}

export function renderMods(list: ModList | undefined, extra: string, nativeOff: boolean, busy: boolean, catalog: ModCatalog = { loading: false, error: false }) {
  const refresh = `<button class="btn sm" id="mods-refresh" data-action="mods-refresh">${icons.refresh}${esc(t('Refresh'))}</button>`
  if (!list) return `<div class="mods-page"><div class="mod-head">${refresh}</div><div class="mods-loading bento-card"><span class="dot live"></span>…</div></div>`

  function folder(kind: string, path: string, title: string, count: number) {
    const one = count === 1
    const noun = kind === 'plugins' ? t(one ? 'Plugin' : 'Plugins')
      : kind === 'scripts' ? t(one ? 'Script' : 'Scripts')
      : t(one ? 'Mod' : 'Mods')
    return `<div class="mod-folder">
      <div class="mod-folder-copy"><span class="mod-folder-icon">${icons.folder}</span><div><strong>${esc(title)}</strong><bdi class="mod-path mono" dir="ltr">${esc(path)}</bdi></div></div>
      <span class="tech-badge mono">${count} ${esc(noun)}</span>
      <button class="btn sm ghost" data-action="mods-open" data-folder="${kind}" id="mods-open-${kind}">${icons.folder}${esc(t('Open folder'))}</button>
    </div>`
  }

  function card(label: string, change: ModChange, checked: boolean, note = '', locked = false, size?: number) {
    const key = encodeURIComponent(JSON.stringify(change))
    const ext = label.split('.').pop()?.toUpperCase() ?? 'MOD'
    const meta = [note, formatSize(size)].filter(Boolean).join(' · ')
    return `<article class="mod-card${checked ? ' is-enabled' : ''}${locked ? ' is-locked' : ''}">
      <div class="mod-card-top"><span class="mod-extension mono">${esc(ext)}</span><span class="mod-state"><span class="dot ${checked ? 'ok' : 'hollow'}"></span>${checked ? esc(t('On')) : esc(t('Inactive'))}</span></div>
      <div class="mod-card-copy"><bdi>${esc(label)}</bdi>${meta ? `<small>${esc(meta)}</small>` : '<small>RAZKA / NATIVE</small>'}</div>
      <div class="mod-card-toggle">${renderSwitch('mod', key, label, checked, busy || locked)}</div>
    </article>`
  }

  const disabled = nativeOff || list.noMods
  const paused = t('Inactive')
  const conflict = t('File conflict')
  const nativeSections = list.folders.map(dir => {
    const kind = dir.default ? 'default' : 'extra'
    const title = dir.fromEnv ? 'LARP_MODS_DIR' : dir.default ? t('Mods folder') : t('Extra mods folder')
    const files = list.mods.filter(file => file.folder === dir.path)
    return `<section class="mod-group">${folder(kind, dir.path, title, files.length)}
      ${files.length ? `<div class="mod-grid">${files.map(file => {
        const note = file.conflict ? conflict : file.shadowed ? t('Duplicate name') : disabled ? paused : file.viaViceHook ? 'ViceHook' : ''
        return card(file.name, { kind: 'file', path: file.path }, file.enabled, note, file.conflict, file.size)
      }).join('')}</div>` : ''}
    </section>`
  }).join('')

  const vise = list.vise
  function group(kind: 'plugin' | 'script', path: string, files: ModFile[]) {
    const title = kind === 'plugin' ? t('Plugins') : t('Scripts')
    const inactive = !vise?.enabled || (kind === 'script' &&
      !vise.plugins.some(file => file.enabled && file.name.toLowerCase() === 'vise-luau.asi'))
    return `<section class="mod-group">${folder(kind + 's', path, title, files.length)}
      <div class="mod-grid">${files.map(file =>
        card(file.name, { kind, name: file.name }, file.enabled, file.conflict ? conflict : inactive ? paused : '', file.conflict, file.size),
      ).join('')}</div>
    </section>`
  }
  const visePanel = vise ? `
    <section class="vise-section">
      <div class="vise-master bento-card">
        <div><span class="card-kicker">VISE / LUAU</span><h3>VISE</h3><p>${esc(vise.canToggle ? t('Scripts require vise-luau.asi.') : t('Check the VISE installation.'))} ${vise.watch ? '' : esc(t('Live reload is off.'))}</p></div>
        ${renderSwitch('mod', encodeURIComponent(JSON.stringify({ kind: 'vise' } satisfies ModChange)), 'VISE', vise.enabled, busy || !vise.canToggle)}
      </div>
      ${group('plugin', vise.pluginsDir, vise.plugins)}
      ${group('script', vise.scriptsDir, vise.scripts)}
    </section>` : ''

  return `<div class="mods-page">
    <section class="mods-overview bento-card">
      <div class="mods-overview-head">
        <div><span class="card-kicker">${esc(t('Mods'))}</span><h2>${list.mods.filter(mod => mod.enabled && !disabled).length} <span>${esc(t('On'))}</span></h2><p>${esc(t('Only add mods you trust. Copy .dll or .asi files directly into the mods folder.'))}</p></div>
        <div class="mods-master-toggle"><strong>${esc(t('Native mods'))}</strong>${list.noMods ? '<span class="tech-badge mono">LARP_NO_MODS=1</span>' : ''}${renderSwitch('mod', encodeURIComponent(JSON.stringify({ kind: 'native' } satisfies ModChange)), t('Native mods'), !disabled, busy || list.noMods)}</div>
      </div>
      <div class="mods-dropzone" id="mods-dropzone">
        <span class="dropzone-icon">${icons.upload}</span>
        <div><strong>${esc(t('Drag & drop')).toLocaleUpperCase()}</strong><span class="mono">.ASI · .DLL · .LUAU</span></div>
        <button type="button" class="btn sm" id="mods-import" data-action="mods-import"${busy ? ' disabled' : ''}>${icons.download}${esc(t('Browse'))}</button>
      </div>
      ${busy ? `<p class="callout" role="status">${esc(t('Stop the current operation before changing mods.'))}</p>` : ''}
    </section>
    <section class="mod-catalog bento-card">
      <div class="mod-catalog-head">
        <div><h3>${esc(t('PortWatch mod library'))}</h3><p class="setting-desc">${esc(t('Community catalogue. Downloads open on GitHub; review each mod before installing.'))}</p></div>
        <button type="button" class="btn sm" data-action="mods-catalog"${catalog.loading ? ' disabled' : ''}>${esc(t(catalog.loading ? 'Loading…' : catalog.items ? 'Refresh library' : 'Load library'))}</button>
      </div>
      ${catalog.error ? `<p class="callout" role="status">${esc(t('Could not load the mod library. Try again later.'))}</p>` : ''}
      ${catalog.items ? `<input id="mod-catalog-search" type="search" aria-label="${esc(t('Search mods'))}" placeholder="${esc(t('Search mods'))}"><p class="setting-desc">${esc(t('{0} projects · compatibility is not guaranteed.', catalog.items.length))}</p><div class="mod-catalog-list">${catalog.items.map(item => `
        <article class="mod-catalog-item"><div><strong>${esc(item.name)}</strong><small>${esc(item.repo)} · ${esc(item.category)} · ★ ${item.stars}</small><p>${esc(item.description)}</p><small>${esc(item.licence)}</small></div>
        <button type="button" class="btn sm" data-action="mods-release" data-repo="${esc(item.repo)}">${esc(t('View downloads'))}</button></article>`).join('')}</div>` : ''}
    </section>
    <div class="mod-head mods-toolbar">${refresh}</div>
    ${list.warnings.length ? `<details class="mod-warning bento-card"><summary>${esc(t('Check your mod folders.'))}</summary>${list.warnings.map(warning => `<bdi class="mod-path">${esc(warning)}</bdi>`).join('')}</details>` : ''}
    ${nativeSections || `<div class="empty-state bento-card">${esc(t('Select the game folder and vodka.exe.'))}</div>`}
    ${list.mods.length === 0 ? `<p class="setting-desc">${esc(t('No native mods found.'))}</p>` : ''}
    <section class="extra-mods bento-card">
      <div><strong>${esc(t('Extra mods folder'))}</strong><p class="setting-desc">${esc(t('Optional. Mods here load first.'))}</p>${extra && !list.folders.some(f => f.path === extra) ? `<bdi class="mod-path mono" dir="ltr">${esc(extra)}</bdi>` : ''}</div>
      <div class="mod-buttons">${extra ? `<button id="mods-clear" class="btn sm ghost" data-action="mods-clear" ${busy ? 'disabled' : ''}>${esc(t('Clear'))}</button>` : ''}<button id="mods-browse" class="btn sm" data-action="mods-browse" ${busy ? 'disabled' : ''}>${esc(t('Browse'))}</button></div>
    </section>
    ${visePanel}
    <div class="mod-head mods-footer"><p class="setting-desc">${esc(t('Check the console for mods that failed to load.'))}</p><button class="btn sm" data-tab="Console">${esc(t('Console'))}${icons.arrowRight}</button></div>
  </div>`
}
