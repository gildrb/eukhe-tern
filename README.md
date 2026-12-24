# eukhe-tern

A Tern Surface Protocol native chat frontend for [Eukhe](https://github.com/gildrb/eukhe), written in Rust.

Eukhe runs as a backend over `eukhe --mode rpc` (stdio JSONL); eukhe-tern renders the transcript, tool cards, composer, context bar and pickers as native Tern nodes (`message`, `tool`, `md`, `editor`, `status`, `overlay`). Inside Tern, `eukhe` hands interactive sessions to `eukhe-tern` automatically; when Tern does not answer the Surface Protocol handshake, it falls back to Eukhe's terminal UI. Run directly outside Tern, it prints a diagnostic and exits.

## Install

Install Eukhe first, then Tern, then eukhe-tern.

```sh
# 1. Eukhe (macOS Apple Silicon; Linux x64 and arm64)
curl -fsSL https://eukhe.com/install | sh

# 2. Tern (macOS and Linux)
curl -fsSL https://stencil.so/tern.sh | sh

# 3. eukhe-tern (needs Rust 1.85+)
cargo install --git https://github.com/gildrb/tern-eukhe --locked
```

From a checkout, run `cargo install --path . --locked` in the repository. `eukhe` must be on `PATH`, or set `EUKHE_BIN`; `EUKHE_TERN_BIN` overrides the frontend binary the `eukhe` handoff starts.

## Use

Inside a Tern pane:

```sh
eukhe                       # opens this frontend when the Eukhe build supports the handoff
eukhe-tern                  # new session
eukhe-tern --resume <id>    # resume a session
eukhe-tern --no-session     # in-memory session
```

Arguments are passed to `eukhe --mode rpc`. `TERN_TSP=0 eukhe` keeps Eukhe's terminal UI. Clicking the composer's directory chip opens Tern's directory picker and moves the session there; durable sessions reopen with the new working directory, while `--no-session` starts a fresh one.

<p align="center">
  <img src="docs/screenshots/light-quote.png" width="720" alt="Empty eukhe-tern session in light mode: a centered quote above the composer">
  <img src="docs/screenshots/dark-quote.png" width="720" alt="Empty eukhe-tern session in dark mode: the same quote in the Forge grays">
  <br><i>The empty session, light and dark.</i>
</p>

Type a prompt, use `/` for commands and `@` for workspace files. The surface follows Tern's light or dark appearance and takes every color from the active Tern theme.

<p align="center">
  <img src="docs/screenshots/light-chat.png" width="720" alt="eukhe-tern chat in light mode: the prompt, one Worked run with a thinking step and Bash tool, the reply and the composer">
  <img src="docs/screenshots/dark-chat.png" width="720" alt="eukhe-tern chat in dark mode: the same turn in the Forge grays">
  <br><i>A turn in chat: thinking, Bash tool, reply.</i>
</p>

## Keys

| Key | Action |
| --- | --- |
| `Enter` | Accept completion or picker row, or send |
| `Tab` | Accept the selected `/` or `@` suggestion; cycle provider scope in the model picker |
| `Alt+P` | Open the model picker |
| `Shift+Tab` | Cycle thinking effort |
| `Up` / `Down` | Move the picker or completion selection, else history |
| `Left` / `Right` | Cursor movement; step the thinking slider in the model picker |
| `Shift+Enter` / `Alt+Enter` / `Ctrl+J` | Newline |
| `Ctrl+C` | Abort the running turn, or quit when idle |
| `Ctrl+D` | Quit when the composer is empty |
| `Esc` | Close completion or overlay, else clear draft |
| `Home` / `End` | Cursor to line start / end |
| `Ctrl+U` / `Ctrl+W` | Delete before cursor / delete word |
| `Ctrl+Z` | Undo draft edits (native Tern undo) |

In the usage panel, `r` refreshes session stats.

## Slash commands

- `/model` — model picker anchored above the composer: scoped search, Ctx/Out/$·M columns and the thinking slider (`set_model`, `set_thinking_level`)
- `/usage` — session usage panel: cost, tokens, cache, context and session facts
- `/context` — context window panel: model, tokens, remaining, auto-compact and workspace
- `/new` — start a new session (`new_session`)
- `/compact` — compact the conversation (`compact`)
- `/clear` — clear the local transcript
- `/help` — command reference
- `/quit` — exit

Typing `/` opens a native Tern completion popup anchored at the composer caret, covering Eukhe's built-in slash commands plus the dynamic commands returned by `get_commands` (skills, templates and extensions). `@` opens the workspace file completion. Other slash text and normal prompts go to the Eukhe backend.

## Limits

- One session per frontend process; `/new` replaces the active session.
- Scheduled and heartbeat commands are not implemented; the in-process RPC backend has no scheduling plane.
- `/model` does not draw an intelligence or benchmark-speed chart: Eukhe's catalog has no benchmark scores. It lists context window, max output, token price and offered thinking levels; live output tok/s appears in the composer bar while generating.
- The full Eukhe TUI model hub (roles, scoped models, tiers) is not ported.
- `/help` lists the built-in command surface; some client-only commands still print help or are forwarded to the RPC backend.

## License

MIT. See [LICENSE](LICENSE).
