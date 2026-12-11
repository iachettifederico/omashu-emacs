# port-from-emacs workflow reference

## Case file (`fixtures/<feature>.cases.el`)

One Lisp list of plists:

```elisp
((:name "duplicate middle line keeps column"
  :before "alpha\nbe▮ta\ngamma"
  :defuns (fiachetti/duplicate-line)
  :command fiachetti/duplicate-line)
 (:name "camel case via package"
  :before "foo_bar▮_baz"
  :requires (string-inflection)
  :command string-inflection-camelcase)
 (:name "C-k kills to end of line"
  :before "▮hello world\nnext"
  :keys "C-k"))
```

| Key | Meaning |
|---|---|
| `:name` | Unique within the file (required) |
| `:before` | Buffer text. `▮` = point, `◆` = mark (makes the region active) |
| `:mode` | Major mode function (default `fundamental-mode`) |
| `:requires` | Packages loaded from `~/.emacs.d/elpa` |
| `:defuns` | Functions loaded from `~/.emacs.d/Readme.el` (top-level `defun`s) |
| `:setup` | Forms evaluated in the buffer before the action (e.g. key bindings, variables) |
| `:command` | Command run with `call-interactively` |
| `:capture-windows` | When non-nil for an interactive case, each named snapshot includes live window state |
| `:capture-vertico` | When non-nil for an interactive case, snapshot `prompt`, `contents`, property-free `candidates`, `vertico_index`, and `vertico_total` instead of Ivy display state |
| `:capture-buffer` | When non-nil for an interactive case, each named snapshot includes the edited buffer with `▮` at point |
| `:capture-selected` | With `:capture-buffer`, snapshot the selected window's buffer at snapshot time rather than the setup buffer |
| `:capture-final-buffer` | When non-nil, records `final_buffer` (the selected buffer, with `▮` at point) after the command returns |
| `:keys` | One `kbd` key sequence bound to one command (used if no `:command`) |
| `:diverge` | Reason the new editor intentionally differs; ignored by the recorder |

Runs with `emacs -Q`, so only what the case loads is active. If a feature depends
on a config setting (a variable, a global mode, a key binding), put it in `:setup`.

## Recording (`fixtures/<feature>.json`)

Array of `{name, before, after, kill, messages, error}`:

- `after`: final text with `▮` at point and `◆` at mark (only when region is active).
- `kill`: top of the kill ring, or null. The kill ring starts empty per case.
- `messages`: non-empty `message` output, in order.
- `error`: signalled error message, or null. Undefined keys are reported as errors.

The new editor's test harness reads the same JSON, builds the buffer from `before`,
runs the equivalent command, and compares `after`, `kill`, `messages`, `error`.
For `:diverge` cases it asserts the spec's expected value instead.

## Interactive cases (minibuffer, ivy)

Batch Emacs cannot drive the minibuffer (it reads stdin). Use
`assets/record-interactive.sh CASES.el OUT.json`: it runs every case in its own fresh
`emacs -nw -Q` inside `script`, with pristine fixture files under `.cache/run/<group>/<i>/`
and a per-case timeout (`CASE_TIMEOUT`, default 30 s; a hung case is recorded as
`"outcome": "timeout"`). Never run several interactive cases in one Emacs: prompts leak.

```elisp
((:name "ivy-read navigation"
  :setup ((setq ivy-count-format "(%d/%d) "))   ; optional forms
  :start (ivy-read "Pick: " '("a" "b") :action (lambda (x) (setq capture-interactive--result x)))
  :actions ((:keys "a" :snapshot "after-a") (:keys "RET"))))
```

By default each snapshot records the minibuffer prompt line (with Ivy's counter), contents,
candidate lines, selected index and `ivy-height`. Recorder snapshot bookkeeping binds
`deactivate-mark` to nil so timer-driven inspection cannot deactivate an active user region
between injected keys.
 With `:capture-vertico t`, it instead records
the prompt, minibuffer contents, property-free candidates, `vertico--index`, and `vertico--total`;
this is appropriate for packages whose preview hooks require Vertico. With `:capture-windows t`,
it also includes `windows`:
non-minibuffer live windows in `window-list` order beginning with the frame's first window; each
entry has `buffer`, `edges`, `selected`, and `point`. `edges` are `window-edges` total edges in
terminal columns and lines (not body edges, so mode-line space is included). Results: `outcome`
(returned, quit, error, timeout, kill-emacs), `result`, `messages`, `snapshots`. Prompts that read
single keys outside the minibuffer (Emacs 31's save question) are not captured yet.

An action may include `:wait SECONDS` to wait after its keys or command before taking its
snapshot. This is useful for asynchronous candidate producers such as search processes.

Interactive actions may use `:command SYMBOL` to invoke a command through the command loop,
without assigning it a key. This is useful for commands such as `windmove-left` whose user binding
is configuration-specific.

## Edge-case checklist

Cover each that applies: first line, last line, last line without trailing newline,
empty buffer, empty line, active region (forward and backward), region ending at
column 0, point at beginning/end of line, multibyte text (é, emoji), and each error
the source signals.

Example of a quirk this catches: `fiachetti/move-line-or-region-down` does nothing
when the line below the region is the last line and has no trailing newline.

## Licensing

Emacs and most packages are GPLv3. Translating their code produces a derivative
work: fine for a personal editor, but publishing it requires GPL compatibility.
Prefer specifying behavior from recordings over translating code line by line.

### Errors reported by the command loop

Errors signalled while the command loop runs (`user-error`, undo-tree's "No further undo
information", "End of buffer") are displayed without calling `message`, so the `messages`
field misses them. Set `:capture-errors t` on the case to get them in `command_errors`
(opt-in, so existing recordings keep their exact JSON). Use `:capture-buffer t` to snapshot
the edited buffer (`▮` point) instead of only the minibuffer.

### Region state after a command (capture.el)

Commands ask for the region to be deactivated by setting `deactivate-mark`; the command loop
deactivates it after the command returns. capture.el reproduces that step, so `◆` in `after`
means the region is really still active (e.g. move-line-or-region sets `deactivate-mark nil`),
exactly as an interactive user would see it.
