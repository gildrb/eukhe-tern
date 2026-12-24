use serde_json::{json, Value};
use tern_sdk::ui::{
    self, AgentStatus, Align, Anchor, BadgeSpec, ChecklistItem, ChecklistMode,
    ElapsedFormat, Gap, ItemStatus, MeterStyle, Node, OverlaySize, Phase as ChecklistPhase,
    RuleVariant, Span, SpinnerStyle, Status, TargetKind, Text, Tone, ToolFrame, ToolPreview, View,
};

use crate::autocomplete::{CompletionKind, COMMANDS};
use crate::mobile::{self, ComposerLayout, FeatureSet};
use crate::model::{
    provider_label, thinking_label, App, Attachment, Block, Entry, ModelChoice, ModelPickerState,
    Msg, Overlay, Tool, ToolPhase,
};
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
        vec![welcome()]
    } else {
        transcript_nodes(app, now_ms)
    };
    let dock: Vec<Node<Msg>> = dock_nodes(app, phase, &layout, now_ms);
    let layer: Option<Node<Msg>> = app
        .overlay
        .as_ref()
        .map(|overlay| overlay_node(app, overlay))
        .or_else(|| completion_overlay(app));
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

/// The pre-message screen: one centered line of prose, balanced over its
/// lines; the composer below is the only control.
fn welcome() -> Node<Msg> {
    ui::col()
        .key("welcome")
        .role("omp.welcome")
        .align(Align::Center)
        .child(
            ui::text("One is ten thousand, if he is the best.")
                .key("quote")
                .role("omp.welcome.quote")
                .prop("wrap", "word"),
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

fn dock_nodes(
    app: &App,
    phase: mobile::Phase,
    layout: &mobile::LayoutPolicy,
    now_ms: u64,
) -> Vec<Node<Msg>> {
    let mut rows: Vec<Node<Msg>> = Vec::new();
    if app.streaming {
        // Only a terminal that lists `tray` draws the tray col and drives
        // it; anything else describes running work with the plain row.
        let working = working_row(app, now_ms);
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
            .into(),
    );
    rows
}

fn working_row(app: &App, now_ms: u64) -> Node<Msg> {
    let mut row = ui::row()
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
        );
    if let Some(start) = app.turn_started_at_ms {
        row = row
            .child(
                ui::elapsed()
                    .key("elapsed")
                    .age(now_ms.saturating_sub(start) as i64),
            )
            .child(ui::text("·").key("sep").tone(Tone::Muted));
    } else {
        row = row.child(ui::text("·").key("sep").tone(Tone::Muted));
    }
    row.child(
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
    if app.context_window > 0 {
        column = column.child(context_meter(app));
    }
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
                    .placeholder("Ask Eukhe, use / or @")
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
    let mut chip = ui::row()
        .key("model")
        .role("omp.composer.model")
        .prop("composerPart", "model")
        .align(Align::Center)
        .gap(Gap::Xs)
        .title("Switch model  ⌥P")
        .on_click(Msg::OpenModel);
    if !app.model.is_empty() {
        chip = chip.child(ui::text(app.model.clone()).key("name").prop("wrap", "none"));
    }
    chip.child(ui::icon("chev").key("chev")).into()
}

fn effort_chip(app: &App) -> Node<Msg> {
    let mut chip = ui::row()
        .key("effort")
        .role("omp.composer.effort")
        .prop("composerPart", "effort")
        .align(Align::Center)
        .gap(Gap::Xs)
        .title(format!("Thinking effort: {}  ⇧⇥", app.thinking))
        .on_click(Msg::CycleThinking)
        .child(ui::effort(app.thinking.clone()).key("glyph"));
    if !app.thinking.is_empty() {
        chip = chip.child(
            ui::text(app.thinking.clone())
                .key("level")
                .prop("wrap", "none"),
        );
    }
    chip.into()
}

fn context_meter(app: &App) -> Node<Msg> {
    let percent = app.context_percent();
    let mut title = format!(
        "Context {:.0}% used\n{} of {} tokens",
        percent,
        compact_count(app.context_tokens),
        compact_count(app.context_window)
    );
    if app.auto_compaction {
        title.push_str("\nAuto-compact on");
    }
    ui::meter()
        .key("context")
        .role("omp.composer.context")
        .style(MeterStyle::Bar)
        .value((percent / 100.0).clamp(0.0, 1.0))
        .label(format!("{percent:.0}%"))
        .total(compact_count(app.context_window))
        .prop("thresholds", json!({"warn": 0.5, "bad": 0.9}))
        .title(title)
        .on_click(Msg::OpenContext)
        .into()
}

fn composer_bar(app: &App) -> Node<Msg> {
    let mut bar = ui::row()
        .key("bar")
        .role("omp.composer.bar")
        .prop("composerPart", "bar")
        .prop("responsive", true)
        .align(Align::Center)
        .gap(Gap::Sm)
        .child(model_chip(app));
    if !app.thinking.is_empty() {
        bar = bar.child(effort_chip(app));
    }
    if app.streaming {
        if let Some(rate) = app.rate {
            bar = bar.child(
                ui::rate(rate)
                    .key("rate")
                    .role("omp.composer.rate")
                    .prop("composerPart", "rate")
                    .unit("tok/s")
                    .title("Generation rate"),
            );
        }
    }
    bar = bar.child(
        ui::status()
            .key("extras")
            .role("omp.composer.extras")
            .prop("composerPart", "extras")
            .grow(1.0)
            .transparent(true),
    );
    bar = bar.child(
        ui::text(format!("${:.2}", app.cost))
            .key("usage")
            .role("omp.composer.usage")
            .prop("composerPart", "usage")
            .title(format!("Session cost ${:.2}", app.cost))
            .prop("wrap", "none")
            .on_click(Msg::OpenUsage),
    );
    if app.streaming {
        bar = bar.child(
            ui::text("Stop")
                .key("stop")
                .role("omp.composer.stop")
                .title("Stop  esc")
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
        _ => format!("{:.2}M", value as f64 / 1_000_000.0),
    }
}

/// One per-million price leg as omp's picker writes it: `3`, `0.25`, `12.5`.
fn format_cost_leg(value: f64) -> String {
    if value > 0.0 && value < 0.01 {
        return format!("{value}");
    }
    let text = if value >= 100.0 {
        format!("{:.0}", value.round())
    } else if value >= 10.0 {
        format!("{value:.1}")
    } else {
        format!("{value:.2}")
    };
    text.trim_end_matches('0')
        .trim_end_matches('.')
        .to_string()
}

/// `$3·15` for the picker's `$/M` column; `free` without rates.
fn picker_price(model: &ModelChoice) -> String {
    if model.is_free() {
        "free".to_string()
    } else {
        format!(
            "${}·{}",
            format_cost_leg(model.cost.input),
            format_cost_leg(model.cost.output)
        )
    }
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

fn overlay_node(app: &App, overlay: &Overlay) -> Node<Msg> {
    match overlay {
        Overlay::Model(picker) => model_picker(app, picker),
        Overlay::Usage => usage_overlay(app),
        Overlay::Context => context_overlay(app),
        Overlay::Help => help_overlay(),
    }
}

fn group_thousands(value: u64) -> String {
    let digits = value.to_string();
    let mut out = String::new();
    for (index, ch) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index) % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

fn model_picker(app: &App, picker: &ModelPickerState) -> Node<Msg> {
    let visible = app.visible_models();
    let current = app.current_selector();
    let query = picker.query.trim();
    let mut items = Vec::new();
    let mut ids = Vec::new();
    for &index in &visible {
        let model = &app.models[index];
        let selector = model.selector();
        let price = picker_price(model);
        let mut badges = Vec::new();
        if model.is_free() {
            badges.push(json!({"text": "free", "tone": "success"}));
        }
        if model.vision {
            badges.push(json!({"text": "vision"}));
        }
        if app.context_tokens > 0
            && model.context_window > 0
            && app.context_tokens > model.context_window
        {
            badges.push(json!({
                "text": format!("ctx>{}", compact_count(model.context_window)),
                "tone": "warning",
                "title": format!(
                    "Context {} exceeds this model's limit; picking it compacts first",
                    compact_count(app.context_tokens)
                ),
            }));
        }
        let title = format!(
            "{selector} · {} ctx · {price} · {} out",
            compact_count(model.context_window),
            compact_count(model.max_tokens)
        );
        items.push(json!({
            "id": selector,
            "label": model.name,
            "mark": {
                "text": provider_label(&model.provider),
                "seed": model.provider,
                "icon": format!("provider:{}", model.provider),
            },
            "facts": {
                "ctx": model.context_window,
                "out": model.max_tokens,
                "price": price,
            },
            "badges": badges,
            "title": title,
        }));
        ids.push(selector);
    }
    let group_label = match picker.scope.strip_prefix("provider:") {
        Some(provider) => provider_label(provider),
        None if !query.is_empty() => "Matches".to_string(),
        None => "All".to_string(),
    };
    let mut order = Vec::new();
    if !ids.is_empty() {
        let leading_current = query.is_empty()
            && picker.scope == "all"
            && current
                .as_ref()
                .is_some_and(|current| ids.first() == Some(current))
            && ids.len() > 1;
        if leading_current {
            order.push(json!({"group": "recent", "label": "Recent", "count": 1}));
            order.push(json!(ids[0]));
            order.push(json!({"group": "rest", "label": group_label, "count": ids.len() - 1}));
            for id in &ids[1..] {
                order.push(json!(id));
            }
        } else {
            order.push(json!({"group": "rest", "label": group_label, "count": ids.len()}));
            for id in &ids {
                order.push(json!(id));
            }
        }
    }
    let mut scopes = vec![json!({
        "id": "all",
        "label": "All",
        "icon": "model",
        "count": app.models.len(),
    })];
    for (label, provider, count) in app.provider_scopes() {
        scopes.push(json!({
            "id": format!("provider:{provider}"),
            "label": label,
            "mark": {
                "text": label,
                "seed": provider,
                "icon": format!("provider:{provider}"),
            },
            "count": count,
        }));
    }
    let selected = picker
        .selected
        .clone()
        .filter(|selected| ids.contains(selected))
        .or_else(|| ids.first().cloned());
    let current_ids: Vec<String> = current
        .into_iter()
        .filter(|current| ids.contains(current))
        .collect();
    let mut node = ui::picker()
        .key("model-picker")
        .prop("icon", "cpu")
        .prop("noun", "models")
        .prop("size", "md")
        .prop("layout", "rows")
        .prop("anchor", "composer")
        .prop("search", "list")
        .prop("density", "snug")
        .prop("scopeStyle", "rail")
        .placeholder("Search models…")
        .query(picker.query.clone())
        .cursor(picker.query.encode_utf16().count())
        .prop("scopes", json!(scopes))
        .scope(picker.scope.clone())
        .prop(
            "columns",
            json!([
                {"id": "ctx", "head": "Ctx", "format": "num", "priority": 3},
                {"id": "out", "head": "Out", "format": "num", "priority": 1},
                {"id": "price", "head": "$/M", "format": "price", "priority": 2},
            ]),
        )
        .prop("items", json!(items))
        .prop("order", json!(order))
        .current(current_ids)
        .total(app.models.len() as u64)
        .empty(if picker.loading && app.models.is_empty() {
            "Loading models…"
        } else if query.is_empty() {
            "No models available"
        } else {
            "No matching models"
        })
        .prop(
            "state",
            if picker.loading && app.models.is_empty() {
                "loading"
            } else {
                "ready"
            },
        )
        .on_select(|item| Msg::PickerSelect(item.to_string()))
        .on_activate(|item| Msg::PickerActivate(item.to_string()))
        .on_action("close", Msg::CloseOverlay)
        .on_action("clear", Msg::ClearPickerQuery)
        .on_action_with("scope", |action| {
            Msg::PickerScope(
                action
                    .value
                    .as_ref()
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string(),
            )
        })
        .on_action_with("level", |action| {
            Msg::PickerLevel(
                action
                    .value
                    .as_ref()
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string(),
            )
        });
    if let Some(selected) = selected {
        node = node.selected(selected);
    }
    if let Some(level) = picker_level_json(app, picker) {
        node = node.prop("level", level);
    }
    node.into()
}

fn picker_level_json(app: &App, picker: &ModelPickerState) -> Option<Value> {
    let selected = picker
        .selected
        .as_deref()
        .and_then(|selector| app.model_by_selector(selector))?;
    let levels: Vec<String> = if selected.thinking_levels.is_empty() {
        vec!["off".to_string()]
    } else {
        selected.thinking_levels.clone()
    };
    let value = app
        .picker_level()
        .filter(|level| levels.contains(level))
        .unwrap_or_else(|| levels[0].clone());
    let steps: Vec<Value> = levels
        .iter()
        .map(|level| json!({"id": level, "label": thinking_label(level)}))
        .collect();
    let mut level = json!({
        "label": "Thinking",
        "icon": "brain",
        "steps": steps,
        "value": value,
        "detail": selected.selector(),
        "keys": ["left", "right"],
    });
    if !selected.reasoning {
        level["disabled"] = json!("does not reason");
    } else if selected.thinking_levels.is_empty() {
        level["disabled"] = json!("picks its own effort");
    } else if levels.len() < 2 {
        level["disabled"] = json!("only one level");
    }
    Some(level)
}

fn stat_tile(id: &str, label: &str, value: String, sub: String) -> Node<Msg> {
    ui::col()
        .key(id)
        .role("omp.usage.stat")
        .gap(Gap::Xs)
        .child(
            ui::text(label.to_string())
                .role("omp.usage.stat.label")
                .prop("truncate", "end"),
        )
        .child(
            ui::row()
                .key("figure")
                .gap(Gap::Md)
                .align(Align::End)
                .child(
                    ui::text(value)
                        .role("omp.usage.stat.value")
                        .prop("truncate", "end"),
                ),
        )
        .child(
            ui::text(sub)
                .role("omp.usage.stat.sub")
                .prop("truncate", "end"),
        )
        .into()
}

fn panel_action(
    key: &str,
    label: &str,
    title: String,
    keys: Vec<&str>,
    msg: Msg,
) -> Node<Msg> {
    ui::row()
        .key(key)
        .role("omp.btn")
        .gap(Gap::Xs)
        .align(Align::Center)
        .title(title)
        .on_click(msg)
        .child(ui::text(label.to_string()))
        .child(ui::kbd(keys))
        .into()
}

fn usage_overlay(app: &App) -> Node<Msg> {
    let total_tokens = if app.total_tokens > 0 {
        app.total_tokens
    } else {
        app.input_tokens + app.output_tokens
    };
    let now = now_ms();
    let mut head = ui::row()
        .key("head")
        .role("omp.usage.head")
        .gap(Gap::Md)
        .align(Align::Center)
        .child(
            ui::text("Session usage".to_string())
                .key("heading")
                .role("omp.usage.heading"),
        )
        .child(ui::spacer().grow(1.0));
    if let Some(updated) = app.stats_updated_at_ms {
        head = head.child(
            ui::row()
                .key("updated")
                .gap(Gap::Xs)
                .align(Align::Baseline)
                .child(
                    ui::text("Updated".to_string())
                        .key("label")
                        .tone(Tone::Muted),
                )
                .child(
                    ui::elapsed()
                        .key("age")
                        .age(now.saturating_sub(updated) as i64)
                        .format(ElapsedFormat::Short),
                )
                .child(
                    ui::text("ago".to_string())
                        .key("suffix")
                        .tone(Tone::Muted),
                ),
        );
    }
    head = head.child(panel_action(
        "refresh",
        "Refresh",
        "Refresh  r".to_string(),
        vec!["r"],
        Msg::RefreshStats,
    ));
    let stats = ui::row()
        .key("stats")
        .role("omp.usage.stats")
        .gap(Gap::Lg)
        .prop("wrap", true)
        .children(vec![
            stat_tile(
                "cost",
                "Session cost",
                format!("${:.2}", app.cost),
                format!(
                    "{} prompts · {} replies",
                    app.user_messages, app.assistant_messages
                ),
            ),
            stat_tile(
                "tokens",
                "Tokens",
                compact_count(total_tokens),
                format!(
                    "in {} · out {}",
                    compact_count(app.input_tokens),
                    compact_count(app.output_tokens)
                ),
            ),
            stat_tile(
                "cache",
                "Cache",
                compact_count(app.cache_read + app.cache_write),
                format!(
                    "read {} · write {}",
                    compact_count(app.cache_read),
                    compact_count(app.cache_write)
                ),
            ),
            stat_tile(
                "context",
                "Context",
                format!("{:.0}%", app.context_percent()),
                format!(
                    "{} of {}",
                    compact_count(app.context_tokens),
                    compact_count(app.context_window)
                ),
            ),
        ]);
    let context_head = ui::row()
        .key("context-head")
        .role("omp.usage.section")
        .gap(Gap::Sm)
        .align(Align::Center)
        .child(
            ui::text("Context".to_string())
                .role("omp.usage.section.title")
                .tone(Tone::Muted),
        )
        .child(ui::spacer().grow(1.0))
        .child(
            ui::text(format!(
                "{} · {} tool calls",
                model_summary(app),
                app.tool_calls
            ))
            .role("omp.usage.section.meta")
            .tone(Tone::Muted),
        );
    let context = ui::col()
        .key("context")
        .role("omp.usage.quota")
        .gap(Gap::Sm)
        .child(context_head)
        .child(
            ui::meter()
                .key("context-meter")
                .style(MeterStyle::Bar)
                .value((app.context_percent() / 100.0).clamp(0.0, 1.0))
                .label(format!("{:.0}%", app.context_percent()))
                .total(compact_count(app.context_window)),
        );
    let session = ui::col()
        .key("session")
        .role("omp.usage.section")
        .gap(Gap::Sm)
        .child(
            ui::text("Session".to_string())
                .role("omp.usage.section.title")
                .tone(Tone::Muted),
        )
        .child(
            ui::kv()
                .key("session-facts")
                .item("Model", app.model.clone())
                .item("Provider", provider_label(&app.provider))
                .item("Thinking", app.thinking.clone())
                .item(
                    "Session",
                    app.session_name
                        .clone()
                        .unwrap_or_else(|| app.session_id.clone()),
                )
                .item("Workspace", app.cwd.clone()),
        );
    let actions = ui::row()
        .key("actions")
        .role("omp.actions")
        .gap(Gap::Sm)
        .align(Align::Center)
        .child(ui::spacer().grow(1.0))
        .child(panel_action(
            "close",
            "Close",
            "Close  esc".to_string(),
            vec!["esc"],
            Msg::CloseOverlay,
        ));
    let body = ui::col()
        .key("usage-body")
        .role("omp.usage.body")
        .gap(Gap::Lg)
        .child(head)
        .child(stats)
        .child(context)
        .child(session)
        .child(actions);
    ui::overlay()
        .key("usage")
        .role("omp.overlay.usage")
        .anchor(Anchor::Center)
        .head("Usage")
        .size(OverlaySize::Lg)
        .prop("modal", true)
        .child(body)
        .into()
}

fn model_summary(app: &App) -> String {
    if app.provider.is_empty() {
        app.model.clone()
    } else {
        format!("{} · {}", app.model, provider_label(&app.provider))
    }
}

fn context_overlay(app: &App) -> Node<Msg> {
    let meter = ui::meter()
        .key("context-meter")
        .style(MeterStyle::Bar)
        .value((app.context_percent() / 100.0).clamp(0.0, 1.0))
        .label(format!("{:.0}%", app.context_percent()))
        .total(compact_count(app.context_window));
    let facts = ui::kv()
        .key("facts")
        .item("Model", app.model.clone())
        .item("Provider", provider_label(&app.provider))
        .item("Thinking", app.thinking.clone())
        .item(
            "Used",
            format!("{} tokens", group_thousands(app.context_tokens)),
        )
        .item(
            "Window",
            format!("{} tokens", group_thousands(app.context_window)),
        )
        .item(
            "Remaining",
            format!(
                "{} tokens",
                group_thousands(app.context_window.saturating_sub(app.context_tokens))
            ),
        )
        .item(
            "Auto-compact",
            if app.auto_compaction { "on" } else { "off" },
        )
        .item(
            "Session",
            app.session_name
                .clone()
                .unwrap_or_else(|| app.session_id.clone()),
        )
        .item("Workspace", app.cwd.clone());
    let actions = ui::row()
        .key("actions")
        .role("omp.actions")
        .gap(Gap::Sm)
        .align(Align::Center)
        .child(ui::spacer().grow(1.0))
        .child(panel_action(
            "close",
            "Close",
            "Close  esc".to_string(),
            vec!["esc"],
            Msg::CloseOverlay,
        ));
    let body = ui::col()
        .key("context-body")
        .gap(Gap::Lg)
        .child(meter)
        .child(facts)
        .child(actions);
    ui::overlay()
        .key("context")
        .role("omp.overlay.context")
        .anchor(Anchor::Center)
        .head("Context")
        .size(OverlaySize::Lg)
        .prop("modal", true)
        .child(body)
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
    let body = ui::col()
        .key("help-body")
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
        .child(
            ui::row()
                .key("actions")
                .role("omp.actions")
                .gap(Gap::Sm)
                .align(Align::Center)
                .child(ui::spacer().grow(1.0))
                .child(panel_action(
                    "close",
                    "Close",
                    "Close  esc".to_string(),
                    vec!["esc"],
                    Msg::CloseOverlay,
                )),
        );
    ui::overlay()
        .key("help")
        .role("omp.overlay.hotkeys")
        .anchor(Anchor::Center)
        .head("Commands")
        .size(OverlaySize::Lg)
        .prop("modal", true)
        .child(body)
        .into()
}
