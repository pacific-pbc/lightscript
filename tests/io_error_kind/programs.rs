//! S1-01's programs, shared by tests/io_error_kind.rs (native) and
//! tests/node_io_error_kind.rs (node, held to native byte for byte). Each
//! runs in a directory that holds `d/f.txt`, `d/l` (a link to `f.txt`),
//! `d/dangle` (a link to `../missing-top.txt`, which does not exist),
//! `outside.txt` and `locked.txt`, which no one but root may read.
#![allow(dead_code)]

/// The file system calls: each failure's kind, path and message.
pub const FILES: &str = r#"fn show(label: str, e: IoError):
  print(label + ": " + member(e) + " " + (e.path ?: "null") + " / " + e.message)

fn member(e: IoError) -> str:
  if e:
    | is OtherIoError: "OtherIoError"
    | is NotFoundError: "NotFoundError"
    | is ExistsError: "ExistsError"
    | is PermissionError: "PermissionError"
    | is SandboxError: "SandboxError"
    | is IsDirError: "IsDirError"
    | is NotDirError: "NotDirError"
    | is NotEmptyError: "NotEmptyError"
    | is IsLinkError: "IsLinkError"
    | is CrossDeviceError: "CrossDeviceError"
    | is UnsupportedError: "UnsupportedError"
    | is InvalidError: "InvalidError"
    | is TooLargeError: "TooLargeError"
    | is TimedOutError: "TimedOutError"
    | is RefusedError: "RefusedError"
    | is ClosedError: "ClosedError"
    | is UnreachableError: "UnreachableError"
    | is AddressInUseError: "AddressInUseError"
    | is HostNotFoundError: "HostNotFoundError"
    | is InvalidDataError: "InvalidDataError"
    | else: "another member"

fn narrowed[fs]() -> int:
  r <= fs.readTextStrict("../outside.txt")
  if r is IoError: show("under read", r)
  w <= fs.writeText("../escape.txt", "x")
  if w is IoError: show("under write", w)
  i <= fs.info("/")
  if i is IoError: show("under info", i)
  0

// A path inside the narrowing that does not exist fails as with no
// narrowing; one that leads out of it, even through a dangling link,
// stays the narrowing's refusal.
fn inside[fs]() -> int:
  a <= fs.readTextStrict("d/missing.txt")
  if a is IoError: show("inside read missing", a)
  b <= fs.writeText("d/nodir/x.txt", "x")
  if b is IoError: show("inside write no parent", b)
  c <= fs.appendText("d/nodir/x.txt", "x")
  if c is IoError: show("inside append no parent", c)
  e <= fs.list("d/missing")
  if e is IoError: show("inside list missing", e)
  f <= fs.info("d/nodir/x.txt")
  if f is IoError: show("inside info no parent", f)
  g <= fs.remove("d/missing.txt")
  if g is IoError: show("inside remove missing", g)
  h <= fs.readTextStrict("d")
  if h is IoError: show("inside read dir", h)
  j <= fs.writeText("d", "x")
  if j is IoError: show("inside write dir", j)
  k <= fs.readTextStrict("d/dangle")
  if k is IoError: show("inside read dangling", k)
  l <= fs.readTextStrict("missing-top.txt")
  if l is IoError: show("outside read missing", l)
  m <= fs.readTextStrict("d/../missing-top.txt")
  if m is IoError: show("outside read dot-dot", m)
  n <= fs.info("nodir/x.txt")
  if n is IoError: show("outside info no parent", n)
  0

fn main[fs]():
  a <= fs.readTextStrict("missing.txt")
  if a is IoError: show("readText missing", a)
  b <= fs.readTextStrict("d")
  if b is IoError: show("readText dir", b)
  c <= fs.info("missing.txt")
  if c is IoError: show("info missing", c)
  m <= fs.makeDir("d", mode: 0o755)
  if m is IoError: show("makeDir exists", m)
  w <= fs.writeText("nodir/x.txt", "x")
  if w is IoError: show("writeText no parent", w)
  l <= fs.readTextStrict("locked.txt")
  if l is IoError: show("readText locked", l)
  n <= narrowed[fs.under("d")]()
  o <= inside[fs.under("d")]()
  e <= fs.removeDir("d")
  if e is IoError: show("removeDir full", e)
  r <= fs.rename("missing.txt", "x.txt")
  if r is IoError: show("rename missing", r)
  s <= fs.list("missing")
  if s is IoError: show("list missing", s)
  t <= fs.makeTempDir("a/b")
  if t is IoError: show("makeTempDir prefix", t)
  if a is IoError:
    if a:
      | is NotFoundError: print("pipe: notFound")
      | is PermissionError: print("pipe: permission")
      | else: print("pipe: else")
  if a is IoError and a is not SandboxError: print("not a sandbox")
"#;

pub fn files_expected(root: bool) -> String {
    let locked = if root { "" } else { "readText locked: PermissionError locked.txt / file I/O failed\n" };
    format!(
        "readText missing: NotFoundError missing.txt / file I/O failed\n\
         readText dir: IsDirError d / file I/O failed\n\
         info missing: NotFoundError missing.txt / not found\n\
         makeDir exists: ExistsError d / already exists\n\
         writeText no parent: NotFoundError nodir/x.txt / file I/O failed\n\
         {locked}\
         under read: SandboxError ../outside.txt / permission denied\n\
         under write: SandboxError ../escape.txt / permission denied\n\
         under info: SandboxError / / permission denied\n\
         inside read missing: NotFoundError d/missing.txt / file I/O failed\n\
         inside write no parent: NotFoundError d/nodir/x.txt / file I/O failed\n\
         inside append no parent: NotFoundError d/nodir/x.txt / not found\n\
         inside list missing: NotFoundError d/missing / not found\n\
         inside info no parent: NotFoundError d/nodir/x.txt / not found\n\
         inside remove missing: NotFoundError d/missing.txt / not found\n\
         inside read dir: IsDirError d / file I/O failed\n\
         inside write dir: IsDirError d / file I/O failed\n\
         inside read dangling: SandboxError d/dangle / permission denied\n\
         outside read missing: SandboxError missing-top.txt / permission denied\n\
         outside read dot-dot: SandboxError d/../missing-top.txt / permission denied\n\
         outside info no parent: SandboxError nodir/x.txt / permission denied\n\
         removeDir full: NotEmptyError d / not empty\n\
         rename missing: NotFoundError missing.txt / not found\n\
         list missing: NotFoundError missing / not found\n\
         makeTempDir prefix: InvalidError null / a temporary name prefix cannot contain / or NUL\n\
         pipe: notFound\n\
         not a sandbox\n"
    )
}

/// Processes and sockets: a program that is not there, `proc.only`'s and
/// `net.only`'s refusals, a refused connection, a host that does not
/// resolve, a socket path that is not there, and a read's timeout.
pub const PROCESSES: &str = r#"fn show(label: str, e: IoError):
  print(label + ": " + member(e) + " " + (e.path ?: "null") + " / " + e.message)

fn member(e: IoError) -> str:
  if e:
    | is OtherIoError: "OtherIoError"
    | is NotFoundError: "NotFoundError"
    | is ExistsError: "ExistsError"
    | is PermissionError: "PermissionError"
    | is SandboxError: "SandboxError"
    | is IsDirError: "IsDirError"
    | is NotDirError: "NotDirError"
    | is NotEmptyError: "NotEmptyError"
    | is IsLinkError: "IsLinkError"
    | is CrossDeviceError: "CrossDeviceError"
    | is UnsupportedError: "UnsupportedError"
    | is InvalidError: "InvalidError"
    | is TooLargeError: "TooLargeError"
    | is TimedOutError: "TimedOutError"
    | is RefusedError: "RefusedError"
    | is ClosedError: "ClosedError"
    | is UnreachableError: "UnreachableError"
    | is AddressInUseError: "AddressInUseError"
    | is HostNotFoundError: "HostNotFoundError"
    | is InvalidDataError: "InvalidDataError"
    | else: "another member"

fn only[proc]() -> int:
  p <= proc.start("/bin/ls", args: [])
  if p is IoError: show("proc.only", p)
  0

fn reach[net]() -> int:
  c <= net.connect("127.0.0.1", Port(1))
  if c is IoError: show("net.only", c)
  0

fn main[proc, net]():
  p <= proc.start("/nonexistent/program", args: [])
  if p is IoError: show("start missing", p)
  o <= only[proc.only("/bin/echo")]()
  r <= reach[net.only("127.0.0.1", Port(9))]()
  c <= net.connect("127.0.0.1", Port(1))
  if c is IoError: show("connect refused", c)
  h <= net.connect("no-such-host.invalid", Port(80))
  if h is IoError: show("connect host", h)
  u <= net.unix("missing.sock")
  if u is IoError: show("unix missing", u)
  s <= proc.start("/bin/sleep", args: ["5"])
  if s is Process:
    read <= s.stdout.read(max: 10, timeout_ms: 50)
    if read is IoError: show("read timeout", read)
    now s.kill(force: true)
    status <= s.wait()
  x <= proc.start("/bin/sh", args: ["-c", "exit 0"])
  if x is Process:
    exited <= x.wait()
    w <= x.stdin.write("hello".bytes())
    if w is IoError: show("write after exit", w)
"#;

pub const PROCESSES_EXPECTED: &str = "\
start missing: NotFoundError /nonexistent/program / proc.start \"/nonexistent/program\": not found
proc.only: SandboxError /bin/ls / permission denied
net.only: SandboxError null / permission denied
connect refused: RefusedError null / I/O failed: connection refused (ECONNREFUSED)
connect host: HostNotFoundError null / I/O failed
unix missing: NotFoundError missing.sock / I/O failed: no such file or directory (ENOENT)
read timeout: TimedOutError null / timed out
write after exit: ClosedError null / I/O failed: broken pipe (EPIPE)
";

/// The built-in errors as values: literals, `IoError` members' with their defaults
/// and `ParseError`'s and `Utf8Error`'s with every field, a parse's and a
/// decode's errors, and `TimedOutError` and `CancelledError`.
pub const VALUES: &str = r#"fn main():
  print(OtherIoError(message: "m"))
  print(OtherIoError(message: "not found"))
  print(TimedOutError(message: "m", path: "/p"))
  e: IoError = SandboxError(path: "/q", message: "n")
  if e is SandboxError: print("sandbox: " + (e.path ?: "null"))
  print(TimedOutError())
  print(TimedOutError)
  print(TimedOutError(message: "slow"))
  print(CancelledError())
  print(CancelledError(message: "stop"))
  print(float64.fromText("12.5x"))
  print(float64.fromText("1."))
  print(float64.fromText("-"))
  print(float64.fromText("1e999"))
  print(float32.fromText("1e39"))
  print(float64.fromText("2.5e"))
  b = Bytes.fromHex("4142ff43")
  if b is Bytes:
    t = b.text()
    if t is Utf8Error: print(t)
  print("aé".bytes().slice(0, 2)?.text())
  print(ParseError(at: 3, message: "bad digit"))
  print(Utf8Error(message: "u", validUpTo: 1))
  p = float64.fromText("12x")
  if p is ParseError: print(p.at + 1 == 3)
  u = Bytes.fromHex("61ff")
  if u is Bytes:
    v = u.text()
    if v is Utf8Error: print(v.validUpTo * 3)
  print(ParseError(message: "w", at: 0).at + 1)
  print(Utf8Error(message: "w", validUpTo: 0).validUpTo == 0)
"#;

pub const VALUES_EXPECTED: &str = r#"OtherIoError(message: "m", path: null)
OtherIoError(message: "not found", path: null)
TimedOutError(message: "m", path: "/p")
sandbox: /q
TimedOutError(message: "timed out", path: null)
TimedOutError(message: "timed out", path: null)
TimedOutError(message: "slow", path: null)
CancelledError(message: "cancelled")
CancelledError(message: "stop")
ParseError(message: "invalid float", at: 4)
ParseError(message: "invalid float", at: 2)
ParseError(message: "invalid float", at: 1)
ParseError(message: "float out of range", at: 0)
ParseError(message: "float out of range", at: 0)
ParseError(message: "invalid float", at: 4)
Utf8Error(message: "invalid UTF-8", validUpTo: 2)
Utf8Error(message: "invalid UTF-8", validUpTo: 1)
ParseError(message: "bad digit", at: 3)
Utf8Error(message: "u", validUpTo: 1)
true
3
1
true
"#;

/// `fs.open` and a `FileHandle`'s methods (docs/file-handle.md,
/// "Messages"): native on Linux, and on node.
pub const HANDLES: &str = r#"fn show(label: str, e: IoError):
  print(label + ": " + member(e) + " " + (e.path ?: "null") + " / " + e.message)

fn member(e: IoError) -> str:
  if e:
    | is OtherIoError: "OtherIoError"
    | is NotFoundError: "NotFoundError"
    | is ExistsError: "ExistsError"
    | is PermissionError: "PermissionError"
    | is SandboxError: "SandboxError"
    | is IsDirError: "IsDirError"
    | is NotDirError: "NotDirError"
    | is NotEmptyError: "NotEmptyError"
    | is IsLinkError: "IsLinkError"
    | is CrossDeviceError: "CrossDeviceError"
    | is UnsupportedError: "UnsupportedError"
    | is InvalidError: "InvalidError"
    | is TooLargeError: "TooLargeError"
    | is TimedOutError: "TimedOutError"
    | is RefusedError: "RefusedError"
    | is ClosedError: "ClosedError"
    | is UnreachableError: "UnreachableError"
    | is AddressInUseError: "AddressInUseError"
    | is HostNotFoundError: "HostNotFoundError"
    | is InvalidDataError: "InvalidDataError"
    | else: "another member"

fn under[fs]() -> int:
  a <= fs.open("../outside.txt")
  if a is IoError: show("open outside", a)
  b <= fs.open("d/missing.txt")
  if b is IoError: show("open inside missing", b)
  c <= fs.open("d/nodir/x.txt", noFollow: false)
  if c is IoError: show("open inside no parent", c)
  e <= fs.open("d/dangle", noFollow: false)
  if e is IoError: show("open inside dangling", e)
  f <= fs.open("")
  if f is IoError: show("open empty under", f)
  0

fn main[fs]():
  a <= fs.open("d/missing.txt")
  if a is IoError: show("open missing", a)
  b <= fs.open("d")
  if b is IoError: show("open dir", b)
  c <= fs.open("d/l", noFollow: true)
  if c is IoError: show("open link", c)
  e <= fs.open("d/f.txt/")
  if e is IoError: show("open slash", e)
  g <= fs.open("")
  if g is IoError: show("open empty", g)
  h <= fs.syncDir("")
  if h is IoError: show("syncDir empty", h)
  n <= under[fs.under("d")]()
  f <= fs.open("d/f.txt")
  if f is IoError: return
  w <= f.writeAt(0, "x".bytes())
  if w is IoError: show("writeAt read-only", w)
  now f.close()
  r <= f.size()
  if r is IoError: show("size closed", r)
"#;

pub const HANDLES_EXPECTED: &str = "\
open missing: NotFoundError d/missing.txt / not found
open dir: IsDirError d / is a directory
open link: IsLinkError d/l / is a symbolic link
open slash: NotDirError d/f.txt/ / not a directory
open empty: NotFoundError  / the path is empty
syncDir empty: NotFoundError  / the path is empty
open outside: SandboxError ../outside.txt / permission denied
open inside missing: NotFoundError d/missing.txt / not found
open inside no parent: NotFoundError d/nodir/x.txt / not found
open inside dangling: SandboxError d/dangle / permission denied
open empty under: NotFoundError  / the path is empty
writeAt read-only: InvalidError null / the file handle is read-only
size closed: ClosedError null / the file handle is closed
";

/// Native only: the calls node has no implementation of yet
/// (`fs.tryLock`, `fs.realPath`, `fs.readLink`, `fs.readBytes`,
/// `fs.symlink`), each with an empty path too, with no narrowing and under
/// one; `fs.symlink`'s empty target too, which macOS's symlink(2) would
/// make a link to. Runs on Linux and on macOS on arm64.
pub const NATIVE: &str = r#"fn show(label: str, e: IoError):
  print(label + ": " + member(e) + " " + (e.path ?: "null") + " / " + e.message)

fn member(e: IoError) -> str:
  if e:
    | is OtherIoError: "OtherIoError"
    | is NotFoundError: "NotFoundError"
    | is ExistsError: "ExistsError"
    | is PermissionError: "PermissionError"
    | is SandboxError: "SandboxError"
    | is IsDirError: "IsDirError"
    | is NotDirError: "NotDirError"
    | is NotEmptyError: "NotEmptyError"
    | is IsLinkError: "IsLinkError"
    | is CrossDeviceError: "CrossDeviceError"
    | is UnsupportedError: "UnsupportedError"
    | is InvalidError: "InvalidError"
    | is TooLargeError: "TooLargeError"
    | is TimedOutError: "TimedOutError"
    | is RefusedError: "RefusedError"
    | is ClosedError: "ClosedError"
    | is UnreachableError: "UnreachableError"
    | is AddressInUseError: "AddressInUseError"
    | is HostNotFoundError: "HostNotFoundError"
    | is InvalidDataError: "InvalidDataError"
    | else: "another member"

fn narrowed[fs]() -> int:
  c <= fs.tryLock("d/nodir/x.lock")
  if c is IoError: show("inside tryLock no parent", c)
  e <= fs.tryLock("x.lock")
  if e is IoError: show("outside tryLock", e)
  f <= fs.realPath("d/missing")
  if f is IoError: show("inside realPath missing", f)
  g <= fs.realPath("d/dangle")
  if g is IoError: show("inside realPath dangling", g)
  h <= fs.readBytes("d/missing.txt")
  if h is IoError: show("inside readBytes missing", h)
  i <= fs.readTextStrict("")
  if i is IoError: show("under readText empty", i)
  j <= fs.symlink("", "d/to-nothing")
  if j is IoError: show("under symlink empty target", j)
  0

fn main[fs]():
  c <= fs.tryLock("nodir/x.lock")
  if c is IoError: show("tryLock no parent", c)
  e <= fs.tryLock("d")
  if e is IoError: show("tryLock dir", e)
  f <= fs.tryLock("")
  if f is IoError: show("tryLock empty", f)
  g <= fs.info("")
  if g is IoError: show("info empty", g)
  h <= fs.readTextStrict("")
  if h is IoError: show("readText empty", h)
  i <= fs.realPath("missing")
  if i is IoError: show("realPath missing", i)
  j <= fs.realPath("")
  if j is IoError: show("realPath empty", j)
  k <= fs.readLink("")
  if k is IoError: show("readLink empty", k)
  l <= fs.readBytes("")
  if l is IoError: show("readBytes empty", l)
  m <= fs.symlink("d/f.txt", "")
  if m is IoError: show("symlink empty link", m)
  o <= fs.symlink("", "to-nothing")
  if o is IoError: show("symlink empty target", o)
  p <= fs.readLink("to-nothing")
  if p is IoError: print("no link to nothing: " + member(p))
  if p is str: print("a link to nothing: " + p)
  n <= narrowed[fs.under("d")]()
"#;

pub const NATIVE_EXPECTED: &str = "\
tryLock no parent: NotFoundError nodir/x.lock / I/O failed
tryLock dir: IsDirError d / is a directory
tryLock empty: NotFoundError  / the path is empty
info empty: NotFoundError  / the path is empty
readText empty: NotFoundError  / the path is empty
realPath missing: NotFoundError missing / not found
realPath empty: NotFoundError  / the path is empty
readLink empty: NotFoundError  / the path is empty
readBytes empty: NotFoundError  / the path is empty
symlink empty link: NotFoundError  / the path is empty
symlink empty target: NotFoundError to-nothing / the path is empty
no link to nothing: NotFoundError
inside tryLock no parent: NotFoundError d/nodir/x.lock / I/O failed
outside tryLock: SandboxError x.lock / permission denied
inside realPath missing: NotFoundError d/missing / not found
inside realPath dangling: SandboxError d/dangle / permission denied
inside readBytes missing: NotFoundError d/missing.txt / not found
under readText empty: NotFoundError  / the path is empty
under symlink empty target: NotFoundError d/to-nothing / the path is empty
";

/// `fs.watch` and `fs.watch(path, recursive: true)`, natively and on node
/// (tests/node_io_error_kind.rs): a missing path, an empty one, a file
/// given `recursive:`, which watches the file, and under a narrowing a
/// path inside and one outside. Native watches on Linux and on macOS on
/// arm64.
pub const WATCH: &str = r#"fn show(label: str, e: IoError):
  print(label + ": " + member(e) + " " + (e.path ?: "null") + " / " + e.message)

fn member(e: IoError) -> str:
  if e:
    | is OtherIoError: "OtherIoError"
    | is NotFoundError: "NotFoundError"
    | is ExistsError: "ExistsError"
    | is PermissionError: "PermissionError"
    | is SandboxError: "SandboxError"
    | is IsDirError: "IsDirError"
    | is NotDirError: "NotDirError"
    | is NotEmptyError: "NotEmptyError"
    | is IsLinkError: "IsLinkError"
    | is CrossDeviceError: "CrossDeviceError"
    | is UnsupportedError: "UnsupportedError"
    | is InvalidError: "InvalidError"
    | is TooLargeError: "TooLargeError"
    | is TimedOutError: "TimedOutError"
    | is RefusedError: "RefusedError"
    | is ClosedError: "ClosedError"
    | is UnreachableError: "UnreachableError"
    | is AddressInUseError: "AddressInUseError"
    | is HostNotFoundError: "HostNotFoundError"
    | is InvalidDataError: "InvalidDataError"
    | else: "another member"

fn narrowed[fs]() -> int:
  a <= fs.watch("d/missing")
  if a is IoError: show("inside watch missing", a)
  b <= fs.watch("outside.txt")
  if b is IoError: show("outside watch", b)
  c <= fs.watch("..", recursive: true)
  if c is IoError: show("outside recursive watch", c)
  d <= fs.watch("d/f.txt")
  if d is Watch:
    print("inside watch: ok")
    now d.close()
  0

fn main[fs]():
  a <= fs.watch("missing")
  if a is IoError: show("watch missing", a)
  b <= fs.watch("")
  if b is IoError: show("watch empty", b)
  c <= fs.watch("missing", recursive: true)
  if c is IoError: show("recursive watch missing", c)
  d <= fs.watch("outside.txt", recursive: true)
  if d is Watch:
    print("recursive watch of a file: ok")
    now d.close()
  n <= narrowed[fs.under("d")]()
"#;

pub const WATCH_EXPECTED: &str = "\
watch missing: NotFoundError missing / file I/O failed
watch empty: NotFoundError  / the path is empty
recursive watch missing: NotFoundError missing / file I/O failed
recursive watch of a file: ok
inside watch missing: NotFoundError d/missing / file I/O failed
outside watch: SandboxError outside.txt / permission denied
outside recursive watch: SandboxError .. / permission denied
inside watch: ok
";

/// Native only, built with `--memory 16_mib`: a file past the memory budget
/// is `tooLarge` for `fs.readTextStrict` as for `fs.readBytes`.
pub const BUDGET: &str = r#"fn show(label: str, e: IoError):
  print(label + ": " + member(e) + " " + (e.path ?: "null") + " / " + e.message)

fn member(e: IoError) -> str:
  if e:
    | is OtherIoError: "OtherIoError"
    | is NotFoundError: "NotFoundError"
    | is ExistsError: "ExistsError"
    | is PermissionError: "PermissionError"
    | is SandboxError: "SandboxError"
    | is IsDirError: "IsDirError"
    | is NotDirError: "NotDirError"
    | is NotEmptyError: "NotEmptyError"
    | is IsLinkError: "IsLinkError"
    | is CrossDeviceError: "CrossDeviceError"
    | is UnsupportedError: "UnsupportedError"
    | is InvalidError: "InvalidError"
    | is TooLargeError: "TooLargeError"
    | is TimedOutError: "TimedOutError"
    | is RefusedError: "RefusedError"
    | is ClosedError: "ClosedError"
    | is UnreachableError: "UnreachableError"
    | is AddressInUseError: "AddressInUseError"
    | is HostNotFoundError: "HostNotFoundError"
    | is InvalidDataError: "InvalidDataError"
    | else: "another member"

fn main[fs]():
  t <= fs.readTextStrict("big.txt")
  if t is IoError: show("readText big", t)
  b <= fs.readBytes("big.txt")
  if b is IoError: show("readBytes big", b)
"#;

pub const BUDGET_EXPECTED: &str = "\
readText big: TooLargeError big.txt / file I/O failed
readBytes big: TooLargeError big.txt / out of memory budget
";

/// S1-01: every `fs` call that both targets run, given an empty path, with
/// no narrowing and under one: "the path is empty", a `NotFoundError`,
/// before the call reaches the file system, so a narrowing does not refuse
/// it; `fs.exists` is `false`; `rename`'s `to` counts as its `from` does,
/// and the error names `from`. `removeTree` gives a `TreeError`. NATIVE has
/// the calls node does not run.
pub const EMPTY: &str = r#"fn show(label: str, e: IoError):
  print(label + ": " + member(e) + " " + (e.path ?: "null") + " / " + e.message)

fn member(e: IoError) -> str:
  if e:
    | is OtherIoError: "OtherIoError"
    | is NotFoundError: "NotFoundError"
    | is ExistsError: "ExistsError"
    | is PermissionError: "PermissionError"
    | is SandboxError: "SandboxError"
    | is IsDirError: "IsDirError"
    | is NotDirError: "NotDirError"
    | is NotEmptyError: "NotEmptyError"
    | is IsLinkError: "IsLinkError"
    | is CrossDeviceError: "CrossDeviceError"
    | is UnsupportedError: "UnsupportedError"
    | is InvalidError: "InvalidError"
    | is TooLargeError: "TooLargeError"
    | is TimedOutError: "TimedOutError"
    | is RefusedError: "RefusedError"
    | is ClosedError: "ClosedError"
    | is UnreachableError: "UnreachableError"
    | is AddressInUseError: "AddressInUseError"
    | is HostNotFoundError: "HostNotFoundError"
    | is InvalidDataError: "InvalidDataError"
    | else: "another member"

fn calls[fs](where: str) -> int:
  a <= fs.readTextStrict("")
  if a is IoError: show(where + "readText", a)
  b <= fs.writeText("", "x")
  if b is IoError: show(where + "writeText", b)
  c <= fs.writeBytes("", "x".bytes())
  if c is IoError: show(where + "writeBytes", c)
  d <= fs.writeText("", "x", createNew: true)
  if d is IoError: show(where + "writeText createNew", d)
  e <= fs.appendText("", "x")
  if e is IoError: show(where + "appendText", e)
  f <= fs.info("")
  if f is IoError: show(where + "info", f)
  g <= fs.exists("")
  if g is IoError: show(where + "exists", g) else: print(where + "exists: " + g.text())
  h <= fs.list("")
  if h is IoError: show(where + "list", h)
  i <= fs.makeDir("", mode: 0o755)
  if i is IoError: show(where + "makeDir", i)
  j <= fs.chmod("", mode: 0o644)
  if j is IoError: show(where + "chmod", j)
  k <= fs.remove("")
  if k is IoError: show(where + "remove", k)
  l <= fs.removeDir("")
  if l is IoError: show(where + "removeDir", l)
  m <= fs.removeTree("")
  if m is TreeError: print(where + "removeTree: " + m.path + " / " + m.message)
  n <= fs.rename("", "d/f.txt")
  if n is IoError: show(where + "rename from", n)
  o <= fs.rename("d/f.txt", "")
  if o is IoError: show(where + "rename to", o)
  p <= fs.open("")
  if p is IoError: show(where + "open", p)
  q <= fs.syncDir("")
  if q is IoError: show(where + "syncDir", q)
  0

fn main[fs]():
  a <= calls("")
  b <= calls[fs.under("d")]("under ")
"#;

/// EMPTY's output: each call twice, the second time under `fs.under("d")`.
pub fn empty_expected() -> String {
    let lines = [
        "readText: NotFoundError  / the path is empty",
        "writeText: NotFoundError  / the path is empty",
        "writeBytes: NotFoundError  / the path is empty",
        "writeText createNew: NotFoundError  / the path is empty",
        "appendText: NotFoundError  / the path is empty",
        "info: NotFoundError  / the path is empty",
        "exists: false",
        "list: NotFoundError  / the path is empty",
        "makeDir: NotFoundError  / the path is empty",
        "chmod: NotFoundError  / the path is empty",
        "remove: NotFoundError  / the path is empty",
        "removeDir: NotFoundError  / the path is empty",
        "removeTree:  / the path is empty",
        "rename from: NotFoundError  / the path is empty",
        "rename to: NotFoundError d/f.txt / the path is empty",
        "open: NotFoundError  / the path is empty",
        "syncDir: NotFoundError  / the path is empty",
    ];
    let mut out = String::new();
    for prefix in ["", "under "] {
        for line in lines {
            out.push_str(&format!("{prefix}{line}\n"));
        }
    }
    out
}

/// S1-01: `proc.start`, `proc.output`, `net.unix` and `listen.unix`
/// given an empty path, with no narrowing and under one: "the path is
/// empty", a `NotFoundError`, as an `fs` call gives it, before the
/// runtime sees it, so `proc.only`, `net.onlyPath` and `listen.onlyPath`
/// do not refuse it. A bad `unset:` name is still the first refusal.
/// EMPTY_REDIRECT has the forms node does not run.
pub const EMPTY_PROGRAMS: &str = r#"fn show(label: str, e: IoError):
  print(label + ": " + member(e) + " " + (e.path ?: "null") + " / " + e.message)

fn member(e: IoError) -> str:
  if e:
    | is OtherIoError: "OtherIoError"
    | is NotFoundError: "NotFoundError"
    | is ExistsError: "ExistsError"
    | is PermissionError: "PermissionError"
    | is SandboxError: "SandboxError"
    | is IsDirError: "IsDirError"
    | is NotDirError: "NotDirError"
    | is NotEmptyError: "NotEmptyError"
    | is IsLinkError: "IsLinkError"
    | is CrossDeviceError: "CrossDeviceError"
    | is UnsupportedError: "UnsupportedError"
    | is InvalidError: "InvalidError"
    | is TooLargeError: "TooLargeError"
    | is TimedOutError: "TimedOutError"
    | is RefusedError: "RefusedError"
    | is ClosedError: "ClosedError"
    | is UnreachableError: "UnreachableError"
    | is AddressInUseError: "AddressInUseError"
    | is HostNotFoundError: "HostNotFoundError"
    | is InvalidDataError: "InvalidDataError"
    | else: "another member"

fn starts[proc](where: str) -> int:
  a <= proc.start("", args: [])
  if a is IoError: show(where + "start", a)
  b <= proc.start("", args: [], env: ["A=1"], detach: false)
  if b is IoError: show(where + "start detach", b)
  c <= proc.start("", args: [], unset: ["B"], cwd: "/")
  if c is IoError: show(where + "start cwd", c)
  d <= proc.start("", args: [], unset: ["A=B"])
  if d is IoError: show(where + "start bad unset", d)
  e <= proc.output("", args: [], timeout_ms: 5000)
  if e is IoError: show(where + "output", e)
  0

fn connects[net](where: str) -> int:
  s <= net.unix("")
  if s is IoError: show(where + "net.unix", s)
  0

fn listens[listen](where: str) -> int:
  l <= listen.unix("")
  if l is IoError: show(where + "listen.unix", l)
  0

fn main[proc, net, listen]():
  a <= starts("")
  b <= starts[proc.only("/bin/echo")]("only ")
  c <= connects("")
  d <= connects[net.onlyPath("x.sock")]("only ")
  e <= listens("")
  f <= listens[listen.onlyPath("x.sock")]("only ")
"#;

pub const EMPTY_PROGRAMS_EXPECTED: &str = r#"start: NotFoundError  / the path is empty
start detach: NotFoundError  / the path is empty
start cwd: NotFoundError  / the path is empty
start bad unset: InvalidError  / unset: "A=B" is not a variable name
output: NotFoundError  / the path is empty
only start: NotFoundError  / the path is empty
only start detach: NotFoundError  / the path is empty
only start cwd: NotFoundError  / the path is empty
only start bad unset: InvalidError  / unset: "A=B" is not a variable name
only output: NotFoundError  / the path is empty
net.unix: NotFoundError  / the path is empty
only net.unix: NotFoundError  / the path is empty
listen.unix: NotFoundError  / the path is empty
only listen.unix: NotFoundError  / the path is empty
"#;

/// Native only (node refuses these forms at compile time): `proc.start`'s
/// redirect and group forms and a `task` of it, given an empty path. The
/// redirect's file is never made.
pub const EMPTY_REDIRECT: &str = r#"fn show(label: str, e: IoError):
  print(label + ": " + member(e) + " " + (e.path ?: "null") + " / " + e.message)

fn member(e: IoError) -> str:
  if e:
    | is OtherIoError: "OtherIoError"
    | is NotFoundError: "NotFoundError"
    | is ExistsError: "ExistsError"
    | is PermissionError: "PermissionError"
    | is SandboxError: "SandboxError"
    | is IsDirError: "IsDirError"
    | is NotDirError: "NotDirError"
    | is NotEmptyError: "NotEmptyError"
    | is IsLinkError: "IsLinkError"
    | is CrossDeviceError: "CrossDeviceError"
    | is UnsupportedError: "UnsupportedError"
    | is InvalidError: "InvalidError"
    | is TooLargeError: "TooLargeError"
    | is TimedOutError: "TimedOutError"
    | is RefusedError: "RefusedError"
    | is ClosedError: "ClosedError"
    | is UnreachableError: "UnreachableError"
    | is AddressInUseError: "AddressInUseError"
    | is HostNotFoundError: "HostNotFoundError"
    | is InvalidDataError: "InvalidDataError"
    | else: "another member"

fn main[proc, fs, task]():
  r <= proc.start("", args: [], stdout: "out.txt")
  if r is IoError: show("start stdout", r)
  g <= proc.start("", args: [], group: true, unset: ["A"])
  if g is IoError: show("start group", g)
  b <= proc.start("", args: [], stdin: "missing.txt", unset: [""])
  if b is IoError: show("start bad unset", b)
  t = task proc.start("", args: [])
  v <= t
  if v is IoError: show("task start", v)
  e <= fs.exists("out.txt")
  if e is bool: print("out.txt: " + e.text())
"#;

pub const EMPTY_REDIRECT_EXPECTED: &str = r#"start stdout: NotFoundError  / the path is empty
start group: NotFoundError  / the path is empty
start bad unset: InvalidError  / unset: "" is not a variable name
task start: NotFoundError  / the path is empty
out.txt: false
"#;
