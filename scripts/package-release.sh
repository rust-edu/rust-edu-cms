#!/bin/sh
# Save the image that passed the site checks and archive its exact executable.
set -eu
tag=$1
runtime=$2
out=$3
version=${tag#v}
platform=$(docker image inspect --format '{{.Os}}/{{.Architecture}}' "$runtime")
case "$platform" in linux/amd64 | linux/arm64) arch=${platform#linux/} ;; *) echo "unsupported platform: $platform" >&2; exit 1 ;; esac
actual=$(docker run --rm --network none "$runtime" --version)
if [ "$actual" != "edu-cms $version" ]; then
    echo "$tag contains '$actual', expected 'edu-cms $version'" >&2
    exit 1
fi

mkdir -p "$out"
# Fixed ownership, modes and timestamps make repeat downloads comparable across runs.
docker run --rm --network none --entrypoint sh "$runtime" -ec '
    cd /tmp
    cp /usr/local/bin/edu-cms edu-cms
    sha256sum edu-cms > edu-cms.sha256
    chmod 755 edu-cms && chmod 644 edu-cms.sha256
    touch -t 200001010000 edu-cms edu-cms.sha256
    tar -cf - edu-cms edu-cms.sha256
' > "$out/edu-cms-$version-linux-$arch.tar"
gzip -nf "$out/edu-cms-$version-linux-$arch.tar"
docker image save -o "$out/runtime-$arch.tar" "$runtime"
