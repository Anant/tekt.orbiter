#!/bin/sh
# Install Orbiter on Linux or macOS from a GitHub release, and unpack Orbiter Link into
# ~/Tekt/orbiter-link-<version>, ready for Load unpacked.
# --dev takes the rolling dev build instead of the Latest release.
# --link-only refreshes Orbiter Link alone, in a folder whose name never changes: a browser knows
# an unpacked extension by its path, so a new folder is a new extension that has to be paired again.
# Orbiter does not install a browser, and it does not load the extension. Those steps are printed.
set -eu

TAG="${ORBIT_TAG:-ORBIT_RELEASE_TAG_DEFAULT}"
REPO="${ORBIT_REPO:-Anant/tekt.orbiter}"

LINK_ONLY=""
for arg in "$@"; do
  case "$arg" in
    --dev) TAG=dev-latest ;;
    --link-only) LINK_ONLY=1 ;;
    *)
      echo "install.sh takes --dev and --link-only. It was given '$arg'." >&2
      exit 1
      ;;
  esac
done

# A copy attached to a release has its own tag above. The copy in the repository has none, and
# means whatever GitHub calls Latest.
if [ "$TAG" = "ORBIT_RELEASE_TAG_DEFAULT" ]; then
  TAG=latest
fi
case "$TAG" in
  v[0-9]*|latest|dev-latest) ;;
  *)
    echo "ORBIT_TAG must be latest, dev-latest, or a tag such as v0.3.0-alpha.6. It was '$TAG'." >&2
    exit 1
    ;;
esac

OS="${ORBIT_INSTALL_OS:-$(uname -s)}"
ARCH="${ORBIT_INSTALL_ARCH:-$(uname -m)}"
case "$OS" in
  Linux|linux) OS=linux ;;
  Darwin|darwin) OS=darwin ;;
  *)
    echo "This script installs Orbiter on Linux and macOS. On Windows, run install.ps1." >&2
    exit 1
    ;;
esac
case "$ARCH" in
  x86_64|amd64) ARCH=x64 ;;
  aarch64|arm64) ARCH=arm64 ;;
  *)
    echo "Orbiter has no build for $ARCH." >&2
    exit 1
    ;;
esac

if [ "$OS" = linux ] && [ "$ARCH" != x64 ] && [ -z "$LINK_ONLY" ]; then
  echo "This release's Linux tarball is x86_64 only. $ARCH is not attached." >&2
  exit 1
fi

if [ "$OS" = linux ]; then
  SUFFIX="_amd64.tar.gz"
elif [ "$ARCH" = arm64 ]; then
  SUFFIX="_aarch64.dmg"
else
  SUFFIX="_x64.dmg"
fi

if [ "${ORBIT_PRINT_PLAN:-}" = 1 ]; then
  echo "tag=$TAG"
  echo "os=$OS"
  echo "arch=$ARCH"
  echo "suffix=$SUFFIX"
  exit 0
fi

if [ -n "${ORBIT_PREFIX+x}" ]; then
  ROOT="$ORBIT_PREFIX"
  APP_DIR="$ROOT/Applications"
  BIN_DIR="$ROOT/.local/bin"
else
  ROOT="$HOME"
  BIN_DIR="$HOME/.local/bin"
  if [ -w /Applications ] 2>/dev/null; then
    APP_DIR=/Applications
  else
    APP_DIR="$HOME/Applications"
  fi
fi

TMP=$(mktemp -d)
cleanup() { rm -rf "$TMP"; }
trap cleanup EXIT

RELEASE="$TMP/release.json"
fetch_release() {
  [ -f "$RELEASE" ] && return 0
  if [ -n "${ORBIT_RELEASE_JSON:-}" ]; then
    cp "$ORBIT_RELEASE_JSON" "$RELEASE"
    return 0
  fi
  if [ "$TAG" = latest ]; then path=latest; else path="tags/$TAG"; fi
  api="https://api.github.com/repos/$REPO/releases/$path"
  # A build machine shares its address, and GitHub counts 60 unsigned requests an hour against it.
  set -- -H "Accept: application/vnd.github+json" -H "User-Agent: orbit-install"
  if [ -n "${ORBIT_GITHUB_TOKEN:-}" ]; then set -- "$@" -H "Authorization: Bearer $ORBIT_GITHUB_TOKEN"; fi
  code=$(curl -sSL "$@" -o "$RELEASE" -w '%{http_code}' "$api") || code=000
  case "$code" in
    200) ;;
    403|429)
      echo "GitHub refused to list release $TAG ($code). It allows 60 lookups an hour from one address. Wait an hour, or download from https://github.com/$REPO/releases" >&2
      exit 1
      ;;
    *)
      echo "Could not read release $TAG from GitHub ($api answered $code)." >&2
      exit 1
      ;;
  esac
}

# Prints "<version> <sha256> <url>" for the newest asset named <prefix><version><suffix>.
# dev-latest keeps the previous build beside the current one, so the first match can be the old
# one. Numbers are padded because dev.100 sorts before dev.78 as text, and older Macs have no sort -V.
newest_asset() {
  # GitHub answers on one line or many. Either way an asset's digest comes before its URL.
  tr ',{}' '\n\n\n' < "$RELEASE" | awk -v prefix="$1" -v suffix="$2" '
    /"digest": *"sha256:/ { digest = $0; sub(/.*sha256:/, "", digest); sub(/".*/, "", digest) }
    /"browser_download_url": *"/ {
      url = $0; sub(/.*"browser_download_url": *"/, "", url); sub(/".*/, "", url)
      name = url; sub(/.*\//, "", name)
      sum = digest; digest = ""
      if (index(name, prefix) != 1 || length(name) <= length(prefix) + length(suffix)) next
      if (substr(name, length(name) - length(suffix) + 1) != suffix) next
      version = substr(name, length(prefix) + 1, length(name) - length(prefix) - length(suffix))
      if (version !~ /^[0-9][0-9A-Za-z.-]*$/) next
      rest = version; key = ""
      while (match(rest, /[0-9]+/)) {
        key = key substr(rest, 1, RSTART - 1) substr("0000000000", 1, 10 - RLENGTH) substr(rest, RSTART, RLENGTH)
        rest = substr(rest, RSTART + RLENGTH)
      }
      key = key rest
      if (best == "" || key > best) { best = key; line = version " " (sum == "" ? "none" : sum) " " url }
    }
    END { if (line != "") print line }'
}

# Sets VERSION, SUM and URL, or stops.
pick() {
  fetch_release
  found=$(newest_asset "$1" "$2")
  if [ -z "$found" ]; then
    echo "Release $TAG has no $1<version>$2. The build for this computer is not attached." >&2
    exit 1
  fi
  VERSION=${found%% *}
  URL=${found##* }
  SUM=${found#* }
  SUM=${SUM%% *}
}

download() {
  echo "Downloading $URL"
  if [ -n "${ORBIT_LOCAL_ASSETS:-}" ]; then
    cp "$ORBIT_LOCAL_ASSETS/${URL##*/}" "$1"
  else
    curl -fL --retry 3 -o "$1" "$URL"
  fi
  if command -v sha256sum >/dev/null 2>&1; then got=$(sha256sum "$1"); else got=$(shasum -a 256 "$1"); fi
  got=${got%% *}
  if [ "$SUM" = none ]; then
    echo "GitHub gave no SHA-256 for ${URL##*/}, so it was not installed." >&2
    exit 1
  fi
  if [ "$got" != "$SUM" ]; then
    echo "${URL##*/} does not match its SHA-256 on GitHub, so it was not installed. Expected $SUM, got $got." >&2
    exit 1
  fi
}

# Everything arrives and matches before anything already installed is touched. A test that
# passes its own app file is not asking for the published extension.
LINK_DIR=""
if [ -z "${ORBIT_LOCAL_TGZ:-}${ORBIT_LOCAL_DMG:-}" ]; then
  command -v unzip >/dev/null 2>&1 || {
    echo "unzip is needed to unpack Orbiter Link. Install it, then run this again." >&2
    exit 1
  }
  pick Orbiter-Link- .zip
  LINK_VERSION=$VERSION
  # Dev builds change without a new version number, so the checksum is what tells two apart.
  LINK_BUILD=$(printf '%s' "$SUM" | cut -c1-12)
  if [ -z "$LINK_ONLY" ]; then name="orbiter-link-$VERSION"
  elif [ "$TAG" = dev-latest ]; then name=orbiter-link-dev
  else name=orbiter-link
  fi
  LINK_DIR="${ORBIT_DIR:-$ROOT/Tekt}/$name"
  download "$TMP/link.zip"
fi

unpack_link() {
  mkdir "$TMP/link"
  unzip -q "$TMP/link.zip" -d "$TMP/link"
  if [ ! -f "$TMP/link/manifest.json" ]; then
    echo "The Orbiter Link zip has no manifest.json at its top level, so a browser cannot load it." >&2
    exit 1
  fi
  mkdir -p "$LINK_DIR"
  # Emptied rather than overwritten: a file an older copy left behind would still be loaded.
  find "$LINK_DIR" -mindepth 1 -maxdepth 1 -exec rm -rf {} +
  cp -R "$TMP/link/." "$LINK_DIR/"
  echo "Orbiter Link $LINK_VERSION (build $LINK_BUILD) is in $LINK_DIR"
}

link_steps() {
  echo "  1. Open chrome://extensions or edge://extensions and turn on Developer mode."
  echo "  2. Choose Load unpacked, and select $LINK_DIR"
  echo "     Firefox: about:debugging#/runtime/this-firefox, Load Temporary Add-on, and that folder's manifest.json"
  echo "  3. In Orbiter's settings, choose Pair a browser. In Orbiter Link, choose Pair with Orbiter."
  echo "Keep that folder. Deleting it removes the extension."
}

if [ -n "$LINK_ONLY" ]; then
  if [ -z "$LINK_DIR" ]; then
    echo "--link-only does not take a local app file." >&2
    exit 1
  fi
  if [ -f "$LINK_DIR/manifest.json" ]; then existed=1; else existed=""; fi
  unpack_link
  if [ -n "$existed" ]; then
    echo "Now press the reload arrow on the Orbiter Link card in chrome://extensions or edge://extensions. In Firefox, Reload in about:debugging. The pairing is kept."
  else
    echo "First time, load it by hand, and remove any other Orbiter Link from that page:"
    link_steps
  fi
  exit 0
fi

if [ "$OS" = linux ]; then
  if [ -n "${ORBIT_LOCAL_TGZ:-}" ]; then
    archive="$ORBIT_LOCAL_TGZ"
  else
    archive="$TMP/Orbiter.tar.gz"
    pick Orbiter_ "$SUFFIX"
    download "$archive"
  fi
  mkdir -p "$BIN_DIR"
  tar -xzf "$archive" -C "$BIN_DIR"
  if [ ! -f "$BIN_DIR/orbit" ]; then
    echo "The tarball did not contain 'orbit'. Nothing was started." >&2
    exit 1
  fi
  chmod +x "$BIN_DIR/orbit"
  if [ -f "$BIN_DIR/orbiter" ]; then
    chmod +x "$BIN_DIR/orbiter"
  else
    ln -sfn orbit "$BIN_DIR/orbiter"
    chmod +x "$BIN_DIR/orbiter" 2>/dev/null || true
  fi
  APP=""
else
  if [ -n "${ORBIT_LOCAL_DMG:-}" ]; then
    dmg="$ORBIT_LOCAL_DMG"
  else
    dmg="$TMP/Orbiter.dmg"
    pick Orbiter_ "$SUFFIX"
    download "$dmg"
  fi
  mnt="$TMP/mnt"
  mkdir -p "$mnt"
  if ! hdiutil attach "$dmg" -nobrowse -mountpoint "$mnt"; then
    echo "Could not open the disk image. On a Mac, open the .dmg and drag Orbiter to Applications. If Gatekeeper blocks it: System Settings → Privacy & Security → Open Anyway. Or run: xattr -dr com.apple.quarantine /Applications/Orbiter.app" >&2
    exit 1
  fi
  app=$(find "$mnt" -maxdepth 2 -name 'Orbiter.app' -print -quit || true)
  if [ -z "$app" ]; then
    # An older tag, such as v0.3.0-alpha.3, still ships Orbit.app.
    app=$(find "$mnt" -maxdepth 2 -name 'Orbit.app' -print -quit || true)
  fi
  if [ -z "$app" ]; then
    hdiutil detach "$mnt" >/dev/null 2>&1 || true
    echo "The disk image did not contain Orbiter.app or Orbit.app." >&2
    exit 1
  fi
  mkdir -p "$APP_DIR" "$BIN_DIR"
  # An alpha.3 install is still named Orbit.app. The in-app updater replaces that
  # bundle in place; this script is a fresh copy, so the old bundle must not remain.
  rm -rf "$APP_DIR/Orbit.app" "$APP_DIR/Orbiter.app"
  cp -R "$app" "$APP_DIR/Orbiter.app"
  hdiutil detach "$mnt" >/dev/null 2>&1 || true
  xattr -dr com.apple.quarantine "$APP_DIR/Orbiter.app" 2>/dev/null || true
  ln -sfn "$APP_DIR/Orbiter.app/Contents/MacOS/orbit" "$BIN_DIR/orbit"
  ln -sfn orbit "$BIN_DIR/orbiter"
  APP="$APP_DIR/Orbiter.app"
fi

if [ -n "$LINK_DIR" ]; then
  unpack_link
fi

orbit_up() {
  port=41479
  while [ "$port" -le 41483 ]; do
    if curl -fsS --max-time 2 "http://127.0.0.1:$port/health" >/dev/null 2>&1; then
      return 0
    fi
    port=$((port + 1))
  done
  return 1
}

if [ "${ORBIT_NO_START:-}" != 1 ]; then
  if orbit_up; then
    echo "Orbiter is already running."
  else
    # The app, not a browser. Orbiter never launches Chrome, Edge, or Firefox.
    nohup "$BIN_DIR/orbit" >/dev/null 2>&1 &
    echo "Started Orbiter."
  fi
fi

if [ "${ORBIT_SKIP_CLAUDE:-}" != 1 ]; then
  if [ -n "${ORBIT_CLAUDE_CONFIG:-}" ]; then
    "$BIN_DIR/orbiter" mcp install --config "$ORBIT_CLAUDE_CONFIG"
  else
    "$BIN_DIR/orbiter" mcp install
  fi
fi

echo ""
echo "Orbiter is installed."
case ":$PATH:" in
  *":$BIN_DIR:"*) ;;
  *) echo "Add $BIN_DIR to PATH so 'orbiter mcp install' works in a new terminal." ;;
esac
if [ -n "$APP" ]; then
  echo "macOS Gatekeeper: if Orbiter is blocked, open System Settings → Privacy & Security and choose Open Anyway."
  echo "Or run: xattr -dr com.apple.quarantine \"$APP\""
fi
if [ "$OS" = linux ]; then
  echo "The tarball needs WebKitGTK (libwebkit2gtk-4.1). The .deb and AppImage on the same release are the other choices."
fi
echo "If you do not see Orbiter, press Ctrl+Shift+Space (Cmd+Shift+Space on a Mac), or use the tray icon."
if [ -n "$LINK_DIR" ]; then
  echo ""
  echo "One step is left, because a browser only loads an extension by hand:"
  link_steps
fi
