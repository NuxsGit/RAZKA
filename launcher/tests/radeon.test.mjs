import assert from 'node:assert/strict'
import { registerHooks } from 'node:module'
import test from 'node:test'

registerHooks({
  resolve(specifier, context, next) {
    const needsExt = /^\.{1,2}\//.test(specifier) && !/\.[a-z0-9]+$/i.test(specifier)
    return next(needsExt ? specifier + '.ts' : specifier, context)
  },
})

const {
  AMD_VENDOR_ID,
  FG_RATE_VALUES,
  MAX_LAYER_FG_MULTIPLIER,
  clampedFgValue,
  fgRateToMultiplier,
  frameGenerationCap,
  isRdna3DeviceId,
  isRdna4DeviceId,
  RADEON_FEATURES,
  radeonFeatureViews,
  radeonPreset,
  radeonProfile,
  rdna4ChipOf,
  rx9000Model,
} = await import('../src/radeon.ts')

const rx9060xt = {
  gpu: 'AMD Radeon RX 9060 XT', vendorId: AMD_VENDOR_ID, deviceId: 0x7590,
  vramBytes: 16 * 1024 ** 3, logicalCores: 16, os: 'Windows 11',
}
const rx9070xt = { ...rx9060xt, gpu: 'AMD Radeon RX 9070 XT', deviceId: 0x7550 }
const rx7900xtx = { ...rx9060xt, gpu: 'AMD Radeon RX 7900 XTX', deviceId: 0x744c, vramBytes: 24 * 1024 ** 3 }
const rtx5070 = { ...rx9060xt, gpu: 'NVIDIA GeForce RTX 5070', vendorId: 0x10de, deviceId: 0x2f00 }
const arcB580 = { ...rx9060xt, gpu: 'Intel Arc B580', vendorId: 0x8086, deviceId: 0xe20b }

test('RDNA 4 PCI id ranges match the runtime rdna4_device table', () => {
  for (const id of [0x7550, 0x7551, 0x755f, 0x7590, 0x7591, 0x759f]) {
    assert.equal(isRdna4DeviceId(id), true, id.toString(16))
  }
  for (const id of [0x754f, 0x7560, 0x758f, 0x75a0, 0x744c, 0x73bf, null, undefined, 1.5]) {
    assert.equal(isRdna4DeviceId(id), false, String(id))
  }
  assert.equal(rdna4ChipOf(0x7550), 'navi48')
  assert.equal(rdna4ChipOf(0x7590), 'navi44')
  assert.equal(rdna4ChipOf(0x744c), null)
})

test('RDNA 3 PCI blocks distinguish Navi 33/31/32 from Navi 24 and support manual profile overrides', () => {
  for (const id of [0x7400, 0x741f, 0x7440, 0x744c, 0x747f, 0x7480, 0x74bf]) {
    assert.equal(isRdna3DeviceId(id), true, id.toString(16))
  }
  for (const id of [0x7420, 0x743f, 0x73bf, 0x74c0, 0x7550, null, undefined]) {
    assert.equal(isRdna3DeviceId(id), false, String(id))
  }
  const unknownAmd = { ...rx7900xtx, gpu: 'AMD Graphics', deviceId: 0x1234 }
  assert.equal(radeonProfile(unknownAmd).architecture, 'unknown')
  assert.equal(radeonProfile(unknownAmd, 'rdna3').architecture, 'rdna3')
  assert.equal(radeonProfile(unknownAmd, 'rdna4').isRdna4, true)
  assert.equal(radeonProfile(rtx5070, 'rdna4').isRdna4, false, 'never override another vendor as Radeon')
})

test('RX 9000 marketing names are recognized as a native fallback', () => {
  assert.equal(rx9000Model('AMD Radeon RX 9060 XT'), 'RX 9060 XT')
  assert.equal(rx9000Model('AMD Radeon(TM) RX 9070'), 'RX 9070')
  assert.equal(rx9000Model('Radeon rx 9070 gre'), 'RX 9070 GRE')
  assert.equal(rx9000Model('AMD Radeon RX 7900 XTX'), null)
  assert.equal(rx9000Model(''), null)
  // RDNA 4 by name even without a deviceId (older launchers / WMI only)
  const byName = radeonProfile({ ...rx9060xt, deviceId: undefined })
  assert.equal(byName.isRdna4, true)
  assert.equal(byName.model, 'RX 9060 XT')
})

test('RDNA 4 profile unlocks FSR 4, WMMA, native FP16, ReBAR and 16 GB telemetry', () => {
  const p = radeonProfile(rx9060xt)
  assert.equal(p.isAmd, true)
  assert.equal(p.architecture, 'rdna4')
  assert.equal(p.chip, 'navi44')
  assert.equal(p.gfx, 'gfx1201')
  assert.equal(p.fsr4, true)
  assert.equal(p.wmma, true)
  assert.equal(p.nativeFp16, true)
  assert.equal(p.rebarUpload, true)
  assert.equal(p.maxRecommendedFg, 2)
  assert.equal(p.vramGb, 16)
  assert.equal(radeonProfile(rx9070xt).chip, 'navi48')
  assert.equal(radeonProfile(rx9070xt).gfx, 'gfx1200')
})

test('older AMD and non-AMD cards never get RDNA 4-only capabilities', () => {
  const rdna3 = radeonProfile(rx7900xtx)
  assert.equal(rdna3.architecture, 'rdna3')
  assert.equal(rdna3.isRdna4, false)
  assert.equal(rdna3.fsr4, false)
  assert.equal(rdna3.wmma, false)
  assert.equal(rdna3.rebarUpload, true)
  assert.equal(rdna3.maxRecommendedFg, 2)
  assert.equal(rdna3.vramGb, 24)
  const nvidia = radeonProfile(rtx5070)
  assert.equal(nvidia.isAmd, false)
  assert.equal(nvidia.isRdna4, false)
  assert.equal(nvidia.rebarUpload, false)
  assert.equal(radeonProfile(undefined).isAmd, false)
})

test('frame generation exposes off plus 2x through 8x', () => {
  assert.equal(MAX_LAYER_FG_MULTIPLIER, 8)
  assert.deepEqual([...FG_RATE_VALUES], ['default', '2x', '3x', '4x', '5x', '6x', '7x', '8x'])
  assert.equal(fgRateToMultiplier('8x'), 8)
  assert.equal(fgRateToMultiplier('2x'), 2)
  assert.equal(fgRateToMultiplier('default'), 0)
  assert.equal(fgRateToMultiplier('off'), 0)
  assert.equal(fgRateToMultiplier('9x'), 0)
  assert.equal(fgRateToMultiplier('1x'), 0)
  assert.equal(fgRateToMultiplier('abc'), 0)
})

test('per-backend FG caps stay truthful to the hardware', () => {
  assert.deepEqual(frameGenerationCap('fsr', rx9060xt), { max: 2, reason: 'fsr2x' })
  assert.deepEqual(frameGenerationCap('default', rx9060xt), { max: 2, reason: 'fsr2x' })
  assert.deepEqual(frameGenerationCap('xess', rx9060xt), { max: 2, reason: 'xessNonIntel' })
  assert.deepEqual(frameGenerationCap('xess', rtx5070), { max: 2, reason: 'xessNonIntel' })
  assert.deepEqual(frameGenerationCap('xess', arcB580), { max: 8, reason: null })
  assert.deepEqual(frameGenerationCap('dlss', rtx5070), { max: 8, reason: null })
  assert.deepEqual(frameGenerationCap('default', rtx5070), { max: 8, reason: null })
})

test('switching generator clamps only rates above the real cap', () => {
  const fsrCap = frameGenerationCap('fsr', rx9060xt)
  assert.equal(clampedFgValue('8x', fsrCap), '2x')
  assert.equal(clampedFgValue('5x', fsrCap), '2x')
  assert.equal(clampedFgValue('2x', fsrCap), null)
  assert.equal(clampedFgValue('default', fsrCap), null)
  assert.equal(clampedFgValue('8x', frameGenerationCap('dlss', rtx5070)), null)
})

test('Radeon feature catalog separates runtime features from Adrenalin driver toggles', () => {
  const views = radeonFeatureViews(radeonProfile(rx9060xt))
  assert.equal(views.length, RADEON_FEATURES.length)
  const byId = Object.fromEntries(views.map(v => [v.id, v]))
  assert.equal(byId.fsr4.scope, 'runtime')
  assert.equal(byId.fsr4.capable, true)
  assert.equal(byId.fsr4.locked, false)
  assert.equal(byId.antilag2.scope, 'driver')
  assert.equal(byId.afmf.scope, 'driver')
  assert.equal(byId.chill.scope, 'driver')
  assert.equal(byId.boost.scope, 'driver')
  assert.equal(byId.rebar.scope, 'both')
  // On RDNA 3 the RDNA 4-exclusive rows are shown but locked, driver rows stay available.
  const old = Object.fromEntries(radeonFeatureViews(radeonProfile(rx7900xtx)).map(v => [v.id, v]))
  assert.equal(old.fsr4.locked, true)
  assert.equal(old.fsr4.capable, false)
  assert.equal(old.shaders.locked, true)
  assert.equal(old.antilag2.capable, true)
})

test('Radeon presets emit real settings.ini values', () => {
  const p = radeonProfile(rx9060xt)
  const perf = radeonPreset('rdna4Performance', p)
  assert.equal(perf.settings.upscaler, 'fsr')
  assert.equal(perf.settings.frame_generator, 'fsr')
  assert.equal(perf.settings.frame_generation, '2x')
  const latency = radeonPreset('lowLatency', p)
  assert.equal(latency.settings.frame_generation, 'default')
  assert.equal(latency.settings.upscaler_mode, 'quality')
  assert.equal('reflex' in latency.settings, false) // Reflex is NVIDIA-only
  const balanced = radeonPreset('balanced', p)
  assert.equal(balanced.id, 'balanced')
  assert.equal(balanced.settings.upscaler_mode, 'quality')
  assert.equal(balanced.settings.frame_generation, 'default')
})
