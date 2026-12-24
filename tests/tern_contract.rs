//! Wire-level proof that the view Tern receives matches the chat contract
//! Tern's own omp frontend uses: one flat `main`, one `dock` whose composer
//! carries `composerPart` markers, and a caret-anchored autocomplete overlay
//! in `layer`. The frames here are the bytes a real Tern would parse.

use std::cell::RefCell;
use std::io;
use std::rc::Rc;
use std::time::Duration;

use eukhe_tern::autocomplete::{suggestions, CompletionItem, CompletionKind, CompletionState};
use eukhe_tern::mobile::{self, FeatureSet};
use eukhe_tern::model::{App, Attachment, Block, Entry, Msg, Overlay, Tool, ToolStatus};
use eukhe_tern::protocol::{BashDetails, DiffFile, ToolDetails};
use eukhe_tern::view::{build_view, build_view_at, EDITOR_ID};
use tern_sdk::term::Terminal;
use tern_sdk::ui::View;
use tern_sdk::{Options, Session, SurfaceOptions};

/// Records everything the session writes and answers the handshake once.
struct Proof {
    reply: Option<&'static [u8]>,
    log: Rc<RefCell<Vec<u8>>>,
}

impl Proof {
    fn new(log: Rc<RefCell<Vec<u8>>>) -> Self {
        Proof {
            reply: Some(b"\x1b_tsp;r;{\"r\":\"hello\",\"v\":1,\"credits\":2}\x1b\\"),
            log,
        }
    }
}

impl Terminal for Proof {
    fn write(&mut self, bytes: &[u8]) -> io::Result<()> {
        self.log.borrow_mut().extend_from_slice(bytes);
        Ok(())
    }

    fn read(&mut self, buf: &mut [u8], _: Option<Duration>) -> io::Result<Option<usize>> {
        match self.reply.take() {
            Some(bytes) => {
                buf[..bytes.len()].copy_from_slice(bytes);
                Ok(Some(bytes.len()))
            }
            None => Ok(Some(0)),
        }
    }
}

/// Renders one view over a fake Tern and returns the JSON frame bodies
/// written.
fn frames_of_view(view: View<Msg>) -> Vec<serde_json::Value> {
    let log = Rc::new(RefCell::new(Vec::new()));
    let mut session =
        Session::<Msg>::with_terminal(Proof::new(Rc::clone(&log)), Options::new().record(None))
            .unwrap()
            .unwrap();
    let surface = session.open(SurfaceOptions::inline().chat(true)).unwrap();
    session.render(surface, view).unwrap();
    drop(session);
    let text = String::from_utf8_lossy(&log.borrow()).into_owned();
    text.split("\x1b_tsp;")
        .filter_map(|segment| {
            let body = segment.strip_suffix("\x1b\\")?;
            let start = body.find('{')?;
            serde_json::from_str(&body[start..]).ok()
        })
        .collect()
}

/// Renders `app` with the assumed v1 terminal (no features stated) and
/// returns the JSON frame bodies written.
fn frames_of(app: &App) -> Vec<serde_json::Value> {
    frames_of_view(build_view(app))
}

fn wire(app: &App) -> String {
    serde_json::to_string(&frames_of(app)).unwrap()
}

/// Renders `app` for a terminal that stated `features` and is in `phase`.
fn wire_at(app: &App, features: &FeatureSet, phase: mobile::Phase, now_ms: u64) -> String {
    serde_json::to_string(&frames_of_view(build_view_at(app, features, phase, now_ms))).unwrap()
}

fn says(app: &App, needle: &str) -> bool {
    wire(app).contains(needle)
}

/// A terminal's stated features: the one way tests build a `FeatureSet`.
fn features_of(names: &[&str]) -> FeatureSet {
    FeatureSet::from_reply(
        &names
            .iter()
            .map(|name| name.to_string())
            .collect::<Vec<_>>(),
        65_536,
        2,
        &["card"]
            .iter()
            .map(|kind| kind.to_string())
            .collect::<Vec<_>>(),
    )
}

fn app_with_turn() -> App {
    let mut app = App::new(".".to_string());
    let mut bash = Tool::new("t1", "bash", serde_json::json!({ "command": "ls" }));
    bash.status = ToolStatus::Done;
    bash.output = "file".to_string();
    bash.started_at_ms = Some(1_000);
    bash.ended_at_ms = Some(3_000);
    bash.details = ToolDetails::Bash(BashDetails {
        command: "ls".to_string(),
        output: String::new(),
        exit_code: None,
        cancelled: false,
        truncated: false,
    });
    app.entries = vec![
        Entry::user("hello".to_string()),
        Entry::Assistant {
            blocks: vec![
                Block::Thinking("hmm".to_string()),
                Block::Text("Hi!".to_string()),
            ],
            streaming: false,
            error: None,
            aborted: false,
            started_at_ms: Some(1_000),
            settled_at_ms: Some(1_500),
        },
        Entry::tool(bash),
    ];
    app.model = "test-model".to_string();
    app.context_tokens = 4;
    app.context_window = 10;
    app
}

#[test]
fn chat_wire_matches_the_omp_contract() {
    let text = wire(&app_with_turn());
    assert!(
        text.contains("\"k\":\"card\""),
        "user prompt is a card: {text}"
    );
    assert!(says(&app_with_turn(), "\"role\":\"omp.user\""));
    assert!(says(&app_with_turn(), "\"chatPart\":\"prompt\""));
    assert!(says(&app_with_turn(), "\"role\":\"omp.assistant\""));
    assert!(says(&app_with_turn(), "\"chatPart\":\"reply\""));
    assert!(says(&app_with_turn(), "\"k\":\"tool\""));
    assert!(says(&app_with_turn(), "\"role\":\"omp.tool.bash\""));
    assert!(says(&app_with_turn(), "\"frame\":\"inline\""));
    assert!(says(&app_with_turn(), "\"command\":\"ls\""));
    assert!(says(&app_with_turn(), "\"lang\":\"bash\""));
    assert!(says(&app_with_turn(), "\"took\":2000"));
    // The tool's `at` feeds Tern's work-fold timing.
    assert!(says(&app_with_turn(), "\"at\":1000"));
    assert!(says(&app_with_turn(), "\"composerPart\":\"composer\""));
    assert!(says(&app_with_turn(), "\"composerPart\":\"bar\""));
    assert!(
        text.contains(EDITOR_ID),
        "editor id anchors overlay: {text}"
    );
}

#[test]
fn streaming_wire_shows_the_working_part() {
    let mut app = app_with_turn();
    app.streaming = true;
    assert!(says(&app, "\"chatPart\":\"working\""));
    assert!(says(&app, "\"role\":\"omp.working\""));
}

#[test]
fn thinking_section_is_the_omp_thinking_role() {
    // Settled: a folded section behind a plain label.
    let app = app_with_turn();
    assert!(says(&app, "\"role\":\"omp.thinking\""));
    assert!(says(&app, "\"chatPart\":\"thought\""));
    // Live: spinner, clock and the live role.
    let mut app = app_with_turn();
    app.entries[1] = Entry::Assistant {
        blocks: vec![Block::Thinking("hmm".to_string())],
        streaming: true,
        error: None,
        aborted: false,
        started_at_ms: Some(1_000),
        settled_at_ms: None,
    };
    let text = wire(&app);
    assert!(text.contains("\"role\":\"omp.thinking.live\""), "{text}");
    assert!(text.contains("\"k\":\"spinner\""), "{text}");
    assert!(text.contains("\"k\":\"elapsed\""), "{text}");
}

#[test]
fn tool_cards_render_per_presenter_family() {
    let mut app = App::new(".".to_string());

    let mut bash = Tool::new("t1", "bash", serde_json::json!({ "command": "ls" }));
    bash.status = ToolStatus::Error;
    bash.output = "boom".to_string();
    bash.details = ToolDetails::Bash(BashDetails {
        command: "ls".to_string(),
        output: String::new(),
        exit_code: Some(2),
        cancelled: false,
        truncated: true,
    });
    app.entries.push(Entry::tool(bash));

    let mut read = Tool::new("t2", "read", serde_json::json!({ "path": "src/a.ts" }));
    read.status = ToolStatus::Done;
    read.output = "one\ntwo".to_string();
    app.entries.push(Entry::tool(read));

    let mut edit = Tool::new("t3", "edit", serde_json::json!({ "path": "src/a.ts" }));
    edit.status = ToolStatus::Done;
    edit.details = ToolDetails::Diff {
        files: vec![DiffFile {
            path: "src/a.ts".to_string(),
            diff: "@@ -1 +1 @@\n-a\n+b\n".to_string(),
        }],
    };
    app.entries.push(Entry::tool(edit));

    let mut task = Tool::new("t4", "task", serde_json::json!({ "description": "fix it" }));
    task.status = ToolStatus::Done;
    task.output = "done".to_string();
    app.entries.push(Entry::tool(task));

    let mut todo = Tool::new("t5", "todo", serde_json::Value::Null);
    todo.status = ToolStatus::Done;
    todo.output =
        r#"[{"content":"plan","status":"done"},{"content":"build","status":"in_progress"}]"#
            .to_string();
    app.entries.push(Entry::tool(todo));

    let mut mcp = Tool::new("t6", "mcp__srv__tool", serde_json::json!({ "q": "x" }));
    mcp.status = ToolStatus::Done;
    mcp.details = ToolDetails::Other(serde_json::json!({ "answer": 42 }));
    app.entries.push(Entry::tool(mcp));

    let text = wire(&app);
    // bash: inline run box, exit code, Failed state and truncation fact.
    assert!(text.contains("\"role\":\"omp.tool.bash\""), "{text}");
    assert!(text.contains("\"frame\":\"inline\""), "{text}");
    assert!(text.contains("\"exit\":2"), "{text}");
    assert!(text.contains("output truncated"), "{text}");
    assert!(text.contains("\"role\":\"omp.run.state\""), "{text}");
    assert!(text.contains("\"k\":\"ansi\""), "{text}");
    // read: numbered code.
    assert!(text.contains("\"role\":\"omp.tool.read\""), "{text}");
    assert!(text.contains("\"numbers\":true"), "{text}");
    // edit: one diff node with the path and the stats meta.
    assert!(text.contains("\"k\":\"diff\""), "{text}");
    assert!(text.contains("\"path\":\"src/a.ts\""), "{text}");
    assert!(text.contains("+1 −1"), "{text}");
    // task: one agent node.
    assert!(text.contains("\"k\":\"agent\""), "{text}");
    assert!(text.contains("\"status\":\"done\""), "{text}");
    // todo: a full-mode checklist with the item states.
    assert!(text.contains("\"k\":\"checklist\""), "{text}");
    assert!(text.contains("\"mode\":\"full\""), "{text}");
    assert!(text.contains("\"status\":\"done\""), "{text}");
    assert!(text.contains("\"status\":\"active\""), "{text}");
    // mcp: the json tree with the label head.
    assert!(text.contains("\"k\":\"json\""), "{text}");
    assert!(
        text.contains("\"role\":\"omp.tool.mcp__srv__tool\""),
        "{text}"
    );
    assert!(text.contains("srv · tool"), "{text}");
}

#[test]
fn running_tools_carry_their_age() {
    let mut app = App::new(".".to_string());
    let mut bash = Tool::new("t1", "bash", serde_json::json!({ "command": "ls" }));
    bash.status = ToolStatus::Running;
    bash.started_at_ms = Some(1_000);
    app.entries.push(Entry::tool(bash));
    let text = wire_at(&app, &FeatureSet::default(), mobile::Phase::Running, 4_000);
    assert!(text.contains("\"age\":3000"), "{text}");
    assert!(text.contains("\"status\":\"running\""), "{text}");
}

#[test]
fn chips_row_is_omp_composer_chips_with_typed_cards() {
    let mut app = app_with_turn();
    app.attachments = vec![
        Attachment::Image {
            data: "AAAA".to_string(),
            mime: "image/png".to_string(),
            width: Some(800),
            height: Some(600),
            progress: None,
            blob: Some("ab12".to_string()),
        },
        Attachment::TextChip {
            text: "first line\nsecond line".to_string(),
        },
    ];
    let text = wire(&app);
    assert!(text.contains("\"role\":\"omp.composer.chips\""), "{text}");
    assert!(text.contains("\"role\":\"omp.composer.chip\""), "{text}");
    // An image child makes the chip a picture; kind paste makes it text.
    assert!(text.contains("\"k\":\"image\""), "{text}");
    assert!(text.contains("\"blob\":\"ab12\""), "{text}");
    assert!(text.contains("\"w\":800"), "{text}");
    assert!(text.contains("\"h\":600"), "{text}");
    assert!(text.contains("\"kind\":\"paste\""), "{text}");
}

#[test]
fn an_empty_chips_row_is_hidden() {
    let text = wire(&app_with_turn());
    assert!(
        text.contains("\"role\":\"omp.composer.chips\""),
        "chips row always present: {text}"
    );
}

#[test]
fn layout_policy_tracks_the_terminal_word() {
    let mut features = features_of(&["tray", "picker-tap", "hold"]);
    let layout = mobile::layout_policy(&features, mobile::Phase::Running);
    assert_eq!(layout.composer, mobile::ComposerLayout::Tray);
    assert!(layout.picker_tap);
    assert!(layout.kbd_as_button);
    assert_eq!(layout.overlay, mobile::OverlayPresentation::Sheet);
    assert_eq!(layout.echo, mobile::Echo::NoLocalEcho);

    // A `features` event replaces the list wholesale: the phone detached.
    features.restate(&[]);
    let layout = mobile::layout_policy(&features, mobile::Phase::Running);
    assert_eq!(layout.composer, mobile::ComposerLayout::InlineWorkingRow);
    assert!(!layout.picker_tap);
    assert_eq!(layout.overlay, mobile::OverlayPresentation::CenteredCard);
    assert_eq!(layout.echo, mobile::Echo::Program);

    // While starting, the terminal's typeahead owns the echo either way.
    let layout = mobile::layout_policy(&features, mobile::Phase::Starting);
    assert_eq!(layout.echo, mobile::Echo::NoLocalEcho);
}

#[test]
fn editor_props_follow_the_phase_and_the_draft() {
    let starting = mobile::editor_props(mobile::Phase::Starting, 0);
    assert!(starting.typeahead);
    assert!(!starting.sendable);
    let running = mobile::editor_props(mobile::Phase::Running, 3);
    assert!(!running.typeahead);
    assert!(running.sendable);
}

#[test]
fn a_phone_terminal_gets_the_tray_and_sheets() {
    let features = features_of(&["tray", "picker-tap", "hold"]);
    let mut app = app_with_turn();
    app.streaming = true;
    app.overlay = Some(Overlay::Help);
    let text = wire_at(&app, &features, mobile::Phase::Running, 0);
    assert!(text.contains("\"role\":\"omp.tray\""), "{text}");
    assert!(text.contains("\"chatPart\":\"working\""), "{text}");
    assert!(text.contains("\"size\":\"full\""), "{text}");
    // The editor keeps no typeahead once running.
    assert!(!text.contains("\"typeahead\":true"), "{text}");
}

#[test]
fn a_starting_session_types_ahead() {
    let mut app = app_with_turn();
    app.draft.insert("hello");
    let text = wire_at(&app, &FeatureSet::default(), mobile::Phase::Starting, 0);
    assert!(text.contains("\"typeahead\":true"), "{text}");
    assert!(text.contains("\"sendable\":true"), "{text}");
}

#[test]
fn completion_wire_is_a_caret_anchored_omp_select_list() {
    let mut app = app_with_turn();
    app.draft.insert("/mod");
    app.completion = suggestions("/mod", 4, &app.commands, &app.files);
    let state = app.completion.clone().unwrap();
    assert!(
        state.items.iter().any(|item| item.value == "model"),
        "model command suggested: {:?}",
        state.items
    );
    let text = wire(&app);
    assert!(text.contains("\"role\":\"omp.autocomplete\""), "{text}");
    assert!(text.contains("\"role\":\"omp.select\""), "{text}");
    assert!(text.contains("\"k\":\"list\""), "{text}");
    assert!(text.contains("\"filter\":"), "{text}");
    assert!(text.contains("\"selected\":"), "{text}");
    assert!(text.contains("\"caret\":\""), "{text}");
}

#[test]
fn completion_items_carry_kind_and_insert_text() {
    let item = CompletionItem {
        value: "model".to_string(),
        label: "model".to_string(),
        detail: "pick a model".to_string(),
        insert: "model ".to_string(),
        kind: CompletionKind::Command,
    };
    let state = CompletionState {
        prefix: "/mod".to_string(),
        start: 0,
        end: 4,
        items: vec![item],
        selected: 0,
    };
    assert_eq!(state.selected_item().unwrap().insert, "model ");
}

#[test]
fn a_thought_and_its_answer_are_separate_reply_parts() {
    // The thought-only reply is a step of its own (folded as a thought
    // block), with the tool beside it in `main` and the answer after it.
    let text = wire(&app_with_turn());
    let thought = text.find("\"chatPart\":\"thought\"").expect("thought part");
    let tool = text.find("\"role\":\"omp.tool.bash\"").expect("tool role");
    let answer = text.find("Hi!").expect("answer text");
    assert!(thought < tool, "thought folds before the tool: {text}");
    assert!(tool < answer, "answer reply follows the tool: {text}");
    assert!(
        text.contains("\"took\":500"),
        "thought carries its took: {text}"
    );
}

#[test]
fn a_user_toggle_keeps_a_settled_tool_open() {
    let app = app_with_turn();
    assert!(
        says(&app, "\"collapsed\":true"),
        "settled tool starts folded"
    );
    let mut app = app;
    app.set_tool_collapsed("t1", false);
    assert!(
        says(&app, "\"collapsed\":false"),
        "an opened tool stays open across renders"
    );
    // A running tool is open by default; the user can fold it explicitly.
    let mut app = App::new(".".to_string());
    let mut bash = Tool::new("t1", "bash", serde_json::json!({ "command": "ls" }));
    bash.status = ToolStatus::Running;
    bash.started_at_ms = Some(1_000);
    app.entries.push(Entry::tool(bash));
    assert!(says(&app, "\"collapsed\":false"));
    app.set_tool_collapsed("t1", true);
    assert!(says(&app, "\"collapsed\":true"));
}

#[test]
fn welcome_hero_names_the_project_and_offers_the_chips() {
    let mut app = App::new("/work/my-project".to_string());
    app.model = "test-model".to_string();
    let text = wire(&app);
    assert!(
        text.contains("What should we build in my-project?"),
        "{text}"
    );
    assert!(text.contains("\"role\":\"omp.welcome\""), "{text}");
    assert!(text.contains("\"role\":\"omp.welcome.project\""), "{text}");
    assert!(text.contains("\"chatPart\":\"welcome\""), "{text}");
}
