#!/bin/sh
# Tauri runs this before it packs the Mac app, because it prepares only the main program itself, not the command-line
# runner that goes into the same app.
set -e

cd "$(dirname "$0")/target"
if [ "$TAURI_ENV_DEBUG" = "true" ]; then profile=debug; else profile=release; fi
program="$profile/openstage-track-cli"

# For an app that runs on both Apple and Intel Macs, join the two builds of the runner.
if [ "$TAURI_ENV_TARGET_TRIPLE" = "universal-apple-darwin" ]; then
  lipo -create -output "universal-apple-darwin/$program" "aarch64-apple-darwin/$program" "x86_64-apple-darwin/$program"
fi

# Tauri signs the main program first, and codesign refuses that while the runner beside it has no signature at all. So
# give the runner a passing one, without a certificate. Tauri then replaces it with the real one.
for built in "$TAURI_ENV_TARGET_TRIPLE/$program" "$program"; do
  if [ -f "$built" ]; then codesign --force --sign - "$built"; fi
done
