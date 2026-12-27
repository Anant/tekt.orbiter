# Checks install.ps1's plan, its checksum rule, and the unpacked extension, without running the
# desktop installer. Needs no network. The real install is .github/workflows/install.yml.
$ErrorActionPreference = 'Stop'
$script = Join-Path $PSScriptRoot 'install.ps1'
$errors = $null
$tokens = $null
[void][System.Management.Automation.Language.Parser]::ParseFile($script, [ref]$tokens, [ref]$errors)
if ($errors) { throw ($errors | Out-String) }
if ([IO.File]::ReadAllText($script) -match '[^\x00-\x7F]') { throw 'install.ps1 must stay ASCII. Windows PowerShell 5.1 misreads anything else.' }

$dir = Join-Path ([IO.Path]::GetTempPath()) "orbiter-test-$([guid]::NewGuid().ToString('N'))"
New-Item -ItemType Directory -Path $dir | Out-Null
try {
  # Two builds, as dev-latest has while one replaces the other. dev.100 sorts before dev.78 as text.
  foreach ($v in '0.3.0-dev.100', '0.3.0-dev.78') { Set-Content -LiteralPath "$dir/Orbiter_${v}_x64-setup.exe" -Value $v }
  foreach ($v in '0.3.10', '0.3.9') {
    Set-Content -LiteralPath "$dir/manifest.json" -Value "{`"version`":`"$v`"}"
    Compress-Archive -LiteralPath "$dir/manifest.json" -DestinationPath "$dir/Orbiter-Link-$v.zip"
  }
  Remove-Item -LiteralPath "$dir/manifest.json"
  Set-Content -LiteralPath "$dir/orbiter-link-chrome-v0.9.0.zip" -Value 'a store package'
  $assets = Get-ChildItem -LiteralPath $dir -File | ForEach-Object {
    @{ name = $_.Name; digest = 'sha256:' + (Get-FileHash -LiteralPath $_.FullName).Hash.ToLower(); browser_download_url = 'https://example.invalid/' + $_.Name }
  }
  @{ tag_name = 'dev-latest'; assets = @($assets) } | ConvertTo-Json -Depth 5 | Set-Content -LiteralPath "$dir/release.json"

  $env:ORBIT_TAG = 'dev-latest'
  $env:ORBIT_INSTALL_ARCH = 'x64'
  $env:ORBIT_RELEASE_JSON = "$dir/release.json"
  $env:ORBIT_LOCAL_ASSETS = $dir
  $env:ORBIT_DIR = "$dir/Tekt"
  $env:ORBIT_PRINT_PLAN = '1'
  $plan = & $script
  if ($plan -notcontains 'app=Orbiter_0.3.0-dev.100_x64-setup.exe') { throw "Wrong app: $plan" }
  if ($plan -notcontains 'link=Orbiter-Link-0.3.10.zip') { throw "Wrong extension: $plan" }
  if (-not ($plan -match '^app_dir=.*orbiter-0\.3\.0-dev\.100$')) { throw "Wrong app folder: $plan" }

  $env:ORBIT_PRINT_PLAN = ''
  $env:ORBIT_NO_START = '1'
  $manifest = "$dir/Tekt/orbiter-link-0.3.10/manifest.json"
  New-Item -ItemType Directory -Force -Path "$dir/Tekt/orbiter-link-0.3.10" | Out-Null
  Set-Content -LiteralPath "$dir/Tekt/orbiter-link-0.3.10/stale.js" -Value 'left by an older copy'
  & $script
  if ((Get-Content -Raw -LiteralPath $manifest) -notmatch '0\.3\.10') { throw 'Orbiter Link was not unpacked.' }
  if (Test-Path -LiteralPath "$dir/Tekt/orbiter-link-0.3.10/stale.js") { throw 'A file from an older copy was left behind.' }

  # The folder keeps its name between dev builds, or the browser would ask to be paired again.
  $env:ORBIT_NO_START = ''
  $run = [scriptblock]::Create((Get-Content -Raw -LiteralPath $script))
  $first = & $run -Dev -LinkOnly 6>&1 | Out-String
  if ($first -notmatch 'First time') { throw "The first refresh should say how to load it: $first" }
  Set-Content -LiteralPath "$dir/Tekt/orbiter-link-dev/stale.js" -Value 'left by an older copy'
  $again = & $run -Dev -LinkOnly 6>&1 | Out-String
  if ($again -notmatch 'The pairing is kept') { throw "A second refresh should only ask for a reload: $again" }
  if (Test-Path -LiteralPath "$dir/Tekt/orbiter-link-dev/stale.js") { throw 'A refresh left an old file behind.' }
  if ($again -match 'x64-setup') { throw 'A link-only refresh downloaded the desktop app.' }

  # The extension has no architecture. Only the desktop installer is x64.
  $env:ORBIT_INSTALL_ARCH = 'ARM64'
  $arm = & $run -Dev -LinkOnly 6>&1 | Out-String
  if ($arm -notmatch 'The pairing is kept') { throw "A link-only refresh should run on ARM64: $arm" }
  $message = ''
  try { & $run -Dev } catch { $message = $_.Exception.Message }
  if ($message -notmatch 'x64 only') { throw "A full install on ARM64 should say the installer is x64 only: $message" }
  $env:ORBIT_INSTALL_ARCH = 'x64'
  $env:ORBIT_NO_START = '1'

  Remove-Item -LiteralPath "$dir/Tekt" -Recurse -Force
  Add-Content -LiteralPath "$dir/Orbiter_0.3.0-dev.100_x64-setup.exe" -Value 'changed'
  $message = ''
  try { & $script } catch { $message = $_.Exception.Message }
  if ($message -notmatch 'does not match its SHA-256') { throw "A changed download was accepted: '$message'" }
  if (Test-Path -LiteralPath $manifest) { throw 'A changed download still unpacked the extension.' }

  $env:ORBIT_TAG = 'main'
  $message = ''
  try { & $script } catch { $message = $_.Exception.Message }
  if ($message -notmatch 'ORBIT_TAG must be') { throw "A tag that is not a release was accepted: '$message'" }
} finally {
  Remove-Item -LiteralPath $dir -Recurse -Force -ErrorAction SilentlyContinue
  'TAG', 'INSTALL_ARCH', 'RELEASE_JSON', 'LOCAL_ASSETS', 'DIR', 'PRINT_PLAN', 'NO_START' | ForEach-Object { Remove-Item "Env:ORBIT_$_" -ErrorAction SilentlyContinue }
}
Write-Output 'install.ps1 passed.'
