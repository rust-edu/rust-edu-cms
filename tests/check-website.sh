#!/bin/sh
# Check rust-edu.org with an edu built from this checkout, as the website's own checks do with the
# release that it pins: every page and link, the feed IDs of a fork, and two builds that must be the
# same. A change that tightens a check fixes the website's content in a pull request there first.
#
#   sh tests/check-website.sh EDU WEBSITE
set -eu
if [ "$#" -ne 2 ]; then
    echo 'usage: sh tests/check-website.sh EDU WEBSITE' >&2
    exit 1
fi
edu=$1
website=$2
case $edu in /*) ;; *) edu=$(pwd)/$edu ;; esac
[ -f "$website/site.yaml" ] || { echo "$website: error: not a website checkout; there is no site.yaml" >&2; exit 1; }

work=$(mktemp -d "${TMPDIR:-/tmp}/edu-website.XXXXXXXX")
trap 'rm -rf "$work"' EXIT
# A copy of the site's inputs, so that neither the build nor the checks write into the checkout.
mkdir "$work/site"
for input in content layouts static site.yaml urls.yaml tests rust-toolchain.toml; do
    if [ -e "$website/$input" ]; then cp -R "$website/$input" "$work/site/"; fi
done
cd "$work/site"
"$edu" check
if [ -f tests/check-feed-ids.sh ]; then sh tests/check-feed-ids.sh "$edu"; fi
"$edu" build
mv public "$work/first"
"$edu" build
diff -r "$work/first" public
echo "The website passes its checks with $("$edu" --version), and two builds are the same."
