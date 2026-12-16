import assert from 'node:assert/strict'
import { registerHooks } from 'node:module'
import test from 'node:test'
registerHooks({ resolve(specifier, context, next) {
  const needsExt = /^\.{1,2}\//.test(specifier) && !/\.[a-z0-9]+$/i.test(specifier)
  return next(needsExt ? specifier + '.ts' : specifier, context)
}})
const { classifyLog } = await import('../src/views/console.ts')

test('Rust tracing levels take precedence over stderr and text keywords', () => {
  const levels = [
    ['2026-12-16T22:28:36.708378Z  INFO vodka: loaded with error handling', 'info'],
    ['2026-12-16T22:28:37.930317Z  WARN larp_gpu::shader_replace: shader replacement refused', 'warn'],
    ['2026-12-16T22:28:39.000000Z ERROR larp_gpu::host: device failed', 'error'],
    ['INFO larp_gpu::host: fallback available', 'info'],
    ['mod load failed', 'error'],
    ['a warning from a native component', 'warn'],
    ['unstructured stderr', 'error'],
  ]
  for (const [text, expected] of levels) assert.equal(classifyLog({source:'stderr', text}).level, expected, text)
})
