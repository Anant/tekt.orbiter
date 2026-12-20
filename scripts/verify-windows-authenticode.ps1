# Authenticode and the Tauri updater signature are separate checks. This script
# only asks Windows whether the installer carries a valid Authenticode signature.
# The updater .sig files are minisign and are verified later by the manifest job.
$ErrorActionPreference = 'Stop'

$roots = @(
  'src-tauri/target/release/bundle/nsis',
  'src-tauri/target/release/bundle/msi',
  'src-tauri/target/release'
)

$files = @()
foreach ($root in $roots) {
  if (-not (Test-Path -LiteralPath $root)) { continue }
  $files += Get-ChildItem -LiteralPath $root -File | Where-Object {
    $_.Extension -in '.exe', '.msi' -and $_.Name -notlike '*.sig'
  }
}

$shipped = $files | Where-Object {
  $_.DirectoryName -like '*\bundle\nsis' -or
  $_.DirectoryName -like '*/bundle/nsis' -or
  $_.DirectoryName -like '*\bundle\msi' -or
  $_.DirectoryName -like '*/bundle/msi' -or
  $_.Name -eq 'orbit.exe'
}

if (-not $shipped -or $shipped.Count -eq 0) {
  throw 'Windows Artifact Signing verification found no installer or orbit.exe to check.'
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

$nsis = Get-ChildItem -LiteralPath 'src-tauri/target/release/bundle/nsis' -Filter '*.exe' -File -ErrorAction SilentlyContinue
if (-not $nsis) {
  throw 'Windows Artifact Signing verification found no NSIS installer.'
}
foreach ($installer in $nsis) {
  $sig = "$($installer.FullName).sig"
  if (-not (Test-Path -LiteralPath $sig)) {
    throw "$($installer.Name) has no updater .sig beside it. Authenticode does not replace that signature."
  }
}
