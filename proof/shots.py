#!/usr/bin/env python3
"""Screenshot and structural harness for eukhe-tern under headless Tern.

Launches `tern serve --control <sock> --out <out-dir>`, runs eukhe-tern over
the faux Eukhe RPC backend, drives it through distinct scenes, writes
`<out-dir>/<name>.png`, and asserts the rendered tree carries the expected
classes, text and ARIA roles. Exits non-zero when a scene is missing signals.

Usage: python3 proof/shots.py <out-dir> [tern-bin] [eukhe-tern-bin] [eukhe-bin]
"""

from __future__ import annotations

import json
import os
import shlex
import subprocess
import sys
import tempfile
import time
from pathlib import Path

OUT_DIR = Path(sys.argv[1]).resolve() if len(sys.argv) > 1 else None
TERN = sys.argv[2] if len(sys.argv) > 2 else "tern"
BIN = sys.argv[3] if len(sys.argv) > 3 else "~/.local/bin/eukhe-tern"
EUKHE = sys.argv[4] if len(sys.argv) > 4 else "~/repos/github.com/gildrb/eukhe/target/debug/eukhe"
REPO_ROOT = Path(__file__).resolve().parent.parent
APPEARANCE = os.environ.get("EUKHE_SHOTS_APPEARANCE")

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
            {"content": [{"type": "text", "text": "Done."}]},
            {
                "content": [
                    {"type": "text", "text": "Trying a failing command."},
                    {
                        "type": "toolCall",
                        "name": "bash",
                        "arguments": {"script": "echo bash-error-output; exit 7"},
                    },
                ],
                "stopReason": "toolUse",
            },
            {"content": [{"type": "text", "text": "Recovered after exit 7."}]},
            {
                "content": [
                    {"type": "text", "text": "Trying a second failing command."},
                    {
                        "type": "toolCall",
                        "name": "bash",
                        "arguments": {"script": "echo second-error-output; exit 4"},
                    },
                ],
                "stopReason": "toolUse",
            },
            {"content": [{"type": "text", "text": "Recovered after exit 4."}]},
            {
                "content": [
                    {"type": "text", "text": "Reading Cargo.toml."},
                    {
                        "type": "toolCall",
                        "name": "read",
                        "arguments": {"path": "Cargo.toml"},
                    },
                ],
                "stopReason": "toolUse",
            },
            {"content": [{"type": "text", "text": "Read done."}]},
            {
                "content": [
                    {"type": "text", "text": "Searching Cargo.toml."},
                    {
                        "type": "toolCall",
                        "name": "grep",
                        "arguments": {"pattern": "tern", "path": "Cargo.toml"},
                    },
                ],
                "stopReason": "toolUse",
            },
            {"content": [{"type": "text", "text": "Search done."}]},
            {
                "content": [
                    {"type": "text", "text": "Attempting an edit."},
                    {
                        "type": "toolCall",
                        "name": "edit",
                        "arguments": {"input": "nope"},
                    },
                ],
                "stopReason": "toolUse",
            },
            {"content": [{"type": "text", "text": "Edit attempted."}]},
        ]
    }
)


def wait_socket(path: Path, server: subprocess.Popen, deadline: float) -> None:
    while time.monotonic() < deadline:
        if path.exists():
            return
        if server.poll() is not None:
            raise RuntimeError("tern serve exited before opening its control socket")
        time.sleep(0.05)
    raise RuntimeError("tern serve did not open its control socket")


def ctl(endpoint: Path, *command: str) -> dict:
    result = subprocess.run(
        [TERN, "ctl", "--control", str(endpoint), *command],
        check=True,
        capture_output=True,
        text=True,
        timeout=20,
    )
    reply = json.loads(result.stdout)
    if not reply.get("ok"):
        raise RuntimeError(f"ctl {' '.join(command)} failed: {reply.get('error')}")
    return reply


def flatten(nodes: list[dict]) -> list[dict]:
    for node in nodes:
        yield node
        yield from flatten(node.get("children", []))


def inspect_tree(tree: dict) -> tuple[set[str], str, list[dict]]:
    nodes = list(flatten(tree.get("tree", [])))
    classes = {part for node in nodes for part in node.get("class", "").split()}
    text = " ".join(node.get("text", "") for node in nodes if node.get("text"))
    return classes, text, nodes


def wait_for(endpoint: Path, description: str, predicate, timeout: float = 25.0):
    deadline = time.monotonic() + timeout
    last_text = ""
    while time.monotonic() < deadline:
        classes, text, nodes = inspect_tree(ctl(endpoint, "tree"))
        last_text = text
        if predicate(classes, text, nodes):
            return classes, text, nodes
        time.sleep(0.15)
    raise AssertionError(f"timed out waiting for {description}; text tail: {last_text[-300:]!r}")


def wait_reply(endpoint: Path, needle: str):
    return wait_for(
        endpoint,
        f"reply {needle!r} with a settled fold",
        lambda classes, text, _nodes: (
            needle in text and "sf-work-line" in classes and "sf-closing" not in classes
        ),
    )


def focus_editor(endpoint: Path) -> None:
    _, _, nodes = inspect_tree(ctl(endpoint, "tree"))
    editors = [node for node in nodes if node.get("role") == "textbox"]
    if not editors:
        raise AssertionError("composer textbox is not in the rendered tree")
    x, y, w, h = editors[-1]["rect"]
    ctl(endpoint, "click", str(int(x + w / 2)), str(int(y + h / 2)))
    time.sleep(0.15)


def prompt(endpoint: Path, text: str) -> None:
    focus_editor(endpoint)
    ctl(endpoint, "type", json.dumps(text))
    ctl(endpoint, "key", "Enter")


def expand_last_work_line(endpoint: Path) -> None:
    _, _, before = inspect_tree(ctl(endpoint, "tree"))
    tools_before = sum("sf-tool" in node.get("class", "").split() for node in before)
    lines = [node for node in before if "sf-work-line" in node.get("class", "").split()]
    if not lines:
        raise AssertionError("no folded work line to expand")
    x, y, w, h = lines[-1]["rect"]
    ctl(endpoint, "click", str(int(x + w / 2)), str(int(y + h / 2)))
    wait_for(
        endpoint,
        "expanded tool card",
        lambda _classes, _text, nodes: (
            sum("sf-tool" in node.get("class", "").split() for node in nodes) > tools_before
        ),
    )
    # Let Tern's body transition finish; an early shot paints overlapping text.
    time.sleep(0.7)


def shot(endpoint: Path, out_dir: Path, name: str) -> Path:
    reply = ctl(endpoint, "shot", name)
    png = Path(reply["png"])
    if not png.is_file() or png.stat().st_size == 0:
        raise AssertionError(f"shot {name!r} did not write a PNG: {png}")
    target = out_dir / f"{name}.png"
    if png.resolve() != target.resolve():
        target.parent.mkdir(parents=True, exist_ok=True)
        png.replace(target)
    return target


def check_scene(
    endpoint: Path,
    out_dir: Path,
    name: str,
    *,
    classes: tuple[str, ...] = (),
    texts: tuple[str, ...] = (),
    roles: tuple[str, ...] = (),
) -> None:
    path = shot(endpoint, out_dir, name)
    tree = ctl(endpoint, "tree")
    seen_classes, text, nodes = inspect_tree(tree)
    seen_roles = {node.get("role") for node in nodes if node.get("role")}
    missing = (
        [f"class {item}" for item in classes if item not in seen_classes]
        + [f"text {item!r}" for item in texts if item not in text]
        + [f"role {item}" for item in roles if item not in seen_roles]
    )
    if missing:
        raise AssertionError(f"{name}: rendered tree missing {', '.join(missing)}")
    print(f"ok: {name} -> {path}")


def run_scenes(endpoint: Path, out_dir: Path) -> None:
    # Empty welcome.
    wait_for(
        endpoint,
        "welcome",
        lambda _classes, text, _nodes: "Faux Model" in text and "eukhe-tern" in text,
    )
    time.sleep(0.2)
    check_scene(
        endpoint,
        out_dir,
        "welcome",
        classes=("sf-main", "sf-editor"),
        texts=(
            "eukhe-tern",
            "Ask Eukhe, use / or @",
            "One is ten thousand, if he is the best.",
        ),
        roles=("textbox",),
    )

    # Thinking, reply, completed bash card and follow-up reply.
    prompt(endpoint, "hello")
    wait_reply(endpoint, "Done.")
    time.sleep(0.2)
    check_scene(
        endpoint,
        out_dir,
        "conversation",
        classes=(
            "sf-md",
            "sf-work-head",
            "sf-work-line",
            "sf-work-text",
            "sf-work-cmd",
            "sf-section",
            "sf-step",
            "sf-editor",
        ),
        texts=(
            "hello",
            "checking the tool output",
            "Hello from Eukhe in a Tern native surface.",
            "Bash",
            "tool-ran-marker",
            "Done.",
            "Worked",
        ),
        roles=("button", "textbox"),
    )

    # Non-zero bash exits: two error turns, second card expanded.
    prompt(endpoint, "fail first")
    wait_reply(endpoint, "Recovered after exit 7.")
    prompt(endpoint, "fail second")
    wait_reply(endpoint, "Recovered after exit 4.")
    expand_last_work_line(endpoint)
    wait_for(
        endpoint,
        "bash error card body",
        lambda classes, _text, _nodes: "sf-ansi" in classes and "sf-code" in classes,
    )
    time.sleep(0.2)
    check_scene(
        endpoint,
        out_dir,
        "bash_error",
        classes=("sf-work-line", "sf-tool", "sf-ansi", "sf-code", "sf-editor"),
        texts=(
            "Trying a failing command.",
            "exit 7",
            "Recovered after exit 7.",
            "Trying a second failing command.",
            "exit 4",
            "Recovered after exit 4.",
            "Bash",
        ),
        roles=("button", "textbox"),
    )

    # Read card.
    prompt(endpoint, "read")
    wait_reply(endpoint, "Read done.")
    expand_last_work_line(endpoint)
    wait_for(
        endpoint,
        "read card body",
        lambda _classes, text, _nodes: "tern-sdk" in text,
    )
    time.sleep(0.2)
    check_scene(
        endpoint,
        out_dir,
        "read_card",
        classes=("sf-work-line", "sf-tool", "sf-code", "sf-editor"),
        texts=("Reading Cargo.toml.", "Read", "Cargo.toml", "Read done."),
        roles=("textbox",),
    )

    # Search (grep) card.
    prompt(endpoint, "search")
    wait_reply(endpoint, "Search done.")
    expand_last_work_line(endpoint)
    wait_for(
        endpoint,
        "search card body",
        lambda classes, text, _nodes: "sf-tool" in classes and "tern-sdk" in text,
    )
    time.sleep(0.2)
    check_scene(
        endpoint,
        out_dir,
        "search_card",
        classes=("sf-work-line", "sf-tool", "sf-editor"),
        texts=("Searching Cargo.toml.", "Grep", "tern", "Cargo.toml", "tern-sdk", "Search done."),
        roles=("textbox",),
    )

    # Edit card (invalid hashline input: shows the error card without editing).
    prompt(endpoint, "edit")
    wait_reply(endpoint, "Edit attempted.")
    expand_last_work_line(endpoint)
    wait_for(
        endpoint,
        "edit error card",
        lambda classes, _text, _nodes: "st-error" in classes,
    )
    time.sleep(0.2)
    check_scene(
        endpoint,
        out_dir,
        "edit_card",
        classes=("sf-work-line", "sf-tool", "sf-ansi", "st-error", "sf-editor"),
        texts=("Attempting an edit.", "Edit", "Edit attempted."),
        roles=("textbox",),
    )

    print("skip: todo card (eukhe faux backend reports 'Tool todo is not available')")

    # Slash completion overlay.
    focus_editor(endpoint)
    ctl(endpoint, "type", '"/mo"')
    wait_for(
        endpoint,
        "slash completion overlay",
        lambda classes, text, _nodes: (
            "sf-overlay" in classes and "sf-list" in classes and "model" in text
        ),
    )
    time.sleep(0.2)
    check_scene(
        endpoint,
        out_dir,
        "slash_completion",
        classes=("sf-overlay", "sf-list", "sf-item", "sf-editor"),
        texts=("model",),
        roles=("listbox", "textbox"),
    )


def main() -> int:
    if OUT_DIR is None:
        print("usage: proof/shots.py <out-dir> [tern-bin] [eukhe-tern-bin] [eukhe-bin]", file=sys.stderr)
        return 2
    tern_bin = TERN
    bin_path = str(Path(os.path.expanduser(BIN)).resolve())
    eukhe_path = str(Path(os.path.expanduser(EUKHE)).resolve())
    if not Path(bin_path).is_file():
        print(f"eukhe-tern binary not found: {bin_path}", file=sys.stderr)
        return 2
    if not Path(eukhe_path).is_file():
        print(f"eukhe binary not found: {eukhe_path}", file=sys.stderr)
        return 2
    OUT_DIR.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="eukhe-tern-shots-") as scratch:
        root = Path(scratch)
        endpoint = root / "tern.sock"
        log_path = root / "tern-serve.log"
        with log_path.open("w") as log_file:
            server = subprocess.Popen(
                [tern_bin, "serve", "--control", str(endpoint), "--out", str(OUT_DIR)],
                stdout=subprocess.DEVNULL,
                stderr=log_file,
                text=True,
                cwd=REPO_ROOT,
            )
            failed = False
            try:
                wait_socket(endpoint, server, time.monotonic() + 20)
                ctl(endpoint, "ready")
                if APPEARANCE:
                    ctl(endpoint, "appearance", APPEARANCE)
                launch = (
                    f"env EUKHE_BIN={shlex.quote(eukhe_path)} "
                    f"EUKHE_FAUX_SCRIPT={shlex.quote(FAUX)} "
                    f"{shlex.quote(bin_path)} --no-session"
                )
                ctl(endpoint, "run", json.dumps(launch))
                run_scenes(endpoint, OUT_DIR)
            except (AssertionError, RuntimeError, subprocess.SubprocessError) as error:
                print(f"FAIL: {error}")
                failed = True
            finally:
                try:
                    if server.poll() is None:
                        ctl(endpoint, "quit")
                except Exception:
                    pass
                if server.poll() is None:
                    server.terminate()
                try:
                    server.wait(timeout=5)
                except subprocess.TimeoutExpired:
                    server.kill()
                    server.wait()
            if failed:
                log_file.flush()
                log_text = log_path.read_text(errors="replace")
                if log_text:
                    print(log_text, file=sys.stderr)
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
