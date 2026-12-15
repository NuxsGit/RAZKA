<#
.SYNOPSIS
Copies a GitHub release of RAZKA to the git.gtahub.st mirror (Forgejo), which the launcher's updater uses when GitHub is down.

.DESCRIPTION
Pushes main and all tags to https://git.gtahub.st/nuxsgit/razka, creates the release for -Tag with the
GitHub release's title and notes (unless it exists), and uploads vodka-win64.zip and SHA256SUMS.txt
from -Dist, plus the branded razka-<Tag>-win64.zip and RAZKA installer when present in -Dist.
Every uploaded binary's SHA-256 is checked against SHA256SUMS.txt before anything is uploaded, and
the branded portable ZIP must be byte-identical to the vodka-win64.zip compatibility alias.
Source release metadata is read from -SourceRepo (the RAZKA GitHub repository by default).

The token is read from the file named by -TokenFile or from $env:GTAHUB_TOKEN. It needs the scopes
"repository: Read and write" (and "user: Read and write" only to create the repository the first time).
It is sent as an HTTP header and never stored in the git remote.

.EXAMPLE
pwsh scripts\publish-mirror.ps1 -Tag v0.26.2 -Dist dist -TokenFile F:\secrets\gtahub.txt
#>
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$Tag,
    [string]$Dist = (Join-Path (Split-Path -Parent $PSScriptRoot) 'dist'),
    [string]$TokenFile = '',
    [string]$Owner = 'nuxsgit',
    [string]$Repo = 'razka',
    [string]$SourceRepo = 'NuxsGit/RAZKA'
)
$ErrorActionPreference = 'Stop'
$token = if ($TokenFile) { (Get-Content -LiteralPath $TokenFile -Raw).Trim() } else { $env:GTAHUB_TOKEN }
if (-not $token) { throw 'No token: pass -TokenFile or set GTAHUB_TOKEN.' }
if ($Owner -notmatch '^[A-Za-z0-9_.-]+$' -or $Repo -notmatch '^[A-Za-z0-9_.-]+$') {
    throw 'Invalid mirror owner or repository name.'
}
if ($SourceRepo -notmatch '^[A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+$') {
    throw 'SourceRepo must look like owner/repository.'
}
$headers = @{ Authorization = "token $token" }
$api = "https://git.gtahub.st/api/v1/repos/$Owner/$Repo"
$root = Split-Path -Parent $PSScriptRoot

$zip = Join-Path $Dist 'vodka-win64.zip'
$sums = Join-Path $Dist 'SHA256SUMS.txt'
foreach ($f in $zip, $sums) { if (-not (Test-Path -LiteralPath $f)) { throw "Missing $f" } }
$sumsText = Get-Content -LiteralPath $sums -Raw

# Collect every artifact up front and verify all of them before touching the mirror.
$assets = @($zip)
$branded = Join-Path $Dist "razka-$Tag-win64.zip"
if (Test-Path -LiteralPath $branded) { $assets += $branded }
# Tagged RAZKA installer name on GitHub releases, local build-release.ps1 output,
# or the pre-rebrand name for older tags.
$setup = @("RAZKA-$Tag-Setup.exe", 'RAZKA-Setup.exe', 'VODKA-Setup.exe') |
    ForEach-Object { Join-Path $Dist $_ } |
    Where-Object { Test-Path -LiteralPath $_ -PathType Leaf } |
    Select-Object -First 1
if ($setup) { $assets += $setup }

$hashes = @{}
foreach ($f in $assets) {
    $name = Split-Path -Leaf $f
    $hash = (Get-FileHash -LiteralPath $f -Algorithm SHA256).Hash.ToLower()
    if ($sumsText -notmatch [regex]::Escape($hash)) { throw "SHA256SUMS.txt does not list $hash for $name" }
    $hashes[$name] = $hash
}
if ($hashes.ContainsKey("razka-$Tag-win64.zip") -and $hashes["razka-$Tag-win64.zip"] -ne $hashes['vodka-win64.zip']) {
    throw "razka-$Tag-win64.zip must be byte-identical to vodka-win64.zip."
}
$assets += $sums

# Validate the source release before making any change on the mirror.
$ghJson = gh release view $Tag -R $SourceRepo --json tagName,name,body,isPrerelease
if ($LASTEXITCODE -ne 0 -or -not $ghJson) {
    throw "Could not read the GitHub release $Tag from $SourceRepo (gh exit $LASTEXITCODE)."
}
$gh = ($ghJson -join [Environment]::NewLine) | ConvertFrom-Json
if ($gh.tagName -cne $Tag) { throw "Expected GitHub release $Tag." }

# Code and tags. The token goes in a header for this one command only.
# git reports progress on stderr, which Windows PowerShell 5.1 would turn into an error.
$ErrorActionPreference = 'Continue'
& git -C $root -c "http.extraHeader=Authorization: token $token" push "https://git.gtahub.st/$Owner/$Repo.git" 'HEAD:refs/heads/main' --tags 2>&1 | ForEach-Object { "$_" }
$pushed = $LASTEXITCODE
$ErrorActionPreference = 'Stop'
if ($pushed -ne 0) { throw "git push failed ($pushed)" }

$release = $null
try { $release = Invoke-RestMethod -Headers $headers "$api/releases/tags/$Tag" } catch { }
if (-not $release) {
    $payload = @{
        tag_name = $Tag
        name = if ($gh.name) { $gh.name } else { $Tag }
        body = [string]$gh.body
        draft = $false
        prerelease = [bool]$gh.isPrerelease
    } | ConvertTo-Json
    $release = Invoke-RestMethod -Method Post -Headers $headers -ContentType 'application/json; charset=utf-8' `
        -Body ([Text.Encoding]::UTF8.GetBytes($payload)) "$api/releases"
}
foreach ($f in $assets) {
    $name = Split-Path -Leaf $f
    $old = $release.assets | Where-Object name -EQ $name
    if ($old) { Invoke-RestMethod -Method Delete -Headers $headers "$api/releases/$($release.id)/assets/$($old.id)" | Out-Null }
    & curl.exe -sS -f -X POST -H "Authorization: token $token" -F "attachment=@$f" "$api/releases/$($release.id)/assets?name=$name" | Out-Null
    if ($LASTEXITCODE -ne 0) { throw "Uploading $name failed" }
}
$published = Invoke-RestMethod -Headers $headers "$api/releases/tags/$Tag"
$names = @($published.assets | ForEach-Object name)
foreach ($f in $assets) {
    $name = Split-Path -Leaf $f
    if ($names -notcontains $name) { throw "Mirror release $Tag is missing $name after upload." }
}
"mirror: $Tag assets: $($names -join ', ')"
