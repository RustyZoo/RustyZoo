#!/usr/bin/env bash
# The player changelog of a release (see CONTRIBUTING.md), run from the repository root.
#   ci/changelog.sh check <version>   fails unless changelog/<version>.en.md and .fr.md exist and have a section
#   ci/changelog.sh notes <version>   the release body: the English notes, then the downloads paragraph
#   ci/changelog.sh feed <version>    the `changelog` array of feed.json: the newest versions (at most 10, and
#                                     a little under 45 KB so the feed stays under the 64 KB older launchers
#                                     accept), each {version, en, fr}; fails like check for <version>
set -euo pipefail
mode=${1:?mode} v=${2:?version}
dir=changelog

check() {
  local f
  for f in "$dir/$1.en.md" "$dir/$1.fr.md"; do
    [ -s "$f" ] || { echo "::error title=Changelog::missing or empty $f" >&2; return 1; }
    grep -q '^## ' "$f" || { echo "::error title=Changelog::$f has no section" >&2; return 1; }
  done
}

case $mode in
  check) check "$v" ;;
  notes)
    check "$v"
    cat "$dir/$v.en.md"
    cat <<TEXT

RustyZoo needs your own copy of the original game's data, or the free trials: the launcher asks on first start.

Downloads:
- Windows: \`rustyzoo-$v-windows-x86_64.zip\` (or \`-aarch64\` for ARM)
- macOS (Apple silicon and Intel, signed and notarized): \`RustyZoo-$v-macos.dmg\`, open it and drag RustyZoo to Applications
- Linux: \`RustyZoo-$v-x86_64.AppImage\`, the \`.flatpak\`, or the \`.tar.gz\` (also for aarch64)

Installed copies offer this update at start (it can be turned off in the launcher). Every package includes the licences of the libraries it is built with.
TEXT
    ;;
  feed)
    check "$v"
    out='[]'
    # Newest first by the numbers of the version (2027.1.101 follows 2026.12.1201).
    for n in $(ls "$dir" | sed -n 's/\.en\.md$//p' | sort -t. -k1,1nr -k2,2nr -k3,3nr | head -10); do
      [ -s "$dir/$n.fr.md" ] || continue
      next=$(jq -c --arg v "$n" --rawfile en "$dir/$n.en.md" --rawfile fr "$dir/$n.fr.md" '. + [{version: $v, en: $en, fr: $fr}]' <<< "$out")
      # The tag's own notes always go in; older ones only while the feed stays small.
      [ "$n" = "$v" ] || [ "${#next}" -lt 45000 ] || break
      out=$next
    done
    printf '%s' "$out"
    ;;
  *) echo "usage: ci/changelog.sh check|notes|feed <version>" >&2; exit 2 ;;
esac
