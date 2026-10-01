use crate::state::SystemState;
use crate::fs;

pub fn format_date(date_str: &str) -> String {
    let parts: Vec<&str> = date_str.split('-').collect();
    if parts.len() < 3 { return date_str.to_string(); }
    
    let year = parts[0];
    let month = match parts[1] {
        "01" => "Jan", "02" => "Feb", "03" => "Mar", "04" => "Apr",
        "05" => "May", "06" => "Jun", "07" => "Jul", "08" => "Aug",
        "09" => "Sep", "10" => "Oct", "11" => "Nov", "12" => "Dec",
        _ => parts[1]
    };
    let day = parts[2];
    
    format!("{} {} {}", month, day, year)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_format_date_basic() {
        let result = format_date("2023-12-25");
        assert_eq!(result, "Dec 25 2023");
    }
}

pub fn handle(state: &SystemState, args: Vec<&str>) -> String {
    let mut long_format = false;
    let mut target_path = state.cwd.clone();

    for arg in &args {
        if *arg == "-l" {
            long_format = true;
        } else if !arg.starts_with('-') {
            target_path = fs::resolve_path(&state.cwd, arg);
        }
    }

    let files = match fs::get_directory_contents(state, &target_path) {
        Some(contents) => contents,
        None => {
            return format!("ls: cannot access '{}': No such directory", target_path)
        }
    };

    if !long_format {
        return files.join("  ");
    }

    let mut output = String::new();
    for file in files {
        let mut extra = String::new();
        let (perm, size, date_raw) = if let Some(post) = state.posts.iter().find(|p| p.slug == file) {
            if !post.tags.is_empty() {
                extra.push_str(&format!(" [{}]", post.tags.join(",")));
            }
            ("-rw-r--r--", "1228", post.date.as_str())
        } else if let Some(page) = state.pages.iter().find(|p| p.slug == file) {
            if !page.tags.is_empty() {
                extra.push_str(&format!(" [{}]", page.tags.join(",")));
            }
            ("-rw-r--r--", "1024", page.date.as_str())
        } else {
            // Everything left is a directory.
            ("drwxr-xr-x", "4096", "2026-01-01")
        };

        let date_fmt = format_date(date_raw);
        output.push_str(&format!("{} tecnoter staff {:>5} {} {}{}\n", perm, size, date_fmt, file, extra));
    }
    output.trim_end().to_string()
}
