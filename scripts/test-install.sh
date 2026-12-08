#!/bin/sh
# Checks the installer's plan, and on Linux/macOS installs into a temp prefix and
# writes a Claude Desktop config. Does not touch /Applications or the real config.
set -eu
ROOT=$(CDPATH= cd -- "$(dirname "$0")/.." && pwd)
cd "$ROOT"

plan() {
  ORBIT_PRINT_PLAN=1 ORBIT_TAG=v0.3.0-alpha.1 ORBIT_INSTALL_OS="$1" ORBIT_INSTALL_ARCH="$2" sh scripts/install.sh
}

baked=$(mktemp -d)
sh scripts/bake-release-tag.sh v0.3.0-alpha.1 "$baked"
grep -q 'ORBIT_RELEASE_TAG_DEFAULT' "$baked/install.sh"
grep -q 'ORBIT_RELEASE_TAG_DEFAULT' "$baked/install.ps1"
# The baked default is a real tag, so the script must get past the sentinel.
ORBIT_PRINT_PLAN=1 ORBIT_INSTALL_OS=linux ORBIT_INSTALL_ARCH=x86_64 sh "$baked/install.sh" | grep -q 'tag=v0.3.0-alpha.1'

linux=$(plan linux x86_64)
printf '%s\n' "$linux" | grep -q 'suffix=_amd64.tar.gz'
mac=$(plan darwin arm64)
printf '%s\n' "$mac" | grep -q 'suffix=_aarch64.dmg'
intel=$(plan darwin x86_64)
printf '%s\n' "$intel" | grep -q 'suffix=_x64.dmg'

if ORBIT_PRINT_PLAN=1 ORBIT_TAG=v0.3.0-alpha.1 ORBIT_INSTALL_OS=linux ORBIT_INSTALL_ARCH=aarch64 sh scripts/install.sh; then
  echo "A Linux arm install should fail until that build exists." >&2
  exit 1
fi
if sh scripts/install.sh; then
  echo "An install without a release tag should fail." >&2
  exit 1
fi

case "$(uname -s)" in
  Linux|Darwin) ;;
  *)
    echo "Installer plan checks passed. Binary install is covered on Linux and macOS CI."
    exit 0
    ;;
esac

BINARY=${ORBIT_BINARY:-}
if [ -z "$BINARY" ]; then
  BINARY=$(find src-tauri/target -type f \( -name orbit -o -name orbit.exe \) -path '*/release/*' ! -path '*/bundle/*' 2>/dev/null | head -n 1 || true)
fi
if [ -z "$BINARY" ]; then
  BINARY=$(find src-tauri/target -type f \( -name orbit -o -name orbit.exe \) -path '*/debug/*' ! -path '*/bundle/*' 2>/dev/null | head -n 1 || true)
fi
if [ -z "$BINARY" ] || [ ! -f "$BINARY" ]; then
  echo "Installer plan checks passed. No orbit binary was built, so the copy step was skipped."
  exit 0
fi

TMP=$(mktemp -d)
trap 'rm -rf "$TMP"' EXIT
mkdir -p "$TMP/pkg"
cp "$BINARY" "$TMP/pkg/orbit"
cp scripts/orbiter.sh "$TMP/pkg/orbiter"
chmod +x "$TMP/pkg/orbit" "$TMP/pkg/orbiter"
tar -C "$TMP/pkg" -czf "$TMP/Orbiter.tar.gz" orbit orbiter

mkdir -p "$TMP/claude"
printf '%s\n' '{"mcpServers":{"Other":{"command":"keep-me","args":["--stay"]}},"preferences":{"theme":"dark"}}' > "$TMP/claude/claude_desktop_config.json"

ORBIT_TAG=v0.3.0-alpha.1 \
ORBIT_LOCAL_TGZ="$TMP/Orbiter.tar.gz" \
ORBIT_PREFIX="$TMP/home" \
ORBIT_NO_START=1 \
ORBIT_INSTALL_OS=linux \
ORBIT_INSTALL_ARCH=x86_64 \
ORBIT_CLAUDE_CONFIG="$TMP/claude/claude_desktop_config.json" \
  sh scripts/install.sh

test -x "$TMP/home/.local/bin/orbit"
test -f "$TMP/home/.local/bin/orbiter"
set -- "$TMP/claude"/claude_desktop_config.json.bak-*
test -f "$1"
grep -q 'keep-me' "$1"

node --input-type=module -e '
import fs from "node:fs";
const json = JSON.parse(fs.readFileSync(process.argv[1], "utf8"));
if (json.preferences.theme !== "dark") process.exit(2);
if (json.mcpServers.Other.command !== "keep-me") process.exit(3);
const orbit = json.mcpServers.Orbiter;
if (!String(orbit.command).includes("orbit")) process.exit(4);
if (JSON.stringify(orbit.args) !== JSON.stringify(["mcp"])) process.exit(5);
const text = JSON.stringify(orbit);
for (const bad of ["token", "cookie", "apiKey", "password", "sekret"]) {
  if (text.toLowerCase().includes(bad)) process.exit(6);
}
' "$TMP/claude/claude_desktop_config.json"

if [ -n "${ORBIT_LOCAL_DMG:-}" ] && [ "$(uname -s)" = Darwin ]; then
  mkdir -p "$TMP/mac-claude"
  printf '%s\n' '{"mcpServers":{}}' > "$TMP/mac-claude/claude_desktop_config.json"
  ORBIT_TAG=v0.3.0-alpha.1 \
  ORBIT_LOCAL_DMG="$ORBIT_LOCAL_DMG" \
  ORBIT_PREFIX="$TMP/mac" \
  ORBIT_NO_START=1 \
  ORBIT_INSTALL_OS=darwin \
  ORBIT_INSTALL_ARCH="$(uname -m)" \
  ORBIT_CLAUDE_CONFIG="$TMP/mac-claude/claude_desktop_config.json" \
    sh scripts/install.sh
  test -d "$TMP/mac/Applications/Orbiter.app"
  test -x "$TMP/mac/.local/bin/orbiter" || test -L "$TMP/mac/.local/bin/orbiter"
  node --input-type=module -e '
import fs from "node:fs";
const json = JSON.parse(fs.readFileSync(process.argv[1], "utf8"));
if (json.mcpServers.Orbiter.args[0] !== "mcp") process.exit(2);
' "$TMP/mac-claude/claude_desktop_config.json"
fi

echo "install.sh and the Claude Desktop config step passed."
