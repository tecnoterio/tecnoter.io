# tecnoter.io

An immersive, retro-futuristic terminal emulator website powered by **Zola** and **Rust (WebAssembly)**.

## Project Overview

This site is a hybrid between a high-fidelity terminal simulator and a modern static website. It features a custom shell kernel written in Rust that manages a virtual filesystem mapped directly from the site's Markdown content.

### Key Features
- 🖥️ **WASM Engine**: Core shell logic, command parsing, and filesystem state managed by Rust for speed and type safety.
- 🖥️ **The same kernel on your terminal**: `make shell` runs the crate that the browser runs. A behaviour that only existed in one front door would be a behaviour the site did not have.
- 📂 **Dynamic Content Bridge**: Virtual directories (`/posts`, `/pages`, `/tags`, `/categories`) are generated automatically from Markdown.
- 📄 **Two projections of a page**: `cat` prints plain text, the lossy view the site has always shown; `bat` reads the original Markdown and renders its formatting.
- 🚦 **Exit statuses**: a command that fails says so, and `echo $?` reports it — including the four commands that finish after they are dispatched, because their fetch resolves later.
- ⚡ **On-Demand Loading**: Only metadata is loaded at startup; post/page content is fetched asynchronously via Rust internal networking.
- 📻 **Live BBS**: A functional Bulletin Board System module with live post filtering and dynamic menus.
- 🎨 **CRT Simulation**: CSS-driven authentic CRT effects including scanlines, bezel overlays, and screen flicker.
- 🧱 **A cell grid in Rust**: the WebGL renderer, its glyph atlas and a scrollback history are built and measured. Not adopted — nothing on the site uses it yet.
- 📱 **Progressive Fallback**: Clean, accessible "Low-Tech Hub" mode for users without JS or on mobile devices.

## Quick Start

### Prerequisites
- [Rust](https://www.rust-lang.org/) (wasm32-unknown-unknown target)
- [wasm-pack](https://rustwasm.github.io/wasm-pack/)
- [Zola](https://www.getzola.org/) (v0.23+)
- [Python](https://www.python.org/) 3.11+ (build scripts)
- [Node](https://nodejs.org/) 20+ — only to run the display tests, which need
  nothing installed beyond it
- A browser, for the tests. `chromedriver` for the kernel tests, `chromium` or
  `google-chrome` for the display tests. Both skip rather than fail without one,
  and both run in CI, where one is always present.

### Build & Run
```bash
# Clone the repository
git clone https://github.com/tecnoter/tecnoter.io

# Build the WASM core and start the dev server
make dev
```

## Deployment

The site is published to a `gh-pages` branch: pushes to `main` go to the site
root, and each pull request gets a `/pr-<n>/` subfolder that is removed when the
PR closes.

> **Before the first deploy:** set **Settings → Pages → Source** to *Deploy from
> a branch* (`gh-pages`, `/ (root)`). With it on "GitHub Actions" the workflow
> reports success and the site never updates.

See **[docs/deployment.md](./docs/deployment.md)**.

## Documentation
Comprehensive technical and user documentation is available in the **[`docs/`](./docs/README.md)** directory.

- **[Architecture](./docs/architecture.md)**: Deep dive into the Engine vs Emulator separation.
- **[Commands Reference](./docs/commands.md)**: List of terminal commands and guide for developers.
- **[Terminal rendering spike](./docs/terminal-rendering-spike.md)**: The WebGL display layer, what it costs, and the scrollback decision.
- **[Can a Unix userland run here?](./docs/busybox-spike.md)**: BusyBox in a static page, measured. It runs for 166 KB gzipped; the verdict is no, and this is why.
- **[Changelog](./CHANGELOG.md)**: What changed, newest first.
- **[AGENTS.md](./AGENTS.md)**: The context an assistant should read before editing this repository.
- **[Development Notes](./docs/development.md)**: Historical bug investigations (pre-dates the Zola migration).
- **[Hugo to Zola](./docs/hugo-to-zola-migration.md)**: What Tera and Hugo disagree about, and the traps in porting.
- **[Project Roadmap](./ROADMAP.md)**: Current status and future goals.

---
© 2026 tecnoter.io node 1 - System Online.
