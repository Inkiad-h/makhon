<#
.SYNOPSIS
    Build Makhon's Microsoft Store package: dist\Makhon-<version>.msixbundle (x64 + ARM64),
    the file you upload to Partner Center. The Store signs it, so no certificate is needed.

.DESCRIPTION
    Needs the same tools as build.ps1 (Rust, the .NET 10 SDK, the Visual Studio C++ build
    tools, and for ARM64 the "MSVC ARM64/ARM64EC build tools") plus the Windows SDK
    (makeappx.exe, and signtool.exe for -Test).

    The package identity comes from store\Package.appxmanifest. Fill in the three values
    Partner Center gives you (Product identity page) before the first real build.

    -Test        a stand-in identity, signed with a self-signed certificate, so the package
                 can be installed and tried on this PC (or in CI) before uploading.
    -NoBundle    stop at one dist\Makhon-<version>-<arch>.msix per architecture (CI builds
                 each architecture on its own machine).
    -BundleOnly  build nothing: bundle the dist\Makhon-<version>-<arch>.msix files that are
                 already there.

.EXAMPLE
    powershell -ExecutionPolicy Bypass -File build-store.ps1
    powershell -ExecutionPolicy Bypass -File build-store.ps1 -Test -Arch x64
#>
param(
    [switch]$Test,
    [switch]$NoBundle,
    [switch]$BundleOnly,
    [ValidateSet('x64', 'arm64')][string[]]$Arch = @('x64', 'arm64')
)

$ErrorActionPreference = 'Stop'
$root = $PSScriptRoot
$dist = Join-Path $root 'dist'
$work = Join-Path $root 'target\store'
$testPublisher = 'CN=Makhon Local Test'

function Step($text) { Write-Host "`n== $text" -ForegroundColor Yellow }
function Need($ok, $what) { if (-not $ok) { throw $what } }

$kits = Join-Path ${env:ProgramFiles(x86)} 'Windows Kits\10\bin'
function Find-SdkTool($name) {
    $hit = Get-ChildItem $kits -Directory -Filter '10.*' -ErrorAction SilentlyContinue |
        Sort-Object { [version]$_.Name } -Descending |
        ForEach-Object { Join-Path $_.FullName "x64\$name" } |
        Where-Object { Test-Path $_ } | Select-Object -First 1
    Need $hit "$name is missing: install the Windows SDK (winget install Microsoft.WindowsSDK.10.0.26100)"
    return $hit
}

# Sign with a self-signed certificate whose subject matches the -Test publisher.
function Set-TestSignature($file) {
    $signtool = Find-SdkTool 'signtool.exe'
    $cert = Get-ChildItem Cert:\CurrentUser\My | Where-Object { $_.Subject -eq $testPublisher } | Select-Object -First 1
    if (-not $cert) {
        $cert = New-SelfSignedCertificate -Type CodeSigningCert -Subject $testPublisher `
            -CertStoreLocation Cert:\CurrentUser\My -KeyUsage DigitalSignature `
            -TextExtension @('2.5.29.37={text}1.3.6.1.5.5.7.3.3', '2.5.29.19={text}')
    }
    Export-Certificate -Cert $cert -FilePath (Join-Path $dist 'MakhonLocalTest.cer') | Out-Null
    & $signtool sign /q /fd SHA256 /sha1 $cert.Thumbprint $file
    Need ($LASTEXITCODE -eq 0) "signtool failed on $file"
}

$version = (Select-String -Path (Join-Path $root 'Cargo.toml') -Pattern '^version\s*=\s*"([^"]+)"').Matches[0].Groups[1].Value
# The Store wants four parts with the last one 0.
$packageVersion = "$version.0"
$name = if ($Test) { "Makhon-$version-test" } else { "Makhon-$version" }
New-Item -ItemType Directory -Force $dist | Out-Null

if (-not $BundleOnly) {
    $dotnet = (Get-Command dotnet -ErrorAction SilentlyContinue).Source
    if (-not $dotnet) { $dotnet = Join-Path $env:ProgramFiles 'dotnet\dotnet.exe' }
    Need (Test-Path $dotnet) 'The .NET 10 SDK is missing: winget install Microsoft.DotNet.SDK.10'
    Need (Get-Command cargo -ErrorAction SilentlyContinue) 'Rust is missing: https://rustup.rs'
    # Native AOT finds the MSVC linker through vswhere.exe, which the VS installer doesn't put on PATH.
    $vsInstaller = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio\Installer'
    if (Test-Path (Join-Path $vsInstaller 'vswhere.exe')) { $env:PATH = "$vsInstaller;$env:PATH" }

    # The manifest, with the version (and for -Test, the stand-in identity).
    if (Test-Path $work) { Remove-Item $work -Recurse -Force }
    New-Item -ItemType Directory -Force $work | Out-Null
    $manifest = Get-Content (Join-Path $root 'store\Package.appxmanifest') -Raw
    $manifest = $manifest.Replace('Version="0.0.0.0"', "Version=""$packageVersion""")
    if ($Test) {
        $manifest = $manifest -replace '(<Identity\s+Name=")[^"]*(")', '${1}Makhon.LocalTest${2}'
        $manifest = $manifest -replace '(\s+Publisher=")[^"]*(")', "`${1}$testPublisher`${2}"
        $manifest = $manifest -replace '<PublisherDisplayName>[^<]*</PublisherDisplayName>', '<PublisherDisplayName>Makhon local test</PublisherDisplayName>'
    }
    Need ($manifest -notmatch 'FROM-PARTNER-CENTER') @'
store\Package.appxmanifest still has the placeholder identity. Reserve the name in Partner Center,
copy Name, Publisher and PublisherDisplayName from Product identity into it, and build again.
(Or run with -Test to build a package for trying on this PC.)
'@
    $manifestPath = Join-Path $work 'Package.appxmanifest'
    Set-Content $manifestPath $manifest -Encoding utf8

    foreach ($a in $Arch) {
        if ($a -eq 'arm64') {
            $cargoTarget = @('--target', 'aarch64-pc-windows-msvc')
            $coreExe = Join-Path $root 'target\aarch64-pc-windows-msvc\release\makhon.exe'
            $platform = 'ARM64'
        } else {
            $cargoTarget = @()
            $coreExe = Join-Path $root 'target\release\makhon.exe'
            $platform = 'x64'
        }

        Step "Building the engine ($a)"
        cargo build --release -p makhon-core @cargoTarget
        Need ($LASTEXITCODE -eq 0) 'Engine build failed.'

        Step "Packing the settings app and the engine ($a)"
        $out = Join-Path $work $a
        # Own output folders, so the Store build never mixes with build.ps1's unpackaged one.
        & $dotnet publish (Join-Path $root 'settings\Makhon.Settings.csproj') -c Release -nologo -v q `
            "-p:Platform=$platform" `
            '-p:MakhonStore=true' `
            "-p:MakhonStoreManifest=$manifestPath" `
            "-p:MakhonCoreExe=$coreExe" `
            "-p:OutputPath=$out\bin\" `
            "-p:IntermediateOutputPath=$out\obj\" `
            "-p:AppxPackageDir=$out\package\" `
            -o "$out\publish"
        Need ($LASTEXITCODE -eq 0) "Store package build failed ($a)."

        # The tooling also drops the runtime it depends on into a Dependencies folder; skip those.
        $msix = Get-ChildItem "$out\package" -Recurse -Filter *.msix |
            Where-Object { $_.FullName -notmatch '\\Dependencies\\' } | Select-Object -First 1
        Need $msix "No .msix came out of the $a build."
        $target = Join-Path $dist "$name-$a.msix"
        Copy-Item $msix.FullName $target -Force
        if ($NoBundle -and $Test) { Set-TestSignature $target }
    }
}

$results = @()
if ($NoBundle) {
    $results = $Arch | ForEach-Object { Join-Path $dist "$name-$_.msix" }
} else {
    Step 'Bundling'
    $makeappx = Find-SdkTool 'makeappx.exe'
    $packages = Join-Path $work 'bundle'
    if (Test-Path $packages) { Remove-Item $packages -Recurse -Force }
    New-Item -ItemType Directory -Force $packages | Out-Null
    # Just built: only those architectures. -BundleOnly: whatever is there.
    $want = if ($BundleOnly) { 'x64', 'arm64' } else { $Arch }
    $found = $want | ForEach-Object { Join-Path $dist "$name-$_.msix" } | Where-Object { Test-Path $_ } | Get-Item
    Need $found "No $name-<arch>.msix files in $dist to bundle."
    $found | Copy-Item -Destination $packages
    $bundle = Join-Path $dist "$name.msixbundle"
    if (Test-Path $bundle) { Remove-Item $bundle -Force }
    & $makeappx bundle /o /d $packages /bv $packageVersion /p $bundle | Out-Null
    Need ($LASTEXITCODE -eq 0) 'makeappx bundle failed.'
    if ($Test) { Set-TestSignature $bundle }
    Write-Host "Bundled: $($found.Name -join ', ')"
    $results = @($bundle)
}

Step 'Done'
foreach ($r in $results) { Write-Host ("{0}  ({1:N1} MB)" -f $r, ((Get-Item $r).Length / 1MB)) }
if ($Test) {
    Write-Host @"

To install it on this PC:
  1. Quit the installed Makhon (tray icon > Quit), so the two don't fight over the wheel.
  2. Once, in an admin PowerShell, trust the test certificate:
       Import-Certificate -FilePath "$dist\MakhonLocalTest.cer" -CertStoreLocation Cert:\LocalMachine\TrustedPeople
  3. Add-AppxPackage "$($results[0])"
Remove it again with: Get-AppxPackage Makhon.LocalTest | Remove-AppxPackage
"@
} else {
    Write-Host 'Upload it in Partner Center: Makhon > Packages.'
}
