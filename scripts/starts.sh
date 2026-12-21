#!/usr/bin/env bash
# Starts a built app and checks that it is still running ten seconds later.
# Usage: scripts/starts.sh <binary>
set -uo pipefail
log="$(mktemp)"
"$1" >"$log" 2>&1 &
app=$!
for _ in 1 2 3 4 5 6 7 8 9 10; do
    sleep 1
    if ! kill -0 "$app" 2>/dev/null; then
        wait "$app"
        echo "it stopped by itself with code $?" >&2
        cat "$log" >&2
        exit 1
    fi
done
kill "$app" 2>/dev/null
cat "$log"
echo "running after ten seconds"
