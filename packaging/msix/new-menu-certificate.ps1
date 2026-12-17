# Make the self-signed certificate that signs MOCHI's Windows 11 menu package (owner
# choice 2026-12-17). Run it ONCE, on Windows, then store the two printed values as the
# repository's Actions secrets MOCHI_MENU_CERT_PFX and MOCHI_MENU_CERT_PASSWORD, and keep
# the .pfx somewhere safe and offline (docs/dev/packaging.md, "Windows 11 menu").
#
#   powershell -ExecutionPolicy Bypass -File packaging\msix\new-menu-certificate.ps1 -OutDir C:\keys
#
# Keep the SAME certificate for every release: the installer trusts the certificate it
# ships, and a new one means every PC's Trusted People gets a second entry (and a new admin prompt). CI uses
# -Throwaway to rehearse with a certificate that is discarded with the runner.
param(
  [Parameter(Mandatory = $true)][string]$OutDir,
  [string]$Subject = "CN=MOCHI Project",
  [int]$Years = 10,
  [switch]$Throwaway
)
$ErrorActionPreference = "Stop"

# Code signing only (EKU 1.3.6.1.5.5.7.3.3), not a certificate authority (empty basic constraints).
$cert = New-SelfSignedCertificate -Type Custom -Subject $Subject -KeyUsage DigitalSignature `
  -FriendlyName "MOCHI Explorer menu package" -CertStoreLocation "Cert:\CurrentUser\My" `
  -KeyExportPolicy Exportable -KeyAlgorithm RSA -KeyLength 3072 -HashAlgorithm SHA256 `
  -NotAfter (Get-Date).AddYears($Years) `
  -TextExtension @("2.5.29.37={text}1.3.6.1.5.5.7.3.3", "2.5.29.19={text}")
try {
  $bytes = New-Object byte[] 24
  [System.Security.Cryptography.RandomNumberGenerator]::Create().GetBytes($bytes)
  $password = [Convert]::ToBase64String($bytes)
  New-Item -ItemType Directory -Force -Path $OutDir | Out-Null
  $pfx = Join-Path $OutDir "mochi-menu.pfx"
  $secure = ConvertTo-SecureString $password -AsPlainText -Force
  Export-PfxCertificate -Cert $cert -FilePath $pfx -Password $secure | Out-Null
  $b64 = [Convert]::ToBase64String([System.IO.File]::ReadAllBytes($pfx))
} finally {
  # The key lives in the .pfx only, not in this machine's certificate store.
  Remove-Item -Path "Cert:\CurrentUser\My\$($cert.Thumbprint)" -DeleteKey -ErrorAction SilentlyContinue
}

if ($Throwaway) {
  # For the CI rehearsal: hand the values to later steps, never print them.
  if ($env:GITHUB_ENV) {
    # Masked, so that later steps' logs do not show even the throwaway key.
    Write-Host "::add-mask::$b64"
    Write-Host "::add-mask::$password"
    "MOCHI_MENU_CERT_PFX=$b64" | Out-File -Append -Encoding utf8 $env:GITHUB_ENV
    "MOCHI_MENU_CERT_PASSWORD=$password" | Out-File -Append -Encoding utf8 $env:GITHUB_ENV
  }
  Write-Host "Throwaway certificate $($cert.Thumbprint) written to $pfx"
  exit 0
}

Set-Content -Path (Join-Path $OutDir "MOCHI_MENU_CERT_PFX.txt") -Value $b64 -NoNewline
Set-Content -Path (Join-Path $OutDir "MOCHI_MENU_CERT_PASSWORD.txt") -Value $password -NoNewline
Write-Host "Certificate: $Subject, thumbprint $($cert.Thumbprint), valid until $($cert.NotAfter.ToString('yyyy-MM-dd'))"
Write-Host "Wrote $pfx and, for the two GitHub secrets, MOCHI_MENU_CERT_PFX.txt and MOCHI_MENU_CERT_PASSWORD.txt in $OutDir."
Write-Host "Paste each file's contents into the secret of the same name, then delete the two .txt files."
