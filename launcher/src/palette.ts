import type { BackendPresetId, PresetId, Theme, Values } from './types'

export interface ThemeTokenMeta {
  key: string
  label: string
  group: 'core' | 'detail'
}

export interface PalettePreset {
  id: PresetId
  backendPreset: BackendPresetId
  name: string
  tagline: string
  scheme: 'dark'
  tokens: Record<string, string>
}

export const THEME_TOKENS: ThemeTokenMeta[] = [
  { key: 'bg', label: 'Base', group: 'core' },
  { key: 'surface', label: 'Surface', group: 'core' },
  { key: 'fg', label: 'Text', group: 'core' },
  { key: 'accent', label: 'Accent', group: 'core' },
  { key: 'bg-elevated', label: 'Panel', group: 'detail' },
  { key: 'surface-hover', label: 'Surface Hover', group: 'detail' },
  { key: 'border', label: 'Hairline', group: 'detail' },
  { key: 'border-strong', label: 'Strong Border', group: 'detail' },
  { key: 'fg-muted', label: 'Muted Text', group: 'detail' },
  { key: 'fg-subtle', label: 'Subtle Text', group: 'detail' },
  { key: 'accent-fg', label: 'Accent Text', group: 'detail' },
  { key: 'ok', label: 'Ready / OK', group: 'detail' },
  { key: 'warn', label: 'Caution', group: 'detail' },
  { key: 'danger', label: 'Error', group: 'detail' },
]

export const CORE_TOKEN_KEYS = ['bg', 'surface', 'fg', 'accent'] as const

/**
 * RAZKA Radeon Edition has one intentional identity. Legacy Theme/PresetId
 * values remain deserializable, but they all resolve to these exact tokens.
 */
export const OBSIDIAN_CRIMSON: PalettePreset = {
  id: 'radeon',
  backendPreset: 'radeon',
  name: 'Obsidian / Crimson',
  tagline: 'RAZKA Radeon Edition',
  scheme: 'dark',
  tokens: {
    bg: '#09090b',
    'bg-elevated': '#121215',
    surface: '#18181c',
    'surface-hover': '#202026',
    border: '#2a2a30',
    'border-strong': '#ff3b4e',
    fg: '#fafafa',
    'fg-muted': '#8e8e93',
    'fg-subtle': '#68686f',
    accent: '#ff3b4e',
    'accent-fg': '#ffffff',
    ok: '#72d6a0',
    warn: '#d6b46a',
    danger: '#ed1c24',
  },
}

export const PALETTE_PRESETS: PalettePreset[] = [OBSIDIAN_CRIMSON]

const HEX_RE = /^#[\da-f]{6}$/i

export function isValidHex(value: string): boolean {
  return HEX_RE.test(value.trim())
}

export function normalizeHex(value: string): string {
  return value.trim().toLowerCase()
}

export function getPreset(_id: PresetId): PalettePreset {
  return OBSIDIAN_CRIMSON
}

export function detectActivePreset(_theme: Theme): PresetId {
  return 'radeon'
}

export function hasCustomTokenOverrides(theme: Theme): boolean {
  return THEME_TOKENS.some(({ key }) => {
    const value = theme.colors[key]
    return value != null && normalizeHex(value) !== OBSIDIAN_CRIMSON.tokens[key]
  })
}

export function buildThemeForPreset(_id: PresetId): Theme {
  return { preset: 'radeon', colors: { ...OBSIDIAN_CRIMSON.tokens } }
}

export function resolveEffectiveTokens(_theme: Theme): Record<string, string> {
  return { ...OBSIDIAN_CRIMSON.tokens }
}

export function contrastInkForHex(hex: string): string {
  const clean = hex.replace('#', '')
  const r = Number.parseInt(clean.slice(0, 2), 16)
  const g = Number.parseInt(clean.slice(2, 4), 16)
  const b = Number.parseInt(clean.slice(4, 6), 16)
  const luminance = (0.2126 * r + 0.7152 * g + 0.0722 * b) / 255
  return luminance > 0.54 ? '#09090b' : '#ffffff'
}

export function applyThemeToDocument(_theme: Theme): void {
  const root = document.documentElement
  root.dataset.theme = 'radeon'
  for (const { key } of THEME_TOKENS) {
    // CSS owns the RGBA hairline; config stores a serializable solid equivalent.
    root.style.removeProperty('--' + key)
  }
}

export function formatCssTokensSnippet(_theme: Theme): string {
  const resolved = resolveEffectiveTokens(buildThemeForPreset('radeon'))
  const lines = THEME_TOKENS.map(({ key }) => `  --${key}: ${resolved[key]};`)
  return `/* RAZKA Launcher — Obsidian / Crimson */\n:root {\n  color-scheme: dark;\n${lines.join('\n')}\n}\n`
}

/** Used by tests and migration diagnostics without mutating caller data. */
export function matchesObsidianCrimson(colors: Values): boolean {
  return THEME_TOKENS.every(({ key }) => normalizeHex(colors[key] ?? '') === OBSIDIAN_CRIMSON.tokens[key])
}
