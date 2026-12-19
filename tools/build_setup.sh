#!/bin/bash
# Builds Capsule and then its installer, which carries it inside.
set -e
cd "$(dirname "$0")/.."
[ -f target/whisper/wcli-base.z ] || bash tools/build_whisper.sh
RUSTC_BOOTSTRAP=1 cargo build --release --bin Ostrov
python3 tools/payload.py
RUSTC_BOOTSTRAP=1 cargo build --release --bin setup
cp target/x86_64-pc-windows-gnu/release/setup.exe "${1:-/mnt/user-data/outputs/Capsule Setup.exe}"
