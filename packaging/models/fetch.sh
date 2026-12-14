#!/usr/bin/env bash
# Puts the depth model LL Studio ships (PLAN M9's depth planes) in DEST:
#   packaging/models/fetch.sh DEST
# Downloads Depth Anything V2 Small (Apache-2.0) from the authors'
# Hugging Face repository at a pinned revision, checks its SHA-256 (the
# same as ll_io::depth::MODEL_SHA256), and copies its notice beside it.
# A file already in DEST with the right hash is kept. Runs on macOS,
# Linux and Git Bash on Windows.
set -euo pipefail
dest="${1:?dest dir}"
file=depth_anything_v2_vits.pth
revision=03876f8651c73a60fe4c2c48294e09fcb6838fcf
sha256=715fade13be8f229f8a70cc02066f656f2423a59effd0579197bbf57860e1378
url="https://huggingface.co/depth-anything/Depth-Anything-V2-Small/resolve/$revision/$file"
here="$(cd "$(dirname "$0")" && pwd)"
hash_of() {
  if command -v sha256sum >/dev/null; then sha256sum "$1" | cut -d' ' -f1
  else shasum -a 256 "$1" | cut -d' ' -f1; fi
}
mkdir -p "$dest"
if [ ! -f "$dest/$file" ] || [ "$(hash_of "$dest/$file")" != "$sha256" ]; then
  curl -fsSL --retry 4 -o "$dest/$file.part" "$url"
  got="$(hash_of "$dest/$file.part")"
  if [ "$got" != "$sha256" ]; then
    rm -f "$dest/$file.part"
    echo "fetch.sh: $file has SHA-256 $got, expected $sha256" >&2
    exit 1
  fi
  mv "$dest/$file.part" "$dest/$file"
fi
cp "$here/NOTICE-depth-anything.txt" "$dest/"
ls -l "$dest"
