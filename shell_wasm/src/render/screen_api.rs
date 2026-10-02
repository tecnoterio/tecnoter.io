//! The cell buffer's front door: the exports the canvas renderer drives.
//!
//! The screen is not in `SystemState`. State is serialized on every keystroke,
//! and a full cell grid is far too big for that — it would be copied as JSON on
//! every line the visitor types. So it lives here, in module state, and only the
//! packed grid comes back out to JavaScript.
//!
//! The screen is also deliberately *not* the shell's output. The shell still
//! returns lines, because that is what the DOM display and the command line
//! both consume. This is a second presentation of the same text, which is why
//! the renderer work is a spike and not a replacement.

use crate::render::grid::Screen;
use std::cell::RefCell;

thread_local! {
    static SCREEN: RefCell<Option<Screen>> = const { RefCell::new(None) };
}

/// Floats per cell handed to the renderer: a glyph index, the two colours and
/// the attribute bits. Positions are not included because the vertex shader
/// derives them from the instance id, which is cheaper than uploading them.
pub const FLOATS_PER_CELL: usize = 8;

#[cfg(target_arch = "wasm32")]
fn with_screen<F, R>(f: F) -> R
where
    F: FnOnce(&mut Screen) -> R,
    R: Default,
{
    SCREEN.with(|cell| {
        let mut borrowed = cell.borrow_mut();
        if borrowed.is_none() {
            *borrowed = Some(Screen::new(80, 24));
        }
        match borrowed.as_mut() {
            Some(screen) => f(screen),
            // Unreachable: the line above guarantees a screen.
            None => R::default(),
        }
    })
}

/// Create or replace the screen at a given shape.
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen::prelude::wasm_bindgen]
pub fn screen_new(cols: u32, rows: u32) {
    SCREEN.with(|cell| {
        *cell.borrow_mut() = Some(Screen::new(cols as usize, rows as usize));
    });
}

/// Resize, re-wrapping. This is the adaptive path: the display measures the
/// viewport and asks for a shape that fits.
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen::prelude::wasm_bindgen]
pub fn screen_resize(cols: u32, rows: u32) {
    with_screen(|screen| screen.resize(cols as usize, rows as usize));
}

/// Append text to the screen.
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen::prelude::wasm_bindgen]
pub fn screen_write(text: &str) {
    with_screen(|screen| {
        screen.write(text);
    });
}

/// The screen's dimensions, as `[cols, rows]`, so the display can size the
/// canvas to match rather than guessing.
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen::prelude::wasm_bindgen]
pub fn screen_size() -> Vec<u32> {
    with_screen(|screen| vec![screen.cols as u32, screen.rows as u32])
}

/// The cursor position, so the display can draw a block cursor.
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen::prelude::wasm_bindgen]
pub fn screen_cursor() -> Vec<u32> {
    with_screen(|screen| vec![screen.cursor.col as u32, screen.cursor.row as u32])
}

/// The packed grid for the renderer: `FLOATS_PER_CELL` floats per cell, in
/// reading order.
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen::prelude::wasm_bindgen]
pub fn screen_cells() -> Vec<f32> {
    with_screen(|screen| {
        let mut out = Vec::with_capacity(screen.cols * screen.rows * FLOATS_PER_CELL);
        for row in screen.rows() {
            for cell in &row.cells {
                out.push(cell.ch as u32 as f32);
                out.push(((cell.fg >> 16) & 0xFF) as f32 / 255.0);
                out.push(((cell.fg >> 8) & 0xFF) as f32 / 255.0);
                out.push((cell.fg & 0xFF) as f32 / 255.0);
                out.push(((cell.bg >> 16) & 0xFF) as f32 / 255.0);
                out.push(((cell.bg >> 8) & 0xFF) as f32 / 255.0);
                out.push((cell.bg & 0xFF) as f32 / 255.0);
                out.push(cell.attr as f32);
            }
        }
        out
    })
}

/// The screen as text, for the selectable mirror. This is the accessibility
/// answer: the pixels are not text, so the text is also in the page.
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen::prelude::wasm_bindgen]
pub fn screen_text() -> String {
    with_screen(|screen| screen.plain_text())
}

#[cfg(test)]
mod tests {
    use crate::render::grid::Screen;

    #[test]
    fn the_grid_is_usable_without_a_browser() {
        // The canvas front door is cfg'd out on native builds, but the buffer
        // underneath it is not, and that is the part with logic in it.
        let mut s = Screen::new(10, 3);
        s.write("hello");
        assert_eq!(s.plain_text(), "hello");
    }
}
