use serde_json::json;
use tern_sdk::ui::{
    self, Align, Anchor, Gap, MeterStyle, Node, OverlaySize, RuleVariant, SpinnerStyle, Status,
    TargetKind, Tone, ToolPreview, View,
};

use crate::autocomplete::{CompletionKind, COMMANDS};
use crate::model::{App, Block, Entry, ModelChoice, Msg, Overlay, Tool, ToolStatus};

pub const EDITOR_ID: &str = "dock.composer.editor.line.input";

pub fn build_view(app: &App) -> View<Msg> {
    let main: Vec<Node<Msg>> = if app.entries.is_empty() && !app.streaming {
        vec![welcome(app)]
    } else {
        transcript_nodes(app)
    };
    let dock: Vec<Node<Msg>> = dock_nodes(app);
    let layer: Option<Node<Msg>> = completion_overlay(app).or_else(|| {
        app.overlay
            .as_ref()
            .map(|overlay| overlay_node(app, overlay))
    });
    let mut view = View::new().main(main).dock(dock);
    if let Some(layer) = layer {
        view = view.layer(vec![layer]);
    }
    view
}

fn welcome(app: &App) -> Node<Msg> {
    let mark = ui::col()
        .key("mark")
        .role("omp.welcome.mark")
        .child(
            ui::text("Eukhe")
                .key("wordmark")
                .role("omp.welcome.wordmark")
                .tone(Tone::Accent)
                .prop("wrap", "none"),
        )
        .child(
            ui::text(format!("v{}", env!("CARGO_PKG_VERSION")))
                .key("version")
                .role("omp.welcome.version")
                .tone(Tone::Muted)
                .prop("wrap", "none"),
        );
    let lockup = ui::row()
        .key("lockup")
        .role("omp.welcome.lockup")
        .gap(Gap::Md)
        .align(Align::Center)
        .child(
            ui::icon("sparkle")
                .key("logo")
                .role("omp.welcome.logo")
                .tone(Tone::Accent),
        )
        .child(mark);
    ui::card()
        .key("welcome")
        .role("omp.welcome")
        .prop("chatPart", "welcome")
        .child(lockup)
        .child(
            ui::row()
                .key("tip")
                .role("omp.welcome.tip")
                .gap(Gap::Sm)
                .align(Align::Start)
                .child(
                    ui::icon("lightbulb")
                        .key("icon")
                        .role("omp.welcome.tip-icon"),
                )
                .child(
                    ui::text(format!("{} · Type / for commands · @ for files", app.model))
                        .key("text")
                        .role("omp.welcome.tip-text")
                        .prop("wrap", "word"),
                ),
        )
        .into()
}

enum Group {
    Reply {
        nodes: Vec<Node<Msg>>,
        aborted: bool,
    },
    Single(Node<Msg>),
}

fn transcript_nodes(app: &App) -> Vec<Node<Msg>> {
    let mut groups: Vec<Group> = Vec::new();
    for entry in &app.entries {
        match entry {
            Entry::User(text) => groups.push(Group::Single(user_node(text))),
            Entry::Notice(text) => groups.push(Group::Single(note_node(text, Tone::Muted))),
            Entry::Assistant {
                blocks,
                streaming,
                error,
                aborted,
            } => groups.push(Group::Reply {
                nodes: assistant_nodes(blocks, *streaming, error.as_deref()),
                aborted: *aborted,
            }),
            Entry::Tool(tool) => {
                let tool = tool_node(tool);
                match groups.last_mut() {
                    Some(Group::Reply { nodes, .. }) => nodes.push(tool),
                    _ => groups.push(Group::Reply {
                        nodes: vec![tool],
                        aborted: false,
                    }),
                }
            }
        }
    }
    groups
        .into_iter()
        .enumerate()
        .map(|(index, group)| match group {
            Group::Reply { nodes, aborted } => ui::col()
                .key(format!("reply-{index}"))
                .prop("chatPart", "reply")
                .prop("interrupted", aborted)
                .children(nodes)
                .into(),
            Group::Single(node) => node,
        })
        .collect()
}

fn user_node(text: &str) -> Node<Msg> {
    ui::card()
        .tone(Tone::User)
        .prop("chatPart", "prompt")
        .child(ui::md(text.to_string()))
        .into()
}

fn assistant_nodes(blocks: &[Block], streaming: bool, error: Option<&str>) -> Vec<Node<Msg>> {
    let mut nodes: Vec<Node<Msg>> = blocks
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
            Block::Text(text) if !text.trim().is_empty() => {
                Some(ui::md(text.clone()).stream(streaming).into())
            }
            _ => None,
        })
        .collect();
    if let Some(error) = error {
        nodes.push(ui::text(error.to_string()).tone(Tone::Error).into());
    }
    if nodes.is_empty() {
        nodes.push(
            ui::text(if streaming { "…" } else { "(empty reply)" })
                .tone(Tone::Muted)
                .into(),
        );
    }
    nodes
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
        .role(format!("omp.tool.{}", tool.name))
        .title(title)
        .target(target)
        .target_kind(kind)
        .status(status)
        .prop("frame", "card")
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
        .prop("chatPart", "note")
        .into()
}

fn dock_nodes(app: &App) -> Vec<Node<Msg>> {
    let mut rows: Vec<Node<Msg>> = Vec::new();
    if app.streaming {
        rows.push(
            ui::row()
                .key("working")
                .role("omp.working")
                .gap(Gap::Sm)
                .align(Align::Center)
                .prop("chatPart", "working")
                .child(
                    ui::spinner()
                        .key("spinner")
                        .style(SpinnerStyle::Starburst)
                        .tone(Tone::Accent),
                )
                .child(ui::text("·").key("sep").tone(Tone::Muted))
                .child(
                    ui::shimmer(if app.queued == 0 {
                        "Working…".to_string()
                    } else {
                        format!("Working… ({} queued)", app.queued)
                    })
                    .key("label")
                    .role("omp.working.label"),
                )
                .into(),
        );
    }
    if let Some(note) = app.note.as_deref().filter(|note| !note.is_empty()) {
        rows.push(
            ui::text(note.to_string())
                .key("note")
                .tone(Tone::Muted)
                .prop("chatPart", "notice")
                .into(),
        );
    }
    rows.push(ui::col().key("composer").child(composer_column(app)).into());
    rows
}

fn composer_column(app: &App) -> Node<Msg> {
    let mut column = ui::col()
        .key("editor")
        .role("omp.editor")
        .prop("composerPart", "composer")
        .prop("markdown", true)
        .prop("foldUnfocused", true);
    if app.context_window > 0 {
        let share = app.context_percent() / 100.0;
        column = column.child(
            ui::meter()
                .key("context")
                .role("omp.composer.context")
                .style(MeterStyle::Bar)
                .value(share.clamp(0.0, 1.0))
                .label(format!("{:.0}%", app.context_percent()))
                .total(compact_count(app.context_window))
                .prop("thresholds", json!({"warn": 0.6, "bad": 0.85}))
                .title(format!(
                    "Context {:.0}% used\n{} of {} tokens",
                    app.context_percent(),
                    compact_count(app.context_tokens),
                    compact_count(app.context_window)
                )),
        );
    }
    column = column.child(
        ui::row()
            .key("chips")
            .role("omp.composer.chips")
            .prop("composerPart", "attachments")
            .hidden(true),
    );
    column = column.child(
        ui::row()
            .key("line")
            .role("omp.composer.line")
            .prop("composerPart", "fold-row")
            .align(Align::Start)
            .gap(Gap::Sm)
            .child(
                ui::editor()
                    .key("input")
                    .text(app.draft.text().to_string())
                    .cursor(app.draft.cursor_utf16())
                    .placeholder("Ask Eukhe — / commands · @ files")
                    .sendable(true)
                    .max_lines(18u32)
                    .grow(1.0)
                    .on_focus(Msg::Focus),
            ),
    );
    column.child(composer_bar(app)).into()
}

fn model_chip(app: &App) -> Node<Msg> {
    let lead: Node<Msg> = if app.thinking.is_empty() || app.thinking == "off" {
        ui::icon("model").key("icon").into()
    } else {
        ui::effort(app.thinking.clone())
            .key("effort")
            .role("omp.composer.model.effort")
            .title(format!("Thinking effort: {}", app.thinking))
            .on_click(Msg::OpenModel)
            .into()
    };
    ui::row()
        .key("model")
        .role("omp.composer.model")
        .prop("composerPart", "model")
        .align(Align::Center)
        .gap(Gap::Xs)
        .title("Switch model")
        .on_click(Msg::OpenModel)
        .child(lead)
        .child(ui::text(app.model.clone()).key("name").prop("wrap", "none"))
        .child(ui::icon("chev").key("chev"))
        .into()
}

fn composer_bar(app: &App) -> Node<Msg> {
    let mut bar = ui::row()
        .key("bar")
        .role("omp.composer.bar")
        .prop("composerPart", "bar")
        .align(Align::Center)
        .gap(Gap::Sm)
        .prop("responsive", true)
        .child(model_chip(app));
    let mut extras = ui::status()
        .key("extras")
        .role("omp.composer.extras")
        .prop("composerPart", "extras")
        .grow(1.0)
        .transparent(true);
    if let Some(name) = app.session_name.as_deref().filter(|name| !name.is_empty()) {
        extras = extras.child(
            ui::seg(name.to_string())
                .key("session")
                .role("omp.composer.fact")
                .tone(Tone::Muted),
        );
    }
    bar = bar.child(extras);
    if app.cost > 0.0 {
        bar = bar.child(
            ui::text(format!("${:.2}", app.cost))
                .key("usage")
                .role("omp.composer.usage")
                .prop("composerPart", "usage")
                .title("Session cost")
                .prop("wrap", "none"),
        );
    }
    if app.streaming {
        bar = bar.child(
            ui::text("Stop")
                .key("stop")
                .role("omp.composer.stop")
                .title("Stop  Esc")
                .tone(Tone::Error)
                .on_click(Msg::Stop),
        );
    } else {
        bar = bar.child(
            ui::kbd(["enter"])
                .key("send")
                .role("omp.composer.send")
                .title("Send  ⏎")
                .on_click(Msg::Submit),
        );
    }
    bar.into()
}

fn compact_count(value: u64) -> String {
    match value {
        0..=999 => value.to_string(),
        1_000..=999_999 => format!("{:.1}K", value as f64 / 1_000.0),
        _ => format!("{:.1}M", value as f64 / 1_000_000.0),
    }
}

fn command_icon(name: &str) -> &'static str {
    match name {
        "model" | "models" | "scoped-models" => "model",
        "memory" | "context" => "brain",
        "new" | "clear" | "quit" => "x",
        "help" => "help",
        "compact" => "shrink",
        "session" | "sessions" | "export" => "document",
        "agents" | "tasks" | "workflows" => "users",
        "skills" | "extensions" | "templates" | "packages" => "puzzle",
        "mcp" => "server",
        "usage" | "cost" | "budget" => "gauge",
        "login" | "logout" | "accounts" => "user",
        _ => "sparkle",
    }
}

fn completion_overlay(app: &App) -> Option<Node<Msg>> {
    let completion = app.completion.as_ref()?;
    let items: Vec<Node<Msg>> = completion
        .items
        .iter()
        .enumerate()
        .map(|(index, item)| {
            let icon = match item.kind {
                CompletionKind::File => "file",
                CompletionKind::Command => command_icon(&item.value),
            };
            ui::item(item.label.clone())
                .key(format!("item-{index}"))
                .detail(item.detail.clone())
                .icon(icon)
                .into()
        })
        .collect();
    let selected = format!("layer.complete.select.list.item-{}", completion.selected);
    let list = ui::list()
        .key("list")
        .max_lines(8u32)
        .empty("No items")
        .selected(selected)
        .filter(completion.prefix.clone())
        .on_select(|item| Msg::SelectItem(item.to_string()))
        .on_activate(|item| Msg::ActivateItem(item.to_string()))
        .children(items);
    Some(
        ui::overlay()
            .key("complete")
            .role("omp.autocomplete")
            .anchor(Anchor::Caret(EDITOR_ID.to_string()))
            .child(ui::col().key("select").role("omp.select").child(list))
            .into(),
    )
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
    let items: Vec<Node<Msg>> = if models.is_empty() {
        vec![ui::item("Loading models...").disabled(true).into()]
    } else {
        models
            .iter()
            .enumerate()
            .map(|(index, choice)| {
                let current = choice.provider == app.provider && choice.id == app.model;
                let label = if current {
                    format!("{} (current)", choice.name)
                } else {
                    choice.name.clone()
                };
                let detail = format!("{}/{}", choice.provider, choice.id);
                ui::item(label)
                    .key(format!("item-{index}"))
                    .detail(detail)
                    .into()
            })
            .collect()
    };
    let selected_id = format!("layer.panel.model.list.item-{selected}");
    ui::col()
        .key("model")
        .child(
            ui::list()
                .key("list")
                .max_lines(14u32)
                .selected(selected_id)
                .on_select(|item| Msg::SelectItem(item.to_string()))
                .on_activate(|item| Msg::ActivateItem(item.to_string()))
                .children(items),
        )
        .into()
}

fn context_overlay(app: &App) -> Node<Msg> {
    let rows: Vec<Node<Msg>> = vec![
        kv("Model", &app.model),
        kv("Provider", &app.provider),
        kv("Thinking", &app.thinking),
        kv(
            "Session",
            app.session_name
                .as_deref()
                .unwrap_or(app.session_id.as_str()),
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
    let rows: Vec<Node<Msg>> = COMMANDS
        .iter()
        .enumerate()
        .map(|(index, command)| {
            let mut label = format!("/{}", command.name);
            if let Some(argument) = command.argument {
                label.push(' ');
                label.push_str(argument);
            }
            ui::item(label)
                .key(format!("item-{index}"))
                .detail(command.description.to_string())
                .into()
        })
        .collect();
    ui::col()
        .gap(Gap::Sm)
        .child(
            ui::text(
                "Keys: Enter send · Shift+Enter newline · Tab complete · Ctrl+C abort · Ctrl+D quit",
            )
            .tone(Tone::Muted),
        )
        .child(
            ui::list()
                .key("commands")
                .max_lines(16u32)
                .children(rows),
        )
        .into()
}
