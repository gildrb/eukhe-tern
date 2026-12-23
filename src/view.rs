use tern_sdk::ui::{
    self, Gap, IconAction, MessageSide, MessageVariant, Node, OverlaySize, Reveal, RuleVariant,
    Side, Status, TargetKind, Tone, ToolPreview, View,
};

use crate::model::{App, Block, Entry, ModelChoice, Msg, Overlay, Tool, ToolStatus};

pub fn build_view(app: &App) -> View<Msg> {
    let main = if app.entries.is_empty() && !app.streaming {
        welcome(app)
    } else {
        ui::col()
            .gap(Gap::Lg)
            .children(app.entries.iter().map(entry_node))
            .into()
    };
    let mut view = View::new().main(main).dock(dock(app));
    if let Some(overlay) = app.overlay.as_ref() {
        view = view.layer(overlay_node(app, overlay));
    }
    view
}

fn welcome(app: &App) -> Node<Msg> {
    let mut card = ui::card()
        .key("welcome")
        .prop("chatPart", "welcome")
        .child(ui::text("Eukhe").tone(Tone::Accent))
        .child(ui::text(format!("{} · {}", app.model, app.cwd)).tone(Tone::Muted))
        .child(ui::text("Ask anything. Type / for commands, @ for files.").tone(Tone::Muted));
    if let Some(name) = app.session_name.as_deref().filter(|name| !name.is_empty()) {
        card = card.child(ui::text(name).tone(Tone::Muted));
    }
    card.into()
}

fn entry_node(entry: &Entry) -> Node<Msg> {
    match entry {
        Entry::User(text) => user_node(text),
        Entry::Assistant {
            blocks,
            streaming,
            error,
            aborted,
        } => assistant_node(blocks, *streaming, error.as_deref(), *aborted),
        Entry::Tool(tool) => tool_node(tool),
        Entry::Notice(text) => note_node(text, Tone::Muted),
    }
}

fn user_node(text: &str) -> Node<Msg> {
    ui::message()
        .side(MessageSide::End)
        .variant(MessageVariant::Auto)
        .prop("chatPart", "prompt")
        .child(ui::md(text.to_string()))
        .into()
}

fn assistant_node(
    blocks: &[Block],
    streaming: bool,
    error: Option<&str>,
    aborted: bool,
) -> Node<Msg> {
    let thinking: Vec<Node<Msg>> = blocks
        .iter()
        .filter_map(|block| match block {
            Block::Thinking(text) if !text.trim().is_empty() => Some(
                ui::section()
                    .head("Thinking")
                    .collapsible(true)
                    .collapsed(!streaming)
                    .prop("chatPart", "thought")
                    .prop("live", streaming)
                    .child(ui::md(text.clone()))
                    .into(),
            ),
            _ => None,
        })
        .collect();
    let body: Vec<Node<Msg>> = blocks
        .iter()
        .filter_map(|block| match block {
            Block::Text(text) if !text.trim().is_empty() => {
                Some(ui::md(text.clone()).stream(streaming).into())
            }
            _ => None,
        })
        .collect();
    let mut children = thinking;
    children.extend(body);
    if let Some(error) = error {
        children.push(ui::text(error.to_string()).tone(Tone::Error).into());
    }
    if children.is_empty() {
        children.push(
            ui::text(if streaming { "…" } else { "(empty reply)" })
                .tone(Tone::Muted)
                .into(),
        );
    }
    let message = ui::message()
        .side(MessageSide::Start)
        .author("Eukhe")
        .variant(MessageVariant::Auto)
        .prop("chatPart", "reply")
        .prop("interrupted", aborted)
        .prop("reveal", Reveal::Always);
    let message = if streaming {
        message.pending(true).status("Streaming...")
    } else {
        message.actions(vec![IconAction::new("copy")])
    };
    message.children(children).into()
}

fn tool_identity(tool: &Tool) -> (String, String, TargetKind) {
    match tool.name.as_str() {
        "bash" => ("Bash".into(), tool.args.clone(), TargetKind::Command),
        "read" => ("Read".into(), tool.args.clone(), TargetKind::Path),
        "write" => ("Write".into(), tool.args.clone(), TargetKind::Path),
        "edit" => ("Edit".into(), tool.args.clone(), TargetKind::Path),
        "grep" | "search" => ("Search".into(), tool.args.clone(), TargetKind::Pattern),
        other => (other.to_string(), tool.args.clone(), TargetKind::Text),
    }
}

fn tool_node(tool: &Tool) -> Node<Msg> {
    let (title, target, kind) = tool_identity(tool);
    let status = match tool.status {
        ToolStatus::Running => Status::Running,
        ToolStatus::Done => Status::Done,
        ToolStatus::Error => Status::Error,
    };
    let mut node = ui::tool(tool.name.clone())
        .title(title)
        .target(target)
        .target_kind(kind)
        .status(status)
        .collapsible(true)
        .collapsed(true)
        .preview(ToolPreview::Tail(6));
    if !tool.output.is_empty() {
        node = node.child(ui::ansi(tool.output.clone()));
    }
    node.into()
}

fn note_node(text: &str, tone: Tone) -> Node<Msg> {
    ui::rule()
        .variant(RuleVariant::Note)
        .label(text.to_string())
        .tone(tone)
        .prop("chatPart", "notice")
        .into()
}

fn dock(app: &App) -> Node<Msg> {
    let mut rows: Vec<Node<Msg>> = Vec::new();
    if app.streaming {
        rows.push(
            ui::row()
                .key("working")
                .gap(Gap::Sm)
                .prop("chatPart", "working")
                .child(ui::spinner().style(ui::SpinnerStyle::Starburst))
                .child(ui::text(if app.queued == 0 {
                    "Working...".to_string()
                } else {
                    format!("Working... ({} queued)", app.queued)
                }))
                .into(),
        );
    }
    rows.push(
        ui::editor()
            .key("ed")
            .text(app.draft.text().to_string())
            .cursor(app.draft.cursor_utf16())
            .placeholder("Message Eukhe (Enter sends, Shift+Enter newline)")
            .sendable(true)
            .max_lines(8u32)
            .on_send(|_| Msg::Send)
            .on_focus(Msg::Focus)
            .into(),
    );
    rows.push(status_bar(app));
    ui::col()
        .key("composer")
        .gap(Gap::Sm)
        .prop("composerPart", "composer")
        .children(rows)
        .into()
}

fn status_bar(app: &App) -> Node<Msg> {
    let mut bar = ui::status().key("bar").child(ui::seg(app.model.clone()));
    if !app.provider.is_empty() {
        bar = bar.child(ui::seg(app.provider.clone()).tone(Tone::Muted));
    }
    if !app.thinking.is_empty() {
        bar = bar.child(ui::seg(format!("thinking {}", app.thinking)).tone(Tone::Muted));
    }
    if let Some(name) = app.session_name.as_deref().filter(|name| !name.is_empty()) {
        bar = bar.child(ui::seg(name.to_string()).tone(Tone::Muted));
    }
    bar = bar.child(
        ui::seg(short_path(&app.cwd))
            .side(Side::Right)
            .tone(Tone::Muted),
    );
    if app.context_window > 0 {
        bar = bar.child(
            ui::seg(format!(
                "{} / {} ({:.0}%)",
                compact_count(app.context_tokens),
                compact_count(app.context_window),
                app.context_percent()
            ))
            .side(Side::Right)
            .tone(context_tone(app.context_percent())),
        );
    }
    if app.cost > 0.0 {
        bar = bar.child(
            ui::seg(format!("${:.2}", app.cost))
                .side(Side::Right)
                .tone(Tone::Muted),
        );
    }
    bar.into()
}

fn context_tone(percent: f64) -> Tone {
    match percent {
        p if p >= 90.0 => Tone::Error,
        p if p >= 75.0 => Tone::Warning,
        _ => Tone::Muted,
    }
}

fn compact_count(value: u64) -> String {
    match value {
        0..=999 => value.to_string(),
        1_000..=999_999 => format!("{:.1}K", value as f64 / 1_000.0),
        _ => format!("{:.1}M", value as f64 / 1_000_000.0),
    }
}

fn short_path(path: &str) -> String {
    match std::env::var("HOME") {
        Ok(home) if !home.is_empty() => path
            .strip_prefix(&home)
            .map_or_else(|| path.to_string(), |rest| format!("~{rest}")),
        _ => path.to_string(),
    }
}

fn overlay_node(app: &App, overlay: &Overlay) -> Node<Msg> {
    let (title, child): (&str, Node<Msg>) = match overlay {
        Overlay::Model { models, selected } => {
            ("Select model", model_overlay(app, models, *selected))
        }
        Overlay::Context => ("Context", context_overlay(app)),
        Overlay::Help => ("Commands", help_overlay()),
    };
    ui::overlay()
        .key("panel")
        .head(title)
        .size(OverlaySize::Lg)
        .prop("modal", true)
        .child(child)
        .into()
}

fn model_overlay(app: &App, models: &[ModelChoice], selected: usize) -> Node<Msg> {
    let rows: Vec<Node<Msg>> = if models.is_empty() {
        vec![ui::text("Loading models...").tone(Tone::Muted).into()]
    } else {
        models
            .iter()
            .enumerate()
            .map(|(index, choice)| {
                let label = if choice.provider == app.provider && choice.id == app.model {
                    format!("{} (current)", choice.name)
                } else {
                    choice.name.clone()
                };
                let variant = if index == selected {
                    "primary"
                } else {
                    "quiet"
                };
                ui::button(label)
                    .variant(variant)
                    .on_click(Msg::PickModel(index))
                    .into()
            })
            .collect()
    };
    ui::col()
        .gap(Gap::Xs)
        .child(
            ui::text(format!(
                "{} · {} selected · ↑/↓ then Enter",
                app.model, selected
            ))
            .tone(Tone::Muted),
        )
        .children(rows)
        .into()
}

fn context_overlay(app: &App) -> Node<Msg> {
    let rows: Vec<Node<Msg>> = vec![
        kv("Model", &app.model),
        kv("Provider", &app.provider),
        kv("Thinking", &app.thinking),
        kv(
            "Session",
            &app.session_name
                .clone()
                .unwrap_or_else(|| app.session_id.clone()),
        ),
        kv(
            "Context",
            &format!(
                "{} / {} ({:.0}%)",
                app.context_tokens,
                app.context_window,
                app.context_percent()
            ),
        ),
        kv(
            "Tokens",
            &format!("input {} · output {}", app.input_tokens, app.output_tokens),
        ),
        kv("Cost", &format!("${:.2}", app.cost)),
        kv("Workspace", &app.cwd),
    ];
    ui::col().gap(Gap::Xs).children(rows).into()
}

fn kv(label: &str, value: &str) -> Node<Msg> {
    ui::row()
        .gap(Gap::Xs)
        .child(ui::text(format!("{label:>10}")).tone(Tone::Muted))
        .child(ui::text(value.to_string()))
        .into()
}

fn help_overlay() -> Node<Msg> {
    let lines = [
        "/model     pick a model",
        "/context   show context usage",
        "/new       start a new session",
        "/compact   compact the conversation",
        "/clear     clear the local transcript",
        "/help      this help",
        "/quit      exit eukhe-tern",
        "",
        "Keys: Enter send · Shift+Enter newline · Ctrl+C abort · Ctrl+D quit",
    ];
    ui::col()
        .gap(Gap::Xs)
        .children(
            lines
                .iter()
                .map(|line| -> Node<Msg> { ui::text((*line).to_string()).into() }),
        )
        .into()
}
