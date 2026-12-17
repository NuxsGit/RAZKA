import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import test from 'node:test'

// Protect the existing signed runtime while experimental frame generation is investigated.
test('FidelityFX 2.4.0 retains its pinned source and SHA-256 component manifest', () => {
  const source = readFileSync(new URL('../src-tauri/src/runtimes.rs', import.meta.url), 'utf8')
  const start = source.indexOf('id: "fsr"')
  const end = source.indexOf('\n    },', start)
  assert.ok(start >= 0 && end > start, 'FSR package must exist')
  const fsr = source.slice(start, end)
  assert.match(fsr, /title: "AMD FidelityFX 2\.4\.0"/)
  assert.match(fsr, /GPUOpen-LibrariesAndSDKs\/FidelityFX-SDK\/raw\/7539ae8b6568ad29ed78a753404351daf3b5cca7\/Kits\/FidelityFX\/signedbin/)
  const members = [...fsr.matchAll(/Member::new\(\s*"([^"]+)",\s*"([^"]*)",\s*"([0-9a-fA-F]{64})",\s*\)/g)]
    .map(([, name, path, sha]) => [name, path, sha.toLowerCase()])
  assert.deepEqual(members, [
    ['amd_fidelityfx_loader_dx12.dll', '', 'e2191d3c0828be45eb8affd4e3ec0378f2293adc345b772a7170edcf3b021ecb'],
    ['amd_fidelityfx_upscaler_dx12.dll', '', 'aad4fccccb29084a655f9a4f9f613bd22c8c03fb4a0f8840148cc6543b4ccace'],
    ['amd_fidelityfx_framegeneration_dx12.dll', '', 'e6843252f58b0341a0d80f6a20bc0d840643ee95bc48c22cac08745344577bb6'],
  ])
})
