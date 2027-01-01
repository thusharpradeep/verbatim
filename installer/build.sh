#!/bin/sh
# Usage: PKG=<folder with Verbatim.exe, engine, WebView2Loader.dll, ...> installer/build.sh 1.0.0
set -e
cd "$(dirname "$0")/.."
# The program compares its own version with the release: they must be the same.
grep -q "^version = \"$1\"" Cargo.toml || { echo "Cargo.toml has another version than $1"; exit 1; }
makensis -V2 -DSRC="$PKG" -DRES="$PWD/res" -DVERSION="$1" -DOUT="$PWD/Verbatim-Setup.exe" installer/verbatim.nsi
sha256sum Verbatim-Setup.exe
