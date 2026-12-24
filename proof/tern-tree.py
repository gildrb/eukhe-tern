#!/usr/bin/env python3
"""Live structural proof for eukhe-tern against a headless Tern server.

Runs the real frontend over the faux Eukhe RPC backend, drives it through a
tool call, a thinking section, a reply and slash completion with Tern's own
scenario/control commands, then asserts the rendered tree carries the omp
chat structure (user markdown, tool card, work/thinking sections, composer,
native completion list).
"""

from __future__ import annotations

import json
import os
import socket
import subprocess
import sys
import tempfile
import time
from pathlib import Path

TERN = sys.argv[1] if len(sys.argv) > 1 else "tern"
BIN = sys.argv[2] if len(sys.argv) > 2 else os.path.expanduser("~/.local/bin/eukhe-tern")
EUKHE = sys.argv[3] if len(sys.argv) > 3 else os.path.expanduser(
    "~/repos/github.com/gildrb/eukhe/target/debug/eukhe"
)

FAUX = json.dumps(
    {
        "responses": [
            {
                "content": [
                    {"type": "thinking", "thinking": "checking the tool output"},
                    {"type": "text", "text": "Hello from Eukhe in a Tern native surface."},
                    {
                        "type": "toolCall",
                        "name": "bash",
                        "arguments": {"script": "echo tool-ran-marker"},
                    },
                ],
                "stopReason": "toolUse",
            },
            {
                "content": [
                    {"type": "text", "text": "Done."},
                ]
            },
        ]
    }
)


def wait_socket(path: Path, deadline: float) -> None:
    while time.time() < deadline:
        if path.exists():
            return
        time.sleep(0.05)
    raise RuntimeError("tern serve did not open its control socket")


def ctl(endpoint: Path, *command: str) -> dict:
    result = subprocess.run(
        [TERN, "ctl", "--control", str(endpoint), *command],
        check=True,
        capture_output=True,
        text=True,
    )
    return json.loads(result.stdout)


def flatten(nodes: list[dict]) -> list[dict]:
    for node in nodes:
        yield node
        yield from flatten(node.get("children", []))


def classes_and_text(tree: dict) -> tuple[set[str], str]:
    nodes = list(flatten(tree.get("tree", [])))
    classes = {part for node in nodes for part in node.get("class", "").split()}
    text = " ".join(node.get("text", "") for node in nodes if node.get("text"))
    return classes, text



def wait_for_text(endpoint: Path, needle: str, deadline: float) -> None:
    """Waits until the rendered tree shows `needle`."""
    while time.time() < deadline:
        _, text = classes_and_text(ctl(endpoint, "tree"))
        if needle in text:
            return
        time.sleep(0.25)
    raise AssertionError(f"the rendered tree never showed {needle!r}")

def main() -> int:
    with tempfile.TemporaryDirectory(prefix="eukhe-tern-proof-") as scratch:
        root = Path(scratch)
        endpoint = root / "tern.sock"
        server = subprocess.Popen(
            [TERN, "serve", "--control", str(endpoint), "--out", str(root / "shots")],
            stdout=subprocess.DEVNULL,
            stderr=subprocess.PIPE,
            text=True,
        )
        try:
            wait_socket(endpoint, time.time() + 20)
            launch = (
                f"env EUKHE_BIN={EUKHE} EUKHE_FAUX_SCRIPT='{FAUX}' "
                f"{BIN} --no-session"
            )
            ctl(endpoint, "ready")
            ctl(endpoint, "run", json.dumps(launch))
            ctl(endpoint, "wait", "1500")
            ctl(endpoint, "type", '"hello"')
            ctl(endpoint, "key", "Enter")
            ctl(endpoint, "expect", '"Hello from Eukhe"')
            # The turn settles into a folded work run; the reply streams
            # first, so wait for the run's head before reading the tree.
            wait_for_text(endpoint, "Worked", time.time() + 30)
            ctl(endpoint, "type", '"/mo"')
            ctl(endpoint, "wait", "500")
            tree = ctl(endpoint, "tree")
            classes, text = classes_and_text(tree)

            for needle in ("hello", "Bash", "Worked"):
                assert needle in text, f"transcript is missing {needle!r}: {text}"
            # Tern's fold engine draws the work a turn did as a run: its
            # head, a line per step and the reply above it.
            for family in (
                "sf-md",
                "sf-work-head",
                "sf-work-line",
                "sf-work-ic",
                "sf-work-text",
                "sf-work-time",
                "sf-section",
                "sf-step",
                "sf-editor",
            ):
                assert family in classes, f"rendered tree is missing {family}"
            assert any("sf-overlay" in part for part in classes), "completion overlay missing"
            assert any("sf-list" in part for part in classes), "native completion list missing"
            assert "model" in text, "completion list does not offer /model"

            ctl(endpoint, "key", "Tab")
            time.sleep(0.2)
            accepted = classes_and_text(ctl(endpoint, "tree"))
            assert any(
                "sf-editor" in part for part in accepted[0]
            ), "composer disappeared after accepting a completion"
            assert "model" in accepted[1], "accepted /model completion is not in the draft"
            ctl(endpoint, "quit")
        finally:
            if server.poll() is None:
                server.terminate()
            try:
                _, stderr = server.communicate(timeout=5)
            except subprocess.TimeoutExpired:
                server.kill()
                _, stderr = server.communicate()
            if stderr:
                print(stderr, file=sys.stderr)
    print("ok: transcript, tool card, thinking, composer and native completion")
    return 0


if __name__ == "__main__":
    sys.exit(main())
