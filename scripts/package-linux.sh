#!/usr/bin/env bash
set -euo pipefail

root=$(git -C "$(dirname "$0")/.." rev-parse --show-toplevel)
version=${1:-}
binary=${2:-}
output=${3:-}
if [[ ! "$version" =~ ^([0-9]+\.[0-9]+\.[0-9]+|nightly-[0-9a-f]{7})$ || -z "$binary" || -z "$output" ]]; then
  echo "Usage: $0 <version-or-nightly-sha> <native-binary> <output-directory>" >&2
  exit 1
fi
for tool in curl sha256sum realpath dpkg-deb; do
  command -v "$tool" >/dev/null || { echo "Required packaging tool is missing: $tool" >&2; exit 1; }
done
[[ -x "$binary" ]] || { echo "Native binary is not executable: $binary" >&2; exit 1; }
mkdir -p "$output"
output=$(realpath -e -- "$output")
deb_version=$version
if [[ "$version" == nightly-* ]]; then
  deb_version="0.0.0~${version#nightly-}"
fi

work=$(mktemp -d "${TMPDIR:-/tmp}/penguindb-linux-package.XXXXXXXX")
trap 'rm -rf -- "$work"' EXIT

appdir="$work/AppDir"
mkdir -p "$appdir/usr/share/metainfo"
cp -- "$binary" "$work/penguindb-desktop"
cp -- "$root/icons/128x128.png" "$work/dev.jangalek.penguindb.png"
cp -- "$root/flatpak/dev.jangalek.penguindb.metainfo.xml" "$appdir/usr/share/metainfo/dev.jangalek.penguindb.appdata.xml"

curl --fail --location --retry 3 \
  https://github.com/linuxdeploy/linuxdeploy/releases/download/continuous/linuxdeploy-x86_64.AppImage \
  --output "$work/linuxdeploy.AppImage"
echo "36afdc02a991409fc418c110ecc23b1d0e89b792b437551d64a165c585efb0a1  $work/linuxdeploy.AppImage" | sha256sum --check
curl --fail --location --retry 3 \
  https://github.com/AppImage/AppImageKit/releases/download/continuous/appimagetool-x86_64.AppImage \
  --output "$work/appimagetool.AppImage"
echo "b90f4a8b18967545fda78a445b27680a1642f1ef9488ced28b65398f2be7add2  $work/appimagetool.AppImage" | sha256sum --check
chmod +x "$work/linuxdeploy.AppImage" "$work/appimagetool.AppImage"

APPIMAGE_EXTRACT_AND_RUN=1 "$work/linuxdeploy.AppImage" \
  --appdir "$appdir" \
  --desktop-file "$root/flatpak/dev.jangalek.penguindb.desktop" \
  --icon-file "$work/dev.jangalek.penguindb.png" \
  --executable "$work/penguindb-desktop"
ARCH=x86_64 APPIMAGE_EXTRACT_AND_RUN=1 "$work/appimagetool.AppImage" \
  "$appdir" "$output/PenguinDB_${version}_x86_64.AppImage"

deb="$work/deb"
mkdir -p "$deb/DEBIAN" "$deb/usr/bin" "$deb/usr/share/applications" "$deb/usr/share/icons/hicolor/128x128/apps" "$deb/usr/share/metainfo"
cp -- "$binary" "$deb/usr/bin/penguindb-desktop"
cp -- "$root/flatpak/dev.jangalek.penguindb.desktop" "$deb/usr/share/applications/"
cp -- "$root/icons/128x128.png" "$deb/usr/share/icons/hicolor/128x128/apps/dev.jangalek.penguindb.png"
cp -- "$root/flatpak/dev.jangalek.penguindb.metainfo.xml" "$deb/usr/share/metainfo/"
cat > "$deb/DEBIAN/control" <<EOF
Package: penguin-db
Version: $deb_version
Architecture: amd64
Maintainer: PenguinDB <info@jangalek.dev>
Depends: libdbus-1-3, libgl1, libwayland-client0, libx11-6, libxcursor1, libxi6, libxkbcommon0, libxrandr2, xdg-utils, libmpv2 | libmpv1, yt-dlp
Description: Linux gaming compatibility companion
 Desktop companion for PenguinDB. Browse Linux game compatibility reports and manage launchers, runners and environment profiles.
EOF
dpkg-deb --build --root-owner-group "$deb" "$output/PenguinDB_${version}_amd64.deb"
