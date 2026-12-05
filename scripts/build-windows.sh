#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
cargo xwin build --locked --release --target x86_64-pc-windows-msvc
mkdir -p dist
cp target/x86_64-pc-windows-msvc/release/mardiq.exe dist/mardiq.exe
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
makensis -V2 "-DVERSION=$version" packaging/mardiq.nsi
