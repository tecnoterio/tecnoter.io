#!/usr/bin/env python3
"""Build the terminal's web font by subsetting a Nerd Font.

Why a subset rather than the whole font. The Nerd Fonts family is around 2 MB
per weight, and the site loads about 345 KB in total. Shipping a multi-megabyte
font to render 136 characters would be absurd, so the font is reduced to exactly
the characters the shell can display — a list the kernel itself owns, printed by
`shell-charset`, so the font and the renderer cannot disagree about what is
displayable.

The subset is checked against the source font before it is written. If the font
lacks a glyph for something the shell claims it can show, the build fails and
says which. That is the whole reason this script exists: a character that
silently renders as nothing is the worst outcome a terminal can have, and a
subset makes it more likely rather than less, because the subset is where
coverage quietly gets narrower.

  FONT_FAMILY=JetBrainsMono python3 scripts/build-font.py

The source font is cached in .font-cache/ so repeat builds do not re-download it.
"""

from __future__ import annotations

import os
import pathlib
import shutil
import subprocess
import sys
import tarfile
import urllib.request

REPO = pathlib.Path(__file__).resolve().parent.parent
CACHE = REPO / ".font-cache"
OUT = REPO / "static" / "fonts"

FAMILY = os.environ.get("FONT_FAMILY", "0xProto")
RELEASE_API = "https://api.github.com/repos/ryanoasis/nerd-fonts/releases/latest"
TIMEOUT = 60

# The mono cut, because a terminal grid needs every cell the same width.
SOURCE = f"{FAMILY}NerdFontMono-Regular.ttf"

# The face name reported in the CSS. The family is in the filename; this is what
# the stylesheet asks for.
CSS_FAMILY = "TecnoterMono"


def fail(message: str) -> None:
    print(f"build-font: {message}", file=sys.stderr)
    sys.exit(1)


def latest_release() -> dict:
    with urllib.request.urlopen(RELEASE_API, timeout=TIMEOUT) as response:
        import json

        return json.load(response)


def fetch_source() -> pathlib.Path:
    """The unsubsetted source face, downloaded once and cached."""
    CACHE.mkdir(exist_ok=True)
    target = CACHE / SOURCE
    if target.exists():
        return target

    archive_name = f"{FAMILY}.tar.xz"
    archive = CACHE / archive_name
    if not archive.exists():
        release = latest_release()
        assets = {a["name"]: a for a in release["assets"]}
        if archive_name not in assets:
            fail(
                f"the latest Nerd Fonts release ({release['tag_name']}) has no "
                f"{archive_name}; set FONT_FAMILY to one that does"
            )
        print(f"  downloading {archive_name} "
              f"({assets[archive_name]['size'] / 1e6:.1f} MB)")
        try:
            urllib.request.urlretrieve(assets[archive_name]["browser_download_url"], archive)
        except Exception as error:  # noqa: BLE001 - reported, not swallowed
            fail(f"could not download {archive_name}: {error}")

    print(f"  extracting {SOURCE}")
    with tarfile.open(archive) as tar:
        member = tar.getmember(SOURCE)
        tar.extract(member, CACHE)
    return target


def stand_ins() -> list[str]:
    """The characters the terminal substitutes for others, from the shell itself.

    A content character with no glyph in the font is not a build failure if the
    terminal draws something else in its place. The stand-in is what the font has
    to have, so that is what gets checked.
    """
    result = subprocess.run(
        ["cargo", "run", "--quiet", "--manifest-path",
         str(REPO / "shell_wasm" / "Cargo.toml"), "--bin", "shell-substitutions"],
        capture_output=True, text=True, cwd=REPO, check=True,
    )
    return [line for line in result.stdout.split("\n") if line]


def charset() -> list[str]:
    """The characters the shell says it can display, from the shell itself."""
    result = subprocess.run(
        ["cargo", "run", "--quiet", "--manifest-path",
         str(REPO / "shell_wasm" / "Cargo.toml"), "--bin", "shell-charset"],
        capture_output=True, text=True, cwd=REPO, check=True,
    )
    return [line for line in result.stdout.split("\n") if line]


def main() -> int:
    if not shutil.which("pyftsubset"):
        fail("pyftsubset is not on PATH (pip install fonttools)")
    if not shutil.which("woff2_compress"):
        fail("woff2_compress is not on PATH (brew installwoff2_compress)")

    source = fetch_source()
    wanted = charset()
    if not wanted:
        fail("the shell returned an empty charset")
    print(f"  charset: {len(wanted)} characters, from the shell's own list")

    # Check coverage before subsetting, so a gap is reported as a gap rather
    # than becoming an empty glyph.
    from fontTools.ttLib import TTFont

    font = TTFont(source)
    covered = set(font.getBestCmap().keys())

    # A character the terminal substitutes for is not required to have a glyph:
    # its stand-in is what gets drawn, and that is what has to be present.
    substitutes = set(stand_ins())
    if substitutes:
        print(f"  {len(substitutes)} stand-in glyph(s) for content the font "
              f"cannot show: {''.join(sorted(substitutes))}")

    required = [c for c in wanted if c not in substitutes]
    missing = [c for c in required if ord(c) not in covered]
    if missing:
        fail(
            f"{FAMILY} has no glyph for {len(missing)} character(s) the shell "
            f"claims to display: {''.join(missing)}\n"
            f"  either pick another FONT_FAMILY, or remove them from the charset "
            f"in shell_wasm/src/charset.rs so the renderer draws its fallback."
        )
    print(f"  every character is covered by the source font")

    OUT.mkdir(parents=True, exist_ok=True)
    work = REPO / ".font-cache" / "subset.ttf"
    unicodes = ",".join(f"U+{ord(c[0]):04X}" for c in wanted)

    # The `=` form is required: this version of pyftsubset silently treats a
    # space-separated `--output-file path` as a glyph name to keep, and then
    # fails on the path being missing from the font.
    subset = subprocess.run(
        ["pyftsubset", str(source),
         f"--unicodes={unicodes}",
         "--layout-features=*",
         "--no-hinting",
         "--desubroutinize",
         f"--output-file={work}"],
        capture_output=True, text=True,
    )
    if subset.returncode != 0:
        fail(f"pyftsubset failed: {subset.stderr.strip()[-400:]}")

    raw = work.read_bytes()
    woff2 = OUT / "terminal.woff2"
    woff2.write_bytes(raw)
    compressed = subprocess.run(
        ["woff2_compress", str(woff2)], capture_output=True, text=True
    )
    if compressed.returncode != 0:
        fail(f"woff2_compress failed: {compressed.stderr.strip()}")

    work.unlink(missing_ok=True)

    if not woff2.exists():
        fail("woff2_compress produced no file")

    size = woff2.stat().st_size
    print(f"  wrote static/fonts/terminal.woff2 — {size / 1024:.1f} KB "
          f"(from {raw.__len__() and len(raw) / 1024:.0f} KB, family {FAMILY})")
    print(f"  face name: {CSS_FAMILY}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
