# Can a real Unix userland run in this site's terminal?

**Status: measured. Nothing was kept. This document is what the measurement was
worth.**

The question is narrow, because a broad one would not get an answer: **can a
real Unix userland run in a plain static page** — no server runtime, no special
response headers, no build step at the visitor's end?

It can. That is the finding, and it is worth having measured rather than
assumed, because the negative answer was easy to believe: BusyBox is a C program
that forks, execs, opens `/proc` and talks to a tty, and none of that obviously
belongs in a browser.

The answer is yes, and the reason it was still worth doing is the second
question — whether *our own shell* can call one — and the three findings in
[the second half](#then-can-our-own-shell-call-one). Those are the parts that
would change a decision later.

**Nothing in this repository depends on any of it.** A prototype was built,
verified in a real browser, and then removed; the binary was a third party's and
was never committed. What is left is this document.

---

## What was run

BusyBox 1.38.0 from [cryptool-org/busybox-wasm][cryptool], compiled to
WebAssembly with emscripten. 52 applets, including `grep`, `sed`, `awk`, `sort`,
`wc`, `head` and `tail`. No `sh`, no `ash`, no networking.

[cryptool]: https://github.com/cryptool-org/busybox-wasm

It is a **core module**, not a WASI component, and that is the whole reason it
was chosen. It instantiates with plain `WebAssembly.instantiate`, so nothing
sits between the page and the binary.

The glue is UMD, so it has to arrive as a classic script and leave a global
behind. Two details cost time and are worth recording:

- **BusyBox dispatches on `argv[0]`.** The applet name is not an argument, it is
  the program name. `callMain(['echo', 'hello'])` reports
  `this.program: applet not found`.
- **`noInitialRun` plus `callMain` per invocation**, so a command can be chosen
  per call rather than baked in when the module is instantiated.

## The measurements

| | Bytes | Gzipped |
|---|---:|---:|
| `busybox.wasm` | 284,118 | 143,944 |
| `busybox.js` (emscripten glue) | 79,637 | 21,754 |
| **Together** | **363,755** | **165,698** |
| This site's kernel, on every page | 334,893 | 138,524 |
| Ratio | **1.09x** | **1.20x** |

A complete Unix userland costs about what the whole shell kernel costs, and about
166 KB gzipped on top of it. That is a real number and it is the number that
matters: nowhere near the 3x the first, larger candidates implied — because this
build has no shell and no networking.

## What was established

Fifteen checks, in headless chromium, against a page served by nothing but
`python3 -m http.server`:

```
PASS the page is not cross-origin isolated
PASS no SharedArrayBuffer is required
PASS it is a core module, not a WASI component
PASS it instantiates and runs in a plain page
PASS it reports its applets
PASS it executes a command and writes to stdout
PASS it carries grep / sed / awk / wc / sort / head / tail
PASS it carries no shell (so composition cannot come from ash)
PASS it carries no network tools (so it cannot replace `curl`)
```

Beyond the checks, typing at it worked: `echo`, `seq` and `grep --help` all
answered through a prompt.

The first two are the ones the static-page claim rests on, and they are asserted
rather than assumed. **This was the constraint most likely to have ended it, and
it turned out not to be the hard one.** The WASI runtimes want
`SharedArrayBuffer`, which wants COOP/COEP, and **GitHub Pages cannot set
response headers**. The emscripten build does not touch it: the only
`SharedArrayBuffer` reference in the WASI ecosystem's browser shim is in its
*threads* entry point, which this path never imports.

## The negative result, which is the first real finding

**There is no shell, and there is no networking.** Those are the two things this
project would have wanted, and this build has neither:

- **No `sh`, no `ash`.** Composition — the `|`, `>` and `&&` this terminal lacks
  — cannot come from BusyBox here. It would have to be built, in the kernel,
  which is where it belongs anyway.
- **No `wget`, no `nc`.** A static page has no network identity to lend, so the
  applet that could replace this site's `curl` is not in the build. `cat`
  fetching over `fetch()` stays a kernel concern, as it is now.

And a structural point that no measurement covers. BusyBox brings its own
filesystem and its own command table. This project's whole reason for moving
logic into the kernel was that `static/js/` kept a second copy of the directory
tree and the two disagreed. A BusyBox instance is a *third* filesystem over the
same content, with nothing structural stopping `ls /posts` in the shell and
`ls /` inside BusyBox from disagreeing. Both would be internally consistent, and
no test could catch it.

## The candidates that did not work

Recorded so nobody spends the time again.

**WASI Preview 2, 107 applets, 1.39 MB** —
[agentskillmania/busybox-wasi](https://github.com/agentskillmania/busybox-wasi).
A component, so it needs a component runtime (`@bytecodealliance/preview2-shim`)
lifted into the page, and the page would have to become a bundler project.
Worse, it is built with Wasm exception handling for `setjmp`/`longjmp`, and
`jco transpile` — the only such tool — refuses it:

```
ComponentError: failed to translate component
Caused by: exceptions proposal not enabled (at offset 0x4668)
```

No flag for it, and no newer version to try. A working toolchain would remove
the bundler objection but not the exception-handling one.

**WASI-extended (WASIX), 60+ applets with `ash`, 608 KB** —
[MentalGear/busybox-wasm-wasi](https://github.com/MentalGear/busybox-wasm-wasi).
This is the one that would have answered the "can we have a shell" question
properly. **It publishes no release artifacts** — the repository has no releases
at all — so there was nothing to run. Building it needs `wasixcc`, a busybox
source tree and patches, which is a day of work to answer a question the 284 KB
build already framed.

**Real Linux kernels in WebAssembly** — `linux-wasm`, LKL/WasmLinux,
`container2wasm`. All multi-megabyte, all with `fork` and signal handling
disabled, and `container2wasm` emulates a CPU. Rejected on size before any of
their bugs mattered.

---

## Then: can our own shell call one?

**Yes, and not by the obvious route.** This is the finding that made the first
question worth asking.

**The kernel cannot instantiate the userland.** The kernel is WebAssembly, and
**WebAssembly cannot instantiate WebAssembly** — there is no nested
instantiation in any shipping browser. So `busybox seq 1 3` cannot become a call
to a function compiled into the kernel, however much the two are the same
language. This is a hard limit, not a preference.

What the kernel does instead is what `http.rs` already does for a URL: **it
decides, and the host executes.** The command parses the line, checks the applet
name, and asks for one applet with one argument list through a sixth seam; a
host object runs it and hands back the output. The decision is in Rust, the
execution is in the page, and the rule that JavaScript owns the DOM survives — a
line of host code that said *which* applet to run would be the violation, and
there is none.

Seven checks, in a real browser, driving the actual kernel:

```
PASS the kernel dispatches an applet and its output arrives
PASS a successful applet invents no failure
PASS a visible failure is reported to the next call
PASS a deferred status is readable as $?
PASS a path is refused as an applet name, in the kernel, before any execution
PASS an option is refused as an applet name too
PASS BusyBox sees its own empty root, not /posts — the limit is visible
```

### Three things that came out of writing it

**The exit status is not observable, and that is the sharpest limit.** This build
does not propagate an applet's status at all. Measured, not assumed:

| | What it does |
|---|---|
| `grep` with no match | returns **0** |
| an applet that does not exist | prints `applet not found`, returns **0** |
| a quiet failure vs. success | **indistinguishable** |

So the host has to reconstruct what it can see — stderr means failure, a missing
applet is 127 — and has to say when it is guessing. The prototype carried
`status_known` and the command recorded **nothing** when the status was a guess:
a quiet failure leaves `$?` showing the previous command's status, which is a
reading, where reporting 0 would be a claim. The `curl` work is why that is a
decision rather than an oversight, and it is the single strongest argument
against adopting any of this.

**Only the applet name is checked.** Everything after it passes through
untouched, options included, which is the opposite of how every other command in
this shell is written. The alternative was hard-coding BusyBox's 52 applets and
their options in a table beside the real command table, and two tables that
disagree is a bug this project has already paid for once. What *is* refused is a
name that is a path or a dash — `busybox /bin/sh` — because BusyBox dispatches
on `argv[0]` and that would be a way to run something the shell never agreed to.

**The filesystem stays separate, deliberately.** `busybox ls /` lists BusyBox's
own root — `dev`, `home`, `proc`, `tmp` — and not one of this shell's
directories. Mounting the site's content into it would make the integration
worth having and would also make a fourth copy of the directory tree, with no
test able to catch the two disagreeing. So the command's manual page says what
`busybox` cannot do, rather than letting someone discover it by typing a path.

### What it would take to ship it, if that were ever wanted

The prototype was: a sixth seam beside `http.rs`, one command registered in
`registry.rs` and dispatched in `shell.rs`, a host module in `static/js/` that
nothing imports, and two self-checking pages. On a terminal it would use a host
`busybox` where one is installed and say plainly that there is none where there
is not — the same shape as `curl`.

## The verdict

**Do not adopt.** Not because a Unix userland in a browser is impossible — it
runs, cheaply, in a static page, which was the question and is now settled — but
because none of the two things worth having are in the build that fits the
budget. The shell and the networking are exactly the parts that did not survive
the trip to a static page, and the parts that did survive — `grep`, `sed`,
`awk`, `sort` — are text utilities over a filesystem that would be the wrong
one.

The useful output is the measurement: **166 KB gzipped, no headers, no server.**
That is the price of composition, and it is a real number rather than an
unknown. If the gap that matters is `|` and `>` rather than a userland, the
number says to close it in the kernel, where both front doors get it for free
and there is still only one filesystem.

## Reproducing it

The binary is not committed — it is a third party's GPL build artifact, and
committing one would put a licensing decision in this repository's history. To
repeat the measurement:

```bash
# 284,118 bytes wasm, 79,637 bytes glue, pinned by sha256
curl -O https://raw.githubusercontent.com/cryptool-org/busybox-wasm/master/dist/busybox.wasm
curl -O https://raw.githubusercontent.com/cryptool-org/busybox-wasm/master/dist/busybox.js
# serve the directory; .wasm needs Content-Type application/wasm, which
# python3 -m http.server does not send
```

The digests at the time of writing were
`24709a010a0be5818ed894a4bfbece4d8a77f01e8df164cee792fc58805fb43f` for the wasm
and `75688d4fa03f2afcd17d6b12d790d41fc4431a701ecde8fb5222ecbf9d54a1d0` for the
glue. If they have changed, the numbers above no longer describe what would be
downloaded, and that is worth knowing before quoting them.
