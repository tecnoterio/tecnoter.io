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

window.getSystemDate = () => {
  return new Date().toString();
};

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

// AUTO-TEST FOR SYSTEM CAPABILITIES
export function checkCompatibility() {
  const hasCSSFilters = CSS.supports('filter', 'blur(1px)');
  const isLargeScreen = window.innerWidth > 600;
  const isTouchDevice = ('ontouchstart' in window) || (navigator.maxTouchPoints > 0);

  // If mobile or no CSS filter support, default to HUB mode
  if (!hasCSSFilters || !isLargeScreen || isTouchDevice) {
    state.systemMode = "HUB";
    return false;
  }

  state.systemMode = "TERMINAL";
  return true;
}

// Helper function to determine if we're on an internal page (like /posts/)
function getIsInternal() {
  const hashPath = window.location.hash.substring(1);
  return window.location.pathname.includes('/posts/') || (window.location.pathname.length > 1 && window.location.pathname !== "/") || (hashPath !== '' && hashPath !== 'index');
}

// Wasm integration
export let wasm = null;

export async function initWasm() {
  try {
    const module = await import('/js/wasm/tecnoter_shell.js');
    // Call default to initialize WASM, which sets the internal wasm variable
    await module.default();
    // Use the exports directly - process_input is the main function
    wasm = module;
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
  if (cols && cols !== state.cols) state.cols = cols;
  return state.cols;
}

export function syncState(newState) {
  if (!newState) return;
  Object.keys(newState).forEach(key => {
    state[key] = newState[key];
  });
}

/**
 * Run a line through the shell kernel and render whatever it returns.
 * Returns true if the kernel handled it, so callers can skip their own handling.
 */
export function processWithWasm(line) {
  if (!wasm) return false;

  if (state.systemInfo) {
    state.systemInfo.currentDate = new Date().toDateString();
  }
  // The shell draws to the width it is told about, so the width has to be told
  // before the command runs rather than after.
  syncColumns();

  const result = wasm.process_input(state, line);
  if (result && result.handled) {
     const { print, updatePrompt, output } = window.terminalUI || {};

     if (result.lines && result.lines.length > 0) {
        result.lines.forEach(lineObj => {
          if (window.DEBUG_MODE) console.log("WASM Line:", lineObj);
          if (lineObj.lineType === "clearScreen") {
            if (output) output.innerHTML = "";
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
  if (!wasm) return;
  if (processWithWasm(`_history_push ${line}`)) {
    localStorage.setItem('tecnoter_history', JSON.stringify(state.history));
  }
}

/** Step back through history. Returns the entry to show, or null at the start. */
export function previousCommand() {
  if (!wasm) return null;
  const result = wasm.process_input(state, "_history_prev");
  if (!result || !result.handled) return null;
  syncState(result.state);
  return result.lines?.[0]?.text ?? null;
}

/** Step forward through history. Returns null once past the end, meaning "clear the line". */
export function nextCommand() {
  if (!wasm) return null;
  const result = wasm.process_input(state, "_history_next");
  if (!result || !result.handled) return null;
  syncState(result.state);
  return result.lines?.[0]?.text ?? null;
}

/** The inline completion to show beside the cursor, decided by the kernel. */
export function suggestFor(input) {
  if (!wasm) return "";
  return wasm.suggest(state, input) || "";
}

/** Ask the kernel what a Tab press should do. */
export function completeFor(input, tabCount) {
  if (!wasm) return { action: "none", value: "", items: [] };
  return wasm.complete(state, input, tabCount);
}

// Also make available globally for non-module context and debugging
window.terminalSystem = {
  state,
  VALID_USERS,
  measureColumns,
  syncColumns,
  initWasm,
  syncState,
  processWithWasm,
  rememberCommand,
  previousCommand,
  nextCommand,
  suggestFor,
  completeFor,
  get wasm() { return wasm; },
  ping: () => {
    if (!wasm) return "WASM not initialized";
    try {
      const res = wasm.process_input(state, "ping");
      return res?.lines?.[0]?.text || "No response from WASM";
    } catch (e) {
      return "WASM Error: " + e.message;
    }
  }
};
