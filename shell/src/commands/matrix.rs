//! Matrix rain, generated in the kernel rather than handed back to the display
//! as a string to re-parse. The display only paces the ticks.

/// How many lines one `matrix` command rains.
pub const LINE_COUNT: i32 = 50;

/// The modes the command accepts. Returning this rather than a match expression
/// is what lets an unknown mode be reported instead of quietly becoming binary.
pub const MODES: [&str; 4] = ["binary", "ascii", "hex", "tecnoter"];

pub fn charset(mode: &str) -> Option<&'static str> {
    match mode {
        "binary" => Some("01"),
        "ascii" => Some("ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789$#@%&"),
        "hex" => Some("0123456789ABCDEF"),
        "tecnoter" => Some("░▒▓█"),
        _ => None,
    }
}

/// One line of rain.
pub fn line(mode: &str, width: usize) -> String {
    let chars = charset(mode).unwrap_or("01");
    let mut out = String::with_capacity(width);
    // Pick a character at a time rather than a byte offset: the block and box
    // drawing charsets are multi-byte, and a byte offset would split them.
    let glyphs: Vec<char> = chars.chars().collect();
    for _ in 0..width {
        // `pick` already returns a valid index; the modulo was dead and the
        // shape of it suggested a divide by zero that could not happen.
        out.push(glyphs[crate::rng::pick(glyphs.len()).unwrap_or(0)]);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_hex_charset_is_hex() {
        assert_eq!(charset("hex"), Some("0123456789ABCDEF"));
    }

    #[test]
    fn every_advertised_mode_has_a_charset() {
        for mode in MODES {
            assert!(
                charset(mode).is_some_and(|c| !c.is_empty()),
                "{} has no charset",
                mode
            );
        }
    }

    #[test]
    fn an_unknown_mode_is_refused_rather_than_becoming_binary() {
        // It used to fall through to binary, so `matrix rainbow` produced
        // binary rain and said nothing about it.
        assert_eq!(charset("rainbow"), None);
        assert_eq!(charset(""), None);
        assert!(!MODES.contains(&"rainbow"));
    }

    #[test]
    fn the_tecnoter_charset_has_no_multibyte_surprises() {
        assert_eq!(charset("tecnoter").unwrap().chars().count(), 4);
    }
}
