# tecnoter.io: code review and long-term plan

_As of 2026-10-19. Reviewed against the repository snapshot shipped in the brand package, not the live site._

The site already has the right shape (a Rust/WASM core, Markdown content built by Zola, a static HUB mode), but today JavaScript is in charge and the WASM module is only a command processor. This plan inverts that in five phases: first fix what is broken, then move state and rendering into WASM, shrink the hand-written JS to a small loader, and make the fallback a complete HTML site that works without JS.

## Review

The WASM core builds without errors, has 1 test, and comes out at 676 KB (189 KB gzipped) before `wasm-opt`. The terminal's JS is 44 KB across 9 files.

**How it works today.** JS holds all the state (posts, pages, fortunes, user, current directory) and sends the whole of it to WASM on every command; WASM returns the new state plus lines of text. JS renders those lines with `innerHTML` and handles boot, login, history, autocomplete, BBS, themes, knobs and HUB mode. WASM decides the text of each command and fetches content for `cat` and `curl`. In other words, the core is the JS, and the WASM is a library.

| Priority | Problem | Where | Effect |
| --- | --- | --- | --- |
| High | `function write` declared twice in an ES module | `static/js/terminal-page.js:10` and `:18` | Syntax error: the /terminal/ page runs nothing |
| High | `window.SITE_BASE = ...` outside the `<script>` tag | `templates/page.html:20` | The text shows up on every content page |
| High | Absolute JS imports (`/js/...`, `/js/wasm/...`) and menu links without `base` | `static/js/*.js`, `hub_frame.html` | PR previews under /tecnoter.io/pr-N/ load the wrong JS or nothing |
| High | No `CNAME` file and no `cname` option in the deploy step | `static/`, `.github/workflows/zola.yml` | Each gh-pages deploy can drop the tecnoter.io custom domain |
| High | No template has `<meta name="viewport">` or `<html lang>` | `templates/` | Phones render at 980 px; screen readers don't know the language |
| Medium | Unknown command returns nothing with `handled: true` | `shell_wasm/src/shell.rs:446` | "command not found" never appears; the JS fallback is never reached |
| Medium | All output goes through `innerHTML`, including the `curl` response | `static/js/ui.js:33` | Any HTML from an external URL is injected into the page |
| Medium | `hub_frame` included twice on the home page | `templates/index.html:23` and `terminal_frame.html:11` | Duplicate IDs (#low-tech-hub, #hub-back) and repeated HTML |
| Medium | `sessionStorage.removeItem('tecnoter_mode')` right before reading that value | `templates/partials/hardware.html:123` | The mode preference never persists, although the ROADMAP says it does |
| Medium | LOGS and CHANNELS knobs have two listeners (hardware.html and listeners.js) | `hardware.html`, `listeners.js` | LOGS toggles its class twice and looks unresponsive |
| Medium | Whole state serialized JS↔WASM on every keystroke (`_suggest` on `input`) | `static/js/listeners.js` | Cost grows with the number of posts |
| Medium | Command list repeated in 4 places, already diverging (`help` lists `stats`, which doesn't exist; the completer lacks `cd`) | `shell.rs:169`, `completer.rs:10`, `help.rs`, `commands.js` | Help and autocomplete are wrong |
| Medium | `cat` output contains HTML entities (`&rsquo;`) and pages are dated 0001-01-01 | `scripts/zola/build-index-json.py`, `tests/golden` | Dirty text in the terminal and fake dates in `ls -l` |
| Low | `console.log` on every `fs` call and theme change | `shell_wasm/src/fs.rs:2`, `hardware.html` | Noisy console |
| Low | `ansi` fetches art from 6 third-party repositories | `static/js/ansi.js` | Depends on other people's repos; breaks when they disappear |
| Low | `extended_head.html` is left over from the Hugo theme (looks for `.container`, `.header__logo`) | `templates/partials/` | Dead code |
| Low | VT323 from Google Fonts; the brand calls for Space Grotesk and JetBrains Mono | `templates/*.html` | Off-brand and an external dependency |

The logo, favicon, `themes.css` and the filters that wash out the logo colours are handled in a separate change; this plan only refers to them.

**Worth keeping:** single Markdown source of content, `index.json` generated at build time, the parity gate in CI, per-PR previews on gh-pages, one file per command, async `cat` from Rust.

## Target architecture

WASM becomes the system: it holds state, interprets commands, fetches content and draws the screen. Hand-written JS is reduced to the loader. Zola's HTML is the base, and the terminal is a layer on top of it.

```
Simple browser / no JS              Modern browser
---------------------------         ---------------------------------------
Zola HTML (every page)              same HTML  +  loader.js (~10 lines)
Brand CSS, no animation             |
plain links                         v
                                    tecnoter-web (Rust + web-sys)
                                      keyboard, DOM, fetch, localStorage
                                    |
                                    v
                                    tecnoter-core (pure Rust, no browser)
                                      state, parser, VFS, commands, BBS
                                      also runs as a CLI and, later, over SSH
```

- **Two crates.** `tecnoter-core` knows nothing about the browser: it takes text and returns lines and effects. It is tested with `cargo test` and builds a command-line binary (docs/TODO.md already asks that "the kernel should run on cli"). `tecnoter-web` binds the core to the DOM with web-sys.
- **State lives in WASM.** An exported `Kernel` object holds posts, pages, directory, user and history. JS passes only the key or the typed line, never the whole state.
- **Typed effects instead of magic strings.** Today Rust returns `_OPEN_URL_...` and `_MATRIX_...` for JS to interpret. The target is an `enum Effect { Print, Clear, OpenUrl, Fetch, Wait, SetTheme }` resolved in `tecnoter-web`.
- **One command registry.** Each command declares its name, help, `man` page and argument completion. `help`, `man` and autocomplete read from it, so they cannot drift.
- **States as an enum.** `LOGIN`, `BBS_MAIN` and the rest become a Rust `enum`, so the compiler flags a forgotten state.
- **No `innerHTML` for output.** Rust creates elements with `textContent` and classes. Colour and style come from classed spans, never from external HTML.
- **Same URLs in both modes.** `cat pages/bio` and `/pages/bio/` show the same content. Landing on an internal URL with the terminal active opens it on that content.
- **No xterm.js.** docs/wasm-tty-migration.md and docs/simple-terminal-migration.md propose xterm.js, which adds hundreds of KB of JS. That contradicts the minimal-JS goal; rendering stays in Rust and those docs should be archived.

**GitHub Pages limits that shape the plan:** no server and no custom HTTP headers. CSP goes in a `<meta>` tag, there are no server-side redirects, and `mail`, `msg` and the SSH node from the ROADMAP need a service outside Pages.

## Phased plan

Each phase leaves the site published and working; none requires rewriting everything at once. Order matters: tests before moving state, state before cutting JS.

### Phase 0: fix what is broken

- [x] Remove the second `function write` in terminal-page.js
- [x] Move `window.SITE_BASE` inside the `<script>` in page.html
- [ ] Add `static/CNAME` with `tecnoter.io` (or `cname:` in the deploy step)
- [x] `<meta name="viewport">` and `<html lang>` in every template (inline in each, not a `head.html` partial)
- [x] Include `hub_frame` only once on the home page
- [x] Drop the `removeItem` that wipes the mode preference, and the duplicate knob listeners
- [x] Make unknown commands answer `command not found`
- [x] Print `curl` output as text, not HTML
- [x] Prefix JS imports and menu links with `base`, for PR previews

**Done when:** /terminal/ works, a PR preview loads with no console errors, and the domain survives a deploy.

### Phase 1: safety net

- [x] `cargo fmt`, `clippy` and `cargo test` in CI. `make lint` gates fmt and clippy on the library; test fixtures still trip one clippy style lint and are not gated
- [ ] Browser tests with Playwright: terminal mode, HUB mode, no JS, and the preview path
- [x] Size budget in CI: gzipped WASM at most 150 KB (`make size-budget`). Hand-written JS is not budgeted yet; it is 44 KB and Phase 3 removes most of it
- [x] Release profile: `opt-level = "z"`, `lto = true`, `codegen-units = 1`, `wasm-opt -Oz`. `panic = "abort"` is left out on purpose; it saved 29 bytes gzipped (see `shell/Cargo.toml`)
- [x] Clean `index.json`: entities decoded in the converter. Pages have no date in front matter, so they carry an empty date and `ls -l` shows `-`, not a made-up date

**Done when:** a PR that breaks either mode turns CI red.

### Phase 2: the core owns the state

- [x] Split `tecnoter-core` and `tecnoter-web`. The core is `shell/` (`tecnoter-shell`) with no browser dependency; `web/` (`tecnoter-web`) holds the browser host and the WASM exports. The kernel reaches its surroundings through a `Host` trait
- [x] Exported `Kernel` object; `process_input` takes only the line. The kernel holds the state; the browser sends fields it changes through `setState`, and no longer sends the whole state per keystroke
- [x] Single command registry (name, help, `man`, completion). `registry.rs` is read by completion, dispatch, `help` and `man`
- [x] `enum` for login and BBS states (`LoginState`, same wire names)
- [ ] `enum Effect` instead of `_OPEN_URL_` and friends. Partly done: the internal instructions (`_boot`, `_login`, `_history_*`, `_matrix_tick`) are an `Instruction` enum, and `social` returns an `Outcome`. Effects still travel as line types (`openUrl`, `clearScreen`, `internalInstruction`), not as an enum
- [x] Parser with quotes and simple `|`. Quotes and escapes were already there; `ls | grep x` works, and a stage that is not a filter (`cat x | less`) is refused with a message rather than run
- [x] Rust fetches `index.json` and keeps history. `Kernel.load_content` fetches and loads the content; history is restored and saved by the kernel through the host's settings
- [x] CLI binary of the core. It is `tt` (`make shell`), not `tecnoter`; the name was never changed

**Done when:** JS holds no state and core tests cover every command.

*Status: core tests name every registry command (checked by name, not by coverage). JS still keeps a read-only mirror of the kernel's state and a few browser-only fields. The mirror is what Phase 3 removes, so this criterion is open until then.*

### Phase 3: minimal JS

- [ ] Rust renders output and listens to the keyboard via web-sys
- [ ] Boot, login, BBS, history, autocomplete and `matrix` move to Rust
- [ ] Knobs become `<button>` and `<input type=radio>` styled with CSS; Rust only reads their state
- [ ] Delete system.js, ui.js, commands.js, listeners.js, bbs.js, fbui.js and the script in hardware.html (terminal-page.js is already gone)
- [ ] CSP via `<meta>`: `script-src 'self' 'wasm-unsafe-eval'`, no inline `onclick`

**Done when:** hand-written JS is only the loader (target: 30 lines or fewer) and the CSP blocks nothing.

### Phase 4: first-class fallback

- [ ] The Zola site works fully without JS: navigation, posts, tags, contact
- [x] No `javascript:void(0)` or `alert()` in live templates or JS. Semantic HTML and a single navigation are not checked yet
- [ ] Accessible terminal: output with `aria-live`, visible focus, a shortcut to HUB mode
- [ ] `prefers-reduced-motion` turns off flicker, animated scanlines and simulated typing. Flicker, scanlines, the cursor and the knob pulse are off; simulated typing is not checked
- [ ] Brand fonts (Space Grotesk, JetBrains Mono) self-hosted as woff2
- [ ] w3m or Lynx check in CI

**Done when:** the site is navigable in w3m, axe reports no serious issues, and Lighthouse mobile scores above 95.

### Phase 5: growth

- [ ] `/projects/` section with case studies, visible in both modes
- [ ] `man` pages generated from Markdown
- [ ] Simple commands defined in TOML (aliases, fixed text) without recompiling Rust
- [ ] Portuguese and English versions using Zola's languages
- [ ] Real `mail` and `msg` through an external service (a form or a GitHub issue)
- [ ] SSH node reusing `tecnoter-core`, on a server outside Pages

**Done when:** each item has its own PR; this phase has no fixed end.

## Design rules

1. All content exists first as Zola HTML. The terminal is a way to read it, never the only path.
2. New features go into `tecnoter-core` with a test. New JS only when web-sys cannot reach the API.
3. Nothing from outside (content, `curl`, URLs) goes into `innerHTML`.
4. One command, one file, one registry entry. Help and autocomplete are never separate lists.
5. Budget: gzipped WASM under 150 KB, hand-written JS at most 30 lines, HUB first paint without waiting for WASM.
6. Every URL works on the custom domain, on `tecnoterio.github.io/tecnoter.io/` and in PR previews.
7. Colours, fonts and logo follow the brand guide; the logo cursor follows the theme.
8. AGENTS.md and ROADMAP.md are updated in the same PR that changes the architecture.

## Open decisions

- [ ] **Site language.** All content and commands are in English today. Proposal: pages in Portuguese and English, commands always in English (they are Unix names).
- [ ] **Default mode on phones.** Phones fall back to HUB today. Proposal: keep it, with a button to open the terminal.
- [ ] **`admin` login.** The fixed password (`admin`, `password`, `tecnoter` in `shell.rs:39`) protects nothing and may look like a security flaw to a technical visitor. Proposal: make the joke obvious or remove it.
- [ ] **`ansi` command.** Depends on 6 third-party repositories. Proposal: bring freely licensed art into the site, or draw brand art.
- [ ] **WASM build tool.** The Makefile and CI use wasm-pack. Worth checking it is still maintained; the alternative is calling `wasm-bindgen-cli` and `wasm-opt` directly from the Makefile.
