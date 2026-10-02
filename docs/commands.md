# Commands Reference

The command table lives in `shell/src/registry.rs` and is the **only**
place a command is listed. `help`, `man`, tab completion and the
"command not found" suggestion all read from it, so they cannot disagree —
which they did, four times over, before the table existed.

Adding a command means adding a `cmd(...)` entry there and a matching arm in
`shell::dispatch`. Completion derives its list from the same table, so a command
the shell routes but the completer has never heard of fails a test.

## File & directory

| Command | Description | Implementation |
|:---|:---|:---|
| `ls [-l] [path]` | List directory contents, long form with permissions | `fs.rs`, derived from state plus stored files |
| `cd [path]` | Change directory. Distinguishes "no such file or directory" from "not a directory" | `fs.rs` |
| `pwd` | Print the working directory | `state.cwd` |
| `cat [file]` | Read a page as plain text, or a stored file | `http.rs` on the web, local files on the CLI |
| `bat [file]` | Read a page with its Markdown formatting | `commands/bat.rs` + the build's `index.md` |
| `edit [file]` | Line editor over stored files | `editor.rs` + `storage.rs` |
| `rm [file]` | Delete a stored file | `storage.rs` |
| `mount` | Show where content and visitor files come from | `commands/mount.rs` |

## Reading content

`cat` and `bat` are two projections of the same page:

- `cat` reads `public/<section>/<slug>/index.json` and prints the `content`
  field, which is plain text. This is what the site has always shown, and it is
  lossy: headings, lists, emphasis and code blocks are all flattened.
- `bat` reads `public/<section>/<slug>/index.md` — the original Markdown, emitted
  alongside the JSON by `scripts/zola/build-index-json.py` — and renders it:
  headings with a rule, bullets, `**emphasis**` and `` `code` `` markers removed,
  links and block quotes kept, wrapped to whatever the terminal's current
  width is — measured and handed to the shell, not assumed.

`check-parity.py` only inspects `index.json`, so the `index.md` files are
invisible to the content gate. They come from the same source, so they cannot
drift from the JSON.

## The editor

Line-oriented, not full-screen. A full-screen editor needs a screen buffer and
cursor addressing, which is the renderer work in
[`terminal-rendering-spike.md`](terminal-rendering-spike.md); the input here is an
`<input>` element and the prompt is a line.

```
edit notes.txt
this line is appended
:help
.
```

| Input | Meaning |
|:---|:---|
| any other line | appended to the buffer |
| `.` alone | finish and save |
| `:p` | print the buffer, numbered |
| `:d [n]` | delete line `n`, or the last line |
| `:w [name]` | write, optionally under a new name |
| `:q` | close without saving |
| `\:` | a line to store that starts with a colon |

Files are validated before they are written. A filename may not contain a path
separator of either kind, start with a dot, contain a control character, or be
longer than 64 **characters** — characters, not bytes, so a name in a script that
takes three bytes each is not refused for being long. `edit ../../etc/passwd`
gets a message rather than a file.

The buffer lives in `SystemState` because the kernel is stateless — state in,
state out — and an edit spans many calls. File *bodies* are not in state: it is
serialized on every keystroke. `ls` only needs the names, and those come from
`storage::list()` on demand.

## System & utilities

| Command | Description |
|:---|:---|
| `help` | Generated from the command table |
| `man [command]` | Generated from the same table |
| `whoami` | Current login identity |
| `stats` | Node summary: uptime, load, content counts, session |
| `top` / `who` | Processes / online users |
| `uptime`, `fortune`, `date`, `motd` | Node information |
| `cowsay [text]` | The mascot, with a speech bubble |
| `matrix [mode]` | Character rain: `binary`, `ascii`, `hex`, `tecnoter` |
| `ansi` | A random ANSI art file |
| `weather` | Simulated report (alias `climate`) |
| `social [network]` | List links, or open one in the browser |
| `mail [username]` / `msg` | Start a compose; the next line is the body |
| `ping` | Round-trip through the kernel |
| `clear`, `exit` | Screen and session |

## Not found

An unknown command says so, and suggests the nearest match:

```
$ lss /
lss: command not found. Did you mean 'ls'?
$ lsx
lsx: command not found. Type 'help' for the list.
```

The suggestion is a Levenshtein distance of 2 or less, or a prefix match. A
prefix is weighted as the stronger signal: typing `co` means `cd` or `cat`, not
`top`.

## Output is text, never markup

The kernel emits one line per line with a line type, and the display writes with
`textContent`. Two consequences worth knowing:

- The generated JSON holds HTML *entities* (`&rsquo;`, `&amp;`) because the
  converter reproduces an older plain-text format. `ui::emit` decodes them, so
  both front doors show the same characters. The proper fix is upstream — have
  the converter emit the characters and rebase the parity reference — but until
  then this is a workaround, and a second decoding pass must not be added,
  because decoding is lossy for doubly-encoded text.
- A line containing `<` used to vanish, because the display wrote it with
  `innerHTML`. `cowsay <script>` and remote ANSI art both hit that, and a remote
  art file was being handed markup.
