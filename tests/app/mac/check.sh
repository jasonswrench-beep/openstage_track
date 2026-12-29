#!/bin/bash
# Opens the built Mac program and plays courses in it, through the accessibility tree that VoiceOver reads.
#   tests/app/mac/check.sh "path/to/OpenStage Track.app" [folder for pictures]
# With WEBSITE set to a folder that holds two certificates and their keys, it also plays lessons on an https website, in
# the program and in the command-line runner. This Mac must trust site.pem, which is for localhost, and not other.pem,
# which is for 127.0.0.1.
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
trap 'kill $(jobs -p) 2>/dev/null; rm -rf "$work"' EXIT

outside=()
if [ -n "${WEBSITE:-}" ]; then
  node "$here/website.ts" "$WEBSITE" &
  for _ in $(seq 50); do [ -f "$WEBSITE/website.xml" ] && break; sleep 0.2; done
  outside=("$WEBSITE/website.xml" "$WEBSITE/popup.xml")
  for course in "${outside[@]}"; do
    "$app/Contents/MacOS/openstage-track-cli" "$course" --scenario first-launch --report "$work/report.json" || {
      cat "$work/report.json"
      failed=1
    }
  done
fi

touch "$work/started"
"$work/check" "$app" "$here/../../../test-packages/scorm12/good/single-sco.zip" "$work/browser-features.zip" "$pictures" ${outside[@]+"${outside[@]}"} && exit ${failed:-0}

echo "Crash reports, if there are any:"
find ~/Library/Logs/DiagnosticReports -name '*.ips' -newer "$work/started" -exec head -c 9000 {} \; 2>/dev/null
exit 1
