# tecnoter.io: long-term plan (v2)

_v1 was written on 2026-10-19 against an older snapshot. This version, written the same day after the work below, records what was done and replaces the phase list. Everything below is on branch `better-terminal`, which is not merged to `main` yet._

## Where the project stands

The architecture the v1 plan asked for now exists. `shell/` is the kernel, a Rust library with no browser dependency; `web/` is the browser front door, which implements the kernel's `Host` trait (randomness, time, storage, `fetch`, display) and exports a `Kernel` object to JavaScript; `tt` runs the same kernel in a terminal. The kernel owns the state and loads the site's content itself. Zola's HTML still works without JavaScript.

| Measure | v1 | Now |
| --- | --- | --- |
| Kernel tests | 1 | 261 native, 18 in a browser (`wasm-bindgen-test`) |
| Display tests (real Chrome) | none in CI | 25 |
| WASM, gzipped | 189 KB (unoptimised) | 138 KB, budget 150 KB enforced in CI |
| Hand-written JS | 44 KB, 9 files | 1,758 lines, 8 files (the canvas renderer spike is 458 of them) |
| Lint | none | `cargo fmt --check` and clippy `-D warnings` on the library |

**Biggest risks now**, in order:

1. **Nothing has shipped.** The branch is nearly 70 commits ahead of `main`. None of the CI changes (binaryen, rustfmt and clippy components, converter-before-Zola order, size budget) has run on GitHub. The owner chose to finish the refactor before shipping; the cost is that every one of those changes meets CI for the first time at the end. Phase A opens a draft PR first to soften that.
2. **The domain can drop on deploy**: there is no `CNAME`.
3. **State lives in two places.** The kernel owns it, but JavaScript keeps a mirror (`state` and `KERNEL_KEYS` in `static/js/system.js`) that has to be kept in step by hand. Until Phase A removes it, that mirror is where drift bugs will come from.
4. **Slow, timing-sensitive tests.** The display suite takes 3–4 minutes and has flaked on the boot and MOTD race. Tests poll and sleep instead of awaiting a signal.

## The v1 review, row by row

| v1 problem | Status |
| --- | --- |
| `function write` declared twice in `terminal-page.js` | Fixed before this work; the file was later deleted as unused (`498701f`) |
| `window.SITE_BASE` outside `<script>` | Fixed `9582947` |
| Absolute JS imports and menu links without `base` | Imports `9582947`, logo link `19029d1`, menu links `87dc1e8` (v1's check had missed them) |
| No `CNAME` | **Open**, waiting on the owner's go-ahead |
| No viewport or `lang` | Fixed `9582947` |
| Unknown command returns nothing | Fixed before this work (registry suggestion) |
| Output through `innerHTML` | Fixed before this work for output; HUB titles `75a7b28` |
| `hub_frame` included twice | Fixed before this work |
| `removeItem` wipes the mode preference | Fixed `9582947` |
| LOGS and CHANNELS double listeners | Fixed `9582947` |
| Whole state serialised per keystroke | Fixed `dd3c6f2`: the kernel holds the state |
| Command list in 4 places | Fixed before this work (`registry.rs`); confirmed `a7908a4` |
| HTML entities and `0001-01-01` dates in `cat` | Fixed `6e85941`; the shell's second decode removed `ea61705` |
| `console.log` noise | **Open**: still in `hardware.html` and `system.js` |
| `ansi` depends on 6 third-party repos | Fixed `a021c4e`: all 6 had been deleted; the site serves its own art |
| Leftover `extended_head.html` | **Open** |
| VT323 from Google Fonts, brand fonts missing | VT323 self-hosted `9582947`; brand fonts **open** |

## Done so far

**Phase 0, fix what was broken** (`9582947`, `19029d1`, `87dc1e8`): the `SITE_BASE` leak, viewport and `lang`, the mode preference, duplicate knob listeners, relative imports, base-prefixed links.

**Phase 1, safety net** (`6e85941`, `5c43b6f`, `09f1918`, `c9c1326`): clean `index.json`, size budget, `opt-level = "z"`. CI now runs `wasm-opt`, which it never had. `make lint`. CI generates the content before Zola copies it (it used to publish whatever JSON was committed), and generated files are no longer tracked.

**Phase 2, the core owns the state** (`78b00e6`, `e0db7e2`, `e581d31`, `dd3c6f2`, `a7908a4`): `LoginState` and `Instruction` enums; `social` returns an outcome instead of `_OPEN_URL_`; `shell/` and `web/` split behind `Host` (and the browser build finally uses its release profile); a `Kernel` object holds the state; pipes with filters; the kernel loads `index.json` and keeps history.

**Phase 4 cleanup** (`75a7b28`, `498701f`): no `javascript:` links, `alert()` or inline `onclick` on live pages; visible keyboard focus; reduced motion covers the knob pulse.

**Bugs found along the way:** HUB links in the no-JS HTML pointed at `.md` files (`2f6f94a`); `tt` exit status ignored failed fetches (`aeb8e5c`, `f740c71`); filters saw a listing as one line (`aeb8e5c`); a focus box around the prompt (`99e6821`) and a completion ghost one column off (`436841b`).

**Broken features fixed:** `ansi` (`a021c4e`); `/terminal/` was a pretend shell and is now a redirect to the real one (`5c88d43`); `/search` had no route and a syntax error (`87dc1e8`).

**Known debt:** `web/target/` (about 2,200 build files) is in history from `e581d31`, untracked since `e3ea8cf`; removing it means rewriting branch history. Fifteen test fixtures still trip a clippy style lint, so `make lint` covers the library only.

## Target architecture

Unchanged from v1 in intent, and now mostly real:

```
No JS                                 Modern browser
-------------------------------       --------------------------------------
Zola HTML (every page)                same HTML + loader.js
Brand CSS, no animation               |
plain links                           v
                                      tecnoter-web  (web/)  Host: fetch,
                                        localStorage, Date, the display
                                      |
                                      v
                                      tecnoter-shell (shell/)  the kernel:
                                        state, parser, VFS, commands, BBS
                                        also `tt` on a real terminal
```

What is not real yet: JavaScript still renders the output, handles the keyboard and mirrors the state. That is Phase A.

## Plan

Order chosen by the owner: finish the refactor, then fix what visitors see, then ship. Each phase ends with the three test layers green.

### Phase A: move the remaining decisions out of JavaScript

- [ ] Boot fires a `terminal-ready` event; display tests await it instead of polling and sleeping.
- [ ] Open a **draft** PR so CI runs on GitHub for the first time, without merging or deploying. Fix what it finds.
- [ ] Rust renders output and handles keys through web-sys.
- [ ] Remove the state mirror and `KERNEL_KEYS`; delete `listeners.js`, `bbs.js`, `fbui.js`, `commands.js`, then `system.js`.
- [ ] One typed `Effect` enum instead of effect line types (`openUrl`, `clearScreen`, `internalInstruction`), next to `shell/src/instruction.rs`.
- [ ] CSP in a `<meta>` tag once no inline script is left.

**Done when:** hand-written JS is about 50 lines or fewer, and no JavaScript reads the kernel's state.

### Phase B: fix what visitors see

- [x] `ansi` serves its own art (`a021c4e`)
- [x] `/terminal/` opens the real shell (`5c88d43`)
- [x] `/search` works (`87dc1e8`)
- [ ] Content pass: remove `posts/test.md`, replace Hugo-era tags, give pages real dates.
- [ ] Remove the `console.log` noise and `extended_head.html`.

### Phase C: ship

- [ ] Check a real PR preview: no console errors, every asset under `/tecnoter.io/pr-N/`.
- [ ] `static/CNAME` (owner's go-ahead).
- [ ] Merge to `main`. **Done when:** production deploys green and the domain survives it.

### Phase D: faster, stricter tests

- [ ] Split the display suite: a quick subset on every change, the full run in CI.
- [ ] Rewrite the 15 test fixtures; `make lint` on `--all-targets`.

### Phase E: first-class no-JS site

- [ ] Brand fonts (Space Grotesk, JetBrains Mono) self-hosted.
- [ ] w3m check in CI; axe with no serious issues; reduced motion for simulated typing.

### Phase F: growth (no fixed end)

`/projects/`, `man` pages from Markdown, commands defined in TOML, Portuguese and English, real `mail` and `msg`, an SSH node reusing the kernel. Smaller ideas: shareable sessions in the URL, an offline service worker, `diff` between posts.

## Design rules

1. All content exists first as Zola HTML. The terminal is a way to read it, never the only path.
2. New features go into the kernel with a test. New JS only when web-sys cannot reach the API.
3. Nothing from outside goes into `innerHTML`.
4. One command, one file, one registry entry.
5. Budget: gzipped WASM under 150 KB; hand-written JS shrinking to a loader.
6. Every URL works on the custom domain, on `tecnoterio.github.io/tecnoter.io/` and in PR previews. A grep for `href="/` is not enough: check template variables too.
7. AGENTS.md and this plan change in the same commit that changes the architecture.

## Open decisions

- [ ] **`CNAME`**: blocked until the owner says go.
- [ ] **`admin` login**: the fixed password protects nothing. Make the joke obvious or remove it.
- [ ] **Site language**: the proposal is Portuguese and English pages, English commands.
- [ ] **Phones**: keep HUB as the default, with a button to open the terminal?
- [ ] **`posts/test.md`**: placeholder content, published today.

Superseded plans and investigations are in `docs/archive/`.
