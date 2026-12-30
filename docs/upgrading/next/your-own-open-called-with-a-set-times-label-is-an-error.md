---
kind: break
fix: none
pr: 39600
---

# Your own `open` called with `d.open`'s `setTimes:` or `createMode:` label is an error that names `DirHandle`'s `open`

1. What changed. Two forms of `DirHandle`'s `open` are told apart by
   their labels: `d.open(name, write: false, setTimes: true)`, which
   opens a file to set its times (docs/file-handle.md, "Times"), and
   `d.open(name, write: w, create: c, exclusive: e, createMode: m)`. lsc
   reads the form from the labels before it knows whose `open` the call
   reaches. So a call shaped like `x.open(a, b, setTimes: c)`, or
   `x.open(a, b, c, d, createMode: e)`, with any receiver but `fs`, is
   that form. When `x` is not a `DirHandle`, the call is an error. That
   covers your own type's `open`, an interface's, a module's and a
   `FileHandle`'s. The `setTimes:` shape is new: before `setTimes:` came
   in, such a call reached your `open`, with the labels read as its
   parameters' names. The `createMode:` shape has been this error since
   `d.open`'s `createMode:` came in (Nov 17, 2026), with no entry until
   this one.
2. What they see.

   ```
   main.lsc:9:10: error: unexpected argument label `setTimes`
       help: `setTimes:` is a label of a `DirHandle`'s `open`, and this `open` is `Store`'s: write its arguments as its own `open` takes them
   ```

   The same error and help name `createMode` for that label. A module's
   `open` gets the help "`util.open` takes its arguments in order, with no
   labels".
3. What to write. Call your `open` without those labels:
   `s.open("f", false, true)`. Or rename the parameter to `set_times`,
   as lsc's snake_case warning already asks (item 4), and label it by its
   new name: `s.open("f", write: false, set_times: true)`. Neither `lsc fix`
   nor `lsc migrate` writes either, because the call may have been meant
   for a `DirHandle`.
4. Only a call of those two shapes changes. A call of your `open` with
   other labels, or with none, is unchanged, and so is any other method's.
   Parameter names are snake_case, and lsc warns at a parameter named
   `setTimes` ("parameter names are snake_case: write `set_times`"). So
   an `open` whose parameters follow that, called as
   `s.open("f", write: false, set_times: true)`, is unchanged: the call
   reaches it as before.
   `tests/file_handle.rs`, `set_times_on_another_open_is_the_label_error`,
   holds the `setTimes:` error for an own type's, a `FileHandle`'s, an
   interface's and a module's `open`.
