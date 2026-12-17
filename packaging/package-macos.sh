#!/bin/sh
# Second half of the Mac build (see packaging/build-macos.sh): joins the programs of both kinds
# of Mac, makes "Orchestra.app", signs it, notarizes it and packs it. Compiles nothing: the
# programs are the ones packaging/compile-macos.sh leaves (or copies of them at the same
# places, even without their "executable" permission).
#
# Usage, from the app folder:  sh packaging/package-macos.sh
# Result: dist/Orchestra-<version>-macOS.dmg and dist/Orchestra-<version>-macOS.zip
set -e
cd "$(dirname "$0")/.."

VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
APP="dist/Orchestra/Orchestra.app"
BUILD="${CARGO_TARGET_DIR:-target}"
ARM="$BUILD/aarch64-apple-darwin/release/orchestra"
INTEL="$BUILD/x86_64-apple-darwin/release/orchestra"
RTK_ARM="target/rtk/aarch64-apple-darwin/rtk"
RTK_INTEL="target/rtk/x86_64-apple-darwin/rtk"

# Everything must be there before the previous dist/ is removed.
need() {
  [ -f "$1" ] || { echo "package-macos.sh : programme absent : $1 (lancez d'abord sh packaging/compile-macos.sh)." >&2; exit 1; }
}
need "$ARM"
need "$INTEL"
if [ "${ORCHESTRA_NO_RTK:-0}" != "1" ]; then
  need "$RTK_ARM"
  need "$RTK_INTEL"
fi

rm -rf dist
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"

# One program for both kinds of Mac: join <name> <Apple chip program> <Intel program>.
# Stops if the result doesn't run on both.
join() {
  lipo -create -output "$APP/Contents/MacOS/$1" "$2" "$3"
  # One architecture per call: some versions of lipo refuse two at once.
  for arch in arm64 x86_64; do
    lipo "$APP/Contents/MacOS/$1" -verify_arch "$arch" || {
      echo "package-macos.sh : $1 n'est pas universel (architecture $arch absente)." >&2
      exit 1
    }
  done
  chmod 755 "$APP/Contents/MacOS/$1"
  echo "$1 universel : $(lipo -archs "$APP/Contents/MacOS/$1")"
}
join orchestra "$ARM" "$INTEL"

# RTK next to the program, with its licence. Left out with ORCHESTRA_NO_RTK=1.
if [ "${ORCHESTRA_NO_RTK:-0}" != "1" ]; then
  join rtk "$RTK_ARM" "$RTK_INTEL"
  cp packaging/licenses/LICENCES-TIERCES.txt packaging/licenses/rtk-LICENSE.txt "$APP/Contents/Resources/"
fi

# The fonts embedded in the program (SIL OFL 1.1): their licences go with the app.
cp assets/fonts/OFL-*.txt "$APP/Contents/Resources/"

sed "s/__VERSION__/$VERSION/g" packaging/Info.plist > "$APP/Contents/Info.plist"
printf 'APPL????' > "$APP/Contents/PkgInfo"

# Icon: every size macOS asks for, in assets/AppIcon.icns (transparent background).
cp assets/AppIcon.icns "$APP/Contents/Resources/AppIcon.icns"

cp packaging/LISEZMOI.txt "dist/Orchestra/LISEZMOI.txt"

# Signature: always the same identity (certificate) and the same bundle identifier, so that
# macOS keeps the permissions after an update; ad hoc with a warning when no certificate is
# given. See packaging/sign-macos.sh and docs/permissions-macos.md.
sh packaging/sign-macos.sh "$APP"
# Notarization by Apple (Developer ID only, when APPLE_ID… are given): the .zip and the
# .dmg below then hold the stapled app.
sh packaging/notarize-macos.sh "$APP"

ditto -c -k --norsrc --keepParent "dist/Orchestra" "dist/Orchestra-$VERSION-macOS.zip"

# Disk image: the app next to a shortcut to Applications.
DMG_DIR="dist/dmg"
mkdir -p "$DMG_DIR"
cp -R "$APP" "$DMG_DIR/"
ln -s /Applications "$DMG_DIR/Applications"
hdiutil create -volname Orchestra -srcfolder "$DMG_DIR" -ov -format UDZO "dist/Orchestra-$VERSION-macOS.dmg" >/dev/null
rm -rf "$DMG_DIR"

echo "Prêt : dist/Orchestra-$VERSION-macOS.dmg (et .zip)"
