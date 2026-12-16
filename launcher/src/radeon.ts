import type { Hardware, Values } from './types'
import { vendor } from './runtimePlan'

/** PCI vendor id for AMD. */
export const AMD_VENDOR_ID = 0x1002

/**
 * Highest present-rate multiplier the layer plans for. Mirrors
 * `larp_gpu::dlssfg::MAX_FG_MULTIPLIER` (`MOST_GENERATED + 1`). Each backend
 * still enforces its own real limit (see {@link frameGenerationCap}).
 */
export const MAX_LAYER_FG_MULTIPLIER = 8

/** Every selectable frame-generation rate, including Off (`default`). */
export const FG_RATE_VALUES = ['default', '2x', '3x', '4x', '5x', '6x', '7x', '8x'] as const

export type AmdArchitecture = 'rdna4' | 'rdna3' | 'rdna2' | 'rdna1' | 'legacy' | 'unknown'
export type Rdna4Chip = 'navi48' | 'navi44'

export interface RadeonProfile {
  isAmd: boolean
  architecture: AmdArchitecture
  isRdna4: boolean
  /** GFX12 / RDNA 4 chip family when known from the PCI id. */
  chip: Rdna4Chip | null
  /** GFX target reported in the Radeon panel (`gfx1200`, `gfx1201`, …). */
  gfx: string | null
  /** Marketing model extracted from the adapter string (`RX 9060 XT`, …). */
  model: string | null
  /** ML-based FSR 4 upscaling path (RDNA 4 / GFX12 only). */
  fsr4: boolean
  /** WMMA / AI matrix accelerators used by RDNA 4 shader fast paths. */
  wmma: boolean
  /** Full `FAST_FP` (`0x1f`) + native `f16native` DXIL emission. */
  nativeFp16: boolean
  /** Zero-copy `GPU_UPLOAD` heap path (also requires Resizable BAR enabled). */
  rebarUpload: boolean
  /** FSR Frame Generation always interpolates one frame (2× present rate). */
  maxRecommendedFg: number
  vramGb: number | null
}

/**
 * Native RDNA 4 PCI ids — kept identical to `larp_shader::emit::rdna4_device`:
 * Navi 48 (RX 9070 family, `0x7550` block) and Navi 44 (RX 9060 / 9060 XT,
 * `0x7590` block). Gaps between AMD chip blocks are intentionally excluded.
 */
export function isRdna4DeviceId(deviceId?: number | null): boolean {
  if (deviceId == null || !Number.isInteger(deviceId)) return false
  return (deviceId >= 0x7550 && deviceId <= 0x755f) || (deviceId >= 0x7590 && deviceId <= 0x759f)
}

/** Discrete Navi 3x blocks; integrated RDNA 3 APUs are left unknown. */
export function isRdna3DeviceId(deviceId?: number | null): boolean {
  return deviceId != null && Number.isInteger(deviceId)
    && ((deviceId >= 0x7400 && deviceId <= 0x741f)
      || (deviceId >= 0x7440 && deviceId <= 0x74bf))
}

export function rdna4ChipOf(deviceId?: number | null): Rdna4Chip | null {
  if (deviceId == null || !Number.isInteger(deviceId)) return null
  if (deviceId >= 0x7550 && deviceId <= 0x755f) return 'navi48'
  if (deviceId >= 0x7590 && deviceId <= 0x759f) return 'navi44'
  return null
}

/** Extracts an RX 9000-series model from an adapter description, if present. */
export function rx9000Model(name?: string | null): string | null {
  if (!name) return null
  const match = name.match(/\bRX\s*(90\d0(?:\s+(?:XT|XTX|GRE|X))?)\b/i)
  return match ? `RX ${match[1].toUpperCase().replace(/\s+/g, ' ')}` : null
}

function architectureOf(
  gpu: Hardware | undefined,
  isAmd: boolean,
  override: 'auto' | 'rdna3' | 'rdna4',
): AmdArchitecture {
  if (!isAmd) return 'unknown'
  if (override !== 'auto') return override
  const name = gpu?.gpu ?? ''
  if (isRdna4DeviceId(gpu?.deviceId) || rx9000Model(name) || /gfx12\d\d/i.test(name)) return 'rdna4'
  if (isRdna3DeviceId(gpu?.deviceId) || /\bRX\s*7\d00\b/i.test(name) || /navi3\d|gfx11\d\d/i.test(name)) return 'rdna3'
  if (/\bRX\s*6\d00\b/i.test(name) || /navi2\d|gfx103\d/i.test(name)) return 'rdna2'
  if (/\bRX\s*5\d00\b/i.test(name) || /navi1\d|gfx101\d/i.test(name)) return 'rdna1'
  return 'unknown'
}

/** Classifies the active adapter and the AMD capabilities RAZKA can unlock. */
export function radeonProfile(
  gpu?: Hardware | null,
  override: 'auto' | 'rdna3' | 'rdna4' = 'auto',
): RadeonProfile {
  const isAmd = gpu != null && vendor(gpu) === 'amd'
  const architecture = architectureOf(gpu ?? undefined, isAmd, override)
  const isRdna4 = isAmd && architecture === 'rdna4'
  const chip = isAmd ? rdna4ChipOf(gpu?.deviceId) : null
  const gfx = chip === 'navi48' ? 'gfx1200'
    : chip === 'navi44' ? 'gfx1201'
    : isRdna4 ? 'gfx12'
    : architecture === 'rdna3' ? 'gfx11'
    : architecture === 'rdna2' ? 'gfx10'
    : null
  const vramBytes = gpu?.vramBytes
  return {
    isAmd,
    architecture,
    isRdna4,
    chip,
    gfx,
    model: isAmd ? rx9000Model(gpu?.gpu) : null,
    fsr4: isRdna4,
    wmma: isRdna4,
    nativeFp16: isRdna4,
    rebarUpload: isAmd && (architecture === 'rdna4' || architecture === 'rdna3' || architecture === 'rdna2'),
    maxRecommendedFg: 2,
    vramGb: typeof vramBytes === 'number' && vramBytes > 0
      ? Math.round((vramBytes / 1024 ** 3) * 10) / 10
      : null,
  }
}

export type FgCapReason = 'fsr2x' | 'xessNonIntel'

export interface FgCap {
  /** Highest multiplier the selected backend can really produce on this GPU. */
  max: number
  reason: FgCapReason | null
}

/**
 * Real per-backend FG limit, preserving the launcher's existing rules:
 * - AMD FSR frame generation interpolates one frame (2x) on every GPU;
 * - Intel XeSS FG is capped to 2x on non-Intel GPUs (3x/4x need Arc);
 * - otherwise the layer accepts up to 8x and the runtime clamps to whatever
 *   the active backend (e.g. DLSS MFG / Streamline) actually reports.
 */
export function frameGenerationCap(generator: string, gpu?: Hardware): FgCap {
  const target = vendor(gpu)
  if (generator === 'fsr' || (generator === 'default' && target !== 'nvidia')) {
    return { max: 2, reason: 'fsr2x' }
  }
  if (generator === 'xess' && target !== 'intel') {
    return { max: 2, reason: 'xessNonIntel' }
  }
  return { max: MAX_LAYER_FG_MULTIPLIER, reason: null }
}

/** Frame generator the Radeon launcher drives for the current INI selection. */
export function selectedFgGenerator(values: Values): 'fsr' | 'xess' {
  return values.frame_generator === 'xess' ? 'xess' : 'fsr'
}

/**
 * The rate the active backend really produces on this GPU. A legacy INI request
 * above the ceiling (e.g. 8x written for DLSS, now running FSR) is displayed
 * and timed at the real cap instead of showing a selected-but-disabled fake.
 * The stored value is left untouched until the user picks a rate.
 */
export function effectiveFgValue(values: Values, gpu?: Hardware): string {
  const requested = values.frame_generation ?? 'default'
  const cap = frameGenerationCap(selectedFgGenerator(values), gpu)
  return clampedFgValue(requested, cap) ?? requested
}

export function fgRateToMultiplier(value: string): number {
  if (value === 'default' || value === 'off' || value === '') return 0
  const n = Number(value.replace(/x$/i, ''))
  return Number.isInteger(n) && n >= 2 && n <= MAX_LAYER_FG_MULTIPLIER ? n : 0
}

/**
 * Returns the FG value clamped to `cap` when it exceeds it, else `null`.
 * Used when the user switches generator so an unsupported rate never persists.
 */
export function clampedFgValue(requested: string, cap: FgCap): string | null {
  const mult = fgRateToMultiplier(requested)
  if (mult === 0 || mult <= cap.max) return null
  return cap.max <= 2 ? '2x' : `${cap.max}x`
}

export type RadeonFeatureScope = 'runtime' | 'driver' | 'both'

export interface RadeonFeature {
  id: 'fsr4' | 'fg' | 'antilag2' | 'afmf' | 'chill' | 'boost' | 'rebar' | 'shaders'
  /** i18n key suffix under `radeon.feature.*`. */
  name: string
  scope: RadeonFeatureScope
  /** Available without RDNA 4 (older Radeon cards) or RDNA 4-exclusive. */
  rdna4Only: boolean
  /** Whether the feature can be active on the given profile. */
  supported: (profile: RadeonProfile) => boolean
}

/** Catalog rendered by the Radeon control center, distinguishing layer vs Adrenalin. */
export const RADEON_FEATURES: RadeonFeature[] = [
  { id: 'fsr4', name: 'FSR 4 (ML upscaling)', scope: 'runtime', rdna4Only: true, supported: p => p.fsr4 },
  { id: 'shaders', name: 'RDNA 4 FP16 / WMMA shaders', scope: 'runtime', rdna4Only: true, supported: p => p.nativeFp16 },
  { id: 'rebar', name: 'Smart Access Memory / ReBAR', scope: 'both', rdna4Only: false, supported: p => p.rebarUpload },
  { id: 'fg', name: 'FSR Frame Generation (2x)', scope: 'runtime', rdna4Only: false, supported: p => p.isAmd },
  { id: 'antilag2', name: 'AMD Anti-Lag 2', scope: 'driver', rdna4Only: false, supported: p => p.isAmd },
  { id: 'afmf', name: 'Fluid Motion Frames (AFMF 2.1)', scope: 'driver', rdna4Only: false, supported: p => p.isAmd },
  { id: 'chill', name: 'Radeon Chill', scope: 'driver', rdna4Only: false, supported: p => p.isAmd },
  { id: 'boost', name: 'Radeon Boost', scope: 'driver', rdna4Only: false, supported: p => p.isAmd },
]

export interface RadeonFeatureView extends RadeonFeature {
  /** Hardware capability only, never a claim that Adrenalin is currently enabled. */
  capable: boolean
  locked: boolean
}

export function radeonFeatureViews(profile: RadeonProfile): RadeonFeatureView[] {
  return RADEON_FEATURES.map(feature => ({
    ...feature,
    capable: profile.isAmd && feature.supported(profile),
    locked: feature.rdna4Only && !profile.isRdna4,
  }))
}

export type RadeonPresetId = 'rdna4Performance' | 'balanced' | 'lowLatency'

/**
 * A preset is a concrete set of title settings written through the normal
 * settings pipeline (settings.ini), never a driver-invisible placebo switch.
 */
export interface RadeonPreset {
  id: RadeonPresetId
  settings: Record<string, string>
}

export function radeonPreset(id: RadeonPresetId, profile: RadeonProfile): RadeonPreset {
  const upscaler = profile.isAmd ? 'fsr' : 'default'
  const generator = profile.isAmd ? 'fsr' : 'default'
  switch (id) {
    case 'rdna4Performance':
      return {
        id,
        settings: {
          upscaler,
          upscaler_mode: 'balanced',
          frame_generator: generator,
          frame_generation: '2x',
          upscaler_sharpening: '0.2',
        },
      }
    case 'lowLatency':
      // No Reflex write here: Reflex is NVIDIA-only. On Radeon, low latency
      // means real frames (FG off) plus Anti-Lag 2 in Adrenalin.
      return {
        id,
        settings: {
          upscaler,
          upscaler_mode: 'quality',
          frame_generation: 'default',
        },
      }
    case 'balanced':
    default:
      return {
        id: 'balanced',
        settings: {
          upscaler,
          upscaler_mode: 'quality',
          frame_generator: generator,
          frame_generation: 'default',
          upscaler_sharpening: '0.2',
        },
      }
  }
}
