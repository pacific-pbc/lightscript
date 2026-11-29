# Editor support

`editors/vscode` is a VS Code extension with a TextMate grammar for
LightScript (`.lsc`, and a `#!` line that runs `lsc`). Highlighters that
read TextMate grammars in JSON, such as Shiki, can use
`editors/vscode/syntaxes/lightscript.tmLanguage.json` as it is.

## Install in VS Code

```sh
ln -s "$PWD/editors/vscode" ~/.vscode/extensions/pny.lightscript-0.1.0
```

Then reload the window ("Developer: Reload Window"). Cursor and other VS
Code forks read their own folder, such as `~/.cursor/extensions`.

## One color for waits and bubbles

The design asks for one distinct color for `<=`, `then` and `!` in the
language's syntax highlighters (Sep 27 2026), different from `=` or other
properties. The await review's answer 2 adds `.await` and `task`.

So every place a line waits, or leaves early with an error, gets one
scope, `keyword.control.wait.lightscript`:

| Form | Example |
| --- | --- |
| `<=` that binds | `x <= h`, `let text: String \| IoError <= fs.readTextStrict(p)`, `now n <= c.add(4)`, `[a, b] <= [...]` |
| `<=` that starts a line | `<= m.send(text)` |
| `<:=` | `while v <:= ch.receive():` |
| `await` | `await fs.remove(path)!`, `await:`, `h.await` |
| `.then` | `h.then(r => r + 1)` |
| `task` that starts a task | `h = task fib(20)` |
| `!` that passes an error up | `r!`, `text!.trim()` |

A `<=` inside an expression compares, as in `if n <= 9:`, and takes the
comparison operators' scope, as `=` takes the assignment scope. A
`name <= a + b` statement compares too, as the parser reads it.
`task` in a capability list, `fn main[log, task]`, is a capability.

Themes color `keyword.control` apart from operators and properties. To
give waits a color of their own, add to your VS Code settings:

```json
"editor.tokenColorCustomizations": {
  "textMateRules": [
    { "scope": "keyword.control.wait.lightscript", "settings": { "foreground": "#E36209", "fontStyle": "bold" } }
  ]
}
```

"Developer: Inspect Editor Tokens and Scopes" shows the scope of the
token under the cursor.

## Tests

`tests/editor_grammar.rs` checks that the JSON files parse, that the
grammar names every keyword of `src/lexer.rs`, and that every wait form
and the bubble take the one scope. A new keyword fails it until the
grammar has it.

There is no tree-sitter grammar. One needs a `grammar.js` and a
generated C parser, and this repo holds only LightScript, so it waits for
an editor that needs it (Zed, Neovim, Helix) and its own repository.
