<#
.SYNOPSIS
  Builds the Windows release: dist\diagcraft-<ver>-win64-setup.exe (Inno Setup, all users, in
  Program Files\DiagCraft) and dist\diagcraft-<ver>-win64-portable.zip.

.DESCRIPTION
  1. cargo build --release of diagcraft and diagcraft-cli (unless -SkipBuild).
  2. Stages dist\stage\diagcraft: both executables, libs\ (without libs\_src, the generator
     sources), scripts\, docs\manual\ (built with docs\manual\build_manual.py, which needs
     python-markdown), README.md and the licence files.
  3. Zips the stage (unless -NoZip).
  4. Compiles packaging\windows\diagcraft.iss with ISCC (unless -NoInstaller).

  <ver> is the workspace version in the top-level Cargo.toml.

.EXAMPLE
  powershell -ExecutionPolicy Bypass -File packaging\windows\package.ps1
#>
param(
    [switch]$SkipBuild,
    [switch]$NoInstaller,
    [switch]$NoZip,
    [string]$Iscc
)

$ErrorActionPreference = 'Stop'
$root = Resolve-Path (Join-Path $PSScriptRoot '..\..')
$dist = Join-Path $root 'dist'
$stage = Join-Path $dist 'stage\diagcraft'

function Step($msg) { Write-Host "==> $msg" -ForegroundColor Cyan }

$manifest = Get-Content (Join-Path $root 'Cargo.toml') -Raw
if ($manifest -notmatch '(?ms)^\[workspace\.package\].*?^version\s*=\s*"([^"]+)"') {
    throw 'no [workspace.package] version in Cargo.toml'
}
$version = $Matches[1]
Step "DiagCraft $version"

if (-not $SkipBuild) {
    Step 'cargo build --release'
    & cargo build --release --locked -p diagcraft -p diagcraft-cli --manifest-path (Join-Path $root 'Cargo.toml')
    if ($LASTEXITCODE -ne 0) { throw "cargo build failed ($LASTEXITCODE)" }
}

Step "staging $stage"
if (Test-Path $stage) { Remove-Item -Recurse -Force $stage }
New-Item -ItemType Directory -Force $stage | Out-Null
$release = Join-Path $root 'target\release'
foreach ($exe in 'diagcraft.exe', 'diagcraft-cli.exe') {
    Copy-Item (Join-Path $release $exe) $stage
}
Copy-Item -Recurse (Join-Path $root 'libs') (Join-Path $stage 'libs')
Remove-Item -Recurse -Force (Join-Path $stage 'libs\_src')
Copy-Item -Recurse (Join-Path $root 'scripts') (Join-Path $stage 'scripts')
Step 'user manual'
$manual = Join-Path $root 'docs\manual'
& python (Join-Path $manual 'build_manual.py')
if ($LASTEXITCODE -ne 0) { throw "the manual did not build ($LASTEXITCODE)" }
$docs = Join-Path $stage 'docs\manual'
New-Item -ItemType Directory -Force $docs | Out-Null
Copy-Item (Join-Path $manual '*.md'), (Join-Path $manual 'DiagCraft-User-Manual.html') $docs
foreach ($file in 'README.md', 'LICENSE-MIT', 'LICENSE-APACHE') {
    Copy-Item (Join-Path $root $file) $stage
}

Step 'smoke test: diagcraft-cli ldlib validate'
& (Join-Path $stage 'diagcraft-cli.exe') ldlib validate (Join-Path $stage 'libs') | Out-Null
if ($LASTEXITCODE -ne 0) { throw "the staged libraries do not validate ($LASTEXITCODE)" }

if (-not $NoZip) {
    $zip = Join-Path $dist "diagcraft-$version-win64-portable.zip"
    Step "zip $zip"
    if (Test-Path $zip) { Remove-Item -Force $zip }
    Compress-Archive -Path (Join-Path $stage '*') -DestinationPath $zip
}

if (-not $NoInstaller) {
    if (-not $Iscc) {
        $Iscc = @(
            (Get-Command ISCC.exe -ErrorAction SilentlyContinue | ForEach-Object Source),
            (Join-Path $env:ProgramFiles 'Inno Setup 7\ISCC.exe'),
            (Join-Path $env:LOCALAPPDATA 'Programs\Inno Setup 6\ISCC.exe'),
            (Join-Path ${env:ProgramFiles(x86)} 'Inno Setup 6\ISCC.exe'),
            (Join-Path $env:ProgramFiles 'Inno Setup 6\ISCC.exe')
        ) | Where-Object { $_ -and (Test-Path $_) } | Select-Object -First 1
    }
    if (-not $Iscc) {
        throw 'Inno Setup (ISCC.exe) not found: winget install JRSoftware.InnoSetup, or pass -Iscc'
    }
    Step "installer ($Iscc)"
    & $Iscc "/DAppVersion=$version" "/DStageDir=$stage" "/DOutputDir=$dist" (Join-Path $PSScriptRoot 'diagcraft.iss')
    if ($LASTEXITCODE -ne 0) { throw "ISCC failed ($LASTEXITCODE)" }
}

Step 'done'
Get-ChildItem $dist -File | Format-Table Name, Length
