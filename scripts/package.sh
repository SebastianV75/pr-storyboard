#!/usr/bin/env bash
# Builds the release download for the system it runs on, in dist/, with its checksum:
#
#   Linux   pr-storyboard-<version>-linux-x86_64.tar.gz   (binary and install.sh)
#   macOS   pr-storyboard-<version>-macos-universal.dmg   (app for Apple silicon and Intel)
#
# GitHub Actions runs this same script. Usage: scripts/package.sh
set -euo pipefail
cd "$(dirname "$0")/.."

bin=pr-storyboard
app="PR Storyboard"
bundle_id=dev.sebasval.pr-storyboard
min_macos=13.0

version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
stage=target/package
rm -rf "$stage"
mkdir -p "$stage" dist

case "$(uname -s)" in
Linux)
    name="$bin-$version-linux-$(uname -m)"
    cargo build --release --locked
    mkdir "$stage/$name"
    cp "target/release/$bin" scripts/install.sh "$stage/$name/"
    "$stage/$name/$bin" help > /dev/null
    file="$name.tar.gz"
    tar -C "$stage" -czf "dist/$file" "$name"
    (cd dist && sha256sum "$file" > "$file.sha256")
    ;;
Darwin)
    export MACOSX_DEPLOYMENT_TARGET=$min_macos
    targets=(aarch64-apple-darwin x86_64-apple-darwin)
    rustup target add "${targets[@]}"
    # One build for both, so they share the build scripts and macros and fill every core.
    cargo build --release --locked "${targets[@]/#/--target=}"
    slices=("${targets[@]/%//release/$bin}")
    slices=("${slices[@]/#/target/}")

    contents="$stage/dmg/$app.app/Contents"
    mkdir -p "$contents/MacOS"
    lipo -create "${slices[@]}" -output "$contents/MacOS/$bin"
    cat > "$contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleDevelopmentRegion</key><string>en</string>
  <key>CFBundleDisplayName</key><string>$app</string>
  <key>CFBundleExecutable</key><string>$bin</string>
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
