// Display tests, in a real browser.
//
// The kernel's own tests are Rust (wasm-bindgen-test, `make test-browser`).
// What is left here is the part no Rust test can reach: the display writes
// text into the page, the browser's storage holds what the visitor made, the
// font loads, the canvas draws, and the keys behave. Those need a DOM, and
// they are what caught the bugs that mattered — the prompt printing its own
// HTML, and output containing "<" being swallowed by innerHTML.
//
// Run with `make test-display`. No dependencies: Node's own test runner, and a
// WebSocket to drive chromium over the DevTools protocol.

import { spawn } from 'node:child_process';
import { setTimeout as sleep } from 'node:timers/promises';
import { existsSync } from 'node:fs';
import { mkdtemp, rm } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import test from 'node:test';
import assert from 'node:assert/strict';

const PORT = Number(process.env.DISPLAY_TEST_PORT || 8819);
// CI images ship google-chrome; a local machine is more likely to have
// chromium. Anything else is honoured outright, so a skip is always a decision
// rather than a missing binary nobody noticed.
const CHROME = process.env.CHROME
  || ['chromium', 'chromium-browser', 'google-chrome', 'google-chrome-stable']
      .find((name) => existsSync(`/usr/bin/${name}`) || existsSync(`/usr/local/bin/${name}`))
  || 'chromium';
const ROOT = new URL('..', import.meta.url).pathname;

/** A site being served, with a chromium attached to it. */
async function withBrowser(run) {
  const server = spawn(
    'python3', ['-m', 'http.server', String(PORT), '-d', join(ROOT, 'public')],
    { stdio: 'ignore' },
  );
  const profile = await mkdtemp(join(tmpdir(), 'tecnoter-display-'));

  const browser = spawn(CHROME, [
    '--headless=new',
    '--no-sandbox',
    '--disable-gpu',
    '--user-data-dir=' + profile,
    '--remote-debugging-port=0',
    // Software WebGL, so the canvas checks mean something in headless.
    '--use-gl=swiftshader',
    '--enable-unsafe-swiftshader',
    'about:blank',
  ], { stdio: ['ignore', 'pipe', 'pipe'] });

  // The DevTools endpoint arrives on stderr once the browser is listening.
  const endpoint = await new Promise((resolve, reject) => {
    let buffer = '';
    const timer = setTimeout(() => reject(new Error('chromium did not report a debugging port')), 30_000);
    browser.stderr.on('data', (chunk) => {
      buffer += chunk;
      const match = buffer.match(/ws:\/\/[^\s]+/);
      if (match) { clearTimeout(timer); resolve(match[0]); }
    });
  });

  const socket = new WebSocket(endpoint);
  await new Promise((resolve, reject) => {
    socket.addEventListener('open', resolve, { once: true });
    socket.addEventListener('error', reject, { once: true });
  });

  let nextId = 1;
  const pending = new Map();
  socket.addEventListener('message', (event) => {
    const message = JSON.parse(event.data);
    if (message.id && pending.has(message.id)) {
      const { resolve, reject } = pending.get(message.id);
      pending.delete(message.id);
      message.error ? reject(new Error(message.error.message)) : resolve(message.result);
    }
  });

  const send = (method, params = {}, sessionId) => new Promise((resolve, reject) => {
    const id = nextId++;
    pending.set(id, { resolve, reject });
    socket.send(JSON.stringify({ id, method, params, sessionId }));
  });

  // Attach to a real tab rather than the browser target.
  const { targetInfos } = await send('Target.getTargets');
  const page = targetInfos.find((t) => t.type === 'page');
  const { sessionId } = await send('Target.attachToTarget', { targetId: page.targetId, flatten: true });

  /** Open a page, run some JavaScript in it, and hand back the result. */
  const onPage = async (path, fn) => {
    await send('Page.enable', {}, sessionId);
    await send('Page.navigate', { url: `http://127.0.0.1:${PORT}${path}` }, sessionId);
    // Wait for the module graph to have run.
    for (let i = 0; i < 100; i++) {
      const { result } = await send('Runtime.evaluate', {
        expression: 'document.readyState === "complete"',
        returnByValue: true,
      }, sessionId);
      if (result.value) break;
      await sleep(100);
    }
    // The body is evaluated in the browser, so anything it needs has to exist
    // there. Passing it a Node-side function would fail with a bare
    // "is not defined" and no useful stack.
    const expression = `${PRELUDE}\n(async () => (${fn.toString()})())()`;
    const { result, exceptionDetails } = await send('Runtime.evaluate', {
      expression, awaitPromise: true, returnByValue: true,
    }, sessionId);
    if (exceptionDetails) {
      throw new Error(exceptionDetails.exception?.description || exceptionDetails.text);
    }
    return result.value;
  };

  try {
    await run(onPage);
  } finally {
    socket.close();
    browser.kill();
    server.kill();
    // The browser may still be flushing its profile; a failure to tidy up
    // a temp directory is not a test failure.
    await sleep(200);
    await rm(profile, { recursive: true, force: true, maxRetries: 5 }).catch(() => {});
  }
}

/// Helpers that live in the page, because the test bodies are evaluated there.
const PRELUDE = `
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

/** Bring the terminal up the way the site does, and return its state. */
const bootTerminal = async () => {
  for (let i = 0; i < 100 && !window.terminalSystem?.wasm; i++) await sleep(100);
  window.terminalSystem.state.systemMode = 'TERMINAL';
  document.body.classList.add('mode-terminal');
  const terminal = document.getElementById('terminal');
  if (terminal) terminal.style.display = 'block';
  window.terminalBoot();
  for (let i = 0; i < 150 && window.terminalSystem.state.loginState !== 'PROMPT'; i++) {
    await sleep(100);
  }
  return window.terminalSystem.state;
};

/** Type a line and press Enter, the way a visitor does. */
const press = async (text) => {
  const input = document.getElementById('input');
  input.value = text;
  input.dispatchEvent(new Event('input'));
  input.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true }));
  await sleep(500);
};
`;

test('display', { concurrency: false }, async (t) => {
  await withBrowser(async (onPage) => {
    await t.test('the terminal reaches a prompt and shows content', async () => {
      const result = await onPage('/', async () => {
        const state = await bootTerminal();
        return {
          loginState: state.loginState,
          posts: state.posts.length,
          prompt: document.getElementById('prompt').textContent,
        };
      });
      assert.equal(result.loginState, 'PROMPT');
      assert.ok(result.posts > 0, 'no content loaded');
      assert.equal(result.prompt, 'guest@tecnoter.io:/$');
    });

    await t.test('shell output is written as text, not markup', async () => {
      // The regression: the prompt was echoed with its <span> elements and the
      // display rendered them as markup, so every command the visitor ran printed
      // its own HTML.
      const result = await onPage('/', async () => {
        await bootTerminal();
        const output = document.getElementById('output');
        output.textContent = '';
        await press('ls /');
        await sleep(200);
        return {
          html: output.innerHTML,
          text: output.textContent,
          tags: output.querySelectorAll('span').length,
        };
      });
      assert.ok(!result.html.includes('&lt;span'), 'the tags were escaped: ' + result.html);
      assert.ok(!result.text.includes('<span'), 'the tags are on screen: ' + result.text);
      assert.equal(result.tags, 0, 'no span should be in the scrollback');
    });

    await t.test('a line containing an angle bracket survives', async () => {
      // innerHTML silently swallowed these: cowsay's speech bubble is built from
      // "< word >".
      const result = await onPage('/', async () => {
        await bootTerminal();
        const output = document.getElementById('output');
        output.textContent = '';
        window.terminalUI.print('<hello> & goodbye', 'cowsay');
        return output.textContent;
      });
      assert.equal(result, '<hello> & goodbye');
    });

    await t.test('the output is announced as a log', async () => {
      const result = await onPage('/', async () => {
        const output = document.getElementById('output');
        return {
          role: output.getAttribute('role'),
          live: output.getAttribute('aria-live'),
          inputName: document.getElementById('input').getAttribute('aria-label'),
          decorative: ['suggestion', 'cursor'].map(
            (id) => document.getElementById(id).getAttribute('aria-hidden')),
        };
      });
      assert.equal(result.role, 'log');
      assert.equal(result.live, 'polite');
      assert.ok(result.inputName && result.inputName.length > 0, 'the input has no accessible name');
      assert.deepEqual(result.decorative, ['true', 'true']);
    });

    await t.test('a password prompt masks the field', async () => {
      // The password was typed into an ordinary text field behind a prompt
      // saying "Password: ", so it was shown on screen and spoken aloud.
      const result = await onPage('/', async () => {
        await bootTerminal();
        window.terminalSystem.setState({ loginState: 'PASSWORD' });
        window.terminalUI.updatePrompt();
        const masked = document.getElementById('input').type;
        window.terminalSystem.setState({ loginState: 'PROMPT' });
        window.terminalUI.updatePrompt();
        return { masked, plain: document.getElementById('input').type };
      });
      assert.equal(result.masked, 'password');
      assert.equal(result.plain, 'text');
    });

    await t.test('a note the visitor writes reaches their own storage', async () => {
      const result = await onPage('/', async () => {
        await bootTerminal();
        // The login state is set before the MOTD prints, and the MOTD prints
        // after that. Typing before the prompt is drawn put MOTD text into the
        // file. A visitor waits for the prompt, so the test does too.
        for (let i = 0; i < 150 && !document.getElementById('prompt').textContent; i++) await sleep(100);
        const input = document.getElementById('input');
        await press('edit display-test.txt');
        await press('a line kept in the browser');
        await press('.');
        const stored = localStorage.getItem('tecnoter_file_display-test.txt');
        // Read the listing off the display rather than off a return value:
        // processWithWasm renders and answers whether it handled the line.
        const output = document.getElementById('output');
        output.textContent = '';
        await press('ls /');
        return { stored, listed: output.textContent };
      });
      assert.equal(result.stored, 'a line kept in the browser\n');
      assert.ok(result.listed.includes('display-test.txt'), result.listed);
    });

    await t.test('Tab moves focus when there is nothing to complete', async () => {
      // Tab was captured unconditionally, so a keyboard user could not leave
      // the terminal at all.
      const result = await onPage('/', async () => {
        await bootTerminal();
        const input = document.getElementById('input');
        const type = (text) => { input.value = text; input.dispatchEvent(new Event('input')); };
        const tab = () => {
          const event = new KeyboardEvent('keydown', { key: 'Tab', bubbles: true, cancelable: true });
          input.dispatchEvent(event);
          return event.defaultPrevented;
        };
        type('zzz');
        await sleep(150);
        const unclaimed = tab();
        type('whoa');
        await sleep(150);
        return { unclaimed, claimed: tab(), completed: input.value };
      });
      assert.equal(result.unclaimed, false, 'Tab was claimed with nothing to complete');
      assert.equal(result.claimed, true, 'Tab was not claimed when it could complete');
      assert.equal(result.completed, 'whoami ');
    });

    // The suggestion is a separate element beside the input, and nothing
    // asserted on it. So a suggestion that outlived the line it was computed
    // from went unnoticed: press Tab and the completed line still had the old
    // remainder drawn after it. These read `#suggestion` directly, which
    // nothing did before.
    await t.test('the ghost starts where the next typed character would go', async () => {
      // The cursor is a box the width of one character, and the ghost follows it.
      // Both must sit on the column the next character would take, or the ghost
      // reads as one character too far right.
      const result = await onPage('/', async () => {
        await bootTerminal();
        const input = document.getElementById('input');
        input.value = 'whoa';
        input.style.width = '4ch';
        input.dispatchEvent(new Event('input'));
        await sleep(200);
        const rect = (el) => el.getBoundingClientRect();
        const style = getComputedStyle(input);
        const probe = document.createElement('span');
        probe.textContent = '0'.repeat(10);
        probe.style.cssText = `font:${style.font};position:absolute;visibility:hidden;white-space:pre`;
        document.body.appendChild(probe);
        const charWidth = rect(probe).width / 10;
        probe.remove();
        return {
          textEnd: rect(input).left + parseFloat(style.paddingLeft) + 4 * charWidth,
          cursorLeft: rect(document.getElementById('cursor')).left,
          ghostLeft: rect(document.getElementById('suggestion')).left,
          ghost: document.getElementById('suggestion').textContent,
          charWidth,
        };
      });
      assert.ok(result.ghost.length > 0, 'no ghost was drawn to measure');
      assert.ok(Math.abs(result.cursorLeft - result.textEnd) <= 3,
        `the cursor starts at ${result.cursorLeft}, the typed text ends at ${result.textEnd} (char ${result.charWidth})`);
      assert.ok(Math.abs(result.ghostLeft - result.cursorLeft) <= 3,
        `the ghost starts at ${result.ghostLeft}, but typing continues at ${result.cursorLeft}`);
    });

    await t.test('the inline suggestion shows the remainder and Tab clears it', async () => {
      const result = await onPage('/', async () => {
        await bootTerminal();
        const input = document.getElementById('input');
        const ghost = document.getElementById('suggestion');
        const type = (text) => { input.value = text; input.dispatchEvent(new Event('input')); };
        const key = (k) => input.dispatchEvent(
          new KeyboardEvent('keydown', { key: k, bubbles: true, cancelable: true }));

        type('whoa');
        await sleep(200);
        const shown = ghost.textContent;
        key('Tab');
        await sleep(200);
        return { shown, line: input.value, ghostAfterTab: ghost.textContent };
      });
      assert.equal(result.shown, 'mi', 'the ghost should be the remainder of whoami');
      assert.equal(result.line, 'whoami ', 'Tab should have completed the command');
      assert.equal(result.ghostAfterTab, '', 'the ghost outlived the line it belonged to');
    });

    await t.test('a recalled history entry does not inherit the previous ghost', async () => {
      const result = await onPage('/', async () => {
        await bootTerminal();
        const input = document.getElementById('input');
        const ghost = document.getElementById('suggestion');
        const type = (text) => { input.value = text; input.dispatchEvent(new Event('input')); };
        const key = (k) => input.dispatchEvent(
          new KeyboardEvent('keydown', { key: k, bubbles: true, cancelable: true }));

        // Run something, so there is history to walk back to.
        type('whoami');
        await sleep(150);
        key('Enter');
        await sleep(400);

        type('whoa');
        await sleep(200);
        const beforeWalk = ghost.textContent;
        key('ArrowUp');
        await sleep(200);
        return { beforeWalk, afterWalk: ghost.textContent, line: input.value };
      });
      assert.equal(result.beforeWalk, 'mi', 'the ghost should have been showing');
      assert.notEqual(result.afterWalk, 'mi',
        'a recalled command carried the ghost computed for the line before it');
    });

    await t.test('a shouted command gets no ghost but still completes', async () => {
      const result = await onPage('/', async () => {
        await bootTerminal();
        const input = document.getElementById('input');
        const ghost = document.getElementById('suggestion');
        input.value = 'WHOA';
        input.dispatchEvent(new Event('input'));
        await sleep(200);
        const shown = ghost.textContent;
        input.dispatchEvent(
          new KeyboardEvent('keydown', { key: 'Tab', bubbles: true, cancelable: true }));
        await sleep(200);
        return { shown, line: input.value };
      });
      assert.equal(result.shown, '', 'a lowercase tail on a shouted command reads as nonsense');
      assert.equal(result.line, 'whoami ', 'but Tab should still complete it');
    });

    await t.test('the block cursor sits before the suggestion', async () => {
      // The other order drew the cursor past the end of the offered text, which
      // looked like the completion had already been accepted.
      const order = await onPage('/', async () => {
        await bootTerminal();
        return [...document.getElementById('input-line').children].map((el) => el.id);
      });
      assert.deepEqual(order, ['prompt', 'input', 'cursor', 'suggestion']);
    });

    await t.test('the terminal fills the width it is given', async () => {
      // The output column used to be pinned to 80ch while the shell drew its
      // frames to the width it was told about, and the browser wrapped them.
      const result = await onPage('/', async () => {
        await bootTerminal();
        const output = document.getElementById('output');
        const ch = parseFloat(getComputedStyle(output).fontSize) * 0.6;
        return {
          maxWidth: getComputedStyle(output).maxWidth,
          clientWidth: output.clientWidth,
          columns: Math.floor(output.clientWidth / ch),
          configured: window.terminalSystem.state.cols,
        };
      });
      assert.notEqual(result.maxWidth, '640px', 'the output is still pinned to 80ch');
      assert.ok(
        Math.abs(result.columns - result.configured) <= 2,
        `the shell was told ${result.configured} columns and the page gives about ${result.columns}`,
      );
    });

    await t.test('bat renders a page with its Markdown', async () => {
      // The body arrives from a fetch callback and is written straight to the
      // display, so no Rust test can see it: there is no return value to
      // inspect. This is the check that would catch bat silently rendering
      // nothing.
      const result = await onPage('/', async () => {
        await bootTerminal();
        const output = document.getElementById('output');
        output.textContent = '';
        await press('bat node-architecture');
        await sleep(2500);
        const lines = [...output.children].map((el) => ({
          type: el.className, text: el.textContent,
        }));
        return { lines, text: output.textContent };
      });

      assert.ok(result.text.length > 0, 'bat produced no output at all');
      assert.ok(
        result.lines.some((l) => l.type === 'md-heading' && l.text.includes('System Specifications')),
        'no heading was rendered: ' + JSON.stringify(result.lines.slice(0, 6)),
      );
      assert.ok(
        result.lines.some((l) => l.type === 'md-list' && l.text.includes('\u2022')),
        'the list was not rendered as bullets: ' + JSON.stringify(result.lines.filter((l) => l.type === 'md-list')),
      );
      // A vacuous pass: an empty capture contains no markers either.
      assert.ok(result.text.length > 100, 'too little output to be a real render');
      assert.ok(!result.text.includes('**'), 'the emphasis markers were left in');
    });

    await t.test('cat delivers a body, not just an acknowledgement', async () => {
      // cat returns "Reading ..." synchronously and writes the page from a
      // callback, so a test that only reads the return value sees a
      // successful-looking line and an empty screen.
      const result = await onPage('/', async () => {
        await bootTerminal();
        const output = document.getElementById('output');
        output.textContent = '';
        await press('cat bio');
        await sleep(2500);
        return output.textContent;
      });
      assert.ok(result.includes('Reading'), 'no acknowledgement at all: ' + result.slice(0, 80));
      assert.ok(result.length > 200, 'the body never arrived: ' + result.slice(0, 120));
      assert.ok(/Our Story|founded/i.test(result), 'the page body is not there: ' + result.slice(0, 200));
    });

    await t.test('the shipped font is what the terminal renders with', async () => {
      // The font was a local() reference, so it resolved per machine and the
      // glyph atlas inherited whatever the browser happened to pick.
      const result = await onPage('/', async () => {
        await document.fonts.ready;
        // Nothing on this page draws in VT323, so the browser never fetches it
        // on its own. Ask for it, which is the thing the test is about.
        await document.fonts.load('16px VT323');
        const loaded = [...document.fonts].map((f) => f.family);
        return {
          loaded: [...new Set(loaded)],
          declared: getComputedStyle(document.getElementById('terminal')).fontFamily,
        };
      });
      assert.ok(result.loaded.some((f) => f.includes('TecnoterMono')), result.loaded.join(', '));
      assert.ok(result.declared.includes('TecnoterMono'), result.declared);
    });

    await t.test('HUB post links point at the post, not at javascript:', async () => {
      // They used to be javascript:void(0) links that a click handler rescued.
      // Now each one is a real link, and a script-off visitor can follow it.
      // Checks both the server-rendered links, which a visitor without script
      // sees, and the ones the script draws.
      const result = await onPage('/', async () => {
        const fbui = await import('/js/fbui.js');
        fbui.populateHubPosts();
        return [...document.querySelectorAll('.hub-post-link')].map((a) => a.getAttribute('href'));
      });
      assert.ok(result.length > 0, 'no HUB post links were rendered');
      for (const href of result) {
        assert.match(href, /^(\/[^\s]*)?\/posts\/[^/]+\/$/, `not a post URL: ${href}`);
      }
    });

    await t.test('clicking a HUB post link opens the post', async () => {
      // The click handler looked for posts among the pages, found none, and
      // replaced the list with an error. The browser should follow the link.
      const prevented = await onPage('/posts/', async () => {
        await import('/js/fbui.js');
        let result;
        window.addEventListener('click', (e) => {
          result = e.defaultPrevented;
          e.preventDefault(); // stay on the page so the answer can be read
        });
        document.querySelector('.hub-right .hub-post-link').click();
        return result;
      });
      assert.equal(prevented, false);
    });

    await t.test('a folder page lists what is in it', async () => {
      for (const path of ['/pages/', '/tags/', '/tags/linux/']) {
        const links = await onPage(path, async () =>
          [...document.querySelectorAll('.hub-right .hub-post-list:not(#hub-posts-fallback) a')]
            .map((a) => a.getAttribute('href')));
        assert.ok(links.length > 0, `nothing listed on ${path}`);
      }
    });

    await t.test('a command the visitor runs is saved for their next visit', async () => {
      // The kernel decides what history is and asks the browser to keep it.
      const result = await onPage('/', async () => {
        await bootTerminal();
        const input = document.getElementById('input');
        await press('echo remembered');
        return localStorage.getItem('tecnoter_history') || '';
      });
      assert.ok(result.includes('echo remembered'), result);
    });

    await t.test('ansi draws art the site serves itself', async () => {
      // It used to fetch from six third-party repositories, all since deleted.
      const result = await onPage('/', async () => {
        await bootTerminal();
        for (let i = 0; i < 150 && !document.getElementById('prompt').textContent; i++) await sleep(100);
        await press('ansi crt');
        for (let i = 0; i < 30 && !document.querySelector('#output .ansi-art'); i++) await sleep(100);
        const art = document.querySelector('#output .ansi-art');
        return art ? art.textContent : document.getElementById('output').textContent.slice(-300);
      });
      assert.ok(result.includes('╔') && result.includes('fortune'), result);
    });

    await t.test('search finds a post by a word in it', async () => {
      // The page existed with no route, and its script had a syntax error.
      const result = await onPage('/search/?q=node', async () => {
        await sleep(300);
        return [...document.querySelectorAll('#search-results a')].map((a) => a.getAttribute('href'));
      });
      assert.ok(result.some((href) => href.includes('/posts/')), JSON.stringify(result));
    });

    await t.test('/terminal/ sends the visitor to the real shell', async () => {
      // It used to be a standalone page with its own pretend shell.
      const html = await onPage('/', async () => (await fetch('/terminal/')).text());
      assert.match(html, /http-equiv="refresh" content="0; url=\/"/);
      assert.ok(!html.includes('runCommand'), 'the old pretend shell is still there');
    });

    await t.test('social opens the network in a new tab', async () => {
      // The shell asks for the URL with an openUrl line; the browser opens it.
      const result = await onPage('/', async () => {
        const state = await bootTerminal();
        const opened = [];
        window.open = (url) => opened.push(url);
        const social = state.socials[0];
        await press(`social ${social.name}`);
        for (let i = 0; i < 20 && opened.length === 0; i++) await sleep(100);
        return { opened, expected: social.url };
      });
      assert.deepEqual(result.opened, [result.expected]);
    });

    await t.test('the display font is local and actually loads', async () => {
      // It was linked from Google Fonts in all seven templates, which made a
      // third-party render-blocking request on every page and left the search
      // page unable to finish rendering with the network off. It is now a
      // subset on this origin — which is only worth anything if it loads.
      const result = await onPage('/', async () => {
        await document.fonts.ready;
        // Nothing on this page draws in VT323, so the browser never fetches it on
        // its own. Ask for it: that is the thing this test is about.
        await document.fonts.load('16px VT323');
        return {
          loaded: [...new Set([...document.fonts].map((f) => f.family))],
          // Not "is VT323 declared" but "did it load", which is the half a
          // renamed file or a bad subset would break.
          usable: document.fonts.check('16px VT323'),
          external: [...document.querySelectorAll('link[href]')]
            .map((l) => l.href).filter((h) => /fonts\.(googleapis|gstatic)\.com/.test(h)),
        };
      });
      assert.ok(result.loaded.some((f) => f.includes('VT323')),
        `VT323 never loaded: ${result.loaded.join(', ')}`);
      assert.equal(result.usable, true, 'the browser cannot use the VT323 subset');
      assert.deepEqual(result.external, [], 'the page still reaches a font CDN');
    });

    await t.test('no page loads anything from a font CDN', async () => {
      // The other six templates linked VT323 without using it, so a check on the
      // search page alone would have missed five of the seven.
      const offenders = [];
      for (const path of ['/', '/search', '/terminal/', '/posts/', '/pages/bio/']) {
        // canonical and alternate name an address; the browser fetches neither.
        const links = await onPage(path, () => [...document.querySelectorAll(
          'link[href]:not([rel="canonical"]):not([rel="alternate"])')]
          .map((l) => l.href)
          .filter((h) => !h.startsWith(location.origin)));
        if (links.length) offenders.push(`${path}: ${links.join(' ')}`);
      }
      assert.deepEqual(offenders, [], offenders.join('\n'));
    });
  });
});
