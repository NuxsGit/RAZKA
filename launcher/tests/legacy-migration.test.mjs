import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { registerHooks } from 'node:module'
import test from 'node:test'

registerHooks({
  resolve(specifier, context, next) {
    if (specifier.endsWith('.css')) return { url: 'data:text/javascript,', shortCircuit: true }
    if (specifier.startsWith('./') && !/\.[a-z]+$/i.test(specifier)) return next(specifier + '.ts', context)
    return next(specifier, context)
  },
})
globalThis.document = { documentElement: {} }
const {
  defaultLegacySelection,
  executeLegacyMigration,
  hasLegacySelection,
  isRadeon,
  legacyCacheLinkFailed,
  legacyMigrationOptions,
  renderLegacyReport,
} = await import('../src/legacyMigration.ts')

const install = {
  id: 'F:/VODKA', root: 'F:/VODKA', kind: 'VODKA Portable', family: 'vodka', version: '0.7.0',
  portable: true, canReplace: true, chosen: false,
  configs: { files: 4, bytes: 4096 }, saves: { files: 8, bytes: 8192 },
  shaderCache: { files: 12, bytes: 1024 ** 2 }, mods: { files: 2, bytes: 2048 },
}
const report = {
  backupDir: 'F:/RAZKA/backups/pre-migration-2026-12-13-12-00-00/<old>',
  legacyBackupDir: 'F:/VODKA/backups/legacy-launcher', importedFiles: 24, importedBytes: 4096,
  retainedFiles: 1, deployedFiles: 3, categories: ['configs', 'saves', 'shaderCache', 'launcher'],
  adjustments: ['upscaler: dlss → auto', 'rt_mode: → hybrid_quarter (added; runtime support pending)'],
  warnings: ['foreign <pack> ignored'], cacheMode: 'copy', replacedLauncher: true,
  installDir: 'F:/VODKA', config: { paths: { larpExe: 'F:/VODKA/vodka.exe' }, launch: {}, theme: {}, language: 'fr' },
}

test('migration defaults and Radeon detection match the opt-in contract', () => {
  assert.deepEqual(defaultLegacySelection(), {
    configs: true, saves: true, shaderCache: true, cacheMode: 'copy', mods: false, replaceLauncher: false,
  })
  assert.equal(isRadeon({ vendorId: 0x1002 }), true)
  assert.equal(isRadeon({ vendorId: 0x10de, gpu: 'AMD Radeon in a spoofed string' }), false)
  assert.equal(isRadeon({ vendorId: null, gpu: 'AMD Radeon' }), false)
  const source = readFileSync(new URL('../src/legacyMigration.ts', import.meta.url), 'utf8')
  assert.match(source, /badge: 'AMD auto-adaptation'/)
  assert.match(source, /badge: 'Recommended'/)
  assert.match(source, /document\.body\.append\(dialog\)/)
  assert.match(source, /state\.busy \|\| state\.reloading/)
  const main = readFileSync(new URL('../src/main.ts', import.meta.url), 'utf8')
  assert.equal(main.match(/data-action="open-legacy-migration"/g)?.length, 2)
  assert.match(main, /case 'open-legacy-migration':\s+await showLegacyMigration\(\)/)
})

test('empty categories are omitted and portable replacement never links a cache to itself', () => {
  const selected = { ...defaultLegacySelection(), mods: true, replaceLauncher: true, cacheMode: 'link' }
  assert.deepEqual(legacyMigrationOptions(install, selected), {
    source: 'F:/VODKA', configs: true, saves: true, shaderCache: true,
    cacheMode: 'copy', mods: true, replaceLauncher: true,
  })
  const minimal = {
    ...install, canReplace: false,
    saves: { files: 0, bytes: 0 }, shaderCache: { files: 0, bytes: 0 }, mods: { files: 0, bytes: 0 },
  }
  const options = legacyMigrationOptions(minimal, selected)
  assert.deepEqual(options, {
    source: 'F:/VODKA', configs: true, saves: false, shaderCache: false,
    cacheMode: 'link', mods: false, replaceLauncher: false,
  })
  assert.equal(hasLegacySelection(options), true)
  assert.equal(hasLegacySelection({ ...options, configs: false }), false)
})

test('IPC migration publishes the report before the full reload and passes its returned config', async () => {
  const events = []
  const gate = Promise.withResolvers()
  const done = executeLegacyMigration(install, { ...defaultLegacySelection(), cacheMode: 'link' }, {
    async flushPendingWrites() { events.push('flush') },
    async invoke(command, args) {
      events.push(['ipc', command, args])
      await gate.promise
      return report
    },
    onReport(value) { events.push(['report', value]) },
    async applyMigration(config, value) {
      events.push(['reload', config, value])
      assert.ok(events.some(event => Array.isArray(event) && event[0] === 'report'))
    },
  })
  await new Promise(resolve => setImmediate(resolve))
  assert.equal(events[0], 'flush')
  assert.equal(events[1][0], 'ipc')
  assert.equal(events[1][1], 'migrate_legacy_install')
  assert.deepEqual(events[1][2], {
    options: {
      source: 'F:/VODKA', configs: true, saves: true, shaderCache: true,
      cacheMode: 'link', mods: false, replaceLauncher: false,
    },
  })
  assert.equal(events.length, 2)
  gate.resolve()
  const result = await done
  assert.equal(result.report, report)
  assert.equal(result.reloadError, undefined)
  assert.equal(events[2][0], 'report')
  assert.deepEqual(events[3], ['reload', report.config, report])
})

test('a reload error is reported separately from a successful disk migration', async () => {
  const failure = new Error('view reload failed')
  const result = await executeLegacyMigration(install, defaultLegacySelection(), {
    async flushPendingWrites() {},
    async invoke() { return report },
    async applyMigration() { throw failure },
  })
  assert.equal(result.report, report)
  assert.equal(result.reloadError, failure)
  const html = renderLegacyReport(report, false, failure)
  assert.match(html, /Import succeeded, but the launcher could not finish refreshing/)
  assert.match(html, /view reload failed/)
})

test('failed pending writes never start migration and empty selections are rejected', async () => {
  let calls = 0
  await assert.rejects(executeLegacyMigration(install, defaultLegacySelection(), {
    async flushPendingWrites() { throw new Error('unsaved') },
    async invoke() { calls++; return report },
    async applyMigration() {},
  }), /unsaved/)
  assert.equal(calls, 0)
  const empty = { ...install, configs: { files: 0, bytes: 0 }, saves: { files: 0, bytes: 0 }, shaderCache: { files: 0, bytes: 0 }, mods: { files: 0, bytes: 0 }, canReplace: false }
  await assert.rejects(executeLegacyMigration(empty, defaultLegacySelection(), {
    async flushPendingWrites() { calls++ },
    async invoke() { calls++; return report },
    async applyMigration() {},
  }), /Select at least one item/)
  assert.equal(calls, 0)
})

test('only symbolic-link creation failures offer the explicit copy fallback', () => {
  assert.equal(legacyCacheLinkFailed('link', 'Creating a directory symbolic link requires Developer Mode'), true)
  assert.equal(legacyCacheLinkFailed('link', 'os error 1314: A required privilege is not held'), true)
  assert.equal(legacyCacheLinkFailed('copy', 'Creating a directory symbolic link failed'), false)
  assert.equal(legacyCacheLinkFailed('link', 'Unusable save containers: SARC0001'), false)
})

test('final report escapes paths and lists backup, AMD changes and pending runtime support', () => {
  const html = renderLegacyReport(report, true)
  assert.match(html, /pre-migration-2026-12-13-12-00-00\/&lt;old&gt;/)
  assert.match(html, /upscaler: dlss → auto/)
  assert.match(html, /current runtime support is still pending/)
  assert.match(html, /foreign &lt;pack&gt; ignored/)
  assert.match(html, /Reloading launcher settings, paths, mods and PC Setup/)
  assert.doesNotMatch(html, /<old>|<pack>/)
  const done = renderLegacyReport(report, false)
  assert.match(done, /Launcher state reloaded/)
})
