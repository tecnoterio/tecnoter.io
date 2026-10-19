#!/usr/bin/env python3
"""Build the display font: VT323, subset, as a local webfont.

Why this exists. Every template linked VT323 from Google Fonts, which meant
three things nobody had decided on purpose. A third-party render-blocking request
on every page; a privacy dependency on a host that is not this site; and — the
one that actually blocked other work — a page that could not render at all with
the network off, because the font lived somewhere else. The same argument had
already been had once, in the other direction: `terminal.css` records that the
terminal font used to be `local('VT323')` and was rejected for resolving
differently on different machines. Loading it from a CDN trades one version of
that problem for a worse one.

So it is subset here and served from this origin, like the terminal font. 11 KB
rather than whatever the CDN would have sent, and nothing leaves the site.

VT323 is applied in exactly one place — the search page — so declaring the
@font-face alongside everything else costs nothing anywhere else: a browser only
downloads a font that something actually uses.

VT323 is by Font designers at "Vt323" under the SIL Open Font License 1.1, from
the Google Fonts repository. The subset is checked against the source before it
is written, for the same reason build-font.py checks the terminal font: a
character that silently renders as nothing is worse than a visible gap.

  python3 scripts/build-display-font.py

The source font is cached in .font-cache/ so repeat builds do not re-download it.
"""

from __future__ import annotations

import pathlib
import shutil
import subprocess
import sys
import tempfile
import urllib.request

REPO = pathlib.Path(__file__).resolve().parent.parent
CACHE = REPO / ".font-cache"
SOURCE_URL = (
    "https://github.com/google/fonts/raw/main/ofl/vt323/VT323-Regular.ttf"
)
SOURCE = CACHE / "VT323-Regular.ttf"
OUTPUT = REPO / "static" / "fonts" / "VT323-subset.woff2"

# Printable ASCII, the Latin-1 letters a name is likely to carry, and the
# punctuation the content actually contains: typographic quotes and dashes from
# the Markdown converter, the ellipsis, and the degrees/bullets the hardware
# chrome uses. Anything outside this renders in the fallback, which is what
# happens today for the box-drawing characters VT323 does not have at all.
UNICODES = ",".join(
    [
        "U+0020-007E",
        "U+00A0",  # no-break space
        "U+00A9",  # copyright
        "U+00B0",  # degree
        "U+00B7",  # middle dot
        "U+00E4,U+00F6,U+00FC",  # ä ö ü
        "U+2013,U+2014",  # en dash, em dash
        "U+2018,U+2019",  # ' '
        "U+201C,U+201D",  # " "
        "U+2026",  # …
    ]
)


def fail(message: str) -> None:
    print(f"  display font  {message}", file=sys.stderr)
    sys.exit(1)


def fetch() -> pathlib.Path:
    CACHE.mkdir(exist_ok=True)
    if SOURCE.exists():
        return SOURCE
    print("  display font  fetching VT323")
    try:
        with urllib.request.urlopen(SOURCE_URL) as response:
            SOURCE.write_bytes(response.read())
    except OSError as error:
        fail(f"could not fetch the source font: {error}")
    return SOURCE


def subset(source: pathlib.Path) -> pathlib.Path:
    pyftsubset = shutil.which("pyftsubset")
    if pyftsubset is None:
        fail("pyftsubset is not installed (pip install fonttools)")

    with tempfile.TemporaryDirectory() as workdir:
        ttf = pathlib.Path(workdir) / "subset.ttf"
        subprocess.run(
            [pyftsubset, str(source), f"--unicodes={UNICODES}", f"--output-file={ttf}"],
            check=True,
        )

        # WOFF2 by hand rather than through pyftsubset: the latter needs the
        # brotli module for the woff2 flavour, and woff2_compress is the tool
        # this machine already has.
        woff2 = pathlib.Path(workdir) / "subset.woff2"
        compress = shutil.which("woff2_compress")
        if compress is None:
            fail("woff2_compress is not installed (package: woff2)")
        subprocess.run([compress, str(ttf)], check=True)

        # Check the subset against the source before publishing it. A glyph that
        # quietly went missing is the failure this whole script exists to catch,
        # and a subset is exactly where that happens.
        #
        # The check reads the TTF, not the woff2: the glyph set is decided by
        # pyftsubset, and woff2 is a lossless re-encoding of it. Reading the
        # woff2 back would need the brotli module to verify something that
        # cannot have changed.
        from fontTools.ttLib import TTFont

        wanted = set()
        for group in UNICODES.split(","):
            if "-" in group:
                low, high = group.split("-")
                wanted.update(range(int(low[2:], 16), int(high[2:], 16) + 1))
            else:
                wanted.add(int(group[2:], 16))

        original = TTFont(source).getBestCmap()
        built = TTFont(ttf).getBestCmap()
        missing = sorted(c for c in wanted if c in original and c not in built)
        if missing:
            shown = ", ".join(f"U+{c:04X}" for c in missing[:8])
            fail(f"the subset is missing glyphs the source had: {shown}")

        OUTPUT.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(woff2, OUTPUT)

    size = OUTPUT.stat().st_size
    print(f"  display font  {OUTPUT.relative_to(REPO)} ({size:,} bytes, {len(wanted)} codepoints)")


def main() -> int:
    subset(fetch())
    return 0


if __name__ == "__main__":
    sys.exit(main())