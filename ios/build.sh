#!/bin/sh
# Builds RustyZoo.app for the iOS simulator (default) or for a device (`device`), unsigned, into a
# folder (default target/ios). Needs a Mac with Xcode, and `rustup target add aarch64-apple-ios-sim`
# (or `aarch64-apple-ios`). The app holds no game files: the player picks their own folder.
# Usage: ios/build.sh [sim|device] [out-dir]. See docs/ios.md.
set -eu
cd "$(dirname "$0")/.."
kind=${1:-sim}
out=${2:-target/ios}
case $kind in
  sim) target=aarch64-apple-ios-sim; platform=iPhoneSimulator ;;
  device) target=aarch64-apple-ios; platform=iPhoneOS ;;
  *) echo "usage: ios/build.sh [sim|device] [out-dir]" >&2; exit 2 ;;
esac
# rustc targets iOS 10 by default while SDL is built for 14 (ios.cmake): the link then misses
# ___chkstk_darwin. Set here, not in .cargo/config.toml: it would also reach the macOS host build.
: "${IPHONEOS_DEPLOYMENT_TARGET:=14.0}"
export IPHONEOS_DEPLOYMENT_TARGET
cargo build --release --target "$target" --bin rustyzoo
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
app=$out/RustyZoo.app
rm -rf "$app"
mkdir -p "$app"
cp "target/$target/release/rustyzoo" "$app/rustyzoo"
sed -e "s/@VERSION@/$version/g" -e "s/@PLATFORM@/$platform/" ios/Info.plist > "$app/Info.plist"
# The icon files are copied, never resampled (the system scales them).
cp packaging/icon/png/rustyzoo-256.png "$app/icon-256.png"
cp packaging/icon/png/rustyzoo-1024.png "$app/icon-1024.png"
cp packaging/icon/png/ios-120.png "$app/AppIcon60x60@2x.png"
cp packaging/icon/png/ios-152.png "$app/AppIcon76x76@2x~ipad.png"
cp packaging/icon/car/ios/Assets.car "$app/"
printf 'APPL????' > "$app/PkgInfo"
cp LICENSE LICENSE-EXCEPTION "$app/"
cp ios/PrivacyInfo.xcprivacy "$app/PrivacyInfo.xcprivacy"
plutil -lint "$app/Info.plist" "$app/PrivacyInfo.xcprivacy" ios/RustyZoo.entitlements
echo "$app"
