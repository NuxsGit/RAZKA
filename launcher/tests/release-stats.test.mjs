import assert from 'node:assert/strict'
import test from 'node:test'
import { category, summarize, fetchReleases } from '../../scripts/release-stats.mjs'

test('counts named installers and portable assets, not checksums or drafts', () => {
  const release = (tag_name, prerelease, draft, assets) => ({ tag_name, prerelease, draft, assets })
  const asset = (name, download_count) => ({ name, download_count })
  const stats = summarize([
    release('v1', false, false, [asset('RAZKA-v1.0.0-Setup.exe', 2), asset('razka-v1.0.0-win64.zip', 3), asset('vodka-win64.zip', 4), asset('SHA256SUMS.txt', 99)]),
    release('nightly', true, false, [asset('razka-nightly-20261217-abc123-win64.zip', 5)]),
    release('draft', false, true, [asset('vodka-win64.zip', 100)]),
  ])
  assert.deepEqual(stats.stable, { installer: 2, portable: 7 })
  assert.deepEqual(stats.prerelease, { installer: 0, portable: 5 })
  assert.equal(stats.releases.length, 2)
  assert.equal(category('fake-vodka-win64.zip'), null)
  assert.throws(() => summarize([release('bad', false, false, [asset('vodka-win64.zip', -1)])]))
})

test('paginates and fails explicitly on rate limits', async () => {
  let calls = 0
  const rows = await fetchReleases(async () => ({ ok: true, json: async () => ++calls === 1 ? Array(100).fill({}) : [{}] }))
  assert.equal(rows.length, 101)
  assert.equal(calls, 2)
  await assert.rejects(fetchReleases(async () => ({ ok: false, status: 403 })), /HTTP 403/)
})
