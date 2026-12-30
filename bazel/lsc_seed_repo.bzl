"""A repository rule that provides the seed lsc: the release the bootstrap pin names, for this host.

The Rust lsc that BUILD.bazel used to build lsc2 with is gone, so
lsc is built as CI's `lsc stages` phase builds it (BUILD.bazel): stage 1
with the seed, then the home, stages 2 and 3 and their comparison.

The seed is the first of these whose sha256 is the pin's for this
platform: the file `LSC_BAZEL_SEED` names; <workspace>/.lsc-seed/lsc, which
the macOS confinement check's upload stages in the tree; the `lsc` on PATH and the
`lsc.prev` beside it; ~/lanes/bin/lsc and ~/lanes/bin/lsc.prev;
/usr/local/bin/lsc; and, last, the root-owned seed store lsc-follow-host keeps
on every PR host, /usr/local/lib/lsc/by-key/seeds/<release>/lsc, with
<release> the pin's `release` (tools/lsc-follow/README.md, "The by-key
store on PR hosts"). The store's sibling `sha256` file is never read: the
only hash trusted is the pin's, checked on the file itself. A build host's ~/lanes/bin/lsc is the release
lsc-fleet's pointer names (tools/lsc-follow): the newest, which is the
pinned one only until the next release lands, or, while lsc-fleet's
compiler hold holds, an older release of the same compiler, which the pin
never names (tools/lsc-follow/README.md, "The compiler hold"). On a held
host its lsc files lack the pin's sha256, so a run stops here unless
`LSC_BAZEL_SEED` names the pinned release's lsc, as CI's runs pass it,
the tree's .lsc-seed/lsc holds it, or, on a PR host, the by-key seed store holds it. The rule looks for the seed by
sha256. The
seed is so the same bytes on every host, and Bazel runs the rule again when the release
bot moves the pin. The forge's release download needs a login a build host
lacks, so the rule doesn't download it; with no match it stops, naming the
release, its sha256 and `LSC_BAZEL_SEED`.
"""

_PIN = "release-hashes/bootstrap.pin"

def _triple(rctx):
    """The pin's name for this host's platform."""
    os = rctx.os.name.lower()
    arch = rctx.os.arch.lower()
    if os.startswith("linux") and arch in ["amd64", "x86_64"]:
        return "x86_64-unknown-linux-gnu"
    if os.startswith("linux") and arch in ["aarch64", "arm64"]:
        return "aarch64-unknown-linux-gnu"
    if os.startswith("mac") and arch in ["aarch64", "arm64"]:
        return "aarch64-apple-darwin"
    fail("no seed lsc for %s %s in %s" % (os, arch, _PIN))

def _pin_value(text, key):
    """The quoted value of `key = "..."` in the pin's text; None when it isn't there. A key given twice fails."""
    found = None
    for line in text.split("\n"):
        name, sep, value = line.partition("=")
        if sep == "" or name.strip() != key:
            continue
        value = value.strip()
        if len(value) < 2 or not value.startswith("\"") or not value.endswith("\""):
            fail("%s: `%s` is not a quoted value" % (_PIN, key))
        if found != None:
            fail("%s gives `%s` twice" % (_PIN, key))
        found = value[1:-1]
    return found

def _is_sha256(s):
    """Whether `s` is 64 lowercase hex digits, as CI and the release bot require of a pin's sha256."""
    if len(s) != 64:
        return False
    for c in s.elems():
        if c not in "0123456789abcdef":
            return False
    return True

_SEED_STORE = "/usr/local/lib/lsc/by-key/seeds"

def _is_release_name(s):
    """Whether `s` is `lsc-` and 8 to 40 lowercase hex digits, so a pin can't make the store path leave its folder."""
    if not s.startswith("lsc-") or len(s) < 12 or len(s) > 44:
        return False
    for c in s[4:].elems():
        if c not in "0123456789abcdef":
            return False
    return True

def _candidates(rctx, release):
    """The files that may hold the seed, in the order the rule tries them."""
    out = []
    named = rctx.getenv("LSC_BAZEL_SEED", "")
    if named != "":
        out.append(rctx.path(named))

    # The macOS confinement check's upload stages the sha256-verified pinned seed
    # at the top of the uploaded tree as .lsc-seed/lsc. The macOS prep runs
    # `bazel fetch` without LSC_BAZEL_SEED, so the rule finds it here. Like
    # every candidate it is only used if its sha256 is the pin's.
    out.append(rctx.workspace_root.get_child(".lsc-seed").get_child("lsc"))

    # Read PATH and HOME through getenv, so that Bazel runs the rule again
    # when either changes.
    rctx.getenv("PATH", "")
    on_path = rctx.which("lsc")
    if on_path != None:
        out.append(on_path)
        out.append(on_path.dirname.get_child("lsc.prev"))
    home = rctx.getenv("HOME", "")
    if home != "":
        out.append(rctx.path(home + "/lanes/bin/lsc"))
        out.append(rctx.path(home + "/lanes/bin/lsc.prev"))
    out.append(rctx.path("/usr/local/bin/lsc"))
    if _is_release_name(release):
        out.append(rctx.path(_SEED_STORE + "/" + release + "/lsc"))
    return out

def _lsc_seed_impl(rctx):
    pin = rctx.read(rctx.workspace_root.get_child(_PIN), watch = "yes")
    release = _pin_value(pin, "release")
    triple = _triple(rctx)
    sha256 = _pin_value(pin, triple)
    if release == None or release == "" or sha256 == None:
        fail("%s names no release, or no sha256 for %s" % (_PIN, triple))
    if not _is_sha256(sha256):
        fail("%s: the sha256 for %s is not 64 lowercase hex digits: %r" % (_PIN, triple, sha256))
    tried = []
    for seed in _candidates(rctx, release):
        if not seed.exists or str(seed.realpath) in tried:
            continue
        tried.append(str(seed.realpath))

        # A file:// download checks the sha256 and copies the seed into the
        # repository, so no path of this machine reaches an action.
        got = rctx.download(
            url = "file://" + str(seed.realpath),
            output = "lsc",
            sha256 = sha256,
            executable = True,
            allow_fail = True,
        )
        if got.success:
            rctx.file("BUILD.bazel", "exports_files([\"lsc\"])\n")
            return
    store_note = ""
    if _is_release_name(release):
        store_note = " (the PR hosts' seed store, %s/%s/lsc, is filled by lsc-follow-host a few minutes after the pin moves)" % (_SEED_STORE, release)
    fail("no seed lsc: none of %s has the sha256 %s of the %s release's lsc-%s%s; set LSC_BAZEL_SEED to that file" % (tried, sha256, release, triple, store_note))

lsc_seed = repository_rule(
    implementation = _lsc_seed_impl,
    doc = "The seed lsc that release-hashes/bootstrap.pin names, found on this host by sha256, as @<name>//:lsc.",
)
