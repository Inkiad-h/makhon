<#
.SYNOPSIS
    Install the Makhon that build.ps1 just made, try it out, and uninstall it. CI only: it
    really installs Makhon and takes over the mouse wheel, so it refuses to run elsewhere.
    Screenshots of the settings window go to target\smoke.
#>
param([ValidateSet('x64', 'arm64')][string]$Arch = 'x64')

$ErrorActionPreference = 'Stop'
if (-not $env:CI) { throw 'This installs and uninstalls Makhon, so it only runs in CI.' }

$root = Split-Path $PSScriptRoot
$shots = Join-Path $root 'target\smoke'
$app = Join-Path $env:RUNNER_TEMP 'MakhonInstalled'
$config = Join-Path $env:RUNNER_TEMP 'MakhonConfig'
New-Item -ItemType Directory -Force $shots, $config | Out-Null
$env:MAKHON_CONFIG_DIR = $config
# With a settings file in place it isn't a first run, so the settings window stays closed.
'{ "launchAtLogin": false }' | Set-Content (Join-Path $config 'settings.json') -Encoding ascii

Add-Type @'
using System; using System.Runtime.InteropServices;
public static class Native {
    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    public static extern IntPtr FindWindowW(string cls, string title);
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
        if ((Get-Date) -gt $end) {
            Get-ChildItem $config -File | ForEach-Object { Write-Host "--- $($_.Name)"; Get-Content $_ -TotalCount 60 }
            throw "Timed out after $seconds s: $what"
        }
        Start-Sleep -Milliseconds 200
    }
}
function Test-Engine { [Native]::FindWindowW('Makhon.Core', [NullString]::Value) -ne [IntPtr]::Zero }
function Invoke-Setup($exe, $setupArgs) {
    $p = Start-Process $exe -ArgumentList $setupArgs -PassThru
    if (-not $p.WaitForExit(180000)) { throw "$exe did not finish" }
    if ($p.ExitCode -ne 0) { throw "$exe failed with exit code $($p.ExitCode)" }
}
function Get-Machine($path) {
    $b = [IO.File]::ReadAllBytes($path)
    [BitConverter]::ToUInt16($b, [BitConverter]::ToInt32($b, 0x3C) + 4)
}
# Asks the window to draw itself, so it doesn't matter what covers it: a new Windows image can
# have its first-time setup on top of everything.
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
        $bmp.Save((Join-Path $shots "$Arch-$name.png"))
    } catch { Write-Host "No screenshot of ${name}: $_" }
}

Step 'Installing'
$suffix = if ($Arch -eq 'arm64') { '-arm64' } else { '' }
$version = (Select-String -Path (Join-Path $root 'Cargo.toml') -Pattern '^version\s*=\s*"([^"]+)"').Matches[0].Groups[1].Value
Invoke-Setup (Join-Path $root "dist\Makhon-$version$suffix-Setup.exe") "/VERYSILENT /SUPPRESSMSGBOXES /NORESTART /DIR=`"$app`""

Step "Checking that everything installed is $Arch"
$want = if ($Arch -eq 'arm64') { 0xAA64 } else { 0x8664 }
$binaries = Get-ChildItem $app -Recurse -File -Include *.exe, *.dll | Where-Object Name -ne 'unins000.exe'
$wrong = $binaries | Where-Object { (Get-Machine $_.FullName) -ne $want }
if ($wrong) { throw "Not ${Arch}: $($wrong.Name -join ', ')" }
Write-Host "$($binaries.Count) files ok"

Step 'Starting the engine'
Start-Process (Join-Path $app 'makhon.exe') '--background'
Wait-Until 'the engine to start' 20 { Test-Engine }

foreach ($page in 'scrolling', 'behaviour', 'devices', 'apps', 'settings', 'about') {
    Step "Opening settings: $page"
    $p = Start-Process (Join-Path $app 'settings\Makhon.Settings.exe') "--page $page" -PassThru
    Wait-Until 'the settings window to open' 60 {
        if ($p.HasExited) { throw "The settings window closed with exit code $($p.ExitCode)" }
        $p.Refresh(); $p.MainWindowHandle -ne 0
    }
    Start-Sleep 3
    $p.Refresh()
    if ($p.HasExited) { throw "The settings window closed with exit code $($p.ExitCode)" }
    if (-not $p.Responding) { throw 'The settings window is not responding' }
    Save-Window $p.MainWindowHandle $page
    $p.CloseMainWindow() | Out-Null
    if (-not $p.WaitForExit(15000)) { throw 'The settings window did not close' }
}

Step 'Quitting the engine'
if (-not (Test-Engine)) { throw 'The engine is no longer running' }
Start-Process (Join-Path $app 'makhon.exe') '--quit' -Wait
Wait-Until 'the engine to quit' 15 { -not (Test-Engine) }

Step 'Scrolling for real (tools/probe)'
$target = if ($Arch -eq 'arm64') { @('--target', 'aarch64-pc-windows-msvc') } else { @() }
cargo run --release -q -p makhon-probe @target -- --lenient-timing
if ($LASTEXITCODE -ne 0) { throw 'The probe found problems.' }

Step 'Uninstalling'
Invoke-Setup (Join-Path $app 'unins000.exe') '/VERYSILENT /SUPPRESSMSGBOXES /NORESTART'
Wait-Until 'the files to be removed' 30 { -not (Test-Path (Join-Path $app 'makhon.exe')) }

Step 'All good'
