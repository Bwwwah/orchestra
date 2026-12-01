#!/bin/sh
# First half of the Mac build (see packaging/build-macos.sh): compiles Orchestra and RTK,
# one program per kind of Mac. packaging/package-macos.sh then makes the app from them.
#
# Usage, from the app folder:  sh packaging/compile-macos.sh [target…]
#   no target: both kinds, aarch64-apple-darwin (Apple chip) and x86_64-apple-darwin (Intel).
# Result, for each target: <target>/release/orchestra in cargo's folder (target/, or
# CARGO_TARGET_DIR), and target/rtk/<target>/rtk (not with ORCHESTRA_NO_RTK=1).
set -e
cd "$(dirname "$0")/.."

[ $# -gt 0 ] || set -- aarch64-apple-darwin x86_64-apple-darwin

for t in "$@"; do
  echo "Compilation d'Orchestra pour ${t}…"
  cargo build --release --target "$t"
done

# RTK (rtk-oss, Apache-2.0, without its BUSL engine): Orchestra's autonomous sessions shorten
# the AI's command outputs with it. Skipped by the script itself with ORCHESTRA_NO_RTK=1.
sh packaging/build-rtk.sh "$@"
