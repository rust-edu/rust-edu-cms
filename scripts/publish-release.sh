#!/usr/bin/env bash
# The release job supplies GH_TOKEN and logs in to GHCR only after both native builds pass.
set -euo pipefail
cd "$RELEASE_DIR"
version=${RELEASE_TAG#v}
image_tag=${version//+/_}
ref="$RELEASE_IMAGE:$image_tag"
owner_type=$(gh api "repos/$GITHUB_REPOSITORY" --jq 'if .owner.type == "Organization" then "orgs" else "users" end')
package_api="$owner_type/$GITHUB_REPOSITORY_OWNER/packages/container/${RELEASE_IMAGE##*/}"
archives=("edu-cms-$version-linux-amd64.tar.gz" "edu-cms-$version-linux-arm64.tar.gz")
sha256sum "${archives[@]}" > SHA256SUMS

# A retry after the first push reuses the index once its two images are the ones that this run tested.
# Their labels alone would prove nothing, since whoever can push a package can also copy them.
if skopeo inspect --raw "docker://$ref" > remote-index.json 2> lookup.err; then
    jq -e '[.manifests[].platform | .os + "/" + .architecture] | sort == ["linux/amd64","linux/arm64"]' remote-index.json >/dev/null
    digest=$(skopeo manifest-digest remote-index.json)
    facts='{architecture, os, config, layers: .rootfs.diff_ids}'
    for arch in amd64 arm64; do
        tested=$(skopeo inspect --config "docker-archive:runtime-$arch.tar" | jq -S "$facts")
        pushed=$(skopeo --override-os linux --override-arch "$arch" inspect --config "docker://$RELEASE_IMAGE@$digest" | jq -S "$facts")
        if [[ $tested != "$pushed" ]]; then
            echo "$ref for linux/$arch is not the image that this run tested." >&2
            echo 'If an earlier attempt of this release pushed it, use Re-run failed jobs, which keeps the tested images,' >&2
            echo 'or have a package admin delete this version. Otherwise find out who pushed it.' >&2
            exit 1
        fi
    done
else
    # An uncreated package can return 403 from GHCR's token service. Confirm its absence
    # with GitHub before attempting the first push. A failed lookup of an existing tag
    # must not overwrite it.
    if ! grep -Eiq 'name unknown|manifest unknown' lookup.err; then
        if gh api -i "$package_api" > package-status 2>/dev/null ||
            ! grep -Eq '^HTTP/[^ ]+ 404' package-status; then
            cat lookup.err >&2
            exit 1
        fi
    fi
    list=localhost/edu-release
    podman manifest create "$list"
    for arch in amd64 arm64; do
        podman manifest add "$list" "docker-archive:$RELEASE_DIR/runtime-$arch.tar"
    done
    podman manifest push --all --format oci --digestfile pushed.digest "$list" "docker://$ref"
    digest=$(cat pushed.digest)
fi
printf '%s@%s\n' "$RELEASE_IMAGE" "$digest" > image-digest.txt

# Finish an interrupted draft and compare existing assets by digest before uploading missing ones.
if ! gh release view "$RELEASE_TAG" --json isDraft,assets > release.json; then
    printf 'Linux archives contain the static edu-cms executable and its SHA-256 checksum. Verify the archive with SHA256SUMS.\n\nDocker image for amd64 and arm64: %s\n' \
        "$(cat image-digest.txt)" > notes.md
    flags=()
    if [[ ${version%%+*} == *-* ]]; then flags+=(--prerelease); fi
    gh release create "$RELEASE_TAG" --verify-tag --draft "${flags[@]}" --title "edu-cms $version" --notes-file notes.md
    gh release view "$RELEASE_TAG" --json isDraft,assets > release.json
fi
for asset in "${archives[@]}" SHA256SUMS image-digest.txt; do
    existing=$(jq -r --arg name "$asset" '.assets[] | select(.name == $name) | .digest' release.json)
    if [[ -z $existing ]]; then
        gh release upload "$RELEASE_TAG" "$asset"
    elif [[ $existing != "sha256:$(sha256sum "$asset" | cut -d' ' -f1)" ]]; then
        echo "Existing release asset differs: $asset" >&2
        exit 1
    fi
done
if jq -e .isDraft release.json >/dev/null; then gh release edit "$RELEASE_TAG" --draft=false; fi
visibility=$(gh api "$package_api" --jq '.visibility')
printf 'digest=%s\nvisibility=%s\n' "$digest" "$visibility" >> "$GITHUB_OUTPUT"
