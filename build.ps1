<#
.SYNOPSIS
    Build Makhon into dist\Makhon (ready to run), dist\Makhon-<version>-x64.zip, and
    dist\Makhon-<version>-Setup.exe (the installer; needs Inno Setup 6).

    With -Arch arm64: dist\arm64\Makhon, dist\Makhon-<version>-arm64.zip and
    dist\Makhon-<version>-arm64-Setup.exe.

.DESCRIPTION
    dist\Makhon\makhon.exe            the engine (Rust): run this one
    dist\Makhon\settings\             the settings window (C# WinUI 3, Native AOT, self-contained)

    Needs: Rust (stable MSVC), the .NET 10 SDK, and the Visual Studio C++ build tools
    (Native AOT links with the MSVC linker). For -Arch arm64 also the "MSVC ARM64/ARM64EC
    build tools" component. The engine tests only run when this PC can run that build.

.EXAMPLE
    powershell -ExecutionPolicy Bypass -File build.ps1
    powershell -ExecutionPolicy Bypass -File build.ps1 -SkipTests
    powershell -ExecutionPolicy Bypass -File build.ps1 -Arch arm64
#>
param(
    [switch]$SkipTests,
    [ValidateSet('x64', 'arm64')][string]$Arch = 'x64'
)

$ErrorActionPreference = 'Stop'
$root = $PSScriptRoot
$dist = Join-Path $root 'dist'
if ($Arch -eq 'arm64') {
    $out = Join-Path $dist 'arm64\Makhon'
    $publish = Join-Path $root 'target\settings-publish-arm64'
    $cargoTarget = @('--target', 'aarch64-pc-windows-msvc')
    $release = Join-Path $root 'target\aarch64-pc-windows-msvc\release'
    $platform = 'ARM64'
    $suffix = '-arm64'
} else {
    $out = Join-Path $dist 'Makhon'
    $publish = Join-Path $root 'target\settings-publish'
    $cargoTarget = @()
    $release = Join-Path $root 'target\release'
    $platform = 'x64'
    $suffix = ''
}
# ARM64 Windows runs both builds; x64 Windows can't run the ARM64 one.
$onArm = 'ARM64' -in $env:PROCESSOR_ARCHITECTURE, $env:PROCESSOR_ARCHITEW6432
$canRun = $Arch -eq 'x64' -or $onArm

function Step($text) { Write-Host "`n== $text" -ForegroundColor Yellow }
function Need($ok, $what) { if (-not $ok) { throw $what } }

# Tools. A fresh install may not be on PATH in an already-open terminal, so look in the usual places.
$dotnet = (Get-Command dotnet -ErrorAction SilentlyContinue).Source
if (-not $dotnet) { $dotnet = Join-Path $env:ProgramFiles 'dotnet\dotnet.exe' }
Need (Test-Path $dotnet) 'The .NET 10 SDK is missing: winget install Microsoft.DotNet.SDK.10'
Need (Get-Command cargo -ErrorAction SilentlyContinue) 'Rust is missing: https://rustup.rs'
# Native AOT finds the MSVC linker through vswhere.exe, which the VS installer doesn't put on PATH.
$installer = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio\Installer'
if (Test-Path (Join-Path $installer 'vswhere.exe')) { $env:PATH = "$installer;$env:PATH" }

$version = (Select-String -Path (Join-Path $root 'Cargo.toml') -Pattern '^version\s*=\s*"([^"]+)"').Matches[0].Groups[1].Value

if (-not $SkipTests -and -not $canRun) {
    Write-Host 'Skipping the engine tests: this PC cannot run ARM64 programs.' -ForegroundColor DarkYellow
} elseif (-not $SkipTests) {
    Step 'Testing the engine'
    cargo test --workspace --release -q @cargoTarget
    Need ($LASTEXITCODE -eq 0) 'Engine tests failed.'
}

Step "Building the engine ($Arch)"
cargo build --release -p makhon-core @cargoTarget
Need ($LASTEXITCODE -eq 0) 'Engine build failed.'

Step 'Publishing the settings window (Native AOT)'
if (Test-Path $publish) { Remove-Item $publish -Recurse -Force }
& $dotnet publish (Join-Path $root 'settings\Makhon.Settings.csproj') -c Release "-p:Platform=$platform" -o $publish -nologo -v q
Need ($LASTEXITCODE -eq 0) 'Settings publish failed.'

Step "Assembling $out"
if (Test-Path $out) { Remove-Item $out -Recurse -Force }
New-Item -ItemType Directory -Force (Join-Path $out 'settings') | Out-Null
Copy-Item (Join-Path $release 'makhon.exe') $out
# Left out of the package:
#  - debug symbols (target\settings-publish keeps the .pdb for crash dumps);
#  - the Windows App SDK's machine-learning runtime (~41 MB). The self-contained runtime copies
#    it in regardless of what the app references, and it loads only if an app calls the
#    Windows ML APIs, which Makhon never does.
$leaveOut = '*.pdb', 'onnxruntime.dll', 'DirectML.dll', 'Microsoft.Windows.AI.MachineLearning.dll'
Get-ChildItem $publish -Exclude $leaveOut | Copy-Item -Destination (Join-Path $out 'settings') -Recurse
foreach ($doc in 'README.md', 'LICENSE', 'THIRD-PARTY-NOTICES.md', 'CHANGELOG.md') {
    $path = Join-Path $root $doc
    if (Test-Path $path) { Copy-Item $path $out }
}

$zip = Join-Path $dist "Makhon-$version-$Arch.zip"
if (Test-Path $zip) { Remove-Item $zip -Force }
Compress-Archive -Path $out -DestinationPath $zip -CompressionLevel Optimal

Step 'Building the installer'
$iscc = @(
    (Get-Command iscc -ErrorAction SilentlyContinue).Source,
    (Join-Path $env:LOCALAPPDATA 'Programs\Inno Setup 6\ISCC.exe'),
    (Join-Path ${env:ProgramFiles(x86)} 'Inno Setup 6\ISCC.exe'),
    (Join-Path $env:ProgramFiles 'Inno Setup 6\ISCC.exe')
) | Where-Object { $_ -and (Test-Path $_) } | Select-Object -First 1
$setup = Join-Path $dist "Makhon-$version$suffix-Setup.exe"
if ($iscc) {
    & $iscc /Q "/DAppVersion=$version" "/DArch=$Arch" "/DSourceDir=$out" "/DOutputDir=$dist" (Join-Path $root 'installer\makhon.iss')
    Need ($LASTEXITCODE -eq 0) 'Installer build failed.'
} else {
    Write-Host 'Inno Setup not found, so no installer: winget install JRSoftware.InnoSetup' -ForegroundColor DarkYellow
}

$size = (Get-ChildItem $out -Recurse -File | Measure-Object Length -Sum).Sum / 1MB
Step 'Done'
Write-Host ("{0}  ({1:N1} MB)" -f $out, $size)
Write-Host ("{0}  ({1:N1} MB)" -f $zip, ((Get-Item $zip).Length / 1MB))
if (Test-Path $setup) { Write-Host ("{0}  ({1:N1} MB)" -f $setup, ((Get-Item $setup).Length / 1MB)) }
if ($canRun) { Write-Host "Run $out\makhon.exe to start." }
