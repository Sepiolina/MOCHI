# Build and sign MOCHI's sparse package for the Windows 11 Explorer menu (owner decision
# 2026-12-17, O10 amendment; AppxManifest.xml.in says what it registers).
#
#   build-menu-package.ps1 -Version 0.9.25 -OutDir target\packaging\menu
#
# Signing (owner choice 2026-12-17: a self-signed certificate, trusted per user by the
# installer; new-menu-certificate.ps1 makes it once):
#   MOCHI_MENU_CERT_PFX           the certificate with its private key, base64 (a secret)
#   MOCHI_MENU_CERT_PASSWORD      its password (a secret)
# Without them nothing is built and the script exits 0: the installer then has no package
# and MOCHI stays under "Show more options", as before. -Require makes that an error
# (the release workflow).
#
# Writes OutDir\mochi-menu.msix (signed) and OutDir\mochi-menu.cer (the public certificate,
# which the installer adds to the user's Trusted People so that Windows accepts the
# package). The private key never leaves this process's temporary folder.
param(
  [Parameter(Mandatory = $true)][string]$Version,
  [Parameter(Mandatory = $true)][string]$OutDir,
  [switch]$Require
)
$ErrorActionPreference = "Stop"

if (-not $env:MOCHI_MENU_CERT_PFX -or -not $env:MOCHI_MENU_CERT_PASSWORD) {
  if ($Require) { throw "MOCHI_MENU_CERT_PFX and MOCHI_MENU_CERT_PASSWORD are not set (docs/dev/packaging.md, Windows 11 menu)" }
  Write-Host "No menu certificate: the Windows 11 menu package is not built."
  exit 0
}

# Package versions are four numbers; the app's is three (any pre-release suffix dropped).
if ($Version -notmatch '^(\d+)\.(\d+)\.(\d+)') { throw "version '$Version' is not MAJOR.MINOR.PATCH" }
$pkgVersion = "$($Matches[1]).$($Matches[2]).$($Matches[3]).0"

# The Windows SDK tools (present on GitHub's Windows runners and with Visual Studio).
function Find-SdkTool($name) {
  $roots = @("${env:ProgramFiles(x86)}\Windows Kits\10\bin", "$env:ProgramFiles\Windows Kits\10\bin")
  $hit = Get-ChildItem $roots -Recurse -Filter $name -ErrorAction SilentlyContinue |
    Where-Object { $_.FullName -match '\\x64\\' } | Sort-Object FullName -Descending | Select-Object -First 1
  if (-not $hit) { throw "$name not found (install the Windows 10/11 SDK)" }
  return $hit.FullName
}
$makeappx = Find-SdkTool "makeappx.exe"
$signtool = Find-SdkTool "signtool.exe"

$work = Join-Path ([System.IO.Path]::GetTempPath()) ("mochi-menu-" + [guid]::NewGuid())
New-Item -ItemType Directory -Path $work | Out-Null
try {
  $pfx = Join-Path $work "menu.pfx"
  [System.IO.File]::WriteAllBytes($pfx, [Convert]::FromBase64String($env:MOCHI_MENU_CERT_PFX))
  $cert = [System.Security.Cryptography.X509Certificates.X509Certificate2]::new(
    $pfx, $env:MOCHI_MENU_CERT_PASSWORD,
    [System.Security.Cryptography.X509Certificates.X509KeyStorageFlags]::EphemeralKeySet)
  # The manifest's Publisher must be the certificate's subject, exactly.
  $publisher = [System.Security.SecurityElement]::Escape($cert.Subject)

  $stage = Join-Path $work "stage"
  New-Item -ItemType Directory -Path $stage | Out-Null
  Copy-Item -Recurse (Join-Path $PSScriptRoot "Assets") (Join-Path $stage "Assets")
  $manifest = Get-Content -Raw (Join-Path $PSScriptRoot "AppxManifest.xml.in")
  $manifest = $manifest.Replace("@PUBLISHER@", $publisher).Replace("@VERSION@", $pkgVersion.Substring(0, $pkgVersion.Length - 2)).Replace("@APPVERSION@", $Version)
  if ($manifest -match '@[A-Z]+@') { throw "AppxManifest.xml.in has an unfilled placeholder: $($Matches[0])" }
  [System.IO.File]::WriteAllText((Join-Path $stage "AppxManifest.xml"), $manifest, [System.Text.UTF8Encoding]::new($false))

  New-Item -ItemType Directory -Force -Path $OutDir | Out-Null
  $msix = Join-Path $OutDir "mochi-menu.msix"
  # /nv: a sparse package lists files that are not in it (the DLL and the exe live in
  # the install folder), so the file check must be off.
  & $makeappx pack /o /nv /d $stage /p $msix
  if ($LASTEXITCODE -ne 0) { throw "makeappx failed ($LASTEXITCODE)" }
  # A timestamp keeps the signature valid after the certificate expires.
  & $signtool sign /fd SHA256 /f $pfx /p $env:MOCHI_MENU_CERT_PASSWORD /tr http://timestamp.digicert.com /td SHA256 $msix
  if ($LASTEXITCODE -ne 0) { throw "signtool failed ($LASTEXITCODE)" }
  [System.IO.File]::WriteAllBytes((Join-Path $OutDir "mochi-menu.cer"),
    $cert.Export([System.Security.Cryptography.X509Certificates.X509ContentType]::Cert))
  Write-Host "Built $msix (package $pkgVersion, publisher $($cert.Subject))"
} finally {
  Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
}
