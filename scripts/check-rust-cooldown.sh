#!/bin/sh
# Compile the guard with the version already approved on the comparison branch.
set -eu
ref=${RUST_COOLDOWN_BASE:-origin/main}
base=$(git merge-base -- HEAD "$ref") || {
    echo "Cannot find the comparison commit. Check that $ref is available locally." >&2
    exit 1
}
manifest=$(git show "$base:rust-toolchain.toml")
version=$(printf '%s\n' "$manifest" | sed -n 's/^channel = "\([0-9][0-9]*\.[0-9][0-9]*\.[0-9][0-9]*\)"$/\1/p')
case "$version" in
    ''|*[!0-9.]*) echo "rust-toolchain.toml:1:1: error: expected one pinned Rust version at $base" >&2; exit 1 ;;
esac
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
rustup run --install "$version" rustc --edition=2024 -D warnings scripts/check-rust-cooldown.rs -o "$work/check"
"$work/check" "$base"
