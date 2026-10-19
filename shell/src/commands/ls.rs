use crate::fs;
use crate::state::SystemState;

pub fn format_date(date_str: &str) -> String {
    // Pages carry no date in their front matter. Say so, rather than printing a
    // made-up one.
    if date_str.is_empty() {
        return "-".to_string();
    }
    let parts: Vec<&str> = date_str.split('-').collect();
    if parts.len() < 3 {
        return date_str.to_string();
    }
    // The month comes from the clock's table, not a second copy of it.
    let month = crate::clock::month_abbr(parts[1].parse::<usize>().unwrap_or(0));
    let month = if month.is_empty() { parts[1] } else { month };
    format!("{} {} {}", month, parts[2], parts[0])
}

/// What is known about one entry. Everything is owned so a listing can be built
/// without borrowing gymnastics.
struct Entry {
    permissions: &'static str,
    size: String,
    date: String,
    tags: Vec<String>,
}

/// Describe one path, or `None` if nothing is there.
///
/// A visitor's own file has a real size, because we hold its contents. Generated
/// content does not: it came from a build step this process did not run, and the
/// old code invented a number, reporting every post as 1228 bytes.
fn describe(state: &SystemState, leaf: &str) -> Option<Entry> {
    if let Some(post) = state.posts.iter().find(|p| p.slug == leaf) {
        return Some(Entry {
            permissions: "-rw-r--r--",
            size: "—".to_string(),
            date: post.date.clone(),
            tags: post.tags.clone(),
        });
    }
    if let Some(page) = state.pages.iter().find(|p| p.slug == leaf) {
        return Some(Entry {
            permissions: "-rw-r--r--",
            size: "—".to_string(),
            date: page.date.clone(),
            tags: page.tags.clone(),
        });
    }
    if crate::storage::list().iter().any(|n| n == leaf) {
        let bytes = crate::storage::read(leaf).map(|b| b.len()).unwrap_or(0);
        return Some(Entry {
            permissions: "-rw-r--r--",
            size: bytes.to_string(),
            date: crate::clock::now_string(),
            tags: Vec::new(),
        });
    }
    None
}

pub fn handle(state: &SystemState, args: Vec<&str>) -> String {
    let mut long_format = false;
    let mut operand: Option<&str> = None;

    // Real `ls` lists the first operand and says something about the rest. This
    // took the last one silently, so `ls /pages /posts` listed /posts alone.
    for arg in &args {
        if *arg == "-l" {
            long_format = true;
        } else if !arg.starts_with('-') {
            if operand.is_none() {
                operand = Some(arg);
            } else {
                return format!("ls: cannot access '{}': too many operands", arg);
            }
        }
    }

    let target_path = match operand {
        Some(path) => fs::resolve_path(&state.cwd, path),
        None => state.cwd.clone(),
    };

    // A path that names a file rather than a directory is one entry, not an
    // error. This reported "No such directory" about files that exist.
    if operand.is_some() && !fs::is_dir(state, &target_path) {
        let leaf = target_path.split('/').next_back().unwrap_or("");
        return match describe(state, leaf) {
            Some(entry) if long_format => long_line(leaf, &entry),
            Some(_) => leaf.to_string(),
            // The errno string a real shell uses, naming what was typed rather
            // than the path it resolved to: `ls bio` used to blame "/bio".
            None => format!(
                "ls: cannot access '{}': No such file or directory",
                operand.unwrap_or_default()
            ),
        };
    }

    let files = match fs::get_directory_contents(state, &target_path) {
        Some(contents) => contents,
        None => {
            return format!(
                "ls: cannot access '{}': No such file or directory",
                operand.unwrap_or(&state.cwd)
            )
        }
    };

    if !long_format {
        return wrap(&files, state.cols);
    }

    let mut output = String::new();
    for file in files {
        let path = if target_path == "/" {
            format!("/{}", file)
        } else {
            format!("{}/{}", target_path, file)
        };
        let entry = if fs::is_dir(state, &path) {
            Some(Entry {
                permissions: "drwxr-xr-x",
                size: "4096".to_string(),
                date: "2026-01-01".to_string(),
                tags: Vec::new(),
            })
        } else {
            describe(state, &file)
        };
        if let Some(entry) = entry {
            output.push_str(&long_line(&file, &entry));
            output.push('\n');
        }
    }
    output.trim_end().to_string()
}

/// Lay entries out across as many lines as the terminal is wide.
///
/// `ls` was the one command that did not wrap: every entry went on one line,
/// however many there were, and a terminal cannot lay that out. Everything else
/// in the shell takes the width, so this does too.
fn wrap(entries: &[String], width: usize) -> String {
    let width = width.max(20);
    let mut out = String::new();
    let mut column = 0usize;

    for entry in entries {
        let length = entry.chars().count();
        if column > 0 && column + length + 2 > width {
            out.push('\n');
            column = 0;
        } else if column > 0 {
            out.push(' ');
            column += 1;
        }
        out.push_str(entry);
        column += length;
    }
    out
}

fn long_line(name: &str, entry: &Entry) -> String {
    let extra = if entry.tags.is_empty() {
        String::new()
    } else {
        format!(" [{}]", entry.tags.join(","))
    };
    format!(
        "{} tecnoter staff {:>5} {} {}{}",
        entry.permissions,
        entry.size,
        format_date(&entry.date),
        name,
        extra
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state_with_content() -> SystemState {
        // Not reading whatever the machine happens to have in .tt-files/.
        crate::storage::use_empty_store();
        let mut state = SystemState::default();
        let mut post = crate::state::Post::default();
        post.slug = "hello".to_string();
        post.date = "2026-01-03".to_string();
        post.tags = vec!["rust".to_string()];
        state.posts.push(post);
        state
    }

    #[test]
    fn a_directory_lists_its_entries() {
        let state = state_with_content();
        // Single spaces, as ls prints them. It used to join with two.
        assert_eq!(handle(&state, vec![]), "categories pages posts tags");
        assert_eq!(handle(&state, vec!["/posts"]), "hello");
    }

    #[test]
    fn a_missing_path_names_what_was_typed() {
        let state = state_with_content();
        let out = handle(&state, vec!["/nope"]);
        assert!(
            out.contains("ls: cannot access '/nope': No such file or directory"),
            "{}",
            out
        );
    }

    #[test]
    fn a_file_is_one_entry_rather_than_an_error() {
        // This used to say "No such directory" about a file that exists.
        let state = state_with_content();
        assert_eq!(handle(&state, vec!["/posts/hello"]), "hello");
    }

    #[test]
    fn too_many_operands_are_reported() {
        let state = state_with_content();
        let out = handle(&state, vec!["/pages", "/posts"]);
        assert!(out.contains("too many operands"), "{}", out);
    }

    #[test]
    fn a_long_listing_marks_a_directory_as_one() {
        let state = state_with_content();
        let out = handle(&state, vec!["-l", "/"]);
        let dir_line = out.lines().find(|l| l.ends_with("posts")).unwrap();
        assert!(dir_line.starts_with("drwxr-xr-x"), "{}", dir_line);
    }

    #[test]
    fn a_listing_is_laid_out_across_lines_at_the_terminals_width() {
        // It used to join everything onto one line, however many entries there
        // were, which a terminal cannot lay out.
        let entries: Vec<String> = (0..40).map(|i| format!("entry-number-{:02}", i)).collect();
        let listing = wrap(&entries, 40);
        for line in listing.lines() {
            assert!(line.chars().count() <= 40, "line too long: {}", line);
        }
        assert!(
            listing.lines().count() > 1,
            "40 entries should not fit on one line"
        );
        // And nothing is lost on the way.
        assert_eq!(listing.split_whitespace().count(), entries.len());
    }

    #[test]
    fn a_listing_that_fits_stays_on_one_line() {
        let entries: Vec<String> = ["a", "b", "c"].iter().map(|s| s.to_string()).collect();
        assert_eq!(wrap(&entries, 40), "a b c");
    }

    #[test]
    fn a_narrow_terminal_still_lays_out() {
        // The width comes from the viewport and a container can briefly report
        // something absurd during a layout pass.
        let entries: Vec<String> = ["alpha", "beta", "gamma"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let listing = wrap(&entries, 0);
        assert!(!listing.is_empty());
        for line in listing.lines() {
            assert!(line.chars().count() <= 20, "line too long: {}", line);
        }
    }

    #[test]
    fn a_long_listing_does_not_invent_a_size_for_generated_content() {
        let state = state_with_content();
        let out = handle(&state, vec!["-l", "/posts"]);
        // The real size is unknown: it comes from a build step we did not run.
        assert!(out.contains(" — "), "expected no invented size: {}", out);
    }

    #[test]
    fn a_long_listing_reports_the_post_with_its_tags() {
        let state = state_with_content();
        let out = handle(&state, vec!["-l", "/posts"]);
        assert!(out.contains("hello [rust]"), "{}", out);
        assert!(out.contains("Jan 03 2026"), "{}", out);
    }

    #[test]
    fn a_page_without_a_date_shows_a_dash_not_a_made_up_one() {
        assert_eq!(format_date(""), "-");
        assert_eq!(format_date("2026-01-03"), "Jan 03 2026");
    }
}
