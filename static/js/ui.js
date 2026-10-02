import { state } from '/js/system.js';

export let output, input, promptElement, suggestionElement;

export function initUIElements() {
  output = document.getElementById("output");
  input = document.getElementById("input");
  promptElement = document.getElementById("prompt");
  suggestionElement = document.getElementById("suggestion");
  
  if (output && input) {
    updatePrompt();
    return true;
  }
  return false;
}

// Initial attempt
initUIElements();

function initCheck() {
  if (!output || !input) {
    return initUIElements();
  }
  return true;
}

export function print(line = "", type = "") {
  if (!initCheck()) return null;
  
  const p = document.createElement("div");
  if (type) p.classList.add(type);
  // textContent, not innerHTML: shell output is text, and it can legitimately
  // contain "<" (cowsay, ANSI art, anything the visitor types). Setting
  // innerHTML silently swallowed those, and let a remote art file inject markup.
  p.textContent = line;
  output.appendChild(p);
  
  const terminalElement = document.getElementById("terminal");
  if (terminalElement) {
    terminalElement.scrollTop = terminalElement.scrollHeight;
  }
  
  return p;
}

/**
 * The prompt as plain text.
 *
 * This is what gets echoed into the scrollback when a command is run, and
 * scrollback is written with `textContent`. It used to be one function returning
 * a string of `<span>` elements, which the display used to render as markup and
 * now faithfully showed as text — so every command the visitor ran printed
 * `<span class="ps1-user">guest</span>` at them. Two representations, because
 * they have two destinations: this one for the log, `renderPrompt` below for the
 * live prompt.
 */
export function getPS1() {
  return `${state.currentUser}@tecnoter.io:${state.cwd}$`;
}

/**
 * The live prompt, built as DOM nodes rather than as a markup string.
 *
 * The spans are what colour the user, the host and the path differently, and
 * they were produced by assigning `innerHTML` to an element the display already
 * writes with `textContent` — the same channel carrying two different kinds of
 * content, which is how the tags ended up on the screen. Building the nodes
 * directly keeps `innerHTML` out of the terminal entirely.
 */
function renderPrompt() {
  const part = (className, text) => {
    const span = document.createElement("span");
    span.className = className;
    span.textContent = text;
    return span;
  };
  promptElement.replaceChildren(
    part("ps1-user", state.currentUser),
    part("ps1-at", "@"),
    part("ps1-host", "tecnoter.io"),
    part("ps1-colon", ":"),
    part("ps1-path", state.cwd),
    part("ps1-symbol", "$"),
  );
}

/**
 * The prompt decides what the input is, including whether it masks. The password
 * prompt was rendered as the text "Password: " into an ordinary text field, so
 * the password was shown on screen *and* spoken aloud by a screen reader as it
 * was typed.
 */
function applyInputMode() {
  if (!input) return;
  const wantsMask = state.loginState === "PASSWORD";
  const next = wantsMask ? "password" : "text";
  if (input.type !== next) input.type = next;
  // A masked field must not offer to remember or suggest the contents.
  if (input) input.autocomplete = wantsMask ? "off" : input.getAttribute("autocomplete") || "off";
}

/** A prompt that is one styled phrase, with no markup involved. */
function setPrompt(text, className) {
  const span = document.createElement("span");
  span.className = className;
  span.textContent = text;
  promptElement.replaceChildren(span);
}

export function updatePrompt() {
  if (!initCheck()) return;
  applyInputMode();
  
  // Every prompt is text. The ones with a class are built as nodes; the rest are
  // plain strings, which is what they always were underneath the markup.
  if (state.loginState === "PROMPT") {
    renderPrompt();
  } else if (state.loginState === "LOGIN") {
    promptElement.textContent = "tecnoter login: ";
  } else if (state.loginState === "PASSWORD") {
    promptElement.textContent = "Password: ";
  } else if (state.loginState.startsWith("BBS")) {
    const span = document.createElement("span");
    span.className = "bbs-prompt";
    span.textContent = `BBS Selection (1-${state.posts.length || 0}, Q to Quit, M for Menu):`;
    promptElement.replaceChildren(span, " ");
  } else if (state.loginState === "EDITING") {
    promptElement.textContent = `editing ${state.editor?.name || "scratch"} > `;
  } else if (state.loginState === "MESSAGE") {
    setPrompt("Message to Admin:", "sysop-prompt");
  } else if (state.loginState === "MAIL") {
    setPrompt(`Mail to ${state.mailRecipient}:`, "sysop-prompt");
  } else if (state.loginState === "UNINITIALIZED") {
    setPrompt("READY. CLICK TO ENGAGE.", "bbs-title");
  } else {
    promptElement.textContent = "";
  }
}

export function updateUplinkStatus() {
  const wasmInstance = window.terminalSystem?.wasm;
  const lamp = document.getElementById('lamp-uplink');
  if (lamp) {
    if (wasmInstance) {
      lamp.classList.add('online');
    } else {
      lamp.classList.remove('online');
    }
  }
}

// Global registration to break circular dependencies
window.terminalUI = { print, updatePrompt, initUIElements, updateUplinkStatus, get output() { return output; }, get input() { return input; } };
