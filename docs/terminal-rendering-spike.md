# Terminal rendering spike

**Status: prototype built and measured. Verdict: viable, with three conditions.
Not adopted — nothing in the site uses it yet.**

The terminal display is a hand-rolled DOM appender in `static/js/`. It is the
weakest part of the site and the part with the least external constraint on it.
Two things point at the same fix:

1. The site wants **less JavaScript and more WebAssembly**. The shell kernel is
   already Rust; the screen it draws on is not.
2. The site wants a **better retro display**, and the DOM is not a good
   substrate for one.

Goal 1 is now largely achieved for the shell's logic — see "The parallel
cleanup" below. This document records the prototype built to answer the second
question, and what it found.

The spike was time-boxed and expected to end in a written recommendation, not an
open-ended reimplementation. It did.

---

## The verdict

**A canvas can draw this terminal, and the text survives it.** That was the one
thing that could have ended it, and it does not: a transparent text layer over
the canvas keeps selection, find-in-page and screen readers working, verified in
a browser rather than argued for.

Three conditions below, and the scrollback question that was open alongside them
is now answered. The prototype is 16 checks in
`tests/webgl-spike.html` — run it and read the results rather than taking this
document's word for it.

### What was built

| Piece | Where | Lines |
|---|---|---:|
| Cell grid: wrap, scroll, scrollback, resize, text | `shell/src/render/grid.rs` | 609 |
| The renderer's front door | `shell/src/render/screen_api.rs` | 128 |
| WebGL2 renderer and glyph atlas | `static/js/canvas-renderer.js` | 458 |
| The test page | `tests/webgl-spike.html` | — |

(The grid and the screen API moved under `render/` when the render layer was
separated from the kernel; the spike named them at their original paths.)

The grid is in Rust, which is the point: wrapping, scrolling and the text a
reader selects all have to agree with each other, and three implementations of
"where does this line break" is how the terminal came to disagree with itself.
JavaScript measures the viewport, uploads an atlas and draws. It decides
nothing.

### The measurements

| | Before | After | Delta | Loaded by a visitor? |
|---|---:|---:|---:|---|
| WebAssembly | 300,273 | 307,653 | **+7.4 KB (+2.5%)** | yes, on every page |
| `canvas-renderer.js` | — | 14,171 | +14.2 KB | **no — nothing imports it** |
| Rust | 4,822 | 5,393 | +571 lines | — |

The index page requests 345,121 bytes today: 37,468 of JavaScript across seven
modules, plus the WebAssembly.

**The only number a visitor pays today is the 7.4 KB of WebAssembly.** The
renderer's 14 KB sits in the build output and no template imports it, because
the spike is a parallel prototype rather than a replacement — which is the
point of a spike, and also the reason a naive "total JavaScript" figure is
worthless here. An earlier draft of this section quoted 38,927 to 53,098 as
"JavaScript shipped"; that counted files in a directory, most of which no page
requests, and overstated the cost by the whole renderer.

**Adopting the canvas would make the JavaScript larger, not neutral.** An earlier
draft claimed the renderer would "replace `ui.js`'s `print()`, which is most of
that file". It is 18 lines of 89, and the roughly twenty-five call sites that
print through it stay either way, because the renderer replaces the
*implementation* of the display API rather than the API. So adoption is roughly
+13.5 KB of JavaScript permanently.

That is worth stating plainly, because it cuts against the reason this was
wanted. The brief was less JavaScript and more WebAssembly. The grid does move
logic into WebAssembly, and cheaply — 7.4 KB for the wrapping, the scrolling and
the adaptive sizing. But the renderer that draws it is JavaScript, and it is not
small. The canvas path costs about 6.6 KB more than the DOM display it replaces,
before the scrollback region was built, and the payoff is the look and the
adaptive grid rather than the size.

### The three conditions

**1. The font has to become a real webfont.** It is currently `local('VT323')`,
which resolves on a machine that has it and falls back to a generic monospace on
one that does not. The atlas inherits whatever the browser picks, so the display
looks different per visitor — which it already does, but a canvas makes it much
harder to paper over. There is no font file in the repository.

**2. The atlas has to carry the site's characters, and the limit has to be
stated.** It holds ASCII plus the block and box-drawing sets the content uses,
which covers everything the site renders. It does not hold Hebrew or CJK: eight
characters on one line of the test page fell back. A visitor's note written in
the editor, in a script the atlas lacks, would render as `▯`. That is
acceptable if it is deliberate and visible; it is not acceptable if it is silent.

**3. A missing glyph must be marked, not dropped.** This was a real bug, and the
worst kind: the fallback drew *nothing*, so a character with no atlas entry
disappeared rather than showing a box. The mirror still held the text, so
selection and find-in-page were fine and the screen was quietly missing content.
There is now an explicit notdef glyph, and the test verifies it by reading the
atlas's own pixels back rather than assuming it drew.

### Scrollback: the open question, now answered

A cell grid is screen-sized. The DOM display is a scrolling document, so every
line ever printed is still there to scroll back to. The first version of the
prototype's buffer was one screen tall, and scrolling discarded the top row.

For a terminal that is normal. For a site whose terminal mode is a way of
**reading posts**, it is not. A visitor who has scrolled past a paragraph cannot
get it back. This was the one thing to answer before adopting the canvas, and it
is not an aesthetic question — it is the same reason the DOM mirror is not
optional.

**The grid keeps a scrollback region above the screen.** The row leaving the top
of the buffer is not discarded; it is pushed onto a history of rows, so the
screen is the *tail* of a transcript that also exists above it. The two are
deliberately separate, because they answer different questions:

| | |
|---|---|
| `transcript()` | every line, the whole scrollback. This is what the text layer carries, so the page can be searched and selected. |
| `viewport(offset)` | one screen's worth of it, `offset` lines back from the live bottom. This is what the canvas draws, because a canvas draws a screen. |

Scrolling back is clamped at both ends: it stops at the first line rather than
showing a blank screen, and it stops at the live view rather than running off
the end. `max_scrollback()` says how far back is available, and `clear_history()`
is what `clear` calls — the screen keeps running, the reader just stops being
able to scroll.

**History is capped at 5000 lines.** A row is a `char` per column plus its text,
so at 200 columns a hundred thousand lines is tens of megabytes, and a visitor
browsing a site is not reading that far. What is kept is the most recent, and
the cap is asserted by a test rather than left to review.

The limit this does *not* remove: nothing draws the scrolled-back view yet. The
grid answers the question the DOM display answers, and the renderer still draws
the live bottom, so the site is unchanged until the renderer is adopted. The
alternative that was on the table — restrict the canvas to short-lived output
and leave long content in the DOM — is now unnecessary, and is not the design.

### What the prototype deliberately does not do

**Input stays a real `<input>`.** The canvas renders the output; the prompt line
is untouched. That keeps IME composition, paste, selection and mobile keyboards
working without reimplementing any of them, and it is where much of the hidden
work in this project would otherwise go. The cost is that the input line is not
part of the grid, so there is no block cursor and no cursor addressing. Owning
the input means owning the cursor, which is the next piece rather than this one.

**There is no colour yet.** The cells carry foreground, background and attribute
fields and the shader reads them, but nothing parses escape sequences into them
and the cursor does not blink. The prototype draws in one amber.

### Two bugs the pixel test could not catch

Both were found by looking at a screenshot, which is the argument for having
done it in this order rather than asserting first.

**Glyphs bleeding across atlas cells.** The cell was sized from the width of
`M`, but a monospace fallback does not make block and box-drawing characters the
same width as a letter. The result was fragments of one character appearing
inside another. Every automated check passed throughout, because the canvas had
plenty of lit pixels in it.

**The grid a third as wide as it should have been.** The first fix sized the
cell by the *widest* glyph, which let a handful of wide block characters widen
every column: 84 columns became 32. A terminal grid is uniform by definition, so
the cell is the letter advance and a glyph that does not fit is clipped — and
each glyph is now clipped to its own cell, which is what stops the bleeding in
the first place.

### The testable claim this spike could not make

A cell grid cannot rejoin a wrapped line. A test asserted it could, and it
cannot: once the break is in the grid, the information that it was not a real
newline is gone. No terminal does this — xterm and vim do not — and the
alternative is a parallel record of which breaks were real, which is a second
source of truth with everything that goes wrong. Narrowing reflows; widening
leaves old rows at the shape they were drawn at. That is now asserted rather
than assumed, along with the invariant that matters: no character is ever lost.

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

## Exit criteria, answered

- **The chosen renderer** — a cell grid in Rust, drawn with WebGL2 from a glyph
  atlas, over a transparent text mirror. Not adopted; see the status above.
- **Measured sizes** — +7.4 KB of WebAssembly, +14.2 KB of JavaScript that would
  replace rather than add to the DOM appender, +571 lines of Rust.
- **The DOM mirror is affordable** — a transparent layer with the same text,
  and it is what makes selection, find-in-page and screen readers work. This was
  the thing that could have ended the approach.
- **Content features the terminal keeps** — headings, lists, emphasis, code and
  quotes all render in the grid; the mirror carries them as text for selection.
  Nothing has to be dropped to the static site.
- **Migration cost** — the grid is built and tested; the renderer draws. What is
  left is the scrolled-back view reaching the renderer, colour, the cursor, and a
  webfont.

If none of the options had survived, that would have been a successful spike.
This one did, and the question that was left open — whether a scrollback region
was worth building — is now built and tested.
