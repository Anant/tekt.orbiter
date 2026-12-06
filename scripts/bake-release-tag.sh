#!/bin/sh
# Write install.sh and install.ps1 with one release tag as the default.
# The sentinel comparison stays ORBIT_RELEASE_TAG_DEFAULT. Replacing every copy of that
# word makes the published script reject the tag it was just given.
set -eu
tag=${1:?pass the release tag, for example v0.3.0-alpha.1}
out=${2:-.}
case "$tag" in
  v*) ;;
  *)
    echo "Refusing to bake tag '$tag'. It does not start with v." >&2
    exit 1
    ;;
esac
root=$(CDPATH= cd -- "$(dirname "$0")" && pwd)
ORBIT_BAKE_TAG="$tag" ORBIT_BAKE_OUT="$out" ORBIT_BAKE_ROOT="$root" python3 - <<'PY'
import os
import pathlib

tag = os.environ["ORBIT_BAKE_TAG"]
out = pathlib.Path(os.environ["ORBIT_BAKE_OUT"])
root = pathlib.Path(os.environ["ORBIT_BAKE_ROOT"])

def once(name, old, new):
    text = (root / name).read_text()
    if text.count(old) != 1:
        raise SystemExit(f"{name} should contain the default assignment once.")
    baked = text.replace(old, new, 1)
    if baked.count("ORBIT_RELEASE_TAG_DEFAULT") != 1:
        raise SystemExit(f"{name} lost its sentinel. The published script would reject its own tag.")
    path = out / name
    # Text mode on Windows turns LF into CRLF, and sh then rejects `set -eu`.
    path.write_bytes(baked.encode("utf-8"))
    if name.endswith(".sh"):
        path.chmod(0o755)

once(
    "install.sh",
    'TAG="${ORBIT_TAG:-ORBIT_RELEASE_TAG_DEFAULT}"',
    f'TAG="${{ORBIT_TAG:-{tag}}}"',
)
once(
    "install.ps1",
    "$Tag = if ($env:ORBIT_TAG) { $env:ORBIT_TAG } else { 'ORBIT_RELEASE_TAG_DEFAULT' }",
    f"$Tag = if ($env:ORBIT_TAG) {{ $env:ORBIT_TAG }} else {{ '{tag}' }}",
)
PY
