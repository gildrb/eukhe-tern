# eukhe-tern

A Tern Surface Protocol native chat frontend for [Eukhe](https://github.com/gildrb/eukhe), written in Rust.

Eukhe runs as a backend over `eukhe --mode rpc` (stdio JSONL); eukhe-tern renders the transcript, tool cards, composer, context bar and pickers as native Tern nodes (`message`, `tool`, `md`, `editor`, `status`, `overlay`). Outside Tern the program prints a clear diagnostic and exits, since there is no native surface to draw.

## Requirements

- Linux or macOS
- Rust 1.80+
- `eukhe` on `PATH` (or set `EUKHE_BIN`)
- A Tern pane for the native surface

## Build

```sh
cargo build --release
cargo install --path .
```

## Run

Inside a Tern pane:

```sh
eukhe-tern                 # new session
eukhe-tern --resume <id>   # resume a session
eukhe-tern --no-session    # in-memory session
```

Arguments are passed to `eukhe --mode rpc`.

## Keys

| Key | Action |
| --- | --- |
| `Enter` | Accept completion, or send |
| `Tab` | Accept the selected `/` or `@` suggestion |
| `Up` / `Down` | Move the completion selection, else history or model overlay |
| `Shift+Enter` / `Alt+Enter` / `Ctrl+J` | Newline |
| `Ctrl+C` | Abort the running turn, or quit when idle |
| `Ctrl+D` | Quit when the composer is empty |
| `Esc` | Close completion or overlay, else clear draft |
| `Left` / `Right`, `Home` / `End` | Cursor movement |
| `Ctrl+U` / `Ctrl+W` | Delete before cursor / delete word |
| `Ctrl+Z` | Undo draft edits (native Tern undo) |

## Slash commands

- `/model` — pick a model from the available catalog (`set_model`)
- `/context` — model, context window, tokens, cost and workspace
- `/new` — start a new session (`new_session`)
- `/compact` — compact the conversation (`compact`)
- `/clear` — clear the local transcript
- `/help` — command reference
- `/quit` — exit

Typing `/` opens a native Tern completion popup anchored at the composer caret,
covering Eukhe's built-in slash commands plus the dynamic commands returned by
`get_commands` (skills, templates and extensions). `@` opens the workspace file
completion. Other slash text and normal prompts go to the Eukhe backend.

## How it works

```
src/main.rs      Tern session loop and RPC backend lifecycle
src/rpc.rs       spawns `eukhe --mode rpc`, JSONL writer/reader, waker
src/protocol.rs  typed serde frames, messages, models, state and stats
src/model.rs     UI model: entries, tools, overlays, completions, App
src/editor.rs    pure Draft editor (codepoint cursor, native edits, undo)
src/autocomplete.rs slash command table, fuzzy matching, file search
src/app.rs       exhaustive frame folding, slash commands, key handling
src/view.rs      pure native Tern view tree
```

Tern events (`Input::Key`, `Input::Msg`, `Input::Event`) drive the same editor and
slash-command model that the TUI uses, while all layout and drawing are native
Tern nodes. The surface opens as `inline`, `chat: true`, `font: sans`, role
`eukhe.session`.

## Proof

`cargo test` runs `tests/tern_contract.rs`, which renders the view over a fake
Tern terminal and asserts the exact wire bytes: `chatPart` prompt/reply/working,
`composerPart` composer/bar, the editor id the overlay anchors to, and the
`omp.autocomplete`/`omp.select` completion list with `filter`/`selected`.

For rendered screenshots, run the headless Tern scenario (faux Eukhe backend,
no network):

```sh
STENCIL_FIXTURE_ROOT=<tern checkout>/app/tern \
  tern shot proof/eukhe-tern.txt --out /tmp/eukhe-tern-shots
```

It produces empty → prompt+reply → `/mo` completion → Tab-accepted shots with
their layout JSON; the completion frames render about 1400 elements, the same
order as Tern's own `omp-autocomplete` golden (1372).

## Limitations

- One session per frontend process; `/new` replaces the active session.
- Image clipboard paste and scheduled/heartbeat commands are not implemented;
  the in-process RPC backend has no scheduling plane.
- `/model` uses a native Tern list in an overlay; the full Eukhe TUI model hub
  (roles, scoped models, tiers) is not ported.
- `/help` lists the built-in command surface; some client-only commands still
  print help or are forwarded to the RPC backend.
