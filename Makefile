# tourcast
#
# `make check` is the gate. It must stay runnable in CI, which means it must
# never invoke the capture sidecar: that needs a real display and a GPU.

CARGO ?= cargo
WASM_TARGET := wasm32-unknown-unknown

# Crates that must compile for wasm32. tourcast-core is shared with the browser;
# tourcast-web is the browser bundle itself.
WASM_CRATES := -p tourcast-core
NATIVE_CRATES := -p tourcast-core -p tourcast-capture -p tourcast-cards \
                 -p tourcast-render -p tourcast-jobs

.DEFAULT_GOAL := check

.PHONY: check
check: fmt-check typecheck-rust typecheck-wasm clippy test ## Everything CI runs
	@echo "make check: OK"

.PHONY: typecheck-rust
typecheck-rust: ## Typecheck the native build
	$(CARGO) check --locked --all-targets $(NATIVE_CRATES)
	$(CARGO) check --locked -p tourcast-web --no-default-features --features ssr

# Typechecking twice is not redundant. The native and wasm builds disagree
# whenever a native-only crate leaks into shared code -- tokio, the filesystem,
# a getrandom backend -- and the native build alone will not tell you.
.PHONY: typecheck-wasm
typecheck-wasm: ## Typecheck the wasm build
	$(CARGO) check --locked --target $(WASM_TARGET) $(WASM_CRATES)
	$(CARGO) check --locked --target $(WASM_TARGET) -p tourcast-web \
		--no-default-features --features hydrate

.PHONY: clippy
clippy: ## Lint, warnings are errors
	$(CARGO) clippy --locked --all-targets $(NATIVE_CRATES) -- -D warnings
	$(CARGO) clippy --locked -p tourcast-web --no-default-features --features ssr -- -D warnings

.PHONY: test
test: ## Run the test suite (no capture; see capture-smoke)
	$(CARGO) test --locked $(NATIVE_CRATES)

.PHONY: fmt
fmt: ## Format
	$(CARGO) fmt --all

.PHONY: fmt-check
fmt-check: ## Check formatting
	$(CARGO) fmt --all -- --check

.PHONY: sidecar-check
sidecar-check: ## Syntax-check the capture sidecar (no browser launched)
	node --check capture/src/capture.mjs

.PHONY: sidecar-install
sidecar-install: ## Install sidecar dependencies and Chromium
	cd capture && npm install && npx playwright install chromium

# ---------------------------------------------------------------------------
# Targets below need a display and/or external binaries. NOT part of `check`.
# ---------------------------------------------------------------------------

.PHONY: capture-smoke
capture-smoke: ## Run a real capture. Requires DISPLAY and a GPU. Never in CI.
	@if [ -z "$$DISPLAY" ]; then \
		echo "capture-smoke needs a real display; Matterport is WebGL and"; \
		echo "headless Chromium falls back to SwiftShader (unusable footage)."; \
		exit 1; \
	fi
	$(CARGO) test --locked -p tourcast-capture -- --ignored

.PHONY: serve
serve: ## Run the server (needs cargo-leptos for the wasm bundle)
	$(CARGO) leptos watch

.PHONY: tools
tools: ## Report which external binaries are present
	@printf 'cargo    : %s\n' "$$($(CARGO) --version 2>/dev/null || echo MISSING)"
	@printf 'node     : %s\n' "$$(node --version 2>/dev/null || echo MISSING)"
	@printf 'typst    : %s\n' "$$(typst --version 2>/dev/null || echo 'MISSING (cards will not render)')"
	@printf 'ffmpeg   : %s\n' "$$(ffmpeg -version 2>/dev/null | head -1 || echo 'MISSING (video will not assemble)')"
	@printf 'DISPLAY  : %s\n' "$${DISPLAY:-unset (capture will refuse to run)}"

.PHONY: help
help: ## List targets
	@grep -hE '^[a-zA-Z_-]+:.*?## .*$$' $(MAKEFILE_LIST) \
		| awk 'BEGIN {FS = ":.*?## "}; {printf "  \033[36m%-16s\033[0m %s\n", $$1, $$2}'
