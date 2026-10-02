//! Print the characters the terminal substitutes for others, one per line.
//!
//! Used by the font build: a content character the font cannot show is fine if
//! the terminal draws a stand-in instead, and it is the stand-in that the font
//! then has to provide.

use tecnoter_shell::render::charset;

fn main() {
    for (content, substitute) in charset::substituted() {
        println!("{}", substitute);
        let _ = content;
    }
}
