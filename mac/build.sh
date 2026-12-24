#!/bin/sh
# Builds mac/build/Mecha.app, the control window. Needs Xcode 26 or newer. The page in panel/ is read when the app starts, not built in.
set -eu
mac=$(cd "$(dirname "$0")" && pwd)
root=$(dirname "$mac")
app="$mac/build/Mecha.app"
new="$mac/build/Mecha.app.new"

swift build --package-path "$mac" -c release --product Mecha
bin=$(swift build --package-path "$mac" -c release --show-bin-path)

rm -rf "$new"
mkdir -p "$new/Contents/MacOS" "$new/Contents/Resources"
cp "$bin/Mecha" "$new/Contents/MacOS/Mecha"
cp "$mac/Info.plist" "$new/Contents/Info.plist"
cp "$root/assets/icon/icon.icns" "$new/Contents/Resources/icon.icns"
# Where to find the backend when the app is moved away, and node when it is not in a usual place.
plutil -insert MechaRoot -string "$root" "$new/Contents/Info.plist"
node=$(command -v node || true)
[ -z "$node" ] || plutil -insert MechaNode -string "$node" "$new/Contents/Info.plist"
codesign --force --sign - "$new"

rm -rf "$app"
mv "$new" "$app"
touch "$app" # so that the Finder and the Dock notice a new icon
echo "$app"
