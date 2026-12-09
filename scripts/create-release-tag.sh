#!/bin/sh
# Push one annotated tag for this Actions run and print its Git object ID.
set -eu
tag=$1
version=$2
run_id=$3
ref="refs/tags/$tag"
if [ "$tag" != "v$version" ]; then
    printf 'This run requested %s. Cargo.toml at this commit declares version %s.\n' "$tag" "$version" >&2
    echo 'To release a new version, merge a PR updating Cargo.toml, Cargo.lock and the README install examples.' >&2
    echo 'Then start a new Create release tag run on main.' >&2
    exit 1
fi
case "$run_id" in ''|*[!0-9]*) echo "expected the numeric Actions run ID" >&2; exit 1 ;; esac
commit=$(git rev-parse --verify HEAD)
if ! git merge-base --is-ancestor "$commit" refs/remotes/origin/main; then
    echo "the selected commit must be on origin/main" >&2
    exit 1
fi

# A retry of the same Actions run can recover after a successful push. A different run must
# leave the existing tag in place, even if it points at the same commit.
if ! git show-ref --verify --quiet "$ref"; then
    git -c user.name='github-actions[bot]' \
        -c user.email='41898282+github-actions[bot]@users.noreply.github.com' \
        tag -a -m "edu-cms $version" -m "Release-run: $run_id" -- "$tag" "$commit"
fi
sh "$(dirname "$0")/release-commit.sh" "$tag" "$commit" "" "$run_id" >/dev/null
object=$(git rev-parse --verify "$ref^{tag}")
git push --no-follow-tags origin "$ref:$ref" >&2
printf '%s\n' "$object"
