use eukhe_tern::{
    app,
    mobile::{self, FeatureSet},
    model, paste,
    paste::PasteController,
    protocol::Frame,
    rpc::Rpc,
    view,
};

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use app::{
    apply_frame, apply_native_edit, apply_paste, handle_key, handle_msg, initial_commands,
    submit_text, undo_draft, PasteAction,
};
use model::{App, Attachment, Msg};
use tern_sdk::wire::{feature, Event, Font};
use tern_sdk::{Input, Options, Session, SurfaceOptions};
use view::{build_view_at, EDITOR_ID};

fn main() {
    if let Err(error) = run() {
        eprintln!("eukhe-tern: {error}");
        std::process::exit(1);
    }
}

fn run() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|arg| arg == "--help" || arg == "-h") {
        print_help();
        return Ok(());
    }
    let options = Options::new()
        .app("eukhe-tern")
        .version(env!("CARGO_PKG_VERSION"))
        .feature(feature::EDIT)
        .feature(feature::UNDO)
        .feature(feature::SEND);
    let mut session = Session::<Msg>::connect(options)
        .map_err(|error| format!("failed to connect to Tern: {error}"))?
        .ok_or_else(|| {
            "Tern Surface Protocol is not available here; run eukhe-tern inside a Tern pane"
                .to_string()
        })?;
    // The hello reply's word, read once; every later `features` event
    // restates it below. The one place the session's capabilities become
    // the app's FeatureSet.
    let (reply_features, apc, credits, kinds) = {
        let caps = session.caps();
        (
            caps.features.clone(),
            caps.apc,
            caps.credits,
            caps.kinds.clone(),
        )
    };
    let mut features = FeatureSet::from_reply(&reply_features, apc, credits, &kinds);
    let waker = session.waker();
    let mut rpc = Rpc::start(&args, waker)?;
    let surface = session
        .open(
            SurfaceOptions::inline()
                .chat(true)
                .font(Font::Sans)
                .title("eukhe")
                .role("eukhe.session")
                .closable(true),
        )
        .map_err(|error| format!("failed to open Tern surface: {error}"))?;
    let cwd = std::env::current_dir()
        .map(|path| path.display().to_string())
        .unwrap_or_else(|_| ".".to_string());
    let mut app = App::new(cwd);
    if let Err(error) = session.stylesheet(surface, "theme", Some(eukhe_tern::theme::STYLESHEET)) {
        app.set_note(format!("failed to install stylesheet: {error}"));
    }
    // The session is starting until the first `get_state` lands; the phase
    // is what turns the editor's `typeahead` off.
    let mut phase = mobile::Phase::Starting;
    // The one paste controller; every OSC 5522 body folds through it.
    let mut paste_controller = PasteController::new();
    if let Err(error) = initial_commands(&mut rpc) {
        let _ = session.close();
        return Err(error);
    }
    session
        .render(surface, build_view_at(&app, &features, phase, now_ms()))
        .map_err(|error| format!("failed to render: {error}"))?;
    app.dirty = false;
    session
        .focus(surface, Some(EDITOR_ID))
        .map_err(|error| format!("failed to focus editor: {error}"))?;
    // Enhanced paste rides DEC mode 5522, not the TSP handshake: on while
    // the composer is up, off when it goes away.
    session
        .write_raw(paste::enable().as_bytes())
        .map_err(|error| format!("failed to enable enhanced paste: {error}"))?;
    let surface_id = session.surface_id(surface).to_string();
    loop {
        drain_events(&mut app, &rpc);
        if phase == mobile::Phase::Starting && app.model != "no model" {
            phase = mobile::Phase::Running;
            app.dirty = true;
        }
        if app.dirty {
            session
                .render(surface, build_view_at(&app, &features, phase, now_ms()))
                .map_err(|error| format!("failed to render: {error}"))?;
            app.dirty = false;
        }
        if app.quit {
            break;
        }
        let timeout = if session.waker().is_some() {
            None
        } else {
            Some(Duration::from_millis(16))
        };
        match session.next(timeout) {
            Ok(Some(Input::Key(key))) => handle_key(&mut rpc, &mut app, &key),
            Ok(Some(Input::Msg(msg, _))) => handle_msg(&mut rpc, &mut app, msg),
            Ok(Some(Input::Event(Event::Edit(edit)))) => {
                apply_native_edit(&mut app, &edit);
            }
            Ok(Some(Input::Event(Event::Undo(_)))) => {
                undo_draft(&mut app);
            }
            Ok(Some(Input::Event(Event::Send(send)))) => {
                submit_text(&mut rpc, &mut app, send.text);
            }
            Ok(Some(Input::Event(Event::Toggle(toggle)))) => {
                if toggle.sf.as_deref().is_none_or(|sf| sf == surface_id) {
                    // A tool card in `main` carries its tool id as `key`, so
                    // Tern's node id is `main.<key>`. Nested toggles (an
                    // agent row inside a tool body) have a longer path and
                    // must not flip the outer card.
                    let key = toggle.key.as_ref().and_then(|value| value.as_str());
                    if let Some(key) = key.filter(|key| toggle.id == format!("main.{key}")) {
                        let collapsed = toggle.open.map_or(toggle.collapsed, |open| !open);
                        handle_msg(
                            &mut rpc,
                            &mut app,
                            Msg::ToggleTool {
                                id: key.to_string(),
                                collapsed,
                            },
                        );
                    }
                }
            }
            Ok(Some(Input::Event(Event::Features(features_event)))) => {
                // The list replaces the reply's wholesale; a phone
                // attaching or detaching changes it mid-session.
                features.restate(&features_event.features);
                app.dirty = true;
            }
            Ok(Some(Input::Event(Event::Gone(gone)))) => {
                if gone.sf.as_deref() == Some(surface_id.as_str())
                    || gone.ids.iter().any(|id| id == &surface_id)
                {
                    break;
                }
                app.dirty = true;
            }
            Ok(Some(Input::Event(Event::Error(error)))) => {
                app.set_note(format!("Tern: {}", error.msg));
            }
            Ok(Some(Input::Event(Event::Resize(_) | Event::Theme(_) | Event::Motion(_)))) => {
                app.dirty = true;
            }
            Ok(Some(Input::Event(_))) => {}
            Ok(Some(Input::Clipboard(bytes))) => {
                match apply_paste(&mut app, &mut paste_controller, &bytes) {
                    PasteAction::None => {}
                    PasteAction::Write(raw) => {
                        if let Err(error) = session.write_raw(raw.as_bytes()) {
                            app.set_note(format!("failed to read the clipboard: {error}"));
                        }
                    }
                    PasteAction::Note(note) => app.set_note(note),
                }
                register_blobs(&mut session, &mut app);
            }
            Ok(None) => {}
            Err(error) => {
                let message = format!("Tern connection failed: {error}");
                let _ = session.close();
                return Err(message);
            }
        }
    }
    let _ = session.write_raw(paste::disable().as_bytes());
    session
        .close()
        .map_err(|error| format!("failed to close Tern surface: {error}"))?;
    Ok(())
}

/// Registers every landed image attachment's bytes with the session once
/// and records the returned blob id on the chip — the fact the view reads
/// to draw its `image` child.
fn register_blobs(session: &mut Session<Msg>, app: &mut App) {
    let mut failed = false;
    for attachment in app.attachments.iter_mut() {
        let Attachment::Image {
            data, mime, blob, ..
        } = attachment
        else {
            continue;
        };
        // In-flight chips have no bytes yet; already-registered ones carry
        // their id.
        if blob.is_some() || data.is_empty() {
            continue;
        }
        match paste::b64_decode(data.as_bytes()) {
            Ok(bytes) => match session.blob(bytes, Some(mime.as_str())) {
                Ok(id) => *blob = Some(id),
                Err(_) => failed = true,
            },
            // Not base64: the paste fold landed something it cannot have.
            Err(_) => failed = true,
        }
    }
    if failed {
        app.set_note("failed to attach an image".to_string());
    }
}

fn drain_events(app: &mut App, rpc: &Rpc) {
    let now_ms = now_ms();
    while let Ok(message) = rpc.events().try_recv() {
        match message {
            Some(line) => {
                trace_frame(&line);
                if let Some(frame) = Frame::parse(&line) {
                    apply_frame(app, frame, now_ms);
                }
            }
            None => {
                app.quit = true;
                app.set_note("eukhe backend disconnected".to_string());
            }
        }
    }
}

/// Appends one backend line to the trace file when `EUKHE_TERN_TRACE` names
/// one. The proof uses it to see the frames the backend really sent.
fn trace_frame(line: &str) {
    let Ok(path) = std::env::var("EUKHE_TERN_TRACE") else {
        return;
    };
    use std::io::Write as _;
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
    {
        let _ = writeln!(file, "{line}");
    }
}
/// The wall clock, one reading per batch or render.
fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_millis() as u64)
        .unwrap_or(0)
}

fn print_help() {
    println!("eukhe-tern - Tern Surface Protocol native chat frontend for Eukhe");
    println!("usage: eukhe-tern [EUKHE ARGS...]");
    println!("Run inside a Tern pane. Arguments are passed to `eukhe --mode rpc`.");
}
