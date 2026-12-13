import type { LiveTelemetry } from './types'

const number = String.raw`(\d+(?:\.\d+)?)`
const finite = (text: string): number | null => {
  const value = Number(text)
  return Number.isFinite(value) && value >= 0 ? value : null
}

function ingestInterval(stats: LiveTelemetry, text: string): boolean {
  const match = text.match(
    new RegExp(
      String.raw`\btimes between presents over (\d+) frames:(.*)\btotal interval (\d+) us\b`,
    ),
  )
  if (!match) return false
  const frames = Number(match[1])
  const us = Number(match[3])
  if (!Number.isSafeInteger(frames) || !Number.isSafeInteger(us) || frames <= 0 || us <= 0) return false

  const field = (name: string): number | null => {
    const value = match[2].match(new RegExp(`\\b${name} ([^,;\\s]+)(?: ms)?\\b`))
    return value ? Number(value[1]) : null
  }
  const shortest = field('shortest')
  const p50 = field('median')
  const p95 = field('95th percentile')
  const p99 = field('99th')
  const longest = field('longest')
  const values = [shortest, p50, p95, p99, longest]
  if (values.some(value => value != null && (!Number.isFinite(value) || value < 0))) return false
  const ordered = values.filter((value): value is number => value != null)
  if (ordered.some((value, index) => index > 0 && ordered[index - 1] > value)) return false

  // Commit only after the whole line has validated: malformed logs never
  // leave half-updated statistics in the live panel.
  stats.fps = frames * 1e6 / us
  stats.frameMs = us / (frames * 1000)
  Object.assign(stats, { frameSamples: frames, shortestMs: shortest, p50Ms: p50, p95Ms: p95, p99Ms: p99, longestMs: longest })
  stats.hasIntervalTotal = true
  return true
}

function ingestWork(stats: LiveTelemetry, text: string): boolean {
  // Prefer the complete interval distribution when the runtime emits both
  // lines. CPU and GPU times below still come from the one-second sample.
  const hasIntervalTotal = stats.hasIntervalTotal === true
  const match = text.match(
    new RegExp(
      String.raw`\b${number} fps, ${number} ms\/frame(?: \(${number} ms preparing:.*; ${number} ms on the GPU\b)?`,
      'i',
    ),
  )
  if (!match) return false
  const [fps, frameMs, cpuMs, gpuMs] = match.slice(1).map(value => value == null ? null : finite(value))
  if (fps == null || frameMs == null) return false
  if (hasIntervalTotal && (cpuMs == null || gpuMs == null)) return false
  if (cpuMs != null && gpuMs != null) {
    stats.cpuMs = cpuMs
    stats.gpuMs = gpuMs
  }
  if (!hasIntervalTotal) {
    stats.fps = fps
    stats.frameMs = frameMs
  }
  return true
}

// The interval distribution spans the full reporting window. The FPS line
// immediately after it covers only the most recent one-second sample.
export function updateFrameMetrics(stats: LiveTelemetry, text: string): boolean {
  return ingestInterval(stats, text) || ingestWork(stats, text)
}

export function frameMetricDetails(stats: LiveTelemetry, msLabel = 'ms'): string {
  const parts: string[] = []
  if (stats.cpuMs != null) parts.push(`CPU ${stats.cpuMs.toFixed(1)} ${msLabel}`)
  if (stats.gpuMs != null) parts.push(`GPU ${stats.gpuMs.toFixed(1)} ${msLabel}`)
  if (stats.p95Ms != null) parts.push(`P95 ${stats.p95Ms.toFixed(1)} ${msLabel}`)
  if (stats.p99Ms != null) parts.push(`P99 ${stats.p99Ms.toFixed(1)} ${msLabel}`)
  return parts.join(' · ')
}

export function frameMetricTitle(stats: LiveTelemetry): string {
  const parts: string[] = []
  if (stats.p50Ms != null) parts.push(`P50 ${stats.p50Ms.toFixed(1)} ms`)
  if (stats.longestMs != null) parts.push(`Max ${stats.longestMs.toFixed(1)} ms`)
  if (stats.frameSamples != null) parts.push(`n=${stats.frameSamples}`)
  return parts.join(' · ')
}

export function createLiveTelemetry(startedAt: number | null = Date.now()): LiveTelemetry {
  return { startedAt, fps: null, frameMs: null }
}
