# Install Orbiter and unpack Orbiter Link on 64-bit Windows from a GitHub release.
#   C:\Tekt\orbiter-<version>       the desktop app
#   C:\Tekt\orbiter-link-<version>  the browser extension, ready for Load unpacked
# -Dev takes the rolling dev build instead of the Latest release.
# -LinkOnly refreshes Orbiter Link alone, in a folder whose name never changes: a browser knows an
# unpacked extension by its path, so a new folder is a new extension that has to be paired again.
# Orbiter does not install a browser and does not load the extension.
# ASCII only: Windows PowerShell 5.1 reads a file without a BOM as ANSI.
#Requires -Version 5.1
param([switch]$Dev, [switch]$LinkOnly)

# A function, because `irm ... | iex` runs in the caller's session: a bare `exit` would close
# their window, and a bare $ErrorActionPreference would stay changed after the install.
function Install-Orbiter {
  $ErrorActionPreference = 'Stop'
  # The 5.1 progress bar makes a download many times slower.
  $ProgressPreference = 'SilentlyContinue'

  $Tag = if ($env:ORBIT_TAG) { $env:ORBIT_TAG } else { 'ORBIT_RELEASE_TAG_DEFAULT' }
  $Repo = if ($env:ORBIT_REPO) { $env:ORBIT_REPO } else { 'Anant/tekt.orbiter' }
  $Root = if ($env:ORBIT_DIR) { $env:ORBIT_DIR } else { "$env:SystemDrive\Tekt" }

  if ($Dev) { $Tag = 'dev-latest' }
  # A copy attached to a release has its own tag here. The copy in the repository has none,
  # and means whatever GitHub calls Latest.
  if ($Tag -eq 'ORBIT_RELEASE_TAG_DEFAULT') { $Tag = 'latest' }
  if ($Tag -notmatch '^(v\d|dev-latest$|latest$)') {
    throw "ORBIT_TAG must be latest, dev-latest, or a tag such as v0.3.0-alpha.6. It was '$Tag'."
  }

  $arch = if ($env:ORBIT_INSTALL_ARCH) { $env:ORBIT_INSTALL_ARCH } else { $env:PROCESSOR_ARCHITECTURE }
  # Orbiter Link is a zip of scripts with no architecture, so -LinkOnly runs on ARM64 too.
  if (-not $LinkOnly -and $arch -ne 'AMD64' -and $arch -ne 'x64') {
    throw "This release's Windows installer is x64 only. $arch is not attached."
  }

  if ($env:ORBIT_RELEASE_JSON) {
    $release = Get-Content -Raw -LiteralPath $env:ORBIT_RELEASE_JSON | ConvertFrom-Json
  } else {
    # Windows PowerShell on an older Windows 10 still offers TLS 1.0 first, and GitHub refuses it.
    [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12
    $path = if ($Tag -eq 'latest') { 'latest' } else { "tags/$Tag" }
    $headers = @{ Accept = 'application/vnd.github+json'; 'User-Agent' = 'orbit-install' }
    # A build machine shares its address, and GitHub counts 60 unsigned requests an hour against it.
    if ($env:ORBIT_GITHUB_TOKEN) { $headers.Authorization = "Bearer $env:ORBIT_GITHUB_TOKEN" }
    try {
      $release = Invoke-RestMethod -UseBasicParsing -Headers $headers -Uri "https://api.github.com/repos/$Repo/releases/$path"
    } catch {
      $code = if ($_.Exception.Response) { [int]$_.Exception.Response.StatusCode } else { 0 }
      if ($code -eq 403 -or $code -eq 429) {
        throw "GitHub refused to list release $Tag ($code). It allows 60 lookups an hour from one address. Wait an hour, or download from https://github.com/$Repo/releases"
      }
      throw "Could not read release $Tag from GitHub. $($_.Exception.Message)"
    }
  }

  # dev-latest keeps the previous build beside the current one, so the first match can be the old
  # one. Numbers are padded because dev.100 sorts before dev.78 as text.
  function Select-Newest($pattern, $what) {
    $found = $release.assets | Where-Object { $_.name -match $pattern } | ForEach-Object {
      $version = [regex]::Match($_.name, $pattern).Groups[1].Value
      [pscustomobject]@{
        Asset = $_; Version = $version
        Order = [regex]::Replace($version, '\d+', { param($n) $n.Value.PadLeft(10, '0') })
      }
    } | Sort-Object Order | Select-Object -Last 1
    if (-not $found) { throw "Release $($release.tag_name) has no $what. The build for this computer is not attached." }
    $found
  }
  $app = if (-not $LinkOnly) { Select-Newest '^Orbiter_(\d[0-9A-Za-z.-]*)_x64-setup\.exe$' 'file named Orbiter_<version>_x64-setup.exe' }
  $link = Select-Newest '^Orbiter-Link-(\d[0-9A-Za-z.-]*)\.zip$' 'file named Orbiter-Link-<version>.zip'

  $appDir = [IO.Path]::Combine($Root, "orbiter-$($app.Version)")
  $linkName = if (-not $LinkOnly) { "orbiter-link-$($link.Version)" } elseif ($Tag -eq 'dev-latest') { 'orbiter-link-dev' } else { 'orbiter-link' }
  $linkDir = [IO.Path]::Combine($Root, $linkName)
  # NSIS takes /D= unquoted to the end of the line, so a quote in it becomes part of the path.
  if ($appDir -match '"') { throw "ORBIT_DIR cannot contain a quote. It was '$Root'." }

  if ($env:ORBIT_PRINT_PLAN -eq '1') {
    Write-Output "tag=$($release.tag_name)"
    Write-Output 'os=windows'
    if ($app) {
      Write-Output "app=$($app.Asset.name)"
      Write-Output "app_dir=$appDir"
    }
    Write-Output "link=$($link.Asset.name)"
    Write-Output "link_dir=$linkDir"
    return
  }

  $temp = Join-Path ([IO.Path]::GetTempPath()) "orbiter-install-$([guid]::NewGuid().ToString('N'))"
  New-Item -ItemType Directory -Force -Path $temp, $Root | Out-Null
  try {
    function Save-Asset($asset) {
      $file = Join-Path $temp $asset.name
      Write-Host "Downloading $($asset.name)"
      if ($env:ORBIT_LOCAL_ASSETS) {
        Copy-Item -LiteralPath (Join-Path $env:ORBIT_LOCAL_ASSETS $asset.name) -Destination $file
      } else {
        Invoke-WebRequest -UseBasicParsing -Uri $asset.browser_download_url -OutFile $file
      }
      $want = "$($asset.digest)" -replace '^sha256:', ''
      if ($want -notmatch '^[0-9a-f]{64}$') { throw "GitHub gave no SHA-256 for $($asset.name), so it was not installed." }
      $got = (Get-FileHash -Algorithm SHA256 -LiteralPath $file).Hash
      if ($got -ne $want) { throw "$($asset.name) does not match its SHA-256 on GitHub, so it was not installed. Expected $want, got $got." }
      $file
    }
    # Both arrive and match before either is unpacked or run.
    if ($app) { $setup = Save-Asset $app.Asset }
    $zip = Save-Asset $link.Asset

    $fresh = Join-Path $temp 'link'
    Expand-Archive -LiteralPath $zip -DestinationPath $fresh
    if (-not (Test-Path -LiteralPath (Join-Path $fresh 'manifest.json'))) {
      throw "$($link.Asset.name) has no manifest.json at its top level, so a browser cannot load it."
    }
    $existed = Test-Path -LiteralPath (Join-Path $linkDir 'manifest.json')
    New-Item -ItemType Directory -Force -Path $linkDir | Out-Null
    # Emptied rather than overwritten: a file an older copy left behind would still be loaded.
    Get-ChildItem -LiteralPath $linkDir -Force | Remove-Item -Recurse -Force
    Get-ChildItem -LiteralPath $fresh -Force | Copy-Item -Destination $linkDir -Recurse
    # Dev builds change without a new version number, so the checksum is what tells two apart.
    Write-Host "Orbiter Link $($link.Version) (build $("$($link.Asset.digest)".Substring(7, 12))) is in $linkDir"
    if ($LinkOnly -and $existed) {
      Write-Host 'Now press the reload arrow on the Orbiter Link card in chrome://extensions or edge://extensions. In Firefox, Reload in about:debugging. The pairing is kept.'
      return
    }

    if ($env:ORBIT_NO_START -eq '1') { return }
    if ($LinkOnly) {
      Write-Host "First time: open chrome://extensions or edge://extensions, turn on Developer mode, choose Load unpacked, and select that folder. Then choose Pair a browser in Orbiter's settings, and Pair with Orbiter in Orbiter Link. Remove any other Orbiter Link from that page."
      return
    }

    # The installer closes a running copy only in the folder it is writing to. A copy from another
    # version's folder would keep the service port and the shortcut.
    Get-Process -Name orbit -ErrorAction SilentlyContinue |
      Where-Object { $_.Path -and (Get-Item -LiteralPath $_.Path).VersionInfo.ProductName -match '^Orbit(er)?$' } |
      ForEach-Object { Write-Host "Closing the Orbiter that is running from $(Split-Path -Parent $_.Path)"; $_ | Stop-Process -Force; $_.WaitForExit(5000) | Out-Null }

    $installer = Start-Process -FilePath $setup -ArgumentList "/S /D=$appDir" -Wait -PassThru
    if ($installer.ExitCode -ne 0) {
      throw "The Orbiter installer exited $($installer.ExitCode). If SmartScreen says Windows protected your PC, choose More info, then Run anyway. The build may be unsigned."
    }
  } finally {
    Remove-Item -LiteralPath $temp -Recurse -Force -ErrorAction SilentlyContinue
  }

  # An alpha.3 install, from when the app was called Orbit, is upgraded where it already is.
  # The installer records the folder it really used.
  $exe = Join-Path $appDir 'orbit.exe'
  if (-not (Test-Path -LiteralPath $exe)) {
    $recorded = (Get-ItemProperty -Path 'HKCU:\Software\Tekt\Orbiter' -ErrorAction SilentlyContinue).'(default)'
    if (-not $recorded -or -not (Test-Path -LiteralPath (Join-Path $recorded 'orbit.exe'))) {
      throw "The installer finished, but orbit.exe is not in $appDir."
    }
    Write-Warning "Orbiter was upgraded in its existing folder, $recorded, instead of $appDir."
    $exe = Join-Path $recorded 'orbit.exe'
  }

  Start-Process -FilePath $exe
  if ($env:ORBIT_SKIP_CLAUDE -ne '1') {
    # orbit.exe is a windowed program, so `& $exe` returns at once and never sets $LASTEXITCODE.
    $mcp = 'mcp install'
    if ($env:ORBIT_CLAUDE_CONFIG) { $mcp += " --config `"$env:ORBIT_CLAUDE_CONFIG`"" }
    $connect = Start-Process -FilePath $exe -ArgumentList $mcp -Wait -PassThru -WindowStyle Hidden
    if ($connect.ExitCode -ne 0) {
      Write-Warning "Orbiter is installed, but connecting Claude Desktop failed (exit $($connect.ExitCode)). Settings > Browser & MCP has the same step."
    }
  }

  Write-Output @"

Orbiter $($app.Version) is installed in $(Split-Path -Parent $exe)
If you do not see it, press Ctrl+Shift+Space, or use the tray icon.

One step is left, because a browser only loads an extension by hand:
  1. Open chrome://extensions or edge://extensions and turn on Developer mode.
  2. Choose Load unpacked, and select $linkDir
     Firefox: about:debugging#/runtime/this-firefox, Load Temporary Add-on, and that folder's manifest.json
  3. In Orbiter's settings, choose Pair a browser. In Orbiter Link, choose Pair with Orbiter.
Keep that folder. Deleting it removes the extension.
"@
}

Install-Orbiter
