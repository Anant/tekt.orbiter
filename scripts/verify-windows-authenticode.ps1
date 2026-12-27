# Authenticode and the Tauri updater signature are separate checks. This script
# only asks Windows whether the shipped NSIS and MSI installers carry a valid
# Authenticode signature. After bundling, Tauri restores the unsigned
# the unsigned main binary under target/release, so that loose file is not a
# shipped artifact.
# The updater .sig files are minisign and are verified later by the manifest job.
# Tagged releases ship NSIS and MSI. The rolling dev prerelease ships NSIS only:
# pass -RequireMsi:$false so a signed NSIS installer is enough.
param(
  [bool]$RequireMsi = $true
)
$ErrorActionPreference = 'Stop'

$roots = @(
  'src-tauri/target/release/bundle/nsis',
  'src-tauri/target/release/bundle/msi'
)

$shipped = @()
foreach ($root in $roots) {
  if (-not (Test-Path -LiteralPath $root)) { continue }
  $shipped += Get-ChildItem -LiteralPath $root -File | Where-Object {
    $_.Extension -in '.exe', '.msi' -and $_.Name -notlike '*.sig'
  }
}

if (-not $shipped -or $shipped.Count -eq 0) {
  throw 'Windows Artifact Signing verification found no NSIS or MSI installer to check.'
}

$nsis = @($shipped | Where-Object { $_.Extension -eq '.exe' })
$msi = @($shipped | Where-Object { $_.Extension -eq '.msi' })
if ($nsis.Count -eq 0) {
  throw 'Windows Artifact Signing verification found no NSIS installer.'
}
if ($RequireMsi -and $msi.Count -eq 0) {
  throw 'Windows Artifact Signing verification found no MSI installer.'
}

foreach ($file in $shipped) {
  $signature = Get-AuthenticodeSignature -LiteralPath $file.FullName
  if ($signature.Status -ne 'Valid') {
    throw "$($file.Name) Authenticode status is $($signature.Status), not Valid."
  }
  $publisher = $signature.SignerCertificate.Subject
  if ([string]::IsNullOrWhiteSpace($publisher)) {
    throw "$($file.Name) is signed but the certificate subject is empty."
  }
  Write-Host "$($file.Name) Authenticode Valid · $publisher"
}

foreach ($installer in $nsis) {
  $sig = "$($installer.FullName).sig"
  if (-not (Test-Path -LiteralPath $sig)) {
    throw "$($installer.Name) has no updater .sig beside it. Authenticode does not replace that signature."
  }
}
