<#
.SYNOPSIS
    Install the Store package that `build-store.ps1 -Test -NoBundle` just made, start Makhon
    from it the way the Start menu does, open the settings window, and remove it again. CI
    only: it trusts a test certificate machine-wide and takes over the mouse wheel.
    A screenshot of the settings window goes to target\smoke.
#>
param([ValidateSet('x64', 'arm64')][string]$Arch = 'x64')

$ErrorActionPreference = 'Stop'
if (-not $env:CI) { throw 'This installs a test certificate and a package, so it only runs in CI.' }

$root = Split-Path $PSScriptRoot
$shots = Join-Path $root 'target\smoke'
New-Item -ItemType Directory -Force $shots | Out-Null
$version = (Select-String -Path (Join-Path $root 'Cargo.toml') -Pattern '^version\s*=\s*"([^"]+)"').Matches[0].Groups[1].Value
$msix = Join-Path $root "dist\Makhon-$version-test-$Arch.msix"

Add-Type @'
using System; using System.Runtime.InteropServices;
public static class Native {
    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    public static extern IntPtr FindWindowW(string cls, string title);
    [DllImport("user32.dll")] public static extern bool PostMessageW(IntPtr window, uint msg, IntPtr w, IntPtr l);
    public struct Rect { public int Left, Top, Right, Bottom; }
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr window, out Rect rect);
    [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr window, IntPtr hdc, uint flags);
}
'@
Add-Type -AssemblyName System.Drawing

function Step($text) { Write-Host "`n== $text" }
function Wait-Until($what, $seconds, [scriptblock]$test) {
    $end = (Get-Date).AddSeconds($seconds)
    while (-not (& $test)) {
        if ((Get-Date) -gt $end) { throw "Timed out after $seconds s: $what" }
        Start-Sleep -Milliseconds 200
    }
}
function Get-Engine { [Native]::FindWindowW('Makhon.Core', [NullString]::Value) }
function Save-Window($window, $name) {
    try {
        $r = [Native+Rect]::new()
        if (-not [Native]::GetWindowRect($window, [ref]$r)) { throw 'no window rectangle' }
        $bmp = [Drawing.Bitmap]::new($r.Right - $r.Left, $r.Bottom - $r.Top)
        $g = [Drawing.Graphics]::FromImage($bmp)
        $hdc = $g.GetHdc()
        $ok = [Native]::PrintWindow($window, $hdc, 2) # 2 = PW_RENDERFULLCONTENT
        $g.ReleaseHdc($hdc)
        if (-not $ok) { throw 'PrintWindow failed' }
        $bmp.Save((Join-Path $shots "store-$Arch-$name.png"))
    } catch { Write-Host "No screenshot of ${name}: $_" }
}

Step 'Trusting the test certificate'
Import-Certificate -FilePath (Join-Path $root 'dist\MakhonLocalTest.cer') -CertStoreLocation Cert:\LocalMachine\TrustedPeople | Out-Null

Step 'Installing the package and the Windows App SDK runtime it needs'
$runtimeVersion = ([xml](Get-Content (Join-Path $root 'settings\Makhon.Settings.csproj'))).Project.ItemGroup.PackageReference |
    Where-Object Include -eq 'Microsoft.WindowsAppSDK' | Select-Object -ExpandProperty Version
$runtime = Join-Path $env:USERPROFILE ".nuget\packages\microsoft.windowsappsdk.runtime\$runtimeVersion\tools\MSIX\win10-$Arch\Microsoft.WindowsAppRuntime.2.msix"
if (-not (Test-Path $runtime)) { throw "Runtime package not found: $runtime" }
Add-AppxPackage -Path $msix -DependencyPath $runtime -ForceApplicationShutdown
$package = Get-AppxPackage Makhon.LocalTest
if (-not $package) { throw 'The package did not install.' }
Write-Host "$($package.PackageFullName) in $($package.InstallLocation)"

Step 'Starting Makhon from the Start menu entry'
# A first run (no settings yet), so the engine opens the settings window as well.
Start-Process explorer.exe "shell:AppsFolder\$($package.PackageFamilyName)!Makhon"
Wait-Until 'the engine to start' 30 { (Get-Engine) -ne [IntPtr]::Zero }
$engine = Get-Process makhon | Select-Object -First 1
if ($engine.Path -notlike "$($package.InstallLocation)*") { throw "The engine runs from $($engine.Path), not the package." }

Step 'Waiting for the settings window'
$settings = $null
Wait-Until 'the settings window to open' 60 {
    $script:settings = Get-Process Makhon.Settings -ErrorAction SilentlyContinue | Where-Object MainWindowHandle -ne 0 | Select-Object -First 1
    $null -ne $script:settings
}
Start-Sleep 3
$settings.Refresh()
if ($settings.HasExited) { throw "The settings window closed with exit code $($settings.ExitCode)" }
if (-not $settings.Responding) { throw 'The settings window is not responding' }
Save-Window $settings.MainWindowHandle 'first-run'
$settings.CloseMainWindow() | Out-Null
if (-not $settings.WaitForExit(15000)) { throw 'The settings window did not close' }

Step 'Quitting the engine'
[Native]::PostMessageW((Get-Engine), 0x8000 + 0x102, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null # WM_APP + 0x102: quit
Wait-Until 'the engine to quit' 15 { (Get-Engine) -eq [IntPtr]::Zero }

Step 'Removing the package'
Remove-AppxPackage $package.PackageFullName
if (Get-AppxPackage Makhon.LocalTest) { throw 'The package is still installed.' }

Step 'All good'
