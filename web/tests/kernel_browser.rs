// These exercise the WebAssembly exports, which only exist for that target.
// `cargo test` on the host still compiles this file, so it is emptied there
// rather than failing to build.
#![cfg(target_arch = "wasm32")]

//! Kernel tests that need a real browser.
//!
//! Most of the kernel is pure and covered by `#[test]`, which needs nothing
//! running. These are the parts that only exist in a browser: every call goes
//! out to JavaScript and comes back, so anything not serialised is lost, and
//! that round trip is the browser's real contract with the shell.
//!
//! Run with `make test-browser`. They used to be driven from a script that
//! started a browser and scraped the results out of a page; writing them here
//! means they sit next to the code they cover and run with `cargo`.

use js_sys::Promise;
use serde_wasm_bindgen::{from_value, to_value};
use tecnoter_shell::state::LoginState;
use tecnoter_shell::state::{Fortune, Page, Post, SystemState};
use tecnoter_shell::WasmResponse;
use tecnoter_web::Kernel;
use wasm_bindgen_futures::JsFuture;
use wasm_bindgen_test::*;
use web_sys::window;

wasm_bindgen_test_configure!(run_in_browser);

/// One shell session, so a later command can see what an earlier one left —
/// the only way to test that a status, or the working directory, persists.
struct Shell {
    kernel: Kernel,
    state: SystemState,
}

impl Shell {
    fn new() -> Self {
        // The browser gives the kernel its state once, at boot, and then only
        // lines. The fixture goes in the same way.
        let mut kernel = Kernel::new();
        kernel
            .patch(to_value(&fixture()).expect("the fixture serialises"))
            .expect("the kernel takes the fixture");
        Shell {
            kernel,
            state: fixture(),
        }
    }

    /// Feed a line through the real export, exactly as the browser does.
    fn run(&mut self, line: &str) -> (Vec<String>, u8) {
        let response = self.kernel.process_input(line);
        let parsed: WasmResponse = from_value(response).expect("the response deserialises");
        self.state = parsed.state.clone();
        let text = parsed.lines.iter().map(|l| l.text.clone()).collect();
        (text, self.state.last_exit)
    }

    /// Change the state the way a front door would, and send the result to the
    /// kernel, since the kernel is what the next line runs against.
    fn edit(&mut self, change: impl FnOnce(&mut SystemState)) {
        change(&mut self.state);
        self.kernel
            .patch(to_value(&self.state).expect("the state serialises"))
            .expect("the kernel takes the edit");
    }

    fn out(&mut self, line: &str) -> String {
        self.run(line).0.join("\n")
    }

    fn status(&mut self, line: &str) -> u8 {
        self.run(line).1
    }
}

/// The same shape the browser sends, built here rather than in a page, so a
/// field added to the state and forgotten here shows up as a failing test
/// rather than as a default nobody noticed.
fn fixture() -> SystemState {
    let mut state = SystemState::default();
    state.login_state = LoginState::Prompt;
    state.is_authenticated = true;
    state.current_user = "guest".to_string();
    state.version = "test".to_string();
    state.system_info.node_name = "tecnoterio test".to_string();
    state.system_info.uptime = "1 day".to_string();
    state.system_info.load_average = "0.10".to_string();

    let mut post = Post::default();
    post.slug = "node-architecture".to_string();
    post.title = "Node 1 Architecture Overview".to_string();
    post.url = "/posts/node-architecture/".to_string();
    post.date = "2026-01-03".to_string();
    post.tags = vec!["rust".to_string()];
    post.categories = vec!["notes".to_string()];
    state.posts.push(post);

    let mut page = Page::default();
    page.slug = "bio".to_string();
    page.title = "Our Story".to_string();
    page.url = "/pages/bio/".to_string();
    page.tags = vec!["meta".to_string()];
    page.categories = vec!["about".to_string()];
    state.pages.push(page);

    state.fortunes = vec![Fortune {
        text: "a test fortune".to_string(),
    }];
    state
}

#[wasm_bindgen_test]
fn a_command_runs_through_the_export() {
    let mut shell = Shell::new();
    assert_eq!(shell.out("pwd"), "/");
    assert_eq!(shell.status("pwd"), 0);
}

#[wasm_bindgen_test]
fn state_survives_the_round_trip() {
    // Every call goes out to JavaScript and back, so a field that is not
    // serialised is silently lost here. The working directory and the history
    // are the ones that would be missed.
    let mut shell = Shell::new();
    shell.run("cd /posts");
    assert_eq!(shell.out("pwd"), "/posts");
    assert_eq!(shell.state.cwd, "/posts");

    // History is the display's to record: it pushes what the visitor typed with
    // `_history_push` when Enter is pressed, and the kernel stores it. Running a
    // command through the export does not by itself add to the history, which is
    // why this calls the same route the display does rather than pretending the
    // kernel owns it.
    shell.run("_history_push echo remembered");
    assert!(
        shell.state.history.iter().any(|h| h == "echo remembered"),
        "{:?}",
        shell.state.history
    );
    // And the cursor walks it, in the browser as on a terminal.
    assert_eq!(shell.out("_history_prev"), "echo remembered");
}

#[wasm_bindgen_test]
fn an_unknown_command_reports_and_uses_127() {
    let mut shell = Shell::new();
    let text = shell.out("lss");
    assert!(text.contains("command not found"), "{}", text);
    assert!(text.contains("Did you mean 'ls'?"), "{}", text);
    assert_eq!(shell.status("lss"), 127);
}

#[wasm_bindgen_test]
fn a_successful_command_clears_a_previous_failure() {
    // With "no status" meaning "keep the previous one", a failure stuck for
    // ever and `echo $?` reported 127 after a perfectly good `whoami`.
    let mut shell = Shell::new();
    assert_eq!(shell.status("lss"), 127);
    assert_eq!(shell.status("whoami"), 0);
}

#[wasm_bindgen_test]
fn a_keystroke_that_is_not_a_command_leaves_the_status_alone() {
    // Recalling history runs a command to answer a question. If that set a
    // status, the last real command would be forgotten before it was read.
    let mut shell = Shell::new();
    assert_eq!(shell.status("lss"), 127);
    assert_eq!(shell.status("_history_push ls"), 127);
    assert_eq!(shell.status("_history_prev"), 127);
}

#[wasm_bindgen_test]
fn the_exit_status_is_readable_as_dollar_question() {
    let mut shell = Shell::new();
    shell.run("lss");
    assert_eq!(shell.out("echo $?"), "127");
}

#[wasm_bindgen_test]
fn a_directory_lists_the_same_way_it_does_on_a_terminal() {
    let mut shell = Shell::new();
    // Single spaces, as ls prints them.
    assert_eq!(shell.out("ls /"), "categories pages posts tags");
    assert_eq!(shell.out("ls /posts"), "node-architecture");
}

#[wasm_bindgen_test]
fn a_listing_is_laid_out_at_the_width_the_shell_was_given() {
    // ls used to join every entry onto one line however many there were, which
    // a terminal cannot lay out.
    let mut shell = Shell::new();
    for cols in [20usize, 40, 120] {
        shell.edit(|s| s.cols = cols);
        let listing = shell.out("ls /");
        assert!(!listing.is_empty(), "nothing listed at {} columns", cols);
        for line in listing.lines() {
            assert!(
                line.chars().count() <= cols.max(20),
                "at {} columns, a line of {}: {:?}",
                cols,
                line.chars().count(),
                line
            );
        }
    }
}

#[wasm_bindgen_test]
fn a_file_that_is_not_there_is_an_error() {
    let mut shell = Shell::new();
    assert!(shell.out("cat /nope").contains("No such file or directory"));
    assert_eq!(shell.status("cat /nope"), 1);
}

#[wasm_bindgen_test]
fn an_option_a_command_does_not_have_is_refused() {
    let mut shell = Shell::new();
    assert!(shell.out("ls -a").contains("unrecognized option '-a'"));
    assert_eq!(shell.status("ls -a"), 64);
}

#[wasm_bindgen_test]
fn too_many_operands_are_refused() {
    let mut shell = Shell::new();
    assert!(shell.out("whoami extra").contains("too many arguments"));
    assert_eq!(shell.status("whoami extra"), 64);
}

#[wasm_bindgen_test]
fn completion_comes_back_as_the_javascript_value_the_display_receives() {
    let shell = Shell::new();
    let json = js_sys::JSON::stringify(&shell.kernel.complete("whoa", 0))
        .map(String::from)
        .unwrap_or_default();
    assert!(json.contains("\"action\":\"insert\""), "{}", json);
    assert!(json.contains("whoami"), "{}", json);
}

#[wasm_bindgen_test]
fn the_inline_suggestion_is_answered_by_the_kernel() {
    let shell = Shell::new();
    assert_eq!(shell.kernel.suggest("whoa"), "mi");
}

#[wasm_bindgen_test]
fn the_charset_is_reachable_as_an_export() {
    // The renderer and the font build both take their glyph list from here, so
    // this has to be answerable without a page.
    let charset = tecnoter_web::terminal_charset();
    assert!(charset.len() > 90, "only {} glyphs", charset.len());
    assert!(charset.contains(&" ".to_string()));
    assert!(charset.contains(&"═".to_string()));
}

#[wasm_bindgen_test]
fn emoji_are_substituted_rather_than_looked_up() {
    // A canvas has no access to the browser's emoji font, so these two become
    // icons. The stand-in has to be in the charset, and the original must not
    // be, or it would be drawn as the missing-glyph box instead.
    let substitutions = tecnoter_web::glyph_substitutions();
    assert_eq!(substitutions.len(), 2, "{:?}", substitutions);

    let charset = tecnoter_web::terminal_charset();
    for pair in &substitutions {
        let (from, to) = pair.split_once('\t').expect("a from/to pair");
        assert!(
            !charset.contains(&from.to_string()),
            "{} should not be in the charset",
            from
        );
        assert!(
            charset.contains(&to.to_string()),
            "{} should be in the charset",
            to
        );
    }
}

#[wasm_bindgen_test]
fn the_cell_grid_is_driven_through_its_exports() {
    tecnoter_web::screen_new(40, 10);
    assert_eq!(tecnoter_web::screen_size(), vec![40, 10]);

    tecnoter_web::screen_resize(20, 5);
    assert_eq!(tecnoter_web::screen_size(), vec![20, 5]);

    tecnoter_web::screen_write("the quick brown fox jumps over the lazy dog");
    let text = tecnoter_web::screen_text();
    assert!(text.contains("the quick"), "{}", text);
    // Narrowing from forty columns to twenty has to re-wrap, which is the
    // adaptive half and the reason the grid exists in the shell at all.
    assert!(text.contains('\n'), "should have re-wrapped: {:?}", text);
}

/// A command that finishes after it was dispatched still has to report.
///
/// `cat`, `bat`, `curl` and `ansi` return before their fetch resolves, so at the
/// moment they run there is nothing to report. The outcome is recorded and
/// carried by the next command — which is what makes `curl <bad>; echo $?` show
/// the failure instead of a success that never happened.
#[wasm_bindgen_test]
async fn a_failure_that_arrives_late_is_still_reported() {
    let mut shell = Shell::new();
    assert_eq!(shell.status("ping"), 0, "ping should succeed");

    // A page that exists in the state but whose source cannot be fetched: the
    // dispatch succeeds, and it is the fetch that fails.
    // A port nothing is listening on, so the fetch genuinely fails. A path the
    // test runner does not have comes back as a 200 with an HTML page, which
    // takes the success branch and reports nothing.
    let mut page = Page::default();
    page.slug = "gone".to_string();
    page.title = "Gone".to_string();
    page.url = "http://127.0.0.1:1".to_string();
    shell.edit(|s| s.pages.push(page));

    assert_eq!(
        shell.status("cat gone"),
        0,
        "the dispatch itself cannot know"
    );

    // The fetch resolves on a later turn of the event loop, so this has to
    // yield rather than ask again in a tight loop.
    for _ in 0..50 {
        sleep(20).await;
        let status = shell.status("echo tick");
        if status != 0 {
            assert_eq!(status, 1, "a failed fetch should report 1, got {}", status);
            // And it is reported once: the command after it is clean again.
            assert_eq!(shell.status("echo tick"), 0, "the failure stuck");
            return;
        }
    }
    panic!("the deferred status never arrived");
}

/// Yield to the browser's event loop, so a pending fetch can resolve.
async fn sleep(ms: i32) {
    let promise = Promise::new(&mut |resolve, _reject| {
        // `window()` is an Option: there is no window outside a browser, which
        // is the whole reason this test only runs in one.
        if let Some(window) = window() {
            let _ = window.set_timeout_with_callback_and_timeout_and_arguments_0(&resolve, ms);
        }
    });
    let _ = JsFuture::from(promise).await;
}

/// The deferred-status mechanism on its own, before anything depends on a fetch.
#[wasm_bindgen_test]
fn a_deferred_status_is_carried_by_the_next_command() {
    let mut shell = Shell::new();
    assert_eq!(shell.status("ping"), 0);

    tecnoter_shell::shell::defer_status(tecnoter_shell::shell::status::ERROR);
    assert_eq!(
        shell.status("echo tick"),
        1,
        "the deferred status was not carried"
    );
    // Taken, not read: the command after it is clean.
    assert_eq!(shell.status("echo tick"), 0, "the deferred status stuck");
}
