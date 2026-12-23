mod app;
mod autocomplete;
mod editor;
mod model;
mod protocol;
mod rpc;
mod view;

use std::time::Duration;

use app::{
    apply_frame, apply_native_edit, handle_key, handle_msg, initial_commands, submit_text,
    undo_draft,
};
use model::{App, Msg};
use protocol::Frame;
use rpc::Rpc;
use tern_sdk::wire::{feature, Event, Font};
use tern_sdk::{Input, Options, Session, SurfaceOptions};
use view::{build_view, EDITOR_ID};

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
    let waker = session.waker();
    let rpc = Rpc::start(&args, waker)?;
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
    let mut app = App::new(rpc, cwd);
    if let Err(error) = initial_commands(&mut app.rpc) {
        let _ = session.close();
        return Err(error);
    }
    session
        .render(surface, build_view(&app))
        .map_err(|error| format!("failed to render: {error}"))?;
    app.dirty = false;
    session
        .focus(surface, Some(EDITOR_ID))
        .map_err(|error| format!("failed to focus editor: {error}"))?;
    let surface_id = session.surface_id(surface).to_string();
    loop {
        drain_events(&mut app);
        if app.dirty {
            session
                .render(surface, build_view(&app))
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
            Ok(Some(Input::Key(key))) => handle_key(&mut app, &key),
            Ok(Some(Input::Msg(msg, _))) => handle_msg(&mut app, msg),
            Ok(Some(Input::Event(Event::Edit(edit)))) => {
                apply_native_edit(&mut app, &edit);
            }
            Ok(Some(Input::Event(Event::Undo(_)))) => {
                undo_draft(&mut app);
            }
            Ok(Some(Input::Event(Event::Send(send)))) => {
                submit_text(&mut app, send.text);
            }
            Ok(Some(Input::Event(Event::Gone(gone)))) => {
                if gone.sf.as_deref() == Some(surface_id.as_str())
                    || gone.ids.iter().any(|id| id == &surface_id)
                {
                    break;
                }
                app.dirty = true;
            }
            Ok(Some(Input::Event(Event::Resize(_) | Event::Theme(_) | Event::Motion(_)))) => {
                app.dirty = true;
            }
            Ok(Some(Input::Event(_) | Input::Clipboard(_))) => {}
            Ok(None) => {}
            Err(error) => {
                let message = format!("Tern connection failed: {error}");
                let _ = session.close();
                return Err(message);
            }
        }
    }
    session
        .close()
        .map_err(|error| format!("failed to close Tern surface: {error}"))?;
    Ok(())
}

fn drain_events(app: &mut App) {
    while let Ok(message) = app.rpc.events().try_recv() {
        match message {
            Some(line) => {
                if let Some(frame) = Frame::parse(&line) {
                    apply_frame(app, frame);
                }
            }
            None => {
                app.quit = true;
                app.set_note("eukhe backend disconnected".to_string());
            }
        }
    }
}

fn print_help() {
    println!("eukhe-tern - Tern Surface Protocol native chat frontend for Eukhe");
    println!("usage: eukhe-tern [EUKHE ARGS...]");
    println!("Run inside a Tern pane. Arguments are passed to `eukhe --mode rpc`.");
}
