# Install Orbiter on 64-bit Windows from a GitHub release.
# Orbiter does not install a browser and does not load the extension.
#Requires -Version 5.1
$ErrorActionPreference = 'Stop'

$Tag = if ($env:ORBIT_TAG) { $env:ORBIT_TAG } else { 'ORBIT_RELEASE_TAG_DEFAULT' }
$Repo = if ($env:ORBIT_REPO) { $env:ORBIT_REPO } else { 'Anant/tekt.orbiter' }

if ($Tag -eq 'ORBIT_RELEASE_TAG_DEFAULT' -or [string]::IsNullOrWhiteSpace($Tag)) {
  throw "This installer does not know which release to fetch. Download install.ps1 from a GitHub release, or set ORBIT_TAG (for example `$env:ORBIT_TAG = 'v0.3.0-alpha.1')."
}
if ($Tag -notmatch '^v') {
  throw "ORBIT_TAG must look like v0.3.0-alpha.1. It was '$Tag'."
}

$arch = if ($env:ORBIT_INSTALL_ARCH) { $env:ORBIT_INSTALL_ARCH } else { $env:PROCESSOR_ARCHITECTURE }
if ($arch -ne 'AMD64' -and $arch -ne 'x64') {
  throw "This release's Windows installer is x64 only. $arch is not attached."
}

$suffix = '_x64-setup.exe'
if ($env:ORBIT_PRINT_PLAN -eq '1') {
  Write-Output "tag=$Tag"
  Write-Output "os=windows"
  Write-Output "suffix=$suffix"
  exit 0
}

$headers = @{ Accept = 'application/vnd.github+json'; 'User-Agent' = 'orbit-install' }
$release = Invoke-RestMethod -Headers $headers -Uri "https://api.github.com/repos/$Repo/releases/tags/$Tag"
$asset = $release.assets | Where-Object { $_.name -like "*$suffix" } | Select-Object -First 1
if (-not $asset) {
  throw "Release $Tag has no file ending in $suffix. The build for this computer is not attached."
}

$dest = Join-Path $env:TEMP $asset.name
if ($env:ORBIT_LOCAL_EXE) {
  Copy-Item -LiteralPath $env:ORBIT_LOCAL_EXE -Destination $dest -Force
} else {
  Invoke-WebRequest -Uri $asset.browser_download_url -OutFile $dest
}

if ($env:ORBIT_NO_START -ne '1') {
  $installer = Start-Process -FilePath $dest -ArgumentList '/S' -Wait -PassThru
  if ($installer.ExitCode -ne 0) {
    throw "The Orbiter installer exited $($installer.ExitCode). If SmartScreen says Windows protected your PC, choose More info, then Run anyway. The build is unsigned."
  }
}

# Orbiter is the folder for a new install. Orbit remains the alpha.3 folder when a
# rename could not move it; the program inside is still orbit.exe.
$candidates = @(
  "$env:LOCALAPPDATA\Orbiter\orbit.exe",
  "$env:LOCALAPPDATA\Orbit\orbit.exe",
  "$env:LOCALAPPDATA\Orbit\Orbit.exe",
  "$env:LOCALAPPDATA\Programs\Orbiter\orbit.exe",
  "$env:LOCALAPPDATA\Programs\Orbit\orbit.exe",
  "$env:LOCALAPPDATA\Programs\Orbit\Orbit.exe"
)
$exe = $candidates | Where-Object { Test-Path -LiteralPath $_ } | Select-Object -First 1
if (-not $exe) {
  throw "The installer finished, but orbit.exe was not in the usual folders. Open Orbiter from the Start menu, then Preferences → Claude Desktop → Connect. Looked in: $($candidates -join ', ')"
}

if ($env:ORBIT_SKIP_CLAUDE -ne '1') {
  $configArgs = @('mcp', 'install')
  if ($env:ORBIT_CLAUDE_CONFIG) {
    $configArgs += @('--config', $env:ORBIT_CLAUDE_CONFIG)
  }
  & $exe @configArgs
  if ($LASTEXITCODE -ne 0) {
    throw "orbiter mcp install failed with exit $LASTEXITCODE."
  }
}

Write-Output @"
Orbiter is installed.

SmartScreen may say Windows protected your PC. Choose More info, then Run anyway. The build is unsigned.
An MSI is on the same release if you need one: Orbiter_*_x64_en-US.msi

Orbiter Link is not installed for you. Open Orbiter → Preferences → Install Orbiter Link.
Chrome or Edge: unzip Orbiter-Link-<version>.zip and choose Load unpacked.
Firefox: Load Temporary Add-on and select Orbiter-Link-<version>.xpi.

Restart Claude Desktop, then try: organize my chats and propose renames
Orbiter only queues that work. Your own browser applies a rename. Orbiter does not drive a browser.
"@
