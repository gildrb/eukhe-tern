use serde_json::{json, Value};
use tern_sdk::ui::{
    self, AgentStatus, Align, Anchor, BadgeSpec, CardVariant, ChecklistItem, ChecklistMode,
    ElapsedFormat, Gap, ItemStatus, MeterStyle, Node, OverlaySize, Phase as ChecklistPhase,
    RuleVariant, Span, SpinnerStyle, Status, TargetKind, Text, Tone, ToolFrame, ToolPreview, View,
};

use crate::autocomplete::{CompletionKind, COMMANDS};
use crate::mobile::{self, ComposerLayout, FeatureSet, OverlayPresentation};
use crate::model::{App, Attachment, Block, Entry, ModelChoice, Msg, Overlay, Tool, ToolPhase};
use crate::protocol::ToolDetails;

pub const EDITOR_ID: &str = "dock.composer.editor.line.input";

/// Renders with whatever the terminal has not stated yet: the assumed v1
/// layout (inline working row, centered cards) and the live clock.
pub fn build_view(app: &App) -> View<Msg> {
    build_view_at(
        app,
        &FeatureSet::default(),
        mobile::Phase::Running,
        now_ms(),
    )
}

/// The full render. The terminal's word — `features`, folded once into a
/// [`FeatureSet`] by the session layer — and the session's `phase` decide
/// the dock, overlays and editor props once, through
/// [`mobile::layout_policy`] and [`mobile::editor_props`]; `now_ms` is the
/// single clock reading the running tool ages are measured against.
///
/// The policy fields this app has no node for are decided anyway: there is
/// no `picker` to take `tap:"select"` (the completion popup is a `list`),
/// and the send keycap is already a titled, tappable button, which is what
/// `kbd_as_button` asks for on a phone.
pub fn build_view_at(
    app: &App,
    features: &FeatureSet,
    phase: mobile::Phase,
    now_ms: u64,
) -> View<Msg> {
    let layout = mobile::layout_policy(features, phase);
    let main: Vec<Node<Msg>> = if app.entries.is_empty() && !app.streaming {
        vec![welcome(app)]
    } else {
        transcript_nodes(app, now_ms)
    };
    let dock: Vec<Node<Msg>> = dock_nodes(app, phase, &layout);
    let layer: Option<Node<Msg>> = completion_overlay(app).or_else(|| {
        app.overlay
            .as_ref()
            .map(|overlay| overlay_node(app, overlay, &layout))
    });
    let mut view = View::new().main(main).dock(dock);
    if let Some(layer) = layer {
        view = view.layer(vec![layer]);
    }
    view
}

/// The wall clock, once per render; zero only when the system clock is
/// before the epoch, in which case ages clamp to zero.
fn now_ms() -> u64 {
    use std::time::{SystemTime, UNIX_EPOCH};
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_millis() as u64)
        .unwrap_or(0)
}

fn welcome(app: &App) -> Node<Msg> {
    let project = leaf_dir(&app.cwd);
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
    let question = ui::text(format!("What should we build in {project}?"))
        .key("question")
        .role("omp.welcome.question")
        .prop("wrap", "word")
        .prop("align", "center");
    let chips = ui::row()
        .key("chips")
        .role("omp.welcome.chips")
        .gap(Gap::Sm)
        .align(Align::Center)
        .child(
            ui::row()
                .key("project")
                .role("omp.welcome.project")
                .gap(Gap::Xs)
                .align(Align::Center)
                .title(format!("Workspace: {}", app.cwd))
                .child(ui::icon("folder").key("icon"))
                .child(ui::text(project).key("name").prop("wrap", "none")),
        );
    let tip = ui::row()
        .key("tip")
        .role("omp.welcome.tip")
        .gap(Gap::Sm)
        .align(Align::Center)
        .child(
            ui::icon("lightbulb")
                .key("icon")
                .role("omp.welcome.tip-icon")
                .tone(Tone::Muted),
        )
        .child(
            ui::text("Type / for commands · @ for files")
                .key("text")
                .role("omp.welcome.tip-text")
                .tone(Tone::Muted)
                .prop("wrap", "word"),
        );
    ui::card()
        .key("welcome")
        .role("omp.welcome")
        .prop("chatPart", "welcome")
        .variant(CardVariant::Bare)
        .child(
            ui::col()
                .key("hero")
                .role("omp.welcome.hero")
                .align(Align::Center)
                .gap(Gap::Md)
                .child(lockup)
                .child(question)
                .child(chips)
                .child(tip),
        )
        .into()
}

/// The transcript's blocks, in order, as `main`'s children.
///
/// A turn is a prompt block, thought-only replies, the tool cards beside
/// them and the answer reply. Thoughts live in their own reply so Tern's
/// fold engine reads them as a "thought" step; tools are siblings of the
/// reply in `main` (a tool inside a reply column never folds), and the
/// tools a message announced sit before its answer so a thinking + text +
/// call turn folds into one run head rather than two.
fn transcript_nodes(app: &App, now_ms: u64) -> Vec<Node<Msg>> {
    let entries = &app.entries;
    let mut nodes = Vec::new();
    let mut index = 0;
    while index < entries.len() {
        match &entries[index] {
            Entry::User(text) => nodes.push(user_node(index, text)),
            Entry::Notice(text) => nodes.push(note_node(index, text, Tone::Muted)),
            Entry::Tool(tool) => {
                nodes.push(tool_node(tool, app.tool_collapsed(tool), now_ms));
            }
            Entry::Assistant {
                blocks,
                streaming,
                error,
                aborted,
                started_at_ms,
                settled_at_ms,
            } => {
                if let Some(thought) = thought_reply_node(
                    index,
                    blocks,
                    *streaming,
                    *started_at_ms,
                    *settled_at_ms,
                    now_ms,
                ) {
                    nodes.push(thought);
                }
                let mut next = index + 1;
                while let Some(Entry::Tool(tool)) = entries.get(next) {
                    nodes.push(tool_node(tool, app.tool_collapsed(tool), now_ms));
                    next += 1;
                }
                if let Some(reply) = reply_node(
                    index,
                    blocks,
                    *streaming,
                    error.as_deref(),
                    *aborted,
                    *started_at_ms,
                ) {
                    nodes.push(reply);
                }
                index = next;
                continue;
            }
        }
        index += 1;
    }
    nodes
}

fn user_node(index: usize, text: &str) -> Node<Msg> {
    ui::card()
        .key(format!("user-{index}"))
        .role("omp.user")
        .tone(Tone::User)
        .prop("chatPart", "prompt")
        .child(ui::md(text.to_string()))
        .into()
}

/// A reply holding only thoughts: Tern's fold engine reads it as a thought
/// step of its own, carrying the reply's `at` and each thought's `took`.
fn thought_reply_node(
    index: usize,
    blocks: &[Block],
    streaming: bool,
    started_at_ms: Option<u64>,
    settled_at_ms: Option<u64>,
    now_ms: u64,
) -> Option<Node<Msg>> {
    let thoughts: Vec<&str> = blocks
        .iter()
        .filter_map(|block| match block {
            Block::Thinking(text) if !text.trim().is_empty() => Some(text.as_str()),
            _ => None,
        })
        .collect();
    if thoughts.is_empty() {
        return None;
    }
    let total = match (started_at_ms, settled_at_ms) {
        (Some(start), Some(end)) => Some(end.saturating_sub(start)),
        _ => None,
    };
    let sections: Vec<Node<Msg>> = thoughts
        .iter()
        .enumerate()
        .map(|(i, text)| {
            let live = streaming && i + 1 == thoughts.len();
            // The chain sums its sections' `took`; put the message's whole
            // duration on the first so the sum is not multiplied.
            let took = if live {
                None
            } else if i == 0 {
                total
            } else {
                Some(0)
            };
            thinking_section(text, live, took, started_at_ms, now_ms)
        })
        .collect();
    let mut node = ui::col()
        .key(format!("thought-{index}"))
        .role("omp.assistant")
        .prop("chatPart", "reply")
        .children(sections);
    if let Some(start) = started_at_ms {
        node = node.prop("at", start);
    }
    if let Some(total) = total {
        node = node.prop("took", total);
    }
    Some(node.into())
}

/// The answer reply: its text blocks as Markdown, plus a failed request's
/// card. An empty reply (a tool-only message) renders nothing so the fold
/// carries the tools into one run.
fn reply_node(
    index: usize,
    blocks: &[Block],
    streaming: bool,
    error: Option<&str>,
    aborted: bool,
    started_at_ms: Option<u64>,
) -> Option<Node<Msg>> {
    let texts: Vec<&str> = blocks
        .iter()
        .filter_map(|block| match block {
            Block::Text(text) if !text.trim().is_empty() => Some(text.as_str()),
            _ => None,
        })
        .collect();
    if texts.is_empty() && error.is_none() {
        return None;
    }
    let last = texts.len().saturating_sub(1);
    let mut children: Vec<Node<Msg>> = texts
        .iter()
        .enumerate()
        .map(|(i, text)| {
            ui::md((*text).to_string())
                .stream(streaming && i == last)
                .into()
        })
        .collect();
    if let Some(error) = error {
        // A failed request is its own card; an abort stays a property of
        // the assistant column (`interrupted`).
        children.push(
            ui::card()
                .role("omp.error")
                .tone(Tone::Error)
                .head("Request failed")
                .child(ui::code(error.to_string()))
                .into(),
        );
    }
    let mut node = ui::col()
        .key(format!("reply-{index}"))
        .role("omp.assistant")
        .prop("chatPart", "reply")
        .prop("interrupted", aborted)
        .children(children);
    if let Some(start) = started_at_ms {
        node = node.prop("at", start);
    }
    Some(node.into())
}

/// The thinking disclosure: a live run spins and clocks; a settled one
/// folds behind a plain label. `took` feeds Tern's work-fold timing.
fn thinking_section(
    text: &str,
    live: bool,
    took: Option<u64>,
    started_at_ms: Option<u64>,
    now_ms: u64,
) -> Node<Msg> {
    let head: Node<Msg> = if live {
        let age = started_at_ms
            .map(|start| now_ms.saturating_sub(start) as i64)
            .unwrap_or(0);
        ui::row()
            .gap(Gap::Sm)
            .align(Align::Center)
            .child(
                ui::spinner()
                    .style(SpinnerStyle::Starburst)
                    .tone(Tone::Accent),
            )
            .child(ui::text("Thinking…"))
            .child(ui::elapsed().age(age))
            .into()
    } else {
        ui::text("Thought").into()
    };
    let mut node = ui::section()
        .role(if live {
            "omp.thinking.live"
        } else {
            "omp.thinking"
        })
        .head(head)
        .collapsible(true)
        .collapsed(!live)
        .prop("chatPart", "thought")
        .child(ui::md(text.to_string()).stream(live));
    if live {
        node = node.prop("live", true);
    }
    if let Some(took) = took {
        node = node.prop("took", took);
    }
    node.into()
}

/// The card status for a call's settled phase (tool-cards §2), derived once
/// from `ToolPhase` rather than re-guessed from loose flags.
fn card_status(phase: ToolPhase) -> Status {
    match phase {
        ToolPhase::Pending => Status::Pending,
        ToolPhase::Running => Status::Running,
        ToolPhase::Done => Status::Done,
        ToolPhase::Errored => Status::Error,
        ToolPhase::Cancelled => Status::Cancelled,
    }
}

/// How a collapsed tool body clamps. Tern spells `none` and `children` as
/// bare strings, so the typed builder cannot carry them; the enum keeps all
/// four spellings in one place and the tool node maps it once.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BodyPreview {
    Lines(u32),
    None,
    Children,
}

/// The head facts of one tool card: title, target and its kind, meta
/// lines, badges, note, exit code, frame, body clamp, and a shell run's
/// command. Derived once per render from the name, the raw args and the
/// details decoded at the frame boundary — the single place the presenter
/// families differ; the body reads the command from here instead of
/// unearthing it a second time.
struct ToolHeadView {
    title: String,
    target: Option<String>,
    kind: TargetKind,
    meta: Vec<String>,
    badges: Vec<BadgeSpec>,
    note: Option<String>,
    exit: Option<i64>,
    preview: BodyPreview,
    command: Option<String>,
    lang: Option<String>,
    inline: bool,
}

impl Default for ToolHeadView {
    fn default() -> Self {
        Self {
            title: String::new(),
            target: None,
            kind: TargetKind::Text,
            meta: Vec::new(),
            badges: Vec::new(),
            note: None,
            exit: None,
            preview: BodyPreview::Lines(10),
            command: None,
            lang: None,
            inline: false,
        }
    }
}

/// The model's intent line (`i` arg) or the command the run executes.
fn call_intent(args: &Value) -> Option<String> {
    arg_string(args, &["i"])
        .map(|intent| intent.trim().to_string())
        .filter(|intent| !intent.is_empty())
}

fn shell_command(tool: &Tool) -> String {
    match &tool.details {
        ToolDetails::Bash(details) if !details.command.is_empty() => details.command.clone(),
        _ => arg_string(&tool.args, &["command", "script"]).unwrap_or_default(),
    }
}

fn tool_path(tool: &Tool) -> Option<String> {
    arg_string(&tool.args, &["path", "file_path"]).filter(|path| !path.is_empty())
}

fn tool_head(tool: &Tool) -> ToolHeadView {
    match tool.name.as_str() {
        "bash" | "exec" => {
            let command = shell_command(tool);
            let mut head = ToolHeadView {
                title: "Bash".to_string(),
                target: call_intent(&tool.args),
                preview: BodyPreview::Children,
                command: (!command.is_empty()).then_some(command),
                lang: Some("bash".to_string()),
                inline: true,
                ..ToolHeadView::default()
            };
            if let ToolDetails::Bash(details) = &tool.details {
                if details.cancelled {
                    head.note = Some("cancelled".to_string());
                }
                head.exit = details.exit_code.filter(|code| *code != 0);
            }
            head
        }
        "read" => path_head("Read", tool, BodyPreview::None, true),
        "write" => {
            let mut head = path_head("Write", tool, BodyPreview::Lines(8), false);
            if let Some(content) = arg_string(&tool.args, &["content"]) {
                head.meta.push(format!("{} lines", content.lines().count()));
            }
            head
        }
        "edit" | "apply_patch" | "multi_edit" => {
            let mut head = path_head("Edit", tool, BodyPreview::Lines(10), false);
            if let ToolDetails::Diff { files } = &tool.details {
                if head.target.is_none() {
                    head.target = files
                        .first()
                        .map(|file| file.path.clone())
                        .filter(|path| !path.is_empty());
                }
                let mut added = 0usize;
                let mut removed = 0usize;
                for file in files {
                    for line in file.diff.lines() {
                        match line.as_bytes().first() {
                            Some(b'+') if !line.starts_with("+++") => added += 1,
                            Some(b'-') if !line.starts_with("---") => removed += 1,
                            _ => {}
                        }
                    }
                }
                if added + removed > 0 {
                    head.meta.push(format!("+{added} −{removed}"));
                }
            }
            head
        }
        "glob" => list_head("Glob", tool, TargetKind::Pattern, "files"),
        "find" => list_head("Find", tool, TargetKind::Query, "hits"),
        "grep" | "search" => list_head("Grep", tool, TargetKind::Pattern, "matches"),
        "task" => ToolHeadView {
            title: "Task".to_string(),
            target: Some(args_summary(&tool.args)),
            preview: BodyPreview::Lines(6),
            ..ToolHeadView::default()
        },
        "todo" => ToolHeadView {
            title: "Todo".to_string(),
            target: Some(args_summary(&tool.args)),
            preview: BodyPreview::Lines(6),
            ..ToolHeadView::default()
        },
        name if name.starts_with("mcp") => ToolHeadView {
            title: name.trim_start_matches("mcp__").replace("__", " · "),
            target: Some(args_summary(&tool.args)),
            preview: BodyPreview::Lines(4),
            inline: true,
            ..ToolHeadView::default()
        },
        _ => ToolHeadView {
            title: tool.name.clone(),
            target: Some(args_summary(&tool.args)),
            preview: BodyPreview::Lines(10),
            ..ToolHeadView::default()
        },
    }
}

fn path_head(title: &str, tool: &Tool, preview: BodyPreview, inline: bool) -> ToolHeadView {
    ToolHeadView {
        title: title.to_string(),
        target: tool_path(tool),
        kind: TargetKind::Path,
        preview,
        inline,
        ..ToolHeadView::default()
    }
}

fn list_head(title: &str, tool: &Tool, kind: TargetKind, what: &str) -> ToolHeadView {
    let mut head = ToolHeadView {
        title: title.to_string(),
        target: arg_string(&tool.args, &["pattern", "query", "path"])
            .filter(|target| !target.is_empty()),
        kind,
        preview: BodyPreview::Lines(12),
        inline: true,
        ..ToolHeadView::default()
    };
    let count = tool.output.lines().filter(|line| !line.is_empty()).count();
    if count > 0 {
        head.meta.push(format!("{count} {what}"));
    }
    head
}

/// The call's primary argument string: the first of `keys` present as a
/// plain string.
fn arg_string(args: &Value, keys: &[&str]) -> Option<String> {
    keys.iter()
        .find_map(|key| args.get(*key).and_then(Value::as_str))
        .map(str::to_string)
}

/// A one-line args summary for heads that show the whole call: the primary
/// argument if there is one, else the compact JSON, clamped to a head.
fn args_summary(args: &Value) -> String {
    let direct = arg_string(
        args,
        &[
            "command",
            "path",
            "file_path",
            "pattern",
            "query",
            "description",
            "prompt",
        ],
    );
    let raw = direct.unwrap_or_else(|| serde_json::to_string(args).unwrap_or_default());
    raw.chars().take(160).collect::<String>().replace('\n', " ")
}

fn tool_node(tool: &Tool, collapsed: bool, now_ms: u64) -> Node<Msg> {
    let phase = tool.tool_status();
    let head = tool_head(tool);
    let body = tool_body(tool, &head, now_ms);
    // A call sealed without a final result is cancelled, whatever the
    // family's own note says.
    let note = head
        .note
        .or_else(|| (phase == ToolPhase::Cancelled).then(|| "cancelled".to_string()));
    let mut node = ui::tool(tool.name.clone())
        .key(tool.id.clone())
        .role(format!("omp.tool.{}", tool.name))
        .title(head.title)
        .target_kind(head.kind)
        .status(card_status(phase))
        .frame(if head.inline {
            ToolFrame::Inline
        } else {
            ToolFrame::Card
        })
        .collapsible(!body.is_empty())
        // The user's toggle wins; otherwise a live call streams its body
        // open and everything settled folds.
        .collapsed(collapsed);
    if let Some(target) = head.target {
        node = node.target(target);
    }
    if let Some(command) = head.command {
        node = node.prop("command", command);
    }
    if let Some(lang) = head.lang {
        node = node.prop("lang", lang);
    }
    if let Some(intent) = call_intent(&tool.args) {
        node = node.intent(intent);
    }
    if !head.meta.is_empty() {
        let meta: Vec<Text> = head.meta.into_iter().map(Text::from).collect();
        node = node.meta(meta);
    }
    if !head.badges.is_empty() {
        node = node.badges(head.badges);
    }
    if let Some(note) = note {
        node = node.note(note);
    }
    if let Some(exit) = head.exit {
        node = node.exit(exit);
    }
    // The program's clock for Tern's fold engine: a run's duration is the
    // last step's `at` plus its `took`, or the answer's `at` past it.
    if let Some(start) = tool.started_at_ms {
        node = node.prop("at", start);
    }
    if !body.is_empty() {
        node = match head.preview {
            BodyPreview::Lines(lines) => node.preview(ToolPreview::Lines(lines)),
            BodyPreview::None => node.prop("preview", "none"),
            BodyPreview::Children => node.prop("preview", "children"),
        };
    }
    node = node.children(body);
    match phase {
        ToolPhase::Done | ToolPhase::Errored => {
            if let (Some(start), Some(end)) = (tool.started_at_ms, tool.ended_at_ms) {
                node = node.took(end.saturating_sub(start));
            }
        }
        ToolPhase::Pending | ToolPhase::Running | ToolPhase::Cancelled => {
            if let Some(start) = tool.started_at_ms {
                node = node.age(now_ms.saturating_sub(start) as i64);
            }
        }
    }
    node.into()
}

/// The body nodes of one tool card, by presenter family (tool-cards §3).
/// Unknown shapes fall back to the default presenter's `ansi` body, never
/// to nothing.
fn tool_body(tool: &Tool, head: &ToolHeadView, now_ms: u64) -> Vec<Node<Msg>> {
    match tool.name.as_str() {
        "bash" | "exec" => bash_body(tool, head, now_ms),
        "read" => {
            let source = tool.output.clone();
            if source.trim().is_empty() {
                ansi_body(tool)
            } else {
                let mut code = ui::code(source).wrap(true);
                if !is_pre_numbered(&tool.output) {
                    code = code.numbers(true);
                }
                if let Some(path) = tool_path(tool) {
                    code = code.path(path);
                }
                vec![code.into()]
            }
        }
        "write" => match arg_string(&tool.args, &["content"]).filter(|content| !content.is_empty())
        {
            Some(content) => {
                let mut code = ui::code(content).numbers(true).wrap(true);
                if let Some(path) = tool_path(tool) {
                    code = code.path(path);
                }
                vec![code.into()]
            }
            None => ansi_body(tool),
        },
        "edit" | "apply_patch" | "multi_edit" => match &tool.details {
            ToolDetails::Diff { files } => files
                .iter()
                .filter(|file| !file.diff.is_empty())
                .map(|file| {
                    let mut diff = ui::diff().text(file.diff.clone()).stream(tool.partial);
                    if !file.path.is_empty() {
                        diff = diff.path(file.path.clone());
                    }
                    diff.into()
                })
                .collect(),
            _ => ansi_body(tool),
        },
        "glob" | "find" => file_list(tool),
        "grep" | "search" => ansi_body(tool),
        "task" => vec![agent_node(tool)],
        "todo" => todo_body(tool),
        name if name.starts_with("mcp") => json_body(tool),
        _ => ansi_body(tool),
    }
}

fn ansi_body(tool: &Tool) -> Vec<Node<Msg>> {
    if tool.output.is_empty() {
        vec![ui::text(vec![Span::new("(no output)").style("muted")])
            .prop("wrap", "word")
            .into()]
    } else {
        vec![ui::ansi(tool.output.clone()).into()]
    }
}

/// Eukhe's read output already carries its hashline header and `N:` line
/// prefixes; Tern's `numbers` would add a second column over them.
fn is_pre_numbered(content: &str) -> bool {
    content
        .lines()
        .map(str::trim_start)
        .find(|line| !line.is_empty() && !line.starts_with('['))
        .and_then(|line| line.split_once(':'))
        .is_some_and(|(number, _)| !number.is_empty() && number.chars().all(|ch| ch.is_ascii_digit()))
}

/// A listed path as spans: the directory muted, the file name strong.
fn path_spans(path: &str) -> Vec<Span> {
    match path.rfind('/') {
        Some(cut) => vec![
            Span::new(&path[..=cut]).style("muted"),
            Span::new(&path[cut + 1..]).style("strong"),
        ],
        None => vec![Span::new(path).style("strong")],
    }
}

/// omp's search result list (`omp.tool.files`): one `omp.tool.file` row
/// per line with a folder or file icon and the path split into its muted
/// directory and strong name.
fn file_list(tool: &Tool) -> Vec<Node<Msg>> {
    let lines: Vec<&str> = tool
        .output
        .lines()
        .filter(|line| !line.trim().is_empty())
        .collect();
    if lines.is_empty() {
        return ansi_body(tool);
    }
    let mut list = ui::col()
        .key("files")
        .role("omp.tool.files")
        .prop("gap", "none");
    for line in lines {
        let icon = if line.ends_with('/') {
            "folder"
        } else {
            "file"
        };
        list = list.child(
            ui::row()
                .role("omp.tool.file")
                .child(ui::icon(icon))
                .child(ui::text(path_spans(line)).prop("wrap", "none")),
        );
    }
    vec![list.into()]
}

/// omp's bash run box (`RunBox`/`RunInput`/`RunOutput`/`RunFoot` in
/// `ui/tools/run.tsx`): one `col role=omp.run` holding the command as
/// `code` (`omp.tool.bash.command`, key `input`, 6-line preview), the
/// output as `ansi` (`omp.tool.bash.output`, key `output`, following its
/// 10-line tail), and the foot row (`omp.run.foot`: state word, short
/// elapsed time, muted facts).
fn bash_body(tool: &Tool, head: &ToolHeadView, now_ms: u64) -> Vec<Node<Msg>> {
    let mut boxed: Vec<Node<Msg>> = Vec::new();
    if let Some(command) = head
        .command
        .as_deref()
        .filter(|command| !command.trim().is_empty())
    {
        boxed.push(
            ui::code(command.trim_end())
                .key("input")
                .role("omp.tool.bash.command")
                .lang("bash")
                .wrap(true)
                .prop("preview", json!({ "lines": 6 }))
                .into(),
        );
    }
    if !tool.output.trim().is_empty() {
        boxed.push(
            ui::ansi(tool.output.clone())
                .key("output")
                .role("omp.tool.bash.output")
                .follow(true)
                .prop("preview", json!({ "lines": 10 }))
                .into(),
        );
    }
    let phase = tool.tool_status();
    let exit_code = match &tool.details {
        ToolDetails::Bash(details) => details.exit_code,
        _ => None,
    };
    let (state, tone) = match phase {
        ToolPhase::Pending | ToolPhase::Running => ("Running".to_string(), "pending"),
        ToolPhase::Cancelled => ("Cancelled".to_string(), "muted"),
        ToolPhase::Errored => ("Failed".to_string(), "error"),
        ToolPhase::Done => match exit_code.filter(|code| *code != 0) {
            Some(code) => (format!("exit {code}"), "error"),
            None => ("Done".to_string(), "success"),
        },
    };
    let mut foot: Vec<Node<Msg>> = vec![ui::text(state)
        .key("state")
        .role("omp.run.state")
        .prop("tone", tone)
        .into()];
    match phase {
        ToolPhase::Pending | ToolPhase::Running | ToolPhase::Cancelled => {
            if let Some(start) = tool.started_at_ms {
                foot.push(
                    ui::elapsed()
                        .key("time")
                        .role("omp.run.time")
                        .age(now_ms.saturating_sub(start) as i64)
                        .format(ElapsedFormat::Short)
                        .into(),
                );
            }
        }
        ToolPhase::Done | ToolPhase::Errored => {
            if let (Some(start), Some(end)) = (tool.started_at_ms, tool.ended_at_ms) {
                let took = end.saturating_sub(start);
                foot.push(
                    ui::elapsed()
                        .key("time")
                        .role("omp.run.time")
                        .age(took as i64)
                        .stopped(took)
                        .format(ElapsedFormat::Short)
                        .into(),
                );
            }
        }
    }
    let truncated = matches!(&tool.details, ToolDetails::Bash(details) if details.truncated);
    if truncated {
        foot.push(
            ui::text(vec![Span::new("output truncated").style("warning")])
                .key("facts")
                .role("omp.run.facts")
                .prop("wrap", "word")
                .into(),
        );
    }
    boxed.push(
        ui::row()
            .key("foot")
            .role("omp.run.foot")
            .prop("gap", "sm")
            .prop("align", "center")
            .children(foot)
            .into(),
    );
    let mut run_box = ui::col().key("run").role("omp.run").prop("gap", "none");
    if matches!(phase, ToolPhase::Errored) {
        run_box = run_box.prop("tone", "error");
    }
    vec![run_box.children(boxed).into()]
}

/// One subagent row per call: the aggregate call stands in for the agents
/// it spawned, which is all the RPC surface reports.
fn agent_node(tool: &Tool) -> Node<Msg> {
    let status = match tool.tool_status() {
        ToolPhase::Pending => AgentStatus::Pending,
        ToolPhase::Running => AgentStatus::Running,
        ToolPhase::Done => AgentStatus::Done,
        ToolPhase::Errored => AgentStatus::Failed,
        ToolPhase::Cancelled => AgentStatus::Aborted,
    };
    let task = arg_string(&tool.args, &["description", "prompt", "task"])
        .or_else(|| tool.output.lines().next().map(str::to_string))
        .unwrap_or_default();
    let name = arg_string(&tool.args, &["subagent_type", "agent"])
        .unwrap_or_else(|| tool.name.trim_start_matches("mcp__").to_string());
    ui::agent(name)
        .key(tool.id.clone())
        .status(status)
        .task(task)
        .collapsible(true)
        .collapsed(tool.tool_status() != ToolPhase::Running)
        .into()
}

/// The todo presenter: a full-mode checklist over the call's JSON items —
/// a list of strings, or of `{content|text, status}` records. Anything
/// else falls back to the default `ansi` body rather than an invented
/// checklist.
fn todo_body(tool: &Tool) -> Vec<Node<Msg>> {
    let items = todo_items(&tool.output).unwrap_or_default();
    if items.is_empty() {
        return ansi_body(tool);
    }
    vec![ui::checklist()
        .mode(ChecklistMode::Full)
        .phases(vec![ChecklistPhase {
            id: "todo".to_string(),
            title: None,
            items,
            collapsed: None,
        }])
        .into()]
}

fn todo_items(output: &str) -> Option<Vec<ChecklistItem>> {
    let Value::Array(items) = serde_json::from_str::<Value>(output.trim()).ok()? else {
        return None;
    };
    let parsed: Vec<ChecklistItem> = items
        .iter()
        .enumerate()
        .filter_map(|(index, item)| {
            let (text, status) = match item {
                Value::String(text) => (text.clone(), None),
                Value::Object(map) => {
                    let text = map
                        .get("content")
                        .or_else(|| map.get("text"))?
                        .as_str()?
                        .to_string();
                    (
                        text,
                        map.get("status")
                            .and_then(Value::as_str)
                            .and_then(todo_status),
                    )
                }
                _ => return None,
            };
            Some(ChecklistItem {
                id: format!("item-{index}"),
                text: text.into(),
                status,
                note: None,
            })
        })
        .collect();
    (parsed.len() == items.len()).then_some(parsed)
}

fn todo_status(status: &str) -> Option<ItemStatus> {
    match status {
        "done" | "completed" => Some(ItemStatus::Done),
        "in_progress" | "active" => Some(ItemStatus::Active),
        "blocked" => Some(ItemStatus::Blocked),
        "dropped" => Some(ItemStatus::Dropped),
        // `pending` is the unset default.
        _ => None,
    }
}

/// The MCP presenter: the details JSON, or the output parsed as JSON, as a
/// native tree; non-JSON output falls back to `ansi`.
fn json_body(tool: &Tool) -> Vec<Node<Msg>> {
    let value = match &tool.details {
        ToolDetails::Other(value) if !value.is_null() => Some(value.clone()),
        _ => serde_json::from_str(tool.output.trim()).ok(),
    };
    match value {
        Some(value) => vec![ui::json(value).into()],
        None => ansi_body(tool),
    }
}

fn note_node(index: usize, text: &str, tone: Tone) -> Node<Msg> {
    ui::rule()
        .key(format!("note-{index}"))
        .variant(RuleVariant::Note)
        .label(text.to_string())
        .tone(tone)
        .prop("chatPart", "note")
        .into()
}

fn dock_nodes(app: &App, phase: mobile::Phase, layout: &mobile::LayoutPolicy) -> Vec<Node<Msg>> {
    let mut rows: Vec<Node<Msg>> = Vec::new();
    if app.streaming {
        // Only a terminal that lists `tray` draws the tray col and drives
        // it; anything else describes running work with the plain row.
        let working = working_row(app);
        rows.push(match layout.composer {
            ComposerLayout::Tray => ui::col()
                .key("tray")
                .role("omp.tray")
                .prop("chatPart", "note")
                .child(working)
                .into(),
            ComposerLayout::InlineWorkingRow => working,
        });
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
    rows.push(
        ui::col()
            .key("composer")
            .child(composer_column(app, phase))
            .child(composer_context_strip(app))
            .into(),
    );
    rows
}

fn working_row(app: &App) -> Node<Msg> {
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
        .into()
}

fn composer_column(app: &App, phase: mobile::Phase) -> Node<Msg> {
    let mut column = ui::col()
        .key("editor")
        .role("omp.editor")
        .prop("composerPart", "composer")
        .prop("markdown", true)
        .prop("foldUnfocused", true)
        .gap(Gap::Sm);
    column = column.child(chips_row(app));
    // The focused editor's own props, decided once from the phase and the
    // draft: `typeahead` while the session starts, `sendable` once there
    // is something to send.
    let props = mobile::editor_props(phase, app.draft.text().chars().count());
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
                    .typeahead(props.typeahead)
                    .sendable(props.sendable)
                    .max_lines(18u32)
                    .grow(1.0)
                    .on_focus(Msg::Focus)
                    .on_send(|_| Msg::Submit),
            ),
    );
    column.child(composer_bar(app)).into()
}

/// The slim strip under the composer card, mirroring Local Studio's
/// `ThreadContextStrip`: where this session lives on disk and its name.
fn composer_context_strip(app: &App) -> Node<Msg> {
    let mut strip = ui::row()
        .key("context-strip")
        .role("omp.composer.context-strip")
        .gap(Gap::Sm)
        .align(Align::Center)
        .child(ui::icon("folder").key("icon").tone(Tone::Muted))
        .child(
            ui::text(app.cwd.clone())
                .key("cwd")
                .role("omp.composer.cwd")
                .tone(Tone::Muted)
                .prop("wrap", "none"),
        );
    if let Some(name) = app.session_name.as_deref().filter(|name| !name.is_empty()) {
        strip = strip.child(
            ui::text(name.to_string())
                .key("session")
                .role("omp.composer.session")
                .tone(Tone::Muted)
                .prop("wrap", "none"),
        );
    }
    strip.into()
}

/// The attachment band: one card per chip, hidden while empty. An image
/// chip is recognized by its `image` child (bytes still in flight show a
/// progress bar instead); a text chip carries `kind:"paste"`.
fn chips_row(app: &App) -> Node<Msg> {
    let mut row = ui::row()
        .key("chips")
        .role("omp.composer.chips")
        .prop("composerPart", "attachments");
    if app.attachments.is_empty() {
        return row.hidden(true).into();
    }
    for (index, attachment) in app.attachments.iter().enumerate() {
        row = row.child(chip_card(index, attachment));
    }
    row.into()
}

fn chip_card(index: usize, attachment: &Attachment) -> Node<Msg> {
    let mut card = ui::card()
        .key(format!("chip-{index}"))
        .role("omp.composer.chip")
        .title(format!("#{}", index + 1));
    match attachment {
        Attachment::Image {
            data,
            mime,
            width,
            height,
            progress,
            blob,
        } => match blob {
            Some(blob) if !data.is_empty() => {
                let mut image = ui::image().blob(blob.clone()).alt(format!("{mime} image"));
                if let Some(width) = width {
                    image = image.w(f64::from(*width));
                }
                if let Some(height) = height {
                    image = image.h(f64::from(*height));
                }
                card = card.child(image);
            }
            _ => {
                card = card.child(ui::progress().value(progress.unwrap_or(0.0)));
            }
        },
        Attachment::TextChip { text } => {
            card = card
                .prop("kind", "paste")
                .child(ui::text(chip_caption(text)));
        }
    }
    card.into()
}

/// A paste chip's caption: its first line and its length.
fn chip_caption(text: &str) -> String {
    let chars = text.chars().count();
    match text.lines().next().filter(|line| !line.is_empty()) {
        Some(first) => format!(
            "{} · {} chars",
            first.chars().take(40).collect::<String>(),
            chars
        ),
        None => format!("{chars} chars"),
    }
}

fn model_chip(app: &App) -> Node<Msg> {
    let lead: Node<Msg> = ui::effort(app.thinking.clone())
        .key("effort")
        .role("omp.composer.model.effort")
        .title(format!("Thinking effort: {}", app.thinking))
        .on_click(Msg::OpenModel)
        .into();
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

fn project_chip(app: &App) -> Node<Msg> {
    ui::row()
        .key("project")
        .role("omp.composer.project")
        .align(Align::Center)
        .gap(Gap::Xs)
        .title(format!("Workspace: {}", app.cwd))
        .child(ui::icon("folder").key("icon"))
        .child(
            ui::text(leaf_dir(&app.cwd))
                .key("name")
                .prop("wrap", "none"),
        )
        .into()
}

fn context_meter(app: &App) -> Node<Msg> {
    let share = app.context_percent() / 100.0;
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
        ))
        .into()
}

fn composer_bar(app: &App) -> Node<Msg> {
    let mut bar = ui::row()
        .key("bar")
        .role("omp.composer.bar")
        .prop("composerPart", "bar")
        .prop("hostChips", json!([]))
        .align(Align::Center)
        .gap(Gap::Sm)
        .prop("responsive", true)
        .child(model_chip(app))
        .child(project_chip(app));
    let mut extras = ui::status()
        .key("extras")
        .role("omp.composer.extras")
        .prop("composerPart", "extras")
        .grow(1.0)
        .transparent(true);
    let session = app.session_name.as_deref().unwrap_or("");
    extras = extras.child(
        ui::seg(session.to_string())
            .key("session")
            .role("omp.composer.fact")
            .tone(Tone::Muted),
    );
    bar = bar.child(extras);
    if app.context_window > 0 {
        bar = bar.child(context_meter(app));
    }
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
                .title("Send  Enter")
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

fn leaf_dir(path: &str) -> String {
    path.rsplit('/')
        .find(|part| !part.is_empty())
        .unwrap_or("session")
        .to_string()
}
fn command_icon(name: &str) -> &'static str {
    match name {
        "model" | "models" | "scoped-models" => "model",
        "memory" | "context" => "brain",
        "new" | "clear" | "quit" => "x",
        "help" => "help",
        "compact" => "shrink",
        "session" | "sessions" | "export" => "doc",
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

fn overlay_node(app: &App, overlay: &Overlay, layout: &mobile::LayoutPolicy) -> Node<Msg> {
    let (title, child): (&str, Node<Msg>) = match overlay {
        Overlay::Model { models, selected } => {
            ("Select model", model_overlay(app, models, *selected))
        }
        Overlay::Context => ("Context", context_overlay(app)),
        Overlay::Help => ("Commands", help_overlay()),
    };
    // A phone answers from a sheet; a window takes the centered card.
    let size = match layout.overlay {
        OverlayPresentation::Sheet => OverlaySize::Full,
        OverlayPresentation::CenteredCard => OverlaySize::Lg,
    };
    ui::overlay()
        .key("panel")
        .head(title)
        .size(size)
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
