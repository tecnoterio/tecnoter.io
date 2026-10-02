use serde::Deserialize;
use crate::http;
use crate::ui;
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

pub fn handle(state: &SystemState, args: Vec<&str>) -> CatResult {
    if args.is_empty() {
        return CatResult { text: "cat: missing operand".to_string(), failed: true };
    }

    let input_path = args[0];
    let resolved_path = crate::fs::resolve_path(&state.cwd, input_path);

    // Be permissive the way the shell has always been: "bio", "/pages/bio" and
    // "pages/bio" should all reach the same page.
    let search_slug = resolved_path.split('/').last().unwrap_or(input_path);
    let search_slug = if search_slug.is_empty() { input_path } else { search_slug };

    // A file the visitor created with `edit` is stored locally rather than
    // fetched, so it is checked before the network path.
    if let Some(body) = crate::storage::read(search_slug) {
        // Decoded here as well as in `ui::emit`: a stored file is returned as a
        // value and never passes through the emit path, so `&rsquo;` rendered
        // literally for a visitor's own note and correctly for a page.
        let body = crate::text::decode_entities(&body);
        return CatResult { text: format!("{}\n{}", search_slug, body.trim_end_matches('\n')), failed: false };
    }

    let (title, item_url) = match crate::fs::content_url(state, search_slug) {
        Some(found) => found,
        None => return CatResult {
            text: format!("cat: {}: No such file or directory", input_path),
            failed: true,
        },
    };

    let url = if item_url.ends_with('/') {
        format!("{}index.json", item_url)
    } else {
        format!("{}/index.json", item_url)
    };

    let debug_mode = state.debug_mode;
    let display_title = title.clone();

    http::get_text(
        url,
        move |body| match serde_json::from_str::<PageContent>(&body) {
            Ok(page) => {
                ui::say(&format!("\n# {}\n", page.title));
                ui::say(&page.content);
            }
            Err(e) => {
                if debug_mode {
                    ui::debug(&format!("cat: JSON parse error: {}", e));
                }
                // Fall back to the raw body, which is what a page with no
                // front-matter title would have given us anyway.
                ui::say(&body);
            }
        },
        move |reason| {
            if debug_mode {
                ui::debug(&format!("cat: {}", reason));
            }
            ui::say(&format!("cat: {}", reason));
        },
    );

    CatResult { text: format!("Reading {}...", display_title), failed: false }
}
