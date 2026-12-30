# Changelog

Notable changes to tecnoter.io, newest first.

The project has no release tags, so entries follow the commit history. Dates are
the dates work landed, not releases.

---

## Unreleased — BusyBox in the browser, measured and declined

**Status: measured and declined. No code was kept; this is what the measurement
was worth.**

The question was narrow on purpose: **can a real Unix userland run in a plain
static page** — no server runtime, no special response headers, no build step at
the visitor's end? A broad question would not have got an answer, and the
negative answer was easy to believe, because BusyBox forks, execs, reads
`/proc` and talks to a tty, and none of that obviously belongs in a browser.

**It can.** BusyBox 1.38 compiled to a WebAssembly core module, 52 applets,
instantiated by a plain page with `WebAssembly.instantiate` and nothing in
between. Typing at it works: `echo`, `seq` and `grep --help` all answer.

| | Bytes | Gzipped |
|---|---:|---:|
| The userland, wasm plus glue | 363,755 | 165,698 |
| This site's kernel, on every page | 334,893 | 138,524 |
| Ratio | 1.09x | 1.20x |

So a whole Unix userland costs about what this shell costs, and 166 KB gzipped
on top of it. That is nowhere near the 3x the first candidates implied, and the
reason is also the finding: **the build that fits the budget has no shell and
no networking**, which are the only two parts that would have been wanted here.
No `ash` means the `|` and `>` this terminal lacks cannot come from BusyBox; no
`wget` means a static page has no network identity to lend, so the applet that
would have replaced `curl` is not there either. What survived — `grep`, `sed`,
`awk`, `sort` — is text utilities over a filesystem that would be the wrong one:
BusyBox brings its own, and a second filesystem over the same content is the
exact failure that put the virtual filesystem in the kernel in the first place.

**The static-page constraint turned out not to be the hard one**, which is
worth knowing. The WASI runtimes want `SharedArrayBuffer`, which wants
COOP/COEP, and GitHub Pages cannot set response headers — that alone would have
ended it. The emscripten build does not touch it, and the page asserts both
rather than assuming them.

**And our own shell can call one** — which is the finding that made the first
question worth asking, and it is not the obvious answer. The kernel is
WebAssembly, and **WebAssembly cannot instantiate WebAssembly**: there is no
nested instantiation in any shipping browser, so an applet cannot be linked in
and called, not even though both are the same language. What the kernel does
instead is what `http.rs` already does for a URL — it decides, and the host
executes. A command parses the line, checks the applet name, and asks for one
applet through a sixth seam; a host object runs it and hands back the output. The
decision stays in Rust, the execution happens in the page, and the rule that
JavaScript owns the DOM survives: a line of host code that chose *which* applet
would be the violation, and there is none.

**The exit status is the sharpest limit, and it is the kind that ships silently.**
This build does not propagate an applet's status at all: `grep` with no match
returns 0, and an applet that does not exist prints "applet not found" and *also*
returns 0. An applet that failed quietly is indistinguishable from one that
worked. Any integration has to reconstruct what it can see — a missing applet is
127, stderr means failure — and, when it is guessing, record **nothing**. A
quiet failure then leaves `$?` showing the previous command's status, which is a
reading; reporting 0 would be a claim. The `curl` work is why that is a decision
rather than an oversight, and it is the single strongest argument against
adopting any of this.

**The filesystem is the other one, and it is a design choice rather than a
defect.** `busybox ls /` lists BusyBox's own root — `dev`, `home`, `proc`,
`tmp` — and not one of this shell's directories. Mounting the site's content
into it would make the integration worth having and would also make a *fourth*
copy of the directory tree, with no test able to catch the two disagreeing: the
exact failure that put the virtual filesystem in the kernel in the first place.
So it stays unmounted, and the manual says what the command cannot do rather
than letting someone find out by typing a path.

Written up in full — the measurements, the three candidates that did not work,
and the prototype that was built, verified in a browser and then removed — in
[`docs/busybox-spike.md`](docs/busybox-spike.md), which also carries the
digests and the steps to repeat the measurement. Nothing in the site depends on
any of it.

---

## Unreleased — The grid remembers what it printed

**Status: done in the kernel, not yet drawn. 212 Rust tests.**

The one question the rendering spike left open was scrollback, and it has the
answer now: **the cell grid keeps a scrollback region above the screen.** The
row that leaves the top of the buffer is pushed onto a history of rows instead
of being discarded, so the screen is the tail of a transcript that also exists
above it.

This is the same argument the DOM mirror is not optional, applied to the canvas.
A terminal that discards what it printed is a display; the terminal here is a way
of reading posts, and a visitor who has scrolled past a paragraph has to be able
to get back to it.

The two are deliberately separate, because they answer different questions. The
**transcript** is everything, and is what the text layer carries so the page can
be searched and selected. The **viewport** is one screen's worth of it, a given
number of lines back from the live bottom, and is what the canvas draws — a
canvas draws a screen, and drawing ten thousand lines of scrollback on a
200-column terminal is the same cost whether or not anyone is reading it.
Scrolling back is clamped at both ends: it stops at the first line rather than
showing a blank screen, and it stops at the live view.

**History is capped at 5000 lines**, keeping the most recent. A row is a `char`
per column plus its text, so unbounded history on a wide terminal is tens of
megabytes for a visitor who scrolled for fun. `clear` empties it and leaves the
screen running.

What a visitor sees has not changed: the site still uses the DOM display, and
the renderer still draws the live bottom. This is the grid half of the answer,
tested on its own.

### Nesting in a list, which was flat at every level

Two causes, and the second hid the first. The render loop stripped a line's
leading whitespace before the list item ever saw it, so the measurement of how
far in a bullet sat was always zero — which is why adding two spaces on top had
looked like an indent. And the command line trimmed every line it read, so a
line typed into the editor lost its leading whitespace on the way in: a note
containing a list was flattened before it was ever stored. A command is still
trimmed; a line typed into the editor is not.

### A command that fails after it returns now reports it

`cat`, `bat`, `curl` and `ansi` finish *after* they are dispatched — the fetch
resolves on a later turn of the event loop — so at the moment they run there is
nothing to report, and all four reported success whatever happened. The four
most likely commands to fail were the four that could not say so.

The outcome is now recorded when the fetch resolves and carried by the next
command, so `curl <bad>` followed by `echo $?` shows the failure. It is taken rather than
read, so it is reported once and the command after that is clean again. This is
as close as a browser gets to a shell that blocks. The exit statuses are
documented in [`docs/commands.md`](docs/commands.md).

A page whose body arrived but was not the JSON it claims to be was silent too:
the raw text was printed, so it looked like a page that had loaded. That is bad
data, and it reports 65.

---

## Unreleased — The shell moved into the kernel

**Status: done. Verified by 212 Rust tests and 61 browser checks.**

The terminal had two implementations of the same behaviour: the Rust shell that
decides what a command does, and a JavaScript layer that decided the rest. Path
resolution, the virtual filesystem, command history, tab completion, the command
table, `matrix`, `ansi` and the content fetch all existed on both sides, and
nothing stopped them from disagreeing. This puts the second set in the kernel.

The rule now in force: **JavaScript owns the DOM, the canvas and event plumbing;
Rust owns everything that decides something.** If a line of JavaScript reads "if
the state is X then do Y", it is in the wrong language.

`static/js/` went from 1357 to 1185 lines, and `ansi.js` is gone entirely. The
Rust side grew by more than the JavaScript shrank, most of it tests: the kernel
had no unit tests for any of the logic that was duplicated into JS.

### What moved, and why it mattered

- **The virtual filesystem is now derived, not built.** `terminal.js` rebuilt a
  tree of posts, pages, tags and categories from `index.json` on every load, and
  `fs.rs` and `completer.rs` each re-derived their own version. Three copies,
  and the JavaScript one is what the completer consulted. There is now one
  implementation, in `fs.rs`, and `ls`, `cd` and completion all read it.
- **Completion is a decision, and decisions belong in the kernel.** Rust found
  the candidates and JavaScript decided what to do with them — that a match is a
  directory and wants a slash, that several matches share a prefix and want to be
  extended, that a second Tab should list them. Two real exports, `complete()`
  and `suggest()`, now answer both questions; the display just applies the
  result.
- **Command history is state.** It was an array in `system.js` plus index
  arithmetic in `listeners.js`, so the shell did not remember what it had run.
  It is in `SystemState` now, and survives a reload because the display mirrors
  it to `localStorage` on the way through.
- **`matrix` and `ansi` are Rust commands.** Both were implemented in
  JavaScript and reached by Rust emitting an instruction string back to
  JavaScript to re-enter. The kernel now generates the rain and holds the count,
  so it decides when the run is over; the display only paces the ticks. `ansi`
  fetches, strips escapes and escapes HTML in the kernel, where the escaping
  actually has to happen — the art comes from a remote host and the display
  prints through `innerHTML`.
- **One fetch implementation.** `cat`, `curl` and `ansi` each carried their own
  copy of the request and error handling, which is how their error messages
  drifted apart. They share `http.rs` now.

### The kernel runs on a terminal now

`make shell` — or `tt "ls -l /pages"` for a single command, or
`echo "ls /" | tt` for a script. It is the same crate as the browser build, with
the browser's front door compiled out, and it is deliberately thin: it loads the
same `public/index.json` the site ships, calls the same `process_input`, and
prints what comes back. A behaviour that existed only there would be a behaviour
the site did not have, which is the reason for running it.

Getting there meant removing the last of the browser from the kernel's logic.
`fortune` and `matrix` drew their randomness from `Math.random`, and `date` read
`js_sys::Date` — all of which compile everywhere and do nothing off the web, so
the kernel could not have been run natively at all. Randomness and the clock are
now behind `rng.rs` and `clock.rs`, which pick a backend per target. The WASM
exports, the display, the debug logging and the fetch each have one too.

Three things came out of running it:

- **`cat` printed its error before "Reading X..."**. The browser's `fetch` calls
  back on a later turn of the event loop; the command-line path called straight
  away, inverting the order. It now defers on a thread, because the contract
  every caller is written against is *return first, report later*.
- **`matrix` printed nothing**. The rain is driven a tick at a time, because the
  browser display paces it, and there is no such driver in a terminal. `tt`
  drains the counter instead. The kernel still decides how many lines there are;
  each front door decides when they arrive.
- **`tt "matrix" | head` panicked.** Rust ignores `SIGPIPE`, so a closed pipe
  became an error it then panicked on. Now restored to the default, like every
  other Unix tool.

`cat`, `curl` and `ansi` need the network, and there is no HTTP client here that
would not drag in a TLS stack, so they report that plainly instead. Reading from
`content/` on disk would be the natural fix, and is a deliberate fork in `cat`
rather than a silent one — it is the obvious next thing, not part of this.

### Fixed along the way

- **Tab completion had never worked.** `handleAutocomplete` was written and
  never called from any key handler, so the Tab key did nothing beyond accepting
  an inline suggestion. Both halves existed and were wired to each other; the
  connection was simply absent. Found by testing the real page rather than
  reading it.
- **The `/terminal` page was dead.** `terminal-page.js` declared `write` twice,
  which is a `SyntaxError` in a module, so the page never ran at all. The two
  functions were byte-identical.
- **Clicking a BBS menu row did nothing.** The click handler looked for
  `data-cmd` and `data-post-id` attributes that nothing has ever rendered, so it
  was dead code behind dead markup. Removed rather than left as a handler for
  attributes that do not exist; making rows clickable is a change to the
  kernel's output.
- **`curl` could panic on multibyte content.** Truncation sliced at a fixed byte
  offset, which splits a character; a non-ASCII response would panic the module.
- **Inline suggestions guessed.** With several candidates, the suggestion showed
  the first one. It now shows the shared prefix, which is at least true of all of
  them — typing `m` offered `mail` while `man`, `matrix`, `message`, `motd` and
  `msg` were equally valid.
- **Leftover debug logging.** `ls` and `fs` logged to the console on every call,
  which is noise in a user's console on every keystroke that completes.

### Testing

`make test` now runs two halves. `cargo test` covers the pure logic. Because the
kernel is WebAssembly, that cannot reach anything touching the DOM or
`js_sys` — `matrix` draws its characters from `Math::random` — so
`tests/kernel-smoke.html` loads the same kernel in headless chromium with no
terminal UI attached, and the stateful commands are tested the way they run. The
runner exits 127 when no browser is present, and `make test-kernel` skips only
on that code, so a missing browser cannot hide a broken kernel. The gate was
checked by breaking `fs.rs` and confirming it fails.

### Three more commands, and a shell that says what it means

`pwd`, `bat` and `mount`, and a batch of behaviour fixes found by writing them.

**`bat` reads the Markdown, because `cat` throws it away.** The terminal's
`cat` prints a plain-text projection of each page, and plain text is lossy: by
the time the shell sees a post, a heading is a line like any other, `**bold**`
still has its asterisks, and a list has lost its structure. The build now emits
the original Markdown alongside the JSON and `bat` renders it — headings with a
rule, bullets, emphasis and code markers removed, links and quotes kept, wrapped
to 80 columns. `cat` is unchanged, because that is what the site has always
shown and it is a lossy view on purpose.

**One command table instead of four copies.** The command list was written out in
`help` (18 entries), in `man` (7), in the completer (24), and implicitly in the
dispatcher — and they disagreed. `help` advertised `stats`, which nothing routed,
so typing it produced "command not found". There is one table now, in
`registry.rs`, and `help`, `man`, completion and the not-found hint all read it.
`stats` is implemented, and `cowsay [text]` now actually says its argument, which
`help` had been claiming for a while.

**A command that is not found now says so**, with the nearest match when there is
one — Levenshtein distance of two or less, or a prefix, with a prefix weighted
higher because typing `co` means `cd` or `cat` rather than `top`.

**Arguments are tokenized properly.** The kernel split on whitespace, so
`cat "my page"` sent two arguments and the second looked like a path. Quotes and
backslashes work now. A quote-aware split existed in the JavaScript this replaced
and had never been used by anything the shell dispatched.

**`cd` distinguishes its two failures.** "No such file or directory" for a path
that is not there, "Not a directory" for a path that is a file. The first is the
wording a real shell uses — "No such directory" is the name of the syscall
error, which is what the old message was reporting.

**`cd`, `ls` and `cat` are honest about a fetch they cannot do.** On a terminal
`cat` reads the same `index.json` the browser fetches, from the built site, so
there is no second implementation to drift. `curl` and `ansi` say plainly that
there is no network transport rather than failing obscurely.

### Fixed along the way

- **A line containing `<` vanished.** The display wrote shell output with
  `innerHTML`, so `cowsay <script>` and any remote ANSI art lost the angle
  brackets, and an art file from a remote host was handed markup. The display
  writes with `textContent` now, and the kernel stopped emitting HTML: `ansi`
  sends plain text with a line type instead of a `<pre>` wrapper. The escaping
  that used to exist for it is gone, because `textContent` cannot execute
  anything — so there is nothing to forget to escape later.
- **HTML entities were decoded in one place and not the other.** `&rsquo;` in
  page content rendered correctly in the browser and printed literally on the
  command line. The cause was that decoding sat in `process_input`, while `cat`
  and `bat` render their bodies from a fetch callback that emits directly. It is
  in `ui::emit` now, the one door out of the shell.
- **The editor is here too**, if you want a scratch pad that survives a reload:
  `edit notes.txt`, type, `.` to save, and the file appears in `ls /` and reads
  back with `cat`. `localStorage` in the browser, a dot-directory on a terminal.
  Filenames are validated, so `edit ../../etc/passwd` gets a message.
- **Fetch errors did not say which fetch failed.** "error 404" with no URL is
  unactionable. The URL is in the message now — which is how the last two bugs
  above were found, by making the error legible.

### Still to come

The display itself is unchanged: still one `<div>` per line, still
`innerHTML`. Choosing a renderer is scoped in
[`docs/terminal-rendering-spike.md`](docs/terminal-rendering-spike.md), along
with the WebGL option and images in the terminal.

---

## Unreleased — Terminal rendering spike

**Status: prototype built, measured, and not adopted.** The verdict is that a
canvas can draw this terminal and its text survives it, which was the one thing
that could have ended the approach. Three conditions are written up in
[`docs/terminal-rendering-spike.md`](docs/terminal-rendering-spike.md), along
with the scrollback question that was open alongside them and is now answered —
the grid keeps a history above the screen, capped at 5000 lines.

**The cell grid is in Rust**, because wrapping, scrolling and the text a reader
selects all have to agree with each other, and the display already disagreed
with itself about where a line breaks. A WebGL2 renderer draws it from a glyph
atlas; JavaScript measures the viewport, uploads the atlas and draws, and decides
nothing.

The cost, measured rather than estimated: **7.4 KB more WebAssembly**, which
every page loads, and 14 KB of renderer JavaScript that **no page loads yet**,
because the spike is a parallel prototype rather than a replacement. Adopting
it would make the JavaScript roughly 13.5 KB larger rather than neutral — the
renderer replaces the implementation of the display, not its API, so the call
sites that print through it stay either way. That cuts against the reason this
was wanted, and is written up as such: the payoff is the look and the adaptive
grid, not the size.

**The text survives, which was the whole risk.** A transparent text layer sits
over the canvas carrying the same text. Selection, find-in-page and screen
readers all keep working, verified in a browser. Sixteen checks.

**The grid is adaptive.** The columns and rows come from the viewport rather than
being fixed at 80 by 24, the kernel re-wraps, and a resize observer reflows it.
Narrowing the window gives fewer columns; widening leaves existing rows at the
shape they were drawn at, because a cell grid cannot rejoin a wrapped line and
no terminal can.

**Three conditions before adopting it.** The terminal font is a `local()`
reference rather than a webfont, so it resolves differently per machine. The
atlas carries what the site uses but not every script a visitor might type. And
a character with no glyph must be *marked*: the first fallback drew nothing, so
text vanished silently, which is the worst version of that bug.

**Scrollback was the open question, and the answer was to keep it.** A cell grid
is one screen tall; the DOM display keeps every line. For a site whose terminal
mode is a way of reading posts, losing the ability to scroll back to a paragraph
is not an aesthetic trade. The grid now holds a history above the screen and
separates the whole transcript — what the text layer carries for search and
selection — from the viewport, which is one screen's worth and is what a canvas
draws. That is the last of the spike's blockers at the grid level; what remains
is getting it adopted.

---

## Unreleased — Terminal rendering spike (needed)

**Status: spike not started. No code has changed.**

The terminal is a hand-rolled DOM appender in `static/js/`, and it is the
weakest part of the site. It reads the same Zola-rendered content as the static
site, but the two modes have no shared abstraction, so every text feature —
wrapping, colour, headings, tables, code blocks — is implemented twice and the
two drift. Retro terminal emulators in browsers are a solved problem, and this
keeps re-solving a worse version of it.

Two goals point at the same fix, so they are spiked together: the site wants
**less JavaScript and more WebAssembly**, and it wants a **better retro
display**, which the DOM is a poor substrate for.

**What we need to decide.** Whether to keep the DOM appender, adopt an existing
emulator, or move the screen buffer into the Rust shell and draw it with WebGL2
from a glyph atlas — leaving JavaScript with a canvas, an event listener, and a
render loop, and every decision-making line in the same crate as the commands
that produce the output. That cannot be answered from the code, because the
failure is in the feel, not the behaviour.

**The spike.** A time-boxed investigation, writing no production code:

- Evaluate existing browser terminal emulators (xterm.js and similar) against
  what we actually need: a `text/plain` line feed rather than a pty, a
  retro-CRT look, a small dependency budget, and acceptable weight.
- Prototype the cell-buffer-in-Rust plus WebGL renderer far enough to measure it.
- Catalogue the display features the content depends on today, and decide
  which the terminal must support and which belong to the static site only.

**What would sink it.** The terminal mode is a way of *reading posts*, so text
has to stay selectable and findable. A WebGL canvas is an opaque bitmap, and
unless a DOM mirror is affordable the WebGL path fails this project on
accessibility however it looks. That gets tested first, because it is cheapest
to check and rules the most out.

**Alongside it, and not blocked on the above.** `static/js/` carries a second
copy of logic the Rust kernel already owns — path resolution, a virtual
filesystem rebuilt from `index.json`, command history, the tab-completion
decision, the command table, and a second content-fetch path. The boundary being
aimed for: JavaScript owns the DOM, the canvas, and event plumbing; Rust owns
everything that decides something.

**Also in scope for the spike: images in the terminal.** It is a good test of
whichever renderer wins, because it only works if the renderer is genuinely
cell-based. The first version should downsample into character cells with
half-blocks, the way BBSes and `chafa` do — that needs no canvas, so it works
in both display modes, and it degrades to text for the accessibility story. The
ceiling is honest and low: an 80×24 grid is 80×48 pixels of colour, so this is
for logos, diagrams and icons, not photographs. Images come from
content-authored assets only, never a URL typed at the prompt.

**Exit criteria.** A written recommendation naming a path, the bundle-size
budget it commits to, the accessibility story, the content features kept, and
the migration cost. If none of the options survive, the spike is still a
success — it ends the open-ended reimplementation.

Full scope, candidates, and risks:
[`docs/terminal-rendering-spike.md`](docs/terminal-rendering-spike.md).

---

## 2026-10-01 — Zola replaces Hugo

The site is now built by Zola instead of Hugo, so the whole thing runs in Rust:
one language for the terminal and the static site. Nothing about the terminal,
the URLs, or the dual-mode behaviour changed.

**Why.** Two languages for one site was tolerable when the second was a
build-time concern. With Zola it is a single toolchain, and the terminal's data
feed is generated the same way the pages are.

### How it was done

The port was small — about eight template files. Every obstacle was a Tera/Hugo
syntax difference rather than an architectural one. The non-obvious ones:

- `templates/_default/` does not exist; it is `page.html` and `section.html`
- There is no `jsonify` filter, so JSON cannot be embedded from a template
- `get_section` takes a file path (`posts/_index.md`), not a slug
- A function call cannot be chained with a property — `{% set %}` first
- `page.group` parses as Tera's built-in `group` filter, so `group` is unusable
  as a front-matter key
- Zola has no per-page output format, so per-page JSON is generated by script
- Zola builds no taxonomy pages unless `taxonomy_list.html` and
  `taxonomy_single.html` exist, and it fails silently if they do not
- `zola build` clears `public/`, so the WASM build has to target `static/`

The full write-up, including the Markdown-to-plaintext rules needed to match
Hugo's `.Plain` byte for byte, is in
[`docs/hugo-to-zola-migration.md`](docs/hugo-to-zola-migration.md).

### Fixed along the way

- **Terminal could not read any page.** `cat` fetches `<url>/index.json`, which
  Hugo produced from `single.json` and Zola did not produce at all. Every
  `cat bio` and every hub link that loaded content 404'd. Those files are now
  generated after the build.
- **WASM failed to deserialize the site state.** `fortunes` is
  `[{"text":"..."}]` in JSON, but `SystemState` had it as `Vec<String>`. Added a
  `Fortune` struct.
- **Taxonomy pages were missing.** `ls /` advertises `/tags` and
  `/categories`, but neither was generated. All 8 URLs now match the old set.

### Removed

- `hugo.toml`, `themes/`, `layouts/`, `archetypes/`, `.github/workflows/hugo.yml`
- `Makefile.zola` — the Zola makefile *is* `Makefile` now. Dropped the
  `snapshot-golden` target, which invoked the deleted Hugo, and `build-index`,
  which was already a step inside `build`
- `CLAUDE.md`, merged into `AGENTS.md`. Two files to keep accurate, one of them
  describing a setup that no longer existed
- `shell_wasm/src/main.rs`, a binary that shelled out to `cargo run` from a
  `main()` that would have called it again
- A backup of the deleted Hugo layouts

### Changed

- `content/` and `data/` are no longer duplicated into a subdirectory. The Zola
  project was first built in `zola_spike/` alongside Hugo; it now lives at the
  repository root and both symlinks are gone.
- Content front matter is TOML (`+++`), not YAML. Posts carry both a top-level
  `tags` key (Hugo's shape) and a `[taxonomies]` table (Zola's).
- A parity gate now runs in `make build`: the generated JSON is compared against
  a committed reference, and the build fails on drift. After an intentional
  content edit, run `make accept-content`. It runs in CI too, so a content
  regression fails the pull request rather than only a local build.

### Pull request previews

Each PR now publishes to a `/<repo>/pr-<n>/` subfolder, and the subfolder is
removed when the PR closes. Production deploys the site root and preserves any
open previews.

This required changing how the site is published. Per-PR subfolders need a
branch to push into, and Pages serves one location, so the previous
`actions/deploy-pages` setup could not be extended into it — the site now
publishes to a `gh-pages` branch. **Repository settings must move Pages source
to "Deploy from a branch"**, or the deploy goes green without updating anything.

The site was root-absolute throughout and could not have run in a subfolder:
27 references across the templates, a hardcoded `index.json` fetch in
`static/js/terminal.js`, and every `url` inside that file. They now resolve
through a base path supplied by `get_env`. The Rust terminal needed no change —
`cat` derives its fetch URL from `index.json`, so prefixing that one field
covers it, along with `bbs.js` and `commands.js`.

---

## 2026-02-19 — Content rewrite

Page copy rewritten across the site; `who.md` removed. Merged from
`improve-page-texts`.

This is what exposed the parity gate's value: five of six pages diverged under
Hugo's plain-text rules, which a diff caught and eyeballing would not have.
Three rules were recovered from those diffs — smartypants, hard line breaks,
and headings merging with the paragraph beneath them.

---

## 2026-02-10 — Hub mode

The static site mode. Hugo pages for the company content, a custom theme, a
hardware-panel aesthetic with amber/green/BW modes, and the CI/CD pipeline that
still — in Hugo form — deploys to GitHub Pages.

---

## 2026-01-06 — Rust terminal, early

The shell kernel moved to Rust compiled to WebAssembly, replacing a JavaScript
command processor. `static/js/` is the display driver; the WASM module owns
command parsing, the virtual filesystem, and session state.

---

## 2023-12 — Jekyll origin

Initial commit. A Jekyll site, before either the terminal or the WASM shell.
