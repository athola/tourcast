SHELL := /bin/bash
.DEFAULT_GOAL := help

CAPTURE_DIR := capture
WASM_TARGET := wasm32-unknown-unknown
TYPST_DIR   := typst
OUT_DIR     := out

# Every Typst entrypoint that must compile cleanly.
TYPST_SRCS := $(wildcard $(TYPST_DIR)/*.typ)

.PHONY: help
help: ## Show this help
	@grep -hE '^[a-zA-Z_-]+:.*?## ' $(MAKEFILE_LIST) \
		| awk 'BEGIN{FS=":.*?## "}{printf "  \033[36m%-18s\033[0m %s\n", $$1, $$2}'

# ---------------------------------------------------------------- toolchain --

.PHONY: tools
tools: ## Install the toolchain this repo expects
	rustup component add rustfmt clippy
	rustup target add wasm32-unknown-unknown
	cargo install --locked cargo-leptos leptosfmt typst-cli typstyle
	cd $(CAPTURE_DIR) && npm ci
	cd $(CAPTURE_DIR) && npx playwright install chromium
	$(MAKE) sidecar-build

# --------------------------------------------------------------- formatting --

.PHONY: fmt
fmt: ## Format Rust, Leptos views, TypeScript, and Typst
	cargo fmt --all
	leptosfmt crates/tourcast-web/src
	cd $(CAPTURE_DIR) && npx prettier --write "src/**/*.ts"
	typstyle -i $(TYPST_DIR)

.PHONY: fmt-check
fmt-check: ## Verify formatting without writing (CI)
	cargo fmt --all -- --check
	leptosfmt --check crates/tourcast-web/src
	cd $(CAPTURE_DIR) && npx prettier --check "src/**/*.ts"
	typstyle --check $(TYPST_DIR)

# ------------------------------------------------------------------ linting --

.PHONY: lint
lint: lint-rust lint-ts ## Run all linters

# --all-features is deliberately NOT used on tourcast-web: it would enable ssr
# and hydrate together, which is the classic Leptos misconfiguration. The web
# crate is linted under ssr explicitly.
.PHONY: lint-rust
lint-rust: ## Clippy across the workspace, warnings are errors
	cargo clippy --locked --workspace --all-targets --exclude tourcast-web -- -D warnings
	cargo clippy --locked -p tourcast-web --no-default-features --features ssr -- -D warnings
	# The wasm build is linted too. `typecheck-wasm` is a plain `cargo check`,
	# so without this a warning that only appears under `hydrate` -- an import
	# used solely inside a `#[server]` body, say -- is gated by nothing.
	cargo clippy --locked -p tourcast-core --target $(WASM_TARGET) -- -D warnings
	cargo clippy --locked -p tourcast-web --target $(WASM_TARGET) \
		--no-default-features --features hydrate -- -D warnings

.PHONY: lint-ts
lint-ts: ## ESLint the Playwright capture sidecar
	cd $(CAPTURE_DIR) && npx eslint "src/**/*.ts"

# -------------------------------------------------------------- typechecking --

.PHONY: typecheck
typecheck: typecheck-rust typecheck-wasm typecheck-ts typecheck-typst ## Typecheck everything

.PHONY: typecheck-rust
typecheck-rust: ## cargo check on the native targets
	cargo check --locked --workspace --all-targets --exclude tourcast-web
	cargo check --locked -p tourcast-web --no-default-features --features ssr

# Typechecking twice is not redundant. Native and wasm disagree exactly when a
# native-only crate leaks into shared code, and the native build will not warn
# you. tourcast-core is checked here explicitly because it is the crate that
# actually carries the wasm constraint -- checking only tourcast-web would let a
# leak into core go unnoticed until the browser bundle broke.
.PHONY: typecheck-wasm
typecheck-wasm: ## cargo check the shared crate and Leptos client against wasm32
	cargo check --locked -p tourcast-core --target $(WASM_TARGET)
	cargo check --locked -p tourcast-web --target $(WASM_TARGET) \
		--no-default-features --features hydrate

.PHONY: typecheck-ts
typecheck-ts: ## tsc with no emit
	cd $(CAPTURE_DIR) && npx tsc --noEmit

# Templates read their listing from a JSON file handed in as `--input data=`,
# so compiling without one fails on a missing dictionary key rather than on
# anything about the template. The example listing exists for exactly this.
# Dimensions are passed too: `endcard` and `lower-third` size their page from
# them, and a missing value would silently fall back to the default rather
# than exercising what tourcast-render actually sends.
LISTING := assets/listing.example.json

.PHONY: typecheck-typst
typecheck-typst: ## Compile every Typst entrypoint to a throwaway dir
	@mkdir -p $(OUT_DIR)/typecheck
	@for f in $(TYPST_SRCS); do \
		echo "  typst check $$f"; \
		typst compile --root . \
			--input data=$(LISTING) \
			--input width=1080 \
			--input height=1920 \
			"$$f" "$(OUT_DIR)/typecheck/$$(basename $$f .typ).pdf" || exit 1; \
	done

# -------------------------------------------------------------------- tests --

.PHONY: test
test: ## Run the Rust test suite (never invokes capture; see capture-smoke)
	cargo test --locked --workspace --exclude tourcast-web

# --------------------------------------------------------------------- dev --

.PHONY: dev
dev: ## Run the Leptos web client with hot reload
	cargo leptos watch

.PHONY: build
build: ## Release build of the web client and CLI
	cargo leptos build --release
	cargo build --release -p tourcast-cli
	$(MAKE) sidecar-build

# ------------------------------------------------------------------ quality --

.PHONY: check
check: fmt-check lint typecheck test ## Everything CI runs, in CI order

# ------------------------------------------------------------------- capture --
# Needs a real display. Matterport is WebGL and headless Chromium falls back to
# SwiftShader, so this can never be part of `check`.

# The sidecar is TypeScript; node runs `dist/record.js`, so a checkout cannot
# capture until this has run. `make tools` does it for you.
.PHONY: sidecar-build
sidecar-build: ## Compile the Playwright sidecar to capture/dist
	cd $(CAPTURE_DIR) && npm run build

# Exercises the half of the pipeline that does not need a GPU: a real typst
# render, a synthesized clip, a real ffmpeg assembly, then probes the result.
# Needs typst and ffmpeg, so it is not part of `check`; CI runs it separately.
.PHONY: smoke
smoke: ## Render + assemble against real typst and ffmpeg (no capture)
	cargo test --locked -p tourcast-cli --test pipeline_smoke -- --ignored --nocapture

.PHONY: capture-smoke
capture-smoke: sidecar-build ## Real capture against the reference tour. Requires DISPLAY.
	@if [ -z "$$DISPLAY" ]; then \
		echo "capture-smoke needs a real display: Matterport is WebGL and headless"; \
		echo "Chromium falls back to SwiftShader, producing unusable footage."; \
		exit 1; \
	fi
	cargo run --locked -p tourcast-cli -- capture \
		"https://my.matterport.com/show/?m=TpHDzFKGCGi" --aspect vertical

.PHONY: tools-report
tools-report: ## Report which external binaries are present
	@printf 'cargo   : %s\n' "$$(cargo --version 2>/dev/null || echo MISSING)"
	@printf 'node    : %s\n' "$$(node --version 2>/dev/null || echo MISSING)"
	@printf 'typst   : %s\n' "$$(typst --version 2>/dev/null || echo 'MISSING (cards will not render)')"
	@printf 'ffmpeg  : %s\n' "$$(ffmpeg -version 2>/dev/null | head -1 || echo 'MISSING (cuts will not assemble)')"
	@printf 'DISPLAY : %s\n' "$${DISPLAY:-unset (capture will refuse to run)}"

.PHONY: clean
clean: ## Remove build artifacts
	cargo clean
	rm -rf $(OUT_DIR) $(CAPTURE_DIR)/node_modules $(CAPTURE_DIR)/dist
