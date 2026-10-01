# Terminal rendering spike

**Status: the logic cleanup this spike depended on has landed. The renderer
decision has not been made. No renderer code has been written.**

The terminal display is a hand-rolled DOM appender in `static/js/`. It is the
weakest part of the site and the part with the least external constraint on it.
Two things point at the same fix:

1. The site wants **less JavaScript and more WebAssembly**. The shell kernel is
   already Rust; the screen it draws on is not.
2. The site wants a **better retro display**, and the DOM is not a good
   substrate for one.

Goal 1 is now largely achieved for the shell's logic — see "The parallel
cleanup" below. What remains is the display itself, which is what this document
decides.

The cleanup landed first on purpose. A renderer cannot be chosen sensibly while
the terminal and the static site disagree about text, and the boundary between
JavaScript and Rust has to be settled before "less JS, more WASM" means anything
about the renderer. That is now settled; this scopes what is left.

The spike is time-boxed and expected to end in a written recommendation, not an
open-ended reimplementation.

---

## The problem with the current display

`ui.js` turns every line into a `<div>` and sets `innerHTML`. That gives:

- One DOM node per line, for a screen that is 80 columns wide.
- No cell grid, so cursor addressing, selection, and scrolling are all
  approximated over flow layout rather than modelled.
- `innerHTML` on shell output, which is the reason the BBS rows carry CSS class
  names in their `lineType` and the art fetches HTML-escape before printing.
- Text features implemented twice — once here, once in the static site — and
  the two drift.

There is a second, quieter cost. `static/js/` is ~1350 lines and a good half of
it is logic that belongs next to the kernel that already owns the same data:
path resolution, command history, tab-completion decisions, a virtual filesystem
rebuilt from `index.json`, and a second copy of the content-fetch path that
`cat` already implements in Rust. Every one of those is a place the two
implementations can disagree.

---

## Two candidate architectures

### A. Adopt an existing emulator

xterm.js and its WebGL/canvas addons, or one of the smaller purpose-built
WebGL emulators (termgl and similar). Evaluated against what we actually need:

- We do not have a pty. We have a `text/plain` line feed from the Rust shell,
  which is a much easier contract to satisfy than an interactive terminal.
- The aesthetic we want is retro CRT, not xterm's accurate-modern-look.
- Bundle budget matters on a site that renders a hub page for most visitors.
- Accessibility and text selection are not optional here.

The expected outcome of evaluating this is that a full emulator is solving a
larger problem than we have, and we keep only the idea of a pluggable renderer.

### B. Move the screen into Rust and draw it with WebGL

The architecture that satisfies both goals at once, and the one the spike
should prototype:

```
Rust/WASM                          JavaScript
-----------                       ---------
command parsing
virtual filesystem
screen buffer (cells, fg/bg, attrs)
  |
  +-- packs a cell grid into a
      shared linear buffer
        |
        +---> one Float32 texture upload --> WebGL2 draws glyphs
                                                 from a monospace atlas
```

`static/js/` shrinks to three things: a canvas, an event listener that forwards
keys, and a `requestAnimationFrame` loop. Everything with a decision in it —
layout, wrapping, cursor, the buffer itself — lives in the same Rust crate as
the commands that produce the output. That is a real answer to "less JS, more
WASM" rather than a slogan, and it makes the terminal and the static site agree
by construction, because both read the same content through the same code.

The cost is a glyph atlas, an instanced quad shader, and DPR/resize handling —
all bounded, all testable in isolation.

---

## What has to be tested, and what would sink it

This is the part that decides the outcome. Each item is a reason to say no.

**Accessibility and text selection.** This is a content site whose terminal mode
is a way of *reading posts*. A pure WebGL canvas is an opaque bitmap: not
selectable, not findable with Ctrl+F, invisible to a screen reader. If the
spike cannot show a DOM mirror — selectable and searchable, updated only when
content changes — then option B fails on this project regardless of how it
looks, and option A or the status quo wins by default. Test this first; it
costs the least to check and rules the most out.

**Markup in shell output.** `print()` accepts HTML today and the BBS leans on
it. A cell grid cannot express arbitrary markup. Either the content stops
emitting markup, or the renderer grows a "this line is rich, render it in the
DOM" escape hatch, which is a seam that will be used more than expected.

**Font handling.** Monospace atlas pre-rasterization per size and device pixel
ratio, subpixel positioning, and a fallback path for characters not in the
atlas. The ANSI art and the BBS logo are full of block and box-drawing glyphs,
and the content will eventually contain characters that are not ASCII. A glyph
fallback that renders a box instead of the character is a visible regression.

**Input and cursor.** A cell grid implies you own cursor addressing, so the
input line stops being an `<input>` and becomes buffer state. That is a real
change to how the terminal handles IME, paste, selection, and mobile keyboards,
and it is where a lot of the hidden work in this project actually lives.

**Startup and weight.** Measure the resulting `.wasm` against the current JS
payload. A bespoke renderer that comes out heavier than the JS it replaced has
failed on the thing it was for.

---

## The parallel cleanup — done, and it is now the rule

This was written as a list of things worth doing regardless of which renderer
wins. That work has landed; this section is now the standing rule.

**JavaScript owns the DOM, the canvas, and event plumbing. Rust owns everything
that decides something.** If a line of JavaScript can be described as "if the
state is X then do Y", it is in the wrong language.

What moved, and why it mattered:

- `resolvePath` and the virtual filesystem rebuilt in `terminal.js` duplicated
  `fs.rs` and `completer.rs`. Three derivations of the same tree, and the
  JavaScript one is what the completer consulted. There is one now, in `fs.rs`.
- Command history was an array in `system.js` plus index arithmetic in
  `listeners.js`, so the shell did not remember what it had run. It is in
  `SystemState` now.
- Tab completion computed matches in Rust and decided in JavaScript. The
  decision — single match, shared prefix, or listing — is the part worth
  testing, so it sits with the matcher in `completer.rs`, behind `complete()`
  and `suggest()`.
- `commands.js` carried a second command table and a second content fetch path.
  `cat` already did the fetch in Rust.
- `ansi` and `matrix` were JavaScript, reached by Rust emitting an instruction
  string back to JavaScript to re-enter. They are Rust commands now. The only
  `internalInstruction` values left are things a browser alone can do: open a
  URL, blank the window.

**Two bugs the cleanup exposed**, both of which were live in production and both
of which only surfaced because the behaviour was finally exercised:

- Tab completion had never worked. `handleAutocomplete` was written and never
  called from a key handler. Both halves existed; nothing joined them.
- The standalone `/terminal` page never ran at all: `terminal-page.js` declared
  the same function twice, which is a `SyntaxError` in a module.

Neither was found by reading the code. The lesson worth carrying into the
renderer spike is that the display layer has the same property, and that
`make test`'s browser half is what catches it.

---

## Images in the terminal

Worth doing, and it is a good test of whichever renderer wins — it only works if
the renderer is genuinely cell-based. Three approaches, in order of how well they
survive the constraints above.

**Character cells (recommended first).** Downsample the image into the grid with
half-block characters — `▀▄█` — giving two pixels of vertical resolution per
cell, or braille for a monochrome 2×4. This is not a compromise, it is how
images were shown on BBSes and it is what `chafa` still does. It needs no canvas,
so it works identically under the current DOM appender, under a WebGL cell
buffer, and in the static hub mode. It also degrades to text, which is exactly
what the accessibility constraint needs.

The honest limit: an 80×24 grid with half-blocks is 80×48 pixels of colour. A
logo, a diagram, an icon, a plot, or a scan-as-text all fit. A photograph does
not, and pretending otherwise is how this feature gets used badly. A grayscale
or dithered thumbnail is the realistic ceiling.

**WebGL, full fidelity.** Draw the image as a texture into a cell-region. This
is strictly better looking and strictly worse for accessibility, because a
texture is not text. It is also blocked on the cell buffer existing, so it is a
follow-on rather than a first move.

**Receiving the existing protocols.** Terminals already have image escape
sequences — sixel, Kitty graphics, iTerm2 inline. Since we are the terminal, we
could implement the *receiving* side and let content emit them. Genuinely retro,
essentially zero content today, so this is a nice-to-have with no cost until
someone actually writes a `.sixel`.

**Two constraints to hold the line on.**

*Source.* The terminal should display images that the site's own content
authored, not arbitrary URLs typed at the prompt. A command that fetches a URL
the visitor supplied and renders it as an image is a tracking-pixel endpoint
that fires on page load, with no referrer policy or CSP standing behind it. If
this ships at all, it reads from a content-authored asset path, which means a
new front-matter key flowing through `scripts/zola/build-index-json.py` — and
regenerating the parity reference with `make accept-content`, or the content
gate fails the build.

*Alternative text.* Every image needs a text path. The DOM mirror that the
accessibility constraint demands is what carries it, which is a second reason to
build the mirror first and the character-cell renderer second.

---

## Exit criteria

A written recommendation that names:

- The chosen renderer, or an explicit "keep the DOM appender".
- The measured `.wasm` and JS payload sizes against today's baseline.
- Whether a DOM mirror is affordable, and what the accessibility story is if it
  is not.
- Which content features the terminal keeps, and which are dropped to the
  static site only.
- The migration cost, and whether it is worth it.

If none of the options survive the constraints above, that is a successful
spike. The failure mode to avoid is spending a quarter on a renderer because
reimplementing one is more satisfying than measuring one.
