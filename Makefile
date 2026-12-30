.PHONY: help build serve dev build-content clean build-wasm size-budget lint accept-content preview check-links test test-ci test-kernel shell spike font

help:
	@echo "tecnoterio - Zola + Rust/WASM"
	@echo ""
	@echo "  make build          Full production build (WASM + Zola + index.json + parity)"
	@echo "  make serve          Zola dev server on :1111"
	@echo "  make dev            Zola server + WASM watch (live reload)"
	@echo "  make build-wasm     Compile Rust shell to WASM into static/js/wasm"
	@echo "  make preview N=42     Build like PR 42, for checking a preview locally"
	@echo "  make accept-content Accept current build as the parity baseline (after an intentional content edit)"
	@echo "  make shell          The same kernel, on your terminal (builds first)"
	@echo "  make spike          Serve the WebGL prototype; Ctrl-C to stop"
	@echo "  make font           Rebuild the terminal web font (subset of a Nerd Font)"
	@echo "  make test           Rust unit tests, browser kernel tests, display tests"
	@echo "  make test-browser   Kernel tests inside a real browser (Rust)"
	@echo "  make test-display  Display tests in a real browser (no dependencies)"
	@echo "  make test-ci        What CI runs, in a clean checkout of HEAD"
	@echo "  make check-links    Verify every external link still resolves (also runs in build)"
	@echo "  make clean          Remove build artifacts"

# Production build. WASM goes to static/ first so the Zola build copies it into
# public/ with everything else; zola build clears public/, so building straight
# into public/ would be undone on the next run.
# The font is checked in, so this is not part of `build` — it needs a cached
# download of a 2 MB family to subset. Run it when the charset changes.
font:
	@python3 scripts/build-font.py

# The display face, same arrangement and for the same reason: checked in, not
# part of `build`, run when the character set changes. Separate from `font`
# because it comes from a different source — one Google font rather than the
# Nerd Font family — and serves a different purpose.
font-display:
	@python3 scripts/build-display-font.py

# The generator writes into static/, which zola copies into the build output, so
# the order is: generate, then build, then check what was actually published.
build: build-wasm check-links
	@python3 scripts/zola/build-index-json.py .
	zola build
	@python3 scripts/zola/check-parity.py .
	@echo "build complete: $$(du -sh public | cut -f1) in public/"

# External links rot, and a dead reference inside a post about rigour undercuts
# the post. Soft failures (rate limits, blocked requests) are reported but do
# not fail the build, so a flaky third party cannot block a release.
check-links:
	@if [ -n "$(SKIP_LINKS)" ]; then echo "check-links: skipped (SKIP_LINKS set)"; exit 0; fi
	@python3 scripts/zola/check-links.py

# The kernel is the largest asset the site ships, on every page that runs a
# shell, so the release build gets a pass from binaryen after wasm-pack. It is
# worth about 1.2% of the binary and 0.2% gzipped, which is not the 15-30% the
# linker and this pass are usually claimed to be worth together — gzip collapses
# most of what they remove. See docs/archive/plan.md 3.7, which records the measurement
# rather than the expectation.
#
# Skipped, not fatal, when binaryen is absent: a machine without it should still
# build the site, and a developer should not have to install a toolchain to see
# their change. CI has it, so the shipped artefact is always the smaller one.
WASM_SRC = static/js/wasm/tecnoter_shell_bg.wasm
build-wasm:
	cd web && wasm-pack build --target web --out-dir ../static/js/wasm --out-name tecnoter_shell
	@if command -v wasm-opt >/dev/null 2>&1; then \
	  wasm-opt -Oz --enable-bulk-memory --enable-nontrapping-float-to-int \
	    $(WASM_SRC) -o $(WASM_SRC).opt && mv $(WASM_SRC).opt $(WASM_SRC); \
	  echo "  wasm        optimised with wasm-opt -Oz"; \
	else \
	  echo "  wasm        skipped wasm-opt (binaryen not installed)"; \
	fi

# The WASM kernel is shipped to every visitor on every page that runs a shell,
# so its size is a budget. Measured as gzip, which is what the browser downloads.
# Run after build-wasm. The limit is 150 KB; the current build is well under it.
WASM_BUDGET = 153600
size-budget:
	@gz=$$(gzip -9c $(WASM_SRC) | wc -c); \
	echo "  wasm        $$gz bytes gzipped (budget $(WASM_BUDGET))"; \
	if [ $$gz -gt $(WASM_BUDGET) ]; then echo "  wasm        over budget"; exit 1; fi

# `make build` fails when content changes, because the parity reference is a
# snapshot rather than a live comparison. Run this to accept the new baseline.
accept-content:
	@python3 scripts/zola/check-parity.py . --update

# Reproduce a pull request preview build. Serve the output from the repo root:
#   make preview N=42 && python3 -m http.server -d public 8000
# then open /tecnoter.io/pr-42/.
preview:
	@test -n "$(N)" || (echo "usage: make preview N=<pr number>" && exit 1)
	TECNOTER_BASE=/tecnoter.io/pr-$(N) $(MAKE) build SKIP_LINKS=1

# The generator writes into static/, which zola serve exposes directly, so the
# terminal has its content on the dev server. It is not re-run on content edits;
# restart to regenerate.
serve:
	@python3 scripts/zola/build-index-json.py . >/dev/null
	zola serve --port 1111

# Development: rebuild WASM on change; Zola reloads HTML on change.
# Without the generator step the dev server has no /index.json, so the terminal
# boots with no content and every content command fails. That is what made this
# loop look broken.
dev: build-content
	(trap 'kill 0' SIGINT; \
	 cargo watch -C web -w ../shell/src -s "wasm-pack build --target web --out-dir ../static/js/wasm --out-name tecnoter_shell" & \
	 (zola serve --port 1111) & \
	 wait)

build-content:
	@python3 scripts/zola/build-index-json.py . >/dev/null

# The WebGL prototype, in a real browser. Foreground: it prints its URL and
# holds the terminal until Ctrl-C, so it is never left running unnoticed.
# Takes the first free port at or above SPIKE_PORT rather than insisting on
# one. `make spike --open` also opens a browser.
SPIKE_PORT ?= 8816
spike: build
	@python3 tests/serve-spike.py $(filter --open,$(MAKECMDGOALS))

# The shell kernel runs on a terminal as well as in the browser: same crate,
# different front door. The binary is thin on purpose — every decision it makes
# is the kernel's.
shell: build
	@cd shell && cargo run --release --bin tt

test: test-rust test-browser test-display

# What CI runs, in a clean checkout of HEAD, with missing browsers as failures
# rather than skips. See scripts/ci-local.sh.
test-ci:
	@scripts/ci-local.sh

test-rust: lint
	cd shell && cargo test

# The library is held to clippy's default lints. Test fixtures still set struct
# fields after Default::default(); that is a style lint in test code only, and
# it is left out here until those fixtures are rewritten.
lint:
	cd shell && cargo fmt --check && cargo clippy --no-default-features --lib -- -D warnings
	cd web && cargo fmt --check

# The kernel's browser half, in Rust. This is where "the state survived the
# round trip through JavaScript" is actually checked, so it runs the module in
# the browser it was written for rather than approximating it.
#
# Skipped, not failed, when there is no browser: a machine without one is not a
# machine with a broken shell. `wasm-pack test` does not distinguish the two, so
# the check is here.
CHROMEDRIVER ?= $(shell command -v chromedriver 2>/dev/null)
test-browser:
	@if command -v chromedriver >/dev/null 2>&1 || [ -n "$(CHROMEDRIVER)" ]; then \
	  cd web && CHROMEDRIVER=$${CHROMEDRIVER:-$(CHROMEDRIVER)} wasm-pack test --headless --chrome; \
	else \
	  echo "skipped: the browser tests need chromedriver"; \
	  echo "  install it, or set CHROMEDRIVER=/path/to/chromedriver"; \
	fi

# The display half, which no Rust test can reach: the page's own text, the
# browser's storage, the font, and the keys. Node's built-in runner over the
# DevTools protocol, so there is nothing to install.
CHROME ?= $(shell command -v chromium chromium-browser google-chrome google-chrome-stable 2>/dev/null | head -1)
# The display tests serve public/, so they build it first. Without this they
# passed on any machine that had built the site once and failed on a clean
# checkout, which is what CI is: 24 of 25 failed there before anyone noticed.
test-display: build
	@if [ -n "$(CHROME)" ]; then \
	  CHROME=$(CHROME) node --test tests/display.test.mjs; \
	else \
	  echo "skipped: the display tests need a browser (set CHROME=/path/to/chrome)"; \
	fi

clean:
	rm -rf public
	cd shell && cargo clean
