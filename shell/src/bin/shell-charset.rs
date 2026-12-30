//! Print the characters the terminal can display, one per line.
//!
//! The font build subsets a font to exactly this list, so the font and the
//! shell cannot disagree about what is displayable. Generating the subset from
//! the kernel's own charset is the point: a list written in the build script
//! would drift from the list the renderer asks for, and drift there is silent.

use tecnoter_shell::render::charset;

fn main() {
    for ch in charset::terminal_charset() {
        println!("{}", ch);
    }
}
