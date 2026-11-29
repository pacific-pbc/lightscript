//! The programs `lsc refactor rename` is tested on: tests/refactor_rename.rs
//! renames in them with lsc, and tests/compiler_lsc2_refactor.rs with lsc
//! and lsc2 both, to compare the two.

#![allow(dead_code)]

/// The root module of the geometry workspace, which imports `POINT`'s.
pub const MAIN: &str = "import geometry
import geometry.{area}

fn main[log]():
  p = geometry.Point(x: 2, y: 3)
  _ <= log.out(geometry.dot(p, p))
  _ <= log.out(area(4))
  _ <= log.out(p.x)
  _ <= log.out(f'${p.x} and ${geometry.dot(p, p)}')
  mut q = geometry.Point(...p, y: 9)
  now q.x = 4
  _ <= log.out(q.sum())
";

/// geometry/point.lsc of the geometry workspace.
pub const POINT: &str = "/// A point.
pub struct Point:
  x: int in -1000..1000
  y: int in -1000..1000

  fn sum(self) -> int:
    self.x.add(self.y, saturate)

/// The dot product: dot(a, b).
pub fn dot(a: Point, b: Point) -> int:
  (a.x * b.x).add(a.y * b.y, saturate).add(a.sum(), saturate)

pub fn area(side: int in 0..1000) -> int:
  side * side
";

/// A lone file with a function, and a local closure of another name.
pub const LONE: &str = "fn twice(n: int in 0..10) -> int: n * 2

fn main[log]():
  _ <= log.out(twice(3))
  helper = (n) => n + 1
  _ <= log.out(helper(1))
";

/// Two structs with a field of the same name.
pub const TWO_FIELDS: &str = "struct A:
  n: int in 0..10

struct B:
  n: int in 0..10

fn main[log]():
  a = A(n: 1)
  b = B(n: 2)
  _ <= log.out(a.n + b.n)
";

/// Types in a union, `is` tests and pipe cases.
pub const UNION: &str = "struct Circle:
  radius: int in 0..10

struct Square:
  side: int in 0..10

type Shape = Circle | Square

fn area(shape: Shape) -> int:
  if shape:
    | is Circle: 3 * shape.radius * shape.radius
    | is Square: shape.side * shape.side

fn main[log]():
  shapes: List<Shape> = [Circle(radius: 2), Square(side: 3)]
  for s in shapes:
    _ <= log.out(area(s))
    if s is Circle: _ <= log.out(\"round\")
";

/// An interface, and a struct that implements its method.
pub const INTERFACE: &str = "interface Shape:
  fn area(self) -> int

struct Sq impl Shape:
  side: int in 0..10

  fn area(self) -> int:
    self.side * self.side

fn main[log]():
  shapes: List<Shape> = [Sq(side: 2) as Shape]
  for s in shapes:
    _ <= log.out(s.area())
";

/// A `fits` test of an interface whose method a struct has.
pub const FITS: &str = "interface Sized:
  fn size(self) -> int

struct Box:
  n: int in 0..10

  fn size(self) -> int: self.n

fn main[log]():
  b = Box(n: 3)
  _ <= log.out(b fits Sized)
  _ <= log.out(b.size())
";

/// A struct that lsc's JSON codec encodes.
pub const JSON: &str = "import lsc/json

struct Config:
  name: str

fn main[log]() -> null | json.JsonError:
  text = json.encode<Config>(Config(name: \"a\"))
  _ <= log.out(text)
  null
";

/// A method lsc calls by name, `text`, and one it does not.
pub const BY_NAME: &str = "struct Purse:
  cents: int in 0..100

  fn text(self) -> str: \"$\" + self.cents.text()

  fn show(self) -> str: self.text()

fn main[log]():
  _ <= log.out(Purse(cents: 5).show())
";

/// A program that does not check.
pub const BROKEN: &str = "fn main[log]():\n  _ <= log.out(missing())\n\nfn twice(n: int) -> int: n\n";

/// A service, its field and its method.
pub const SERVICE: &str = "service Counter:
  let count: int in 0..1000 = 0

  fn add(n: int in 0..10) -> int:
    if count <= 990: now count = count + n
    count

fn main[log, task]():
  c = Counter()
  await c.add(3)
  n <= c.add(4)
  _ <= log.out(n)
";

/// A closure that nothing calls, which reads a field.
pub const CLOSURE: &str = "struct P:
  n: int in 0..10

fn main[log]():
  unused = (p) => p.n
  _ <= log.out(P(n: 1).n)
";

/// A package whose root does not import its module `tools`, which says
/// the name `util.twice` has.
pub const UNREACHED: [(&str, &str); 4] = [
    ("package.lsc", "Package(\n  name: \"me/app\"\n  version: \"0.1.0\"\n  capabilities: [log]\n)\n"),
    ("main.lsc", "import util\n\nfn main[log]():\n  _ <= log.out(util.twice(2))\n"),
    ("util/util.lsc", "pub fn twice(n: int in 0..10) -> int: n * 2\n"),
    ("tools/tool.lsc", "import util\n\nfn main[log]():\n  _ <= log.out(util.twice(3))\n"),
];

/// A function whose parameter takes its type's name, and reads it.
pub const SHADOWED_TYPE: &str = "struct Point:
  x: int in 0..10

fn pick(Point: Point, Dot: Point) -> int:
  Point.x

fn main[log]():
  _ <= log.out(pick(Point(x: 1), Point(x: 2)))
";

/// A struct with an `equals` method, which `==` calls, and another.
pub const EQUALS: &str = "struct P:
  n: int in 0..10

  fn equals(self, other: P) -> bool:
    true

  fn same(self, other: P) -> bool:
    false

fn main[log]():
  _ <= log.out(P(n: 1) == P(n: 2))
  _ <= log.out(P(n: 1).same(P(n: 2)))
";

/// `fits` tests against a struct and through an alias.
pub const FITS_STRUCT: &str = "struct A:
  x: int in 0..10

struct B:
  x: int in 0..10

interface HasX:
  x: int in 0..10

type Shape = HasX

fn main[log]():
  _ <= log.out(A(x: 1) fits B)
  _ <= log.out(A(x: 1) fits Shape)
";

/// A program renamed through a symbolic link to it.
pub const THROUGH_LINK: &str =
    "fn twice(n: int in 0..10) -> int:\n  n * 2\n\nfn main[log]():\n  _ <= log.out(twice(4))\n";

/// A type alias whose name a generic function's type parameter takes.
pub const TYPE_PARAMETER: &str = "type T = str

fn same<T>(x: T) -> T:
  x

fn main[log]():
  w: T = \"hi\"
  _ <= log.out(same(3))
  _ <= log.out(w)
";

/// A type alias, beside a generic struct whose type parameter is `T`.
pub const TO_TYPE_PARAMETER: &str = "type Word = str

struct Box<T>:
  value: T

fn main[log]():
  w: Word = \"hi\"
  _ <= log.out(Box(value: 3).value)
  _ <= log.out(w)
";

/// A service field's initializer whose closure has a parameter of a type's name.
pub const INITIALIZER: &str = "struct Point:
  n: int in 0..10

service Store:
  let result: Point = [Point(n: 2)].fold(Point(n: 1), (Point, Dot) => Point)

  fn read() -> int:
    result.n

fn main[log, task]():
  s = Store()
  n <= s.read()
  _ <= log.out(n)
";

/// An error `main` returns, and `debugText` of a struct.
pub const SHOWN_NAMES: &str = "error struct Failed:
  message: str
  code: int in 0..10

struct P:
  x: int in 0..10

fn main[log]() -> null | Failed:
  _ <= log.out(debugText(P(x: 1)))
  if P(x: 1).x == 2: return Failed(message: \"oops\", code: 1)
  null
";

/// An error without `message`, and `log.debug` of a struct.
pub const SHOWN_NAMES_2: &str = "error struct Other:
  code: int in 0..10

struct Q:
  y: int in 0..10

fn main[log]() -> null | Other:
  _ <= log.debug(Q(y: 1))
  if Q(y: 1).y == 2: return Other(code: 1)
  null
";

/// A program that imports a dependency whose generic function tests `fits`
/// against an interface the program's struct has the field of, at
/// `--dep dl=deps`.
pub const FITS_DEP: [(&str, &str); 2] = [
    (
        "app/main.lsc",
        "import dl/shapes

struct A:
  x: int in 0..10

fn main[log]():
  _ <= log.out(shapes.hasX(A(x: 1)))
",
    ),
    (
        "deps/shapes/shapes.lsc",
        "interface HasX:
  x: int in 0..10

pub fn hasX<T>(v: T) -> bool:
  v fits HasX
",
    ),
];

/// A program that does nothing.
pub const PASSES: &str = "fn main(): pass\n";

/// A type of cases only, and a union with cases beside a struct: each has
/// a holder named for it (`Code$`, `Reading$none$broken`), which moves with
/// the type. Both were refused as "a name here would refer to something
/// else" until the rename mapped the holder too (`PacketCode` to `FileReadCode`).
pub const CASES: &str = "type Code = (
  .one
  | .two
)

struct Level:
  value: int

type Reading = Level | .none | .broken

error struct Problem:
  code: Code

fn shown(r: Reading) -> str:
  if r:
    | is Level: r.value.text()
    | == .none: \"none\"
    | == .broken: \"broken\"

fn main[log]():
  p = Problem(code: Code.two)
  _ <= log.out(if p.code == .one: \"one\" else: \"two\")
  _ <= log.out(shown(Reading.none))
  _ <= log.out(shown(Level(value: 3)))
";

/// A folder whose test file uses the type: a rename of the folder renames
/// the test file too, as `lsc build --tests` reads the folder, so `lsc
/// test` still passes. Before, the test file was left out ("is not part
/// of the program renamed"), and once the rest was renamed no second
/// rename could reach it (privateio.test.lsc).
pub const FOLDER_MAIN: &str = "fn main[log]():\n  _ <= log.out(label(.one))\n";

pub const FOLDER_CODES: &str =
    "type Code = .one | .two\n\nfn label(c: Code) -> str:\n  if c == .one: \"one\" else: \"two\"\n";

pub const FOLDER_TEST: &str = "import lsc/testing.{expectEqual}\n\ndescribe \"labels\":\n  it \"names each code\":\n    c: Code = .two\n    expectEqual(label(c), \"two\")!\n";

/// Types of cases: `Packet`'s `.changed` built, compared, matched in a
/// pipe-case arm and named as `Packet.changed`; a `.too_large` in both
/// `Shared` and `Packet`; and `Mixed`, a union with a case and another
/// type.
pub const CASES_RENAME: &str = "type Shared = (\n  .too_large\n  | .closed\n)\n\ntype Packet = (\n  .unavailable\n  | .changed\n  | .too_large\n)\n\ntype Mixed = (\n  Shared\n  | .extra\n)\n\nfn mixed() -> Mixed: .extra\n\nstruct Problem:\n  code: Packet\n\nfn label(p: Problem) -> str:\n  if p.code:\n    | == .changed: \"changed\"\n    | == .too_large: \"large\"\n    | else: \"other\"\n\nfn shared() -> Shared: .too_large\n\nfn main[log]():\n  a = Problem(code: .changed)\n  b = Problem(code: Packet.changed)\n  _ <= log.out(label(a))\n  _ <= log.out(a.code == .changed)\n  _ <= log.out(label(Problem(code: .too_large)))\n  _ <= log.out(b.code == Packet.changed)\n  _ <= log.out(shared() == .too_large)\n  _ <= log.out(mixed() == .extra)\n";

/// A type of cases that `json.encode` writes, as its cases' names.
pub const CASES_JSON: &str = "import lsc/json\n\ntype Code = .one | .two\n\nstruct Doc:\n  code: Code\n\nfn main[log]():\n  text = json.encode<Doc>(Doc(code: .one))\n  if text is str: _ <= log.out(text)\n";

/// Constants: one another's value reads, a comparison and a print.
pub const CONSTS: &str = "const limit = 3\nconst twice_limit = limit * 2\n\nfn under(n: int) -> bool: n < limit\n\nfn main[log]():\n  _ <= log.out(under(2))\n  _ <= log.out(twice_limit)\n  _ <= log.out(limit)\n";

/// A constant used as a range type's bound, which a rename refuses.
pub const CONST_BOUND: &str =
    "const top = 9\n\nfn small(n: int in 0..top) -> int: n\n\nfn main[log]():\n  _ <= log.out(small(2))\n";

/// A module's `pub` constant, read as `util.width` from the root.
pub const CONST_UTIL: &str = "pub const width = 4\n\npub fn wide(n: int) -> bool: n > width\n";

pub const CONST_MAIN: &str =
    "import util\n\nfn main[log]():\n  _ <= log.out(util.width)\n  _ <= log.out(util.wide(5))\n";

/// A method and a function that take a block, which the check inlines
/// and leaves out of its program, and `spare`, a block function that
/// nothing calls, the one use of `base`.
pub const BLOCKS: &str = "struct Kids<M>:\n  items: List<M>\n\n  fn grow(\n    self\n    by: int in 0..10 = 1\n    body: (.Kids<M>) -> List<int> = []\n  ) -> int:\n    self.items.length() + by + body(self).length()\n\nfn each(xs: List<int>, body: (int) -> int) -> List<int>:\n  [for x in xs: body(x).add(base(), saturate)]\n\nfn base() -> int: 1\n\nfn spare(xs: List<int>, body: (int) -> int) -> int:\n  base().add(xs.length(), saturate)\n\nfn main[log]():\n  k: Kids<int> = Kids(items: [1])\n  _ <= log.out(k.grow(by: 2))\n  got = each([1, 2]): n => n.add(1, saturate)\n  _ <= log.out(got.length())\n";

/// A folder's `main`, with a test file beside it.
pub const FOLDER_MAIN_ONLY: &str = "fn helper() -> int: 1\n\nfn main[log]():\n  _ <= log.out(helper())\n";

pub const FOLDER_MAIN_TEST: &str = "import lsc/testing.{expectEqual}\n\ndescribe \"helper\":\n  it \"is one\":\n    expectEqual(helper(), 1)!\n";

/// A folder's `main` after a method named `main`, with a test file beside
/// it: the refusal names the top-level `main`, not the method.
pub const FOLDER_MAIN_METHOD: &str = "struct Box:\n  n: int\n\n  fn main(self) -> int: self.n\n\nfn helper() -> int: 1\n\nfn main[log]():\n  _ <= log.out(helper())\n  _ <= log.out(Box(n: 2).main())\n";

/// A folder with a test file whose root module has no `fn main`, and a
/// module, `util`, that has one.
pub const FOLDER_NO_MAIN: &str = "import util\n\nfn helper() -> int: util.main()\n";

pub const FOLDER_NO_MAIN_UTIL: &str = "pub fn main() -> int: 1\n";

/// A package declaration in a file named exactly `.test.lsc`, which the
/// loader reads as source, not as a test file, and the tests program's
/// use of it.
pub const PKG_BARE_TEST_NAME: &str = "pub fn triple(n: int) -> int: n.mul(3, saturate)\n";

pub const PKG_TESTS_TRIPLE: &str = "import pk\n\nfn main[log]():\n  _ <= log.out(pk.triple(2))\n";

/// A module's constants read through each import form: by name
/// (`import util.{width}`), through `as` (`u.width`), and in another
/// constant's value (`u.width * 3`); and a parameter that shadows the
/// root's own constant `limit`.
pub const CONST_FORMS_MAIN: &str = "import util.{width}\nimport util as u\n\nconst triple = u.width * 3\n\nconst limit = 2\n\nfn shadowed(limit: int in 0..10) -> int: limit\n\nfn main[log]():\n  _ <= log.out(width)\n  _ <= log.out(u.width)\n  _ <= log.out(triple)\n  _ <= log.out(u.double_width)\n  _ <= log.out(shadowed(1))\n  _ <= log.out(limit)\n";

pub const CONST_FORMS_UTIL: &str = "pub const width = 4\n\npub const double_width = width * 2\n";

/// A package, `demo/pk`, and its own tests program in `tests/`, which takes
/// it as the dependency `pk` (as lib/ot/tests and lib/flags/tests do).
pub const PKG_MANIFEST: &str =
    "Package(\n  name: \"demo/pk\"\n  version: \"0.1.0\"\n  capabilities: []\n  deps: []\n)\n";

pub const PKG_LOCK: &str = "# package.lock: written by lsc pkg; do not edit\n";

pub const PKG_SOURCE: &str =
    "pub fn double(n: int) -> int: n.add(n, saturate)\n\npub fn quad(n: int) -> int: double(double(n))\n";

pub const PKG_TESTS_MANIFEST: &str = "Package(\n  name: \"demo/pk_tests\"\n  version: \"0.1.0\"\n  capabilities: [log]\n  deps: [Dep(name: \"pk\", path: \"..\")]\n)\n";

pub const PKG_TESTS_LOCK: &str = "# package.lock: written by lsc pkg; do not edit\n\ndemo/pk path ..\n  tree   sha256:0000000000000000000000000000000000000000000000000000000000000000\n  caps   -\n";

pub const PKG_TESTS_MAIN: &str =
    "import pk\n\nfn main[log]():\n  _ <= log.out(pk.double(3))\n  _ <= log.out(pk.quad(1))\n";

/// The package's own test file, which declares a helper only it uses.
pub const PKG_TEST_FILE: &str = "fn helper() -> int: 2\n\ndescribe \"pk\":\n  it \"doubles\":\n    _ = double(1).add(helper(), saturate)\n";

/// A tests program that imports `double` by name and declares its own
/// `twice`, so renaming `double` to `twice` cannot check there.
pub const PKG_TESTS_CLASH: &str = "import pk.{double}\n\nfn twice(n: int) -> int: n\n\nfn main[log]():\n  _ <= log.out(double(3))\n  _ <= log.out(twice(1))\n";

/// A tests program that does not import the package.
pub const PKG_TESTS_APART: &str = "fn main[log]():\n  _ <= log.out(1)\n";

/// The package with a struct, and a tests program that alone prints it
/// with `log.debug`.
pub const PKG_SOURCE_BOX: &str = "pub fn double(n: int) -> int: n.add(n, saturate)\n\npub fn quad(n: int) -> int: double(double(n))\n\npub struct Box:\n  n: int\n";

pub const PKG_TESTS_SHOW: &str =
    "import pk\n\nfn main[log]():\n  _ <= log.debug(pk.Box(n: 1))\n  _ <= log.out(pk.double(3))\n";

/// The package with a submodule, `sub`, which its root uses, and a tests
/// program that imports the submodule.
pub const PKG_SOURCE_SUB: &str = "import sub\n\npub fn double(n: int) -> int: n.add(n, saturate)\n\npub fn quad(n: int) -> int: double(double(n))\n\npub fn six() -> int: sub.more(5)\n";

pub const PKG_SUB: &str = "pub fn more(n: int) -> int: n.add(1, saturate)\n";

pub const PKG_TESTS_SUB: &str = "import pk/sub\n\nfn main[log]():\n  _ <= log.out(sub.more(5))\n";

/// The package's own test file, which alone imports the submodule `sub`.
pub const PKG_TEST_FILE_SUB: &str =
    "import sub\n\ndescribe \"pk\":\n  it \"adds\":\n    _ = sub.more(double(1))\n";

/// The rename sweep's three missed uses: a field's default that calls a
/// struct (`Faults()`), a field named after a spread from a call
/// (`Setup(...setup(), b: 5)`, which the check makes a call of a helper),
/// and a method call's type argument (`json.decode<File>`).
pub const MISSED_USES: &str = "import lsc/json\n\nstruct Faults:\n  n: int in 0..10 = 0\n\nstruct Purse:\n  faults: Faults = Faults()\n\nstruct Setup:\n  a: int in 0..10 = 1\n  b: int in 0..10 = 2\n\nstruct File:\n  name: str\n\nfn setup() -> Setup: Setup()\n\nfn main[log]() -> null | json.DecodeError:\n  x = Purse()\n  _ <= log.out(x.faults.n)\n  s = Setup(...setup(), b: 5)\n  _ <= log.out(s.b)\n  f = json.decode<File>(\"{\\\"name\\\": \\\"a\\\"}\")!\n  _ <= log.out(f.name)\n";

/// Two modules named `util`, one imported by name (`import a/util.{x}`),
/// which binds no `util`, and one whole (`import b/util`); both declare
/// `y`, read as `util.y`.
pub const TWO_UTILS_MAIN: &str =
    "import a/util.{x}\nimport b/util\n\nfn main[log]():\n  _ <= log.out(x)\n  _ <= log.out(util.y)\n";

pub const TWO_UTILS_A: &str = "pub const x = 1\n\npub const y = 2\n";

pub const TWO_UTILS_B: &str = "pub const y = 3\n";

/// A struct of another module as a typed JSON call's type argument, both
/// as `m.File` and as `File` through `import m.{File}`.
pub const TYPE_ARG_MAIN: &str = "import lsc/json\nimport m\nimport m.{File}\n\nfn main[log]():\n  a = json.decode<m.File>(\"{\\\"name\\\": \\\"a\\\"}\")\n  if a is m.File: _ <= log.out(a.name)\n  b = json.decode<File>(\"{\\\"name\\\": \\\"b\\\"}\")\n  if b is File: _ <= log.out(b.name)\n";

pub const TYPE_ARG_M: &str = "pub struct File:\n  name: str\n";
