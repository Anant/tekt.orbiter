#!/bin/sh
# The name on PATH. The program itself stays `orbit`, which is the Cargo package.
here=$(CDPATH= cd -- "$(dirname "$0")" && pwd)
exec "$here/orbit" "$@"
