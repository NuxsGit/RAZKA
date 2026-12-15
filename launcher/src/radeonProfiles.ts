import { t } from './i18n'
import type { FsrVersion, LaunchOptions, RadeonGuide, Values } from './types'
import type { RadeonProfile } from './radeon'

export type RadeonPresetId = 'maxFps' | 'ultraQuality' | 'locked60' | 'lowLatency'

export interface RadeonPreset {
  id: RadeonPresetId
  name: string
  shortName: string
  description: string
  badge: string
  resolution: string
  fsrVersion: FsrVersion
  launch: Partial<LaunchOptions>
  settings: Values
  /** Adrenalin checklist only: these values are never reported as driver writes. */
  guide: Partial<RadeonGuide>
}

export const DEFAULT_RADEON_GUIDE: RadeonGuide = {
  antiLag2: true,
  chill: false,
  chillMin: 60,
  chillMax: 120,
  boost: false,
}

export function radeonPreset(id: RadeonPresetId, _profile: RadeonProfile): RadeonPreset {
  switch (id) {
    case 'maxFps':
      return {
        id,
        name: 'Max FPS (FSR 3.1)',
        shortName: 'Max FPS',
        description: '1080p · FSR 3.1 Performance · FG 2× · uncapped',
        badge: 'FP16 / DP4a',
        resolution: '1920×1080',
        fsrVersion: '3.1',
        launch: {
          console: 'series-s', resolution: '1920x1080', fsrVersion: '3.1',
          vsync: false, allowTearing: true, lazyPipelines: false,
        },
        settings: {
          upscaler: 'fsr', upscaler_mode: 'performance', upscaler_sharpening: '0.2',
          frame_generator: 'fsr', frame_generation: '2x', frame_rate: 'off',
        },
        guide: { antiLag2: true, chill: false, boost: false },
      }
    case 'ultraQuality':
      return {
        id,
        name: 'Ultra Quality (FSR 4)',
        shortName: 'Ultra Quality',
        description: '1440p · FSR 4 Quality · real frames · RCAS',
        badge: 'WMMA / FP8',
        resolution: '2560×1440',
        fsrVersion: '4',
        launch: {
          console: 'series-x', resolution: '2560x1440', fsrVersion: '4',
          vsync: false, allowTearing: true, lazyPipelines: false,
        },
        settings: {
          upscaler: 'fsr', upscaler_mode: 'quality', upscaler_sharpening: '0.2',
          frame_generator: 'fsr', frame_generation: 'default', frame_rate: 'default',
        },
        guide: { antiLag2: true, chill: false, boost: false },
      }
    case 'locked60':
      return {
        id,
        name: 'Locked 60 FPS',
        shortName: '60 FPS',
        description: '1080p · FSR Quality · FG off · 60 FPS cap',
        badge: 'FRAME PACING',
        resolution: '1920×1080',
        fsrVersion: 'auto',
        launch: {
          console: 'series-s', resolution: '1920x1080', fsrVersion: 'auto',
          vsync: true, allowTearing: false, lazyPipelines: false,
        },
        settings: {
          upscaler: 'fsr', upscaler_mode: 'quality', upscaler_sharpening: '0.2',
          frame_generator: 'fsr', frame_generation: 'default', frame_rate: '60',
        },
        guide: { antiLag2: false, chill: true, chillMin: 40, chillMax: 60, boost: false },
      }
    case 'lowLatency':
    default:
      return {
        id: 'lowLatency',
        name: 'Minimum Latency',
        shortName: 'Min. Latency',
        description: '1080p · FSR Quality · FG off · uncapped',
        badge: 'REAL FRAMES',
        resolution: '1920×1080',
        fsrVersion: 'auto',
        launch: {
          console: 'series-s', resolution: '1920x1080', fsrVersion: 'auto',
          vsync: false, allowTearing: true, lazyPipelines: false,
        },
        settings: {
          upscaler: 'fsr', upscaler_mode: 'quality', upscaler_sharpening: '0.1',
          frame_generator: 'fsr', frame_generation: 'default', frame_rate: 'off',
        },
        guide: { antiLag2: true, chill: false, boost: false },
      }
  }
}

export const RADEON_PRESET_IDS: readonly RadeonPresetId[] = [
  'maxFps', 'ultraQuality', 'locked60', 'lowLatency',
]

export function activeRadeonPreset(
  launch: LaunchOptions,
  values: Values,
  profile: RadeonProfile,
): RadeonPresetId | null {
  for (const id of RADEON_PRESET_IDS) {
    const preset = radeonPreset(id, profile)
    const launchMatches = Object.entries(preset.launch).every(([key, value]) =>
      launch[key as keyof LaunchOptions] === value)
    const settingsMatch = Object.entries(preset.settings).every(([key, value]) => {
      const actual = values[key] ?? 'default'
      const expected = value === 'default' ? 'default' : value
      return actual === expected || (key === 'frame_generation' && expected === 'default' && actual === 'off')
    })
    if (launchMatches && settingsMatch) return id
  }
  return null
}

export interface FsrSelection {
  requested: FsrVersion
  /** Requested provider target; actual creation is reported by the runtime log. */
  target: '3.1' | '4'
  fallback: boolean
  label: string
}

export function resolveFsrSelection(requested: FsrVersion, profile: RadeonProfile): FsrSelection {
  const target = requested === '3.1' ? '3.1' : requested === '4' || profile.isRdna4 ? '4' : '3.1'
  const fallback = requested === '4' && !profile.isRdna4
  return {
    requested,
    target: fallback ? '3.1' : target,
    fallback,
    label: requested === 'auto' ? `Auto → FSR ${fallback ? '3.1' : target}` : `FSR ${fallback ? '3.1' : target}`,
  }
}

export interface LatencyEstimate {
  milliseconds: number
  realFrameMs: number
  assumed: boolean
  /** Real-frame rate used by the estimate, measured or derived from the cap. */
  baselineFps: number
}

/**
 * Transparent presentation-latency model, not a mouse-to-photon measurement.
 * Generated frames do not sample new input: each extra presented interval is
 * modelled as half a real frame of additional display queue. Anti-Lag 2 is
 * intentionally not guessed into the number because RAZKA cannot read its
// driver state.
 */
export function estimateDisplayLatency(
  liveFrameMs: number | null | undefined,
  fgMultiplier: number,
  fpsCap: string,
): LatencyEstimate {
  const cap = Number(fpsCap)
  const assumed = !(liveFrameMs && liveFrameMs > 0)
  const realFrameMs = !assumed
    ? liveFrameMs! * Math.max(1, fgMultiplier)
    : Number.isFinite(cap) && cap >= 20 ? 1000 / cap : 1000 / 60
  const multiplier = fgMultiplier >= 2 ? fgMultiplier : 1
  return {
    milliseconds: realFrameMs * (1 + (multiplier - 1) * 0.5),
    realFrameMs,
    assumed,
    baselineFps: 1000 / realFrameMs,
  }
}

export function activeRadeonPresetLabel(launch: LaunchOptions, values: Values, profile: RadeonProfile): string {
  const id = activeRadeonPreset(launch, values, profile)
  return id ? t(radeonPreset(id, profile).name) : t('Custom Radeon profile')
}
