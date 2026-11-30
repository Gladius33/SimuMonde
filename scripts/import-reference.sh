#!/usr/bin/env bash
set -Eeuo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
archive="$(realpath "${1:?Usage: bash scripts/import-reference.sh /path/SimuMonde-v0.4.126.zip}")"
printf '%s  %s\n' 0374af4cd519e4f7ca418e4195db2d2531a28514716848392260219ad1cf23ab "$archive" | sha256sum -c -
dest="$ROOT/reference/javascript"
[[ ! -e "$dest" ]] || { echo "Reference already exists; refusing overwrite" >&2; exit 1; }
tmp="$(mktemp -d)"
trap 'rm -rf -- "$tmp"' EXIT
unzip -q "$archive" -d "$tmp"
mkdir -p "$ROOT/reference"
mv "$tmp/SimuMonde-v0.4.126" "$dest"
echo "Reference extracted; review before committing publicly."
