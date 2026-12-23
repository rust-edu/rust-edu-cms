#!/bin/sh
# Check that rust-toolchain.toml and the Dockerfile of DIR name the same Rust, each in the one form
# that this script and scripts/check-rust-cooldown.rs read. rustup and Docker accept many others, and
# could then use a Rust that neither guard has looked at.
#
#   sh scripts/check-rust-pins.sh DIR
set -eu
if [ "$#" -ne 1 ]; then
    echo 'usage: sh scripts/check-rust-pins.sh DIR' >&2
    exit 1
fi
cd -- "$1"
status=0
fail() {
    echo "$1: error: $2" >&2
    status=1
}
# The number of each line of standard input that `grep -n` printed.
numbers() { cut -d: -f1; }

if [ -e rust-toolchain ] || [ -L rust-toolchain ]; then
    fail rust-toolchain:1:1 'rustup reads this file instead of rust-toolchain.toml; delete it'
fi
for line in $(grep -nEv '^(#.*|\[toolchain\]|channel = "[0-9]+\.[0-9]+\.[0-9]+"|components = \["[a-z", -]+"\]|profile = "[a-z]+")?$' rust-toolchain.toml | numbers); do
    fail "rust-toolchain.toml:$line:1" 'expected only [toolchain], channel, components and profile, each on one line'
done
# rustup uses the channel under [toolchain]. The cooldown reads the first channel in a
# proposal and all channels in the base, so the three readers must see the same single pin.
channel=$(sed -n '/^\[toolchain\]$/{n;s/^channel = "\([0-9.]*\)"$/\1/p;}' rust-toolchain.toml)
if [ "$(grep -cxF '[toolchain]' rust-toolchain.toml)" != 1 ] ||
    [ "$(grep -c '^channel = ' rust-toolchain.toml)" != 1 ] || [ -z "$channel" ]; then
    fail rust-toolchain.toml:1:1 'expected exactly one channel, directly under [toolchain]'
fi

# grep takes a file with a NUL byte for a binary one and does not print its lines.
if [ "$(tr -d '\000' < Dockerfile | wc -c)" != "$(wc -c < Dockerfile)" ]; then
    fail Dockerfile:1:1 'expected ASCII text, without NUL bytes'
    exit 1
fi
# Docker skips a byte order mark, joins a word that `\` splits, drops the quotes inside a flag and takes
# files from a heredoc. The checks below read whole lines, so refuse what would hide a word from them.
for line in $({
    LC_ALL=C grep -anv '^[[:print:][:blank:]]*$' Dockerfile || :
    LC_ALL=C grep -anE '[^[:space:]]\\[[:space:]]*$|(^|[[:space:]])--[A-Za-z-]*["'\''\\]|<<' Dockerfile || :
} | numbers); do
    fail "Dockerfile:$line:1" 'expected ASCII text, with each word on one line, no quotes in the name of a flag and no heredoc'
done
for line in $(grep -niE '^[[:space:]]*(#|//)[[:space:]]*(syntax|escape|check)[[:space:]]*=' Dockerfile | numbers); do
    fail "Dockerfile:$line:1" 'a parser directive changes how Docker reads this file; delete it'
done
# Each rust image has its version first in its tag, so that the comparison below sees all of them.
for line in $(grep -niE '^[[:space:]]*FROM([[:space:]]|$)' Dockerfile |
    grep -Ev '^[0-9]+:FROM (scratch|(rust:[0-9.]+-|busybox:)[A-Za-z0-9._-]+@sha256:[0-9a-f]{64}) AS [a-z]+$' | numbers); do
    fail "Dockerfile:$line:1" 'expected `FROM scratch AS name`, or rust:VERSION-SYSTEM or busybox:TAG with a SHA-256 digest'
done
# COPY and RUN --mount can also take files from an image: allow only the stages of this file.
stages=" $(sed -n 's/^FROM .* AS \([a-z]*\)$/\1/p' Dockerfile | tr '\n' ' ')"
for found in $(grep -nv '^[[:space:]]*#' Dockerfile | grep -ioE '^[0-9]+:|from=[^[:space:],]*' | tr -d '"'\'); do
    case $found in
        *:) line=${found%:} ;;
        *)
            case $stages in
                *" ${found#*=} "*) ;;
                *) fail "Dockerfile:$line:1" "\`$found\` does not name a stage of this file" ;;
            esac
            ;;
    esac
done

image=$(sed -n 's/^FROM rust:\([0-9.]*\)-.*/\1/p' Dockerfile)
if [ -z "$image" ] || [ "$image" != "$channel" ]; then
    line=$(grep -n '^FROM rust:' Dockerfile | head -n 1 | numbers)
    fail "Dockerfile:${line:-1}:1" "the FROM tag names Rust ${image:-?} and rust-toolchain.toml names ${channel:-?}; bump both together"
fi
exit "$status"
