<#
.SYNOPSIS
    Makes makhon-update.txt, the signed file a release needs before Makhon will update itself
    to it. The release workflow runs this; core/src/update.rs reads the result.

.DESCRIPTION
    The file is an ECDSA P-256 signature in hex on the first line, then JSON with the version
    and the size and SHA-256 of both installers.

    -NewKey makes a key pair: the private key goes to the file you name (keep it secret, keep
    a backup), the public key is printed and belongs in core\update-key.txt. Copies of Makhon
    that are already installed only trust the key they were built with, so a lost or changed
    key means everyone has to install the next version by hand.

.EXAMPLE
    powershell -File tools\sign-update.ps1 -NewKey C:\somewhere\safe\makhon-update-key.txt
    powershell -File tools\sign-update.ps1 -Version 0.1.2 -Folder dist -KeyFile C:\somewhere\safe\makhon-update-key.txt

    In CI the private key comes from the MAKHON_UPDATE_KEY environment variable instead.
#>
param(
    [string]$NewKey,
    [string]$Version,
    [string]$Folder,
    [string]$KeyFile,
    # The public key the result must match.
    [string]$PublicKeyFile = (Join-Path (Split-Path $PSScriptRoot) 'core\update-key.txt')
)

$ErrorActionPreference = 'Stop'
# Windows PowerShell has it loaded under another name than PowerShell 7.
Add-Type -AssemblyName System.Core -ErrorAction SilentlyContinue
$private = [Security.Cryptography.CngKeyBlobFormat]::Pkcs8PrivateBlob
$public = [Security.Cryptography.CngKeyBlobFormat]::EccPublicBlob

function ConvertTo-Hex([byte[]]$bytes) { -join ($bytes | ForEach-Object { $_.ToString('x2') }) }
# The blob is 8 bytes of header, then X and Y.
function Get-PublicHex($key) { ConvertTo-Hex ($key.Export($public)[8..71]) }

if ($NewKey) {
    if (Test-Path $NewKey) { throw "$NewKey exists already. Not replacing a key." }
    # No name: the key exists only in the file, not in the Windows key store.
    $options = New-Object Security.Cryptography.CngKeyCreationParameters
    $options.ExportPolicy = [Security.Cryptography.CngExportPolicies]::AllowPlaintextExport
    $key = [Security.Cryptography.CngKey]::Create([Security.Cryptography.CngAlgorithm]::ECDsaP256, [NullString]::Value, $options)
    [IO.File]::WriteAllText($NewKey, [Convert]::ToBase64String($key.Export($private)))
    return Get-PublicHex $key
}

$secret = if ($KeyFile) { [IO.File]::ReadAllText($KeyFile) } else { $env:MAKHON_UPDATE_KEY }
if (-not $secret) {
    throw 'No signing key. In CI, add the private key as the repository secret MAKHON_UPDATE_KEY (see CONTRIBUTING.md).'
}
$key = [Security.Cryptography.CngKey]::Import([Convert]::FromBase64String($secret.Trim()), $private)
$expected = [IO.File]::ReadAllText($PublicKeyFile).Trim()
if ((Get-PublicHex $key) -ne $expected) {
    throw "The signing key doesn't belong to $PublicKeyFile, so no copy of Makhon would accept this update."
}

function Get-Installer($name) {
    $file = Get-Item (Join-Path $Folder $name)
    [ordered]@{ name = $name; size = $file.Length; sha256 = (Get-FileHash $file.FullName -Algorithm SHA256).Hash.ToLower() }
}
$json = [ordered]@{
    app     = 'makhon'
    version = $Version
    x64     = Get-Installer "Makhon-$Version-Setup.exe"
    arm64   = Get-Installer "Makhon-$Version-arm64-Setup.exe"
} | ConvertTo-Json -Compress

$signer = New-Object Security.Cryptography.ECDsaCng $key
$signer.HashAlgorithm = [Security.Cryptography.CngAlgorithm]::Sha256
$signature = $signer.SignData([Text.Encoding]::UTF8.GetBytes($json))
$out = Join-Path (Resolve-Path $Folder) 'makhon-update.txt'
[IO.File]::WriteAllText($out, (ConvertTo-Hex $signature) + "`n" + $json)
Write-Host "Signed $out for $Version"
