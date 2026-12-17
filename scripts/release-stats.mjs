#!/usr/bin/env node
// Public GitHub release-asset download counts; never collects per-user telemetry.
import { pathToFileURL } from 'node:url'

const API = 'https://api.github.com/repos/NuxsGit/RAZKA/releases'
const PAGE_SIZE = 100
const MAX_PAGES = 100

export function category(name) {
  if (/^RAZKA(?:-v[\w.-]+)?-Setup\.exe$/i.test(name)) return 'installer'
  if (/^(?:razka-[\w.-]+-win64|vodka-win64)\.zip$/i.test(name)) return 'portable'
  return null
}

export function summarize(releases) {
  const result = { stable: { installer: 0, portable: 0 }, prerelease: { installer: 0, portable: 0 }, releases: [] }
  for (const release of releases) {
    if (release.draft) continue
    const channel = release.prerelease ? 'prerelease' : 'stable'
    const assets = []
    for (const asset of release.assets ?? []) {
      const kind = category(asset.name ?? '')
      if (!kind) continue
      if (!Number.isSafeInteger(asset.download_count) || asset.download_count < 0) throw new Error('Invalid download count')
      result[channel][kind] += asset.download_count
      assets.push({ name: asset.name, downloads: asset.download_count, kind })
    }
    result.releases.push({ tag: release.tag_name, channel, assets })
  }
  return result
}

export async function fetchReleases(request = fetch) {
  const releases = []
  for (let page = 1; page <= MAX_PAGES; page++) {
    const response = await request(`${API}?per_page=${PAGE_SIZE}&page=${page}`, {
      headers: { Accept: 'application/vnd.github+json' },
      redirect: 'error', signal: AbortSignal.timeout(20_000),
    })
    if (!response.ok) throw new Error(`GitHub API returned HTTP ${response.status}`)
    const batch = await response.json()
    if (!Array.isArray(batch)) throw new Error('Invalid GitHub releases response')
    releases.push(...batch)
    if (batch.length < PAGE_SIZE) return releases
  }
  throw new Error('Too many pages; refusing to report an incomplete total')
}

async function main() {
  const stats = summarize(await fetchReleases())
  console.log(JSON.stringify({
    source: 'GitHub release asset download counts',
    observedAt: new Date().toISOString(),
    note: 'Counts are downloads, not unique users or installations. ZIP aliases are counted separately. Deleted releases/assets and GitHub Actions artifacts are not included.',
    ...stats,
  }, null, 2))
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  main().catch(error => { console.error(error.message); process.exitCode = 1 })
}
