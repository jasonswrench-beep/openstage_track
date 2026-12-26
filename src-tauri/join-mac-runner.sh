#!/bin/sh
# Tauri runs this before it packs the Mac app. For an app that runs on both Apple and Intel Macs, Tauri joins the two
# builds of the main program only. This joins the two builds of the command-line runner in the same way.
set -e

[ "$TAURI_ENV_TARGET_TRIPLE" = "universal-apple-darwin" ] || exit 0

cd "$(dirname "$0")/target"
if [ "$TAURI_ENV_DEBUG" = "true" ]; then profile=debug; else profile=release; fi
program="$profile/openstage-track-cli"
lipo -create -output "universal-apple-darwin/$program" "aarch64-apple-darwin/$program" "x86_64-apple-darwin/$program"
