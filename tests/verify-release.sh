#!/usr/bin/env bash
# Run on a clean Linux host of the requested architecture. Public packages are pulled anonymously.
set -euo pipefail
tag=$1
image=$2
digest=$3
arch=$4
version=${tag#v}
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
cd "$work"
mkdir docker-config
export DOCKER_CONFIG="$work/docker-config"
base="https://github.com/$GITHUB_REPOSITORY/releases/download/$tag"
archive="edu-cms-$version-linux-$arch.tar.gz"
for asset in "$archive" SHA256SUMS image-digest.txt; do
    curl --disable --fail --silent --show-error --location --retry 3 "$base/$asset" --output "$asset"
done
sha256sum --check --ignore-missing SHA256SUMS
tar -xzf "$archive" edu-cms edu-cms.sha256
sha256sum --check edu-cms.sha256
test "$(./edu-cms --version)" = "edu-cms $version"

test "$(cat image-digest.txt)" = "$image@$digest"
case "${PACKAGE_VISIBILITY-public}" in
    public) ;;
    private|internal)
        printf '%s' "$GH_TOKEN" | docker login "${image%%/*}" --username "$GITHUB_ACTOR" --password-stdin
        ;;
    *) echo "Unknown package visibility: $PACKAGE_VISIBILITY" >&2; exit 1 ;;
esac
docker pull --platform "linux/$arch" "$image@$digest"
docker buildx imagetools inspect "$image:${version//+/_}" --format '{{json .Manifest}}' |
    jq -e --arg digest "$digest" '.digest == $digest and ([.manifests[].platform | .os + "/" + .architecture] | sort == ["linux/amd64","linux/arm64"])' >/dev/null
docker run --rm --network none --entrypoint cat "$image@$digest" /usr/local/bin/edu-cms > image-edu-cms
cmp edu-cms image-edu-cms
test "$(docker run --rm --network none "$image@$digest" --version)" = "edu-cms $version"
echo "Verified $tag for linux/$arch against $image@$digest"
