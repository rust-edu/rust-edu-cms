#!/bin/sh
set -eu
for var in $(git rev-parse --local-env-vars); do unset "$var"; done
export GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_NOSYSTEM=1
resolve="$(pwd)/scripts/release-commit.sh"
create="$(pwd)/scripts/create-release-tag.sh"
repo=$(mktemp -d)
trap 'rm -rf "$repo"' EXIT
git init -q --bare -b main "$repo/origin.git"
git init -q -b main "$repo/checkout"
cd "$repo/checkout"
git remote add origin "$repo/origin.git"
git config user.name Fixture
git config user.email fixture@example.org
git commit -qm first --allow-empty
first=$(git rev-parse HEAD)
git tag -a v0.1.0 -m first
git commit -qm second --allow-empty
second=$(git rev-parse HEAD)
git tag -a v0.2.0 -m second
git tag v0.2.1
git push -q origin main refs/tags/v0.1.0

reject() {
    if sh "$@" >/dev/null 2>"$repo/error"; then echo "unexpectedly accepted $*" >&2; exit 1; fi
}
test "$(sh "$resolve" v0.1.0 "$first")" = "$first"
test "$(sh "$resolve" v0.1.0 "$(git rev-parse refs/tags/v0.1.0)")" = "$first"
test "$(sh "$resolve" v0.2.0)" = "$second"
reject "$resolve" v0.2.1
reject "$resolve" v0.2.0 "$first"
reject "$resolve" v9.9.9
reject "$resolve" main
reject "$resolve" 'v0.1.0^'

# Keep a concurrent creator's view of the remote from before the tag existed.
git clone -q "$repo/origin.git" "$repo/concurrent"
git config push.followTags true
object=$(sh "$create" v1.0.0 1.0.0 41)
test "$object" = "$(git --git-dir="$repo/origin.git" rev-parse --verify 'refs/tags/v1.0.0^{tag}')"
test "$(sh "$resolve" v1.0.0 "$second" "$object" 41)" = "$second"
reject "$resolve" v1.0.0 "$second" "$(git rev-parse refs/tags/v0.2.0)" 41
reject "$resolve" v1.0.0 "$second" "$object" 42
reject "$create" v1.1.0 1.0.0 42
grep -Fq 'This run requested v1.1.0. Cargo.toml at this commit declares version 1.0.0.' "$repo/error"
grep -Fq 'start a new Create release tag run on main' "$repo/error"
reject "$create" v0.2.0 0.2.0 42
reject "$create" v0.2.1 0.2.1 42
reject "$create" v1.0.0 1.0.0 42
(cd "$repo/concurrent" && reject "$create" v1.0.0 1.0.0 42)

# A rerun checks out the original commit in a fresh clone and recovers the same tag object.
git clone -q "$repo/origin.git" "$repo/retry"
(cd "$repo/retry" && test "$(sh "$create" v1.0.0 1.0.0 41)" = "$object")

git switch -qc work
git commit -qm unmerged --allow-empty
git tag -a v0.3.0 -m unmerged
reject "$resolve" v0.3.0
reject "$create" v2.0.0 2.0.0 43
test "$(git --git-dir="$repo/origin.git" rev-parse refs/heads/main)" = "$second"
test "$(git ls-remote --refs --tags origin | cut -f2)" = "$(printf '%s\n' refs/tags/v0.1.0 refs/tags/v1.0.0)"
echo 'Verified annotated release tags, concurrent pushes and retries on main.'
