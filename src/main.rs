use eukhe_tern::{
    app,
    mobile::{self, FeatureSet},
    model, paste,
    paste::PasteController,
    protocol::Frame,
    rpc::{binary, Rpc},
    view,
};

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use app::{
    apply_frame, apply_native_edit, apply_paste, handle_key, handle_msg, initial_commands,
    refresh_stats_if_needed, submit_text, undo_draft, PasteAction,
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
    if let Some(dir) = cwd_from_args(&args) {
        let _ = std::env::set_current_dir(dir);
    }
    let options = Options::new()
        .app("eukhe-tern")
        .version(env!("CARGO_PKG_VERSION"))
        .feature(feature::EDIT)
        .feature(feature::UNDO)
        .feature(feature::SEND);
    let mut session =
        match Session::<Msg>::connect(options) {
            Ok(Some(session)) => session,
            Ok(None) | Err(_) if should_fallback() => return fallback_tui(&args),
            Ok(None) => return Err(
                "Tern Surface Protocol is not available here; run eukhe-tern inside a Tern pane"
                    .to_string(),
            ),
            Err(error) => return Err(format!("failed to connect to Tern: {error}")),
        };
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
    let mut phase = mobile::Phase::Starting;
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
    let mut editor_focused = true;
    session
        .write_raw(paste::enable().as_bytes())
        .map_err(|error| format!("failed to enable enhanced paste: {error}"))?;
    report_dir(&mut session, std::path::Path::new(&app.cwd));
    let surface_id = session.surface_id(surface).to_string();
    loop {
        drain_events(&mut app, &mut rpc);
        refresh_stats_if_needed(&mut rpc, &mut app);
        if phase == mobile::Phase::Starting && app.model != "no model" {
            phase = mobile::Phase::Running;
            app.dirty = true;
        }
        let wants_editor_focus = app.overlay.is_none();
        if wants_editor_focus != editor_focused {
            editor_focused = wants_editor_focus;
            session
                .focus(surface, wants_editor_focus.then_some(EDITOR_ID))
                .map_err(|error| format!("failed to update focus: {error}"))?;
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
                if app.overlay.is_none() {
                    apply_native_edit(&mut app, &edit);
                }
            }
            Ok(Some(Input::Event(Event::Undo(_)))) => {
                if app.overlay.is_none() {
                    undo_draft(&mut app);
                }
            }
            Ok(Some(Input::Event(Event::Send(send)))) => {
                if app.overlay.is_none() {
                    submit_text(&mut rpc, &mut app, send.text);
                }
            }
            Ok(Some(Input::Event(Event::Action(action)))) => {
                if action.act == "session.move" {
                    if let Some(dir) = action.value.as_ref().and_then(|value| value.as_str()) {
                        if move_backend(&args, &mut rpc, &mut app, dir, session.waker()) {
                            report_dir(&mut session, std::path::Path::new(dir));
                        }
                    }
                }
            }
            Ok(Some(Input::Event(Event::Toggle(toggle)))) => {
                if toggle.sf.as_deref().is_none_or(|sf| sf == surface_id) {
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

fn should_fallback() -> bool {
    std::env::var("EUKHE_TERN_ACTIVE").as_deref() == Ok("1")
        || std::env::var("TERM_PROGRAM").is_ok_and(|value| value.eq_ignore_ascii_case("tern"))
}

fn fallback_tui(args: &[String]) -> Result<(), String> {
    let mut command = std::process::Command::new(binary());
    command.args(args).env("TERN_TSP", "0");
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt as _;
        let error = command.exec();
        Err(format!("failed to start eukhe: {error}"))
    }
    #[cfg(not(unix))]
    {
        let status = command
            .status()
            .map_err(|error| format!("failed to start eukhe: {error}"))?;
        std::process::exit(status.code().unwrap_or(1));
    }
}

fn cwd_from_args(args: &[String]) -> Option<std::path::PathBuf> {
    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        if arg == "--cwd" {
            return iter.next().map(std::path::PathBuf::from);
        }
        if let Some(value) = arg.strip_prefix("--cwd=") {
            return Some(std::path::PathBuf::from(value));
        }
    }
    None
}

fn report_dir(session: &mut Session<Msg>, dir: &std::path::Path) {
    let Some(text) = dir.to_str() else {
        return;
    };
    let normalized = if text.starts_with('/') {
        text.to_string()
    } else {
        format!("/{}", text.replace('\\', "/"))
    };
    let mut url = String::from("file://");
    for byte in normalized.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'/' | b'-' | b'.' | b'_' | b'~' => {
                url.push(byte as char);
            }
            other => url.push_str(&format!("%{other:02X}")),
        }
    }
    let _ = session.write_raw(format!("\x1b]7;{url}\x07").as_bytes());
}

fn move_backend(
    args: &[String],
    rpc: &mut Rpc,
    app: &mut App,
    dir: &str,
    waker: Option<tern_sdk::Waker>,
) -> bool {
    let current = std::env::current_dir().ok();
    if current.as_deref() == Some(std::path::Path::new(dir)) {
        return false;
    }
    if let Err(error) = std::env::set_current_dir(dir) {
        app.set_note(format!("cannot move to {dir}: {error}"));
        app.dirty = true;
        return false;
    }
    let resume = app.session_file.clone();
    let moved_args = args_for_move(args, dir, resume.as_deref());
    let next = match Rpc::start(&moved_args, waker) {
        Ok(next) => next,
        Err(error) => {
            app.set_note(error);
            app.dirty = true;
            return false;
        }
    };
    *rpc = next;
    app.apply_move(dir.to_string(), resume.is_none());
    if let Err(error) = initial_commands(rpc) {
        app.set_note(error);
    }
    app.dirty = true;
    true
}

fn args_for_move(args: &[String], dir: &str, resume: Option<&str>) -> Vec<String> {
    let mut moved = Vec::new();
    let mut iter = args.iter().peekable();
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--cwd" => {
                iter.next();
            }
            "--resume" | "-r" | "--fork" => {
                if iter.peek().is_some_and(|next| !next.starts_with('-')) {
                    iter.next();
                }
            }
            "--continue" | "-c" => {}
            _ if arg.starts_with("--cwd=")
                || arg.starts_with("--resume=")
                || arg.starts_with("--fork=") => {}
            _ => moved.push(arg.clone()),
        }
    }
    if let Some(path) = resume {
        moved.push("--resume".to_string());
        moved.push(path.to_string());
    }
    moved.push("--cwd".to_string());
    moved.push(dir.to_string());
    moved
}

fn register_blobs(session: &mut Session<Msg>, app: &mut App) {
    let mut failed = false;
    for attachment in app.attachments.iter_mut() {
        let Attachment::Image {
            data, mime, blob, ..
        } = attachment
        else {
            continue;
        };
        if blob.is_some() || data.is_empty() {
            continue;
        }
        match paste::b64_decode(data.as_bytes()) {
            Ok(bytes) => match session.blob(bytes, Some(mime.as_str())) {
                Ok(id) => *blob = Some(id),
                Err(_) => failed = true,
            },
            Err(_) => failed = true,
        }
    }
    if failed {
        app.set_note("failed to attach an image".to_string());
    }
}

fn drain_events(app: &mut App, rpc: &mut Rpc) {
    let now_ms = now_ms();
    while let Ok(message) = rpc.events().try_recv() {
        match message {
            Some(line) => {
                trace_frame(&line);
                if let Some(frame) = Frame::parse(&line) {
                    apply_frame(rpc, app, frame, now_ms);
                }
            }
            None => {
                app.quit = true;
                app.set_note("eukhe backend disconnected".to_string());
            }
        }
    }
}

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
