#!/bin/bash
# Opens the built Mac program and plays courses in it, through the accessibility tree that VoiceOver reads.
#   tests/app/mac/check.sh "path/to/OpenStage Track.app" [folder for pictures]
# The terminal needs the Accessibility and Screen Recording permissions in System Settings.
set -euo pipefail
app=$1
pictures=${2:-test-results/mac}
here=$(cd "$(dirname "$0")" && pwd)
work=$(mktemp -d)
mkdir -p "$pictures"

(cd "$here/course" && zip -qr "$work/browser-features.zip" .)
swiftc -o "$work/check" "$here/check.swift"

python3 -m http.server 8799 --bind 127.0.0.1 --directory "$here" >"$work/server.log" 2>&1 &
trap 'kill $! 2>/dev/null; rm -rf "$work"' EXIT

touch "$work/started"
"$work/check" "$app" "$here/../../../test-packages/scorm12/good/single-sco.zip" "$work/browser-features.zip" "$pictures" && exit

echo "Crash reports, if there are any:"
find ~/Library/Logs/DiagnosticReports -name '*.ips' -newer "$work/started" -exec head -c 9000 {} \; 2>/dev/null
exit 1
