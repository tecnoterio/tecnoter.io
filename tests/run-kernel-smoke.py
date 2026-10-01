#!/usr/bin/env python3
"""Run the kernel smoke test in a headless browser.

The kernel is a WebAssembly module, so the only honest way to test it is to load
it in a browser. This builds the site, drops the test page into the served
root, runs it headless, and fails on any non-PASS result.

Usage: python3 tests/run-kernel-smoke.py [--chromium <path>]
"""

import argparse
import html
import pathlib
import re
import shutil
import subprocess
import sys
import tempfile

REPO = pathlib.Path(__file__).resolve().parent.parent
TEST_PAGE = REPO / "tests" / "kernel-smoke.html"
SERVED_AS = "kernel-smoke.html"
PORT = 8812

# Distinct exit code meaning "could not run at all", so the Makefile can skip a
# missing browser without also swallowing a genuine test failure.
EXIT_NO_BROWSER = 127


def find_browser(explicit: str | None) -> str:
    # An explicitly named binary that is not there is an error, not a hint to go
    # looking for a different one.
    if explicit:
        if not (found := shutil.which(explicit) or pathlib.Path(explicit).is_file()):
            print(f"chromium not found at {explicit}", file=sys.stderr)
            sys.exit(EXIT_NO_BROWSER)
        return found
    for candidate in ("chromium", "chromium-browser", "google-chrome"):
        if found := shutil.which(candidate):
            return found
    print("no chromium/chrome found; pass --chromium <path>", file=sys.stderr)
    sys.exit(EXIT_NO_BROWSER)


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--chromium", help="path to a chromium/chrome binary")
    args = parser.parse_args()

    browser = find_browser(args.chromium)

    subprocess.run(["make", "build"], cwd=REPO, check=True,
                   stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)

    # The test imports the wasm module by absolute path, so it has to be served
    # from the site root rather than from tests/.
    served = REPO / "public" / SERVED_AS
    shutil.copyfile(TEST_PAGE, served)

    server = subprocess.Popen(
        [sys.executable, "-m", "http.server", str(PORT), "-d", str(REPO / "public")],
        stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
    )
    try:
        with tempfile.NamedTemporaryFile("r", suffix=".log", delete=False) as log:
            log_path = log.name

        result = subprocess.run(
            [browser, "--headless", "--no-sandbox", "--disable-gpu",
             "--virtual-time-budget=30000", f"--enable-logging=stderr",
             "--dump-dom", f"http://localhost:{PORT}/{SERVED_AS}"],
            capture_output=True, text=True, timeout=180,
        )
        stderr = pathlib.Path(log_path).read_text(errors="replace")

        match = re.search(r'<pre id="output">(.*?)</pre>', result.stdout, re.S)
        if not match:
            print("no test output; the page did not run to completion", file=sys.stderr)
            for line in stderr.splitlines():
                if "CONSOLE" in line:
                    print(line, file=sys.stderr)
            return 1

        report = html.unescape(match.group(1))
        print(report)

        if "CONSOLE" in stderr:
            for line in stderr.splitlines():
                if "CONSOLE" in line and re.search(r"error|exception", line, re.I):
                    print(f"console error: {line}", file=sys.stderr)

        failed = "FAILURE" in report.split("RESULT:")[-1]
        return 1 if failed else 0
    finally:
        server.terminate()
        served.unlink(missing_ok=True)


if __name__ == "__main__":
    sys.exit(main())
