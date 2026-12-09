#!/bin/sh
# Print the commit of an annotated tag on main. The optional arguments pin its commit, its
# tag object and the Actions run that created it.
set -eu
tag=$1
expected=${2-}
expected_object=${3-}
creation_run=${4-}
version=${tag#v}
case "$tag" in v[0-9]*) ;; *) echo "expected a v version tag, such as v0.2.0: $tag" >&2; exit 1 ;; esac
case "$version" in *[!a-zA-Z0-9.+-]*) echo "invalid edu version: $version" >&2; exit 1 ;; esac
ref="refs/tags/$tag"
object=$(git rev-parse --verify "$ref")
if [ "$(git cat-file -t "$object")" != tag ]; then
    echo "$tag must be annotated (use git tag -a)" >&2
    exit 1
fi
if [ -n "$expected_object" ] && [ "$object" != "$expected_object" ]; then
    echo "the annotated tag object for $tag has changed" >&2
    exit 1
fi
if [ -n "$creation_run" ]; then
    case "$creation_run" in *[!0-9]*) echo "expected a numeric Actions run ID" >&2; exit 1 ;; esac
    recorded_run=$(git for-each-ref --format='%(trailers:key=Release-run,valueonly)' "$ref")
    if [ "$recorded_run" != "$creation_run" ]; then
        echo "$tag already exists with a different creation record" >&2
        exit 1
    fi
fi
commit=$(git rev-parse --verify "$object^{commit}")
if ! git merge-base --is-ancestor "$commit" refs/remotes/origin/main; then
    echo "$tag must point to a commit on origin/main (fetch its full history)" >&2
    exit 1
fi
if [ -n "$expected" ] && [ "$commit" != "$(git rev-parse --verify "$expected^{commit}")" ]; then
    echo "$tag has moved since the release was requested" >&2
    exit 1
fi
printf '%s\n' "$commit"
