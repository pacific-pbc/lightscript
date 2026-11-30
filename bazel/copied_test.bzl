"""A test that runs another test binary from a real copy of its runfiles.

Bazel lays a test's runfiles out as symbolic links into the output base.
lsc refuses a package file that is a link ("lsc reads only a package's own
files"), so a test that runs `lsc check` or `lsc test` on a folder of the
checkout can't run in place. This rule's script copies the runfiles root,
following the links, into the test's own scratch folder ($TEST_TMPDIR) and
runs the binary there, from the copy's root: what the binary reads as "."
(the Rust test rules' `MOVED_ENV`) is then a plain tree of the
declared files and nothing else. The copy is the test's, made fresh each
run and removed with $TEST_TMPDIR.

Two things a cached result must not hang on, which the script settles
before the binary starts (`_prelude`). The prelude sets the wrapper's
compiler search path and checks the configured host-tool names and paths.

1. The compiler. The wrapper puts the declared lsc2 first on PATH; nested
   LightScript calls must explicitly inherit PATH or receive the declared
   compiler's absolute path (LightScript's proc.output starts a child with
   an empty environment unless told to inherit, and a shell with no PATH
   finds the host's /usr/local/bin/lsc, which changes without changing
   the test's cache key). The eleven plugin test files that import
   the plugin tools' compiler-under-test helper (test_prebuilt, test_secretrun_shim,
   test_secretrun_call, test_secretrun_gcp_call, test_secretverdict,
   test_lscbugs, test_ctboard, test_secretrun_claude_oauth, test_healthlock,
   test_secretrun_baorestore, test_secretrun_macsudo) use an absolute $LSC,
   which the tools test suite supplies (its `MOVED_CASES` cases, the 8
   tool parts and the release bot's, run through copied_test, its
   other tests under nextest), and fall back
   to inherited PATH when $LSC is unset or empty (a run by hand).
2. The host tools. Some tests skip a check when a tool is missing
   (outside CI). A skip would be cached
   as a pass, so each tool in `tools` must be there (a name on PATH, or an absolute path that is
   executable) or the test fails before it starts, naming what is
   missing. The tools' versions are not inputs, as with cargo.

`copied_selfcheck_test` runs the same prelude and checks compiler lookup
and required host tools through Bash; it also checks compiler lookup
through a LightScript proc.output that inherits PATH. It checks the
`case` check: the lines a case runs with (`_case_lines`) fail an
absent or ignored case on a fake binary, pass one that ran and passed,
and keep a failing binary's exit status. It also runs four `copied_probe` targets, built by this
file's own rule implementation from a probe binary: one whose tool is
missing must exit 1 naming it without starting the binary, and one whose
tool is there must start it; a third, with a `case` its binary never reports, must
start it and then fail; a fourth, with a declared input that matched no
file (`missing`), must exit 1 naming it without starting the binary. And
it holds each moved and case wrapper's
`tools` and the expected list (rust_tests.bzl passes MOVED_TOOLS and
MOVED_CASE_TOOLS): when copied_selfcheck_test is selected for analysis,
it rejects a wrapper whose tools differ from the expected list.
"""

CopiedToolsInfo = provider(
    doc = "The host tools a copied_test checks before its binary starts.",
    fields = ["tools"],
)

def _prelude(lsc_path, tools):
    """The script lines after `cd` into the copy: PATH's lsc and the tool check."""
    return [
        "lsc_bazel_bin=\"$TEST_TMPDIR/lsc-bazel-bin\"",
        "mkdir -p \"$lsc_bazel_bin\"",
        "ln -sf \"$src/%s\" \"$lsc_bazel_bin/lsc\"" % lsc_path,
        "export PATH=\"$lsc_bazel_bin:$PATH\"",
        # The tests' scratch root: a moved binary is built with a
        # placeholder CARGO_TARGET_TMPDIR (rust_tests.bzl, MOVED_ENV) that
        # names no machine's path, and its tests that make scratch folders
        # read LSC_TEST_TARGET_TMPDIR first (tests/compiler_lsc2_home.rs's
        # `scratch` and the like). It is the test's own, under
        # $TEST_TMPDIR, and goes with it.
        "export LSC_TEST_TARGET_TMPDIR=\"$TEST_TMPDIR/target-tmp\"",
        "mkdir -p \"$LSC_TEST_TARGET_TMPDIR\"",
        # libtest runs as many tests at once as the host has CPUs unless
        # told otherwise, where nextest runs a lane's share; with several
        # Bazel test actions at once that starves timing tests (secret_scan's
        # mutant checks failed so on a build host, and never in 24 h of
        # nextest runs). The step admits a test action per half of the
        # fixed per-test reservation (bazelCpuFlags: LSC_CI_CPUS is
        # bazelCaseCpus, 16, and each action is budgeted 8 CPUs), so a moved
        # binary runs LSC_CI_CPUS / 2 tests at once, unless the run sets
        # RUST_TEST_THREADS.
        "case \"${LSC_CI_CPUS:-}\" in ''|*[!0-9]*) ;; *) if [ -z \"${RUST_TEST_THREADS:-}\" ]; then t=$((LSC_CI_CPUS / 2)); [ \"$t\" -ge 1 ] || t=1; export RUST_TEST_THREADS=\"$t\"; fi ;; esac",
        "lsc_bazel_require() {",
        "  local miss= t",
        "  for t in \"$@\"; do",
        "    case \"$t\" in",
        "      /*) [ -x \"$t\" ] || miss=\"$miss $t\" ;;",
        "      *) command -v \"$t\" >/dev/null 2>&1 || miss=\"$miss $t\" ;;",
        "    esac",
        "  done",
        "  if [ -n \"$miss\" ]; then",
        "    echo \"copied_test: host tools this test needs are missing:$miss (a skip would be cached as a pass)\" >&2",
        "    return 1",
        "  fi",
        "}",
        "lsc_bazel_require %s || exit 1" % " ".join(["'%s'" % t for t in tools]),
    ]

def _case_check_fn():
    """`lsc_bazel_case_ran <case> <file>`: fails unless libtest's output in <file> shows the case ran and passed."""
    return [
        "lsc_bazel_case_ran() {",
        "  if ! grep -qxF \"test $1 ... ok\" \"$2\"; then",
        "    echo \"copied_test: case $1 did not run and pass (no 'test $1 ... ok' line: an absent, renamed or ignored test would cache a pass)\" >&2",
        "    return 1",
        "  fi",
        "}",
    ]

def _case_lines(binary_path, case):
    """The script lines that run one libtest case of `binary_path` and keep its result only when it ran and passed.

    libtest's --exact exits 0 when the name matches nothing, and an ignored
    match runs nothing: either would cache a pass. The case must report
    `test <case> ... ok`; a failing binary's own exit status is kept.
    """
    return _case_check_fn() + [
        "lsc_bazel_case_out=\"$TEST_TMPDIR/lsc-bazel-case.out\"",
        "set +e",
        "./%s --exact '%s' \"$@\" 2>&1 | tee \"$lsc_bazel_case_out\"" % (binary_path, case),
        "lsc_bazel_rc=${PIPESTATUS[0]}",
        "set -e",
        "[ \"$lsc_bazel_rc\" = 0 ] || exit \"$lsc_bazel_rc\"",
        "lsc_bazel_case_ran '%s' \"$lsc_bazel_case_out\"" % case,
    ]

def _shard_lines(binary_path):
    """The script lines that, under Bazel's test sharding, run one shard's share of `binary_path`'s tests.

    With `shard_count` above 1, Bazel runs the target once per shard, each
    a cached action of its own, with TEST_TOTAL_SHARDS and
    TEST_SHARD_INDEX set. libtest knows nothing of them, so the script
    lists the binary's tests (`--list --format terse`), keeps every
    TEST_TOTAL_SHARDS-th one from TEST_SHARD_INDEX on, and runs those
    alone (`--exact`). It touches TEST_SHARD_STATUS_FILE, which tells
    Bazel the test shards. Each kept test must report `ok` or `ignored`
    (an ignored one may give its reason after a comma), so a test the list
    named and the run skipped fails the shard rather than caching a pass;
    a failing binary's own exit status is kept. A list that names no test
    fails every shard, a shard that gets none passes only when there are
    fewer tests than shards, and a test that prints `CHECKED NOTHING`
    (secret_scan's stall-bound test without its pipe) fails its shard,
    since a cached pass would hide the skip nextest shows. Unsharded, the
    lines do nothing.
    """
    return [
        "if [ \"${TEST_TOTAL_SHARDS:-1}\" -gt 1 ]; then",
        "  [ -z \"${TEST_SHARD_STATUS_FILE:-}\" ] || touch \"$TEST_SHARD_STATUS_FILE\"",
        "  lsc_bazel_list=\"$TEST_TMPDIR/lsc-bazel-list\"",
        "  ./%s --list --format terse > \"$lsc_bazel_list\"" % binary_path,
        "  lsc_bazel_all=$(sed -n 's/: test$//p' \"$lsc_bazel_list\" | wc -l)",
        "  if [ \"$lsc_bazel_all\" = 0 ]; then",
        "    echo \"copied_test: --list named no test (no '<name>: test' line), so no shard can show a test ran\" >&2",
        "    exit 1",
        "  fi",
        "  mapfile -t lsc_bazel_names < <(sed -n 's/: test$//p' \"$lsc_bazel_list\" | awk -v n=\"$TEST_TOTAL_SHARDS\" -v i=\"${TEST_SHARD_INDEX:-0}\" '(NR - 1) % n == i')",
        "  if [ \"${#lsc_bazel_names[@]}\" = 0 ]; then",
        "    if [ \"$lsc_bazel_all\" -lt \"$TEST_TOTAL_SHARDS\" ]; then",
        "      echo \"copied_test: shard ${TEST_SHARD_INDEX:-0} of $TEST_TOTAL_SHARDS holds no test ($lsc_bazel_all tests in all)\"",
        "      exit 0",
        "    fi",
        "    echo \"copied_test: shard ${TEST_SHARD_INDEX:-0} of $TEST_TOTAL_SHARDS got no test of $lsc_bazel_all\" >&2",
        "    exit 1",
        "  fi",
        "  lsc_bazel_out=\"$TEST_TMPDIR/lsc-bazel-shard.out\"",
        "  set +e",
        # --show-output prints each passing test's captured output too, so
        # a CHECKED NOTHING line from a test that passed is seen below.
        "  ./%s --exact --show-output \"${lsc_bazel_names[@]}\" \"$@\" 2>&1 | tee \"$lsc_bazel_out\"" % binary_path,
        "  lsc_bazel_rc=${PIPESTATUS[0]}",
        "  set -e",
        "  [ \"$lsc_bazel_rc\" = 0 ] || exit \"$lsc_bazel_rc\"",
        "  for lsc_bazel_name in \"${lsc_bazel_names[@]}\"; do",
        "    if ! grep -qE \"^test ${lsc_bazel_name} [.][.][.] (ok|ignored)(, .*)?\\$\" \"$lsc_bazel_out\"; then",
        "      echo \"copied_test: $lsc_bazel_name, listed for shard ${TEST_SHARD_INDEX:-0}, did not run (no 'test $lsc_bazel_name ... ok' or '... ignored' line)\" >&2",
        "      exit 1",
        "    fi",
        "  done",
        # A test that says it checked nothing (secret_scan's stall-bound
        # test, without a big enough pipe) would cache a pass that nextest
        # shows as a skip at the run's end (.config/nextest.toml), so it
        # fails the shard instead.
        "  if grep -q '^CHECKED NOTHING' \"$lsc_bazel_out\"; then",
        "    grep '^CHECKED NOTHING' \"$lsc_bazel_out\" >&2",
        "    echo \"copied_test: a test checked nothing; a cached pass would hide that, so the shard fails\" >&2",
        "    exit 1",
        "  fi",
        "  exit 0",
        "fi",
    ]

def _check_case(case):
    if not case or "'" in case or " " in case or "/" in case:
        fail("copied_test: case %r must be a plain test name" % case)

def _copy_lines():
    return [
        "#!/bin/bash",
        "set -eu",
        "src=\"$TEST_TMPDIR/lsc-bazel-src\"",
        "mkdir -p \"$src\"",
        # The test starts in its runfiles root (the main repository's).
        "cp -RL . \"$src\"/",
        "cd \"$src\"",
    ]

def _missing_lines(missing):
    """Lines that fail the test at once, naming each declared input path that matched no file.

    rust_tests.bzl globs a case's inputs with allow_empty (so shadow-time's
    overlay still loads older trees) and passes here each exact path, one
    with no wildcard, that matched nothing. Harm it prevents: a declared
    file that is renamed or removed drops out of the inputs silently, and
    the test then fails under Bazel only, on a read whose cause the log
    doesn't name (a reviewer's finding). When
    nothing is missing there are no lines, so the script, and every
    action key, stays as it was.
    """
    if not missing:
        return []
    for m in missing:
        if "'" in m:
            fail("copied_test: missing path %r must not hold a quote" % m)
    return [
        "echo 'copied_test: declared inputs that match no file in the checkout: %s (rename or remove them in MOVED_CASES, in the Rust test rules)' >&2" % " ".join(missing),
        "exit 1",
    ]

def _check_tools(tools):
    for t in tools:
        if not t or "'" in t or " " in t:
            fail("copied_test: tool %r must be a plain name or path" % t)

def _copied_test_impl(ctx):
    binary = ctx.executable.binary
    lsc = ctx.file.lsc
    _check_tools(ctx.attr.tools)
    case = ctx.attr.case
    if case:
        _check_case(case)
        run_lines = _case_lines(binary.short_path, case) + [""]
    else:
        run_lines = _shard_lines(binary.short_path) + ["exec ./%s \"$@\"" % binary.short_path, ""]
    script = ctx.actions.declare_file(ctx.label.name + ".copied.sh")
    ctx.actions.write(
        output = script,
        is_executable = True,
        content = "\n".join(
            _copy_lines() + _missing_lines(ctx.attr.missing) + _prelude(lsc.short_path, ctx.attr.tools) + run_lines,
        ),
    )
    runfiles = ctx.runfiles(files = [binary, lsc] + ctx.files.data).merge(
        ctx.attr.binary[DefaultInfo].default_runfiles,
    )
    # Indexed, not tested: a binary without the provider fails analysis
    # rather than losing CI, LSC_TEST_COMPILER and the rest silently.
    run_env = ctx.attr.binary[RunEnvironmentInfo]
    return [
        DefaultInfo(executable = script, runfiles = runfiles),
        RunEnvironmentInfo(
            environment = run_env.environment,
            inherited_environment = run_env.inherited_environment,
        ),
        CopiedToolsInfo(tools = ctx.attr.tools),
    ]

_COPIED_ATTRS = {
    "binary": attr.label(
        doc = "The test binary to run from the copy; its env and runfiles carry over.",
        executable = True,
        cfg = "target",
        mandatory = True,
    ),
    "lsc": attr.label(
        doc = "The declared lsc2 placed first on the wrapper's PATH.",
        allow_single_file = True,
        cfg = "target",
        mandatory = True,
    ),
    "tools": attr.string_list(
        doc = "Host tools the test needs (names on PATH, or absolute paths); missing ones fail it.",
    ),
    "data": attr.label_list(
        doc = "Checkout files this test reads beside the binary's own runfiles. Each case adds its checkout data here. Changing a file that is an input of only one case across its complete dependency graph leaves the other cases' actions unchanged.",
        allow_files = True,
    ),
    "case": attr.string(
        doc = "One libtest test of `binary` to run alone (`--exact`); the run fails unless it reports `test <case> ... ok`.",
    ),
    "missing": attr.string_list(
        doc = "Declared exact input paths that matched no file; any makes the test fail at once, naming them (`_missing_lines`).",
    ),
}

copied_test = rule(
    implementation = _copied_test_impl,
    test = True,
    attrs = _COPIED_ATTRS,
    doc = "Runs `binary` from a copy of its runfiles with no symbolic links (see the file's doc).",
)

# The same implementation as copied_test, as a plain executable (no test of
# its own): copied_selfcheck_test runs it to check the script copied_test writes.
copied_probe = rule(
    implementation = _copied_test_impl,
    executable = True,
    attrs = _COPIED_ATTRS,
    doc = "copied_test's script for a probe binary, run by copied_selfcheck_test.",
)

def _probe_binary_impl(ctx):
    script = ctx.actions.declare_file(ctx.label.name + ".probe.sh")
    ctx.actions.write(
        output = script,
        is_executable = True,
        content = "#!/bin/sh\ntouch \"$LSC_BAZEL_PROBE_MARK\"\n",
    )
    return [DefaultInfo(executable = script), RunEnvironmentInfo()]

copied_probe_binary = rule(
    implementation = _probe_binary_impl,
    executable = True,
    doc = "A binary that only touches $LSC_BAZEL_PROBE_MARK, to show it started.",
)

def _copied_selfcheck_test_impl(ctx):
    lsc = ctx.file.lsc
    # Each moved wrapper checks exactly the tools it is meant to.
    for target, want in ctx.attr.moved_tools.items():
        got = " ".join(target[CopiedToolsInfo].tools)
        if got != want:
            fail("copied_selfcheck_test: %s checks tools [%s], not [%s]" % (target.label, got, want))
    probe = ctx.executable.probe
    probe_ok = ctx.executable.probe_ok
    probe_case = ctx.executable.probe_case
    probe_input = ctx.executable.probe_input
    script = ctx.actions.declare_file(ctx.label.name + ".selfcheck.sh")
    ctx.actions.write(
        output = script,
        is_executable = True,
        content = "\n".join(
            [
                "#!/bin/bash",
                "set -eu",
                "root=\"$PWD\"",
                # An unrelated lsc first on PATH, as a host's would be.
                "fake=\"$TEST_TMPDIR/fake-host-bin\"",
                "mkdir -p \"$fake\"",
                "printf '#!/bin/sh\\necho fake host lsc\\n' > \"$fake/lsc\"",
                "chmod +x \"$fake/lsc\"",
                "export PATH=\"$fake:$PATH\"",
                "src=\"$TEST_TMPDIR/lsc-bazel-src\"",
                "mkdir -p \"$src\"",
                "cp -RL . \"$src\"/",
                "cd \"$src\"",
            ] + _prelude(lsc.short_path, ["sh"]) + [
                "bad() { echo \"copied_selfcheck_test: $*\" >&2; exit 1; }",
                # The scratch root: exported, made, and the test's own.
                "[ -n \"${LSC_TEST_TARGET_TMPDIR:-}\" ] && [ -d \"$LSC_TEST_TARGET_TMPDIR\" ] || bad 'the prelude did not make LSC_TEST_TARGET_TMPDIR'",
                "case \"$LSC_TEST_TARGET_TMPDIR\" in \"$TEST_TMPDIR\"/*) ;; *) bad \"LSC_TEST_TARGET_TMPDIR $LSC_TEST_TARGET_TMPDIR is not under TEST_TMPDIR\" ;; esac",
                # The tests at once: half of LSC_CI_CPUS, a value the run
                # set kept, and none without LSC_CI_CPUS.
                "threads() { ( unset RUST_TEST_THREADS LSC_CI_CPUS; [ -z \"$1\" ] || export LSC_CI_CPUS=\"$1\"; [ -z \"$2\" ] || export RUST_TEST_THREADS=\"$2\"",
            ] + _prelude(lsc.short_path, ["sh"]) + [
                "  echo \"${RUST_TEST_THREADS:-unset}\" ) 2>/dev/null; }",
                "[ \"$(threads 16 '')\" = 8 ] || bad \"LSC_CI_CPUS=16 gave RUST_TEST_THREADS $(threads 16 ''), not 8\"",
                "[ \"$(threads 1 '')\" = 1 ] || bad \"LSC_CI_CPUS=1 gave RUST_TEST_THREADS $(threads 1 ''), not 1\"",
                "[ \"$(threads 16 3)\" = 3 ] || bad \"a run's RUST_TEST_THREADS=3 became $(threads 16 3)\"",
                "[ \"$(threads '' '')\" = unset ] || bad \"no LSC_CI_CPUS gave RUST_TEST_THREADS $(threads '' '')\"",
                "[ \"$(threads x '')\" = unset ] || bad \"LSC_CI_CPUS=x gave RUST_TEST_THREADS $(threads x '')\"",
                "got=\"$(command -v lsc)\"",
                "[ \"$(readlink -f \"$got\")\" = \"$(readlink -f \"$src/%s\")\" ] || bad \"PATH's lsc is $got, not the declared lsc\"" % lsc.short_path,
                "v=\"$(/usr/bin/env lsc --version 2>&1)\" || bad \"env lsc --version failed: $v\"",
                "[ \"$v\" != 'fake host lsc' ] || bad 'env lsc ran the host lsc'",
                "if ( lsc_bazel_require lsc-bazel-no-such-tool ) 2>/dev/null; then bad 'a missing tool passed'; fi",
                "if ( lsc_bazel_require /lsc-bazel/no/such/tool ) 2>/dev/null; then bad 'a missing absolute tool passed'; fi",
                "( lsc_bazel_require sh /bin/sh ) || bad 'present tools failed'",
                # A basename on PATH does not stand for an absolute path.
                "mkdir -p \"$TEST_TMPDIR/name-only\" && printf '#!/bin/sh\\n' > \"$TEST_TMPDIR/name-only/lsc-bazel-flock\" && chmod +x \"$TEST_TMPDIR/name-only/lsc-bazel-flock\"",
                "if ( PATH=\"$TEST_TMPDIR/name-only:$PATH\"; lsc_bazel_require lsc-bazel-flock /lsc-bazel/absent/lsc-bazel-flock ) 2>/dev/null; then bad 'a name on PATH passed for a missing absolute path'; fi",
                # A LightScript child that inherits PATH finds the declared lsc.
                "printf '%s\\n' 'fn main[proc, env, log]() -> null | IoError:' '  o <= proc.output(\"/bin/sh\", args: [\"-c\", \"command -v lsc\"], inherit: [\"PATH\"], timeout_ms: 30_000)' '  r = o!' '  _ <= log.out(r.stdout.textLossy().trim())' '  null' > \"$TEST_TMPDIR/pathcheck.lsc\"",
                "viaLsc=\"$(lsc run \"$TEST_TMPDIR/pathcheck.lsc\" 2>\"$TEST_TMPDIR/pathcheck.err\")\" || bad \"lsc run of the PATH check failed: $(tail -5 \"$TEST_TMPDIR/pathcheck.err\")\"",
                "[ \"$(readlink -f \"$viaLsc\")\" = \"$(readlink -f \"$src/%s\")\" ] || bad \"a LightScript child that inherits PATH found lsc at $viaLsc, not the declared lsc\"" % lsc.short_path,
            ] + _case_check_fn() + [
                # A case must have run and passed: absent (libtest's --exact
                # exits 0 on no match) and ignored cases fail.
                "printf 'running 1 test\\ntest the_case ... ok\\n' > \"$TEST_TMPDIR/case-ok\"",
                "printf 'running 0 tests\\n\\ntest result: ok. 0 passed\\n' > \"$TEST_TMPDIR/case-absent\"",
                "printf 'running 1 test\\ntest the_case ... ignored\\n' > \"$TEST_TMPDIR/case-ignored\"",
                "( lsc_bazel_case_ran the_case \"$TEST_TMPDIR/case-ok\" ) || bad 'a case that ran and passed failed the check'",
                "if ( lsc_bazel_case_ran the_case \"$TEST_TMPDIR/case-absent\" ) 2>/dev/null; then bad 'an absent case passed'; fi",
                "if ( lsc_bazel_case_ran the_case \"$TEST_TMPDIR/case-ignored\" ) 2>/dev/null; then bad 'an ignored case passed'; fi",
                "if ( lsc_bazel_case_ran the_cas \"$TEST_TMPDIR/case-ok\" ) 2>/dev/null; then bad 'a prefix of the case passed'; fi",
                # The lines copied_test runs a case with (_case_lines), on a
                # fake binary that prints a chosen output and exits with a
                # chosen status.
                "printf '#!/bin/sh\ncat \"$LSC_BAZEL_FAKE_OUT\"\nexit \"$LSC_BAZEL_FAKE_RC\"\n' > lsc-bazel-fake-case && chmod +x lsc-bazel-fake-case",
                "printf 'running 0 tests\n\ntest result: ok. 0 passed\n' > \"$TEST_TMPDIR/fake-absent.txt\"",
                "printf 'running 1 test\ntest the_case ... ignored\n' > \"$TEST_TMPDIR/fake-ignored.txt\"",
                "printf 'running 1 test\ntest the_case ... ok\n' > \"$TEST_TMPDIR/fake-ok.txt\"",
                "printf 'running 1 test\ntest the_case ... FAILED\n' > \"$TEST_TMPDIR/fake-failed.txt\"",
                "run_case() {",
                "  (",
                "  export LSC_BAZEL_FAKE_OUT=\"$TEST_TMPDIR/fake-$1.txt\" LSC_BAZEL_FAKE_RC=\"$2\"",
            ] + _case_lines("lsc-bazel-fake-case", "the_case") + [
                "  ) >/dev/null 2>\"$TEST_TMPDIR/fake-$1.err\"",
                "}",
                "set +e",
                "run_case absent 0; rc_absent=$?",
                "run_case ignored 0; rc_ignored=$?",
                "run_case ok 0; rc_ok=$?",
                "run_case failed 101; rc_failed=$?",
                "set -e",
                "[ \"$rc_absent\" = 1 ] || bad \"copied_test's case lines passed an absent case (exit $rc_absent)\"",
                "grep -q 'did not run and pass' \"$TEST_TMPDIR/fake-absent.err\" || bad \"copied_test's case lines did not say the absent case did not run\"",
                "[ \"$rc_ignored\" = 1 ] || bad \"copied_test's case lines passed an ignored case (exit $rc_ignored)\"",
                "[ \"$rc_ok\" = 0 ] || bad \"copied_test's case lines failed a case that ran and passed (exit $rc_ok)\"",
                "[ \"$rc_failed\" = 101 ] || bad \"copied_test's case lines turned a failing binary's exit 101 into $rc_failed\"",
                # The shard lines copied_test runs a sharded binary with
                # (_shard_lines), on a fake libtest binary: `--list` names
                # five tests, `--exact` reports each name it gets (`ok`, or
                # `ignored` with a reason for t_ign), but drops t_drop when
                # LSC_BAZEL_FAKE_DROP is set, and exits LSC_BAZEL_FAKE_RC.
                "printf '%s\\n' '#!/bin/bash' 'if [ \"$1\" = --list ]; then [ -n \"${LSC_BAZEL_FAKE_EMPTY:-}\" ] || printf \"%s: test\\n\" t_a t_b t_ign t_c t_drop; exit 0; fi' 'case \" $* \" in *\" --show-output \"*) [ -z \"${LSC_BAZEL_FAKE_NOTHING:-}\" ] || echo \"CHECKED NOTHING: t_b got no pipe\" ;; esac' 'shift' 'for n in \"$@\"; do [ \"$n\" != --show-output ] || continue; case \"$n\" in t_ign) echo \"test $n ... ignored, a benchmark\" ;; t_drop) [ -n \"${LSC_BAZEL_FAKE_DROP:-}\" ] || echo \"test $n ... ok\" ;; *) echo \"test $n ... ok\" ;; esac; echo \"$n\" >> \"$TEST_TMPDIR/shard-ran\"; done' 'exit \"${LSC_BAZEL_FAKE_RC:-0}\"' > lsc-bazel-fake-shard && chmod +x lsc-bazel-fake-shard",
                "run_shard() {",
                "  (",
                "  export TEST_TOTAL_SHARDS=\"$1\" TEST_SHARD_INDEX=\"$2\" TEST_SHARD_STATUS_FILE=\"$TEST_TMPDIR/shard-status\"",
                # The shard lines pass the script's own arguments on; the
                # wrapper has none.
                "  set --",
            ] + _shard_lines("lsc-bazel-fake-shard") + [
                "  echo unsharded-ran",
                "  ) >\"$TEST_TMPDIR/shard.out\" 2>\"$TEST_TMPDIR/shard.err\"",
                "}",
                "set +e",
                "rm -f \"$TEST_TMPDIR/shard-ran\"",
                "run_shard 2 0; rc_s0=$?",
                "run_shard 2 1; rc_s1=$?",
                "sort \"$TEST_TMPDIR/shard-ran\" > \"$TEST_TMPDIR/shard-ran.sorted\"",
                "run_shard 9 7; rc_empty=$?",
                "LSC_BAZEL_FAKE_DROP=1 run_shard 1 0; rc_one=$?; one_out=$(cat \"$TEST_TMPDIR/shard.out\")",
                "LSC_BAZEL_FAKE_DROP=1 run_shard 2 0; rc_drop=$?",
                "LSC_BAZEL_FAKE_RC=101 run_shard 2 1; rc_fail=$?",
                "run_shard 1 0; rc_unsharded=$?",
                "LSC_BAZEL_FAKE_EMPTY=1 run_shard 2 0; rc_nolist=$?",
                "LSC_BAZEL_FAKE_NOTHING=1 run_shard 2 1; rc_nothing=$?",
                "set -e",
                "[ \"$rc_s0\" = 0 ] && [ \"$rc_s1\" = 0 ] || bad \"the two shards exited $rc_s0 and $rc_s1, not 0\"",
                "[ \"$(tr '\\n' ' ' < \"$TEST_TMPDIR/shard-ran.sorted\")\" = 't_a t_b t_c t_drop t_ign ' ] || bad \"the shards together ran $(tr '\\n' ' ' < \"$TEST_TMPDIR/shard-ran.sorted\"), not each test once\"",
                "[ -e \"$TEST_TMPDIR/shard-status\" ] || bad 'a shard did not touch TEST_SHARD_STATUS_FILE'",
                "[ \"$rc_empty\" = 0 ] || bad \"a shard with no test exited $rc_empty, not 0\"",
                "[ \"$rc_one\" = 0 ] && [ \"$one_out\" = unsharded-ran ] || bad \"one shard did not fall through to the plain run (exit $rc_one: $one_out)\"",
                "[ \"$rc_drop\" = 1 ] || bad \"a shard whose run dropped a listed test exited $rc_drop, not 1\"",
                "[ \"$rc_fail\" = 101 ] || bad \"a shard turned the binary's exit 101 into $rc_fail\"",
                "[ \"$rc_unsharded\" = 0 ] || bad \"the unsharded fall-through exited $rc_unsharded\"",
                "[ \"$rc_nolist\" = 1 ] || bad \"a binary whose --list named no test passed its shard (exit $rc_nolist)\"",
                "[ \"$rc_nothing\" = 1 ] || bad \"a shard whose test said CHECKED NOTHING exited $rc_nothing, not 1\"",
                # The prelude's own enforcing line, as copied_test runs it.
                "set +e",
                "(",
            ] + _prelude(lsc.short_path, ["lsc-bazel-no-such-tool"]) + [
                # Where copied_test starts the test binary.
                "touch \"$TEST_TMPDIR/binary-started\"",
                ") 2>\"$TEST_TMPDIR/require.err\" >/dev/null",
                "rc=$?",
                "set -e",
                "[ \"$rc\" = 1 ] || bad \"the prelude with a missing tool exited $rc, not 1\"",
                "[ ! -e \"$TEST_TMPDIR/binary-started\" ] || bad 'the binary started after a missing tool'",
                "grep -q lsc-bazel-no-such-tool \"$TEST_TMPDIR/require.err\" || bad 'the prelude did not name the missing tool'",
                # copied_test's own script, with its tools: a missing one
                # stops the probe binary, a present one lets it start.
                "run_probe() {",
                "  mkdir -p \"$TEST_TMPDIR/$1\"",
                # The mark is named before TEST_TMPDIR changes for the probe.
                "  local mark=\"$TEST_TMPDIR/$1.started\" tmp=\"$TEST_TMPDIR/$1\"",
                "  ( cd \"$root\" && TEST_TMPDIR=\"$tmp\" LSC_BAZEL_PROBE_MARK=\"$mark\" ./$2 ) >/dev/null 2>\"$TEST_TMPDIR/$1.err\"",
                "}",
                "set +e",
                "run_probe probe %s" % probe.short_path,
                "rc=$?",
                "run_probe probe_ok %s" % probe_ok.short_path,
                "rc_ok=$?",
                "run_probe probe_case %s" % probe_case.short_path,
                "rc_case=$?",
                "run_probe probe_input %s" % probe_input.short_path,
                "rc_input=$?",
                "set -e",
                "[ \"$rc\" = 1 ] || bad \"copied_test's script with a missing tool exited $rc, not 1\"",
                "[ ! -e \"$TEST_TMPDIR/probe.started\" ] || bad \"copied_test's script started its binary after a missing tool\"",
                "grep -q lsc-bazel-no-such-tool \"$TEST_TMPDIR/probe.err\" || bad \"copied_test's script did not name the missing tool\"",
                "[ \"$rc_ok\" = 0 ] || bad \"copied_test's script with its tools present exited $rc_ok: $(tail -5 \"$TEST_TMPDIR/probe_ok.err\")\"",
                "[ -e \"$TEST_TMPDIR/probe_ok.started\" ] || bad \"copied_test's script with its tools present did not start its binary\"",
                # copied_test's script with a `case` whose binary prints no
                # `test <case> ... ok` line (the probe prints nothing, exit 0).
                "[ \"$rc_case\" = 1 ] || bad \"copied_test's script with a case that did not run exited $rc_case, not 1\"",
                "[ -e \"$TEST_TMPDIR/probe_case.started\" ] || bad \"copied_test's script with a case did not start its binary\"",
                "grep -q 'did not run and pass' \"$TEST_TMPDIR/probe_case.err\" || bad \"copied_test's script did not say its case did not run\"",
                # copied_test's script with a declared input that matched
                # no file: it fails before the binary starts, naming it.
                "[ \"$rc_input\" = 1 ] || bad \"copied_test's script with a missing declared input exited $rc_input, not 1\"",
                "[ ! -e \"$TEST_TMPDIR/probe_input.started\" ] || bad \"copied_test's script started its binary with a missing declared input\"",
                "grep -q lsc-bazel-no-such-input \"$TEST_TMPDIR/probe_input.err\" || bad \"copied_test's script did not name the missing declared input\"",
                "echo 'copied_selfcheck_test: ok'",
                "",
            ],
        ),
    )
    runfiles = ctx.runfiles(files = [lsc, probe, probe_ok, probe_case, probe_input])
    for p in [ctx.attr.probe, ctx.attr.probe_ok, ctx.attr.probe_case, ctx.attr.probe_input]:
        runfiles = runfiles.merge(p[DefaultInfo].default_runfiles)
    return [DefaultInfo(executable = script, runfiles = runfiles)]

copied_selfcheck_test = rule(
    implementation = _copied_selfcheck_test_impl,
    test = True,
    attrs = {
        "lsc": attr.label(allow_single_file = True, cfg = "target", mandatory = True),
        "probe": attr.label(
            doc = "A copied_probe whose tools include a missing one.",
            executable = True,
            cfg = "target",
            mandatory = True,
            providers = [CopiedToolsInfo],
        ),
        "probe_ok": attr.label(
            doc = "A copied_probe whose tools are all present.",
            executable = True,
            cfg = "target",
            mandatory = True,
            providers = [CopiedToolsInfo],
        ),
        "probe_case": attr.label(
            doc = "A copied_probe with a `case` its binary never reports.",
            executable = True,
            cfg = "target",
            mandatory = True,
            providers = [CopiedToolsInfo],
        ),
        "probe_input": attr.label(
            doc = "A copied_probe with a declared input that matched no file (`missing`).",
            executable = True,
            cfg = "target",
            mandatory = True,
            providers = [CopiedToolsInfo],
        ),
        "moved_tools": attr.label_keyed_string_dict(
            doc = "Each moved wrapper and the space-joined tools it must check.",
            providers = [CopiedToolsInfo],
        ),
    },
    doc = "Checks copied_test's prelude (PATH's lsc is the declared one, a missing tool fails) and its case check (an absent, ignored or prefix-named case fails), and that each moved wrapper checks its tools.",
)
