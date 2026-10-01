#!/usr/bin/env python3
"""Serve the built site with the WebGL prototype page available.

The prototype imports the shell by absolute path, so it has to be served from
the site root rather than from tests/ — which means copying it into the build
output first, and serving public/.

Runs detached, in its own session, so it survives the shell that started it.
Running it in the foreground means the server and the prompt are mutually
exclusive, and cancelling one takes the other with it.

  make spike          start it (or report the one already running)
  make spike --open   also open a browser
  make spike-stop     stop it
"""

import os
import pathlib
import shutil
import signal
import socket
import subprocess
import sys
import time
import webbrowser

REPO = pathlib.Path(__file__).resolve().parent.parent
START_PORT = int(os.environ.get("SPIKE_PORT", "8816"))
TRY = 20
STATE = REPO / ".spike-server"


def free_port(start: int) -> int:
    for port in range(start, start + TRY):
        with socket.socket() as probe:
            try:
                probe.bind(("0.0.0.0", port))
                return port
            except OSError:
                continue
    sys.exit(f"no free port between {start} and {start + TRY - 1}")


def running() -> tuple[int, int] | None:
    """The port and pid of a server this script started, if it is still alive."""
    if not STATE.exists():
        return None
    try:
        port, pid = (int(part) for part in STATE.read_text().split())
    except (ValueError, OSError):
        return None
    try:
        os.kill(pid, 0)
    except OSError:
        STATE.unlink(missing_ok=True)
        return None
    return port, pid


def announce(port: int, pid: int) -> None:
    print("")
    print(f"  WebGL prototype   http://localhost:{port}/webgl-spike.html")
    print(f"  the site itself   http://localhost:{port}/")
    print("")
    print(f"  running detached as pid {pid}; your prompt is free.")
    print(f"  stop it with: make spike-stop")
    print("")


def stop() -> int:
    if not (found := running()):
        print("no spike server is running")
        return 0
    port, pid = found
    os.kill(pid, signal.SIGTERM)
    STATE.unlink(missing_ok=True)
    print(f"stopped the spike server on port {port} (pid {pid})")
    return 0


def main() -> int:
    args = [a for a in sys.argv[1:] if a != "--open"]
    should_open = "--open" in sys.argv[1:]

    if args and args[0] == "stop":
        return stop()

    page = REPO / "tests" / "webgl-spike.html"
    shutil.copyfile(page, REPO / "public" / page.name)

    if found := running():
        announce(*found)
        if should_open:
            webbrowser.open(f"http://localhost:{found[0]}/{page.name}")
        return 0

    port = free_port(START_PORT)
    log = (REPO / ".spike-server.log").open("w")

    # start_new_session puts the server in its own session, so it does not
    # receive the terminal's interrupt when the shell that launched it is
    # cancelled. That is the whole point of running it detached.
    process = subprocess.Popen(
        [sys.executable, "-m", "http.server", str(port), "-d", str(REPO / "public")],
        stdout=log, stderr=log, stdin=subprocess.DEVNULL,
        start_new_session=True,
    )
    STATE.write_text(f"{port} {process.pid}\n")

    # Confirm it is actually answering before telling anyone to open a URL.
    for _ in range(40):
        time.sleep(0.1)
        with socket.socket() as probe:
            if probe.connect_ex(("127.0.0.1", port)) == 0:
                break
    else:
        STATE.unlink(missing_ok=True)
        sys.exit(f"the server did not come up on port {port}; see .spike-server.log")

    announce(port, process.pid)
    if should_open:
        webbrowser.open(f"http://localhost:{port}/{page.name}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
