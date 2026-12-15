import { icons } from '../controls'
import { t } from '../i18n'
import { RAZKA_LINKS } from '../links'
import type { Tab } from '../types'
import { esc } from '../ui'

const radeonIcon = '<svg viewBox="0 0 18 18" fill="none" stroke="currentColor" stroke-width="1.5" aria-hidden="true"><path d="M9 1.8 16 5.8v6.4L9 16.2 2 12.2V5.8L9 1.8Z"/><path d="m6 11.8 3-6 3 6M7.1 9.8h3.8"/></svg>'
const githubIcon = '<svg viewBox="0 0 18 18" fill="currentColor" aria-hidden="true"><path d="M9 1.5a7.5 7.5 0 0 0-2.37 14.62c.38.07.51-.16.51-.36v-1.4c-2.09.46-2.53-.89-2.53-.89-.34-.87-.84-1.1-.84-1.1-.68-.47.05-.46.05-.46.76.05 1.16.78 1.16.78.67 1.15 1.76.82 2.19.63.07-.49.26-.82.48-1.01-1.67-.19-3.42-.84-3.42-3.7 0-.82.29-1.49.77-2.01-.08-.19-.33-.95.07-1.98 0 0 .63-.2 2.06.77a7.1 7.1 0 0 1 3.75 0c1.43-.97 2.06-.77 2.06-.77.4 1.03.15 1.79.07 1.98.48.52.77 1.19.77 2.01 0 2.87-1.76 3.5-3.43 3.69.27.23.51.69.51 1.39v2.06c0 .2.13.44.52.36A7.5 7.5 0 0 0 9 1.5Z"/></svg>'

export const NAVIGATION: readonly { id: Tab; label: string; icon: string }[] = [
  { id: 'Play', label: 'Dashboard', icon: icons.play },
  { id: 'Radeon', label: 'Radeon', icon: radeonIcon },
  { id: 'Setup', label: 'PC Setup', icon: icons.setup },
  { id: 'Settings', label: 'Settings', icon: icons.settings },
  { id: 'Mods', label: 'Mods', icon: icons.mods },
  { id: 'Runtimes', label: 'Runtimes', icon: icons.runtimes },
  { id: 'Console', label: 'Console', icon: icons.console },
]

export function renderShell(tab: Tab): string {
  const tx = (source: string) => esc(t(source))
  return `
    <div class="app-frame" id="app-frame">
      <div class="titlebar" data-tauri-drag-region>
        <div class="titlebar-context" data-tauri-drag-region><span class="titlebar-dot"></span><span>RAZKA</span><span class="titlebar-separator">/</span><span>${tx('Radeon Edition')}</span></div>
        <div class="win-controls" role="group" aria-label="${tx('Window controls')}">
          <button type="button" class="win-btn" data-action="win-min" title="${tx('Minimize')}" aria-label="${tx('Minimize window')}">${icons.winMin}</button>
          <button type="button" class="win-btn" id="win-max-btn" data-action="win-max" title="${tx('Maximize')}" aria-label="${tx('Maximize window')}">${icons.winMax}</button>
          <button type="button" class="win-btn close" data-action="win-close" title="${tx('Close')}" aria-label="${tx('Close window')}">${icons.winClose}</button>
        </div>
      </div>

      <div class="shell">
        <aside class="rail" aria-label="${tx('Launcher navigation')}">
          <div class="wordmark" data-tauri-drag-region aria-label="RAZKA ${tx('PAR NUXSDEV')}">
            <span class="wordmark-name" data-tauri-drag-region>RAZKA<span class="wordmark-mark">.</span></span>
            <span class="wordmark-by" data-tauri-drag-region>${tx('PAR NUXSDEV')}</span>
            <span class="wordmark-edition">OBSIDIAN / CRIMSON</span>
          </div>
          <div class="rail-section-label">${tx('Navigation')}</div>
          <nav class="rail-nav" role="tablist" aria-orientation="vertical" aria-label="${tx('Primary views')}">
            ${NAVIGATION.map(item => `
              <button type="button" class="nav-item" id="tab-${item.id}" role="tab"
                data-tab="${item.id}" title="${tx(item.label)}" aria-controls="pane" aria-selected="${item.id === tab}">
                <span class="nav-icon">${item.icon}</span>
                <span class="nav-label">${tx(item.label)}</span>
                <span class="nav-meta">
                  ${item.id === 'Runtimes' ? '<span class="nav-pill" id="nav-badge-runtimes" hidden>0</span>' : ''}
                  ${item.id === 'Setup' ? '<span class="nav-pill" id="nav-badge-setup" hidden>0</span>' : ''}
                  ${item.id === 'Console' ? '<span class="dot live" id="nav-dot-console" hidden></span>' : ''}
                </span>
              </button>`).join('')}
          </nav>
          <div class="rail-footer">
            <div class="rail-section-label">${tx('Project & support')}</div>
            <div class="rail-links">
              <button type="button" class="rail-link github" data-action="open-link" data-link="github" data-url="${RAZKA_LINKS.github}" title="${tx('Open RAZKA on GitHub and report a bug')}">
                <span class="rail-link-icon">${githubIcon}</span>
                <span class="rail-link-text"><strong>${tx('GitHub RAZKA')}</strong><small>${tx('Report a bug')}</small></span>
                <span class="rail-link-arrow">↗</span>
              </button>
              <button type="button" class="rail-link kofi" data-action="open-link" data-link="kofi" data-url="${RAZKA_LINKS.kofi}" title="${tx('Support RAZKA on Ko-fi')}">
                <span class="rail-link-icon">${icons.kofi}</span>
                <span class="rail-link-text"><strong>${tx('Support RAZKA')}</strong><small>${tx('Buy me a Ko-fi')}</small></span>
                <span class="rail-link-arrow">↗</span>
              </button>
            </div>
            <button type="button" class="rail-update-btn" id="rail-update-btn" data-action="check-update" title="${tx('Check for updates')}">
              <span class="rail-update-ver mono">v${__RAZKA_VERSION__}</span>
              <span class="rail-update-label">${tx('Check updates')}</span>
              <span class="rail-update-arrow">${icons.refresh}</span>
            </button>
          </div>
        </aside>

        <div class="workspace">
          <main class="canvas" id="canvas">
            <div class="canvas-inner">
              <header class="page-head" id="page-head">
                <div>
                  <span class="page-kicker" id="page-kicker">RAZKA / RADEON</span>
                  <h1 class="page-title" id="topbar-title">${tx('Dashboard')}</h1>
                </div>
                <p class="page-meta" id="topbar-meta"></p>
              </header>
              <div class="update-banner" id="update-banner" role="region" aria-label="${tx('RAZKA update')}" hidden></div>
              <div class="notice" id="notice" role="status" hidden></div>
              <div id="pane" role="tabpanel"></div>
            </div>
          </main>
        </div>
      </div>

      <footer class="actionbar">
        <button type="button" class="foot-status" data-action="rail-status" title="${tx('Show details')}">
          <span class="dot" id="rail-status-dot"></span>
          <span class="rail-status-text" id="rail-status-text" aria-live="polite">${tx('Initializing…')}</span>
          <span class="live-chip" id="topbar-live-chip" hidden><span class="dot live"></span><span class="live-chip-label" id="topbar-live-label"></span></span>
        </button>
        <span class="actionbar-tech mono">DX12 · FIDELITYFX · RDNA</span>
        <button type="button" class="btn sm text" data-process="shaders" disabled>${icons.shaders}<span>${tx('Prepare Shaders')}</span></button>
      </footer>
    </div>`
}

export function navigationLabel(id: Tab): string {
  return t(NAVIGATION.find(item => item.id === id)?.label ?? id)
}
