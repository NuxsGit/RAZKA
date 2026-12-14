$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)
function Set-Output([string]$Name, [string]$Value) {
  [IO.File]::AppendAllText($env:GITHUB_OUTPUT, "$Name=$Value`n", [Text.UTF8Encoding]::new($false))
}
$repo = $env:REPO; $server = $env:SERVER; $tag = $env:TAG
# Single source of truth: build the Markdown table from SHA256SUMS.txt.
$rows = foreach ($line in (Get-Content -LiteralPath 'dist/SHA256SUMS.txt')) {
  if ($line -match '^([0-9a-f]{64})  (.+)$') { "| ``$($Matches[2])`` | ``$($Matches[1])`` |" }
}
if (@($rows).Count -ne 2) { throw 'Unexpected SHA256SUMS.txt content.' }
$table = $rows -join "`n"
if ($env:IS_PRE -eq 'true') {
  $channel = '**Prerelease** — for testers; not marked as the latest stable release.'
} else {
  $channel = '**Stable release** for Windows x64 (``x86-64-v3`` / AVX2), tuned for AMD Radeon (RDNA 4 / RX 9000).'
}
$sourceTag = "$server/$repo/archive/refs/tags/$tag.tar.gz"
$sourceSha = "$server/$repo/archive/$($env:SHA).zip"
$lines = @($channel, '')
# Highlights are computed locally from the checkout (CHANGELOG.md section
# already version-checked by the meta step + git log, as in the nightly
# workflow). No GitHub generate-notes call: POST /releases/generate-notes
# rejects the Actions GITHUB_TOKEN, and native stderr handling under
# Windows PowerShell 5.1 must not be able to abort an attested release.
try {
  $core = ($tag -replace '^v', '') -replace '-(alpha|beta|rc)\.?\d+$', ''
  $m = [regex]::Match((Get-Content -Raw -LiteralPath 'CHANGELOG.md'), "(?ms)^## $([regex]::Escape($core))(?!\S)[^\r\n]*\r?\n(?<body>.*?)(?=^## |\z)")
  if (-not $m.Success) { throw "CHANGELOG.md has no '## $core' section for tag '$tag'." }
  $lines += @("## What's new in $tag", '', $m.Groups['body'].Value.Trim(), '')
  $prevTag = @(& git tag --list 'v*' --sort=creatordate) | Where-Object { $_ -and $_ -ne $tag } | Select-Object -Last 1
  $changeTitle = "## Recent commits (first tagged release $tag)"
  $commits = @()
  if ($prevTag) {
    $changeTitle = "## What's Changed ($prevTag...$tag)"
    $commits = @(& git log --no-merges -n 60 --pretty=format:'- `%h` %s' "$prevTag..HEAD")
    if ($LASTEXITCODE -ne 0) { $commits = @() }
  }
  if (-not $commits) {
    $commits = @(& git log --no-merges -n 20 --pretty=format:'- `%h` %s')
  }
  $global:LASTEXITCODE = $null
  $historyUrl = if ($prevTag) { "$server/$repo/compare/$prevTag...$tag" } else { "$server/$repo/commits/$tag" }
  $lines += @('---', '', $changeTitle, '', ($commits -join "`n"), '', "**Full history**: $historyUrl", '')
} catch {
  # Notes are cosmetic: surface the exact failure as an API-visible
  # annotation, then keep publishing with the checksum/source sections.
  $msg = ($_.Exception.Message -replace '\r?\n', ' | ')
  Write-Host "::error::Release highlights generation failed (publishing minimal notes): $msg"
  [IO.File]::AppendAllText($env:GITHUB_STEP_SUMMARY, "> Release highlights failed: $msg`n", [Text.UTF8Encoding]::new($false))
  $global:LASTEXITCODE = $null
}
$lines += @(
  '---'
  ''
  '## Downloads'
  "- **Installer (per-user, no admin):** ``$($env:SETUP_NAME)``"
  "- **Portable:** ``$($env:ZIP_NAME)`` — unzip and run ``vodka-launcher.exe`` (RAZKA launcher; internal binary names are kept for updater & VODKA migration compatibility)."
  '- `SHA256SUMS.txt` — checksums of both artifacts.'
  ''
  '### SHA-256'
  '| File | SHA-256 |'
  '| --- | --- |'
  $table
  ''
  'Verify in PowerShell (compare with the table above or `SHA256SUMS.txt`):'
  '```powershell'
  "Get-FileHash -Algorithm SHA256 .\$($env:SETUP_NAME)"
  "Get-FileHash -Algorithm SHA256 .\$($env:ZIP_NAME)"
  '```'
  'Verify SLSA build provenance with the GitHub CLI:'
  '```powershell'
  "gh attestation verify $($env:SETUP_NAME) --repo $repo"
  "gh attestation verify $($env:ZIP_NAME) --repo $repo"
  '```'
  "Binaries are **not** Authenticode-signed (Windows SmartScreen may warn): always check the SHA-256 and [attestations]($server/$repo/attestations)."
  ''
  '### Source code & license (GPL-3.0-or-later)'
  "RAZKA is free software under **GPL-3.0-or-later**, derived from [skuza-oss/vodka](https://github.com/skuza-oss/vodka) and upstream ``larp``; ``LICENSE`` ships in every package. Per **GPLv3 section 6**, the exact corresponding source for these binaries (tag ``$tag``, commit ``$($env:SHA)``):"
  "- $sourceTag"
  "- $sourceSha (immutable commit archive)"
  'Proprietary GPU runtimes (AMD FidelityFX, D3D12 Agility, NVIDIA DLSS…) are **not** bundled; `scripts/get-runtimes.ps1` and the launcher fetch them from their publishers.'
)
$body = $lines -join "`n"
[IO.File]::WriteAllText((Join-Path (Resolve-Path 'dist') 'release-body.md'), $body, [Text.UTF8Encoding]::new($false))
Set-Output 'body' 'dist/release-body.md'
Set-Output 'title' "RAZKA $tag"
$global:LASTEXITCODE = $null
