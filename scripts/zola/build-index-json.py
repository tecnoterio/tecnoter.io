#!/usr/bin/env python3
"""Generate public/index.json from Zola content front matter.

Zola has no native multi-format output for the home page, so the terminal's
data feed is built here from the same Markdown source Zola renders.

Usage: python3 scripts/build-index-json.py [site_root]
"""

import html
import json
import os
import pathlib
import re
import sys
import tomllib

SITE = pathlib.Path(sys.argv[1] if len(sys.argv) > 1 else ".").resolve()
CONTENT = SITE / "content"
DATA = SITE / "data"

# PR previews are published under a subfolder, so every URL in the generated
# JSON has to carry that prefix. Empty on the live site. The Rust terminal
# builds its fetch URL from these fields, so cat.rs needs no change.
BASE = os.environ.get("TECNOTER_BASE", "").rstrip("/")

# Where the generated JSON goes.
#
# Into static/, not public/, and that is not a detail: `zola serve` serves
# static/ directly but never serves public/, while `zola build` copies static/
# into the output. So writing to static/ makes the terminal's data available in
# both modes from one place, and the dev server stops being a terminal with no
# content. Writing to public/ worked for the build and silently did nothing for
# `make dev`, which is how a dev loop can look broken for a long time.
OUT_ROOT = SITE / os.environ.get("TECNOTER_JSON_DIR", "static")
OUT = OUT_ROOT / "index.json"

FM_RE = re.compile(r"^\+{3}\s*\n(.*?)\n\+{3}\s*", re.S)


def parse_front_matter(path: pathlib.Path) -> dict:
    text = path.read_text(encoding="utf-8")
    match = FM_RE.match(text)
    if not match:
        return {}
    block = match.group(1)
    try:
        return tomllib.loads(block)
    except tomllib.TOMLDecodeError:
        return parse_yaml_like(block)


def parse_yaml_like(block: str) -> dict:
    """Minimal parser for the flat key = value style used in this repo."""
    out: dict = {}
    for line in block.splitlines():
        if "=" not in line:
            continue
        key, _, value = line.partition("=")
        out[key.strip()] = parse_value(value.strip())
    return out


def parse_value(value: str):
    value = value.strip()
    if value.startswith("[") and value.endswith("]"):
        inner = value[1:-1].strip()
        if not inner:
            return []
        return [parse_value(part) for part in inner.split(",")]
    if len(value) >= 2 and value[0] == value[-1] and value[0] in "\"'":
        return value[1:-1]
    if re.fullmatch(r"-?\d+", value):
        return int(value)
    if value in ("true", "false"):
        return value == "true"
    return value


def slug_for(front: dict, path: pathlib.Path) -> str:
    if front.get("slug"):
        return str(front["slug"])
    return path.stem


def collect(section: str) -> list:
    directory = CONTENT / section
    if not directory.is_dir():
        return []
    entries = []
    weights: list = []
    for path in sorted(directory.glob("*.md")):
        if path.name == "_index.md":
            continue
        front = parse_front_matter(path)
        if front.get("draft"):
            continue
        weights.append(front.get("weight", 0))
        entries.append(
            {
                "title": front.get("title", path.stem),
                "slug": slug_for(front, path),
                "url": f"{BASE}/{section}/{slug_for(front, path)}/",
                "date": str(front.get("date", ""))[:10],
                "tags": front.get("tags", []),
                "categories": front.get("categories", []),
            }
        )
    if section == "posts":
        # Newest first; ties fall back to title, which is what Hugo produces.
        entries.sort(key=lambda item: item["title"])
        entries.sort(key=lambda item: item["date"], reverse=True)
    else:
        # Hugo orders pages by front-matter weight, then title.
        order = sorted(
            range(len(entries)),
            key=lambda i: (weights[i], entries[i]["title"]),
        )
        entries = [entries[i] for i in order]
    return entries


def load_toml(path: pathlib.Path) -> dict:
    if not path.is_file():
        return {}
    return tomllib.loads(path.read_text(encoding="utf-8"))


MD_LINK = re.compile(r"\[([^\]]*)\]\(([^)\s]*)[^)]*\)")
MD_HEADER = re.compile(r"^\s{0,3}#{1,6}\s*", re.M)
MD_EMPH = re.compile(r"(\*{1,3}|_{1,3})(\S(?:.*?\S)?)\1", re.S)
MD_CODE = re.compile(r"`([^`]*)`")
MD_RULE = re.compile(r"^\s{0,3}([-*_]\s*){3,}$", re.M)
MD_LIST = re.compile(r"^\s*[-*+]\s+", re.M)
MD_QUOTE = re.compile(r"^\s*>\s?", re.M)
def strip_inline(text: str) -> str:
    """Remove Markdown inline and block markup, keeping only the words."""
    text = MD_RULE.sub(" ", text)
    text = MD_HEADER.sub("", text)
    text = MD_LIST.sub("", text)
    text = MD_QUOTE.sub("", text)
    # A terminal cannot follow a link, so the address is printed beside its
    # text; otherwise "Message us on WhatsApp" is a number nobody can dial.
    text = MD_LINK.sub(
        lambda m: m[1] if m[1] in (m[2], "") else f"{m[1]} ({m[2]})", text
    )
    text = MD_CODE.sub(r"\1", text)
    text = MD_EMPH.sub(r"\2", text)
    # Table separator rows carry no content; the pipes are purely visual.
    text = re.sub(r"^\s*\|?[\s:\-|]+\|[\s:\-|]*$", " ", text, flags=re.M)
    return text.replace("|", " ")


def to_plain_text(body: str) -> str:
    """Render a Markdown body down to plain text.

    The terminal prints this straight into a <pre>, so table pipes and heading
    markers would show up as literal characters. The rules:

    * a heading is a line of its own, with a blank line before it
    * a paragraph is one line
    * each list item is one line, keeping its indent and a "- " marker
    * a Markdown table collapses into a single space-joined line
    * two trailing spaces force a line break

    These used to copy Hugo's .Plain, which merged a heading into the
    paragraph under it and a list into one run-on line. That was faithful to
    the old site and unreadable in a terminal.
    """
    def clean(lines: list[str]) -> str:
        # Joined on newlines first, so the line-anchored patterns in
        # strip_inline (table separators) still see their lines.
        return " ".join(strip_inline("\n".join(lines)).split())

    lines_out: list[str] = []
    for block in re.split(r"\n\s*\n", body):
        paragraph: list[str] = []
        marker = ""

        def flush() -> None:
            nonlocal marker
            if paragraph:
                lines_out.append(marker + clean(paragraph))
                paragraph.clear()
            marker = ""

        for line in block.splitlines():
            if not line.strip():
                continue
            item = re.match(r"(\s*)[-*+]\s+(.*)", line)
            if re.match(r"\s{0,3}#{1,6}\s", line):
                flush()
                if lines_out:
                    lines_out.append("")
                lines_out.append(clean([line]))
                continue
            if item:
                flush()
                marker = f"{item.group(1)}- "
                paragraph.append(item.group(2))
            else:
                paragraph.append(line)
            # A hard break ends the line, so nothing joins it.
            if re.search(r"\S {2,}$", line):
                flush()
        flush()
    text = "\n".join(lines_out)

    # Decode entities once, here, so the JSON carries characters and the
    # display never has to guess. Hugo's smartypants pass turned a straight
    # apostrophe between words into a typographic one; keep that, as the real
    # character rather than an entity.
    text = html.unescape(text)
    return re.sub(r"(?<=\w)'(?=\w)", "\u2019", text)


def body_of(path: pathlib.Path) -> str:
    """Return the page body as plain text, mirroring Hugo's .Plain."""
    return to_plain_text(markdown_body_of(path))


def markdown_body_of(path: pathlib.Path) -> str:
    """Return the page body as Markdown, front matter removed.

    `cat` reads the plain-text form because that is what the site has always
    shown, but plain text is a lossy projection: headings, lists, emphasis and
    code blocks are all flattened before the shell sees them. `bat` renders the
    Markdown, so the original has to reach it.
    """
    text = path.read_text(encoding="utf-8")
    match = FM_RE.match(text)
    return (text[match.end():] if match else text).lstrip("\n")


def write_page_json(section: str) -> int:
    """Emit <section>/<slug>/index.json for each page.

    The terminal's `cat` command fetches this path to render content. Hugo
    produced it from layouts/_default/single.json; Zola has no per-page
    multi-format output, so it is generated here instead.
    """
    written = 0
    for path in sorted((CONTENT / section).glob("*.md")):
        if path.name == "_index.md":
            continue
        front = parse_front_matter(path)
        if front.get("draft"):
            continue
        slug = slug_for(front, path)
        target = OUT_ROOT / section / slug / "index.json"
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_text(
            json.dumps(
                {
                    "title": front.get("title", path.stem),
                    "slug": slug,
                    "date": str(front.get("date", ""))[:10],
                    "content": body_of(path),
                    "tags": front.get("tags", []),
                },
                indent=2,
            )
            + "\n",
            encoding="utf-8",
        )
        # The Markdown alongside the JSON, for `bat`. check-parity.py only looks
        # at index.json, so this file is invisible to the content gate.
        (target.parent / "index.md").write_text(markdown_body_of(path), encoding="utf-8")
        written += 1
    return written


def collect_art() -> list:
    """The ANSI art the site serves, for the `ansi` command.

    The art lives in static/ansi/, so it is published with the site and fetched
    from the same origin. It used to be fetched from six third-party repositories,
    every one of which has since disappeared.
    """
    directory = SITE / "static" / "ansi"
    return [
        {"name": path.stem, "url": f"{BASE}/ansi/{path.name}"}
        for path in sorted(directory.glob("*.ans"))
    ]


def main() -> int:
    config = load_toml(SITE / "zola.toml")
    extra = config.get("extra", {})

    system_info = extra.get("system_info", {})
    if isinstance(system_info, dict):
        system_info = {
            "uptime": system_info.get("uptime", "unknown"),
            "loadAverage": system_info.get("load_average", "0.00"),
            "motdSuggestion": system_info.get("motd_suggestion", "help"),
            "nodeName": system_info.get("node_name", "node"),
            # The company biography, which was written into data/site_content.toml
            # and never read by anything. `motd` claimed to use it.
            "bio": load_toml(DATA / "site_content.toml").get("bio", {}).get("content", ""),
        }

    payload = {
        "posts": collect("posts"),
        "pages": collect("pages"),
        "socials": extra.get("socials", []),
        "fortunes": load_toml(DATA / "fortunes.toml").get("fortunes", []),
        "systemInfo": system_info,
        "art": collect_art(),
    }

    OUT.parent.mkdir(parents=True, exist_ok=True)
    OUT.write_text(json.dumps(payload, indent=2) + "\n", encoding="utf-8")
    pages = write_page_json("pages") + write_page_json("posts")
    print(f"wrote {OUT} (+{pages} per-page index.json)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
