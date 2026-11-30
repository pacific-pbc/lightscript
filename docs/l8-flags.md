# L8: the `lsc/flags` package

Command-line flags for LightScript, written in LightScript in
`lib/flags/` and the same on native and on node (stdlib roadmap S1-18).
A downstream project reads its command lines by hand: its parser is 540
lines of its own tokenizer, value tables and errors for its CLI, and 30 of
its `.lsc` files compare an argument with a `"--name"` literal, five of
them under `tools/`. Each loop has its own rules: `tools/test.lsc` takes
`--jobs=4` but not `--jobs 4` or `-j4`, takes `--list` twice, and says
only `unknown option or extra selector: --jobz=3`. This package declares
the command line once and reads it by one set of rules, with errors that
say what to write instead.

A program with flags or subcommands declares them here and reads
`args.list()` with `flags.read` ("Reading to the end"), not a loop of its
own.

## Scope

1. The package: `lib/flags/package.lsc`, name `lsc/flags`, version
   `0.2.0`, no capabilities and no dependencies. A script imports it as
   `import lsc/flags` (lsc carries it, docs/script-mode.md); a package
   with a manifest gives it a `Dep(name: "flags", path: ...)`.
2. Pure: `parse` reads a `List<String>` and gives a value. It does not
   read `args`, print, or exit, so it needs no capability and runs the
   same on node. The program passes `args.list()` and decides what to do
   with `Help` and `FlagError` (item 3 of "API").
3. Declarations are values, made by functions and copied by methods, as
   in `flags.intFlag("jobs", 1, "...").short("j").min(1)`. A LightScript
   function cannot take a user closure, and a struct cannot derive a
   parser, so a callback or derive API (Go's `flag.Func`, clap's
   `#[derive(Parser)]`) has no form here.

   `lsc fmt` writes a chain of calls as `flags.command(` ... `).flag(`
   ... `)`, each call's arguments on their own lines
   (lib/flags/tests/main.lsc has that form). A chain whose lines each begin
   with `.flag(...)`, as in reference.md's example, compiles the same but
   does not survive `lsc fmt`; keeping it is a formatter follow-up.
4. Values are `bool`, `int`, `String` and `List<String>`. An int is read
   by `int.parse` (S1-08): an optional sign, then decimal digits, from
   -9223372036854775808 to 9223372036854775807.

## API

1. A command: `command(name, summary) -> Command`, then
   1. `.flag(f)`, `.arg(a)` and `.subcommand(c)`, each a copy with one
      more, in order;
   2. `.help() -> String`, the text `--help` gives.
   3. `.plainDashWords()`, an opt-in (see "Older word rules" below).

   `name` is how the command is run: for the program, what its usage line
   begins with (`"clip"`, or `"lsc run tools/test.lsc --"`); for a
   subcommand, the word that chooses it.
2. Flags, each `--name` with an optional `-x`:
   1. `boolFlag(name, default: bool, help)`: `--name` gives true. A bool
      that defaults to true also takes `--no-name` for false; one that
      defaults to false refuses `--no-name` as an unknown flag, unless it
      declares `.negatable(true)`: leaving it out already says no, and a
      `--no-name` read as no runs the default it may have been meant to
      stop (a mail tool's `send --no-retry` would send).
   2. `modeFlag(name, help)`: a mode, such as `--status` or `--install`,
      that chooses what the program does. It reads as a bool, false when
      left out, but has no `--no-name` (leaving it out is how to not
      choose it), and `parse` refuses a second mode of the same command
      or its parents as kind `"conflict"`. `Parsed.mode()` names the one
      given, or `""`. Use it, not a `boolFlag`, for a flag that runs
      something, so that `--no-status` is refused rather than read as no
      mode, which runs the default.
   3. `intFlag(name, default: int, help)`, `stringFlag(name, default:
      String, help)`: `--name=value` or `--name value`.
   4. `listFlag(name, help)`: `--name=value` as many times as wanted, the
      values in order.
   5. On a flag, each a copy: `.short(letter)`, `.valueName(name)` (the
      help shows `<name>` for the value), `.min(n)` and `.max(n)` for an
      int, `.choices(values)` for a string or list, `.required()` for
      a flag with a value, and `.negatable(true)` for a bool that
      defaults to false and takes `--no-name` too, and `.takesDashValue()`
      for a string or list flag (see "Older word rules" below). A method that does not fit the kind, such as
      `.min(1)` on a `stringFlag`, is refused by `parse` as kind `"spec"`.
3. Positional arguments, in order: `arg(name, help)` must be given,
   `optionalArg(name, default, help)` may be left out, and
   `restArgs(name, help)`, last, takes the rest.
4. `parse(program, arguments) -> Parsed | Help | FlagError`.
   1. `Parsed`: `command` is the subcommand chosen (`""` for the program,
      or as `"agent start"`), `path` the whole (`"clip agent start"`),
      and `.help()` its help text. Read values by name:
      `getBool(name) -> bool | FlagError`, `getInt`, `getString` and
      `getList` give the value given or the default; `optBool`, `optInt`
      and `optString` give null when it was not given. A positional
      argument reads with `getString`/`optString`, or `getList` for
      `restArgs`.
   2. `Help`: `-h` or `--help` was given. `text` is the help of the
      command it was given to, and `command` that command, as `Parsed`
      names it.
   3. `FlagError`: `message` says what to write instead; `kind` is one
      of `"unknownFlag"`, `"unknownCommand"`, `"missingValue"`,
      `"invalidValue"`, `"repeated"`, `"conflict"` (two modes),
      `"missingArgument"`,
      `"extraArgument"`, `"missingFlag"` and `"spec"`; `at` is the index
      of the argument at fault (the list's length for something missing
      at its end; null for `"spec"`); `usage` is the usage line of the
      command it was reading.

A program writes `Help`'s text to standard output and returns 0, and a
`FlagError`'s message and usage line to standard error and returns 2, as
Go's `flag`, argparse and clap exit (`tests/l8_flags/test_tool.lsc`).

## Reading to the end

`read(program, arguments) -> Parsed | Exit` is `parse` carried to its
end (`lib/flags/read.lsc`), so that a program never handles `Help` or
`FlagError` itself and every program prints them the same way. `Exit`
has `code` (`int in 0..255`), `stdout` and `stderr`: a program writes
each that is not `""` as one line and returns `code`.

```lsc
read = flags.read(program(), args.list())
if read is flags.Exit:
  if read.stdout != "": _ <= log.out(read.stdout)
  if read.stderr != "": _ <= log.err(read.stderr)
  return read.code
```

1. `-h` or `--help`: the help on standard output, code 0.
2. A refusal: its message, then the usage line, on standard error, code
   2 (`refusal(e)` gives this `Exit` for a `FlagError`).
3. A mistake in the declarations: its message on standard error, code 2.

`Parsed` adds three for what the flags can't check:

1. `.refuse(message) -> Exit`: the program's own refusal of what was
   given, such as a path that must be absolute, in the same shape:
   `message`, then the usage line of the command chosen, code 2.
2. `.missingCommand() -> Exit`: a program that needs a subcommand and
   was given none: its help on standard error, code 2.
3. `.usage() -> String`: the usage line of the command chosen.

The package stays pure: `Exit` is a value, and the program writes it,
so `lsc/flags` asks for no `log` grant. Its first user will be
a downstream project's alerts tool, with a typed struct per
subcommand; that move lands once a release carries `read`, since tools
build with the installed lsc.

## Reading values

Read a command's values with `flags.values`, into one struct, in one
checked call (since Nov 27 2026):

```lsc
import lsc/json

struct RunGiven:
  config: str
  dry: bool
  allow_finalize: bool

g = flags.values(read, json.codec<RunGiven>())
if g is flags.FlagError:
  if g.kind == "invalidValue":
    refused = flags.refusal(g)
    _ <= log.err(refused.stderr)
    return refused.code
  _ <= log.err("tool: internal: " + g.message)
  return 1
```

1. A field reads the flag or positional argument whose name, with `_`
   for `-`, is the field's: `allow_finalize` reads `--allow-finalize`.
   It reads from the chosen command's scope: its own flags and its
   parents', and its own arguments. A flag the struct has no field for
   is not read.
2. A field's type is its kind's: `bool` (boolFlag, modeFlag), `int`
   (intFlag), `str` (stringFlag, arg, optionalArg), `List<str>`
   (listFlag, restArgs). An unset flag gives its declared default. A
   `str | null` field gets that default too, not null.
3. The program's own mistakes are kind `"spec"`: a field the scope lacks
   (a renamed flag, or one only a sibling subcommand declares), a field
   of another kind, two names that read into one field, and a declared
   default that the field's type refuses. Give a spec error from `main`
   as an internal error, exit 1.
4. A value the user gave that a narrower field type or a `@check`
   refuses (an `int in 1..65535`, a format, a check) is kind
   `"invalidValue"`. It names the flag or argument and carries the
   command's usage line, as `parse`'s own refusals do. No message holds
   the value.
5. A field with a default keeps it when the scope lacks the flag. So
   give a field that must be declared no default.
6. `lsc check` checks each field without a default against the
   program's declarations, as it checks a getter's literal name:
   a field that no `boolFlag`,
   `intFlag` or other declaration in the program gives, or that one
   gives with another kind, is an error at the `values` call, and so is
   a field of a type `values` can't read. The check is program-wide: a
   field only a sibling subcommand declares passes it and fails at run
   time (item 3). `values` carries `@reads(fields_of: "codec", types:
   {...})` (docs/c0-catalog.md, "Annotations").

`values` is the way to read a command's values. The getters (`getBool`,
`getInt`, `getString`, `getList`, and the `opt` forms) stay; a planned sweep moves their `catch` callers to `values`. Their only `FlagError` is kind
`"spec"`, the program's own misread, so a program never `catch`es it
into a default: `read.getBool("fetch") catch false` makes a renamed flag
quietly read as false. A read through a getter passes the error up with
`!` to where `main` gives it as an internal error.

`lsc fix --flag-catch [--check] <source>...` moves a function's `catch`
sites onto one `values` call, as the sweep above does by hand. For each
`read.getX("n") catch d` (`getBool`, `getInt`, `getString`, `getList`, with
a literal `d`: `true`, `false`, an integer, a string or `[]`) it writes a
struct named for the function (`readFlags` makes `ReadFlagsGiven`) beside
it, one field for each flag read, in read order, defaulting to `d`, and one
binding before the statement of the body that holds the first site:

```lsc
// unreachable: every flag read here is declared as its field's kind
given = flags.values(read, json.codec<ReadFlagsGiven>()) catch ReadFlagsGiven()
```

Each site becomes `given.<field>`. This is the same value on every path:
the given value or the declared default where the command's scope declares
the flag as that kind, and `d` where it does not ("A field with a default
keeps it when the scope lacks the flag"). It holds only where no
declaration of the name has another kind, since a field of another kind in
scope is a spec error for `values` and for the getter alike, so the fix
proves it from every declaration in the program (`boolFlag`, `modeFlag`,
`intFlag`, `stringFlag`, `arg`, `optionalArg`, `listFlag`, `restArgs`). It
leaves a site, with a note naming why, where a declaration's name is not a
literal, no declaration gives the name, another gives it another kind (the
note names it), two names read into one field, the default is not a literal
(a constant is left), the name is no snake_case field name, the receiver
is not one plain parameter or local, the same flag is read with two
defaults in the function, or the getter is `optBool`, `optInt` or
`optString` (a `values` field gives the declared default for an unset flag,
never null). The program is checked again with the rewrite, and a function
that does not check as before is left. `--check` writes nothing and exits 3
only where it would rewrite; the last line counts `N rewritten, M left` (`N would be rewritten, M left` with `--check`).

`lsc check` refuses a getter read by a literal name that nothing in the
program declares, or that is declared with another kind: lsc/flags marks
its constructors `@declares` and its getters `@reads` (docs/c0-catalog.md,
"Annotations"). A test that wants the
run-time error passes the name through a function, not as a literal.

A test can take one declaration out of a real parse,
`flags.Parsed(...read, scope: read.scope.filter(f => f.name != "mail"))`,
and check that the read gives kind `"spec"`.
The nightly stdlib census reports the `catch`es left as `flag_catch`,
the sum of each repo's `flag-catch` lines (below), beside the older grep
count `silent_flag_reads` until the check is on in every repo.

A `catch` after a getter is an error of `lsc check`, `lsc build`
and the builds `lsc run` and `lsc test` make, in any file that is no test or fixture: ``error: flag-catch: main.lsc has 1 sites;
lsc-baselines.txt allows 0; `getBool("dry") catch ...` turns a misread of
this program's own flags into the fallback; ...``. There is no allow
comment. The getters are found by the checker, so a method of your own
named `getInt` is no site, and `flags.values(...) catch` is none either:
its error holds the user's own invalid value. Existing sites are counted
per file in the repo's `lsc-baselines.txt`, as hand-json's are
(docs/reference.md, "Don't build JSON by hand"): `flag-catch <path>
<count>`. Since only the type-check finds them, `lsc fix --write-baseline
flag-catch` (with `--initial` for the first lines), run from the folder
that holds `lsc-baselines.txt`, counts them itself: it checks each folder
of `.lsc` files as a library, with the switch on, and a folder of separate
programs file by file, then writes the lines. A file none of those checks
can count keeps its line, and the tool names it with the first error it
saw. Where counts are made already (under Bazel, each lsc action run with
`LSC_FLAG_CATCH=on` writes them; or `LSC_FLAG_CATCH=on lsc check
--site-counts <out> <program>`), `--counts <out>...` writes from those
instead. A file no counts file names keeps its line. A build that skips the
bodies nothing reaches (`lsc test`, `lsc run --dev`) writes no count for a
file that holds one; count such files with `lsc check` or a full build.
`LSC_FLAG_CATCH=off` turns the check off for a run; it is on by default.

## --json

A program that declares `.jsonOutput()` on its root command takes
`--json`: the `boolFlag("json", ...)` flags it declares itself, on the
root or on subcommands, if it has any, else one `read` adds to the root;
`read` decides from the whole program, so `.jsonOutput()` may come
anywhere in the chain. Only `read` adds it: `parse` and `.help()` take
the program as declared. Each
must be a bool with no short name, since `read` finds `--json` by its
long name before the parse; `read` refuses another as a declaration
mistake. `read` gives one shape for it (`lib/flags/describe.lsc`):

1. `--help --json`: a `CommandDoc` as JSON on standard output, code 0:
   `name`, `path`, `summary`, `usage`, `flags` (each `name`, `short`,
   `kind`, `help`, `value`, `default`, `required`, `mode`, `negatable`,
   `repeatable`,
   `choices`, `min`, `max`; its own, then its parents'), `args` (`name`,
   `kind`, `help`, `default`) and `commands`, each subcommand in full.
   An agent reads the whole tree in one call.
2. A refusal with `--json`: an RFC 9457 problem as JSON on standard
   output, code 2: `type` (`urn:lsc:flags:<kind>`), `title` (the kind in
   words), `detail` (the text form's message), and the parse's `kind`,
   `at` and `usage`. `Parsed.refuse` gives kind `refused`, and
   `Parsed.missingCommand` kind `missingCommand`, in the same shape.
3. `Parsed.json` is true: the program prints its result as one JSON
   document.

So with `--json`, standard output carries exactly one JSON document:
the result when the code is 0, a problem when it is not. `--json` counts
only before `--`, as every flag does; without `--json` every form is the
text one.

## Parsing rules

`parse` reads the arguments left to right (`lib/flags/parse.lsc`):

1. A word that does not begin with `-`, and `-` alone, is positional. So
   is a negative number such as `-5` or `-1.5`, or `-` and any count of
   digits, unless a flag in scope has a digit for its short name. So
   `--n -9223372036854775809` is refused as an int out of range, not as
   an unknown flag `-9`. Flags and positionals may come in any order, as
   GNU `getopt_long` permutes them.
2. `--` ends the flags: every argument after it is positional.
3. `--name=value` or `--name value`. The separate value may not begin
   with `-` (but for `-` itself and a negative number), so
   `--out --verbose` is refused rather than read as `out="--verbose"`;
   `--out=--verbose` gives that value.
4. `-abc` is `-a -b -c`. The first letter that takes a value takes the
   rest of the word (`-j4`, and `-j=4`, whose `=` goes) or else the next
   argument.
5. `--no-name` sets a bool to false, for a bool that defaults to true or
   declares `.negatable(true)`; for any other it is refused, naming the
   flag. A bool takes no value: `--verbose=yes` and `-v=yes` are refused.
6. A flag other than a list flag may be given once. A second `--jobs` is
   refused, not taken as the last one wins: two values for one setting
   is more likely a mistake in a script than a wish. This also refuses a
   wrapper's override: with `alias t='t --color'`, `t --no-color` is
   refused as repeated, where Go, argparse and Node's `parseArgs` let the
   last win. A per-flag opt-in, or last-wins for bools, is an open
   question for the maintainers.
7. A subcommand is chosen by a word while no positional has come before
   it. Its flags join its parents', so `clip -v run` and `clip run -v`
   both read `-v` (every flag is persistent, cobra's term). A word that
   names no subcommand is refused when the command takes no positionals.
   Not choosing one is not an error: `command` is `""`. A command that
   takes both shows `(<command> | <file>)` in its usage line, and
   `tool file sub` is refused, naming `tool sub`.
8. `-h` and `--help` give `Help` for the command chosen so far, unless a
   flag in scope takes `-h`, which then only `--help` asks for. `h` asks
   for help alone or last in a group of short flags (`-vh`); a word such
   as `-hello` or `-hv` is refused as an unknown flag, by the word given.
9. Abbreviations are not taken: `--verb` for `--verbose` is refused with
   `did you mean`. An abbreviation that works today breaks when a second
   flag shares its start.
10. After the last argument: positionals fill the declared arguments, an
    `arg` left over or a word past them is refused, and so is a
    `.required()` flag not given.

Before reading, `parse` checks the declarations (kind `"spec"`): names of
letters, digits, `-` and `_` beginning with a letter or digit; no flag,
argument or command twice; a flag's short name one ASCII letter or digit
and not another's; no `--help`, or `--no-x` beside a bool `--x` that takes `--no-x`; no
`.negatable(false)` on a bool that defaults to true, nor
`.negatable(true)` on a mode; no
`arg` after an `optionalArg`, and `restArgs` last; `.min` not above
`.max`; an int default within its `.min` and `.max`; a `.choices` default
among the choices, and `.choices` not empty; a `.required()` flag's
default `0` or `""`, since it is never read (it need not be within the
bounds or choices then). A getter given a name the chosen command does
not declare, or the getter of another kind, is kind `"spec"` too.

## Older word rules

By default `parse` refuses a separate value that begins with `-` and a
single-dash word no flag takes. A program whose command line has always
read them otherwise declares that, and only that program is changed. Both
are off unless declared, and change nothing in the help text or in
`--json` descriptions.

1. `.takesDashValue()` on a `stringFlag` or `listFlag` (any other kind is
   refused as kind `"spec"`): the next word is the flag's value whatever
   it looks like, `-x`, `-`, `--other` or `--`. So `--out -x` gives
   `out="-x"` where it was refused as a missing value. It reads a separate
   word only: `--out=-x` is as before, and a flag last in the arguments
   still lacks its value.
2. `.plainDashWords()` on a command, which reaches its subcommands: a
   single-dash word whose first letter no flag in scope has for its short
   name is positional, as `-x`, `-hello` or `-=y` (where it was refused
   as an unknown flag), and may be a flag's separate value or fill an
   argument, as any word; it never names a subcommand, whose name begins
   with a letter or digit. A declared short flag still wins: `-v -x`
   reads `-v` and the word `-x`, `-vx` reads `-v` and then refuses `x`.
   `-h` is still help, `--` still ends the flags, and a `--long` word is
   unchanged (an unknown one is refused). Called on a subcommand it holds
   for that subcommand's words, not its parent's.
3. A program with `.jsonOutput()` may not use `.takesDashValue()` (kind
   "spec"): `read` finds `--json` by a scan of the words, which would read
   a value `--json` or `--` as a flag.

`--name=value` read as a plain word is not offered.

## Help text

`--help` gives, for `clip run` in reference.md's example:

```text
Run a prompt.

usage: clip run [<flag>...] [<prompt>...]

arguments:
  <prompt>...  the prompt

flags:
  -h, --help           show this help
      --max-steps <n>  the most steps (default: 10; at least 1)
  -t, --tag <text>     a label; may repeat (repeatable)
  -v, --verbose        say more
      --root <dir>     the state folder (default: .clip)
```

1. The summary, then the usage line: the path, `[<flag>...]`, each
   required flag as `--name=<value>`, `<command>` when there are
   subcommands, then the positionals as `<a>`, `[<a>]` and `[<a>...]`.
   A command with both reads one or the other, and shows
   `(<command> | <a> [<b>])`.
2. Sections `arguments:`, `commands:` and `flags:`, lowercase as lsc's
   own help writes them. The flags list `--help`, then the command's own
   flags, then those of its parents.
3. A value shows as `<n>` for an int, `<text>` otherwise, or its
   `.valueName`. A bool that takes `--no-name` (one whose default is true,
   or that declares `.negatable(true)`) shows as `--[no-]name`.
4. In parentheses after the help: `required`, `a mode`, a default that is not
   zero, empty or false (none for a required flag), `repeatable`, the
   bounds, and `one of: ...`.
5. The second column lines up at the widest first column up to 30 code
   points; a wider entry puts its help on the next line. Lines are not
   wrapped.
6. A command with subcommands ends with ``Run `clip <command> --help` for
   a command's flags.`` There is no newline at the end, since
   `log.out` writes one.

## Errors

Each refusal names the argument and says what to write instead. For the
`test`, `clip` and `guide` commands of lib/flags/tests/main.lsc, and a `tool` that
takes only `--verbose`:

| Wrote | Message |
| --- | --- |
| `--jobz=3` | `` unknown flag `--jobz`: did you mean `--jobs`? `` |
| `-jobs=4` | `` `-jobs=4` has one `-`: write `--jobs=4`, with two `` |
| `--v` | `` unknown flag `--v`: did you mean `-v`? `` |
| `--h` | `` unknown flag `--h`: did you mean `--help`? `` |
| `-V` | `` unknown flag `-V`: did you mean `-v`? `` |
| `-v=1` | `` `-v` takes no value: write `-v`, or leave it out `` |
| `-v-` | `` `-v-` has `-` where a flag letter goes: `test --help` lists the flags `` |
| `clip --limit=3` | `` `--limit` is a flag of `clip history`, not of `clip`: give it after `history` `` |
| `guide --block` (`--block` of `split` and `adopt`) | `` `--block` is a flag of `guide split` and `guide adopt`, not of `guide`: give it after `split` or `adopt` `` |
| `clip rnu` | `` unknown command `rnu`: did you mean `clip run`? `` |
| `--jobs` | `` `--jobs` needs a value: write `--jobs=<n>` `` |
| `--out --list` (a `stringFlag` `out`) | `` `--out` needs a value, and `--list` is not one: write `--out=<text>`, which also takes a value that begins with `-` `` |
| `--jobs=four` | `` `--jobs` takes an int, not `four`: write decimal digits, as in `--jobs=1` `` |
| `--jobs=0` | `` `--jobs` must be at least 1, not 0: write `--jobs=1` or more `` |
| `--order=nwe` | `` `--order` takes `new` or `old`, not `nwe`: did you mean `--order=new`? `` |
| `--list --list` | `` `--list` is given more than once: give it once `` |
| `--status --install` (two `modeFlag`s of `fleet`) | `` `--status` and `--install` are modes of `fleet`: give one `` |
| `--no-status` (a `modeFlag`) | `` `--no-status` is not a flag: `--status` is a mode: give it or leave it out `` |
| `--no-verbose` | `` `--no-verbose` is not a flag: `--verbose` has no `--no-` form: give it or leave it out `` |
| `--verbose=yes` | `` `--verbose` takes no value: write `--verbose`, or leave it out `` |
| `tool --verbose true` | `` unexpected argument `true`: `tool` takes no arguments; `--verbose` takes no value: write `--verbose` alone, or leave it out `` |
| `a b` | `` unexpected argument `b`: `test` takes one argument, <selector> `` |
| `clip -- run` | `` unexpected argument `run`: `clip` takes no arguments; `run` names a command, which comes before any argument and before `--`: write `clip run` `` |

Did-you-mean (`lib/flags/suggest.lsc`) takes the declared name the
fewest edits away (insert, delete, change, or swap two neighbours,
ignoring ASCII case), at most a third of the longer name's length and at
least 1, and fewer than that length, so that the two share a letter;
the first declared wins a tie. Else it takes the one name the word
begins, for a word of 2 or more bytes. Words over 64 bytes get none. A
long flag of one letter, `--o`, names the short flag `-o` first, and
`--h` names `--help`, before any long name; `--=x`, with no name, gets
no guess. The same rule picks a `.choices` value and a command.

## Misuse

Each likely misuse in a program has an error that names the fix
(`tests/l8_flags.rs`, `tests/help/`):

1. A name from another library: `flags.Bool`, `Int`, `String`,
   `parseArgs`, `parse_args`, `Parse`, `NewFlagSet`, `ArgumentParser` and
   the like give `` help: `lsc/flags` names it `boolFlag`: write `flags.boolFlag` ``
   (src/modules.rs, `ITEM_GUESSES`).
2. A flag reader on `args`: `args.flag(...)`, `args.parse()`,
   `args.option(...)`, `args.has(...)` and the like add
   `` help: `args` has `args.list`, `args.executable`, `args.executableIdentity`, `args.script`; for flags such as `--verbose`, `import lsc/flags` and parse `args.list()` with it (`lsc doc flags`) ``
   (src/check/capabilities.rs, `args_help`).
3. A constructor or method with too few or too many arguments, as
   Python's `add_argument("--v", help=...)` habit gives:
   `` help: write `flags.boolFlag(name, default, help)`: its arguments in this order ``,
   or ``write `.flag(f)` `` for a method. Every function a program or
   package declares gets this help, with `mut name` for a `mut`
   parameter (src/check.rs, `arity_help`).
4. A getter on what `parse` gives before `Help` is tested away:
   `` unknown method `getBool` for `lsc/flags.Help | lsc/flags.Parsed` ``
   adds `` help: only `flags.Parsed` has `getBool`, and the value may be `flags.Help`: test it first, as in `if read is flags.Help: return ...` `` (the receiver's name, or `v` when the receiver is not a name the source wrote).
   Any union of structs where only some have the method gets this help.
   An unknown method on an `lsc/flags` type names the `lsc doc flags` topic
   (src/doc.rs and compiler/lsc2/doc_topics.lsc). The topic is matched by
   type name, so a program's own module named `flags` with a type named
   `Command`, `Flag`, `Arg`, `Parsed` or `Help` gets it too, as a module
   named `json` with a `Doc` gets `lsc doc json`.
5. A local named `flags` beside `import lsc/flags` gets the alias help
   of docs/l8-path.md's item 1: `import lsc/flags as flagsModule`.
6. A mistake in the declarations, or a getter given an undeclared name
   or the wrong kind, is a `FlagError` of kind `"spec"` from `parse` or
   the getter, with `did you mean` where a declared name is near:
   `` `getInt("timeout_ms")`: `clip run` has no flag or argument `timeout_ms`: did you mean `timeout-ms`? ``
   and `` `getString("jobs")`: `jobs` of `tool` is read with `getInt("jobs")` ``.
   A program that propagates it with `!` exits with that message.

## Differences from other libraries

| Behaviour | GNU `getopt_long` | Go `flag` | Node `util.parseArgs` | argparse | clap 4 | `lsc/flags` |
| --- | --- | --- | --- | --- | --- | --- |
| `-abc` clusters | yes | no | yes | yes | yes | yes |
| `-verbose` for `--verbose` | no | yes | no | no | no | refused, naming `--verbose` |
| Flags after positionals | yes (permutes) | no (stops) | yes | yes | yes | yes |
| `--verb` for `--verbose` | yes, if unique | no | no | yes, if unique | no | refused, with did you mean |
| A flag given twice | the program decides | last wins | last wins | last wins | refused | refused, but list flags |
| `--no-x` | the program declares it | no (`-x=false`) | with `allowNegative` | `BooleanOptionalAction` | no | for a bool that defaults to true, or declares `.negatable(true)` |
| Int values | the program parses | yes | no | `type=int` | `value_parser` | yes, with bounds |
| Help text | none | `-h`, `-help` | none | `-h`, `--help` | `-h`, `--help` | `-h`, `--help`, as a value |
| On an error | prints, returns `?` | prints, exits 2 | throws | prints, exits 2 | prints, exits 2 | returns `FlagError` |

## Tests

`tests/l8_flags.rs`, natively and on node, plain and under
`tests/golden_node.rs`'s poisoned prelude; node's output must be
native's byte for byte.

1. `lib/flags/tests/main.lsc` (run as a workspace by the first test):
   140 table cases of long and short flags, did-you-mean (one-letter
   names and case too), positionals and negative numbers, subcommands, a
   command that takes both a subcommand and an argument, list and int
   flags; 4,000 values of one list flag, in order; 30 declaration
   mistakes, a required flag that is not one, and 8 misread getters,
   each message in full; three whole help texts, parts of four more, and
   two usage lines; and every list of three of 18 awkward words,
   repeats allowed (5,832), through `clip`'s declarations: 181 parse,
   415 give help and 5,236 are refused, and none crashes.
2. The reproduction: `tests/l8_flags/handrolled.lsc` is a downstream project's
   `tools/test.lsc` argument loop as written, and
   `tests/l8_flags/test_tool.lsc` the same command line with lsc/flags.
   Both are built natively and for node. For 9 accepted command lines
   they print the same values; for 13 refused ones both exit 2. The
   differences are by design and tested: lsc/flags also takes
   `--jobs 4`, `-j4 -v`, `-vj 8`, `--jobs=007`,
   `-- -odd-selector` and `-`, and refuses `--list --list`.
3. The reproduction's refusals and its help text, in full.
4. A script with no manifest imports lsc/flags and runs, natively and on
   node.
5. Scale: 100,000 `-t x`, 100,000 `--tag=vN` and 100,000 positionals,
   each built in the program, parse within 20 s natively and on node,
   or the run is killed. When each list value copied the list so far,
   the same program with 50,000 of each took 9 s natively and 188 s on
   node on the Mac; the linear parse takes well under a second.
6. The misuse errors of items 1, 2 and 5 above; `tests/help/` holds
   those of items 2, 3 and 4 with a fix that runs; reference.md's example
   holds item 4's error; `tests/lsc_doc.rs` the topic.

Each test was seen to fail with the implementation broken: without
`-j=4`'s `=` removed, without the swap in the edit distance, with
repeats allowed, with a list flag's values copied on each append (the
scale test), with a subcommand chosen after a positional, without
case folding or the shared-letter rule in did-you-mean, without short
names first for a one-letter long flag, without the `-v=1` message,
without all-digit negative numbers, without the int default check, and
with the old usage line.

## Not offered

1. Count flags (`-vvv`), flags from environment variables, a `--version`
   flag, int positionals, mutually exclusive groups, and wrapping help
   text to the terminal's width.
2. A getter with a fallback (`getIntOr`): the default is declared on the
   flag.
3. Accepting an abbreviation (rule 9).
