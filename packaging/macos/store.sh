#!/bin/bash
# Builds the Mac App Store RustyZoo.app (cargo feature `store` without the default `indeo`, so no
# NihAV and no intro movies; sandbox entitlements with network client and server, games category)
# as a universal binary. Usage: store.sh <version> <min-macos> <out-dir> [identity]
# Needs macOS, both Rust targets and target/THIRD-PARTY-NOTICES.txt (see bundle.sh). The identity
# defaults to an ad-hoc seal (Apple Distribution for the store). Environment: TEAM_ID adds the two
# team entitlements a store build needs; PROFILE (provisioning profile to embed) also adds Game Center and
# iCloud Documents when it grants them; BUILD (CFBundleVersion) and PROFILE go to bundle.sh. The package and the upload are release.yml's.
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
ent=$here/store.entitlements
# Game Center and iCloud (profile-only entitlements: a seal without a profile that grants them is
# killed at launch) are added only when the embedded profile has them. iCloud Documents needs
# CloudDocuments and this app's container (or a wildcard) in the profile; a distribution profile (no
# device list) also gets the Production container environment.
key=com.apple.developer.game-center games= cloud= production=
if [ -n "${PROFILE:-}" ]; then
  profile=$(mktemp)
  security cms -D -i "$PROFILE" > "$profile"
  get() { /usr/libexec/PlistBuddy -c "Print :$1" "$profile" 2>/dev/null || true; }
  /usr/libexec/PlistBuddy -c "Print :Entitlements:$key" "$profile" >/dev/null 2>&1 && games=1
  services=$(get Entitlements:com.apple.developer.icloud-services)
  containers=$(get Entitlements:com.apple.developer.icloud-container-identifiers)
  if echo "$services" | grep -qxE ' *(CloudDocuments|\*)' && echo "$containers" | grep -qxE ' *(iCloud\.com\.rustyzoo\.game|iCloud\.\*|\*)'; then
    cloud=1
  fi
  [ -n "$(get ProvisionedDevices)" ] || production=1
  rm -f "$profile"
fi
if [ -n "${TEAM_ID:-}" ] || [ -n "$games" ] || [ -n "$cloud" ]; then
  mkdir -p "$out"
  cp "$ent" "$out/store.entitlements"
  ent=$out/store.entitlements
fi
if [ -n "${TEAM_ID:-}" ]; then
  /usr/libexec/PlistBuddy -c "Add :com.apple.application-identifier string $TEAM_ID.com.rustyzoo.game" \
    -c "Add :com.apple.developer.team-identifier string $TEAM_ID" "$ent"
fi
[ -z "$games" ] || /usr/libexec/PlistBuddy -c "Add :$key bool true" "$ent"
if [ -n "$cloud" ]; then
  /usr/libexec/PlistBuddy -c "Merge $here/icloud.entitlements" "$ent"
  [ -z "$production" ] || /usr/libexec/PlistBuddy -c "Add :com.apple.developer.icloud-container-environment string Production" "$ent"
fi
STORE=1 CATEGORY=public.app-category.simulation-games ENTITLEMENTS="$ent" \
  "$here/bundle.sh" target/universal-store/rustyzoo "$version" "$min" "$out" "$identity"
