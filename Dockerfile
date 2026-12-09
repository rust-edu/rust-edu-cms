# The static Linux CLI images: `runtime`, the image that releases publish, and `serve`, a
# preview server. `make image` builds both from this checkout; a release builds them from the tagged
# commit. The named context `generator` supplies that workspace; without it, COPY fails on the empty
# stage. The tag names the Rust of rust-toolchain.toml (`make check` fails when they differ), and the
# digests pin the images, since tags are re-pushed.
FROM scratch AS generator

FROM rust:1.100.1-alpine3.24@sha256:18f976945a72e7862f00f6aa3b3c96e4abb0db4316dbb098498b0eb1b936c915 AS compiler
WORKDIR /build
COPY --from=generator Cargo.toml Cargo.lock ./
COPY --from=generator crates/ crates/
COPY rust-toolchain.toml /out/src/
ARG TARGETARCH
RUN --network=none set -eu; \
    case "$TARGETARCH" in \
        amd64) target=x86_64-unknown-linux-musl ;; \
        arm64) target=aarch64-unknown-linux-musl ;; \
        *) echo "unsupported Linux architecture: $TARGETARCH" >&2; exit 1 ;; \
    esac; \
    test "$(rustc --print host-tuple)" = "$target"; \
    RUSTFLAGS='-C target-feature=+crt-static' CARGO_PROFILE_RELEASE_STRIP=symbols \
        cargo build --locked --offline --release --target "$target" -p edu-site; \
    for name in edu-cms edu; do \
        binary="target/$target/release/$name"; \
        readelf -hW "$binary" | grep 'Machine:'; \
        readelf -lW "$binary" > /tmp/headers; readelf -dW "$binary" > /tmp/dynamic; \
        if grep -w INTERP /tmp/headers || grep -F '(NEEDED)' /tmp/dynamic; then \
            echo "$name requires a dynamic loader or shared library" >&2; exit 1; \
        fi; \
        install -D -m 0755 "$binary" "/out/usr/local/bin/$name"; \
    done

# The preview builds in memory and serves directly from a read-only site mount.
FROM scratch AS serve
COPY --from=compiler /out/usr/local/bin/edu-cms /usr/local/bin/edu-cms
WORKDIR /site
EXPOSE 1111
CMD ["/usr/local/bin/edu-cms", "serve", "--drafts", "--bind", "0.0.0.0:1111"]

# The website's check stage ran its feed test in /src, which copies /src/rust-toolchain.toml; the
# released images carry the file there.
FROM busybox:1.37.0-musl@sha256:f6a95d611e0a8780fabdb2aec43e31275b2720dfefa3e41b16835bfc42454478 AS runtime
COPY --from=compiler /out/ /
WORKDIR /site
ENTRYPOINT ["/usr/local/bin/edu-cms"]
CMD ["tui"]
