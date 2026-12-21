#!/usr/bin/env bash
# Puts the models LL Studio ships (PLAN M9) in DEST:
#   packaging/models/fetch.sh DEST
# - depth planes: Depth Anything V2 Small (Apache-2.0) from the authors'
#   Hugging Face repository at a pinned revision (ll_io::depth);
# - click to select a subject: MobileSAM (Apache-2.0) from the authors'
#   GitHub repository at a pinned commit (ll_io::segment).
# Each file's SHA-256 is checked (the same as the module's MODEL_SHA256)
# and its notice copied beside it. A file already in DEST with the right
# hash is kept. Runs on macOS,
# Linux and Git Bash on Windows.
set -euo pipefail
dest="${1:?dest dir}"
file=depth_anything_v2_vits.pth
revision=03876f8651c73a60fe4c2c48294e09fcb6838fcf
sha256=715fade13be8f229f8a70cc02066f656f2423a59effd0579197bbf57860e1378
url="https://huggingface.co/depth-anything/Depth-Anything-V2-Small/resolve/$revision/$file"
sam_file=mobile_sam.pt
sam_revision=f706ad9c4eb7f219c00d9050e46328518ffb65d2
sam_sha256=6dbb90523a35330fedd7f1d3dfc66f995213d81b29a5ca8108dbcdd4e37d6c2f
sam_url="https://raw.githubusercontent.com/ChaoningZhang/MobileSAM/$sam_revision/weights/$sam_file"
here="$(cd "$(dirname "$0")" && pwd)"
hash_of() {
  if command -v sha256sum >/dev/null; then sha256sum "$1" | cut -d' ' -f1
  else shasum -a 256 "$1" | cut -d' ' -f1; fi
}
mkdir -p "$dest"
fetch() { # file url sha256
  if [ ! -f "$dest/$1" ] || [ "$(hash_of "$dest/$1")" != "$3" ]; then
    curl -fsSL --retry 4 -o "$dest/$1.part" "$2"
    got="$(hash_of "$dest/$1.part")"
    if [ "$got" != "$3" ]; then
      rm -f "$dest/$1.part"
      echo "fetch.sh: $1 has SHA-256 $got, expected $3" >&2
      exit 1
    fi
    mv "$dest/$1.part" "$dest/$1"
  fi
}
fetch "$file" "$url" "$sha256"
fetch "$sam_file" "$sam_url" "$sam_sha256"
cp "$here/NOTICE-depth-anything.txt" "$here/NOTICE-mobilesam.txt" "$dest/"
ls -l "$dest"
