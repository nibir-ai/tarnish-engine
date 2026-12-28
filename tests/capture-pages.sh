#!/usr/bin/env bash
# Run from any directory. Only the local JS fixture gets script permission.
set -euo pipefail
cd "$(dirname "$0")/.."
dest=${1:-target/page-audit}
mkdir -p "$dest"
dest=$(realpath "$dest")
if [[ "$dest" == "$PWD/tests/audit" ]]; then
    echo 'Choose a new directory to preserve the audit baseline.' >&2
    exit 1
fi
mkdir -p "$dest"/{tarnished,chromium,metadata}
cargo build --locked -p tarnish
browser=${CHROMIUM:-chromium}
"$browser" --version
target/debug/tarnish --version
profile=$(mktemp -d)
trap 'find "$profile" -depth -delete' EXIT
for page in tests/pages/*.html; do
    name=$(basename "$page" .html)
    args=()
    if [[ "$name" == 10-basic-js ]]; then args+=(--scripts); fi
    target/debug/tarnish "$page" --no-site-workarounds --size 960x720 "${args[@]}" --dump --network \
        --screenshot "$dest/tarnished/$name.png" >"$dest/metadata/$name.json" 2>"$dest/metadata/$name.log"
    "$browser" --headless --disable-gpu --disable-background-networking --no-first-run \
        --no-default-browser-check --user-data-dir="$profile" --force-device-scale-factor=1 \
        --window-size=960,720 --screenshot="$dest/chromium/$name.png" \
        "file://$(realpath "$page")" >"$dest/metadata/$name-chromium.log" 2>&1
    for engine in tarnished chromium; do
        file="$dest/$engine/$name.png"
        [[ $(magick identify -format '%wx%h' "$file") == 960x720 ]] || exit 1
    done
    printf 'Captured %s\n' "$name"
done
