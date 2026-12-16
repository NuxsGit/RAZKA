import { icons } from '../controls'
import { t } from '../i18n'
import type { LogFilter, LogLine, ProcessKind, StoredLogLine } from '../types'
import { esc, renderSwitch } from '../ui'

export interface ConsoleCounts {
  all: number
  info: number
  warn: number
  error: number
  shaders: number
}

export function classifyLog(line: LogLine, kind?: ProcessKind): Pick<StoredLogLine, 'category' | 'level'> {
  const text = line.text.trim()
  const shaders = kind === 'shaders' || /^(?:PROGRESS |programs\s+\d+|containers\s+\d+|DXIL\s+|replaced\s+\d+|pipeline|shader)/i.test(text)
  // Rust tracing writes all severities to stderr. Trust its structured level
  // first, not the stream or words like "error" in a successful INFO line.
  const tracingLevel = text.match(/^(?:\d{4}-\d{2}-\d{2}T\S+\s+)?(TRACE|DEBUG|INFO|WARN|ERROR)\s+[\w:.-]+:/)?.[1]
  if (tracingLevel) {
    const level = tracingLevel === 'ERROR' ? 'error' : tracingLevel === 'WARN' ? 'warn' : 'info'
    return { category: shaders ? 'shaders' : 'game', level }
  }
  const error = /\b(?:error|failed|failure|fatal|crash(?:ed)?|0x887a0005|0xc0000005)\b/i.test(text)
  const warn = /\b(?:warn(?:ing)?|fallback|falling back|mismatch|unsupported)\b/i.test(text)
  return { category: shaders ? 'shaders' : 'game', level: error ? 'error' : warn ? 'warn' : line.source === 'stderr' ? 'error' : 'info' }
}

export function filterLogs(lines: StoredLogLine[], filter: LogFilter, query = ''): StoredLogLine[] {
  const needle = query.trim().toLocaleLowerCase()
  return lines.filter(line => {
    const channel = filter === 'all' || (filter === 'shaders' ? line.category === 'shaders' : line.level === filter)
    return channel && (!needle || `${line.source} ${line.text}`.toLocaleLowerCase().includes(needle))
  })
}

export function consoleCounts(lines: StoredLogLine[]): ConsoleCounts {
  const counts: ConsoleCounts = { all: lines.length, info: 0, warn: 0, error: 0, shaders: 0 }
  for (const line of lines) {
    counts[line.level]++
    if (line.category === 'shaders') counts.shaders++
  }
  return counts
}

export function formatPlainLog(line: StoredLogLine): string {
  return `[${line.timestamp}] [${line.level.toUpperCase()}] [${line.source}] ${line.text}\n`
}

export function createLogRowElement(line: StoredLogLine): HTMLDivElement {
  const row = document.createElement('div')
  row.className = `log-row is-${line.level}${line.category === 'shaders' ? ' is-shader' : ''}`
  row.dataset.source = line.source

  const time = document.createElement('span')
  time.className = 'log-time mono'
  time.textContent = line.timestamp

  const level = document.createElement('span')
  level.className = `log-level is-${line.level}`
  level.textContent = line.category === 'shaders' && line.level === 'info' ? 'SHDR' : line.level === 'error' ? 'ERR' : line.level === 'warn' ? 'WARN' : 'INFO'

  const msg = document.createElement('span')
  msg.className = 'log-msg mono'
  msg.textContent = line.text

  const copy = document.createElement('button')
  copy.type = 'button'
  copy.className = 'log-copy'
  copy.title = t('Copy this line')
  copy.setAttribute('aria-label', t('Copy this line'))
  copy.innerHTML = icons.copy
  copy.addEventListener('click', async () => {
    try {
      await navigator.clipboard.writeText(formatPlainLog(line).trimEnd())
      copy.classList.add('is-copied')
      copy.innerHTML = icons.check
      window.setTimeout(() => {
        copy.classList.remove('is-copied')
        copy.innerHTML = icons.copy
      }, 1200)
    } catch {
      // The main Copy button reports clipboard failures through the notice.
    }
  })

  row.append(time, level, msg, copy)
  return row
}

export function renderConsoleView(options: {
  lines: StoredLogLine[]
  filter: LogFilter
  query: string
  autoScroll: boolean
}): string {
  const counts = consoleCounts(options.lines)
  const visible = filterLogs(options.lines, options.filter, options.query).length
  const filters: [LogFilter, string, number][] = [
    ['all', t('All'), counts.all],
    ['info', 'Info', counts.info],
    ['warn', t('Warn'), counts.warn],
    ['error', t('Error'), counts.error],
    ['shaders', t('Shaders'), counts.shaders],
  ]
  return `
    <div class="console-shell bento-card">
      <div class="console-toolbar">
        <div class="console-filters" role="radiogroup" aria-label="${esc(t('Console output filter'))}">
          ${filters.map(([value, label, count]) => `<button type="button" role="radio" class="console-filter is-${value}${options.filter === value ? ' is-active' : ''}" data-log-filter="${value}" aria-checked="${options.filter === value}" tabindex="${options.filter === value ? '0' : '-1'}"><span>${esc(label)}</span><b class="mono" id="log-count-${value}">${count}</b></button>`).join('')}
        </div>
        <div class="console-actions">
          <label class="console-autoscroll">${esc(t('Auto-scroll'))}${renderSwitch('autoscroll', 'console', 'Auto-scroll', options.autoScroll)}</label>
          <button type="button" class="btn sm" id="copy-logs-btn" data-action="copy-logs">${icons.copy}<span>${esc(t('Copy visible'))}</span></button>
          <button type="button" class="btn sm ghost" data-action="clear-logs">${esc(t('Clear'))}</button>
          <button type="button" class="btn sm ghost icon-only" data-action="open-logs" title="${esc(t('Open Logs Folder'))}" aria-label="${esc(t('Open Logs Folder'))}">${icons.folder}</button>
        </div>
      </div>
      <div class="console-subbar">
        <div class="console-search">${icons.search}<input id="log-search" type="search" value="${esc(options.query)}" placeholder="${esc(t('Filter runtime messages…'))}" aria-label="${esc(t('Filter runtime messages'))}" autocomplete="off" spellcheck="false"></div>
        <span class="console-visible-count mono" id="console-visible-count">${visible.toLocaleString()} / ${counts.all.toLocaleString()}</span>
      </div>
      <div class="console-surface">
        <div class="console-output" id="log-console" role="log" aria-label="${esc(t('Process output'))}" tabindex="0"></div>
        <button type="button" class="btn sm primary jump-latest" id="jump-latest" data-action="jump-latest" hidden>${esc(t('Jump to latest'))}</button>
      </div>
    </div>`
}

export function emptyConsoleMessage(hasLogs: boolean): string {
  return hasLogs ? t('No messages match this filter.') : t('No logs yet. Start the game or prepare shaders.')
}
