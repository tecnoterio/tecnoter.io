#!/usr/bin/env python3
"""Serve the built site with the WebGL prototype page available.

The prototype imports the shell by absolute path, so it has to be served from
the site root rather than from tests/ — which means copying it into the build
output first, and serving public/.

Runs in the foreground, as a dev server should: it prints its URL and then
holds the terminal until interrupted, so Ctrl-C stops it. That is the honest
signal that it is running, and it means there is never a stray server left
holding a port.

  make spike          serve, and stop with Ctrl-C
  make spike --open   open a browser first
"""

import os
import pathlib
import shutil
import socket
import subprocess
import sys
import time
import webbrowser

REPO = pathlib.Path(__file__).resolve().parent.parent
START_PORT = int(os.environ.get("SPIKE_PORT", "8816"))
TRY = 20


def free_port(start: int) -> int:
    """The first free port at or above `start`.

    Taking a port rather than insisting on one matters because the alternative
    is a raw "address already in use" traceback, which says nothing about what
    to do about it.
    """
    for port in range(start, start + TRY):
        with socket.socket() as probe:
            try:
                probe.bind(("0.0.0.0", port))
                return port
            except OSError:
                continue
    sys.exit(f"no free port between {start} and {start + TRY - 1}")


def main() -> int:
    args = sys.argv[1:]
    page = REPO / "tests" / "webgl-spike.html"
    shutil.copyfile(page, REPO / "public" / page.name)

    port = free_port(START_PORT)
    url = f"http://localhost:{port}/{page.name}"

    print("")
    print(f"  WebGL prototype   {url}")
    print(f"  the site itself   http://localhost:{port}/")
    print("")
    print("  Ctrl-C to stop.")
    print("")

    if "--open" in args:
        webbrowser.open(url)

    # Foreground on purpose: the process stays attached to the terminal, so
    # Ctrl-C reaches it and there is no server left behind holding a port.
    try:
        subprocess.run([sys.executable, "-m", "http.server", str(port), "-d", str(REPO / "public")])
    except KeyboardInterrupt:
        pass
    print("\nstopped.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
