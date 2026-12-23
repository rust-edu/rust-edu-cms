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
dir=${1%/}
repo=$2
ref=$3

# Use the repository in DIR, even when a Git hook has set GIT_DIR for its own.
# shellcheck disable=SC2046 # one variable name per word
unset $(git rev-parse --local-env-vars 2>/dev/null) 2>/dev/null || :

refuse() {
    echo "$dir: error: $1. Use WEBSITE=DIR to check an existing website without changing it." >&2
    exit 1
}
# Neither the cache nor its Git directory may point into another checkout.
case "/$dir/" in */../*|*/./|*//) refuse 'expected a path to the website cache' ;; esac
part="$dir/.git"
while [ "$part" != . ] && [ "$part" != / ]; do
    [ ! -L "$part" ] || refuse "$part is a symbolic link"
    part=$(dirname "$part")
done
if [ -e "$dir/.git" ] && [ ! -d "$dir/.git" ]; then
    refuse 'the cache needs its own .git directory'
fi

# GitHub serves SHA-1 repositories only. Preserve a damaged or incompatible cache before
# starting again. Git discovery in a damaged directory could find the enclosing repository.
if [ "$(git --git-dir="$dir/.git" rev-parse --show-object-format 2>/dev/null)" != sha1 ]; then
    if [ -e "$dir" ]; then
        backup=$(mktemp -d "$(dirname "$dir")/website-backup.XXXXXXXX")
        mv "$dir" "$backup/website"
        echo "Saved the old website cache in $backup/website" >&2
    fi
    mkdir -p "$(dirname "$dir")"
    git init -q --object-format=sha1 "$dir"
fi
root=$(CDPATH='' cd -P -- "$dir" && pwd -P)
[ "$(git -C "$dir" rev-parse --show-toplevel)" = "$root" ] || refuse 'the Git worktree is outside the cache'
cache_git() { git --git-dir="$root/.git" --work-tree="$root" "$@"; }
# This script leaves HEAD detached. A newly initialized cache has no commit yet.
if cache_git symbolic-ref -q HEAD >/dev/null && cache_git rev-parse -q --verify HEAD >/dev/null; then
    refuse 'the cache has a branch checked out'
fi
cache_git fetch -q --depth=1 --no-tags -- "$repo" "$ref"
cache_git -c advice.detachedHead=false checkout -q --force --detach FETCH_HEAD
cache_git clean -q -d -f -x
printf 'Website: %s at %s (%s)\n' "$repo" "$ref" "$(cache_git rev-parse --short HEAD)"
