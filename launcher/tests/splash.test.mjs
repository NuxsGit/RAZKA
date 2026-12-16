import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import test from 'node:test'
import { runSplashTransition } from '../src/splashFlow.ts'

test('splash waits for animation and readiness before exit', async () => {
  const events = []
  let attempts = 0
  await runSplashTransition({
    reducedMotion: false,
    wait: async ms => { events.push(`wait:${ms}`) },
    isMainReady: async () => { events.push('ready?'); return ++attempts === 3 },
    startExit: () => events.push('exit'),
    close: async () => { events.push('close') },
  })
  assert.deepEqual(events, ['wait:3600', 'ready?', 'wait:100', 'ready?', 'wait:100', 'ready?', 'exit', 'wait:450', 'close'])
})

test('reduced motion still waits for readiness and skips animated exit', async () => {
  const events = []
  await runSplashTransition({
    reducedMotion: true,
    wait: async ms => { events.push(ms) },
    isMainReady: async () => true,
    startExit: () => events.push('exit'),
    close: async () => { events.push('close') },
  })
  assert.deepEqual(events, [100, 'exit', 0, 'close'])
})

test('splash is packaged separately and cannot trigger main-window close handling', () => {
  const config = JSON.parse(readFileSync(new URL('../src-tauri/tauri.conf.json', import.meta.url)))
  const splash = config.app.windows.find(window => window.label === 'splashscreen')
  assert.equal(splash.url, 'splashscreen.html')
  assert.equal(splash.create, false)
  const rust = readFileSync(new URL('../src-tauri/src/main.rs', import.meta.url), 'utf8')
  assert.match(rust, /if window\.label\(\) != "main"\s*\{\s*return;/)
  assert.match(rust, /Duration::from_secs\(20\)/)
  assert.match(rust, /main\.show\(\)\?[\s\S]*?splash\.close\(\)/)
})
