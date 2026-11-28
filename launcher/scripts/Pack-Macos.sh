#!/bin/sh
set -eu

root=$(CDPATH='' cd -- "$(dirname -- "$0")/../.." && pwd)
executable=${1:-"$root/out/launcher/cargo/release/lollipop-launcher"}
app=${2:-"$root/out/launcher/Lollipop Chainsaw Launcher.app"}

if [ "$(uname -s)" != Darwin ]; then
    echo 'macOS packaging requires sips and iconutil on macOS.' >&2
    exit 1
fi
if [ ! -f "$executable" ]; then
    echo "Build the release launcher first: $executable" >&2
    exit 1
fi

mkdir -p "$root/out/launcher" "$app/Contents/MacOS" "$app/Contents/Resources"
work=$(mktemp -d "$root/out/launcher/macos-package.XXXXXX")
trap 'rm -rf "$work"' EXIT
iconset="$work/lollipop.iconset"
mkdir "$iconset"
for size in 16 32 128 256 512; do
    sips -z "$size" "$size" "$root/launcher/assets/lollipop.png" --out "$iconset/icon_${size}x${size}.png" >/dev/null
    retina=$((size * 2))
    sips -z "$retina" "$retina" "$root/launcher/assets/lollipop.png" --out "$iconset/icon_${size}x${size}@2x.png" >/dev/null
done
iconutil -c icns "$iconset" -o "$app/Contents/Resources/lollipop.icns"

launcher_version=$(tr -d '\r\n' < "$root/launcher/VERSION")
cat > "$work/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleName</key><string>Lollipop Chainsaw Launcher</string>
    <key>CFBundleDisplayName</key><string>Lollipop Chainsaw Launcher</string>
    <key>CFBundleIdentifier</key><string>dev.kxrxh.lollipop-launcher</string>
    <key>CFBundleExecutable</key><string>lollipop-launcher</string>
    <key>CFBundlePackageType</key><string>APPL</string>
    <key>CFBundleIconFile</key><string>lollipop.icns</string>
    <key>CFBundleShortVersionString</key><string>$launcher_version</string>
    <key>CFBundleVersion</key><string>$launcher_version</string>
    <key>NSHighResolutionCapable</key><true/>
</dict>
</plist>
EOF
plutil -lint "$work/Info.plist" >/dev/null
mv "$work/Info.plist" "$app/Contents/Info.plist"
# Replace the file rather than modifying an executable mapped by an open preview.
cp -p "$executable" "$app/Contents/MacOS/lollipop-launcher.new"
mv "$app/Contents/MacOS/lollipop-launcher.new" "$app/Contents/MacOS/lollipop-launcher"
touch "$app"
printf '%s\n' "$app"
