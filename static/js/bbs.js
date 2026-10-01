import { processWithWasm } from '/js/system.js';
import { input } from '/js/ui.js';

/**
 * The BBS menu is rendered entirely by the kernel in `bbs.rs`; everything here
 * is handing a keystroke to it and making sure the input is usable.
 *
 * The click-to-select path that used to live here was dead: it looked for
 * `data-cmd` and `data-post-id` attributes that nothing ever rendered, so a
 * click on a menu row did nothing. If rows should be clickable, that is a
 * change to the kernel's output, not to this file.
 */
export function handleBBSInput(line) {
  return processWithWasm(line);
}

export function enterBBS() {
  processWithWasm("bbs");
  if (input) {
    input.readOnly = false;
    input.focus();
  }
}

export function showBBSMainMenu() {
  return processWithWasm("m");
}
