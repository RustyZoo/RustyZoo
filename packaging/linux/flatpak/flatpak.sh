#!/bin/bash
# Builds RustyZoo-<version>-<arch>.flatpak, a single-file bundle. Usage: flatpak.sh <binary> <version> <out-dir>
# The arch is that of the machine. Needs flatpak and flatpak-builder (and the network, for the
# freedesktop runtime from Flathub, installed for the user). The bundle holds the binary, the
# desktop file, the metainfo, the icons and the licence texts; the game's data is never in it.
# Install it with: flatpak install --user RustyZoo-<version>-<arch>.flatpak
set -euo pipefail
bin=$1 version=$2 out=$3
here=$(cd "$(dirname "$0")" && pwd)
root=$here/../../..
png=$here/../../icon/png
arch=$(uname -m)
remote=https://dl.flathub.org/repo/flathub.flatpakrepo
id=com.rustyzoo.game

mkdir -p "$out"
stage=$out/stage
rm -rf "$stage"
payload=$stage/payload
mkdir -p "$payload/icons" "$payload/doc/vendor/nihav" "$payload/doc/fonts"
cp "$bin" "$payload/rustyzoo"
# The icon is named after the app id in a Flatpak.
sed 's/^Icon=rustyzoo$/Icon=com.rustyzoo.game/' "$here/../rustyzoo.desktop" > "$payload/$id.desktop"
sed -e "s/@VERSION@/$version/g" -e "s/@DATE@/$(date -u +%F)/g" \
  "$here/../$id.appdata.xml" > "$payload/$id.metainfo.xml"
for size in 16 32 48 64 128 256 512; do
  cp "$png/rustyzoo-$size.png" "$payload/icons/"
done
# The licences and the source line: the same files and line as the AppImage (appimage.sh) and the
# tarball's Package step in .github/workflows/release.yml, which must list the same ones.
cp "$root/LICENSE" "$root/LICENSE-EXCEPTION" "$root/target/THIRD-PARTY-NOTICES.txt" "$payload/doc/"
cp "$root/vendor/nihav/COPYING" "$payload/doc/vendor/nihav/"
cp "$root/fonts/OFL.txt" "$payload/doc/fonts/"
echo "Source: ${GITHUB_SERVER_URL:-https://github.com}/${GITHUB_REPOSITORY:-}/tree/${GITHUB_SHA:-}" > "$payload/doc/SOURCE.txt"
cp "$here/$id.yml" "$stage/"

desktop-file-validate "$payload/$id.desktop"
appstreamcli validate --no-net "$payload/$id.metainfo.xml"

flatpak remote-add --user --if-not-exists flathub "$remote"
flatpak-builder --user --force-clean --disable-rofiles-fuse --install-deps-from=flathub \
  --default-branch=stable --repo="$out/repo" "$out/build" "$stage/$id.yml"
# --runtime-repo: installing the bundle fetches the runtime from Flathub when it is missing.
flatpak build-bundle --arch="$arch" --runtime-repo="$remote" "$out/repo" \
  "$out/RustyZoo-$version-$arch.flatpak" "$id" stable
