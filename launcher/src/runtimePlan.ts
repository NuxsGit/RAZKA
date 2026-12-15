import type { Hardware, Package } from './types'

/** Runtime backend support is deliberately AMD-only. Keep detection for diagnostics. */
export function vendor(gpu?: Hardware): 'amd' | 'unsupported' {
  if (gpu?.vendorId === 0x1002) return 'amd'
  if (gpu?.vendorId != null) return 'unsupported'
  return /amd|radeon/i.test(gpu?.gpu ?? '') ? 'amd' : 'unsupported'
}

interface Selection {
  upscaler: string
  generator: string
  generation: string
}

const AMD_RUNTIME_IDS = new Set(['agility', 'sdl', 'fsr'])

export function runtimePlan(packages: Package[], _gpu: Hardware | undefined, selected: Selection) {
  const wanted = new Set(['agility', 'sdl'])
  if (!['off', 'taau'].includes(selected.upscaler)) wanted.add('fsr')
  if (!['default', 'off'].includes(selected.generation)) wanted.add('fsr')
  // Legacy saved provider names are harmless: Auto and every retired provider
  // resolve to AMD FSR in the runtime.
  void selected.generator
  const available = packages.filter(pkg => AMD_RUNTIME_IDS.has(pkg.id))
  const recommended = available.filter(pkg => wanted.has(pkg.id))
  const optional = available.filter(pkg => !wanted.has(pkg.id))
  const pending = recommended.filter(pkg => pkg.status !== 'Verified')
  return { recommended, optional, pending, verified: recommended.length - pending.length }
}

export function radeonRuntimePlan(packages: Package[], selected: Selection) {
  return runtimePlan(packages, undefined, selected)
}
