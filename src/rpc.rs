use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;

use serde_json::{Map, Value};
use tern_sdk::Waker;

pub(crate) enum PickerRequest {
    Model {
        selector: String,
        level: Option<String>,
    },
    Thinking,
    State,
}

pub struct Rpc {
    stdin: ChildStdin,
    child: Child,
    events: Receiver<Option<String>>,
    next_id: u64,
    pub(crate) picker: Option<(String, PickerRequest)>,
}

pub fn binary() -> String {
    std::env::var("EUKHE_BIN").unwrap_or_else(|_| "eukhe".to_string())
}

impl Rpc {
    pub fn start(args: &[String], waker: Option<Waker>) -> Result<Self, String> {
        let mut command = Command::new(binary());
        command.arg("--mode").arg("rpc").args(args);
        Self::spawn(command, waker)
    }

    pub(crate) fn spawn(mut command: Command, waker: Option<Waker>) -> Result<Self, String> {
        let mut child = command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .map_err(|error| format!("failed to start eukhe: {error}"))?;
        let stdin = child.stdin.take().ok_or("eukhe stdin unavailable")?;
        let stdout = child.stdout.take().ok_or("eukhe stdout unavailable")?;
        let (tx, rx): (Sender<Option<String>>, Receiver<Option<String>>) = mpsc::channel();
        thread::spawn(move || {
            let reader = BufReader::new(stdout);
            for line in reader.lines() {
                let Ok(line) = line else { break };
                if tx.send(Some(line)).is_err() {
                    return;
                }
                if let Some(waker) = &waker {
                    waker.wake();
                }
            }
            let _ = tx.send(None);
            if let Some(waker) = &waker {
                waker.wake();
            }
        });
        Ok(Self {
            stdin,
            child,
            events: rx,
            next_id: 0,
            picker: None,
        })
    }

    pub fn events(&self) -> &Receiver<Option<String>> {
        &self.events
    }

    pub fn send(&mut self, command: &str, payload: Map<String, Value>) -> Result<(), String> {
        self.request(command, payload).map(drop)
    }

    pub(crate) fn request(
        &mut self,
        command: &str,
        mut payload: Map<String, Value>,
    ) -> Result<String, String> {
        self.next_id += 1;
        let id = format!("ui-{}", self.next_id);
        payload.insert("id".to_string(), Value::String(id.clone()));
        payload.insert("type".to_string(), Value::String(command.to_string()));
        let line =
            serde_json::to_string(&Value::Object(payload)).map_err(|error| error.to_string())?;
        self.stdin
            .write_all(line.as_bytes())
            .and_then(|()| self.stdin.write_all(b"\n"))
            .and_then(|()| self.stdin.flush())
            .map_err(|error| format!("eukhe rpc write failed: {error}"))?;
        Ok(id)
    }

    pub fn send_simple(&mut self, command: &str) -> Result<(), String> {
        self.send(command, Map::new())
    }
}

impl Drop for Rpc {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
