#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
out="${RBAY_DIST:-dist}"
export PATH="$HOME/.cargo/bin:$PATH"
export RUSTFLAGS="${RUSTFLAGS:-} --remap-path-prefix=$HOME=/builder --remap-path-prefix=$PWD=/src/rbay"
cargo build --release --locked -j "${CARGO_BUILD_JOBS:-6}"
bundle="$out/RBay.app/Contents"
icons="target/RBay.iconset"
mkdir -p "$bundle"/{MacOS,Resources} "$icons"
cp assets/Info.plist "$bundle/"
plutil -lint "$bundle/Info.plist"
# macOS reads permission text from the app bundle, before GPUI starts.
for file in locales/*.json; do
    tag=$(basename "$file" .json)
    [[ "$tag" != languages ]] || continue
    localized="$bundle/Resources/$tag.lproj"
    mkdir -p "$localized"
    plutil -extract local_network raw "$file" >/dev/null
    plutil -create xml1 "$localized/InfoPlist.strings"
    plutil -insert NSLocalNetworkUsageDescription -string "$(plutil -extract local_network raw "$file")" "$localized/InfoPlist.strings"
    plutil -lint "$localized/InfoPlist.strings" >/dev/null
done
sips -s format png assets/mark.svg --out target/mark.png >/dev/null
for n in 16 32 128 256 512; do
    sips -z "$n" "$n" target/mark.png --out "$icons/icon_${n}x${n}.png" >/dev/null
    sips -z $((n*2)) $((n*2)) target/mark.png --out "$icons/icon_${n}x${n}@2x.png" >/dev/null
done
iconutil -c icns "$icons" -o "$bundle/Resources/RBay.icns"
install -m 755 target/release/rbay "$bundle/MacOS/RBay"
codesign --force --sign - --identifier app.rbay.monitor --timestamp=none "$out/RBay.app"
codesign --verify --strict --verbose=2 "$out/RBay.app"
