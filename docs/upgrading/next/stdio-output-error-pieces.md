---
kind: new
fix: none
pr: 36285
---

# `stdio.output` and `stdio.error`: one stream's writes, as pieces of `stdio`

1. What changed. A function may list `stdio.output` or `stdio.error`
   in its capabilities, as `fs.read` is a piece of `fs`. `stdio.output`
   grants `stdio.output`'s writes and `stdio.error` grants
   `stdio.error`'s: the stream only as the receiver of `write`,
   `writer()` or `writeSecret`. A Stream reads too, so binding it,
   passing it or calling `read` or `reader()` on it needs `stdio` whole,
   as do `stdio.input`, `stdio.prompt` and `stdio.readSecret`. `stdio`
   holds both pieces, so every program that compiled still does.
2. What they see. Nothing, for code that compiled before. New code may
   write:

   ```
   fn report[stdio.output](line: str) -> null | IoError:
     await stdio.output.write(f'${line}\n'.bytes())!
     null
   ```

3. Who it hits. No one: a function that holds `stdio` keeps every
   right it had, and its callers pass the piece as they pass `stdio`.
4. What to do. Nothing. Code that writes output it must not lose, with
   its `IoError`, can hold `stdio.output` alone in place of `stdio`,
   writing `stdio.output.write(b)` or a Writer from
   `stdio.output.writer()`. A function that hands the stream on keeps
   `stdio`.
