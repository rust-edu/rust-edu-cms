#!/bin/sh
# Exercise the guards of the lockfile and the Rust pins, and the fetch of the website, on fixtures:
# each spelling that Cargo, rustup or Docker reads and a guard could miss must fail.
set -eu
for var in $(git rev-parse --local-env-vars); do unset "$var"; done
export GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_NOSYSTEM=1
root=$(pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
work=$(cd "$work" && pwd -P)

fail() {
    echo "$1" >&2
    exit 1
}
# Runs a guard that must fail with a message that has the text $1.
reject() {
    expected=$1
    shift
    if sh "$@" > /dev/null 2> "$work/error"; then fail "unexpectedly accepted: $expected"; fi
    grep -Fq -- "$expected" "$work/error" || fail "expected '$expected', got: $(cat "$work/error")"
}

# The lockfile, with one entry added in each spelling.
lock="$work/Cargo.lock"
sh scripts/check-lock.sh Cargo.lock > /dev/null
last=$(($(wc -l < Cargo.lock) + 1))
reject_lock() {
    { cat Cargo.lock && printf "$2"; } > "$lock"
    reject "$1" scripts/check-lock.sh "$lock"
}
reject_lock 'which is not a crate of this workspace' '\n[[package]]\nname = "serde"\nversion = "1.0.0"\n'
reject_lock 'from a registry or Git' '\n[[package]]\nname = "edu-yaml"\nversion = "1.0.0"\nsource = "registry+https://example.org"\n'
reject_lock "Cargo.lock:$((last + 1)):1: error: Cargo does not write" '\n[[ package ]]\nname = "serde"\n'
reject_lock "Cargo.lock:$((last + 2)):1: error: Cargo does not write" "\n[[package]]\nname = 'serde'\n"
reject_lock "Cargo.lock:$((last + 2)):1: error: Cargo does not write" '\n[[package]]\n  name = "serde"\n'
reject_lock "Cargo.lock:$last:1: error: Cargo does not write" '"source" = "git+https://example.org"\n'

# The Rust pins, with one change to rust-toolchain.toml or the Dockerfile each.
pins="$work/pins"
fresh_pins() {
    mkdir -p "$pins"
    cp rust-toolchain.toml Dockerfile "$pins/"
}
reject_pins() { reject "$1" scripts/check-rust-pins.sh "$pins"; }
fresh_pins
sh scripts/check-rust-pins.sh "$pins"
echo 1.99.0 > "$pins/rust-toolchain"
reject_pins 'rust-toolchain:1:1: error: rustup reads this file'
rm "$pins/rust-toolchain"
{ printf '[decoy]\n' && cat rust-toolchain.toml; } > "$pins/rust-toolchain.toml"
reject_pins 'rust-toolchain.toml:1:1: error: expected only'
sed 's/^channel = /"channel" = /' rust-toolchain.toml > "$pins/rust-toolchain.toml"
reject_pins 'error: expected only'
{ sed -n '/^channel = /p' rust-toolchain.toml && cat rust-toolchain.toml; } > "$pins/rust-toolchain.toml"
reject_pins 'expected exactly one channel'
{ cat rust-toolchain.toml && echo 'channel = "1.99.0"'; } > "$pins/rust-toolchain.toml"
reject_pins 'expected exactly one channel'
printf 'channel = "1.99.0"\n[toolchain]\n' > "$pins/rust-toolchain.toml"
reject_pins 'expected exactly one channel'
sed 's/^channel = .*/channel = "1.99"/' rust-toolchain.toml > "$pins/rust-toolchain.toml"
reject_pins 'error: expected only'
sed 's/^channel = .*/channel = "1.99.0"/' rust-toolchain.toml > "$pins/rust-toolchain.toml"
reject_pins 'bump both together'
fresh_pins
{ echo '# syntax=docker.io/example/frontend' && cat Dockerfile; } > "$pins/Dockerfile"
reject_pins 'Dockerfile:1:1: error: a parser directive'
digest=$(printf '%064d' 0)
for from in 'FROM rust:latest AS compiler' "FROM docker.io/library/rust:latest@sha256:$digest AS compiler" \
    "FROM rust:latest@sha256:$digest AS compiler" "FROM rust:1.99.0@sha256:$digest AS compiler" \
    "  from rust:1.99.0-alpine@sha256:$digest AS compiler" 'FROM \'; do
    { cat Dockerfile && printf '%s\n' "$from"; } > "$pins/Dockerfile"
    reject_pins 'error: expected `FROM scratch AS name`'
done
{ cat Dockerfile && echo "FROM rust:1.99.0-alpine@sha256:$digest AS other"; } > "$pins/Dockerfile"
reject_pins 'bump both together'
{ echo '//syntax=docker.io/example/frontend' && cat Dockerfile; } > "$pins/Dockerfile"
reject_pins 'Dockerfile:1:1: error: a parser directive'
# Each spelling that Docker reads as an image and a check of whole lines would miss.
for hidden in 'FR\\\nOM rust:latest AS other' 'COPY --fr\\\nom=rust / /' 'COPY --from\\\n=rust / /' \
    'COPY --fr""om=rust / /' 'COPY --fr\\om=rust / /' '\357\273\277FROM rust:latest AS other' \
    '\302\240FROM rust:latest AS other' '# \000' 'COPY <<END /x\nFROM scratch AS rust\nEND'; do
    { cat Dockerfile && printf "$hidden\n"; } > "$pins/Dockerfile"
    reject_pins 'error: expected ASCII text'
done
for from in 'COPY --from=docker.io/library/rust:latest / /' 'COPY --from="rust" / /' \
    'RUN --mount=type=bind,from=rust,target=/rust true'; do
    { cat Dockerfile && printf '%s\n' "$from"; } > "$pins/Dockerfile"
    reject_pins 'does not name a stage of this file'
done

# The website, fetched into a repository that has work in progress. A missing, damaged or healthy
# clone must end up at the website's commit, and leave the repository around it alone.
git init -q -b main "$work/website"
cd "$work/website"
git config user.name Fixture
git config user.email fixture@example.org
echo website > README.md
git add README.md
git commit -qm website
website=$(git rev-parse HEAD)
git init -q -b main "$work/cms"
cd "$work/cms"
git config user.name Fixture
git config user.email fixture@example.org
echo cms > README.md
git add README.md
git commit -qm cms
cms=$(git rev-parse HEAD)
echo 'in progress' >> README.md
clone=.cache/website
fetch() { sh "$root/scripts/fetch-website.sh" "$clone" "$work/website" main > /dev/null; }
for state in missing healthy empty no-head no-objects; do
    case $state in
        missing) ;;
        healthy) echo outdated > "$clone/old-file" ;;
        empty) mkdir -p .cache/other && clone=.cache/other ;;
        no-head) mv "$clone/.git/HEAD" "$work/HEAD" ;;
        no-objects) mv "$clone/.git/objects" "$work/objects" ;;
    esac
    fetch || fail "the fetch failed over a clone that was $state"
    [ ! -e "$clone/old-file" ] || fail 'the fetch left a stale cache file'
    [ "$(git --git-dir="$clone/.git" rev-parse HEAD)" = "$website" ] || fail "$state: not at the website's commit"
    [ "$(git rev-parse HEAD)" = "$cms" ] && [ "$(git symbolic-ref HEAD)" = refs/heads/main ] &&
        [ "$(cat README.md)" = "$(printf 'cms\nin progress')" ] ||
        fail "$state: the fetch changed the repository around the clone"
done
if sh "$root/scripts/fetch-website.sh" "$clone" "--upload-pack=touch $work/injected; git-upload-pack" main > /dev/null 2>&1; then
    fail 'the fetch took a repository name as an option'
fi
[ ! -e "$work/injected" ] || fail 'the fetch ran a command from the repository name'

# A symlink in the cache path or Git metadata must never redirect checkout or clean.
git clone -q "$work/website" "$work/author"
echo editing >> "$work/author/README.md"
echo draft > "$work/author/new.md"
refuse_cache() {
    reject "$1" "$root/scripts/fetch-website.sh" "$2" "$work/website" main
    [ "$(git -C "$work/author" symbolic-ref HEAD)" = refs/heads/main ] &&
        [ "$(tail -n 1 "$work/author/README.md")" = editing ] &&
        [ "$(cat "$work/author/new.md")" = draft ] || fail 'the fetch changed the author checkout'
}
ln -s "$work/author" .cache/linked
refuse_cache 'symbolic link' .cache/linked
ln -s "$work" cache-link
refuse_cache 'symbolic link' cache-link/author
refuse_cache 'branch checked out' "$work/author"
mkdir .cache/metadata
ln -s "$work/author/.git" .cache/metadata/.git
refuse_cache 'symbolic link' .cache/metadata
mkdir .cache/linked-worktree
printf 'gitdir: %s/author/.git\n' "$work" > .cache/linked-worktree/.git
refuse_cache 'own .git directory' .cache/linked-worktree
git init -q .cache/redirected
git -C .cache/redirected config core.worktree "$work/author"
refuse_cache 'worktree is outside the cache' .cache/redirected
echo 'Verified the lockfile and Rust pin guards and the website fetch on fixtures.'
