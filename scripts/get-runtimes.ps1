<#
.SYNOPSIS
Downloads and verifies the Windows x64 runtimes from their publishers.
.PARAMETER Destination
Directory containing vodka.exe. Defaults to the parent of the scripts directory.
.PARAMETER Components
Runtimes to install. Defaults to the supported AMD set: D3D12 Agility, FidelityFX, and SDL3.
.EXAMPLE
.\scripts\get-runtimes.ps1 -Components D3D12,FSR,SDL3
.EXAMPLE
.\scripts\get-runtimes.ps1 -Components FSR
.EXAMPLE
.\scripts\get-runtimes.ps1 -Destination F:\Games\larp-60fps -WhatIf
#>
[CmdletBinding(SupportsShouldProcess)]
param(
    [string]$Destination = (Join-Path $PSScriptRoot '..'),
    [ValidateSet('D3D12', 'FSR', 'SDL3')]
    [string[]]$Components = @('D3D12', 'FSR', 'SDL3'),
    [switch]$Help
)

$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
if ($Help) {
    Get-Help $PSCommandPath -Detailed
    return
}

function New-RuntimeFile {
    param([string]$Name, [string]$Sha256, [string]$Source = $Name)

    @{ Name = $Name; Sha256 = $Sha256; Source = $Source }
}

$fsr = 'https://github.com/GPUOpen-LibrariesAndSDKs/FidelityFX-SDK/raw/7539ae8b6568ad29ed78a753404351daf3b5cca7/Kits/FidelityFX'
$runtimes = @{
    D3D12 = @{
        Label = 'Microsoft Direct3D 12 Agility SDK 1.620.2'
        Folder = 'D3D12'
        Signer = 'Microsoft Corporation'
        Archive = 'https://api.nuget.org/v3-flatcontainer/microsoft.direct3d.d3d12/1.620.2/microsoft.direct3d.d3d12.1.620.2.nupkg'
        ArchiveSha256 = '70489669C2BBEAF318B62D72B0AC3E753D521387BFC848C9763791C4E920BFCC'
        Files = @(
            (New-RuntimeFile 'D3D12Core.dll' '70A6D47D335B4A15180544C01A35B84474522A369DC582D85FE057313A3AEAA0' 'build/native/bin/x64/D3D12Core.dll')
            (New-RuntimeFile 'LICENSE.txt' 'C30B054818F141F016901BBB6260069BED3BDB0EE30BBAD52F389258EC1A50AF')
            (New-RuntimeFile 'LICENSE-CODE.txt' '903DF5512F7D02609FED0C780A9B704F5A3EEB6E4D84EBE42A29845C81899A3C')
        )
    }
    FSR = @{
        Label = 'AMD FidelityFX SDK 2.4.0'
        Folder = 'fsr'
        Signer = 'Advanced Micro Devices'
        Base = $fsr
        Files = @(
            (New-RuntimeFile 'amd_fidelityfx_loader_dx12.dll' 'E2191D3C0828BE45EB8AFFD4E3EC0378F2293ADC345B772A7170EDCF3B021ECB' 'signedbin/amd_fidelityfx_loader_dx12.dll')
            (New-RuntimeFile 'amd_fidelityfx_upscaler_dx12.dll' 'AAD4FCCCCB29084A655F9A4F9F613BD22C8C03FB4A0F8840148CC6543B4CCACE' 'signedbin/amd_fidelityfx_upscaler_dx12.dll')
            (New-RuntimeFile 'amd_fidelityfx_framegeneration_dx12.dll' 'E6843252F58B0341A0D80F6A20BC0D840643EE95BC48C22CAC08745344577BB6' 'signedbin/amd_fidelityfx_framegeneration_dx12.dll')
            (New-RuntimeFile 'LICENSE.md' '32357259B965D6A8001E9E508BA60EDA6034027C5923A7D226FFBAFF813C2BFB' 'docs/license.md')
        )
    }
    SDL3 = @{
        Label = 'SDL3 3.4.20'
        Archive = 'https://github.com/libsdl-org/SDL/releases/download/release-3.4.20/SDL3-3.4.20-win32-x64.zip'
        ArchiveSha256 = '368BED8B24E44AD9EA372990814F2343FCFB9E468ABB7F8F4A3BC146C7304752'
        Files = @(
            (New-RuntimeFile 'SDL3.dll' '66844F10251CC1C10619ED5D8E4E3224F564900EE6D69BA87D63DE782ADDAE40')
            (New-RuntimeFile 'sdl3-license.txt' '1C040B8271B37E5076359F8FD54240E371114112924D2DF81EF87C7D6A1DFDFD' 'LICENSE.txt')
        )
    }
}

function Get-VerificationError {
    param([string]$Path, [string]$Sha256, [string]$Signer)

    if (-not (Test-Path -LiteralPath $Path -PathType Leaf)) { return 'file is missing' }
    $actual = (Get-FileHash -Algorithm SHA256 -LiteralPath $Path).Hash
    if ($actual -ne $Sha256) { return "SHA-256 is $actual, expected $Sha256" }
    if ($Signer -and [IO.Path]::GetExtension($Path) -eq '.dll') {
        $signature = Get-AuthenticodeSignature -LiteralPath $Path
        if ($signature.Status -ne 'Valid' -or
            $signature.SignerCertificate.Subject -notmatch ('^CN=' + [regex]::Escape($Signer) + '(,|$)')) {
            return "expected a valid Authenticode signature from $Signer (status: $($signature.Status))"
        }
    }
}

function Save-UpstreamFile {
    param([string]$Uri, [string]$Path)

    if ($curl) {
        & $curl.Source --location --fail --silent --show-error --retry 2 --proto '=https' --proto-redir '=https' --output $Path $Uri
        if ($LASTEXITCODE -ne 0) { throw "Download failed for '$Uri' (curl exit $LASTEXITCODE)." }
    } else {
        Invoke-WebRequest -Uri $Uri -OutFile $Path -UseBasicParsing
    }
}

$Destination = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($Destination)
# PATH can hold more than one curl.exe (Windows' own and Git's): take the first.
$curl = Get-Command curl.exe -CommandType Application -ErrorAction SilentlyContinue | Select-Object -First 1
$previousTls = [Net.ServicePointManager]::SecurityProtocol
try {
    [Net.ServicePointManager]::SecurityProtocol = $previousTls -bor [Net.SecurityProtocolType]::Tls12
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    foreach ($component in ($Components | Select-Object -Unique)) {
        $runtime = $runtimes[$component]
        $folder = if ($runtime.Folder) { Join-Path $Destination $runtime.Folder } else { $Destination }
        $missing = @($runtime.Files | Where-Object {
            Get-VerificationError (Join-Path $folder $_.Name) $_.Sha256 $runtime.Signer
        })
        if ($missing.Count -eq 0) {
            Write-Host "$($runtime.Label) is already verified in '$folder'."
            continue
        }
        if (-not $PSCmdlet.ShouldProcess($folder, "Download and verify $($runtime.Label)")) { continue }

        $tempRoot = (Resolve-Path -LiteralPath ([IO.Path]::GetTempPath())).Path
        $stage = Join-Path $tempRoot ('larp-runtimes-' + [guid]::NewGuid().ToString('N'))
        $zip = $null
        try {
            New-Item -ItemType Directory -Path $stage | Out-Null
            Write-Host "Downloading $($runtime.Label)..."
            if ($runtime.Archive) {
                $archive = Join-Path $stage 'archive.part'
                Save-UpstreamFile $runtime.Archive $archive
                $problem = Get-VerificationError $archive $runtime.ArchiveSha256
                if ($problem) { throw "$($runtime.Label) archive failed verification: $problem." }
                $zip = [IO.Compression.ZipFile]::OpenRead($archive)
            }

            foreach ($file in $missing) {
                $stagedFile = Join-Path $stage $file.Name
                [IO.Directory]::CreateDirectory((Split-Path -Parent $stagedFile)) | Out-Null
                if ($zip) {
                    $entry = $zip.GetEntry($file.Source)
                    if (-not $entry) { throw "The archive does not contain '$($file.Source)'." }
                    [IO.Compression.ZipFileExtensions]::ExtractToFile($entry, $stagedFile)
                } else {
                    Save-UpstreamFile "$($runtime.Base)/$($file.Source)" $stagedFile
                }
                $problem = Get-VerificationError $stagedFile $file.Sha256 $runtime.Signer
                if ($problem) { throw "$($file.Name) failed verification: $problem." }
            }

            foreach ($file in $missing) {
                $target = Join-Path $folder $file.Name
                [IO.Directory]::CreateDirectory((Split-Path -Parent $target)) | Out-Null
                $part = "$target.$([guid]::NewGuid().ToString('N')).part"
                try {
                    [IO.File]::Copy((Join-Path $stage $file.Name), $part)
                    if ([IO.File]::Exists($target)) {
                        [IO.File]::Replace($part, $target, [NullString]::Value)
                    } else {
                        [IO.File]::Move($part, $target)
                    }
                } finally {
                    [IO.File]::Delete($part)
                }
            }
            Write-Host "Verified runtime files are in '$folder'."
        } finally {
            if ($zip) { $zip.Dispose() }
            if ([IO.Directory]::Exists($stage)) {
                $resolvedStage = (Resolve-Path -LiteralPath $stage).Path
                $resolvedParent = Split-Path -Parent $resolvedStage
                $separator = [IO.Path]::DirectorySeparatorChar
                if ($resolvedStage -eq $stage -and $resolvedParent.TrimEnd($separator) -eq $tempRoot.TrimEnd($separator)) {
                    Remove-Item -LiteralPath $resolvedStage -Recurse -Force -Confirm:$false
                }
            }
        }
    }
} finally {
    [Net.ServicePointManager]::SecurityProtocol = $previousTls
}
