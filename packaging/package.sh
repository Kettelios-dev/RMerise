#!/usr/bin/env bash
# macOS / Linux : crée l'archive à partir d'un binaire déjà compilé.
# Usage : packaging/package.sh macos <binaire>   -> Rmerise-<v>-macos.zip (Rmerise.app)
#         packaging/package.sh linux <binaire>   -> Rmerise-<v>-linux-x64.tar.gz
set -euo pipefail
cd "$(dirname "$0")/.."
os="$1"; bin="$2"
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
out=target/package; mkdir -p "$out"
case "$os" in
  macos)
    app="$out/Rmerise.app"; rm -rf "$app"
    mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
    cp "$bin" "$app/Contents/MacOS/rmerise"; chmod +x "$app/Contents/MacOS/rmerise"
    sed "s/VERSION/$version/g" packaging/macos/Info.plist > "$app/Contents/Info.plist"
    cp -R skins "$app/Contents/Resources/"
    cp assets/icon.icns "$app/Contents/Resources/rmerise.icns"
    cp README.md "$app/Contents/Resources/"
    (cd "$out" && rm -f "Rmerise-$version-macos.zip" && ditto -c -k --keepParent Rmerise.app "Rmerise-$version-macos.zip")
    echo "$out/Rmerise-$version-macos.zip" ;;
  linux)
    name="Rmerise-$version-linux-x64"; stage="$out/$name"; rm -rf "$stage"; mkdir -p "$stage"
    cp "$bin" "$stage/rmerise"; chmod +x "$stage/rmerise"
    cp -R skins README.md packaging/linux/rmerise.desktop "$stage/"
    cp assets/icon.png "$stage/rmerise.png"
    tar -C "$out" -czf "$out/$name.tar.gz" "$name"
    echo "$out/$name.tar.gz" ;;
  *) echo "os inconnu : $os" >&2; exit 1 ;;
esac
