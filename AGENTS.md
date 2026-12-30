# AGENTS.md

Context for AI assistants working in this repository. Read this before editing.

## What this is

A dual-mode site: an interactive CRT terminal and a plain static website, sharing
one body of content. The terminal's shell is Rust compiled to WebAssembly; the
site is built by Zola.

```
├── content/            # Markdown. The single source of truth
├── data/               # fortunes.toml, site_content.toml
├── shell/         # the kernel, in Rust: the command interpreter.
│                      # A native library, and the `tt` binary
├── web/           # the browser front door, in Rust: the WASM exports and
│                      # the browser host. Depends on shell/
├── templates/          # Zola / Tera templates
├── static/             # js, css, fonts. WASM is built into static/js/wasm
├── scripts/zola/       # index.json generation, parity check, link check
├── tests/              # kernel smoke test + golden JSON reference
├── zola.toml
└── Makefile
```

## Commands

```bash
make build          # WASM -> link check -> Zola -> index.json -> parity check
make serve          # dev server on http://127.0.0.1:1111
make dev            # dev server + WASM rebuild on change
make build-wasm     # Rust -> WASM into static/js/wasm
make check-links    # verify every external link still resolves
make accept-content # after an intentional content edit, see "Parity"
make shell          # the same kernel, on your terminal
make spike          # build and serve the WebGL prototype, see the spike doc
make test           # Rust unit tests, the kernel in a browser, the display in a browser
```

## Two front doors, one kernel

`shell` is the kernel, a library with no browser dependency. `web` is the browser
front door: it depends on `shell` and exports its entry points to JavaScript with
`#[wasm_bindgen]`. Your terminal reaches the kernel directly through
`shell/src/bin/tt.rs`. `make shell` runs it, or `tt "ls -l /posts"` for one
command, from the repository root.

The binary is deliberately thin: it loads `public/index.json`, calls
`shell::process_input`, prints what comes back. A behaviour that exists only in
`tt` is a behaviour the site does not have, which is the whole reason for
running it.

What keeps both working is that the kernel never touches the browser or the
operating system directly. Everything it needs from its surroundings comes
through one trait, `Host` in `shell/src/host.rs`:

| Method | Browser (`web/src/lib.rs`) | Command line (`shell/src/host.rs`) |
|---|---|---|
| `random` | `Math.random` | seeded xorshift from the clock |
| `now_string`, `date_string` | `js_sys::Date` | civil-from-days, in UTC |
| `store_*` | `localStorage` | `.tt-files/` |
| `setting_*` | `localStorage` (`tecnoter_*` keys) | kept for the session only |
| `get_text` | `fetch` | reads the built site from disk |
| `print`, `debug` | `window.terminalUI.print`, console | stdout, `TECNOTER_DEBUG` |

The web front door installs its host at module start (and again in each export,
since a test harness does not always run the start function). Until a host is
installed the kernel uses a fallback: the operating system's on the command line,
an inert one in the browser. The kernel's free functions (`rng::random`,
`clock::now_string`, `storage::read`, `http::get_text`, `ui::emit`) keep their
signatures and delegate to the host, so the rest of the kernel does not know it
is there.

`ui::emit` no longer decodes entities: the converter does that before the JSON
is written, so the text is already characters.

The output the kernel produces never includes markup, and a line that needs the
browser to do something (open a URL) is a typed line, not text: `social` returns
`Outcome::Open` and the shell emits an `openUrl` line the browser opens.

Cargo reads release profiles only from the root package, so the browser build's
profile is in `web/Cargo.toml`, not in `shell/Cargo.toml`.

## The command table

`shell/src/registry.rs` is the only place a command is listed. `help`,
`man`, completion and the "command not found" suggestion all read it. It used to
be written out four times and they disagreed — `help` advertised `stats`, which
nothing routed. When adding a command, add it there **and** add the dispatch arm;
a test fails if the completer and the table get out of step.

## Output is text

The kernel emits `WasmLine { text, line_type }` and never markup. The display
writes with `textContent`. Both halves matter: a line containing `<` used to
disappear because the display used `innerHTML`, and a remote ANSI art file was
being handed markup. Styling belongs in `static/css/terminal.css`, keyed on the
line type (`md-heading`, `md-list`, `ansi-art`, `cowsay`).

## Content has two projections

- `cat` reads `public/<section>/<slug>/index.json` — plain text, what the site has
  always shown.
- `bat` reads `public/<section>/<slug>/index.md` — the original Markdown, emitted
  by the same script. `check-parity.py` only inspects `index.json`, so these are
  invisible to the content gate.

Two contracts matter when adding to these. **`http::get_text` must call its
callbacks late**, never inline: `cat` returns "Reading X..." and the callback
prints the body, so an inline callback prints them the wrong way round.
**Pacing is not the kernel's job** — the browser ticks `matrix` on a timer, and
`tt` drains the counter instead. The kernel decides *how many*; each front door
decides *when*.

## The render layer is not the kernel

`shell/src/render/` holds what draws the screen: the cell grid, the glyph
charset, and the browser-facing exports. It is separated because the dependency
shape makes it a real seam, not by convention:

| Module | Depends on |
|---|---|
| `render/grid.rs` | nothing in the crate |
| `render/screen_api.rs` | `render/grid` |
| `render/charset.rs` | `text` (the entity table) |

Nothing in `render/` knows what a command does, and the shell does not know
`render/` exists. Everything else in the crate — `state`, `fs`, `completer`,
`registry`, `tokenize`, `editor`, `commands/` — is the kernel proper: the command
interpreter. **"Kernel" means that, not the crate.** Using it for the whole crate
is what hid the split.

The grid keeps two things and they must not be merged: `transcript()` is every
line ever printed, which is what the text layer carries so the page can be
searched and selected, and `viewport(offset)` is one screen's worth of it back
from the live bottom, which is what the canvas draws. A row leaving the top of
the buffer is pushed onto a scrollback history rather than discarded, capped by
`render::grid::MAX_HISTORY` — a different constant from the one of the same name
in `state.rs`, which caps the *command* history at 100. Nothing draws the
scrolled-back view yet; the site still uses the DOM display.

The other naming problem, and the reason for it: the package is
`tecnoter-shell` and the directory is `shell/`, and most of the shell is not
WebAssembly — it runs natively as `tt` too. The directory used to be
`shell_wasm/`, which named the target rather than the thing. It was renamed
because the name was wrong, not because the watcher made it easy: `make dev`
watches that path, so the rename is a reason to restart it once, not a reason
to keep a name that misdescribes the crate.

Line types (`md-heading`, `bbs-border`, `cowsay`) are *not* in `render/`. They
are content the commands produce, and the display consumes them, so the commands
own them; `render/` is only about pixels.

## The JS/Rust boundary

**JavaScript owns the DOM, the canvas, and event plumbing. Rust owns everything
that decides something.** If a line of JavaScript reads "if the state is X then
do Y", it is in the wrong language and belongs in the shell.

This was not the original design. `static/js/` carried a second copy of path
resolution, the virtual filesystem, command history, the completion decision, the
command table, and the content fetch, all of which the kernel already had. Three
implementations of the directory tree could disagree, and the copies that
disagreed were the JS ones. `docs/terminal-rendering-spike.md` records why, and
what the same rule implies for the renderer, which is now a prototype rather
than an idea.

Concretely, when touching the shell:

- Directory contents come from `shell/src/fs.rs`, derived from
  `SystemState`. Do not build a filesystem in JS.
- A command that needs to emit a line implements it in
  `shell/src/commands/`. Rust reaching back into JS to re-enter a JS
  implementation via an `internalInstruction` string is the smell to look for;
  the only instructions that remain are things a browser alone can do (open a
  URL, blank the window).
- The kernel holds the state. `web` exports a `Kernel` object: a line goes in
  and `{ lines, state, handled }` comes back. The state is not sent in, so a
  keystroke costs a line.
- `state` in `system.js` is a mirror, kept current by `syncState` after each
  reply. The browser changes a kernel field through `setState({...})`, which
  updates the mirror and patches the kernel. A field the kernel owns must be in
  `KERNEL_KEYS` in `system.js` and in `SystemState` in Rust, or the change never
  reaches the kernel. Browser-only fields (the timers, the mode) are not in
  `KERNEL_KEYS` and are never sent.
- Completion and inline suggestions are `Kernel.complete()` and
  `Kernel.suggest()`. The display applies the result; it does not choose it.

## Rules

- **Never edit build output.** `public/` and
  `static/js/wasm/` are generated and gitignored. Commit sources only.
- **WASM output goes to `static/`, not `public/`.** `zola build` clears
  `public/`, so building straight into it is undone on the next run.
- **Rust and JS types must match exactly.** `serde(rename_all = "camelCase")` on
  every struct that crosses the boundary; JS state keys are camelCase.
- **`group` is unusable as a front-matter key.** Tera parses `page.group` as the
  built-in `group` filter, so the field silently evaluates to nothing. Zola's nav
  comes from `[extra].nav` in `zola.toml` instead.
- **Content uses TOML front matter** (`+++`), not YAML.
- **Test the kernel in a browser, not just with `cargo test`.** The kernel is
  WebAssembly, so `cargo test` cannot exercise anything that touches the DOM or
  `js_sys` — including `matrix`, which draws its characters from
  `Math::random`. `make test` runs three halves; the browser ones are what would
  have caught the completion and history bugs described in the changelog.

## The terminal's data feed

The terminal reads two kinds of JSON, plus the Markdown beside them, all
generated by `scripts/zola/build-index-json.py` after the Zola build. Zola has
no per-page output format, so they cannot be templates.

| File | Read by | Purpose |
|------|---------|---------|
| `index.json` | `static/js/system.js` | posts, pages, socials, fortunes, systemInfo |
| `<section>/<slug>/index.json` | `shell/src/commands/cat.rs` | page body, for `cat` |
| `<section>/<slug>/index.md` | `shell/src/commands/bat.rs` | the original Markdown, for `bat` |

Consequences worth remembering:

- `fortunes` is `Vec<Fortune>`, **not** `Vec<String>`. The JSON is
  `[{"text":"..."}]` and `Fortune` is a struct with a `text: String` field. This
  mismatch caused a deserialization failure once already - if you see
  `WASM: Critical state deserialization failure`, suspect a type drift first.
- Adding a page needs nothing extra - the script walks `content/`. Adding a
  *type* means updating both the Rust struct and the script.
- `cat` fetches asynchronously via `spawn_local`, so a missing file reports an
  error line after the prompt returns, not at the prompt.

## Deployment paths

Every asset reference, the `index.json` fetch, and the URLs inside that file go
through a base path: empty on the live site, `/<repo>/pr-<n>/` for a pull request
preview. It reaches the templates via `get_env(name="TECNOTER_BASE")`, and
`static/js/terminal.js` reads the same value from `window.SITE_BASE`.

The Rust side needs nothing: `cat` builds its fetch URL from the `url` field in
`index.json`, so prefixing that one field covers it, and `bbs.js` and
`commands.js` with it. `check-parity.py` strips the prefix before comparing, so
the gate checks content rather than deployment path.

`make preview N=42` reproduces a preview build locally.

## Parity

`make build` runs `check-parity.py`, which compares the generated JSON against
`tests/golden/`. **Any content edit fails the build**, because the
reference is a snapshot rather than a live comparison. After an intentional
edit, build first and then accept:

```bash
make build            # fails parity, but leaves the new output in public/
make accept-content   # records public/ as the new reference
```

`accept-content` records whatever is in `public/`, so running it before the
build records the old output and parity keeps failing.

The reference was seeded from the Hugo build that preceded Zola, and the
converter used to copy Hugo's `.Plain`: headings merged into their paragraphs
and a whole list into one run-on line. It no longer does - headings, paragraphs
and list items each get a line, and a link prints its address beside its text,
since a terminal cannot follow it. Hard line breaks and smartypants are kept.
If parity fails on a page whose prose did not change, the converter probably
regressed.

## Adding a command

1. `shell/src/commands/<name>.rs`
2. **Add it to `shell/src/registry.rs`** — the same table `help`, `man` and the
   argument check are generated from. Skipping this is how `help` came to
   advertise a command nothing routed.
3. Add the dispatch arm in `shell/src/shell.rs`
4. `cd shell && cargo test` to check
5. `make test` — a command that needs the network or a timer has to be checked in
   the browser half, because `cargo test` cannot reach either

`handle` does not have one shape: most take `(state, args)`, some take only
`state` or only `args`, `cd` returns a struct because the caller needs the new
working directory, and `bat` returns lines because it renders a document. The
registry entry is what the rest of the shell reads, so it matters more than the
signature.

**A command that finishes after it was dispatched cannot report anything by
returning.** `cat`, `bat`, `curl` and `ansi` all resolve their fetch on a later
turn of the event loop, so at the moment they run there is no outcome yet. They
record the status in the fetch callback and it is carried by the next command,
taken rather than read so it is reported exactly once. A new command that works
this way needs the same two halves; a status that is always zero for exactly the
commands most likely to fail is worse than none.

## Testing

Three layers, because they can only be run in three different places.

| | Language | Where | How |
|---|---|---|---|
| Unit tests | Rust `#[test]` | anywhere | `make test-rust` |
| Kernel tests in a browser | Rust `#[wasm_bindgen_test]` | real chrome | `make test-browser` |
| Display tests | JavaScript | real chrome | `make test-display` |

`make test` runs all three.

**The unit tests** cover the pure logic: the filesystem, completion, escaping,
the argument check, exit statuses, the cell grid, the clock, the editor. They
need nothing running.

**The kernel tests** exist because of one thing `cargo test` cannot reach: every
call goes out to JavaScript and comes back, so a field that is not serialised is
silently lost on the way. `wasm-bindgen-test` runs them in the browser the module
was written for. The state fixture is built in Rust, so a field added to the
state and forgotten there fails rather than defaulting quietly.

**The display tests** cover what has a DOM: the page's own text, the browser's
storage, the font, the keys, the width. They run on Node's built-in test runner
over the DevTools protocol, so there is nothing to install — no npm, no browser
download. These are the ones that caught the bugs that mattered: the prompt
printing its own HTML into the scrollback, and output containing `<` being
swallowed.

A missing browser **skips** rather than fails, on both browser halves. That is a
judgement call, and a contentious one: a skip is invisible unless someone looks.
The display tests are therefore also in CI, where a browser is always present.

### Running the browser halves locally

`make test-browser` needs `chromedriver`; `make test-display` needs `chromium` or
`google-chrome`. Both can be pointed elsewhere with `CHROMEDRIVER=` and `CHROME=`.

The display suite takes a couple of minutes: each check boots the terminal from
scratch, which is slow but means no check can depend on another's leftovers.

## History

The directory was `shell_wasm/` until it was renamed, which is why the migration
write-ups and the changelog still say `shell_wasm/`: they record what was true
at the time.

`docs/hugo-to-zola-migration.md` records the Zola port: what Tera and Hugo
disagree about, and the traps. `docs/architecture.md` covers the terminal
internals. `docs/terminal-rendering-spike.md` covers the display layer and the
JS/Rust boundary above. `docs/archive/` holds superseded plans and investigations, and
`docs/development.md` is historical too - their file paths predate the migration.
