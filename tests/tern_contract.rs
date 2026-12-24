//! Wire-level proof that the view Tern receives matches the chat contract
//! Tern's own omp frontend uses: one flat `main`, one `dock` whose composer
//! carries `composerPart` markers, and a caret-anchored autocomplete overlay
//! in `layer`. The frames here are the bytes a real Tern would parse.

use std::cell::RefCell;
use std::io;
use std::rc::Rc;
use std::time::Duration;

use eukhe_tern::autocomplete::{suggestions, CompletionItem, CompletionKind, CompletionState};
use eukhe_tern::model::{App, Block, Entry, Msg, Tool, ToolStatus};
use eukhe_tern::view::{build_view, EDITOR_ID};
use tern_sdk::term::Terminal;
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

/// Renders `app` over a fake Tern and returns the JSON frame bodies written.
fn frames_of(app: &App) -> Vec<serde_json::Value> {
    let log = Rc::new(RefCell::new(Vec::new()));
    let mut session =
        Session::<Msg>::with_terminal(Proof::new(Rc::clone(&log)), Options::new().record(None))
            .unwrap()
            .unwrap();
    let surface = session.open(SurfaceOptions::inline().chat(true)).unwrap();
    session.render(surface, build_view(app)).unwrap();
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

fn wire(app: &App) -> String {
    serde_json::to_string(&frames_of(app)).unwrap()
}

fn says(app: &App, needle: &str) -> bool {
    wire(app).contains(needle)
}

fn app_with_turn() -> App {
    let mut app = App::new(".".to_string());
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
        },
        Entry::tool(Tool {
            id: "t1".to_string(),
            name: "bash".to_string(),
            args: "ls".to_string(),
            status: ToolStatus::Done,
            output: "file".to_string(),
            error: false,
        }),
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
    assert!(says(&app_with_turn(), "\"chatPart\":\"prompt\""));
    assert!(says(&app_with_turn(), "\"chatPart\":\"reply\""));
    assert!(says(&app_with_turn(), "\"k\":\"tool\""));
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
