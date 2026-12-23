mod app;
mod rpc;

use std::time::Duration;

use app::{App, Msg};
use rpc::Rpc;
use tern_sdk::ui::View;
use tern_sdk::wire::{feature, Event, Font};
use tern_sdk::{Input, Options, Session, SurfaceOptions};

const EDITOR_ID: &str = "dock.ed";

fn main() {
    if let Err(error) = run() {
        eprintln!("eukhe-tern: {error}");
        std::process::exit(1);
    }
}

fn run() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|arg| arg == "--help" || arg == "-h") {
        println!("eukhe-tern — Tern Surface Protocol native chat frontend for Eukhe");
        println!();
        println!("usage: eukhe-tern [EUKHE ARGS...]");
        println!();
        println!("Run inside a Tern pane. Arguments are passed to `eukhe --mode rpc`.");
        return Ok(());
    }
    let options = Options::new()
        .app("eukhe-tern")
        .version(env!("CARGO_PKG_VERSION"))
        .feature(feature::SEND);
    let mut session = Session::<Msg>::connect(options)
        .map_err(|error| format!("failed to connect to Tern: {error}"))?
        .ok_or_else(|| {
            "Tern Surface Protocol is not available here; run eukhe-tern inside a Tern pane"
                .to_string()
        })?;
    let waker = session.waker();
    let rpc = Rpc::start(&args, waker);
    let rpc = match rpc {
        Ok(rpc) => rpc,
        Err(error) => {
            let _ = session.close();
            return Err(error);
        }
    };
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
    app.initial_commands();
    session
        .render(surface, app.build_view())
        .map_err(|error| format!("failed to render: {error}"))?;
    app.clear_dirty();
    session
        .focus(surface, Some(EDITOR_ID))
        .map_err(|error| format!("failed to focus editor: {error}"))?;
    let surface_id = session.surface_id(surface).to_string();
    loop {
        app.drain_events();
        if app.dirty() {
            let view: View<Msg> = app.build_view();
            session
                .render(surface, view)
                .map_err(|error| format!("failed to render: {error}"))?;
            app.clear_dirty();
        }
        if app.is_quit() {
            break;
        }
        let timeout = if session.waker().is_some() {
            None
        } else {
            Some(Duration::from_millis(16))
        };
        match session.next(timeout) {
            Ok(Some(Input::Key(key))) => app.handle_key(&key),
            Ok(Some(Input::Msg(msg, _))) => app.handle_msg(msg),
            Ok(Some(Input::Event(Event::Gone(gone)))) => {
                if gone.sf.as_deref() == Some(surface_id.as_str())
                    || gone.ids.iter().any(|id| id == &surface_id)
                {
                    break;
                }
                app.mark_dirty();
            }
            Ok(Some(Input::Event(Event::Resize(_) | Event::Theme(_) | Event::Motion(_)))) => {
                app.mark_dirty();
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
