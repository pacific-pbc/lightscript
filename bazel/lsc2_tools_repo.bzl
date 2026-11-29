"""A repository rule giving the lsc2 the per-test tool targets build with and the moved Rust tests run (//:lsc2_tools, BUILD.bazel).

A tt/ build action is keyed on the
lsc2 it builds with. Bazel's own //:lsc2 (the stage chain, from the pinned seed) names no
commit (its home is lsc_home's, `--write-home` with no `--commit`); CI's stage 2 names the
run's commit, and differs from it in 93 bytes only (the home's commit and the
`lsc-home-digest` bound to it; one measured tree: no-commit stage 2
b0545166..., Bazel's //:lsc2 b0545166..., the stage 2 with `--commit` f818d9d6...). CI's
lsc2 cache keeps each key's stage 2 restamped to no commit (core/lsc2cache.lsc, the fill), and
those are Bazel's //:lsc2 bytes. So a lane whose run took stage 2 from that cache places that
no-commit file on its Bazel hosts (`<root>/lsc2/bazel/lsc`, core/lsc2cache.lsc's
lsc2NoCommitPlace), and the step's script names it in LSC_BAZEL_LSC2 with the sha256 CI
placed, in LSC_BAZEL_LSC2_SHA256, only when the file there has that sha256 (core/bazeltests.lsc,
bazelScript). This rule takes it: the per-test tool targets and the moved Rust tests then build
no stage chain, and their keys are the writers'.

With both set, and the file's sha256 the one named, @lsc2_tools//:lsc2 is that file, copied
into the repository by sha256. Otherwise (unset, missing, a wrong sha256) it is an alias of
//:lsc2, the chain, as before: same bytes, built here. Either way it writes what it took in its
repository's `source.txt` (lsc2_tools_line's text), which the step's script prints after Bazel
exits (bazelLsc2UsedMarker), so job.log states what Bazel's targets built with, not what CI
named (bazelLsc2ToolsLine).
"""

def _is_sha256(s):
    """Whether `s` is 64 lowercase hex digits."""
    if len(s) != 64:
        return False
    for c in s.elems():
        if c not in "0123456789abcdef":
            return False
    return True

def lsc2_tools_line(source, detail):
    """What the rule took: `<source>: <detail>`, its `source.txt` and its DEBUG line's text."""
    return "%s: %s" % (source, detail)

def lsc2_tools_choice(path, sha256, exists):
    """("file", sha256) to take `path`, or ("chain", why), from the two variables' values."""
    if path == "" and sha256 == "":
        return ("chain", "no LSC_BAZEL_LSC2 (CI placed no no-commit stage 2)")
    if not path.startswith("/"):
        return ("chain", "LSC_BAZEL_LSC2 is not an absolute path")
    if not _is_sha256(sha256):
        return ("chain", "LSC_BAZEL_LSC2_SHA256 is not 64 lowercase hex digits")
    if not exists:
        return ("chain", "LSC_BAZEL_LSC2 names no file")
    return ("file", sha256)

def lsc2_tools_self_test():
    """Fails the load when lsc2_tools_choice misjudges a case."""
    sha = "ab" * 32
    for (path, s, exists, want) in [
        ("", "", False, "chain"),
        ("/r/lsc2/bazel/lsc", sha, True, "file"),
        ("/r/lsc2/bazel/lsc", sha, False, "chain"),
        ("r/lsc2/bazel/lsc", sha, True, "chain"),
        ("/r/lsc2/bazel/lsc", "AB" * 32, True, "chain"),
        ("/r/lsc2/bazel/lsc", "ab" * 31, True, "chain"),
        ("/r/lsc2/bazel/lsc", "", True, "chain"),
    ]:
        got = lsc2_tools_choice(path, s, exists)[0]
        if got != want:
            fail("bazel/lsc2_tools_repo.bzl: lsc2_tools_choice(%r, %r, %s) is %s, not %s" % (path, s, exists, got, want))

_CHAIN_BUILD = """alias(
    name = "lsc2",
    actual = "@@//:lsc2",
    visibility = ["//visibility:public"],
)
"""

# `data` names the seed so this target reaches the same repositories as the chain's alias
# (the main repository and the seed's, which stage 1 builds with): a test's runfiles carry a
# `_repo_mapping` file listing every repository its targets reach, and that file is one of the
# test action's inputs, so without the seed here a lane that took the file and a writer that
# built the chain would key the same test differently and never share a result (measured on
# the wrappers' self-check: the two `_repo_mapping` files differed only in the seed's line).
# Only the file's bytes reach an action: a
# filegroup's `data` adds runfiles to what consumes the filegroup's, which //:lsc2_tools (a
# genrule) does not, so the seed is fetched, never built or run.
_FILE_BUILD = """filegroup(
    name = "lsc2",
    srcs = ["lsc"],
    data = ["@lsc_seed//:lsc"],
    visibility = ["//visibility:public"],
)
"""

def _impl(rctx):
    lsc2_tools_self_test()

    # getenv, so Bazel runs the rule again when either changes.
    path = rctx.getenv("LSC_BAZEL_LSC2", "")
    sha256 = rctx.getenv("LSC_BAZEL_LSC2_SHA256", "")
    exists = path.startswith("/") and rctx.path(path).exists
    kind, detail = lsc2_tools_choice(path, sha256, exists)
    if kind == "file":
        # A file:// download checks the sha256 and copies the file into the repository, so no
        # path of this machine reaches an action and the bytes are the ones named.
        got = rctx.download(
            url = "file://" + path,
            output = "lsc",
            sha256 = sha256,
            executable = True,
            allow_fail = True,
        )
        if got.success:
            line = lsc2_tools_line("CI's no-commit stage 2", "sha256 %s" % sha256)
            rctx.file("BUILD.bazel", _FILE_BUILD)
            rctx.file("source.txt", line + "\n")
            print("lsc2_tools: " + line)
            return
        kind, detail = ("chain", "LSC_BAZEL_LSC2's bytes do not have sha256 %s" % sha256[:8])
    line = lsc2_tools_line("Bazel's stage chain", detail)
    rctx.file("BUILD.bazel", _CHAIN_BUILD)
    rctx.file("source.txt", line + "\n")
    print("lsc2_tools: " + line)

lsc2_tools = repository_rule(
    implementation = _impl,
    doc = "The lsc2 the per-test tool targets build with and the moved Rust tests run: CI's no-commit stage 2 when the step names it, else //:lsc2.",
)
