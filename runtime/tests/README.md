# runtime/tests

The runtime's own tests, which CI runs as `lsc test runtime/tests`.
`lsc test` builds the folder as one program, so two
tests here can't share a name, and the whole folder's tests run beside
each other: a test that needs a quiet worker runs itself again as a child
(`park_index.test.lsc`, `channel_fifo.test.lsc`).

## Checking a runtime change with a mutant

A test of a runtime change should fail on a mutant of the change. A
runtime mutant only takes effect in an lsc built after the edit:

- The `lsc` on a build host's `PATH`, and the one a build-host job
  gets, is the host store's build. It compiles programs with its own
  runtime, not the runtime/*.lsc of the tree you edited. So editing
  runtime/tasks.lsc and then running `lsc test runtime/tests` tests the
  unedited runtime.
- lsc2's stage 2 holds the runtime it was built with. A stage 2 built
  before the edit ignores the edit too.

So edit the runtime first. Then build stage 2 with a cargo test that runs
the `lsc` under test (tests/support/lsc_test_compiler.rs), such as `cargo
test --test share_plan`; a suite that runs only `lsc2()`
(tests/support/lsc2.rs) builds no stage 2. Then run the newest one built
after your edit:

```sh
# the newest stage 2 built after the edit to runtime/tasks.lsc (or the file you edited)
LSC=$(find target -path '*as-lsc*' -name lsc -newer runtime/tasks.lsc -printf '%T@ %p\n' | sort -n | tail -1 | cut -d' ' -f2-)
[ -n "$LSC" ] || echo "no stage 2 built after the edit: run the cargo test first"
"$LSC" test runtime/tests --name '<the test>'
```

The `lsc2-stage2-<hash>` directory's hash changes with the runtime, which
shows the mutant went in. Check also that the mutant is on the path the
test runs: a channel close wakes its waiter through `notifyLocked` and
`makeNext`, not `makeNextMoving`.
cargo's own suites (tests/*.rs) already build lsc2 from the tree, so they
test the edited runtime.
