# Run with Windows PowerShell. Exercises the real packager without Cargo, DXC or NSIS.
$ErrorActionPreference = 'Stop'
$temp = [IO.Path]::GetTempPath()
$fixture = Join-Path $temp ('vodka-package-[local]-' + [guid]::NewGuid().ToString('N'))
$packager = Join-Path $fixture 'scripts\build-release.ps1'
$target = Join-Path $fixture 'target'

# Keep the Windows publisher identity aligned across Tauri's VS_VERSION_INFO,
# NSIS Add/Remove Programs and the installer/uninstaller version resources.
# These fields are metadata only; Authenticode signing is a separate trust step.
$repo = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..\..')).ProviderPath
$tauri = Get-Content -Raw -LiteralPath (Join-Path $repo 'launcher\src-tauri\tauri.conf.json') | ConvertFrom-Json
if ($tauri.bundle.publisher -cne 'NuxsDev' -or $tauri.bundle.copyright -cnotmatch 'NuxsDev') {
    throw 'Tauri Windows version resource must declare NuxsDev as publisher.'
}
$nsis = Get-Content -Raw -LiteralPath (Join-Path $repo 'scripts\razka-setup.nsi')
foreach ($expected in @(
    '!define PUBLISHER "NuxsDev"',
    '"CompanyName" "${PUBLISHER}"',
    'WriteRegStr HKCU "${UNINSTALL_KEY}" "Publisher" "${PUBLISHER}"'
)) {
    if (-not $nsis.Contains($expected)) { throw "NSIS publisher identity is missing: $expected" }
}

function Set-FixtureFile([string]$Name, [string]$Content) {
    $path = Join-Path $fixture $Name
    [void][IO.Directory]::CreateDirectory([IO.Path]::GetDirectoryName($path))
    [IO.File]::WriteAllText($path, $Content)
}

# No commits needed. Leave status to Git so the test exercises its real porcelain output.
function git {
    if ($args[2] -eq 'rev-parse') { return 'a' * 40 }
    & git.exe @args
}

function Assert-PackageFailure([string]$Pattern) {
    try {
        & $packager -TargetDir $target -SkipBuild -SkipInstaller
    } catch {
        if ($_.Exception.Message -notmatch $Pattern) { throw }
        return
    }
    throw "Expected packaging to fail with '$Pattern'."
}

try {
    [void][IO.Directory]::CreateDirectory((Split-Path -Parent $packager))
    Copy-Item -LiteralPath (Join-Path $PSScriptRoot '..\build-release.ps1') -Destination $packager
    foreach ($file in @('LICENSE', 'README.md', 'AZKAR.md', 'scripts/get-runtimes.ps1', 'crates/larp-ultrawide/CREDITS.txt',
        'crates/larp-gpu/d3d12ma/LICENSE.txt', 'crates/larp-gpu/d3d12ma/NOTICES.txt')) {
        Set-FixtureFile $file 'fixture'
    }
    $package = 'name = "larp-launcher"' + "`n" + 'version = "1.2.3"'
    $lock = 'launcher/src-tauri/Cargo.lock'
    Set-FixtureFile 'launcher/src-tauri/Cargo.toml' "[package]`n$package"
    Set-FixtureFile $lock "version = 4`n[[package]]`n$package"
    Set-FixtureFile 'launcher/package.json' '{"version":"1.2.3"}'
    Set-FixtureFile 'launcher/src-tauri/tauri.conf.json' '{"version":"1.2.3"}'
    Set-FixtureFile 'CHANGELOG.md' "## Unreleased`n## 1.2.3 - Example"
    $linux = @('linux/setup.sh', 'linux/run.sh', 'linux/common.sh', 'linux/README.md')
    foreach ($file in $linux) { Set-FixtureFile $file 'fixture' }
    Set-FixtureFile 'linux/build.sh' 'source only'
    $rust = 'crates/larp-gpu/src/retired_shaders.rs'
    $list = 'const RETIRED: &[&str] = &['
    Set-FixtureFile $rust ($list + " // ignored`n" + '"aaaaaaaaaaaaaaaa.pixel",];')
    $shadow = '191ecaed66eea3b1.compute'
    foreach ($shader in 'aaaaaaaaaaaaaaaa.pixel', 'bbbbbbbbbbbbbbbb.compute', $shadow) {
        Set-FixtureFile "shaders/replace/$shader.hlsl" 'fixture'
        Set-FixtureFile "target/shader-replace/$shader.dxil" ('0' * 32)
    }
    Set-FixtureFile 'target/shader-replace/nvidia-od/191ecaed66eea3b1.compute.dxil' 'retired sidecar must not ship'
    $id = 'VODKA-BUILD-ID:aaaaaaaaaaaa-20260101000000;'
    Set-FixtureFile 'target/x86_64-pc-windows-msvc/release/vodka.exe' $id
    Set-FixtureFile 'target/launcher/release/larp-launcher.exe' $id
    & git.exe init --quiet $fixture
    if ($LASTEXITCODE) { throw 'Fixture git init failed.' }
    # Ignore only the baseline files and outputs. New inputs must remain visible.
    $baseline = Get-ChildItem -LiteralPath $fixture -Recurse -File |
        ForEach-Object { $_.FullName.Substring($fixture.Length).Replace('\', '/') }
    Set-FixtureFile '.git/info/exclude' (($baseline + '/dist/') -join "`n")
    foreach ($i in 1..7) { Set-FixtureFile "launcher/src-tauri/icons/icon-$i.png" 'draft' }
    Set-FixtureFile 'dist/RAZKA-Setup.exe' 'old installer'
    Set-FixtureFile 'dist/vodka-win64.zip' 'old zip'
    Set-FixtureFile 'dist/vodka-win64/README.md' 'old folder'
    $setup = Join-Path $fixture 'dist\RAZKA-Setup.exe'
    $zip = Join-Path $fixture 'dist\vodka-win64.zip'
    # A missing installer tool must be diagnosed before checking an absent
    # binary, even in a checkout whose name contains wildcard characters.
    $oldNsis = $env:MAKENSIS
    try {
        $env:MAKENSIS = 'missing-' + [guid]::NewGuid().ToString('N') + '.exe'
        try {
            & $packager -TargetDir (Join-Path $fixture 'missing') -SkipBuild
            throw 'Expected the installer preflight to fail.'
        } catch {
            if ($_.Exception.Message -notmatch 'MAKENSIS points to') { throw }
        }
    } finally {
        if ($null -eq $oldNsis) { Remove-Item -LiteralPath Env:MAKENSIS -ErrorAction SilentlyContinue }
        else { $env:MAKENSIS = $oldNsis }
    }

    $handle = [IO.File]::Open($setup, 'Open', 'Read', 'None')
    try { Assert-PackageFailure 'RAZKA-Setup\.exe' } finally { $handle.Dispose() }
    if ([IO.File]::ReadAllText($zip) -ne 'old zip') { throw 'Published zip with locked installer.' }
    if ([IO.File]::ReadAllText((Join-Path $fixture 'dist\vodka-win64\README.md')) -ne 'old folder') {
        throw 'Did not restore the previous folder with locked installer.'
    }
    & {
        # Dot-source only the fixture copy, in an isolated scope, to exercise
        # the real environment helper without invoking cargo, pnpm or NSIS.
        . $packager -TargetDir $target -SkipBuild -SkipInstaller
        $key = 'VODKA_FIXTURE_' + [guid]::NewGuid().ToString('N')
        try {
            Invoke-Build $fixture @{ $key = '1' } {
                if ([Environment]::GetEnvironmentVariable($key) -ne '1') { throw 'Variable not set.' }
                $LASTEXITCODE = 0
            }
            if ($null -ne [Environment]::GetEnvironmentVariable($key)) { throw 'Absent variable became empty.' }
            [Environment]::SetEnvironmentVariable($key, 'prior')
            try {
                Invoke-Build $fixture @{ $key = $null } {
                    if ($null -ne [Environment]::GetEnvironmentVariable($key)) { throw 'Variable not removed.' }
                    throw 'Simulated command failure.'
                }
                throw 'Ignored command failure.'
            } catch {
                if ($_.Exception.Message -ne 'Simulated command failure.') { throw }
            }
            if ([Environment]::GetEnvironmentVariable($key) -ne 'prior') { throw 'Variable not restored.' }
        } finally {
            Remove-Item -LiteralPath "Env:$key" -ErrorAction SilentlyContinue
        }
    }
    if (Test-Path -LiteralPath $setup) { throw 'Stale installer survived.' }
    $sums = [IO.File]::ReadAllText((Join-Path $fixture 'dist\SHA256SUMS.txt')).Trim()
    if ($sums -ne "$((Get-FileHash -LiteralPath $zip).Hash)  vodka-win64.zip") { throw 'Incorrect sums.' }
    $archive = [IO.Compression.ZipFile]::OpenRead($zip)
    try {
        # Portable ZIP ships the RAZKA launcher plus a byte-identical
        # vodka-launcher.exe so pre-rebrand installs can self-update.
        $payload = @{}
        foreach ($name in 'razka-launcher.exe', 'vodka-launcher.exe', 'vodka.exe') {
            $entry = $archive.GetEntry($name)
            if ($null -eq $entry) { throw "ZIP is missing $name." }
            $r = [IO.StreamReader]::new($entry.Open())
            try { $payload[$name] = $r.ReadToEnd() } finally { $r.Dispose() }
        }
        if ($payload['razka-launcher.exe'] -ne $id -or $payload['vodka-launcher.exe'] -ne $id) {
            throw 'The razka and vodka launcher copies must be byte-identical.'
        }
        $scripts = @($archive.Entries.FullName -like 'linux/*')
        if (Compare-Object $linux $scripts) { throw "Unexpected Linux files: $scripts" }
        $shaders = @($archive.Entries.FullName -like 'shader-replace/*')
        $expected = @('shader-replace/bbbbbbbbbbbbbbbb.compute.dxil', "shader-replace/$shadow.dxil")
        if (Compare-Object $expected $shaders) {
            throw "Unexpected packaged shaders: $shaders"
        }
    } finally { $archive.Dispose() }

    $retired = 'dist/vodka-win64/shader-replace/nvidia-od/191ecaed66eea3b1.compute.dxil'
    Set-FixtureFile $retired 'retired sidecar'
    Assert-PackageFailure 'Move .*nvidia-od'
    Remove-Item -LiteralPath (Join-Path $fixture 'dist/vodka-win64/shader-replace/nvidia-od') -Recurse
    & $packager -TargetDir $target -SkipBuild -SkipInstaller

    Set-FixtureFile $lock ("[[package]]`n$package" -replace '1\.2\.3', '1.2.4')
    Assert-PackageFailure 'Versions disagree: .*Cargo\.lock=1\.2\.4'
    Set-FixtureFile $lock ("[[package]]`n$package" -replace 'larp-launcher', 'other')
    Assert-PackageFailure 'Expected one larp-launcher package'
    Set-FixtureFile $lock "[[package]]`n$package"
    Set-FixtureFile 'launcher/package.json' '{}'
    Assert-PackageFailure 'Versions disagree'
    Set-FixtureFile 'launcher/package.json' '{"version":"1.2.3"}'
    foreach ($bad in 'missing', "$list];", ($list + '"aaaaaaaaaaaaaaaa.pixel", UNKNOWN];')) {
        Set-FixtureFile $rust $bad
        Assert-PackageFailure 'RETIRED'
    }
    Set-FixtureFile $rust ($list + '"aaaaaaaaaaaaaaaa.pixel"];')
    Set-FixtureFile 'launcher/src-tauri/icons/icon-8.png' 'unexpected'
    Assert-PackageFailure '\?\? launcher/src-tauri/icons/icon-8\.png'
    Remove-Item -LiteralPath (Join-Path $fixture 'launcher/src-tauri/icons/icon-8.png')
    Set-FixtureFile 'shaders/replace/local.hlsli' 'untracked'
    Assert-PackageFailure '\?\? shaders/replace/local\.hlsli'
    Set-FixtureFile 'target/shader-replace/bbbbbbbbbbbbbbbb.compute.dxil' ('1' * 32)
    Set-FixtureFile "target/shader-replace/$shadow.dxil" ('0' * 32)
    & $packager -TargetDir $target -SkipBuild -SkipInstaller -AllowDirty
    # AZKAR is isolated from stable artifacts, portable only, and carries its marker.
    $stableHash = (Get-FileHash -LiteralPath $zip).Hash
    $stableSums = [IO.File]::ReadAllText((Join-Path $fixture 'dist\SHA256SUMS.txt'))
    & $packager -TargetDir $target -SkipBuild -Azkar -AllowDirty
    $azkarZip = Join-Path $fixture 'dist\azkar\azkar-win64.zip'
    if (-not (Test-Path -LiteralPath $azkarZip)) { throw 'AZKAR ZIP missing.' }
    if (Test-Path -LiteralPath (Join-Path $fixture 'dist\azkar\RAZKA-Setup.exe')) { throw 'AZKAR must not have an installer.' }
    if ((Get-FileHash -LiteralPath $zip).Hash -ne $stableHash -or
        [IO.File]::ReadAllText((Join-Path $fixture 'dist\SHA256SUMS.txt')) -ne $stableSums) {
        throw 'AZKAR packaging modified stable artifacts.'
    }
    $archive = [IO.Compression.ZipFile]::OpenRead($azkarZip)
    try {
        if ($null -eq $archive.GetEntry('azkar-portable.txt')) { throw 'AZKAR marker missing.' }
        if ($null -eq $archive.GetEntry('AZKAR.md')) { throw 'AZKAR documentation missing.' }
        if ($null -eq $archive.GetEntry('razka-launcher.exe')) { throw 'AZKAR launcher missing.' }
    } finally { $archive.Dispose() }
    Write-Host 'Release packaging checks passed.'
} finally {
    if ((Test-Path -LiteralPath $fixture) -and (Resolve-Path -LiteralPath $fixture).ProviderPath -eq $fixture -and
        $fixture.StartsWith($temp, [StringComparison]::OrdinalIgnoreCase)) {
        Remove-Item -LiteralPath $fixture -Recurse -Force
    }
}
