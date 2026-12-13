#requires -Version 5.1
<#
.SYNOPSIS
Publishes a CI failure log where it can actually be read: the job summary,
GitHub Actions error annotations (visible directly on the PR "Files changed"
and readable through the Checks API), and — when the token is allowed to — a
single upserted PR comment (no comment spam).

Designed to run on BOTH Windows PowerShell 5.1 (`shell: powershell`) and
PowerShell 7 (`shell: pwsh`, Windows or Linux). Never fails the calling step:
reporting problems must not mask the original error.

.PARAMETER Title
Human-readable title, e.g. "cargo clippy".
.PARAMETER LogFile
Path to a captured log file (UTF-8). Optional when -Text is used.
.PARAMETER Text
Inline log/error text when no file was captured.
.PARAMETER Key
Stable identifier used to upsert one PR comment per check (e.g. "ci-clippy").
.PARAMETER PrNumber
PR number to comment on. Empty/zero disables PR comments (e.g. push to main).
.PARAMETER Success
Report a successful diagnostic run instead of a failure (no ::error::).
#>
[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)][string]$Title,
    [string]$LogFile,
    [string]$Text,
    [string]$Key = 'ci',
    [string]$PrNumber,
    [switch]$Success
)

$ErrorActionPreference = 'Continue'
try { [Console]::OutputEncoding = [Text.UTF8Encoding]::new($false) } catch {}

$utf8NoBom = [Text.UTF8Encoding]::new($false)
$raw = ''
try {
    if ($LogFile -and (Test-Path -LiteralPath $LogFile -PathType Leaf)) {
        $raw = [IO.File]::ReadAllText((Resolve-Path -LiteralPath $LogFile).Path)
    }
} catch {}
if (-not $raw -and $Text) { $raw = $Text }
if (-not $raw) { $raw = '(no log output was captured)' }
# Strip ANSI escape sequences emitted by cargo/clippy/rustfmt colors.
$clean = [regex]::Replace($raw, "\x1B\[[0-9;?]*[ -/]*[@-~]", '')
$clean = $clean -replace "`r`n", "`n"
$allLines = $clean -split "`n"

# Most useful slices: lines that carry actual diagnostics, plus the tail where
# native build tools print their final "error: could not compile ..." summary.
$pattern = '(?i)(^|\s)(error(\[[^\]]+\])?:|warning:|fail(ed|ures)?\b|panicked\b|Diff in |exception|cannot find|could not compile|exit code|CommandNotFound|ParserError|ParameterBinding)'
$hits = @($allLines | Select-String -Pattern $pattern | Select-Object -First 60 | ForEach-Object { $_.Line })
$tailCount = [Math]::Min(160, $allLines.Count)
$tail = @($allLines[($allLines.Count - $tailCount)..($allLines.Count - 1)])
$excerptLines = @()
if ($hits.Count -gt 0) {
    $excerptLines += '--- Key diagnostic lines ---'
    $excerptLines += $hits
    $excerptLines += ''
}
$excerptLines += "--- Last $tailCount log line(s) (of $($allLines.Count)) ---"
$excerptLines += $tail
$excerpt = ($excerptLines -join "`n")

# Keep BOTH the diagnostic head and the concluding tail when truncating.
function Limit-Text([string]$Value, [int]$Max) {
    if ($Value.Length -le $Max) { return $Value }
    $headLen = [Math]::Min(12000, [int]($Max / 3))
    $tailLen = $Max - $headLen - 60
    return $Value.Substring(0, $headLen) + "`n... [truncated middle of log] ...`n" + $Value.Substring($Value.Length - $tailLen)
}

# 1) Job summary (Markdown, collapsible).
try {
    if ($env:GITHUB_STEP_SUMMARY) {
        $status = if ($Success) { 'PASS' } else { 'FAIL' }
        $summaryText = Limit-Text $excerpt 48000
        $md = "### $status — $Title`n`n<details><summary>Captured output</summary>`n`n``````text`n$summaryText`n```````n`n</details>`n"
        [IO.File]::AppendAllText($env:GITHUB_STEP_SUMMARY, $md, $utf8NoBom)
    }
} catch {}

# 2) Error annotations: max 5 per step (runner limit is 10), each small enough
#    to stay well under the workflow-command size cap after escaping.
function Send-Annotation([string]$Message) {
    $escaped = $Message.Replace('%', '%25').Replace("`r", '%0D').Replace("`n", '%0A')
    # Write-Output (stdout) is required: the runner does not parse Write-Host
    # (information stream) for workflow commands on every shell.
    Write-Output "::error::$escaped"
}
if (-not $Success) {
    try {
        $budget = Limit-Text $excerpt 7600
        Send-Annotation "$Title failed - see the Job summary / PR diagnostic comment for the full log."
        $chunks = New-Object System.Collections.Generic.List[string]
        $chunkSize = 1800
        for ($offset = 0; $offset -lt $budget.Length -and $chunks.Count -lt 4; $offset += $chunkSize) {
            $take = [Math]::Min($chunkSize, $budget.Length - $offset)
            $chunks.Add($budget.Substring($offset, $take))
        }
        foreach ($c in $chunks) { Send-Annotation "[$Title] $c" }
    } catch {}
}

# 3) Upsert a single PR comment (best effort; silently skipped on read-only
#    tokens such as external fork PRs).
try {
    if ($PrNumber -and $PrNumber -match '^\d+$' -and [int]$PrNumber -gt 0 -and $env:GH_TOKEN -and $env:GITHUB_REPOSITORY) {
        $gh = Get-Command gh -CommandType Application -ErrorAction SilentlyContinue | Select-Object -First 1
        if ($gh) {
            $marker = "<!-- razka-ci-log:$Key -->"
            $bodyText = Limit-Text $excerpt 52000
            $stamp = (Get-Date).ToUniversalTime().ToString('yyyy-MM-dd HH:mm:ss')
            $icon = if ($Success) { '✅' } else { '❌' }
            $body = "$marker`n### $icon $Title — run [$($env:GITHUB_RUN_ID)]($env:GITHUB_SERVER_URL/$($env:GITHUB_REPOSITORY)/actions/runs/$($env:GITHUB_RUN_ID))`nUpdated $stamp UTC · commit ``$($env:GITHUB_SHA)``.`n`n``````text`n$bodyText`n``````"
            $tmp = Join-Path ([IO.Path]::GetTempPath()) ("razka-ci-$Key-" + [Guid]::NewGuid().ToString('N') + '.json')
            # Pass the payload as a JSON file via --input: Windows command lines
            # are capped at 32,767 chars, far below a 52 KB comment body.
            $json = (@{ body = $body } | ConvertTo-Json -Compress)
            [IO.File]::WriteAllText($tmp, $json, $utf8NoBom)
            $repo = $env:GITHUB_REPOSITORY
            $existing = & $gh.Source api "repos/$repo/issues/$PrNumber/comments?per_page=100" --jq ".[] | select(.body | contains(`"$marker`")) | .id" 2>$null
            $cid = @($existing)[0]
            if ($cid) {
                $null = & $gh.Source api -X PATCH "repos/$repo/issues/comments/$cid" --input $tmp 2>$null
            } else {
                $null = & $gh.Source api -X POST "repos/$repo/issues/$PrNumber/comments" --input $tmp 2>$null
            }
            Remove-Item -LiteralPath $tmp -Force -ErrorAction SilentlyContinue
        }
    }
} catch {}
$global:LASTEXITCODE = 0
