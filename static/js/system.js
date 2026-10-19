// Setup debug mode detection
const urlParams = new URLSearchParams(window.location.search);
const isDebugMode = urlParams.has('debug') || window.location.hash.includes('debug');

// Add debug flag to be accessible throughout the application
window.DEBUG_MODE = isDebugMode;

// Command history is seeded from localStorage here and then owned by the shell:
// the kernel keeps it in SystemState and JS only mirrors it back to storage so
// it survives a reload. Keeping an independent array in JS was a second source
// of truth for the same list.
const defaultHistory = [
  "help",
  "ls -l /pages",
  "cat bio",
  "whoami",
  "date",
  "fortune",
  "bbs",
  "curl https://jsonplaceholder.typicode.com/posts/1"
];
const savedHistory = JSON.parse(localStorage.getItem('tecnoter_history') || JSON.stringify(defaultHistory));

export const state = {
  cwd: "/",
  currentUser: "guest",
  loginState: "UNINITIALIZED", // BOOT, LOGIN, PASSWORD, PROMPT, MESSAGE
  posts: [],
  pages: [],
  socials: [],
  fortunes: [],
  systemInfo: {
    uptime: "unknown",
    loadAverage: "0.00, 0.00, 0.00",
    motdSuggestion: "Type 'help' to see available commands.",
    nodeName: "tecnoter.io",
    currentDate: ""
  },
  version: "2.0.26-LNX",
  history: savedHistory,
  histIndex: -1,
  // The exit status of the last command, mirrored from the shell. It has to be
  // in the initial object: a key that only appears in a reply is not here when
  // the first command runs, and the state is deserialised from this object.
  lastExit: 0,
  tabCount: 0,
  loginTimeout: null,
  loginTicker: null,
  currentPostIndex: -1,
  mailRecipient: null,
  returnState: "PROMPT",
  systemMode: sessionStorage.getItem('tecnoter_mode') || (getIsInternal() ? "HUB" : "TERMINAL"), // Persistence > Context > Default
  booted: false,
  isAuthenticated: false,
  debugMode: false,
  // Measured before the first command and on every resize; see measureColumns.
  cols: 80
};

export const VALID_USERS = ["guest", "bbs", "admin"];

// Helper function to determine if we're on an internal page (like /posts/)
function getIsInternal() {
  const hashPath = window.location.hash.substring(1);
  return window.location.pathname.includes('/posts/') || (window.location.pathname.length > 1 && window.location.pathname !== "/") || (hashPath !== '' && hashPath !== 'index');
}

// Wasm integration
export let wasm = null;

// The kernel object. It holds the state in Rust: JavaScript sends a line and gets
// back the lines to show, and the state is copied out only to keep `state`
// below current. Nothing sends the whole state in, so a keystroke costs a line,
// not the site's content.
let kernel = null;

// The fields the kernel owns. Anything else on `state` is the browser's own and
// is never sent to the kernel.
const KERNEL_KEYS = [
  "cwd", "currentUser", "loginState", "returnState", "posts", "pages", "socials",
  "fortunes", "systemInfo", "version", "booted", "isAuthenticated", "debugMode",
  "mailRecipient", "history", "histIndex", "matrixRemaining", "matrixMode",
  "editor", "lastExit", "cols",
];

function kernelFields(source) {
  const fields = {};
  KERNEL_KEYS.forEach(key => { if (key in source) fields[key] = source[key]; });
  return fields;
}

/**
 * Change fields of `state`. A field the kernel owns is changed in the kernel as
 * well, so the next command sees it; a browser-only field changes here alone.
 */
export function setState(changes) {
  const forKernel = {};
  Object.entries(changes).forEach(([key, value]) => {
    state[key] = value;
    if (KERNEL_KEYS.includes(key)) forKernel[key] = value;
  });
  if (kernel && Object.keys(forKernel).length > 0) {
    try {
      kernel.patch(forKernel);
    } catch (e) {
      console.error("kernel rejected a state change", forKernel, e);
    }
  }
}

export async function initWasm() {
  try {
    const module = await import('./wasm/tecnoter_shell.js');
    // Call default to initialize WASM, which sets the internal wasm variable
    await module.default();
    wasm = module;
    kernel = new module.Kernel();
    // The kernel starts from its own defaults; give it what the browser already
    // knows, such as the history saved from the last visit.
    kernel.patch(kernelFields(state));
    console.log("Wasm Shell initialized");
  } catch (e) {
    console.error("Wasm initialization failed:", e);
  }
}

/**
 * How many columns the terminal currently has, measured from the display
 * rather than assumed. Anything that draws a box or wraps text asks the shell,
 * and the shell can only answer if the display tells it.
 *
 * The width of one character is read from the live prompt element, so it tracks
 * whatever font actually resolved — the terminal's font is a local() reference
 * and differs per machine.
 */
export function measureColumns(min = 20, max = 200) {
  const probe = document.getElementById('output') || document.getElementById('prompt');
  if (!probe) return state.cols;

  // One character wide, measured by difference: `1ch` alone would include the
  // container's padding.
  const marker = document.createElement('span');
  marker.textContent = '0'.repeat(10);
  marker.style.cssText = 'position:absolute;visibility:hidden;white-space:pre;';
  probe.appendChild(marker);
  const charWidth = marker.getBoundingClientRect().width / 10 || 1;
  marker.remove();

  const available = probe.clientWidth || probe.getBoundingClientRect().width;
  if (!available || !charWidth) return state.cols;
  return Math.max(min, Math.min(max, Math.floor(available / charWidth)));
}

/** Tell the shell how wide the terminal is. Called before each command. */
export function syncColumns() {
  const cols = measureColumns();
  if (cols && cols !== state.cols) setState({ cols });
  return state.cols;
}

export function syncState(newState) {
  if (!newState) return;
  Object.keys(newState).forEach(key => {
    state[key] = newState[key];
  });
}

/**
 * Send a line to the kernel and return its raw reply, `{ lines, state, handled }`,
 * for a caller that prints the lines itself. Null before the kernel is ready.
 */
export function runKernel(line) {
  if (!kernel) return null;
  syncColumns();
  return kernel.process_input(line);
}

/**
 * Run a line through the shell kernel and render whatever it returns.
 * Returns true if the kernel handled it, so callers can skip their own handling.
 */
export function processWithWasm(line) {
  if (!kernel) return false;

  // currentDate is set by the shell, from the same clock it uses everywhere
  // else. It used to be set here as well, which meant the browser and the
  // command line reported the moment in two different formats.
  // The shell draws to the width it is told about, so the width has to be told
  // before the command runs rather than after.
  syncColumns();

  const result = kernel.process_input(line);
  if (result && result.handled) {
     const { print, updatePrompt, output } = window.terminalUI || {};

     if (result.lines && result.lines.length > 0) {
        result.lines.forEach(lineObj => {
          if (window.DEBUG_MODE) console.log("WASM Line:", lineObj);
          if (lineObj.lineType === "clearScreen") {
            if (output) output.innerHTML = "";
            return;
          }

          if (lineObj.lineType === "openUrl") {
            window.open(lineObj.text, '_blank');
            return;
          }

          if (lineObj.lineType === "internalInstruction") {
            window.dispatchEvent(new CustomEvent('internal-instruction', { detail: lineObj.text }));
            return;
          }

          if (print) print(lineObj.text, lineObj.lineType);
        });
     }
     syncState(result.state);
     if (window.terminalUI?.updateUplinkStatus) window.terminalUI.updateUplinkStatus();
     if (updatePrompt) updatePrompt();
     return true;
  }
  return false;
}

/** Remember a command. The list itself lives in the kernel. */
export function rememberCommand(line) {
  if (!kernel) return;
  if (processWithWasm(`_history_push ${line}`)) {
    localStorage.setItem('tecnoter_history', JSON.stringify(state.history));
  }
}

/** Step back through history. Returns the entry to show, or null at the start. */
export function previousCommand() {
  if (!kernel) return null;
  const result = kernel.process_input("_history_prev");
  if (!result || !result.handled) return null;
  syncState(result.state);
  return result.lines?.[0]?.text ?? null;
}

/** Step forward through history. Returns null once past the end, meaning "clear the line". */
export function nextCommand() {
  if (!kernel) return null;
  const result = kernel.process_input("_history_next");
  if (!result || !result.handled) return null;
  syncState(result.state);
  return result.lines?.[0]?.text ?? null;
}

/** The inline completion to show beside the cursor, decided by the kernel. */
export function suggestFor(input) {
  if (!kernel) return "";
  return kernel.suggest(input) || "";
}

/** Ask the kernel what a Tab press should do. */
export function completeFor(input, tabCount) {
  if (!kernel) return { action: "none", value: "", items: [] };
  return kernel.complete(input, tabCount);
}

// Also make available globally for non-module context and debugging
window.terminalSystem = {
  state,
  VALID_USERS,
  measureColumns,
  syncColumns,
  initWasm,
  syncState,
  setState,
  processWithWasm,
  rememberCommand,
  previousCommand,
  nextCommand,
  suggestFor,
  completeFor,
  get wasm() { return wasm; },
  ping: () => {
    if (!kernel) return "WASM not initialized";
    try {
      const res = kernel.process_input("ping");
      return res?.lines?.[0]?.text || "No response from WASM";
    } catch (e) {
      return "WASM Error: " + e.message;
    }
  }
};
