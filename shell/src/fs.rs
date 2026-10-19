//! The virtual filesystem.
//!
//! Directory contents are derived from `SystemState` rather than stored. The
//! display used to rebuild an equivalent tree in `terminal.js` from `index.json`
//! and `completer.rs` re-derived it a third time; all three could disagree.
//! `ls` and the completer both come through here now.

use crate::state::SystemState;

const TOP_LEVEL: [&str; 4] = ["categories", "pages", "posts", "tags"];

/// Resolve `path` against `current_cwd`. Absolute paths win; `..` from the root
/// stays at the root, which is all the virtual tree has room for.
pub fn resolve_path(current_cwd: &str, path: &str) -> String {
    let path = path.trim();
    if path.starts_with('/') {
        return normalize(path);
    }
    if path == ".." {
        return "/".to_string();
    }
    if path == "." || path.is_empty() {
        return current_cwd.to_string();
    }

    let joined = if current_cwd == "/" {
        format!("/{}", path)
    } else {
        format!("{}/{}", current_cwd, path)
    };
    normalize(&joined)
}

fn normalize(path: &str) -> String {
    let mut out = String::from("/");
    for segment in path.split('/').filter(|s| !s.is_empty()) {
        if segment == "." {
            continue;
        }
        if out.len() > 1 {
            out.push('/');
        }
        out.push_str(segment);
    }
    out
}

fn sorted_dedup(mut values: Vec<String>) -> Vec<String> {
    values.sort();
    values.dedup();
    values
}

fn slugs_with(state: &SystemState, field: TagField, value: &str) -> Vec<String> {
    let mut out: Vec<String> = state
        .posts
        .iter()
        .filter(|p| matches(field, &p.tags, &p.categories, value))
        .map(|p| p.slug.clone())
        .collect();
    out.extend(
        state
            .pages
            .iter()
            .filter(|p| matches(field, &p.tags, &p.categories, value))
            .map(|p| p.slug.clone()),
    );
    out
}

#[derive(Clone, Copy)]
enum TagField {
    Tag,
    Category,
}

fn matches(field: TagField, tags: &[String], categories: &[String], value: &str) -> bool {
    let list = match field {
        TagField::Tag => tags,
        TagField::Category => categories,
    };
    list.iter().any(|t| t == value)
}

/// The entries directly inside `path`, or `None` if `path` is not a directory.
pub fn get_directory_contents(state: &SystemState, path: &str) -> Option<Vec<String>> {
    match path {
        // Visitor files sit at the root alongside the content directories, which
        // is where `edit notes.txt` put them.
        "/" => {
            let mut entries: Vec<String> = TOP_LEVEL.iter().map(|s| s.to_string()).collect();
            entries.extend(crate::storage::list());
            Some(entries)
        }
        "/posts" => Some(state.posts.iter().map(|p| p.slug.clone()).collect()),
        "/pages" => Some(state.pages.iter().map(|p| p.slug.clone()).collect()),
        "/tags" => Some(sorted_dedup(
            state
                .posts
                .iter()
                .flat_map(|p| p.tags.clone())
                .chain(state.pages.iter().flat_map(|p| p.tags.clone()))
                .collect(),
        )),
        "/categories" => Some(sorted_dedup(
            state
                .posts
                .iter()
                .flat_map(|p| p.categories.clone())
                .chain(state.pages.iter().flat_map(|p| p.categories.clone()))
                .collect(),
        )),
        p => {
            if let Some(tag) = p.strip_prefix("/tags/") {
                if !tag.is_empty() && !tag.contains('/') {
                    return Some(slugs_with(state, TagField::Tag, tag));
                }
            }
            if let Some(cat) = p.strip_prefix("/categories/") {
                if !cat.is_empty() && !cat.contains('/') {
                    return Some(slugs_with(state, TagField::Category, cat));
                }
            }
            None
        }
    }
}

/// Whether `path` names a directory. Used to decide whether a completion gets a
/// trailing slash.
pub fn is_dir(state: &SystemState, path: &str) -> bool {
    get_directory_contents(state, path).is_some()
}

/// What a content path refers to.
pub struct Content {
    pub title: String,
    pub url: String,
    /// The directory it was reached through, for the caller to report.
    pub collection: &'static str,
}

/// Resolve a content path.
///
/// `cat` and `bat` used to keep only the last segment and search the whole site
/// for it, so `cat /tags/rust/bio` read the *page* called bio rather than the
/// post of that name in the rust tag — silently, and with a title that made it
/// look right. The directory is honoured when there is one; a bare slug stays
/// permissive, because `cat bio` has always meant "whatever bio is".
pub fn resolve_content(state: &SystemState, path: &str) -> Option<Content> {
    let resolved = resolve_path(&state.cwd, path);
    let segments: Vec<&str> = resolved.split('/').filter(|s| !s.is_empty()).collect();

    match segments.as_slice() {
        // A bare name, or a name with no collection in front of it.
        [] => None,
        [one] => from_slug(state, one, "content"),
        ["posts", rest @ ..] => scoped(rest, &plain(state, false), "posts"),
        ["pages", rest @ ..] => scoped(rest, &plain(state, true), "pages"),
        ["tags", tag, rest @ ..] => {
            let tag = *tag;
            scoped(rest, &tagged(state, tag, false), "tags")
        }
        ["categories", category, rest @ ..] => {
            let category = *category;
            scoped(rest, &tagged(state, category, true), "categories")
        }
        _ => None,
    }
}

/// Posts and pages carrying a tag or a category.
///
/// They are different types, so they cannot be chained; a real filesystem would
/// not have had that problem, which is what makes it worth a comment.
fn tagged<'a>(
    state: &'a SystemState,
    key: &str,
    by_category: bool,
) -> Vec<(&'a str, String, String)> {
    let mut out = Vec::new();
    for post in &state.posts {
        let fields = if by_category {
            &post.categories
        } else {
            &post.tags
        };
        if fields.iter().any(|t| t == key) {
            out.push((post.slug.as_str(), post.title.clone(), post.url.clone()));
        }
    }
    for page in &state.pages {
        let fields = if by_category {
            &page.categories
        } else {
            &page.tags
        };
        if fields.iter().any(|t| t == key) {
            out.push((page.slug.as_str(), page.title.clone(), page.url.clone()));
        }
    }
    out
}

/// Every post, or every page.
fn plain<'a>(state: &'a SystemState, pages: bool) -> Vec<(&'a str, String, String)> {
    if pages {
        state
            .pages
            .iter()
            .map(|p| (p.slug.as_str(), p.title.clone(), p.url.clone()))
            .collect()
    } else {
        state
            .posts
            .iter()
            .map(|p| (p.slug.as_str(), p.title.clone(), p.url.clone()))
            .collect()
    }
}

/// The last segment of a path below a collection, which may be several deep.
fn scoped(
    rest: &[&str],
    items: &[(&str, String, String)],
    collection: &'static str,
) -> Option<Content> {
    let slug = rest.last()?;
    let (_, title, url) = items.iter().find(|(s, _, _)| *s == *slug)?;
    Some(Content {
        title: title.clone(),
        url: url.clone(),
        collection,
    })
}

fn from_slug(state: &SystemState, slug: &str, collection: &'static str) -> Option<Content> {
    if let Some(page) = state.pages.iter().find(|p| p.slug == slug) {
        return Some(Content {
            title: page.title.clone(),
            url: page.url.clone(),
            collection,
        });
    }
    state
        .posts
        .iter()
        .find(|p| p.slug == slug)
        .map(|p| Content {
            title: p.title.clone(),
            url: p.url.clone(),
            collection,
        })
}

/// The fetch URL for a post or page slug, or `None` if nothing matches.
pub fn content_url(state: &SystemState, slug: &str) -> Option<(String, String)> {
    if let Some(page) = state.pages.iter().find(|p| p.slug == slug) {
        return Some((page.title.clone(), page.url.clone()));
    }
    state
        .posts
        .iter()
        .find(|p| p.slug == slug)
        .map(|p| (p.title.clone(), p.url.clone()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state_with_one_post() -> SystemState {
        let mut state = SystemState::default();
        let mut post = crate::state::Post::default();
        post.slug = "hello".to_string();
        post.title = "Hello".to_string();
        post.url = "/posts/hello/".to_string();
        post.tags = vec!["rust".to_string(), "wasm".to_string()];
        post.categories = vec!["notes".to_string()];
        state.posts.push(post);
        let mut page = crate::state::Page::default();
        page.slug = "bio".to_string();
        page.title = "Bio".to_string();
        page.url = "/bio/".to_string();
        page.tags = vec!["meta".to_string()];
        page.categories = vec!["about".to_string()];
        state.pages.push(page);
        state
    }

    #[test]
    fn resolve_collapses_repeated_slashes() {
        assert_eq!(resolve_path("/", "/posts//hello"), "/posts/hello");
    }

    #[test]
    fn resolve_treats_dot_dot_as_root() {
        assert_eq!(resolve_path("/posts", ".."), "/");
    }

    #[test]
    fn root_lists_the_four_sections() {
        // Not exclusively: files the visitor creates with `edit` appear here
        // too, so this asserts the sections are present rather than that
        // nothing else is.
        let state = SystemState::default();
        let contents = get_directory_contents(&state, "/").unwrap();
        for section in ["categories", "pages", "posts", "tags"] {
            assert!(
                contents.contains(&section.to_string()),
                "{} missing from {:?}",
                section,
                contents
            );
        }
    }

    #[test]
    fn posts_lists_slugs() {
        let state = state_with_one_post();
        assert_eq!(
            get_directory_contents(&state, "/posts").unwrap(),
            vec!["hello"]
        );
    }

    #[test]
    fn tags_include_pages_as_well_as_posts() {
        let state = state_with_one_post();
        // "meta" only appears on the page, "rust" only on the post.
        assert_eq!(
            get_directory_contents(&state, "/tags").unwrap(),
            vec!["meta", "rust", "wasm"]
        );
    }

    #[test]
    fn a_tag_directory_spans_posts_and_pages() {
        let state = state_with_one_post();
        assert_eq!(
            get_directory_contents(&state, "/tags/wasm").unwrap(),
            vec!["hello"]
        );
        assert_eq!(
            get_directory_contents(&state, "/tags/nope").unwrap(),
            Vec::<String>::new()
        );
    }

    #[test]
    fn unknown_paths_are_not_directories() {
        let state = state_with_one_post();
        assert!(get_directory_contents(&state, "/etc").is_none());
        assert!(get_directory_contents(&state, "/posts/hello").is_none());
        assert!(!is_dir(&state, "/posts/hello"));
        assert!(is_dir(&state, "/posts"));
    }

    #[test]
    fn a_path_below_a_collection_resolves_within_it() {
        // The bug this fixes: only the last segment was kept and the whole site
        // searched, so `cat /tags/rust/hello-world` read whatever else was
        // called hello-world — silently, with a title that made it look right.
        let state = state_with_one_post();
        assert!(resolve_content(&state, "/posts/hello").is_some());
        assert!(resolve_content(&state, "/tags/rust/hello").is_some());
        assert!(resolve_content(&state, "/categories/notes/hello").is_some());
    }

    #[test]
    fn a_bare_name_is_still_permissive() {
        // `cat bio` has always meant "whatever bio is".
        let state = state_with_one_post();
        let found = resolve_content(&state, "bio").unwrap();
        assert_eq!(found.title, "Bio");
        assert!(resolve_content(&state, "/pages/bio").is_some());
    }

    #[test]
    fn a_name_outside_the_collection_it_was_asked_for_is_not_found() {
        let state = state_with_one_post();
        // There is a page called bio, but there is no *post* called bio.
        assert!(resolve_content(&state, "/posts/bio").is_none());
        // And nothing at all under a tag that does not exist.
        assert!(resolve_content(&state, "/tags/nope/hello").is_none());
    }

    #[test]
    fn a_stored_file_is_not_content() {
        // The editor's files are not pages, and must not be resolved as ones.
        let state = state_with_one_post();
        assert!(resolve_content(&state, "/pages/not-a-page").is_none());
    }

    #[test]
    fn content_url_resolves_across_pages_and_posts() {
        let state = state_with_one_post();
        assert_eq!(
            content_url(&state, "bio").unwrap(),
            ("Bio".to_string(), "/bio/".to_string())
        );
        assert_eq!(
            content_url(&state, "hello").unwrap(),
            ("Hello".to_string(), "/posts/hello/".to_string())
        );
        assert!(content_url(&state, "missing").is_none());
    }
}
