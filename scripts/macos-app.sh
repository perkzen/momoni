#!/bin/bash
# Build the same local app bundle each time. Launch Services reuses its running instance.
set -euo pipefail
cd "$(dirname "$0")/.."
# A local fingerprint keeps Keychain's app identity stable across rebuilds.
# Never guess a team or silently change signatures if a configured key expires.
identity=-
if [[ -e .git ]]; then
    identity=$(git config --local --default - --get momoni.signingIdentity)
    if [[ "$identity" != - && ! "$identity" =~ ^[[:xdigit:]]{40}$ ]]; then
        echo "Set momoni.signingIdentity to the 40-digit fingerprint from security find-identity -v -p codesigning." >&2
        exit 1
    fi
fi
version=$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml)
cargo build --release --locked
root="$PWD/target"
app="$root/Momoni.app"
stage=$(mktemp -d "$root/macos.XXXXXX")
trap 'rm -rf "$stage"' EXIT
contents="$stage/Momoni.app/Contents"
icons="$stage/Momoni.iconset"
mkdir -p "$contents/MacOS" "$contents/Resources" "$icons"
for points in 16 32 128 256 512; do
    for scale in 1 2; do
        size=$((points * scale))
        name="icon_${points}x${points}"
        if [ "$scale" = 2 ]; then name="${name}@2x"; fi
        sips -z "$size" "$size" assets/Momoni.png --out "$icons/$name.png" >/dev/null
    done
done
iconutil -c icns "$icons" -o "$contents/Resources/Momoni.icns"
cp "$root/release/momoni" "$contents/MacOS/Momoni"
cp "$root/release/momoni-mcp" "$contents/MacOS/momoni-mcp"
cat > "$contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>CFBundleExecutable</key><string>Momoni</string>
  <key>CFBundleName</key><string>Momoni</string>
  <key>CFBundleIdentifier</key><string>com.domen.momoni</string>
  <key>CFBundleIconFile</key><string>Momoni.icns</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>$version</string>
  <key>CFBundleVersion</key><string>1</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>LSMultipleInstancesProhibited</key><true/>
</dict></plist>
PLIST
codesign --force --sign "$identity" --identifier com.domen.momoni.mcp "$contents/MacOS/momoni-mcp"
codesign --force --sign "$identity" "$stage/Momoni.app"
codesign --verify --strict "$stage/Momoni.app"
if [ -e "$app" ]; then mv "$app" "$stage/previous.app"; fi
mv "$stage/Momoni.app" "$app"
if [ "${1:-}" != "--build-only" ]; then open "$app"; fi
