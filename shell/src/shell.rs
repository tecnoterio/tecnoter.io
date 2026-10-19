use crate::bbs;
use crate::commands;
use crate::instruction::Instruction;
use crate::state::LoginState;
use crate::state::SystemState;
use crate::WasmLine;

pub struct ProcessResult {
    pub lines: Vec<WasmLine>,
    pub next_state: SystemState,
    pub handled: bool,
    /// The POSIX exit status. `None` means "this is not a command", which is the
    /// case for a menu key, an internal tick, a line typed into the editor or a
    /// step of the login flow. Those keep the previous status, so recalling
    /// history does not zero it.
    ///
    /// Success is the default, not the absence: a command that runs and says
    /// nothing about failing has succeeded, and has to say so, or a failure
    /// before it would stick for ever.
    pub status: Option<u8>,
}

// The outcome of a command that could not be known when it was dispatched.
//
// `cat`, `bat`, `curl` and `ansi` return before their fetch resolves, so at the
// moment they run there is no failure to report. The callback records the
// outcome here and the next command picks it up, which is close enough to a
// real shell to be useful: the fetch resolves in milliseconds, long before the
// next line is typed, so `curl <bad>; echo $?` shows the failure rather than a
// success that did not happen.
//
// The alternative is a status that is always zero for the four commands that
// are most likely to fail, which is what this replaces.
// A mutex rather than a thread-local: on the command line the fetch callback runs
// on another thread, and the status has to reach the thread that prints the exit
// code. The browser has one thread, so the lock is never contended.
pub struct Deferred(std::sync::Mutex<Option<u8>>);

impl Default for Deferred {
    fn default() -> Self {
        Self::new()
    }
}

impl Deferred {
    pub const fn new() -> Self {
        Deferred(std::sync::Mutex::new(None))
    }

    /// Record the outcome of a command whose result arrived after it was dispatched.
    pub fn set(&self, code: u8) {
        if let Ok(mut slot) = self.0.lock() {
            *slot = Some(code);
        }
    }

    /// Take the recorded outcome, if there is one. Taken rather than read, so it is
    /// reported once.
    pub fn take(&self) -> Option<u8> {
        self.0.lock().ok().and_then(|mut slot| slot.take())
    }
}

/// The one store the kernel uses. Tests make their own `Deferred`, so they do not
/// race with commands running on other test threads.
static DEFERRED: Deferred = Deferred::new();

/// Record the outcome of a command whose result arrived after it was dispatched.
pub fn defer_status(code: u8) {
    DEFERRED.set(code);
}

/// Take the recorded outcome, if there is one.
pub fn take_deferred() -> Option<u8> {
    DEFERRED.take()
}

/// POSIX exit statuses, named so the call sites read as prose.
pub mod status {
    /// A command ran and did what it was asked.
    pub const OK: u8 = 0;
    /// It failed: a bad password, a path that is not there, a delete that found
    /// nothing.
    pub const ERROR: u8 = 1;
    /// Used wrongly: an unknown option, too many operands.
    pub const MISUSE: u8 = 64;
    /// The data was not what the command expected: a page whose body is not the
    /// JSON it claims to be.
    pub const BAD_DATA: u8 = 65;
    /// The name could not be used: a filename with a path separator, a failed
    /// write.
    pub const CANNOT_CREATE: u8 = 73;
    /// The name is not a command.
    pub const NOT_FOUND: u8 = 127;
}

impl ProcessResult {
    pub fn simple(text: String, next_state: SystemState) -> Self {
        Self {
            lines: vec![WasmLine {
                text,
                line_type: "regular".to_string(),
            }],
            next_state,
            handled: true,
            status: Some(status::OK),
        }
    }

    /// A line of output and a status, for the paths that know how it went.
    pub fn failing(text: String, next_state: SystemState, status: u8) -> Self {
        let mut result = Self::simple(text, next_state);
        result.status = Some(status);
        result
    }

    /// A command that ran and has nothing to say. `rm` on success is the case:
    /// a real rm prints nothing, and printing an empty line instead leaves a
    /// blank row on the screen.
    pub fn quiet(next_state: SystemState) -> Self {
        Self {
            lines: vec![],
            next_state,
            handled: true,
            status: Some(status::OK),
        }
    }

    /// Not a command, but with something to say: the previous status stands.
    pub fn carrying(text: String, next_state: SystemState) -> Self {
        Self {
            lines: vec![WasmLine {
                text,
                line_type: "regular".to_string(),
            }],
            next_state,
            handled: true,
            status: None,
        }
    }
}

/// The shell's front door.
///
/// Entity decoding happens in `ui::emit`, not here: this returns only the lines
/// that come back as a value, and the fetch-driven commands write their bodies
/// straight to the display from a callback. Decoding both would decode twice,
/// which is lossy.
pub fn process_input(state: SystemState, input: &str) -> ProcessResult {
    let stages = crate::tokenize::split_pipeline(input);
    if stages.len() < 2 {
        return run_stage(state, input);
    }
    run_pipeline(state, &stages)
}

/// A pipeline that stopped early. Its status has to reach `last_exit` as well as
/// the reply, because a stamp in `process_input` only applies to single stages.
fn pipeline_failure(text: String, state: SystemState, status: u8) -> ProcessResult {
    let mut result = ProcessResult::failing(text, state, status);
    result.next_state.last_exit = status;
    result
}

/// Run a line with pipes. The first stage is an ordinary command; each later stage
/// is a filter that reads the lines before it. A later stage that is not a filter
/// is refused, rather than run with its input quietly dropped.
fn run_pipeline(state: SystemState, stages: &[&str]) -> ProcessResult {
    if stages
        .iter()
        .any(|stage| crate::tokenize::tokenize(stage).is_empty())
    {
        return pipeline_failure(
            "syntax error near '|': a pipe needs a command on each side".to_string(),
            state,
            status::MISUSE,
        );
    }

    // These commands answer after the line has returned, so there is nothing for a
    // filter to read yet. Refused, rather than run with the filter silently
    // dropped: the body would arrive unfiltered.
    let first_word = crate::tokenize::tokenize(stages[0])[0].to_lowercase();
    if matches!(first_word.as_str(), "cat" | "bat" | "curl" | "ansi") {
        return pipeline_failure(
            format!(
                "{}: its output arrives later and cannot be piped yet",
                first_word
            ),
            state,
            status::MISUSE,
        );
    }

    let first = run_stage(state, stages[0]);
    // A command's output is one line per entry, but many commands return it as one
    // text value with newlines in it. A filter counts and matches lines, so the
    // text is split here, each part keeping the line type it came with.
    let mut lines: Vec<WasmLine> = first
        .lines
        .iter()
        .flat_map(|line| {
            line.text.split('\n').map(move |text| WasmLine {
                text: text.to_string(),
                line_type: line.line_type.clone(),
            })
        })
        .collect();
    let mut next_state = first.next_state;
    let mut status = next_state.last_exit;

    for stage in &stages[1..] {
        let words = crate::tokenize::tokenize(stage);
        let (name, args) = (words[0].to_lowercase(), &words[1..]);
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        if let Some(problem) = crate::registry::check_args(&name, &args) {
            return pipeline_failure(problem, next_state, status::MISUSE);
        }
        match name.as_str() {
            "grep" | "head" | "tail" | "wc" | "sort" | "uniq" => {
                let (kept, ok) = match name.as_str() {
                    "grep" => (commands::filters::grep(&lines, args[0]), !args.is_empty()),
                    "head" | "tail" => match commands::filters::count_operand(args.first()) {
                        Ok(count) if name == "head" => {
                            (commands::filters::head(&lines, count), true)
                        }
                        Ok(count) => (commands::filters::tail(&lines, count), true),
                        Err(problem) => {
                            return pipeline_failure(problem, next_state, status::MISUSE)
                        }
                    },
                    "wc" => (commands::filters::wc(&lines), true),
                    "sort" => (commands::filters::sort(&lines), true),
                    _ => (commands::filters::uniq(&lines), true),
                };
                if !ok {
                    return pipeline_failure(
                        "grep: needs a pattern, e.g. ls | grep bio".to_string(),
                        next_state,
                        status::MISUSE,
                    );
                }
                // grep reports "nothing matched" as a failure, as grep itself does.
                status = if name == "grep" && kept.is_empty() {
                    status::ERROR
                } else {
                    status::OK
                };
                lines = kept;
            }
            other => {
                return pipeline_failure(
                    format!("{}: cannot take piped input", other),
                    next_state,
                    status::ERROR,
                );
            }
        }
    }

    next_state.last_exit = status;
    ProcessResult {
        lines,
        next_state,
        handled: true,
        status: Some(status),
    }
}

fn run_stage(state: SystemState, input: &str) -> ProcessResult {
    let mut result = dispatch(state, input);

    // Stamped once here rather than at forty call sites, so a path that forgets
    // is visibly the default rather than invisibly wrong. No status means the
    // path was not a command, and the last real command's status stands.
    let status = result.status.unwrap_or(result.next_state.last_exit);
    result.next_state.last_exit = status;

    // A command that finished after it was dispatched reports its outcome
    // here, and the next command carries it. This is read after the stamp
    // above, so a fetch that resolves now is attributed to the command that
    // runs next rather than to the one still in flight when it arrived.
    if let Some(deferred) = take_deferred() {
        result.next_state.last_exit = deferred;
    }
    result
}

fn dispatch(mut state: SystemState, input: &str) -> ProcessResult {
    // The clock belongs to the shell, not to the front door that happens to be
    // running it. Both used to set this themselves and disagreed about the
    // format, so `motd` and `stats` reported the same moment two ways.
    state.system_info.current_date = crate::clock::date_string();

    // Quoted arguments survive, so `cat "my page"` is one argument. See tokenize.
    let owned: Vec<String> = crate::tokenize::tokenize(input);
    let cmd_parts: Vec<&str> = owned.iter().map(String::as_str).collect();

    // If in BBS_PAUSE, any input returns to BBS_MAIN or PROMPT
    if state.login_state == LoginState::BbsPause {
        state.login_state = state.return_state;
        if state.login_state == LoginState::BbsMain {
            return ProcessResult {
                lines: bbs::render_main_menu(&state),
                next_state: state,
                handled: true,
                status: None,
            };
        }
        if state.login_state == LoginState::BbsPosts {
            return ProcessResult {
                lines: bbs::render_post_list(&state),
                next_state: state,
                handled: true,
                status: None,
            };
        }
        return ProcessResult {
            lines: vec![],
            next_state: state,
            handled: true,
            status: None,
        };
    }

    if state.login_state == LoginState::Password {
        // Simple fixed password for demo
        if input == "admin" || input == "password" || input == "tecnoter" {
            state.is_authenticated = true;
            state.login_state = LoginState::Prompt;
            return ProcessResult {
                lines: vec![
                    WasmLine {
                        text: "********".to_string(),
                        line_type: "regular".to_string(),
                    },
                    WasmLine {
                        text: "Authentication successful.".to_string(),
                        line_type: "regular".to_string(),
                    },
                ],
                next_state: state,
                handled: true,
                status: None,
            };
        } else {
            state.login_state = LoginState::Login;
            return ProcessResult {
                lines: vec![
                    WasmLine {
                        text: "********".to_string(),
                        line_type: "regular".to_string(),
                    },
                    WasmLine {
                        text: "Login incorrect.".to_string(),
                        line_type: "regular".to_string(),
                    },
                ],
                next_state: state,
                handled: true,
                status: Some(status::ERROR),
            };
        }
    }

    if state.login_state == LoginState::Mail {
        state.login_state = LoginState::Prompt;
        state.mail_recipient = None;
        // Not a command: the line was a message body, and the status of the
        // `mail` that opened the prompt stands.
        return ProcessResult::carrying("Mail sent.".to_string(), state);
    }

    if state.login_state == LoginState::Editing {
        return editor_line(state, input);
    }

    if state.login_state == LoginState::Message {
        state.login_state = LoginState::Prompt;
        return ProcessResult::carrying("Message sent.".to_string(), state);
    }

    if cmd_parts.is_empty() {
        return ProcessResult {
            lines: vec![],
            next_state: state,
            handled: true,
            status: None,
        };
    }

    let cmd = cmd_parts[0].to_lowercase();

    // A line whose first word is a variable is an echo of itself. `echo $?` is
    // the documented way to read a status, but a bare `$?` is what people type
    // first, and "command not found" is a poor answer to it.
    if cmd.starts_with('$') {
        return ProcessResult::simple(commands::echo::handle(&state, vec![input]), state);
    }

    // Checked before anything runs, so a mistyped option is reported rather
    // than ignored. Internal commands and the menu keystrokes are exempt: they
    // are not a command line.
    if !cmd.starts_with('_') && !state.login_state.is_bbs() {
        if let Some(problem) = crate::registry::check_args(&cmd, &cmd_parts[1..]) {
            return ProcessResult::failing(problem, state, status::MISUSE);
        }
    }

    // Internal instructions: what a front door sends, never what a visitor types.
    // The registry does not list them, and a line that does not parse as one is
    // an ordinary command.
    if let Some(instruction) = Instruction::parse(&cmd_parts) {
        return instruct(state, instruction);
    }

    if state.login_state.is_bbs() {
        // Check for numeric choice first
        if let Ok(num) = cmd.parse::<usize>() {
            if num > 0 {
                if state.login_state == LoginState::BbsMain {
                    if num <= state.pages.len() {
                        let slug = &state.pages[num - 1].slug;
                        let output = commands::cat::handle(&state, vec![slug]);
                        state.return_state = LoginState::BbsMain;
                        state.login_state = LoginState::BbsPause;
                        return ProcessResult::simple(output.text, state);
                    }
                } else if state.login_state == LoginState::BbsPosts {
                    let filtered_posts: Vec<_> = if state.cwd.starts_with("/categories/") {
                        let cat = &state.cwd[12..];
                        state
                            .posts
                            .iter()
                            .filter(|p| p.categories.contains(&cat.to_string()))
                            .collect()
                    } else if state.cwd.starts_with("/tags/") {
                        let tag = &state.cwd[6..];
                        state
                            .posts
                            .iter()
                            .filter(|p| p.tags.contains(&tag.to_string()))
                            .collect()
                    } else {
                        state.posts.iter().collect()
                    };

                    if num <= filtered_posts.len() {
                        let post = filtered_posts[num - 1];
                        let output = commands::cat::handle(&state, vec![&post.slug]);
                        state.return_state = LoginState::BbsMain;
                        state.login_state = LoginState::BbsPause;
                        return ProcessResult::simple(output.text, state);
                    }
                } else if state.login_state == LoginState::BbsCategories {
                    let mut cats: Vec<String> = state
                        .posts
                        .iter()
                        .flat_map(|p| p.categories.clone())
                        .collect();
                    cats.sort();
                    cats.dedup();
                    if num <= cats.len() {
                        state.cwd = format!("/categories/{}", cats[num - 1]);
                        state.login_state = LoginState::BbsPosts;
                        return ProcessResult {
                            lines: bbs::render_post_list(&state),
                            next_state: state,
                            handled: true,
                            status: None,
                        };
                    }
                }
            }
        }

        match cmd.as_str() {
            "q" => {
                state.login_state = LoginState::Prompt;
                return ProcessResult::simple("Returned to system shell.".to_string(), state);
            }
            "m" => {
                state.login_state = LoginState::BbsMain;
                return ProcessResult {
                    lines: bbs::render_main_menu(&state),
                    next_state: state,
                    handled: true,
                    status: None,
                };
            }
            "r" | "l" => {
                state.login_state = LoginState::BbsPosts;
                return ProcessResult {
                    lines: bbs::render_post_list(&state),
                    next_state: state,
                    handled: true,
                    status: None,
                };
            }
            "s" => {
                state.return_state = LoginState::BbsMain;
                state.login_state = LoginState::BbsPause;
                return ProcessResult {
                    lines: bbs::render_system_stats(&state),
                    next_state: state,
                    handled: true,
                    status: None,
                };
            }
            "c" => {
                state.login_state = LoginState::BbsCategories;
                return ProcessResult {
                    lines: bbs::render_category_list(&state),
                    next_state: state,
                    handled: true,
                    status: None,
                };
            }
            "u" => {
                state.return_state = LoginState::BbsMain;
                state.login_state = LoginState::BbsPause;
                return ProcessResult {
                    lines: bbs::render_user_list(&state),
                    next_state: state,
                    handled: true,
                    status: None,
                };
            }
            "?" | "h" | "help" => {
                return ProcessResult {
                    lines: bbs::render_help(&state),
                    next_state: state,
                    handled: true,
                    status: None,
                };
            }
            _ => {}
        }
    }

    // Standard Shell Commands (also work in BBS sometimes)
    match cmd.as_str() {
        "ping" => ProcessResult::simple("PONG (WASM Core Online)".to_string(), state),
        "help" => {
            // `help cd` is what people type first, and it used to be refused as
            // too many arguments. It is the manual page, under another name.
            match cmd_parts.get(1) {
                Some(topic) => {
                    let text = commands::man::handle(vec![topic]);
                    if crate::registry::find(topic).is_some() {
                        ProcessResult::simple(text, state)
                    } else {
                        ProcessResult::failing(text, state, status::NOT_FOUND)
                    }
                }
                None => ProcessResult::simple(commands::help::handle(), state),
            }
        }
        "curl" => ProcessResult::simple(
            commands::curl::handle(&state, cmd_parts[1..].to_vec()),
            state,
        ),
        "ls" => ProcessResult::simple(commands::ls::handle(&state, cmd_parts[1..].to_vec()), state),
        "cd" => {
            let res = commands::cd::handle(&state, cmd_parts[1..].to_vec());
            let failed = !res.message.is_empty();
            state.cwd = res.new_path;
            if failed {
                ProcessResult::failing(res.message, state, status::ERROR)
            } else {
                ProcessResult::simple(res.message, state)
            }
        }
        "stats" => ProcessResult::simple(commands::stats::handle(&state), state),
        "whoami" => ProcessResult::simple(commands::whoami::handle(&state), state),
        "fortune" => {
            if state.login_state.is_bbs() {
                state.return_state = LoginState::BbsMain;
                state.login_state = LoginState::BbsPause;
            }
            ProcessResult::simple(commands::fortune::handle(&state), state)
        }
        "cowsay" => {
            if state.login_state.is_bbs() {
                state.return_state = LoginState::BbsMain;
                state.login_state = LoginState::BbsPause;
            }
            let art = commands::cowsay::handle(cmd_parts[1..].to_vec());
            ProcessResult {
                lines: vec![WasmLine {
                    text: art,
                    line_type: "cowsay".to_string(),
                }],
                next_state: state,
                handled: true,
                status: None,
            }
        }
        "uptime" => {
            if state.login_state.is_bbs() {
                state.return_state = LoginState::BbsMain;
                state.login_state = LoginState::BbsPause;
            }
            ProcessResult::simple(commands::uptime::handle(&state), state)
        }
        "weather" | "climate" => {
            if state.login_state.is_bbs() {
                state.return_state = LoginState::BbsMain;
                state.login_state = LoginState::BbsPause;
            }
            ProcessResult::simple(commands::weather::handle(), state)
        }
        "bbs" => {
            if cmd_parts.len() > 1 {
                let sub_cmd = cmd_parts[1].to_lowercase();
                match sub_cmd.as_str() {
                    "r" | "l" => {
                        state.login_state = LoginState::BbsPosts;
                        return ProcessResult {
                            lines: bbs::render_post_list(&state),
                            next_state: state,
                            handled: true,
                            status: None,
                        };
                    }
                    "c" => {
                        state.login_state = LoginState::BbsCategories;
                        return ProcessResult {
                            lines: bbs::render_category_list(&state),
                            next_state: state,
                            handled: true,
                            status: None,
                        };
                    }
                    "s" => {
                        state.return_state = LoginState::BbsMain;
                        state.login_state = LoginState::BbsPause;
                        return ProcessResult {
                            lines: bbs::render_system_stats(&state),
                            next_state: state,
                            handled: true,
                            status: None,
                        };
                    }
                    "u" => {
                        state.return_state = LoginState::BbsMain;
                        state.login_state = LoginState::BbsPause;
                        return ProcessResult {
                            lines: bbs::render_user_list(&state),
                            next_state: state,
                            handled: true,
                            status: None,
                        };
                    }
                    _ => {
                        state.login_state = LoginState::BbsMain;
                        return ProcessResult {
                            lines: bbs::render_main_menu(&state),
                            next_state: state,
                            handled: true,
                            status: None,
                        };
                    }
                }
            }
            state.login_state = LoginState::BbsMain;
            ProcessResult {
                lines: bbs::render_main_menu(&state),
                next_state: state,
                handled: true,
                status: None,
            }
        }
        "cat" => {
            let res = commands::cat::handle(&state, cmd_parts[1..].to_vec());
            if res.failed {
                ProcessResult::failing(res.text, state, status::ERROR)
            } else {
                ProcessResult::simple(res.text, state)
            }
        }
        "pwd" => ProcessResult::simple(commands::pwd::handle(&state), state),
        "echo" => ProcessResult::simple(
            commands::echo::handle(&state, cmd_parts[1..].to_vec()),
            state,
        ),
        "mount" => ProcessResult::simple(commands::mount::handle(&state), state),
        "bat" => {
            let (mut lines, message) = commands::bat::handle(&state, cmd_parts[1..].to_vec());
            if !message.is_empty() {
                lines.push(WasmLine {
                    text: message,
                    line_type: "regular".to_string(),
                });
            }
            ProcessResult {
                lines,
                next_state: state,
                handled: true,
                status: None,
            }
        }
        "mail" => {
            if cmd_parts.len() < 2 {
                return ProcessResult::failing(
                    "mail: missing operand".to_string(),
                    state,
                    status::MISUSE,
                );
            }
            state.mail_recipient = Some(cmd_parts[1].to_string());
            state.login_state = LoginState::Mail;
            // A command that ran: it accepted the addressee. The line that
            // follows is the body, and that is the part which is not a command.
            ProcessResult {
                lines: vec![],
                next_state: state,
                handled: true,
                status: Some(status::OK),
            }
        }
        "msg" | "message" => {
            state.login_state = LoginState::Message;
            // A command that ran: it accepted the addressee. The line that
            // follows is the body, and that is the part which is not a command.
            ProcessResult {
                lines: vec![],
                next_state: state,
                handled: true,
                status: Some(status::OK),
            }
        }
        "edit" => {
            let name = cmd_parts.get(1).copied().unwrap_or("");
            if !name.is_empty() {
                if let Err(reason) = crate::storage::validate(name) {
                    return ProcessResult::failing(
                        format!("edit: {}", reason),
                        state,
                        status::CANNOT_CREATE,
                    );
                }
            }
            let body = if name.is_empty() {
                String::new()
            } else {
                crate::storage::read(name).unwrap_or_default()
            };
            let existed = !name.is_empty() && crate::storage::read(name).is_some();
            state.editor = crate::editor::Editor::new(name, &body);

            let mut lines = vec![match (name.is_empty(), existed) {
                (true, _) => {
                    "Editing a scratch buffer. Type '.', or ':h' for help, to finish.".to_string()
                }
                (false, true) => format!(
                    "Editing {} ({} line(s)). ':h' for help, '.' to finish.",
                    name,
                    state.editor.lines.len()
                ),
                (false, false) => {
                    format!("New file {}. Type '.', or ':h' for help, to finish.", name)
                }
            }];
            lines.push(crate::editor::help());
            state.login_state = LoginState::Editing;
            ProcessResult {
                lines: lines
                    .into_iter()
                    .map(|t| WasmLine {
                        text: t,
                        line_type: "regular".to_string(),
                    })
                    .collect(),
                next_state: state,
                handled: true,
                status: None,
            }
        }
        "rm" => {
            let flags: Vec<&str> = cmd_parts[1..]
                .iter()
                .filter(|a| a.starts_with('-'))
                .map(|a| a.trim_start_matches('-'))
                .collect();
            let operands: Vec<&str> = cmd_parts[1..]
                .iter()
                .filter(|a| !a.starts_with('-'))
                .copied()
                .collect();

            if operands.is_empty() {
                return ProcessResult::failing(
                    "rm: missing operand".to_string(),
                    state,
                    status::MISUSE,
                );
            }
            // -f, and only -f: there is nothing recursive here to force.
            let force = flags.contains(&"f");
            if flags.iter().any(|f| *f != "f") {
                return ProcessResult::failing(
                    format!(
                        "rm: unrecognized option '-{}'",
                        flags.iter().find(|f| **f != "f").unwrap()
                    ),
                    state,
                    status::MISUSE,
                );
            }

            let mut removed = 0;
            let mut missing = Vec::new();
            for name in operands {
                // A name that cannot be *created* is not a name that cannot be
                // removed: `rm /nope` is a file that is not there. Validating
                // the filename reported a refused creation for a missing file.
                match crate::storage::remove(name) {
                    Ok(()) => removed += 1,
                    Err(_) => missing.push(name.to_string()),
                }
            }

            if missing.is_empty() || force {
                // Real rm is silent on success, and `-f` silences a file that
                // was not there. This printed a line for every removal, so
                // deleting five files scrolled five confirmations away.
                return ProcessResult::quiet(state);
            }

            let mut message = missing
                .iter()
                .map(|n| format!("rm: cannot remove '{}': No such file or directory", n))
                .collect::<Vec<_>>()
                .join("\n");
            if removed > 0 {
                message = format!("removed {} file(s).\n{}", removed, message);
            }
            ProcessResult::failing(message, state, status::ERROR)
        }
        "clear" => ProcessResult {
            lines: vec![WasmLine {
                text: "".to_string(),
                line_type: "clearScreen".to_string(),
            }],
            next_state: state,
            handled: true,
            status: None,
        },
        "matrix" => {
            let mode = if cmd_parts.len() > 1 {
                cmd_parts[1]
            } else {
                "binary"
            };
            if !commands::matrix::MODES.contains(&mode) {
                // The character set is chosen by name, and an unknown one used
                // to become binary rain without a word. Every other argument-
                // taking command refuses a value it cannot use.
                return ProcessResult::failing(
                    format!(
                        "matrix: unknown mode '{}' (known: {})",
                        mode,
                        commands::matrix::MODES.join(", ")
                    ),
                    state,
                    status::MISUSE,
                );
            }
            state.matrix_mode = mode.to_string();
            state.matrix_remaining = commands::matrix::LINE_COUNT;
            // The kernel decides the run is over once the counter hits zero; the
            // display only paces the ticks.
            ProcessResult {
                lines: vec![WasmLine {
                    text: "".to_string(),
                    line_type: "clearScreen".to_string(),
                }],
                next_state: state,
                handled: true,
                status: None,
            }
        }
        "ansi" => match commands::ansi::handle(&state, cmd_parts[1..].to_vec()) {
            // The art prints from the fetch callback; a failed fetch reports its
            // status then, through defer_status.
            Ok(_) => ProcessResult {
                lines: vec![],
                next_state: state,
                handled: true,
                status: Some(status::OK),
            },
            Err(problem) => ProcessResult::failing(problem, state, status::ERROR),
        },
        "exit" => ProcessResult {
            lines: vec![WasmLine {
                text: "exit".to_string(),
                line_type: "internalInstruction".to_string(),
            }],
            next_state: state,
            handled: true,
            status: None,
        },
        "man" => ProcessResult::simple(commands::man::handle(cmd_parts[1..].to_vec()), state),
        "top" => ProcessResult::simple(commands::top::handle(&state), state),
        "who" => ProcessResult::simple(commands::who::handle(&state), state),
        "date" => ProcessResult::simple(commands::date::handle(&state), state),
        "motd" => ProcessResult::simple(commands::motd::handle(&state), state),
        "grep" => ProcessResult::failing(
            "grep: reads what a pipe gives it, e.g. ls | grep bio".to_string(),
            state,
            status::MISUSE,
        ),
        "social" => match commands::social::handle(&state, cmd_parts[1..].to_vec()) {
            commands::social::Outcome::Open(url) => ProcessResult {
                lines: vec![
                    WasmLine {
                        text: format!("Opening uplink to {}...", url),
                        line_type: "regular".to_string(),
                    },
                    // The browser opens it. A terminal has no browser, so there it
                    // prints the URL, which is what the visitor needs.
                    WasmLine {
                        text: url,
                        line_type: "openUrl".to_string(),
                    },
                ],
                next_state: state,
                handled: true,
                status: None,
            },
            commands::social::Outcome::Text(text) => ProcessResult::simple(text, state),
        },
        _ => {
            // Silence here reads as a broken shell. `stats` was advertised by
            // help and routed nowhere, and the only clue was nothing at all.
            match crate::registry::closest(&cmd) {
                Some(suggested) => ProcessResult::failing(
                    format!(
                        "{}: command not found. Did you mean '{}'?",
                        cmd, suggested.name
                    ),
                    state,
                    status::NOT_FOUND,
                ),
                None => ProcessResult::failing(
                    format!("{}: command not found. Type 'help' for the list.", cmd),
                    state,
                    status::NOT_FOUND,
                ),
            }
        }
    }
}

/// One line of an edit session. The buffer lives in `SystemState` because the
/// kernel is stateless — state in, state out — and an edit spans many calls.
fn editor_line(mut state: SystemState, input: &str) -> ProcessResult {
    use crate::editor::Line;

    match crate::editor::Editor::classify(input) {
        Line::Text(text) => {
            state.editor.lines.push(text);
            state.editor.dirty = true;
            ProcessResult {
                lines: vec![],
                next_state: state,
                handled: true,
                status: None,
            }
        }
        Line::Command(command) => {
            let output = state.editor.command(&command);
            ProcessResult::simple(output, state)
        }
        Line::Finish => {
            let editor = state.editor.clone();
            state.login_state = LoginState::Prompt;

            let message = if editor.name.is_empty() {
                format!(
                    "{} line(s) discarded (no filename given).",
                    editor.lines.len()
                )
            } else {
                match crate::storage::write(&editor.name, &editor.body()) {
                    Ok(()) => format!("Wrote {} ({} line(s)).", editor.name, editor.lines.len()),
                    Err(reason) => format!("Could not write {}: {}", editor.name, reason),
                }
            };
            state.editor = crate::editor::Editor::default();
            ProcessResult::simple(message, state)
        }
    }
}

#[cfg(test)]
mod exit_status_tests {
    use super::*;

    /// Feed a sequence of lines through one session, so a later line can see
    /// what an earlier one left behind — which is the only way these are
    /// meaningful. Each line used to get a fresh state, so a test could not
    /// check that one thing does not disturb another.
    fn session(lines: &[&str]) -> Vec<u8> {
        let mut state = SystemState::default();
        let mut out = Vec::new();
        for line in lines {
            state = process_input(state, line).next_state;
            out.push(state.last_exit);
        }
        out
    }

    /// The status of a single command, from a fresh session.
    fn status(input: &str) -> u8 {
        session(&[input])[0]
    }

    #[test]
    fn a_command_that_works_succeeds() {
        assert_eq!(status("whoami"), status::OK);
        assert_eq!(status("ls"), status::OK);
        assert_eq!(status("pwd"), status::OK);
    }

    #[test]
    fn a_name_that_is_not_a_command_is_127() {
        assert_eq!(status("lss"), status::NOT_FOUND);
        assert_eq!(status("zzzz"), status::NOT_FOUND);
    }

    #[test]
    fn a_missing_file_is_an_error() {
        assert_eq!(status("cat /nope"), status::ERROR);
    }

    #[test]
    fn a_bad_option_or_operand_count_is_misuse() {
        assert_eq!(status("ls -a"), status::MISUSE);
        assert_eq!(status("whoami extra"), status::MISUSE);
        assert_eq!(status("ls /pages /posts"), status::MISUSE);
    }

    #[test]
    fn a_delete_that_finds_nothing_is_an_error() {
        assert_eq!(status("rm nothing-here"), status::ERROR);
    }

    #[test]
    fn a_failure_does_not_stick_after_a_success() {
        // The one that was easy to get wrong: with "no status" meaning "keep
        // the previous one", a successful command left the failure in place for
        // ever, so `echo $?` reported 127 after a perfectly good `whoami`.
        assert_eq!(
            session(&["lss", "whoami", "pwd"]),
            vec![status::NOT_FOUND, status::OK, status::OK]
        );
    }

    #[test]
    fn a_keystroke_that_is_not_a_command_leaves_the_status_alone() {
        // Recalling history runs a command to answer a question. If it set a
        // status, the last real command would be forgotten before the visitor
        // could look at it.
        assert_eq!(
            session(&["lss", "_history_push ls", "_history_prev", "_matrix_tick"]),
            vec![status::NOT_FOUND; 4]
        );
    }

    #[test]
    fn a_sub_prompt_is_a_command_but_its_body_is_not() {
        // `mail jane` runs and succeeds, so the status is its own. The line
        // after it is a message body: not a command, so it keeps the status the
        // command left rather than claiming a success of its own.
        assert_eq!(
            session(&["lss", "mail jane", "the body"]),
            vec![status::NOT_FOUND, status::OK, status::OK]
        );
    }

    #[test]
    fn the_status_is_readable_as_dollar_question() {
        let mut state = SystemState::default();
        state = process_input(state, "lss").next_state;
        assert_eq!(commands::echo::handle(&state, vec!["$?"]), "127");
    }
}

/// Keep the history for the next visit. The host decides where that is.
fn save_history(state: &SystemState) {
    if let Ok(json) = serde_json::to_string(&state.history) {
        crate::host::host().setting_write("history", &json);
    }
}

/// Run one internal instruction. See `Instruction` for why these are not
/// commands a visitor can type.
pub fn instruct(mut state: SystemState, instruction: Instruction) -> ProcessResult {
    match instruction {
        Instruction::Boot => {
            state.login_state = LoginState::Boot;
            ProcessResult {
                lines: vec![
                    WasmLine {
                        text: "TECNOTERIO(TM) CORE SYSTEM".to_string(),
                        line_type: "regular".to_string(),
                    },
                    WasmLine {
                        text: "".to_string(),
                        line_type: "regular".to_string(),
                    },
                    WasmLine {
                        text: "LOADING SYSTEM MODULES...".to_string(),
                        line_type: "regular".to_string(),
                    },
                    WasmLine {
                        text: "NET_STACK: TCP/IP v6 READY".to_string(),
                        line_type: "regular".to_string(),
                    },
                    WasmLine {
                        text: "SSH_DAEMON: LISTENING ON PORT 22".to_string(),
                        line_type: "regular".to_string(),
                    },
                    WasmLine {
                        text: "HTTP_DAEMON: READY".to_string(),
                        line_type: "regular".to_string(),
                    },
                    WasmLine {
                        text: "".to_string(),
                        line_type: "regular".to_string(),
                    },
                    WasmLine {
                        text: "CONNECTING TO TECNOTERIO NETWORK...".to_string(),
                        line_type: "regular".to_string(),
                    },
                    WasmLine {
                        text: "CARRIER 14400 / ARQ / V.32bis".to_string(),
                        line_type: "regular".to_string(),
                    },
                    WasmLine {
                        text: "CONNECT 14400/REL - CD 1".to_string(),
                        line_type: "regular".to_string(),
                    },
                    WasmLine {
                        text: "PROTOCOL: LAP-M".to_string(),
                        line_type: "regular".to_string(),
                    },
                    WasmLine {
                        text: "COMPRESSION: V.42bis".to_string(),
                        line_type: "regular".to_string(),
                    },
                    WasmLine {
                        text: "".to_string(),
                        line_type: "regular".to_string(),
                    },
                    WasmLine {
                        text: "*** WELCOME TO THE TECNOTER.IO NODE ***".to_string(),
                        line_type: "regular".to_string(),
                    },
                    WasmLine {
                        text: "".to_string(),
                        line_type: "regular".to_string(),
                    },
                ],
                next_state: state,
                handled: true,
                status: None,
            }
        }
        Instruction::StartLogin => {
            state.login_state = LoginState::Login;
            ProcessResult {
                lines: vec![],
                next_state: state,
                handled: true,
                status: None,
            }
        }
        Instruction::Login(username) => {
            if username == "guest" || username == "bbs" || username == "admin" {
                state.current_user = username.clone();
                if username == "admin" {
                    state.login_state = LoginState::Password;
                } else if username == "bbs" {
                    state.is_authenticated = true;
                    state.login_state = LoginState::BbsMain;
                } else {
                    state.is_authenticated = true;
                    state.login_state = LoginState::Prompt;
                }
                ProcessResult {
                    lines: vec![WasmLine {
                        text: "\n--- ACCESS GRANTED ---".to_string(),
                        line_type: "regular".to_string(),
                    }],
                    next_state: state,
                    handled: true,
                    status: None,
                }
            } else {
                ProcessResult {
                    lines: vec![WasmLine {
                        text: "Login incorrect.".to_string(),
                        line_type: "regular".to_string(),
                    }],
                    next_state: state,
                    handled: true,
                    status: Some(status::ERROR),
                }
            }
        }
        Instruction::ReadInternal(slug) => {
            let mut lines = vec![];
            if let Some(post) = state.posts.iter().find(|p| p.slug == slug) {
                lines.push(WasmLine {
                    text: format!("Reading: {}", post.title.to_uppercase()),
                    line_type: "bbs-title".to_string(),
                });
                lines.push(WasmLine {
                    text: "-".repeat(state.cols.clamp(8, 120)),
                    line_type: "bbs-border".to_string(),
                });
            }
            ProcessResult {
                lines,
                next_state: state,
                handled: true,
                status: None,
            }
        }
        Instruction::HistoryPush(line) => {
            state.push_history(&line);
            save_history(&state);
            ProcessResult {
                lines: vec![],
                next_state: state,
                handled: true,
                status: None,
            }
        }
        Instruction::HistoryPrev => {
            let entry = state.history_prev().unwrap_or_default();
            ProcessResult {
                lines: vec![WasmLine {
                    text: entry,
                    line_type: "history".to_string(),
                }],
                next_state: state,
                handled: true,
                status: None,
            }
        }
        Instruction::HistoryNext => {
            let entry = state.history_next().unwrap_or_default();
            ProcessResult {
                lines: vec![WasmLine {
                    text: entry,
                    line_type: "history".to_string(),
                }],
                next_state: state,
                handled: true,
                status: None,
            }
        }
        Instruction::MatrixTick => {
            if state.matrix_remaining > 0 {
                state.matrix_remaining -= 1;
                let text = commands::matrix::line(&state.matrix_mode, state.cols.clamp(20, 500));
                return ProcessResult {
                    lines: vec![WasmLine {
                        text,
                        line_type: "matrix-line".to_string(),
                    }],
                    next_state: state,
                    handled: true,
                    status: None,
                };
            }
            ProcessResult {
                lines: vec![],
                next_state: state,
                handled: true,
                status: None,
            }
        }
    }
}

#[cfg(test)]
mod pipe_tests {
    use super::*;

    fn state_with_posts() -> SystemState {
        crate::storage::use_empty_store();
        let mut state = SystemState::default();
        for slug in ["hello-world", "node-architecture"] {
            let mut post = crate::state::Post::default();
            post.slug = slug.to_string();
            post.title = slug.to_string();
            post.url = format!("/posts/{}/", slug);
            state.posts.push(post);
        }
        state
    }

    #[test]
    fn grep_keeps_only_the_lines_that_match() {
        let result = process_input(state_with_posts(), "ls -l /posts | grep node");
        assert_eq!(result.lines.len(), 1, "{:?}", result.lines);
        assert!(result.lines[0].text.contains("node-architecture"));
        assert_eq!(result.next_state.last_exit, status::OK);
    }

    #[test]
    fn grep_with_no_match_is_a_failure_like_grep_itself() {
        let result = process_input(state_with_posts(), "ls /posts | grep zzz");
        assert!(result.lines.is_empty());
        assert_eq!(result.next_state.last_exit, status::ERROR);
    }

    #[test]
    fn a_stage_that_cannot_take_piped_input_is_refused() {
        let result = process_input(state_with_posts(), "whoami | less");
        assert!(result
            .lines
            .iter()
            .any(|l| l.text.contains("cannot take piped input")));
        assert_eq!(result.next_state.last_exit, status::ERROR);
    }

    #[test]
    fn an_empty_side_of_a_pipe_is_a_syntax_error() {
        let result = process_input(state_with_posts(), "ls |");
        assert!(result.lines.iter().any(|l| l.text.contains("syntax error")));
        assert_eq!(result.next_state.last_exit, status::MISUSE);
    }

    #[test]
    fn the_stages_chain_left_to_right() {
        let result = process_input(state_with_posts(), "ls /posts | sort | head 1");
        assert_eq!(result.lines.len(), 1);
        assert_eq!(result.next_state.last_exit, status::OK);
    }

    #[test]
    fn wc_counts_what_the_stage_before_it_produced() {
        let result = process_input(state_with_posts(), "ls -l /posts | wc");
        assert_eq!(result.lines[0].text, "2");
    }

    #[test]
    fn a_head_count_that_is_not_a_number_is_misuse() {
        let result = process_input(state_with_posts(), "ls /posts | head many");
        assert_eq!(result.next_state.last_exit, status::MISUSE);
    }

    #[test]
    fn a_command_whose_output_arrives_later_cannot_start_a_pipe() {
        let result = process_input(state_with_posts(), "cat bio | head 2");
        assert!(result
            .lines
            .iter()
            .any(|l| l.text.contains("cannot be piped yet")));
        assert_eq!(result.next_state.last_exit, status::MISUSE);
    }

    #[test]
    fn grep_alone_says_what_it_needs() {
        let result = process_input(state_with_posts(), "grep bio");
        assert!(result.lines.iter().any(|l| l.text.contains("pipe")));
        assert_eq!(result.next_state.last_exit, status::MISUSE);
    }

    #[test]
    fn a_pipe_inside_quotes_is_part_of_the_argument() {
        let result = process_input(state_with_posts(), "echo 'a | b'");
        assert!(result.lines.iter().any(|l| l.text.contains("a | b")));
    }
}

#[cfg(test)]
mod deferred_status_tests {
    use super::*;

    #[test]
    fn a_deferred_status_is_reported_once_from_another_thread() {
        // The fetch callback runs on another thread on the command line, so the
        // status it records has to be visible from this one.
        let store = std::sync::Arc::new(Deferred::new());
        let writer = std::sync::Arc::clone(&store);
        std::thread::spawn(move || writer.set(status::ERROR))
            .join()
            .unwrap();
        assert_eq!(store.take(), Some(status::ERROR));
        assert_eq!(store.take(), None);
    }
}
