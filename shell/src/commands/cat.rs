use serde::Deserialize;
use crate::state::SystemState;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PageContent {
    pub title: String,
    pub content: String,
}

/// The text, and whether it failed. The shell needs to know: a command that
/// reports a missing file and leaves the previous status standing makes a
/// script carry a failure forward until something else overwrites it.
pub struct CatResult {
    pub text: String,
    pub failed: bool,
}

/// Every file, concatenated, and whether any of them was missing.
///
/// POSIX `cat` takes a list and prints them one after another. It took one here
/// and ignored the rest in silence, so `cat bio stats` printed bio and looked
/// like it had worked.
pub fn handle(state: &SystemState, args: Vec<&str>) -> CatResult {
    if args.is_empty() {
        return CatResult { text: "cat: missing operand".to_string(), failed: true };
    }

    let mut out: Vec<String> = Vec::new();
    let mut missing = false;

    for input_path in &args {
        match one(state, input_path) {
            Some(text) => {
                out.push(text);
            }
            None => {
                // One line per file that is not there, as cat does, and the run
                // still fails at the end.
                missing = true;
                out.push(format!("cat: {}: No such file or directory", input_path));
            }
        }
    }

    CatResult { text: out.join("\n"), failed: missing }
}

fn one(state: &SystemState, input_path: &str) -> Option<String> {
    let leaf = input_path.split('/').filter(|s| !s.is_empty()).last().unwrap_or(input_path);

    // A file the visitor created with `edit` is stored locally rather than
    // fetched, so it is checked before the network path.
    if let Some(body) = crate::storage::read(leaf) {
        // Decoded here as well as in `ui::emit`: a stored file is returned as a
        // value and never passes through the emit path, so `&rsquo;` rendered
        // literally for a visitor's own note and correctly for a page.
        let body = crate::text::decode_entities(&body);
        return Some(format!("{}\n{}", leaf, body.trim_end_matches('\n')));
    }

    let found = crate::fs::resolve_content(state, input_path)?;
    let url = if found.url.ends_with('/') {
        format!("{}index.json", found.url)
    } else {
        format!("{}/index.json", found.url)
    };

    let debug_mode = state.debug_mode;
    let display_title = found.title;

    crate::http::get_text(
        url,
        move |body| match serde_json::from_str::<PageContent>(&body) {
            // The title and the body. Printing only the title left a page that
            // looked like it had loaded and was empty.
            Ok(page) => {
                crate::ui::say(&format!("\n# {}\n", page.title));
                crate::ui::say(&page.content);
            }
            Err(e) => {
                if debug_mode {
                    crate::ui::debug(&format!("cat: JSON parse error: {}", e));
                }
                // The body arrived but is not what was asked for. That is a
                // failure, and it used to report success: the raw text was
                // printed, so it looked like a page that had loaded.
                crate::shell::defer_status(crate::shell::status::BAD_DATA);
                // The raw body, which is what a page with no front-matter title
                // would have given us anyway.
                crate::ui::say(&body);
            }
        },
        move |reason| {
            if debug_mode {
                crate::ui::debug(&format!("cat: {}", reason));
            }
            crate::shell::defer_status(crate::shell::status::ERROR);
            crate::ui::say(&format!("cat: {}", reason));
        },
    );

    Some(format!("Reading {}...", display_title))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::SystemState;

    fn state() -> SystemState {
        crate::storage::use_empty_store();
        let mut state = SystemState::default();
        let mut page = crate::state::Page::default();
        page.slug = "bio".to_string();
        page.title = "Bio".to_string();
        page.url = "/pages/bio/".to_string();
        state.pages.push(page);
        state
    }

    #[test]
    fn a_missing_operand_is_an_error() {
        let result = handle(&state(), vec![]);
        assert!(result.failed);
        assert!(result.text.contains("missing operand"), "{}", result.text);
    }

    #[test]
    fn every_operand_is_read_not_just_the_first() {
        // It took one operand and ignored the rest in silence, so `cat bio stats`
        // printed bio and looked like it had worked.
        let mut state = state();
        let mut second = crate::state::Page::default();
        second.slug = "stats".to_string();
        second.title = "Stats".to_string();
        second.url = "/pages/stats/".to_string();
        state.pages.push(second);

        let result = handle(&state, vec!["bio", "stats"]);
        assert!(!result.failed);
        assert!(result.text.contains("Bio"), "{}", result.text);
        assert!(result.text.contains("Stats"), "{}", result.text);
    }

    #[test]
    fn a_file_that_is_not_there_is_reported_and_fails() {
        let result = handle(&state(), vec!["bio", "nope"]);
        assert!(result.failed, "a missing file must not report success");
        assert!(result.text.contains("nope: No such file or directory"), "{}", result.text);
        // And the one that was there is still printed.
        assert!(result.text.contains("Bio"), "{}", result.text);
    }
}
