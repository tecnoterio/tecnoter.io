import { state, setState, rememberCommand, previousCommand, nextCommand, suggestFor, completeFor } from './system.js';
import { input, print, getPS1, suggestionElement } from './ui.js';
import { populateHubPosts } from './fbui.js';

let run;

/**
 * Clear the inline suggestion.
 *
 * Module scope, not inside `initListeners`, because `setInputValue` needs it and
 * `setInputValue` is called from places that run before the listeners exist —
 * a scoped copy would have been a ReferenceError waiting for the first Tab.
 */
function clearSuggestion() {
  if (suggestionElement) suggestionElement.textContent = "";
}

/**
 * Recompute the inline suggestion for whatever is in the input now.
 *
 * Called from the `input` event and from every path that rewrites the line
 * without firing one. A suggestion that outlives the text it was computed from
 * is not a cosmetic problem: pressing Right afterwards appends the stale
 * remainder to whatever is on screen by then, which is how a recalled history
 * entry could end up carrying the tail of a command from before it.
 */
function triggerSuggestion() {
  if (!suggestionElement || state.loginState !== "PROMPT" || !input.value) {
    clearSuggestion();
    return;
  }
  const remainder = suggestFor(input.value);
  if (remainder) {
    suggestionElement.textContent = remainder;
  } else {
    clearSuggestion();
  }
}

/** Write a decision the kernel has already made into the input. */
function applyCompletion(result) {
  if (result.action === "insert" || result.action === "prefix") {
    setInputValue(result.value);
    state.tabCount = 0;
  } else if (result.action === "list") {
    state.tabCount = 0;
    print(`${getPS1()} ${input.value}`);
    print(result.items.join("  "), "cmd-list");
  }
}

/**
 * Put a value in the input without firing an `input` event.
 *
 * Every path through here has to leave the ghost correct, because the ghost is
 * derived from the text and this bypasses the only event that recomputes it.
 * The first version did not, and the symptom was a suggestion belonging to a
 * line that no longer existed: type `cat /pages/al`, see a ghost, press Tab,
 * and the completed line was `cat /pages/alp` with a stale `p` still drawn
 * after it. It read as a suggestion that made no sense, which is exactly what
 * it was.
 */
function setInputValue(value) {
  input.value = value;
  input.style.width = Math.max(1, value.length) + "ch";
  clearSuggestion();
  // Recompute rather than clear: after a Tab the new line may itself have a
  // ghost, and after ArrowUp it may have a different one entirely.
  triggerSuggestion();
}

// Global Engagement Listener (Top Level - always active)
document.addEventListener("click", (event) => {
  if (state.loginState === "UNINITIALIZED") {
    if (typeof window.terminalBoot === 'function') window.terminalBoot();
  }
  // Focus the input only when the terminal is actually the visible mode.
  // This fired from any click on the page, including in hub mode, where it
  // focused an input inside a display:none region — moving focus somewhere the
  // keyboard user could not see or reach.
  if (state.systemMode !== "TERMINAL") return;
  const input = document.getElementById("input");
  if (!input || input.disabled || input.readOnly) return;
  // Do not steal focus from someone selecting output text, and not from a click
  // that landed on a control the visitor is trying to use.
  if (window.getSelection().toString()) return;
  if (event.target.closest("button, a, input, select, textarea")) return;
  input.focus();
});

export function initListeners(handlers) {
  import('./commands.js').then(module => {
    run = module.run;
  });
  const { onLogout, onLogin } = handlers;

  function setSystemMode(mode) {
    state.systemMode = mode;
    sessionStorage.setItem('tecnoter_mode', mode);
    const terminal = document.getElementById('terminal');
    const hub = document.getElementById('low-tech-hub');
    const knobMode = document.getElementById('knob-mode');

    // If we are on a post page (not pages) and trying to engage terminal, 
    // redirect to index with hash so terminal can show the post.
    // Pages should stay in hub mode without hash redirects.
    if (window.isInternalPage && mode === 'TERMINAL' && window.location.pathname.includes('/posts/')) {
        const slug = window.location.pathname.split('/').filter(Boolean).pop();
        window.location.href = `/#${slug}`;
        return;
    }

    if (mode === 'TERMINAL') {
      if(terminal) terminal.style.display = 'block';
      if(hub) hub.style.display = 'none';
      document.body.classList.add('mode-terminal');
      if (knobMode) {
        knobMode.classList.remove('mode-hub');
        knobMode.classList.add('mode-terminal');
        knobMode.classList.add('active');
      }
      
      // Trigger boot sequence if it hasn't finished or if re-engaging
      if (typeof window.terminalBoot === 'function' && state.loginState === "UNINITIALIZED") {
          window.terminalBoot();
      }
    } else {
      if(terminal) terminal.style.display = 'none';
      if(hub) hub.style.display = 'block';
      document.body.classList.remove('mode-terminal');
      if (knobMode) {
        knobMode.classList.remove('mode-terminal');
        knobMode.classList.add('mode-hub');
        knobMode.classList.remove('active');
      }
    }
  }

  function toggleMode() {
    const nextMode = state.systemMode === 'TERMINAL' ? 'HUB' : 'TERMINAL';
    setSystemMode(nextMode);
  }

  // LOGO HOME functionality
  const logoHome = document.getElementById('logo-home');
  const handleLogoHome = () => {
    if (window.isInternalPage) {
        window.location.href = (window.SITE_BASE || "") + "/";
        return;
    }
    setSystemMode('HUB');
  };
  logoHome?.addEventListener('click', handleLogoHome);
  logoHome?.addEventListener('keydown', e => {
    if (e.key === 'Enter' || e.key === ' ') {
      e.preventDefault();
      handleLogoHome();
    }
  });

  // Hardware knobs listeners
  const modeKnob = document.getElementById('group-mode') || document.getElementById('knob-mode');
  modeKnob?.addEventListener('click', toggleMode);
  
  // CHANNELS Knob functionality
  const channelsKnob = document.getElementById('group-channels') || document.getElementById('knob-channels');
  let currentChannelRotation = 0;
  channelsKnob?.addEventListener('click', () => {
    const knobEl = document.getElementById('knob-channels');
    currentChannelRotation = (currentChannelRotation + 45) % 360;
    if (knobEl) knobEl.style.transform = `rotate(${currentChannelRotation}deg)`;
    
    // Pick a "Channel" (Section) based on rotation
    const channelMap = {
        0: 'r',   // Posts
        45: 'b',  // Bulletins
        90: 'f',  // Files
        135: 's', // System
        180: 'u', // Users
        225: 'h', // Help
        270: 'm', // Menu
        315: 'ls' // Shell LS
    };

    const cmd = channelMap[currentChannelRotation];
    if (!cmd) return;

    if (state.loginState.startsWith("BBS")) {
        import('./bbs.js').then(m => m.handleBBSInput(cmd));
    } else if (state.loginState === "PROMPT") {
        const fullCmd = cmd === 'ls' ? 'ls' : `bbs ${cmd}`;
        run(fullCmd);
    }
  });

  // DEBUG Knob functionality
  const debugKnob = document.getElementById('group-debug') || document.getElementById('knob-debug');
  let currentDebugRotation = 0;
  debugKnob?.addEventListener('click', () => {
    const knobEl = document.getElementById('knob-debug');
    setState({ debugMode: !state.debugMode });
    currentDebugRotation = state.debugMode ? 45 : 0;
    if (knobEl) {
        knobEl.style.transform = `rotate(${currentDebugRotation}deg)`;
        knobEl.classList.toggle('active', state.debugMode);
    }
    print(`SYSTEM LOGS: ${state.debugMode ? "ENABLED" : "DISABLED"}`);
  });
  
  document.getElementById('revert-terminal')?.addEventListener('click', () => setSystemMode('TERMINAL'));

  setTimeout(() => {
    setSystemMode(state.systemMode);
  }, 500);

  document.addEventListener("keydown", e => {
    if (e.ctrlKey && e.altKey && e.key.toLowerCase() === 'm') {
      e.preventDefault();
      toggleMode();
    }
  });

  if (input) {
    input.addEventListener("input", () => {
      input.style.width = input.value.length + "ch";
      // Editing the line starts a new completion attempt, so the count of
      // consecutive Tab presses resets.
      state.tabCount = 0;
      triggerSuggestion();
    });

    input.addEventListener("keydown", e => {
      const k = e.key.toLowerCase();
      const isBBS = state.loginState.startsWith("BBS");
      const isEmpty = input.value === "";

      if (state.loginState === "BBS_PAUSE") {
        e.preventDefault();
        setState({ loginState: "BBS_MAIN" });
        import('./bbs.js').then(m => m.showBBSMainMenu());
        return;
      }

      if (isBBS && isEmpty && !e.ctrlKey && !e.altKey && !e.metaKey) {
        const bbsKeys = ["q", "m", "n", "p", "h", "r", "w", "x", "a", "l", "e", "s", "u", "b", "f", "t"];
        if (bbsKeys.includes(k) && k.length === 1) {
          e.preventDefault();
          import('./bbs.js').then(m => m.handleBBSInput(k));
          return;
        }
      }

      if (e.key === "Escape") {
        e.preventDefault();
        input.value = "";
        input.style.width = "1ch";
        clearSuggestion();
        if (state.loginState.startsWith("BBS")) run("q");
      }

      // The interrupt keys, each doing what a terminal does with it.
      //
      // Ctrl-D used to log out from anywhere, abandoning whatever was half
      // typed. It is end-of-input, so it ends the session only when the line is
      // already empty; with text pending it does nothing, which is what leaves
      // the line alone rather than throwing it away.
      if (e.ctrlKey && !e.altKey && !e.metaKey) {
        if (k === "l") {
          e.preventDefault();
          run("clear");
        } else if (k === "u") {
          e.preventDefault();
          setInputValue("");
          clearSuggestion();
        } else if (k === "c") {
          e.preventDefault();
          clearSuggestion();
          if (state.loginState === "PROMPT") print(`${getPS1()} ${input.value}^C`);
          else print("^C");
          setInputValue("");
        } else if (k === "d") {
          e.preventDefault();
          if (input.value === "") onLogout();
        }
      }

      if (e.key === "Enter") {
        const val = input.value.trim();
        input.value = "";
        input.style.width = "1ch";
        clearSuggestion();
        if (state.loginState === "LOGIN") { onLogin(val); return; }
        if (isBBS || state.loginState === "PROMPT" || state.loginState === "PASSWORD"
            || state.loginState === "EDITING" || state.loginState === "MAIL"
            || state.loginState === "MESSAGE") {
          if (state.loginState === "PROMPT" && val) {
            print(`${getPS1()} ${val}`);
            rememberCommand(val);
          }
          run(val);
        }
      }

      if (e.key === "Tab" && state.loginState === "PROMPT") {
        // Tab completes, but only when there is something to complete.
        // Otherwise it moves focus, which it previously never did: the key was
        // captured unconditionally, so a keyboard-only user could not tab out of
        // the terminal at all. Check the kernel first and only claim the key if
        // it would actually do something.
        const decision = completeFor(input.value, state.tabCount);
        // Count every press, not only the ones that do something. An ambiguous
        // prefix has nothing to add on the first press, so if the count only
        // advanced when the key was claimed, the second press would see the
        // same state as the first and the candidate list would be unreachable.
        state.tabCount++;
        if (decision.action !== "none" || (suggestionElement && suggestionElement.textContent)) {
          e.preventDefault();
          applyCompletion(decision);
        }
      }

      if (state.loginState === "PROMPT") {
        if (e.key === "ArrowUp") {
          e.preventDefault();
          const entry = previousCommand();
          if (entry !== null) setInputValue(entry);
        }
        if (e.key === "ArrowDown") {
          e.preventDefault();
          const entry = nextCommand();
          // Walking off the end of history means back to an empty line.
          setInputValue(entry ?? "");
        }
        if (e.key === "ArrowRight") {
          if (suggestionElement && suggestionElement.textContent) {
            e.preventDefault();
            setInputValue(input.value + suggestionElement.textContent);
            return;
          }
        }
        if (e.key === "ArrowLeft") {
          // The ghost is drawn after the input box, so it is only true while the
          // caret is at the end. Moving the caret left leaves it pointing at a
          // suggestion that no longer sits where the next character will go, and
          // ArrowRight would then append the remainder to the end of the line
          // rather than at the caret. Clear it and let the caret move.
          clearSuggestion();
        }
      }
    });
  }
}
