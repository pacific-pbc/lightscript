"""Bazel rules for LightScript: lsc_toolchain, lsc_binary and lsc_test.

docs/l10-test-tool.md ("Bazel") says how to use them, and examples/bazel/
is a workspace that does.
"""

def _lsc_toolchain_impl(ctx):
    compiler = ctx.getenv("LSC")
    if compiler:
        if not compiler.startswith("/"):
            fail("LSC must be the absolute path of lsc, not %s" % compiler)
        compiler = ctx.path(compiler)
        if not compiler.exists:
            fail("LSC names %s, which does not exist" % compiler)
    else:
        compiler = ctx.which("lsc")
        if compiler == None:
            fail("Put lsc on PATH, or set LSC to its absolute path")

    # An lsc replaced in place fetches this again, so the pin is checked again.
    ctx.watch(compiler)
    if ctx.attr.pin:
        expected = None
        for line in ctx.read(ctx.attr.pin).splitlines():
            if line.startswith("version_output = "):
                expected = line[len("version_output = "):].strip().strip('"')
        if expected == None:
            fail("%s has no version_output line" % ctx.attr.pin)
        actual = ctx.execute([compiler, "--version"])
        if actual.return_code != 0 or actual.stdout.strip() != expected:
            fail("%s pins %s, and %s is %s" % (ctx.attr.pin, expected, compiler, actual.stdout.strip()))
    ctx.symlink(compiler, "lsc")
    ctx.file("BUILD.bazel", 'exports_files(["lsc"], visibility = ["//visibility:public"])\n')

# The compiler, from `LSC` or PATH. With `pin`, a pin file such as
# lightscript.pin, its `version_output = "..."` line must be what
# `lsc --version` prints.
lsc_toolchain = repository_rule(
    implementation = _lsc_toolchain_impl,
    attrs = {"pin": attr.label(allow_single_file = True)},
    environ = ["LSC", "PATH"],
    local = True,
)

def _lsc_impl(module_ctx):
    for module in module_ctx.modules:
        if module.tags.toolchain and not module.is_root:
            fail("lsc.toolchain is for the root module, and %s gives it" % module.name)
    tags = [tag for module in module_ctx.modules for tag in module.tags.toolchain]
    if len(tags) > 1:
        fail("lsc.toolchain is given %d times: give it once" % len(tags))
    lsc_toolchain(name = "lsc_toolchain", pin = tags[0].pin if tags else None)

# The module extension that makes @lsc_toolchain. The root module may pin
# the compiler with `lsc.toolchain(pin = "//:lightscript.pin")`.
lsc = module_extension(
    implementation = _lsc_impl,
    tag_classes = {"toolchain": tag_class(attrs = {"pin": attr.label(allow_single_file = True)})},
)

def _tests_folder(ctx):
    """The folder whose tests an lsc_test with no `main` builds."""
    below = [part for part in ctx.attr.dir.split("/") if part and part != "."]
    if ctx.attr.dir.startswith("/") or ".." in below:
        fail("dir names a folder below this BUILD file's: %s" % ctx.attr.dir)
    parts = [part for part in [ctx.label.workspace_root, ctx.label.package] + below if part]
    if not parts:
        # Bazel's execroot holds each top-level file of the workspace as a
        # link, and lsc refuses a link in the folder it builds.
        fail("lsc_test with no main builds a folder's tests: put them in a folder below the workspace root")
    return "/".join(parts)

def _lsc_executable_impl(ctx):
    executable = ctx.actions.declare_file(ctx.label.name)
    arguments = ["build"]
    if ctx.attr.memory:
        arguments.extend(["--memory", ctx.attr.memory])
    for binding in ctx.attr.module_args:
        parts = binding.split("=")
        if len(parts) != 2 or not parts[0] or not parts[1]:
            fail("module_args entries must be name=repository/directory: %s" % binding)
        if not any([source.path.startswith(parts[1] + "/") for source in ctx.files.srcs]):
            fail("module_args directory has no declared srcs: %s" % binding)
        arguments.extend(["--dep", binding])
    inputs = list(ctx.files.srcs)
    if ctx.file.main:
        if getattr(ctx.attr, "dir", ""):
            fail("give main or dir, not both: with main, lsc_test builds that program")
        inputs.append(ctx.file.main)
        arguments.append(ctx.file.main.path)
    else:
        # `lsc build --tests <dir>`: the folder's .lsc and .test.lsc files as
        # one dev program that runs every `it`, or each `--name` it is given.
        folder = _tests_folder(ctx)
        if not any([src.dirname == folder and src.basename.endswith(".test.lsc") for src in ctx.files.srcs]):
            fail("srcs has no .test.lsc file in %s: give the folder's files, as glob([\"**/*.lsc\"])" % folder)
        arguments.extend(["--tests", folder])
    arguments.extend(["-o", executable.path])
    ctx.actions.run(
        executable = ctx.file._compiler,
        arguments = arguments,
        inputs = inputs,
        outputs = [executable],
        use_default_shell_env = True,
        # A failed `lsc build` outside CI runs `lsc fix` on its sources and
        # builds again. The action reads the real
        # sources through the execroot (no sandbox, below), so that fix
        # would edit them: an action never edits its inputs. Bazel 7 on
        # merges `env` over the default shell environment
        # (`--incompatible_merge_fixed_and_default_shell_env`); an lsc
        # from before `LSC_FIX` ignores the variable.
        # No resident build server either: `env` wins over the
        # default shell environment, so an outside LSC_SERVER=on can't turn
        # one on for this unsandboxed action.
        env = {"LSC_FIX": "off", "LSC_SERVER": "off"},
        # lsc refuses a source file in a package's folders that is a symbolic
        # link, and Bazel's sandbox presents each input as one
        # (docs/upgrading/2026-11.md, "Symbolic links"), so lsc reads the
        # files themselves through the execroot.
        execution_requirements = {"no-sandbox": "1"},
        mnemonic = "LightScriptCompile",
        progress_message = "Compiling LightScript %{label}",
    )
    runfiles = ctx.runfiles(files = ctx.files.data)
    runfiles = runfiles.merge_all([target[DefaultInfo].default_runfiles for target in ctx.attr.data])
    return [DefaultInfo(executable = executable, runfiles = runfiles)]

def _attrs(main_mandatory):
    attrs = {
        "main": attr.label(mandatory = main_mandatory, allow_single_file = [".lsc"]),
        "srcs": attr.label_list(allow_files = [".lsc"]),
        "module_args": attr.string_list(),
        "memory": attr.string(),
        "data": attr.label_list(allow_files = True),
        "_compiler": attr.label(default = "@lsc_toolchain//:lsc", allow_single_file = True, executable = True, cfg = "exec"),
    }
    if not main_mandatory:
        attrs["dir"] = attr.string()
    return attrs

# A program: `lsc build [--memory M] [--dep name=dir]... <main> -o <name>`.
lsc_binary = rule(
    implementation = _lsc_executable_impl,
    executable = True,
    attrs = _attrs(main_mandatory = True),
)

# A test. With `main`, a test program as lsc_binary builds one, which passes
# when it exits 0. With no `main`, the tests of this BUILD file's folder, or
# of `dir` below it: `lsc build --tests <folder> -o <name>`, from `srcs`,
# the folder's .lsc and .test.lsc files and those of the folders it
# imports, as glob(["**/*.lsc"]). lsc reads them without the sandbox, so a
# file left out is still read, but an edit to it does not rebuild. It runs
# every `it` and fails when one does; `args = ["--name", "'<test name>'"]`
# or `--test_arg=--name --test_arg=<test name>` runs one.
lsc_test = rule(
    implementation = _lsc_executable_impl,
    test = True,
    attrs = _attrs(main_mandatory = False),
)
