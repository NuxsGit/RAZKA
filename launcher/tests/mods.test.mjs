import assert from 'node:assert/strict'
import { registerHooks } from 'node:module'
import test from 'node:test'
import { LAUNCHER_LANGUAGES, setLanguage, t } from '../src/i18n.ts'
import { radeonRuntimePlan, runtimePlan, vendor } from '../src/runtimePlan.ts'

registerHooks({
  resolve(specifier, context, next) {
    return next(/^(\.\/locales\/|\.\/(controls|ui|i18n)$)/.test(specifier) ? specifier + '.ts' : specifier, context)
  },
})
const { renderMods } = await import('../src/mods.ts')

function fixture() {
  return {
    folders: [{ path: 'mods', default: true }, { path: 'other', fromEnv: true }],
    mods: [
      { name: '<x>&.asi', enabled: true, path: 'mods/<x>&.asi', folder: 'mods', shadowed: true },
      { name: 'a.dll', enabled: true, path: 'other/a.dll', folder: 'other', conflict: true },
    ],
    warnings: ['<script>bad()</script>'],
    noMods: true,
    vise: { enabled: true, canToggle: false, pluginsDir: 'plugins', scriptsDir: 'scripts', watch: false,
      plugins: [{ name: 'vise-luau.asi', enabled: false }], scripts: [{ name: 'one.luau', enabled: true }] },
  }
}
const inputs = html => html.match(/<input[^>]*>/g) ?? []

test('Mods safely renders every language and keeps file actions tied to their original paths', async () => {
  globalThis.document = { documentElement: {} }
  for (const [language] of LAUNCHER_LANGUAGES.slice(1)) {
    await setLanguage(language)
    const html = renderMods(fixture(), 'other', false, false)
    assert.ok(html.includes(t('Native mods')))
    assert.ok(html.includes(t('Inactive')))
    assert.ok(html.includes(t('Live reload is off.')))
    assert.ok(html.includes('LARP_NO_MODS=1'))
    assert.doesNotMatch(html, /<x>|<script>/)
    assert.match(html, /&lt;x&gt;&amp;\.asi/)
    const switches = inputs(html)
    assert.equal(switches.length, 6)
    assert.deepEqual(switches.map(s => s.includes(' disabled')), [true, false, true, true, false, false])
    const key = switches[1].match(/data-mod="([^"]+)"/)[1]
    assert.deepEqual(JSON.parse(decodeURIComponent(key)), { kind: 'file', path: 'mods/<x>&.asi' })
  }
  await setLanguage('en')
})

test('folder badges agree Mod, Plugin and Script with a single item', async () => {
  globalThis.document = { documentElement: {} }
  await setLanguage('en')
  const list = fixture()
  const html = renderMods(list, 'other', false, false)
  // One native mod in each of the two folders, one VISE plugin and one script.
  assert.equal((html.match(/>1 Mod</g) ?? []).length, 2)
  assert.match(html, />1 Plugin</)
  assert.match(html, />1 Script</)
  assert.doesNotMatch(html, /1 Mods|1 Plugins|1 Scripts/)
  const two = {
    ...list,
    mods: [...list.mods, { name: 'b.asi', enabled: false, path: 'mods/b.asi', folder: 'mods' }],
  }
  const plural = renderMods(two, 'other', false, false)
  assert.match(plural, />2 Mods</)
  assert.match(plural, />1 Mod</)
})

test('busy state prevents changes but leaves browsing and refresh available', () => {
  const list = fixture()
  const html = renderMods(list, 'other', false, true)
  assert.ok(inputs(html).every(input => input.includes(' disabled')))
  for (const kind of ['default', 'extra', 'plugins', 'scripts']) assert.ok(html.includes('id="mods-open-' + kind + '"'))
  assert.match(html, /data-action="mods-clear" disabled/)
  assert.match(html, /data-action="mods-browse" disabled/)
  assert.match(html, /data-action="mods-refresh">/)
  assert.match(renderMods({ ...list, vise: null, mods: [] }, '', false, false), /No native mods found/)
})

const packages = ['agility', 'sdl', 'fsr', 'retired-foreign-package']
  .map(id => ({ id, status: 'Verified' }))
const settings = { upscaler: 'default', generator: 'default', generation: 'off' }
test('runtime plan recommends AMD FidelityFX only, including for legacy selections', () => {
  const plan = (vendorId, overrides) => runtimePlan(packages, { vendorId }, { ...settings, ...overrides }).recommended.map(p => p.id)
  assert.deepEqual(plan(0x1002), ['agility', 'sdl', 'fsr'])
  assert.deepEqual(plan(0x1002, { upscaler: 'off' }), ['agility', 'sdl'])
  for (const vendorId of [0x1002, 0x10de, 0x8086]) {
    assert.deepEqual(plan(vendorId, { upscaler: 'dlss', generator: 'xess', generation: '8x' }), ['agility', 'sdl', 'fsr'])
  }
  assert.equal(vendor({ vendorId: 0x1002, gpu: 'Other' }), 'amd')
  assert.equal(vendor({ gpu: 'AMD Radeon RX 9060 XT' }), 'amd')
  assert.equal(vendor({ gpu: 'Other GPU' }), 'unsupported')
  assert.equal(vendor(), 'unsupported')
})
test('an installed FSR package with a mismatched hash still needs repair', () => {
  const altered = packages.map(p => ({ ...p, status: p.id === 'fsr' ? 'Installed' : p.status }))
  const plan = runtimePlan(altered, { vendorId: 0x1002 }, settings)
  assert.deepEqual(plan.pending.map(p => p.id), ['fsr'])
  assert.equal(plan.verified, 2)
})

test('the Radeon runtime plan never exposes retired vendor packages', () => {
  const selected = { upscaler: 'dlss', generator: 'xess', generation: '8x' }
  const plan = radeonRuntimePlan(packages, selected)
  assert.deepEqual(plan.recommended.map(pkg => pkg.id), ['agility', 'sdl', 'fsr'])
  assert.deepEqual(plan.optional, [])
  assert.equal(plan.verified, 3)
})


test('community library is opt-in and escapes untrusted catalogue metadata', () => {
  const clean = renderMods(fixture(), '', false, false)
  assert.match(clean, /data-action="mods-catalog"/)
  assert.doesNotMatch(clean, /data-action="mods-release"/)
  const item = { name: '<img onerror=bad>', repo: 'owner/repo', category: '<b>', description: '<script>bad()</script>', licence: 'MIT', stars: 5 }
  const html = renderMods(fixture(), '', false, false, { loading: false, error: false, items: [item] })
  assert.doesNotMatch(html, /<img|<script>|<b>/i)
  assert.match(html, /&lt;img onerror=bad&gt;/)
  assert.match(html, /data-repo="owner\/repo"/)
  assert.match(html, /data-action="mods-release"/)
})
