# Deployment

How the site gets published, and what to check when it does not.

## The model: GitHub Actions

The workflow publishes with `actions/deploy-pages`.

| Event | What happens |
|-------|--------------|
| Push to `main` | The site is built and published. |
| Pull request | The site is built and tested. Nothing is published. |

There are no pull request previews. GitHub Pages serves a single location, and
per-PR subfolders would need publishing from a branch instead.

## Repository settings

**Pages → Source must be "GitHub Actions".**

## Jobs

| Job | Runs on | Does |
|-----|---------|-----|
| `test` | every event | Runs `make test`. |
| `build` | every event | Builds WASM and the site, runs the parity gate and the size budget, uploads the Pages artifact. |
| `deploy` | `main`, not pull requests | Publishes the artifact. |

`deploy` needs `build`. If `build` fails, nothing deploys. A likely cause is the
parity check rejecting a content change: run `make build`, then
`make accept-content`, and push the result.

## The base path

Every path in the templates goes through `get_env(name="TECNOTER_BASE")`, and
`static/js/terminal.js` reads the same value from `window.SITE_BASE`. It is
empty on the live site. `check-parity.py` strips the prefix before comparing.

## What is not committed

`public/` and `static/js/wasm/` are generated and gitignored. The build
artifacts travel between jobs as workflow artifacts, never through the
repository.

`tests/golden/` *is* committed: it is the reference `check-parity.py` compares
against, not build output.

## Rolling back

Revert the commit and let `main` redeploy.
