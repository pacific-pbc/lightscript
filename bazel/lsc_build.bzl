"""lsc2's stage chain as cached actions: `lsc build` with a given lsc (`lsc_build`) and `lsc --write-home` (`lsc_home`).

The shipped rules (bazel/lightscript.bzl) take a released lsc from a
toolchain; these take the seed (@lsc_seed) or an lsc2 this build makes,
for the chain BUILD.bazel builds as CI's `lsc2 stages` phase does
(CI's lsc2 suite, `lsc2StageStepsIn`).
"""

# Only these: no HOME and no XDG_CACHE_HOME, so lsc keeps no cache of its
# own and writes nothing to a home folder; the action's result is Bazel's
# to cache. PATH is fixed, so the action's environment, and its key, is the
# same on every host.
_ENV = {
    "PATH": "/usr/local/bin:/usr/bin:/bin",
    "LSC_DIAGNOSTICS_LOG": "off",
    # A failed `lsc build` outside CI runs `lsc fix` on its sources and
    # builds again, and this action is unsandboxed,
    # so it would write the real sources: an action never edits its inputs.
    "LSC_FIX": "off",
    # No resident build server.
    "LSC_SERVER": "off",
}

# lsc refuses a source file in a package's folders that is a symbolic link,
# and Bazel's sandbox presents each input as one, so lsc reads the files
# themselves through the execroot, as the shipped rules do
# (bazel/lightscript.bzl).
_UNSANDBOXED = {"no-sandbox": "1"}

# What `lsc_home` writes: the home file, and beside it `<home>.units`, the
# runtime units that lsc checked (compiler/lsc2/embedded_units.lsc), which
# a build with `--home` reads from beside the home and carries. Both are
# the action's declared outputs, so Bazel tracks and caches them together,
# and a build that takes the home takes the units as its input too.
LscHomeInfo = provider(
    doc = "A home file and the checked runtime units `--write-home` writes beside it.",
    fields = {"home": "The home file.", "units": "`<home>.units`."},
)

def _lsc_build_impl(ctx):
    out = ctx.actions.declare_file(ctx.attr.out or ctx.label.name)
    args = ctx.actions.args()
    args.add("build")
    inputs = list(ctx.files.srcs)
    if ctx.attr.home:
        # `--embedded-units required`, as CI's and the release's stage
        # chains pass it: the build carries the checked units of
        # `<home>.units`, or fails.
        home = ctx.attr.home[LscHomeInfo]
        args.add("--home", home.home)
        args.add("--embedded-units", "required")
        inputs.append(home.home)
        inputs.append(home.units)
    if ctx.attr.target:
        args.add("--target", ctx.attr.target)
    args.add_all(ctx.attr.build_args)
    args.add(ctx.attr.package)
    args.add("-o", out)
    ctx.actions.run(
        executable = ctx.executable.compiler,
        arguments = [args],
        inputs = inputs,
        outputs = [out],
        env = _ENV,
        execution_requirements = _UNSANDBOXED,
        mnemonic = "LscBuild",
        progress_message = "Building %{output} with lsc",
    )
    return [DefaultInfo(files = depset([out]), executable = out)]

lsc_build = rule(
    implementation = _lsc_build_impl,
    executable = True,
    doc = "`<compiler> build [--home <home> --embedded-units required] [--target <target>] <build_args> <package> -o <out>`.",
    attrs = {
        "package": attr.string(mandatory = True, doc = "The folder lsc builds, relative to the repository."),
        "srcs": attr.label_list(allow_files = True, doc = "Every file the build reads."),
        "build_args": attr.string_list(doc = "More of lsc build's arguments, before the folder."),
        "home": attr.label(providers = [LscHomeInfo], doc = "An `lsc_home`: its home file and checked units, which the output carries."),
        "target": attr.string(doc = "lsc2's word for the target, such as `x86_64-linux`."),
        "out": attr.string(doc = "The output's name; the target's name by default."),
        # The seed's file, or an lsc_build target of the target
        # configuration, the same binary the tests run, so it is built once
        # and not again for the exec configuration.
        "compiler": attr.label(mandatory = True, executable = True, allow_single_file = True, cfg = "target"),
    },
)

def _lsc_home_impl(ctx):
    out = ctx.actions.declare_file(ctx.label.name)
    # `--write-home -o <out>` writes `<out>.units` too.
    units = ctx.actions.declare_file(ctx.label.name + ".units")
    args = ctx.actions.args()
    args.add("--write-home")
    args.add("-o", out)
    ctx.actions.run(
        executable = ctx.executable.compiler,
        arguments = [args],
        inputs = ctx.files.srcs,
        outputs = [out, units],
        env = _ENV,
        execution_requirements = _UNSANDBOXED,
        mnemonic = "LscHome",
        progress_message = "Writing %{output}, lsc's files, with lsc",
    )
    return [DefaultInfo(files = depset([out, units])), LscHomeInfo(home = out, units = units)]

lsc_home = rule(
    implementation = _lsc_home_impl,
    doc = "`<compiler> --write-home -o <out>`: the home file of lsc's own files, read from the checkout, naming no commit, and `<out>.units`, the runtime units checked.",
    attrs = {
        "srcs": attr.label_list(allow_files = True, doc = "Every file the home holds (compiler/lsc2/home_file.lsc, `homeFiles`)."),
        "compiler": attr.label(mandatory = True, executable = True, allow_single_file = True, cfg = "target"),
    },
)
