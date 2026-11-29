---
kind: break
fix: none
pr: 26567
---

# lsc/svc's `plistOf` is gone: call `launchdPlist`, which checks the Spec

1. What changed. `svc.plistOf(spec) -> plist.Value` built a launchd
   plist from a Spec without checking it. It is no longer public.
   `svc.launchdPlist(spec) -> plist.Value | svc.SpecError` builds the
   same plist after the checks a Mac job needs. It refuses `credentials`
   and `time_zone`, which launchd can't express, plus everything
   `svc.check` refuses except a line break in an argument, which launchd
   holds. For any Spec it accepts, its value is exactly what `plistOf`
   gave. `launchdPlist` came in one change and took line breaks
   from a later one.
2. What they see. A program that still calls it gets the error for a
   name a module doesn't have, with a help line that names the call to
   write instead:

   ```
   error: module `lsc/svc` has no item `plistOf`: check the name, or import another module
   help: `lsc/svc` removed `plistOf`: call `svc.launchdPlist(spec)`, which checks the Spec and returns a `plist.Value` or a `SpecError`
   ```

   An import of the item itself, `import lsc/svc.{plistOf}`, gets the
   same error with this help:

   ```
   help: `lsc/svc` removed `plistOf`: import `launchdPlist` and call `launchdPlist(spec)`, which checks the Spec and returns a `plist.Value` or a `SpecError`
   ```
3. Who it hits. A search of main on Nov 26 2026 found:
   - LightScript: no caller outside lib/svc after this PR.
   - A downstream project: test-only callers in three watcher
     tools (test_planwatch.lsc, test_install.lsc, test_budget.lsc,
     test_run.lsc and test_credit.lsc).
     Its pin is lsc-6ce9fdeb, from before `launchdPlist`, so these break
     only when it bumps its pin. The release it moves to has
     `launchdPlist`.
   - Another: none. Its `plistOf` is certs/job's own function, not
     svc's.
   - Three more: none.
4. What to do. Replace `svc.plistOf(spec)` with
   `svc.launchdPlist(spec)`, and handle the `SpecError` the way the
   caller handles a failure. A test can fail on it. A writer can
   `plist.write` the value. A Spec that sets `credentials` or
   `time_zone` has no launchd form, so give the Mac job its own Spec
   without them.
