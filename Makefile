# The checks of CI, which run the same on a laptop: run `make check` before a change is done.
# Cargo runs offline and with the lockfile as it is: the workspace uses no crate from elsewhere.
.PHONY: check guard-lock guard-rust fmt clippy test test-release-tag test-rust-cooldown guard-rust-cooldown
.PHONY: website check-website install image test-image release-artifacts

# The website that this generator builds, rust-edu.org. `make check-website` clones it into
# .cache/website; give WEBSITE=DIR to check a checkout of your own instead, as it is.
WEBSITE_REPO ?= https://github.com/rust-edu/rust-edu.github.io.git
WEBSITE_REF ?= main
WEBSITE_CACHE = .cache/website
WEBSITE ?= $(WEBSITE_CACHE)
CMS_BIN = $(abspath $(or $(CARGO_TARGET_DIR),target)/debug/edu-cms)

# The workspace that the release image is built from: this checkout, or for a release the tagged
# commit, which the release workflow checks out beside it.
WORKSPACE ?= .
IMAGE_RUNTIME ?= edu-cms:local
IMAGE_SERVE ?= edu-cms-serve:local
RELEASE_LABELS = $(if $(RELEASE_COMMIT),--label "org.opencontainers.image.revision=$(RELEASE_COMMIT)" \
    --label "org.opencontainers.image.version=$(patsubst v%,%,$(RELEASE_TAG))" \
    --label "org.opencontainers.image.source=$(RELEASE_SOURCE)")

check: guard-lock guard-rust fmt clippy test test-release-tag test-rust-cooldown ## The lockfile, the Rust pins, the format, the lints and the tests

guard-lock: ## Cargo.lock lists only the four crates of this workspace
	@sh scripts/check-lock.sh Cargo.lock

# The Dockerfile and rust-toolchain.toml name the same Rust.
guard-rust:
	@image=$$(sed -n 's/^FROM rust:\([0-9.]*\)-.*/\1/p' Dockerfile); \
	channel=$$(sed -n 's/^channel = "\([0-9.]*\)"$$/\1/p' rust-toolchain.toml); \
	if [ -z "$$image" ] || [ "$$image" != "$$channel" ]; then \
	  line=$$(grep -n '^FROM rust:' Dockerfile | head -n 1 | cut -d: -f1); \
	  echo "Dockerfile:$${line:-1}:1: error: the FROM tag names Rust $${image:-?} and rust-toolchain.toml names $${channel:-?}; bump both together" >&2; \
	  exit 1; \
	fi

fmt:
	cargo fmt --all --check
	rustfmt --edition 2024 --check scripts/check-rust-cooldown.rs tests/check-release-workflow.rs

clippy:
	cargo clippy --workspace --all-targets --locked --offline -- -D warnings

test:
	cargo test --workspace --locked --offline

test-release-tag: ## Check release triggers and exercise tag selection against local Git history
	sh tests/check-release-tag.sh
	@set -eu; work=$$(mktemp -d); trap 'rm -rf "$$work"' EXIT; \
	  rustc --edition=2024 -D warnings --test tests/check-release-workflow.rs -o "$$work/workflow-tests"; \
	  "$$work/workflow-tests"

test-rust-cooldown: ## Exercise the cooldown without contacting either registry
	sh tests/check-rust-cooldown.sh

guard-rust-cooldown: ## Check the age of Rust pins changed since the PR base (locally, origin/main)
	sh scripts/check-rust-cooldown.sh

website: ## Clone or update the website into .cache/website, unless WEBSITE names another checkout
	@if [ "$(WEBSITE)" = "$(WEBSITE_CACHE)" ]; then \
	  sh scripts/fetch-website.sh "$(WEBSITE_CACHE)" "$(WEBSITE_REPO)" "$(WEBSITE_REF)"; \
	fi

check-website: website ## Check and build rust-edu.org with the CLI and the dashboard
	cargo build -p edu-site --bin edu-cms --locked --offline
	sh tests/check-website.sh "$(CMS_BIN)" "$(WEBSITE)"
	EDU_WEBSITE="$(abspath $(WEBSITE))" cargo test -p edu-site --test website --locked --offline

install: ## Install edu-cms and edu from this checkout into Cargo's bin directory
	cargo install --path crates/site --bins --locked --offline

image: ## Build the static runtime and serve images of WORKSPACE for the Docker platform
	docker build --build-context generator="$(WORKSPACE)" --target runtime $(RELEASE_LABELS) -t "$(IMAGE_RUNTIME)" .
	docker build --build-context generator="$(WORKSPACE)" --target serve -t "$(IMAGE_SERVE)" .

test-image: image website ## Check, build and serve the fixture site and the website with the images
	sh tests/check-image.sh "$(WORKSPACE)" "$(WEBSITE)" "$(IMAGE_RUNTIME)" "$(IMAGE_SERVE)"

release-artifacts: guard-rust ## Check the tagged WORKSPACE and package the tested Linux image and CLI
	@test -n "$(RELEASE_TAG)" && test -n "$(RELEASE_COMMIT)" && test -n "$(RELEASE_SOURCE)" && test -n "$(RELEASE_DIR)"
	sh scripts/check-lock.sh "$(WORKSPACE)/Cargo.lock"
	cargo fmt --manifest-path "$(WORKSPACE)/Cargo.toml" --all --check
	cargo clippy --manifest-path "$(WORKSPACE)/Cargo.toml" --workspace --all-targets --locked --offline -- -D warnings
	cargo test --manifest-path "$(WORKSPACE)/Cargo.toml" --workspace --locked --offline
	$(MAKE) test-image
	sh scripts/package-release.sh "$(RELEASE_TAG)" "$(IMAGE_RUNTIME)" "$(RELEASE_DIR)"
