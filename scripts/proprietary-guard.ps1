#requires -Version 5.1
<#
.SYNOPSIS
Blocks proprietary game data, DRM containers, proprietary GPU SDK binaries,
unreviewed blobs over 15 MiB, and executable payloads (PE/ELF/Mach-O magic
bytes, which also catches renamed files) in the tracked git tree.

Runs on Windows PowerShell 5.1 and PowerShell 7 (Windows/Linux/macOS):
    pwsh -NoProfile -File ./scripts/proprietary-guard.ps1

Allowlists below take repo-relative POSIX paths and must stay empty unless a
reviewed exception is explicitly required. ASCII-only source on purpose.
#>
[CmdletBinding()]
param()
$ErrorActionPreference = 'Stop'

function Test-TrackedTree {
    $root = (& git rev-parse --show-toplevel 2>$null)
    if ($LASTEXITCODE -ne 0 -or -not $root) { throw 'Not inside a git work tree.' }
    $repoRoot = [IO.Path]::GetFullPath(($root | Select-Object -First 1).ToString().Trim())
    Set-Location -LiteralPath $repoRoot

    $forbidden = [regex]'(?i)(\.(rpf|xex|xvc|msixvc|xbe|gdf|xcp|pkg|vpk)$|(^|/)game_scarlett_master([^/]*\.exe)?$)'
    $sdkNames = @(
        'amd_ags_x64.dll', 'amdxc64.dll', 'amdxcffx64.dll',
        'amd_fidelityfx_dx12.dll', 'amd_fidelityfx_vk.dll',
        'nvngx_dlss.dll', 'nvngx_dlssg.dll', 'nvngx_dlssd.dll',
        'sl.interposer.dll', 'd3d12core.dll', 'dxcompiler.dll', 'dxil.dll'
    )
    $allowPath = @()   # reviewed non-executable proprietary fixtures
    $allowLarge = @()  # reviewed large assets, e.g. 'docs/capture.webm'
    $allowBinary = @() # reviewed binary fixtures only
    $execMagic = @('FEEDFACE', 'FEEDFACF', 'CEFAEDFE', 'CFFAEDFE', 'CAFEBABE', 'BEBAFECA', '7F454C46')
    $maxBytes = 15MB

    $violations = New-Object System.Collections.ArrayList
    $files = @(& git -c core.quotePath=false ls-files)
    if ($LASTEXITCODE -ne 0) { throw 'git ls-files failed.' }

    # Index symlinks (git mode 120000) so we never follow them outside the tree.
    $symlinks = @{}
    $staged = @(& git -c core.quotePath=false ls-files -s)
    if ($LASTEXITCODE -ne 0) { throw 'git ls-files -s failed.' }
    foreach ($entry in $staged) {
        if ($entry -match ('^120000 [0-9a-f]+ [0-9]+' + "`t" + '(.+)$')) { $symlinks[$Matches[1]] = $true }
    }

    $index = 0
    $largest = 0L
    $largestPath = ''
    foreach ($path in $files) {
        $index++
        if (($index % 250) -eq 0) { Write-Host "Scanned $index / $($files.Count) tracked files..." }
        if ($allowPath -contains $path -or $symlinks.ContainsKey($path)) { continue }
        if ($forbidden.IsMatch($path)) {
            [void]$violations.Add("Forbidden proprietary path: $path"); continue
        }
        $leaf = [IO.Path]::GetFileName($path)
        if ($sdkNames -contains $leaf.ToLowerInvariant()) {
            [void]$violations.Add("Forbidden proprietary SDK/OS binary: $path"); continue
        }
        $full = [IO.Path]::Combine($repoRoot, ($path -replace '/', [IO.Path]::DirectorySeparatorChar))
        if (-not [IO.File]::Exists($full)) {
            [void]$violations.Add("Tracked file missing from checkout: $path"); continue
        }
        $length = [IO.FileInfo]::new($full).Length
        if ($length -gt $largest) { $largest = $length; $largestPath = $path }
        if ($length -gt $maxBytes -and $allowLarge -notcontains $path) {
            [void]$violations.Add(('Oversize blob ({0:N2} MiB > 15 MiB): {1}' -f ($length / 1MB), $path)); continue
        }
        if ($allowBinary -contains $path -or $length -lt 2) { continue }

        $stream = [IO.File]::OpenRead($full)
        try {
            $buffer = [byte[]]::new(4)
            $read = $stream.Read($buffer, 0, 4)
        } finally {
            $stream.Dispose()
        }
        if ($read -lt 2) { continue }
        $hex = ([BitConverter]::ToString($buffer, 0, $read)).Replace('-', '')
        if ($hex.StartsWith('4D5A') -or $execMagic -contains $hex) {
            [void]$violations.Add("Executable binary payload committed ($hex): $path")
        }
    }

    if ($violations.Count -gt 0) {
        foreach ($v in $violations) {
            $escaped = ([string]$v).Replace('%', '%25').Replace("`r", '%0D').Replace("`n", '%0A')
            Write-Output "::error::$escaped"
        }
        throw "Proprietary-file guard failed with $($violations.Count) violation(s)."
    }
    $largestMiB = [Math]::Round($largest / 1MB, 2)
    Write-Host "OK: $($files.Count) tracked files checked; no proprietary game/SDK file, no blob over 15 MiB (largest: $largestMiB MiB, $largestPath), no PE/ELF/Mach-O payload."
}

try {
    Test-TrackedTree
    exit 0
} catch {
    Write-Output ("GUARD ERROR: " + $_.Exception.Message)
    if ($_.InvocationInfo -and $_.InvocationInfo.PositionMessage) { Write-Output $_.InvocationInfo.PositionMessage }
    if ($_.ScriptStackTrace) { Write-Output $_.ScriptStackTrace }
    exit 1
}
