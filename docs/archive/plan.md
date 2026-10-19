> **Archived 2026-10-19.** Superseded by [`docs/long-term-plan.md`](../long-term-plan.md). Kept for history: its file paths and plans may no longer match the code.

# A plan for tecnoter.io

**Status: a plan. Nothing here is built.** Written after the scrollback work and
after the BusyBox measurement, because both of those changed what is worth
doing next and the existing roadmap predates both.

## How to read this

The first two sections are the argument. The rest is a menu, sized and ordered,
with the reasoning that would otherwise be lost.

Where something has a real number attached — bytes, commands, test counts — it
was measured rather than estimated, and the measurement is quoted. Where it is a
judgement, it says so.

Sections 3.7 and 3.8 are the exception to the rest of the document. They are
measurements of *this* build, taken by auditing what a visitor actually
downloads and what the site actually reaches out to. Every byte in those tables
was counted. The finding that a third-party font, present in all seven
templates, is the only thing preventing the site from working with the network
off was not obvious enough to have been noticed without looking.

---

## 1. The finding that reframes everything

The BusyBox question was worth asking, and the answer was "yes, it runs, and
here is what it costs" — 166 KB gzipped, no headers, no server. The *verdict*
was still no, and the reason is the part that generalises beyond BusyBox:

> **The gap in this shell is composition, not a userland.** `cat`, `ls`, `rm`
> already exist. What a visitor cannot do is `ls /posts | grep matrix`, or
> `bat node-architecture > notes.txt`, or `echo $? | cat`. Those are 200 lines
> of work in the kernel, and they are worth more than 52 applets that cannot
> see the site's content.

Every item in §3 is downstream of that. The shell is not missing features; it
is missing the ability to *use* the features it has. That is a grammar problem,
and a grammar is a much smaller thing than a userland.

The second thing the measurement settled, which is worth stating because it is
easy to get wrong: **the kernel cannot call out to another WebAssembly module.**
WebAssembly cannot instantiate WebAssembly, in any shipping browser. So "put
BusyBox in the shell" was never going to be a link, and any future proposal
that assumes it should be discounted immediately.

## 2. The two things that are actually true about this codebase

Measured, because both are the kind of thing that is believed rather than known.

**The kernel is the healthy part.** ~4,900 lines of Rust, 212 tests, one
command table that `help`, `man`, completion and the not-found hint all read,
and a clean seam between "decides" and "is decided for it". The argument in
`AGENTS.md` — JavaScript owns the DOM, Rust owns everything that decides
something — is not aspirational here; it is the actual state, and the history
of this branch is a series of times it was violated and paid for.

**The JavaScript is the tired part.** 60 KB across seven modules, of which
`canvas-renderer.js` (17 KB) is loaded by nothing and `listeners.js` (11 KB) is
mostly keyboard plumbing. Every JS decision that could move to Rust has been
moved, and what remains is genuinely the DOM's job. **But**: only 9 of 24
command implementations have a test module, and the display suite is 130 seconds
because every check boots a terminal from scratch. The kernel is well covered
and the front door is thinly covered, which is the imbalance to fix first.

---

## 3. The plan

### 3.1 Composition — the grammar (highest value, smallest cost)

The `|` and `>` that the BusyBox measurement says to build here instead.

- Pipe: `cmd | cmd`, with each stage's output as the next one's input, and the
  exit status being the **last** stage's, the way a real shell does it.
- Redirection: `> file`, `>> file`, `2> file`. Files go through `storage.rs`, so
  a visitor can `bat post > notes.txt` and then `cat notes.txt`.
- Globs: `cat /posts/*` expanded by the completer's own matcher, which already
  knows the tree.

This is one pass over the command line in `shell.rs` plus a `pipe` value on
`ProcessResult`. It is the single highest-leverage change available, and it is
what makes the existing 31 commands compose into something that feels like a
shell. **Do this first.**

### 3.2 Adopt the renderer, or stop pretending

`docs/terminal-rendering-spike.md` says the prototype is viable and not
adopted, with the blockers listed: colour, the cursor, a webfont, and the
scrolled-back view. The scrollback blocker is now answered in the grid; the
other three are not.

The honest question is not "can we adopt it" — that was answered, yes, at
+14 KB of JavaScript. It is: **is a WebGL terminal worth 14 KB forever, when the
DOM display already has selection, find-in-page and screen readers for free?**

Two defensible answers, and picking one is the decision:

- **Adopt it.** Colour is the payoff — the cell carries fg/bg/attribute and the
  shader reads it, but nothing parses escapes into them. `ansi` already fetches
  art and strips escapes; parsing them into the grid is the missing half, and it
  would give real colour for the first time.
- **Retire the prototype.** Keep the grid and its scrollback (both are valuable
  and tested), drop the WebGL renderer, and say so in writing. A 17 KB file that
  nothing loads is dead code with a good story attached.

I lean towards **adopting it, for colour only**, because colour is the one thing
the DOM genuinely cannot do cheaply and `ansi` makes it feel broken today. But
this is a taste call and it should be made deliberately, in the open, not by
accreting.

### 3.3 Test the front door properly

The imbalance in §2. Concretely:

- **A test per command, in the browser.** 15 commands have none. The kernel's
  own tests cannot reach anything that touches `window.terminalUI`, so those 15
  are untested where they matter most.
- **Cut the 130 seconds.** One browser, reused across checks, with the terminal
  reset between them rather than rebooted. The suite is slow enough that people
  stop running it, and a test suite that is not run is worth nothing.
- **A test that the site has no JS errors.** One line, enormous value: the
  `/terminal` page was dead once (`write` declared twice) and nothing noticed
  until a person opened it.

### 3.4 Make the content editable by the people who write it

The sharpest product gap, and it is not technical. The site is 11 Markdown
files. `edit notes.txt` writes to `localStorage` in a browser and to
`.tt-files/` on a terminal, which is a scratch pad pretending to be a feature.

The real version is a **guestbook / BBS post that survives**: a command that
accepts a post, stores it in `SystemState` and mirrors it to `localStorage` or
to a file, and lists it in `/bbs`. It is one new command, it uses machinery that
already exists (the BBS, `storage.rs`, the state round trip), and it turns a
read-only museum into a place someone can leave a mark. A terminal that cannot
be written *to* is a very expensive `cat`.

### 3.5 Search that the terminal can use

Zola's search index is built (`search_index.en.js`) and the static page uses
elasticlunr. The terminal cannot search, which is odd for a site whose whole
premise is reading.

`grep <terms>` in the kernel, over the plain text of every page, using the
completor's own matcher. This is the one BusyBox applet that *was* worth having
(`grep`, `sed`, `awk` survived the static-page trip) — and implementing it in
Rust means it sees the site's content, which no applet could.

### 3.6 Close the parity gap, once
`docs/commands.md` documents a `bat` that reads Markdown, `cat` that reads JSON,
an `edit` with a full command set, an exit status table and an argument check
that refuses what a command cannot use. `next_phase.prd.md` describes
elasticlunr, a "Ralph autonomous workflow", `progress.txt` and `prd.json` — none
of which exist in this repository. **Those two documents describe different
sites.** Pick one, archive the other, and note in the surviving one why.

### 3.7 Minimise what a visitor downloads

Every number below was measured on the current build, not estimated. The site is
1.1 MB in total across 52 reachable files, and it is **not** close to as heavy as
that sounds — because the JavaScript is already lazy. The index page loads
`terminal.js` and nothing else (9.9 KB raw, 3.3 KB gzipped); the terminal page
loads 9.2 KB of JS up front and pulls the rest in `import()` chunks on demand.
That work is already done, and it should not be undone by consolidating files.

| Asset | Raw | Gzipped | Loaded by |
|---|---:|---:|---|
| `tecnoter_shell_bg.wasm` | 319,350 | 136,970 | every page that runs a shell |
| `search_index.en.js` | 72,446 | 7,372 | `/search` only |
| `elasticlunr.min.js` | 18,052 | 5,516 | `/search` only |
| `terminal.css` | 18,517 | 5,243 | every page |
| `canvas-renderer.js` | 17,181 | 6,348 | **nothing** |
| `listeners.js` | 11,451 | 3,598 | terminal, on demand |
| `terminal.woff2` | 11,712 | 11,750 | terminal |
| `index.html` | 17,663 | 4,266 | every page |
| `index.json` | 3,219 | — | terminal boot |
| 10 per-page `index.json` | 10,826 | — | one per `cat` |

Four things are worth doing, in order of return:

**The WebAssembly build was under-optimised — and the fix was worth a fifth of
what this section originally claimed.** `[profile.release]` set
`opt-level = "s"` and nothing else, and `make build-wasm` ran `wasm-pack build`
with no `wasm-opt` pass. **Done:** `lto` and `codegen-units = 1`, plus a
`wasm-opt -Oz` pass in the build that is skipped, not fatal, when binaryen is
absent, so nobody needs a toolchain installed to see their own change.

Measured, on the same machine, before and after:

| | Raw | Gzipped |
|---|---:|---:|
| before | 338,120 | 139,915 |
| after link-time optimisation | 323,133 | 137,281 |
| after `wasm-opt -Oz` | 319,350 | 136,970 |
| `panic = "abort"` | — | **29 bytes** |

So **5.5% of the binary, 2.1% gzipped** — against the 15–30% this section first
predicted, and the reason is worth recording: **gzip already collapses most of
what the optimiser removes.** The optimiser produces a smaller, denser binary;
compressed, it is barely a different amount of data to download. `panic =
"abort"` was tried and left out: 29 bytes gzipped does not justify making a
panic in a test fatal.

The lesson is not "size is hard" — it is that **a byte count and a gzipped byte
count are different questions, and the second is the one a visitor pays.** The
same reasoning says the font below matters far more than this, because a font is
new bytes rather than a denser arrangement of existing ones.

**The font is the only external dependency, and it is in all seven templates.**
Every template `<link>`s VT323 from `fonts.googleapis.com`, which means two
third-party origins, a render-blocking round trip, a privacy dependency, and —
the part that matters for §3.8 — the site **cannot work offline at all** until
that is gone. Meanwhile the repository already ships `terminal.woff2` (11.7 KB)
and has a `make font` target that subsets a font from the shell's own charset.
Subsetting VT323 the same way and deleting the `<link>` from seven templates
removes two DNS and TLS handshakes from every page load and is the single
largest improvement available.

**The content is eleven files totalling 14 KB, and it is fetched eleven
times.** `index.json` is 3.2 KB; the ten per-page bodies are 10.8 KB. Embedding
the bodies in `index.json` collapses eleven requests into one, and it has a
second effect worth more than the bytes: **`cat` becomes synchronous.** Today
`cat` returns "Reading X..." and prints the body from a fetch callback, which is
why a missing file reports its error *after* the prompt has returned, and why
`cat` is one of the four commands that needs the deferred-status machinery. With
the content already in state, `cat` can return its output directly and the
awkwardness disappears along with a chunk of complexity. It also makes the whole
content set cacheable in one file, which is what §3.8 needs.

**One asset is loaded by nothing.** `canvas-renderer.js` is 17 KB in the build
output that no template imports. §3.2 decides whether it gets adopted or
deleted; until then it is 6 KB gzipped of nothing.

**One gap that is not about size: nothing is fingerprinted.** Filenames are
`/js/terminal.js` and `/css/terminal.css`, with no content hash, and GitHub
Pages does not let a project set `Cache-Control`. So a visitor who has the site
cached can be served a stale `terminal.js` after a deploy, with no reliable way
to bust it. Hashing filenames fixes it and costs nothing but a build step. It
also becomes a correctness problem the moment a service worker is involved, so
it belongs *before* §3.8 rather than after.

### 3.8 Run with the network off

**Yes, the whole site can work offline — including the terminal — and the
question deserves an answer rather than an assumption.**

The blocker is the font, and it is a single one: everything else the site needs
is local. The kernel is a static `.wasm`, the CSS is local, the JavaScript is
vendored, elasticlunr is vendored, and the content is static JSON. There is no
service worker and no web manifest today, so nothing works offline — but there
is nothing that *prevents* it either.

This is a better fit than it looks, for a reason specific to this
architecture. The kernel is stateless — state in, state out — so the only
volatile state is `SystemState` plus `localStorage`, both of which a service
worker does not touch. And the content is static files, which is the easiest
possible thing to cache. A worker that precaches the shell (HTML, CSS, JS, the
wasm, the font) and the content index would make every page and the whole
terminal work with the network off.

Honest limits, because "offline" is a word that hides things:

- **`curl` and `ansi` do not work**, and correctly so — they need a network the
  page does not have. The kernel already says so plainly rather than failing
  obscurely. Offline is not a regression there; it is the existing behaviour.
- **The wasm must compile from a cache entry.** `WebAssembly.instantiateStreaming`
  needs a correct `application/wasm` Content-Type, and a cached response is
  served from the cache with whatever headers it was stored with. If GitHub
  Pages does not send the right type, the fallback is `arrayBuffer` — which the
  glue should have anyway, and which costs one line.
- **Updates need a versioned cache.** With unfingerprinted filenames (§3.7), a
  worker cannot tell "same file, new content" from "same file". So §3.7's
  fingerprinting is a prerequisite, not a companion.
- **First visit still needs the network.** Obviously. The claim is that a second
  visit needs none, and that the terminal — not just the static pages — keeps
  working.

What it buys is more than convenience on a plane. A terminal you can open in a
dead spot is the difference between a site you read and a site you keep. And
there is a second, quieter benefit: a service worker is the only place this
project can put a caching policy at all, since GitHub Pages sets the headers.

The test is free and should become a habit: **load the site, turn the network
off, and use it.** Every page, and the terminal, including `cat` on a post,
`bat`, `ls`, history, and the editor. That is a five-minute manual check, and it
is the only way this claim stays true as the site changes.

---

## 4. Ideas worth more than they look

Creative, unproven, and cheap to test. Each is one weekend.

**Time travel.** A `time` command that swaps the clock seam (`clock.rs`) for a
fixed date, so `fortune`, `date` and `uptime` all become reproducible and the
site can be screenshotted for a post without the date in the corner.

**A `/demo` route that replays a session.** The transcript is text; a recorded
`[text, delay, keystroke]` list replays into the real display through the real
`process_input`. It is the cheapest possible demo of the whole architecture, and
it doubles as a regression fixture for the display.

**Sound.** The hardware UI has a bezel and knobs and no sound. The AudioContext
work is in the git history and the current `static/js` has no audio at all. A
power-on click, a key clack per keystroke, a degauss on resize: three Web Audio
nodes, all behind the existing power-on gesture.

**Colour and glyphs as a charset.** `render/charset.rs` already owns the glyph
list and the shell's own font is subset from it. Extending it to a small
box-drawing and block set would make the grid output look deliberate rather than
approximate.

**A `diff` for content.** `diff` between two pages, or between a page and a
stored file, using the same LCS that `git` uses in a few hundred lines. It is
the most-requested thing a text tool does and it needs no userland.

---

## 5. What I would not do

Naming these is as useful as naming the rest.

- **Telnet/SSH.** It is in the roadmap and it is a different project. It
  requires an auth story, a session model, a rate limit and a legal
  consideration, none of which this site has any of.
- **A `wsh`-style custom shell inside the site.** `wsh` exists in the WASI
  BusyBox fork; it has no `fork`, no job control and no functions. A second
  interpreter in a shell that already has one is the drift problem in a new
  place.
- **Images in the terminal** (from the spike). The honest limit is real: an
  80×24 grid of half-blocks is 80×48 pixels of colour. Good for a logo, useless
  for anything else, and it would need a new front-matter key through
  `build-index-json.py` and a parity rebase. Defer it until there is a
  consumer.
- **Growing the command list for its own sake.** 31 commands, of which `top`,
  `who`, `ping`, `weather` and `stats` are theatre. The next command should be
  one that composes with the others, not one that fills a gap in a list.

---

## 6. If I had to pick three

1. **§3.1 Composition** — `|`, `>` and globs. Highest leverage, smallest diff,
   and it is what the BusyBox exercise actually argued for.
2. **§3.7 Minimise, next item** — the build flags are done and were worth
   2.1% gzipped, which is a fifth of what this plan predicted and the reason is
   instructive. The font out of seven templates is next, it is a third-party
   render-blocking request, and it is the gate on §3.8.
3. **§3.4 Make it writable** — a guestbook command. It is the only item here
   that changes what the site *is* rather than how it works, and it is built
   almost entirely from machinery that already exists.

If the site is read on trains and in basements rather than at a desk, swap the
first and third for **§3.8** — offline is worth more than a guestbook, and the
terminal is the part that would notice.

## 7. Open questions this plan does not answer

- **Does anyone use the terminal, or read the static pages?** Every priority
  here assumes the terminal is the point. If the hub mode is what people use,
  §3.4 and §3.5 are still right and §3.2 is not. There is no analytics here, and
  adding some is a smaller question than picking blind.
- **Who writes the content?** §3.4 assumes a visitor with a browser. If the
  answer is "one person, in a text editor", a guestbook is the wrong feature and
  an edit-in-browser flow for existing pages is the right one.
- **Is the renderer's 14 KB worth it forever?** §3.2 has two defensible answers
  and no data to choose between them. This is a judgement, and it should be
  recorded as one rather than settled by drift.
