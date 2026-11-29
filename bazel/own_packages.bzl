"""The folders that are Bazel packages of their own, below the root package: the one list of them.

The root package (BUILD.bazel) is the build's only package but these. Each is a package so that
loading the root does not pay for its targets (today the per-test tool targets);
the root's globs do not see their files, and they see the root's source files only through the
visibility BUILD.bazel gives them from this list. Read from three places, which no longer keep a
copy:

* BUILD.bazel: the default visibility and the filegroups' visibility, `//<folder>:__pkg__`.
* The tool inputs repository rule: `files_under` leaves these folders out of what it lists, as
  the root's globs do.
* A test of the build's lists reads this file's text: each folder here holds a BUILD file, is
  not a deleted package in .bazelrc, and every BUILD file below the root is one of these or a
  deleted package.

Adding a package is one line here and its BUILD file.
"""

OWN_PACKAGES = ["tools/bazel/tt"]

def own_package_visibility():
    """The visibility that lets each of these packages use the root package's source files."""
    return ["//%s:__pkg__" % p for p in OWN_PACKAGES]

def in_own_package(path):
    """Whether repository-relative `path` is one of these folders or below one."""
    for p in OWN_PACKAGES:
        if path == p or path.startswith(p + "/"):
            return True
    return False
