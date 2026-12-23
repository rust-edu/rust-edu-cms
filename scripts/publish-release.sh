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

# Even a draft names the pushed digest in its notes. Check for both kinds of release
# before pushing anything. A failed lookup must not count as an unused version.
state=$(gh api --paginate "repos/$GITHUB_REPOSITORY/releases?per_page=100" |
    jq -ser --arg tag "$RELEASE_TAG" '
        [.[][] | select(.tag_name == $tag) | .draft] |
        if . == [] then "new" elif . == [true] then "draft" elif . == [false] then "published"
        else error("expected at most one release for " + $tag) end')

stop_retry() {
    echo "$1" >&2
    if [[ $state == published ]]; then
        echo "Keep the published $RELEASE_TAG assets and image. Verify the original digest in image-digest.txt." >&2
    else
        echo 'Keep the image and any draft. Use Re-run failed jobs on the original run with its tested images.' >&2
    fi
    echo 'Investigate unexpected differences. If a rebuild is needed, release a new version.' >&2
    exit 1
}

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
            stop_retry "$ref for linux/$arch differs from the image that this run tested."
        fi
    done
else
    if [[ $state != new ]]; then
        cat lookup.err >&2
        stop_retry "Cannot find $ref for the $state release. The original digest must be preserved."
    fi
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

# Only an interrupted draft can receive missing assets. Check every existing digest first.
if [[ $state == new ]]; then
    {
        printf 'Linux archives contain the static edu-cms executable and its SHA-256 checksum. Verify the archive with SHA256SUMS.\n\n'
        printf 'Docker image for amd64 and arm64: %s\n\n' "$(cat image-digest.txt)"
        printf 'Cargo needs the package name `edu-site` even with `--bin edu-cms` because `edu-demo` also provides a binary.\n\n'
        printf '```sh\ncargo install --git https://github.com/%s --tag %s --locked --bin edu-cms edu-site\n```\n' \
            "$GITHUB_REPOSITORY" "$RELEASE_TAG"
    } > notes.md
    flags=(--verify-tag --draft)
    if [[ ${version%%+*} == *-* ]]; then flags+=(--prerelease); fi
    gh release create "$RELEASE_TAG" "${flags[@]}" --title "edu-cms $version" --notes-file notes.md
fi
gh release view "$RELEASE_TAG" --json isDraft,assets > release.json
draft=$(jq -r '.isDraft' release.json)
missing=()
for asset in "${archives[@]}" SHA256SUMS image-digest.txt; do
    existing=$(jq -r --arg name "$asset" '.assets[] | select(.name == $name) | .digest' release.json)
    if [[ -z $existing ]]; then
        if [[ $draft != true ]]; then stop_retry "Missing published release asset: $asset"; fi
        missing+=("$asset")
    elif [[ $existing != "sha256:$(sha256sum "$asset" | cut -d' ' -f1)" ]]; then
        stop_retry "Existing release asset differs: $asset"
    fi
done
if [[ $draft == true ]]; then
    if (( ${#missing[@]} )); then gh release upload "$RELEASE_TAG" "${missing[@]}"; fi
    gh release edit "$RELEASE_TAG" --draft=false
fi
visibility=$(gh api "$package_api" --jq '.visibility')
printf 'digest=%s\nvisibility=%s\n' "$digest" "$visibility" >> "$GITHUB_OUTPUT"
