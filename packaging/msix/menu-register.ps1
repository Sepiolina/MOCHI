# Register or remove MOCHI's Windows 11 menu package for the current user. Installed next
# to the app and run by packaging/nsis/hooks.nsh (the installer itself is per user):
#
#   menu-register.ps1 -Action Register     (after install or update, Windows 11 only)
#   menu-register.ps1 -Action Unregister   (before uninstall, not on update)
#
# The package is self-signed (owner choice 2026-12-17). Windows accepts it only if its
# certificate is in the MACHINE's Trusted People store (the user's store is not enough:
# Add-AppxPackage then fails with 0x800B0109), and writing there needs administrator
# rights. So Register asks Windows for elevation once, only to add that one public
# certificate (mochi-menu.cer), and only if it is not trusted yet; then it registers
# mochi-menu.msix for this user with this folder as its external location. Declining the
# prompt leaves MOCHI's entries under "Show more options".
# Unregister removes the package and asks once more to remove that certificate (by
# thumbprint), nothing else; declining leaves the certificate.
# Every failure is reported and the script exits non-zero; the installer logs it and goes
# on, so MOCHI is still installed.
param([Parameter(Mandatory = $true)][ValidateSet("Register", "Unregister", "TrustMachine", "UntrustMachine")][string]$Action)
$ErrorActionPreference = "Stop"
# Windows PowerShell's own module path: a caller such as PowerShell 7 passes its own, and
# then the Appx module (Add-AppxPackage) may not load.
$env:PSModulePath = [Environment]::GetEnvironmentVariable("PSModulePath", "Machine")

$dir = $PSScriptRoot
$msix = Join-Path $dir "mochi-menu.msix"
$cer = Join-Path $dir "mochi-menu.cer"
$name = "MOCHI.ExplorerMenu"

# The machine's Trusted People store through .NET, not the Cert: drive: that drive comes
# from a module that does not load when the caller's PSModulePath points elsewhere (found
# in CI: "A drive with the name 'Cert' does not exist").
Add-Type -AssemblyName System.Security
function Get-Cert { [System.Security.Cryptography.X509Certificates.X509Certificate2]::new($cer) }
function Open-Store($mode) {
  $s = [System.Security.Cryptography.X509Certificates.X509Store]::new(
    [System.Security.Cryptography.X509Certificates.StoreName]::TrustedPeople,
    [System.Security.Cryptography.X509Certificates.StoreLocation]::LocalMachine)
  $s.Open($mode)
  return $s
}
function Test-Trusted {
  $s = Open-Store ([System.Security.Cryptography.X509Certificates.OpenFlags]::ReadOnly)
  try { return $s.Certificates.Find([System.Security.Cryptography.X509Certificates.X509FindType]::FindByThumbprint, (Get-Cert).Thumbprint, $false).Count -gt 0 }
  finally { $s.Close() }
}
function Test-Elevated {
  ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole(
    [Security.Principal.WindowsBuiltInRole]::Administrator)
}
# Run this script again, elevated, with ACTION (the UAC prompt names Windows PowerShell).
function Invoke-Elevated($action) {
  if (Test-Elevated) { & $PSCommandPath -Action $action; return }
  $ps = Join-Path $env:SystemRoot "System32\WindowsPowerShell\v1.0\powershell.exe"
  $p = Start-Process -FilePath $ps -Verb RunAs -Wait -PassThru -WindowStyle Hidden -ArgumentList @(
    "-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-File", "`"$PSCommandPath`"", "-Action", $action)
  if ($p.ExitCode -ne 0) { throw "$action exited with $($p.ExitCode)" }
}

# What happened, for support and for the CI smoke check (the installer runs this hidden).
$log = Join-Path ([System.IO.Path]::GetTempPath()) "mochi-menu-register.log"
function Log($m) { $line = "$(Get-Date -Format o) [$Action] $m"; Write-Host $line; Add-Content -Path $log -Value $line -ErrorAction SilentlyContinue }
Log "start (64-bit process: $([Environment]::Is64BitProcess), elevated: $(Test-Elevated))"

try {
  switch ($Action) {
    "TrustMachine" {
      $s = Open-Store ([System.Security.Cryptography.X509Certificates.OpenFlags]::ReadWrite)
      try { $s.Add((Get-Cert)) } finally { $s.Close() }
      Log "trusted $((Get-Cert).Thumbprint)"
    }
    "UntrustMachine" {
      $s = Open-Store ([System.Security.Cryptography.X509Certificates.OpenFlags]::ReadWrite)
      try { $s.Remove((Get-Cert)) } finally { $s.Close() }
      Log "untrusted $((Get-Cert).Thumbprint)"
    }
    "Register" {
      if (-not (Test-Path $msix) -or -not (Test-Path $cer)) { Log "No menu package here."; exit 0 }
      if ([Environment]::OSVersion.Version.Build -lt 22000) { Log "Not Windows 11: the classic menu only."; exit 0 }
      if (-not (Test-Trusted)) { Invoke-Elevated "TrustMachine" }
      if (-not (Test-Trusted)) { throw "the certificate is not trusted (the administrator prompt was declined?)" }
      # A newer MOCHI replaces the package; a reinstall of the same version refreshes it.
      Add-AppxPackage -Path $msix -ExternalLocation $dir -ForceUpdateFromAnyVersion -ForceApplicationShutdown
      Log "Registered $name."
    }
    "Unregister" {
      Get-AppxPackage -Name $name | Remove-AppxPackage
      if ((Test-Path $cer) -and (Test-Trusted)) { Invoke-Elevated "UntrustMachine" }
      Log "Removed $name."
    }
  }
} catch {
  Log "failed: $_"
  exit 1
}
