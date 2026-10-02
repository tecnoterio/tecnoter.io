.PHONY: help build serve dev build-content clean build-wasm accept-content preview test test-kernel shell spike font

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
	@echo "  make clean          Remove build artifacts"

# Production build. WASM goes to static/ first so the Zola build copies it into
# public/ with everything else; zola build clears public/, so building straight
# into public/ would be undone on the next run.
# The font is checked in, so this is not part of `build` — it needs a cached
# download of a 2 MB family to subset. Run it when the charset changes.
font:
	@python3 scripts/build-font.py

# The generator writes into static/, which zola copies into the build output, so
# the order is: generate, then build, then check what was actually published.
build: build-wasm
	@python3 scripts/zola/build-index-json.py .
	zola build
	@python3 scripts/zola/check-parity.py .
	@echo "build complete: $$(du -sh public | cut -f1) in public/"

build-wasm:
	cd shell && wasm-pack build --target web --no-default-features --out-dir ../static/js/wasm

# `make build` fails when content changes, because the parity reference is a
# snapshot rather than a live comparison. Run this to accept the new baseline.
accept-content:
	@python3 scripts/zola/check-parity.py . --update

# Reproduce a pull request preview build. Serve the output from the repo root:
#   make preview N=42 && python3 -m http.server -d public 8000
# then open /tecnoter.io/pr-42/.
preview:
	@test -n "$(N)" || (echo "usage: make preview N=<pr number>" && exit 1)
	TECNOTER_BASE=/tecnoter.io/pr-$(N) $(MAKE) build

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
	 cargo watch -C shell -s "wasm-pack build --target web --out-dir ../static/js/wasm" & \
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

test-rust:
	cd shell && cargo test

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
	  cd shell && CHROMEDRIVER=$${CHROMEDRIVER:-$(CHROMEDRIVER)} wasm-pack test --headless --chrome -- --no-default-features; \
	else \
	  echo "skipped: the browser tests need chromedriver"; \
	  echo "  install it, or set CHROMEDRIVER=/path/to/chromedriver"; \
	fi

# The display half, which no Rust test can reach: the page's own text, the
# browser's storage, the font, and the keys. Node's built-in runner over the
# DevTools protocol, so there is nothing to install.
CHROME ?= $(shell command -v chromium chromium-browser google-chrome google-chrome-stable 2>/dev/null | head -1)
test-display:
	@if [ -n "$(CHROME)" ]; then \
	  CHROME=$(CHROME) node --test tests/display.test.mjs; \
	else \
	  echo "skipped: the display tests need a browser (set CHROME=/path/to/chrome)"; \
	fi

clean:
	rm -rf public
	cd shell && cargo clean
