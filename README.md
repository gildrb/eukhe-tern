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
| `Enter` | Send |
| `Shift+Enter` / `Alt+Enter` / `Ctrl+J` | Newline |
| `Ctrl+C` | Abort the running turn, or quit when idle |
| `Ctrl+D` | Quit when the composer is empty |
| `Esc` | Close overlay / clear draft |
| `Up` / `Down` | History, or model selection in the model overlay |
| `Left` / `Right`, `Home` / `End` | Cursor movement |
| `Ctrl+U` / `Ctrl+W` | Delete before cursor / delete word |

## Slash commands

- `/model` — pick a model from the available catalog (`set_model`)
- `/context` — model, context window, tokens, cost and workspace
- `/new` — start a new session (`new_session`)
- `/compact` — compact the conversation (`compact`)
- `/clear` — clear the local transcript
- `/help` — command reference
- `/quit` — exit

Other slash text and normal prompts go to the Eukhe backend.

## How it works

```
src/main.rs      Tern session loop and RPC backend lifecycle
src/rpc.rs       spawns `eukhe --mode rpc`, JSONL writer/reader, waker
src/protocol.rs  typed serde frames, messages, models, state and stats
src/model.rs     UI model: entries, tools, overlays, App
src/editor.rs    pure Draft editor (codepoint cursor and edits)
src/app.rs       exhaustive frame folding, slash commands, key handling
src/view.rs      pure native Tern view tree
```

Tern events (`Input::Key`, `Input::Msg`, `Input::Event`) drive the same editor and
slash-command model that the TUI uses, while all layout and drawing are native
Tern nodes. The surface opens as `inline`, `chat: true`, `font: sans`, role
`eukhe.session`.

## Limitations

- One session per frontend process; `/new` replaces the active session.
- Image clipboard paste and scheduled/heartbeat commands are not implemented;
  the in-process RPC backend has no scheduling plane.
- `/model` uses a native button list; the full Eukhe TUI model hub (roles,
  scoped models, tiers) is not ported.
