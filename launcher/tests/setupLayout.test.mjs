import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import test from 'node:test'

const css = readFileSync(new URL('../src/noir.css', import.meta.url), 'utf8')
const main = readFileSync(new URL('../src/main.ts', import.meta.url), 'utf8')

test('PC Setup uses the available workspace and keeps card text inset and wrappable', () => {
  assert.match(main, /classList\.toggle\('is-setup', tab === 'Setup'\)/)
  assert.match(css, /\.canvas\.is-setup\s+\.canvas-inner\s*\{[^}]*max-width:\s*none/)
  assert.match(css, /\.is-setup\s+\.runtime-row\s*\{[^}]*padding:\s*14px\s+18px/)
  assert.match(css, /\.is-setup\s+\.runtime-detail[^}]*overflow-wrap:\s*anywhere/)
  assert.match(css, /\.is-setup\s+\.runtimes-top-actions\s+\.btn[^}]*white-space:\s*normal/)
})
