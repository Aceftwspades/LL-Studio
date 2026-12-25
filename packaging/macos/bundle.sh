#!/usr/bin/env bash
# Builds LL Studio for macOS as a universal (Apple silicon + Intel) app:
#   packaging/macos/bundle.sh VERSION OUT_DIR
# leaves OUT_DIR/LL Studio.app and OUT_DIR/ll-cli, both ad-hoc signed (not
# notarised: see the user guide for opening it the first time), and
# OUT_DIR/ll-studio-VERSION-macos-universal.zip with both. Runs on macOS.
set -euo pipefail
version="${1:?version}"
out="${2:?out dir}"
targets=(aarch64-apple-darwin x86_64-apple-darwin)
for t in "${targets[@]}"; do
  rustup target add "$t" >/dev/null
  cargo build --profile dist --locked --target "$t" -p ll-cli -p ll-app
done
mkdir -p "$out"
app="$out/LL Studio.app"
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
lipo -create -output "$app/Contents/MacOS/ll-studio" \
  "target/aarch64-apple-darwin/dist/ll-studio" "target/x86_64-apple-darwin/dist/ll-studio"
lipo -create -output "$out/ll-cli" \
  "target/aarch64-apple-darwin/dist/ll-cli" "target/x86_64-apple-darwin/dist/ll-cli"
sed "s/@VERSION@/$version/g" packaging/macos/Info.plist > "$app/Contents/Info.plist"
plutil -lint "$app/Contents/Info.plist"
printf 'APPL????' > "$app/Contents/PkgInfo"
# The icon, from the drawing for each size (packaging/icon/draw.py).
iconset="$out/AppIcon.iconset"
rm -rf "$iconset"
mkdir "$iconset"
for pt in 16 32 128 256 512; do
  cp "packaging/macos/icon/$pt.png" "$iconset/icon_${pt}x$pt.png"
  cp "packaging/macos/icon/$((2 * pt)).png" "$iconset/icon_${pt}x$pt@2x.png"
done
iconutil --convert icns --output "$app/Contents/Resources/AppIcon.icns" "$iconset"
rm -r "$iconset"
# The depth model for photo stacks' depth planes (ll_io::depth looks in
# Contents/Resources/models, for the app and for ll-cli beside it).
packaging/models/fetch.sh "$app/Contents/Resources/models"
# Ad-hoc signatures: Apple silicon runs nothing unsigned, and lipo's
# output needs one of its own.
codesign --force --sign - "$out/ll-cli"
codesign --force --deep --sign - "$app"
codesign --verify --deep --strict "$app"
lipo -archs "$app/Contents/MacOS/ll-studio"
"$out/ll-cli" --version
# The zip: the app (with the depth model), the command line and the
# licences, as the Windows zip.
stage="$out/ll-studio-$version"
rm -rf "$stage"
mkdir -p "$stage"
ditto "$app" "$stage/LL Studio.app"
cp "$out/ll-cli" LICENSE-MIT LICENSE-APACHE CHANGELOG.md "$stage/"
cp crates/ll-gen/assets/fonts/OFL.txt "$stage/Inter-OFL.txt"
cp crates/ll-app/assets/fonts/Inter-OFL.txt "$stage/Inter-Variable-OFL.txt"
cp crates/ll-app/assets/fonts/Phosphor-LICENSE.txt "$stage/"
cp crates/ll-gen/assets/licenses/hatviz-BSD-3-Clause.txt "$stage/"
if [ -f "$out/THIRD-PARTY-LICENSES.html" ]; then cp "$out/THIRD-PARTY-LICENSES.html" "$stage/"; fi
( cd "$out" && ditto -c -k --keepParent "ll-studio-$version" "ll-studio-$version-macos-universal.zip" )
shasum -a 256 "$out/ll-studio-$version-macos-universal.zip" | cut -d' ' -f1 > "$out/ll-studio-$version-macos-universal.zip.sha256"
ls -l "$out"
