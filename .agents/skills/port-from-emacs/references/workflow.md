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
