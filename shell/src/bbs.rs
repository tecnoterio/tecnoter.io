use crate::state::SystemState;
use crate::WasmLine;

/// The narrowest box that can be drawn at all: a frame, its two borders and a
/// space. Below this a frame would come out negative, so everything clamps to
/// it rather than panicking on a narrow window.
pub const MIN_WIDTH: usize = 20;

/// The width the terminal actually has. A 40-column window used to get 80-column
/// art, which the grid then wrapped through the middle of every border.
fn width(state: &SystemState) -> usize {
    state.cols.max(MIN_WIDTH)
}

fn get_border(t: &str, width: usize) -> String {
    let chars = match t {
        "top" => ('╔', '═', '╗'),
        "mid" => ('╠', '═', '╣'),
        "bot" => ('╚', '═', '╝'),
        "sep" => ('╟', '─', '╢'),
        _ => ('╟', '─', '╢'),
    };
    let border = chars.1.to_string().repeat(width.saturating_sub(2));
    format!("{}{}{}", chars.0, border, chars.2)
}

fn get_line(text: &str, align: &str, width: usize) -> String {
    let content_width = width.saturating_sub(4);
    let text_len = text.chars().count();

    let line = if align == "center" {
        let total_padding = if content_width > text_len {
            content_width - text_len
        } else {
            0
        };
        let pad_left = total_padding / 2;
        let pad_right = total_padding - pad_left;
        format!("{}{}{}", " ".repeat(pad_left), text, " ".repeat(pad_right))
    } else {
        format!(
            "{}{}",
            text,
            " ".repeat(if content_width > text_len {
                content_width - text_len
            } else {
                0
            })
        )
    };

    format!("║ {} ║", line)
}

fn wrap(text: String, line_type: &str) -> WasmLine {
    WasmLine {
        text,
        line_type: line_type.to_string(),
    }
}

pub fn render_main_menu(state: &SystemState) -> Vec<WasmLine> {
    let width = width(state);
    let mut out = Vec::new();
    out.push(wrap(get_border("top", width), "bbs-border"));

    // TECNOTER.IO ANSI LOGO
    let logo = [
        " ████████╗███████╗ ██████╗███╗   ██╗ ██████╗ ████████╗███████╗██████╗      ██╗ ██████╗ ",
        " ╚══██╔══╝██╔════╝██╔════╝████╗  ██║██╔═══██╗╚══██╔══╝██╔════╝██╔══██╗     ╚═╝██╔═══██╗",
        "    ██║   █████╗  ██║     ██╔██╗ ██║██║   ██║   ██║   █████╗  ██████╔╝     ██╗██║   ██║ ",
        "    ██║   ██╔══╝  ██║     ██║╚██╗██║██║   ██║   ██║   ██╔══╝  ██╔══██╗     ██║██║   ██║ ",
        "    ██║   ███████╗╚██████╗██║ ╚████║╚██████╔╝   ██║   ███████╗██║  ██║  ██╗██║╚██████╔╝",
        "    ╚═╝   ╚══════╝ ╚═════╝╚═╝  ╚═══╝ ╚═════╝    ╚═╝   ╚══════╝╚═╝  ╚═╝  ╚═╝╚═╝ ╚═════╝ ",
    ];

    for line in logo {
        out.push(wrap(get_line(line, "center", width), "bbs-title"));
    }

    out.push(wrap(
        get_line("--- tecnoter.io Bulletin Board System ---", "center", width),
        "bbs-header",
    ));
    out.push(wrap(get_border("mid", width), "bbs-border"));

    out.push(wrap(
        get_line(" AVAILABLE MODULES ", "center", width),
        "bbs-header",
    ));
    out.push(wrap(get_border("sep", width), "bbs-border"));

    // Dynamic Pages Menu and Options
    let mut options = vec![(
        "[R]ead Posts".to_string(),
        "bbs-row-r".to_string(),
        "[C]ategories".to_string(),
        "bbs-row-c".to_string(),
    )];

    // Add pages in pairs
    let page_count = state.pages.len();
    for i in (0..page_count).step_by(2) {
        let p1 = &state.pages[i];
        let label1 = format!("[{}] {}", i + 1, p1.title);
        let action1 = format!("bbs-page-{}", p1.slug);

        if i + 1 < page_count {
            let p2 = &state.pages[i + 1];
            let label2 = format!("[{}] {}", i + 2, p2.title);
            let action2 = format!("bbs-page-{}", p2.slug);
            options.push((label1, action1, label2, action2));
        } else {
            options.push((label1, action1, "".to_string(), "".to_string()));
        }
    }

    options.push((
        "[S]ystem Stats".to_string(),
        "bbs-row-s".to_string(),
        "[Q]uit Shell".to_string(),
        "bbs-row-q".to_string(),
    ));

    for (t1, type1, t2, type2) in options {
        // Two columns sized from the width that exists, not from 34+34 to make
        // 80. A narrow window used to get 80-column art that the grid then
        // wrapped through the middle of every border.
        let half = width.saturating_sub(6) / 2;
        let row = if !t2.is_empty() {
            format!("{:<half$} │ {:<half$}", t1, t2, half = half)
        } else {
            format!("{:<half$} │", t1, half = half)
        };
        out.push(wrap(
            get_line(&row, "left", width),
            &format!("bbs-multi-row-{}__{}", type1, type2),
        ));
    }

    out.push(wrap(get_border("mid", width), "bbs-border"));
    out.push(wrap(
        get_line(
            "COMMANDS: [R]ead, [C]ategories, [Q]uit, [1-N] Pages",
            "center",
            width,
        ),
        "bbs-footer",
    ));
    out.push(wrap(get_border("bot", width), "bbs-border"));
    out
}

pub fn render_post_list(state: &SystemState) -> Vec<WasmLine> {
    let width = width(state);
    let mut out = Vec::new();
    out.push(wrap(get_border("top", width), "bbs-border"));

    let title = if state.cwd.starts_with("/categories/") {
        format!(" CHANNEL: CATEGORY - {} ", &state.cwd[12..].to_uppercase())
    } else if state.cwd.starts_with("/tags/") {
        format!(" CHANNEL: TAG - {} ", &state.cwd[6..].to_uppercase())
    } else {
        " CHANNEL 1: ALL POSTS ".to_string()
    };

    out.push(wrap(get_line(&title, "center", width), "bbs-title"));
    out.push(wrap(get_border("mid", width), "bbs-border"));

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

    if filtered_posts.is_empty() {
        out.push(wrap(
            get_line("No posts found in this area.", "center", width),
            "regular",
        ));
    } else {
        let half = (filtered_posts.len() + 1) / 2;
        for i in 0..half {
            let p1 = filtered_posts[i];
            let id1 = i + 1;
            let title1 = if p1.title.len() > 18 {
                format!("{}...", &p1.title[0..15])
            } else {
                p1.title.clone()
            };
            let col1 = format!("{:2} {:8} {:18}", id1, p1.date, title1);

            let mut row = col1;

            if i + half < filtered_posts.len() {
                let p2 = filtered_posts[i + half];
                let id2 = i + half + 1;
                let title2 = if p2.title.len() > 18 {
                    format!("{}...", &p2.title[0..15])
                } else {
                    p2.title.clone()
                };
                let col2 = format!("{:2} {:8} {:18}", id2, p2.date, title2);
                row = format!("{}  │  {}", row, col2);
            }

            out.push(wrap(
                get_line(&row, "left", width),
                &format!("bbs-posts-row-{}", i),
            ));
        }
    }

    out.push(wrap(get_border("mid", width), "bbs-border"));
    out.push(wrap(
        get_line(
            "COMMANDS: [M]ain Menu, [Q]uit, [C]ategories, [ID] to Read",
            "center",
            width,
        ),
        "bbs-footer",
    ));
    out.push(wrap(get_border("bot", width), "bbs-border"));
    out
}

pub fn render_system_stats(state: &SystemState) -> Vec<WasmLine> {
    let width = width(state);
    let mut out = Vec::new();
    out.push(wrap(get_border("top", width), "bbs-border"));
    out.push(wrap(
        get_line(" CHANNEL 4: SYSTEM STATISTICS ", "center", width),
        "bbs-title",
    ));
    out.push(wrap(get_border("mid", width), "bbs-border"));
    out.push(wrap(
        get_line(
            &format!("Node Name: {}", state.system_info.node_name),
            "left",
            width,
        ),
        "regular",
    ));
    out.push(wrap(
        get_line(
            &format!("Software: TT-BBS v{} (Rust-Core)", state.version),
            "left",
            width,
        ),
        "regular",
    ));
    out.push(wrap(
        get_line(
            &format!("System Uptime: {}", state.system_info.uptime),
            "left",
            width,
        ),
        "regular",
    ));
    out.push(wrap(
        get_line("Total Calls: 84,291", "left", width),
        "regular",
    ));
    out.push(wrap(
        get_line("Total Users: 1,024", "left", width),
        "regular",
    ));
    out.push(wrap(get_line("Active Nodes: 4", "left", width), "regular"));
    out.push(wrap(
        get_line(
            &format!("Current Load: {}", state.system_info.load_average),
            "left",
            width,
        ),
        "regular",
    ));
    out.push(wrap(get_border("mid", width), "bbs-border"));
    out.push(wrap(
        get_line("Press any key to return...", "center", width),
        "bbs-footer",
    ));
    out.push(wrap(get_border("bot", width), "bbs-border"));
    out
}

pub fn render_user_list(state: &SystemState) -> Vec<WasmLine> {
    let width = width(state);
    let mut out = Vec::new();
    out.push(wrap(get_border("top", width), "bbs-border"));
    out.push(wrap(
        get_line(" CHANNEL 5: CURRENTLY ONLINE USERS ", "center", width),
        "bbs-title",
    ));
    out.push(wrap(get_border("mid", width), "bbs-border"));
    out.push(wrap(
        get_line(
            " NODE │ USERNAME     │ LOCATION       │ ACTION",
            "left",
            width,
        ),
        "bbs-header",
    ));
    out.push(wrap(get_border("sep", width), "bbs-border"));
    out.push(wrap(
        get_line(
            "  01  │ guest        │ Local          │ Reading Bulletins",
            "left",
            width,
        ),
        "regular",
    ));
    out.push(wrap(
        get_line(
            "  02  │ sysop        │ Remote         │ Maintenance",
            "left",
            width,
        ),
        "regular",
    ));
    out.push(wrap(
        get_line(
            "  03  │ wizard       │ Unknown        │ matrix",
            "left",
            width,
        ),
        "regular",
    ));
    out.push(wrap(
        get_line(
            "  04  │ cyber_pioneer│ Seattle, WA    │ Composing Mail",
            "left",
            width,
        ),
        "regular",
    ));
    out.push(wrap(get_border("mid", width), "bbs-border"));
    out.push(wrap(
        get_line("Press any key to return...", "center", width),
        "bbs-footer",
    ));
    out.push(wrap(get_border("bot", width), "bbs-border"));
    out
}

pub fn render_bulletins(state: &SystemState) -> Vec<WasmLine> {
    let width = width(state);
    let mut out = Vec::new();
    out.push(wrap(get_border("top", width), "bbs-border"));
    out.push(wrap(
        get_line(" CHANNEL 2: SYSTEM BULLETINS ", "center", width),
        "bbs-title",
    ));
    out.push(wrap(get_border("mid", width), "bbs-border"));
    out.push(wrap(
        get_line(
            " 1. 2026-01-01: Welcome to the New Year on tecnoter.io!",
            "left",
            width,
        ),
        "regular",
    ));
    out.push(wrap(
        get_line(
            " 2. 2026-01-02: System memory upgraded to 128GB.",
            "left",
            width,
        ),
        "regular",
    ));
    out.push(wrap(
        get_line(
            " 3. 2026-01-03: New ANSI art collection added.",
            "left",
            width,
        ),
        "regular",
    ));
    out.push(wrap(
        get_line(
            " 4. 2026-01-03: Mail routing issues resolved.",
            "left",
            width,
        ),
        "regular",
    ));
    out.push(wrap(get_border("mid", width), "bbs-border"));
    out.push(wrap(
        get_line("Press any key to return...", "center", width),
        "bbs-footer",
    ));
    out.push(wrap(get_border("bot", width), "bbs-border"));
    out
}

pub fn render_category_list(state: &SystemState) -> Vec<WasmLine> {
    let width = width(state);
    let mut out = Vec::new();
    out.push(wrap(get_border("top", width), "bbs-border"));
    out.push(wrap(
        get_line(" CHANNEL 3: MESSAGE AREAS (CATEGORIES) ", "center", width),
        "bbs-title",
    ));
    out.push(wrap(get_border("mid", width), "bbs-border"));

    let mut cats: Vec<String> = state
        .posts
        .iter()
        .flat_map(|p| p.categories.clone())
        .collect();
    cats.sort();
    cats.dedup();

    if cats.is_empty() {
        out.push(wrap(
            get_line("No categories found.", "center", width),
            "regular",
        ));
    } else {
        for (i, cat) in cats.iter().enumerate() {
            let label = format!("[{:2}] {}", i + 1, cat);
            out.push(wrap(
                get_line(&label, "left", width),
                &format!("bbs-cat-row-{}", i),
            ));
        }
    }

    out.push(wrap(get_border("mid", width), "bbs-border"));
    out.push(wrap(
        get_line(
            "COMMANDS: [M]ain Menu, [Q]uit, [ID] to Join Area",
            "center",
            width,
        ),
        "bbs-footer",
    ));
    out.push(wrap(get_border("bot", width), "bbs-border"));
    out
}

pub fn render_help(state: &SystemState) -> Vec<WasmLine> {
    let width = width(state);
    let mut out = Vec::new();
    out.push(wrap(get_border("top", width), "bbs-border"));
    out.push(wrap(
        get_line("--- BBS COMMAND LIST ---", "center", width),
        "bbs-header",
    ));
    out.push(wrap(get_border("sep", width), "bbs-border"));
    out.push(wrap(
        get_line("1-99 : Select a post by its ID", "left", width),
        "regular",
    ));
    out.push(wrap(
        get_line("N    : Read next post", "left", width),
        "regular",
    ));
    out.push(wrap(
        get_line("P    : Read previous post", "left", width),
        "regular",
    ));
    out.push(wrap(
        get_line("M    : Refresh/Show the main post menu", "left", width),
        "regular",
    ));
    out.push(wrap(
        get_line("Q    : Exit BBS and return to system prompt", "left", width),
        "regular",
    ));
    out.push(wrap(
        get_line("H / ? : Show this help message", "left", width),
        "regular",
    ));
    out.push(wrap(
        get_line("--- System commands work here too! ---", "center", width),
        "bbs-footer",
    ));
    out.push(wrap(get_border("bot", width), "bbs-border"));
    out
}
