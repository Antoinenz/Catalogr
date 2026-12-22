#!/usr/bin/env bash
# Starts a debug build made with `--features driver` on the sample library and takes pictures of it in
# screens/. On Linux, run it under xvfb-run with ImageMagick installed: GPUI can't take pictures of
# itself there.
set -euo pipefail
cd "$(dirname "$0")/.."
mkdir -p screens
rm -f screens/*.png
library=$(mktemp -d)
trap 'rm -rf "$library"' EXIT
./target/debug/catalogr --library "$library" --import assets/sample/library.json
export GPUI_KIT_DRIVER=stdin GPUI_KIT_DRIVER_SIZE=1080x700
picture() {
    if [ "$(uname)" != Linux ]; then
        echo "screenshot screens/$1.png"
        return
    fi
    # The software renderer can take a while, and until then the screen is black. The commands before
    # this one may still be running when it isn't any more, so the picture is taken once again.
    for _ in $(seq 20); do
        sleep 2
        import -window root "screens/$1.png"
        if [ "$(wc -c <"screens/$1.png")" -gt 20000 ]; then break; fi
    done
    sleep 2
    import -window root "screens/$1.png"
}
commands() {
    echo "wait 1000"
    echo 'click label:"Extreme PLUS 32 GB, Camera, right side, row 1, slot 1"'
    echo "wait 200"
    picture case
    echo "click label:Underneath"
    echo "wait 200"
    picture underneath
    echo "key secondary-1"
    echo "wait 200"
    picture table
    echo 'click label:"Otis, Video projects, 1 TB"'
    echo "key secondary-n"
    echo "wait 200"
    picture adding
    echo "quit"
}
commands | ./target/debug/catalogr --library "$library"
# A card that has just been plugged in. The drives of this computer are really read first.
plugged() {
    echo "wait 8000"
    picture plugged
    echo "quit"
}
plugged | CATALOGR_PLUG=card:31914983424 ./target/debug/catalogr --library "$library"
for name in case underneath table adding plugged; do
    size=$(wc -c <"screens/$name.png")
    if [ "$size" -lt 20000 ]; then
        echo "screens/$name.png is blank" >&2
        exit 1
    fi
done
