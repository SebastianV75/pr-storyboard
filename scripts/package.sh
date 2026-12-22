#!/usr/bin/env bash
# Builds the release download for the system it runs on, in dist/, with its checksum:
#
#   Linux   twoup-<version>-linux-x86_64.tar.gz   (binary, icon, install.sh and licenses)
#   macOS   twoup-<version>-macos-universal.dmg   (app for Apple silicon and Intel)
#
# GitHub Actions runs this same script. It needs python3 for the licenses. Usage: scripts/package.sh
set -euo pipefail
cd "$(dirname "$0")/.."

bin=twoup
app="Twoup"
bundle_id=dev.sebasval.twoup
min_macos=13.0

# A copy built from source has no download to be replaced with, so only these look for updates.
export TWOUP_RELEASE=1
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
stage=target/package
rm -rf "$stage"
mkdir -p "$stage" dist

case "$(uname -s)" in
Linux)
    name="$bin-$version-linux-$(uname -m)"
    cargo build --release --locked
    mkdir "$stage/$name"
    cp "target/release/$bin" scripts/install.sh assets/icon/twoup.svg LICENSE "$stage/$name/"
    scripts/licenses.py "$stage/$name/licenses" "$(uname -m)-unknown-linux-gnu"
    "$stage/$name/$bin" help > /dev/null
    file="$name.tar.gz"
    tar -C "$stage" -czf "dist/$file" "$name"
    (cd dist && sha256sum "$file" > "$file.sha256")
    ;;
Darwin)
    export MACOSX_DEPLOYMENT_TARGET=$min_macos
    targets=(aarch64-apple-darwin x86_64-apple-darwin)
    rustup target add "${targets[@]}"
    slices=()
    for target in "${targets[@]}"; do
        cargo build --release --locked --target "$target"
        slices+=("target/$target/release/$bin")
    done

    contents="$stage/dmg/$app.app/Contents"
    mkdir -p "$contents/MacOS" "$contents/Resources"
    iconset="$stage/$bin.iconset"
    mkdir "$iconset"
    for size in 16 32 128 256 512; do
        sips -z $size $size assets/icon/twoup.png --out "$iconset/icon_${size}x${size}.png" > /dev/null
        sips -z $((size * 2)) $((size * 2)) assets/icon/twoup.png --out "$iconset/icon_${size}x${size}@2x.png" > /dev/null
    done
    iconutil -c icns "$iconset" -o "$contents/Resources/$bin.icns"
    lipo -create "${slices[@]}" -output "$contents/MacOS/$bin"
    cp LICENSE "$contents/Resources/"
    scripts/licenses.py "$contents/Resources/licenses" "${targets[@]}"
    cat > "$contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleDevelopmentRegion</key><string>en</string>
  <key>CFBundleDisplayName</key><string>$app</string>
  <key>CFBundleExecutable</key><string>$bin</string>
  <key>CFBundleIconFile</key><string>$bin</string>
  <key>CFBundleIdentifier</key><string>$bundle_id</string>
  <key>CFBundleInfoDictionaryVersion</key><string>6.0</string>
  <key>CFBundleName</key><string>$app</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>$version</string>
  <key>CFBundleVersion</key><string>$version</string>
  <key>LSApplicationCategoryType</key><string>public.app-category.developer-tools</string>
  <key>LSMinimumSystemVersion</key><string>$min_macos</string>
  <key>NSHighResolutionCapable</key><true/>
</dict>
</plist>
PLIST
    plutil -lint "$contents/Info.plist"
    # Ad-hoc signature: enough to run on Apple silicon, but not notarized, so macOS asks the
    # first time. Notarizing needs a paid Apple Developer account.
    codesign --force --sign - "$stage/dmg/$app.app"
    codesign --verify --strict "$stage/dmg/$app.app"
    lipo "$contents/MacOS/$bin" -verify_arch arm64 x86_64
    "$contents/MacOS/$bin" help > /dev/null

    ln -s /Applications "$stage/dmg/Applications"
    file="$bin-$version-macos-universal.dmg"
    hdiutil create -volname "$app" -srcfolder "$stage/dmg" -format UDZO -ov "dist/$file"
    (cd dist && shasum -a 256 "$file" > "$file.sha256")
    ;;
*)
    echo "No package for $(uname -s)." >&2
    exit 1
    ;;
esac

ls -lh "dist/$file"
