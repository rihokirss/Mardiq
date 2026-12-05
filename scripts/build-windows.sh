#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
cargo xwin build --locked --release --target x86_64-pc-windows-msvc
mkdir -p dist
cp target/x86_64-pc-windows-msvc/release/mardiq.exe dist/mardiq.exe
makensis -V2 packaging/mardiq.nsi
