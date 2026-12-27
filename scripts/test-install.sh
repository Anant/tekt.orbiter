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
# The copy in the repository names no release, and means the one GitHub calls Latest.
plain=$(ORBIT_PRINT_PLAN=1 ORBIT_INSTALL_OS=linux ORBIT_INSTALL_ARCH=x86_64 sh scripts/install.sh)
printf '%s\n' "$plain" | grep -q 'tag=latest'
if ORBIT_PRINT_PLAN=1 ORBIT_TAG=main sh scripts/install.sh 2>/dev/null; then
  echo "A tag that is not a release should fail." >&2
  exit 1
fi


case "$(uname -s)" in
  Linux|Darwin) ;;
  *)
    echo "Installer plan checks passed. Binary install is covered on Linux and macOS CI."
    exit 0
    ;;
esac

# A release answer with two builds on it, as dev-latest has while one replaces the other. The
# newer one is dev.100, which sorts before dev.78 as text.
rel=$(mktemp -d)
node --input-type=module - "$rel" <<'NODE'
import { execFileSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import fs from 'node:fs';
import path from 'node:path';
import { writeZip } from './scripts/zip-store.mjs';
const dir = process.argv[2];
const assets = [];
const add = (name, bytes) => {
  fs.writeFileSync(path.join(dir, name), bytes);
  assets.push({ name, digest: `sha256:${createHash('sha256').update(bytes).digest('hex')}`, browser_download_url: `https://example.invalid/${name}` });
};
for (const version of ['0.3.0-dev.100', '0.3.0-dev.78']) {
  fs.writeFileSync(path.join(dir, 'orbit'), `#!/bin/sh\necho ${version}\n`, { mode: 0o755 });
  execFileSync('tar', ['-C', dir, '-czf', path.join(dir, 'app.tgz'), 'orbit']);
  add(`Orbiter_${version}_amd64.tar.gz`, fs.readFileSync(path.join(dir, 'app.tgz')));
  add(`Orbiter_${version}_x64-setup.exe`, Buffer.from(version));
}
for (const version of ['0.3.10', '0.3.9']) add(`Orbiter-Link-${version}.zip`, writeZip([{ name: 'manifest.json', data: Buffer.from(JSON.stringify({ version })) }]));
add('orbiter-link-chrome-v0.9.0.zip', Buffer.from('a store package, not the one to load'));
fs.writeFileSync(path.join(dir, 'release.json'), JSON.stringify({ tag_name: 'dev-latest', assets }));
NODE
from_release() {
  home=$1
  shift
  # The macOS job runs this whole file with ORBIT_LOCAL_DMG set for the last section. install.sh
  # reads either variable as "the caller brought its own app, skip Orbiter Link", so they must not
  # leak in here: the Link folder was never made and the Mac build failed on the next line.
  (
    unset ORBIT_LOCAL_DMG ORBIT_LOCAL_TGZ
    ORBIT_TAG=dev-latest ORBIT_RELEASE_JSON="$rel/release.json" ORBIT_LOCAL_ASSETS="$rel" \
    ORBIT_PREFIX="$home" ORBIT_NO_START=1 ORBIT_SKIP_CLAUDE=1 \
    ORBIT_INSTALL_OS=linux ORBIT_INSTALL_ARCH=x86_64 sh scripts/install.sh "$@"
  )
}
from_release "$rel/home" >/dev/null
test "$("$rel/home/.local/bin/orbit")" = 0.3.0-dev.100
grep -q '0.3.10' "$rel/home/Tekt/orbiter-link-0.3.10/manifest.json"
# The folder keeps its name between dev builds, or the browser would ask to be paired again.
from_release "$rel/tester" --dev --link-only > "$rel/said"
grep -q 'First time' "$rel/said"
touch "$rel/tester/Tekt/orbiter-link-dev/stale.js"
from_release "$rel/tester" --dev --link-only > "$rel/said"
grep -q 'The pairing is kept' "$rel/said"
grep -q '0.3.10' "$rel/tester/Tekt/orbiter-link-dev/manifest.json"
test ! -e "$rel/tester/Tekt/orbiter-link-dev/stale.js"
test ! -e "$rel/tester/.local/bin/orbit"
printf 'changed' >> "$rel/Orbiter_0.3.0-dev.100_amd64.tar.gz"
if from_release "$rel/tampered" >/dev/null 2>"$rel/error"; then
  echo "A download that does not match its SHA-256 should fail." >&2
  exit 1
fi
grep -q 'does not match its SHA-256' "$rel/error"
test ! -e "$rel/tampered/.local/bin/orbit"
test ! -e "$rel/tampered/Tekt"
rm -rf "$rel"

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
