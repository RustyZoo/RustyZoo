#!/bin/bash
# Builds the drag-to-Applications disk image. Usage: dmg.sh <RustyZoo.app> <version> <out.dmg> [identity]
# Needs macOS and dmgbuild: pip install -r packaging/macos/dmg/requirements.txt. The layout (icon places, window,
# background) is set by settings.py without a Finder session. identity is a codesign identity (Developer ID
# Application); the default `-` leaves the image unsigned. release.yml notarises and staples the result
# (xcrun notarytool submit <dmg> --wait; xcrun stapler staple <dmg>).
set -euo pipefail
app=$1 version=$2 out=$3 identity=${4:--}
here=$(cd "$(dirname "$0")" && pwd)
[ -d "$app/Contents" ] || { echo "dmg.sh: $app is not an app" >&2; exit 1; }
rm -f "$out"
dmgbuild -s "$here/settings.py" -D "here=$here" -D "app=$(cd "$(dirname "$app")" && pwd)/$(basename "$app")" "RustyZoo $version" "$out"
if [ "$identity" != - ]; then
  codesign --force --timestamp -s "$identity" "$out"
  codesign --verify --strict "$out"
fi
hdiutil verify "$out"
