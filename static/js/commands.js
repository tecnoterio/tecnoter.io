import { state, processWithWasm } from '/js/system.js';
import { print } from '/js/ui.js';

/**
 * The one entry point for running a command. It used to fall back to a
 * JavaScript command table for matrix/ansi/bbs; the kernel owns all of those
 * now, and the fallback was the reason the two implementations drifted.
 *
 * Matrix rain is the one thing that needs a clock. The kernel generates each
 * line and decides when the run is over — `matrixRemaining` reaching zero — so
 * this only paces the ticks. Pacing is presentation, so it belongs here.
 */
let matrixTimer = null;

export function run(line) {
  const handled = processWithWasm(line);
  if (state.matrixRemaining > 0) {
    startMatrix();
  } else {
    stopMatrix();
  }
  return handled;
}

function startMatrix() {
  if (matrixTimer) return;
  matrixTimer = setInterval(() => {
    processWithWasm("_matrix_tick");
    if (!state.matrixRemaining) stopMatrix();
  }, 50);
}

function stopMatrix() {
  if (matrixTimer) {
    clearInterval(matrixTimer);
    matrixTimer = null;
  }
}

// Instruction Handler: the few things only a browser can do.
window.addEventListener('internal-instruction', (e) => {
  const instruction = e.detail;
  if (instruction.startsWith("_OPEN_URL_")) {
    const url = instruction.replace("_OPEN_URL_", "");
    window.open(url, '_blank');
  } else if (instruction === "exit") {
    print("Terminating session...");
    setTimeout(() => { window.location.href = "about:blank"; }, 1000);
  }
});
