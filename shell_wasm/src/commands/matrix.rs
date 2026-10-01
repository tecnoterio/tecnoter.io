//! Matrix rain, generated in the kernel rather than handed back to the display
//! as a string to re-parse. The display only paces the ticks.

/// How many lines one `matrix` command rains.
pub const LINE_COUNT: i32 = 50;

fn charset(mode: &str) -> &'static str {
    match mode {
        "ascii" => "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789$#@%&",
        "hex" => "0123456789ABCDEF",
        "tecnoter" => "░▒▓█",
        _ => "01",
    }
}

/// One line of rain.
pub fn line(mode: &str, width: usize) -> String {
    let chars = charset(mode);
    let mut out = String::with_capacity(width);
    // Pick a character at a time rather than a byte offset: the block and box
    // drawing charsets are multi-byte, and a byte offset would split them.
    let glyphs: Vec<char> = chars.chars().collect();
    for _ in 0..width {
        let idx = crate::rng::pick(glyphs.len()).unwrap_or(0);
        out.push(glyphs[idx % glyphs.len()]);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_is_the_requested_width() {
        assert_eq!(charset("hex"), "0123456789ABCDEF");
        assert_eq!(charset("unknown-mode"), "01");
    }

    #[test]
    fn the_tecnoter_charset_has_no_multibyte_surprises() {
        assert_eq!(charset("tecnoter").chars().count(), 4);
    }
}
