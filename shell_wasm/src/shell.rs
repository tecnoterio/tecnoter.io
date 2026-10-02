use crate::state::SystemState;
use crate::commands;
use crate::bbs;
use crate::WasmLine;

pub struct ProcessResult {
    pub lines: Vec<WasmLine>,
    pub next_state: SystemState,
    pub handled: bool,
}

impl ProcessResult {
    pub fn simple(text: String, next_state: SystemState) -> Self {
        Self {
            lines: vec![WasmLine { text, line_type: "regular".to_string() }],
            next_state,
            handled: true,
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
    dispatch(state, input)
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
    if state.login_state == "BBS_PAUSE" {
        state.login_state = state.return_state.clone();
        if state.login_state == "BBS_MAIN" {
            return ProcessResult { lines: bbs::render_main_menu(&state), next_state: state, handled: true };
        }
        if state.login_state == "BBS_POSTS" {
            return ProcessResult { lines: bbs::render_post_list(&state), next_state: state, handled: true };
        }
        return ProcessResult { lines: vec![], next_state: state, handled: true };
    }

    if state.login_state == "PASSWORD" {
        // Simple fixed password for demo
        if input == "admin" || input == "password" || input == "tecnoter" {
            state.is_authenticated = true;
            state.login_state = "PROMPT".to_string();
            return ProcessResult {
                lines: vec![
                    WasmLine { text: "********".to_string(), line_type: "regular".to_string() },
                    WasmLine { text: "Authentication successful.".to_string(), line_type: "regular".to_string() },
                ],
                next_state: state,
                handled: true,
            };
        } else {
            state.login_state = "LOGIN".to_string();
            return ProcessResult {
                lines: vec![
                    WasmLine { text: "********".to_string(), line_type: "regular".to_string() },
                    WasmLine { text: "Login incorrect.".to_string(), line_type: "regular".to_string() },
                ],
                next_state: state,
                handled: true,
            };
        }
    }

    if state.login_state == "MAIL" {
        state.login_state = "PROMPT".to_string();
        state.mail_recipient = None;
        return ProcessResult::simple("Mail sent.".to_string(), state);
    }

    if state.login_state == "EDITING" {
        return editor_line(state, input);
    }

    if state.login_state == "MESSAGE" {
        state.login_state = "PROMPT".to_string();
        return ProcessResult::simple("Message sent.".to_string(), state);
    }

    if cmd_parts.is_empty() {
        return ProcessResult {
            lines: vec![],
            next_state: state,
            handled: true,
        };
    }

    let cmd = cmd_parts[0].to_lowercase();

    // Checked before anything runs, so a mistyped option is reported rather
    // than ignored. Internal commands and the menu keystrokes are exempt: they
    // are not a command line.
    if !cmd.starts_with('_') && !state.login_state.starts_with("BBS") {
        if let Some(problem) = crate::registry::check_args(&cmd, &cmd_parts[1..]) {
            return ProcessResult::simple(problem, state);
        }
    }

    // Internal commands
    if cmd.starts_with('_') {
        match cmd.as_str() {
            "_boot" => {
                state.login_state = "BOOT".to_string();
                return ProcessResult {
                    lines: vec![
                        WasmLine { text: "TECNOTERIO(TM) CORE SYSTEM".to_string(), line_type: "regular".to_string() },
                        WasmLine { text: "".to_string(), line_type: "regular".to_string() },
                        WasmLine { text: "LOADING SYSTEM MODULES...".to_string(), line_type: "regular".to_string() },
                        WasmLine { text: "NET_STACK: TCP/IP v6 READY".to_string(), line_type: "regular".to_string() },
                        WasmLine { text: "SSH_DAEMON: LISTENING ON PORT 22".to_string(), line_type: "regular".to_string() },
                        WasmLine { text: "HTTP_DAEMON: READY".to_string(), line_type: "regular".to_string() },
                        WasmLine { text: "".to_string(), line_type: "regular".to_string() },
                        WasmLine { text: "CONNECTING TO TECNOTERIO NETWORK...".to_string(), line_type: "regular".to_string() },
                        WasmLine { text: "CARRIER 14400 / ARQ / V.32bis".to_string(), line_type: "regular".to_string() },
                        WasmLine { text: "CONNECT 14400/REL - CD 1".to_string(), line_type: "regular".to_string() },
                        WasmLine { text: "PROTOCOL: LAP-M".to_string(), line_type: "regular".to_string() },
                        WasmLine { text: "COMPRESSION: V.42bis".to_string(), line_type: "regular".to_string() },
                        WasmLine { text: "".to_string(), line_type: "regular".to_string() },
                        WasmLine { text: "*** WELCOME TO THE TECNOTER.IO NODE ***".to_string(), line_type: "regular".to_string() },
                        WasmLine { text: "".to_string(), line_type: "regular".to_string() },
                    ],
                    next_state: state,
                    handled: true,
                };
            },
            "_start_login" => {
                state.login_state = "LOGIN".to_string();
                return ProcessResult {
                    lines: vec![],
                    next_state: state,
                    handled: true,
                };
            },
            "_login" => {
                let username = if cmd_parts.len() > 1 { cmd_parts[1].to_lowercase() } else { "".to_string() };
                if username == "guest" || username == "bbs" || username == "admin" {
                    state.current_user = username.clone();
                    if username == "admin" {
                         state.login_state = "PASSWORD".to_string();
                    } else if username == "bbs" {
                         state.is_authenticated = true;
                         state.login_state = "BBS_MAIN".to_string();
                    } else {
                         state.is_authenticated = true;
                         state.login_state = "PROMPT".to_string();
                    }
                    return ProcessResult {
                        lines: vec![
                            WasmLine { text: "\n--- ACCESS GRANTED ---".to_string(), line_type: "regular".to_string() },
                        ],
                        next_state: state,
                        handled: true,
                    };
                } else {
                    return ProcessResult {
                        lines: vec![
                            WasmLine { text: "Login incorrect.".to_string(), line_type: "regular".to_string() },
                        ],
                        next_state: state,
                        handled: true,
                    };
                }
            },
            "_read_internal" => {
                let slug = if cmd_parts.len() > 1 { cmd_parts[1] } else { "" };
                let mut lines = vec![];
                if let Some(post) = state.posts.iter().find(|p| p.slug == slug) {
                    lines.push(WasmLine { text: format!("Reading: {}", post.title.to_uppercase()), line_type: "bbs-title".to_string() });
                    lines.push(WasmLine { text: "-".repeat(state.cols.clamp(8, 120)), line_type: "bbs-border".to_string() });
                }
                return ProcessResult {
                    lines,
                    next_state: state,
                    handled: true,
                };
            },
            "_history_push" => {
                let line = cmd_parts[1..].join(" ");
                state.push_history(&line);
                return ProcessResult { lines: vec![], next_state: state, handled: true };
            }
            "_history_prev" => {
                let entry = state.history_prev().unwrap_or_default();
                return ProcessResult {
                    lines: vec![WasmLine { text: entry, line_type: "history".to_string() }],
                    next_state: state,
                    handled: true,
                };
            }
            "_history_next" => {
                let entry = state.history_next().unwrap_or_default();
                return ProcessResult {
                    lines: vec![WasmLine { text: entry, line_type: "history".to_string() }],
                    next_state: state,
                    handled: true,
                };
            }
            "_matrix_tick" => {
                if state.matrix_remaining > 0 {
                    state.matrix_remaining -= 1;
                    let text = commands::matrix::line(&state.matrix_mode, state.cols.clamp(20, 500));
                    return ProcessResult {
                        lines: vec![WasmLine { text, line_type: "matrix-line".to_string() }],
                        next_state: state,
                        handled: true,
                    };
                }
                return ProcessResult { lines: vec![], next_state: state, handled: true };
            }
            _ => {}
        }
    }

    // BBS State Overrides
    if state.login_state.starts_with("BBS") {
         // Check for numeric choice first
         if let Ok(num) = cmd.parse::<usize>() {
            if num > 0 {
                if state.login_state == "BBS_MAIN" {
                    if num <= state.pages.len() {
                        let slug = &state.pages[num - 1].slug;
                        let output = commands::cat::handle(&state, vec![slug]);
                        state.return_state = "BBS_MAIN".to_string();
                        state.login_state = "BBS_PAUSE".to_string();
                        return ProcessResult::simple(output, state);
                    }
                } else if state.login_state == "BBS_POSTS" {
                    let filtered_posts: Vec<_> = if state.cwd.starts_with("/categories/") {
                        let cat = &state.cwd[12..];
                        state.posts.iter().filter(|p| p.categories.contains(&cat.to_string())).collect()
                    } else if state.cwd.starts_with("/tags/") {
                        let tag = &state.cwd[6..];
                        state.posts.iter().filter(|p| p.tags.contains(&tag.to_string())).collect()
                    } else {
                        state.posts.iter().collect()
                    };

                    if num <= filtered_posts.len() {
                        let post = filtered_posts[num - 1];
                        let output = commands::cat::handle(&state, vec![&post.slug]);
                        state.return_state = "BBS_MAIN".to_string();
                        state.login_state = "BBS_PAUSE".to_string();
                        return ProcessResult::simple(output, state);
                    }
                } else if state.login_state == "BBS_CATEGORIES" {
                    let mut cats: Vec<String> = state.posts.iter().flat_map(|p| p.categories.clone()).collect();
                    cats.sort();
                    cats.dedup();
                    if num <= cats.len() {
                        state.cwd = format!("/categories/{}", cats[num - 1]);
                        state.login_state = "BBS_POSTS".to_string();
                        return ProcessResult { lines: bbs::render_post_list(&state), next_state: state, handled: true };
                    }
                }
            }
         }

         match cmd.as_str() {
            "q" => {
                state.login_state = "PROMPT".to_string();
                return ProcessResult::simple("Returned to system shell.".to_string(), state);
            },
            "m" => {
                state.login_state = "BBS_MAIN".to_string();
                return ProcessResult { lines: bbs::render_main_menu(&state), next_state: state, handled: true };
            },
            "r" | "l" => {
                state.login_state = "BBS_POSTS".to_string();
                return ProcessResult { lines: bbs::render_post_list(&state), next_state: state, handled: true };
            },
            "s" => {
                state.return_state = "BBS_MAIN".to_string();
                state.login_state = "BBS_PAUSE".to_string();
                return ProcessResult { lines: bbs::render_system_stats(&state), next_state: state, handled: true };
            },
            "c" => {
                state.login_state = "BBS_CATEGORIES".to_string();
                return ProcessResult { lines: bbs::render_category_list(&state), next_state: state, handled: true };
            },
            "u" => {
                state.return_state = "BBS_MAIN".to_string();
                state.login_state = "BBS_PAUSE".to_string();
                return ProcessResult { lines: bbs::render_user_list(&state), next_state: state, handled: true };
            },
            "?" | "h" | "help" => {
                return ProcessResult { lines: bbs::render_help(&state), next_state: state, handled: true };
            },
            _ => {}
         }
    }

    // Standard Shell Commands (also work in BBS sometimes)
    match cmd.as_str() {
        "ping" => {
            ProcessResult::simple("PONG (WASM Core Online)".to_string(), state)
        },
        "help" => ProcessResult::simple(commands::help::handle(), state),
        "curl" => ProcessResult::simple(commands::curl::handle(&state, cmd_parts[1..].to_vec()), state),
        "ls" => ProcessResult::simple(commands::ls::handle(&state, cmd_parts[1..].to_vec()), state),
        "cd" => {
            let res = commands::cd::handle(&state, cmd_parts[1..].to_vec());
            state.cwd = res.new_path;
            ProcessResult::simple(res.message, state)
        },
        "stats" => ProcessResult::simple(commands::stats::handle(&state), state),
        "whoami" => ProcessResult::simple(commands::whoami::handle(&state), state),
        "fortune" => {
            if state.login_state.starts_with("BBS") {
                state.return_state = "BBS_MAIN".to_string();
                state.login_state = "BBS_PAUSE".to_string();
            }
            ProcessResult::simple(commands::fortune::handle(&state), state)
        },
        "cowsay" => {
            if state.login_state.starts_with("BBS") {
                state.return_state = "BBS_MAIN".to_string();
                state.login_state = "BBS_PAUSE".to_string();
            }
            let art = commands::cowsay::handle(cmd_parts[1..].to_vec());
            ProcessResult {
                lines: vec![WasmLine { text: art, line_type: "cowsay".to_string() }],
                next_state: state,
                handled: true,
            }
        },
        "uptime" => {
            if state.login_state.starts_with("BBS") {
                state.return_state = "BBS_MAIN".to_string();
                state.login_state = "BBS_PAUSE".to_string();
            }
            ProcessResult::simple(commands::uptime::handle(&state), state)
        },
        "weather" | "climate" => {
            if state.login_state.starts_with("BBS") {
                state.return_state = "BBS_MAIN".to_string();
                state.login_state = "BBS_PAUSE".to_string();
            }
            ProcessResult::simple(commands::weather::handle(), state)
        },
        "bbs" => {
            if cmd_parts.len() > 1 {
                let sub_cmd = cmd_parts[1].to_lowercase();
                match sub_cmd.as_str() {
                    "r" | "l" => {
                        state.login_state = "BBS_POSTS".to_string();
                        return ProcessResult { lines: bbs::render_post_list(&state), next_state: state, handled: true };
                    },
                    "c" => {
                        state.login_state = "BBS_CATEGORIES".to_string();
                        return ProcessResult { lines: bbs::render_category_list(&state), next_state: state, handled: true };
                    },
                    "s" => {
                        state.return_state = "BBS_MAIN".to_string();
                        state.login_state = "BBS_PAUSE".to_string();
                        return ProcessResult { lines: bbs::render_system_stats(&state), next_state: state, handled: true };
                    },
                    "u" => {
                        state.return_state = "BBS_MAIN".to_string();
                        state.login_state = "BBS_PAUSE".to_string();
                        return ProcessResult { lines: bbs::render_user_list(&state), next_state: state, handled: true };
                    },
                    _ => {
                        state.login_state = "BBS_MAIN".to_string();
                        return ProcessResult { lines: bbs::render_main_menu(&state), next_state: state, handled: true };
                    }
                }
            }
            state.login_state = "BBS_MAIN".to_string();
            return ProcessResult { lines: bbs::render_main_menu(&state), next_state: state, handled: true };
        },
        "cat" => ProcessResult::simple(commands::cat::handle(&state, cmd_parts[1..].to_vec()), state),
        "pwd" => ProcessResult::simple(commands::pwd::handle(&state), state),
        "mount" => ProcessResult::simple(commands::mount::handle(&state), state),
        "bat" => {
            let (mut lines, message) = commands::bat::handle(&state, cmd_parts[1..].to_vec());
            if !message.is_empty() {
                lines.push(WasmLine { text: message, line_type: "regular".to_string() });
            }
            return ProcessResult { lines, next_state: state, handled: true };
        }
        "mail" => {
            if cmd_parts.len() < 2 {
                return ProcessResult::simple("Usage: mail [username]".to_string(), state);
            }
            state.mail_recipient = Some(cmd_parts[1].to_string());
            state.login_state = "MAIL".to_string();
            ProcessResult {
                lines: vec![],
                next_state: state,
                handled: true,
            }
        },
        "msg" | "message" => {
            state.login_state = "MESSAGE".to_string();
            ProcessResult {
                lines: vec![],
                next_state: state,
                handled: true,
            }
        },
        "edit" => {
            let name = cmd_parts.get(1).copied().unwrap_or("");
            if !name.is_empty() {
                if let Err(reason) = crate::storage::validate(name) {
                    return ProcessResult::simple(format!("edit: {}", reason), state);
                }
            }
            let body = if name.is_empty() { String::new() } else { crate::storage::read(name).unwrap_or_default() };
            let existed = !name.is_empty() && crate::storage::read(name).is_some();
            state.editor = crate::editor::Editor::new(name, &body);

            let mut lines = vec![match (name.is_empty(), existed) {
                (true, _) => "Editing a scratch buffer. Type '.', or ':h' for help, to finish.".to_string(),
                (false, true) => format!("Editing {} ({} line(s)). ':h' for help, '.' to finish.", name, state.editor.lines.len()),
                (false, false) => format!("New file {}. Type '.', or ':h' for help, to finish.", name),
            }];
            lines.push(crate::editor::help());
            state.login_state = "EDITING".to_string();
            return ProcessResult { lines: lines.into_iter().map(|t| WasmLine { text: t, line_type: "regular".to_string() }).collect(), next_state: state, handled: true };
        }
        "rm" => {
            let name = match cmd_parts.get(1) {
                Some(n) => *n,
                None => return ProcessResult::simple("Usage: rm [file]".to_string(), state),
            };
            if let Err(reason) = crate::storage::validate(name) {
                return ProcessResult::simple(format!("rm: {}", reason), state);
            }
            return match crate::storage::remove(name) {
                Ok(()) => ProcessResult::simple(format!("rm: removed {}", name), state),
                Err(_) => ProcessResult::simple(format!("rm: {}: no such file", name), state),
            };
        }
        "clear" => {
            ProcessResult {
                lines: vec![WasmLine { text: "".to_string(), line_type: "clearScreen".to_string() }],
                next_state: state,
                handled: true,
            }
        },
        "matrix" => {
            let mode = if cmd_parts.len() > 1 { cmd_parts[1] } else { "binary" };
            state.matrix_mode = mode.to_string();
            state.matrix_remaining = commands::matrix::LINE_COUNT;
            // The kernel decides the run is over once the counter hits zero; the
            // display only paces the ticks.
            return ProcessResult {
                lines: vec![WasmLine { text: "".to_string(), line_type: "clearScreen".to_string() }],
                next_state: state,
                handled: true,
            };
        },
        "ansi" => {
            let _ = commands::ansi::handle(&state, cmd_parts[1..].to_vec());
            ProcessResult {
                lines: vec![],
                next_state: state,
                handled: true,
            }
        },
        "exit" => {
            ProcessResult {
                lines: vec![WasmLine { text: "exit".to_string(), line_type: "internalInstruction".to_string() }],
                next_state: state,
                handled: true,
            }
        },
        "man" => ProcessResult::simple(commands::man::handle(cmd_parts[1..].to_vec()), state),
        "top" => ProcessResult::simple(commands::top::handle(&state), state),
        "who" => ProcessResult::simple(commands::who::handle(&state), state),
        "date" => ProcessResult::simple(commands::date::handle(&state), state),
        "motd" => ProcessResult::simple(commands::motd::handle(&state), state),
        "social" => {
            let output = commands::social::handle(&state, cmd_parts[1..].to_vec());
            if output.starts_with("_OPEN_URL_") {
                let url = output.replace("_OPEN_URL_", "");
                return ProcessResult {
                    lines: vec![
                        WasmLine { text: format!("Opening uplink to {}...", url), line_type: "regular".to_string() },
                        WasmLine { text: output, line_type: "internalInstruction".to_string() }
                    ],
                    next_state: state,
                    handled: true,
                };
            }
            ProcessResult::simple(output, state)
        },
        _ => {
            // Silence here reads as a broken shell. `stats` was advertised by
            // help and routed nowhere, and the only clue was nothing at all.
            match crate::registry::closest(&cmd) {
                Some(suggested) => ProcessResult::simple(
                    format!("{}: command not found. Did you mean '{}'?",
                        cmd, suggested.name),
                    state,
                ),
                None => ProcessResult::simple(
                    format!("{}: command not found. Type 'help' for the list.", cmd),
                    state,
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
            ProcessResult { lines: vec![], next_state: state, handled: true }
        }
        Line::Command(command) => {
            let output = state.editor.command(&command);
            ProcessResult::simple(output, state)
        }
        Line::Finish => {
            let editor = state.editor.clone();
            state.login_state = "PROMPT".to_string();

            let message = if editor.name.is_empty() {
                format!("{} line(s) discarded (no filename given).", editor.lines.len())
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
