#!/bin/sh
# Roda o cargo dentro do contêiner de compilação. Ex.: ./c.sh build --release
cd "$(dirname "$0")" || exit 1
exec docker run --rm -u "$(id -u):$(id -g)" -v "$PWD":/src tacimon-build cargo "$@"
