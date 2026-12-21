#!/usr/bin/env bash
# Starts a debug build made with `--features driver` and takes three pictures of it in screens/.
# On Linux, run it under xvfb-run with ImageMagick installed: GPUI can't take pictures of itself there.
set -euo pipefail
cd "$(dirname "$0")/.."
mkdir -p screens
export GPUI_KIT_DRIVER=stdin GPUI_KIT_DRIVER_SIZE=1080x700
picture() {
    if [ "$(uname)" = Linux ]; then sleep 2; import -window root "screens/$1.png"; else echo "screenshot screens/$1.png"; fi
}
commands() {
    echo "wait 1000"
    picture case
    echo "click label:Underneath"
    echo "wait 200"
    picture underneath
    echo "key secondary-1"
    echo "wait 200"
    picture table
    echo "quit"
}
commands | ./target/debug/catalogr
for name in case underneath table; do test -s "screens/$name.png"; done
