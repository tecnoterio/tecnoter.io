//! `tt` — the shell kernel on a terminal.
//!
//! The same Rust that runs in the browser, with the browser's front door left
//! off. This binary is deliberately thin: it loads state, calls
//! `shell::process_input`, and prints what comes back. Every decision is the
//! kernel's, which is the point — a behaviour that only exists here would be a
//! behaviour the site does not have.
//!
//!     tt                       interactive
//!     tt "ls -l /pages"        one command
//!     echo "ls /" | tt         piped, exits at end of input
//!     tt --state other.json    against different content
//!
//! Content comes from `public/index.json` by default, so run `make build` first.
//! With no content the shell still runs, and still answers `help`, `ls /`,
//! `matrix`, `whoami` and the completion and history commands.

use std::io::{self, BufRead, IsTerminal, Write};
use std::path::PathBuf;
use std::process::ExitCode;
use tecnoter_shell::state::LoginState;

use tecnoter_shell::shell;
use tecnoter_shell::state::{Fortune, Page, Post, Social, SystemInfo, SystemState};

const DEFAULT_STATE: &str = "public/index.json";

fn main() -> ExitCode {
    // Rust ignores SIGPIPE, which turns `tt "matrix" | head` into a panic on a
    // closed pipe. A shell should behave like every other Unix tool here and
    // simply stop.
    restore_default_sigpipe();

    let args: Vec<String> = std::env::args().skip(1).collect();

    let mut state_path = PathBuf::from(DEFAULT_STATE);
    let mut one_shot: Option<String> = None;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--state" | "-s" => {
                i += 1;
                match args.get(i) {
                    Some(path) => state_path = PathBuf::from(path),
                    None => return fail("--state needs a path"),
                }
            }
            "--help" | "-h" => return usage(),
            "--version" | "-V" => {
                println!("tt {}", env!("CARGO_PKG_VERSION"));
                return ExitCode::SUCCESS;
            }
            other if other.starts_with('-') => return fail(&format!("unknown option {other}")),
            other => one_shot = Some(other.to_string()),
        }
        i += 1;
    }

    // Point the local transport at the built site, so `cat` reads the same
    // index.json the browser would have fetched.
    let site_root = state_path
        .parent()
        .map(|p| {
            if p.as_os_str().is_empty() {
                PathBuf::from(".")
            } else {
                p.to_path_buf()
            }
        })
        .unwrap_or_else(|| PathBuf::from("."));
    tecnoter_shell::http::set_local_root(site_root);
    tecnoter_shell::storage::set_dir(".tt-files");

    let mut state = match load_state(&state_path) {
        Ok(state) => state,
        Err(note) => {
            eprintln!("tt: {note}");
            eprintln!("tt: run without content; only some commands need it");
            SystemState::default()
        }
    };
    // The browser starts at a prompt because the visitor logged in. On a
    // terminal there is no login, so say so rather than pretending otherwise.
    state.login_state = LoginState::Prompt;
    state.is_authenticated = true;
    // The version is the site's, loaded from the content above. It used to be
    // overwritten with this crate's version, so `whoami`, `stats` and `mount`
    // reported a different version depending on which front door you asked.

    let interactive = one_shot.is_none() && io::stdin().is_terminal();
    if interactive {
        print_banner(&state);
    }

    if let Some(command) = one_shot {
        // A one-shot command does not echo itself, so `tt "ls /"` is usable in
        // a script without the output doubled. The exit code is the command's
        // own, so `tt "lss" || echo failed` works — it used to always be
        // success, which made a shell script over it silently wrong.
        state = run_line(&mut state, &command);
        return ExitCode::from(state.last_exit);
    }

    repl(&mut state)
}

fn repl(state: &mut SystemState) -> ExitCode {
    let stdin = io::stdin();
    let interactive = io::stdout().is_terminal();

    for line in stdin.lock().lines() {
        let line = match line {
            Ok(line) => line,
            Err(e) => return fail(&format!("reading input: {e}")),
        };
        // A command is trimmed; a line typed into the editor is not, because
        // leading whitespace is indentation there and trimming it silently
        // flattened every list in a note.
        if line.trim().is_empty() {
            continue;
        }
        let trimmed = line.trim();
        if line.trim() == "exit" || line.trim() == "logout" {
            return ExitCode::from(state.last_exit);
        }
        // In the editor the line goes through whole; elsewhere a command does
        // not want its surrounding whitespace.
        let input = if state.login_state == LoginState::Editing {
            line.as_str()
        } else {
            trimmed
        };
        *state = run_line(state, input);
        if interactive && state.login_state == LoginState::Prompt {
            print_prompt(state);
        }
    }
    // The last command's status, so a pipeline over the terminal behaves.
    ExitCode::from(state.last_exit)
}

/// Run one line and render whatever the kernel returns. Returns the new state,
/// because the kernel is stateless and the state has to be fed back in.
fn run_line(state: &mut SystemState, line: &str) -> SystemState {
    let mut result = shell::process_input(state.clone(), line);
    render(&result.lines);

    // Matrix rain is driven a tick at a time, because the browser display paces
    // it. There is no clock here to pace it, so the kernel's counter is simply
    // drained: the kernel still decides how many lines there are.
    while result.next_state.matrix_remaining > 0 {
        result = shell::process_input(result.next_state, "_matrix_tick");
        render(&result.lines);
    }

    // A local read may still be in flight, and its callback prints. Waiting
    // here keeps the output in the order the commands were given.
    tecnoter_shell::http::flush();

    // A fetch that failed reports its status here, after the wait, so the exit
    // code of `tt "curl <bad>"` is the failure rather than zero.
    let mut next = result.next_state;
    if let Some(code) = tecnoter_shell::shell::take_deferred() {
        next.last_exit = code;
    }
    next
}

fn render(lines: &[tecnoter_shell::WasmLine]) {
    for out in lines {
        match out.line_type.as_str() {
            // The browser turns this into a cleared element; here it clears the
            // terminal, which is what the command is asking for either way.
            "clearScreen" => print!("\x1b[2J\x1b[H"),
            // Verbatim. The kernel emits text, not markup, so there is nothing
            // to strip — and stripping would eat the "<" in `cowsay hello`.
            _ => print!("{}\n", out.text),
        }
    }
    let _ = io::stdout().flush();
}

fn print_banner(state: &SystemState) {
    println!("{} — tecnoter.io shell kernel", state.version);
    println!(
        "  {} post(s), {} page(s), {} fortune(s)",
        state.posts.len(),
        state.pages.len(),
        state.fortunes.len()
    );
    println!("  type `help` for commands, `exit` to leave");
    println!();
    print_prompt(state);
}

fn print_prompt(state: &SystemState) {
    print!("{}@tecnoter.io:{}$ ", state.current_user, state.cwd);
    let _ = io::stdout().flush();
}

/// Put SIGPIPE back to its default, so writing to a closed pipe ends the
/// process quietly instead of raising an error Rust then panics on.
#[cfg(unix)]
fn restore_default_sigpipe() {
    // SAFETY: resetting a signal to its default disposition is valid at any
    // point before threads that rely on the inherited mask exist.
    unsafe {
        libc::signal(libc::SIGPIPE, libc::SIG_DFL);
    }
}

#[cfg(not(unix))]
fn restore_default_sigpipe() {}

fn usage() -> ExitCode {
    println!(
        "tt — the tecnoter.io shell kernel, on a terminal

usage:
  tt                       interactive shell
  tt \"<command>\"            run one command and exit
  echo \"ls /\" | tt          read commands from a pipe

options:
  -s, --state <path>       content to load (default: {DEFAULT_STATE})
  -h, --help               this text
  -V, --version            print the version

content comes from the built site, so run `make build` first. Without it the
shell still runs; only the content commands need it."
    );
    ExitCode::SUCCESS
}

fn fail(message: &str) -> ExitCode {
    eprintln!("tt: {message}");
    ExitCode::FAILURE
}

/// Load the site's generated content. The JSON is the same file the browser
/// loads, so the shell sees identical state in both places.
fn load_state(path: &PathBuf) -> Result<SystemState, String> {
    let raw = std::fs::read_to_string(path)
        .map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    let json: serde_json::Value = serde_json::from_str(&raw)
        .map_err(|e| format!("{} is not valid JSON: {e}", path.display()))?;

    let mut state = SystemState::default();

    state.posts = list(&json, "posts")
        .into_iter()
        .map(|item| Post {
            title: text(&item, "title"),
            slug: text(&item, "slug"),
            url: text(&item, "url"),
            date: text(&item, "date"),
            tags: strings(&item, "tags"),
            categories: strings(&item, "categories"),
        })
        .collect();

    state.pages = list(&json, "pages")
        .into_iter()
        .map(|item| Page {
            title: text(&item, "title"),
            slug: text(&item, "slug"),
            url: text(&item, "url"),
            date: text(&item, "date"),
            tags: strings(&item, "tags"),
            categories: strings(&item, "categories"),
        })
        .collect();

    state.socials = list(&json, "socials")
        .into_iter()
        .map(|item| Social {
            name: text(&item, "name"),
            url: text(&item, "url"),
        })
        .collect();

    state.fortunes = list(&json, "fortunes")
        .into_iter()
        .map(|item| Fortune {
            text: text(&item, "text"),
        })
        .collect();

    if let Some(info) = json.get("systemInfo") {
        state.system_info = SystemInfo {
            uptime: text(info, "uptime"),
            load_average: text(info, "loadAverage"),
            motd_suggestion: text(info, "motdSuggestion"),
            node_name: text(info, "nodeName"),
            current_date: text(info, "currentDate"),
            bio: text(info, "bio"),
        };
    }

    Ok(state)
}

fn list(json: &serde_json::Value, key: &str) -> Vec<serde_json::Value> {
    json.get(key)
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default()
}

fn text(item: &serde_json::Value, key: &str) -> String {
    item.get(key)
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .to_string()
}

fn strings(item: &serde_json::Value, key: &str) -> Vec<String> {
    item.get(key)
        .and_then(|v| v.as_array())
        .map(|a| {
            a.iter()
                .filter_map(|v| v.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}
