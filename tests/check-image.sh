#!/bin/sh
# Exercise the fixture site of WORKSPACE and the website with the static executable of the runtime
# image, offline: check, build and serve each, and for the website also its fork feed IDs and two
# builds that must be the same, as the website's own checks run them.
#
#   sh tests/check-image.sh WORKSPACE WEBSITE RUNTIME SERVE
set -eu
if [ "$#" -ne 4 ]; then
    echo 'usage: sh tests/check-image.sh WORKSPACE WEBSITE RUNTIME SERVE' >&2
    exit 1
fi
workspace=$1
website=$2
runtime=$3
serve=$4
work=$(mktemp -d "${TMPDIR:-/tmp}/edu-image.XXXXXXXX")
server=
cleanup() {
    if [ -n "$server" ]; then docker rm -f "$server" >/dev/null 2>&1 || :; fi
    rm -rf "$work"
}
trap cleanup EXIT
trap 'exit 1' HUP INT TERM

mkdir -p "$work/website/tests"
for input in content layouts static site.yaml urls.yaml; do
    if [ -e "$website/$input" ]; then cp -R "$website/$input" "$work/website/"; fi
done
cp "$(dirname "$0")/check-feed-ids.sh" "$work/website/tests/"
work=$(cd "$work" && pwd -P)
for site in "$(cd "$workspace" && pwd -P)/crates/site/tests/sites/valid" "$work/website"; do
    echo "Testing check, build and serve with $site"
    docker run --rm --read-only --network none --mount "type=bind,src=$site,dst=/site,readonly" \
        "$runtime" check
    docker run --rm --network none --entrypoint sh --mount "type=bind,src=$site,dst=/input,readonly" \
        "$runtime" -ec '
            mkdir /tmp/site && cd /tmp/site
            cp -R /input/. .
            edu-cms ci >&2
            if [ -f tests/check-feed-ids.sh ]; then
                sh tests/check-feed-ids.sh edu-cms >&2
                mv public /tmp/first && edu-cms build >&2 && diff -r /tmp/first public >&2
            fi
            edu-cms build --drafts >&2
            cat public/index.html
        ' > "$work/built"
    test -s "$work/built"
    server=$(docker run --detach --read-only --network none \
        --mount "type=bind,src=$site,dst=/site,readonly" "$serve")
    # Only the client supplies wget. Both containers share the offline loopback interface.
    docker run --rm --network "container:$server" --entrypoint sh "$runtime" -ec '
        for attempt in 1 2 3 4 5; do
            if wget -q -T 2 -O /tmp/home http://127.0.0.1:1111/; then cat /tmp/home; exit 0; fi
            sleep 1
        done
        exit 1
    ' > "$work/served"
    cmp "$work/built" "$work/served"
    docker rm -f "$server" >/dev/null
    server=
done
