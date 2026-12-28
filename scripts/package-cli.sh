#!/usr/bin/env bash
set -euo pipefail

if [[ $# -ne 3 ]]; then
  echo "usage: $0 <rust-target> <path-to-built-ind> <output-directory>" >&2
  exit 2
fi

target="$1"
binary="$2"
output_dir="$3"

if [[ ! -f "$binary" ]]; then
  echo "no binary at $binary" >&2
  exit 2
fi

repo_root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
# No version in the name, so a link to the latest release's file keeps working.
name="ind-$target"

mkdir -p "$output_dir"
staging="$(mktemp -d)"
trap 'rm -rf "$staging"' EXIT
mkdir "$staging/$name"
cp "$repo_root/LICENSE" "$staging/$name/"

if [[ "$target" == *windows* ]]; then
  cp "$binary" "$staging/$name/ind.exe"
  archive="$name.zip"
  (cd "$staging" && 7z a "$archive" "$name" > /dev/null)
else
  cp "$binary" "$staging/$name/ind"
  archive="$name.tar.gz"
  # Keeps macOS resource files and attributes out, which GNU tar warns about.
  COPYFILE_DISABLE=1 tar --no-xattrs -C "$staging" -czf "$staging/$archive" "$name"
fi
mv "$staging/$archive" "$output_dir/"

cd "$output_dir"
if command -v sha256sum > /dev/null; then
  sha256sum "$archive" > "$archive.sha256"
else
  shasum -a 256 "$archive" > "$archive.sha256"
fi
echo "$output_dir/$archive"
