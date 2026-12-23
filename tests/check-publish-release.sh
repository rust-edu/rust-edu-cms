#!/usr/bin/env bash
# Exercise the real publication script with local GitHub and registry fixtures.
set -euo pipefail
publish=$PWD/scripts/publish-release.sh
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
export RELEASE_DIR="$work" GITHUB_OUTPUT="$work/output" RELEASE_TAG=v1.0.0
export GITHUB_REPOSITORY_OWNER=fixture GITHUB_REPOSITORY=fixture/cms RELEASE_IMAGE=example.invalid/fixture/cms
export PATH="$work:$PATH"
cd "$work"
cat > gh <<'SH'
#!/bin/sh
set -eu
case "$1 $2" in
    'api repos/fixture/cms') echo orgs ;;
    'api orgs/fixture/packages/container/cms') echo public ;;
    'api --paginate')
        if [ ! -f releases ]; then echo 'lookup failed' >&2; exit 1; fi
        cat releases ;;
    'release view') cat assets ;;
    'release create'|'release upload'|'release edit') echo "$*" >> writes ;;
    *) echo "unexpected gh $*" >&2; exit 1 ;;
esac
SH
cat > skopeo <<'SH'
#!/bin/sh
set -eu
case "$1 $2" in
    'inspect --raw')
        if [ ! -f pushed.digest ]; then echo 'manifest unknown' >&2; exit 1; fi
        echo '{"manifests":[{"platform":{"os":"linux","architecture":"amd64"}},{"platform":{"os":"linux","architecture":"arm64"}}]}' ;;
    'manifest-digest remote-index.json') cat pushed.digest ;;
    'inspect --config') echo '{"rootfs":{"diff_ids":["tested"]}}' ;;
    '--override-os linux') cat remote-config ;;
    *) echo "unexpected skopeo $*" >&2; exit 1 ;;
esac
SH
cat > podman <<'SH'
#!/bin/sh
set -eu
echo "$*" >> writes
if [ "$2" = push ]; then printf 'sha256:%064d\n' 1 > pushed.digest; fi
SH
chmod +x gh skopeo podman
if ! command -v sha256sum >/dev/null; then
    printf '%s\n' '#!/bin/sh' 'exec shasum -a 256 "$@"' > sha256sum
    chmod +x sha256sum
fi

refuse() {
    if bash "$publish" >log 2>&1; then echo "expected refusal: $1" >&2; exit 1; fi
    grep -Fq "$1" log || { cat log >&2; exit 1; }
    test ! -s writes
}

# A first run pushes once, fills a draft and publishes it.
touch edu-cms-1.0.0-linux-{amd64,arm64}.tar.gz
refuse 'lookup failed'
echo '[]' > releases
echo '{"isDraft":true,"assets":[]}' > assets
bash "$publish"
grep -q '^manifest push ' writes
grep -q '^release create .* --notes-file notes.md$' writes
grep -q '^release edit v1.0.0 --draft=false$' writes
grep -Fq "$(cat image-digest.txt)" notes.md
grep -Fxq 'cargo install --git https://github.com/fixture/cms --tag v1.0.0 --locked --bin edu-cms edu-site' notes.md
: > writes

# Neither a draft nor a published release may receive a replacement image.
mv pushed.digest original
echo '[{"tag_name":"v1.0.0","draft":true}]' > releases
refuse 'for the draft release'
printf '%s\n' '[{"tag_name":"v2.0.0","draft":false}]' '[{"tag_name":"v1.0.0","draft":false}]' > releases
refuse 'for the published release'
mv original pushed.digest
echo '{"rootfs":{"diff_ids":["different"]}}' > remote-config
refuse 'differs from the image'
echo '{"rootfs":{"diff_ids":["tested"]}}' > remote-config
echo '{"isDraft":false,"assets":[]}' > assets
refuse 'Missing published release asset'

# A complete published release is read-only. A partial draft may get just the missing files,
# and only when even the last existing digest agrees.
sha256sum edu-cms-*.tar.gz SHA256SUMS image-digest.txt |
    jq -Rn '{isDraft:false,assets:[inputs | split("  ") | {name:.[1],digest:("sha256:" + .[0])}]}' > complete
cp complete assets
bash "$publish"
test ! -s writes
echo '[{"tag_name":"v1.0.0","draft":true}]' > releases
jq '.isDraft=true | del(.assets[0])' complete > partial
jq '.assets[-1].digest="different"' partial > assets
refuse 'Existing release asset differs: image-digest.txt'
cp partial assets
bash "$publish"
diff -u - writes <<'EXPECTED'
release upload v1.0.0 edu-cms-1.0.0-linux-amd64.tar.gz
release edit v1.0.0 --draft=false
EXPECTED
echo 'Verified first publication and retries of draft and published releases.'
