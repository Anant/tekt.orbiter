#!/bin/sh
# Install Orbiter on Linux or macOS from a GitHub release.
# Orbiter does not install a browser, and it does not load the extension. Those steps are printed.
set -eu

TAG="${ORBIT_TAG:-ORBIT_RELEASE_TAG_DEFAULT}"
REPO="${ORBIT_REPO:-Anant/tekt.orbiter}"

if [ "$TAG" = "ORBIT_RELEASE_TAG_DEFAULT" ] || [ -z "$TAG" ]; then
  echo "This installer does not know which release to fetch. Download install.sh from a GitHub release, or set ORBIT_TAG (for example ORBIT_TAG=v0.3.0-alpha.1)." >&2
  exit 1
fi
case "$TAG" in
  v*) ;;
  *)
    echo "ORBIT_TAG must look like v0.3.0-alpha.1. It was '$TAG'." >&2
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

if [ "$OS" = linux ] && [ "$ARCH" != x64 ]; then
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

asset_url() {
  api="https://api.github.com/repos/$REPO/releases/tags/$TAG"
  list=$(curl -fsSL -H "Accept: application/vnd.github+json" -H "User-Agent: orbit-install" "$api") || {
    echo "Could not read release $TAG from GitHub ($api)." >&2
    exit 1
  }
  pattern=$(printf '%s' "$SUFFIX" | sed 's/\./\\./g')
  url=$(printf '%s\n' "$list" | grep -E -o "https://[^\" ]*${pattern}" | head -n 1 || true)
  if [ -z "$url" ]; then
    echo "Release $TAG has no file ending in $SUFFIX. The build for this computer is not attached." >&2
    exit 1
  fi
  printf '%s' "$url"
}

TMP=$(mktemp -d)
cleanup() { rm -rf "$TMP"; }
trap cleanup EXIT

download() {
  url=$1
  dest=$2
  echo "Downloading $url"
  curl -fL --retry 3 -o "$dest" "$url"
}

if [ "$OS" = linux ]; then
  if [ -n "${ORBIT_LOCAL_TGZ:-}" ]; then
    archive="$ORBIT_LOCAL_TGZ"
  else
    archive="$TMP/Orbiter.tar.gz"
    download "$(asset_url)" "$archive"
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
    download "$(asset_url)" "$dmg"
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
echo "Linux: the tarball needs WebKitGTK (libwebkit2gtk-4.1). The .deb and AppImage on the same release are the other choices."
echo "Orbiter Link is not installed for you. Open Orbiter → Preferences → Install Orbiter Link, and follow that page."
echo "Chrome or Edge: unzip Orbiter-Link-<version>.zip, then Load unpacked. Firefox: Load Temporary Add-on on the .xpi."
echo "Restart Claude Desktop, then try: organize my chats and propose renames"
echo "Orbiter only queues that work. Your own browser applies a rename. Orbiter does not drive a browser."
