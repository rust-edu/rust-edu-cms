#!/bin/sh
# Clone the website that this generator builds, or bring a clone made by this script up to date:
#
#   sh scripts/fetch-website.sh DIR REPOSITORY REF
#
# DIR holds only the latest commit of REF, detached. The checks copy the site before building it,
# so its files stay as fetched.
set -eu
if [ "$#" -ne 3 ]; then
    echo 'usage: sh scripts/fetch-website.sh DIR REPOSITORY REF' >&2
    exit 1
fi
dir=$1
repo=$2
ref=$3

# Use the repository in DIR, even when a Git hook has set GIT_DIR for its own.
# shellcheck disable=SC2046 # one variable name per word
unset $(git rev-parse --local-env-vars 2>/dev/null) 2>/dev/null || :

# GitHub serves SHA-1 repositories only, so the clone is one too, whatever init.defaultObjectFormat
# says; a clone of another format, or a damaged one, starts again. The check names the clone's own
# .git: with `git -C`, a damaged clone would answer for the repository around DIR, and the checkout
# below would then overwrite that one.
if [ "$(git --git-dir="$dir/.git" rev-parse --show-object-format 2>/dev/null)" != sha1 ]; then
    rm -rf "$dir"
    mkdir -p "$(dirname "$dir")"
    git init -q --object-format=sha1 "$dir"
fi
git -C "$dir" fetch -q --depth=1 --no-tags -- "$repo" "$ref"
git -C "$dir" -c advice.detachedHead=false checkout -q --force --detach FETCH_HEAD
git -C "$dir" clean -q -d -f -x
printf 'Website: %s at %s (%s)\n' "$repo" "$ref" "$(git -C "$dir" rev-parse --short HEAD)"
