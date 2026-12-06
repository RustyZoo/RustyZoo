#!/bin/bash
# Builds the Mac App Store RustyZoo.app (cargo feature `store` without the default `indeo`, so no
# NihAV and no intro movies; sandbox entitlements, games category)
# as a universal binary. Usage: store.sh <version> <min-macos> <out-dir> [identity]
# Needs macOS, both Rust targets and target/THIRD-PARTY-NOTICES.txt (see bundle.sh). The identity
# defaults to an ad-hoc seal; signing for the store and the upload are not done here.
set -euo pipefail
version=$1 min=$2 out=$3 identity=${4:--}
here=$(cd "$(dirname "$0")" && pwd)
cd "$here/../.."
export MACOSX_DEPLOYMENT_TARGET=$min
rustup target add aarch64-apple-darwin x86_64-apple-darwin
cargo build --release --no-default-features --features store --target aarch64-apple-darwin
cargo build --release --no-default-features --features store --target x86_64-apple-darwin
mkdir -p target/universal-store
lipo -create -output target/universal-store/rustyzoo \
  target/aarch64-apple-darwin/release/rustyzoo target/x86_64-apple-darwin/release/rustyzoo
CATEGORY=public.app-category.simulation-games ENTITLEMENTS="$here/store.entitlements" \
  "$here/bundle.sh" target/universal-store/rustyzoo "$version" "$min" "$out" "$identity"
