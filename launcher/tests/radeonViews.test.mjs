import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { registerHooks } from 'node:module'
import test from 'node:test'

// Resolve Vite's extensionless imports and stub the hero bitmap for Node.
registerHooks({
  resolve(specifier, context, next) {
    const needsExt = /^\.{1,2}\//.test(specifier) && !/\.[a-z0-9]+$/i.test(specifier)
    return next(needsExt ? specifier + '.ts' : specifier, context)
  },
  load(url, context, next) {
    if (url.endsWith('.png')) return { format: 'module', shortCircuit: true, source: 'export default ""' }
    return next(url, context)
  },
})

globalThis.document = { documentElement: {} }
const { version: appVersion } = JSON.parse(readFileSync(new URL('../package.json', import.meta.url), 'utf8'))
globalThis.__RAZKA_VERSION__ = appVersion

const { radeonProfile, effectiveFgValue, selectedFgGenerator } = await import('../src/radeon.ts')
const { renderDashboard, renderUpscalingLatency } = await import('../src/views/dashboard.ts')
const { renderRadeonCenter } = await import('../src/views/radeonCenter.ts')
const { renderShell } = await import('../src/views/shell.ts')

const rx9060xt = {
  gpu: 'AMD Radeon RX 9060 XT', vendorId: 0x1002, deviceId: 0x7590,
  vramBytes: 16 * 1024 ** 3, logicalCores: 16, os: 'Windows 11',
}
const arcB580 = { ...rx9060xt, gpu: 'Intel Arc B580', vendorId: 0x8086, deviceId: 0xe20b }

const config = {
  launch: {
    fsrVersion: 'auto', console: 'series-x', resolution: '1920x1080',
    asyncCompute: true, lazyPipelines: false,
  },
  radeon: { antiLag2: false, chill: false, chillMin: 30, chillMax: 60, boost: false },
}

function dashboardModel(values) {
  return {
    config,
    values,
    hardware: rx9060xt,
    videoMemory: null,
    telemetry: { startedAt: null, fps: null, frameMs: null },
    starting: false,
    stopping: false,
    profile: radeonProfile(rx9060xt),
    runtimeStatus: { checked: true, verified: 3, total: 3 },
    resolutionControl: '',
    upscalerModeControl: '',
    facts: '',
    shaderDrawer: '',
    shaderResult: '',
  }
}

function radeonModel() {
  return {
    config,
    values: { upscaler: 'fsr', upscaler_mode: 'balanced' },
    hardware: rx9060xt,
    videoMemory: null,
    profile: radeonProfile(rx9060xt),
    nativeAvailable: true,
    telemetryPanel: '',
  }
}

test('the update rail reports the packaged version instead of a stale hardcoded release', () => {
  const html = renderShell('Play')
  assert.match(html, new RegExp(`rail-update-ver mono">v${appVersion.replaceAll('.', '\\.')}<`))
})

test('Radeon recovery offers AMD FSR Auto without a foreign-runtime action', () => {
  const html = renderRadeonCenter(radeonModel())
  assert.match(html, /AMD-only runtime/)
  assert.match(html, /data-action="restore-fsr"/)
  assert.doesNotMatch(html, /use-xess-fallback/)
})

test('SAM guidance does not claim BIOS status or fake higher frame generation', () => {
  const html = renderRadeonCenter(radeonModel())
  assert.match(html, /SAM \/ ReBAR · Not verified/)
  assert.match(html, /Enable Above 4G Decoding and Resizable BAR/)
  assert.match(html, /RAZKA cannot enable or verify it for you/)
  assert.match(html, /supported GPU upload heaps are used automatically/)
  assert.doesNotMatch(html, /ReBAR · Compatible/)
})

test('a legacy 8x INI request is shown and timed at the real 2x cap on Radeon', () => {
  assert.equal(selectedFgGenerator({ frame_generator: 'xess' }), 'fsr')
  assert.equal(selectedFgGenerator({ frame_generator: 'fsr' }), 'fsr')
  assert.equal(effectiveFgValue({ frame_generation: '8x' }, rx9060xt), '2x')
  assert.equal(effectiveFgValue({ frame_generator: 'xess', frame_generation: '4x' }, rx9060xt), '2x')
  assert.equal(effectiveFgValue({ frame_generator: 'xess', frame_generation: '4x' }, arcB580), '2x')
  assert.equal(effectiveFgValue({ frame_generation: 'default' }, rx9060xt), 'default')

  const html = renderDashboard(dashboardModel({
    upscaler: 'fsr', frame_generator: 'fsr', frame_generation: '8x',
  }))
  const button = rate => html.match(new RegExp(`<button[^>]*data-fg-rate="${rate}"[^>]*>`))[0]
  assert.match(button('2x'), /aria-checked="true"/)
  assert.doesNotMatch(button('2x'), /disabled/)
  assert.equal(html.includes('data-fg-rate="8x"'), false)

  // Latency must use the clamped rate too, never a fictitious 8x pacing.
  const live = frame_generation => ({
    ...dashboardModel({ upscaler: 'fsr', frame_generator: 'fsr', frame_generation }),
    process: { active: true, kind: 'play' },
    telemetry: { startedAt: Date.now(), fps: 60, frameMs: 16.7, p99Ms: 20, frameSamples: 240 },
  })
  assert.equal(renderUpscalingLatency(live('8x')), renderUpscalingLatency(live('2x')))
})

test('legacy provider selections are presented as AMD FSR targets', () => {
  const html = renderDashboard(dashboardModel({
    upscaler: 'xess', frame_generator: 'dlss', frame_generation: '2x',
  }))
  assert.match(html, /FSR 4 · target/)
  assert.doesNotMatch(html, /XeSS · target|DLSS · target/)
})

test('Radeon Center exposes 240 FPS as the highest selectable frame-rate cap', () => {
  const model = radeonModel()
  model.values.frame_rate = '240'
  const html = renderRadeonCenter(model)
  const select = html.match(/<select[^>]*data-setting="frame_rate"[^>]*>([\s\S]*?)<\/select>/)
  assert.ok(select, 'frame-rate selector')
  const rates = [...select[1].matchAll(/<option value="(\d+)"/g)].map(match => Number(match[1]))
  assert.deepEqual(rates, [30, 60, 75, 90, 120, 144, 165, 240])
  assert.equal(Math.max(...rates), 240)
  assert.match(select[1], /<option value="240" selected>240 FPS<\/option>/)
})

test('compact dashboard keeps launch in the footer and preserves expanded Radeon controls', () => {
  const shell = renderShell('Play')
  assert.match(shell, /<footer class="actionbar">[\s\S]*id="topbar-launch"/)
  assert.equal((shell.match(/id="topbar-launch"/g) ?? []).length, 1)
  const model = dashboardModel({ upscaler: 'fsr', frame_generation: 'default' })
  const closed = renderDashboard(model)
  const open = renderDashboard(model, true)
  assert.match(closed, /<details class="dashboard-more">/)
  assert.match(open, /<details class="dashboard-more" open>/)
  assert.match(open, /data-radeon-preset=/)
  assert.match(open, /id="gpu-telemetry-body"/)
  assert.doesNotMatch(closed, /data-action="topbar-launch"|RED DEAD|The West, unleashed\./i)
})

test('dashboard column layout is not invalidated by unsupported nested has selectors', () => {
  const css = readFileSync(new URL('../src/noir.css', import.meta.url), 'utf8')
  assert.match(css, /\.dashboard-grid\s*\{[^}]*display:\s*flex;[^}]*flex-direction:\s*column/s)
  assert.doesNotMatch(css, /\.dashboard-grid[^{}]*:has\(/)
  assert.match(css, /@media\s*\(max-width:\s*860px\)[\s\S]*?:root\[data-theme\][\s\S]*?--rail-width:\s*74px/)
  assert.match(css, /\.dashboard-grid\s*>\s*\*[^{}]*\{[^}]*min-width:\s*0/s)
})

test('runtime card rows keep an inset and navigation labels can wrap', () => {
  const css = readFileSync(new URL('../src/noir.css', import.meta.url), 'utf8')
  assert.match(css, /#runtime-list\s+\.runtime-row\s*\{[^}]*padding:\s*14px\s+18px/s)
  assert.match(css, /\.nav-label\s*\{[^}]*white-space:\s*normal/s)
})

test('dashboard uses available space while startup window is centered', () => {
  const css = readFileSync(new URL('../src/noir.css', import.meta.url), 'utf8')
  const config = JSON.parse(readFileSync(new URL('../src-tauri/tauri.conf.json', import.meta.url), 'utf8'))
  const main = config.app.windows.find(window => window.label === 'main')
  assert.equal(main.center, true)
  assert.ok(main.width <= 1280 && main.height <= 720)
  assert.match(css, /\.canvas\.is-dashboard\s+\.canvas-inner\s*\{[^}]*max-width:\s*1280px/s)
  assert.match(css, /\.dashboard-facts\s*\{[^}]*margin-top:\s*auto/s)
})


test('AZKAR shell is identified without changing the stable shell', () => {
  assert.match(renderShell('Play', true), /wordmark-name[^>]*>AZKAR/)
  assert.match(renderShell('Play'), /wordmark-name[^>]*>RAZKA/)
})
