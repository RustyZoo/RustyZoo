#!/bin/bash
# Packs game installs, one per language, for the web page's `?files=` mode (see docs/web.md):
#   <out>/blobs/<sha1>        each distinct file content once
#   <out>/<code>/files.txt    `<size> <sha1> <path>` for that language's install
#   <out>/langs.txt           `<code> <display name>`
# usage: web/pack-langs.sh <out-dir> <code>=<install-dir> ...   (a name with spaces: <code>:<name>=<dir>)
# Only the files the web import needs (the filter of `install::needed`). Blobs are hard links to the
# install when on the same file system, copies otherwise. For a private server: the game files never
# go to git or CI.
set -eu
[ $# -ge 2 ] || { echo "usage: $0 <out-dir> <code>=<install-dir> ..." >&2; exit 2; }
out=$1; shift
mkdir -p "$out/blobs"

# install::needed, for a path relative to the install.
needed() {
  local p=${1,,} name=${1,,} folder= first
  case $p in */*) name=${p##*/}; folder=${p%/*};; esac
  first=${p%%/*}
  [ -n "$name" ] || return 1
  if [ -n "$folder" ] && { [ "$first" = directx ] || [ "$first" = "saved games" ]; }; then return 1; fi
  local ext=; case $name in *.*) ext=${name##*.};; esac
  case $ext in
    pdf|rtf|wmv) return 1;;
    exe) [ -z "$folder" ] && { [ "$name" = zoo.exe ] || [ "$name" = zoodemo.exe ]; };;
    dll) [ -z "$folder" ] && case $name in lang*|res*) true;; *) false;; esac;;
    *) return 0;;
  esac
}

: > "$out/langs.txt"
for arg in "$@"; do
  spec=${arg%%=*}; dir=${arg#*=}
  code=${spec%%:*}; label=$code
  case $code in en) label=English;; fr) label=Français;; de) label=Deutsch;; es) label=Español;; it) label=Italiano;; nl) label=Nederlands;; zh) label=中文;; esac
  case $spec in *:*) label=${spec#*:};; esac
  # The install is the folder of zoo.ini or zoodemo.ini (the shortest such path), as in the import.
  ini=$(cd "$dir" && find . -type f \( -iname zoo.ini -o -iname zoodemo.ini \) | awk '{print length, $0}' | sort -n | head -n1 | cut -d' ' -f2-)
  [ -n "$ini" ] || { echo "$code: no zoo.ini in $dir" >&2; exit 1; }
  top=$dir/$(dirname "$ini")
  mkdir -p "$out/$code"
  : > "$out/$code/files.txt"
  while IFS= read -r -d '' f; do
    needed "$f" || continue
    sum=$(sha1sum "$top/$f"); sum=${sum%% *}
    [ -e "$out/blobs/$sum" ] || ln "$top/$f" "$out/blobs/$sum" 2>/dev/null || cp "$top/$f" "$out/blobs/$sum"
    printf '%s %s %s\n' "$(stat -c %s "$top/$f")" "$sum" "$f" >> "$out/$code/files.txt"
  done < <(cd "$top" && find . -type f -printf '%P\0' | sort -z)
  echo "$code $label" >> "$out/langs.txt"
  echo "$code: $(wc -l < "$out/$code/files.txt") files" >&2
done
du -sh --apparent-size "$out" >&2
