#!/bin/sh
set -eu
root=$(pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
rustc --edition=2024 -D warnings --test scripts/check-rust-cooldown.rs -o "$work/tests"
"$work/tests"

# Run the same launcher as CI. The proposed compiler does not exist. Only the installed
# base compiler can be selected, and the two registry requests get local fixtures.
for var in $(git rev-parse --local-env-vars); do unset "$var"; done
export GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_NOSYSTEM=1
base_pin=$(rustc --version | awk '{ print $2 }')
real_rustup=$(command -v rustup)
export base_pin real_rustup
mkdir -p "$work/bin"
cat > "$work/bin/rustup" <<'SH'
#!/bin/sh
set -eu
test "$1" = run && test "$2" = --install && test "$3" = "$base_pin" && test "$4" = rustc || exit 1
shift 3
exec "$real_rustup" run "$base_pin" "$@"
SH
cat > "$work/bin/curl" <<'SH'
#!/bin/sh
set -eu
for url do :; done
case "$url" in
    https://api.github.com/repos/rust-lang/rust/releases/tags/999.0.0)
        test "$(cat)" = 'Authorization: Bearer fixture-token'
        echo '{"tag_name":"999.0.0","published_at":"2000-01-01T00:00:00Z"}' ;;
    https://hub.docker.com/v2/namespaces/library/repositories/rust/tags/999.0.0-slim)
        case " $* " in *' --header '*) exit 1 ;; esac
        printf '{"digest":"sha256:%064d","tag_last_pushed":"2000-01-01T00:00:00Z"}\n' 1 ;;
    *) exit 1 ;;
esac
SH
chmod +x "$work/bin/rustup" "$work/bin/curl"
export PATH="$work/bin:$PATH" GITHUB_TOKEN=fixture-token
git init -q -b main "$work/repo"
cd "$work/repo"
git config user.name Fixture
git config user.email fixture@example.org
mkdir -p scripts .github
cp "$root"/scripts/check-rust-cooldown.rs "$root"/scripts/check-rust-cooldown.sh scripts/
cp "$root/.github/dependabot.yml" .github/
printf '[toolchain]\nchannel = "%s"\n' "$base_pin" > rust-toolchain.toml
printf 'FROM rust:%s-slim@sha256:%064d AS toolchain\n' "$base_pin" 0 > Dockerfile
git add -- .
git commit -qm 'Trusted base'
git switch -qc candidate
printf '[toolchain]\nchannel = "999.0.0"\n' > rust-toolchain.toml
printf 'FROM rust:999.0.0-slim@sha256:%064d AS toolchain\n' 1 > Dockerfile
git commit -qam 'Propose new toolchain and image'
RUST_COOLDOWN_BASE=main sh scripts/check-rust-cooldown.sh > "$work/result"
grep -F 'rust-toolchain.toml: 999.0.0 has cleared' "$work/result"
grep -F 'Dockerfile: 999.0.0-slim has cleared' "$work/result"
