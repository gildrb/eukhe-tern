use std::path::Path;
use std::process::Command;

use crate::protocol::CommandInfo;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompletionKind {
    Command,
    File,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompletionItem {
    pub value: String,
    pub label: String,
    pub detail: String,
    pub insert: String,
    pub kind: CompletionKind,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompletionState {
    pub prefix: String,
    pub start: usize,
    pub end: usize,
    pub items: Vec<CompletionItem>,
    pub selected: usize,
}

impl CompletionState {
    pub fn selected_item(&self) -> Option<&CompletionItem> {
        self.items.get(self.selected)
    }

    pub fn move_selection(&mut self, delta: isize) {
        if self.items.is_empty() {
            return;
        }
        let last = self.items.len() - 1;
        self.selected = self.selected.saturating_add_signed(delta).min(last);
    }
}

pub struct CommandSpec {
    pub name: &'static str,
    pub description: &'static str,
    pub argument: Option<&'static str>,
    pub aliases: &'static [&'static str],
}

pub const COMMANDS: &[CommandSpec] = &[
    CommandSpec {
        name: "settings",
        description: "Open settings menu",
        argument: None,
        aliases: &[],
    },
    CommandSpec {
        name: "model",
        description: "Set the model of each role (opens the model hub)",
        argument: Some("[role|--all]"),
        aliases: &[],
    },
    CommandSpec {
        name: "scoped-models",
        description: "Choose the models Ctrl+P steps through",
        argument: None,
        aliases: &["scoped"],
    },
    CommandSpec {
        name: "models",
        description:
            "Open the model hub; /models refresh adds the models the signed-in providers offer now",
        argument: Some("[refresh]"),
        aliases: &[],
    },
    CommandSpec {
        name: "memory",
        description: "Browse the chat memory as a dated, expandable tree",
        argument: Some("[view|model]"),
        aliases: &[],
    },
    CommandSpec {
        name: "effort",
        description: "Select reasoning/thinking level",
        argument: Some("[level]"),
        aliases: &["thinking"],
    },
    CommandSpec {
        name: "fast",
        description: "Toggle OpenAI Fast mode",
        argument: None,
        aliases: &[],
    },
    CommandSpec {
        name: "tier",
        description: "Show or set the service tier",
        argument: Some("[default|flex|priority|auto]"),
        aliases: &[],
    },
    CommandSpec {
        name: "export",
        description: "Export session (HTML default, or specify path: .html/.jsonl)",
        argument: Some("[path]"),
        aliases: &[],
    },
    CommandSpec {
        name: "import",
        description: "Import and resume a session from a JSONL file",
        argument: Some("<path.jsonl>"),
        aliases: &[],
    },
    CommandSpec {
        name: "copy",
        description: "Copy last agent message to clipboard",
        argument: None,
        aliases: &[],
    },
    CommandSpec {
        name: "btw",
        description: "Ask a side question without adding it to the session",
        argument: Some("<question>"),
        aliases: &["side"],
    },
    CommandSpec {
        name: "name",
        description: "Set or show the session display name",
        argument: Some("[name]"),
        aliases: &["rename"],
    },
    CommandSpec {
        name: "session",
        description: "Show session info",
        argument: None,
        aliases: &[],
    },
    CommandSpec {
        name: "system-prompt",
        description: "Show the exact system prompt sent to the model",
        argument: None,
        aliases: &["system"],
    },
    CommandSpec {
        name: "logs",
        description: "Show where daemon and client logs are saved",
        argument: None,
        aliases: &[],
    },
    CommandSpec {
        name: "context",
        description: "Show token, cost, and context usage",
        argument: None,
        aliases: &["usage"],
    },
    CommandSpec {
        name: "budget",
        description: "Show, set or add to this session's budget",
        argument: Some("[on|off|set|add|audit]"),
        aliases: &[],
    },
    CommandSpec {
        name: "changelog",
        description: "Show changelog entries",
        argument: None,
        aliases: &[],
    },
    CommandSpec {
        name: "hotkeys",
        description: "Show all keyboard shortcuts",
        argument: None,
        aliases: &["keys"],
    },
    CommandSpec {
        name: "fork",
        description: "Create a new fork from a previous user message",
        argument: None,
        aliases: &[],
    },
    CommandSpec {
        name: "clone",
        description: "Duplicate the current session at the current position",
        argument: None,
        aliases: &[],
    },
    CommandSpec {
        name: "tree",
        description: "Navigate session tree (switch branches)",
        argument: None,
        aliases: &[],
    },
    CommandSpec {
        name: "login",
        description: "Configure provider authentication",
        argument: Some("[provider]"),
        aliases: &[],
    },
    CommandSpec {
        name: "logout",
        description: "Remove provider authentication",
        argument: Some("[provider [n|identity]]"),
        aliases: &[],
    },
    CommandSpec {
        name: "accounts",
        description: "List each provider's stored accounts and usage limits",
        argument: None,
        aliases: &[],
    },
    CommandSpec {
        name: "mcp",
        description: "Open the MCP connections menu",
        argument: None,
        aliases: &[],
    },
    CommandSpec {
        name: "plugins",
        description: "Browse and connect external services",
        argument: Some("[search]"),
        aliases: &[],
    },
    CommandSpec {
        name: "new",
        description: "Start a new session",
        argument: Some("[--name \"session name\" --] [prompt]"),
        aliases: &["clear"],
    },
    CommandSpec {
        name: "compact",
        description: "Compact the session context",
        argument: Some("[instructions]"),
        aliases: &[],
    },
    CommandSpec {
        name: "refine",
        description: "Refine continual harness notes, skills, subagents, and memory",
        argument: None,
        aliases: &[],
    },
    CommandSpec {
        name: "rules",
        description: "Turn a complaint into a project rule (--global: all projects)",
        argument: Some("[--global] <complaint>"),
        aliases: &[],
    },
    CommandSpec {
        name: "auto",
        description: "Toggle autonomous mode, or start it on a task",
        argument: Some("[on|off|status|<task>]"),
        aliases: &["autonomous", "goal"],
    },
    CommandSpec {
        name: "accept",
        description: "Set or view the acceptance checks",
        argument: Some("[status|clear|cmd|judge|until|intent|returns]"),
        aliases: &[],
    },
    CommandSpec {
        name: "remind",
        description: "Put a reminder on the Director stack",
        argument: Some("<text>"),
        aliases: &[],
    },
    CommandSpec {
        name: "force",
        description: "Force the next requests to call a tool",
        argument: Some("<tool> [--tries <n>]"),
        aliases: &[],
    },
    CommandSpec {
        name: "dynamic-workflow",
        description: "Plan and run a multi-agent workflow script",
        argument: Some("[--size small|medium|large] <request>"),
        aliases: &["workflow", "wf"],
    },
    CommandSpec {
        name: "loop",
        description: "Toggle loop mode: resend the prompt after every turn",
        argument: Some("[count|duration] [condition] [prompt]"),
        aliases: &[],
    },
    CommandSpec {
        name: "autoresearch",
        description: "Run an autonomous experiment loop toward a goal",
        argument: Some("<goal>|off|status|clear"),
        aliases: &["research"],
    },
    CommandSpec {
        name: "workflows",
        description: "Show this session's dynamic workflow runs",
        argument: Some("[size]"),
        aliases: &[],
    },
    CommandSpec {
        name: "rlm-max-depth",
        description: "Set/view the per-chat persistent RLM max depth",
        argument: Some("[<int> [--global]]"),
        aliases: &["depth"],
    },
    CommandSpec {
        name: "set",
        description: "Set a console variable for this session",
        argument: Some("[--global] <id> <value>"),
        aliases: &[],
    },
    CommandSpec {
        name: "toggle",
        description: "Flip a boolean console variable for this session",
        argument: Some("<id>"),
        aliases: &[],
    },
    CommandSpec {
        name: "alias",
        description: "Define a console alias for this session",
        argument: Some("<name> \"<commands>\""),
        aliases: &[],
    },
    CommandSpec {
        name: "cvar",
        description: "List the console variables, or save this session's to its agent cfg",
        argument: Some("[save]"),
        aliases: &[],
    },
    CommandSpec {
        name: "heartbeat",
        description: "Set or view a persistent heartbeat",
        argument: Some("[status|pause|resume|stop|<instruction>]"),
        aliases: &[],
    },
    CommandSpec {
        name: "heartbeats",
        description: "View and manage all user and agent heartbeats",
        argument: None,
        aliases: &[],
    },
    CommandSpec {
        name: "agents",
        description: "List this session's agents",
        argument: None,
        aliases: &[],
    },
    CommandSpec {
        name: "factory",
        description: "Show or set the agent factory opt-in gate",
        argument: Some("[on|off|status]"),
        aliases: &[],
    },
    CommandSpec {
        name: "pause",
        description: "Pause this session's worker",
        argument: None,
        aliases: &[],
    },
    CommandSpec {
        name: "resume",
        description: "Resume the paused worker, or resume a session by id or path",
        argument: Some("[id|path]"),
        aliases: &[],
    },
    CommandSpec {
        name: "effects",
        description: "List or correct irreversible effects",
        argument: Some("[ran|not-run <id>]"),
        aliases: &[],
    },
    CommandSpec {
        name: "undo",
        description: "Restore the workspace to the start of the last prompt",
        argument: None,
        aliases: &[],
    },
    CommandSpec {
        name: "diff",
        description: "Show what changed since the last prompt started",
        argument: Some("[all]"),
        aliases: &[],
    },
    CommandSpec {
        name: "reload",
        description: "Reload keybindings, skills, prompts, and themes",
        argument: None,
        aliases: &[],
    },
    CommandSpec {
        name: "speed",
        description: "Toggle footer readout of model output tok/sec",
        argument: Some("[on|off]"),
        aliases: &[],
    },
    CommandSpec {
        name: "restart",
        description: "Restart Eukhe on the installed version",
        argument: None,
        aliases: &[],
    },
    CommandSpec {
        name: "quit",
        description: "Quit Eukhe",
        argument: None,
        aliases: &[],
    },
];

pub fn suggestions(
    text: &str,
    cursor: usize,
    dynamic_commands: &[CommandInfo],
    files: &[String],
) -> Option<CompletionState> {
    let chars: Vec<char> = text.chars().collect();
    if cursor > chars.len() {
        return None;
    }
    let start = chars[..cursor]
        .iter()
        .rposition(|character| character.is_whitespace())
        .map_or(0, |index| index + 1);
    let prefix: String = chars[start..cursor].iter().collect();
    if let Some(query) = prefix.strip_prefix('/') {
        if !query.contains('/') {
            let items = command_items(query, dynamic_commands);
            return non_empty(query, start, cursor, items);
        }
    }
    if let Some(query) = prefix.strip_prefix('@') {
        if !query.contains('@') {
            let items = file_items(query, files);
            return non_empty(query, start, cursor, items);
        }
    }
    None
}

fn non_empty(
    prefix: &str,
    start: usize,
    end: usize,
    items: Vec<CompletionItem>,
) -> Option<CompletionState> {
    if items.is_empty() {
        return None;
    }
    Some(CompletionState {
        prefix: prefix.to_string(),
        start,
        end,
        items,
        selected: 0,
    })
}

fn command_items(query: &str, dynamic: &[CommandInfo]) -> Vec<CompletionItem> {
    let mut ranked: Vec<(u32, usize, CompletionItem)> = Vec::new();
    let mut order = 0usize;
    for command in COMMANDS {
        order += 1;
        if let Some(score) = match_score(query, command.name) {
            ranked.push((
                score,
                order,
                CompletionItem {
                    value: command.name.to_string(),
                    label: command.name.to_string(),
                    detail: format_command_detail(command.description, command.argument),
                    insert: format!("/{} ", command.name),
                    kind: CompletionKind::Command,
                },
            ));
        }
        for alias in command.aliases {
            if let Some(score) = match_score(query, alias) {
                ranked.push((
                    score + 4,
                    order,
                    CompletionItem {
                        value: (*alias).to_string(),
                        label: (*alias).to_string(),
                        detail: format!("alias for /{} · {}", command.name, command.description),
                        insert: format!("/{} ", alias),
                        kind: CompletionKind::Command,
                    },
                ));
            }
        }
    }
    for command in dynamic {
        order += 1;
        let name = command.name.as_str();
        if name.is_empty() {
            continue;
        }
        if let Some(score) = match_score(query, name) {
            let description = command.description.clone().unwrap_or_default();
            let detail = match command.source.as_deref() {
                Some(source) if !source.is_empty() => format!("[{source}] {description}"),
                _ => description,
            };
            ranked.push((
                score + 1,
                order,
                CompletionItem {
                    value: name.to_string(),
                    label: name.to_string(),
                    detail,
                    insert: format!("/{name} "),
                    kind: CompletionKind::Command,
                },
            ));
        }
    }
    ranked.sort_by_key(|(score, order, _)| (*score, *order));
    ranked
        .into_iter()
        .map(|(_, _, item)| item)
        .take(80)
        .collect()
}

fn file_items(query: &str, files: &[String]) -> Vec<CompletionItem> {
    let mut ranked: Vec<(u32, usize, CompletionItem)> = files
        .iter()
        .enumerate()
        .filter_map(|(index, path)| {
            let score = match_score(query, path)?;
            Some((
                score,
                index,
                CompletionItem {
                    value: path.clone(),
                    label: path.clone(),
                    detail: "file".to_string(),
                    insert: format!("@{path} "),
                    kind: CompletionKind::File,
                },
            ))
        })
        .collect();
    ranked.sort_by_key(|(score, order, _)| (*score, *order));
    ranked
        .into_iter()
        .map(|(_, _, item)| item)
        .take(60)
        .collect()
}

fn format_command_detail(description: &str, argument: Option<&str>) -> String {
    match argument {
        Some(argument) => format!("{description}  {argument}"),
        None => description.to_string(),
    }
}

fn match_score(query: &str, candidate: &str) -> Option<u32> {
    if query.is_empty() {
        return Some(0);
    }
    let query = query.to_lowercase();
    let candidate_lower = candidate.to_lowercase();
    if candidate_lower.starts_with(&query) {
        return Some(0);
    }
    if let Some(index) = candidate_lower.find(&query) {
        return Some(10 + index as u32);
    }
    let mut chars = candidate_lower.chars();
    let mut skipped = 0u32;
    for wanted in query.chars() {
        let mut found = false;
        for next in chars.by_ref() {
            if next == wanted {
                found = true;
                break;
            }
            skipped = skipped.saturating_add(1);
        }
        if !found {
            return None;
        }
    }
    Some(100 + skipped)
}

pub fn load_workspace_files(cwd: &str) -> Vec<String> {
    if let Some(files) = git_files(cwd) {
        if !files.is_empty() {
            return files;
        }
    }
    walk_files(Path::new(cwd), 0)
}

fn git_files(cwd: &str) -> Option<Vec<String>> {
    let output = Command::new("git")
        .arg("-C")
        .arg(cwd)
        .args([
            "ls-files",
            "-z",
            "--cached",
            "--others",
            "--exclude-standard",
        ])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let mut files: Vec<String> = String::from_utf8_lossy(&output.stdout)
        .split('\0')
        .filter(|entry| !entry.is_empty())
        .take(4000)
        .map(str::to_string)
        .collect();
    files.truncate(4000);
    Some(files)
}

fn walk_files(root: &Path, depth: usize) -> Vec<String> {
    if depth > 4 {
        return Vec::new();
    }
    let Ok(entries) = std::fs::read_dir(root) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if matches!(name.as_str(), ".git" | "target" | "node_modules" | ".eukhe") {
            continue;
        }
        let path = entry.path();
        if path.is_dir() {
            if out.len() >= 4000 {
                break;
            }
            let nested = walk_files(&path, depth + 1);
            for item in nested {
                let relative = path.strip_prefix(root).unwrap_or(&path);
                let prefix = relative.to_string_lossy();
                out.push(format!("{prefix}/{item}"));
                if out.len() >= 4000 {
                    return out;
                }
            }
        } else if let Ok(relative) = path.strip_prefix(root) {
            out.push(relative.to_string_lossy().to_string());
            if out.len() >= 4000 {
                return out;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slash_prefix_ranks_named_commands() {
        let state = suggestions("/mo", 3, &[], &[]).unwrap();
        assert!(!state.items.is_empty());
        assert!(state
            .items
            .iter()
            .all(|item| item.kind == CompletionKind::Command));
        assert!(state.items.iter().any(|item| item.value == "model"));
    }

    #[test]
    fn at_prefix_completes_files() {
        let files = vec!["src/main.rs".to_string(), "README.md".to_string()];
        let state = suggestions("look at @ma", 11, &[], &files).unwrap();
        assert_eq!(state.items[0].value, "src/main.rs");
        assert_eq!(state.items[0].insert, "@src/main.rs ");
    }

    #[test]
    fn plain_text_has_no_suggestions_but_midline_slash_does() {
        assert!(suggestions("hello world", 11, &[], &[]).is_none());
        let state = suggestions("hello /mo", 9, &[], &[]).unwrap();
        assert!(state.items.iter().any(|item| item.value == "model"));
    }
}
