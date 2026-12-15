import type { Hardware, LiveTelemetry, VideoMemory } from './types'

export interface FrameReadout {
  fps: number | null
  onePercentLow: number | null
  frameMs: number | null
  sampleCount: number
}

export function frameReadout(telemetry: LiveTelemetry, running: boolean): FrameReadout {
  if (!running) return { fps: null, onePercentLow: null, frameMs: null, sampleCount: 0 }
  const p99 = telemetry.p99Ms
  return {
    fps: telemetry.fps,
    // The slowest 1% of a present window is approximated by its P99 frame
    // time. Keep the sample count visible so a tiny window is never oversold.
    onePercentLow: p99 && p99 > 0 ? 1000 / p99 : null,
    frameMs: telemetry.frameMs,
    sampleCount: telemetry.frameSamples ?? 0,
  }
}

export interface VramReadout {
  usedBytes: number | null
  budgetBytes: number | null
  totalBytes: number | null
  ratio: number | null
}

export function vramReadout(hardware: Hardware | undefined, memory?: VideoMemory | null): VramReadout {
  const current = memory ?? hardware?.memory
  const totalBytes = hardware?.vramBytes ?? null
  const usedBytes = current?.usedBytes ?? null
  const budgetBytes = current?.budgetBytes ?? null
  return {
    usedBytes,
    budgetBytes,
    totalBytes,
    ratio: usedBytes != null && budgetBytes && budgetBytes > 0
      ? Math.min(1, usedBytes / budgetBytes)
      : null,
  }
}
