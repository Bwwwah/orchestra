#!/bin/sh
# Builds "Orchestra.app" for every recent Mac (Apple chip and Intel) and a .zip to send.
# Usage, from the app folder:  sh packaging/build-macos.sh
# Result: dist/Orchestra-<version>-macOS.dmg (to install: open, drag onto Applications)
#         dist/Orchestra-<version>-macOS.zip (what the app's own updates download)
# In two halves, each of which can also run on its own: the compilation, then the app made
# from the compiled programs (assembled, signed, notarized, packed).
set -e
cd "$(dirname "$0")/.."

sh packaging/compile-macos.sh
sh packaging/package-macos.sh
