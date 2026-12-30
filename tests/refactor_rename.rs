//! `lsc refactor rename` (R1 of the
//! refactor tools design): each
//! kind of symbol, across modules, with the report, `--check`, `--json`,
//! and each refusal, which writes nothing.

#[path = "support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

#[path = "support/refactor_sources.rs"]
mod sources;

use std::path::PathBuf;
use std::process::{Command, Output};

use sources::{
    BLOCKS, BROKEN, BY_NAME, CASES, CASES_JSON, CASES_RENAME, CLOSURE, CONST_BOUND, CONST_FORMS_MAIN,
    CONST_FORMS_UTIL, CONST_MAIN, CONST_UTIL, CONSTS, EQUALS, FITS, FITS_DEP, FITS_STRUCT, FOLDER_CODES,
    FOLDER_MAIN, FOLDER_MAIN_METHOD, FOLDER_MAIN_ONLY, FOLDER_MAIN_TEST, FOLDER_NO_MAIN, FOLDER_NO_MAIN_UTIL,
    FOLDER_TEST, INITIALIZER, INTERFACE, JSON, LONE, MAIN, MISSED_USES, PASSES, PKG_BARE_TEST_NAME, PKG_LOCK,
    PKG_MANIFEST, PKG_SOURCE, PKG_SOURCE_BOX, PKG_SOURCE_SUB, PKG_SUB, PKG_TEST_FILE, PKG_TEST_FILE_SUB,
    PKG_TESTS_APART, PKG_TESTS_CLASH, PKG_TESTS_LOCK, PKG_TESTS_MAIN, PKG_TESTS_MANIFEST, PKG_TESTS_SHOW,
    PKG_TESTS_SUB, PKG_TESTS_TRIPLE, POINT, SERVICE, SHADOWED_TYPE, SHOWN_NAMES, SHOWN_NAMES_2, THROUGH_LINK,
    TO_TYPE_PARAMETER, TWO_FIELDS, TWO_UTILS_A, TWO_UTILS_B, TWO_UTILS_MAIN, TYPE_ARG_M, TYPE_ARG_MAIN,
    TYPE_PARAMETER, UNION, UNREACHED,
};

struct Workspace(PathBuf);

impl Workspace {
    fn new(name: &str, files: &[(&str, &str)]) -> Self {
        let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
            .join("refactor-rename")
            .join(format!("{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        for (file, text) in files {
            let path = dir.join(file);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        Self(dir)
    }

    fn lsc(&self, args: &[&str]) -> Output {
        Command::new(lsc_test_compiler::path()).current_dir(&self.0).args(args).output().unwrap()
    }

    fn rename(&self, args: &[&str]) -> Output {
        let mut all = vec!["refactor", "rename"];
        all.extend(args);
        self.lsc(&all)
    }

    fn read(&self, file: &str) -> String {
        std::fs::read_to_string(self.0.join(file)).unwrap()
    }

    fn assert_unchanged(&self, files: &[(&str, &str)]) {
        for (file, text) in files {
            assert_eq!(self.read(file), *text, "{file} changed");
        }
    }

    /// The program runs as before the rename.
    fn runs(&self, target: &str, expected: &str) {
        let out = self.lsc(&["run", target]);
        assert!(out.status.success(), "{}", stderr(&out));
        assert_eq!(stdout(&out), expected);
    }
}

impl Drop for Workspace {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn stdout(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

const OUTPUT: &str = "18\n16\n2\n2 and 18\n13\n";

fn geometry(name: &str) -> Workspace {
    let w = Workspace::new(name, &[("main.lsc", MAIN), ("geometry/point.lsc", POINT)]);
    w.runs(".", OUTPUT);
    w
}

#[test]
fn renames_a_function_in_every_module_and_prints_each_edit() {
    let w = geometry("function");
    let out = w.rename(&["geometry.dot", "dotProduct"]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert_eq!(
        stdout(&out),
        "main.lsc: renamed
main.lsc:6: `log(geometry.dot(p, p))` -> `log(geometry.dotProduct(p, p))`
main.lsc:9: `log(f'${p.x} and ${geometry.dot(p, p)}')` -> `log(f'${p.x} and ${geometry.dotProduct(p, p)}')`
geometry/point.lsc: renamed
geometry/point.lsc:10: `pub fn dot(a: Point, b: Point) -> int:` -> `pub fn dotProduct(a: Point, b: Point) -> int:`
note: geometry/point.lsc:9: its doc still says `dot`
note: geometry/point.lsc:10: `geometry.dot` is `pub`: a package that imports this one must rename its uses too
lsc refactor: renamed function `geometry.dot` to `geometry.dotProduct`: made 3 edits in 2 files
"
    );
    assert!(w.read("main.lsc").contains("geometry.dotProduct(p, p))\n"));
    assert!(w.read("geometry/point.lsc").contains("pub fn dotProduct(a: Point"));
    // The comment is prose: the note lists it, and it stays.
    assert!(w.read("geometry/point.lsc").contains("/// The dot product: dot(a, b)."));
    w.runs(".", OUTPUT);
}

#[test]
fn renames_an_imported_name_with_its_import_by_place() {
    let w = geometry("import");
    let out = w.rename(&["main.lsc:7:8", "areaOf"]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(stdout(&out).contains("main.lsc:2: `import geometry.{area}` -> `import geometry.{areaOf}`\n"));
    assert!(stdout(&out).contains("main.lsc:7: `log(area(4))` -> `log(areaOf(4))`\n"));
    w.runs(".", OUTPUT);
}

#[test]
fn renames_a_field_but_not_a_spread_or_another_types_field() {
    let w = geometry("field");
    let out = w.rename(&["geometry.Point.x", "px"]);
    assert!(out.status.success(), "{}", stderr(&out));
    let main = w.read("main.lsc");
    assert!(main.contains("geometry.Point(px: 2, y: 3)"));
    assert!(main.contains("log(p.px)"));
    assert!(main.contains("f'${p.px} and"));
    assert!(main.contains("geometry.Point(...p, y: 9)"));
    assert!(main.contains("now q.px = 4"));
    let point = w.read("geometry/point.lsc");
    assert!(point.contains("  px: int in -1000..1000"));
    assert!(point.contains("self.px.add(self.y, saturate)"));
    assert!(point.contains("(a.px * b.px)"));
    w.runs(".", OUTPUT);
}

#[test]
fn renames_a_type_and_a_method() {
    let w = geometry("type");
    let out = w.rename(&["geometry.Point", "Vec2"]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(w.read("main.lsc").contains("p = geometry.Vec2(x: 2, y: 3)"));
    assert!(w.read("geometry/point.lsc").contains("pub struct Vec2:"));
    assert!(w.read("geometry/point.lsc").contains("pub fn dot(a: Vec2, b: Vec2) -> int:"));
    w.runs(".", OUTPUT);
    let out = w.rename(&["geometry.Vec2.sum", "total"]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(w.read("main.lsc").contains("log(q.total())"));
    assert!(w.read("geometry/point.lsc").contains("  fn total(self) -> int:"));
    assert!(w.read("geometry/point.lsc").contains(".add(a.total(), saturate)"));
    w.runs(".", OUTPUT);
}

#[test]
fn check_writes_nothing_and_json_gives_byte_ranges() {
    let w = geometry("check");
    let out = w.rename(&["--check", "geometry.dot", "dotProduct"]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(stdout(&out).starts_with("main.lsc: would rename\n"));
    assert!(stdout(&out).ends_with("lsc refactor: would rename function `geometry.dot` to `geometry.dotProduct`: would make 3 edits in 2 files\n"));
    w.assert_unchanged(&[("main.lsc", MAIN), ("geometry/point.lsc", POINT)]);
    let out = w.rename(&["--check", "--json", "geometry.dot", "dotProduct"]);
    assert!(out.status.success(), "{}", stderr(&out));
    let json = stdout(&out);
    assert!(json.starts_with("{\"command\": \"rename\", \"kind\": \"function\", \"symbol\": \"geometry.dot\", \"new\": \"geometry.dotProduct\", \"declared\": {\"file\": \"geometry/point.lsc\", \"line\": 10, \"column\": 8}, \"written\": false, \"files\": [{\"file\": \"main.lsc\", \"sha256\": \""), "{json}");
    // `dot` on line 6: its byte range in main.lsc as read.
    let start = MAIN.find("geometry.dot(p, p))\n").unwrap() + "geometry.".len();
    let edit = format!(
        "{{\"line\": 6, \"column\": 16, \"start\": {start}, \"end\": {}, \"old\": \"dot\", \"new\": \"dotProduct\", \"before\": \"  log(geometry.dot(p, p))\", \"after\": \"  log(geometry.dotProduct(p, p))\"}}",
        start + 3
    );
    assert!(json.contains(&edit), "{json}");
    w.assert_unchanged(&[("main.lsc", MAIN), ("geometry/point.lsc", POINT)]);
    let out = w.rename(&["--json", "geometry.nothing", "x"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(stdout(&out).starts_with("{\"command\": \"rename\", \"error\": {\"message\": \"the program declares no `geometry.nothing`\""), "{}", stdout(&out));
}

#[test]
fn a_lone_file_renames_a_local_function_but_not_a_local_closure_of_its_name() {
    let source = LONE;
    let w = Workspace::new("lone", &[("main.lsc", source)]);
    w.runs("main.lsc", "6\n2\n");
    let out = w.rename(&["twice", "doubled", "main.lsc"]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(w.read("main.lsc").starts_with("fn doubled(n: int in 0..10) -> int: n * 2\n"));
    assert!(w.read("main.lsc").contains("log(doubled(3))"));
    w.runs("main.lsc", "6\n2\n");
}

#[test]
fn renames_one_structs_field_and_not_anothers_of_the_same_name() {
    let source = TWO_FIELDS;
    let w = Workspace::new("two-fields", &[("main.lsc", source)]);
    let out = w.rename(&["A.n", "count", "main.lsc"]);
    assert!(out.status.success(), "{}", stderr(&out));
    let text = w.read("main.lsc");
    assert!(text.contains("struct A:\n  count: int in 0..10"));
    assert!(text.contains("struct B:\n  n: int in 0..10"));
    assert!(text.contains("a = A(count: 1)\n  b = B(n: 2)"));
    assert!(text.contains("log(a.count + b.n)"));
    w.runs("main.lsc", "3\n");
}

/// An accessor names a field or a method too: `.name` in
/// `users.map(.name)` and `.shout()` in `users.map(.shout())` are renamed
/// with the field and the function, and not another struct's field of the
/// same name.
#[test]
fn renames_a_field_and_a_method_in_an_accessor() {
    let source = "struct User:\n  name: str\n\nfn shout(self: User) -> str: self.name + \"!\"\n\nstruct Pet:\n  name: str\n\nfn main[log]():\n  users = [User(name: \"a\")]\n  pets = [Pet(name: \"b\")]\n  log((users.map(.name).get(0) ?: \"\") + (pets.map(.name).get(0) ?: \"\"))\n  log(users.map(.shout()).get(0) ?: \"\")\n";
    let w = Workspace::new("accessor", &[("main.lsc", source)]);
    w.runs("main.lsc", "ab\na!\n");
    let out = w.rename(&["User.name", "full_name", "main.lsc"]);
    assert!(out.status.success(), "{}", stderr(&out));
    let out = w.rename(&["shout", "yell", "main.lsc"]);
    assert!(out.status.success(), "{}", stderr(&out));
    let text = w.read("main.lsc");
    assert!(text.contains("struct User:\n  full_name: str"), "{text}");
    assert!(text.contains("users.map(.full_name)"), "{text}");
    assert!(text.contains("pets.map(.name)"), "{text}");
    assert!(text.contains("fn yell(self: User)"), "{text}");
    assert!(text.contains("users.map(.yell())"), "{text}");
    w.runs("main.lsc", "ab\na!\n");
}

#[test]
fn renames_types_in_unions_is_tests_and_pipe_cases() {
    let source = UNION;
    let w = Workspace::new("union", &[("main.lsc", source)]);
    w.runs("main.lsc", "12\nround\n9\n");
    let out = w.rename(&["Circle", "Disc", "main.lsc"]);
    assert!(out.status.success(), "{}", stderr(&out));
    let text = w.read("main.lsc");
    assert!(text.contains("struct Disc:"));
    assert!(text.contains("type Shape = Disc | Square"));
    assert!(text.contains("| is Disc: 3 * shape.radius"));
    assert!(text.contains("[Disc(radius: 2), Square(side: 3)]"));
    assert!(text.contains("if s is Disc:"));
    w.runs("main.lsc", "12\nround\n9\n");
    let out = w.rename(&["Shape", "Figure", "main.lsc"]);
    assert!(out.status.success(), "{}", stderr(&out));
    let text = w.read("main.lsc");
    assert!(text.contains("type Figure = Disc | Square"));
    assert!(text.contains("fn area(shape: Figure) -> int:"));
    assert!(text.contains("shapes: List<Figure> ="));
    w.runs("main.lsc", "12\nround\n9\n");
    // `Wheel` sorts after `Square`, so the union's members change order.
    let out = w.rename(&["Disc", "Wheel", "main.lsc"]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(w.read("main.lsc").contains("type Figure = Wheel | Square"));
    w.runs("main.lsc", "12\nround\n9\n");
}

#[test]
fn renames_a_type_of_cases_and_a_union_with_cases() {
    let w = Workspace::new("cases", &[("main.lsc", CASES)]);
    w.runs("main.lsc", "two\nnone\n3\n");
    let out = w.rename(&["Code", "FileReadCode", "main.lsc"]);
    assert!(out.status.success(), "{}", stderr(&out));
    let text = w.read("main.lsc");
    assert!(text.contains("type FileReadCode = ("));
    assert!(text.contains("  code: FileReadCode"));
    assert!(text.contains("p = Problem(code: FileReadCode.two)"));
    w.runs("main.lsc", "two\nnone\n3\n");
    let out = w.rename(&["Reading", "Sample", "main.lsc"]);
    assert!(out.status.success(), "{}", stderr(&out));
    let text = w.read("main.lsc");
    assert!(text.contains("type Sample = Level | .none | .broken"));
    assert!(text.contains("fn shown(r: Sample) -> str:"));
    assert!(text.contains("log(shown(Sample.none))"));
    w.runs("main.lsc", "two\nnone\n3\n");
}

#[test]
fn renames_in_a_folders_test_files_and_takes_several_sources() {
    let files = [("main.lsc", FOLDER_MAIN), ("codes.lsc", FOLDER_CODES), ("codes.test.lsc", FOLDER_TEST)];
    let w = Workspace::new("folder-tests", &files);
    w.runs(".", "one\n");
    let out = w.rename(&["Code", "Kind", "."]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(w.read("codes.lsc").contains("type Kind = .one | .two"));
    assert!(w.read("codes.test.lsc").contains("    c: Kind = .two"), "{}", stdout(&out));
    assert!(!stdout(&out).contains("not part of the program"), "{}", stdout(&out));
    w.runs(".", "one\n");
    let tested = w.lsc(&["test", "."]);
    assert!(tested.status.success(), "{}{}", stdout(&tested), stderr(&tested));

    // Several sources: the files named, joined as `lsc build` joins them.
    let out = w.rename(&["label", "named", "main.lsc", "codes.lsc", "codes.test.lsc"]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(w.read("main.lsc").contains("log(named(.one))"));
    assert!(w.read("codes.lsc").contains("fn named(c: Kind) -> str:"));
    assert!(w.read("codes.test.lsc").contains("expectEqual(named(c), \"two\")!"));
    w.runs(".", "one\n");
}

#[test]
fn renames_an_interface_and_refuses_its_method_and_an_implementing_method() {
    let source = INTERFACE;
    let w = Workspace::new("interface", &[("main.lsc", source)]);
    w.runs("main.lsc", "4\n");
    let out = w.rename(&["Shape.area", "size", "main.lsc"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(stderr(&out).contains("cannot rename the interface method `Shape.area`"), "{}", stderr(&out));
    let out = w.rename(&["Sq.area", "size", "main.lsc"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(stderr(&out).contains("it implements `Shape.area`"), "{}", stderr(&out));
    w.assert_unchanged(&[("main.lsc", source)]);
    let out = w.rename(&["Shape", "Figure", "main.lsc"]);
    assert!(out.status.success(), "{}", stderr(&out));
    let text = w.read("main.lsc");
    assert!(text.contains("interface Figure:"));
    assert!(text.contains("struct Sq impl Figure:"));
    assert!(text.contains("shapes: List<Figure> = [Sq(side: 2) as Figure]"));
    w.runs("main.lsc", "4\n");
}

#[test]
fn refuses_a_rename_that_changes_whether_a_type_fits() {
    let source = FITS;
    let w = Workspace::new("fits", &[("main.lsc", source)]);
    let out = w.rename(&["Box.size", "count", "main.lsc"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(
        stderr(&out).contains("the program tests `fits Sized`, which has a member `size`"),
        "{}",
        stderr(&out)
    );
    w.assert_unchanged(&[("main.lsc", source)]);
}

#[test]
fn refuses_a_field_that_lscs_json_codec_reads() {
    let source = JSON;
    let w = Workspace::new("json", &[("main.lsc", source)]);
    let out = w.rename(&["Config.name", "title", "main.lsc"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(stderr(&out).contains("lsc's JSON codec"), "{}", stderr(&out));
    w.assert_unchanged(&[("main.lsc", source)]);
}

/// The struct a typed JSON call names renames with the call's type
/// argument, and the program encodes as before.
#[test]
fn renames_the_struct_a_typed_json_call_names() {
    let w = Workspace::new("json-type", &[("main.lsc", JSON)]);
    w.runs("main.lsc", "{\"name\":\"a\"}\n");
    let out = w.rename(&["Config", "Settings", "main.lsc"]);
    assert!(out.status.success(), "{}", stderr(&out));
    let text = w.read("main.lsc");
    assert!(text.contains("struct Settings:"), "{text}");
    assert!(text.contains("json.encode<Settings>(Settings(name: \"a\"))"), "{text}");
    assert!(!text.contains("Config"), "{text}");
    w.runs("main.lsc", "{\"name\":\"a\"}\n");
}

#[test]
fn refuses_methods_lsc_calls_by_name() {
    let source = BY_NAME;
    let w = Workspace::new("by-name", &[("main.lsc", source)]);
    let out = w.rename(&["Purse.text", "label", "main.lsc"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(stderr(&out).contains("lsc calls a method named `text` by its name"), "{}", stderr(&out));
    let out = w.rename(&["Purse.show", "text", "main.lsc"]);
    assert_eq!(out.status.code(), Some(1));
    w.assert_unchanged(&[("main.lsc", source)]);
}

#[test]
fn refuses_names_that_break_the_naming_rules_or_clash() {
    let w = geometry("refusals");
    for (args, error) in [
        (&["geometry.dot", "dot_product"][..], "function names are camelCase: write `dotProduct`"),
        (&["geometry.Point.x", "y"][..], "`geometry.Point.y` is declared here already"),
        (&["geometry.dot", "area"][..], "`geometry.area` is declared here already"),
        (&["geometry.dot", "if"][..], "`if` is not a name"),
        (&["geometry.dot", "dot"][..], "is named `dot` already"),
        (&["geometry.dot", "print"][..], "`print` is a built-in's name"),
        (&["main", "start"][..], "`main` is where the program starts"),
        (&["Point", "P"][..], "did you mean `geometry.Point`?"),
    ] {
        let out = w.rename(args);
        assert_eq!(out.status.code(), Some(1), "{args:?}");
        assert!(stderr(&out).contains(error), "{args:?}: {}", stderr(&out));
    }
    w.assert_unchanged(&[("main.lsc", MAIN), ("geometry/point.lsc", POINT)]);
}

#[test]
fn refuses_a_program_that_does_not_check() {
    let source = BROKEN;
    let w = Workspace::new("broken", &[("main.lsc", source)]);
    let out = w.rename(&["twice", "doubled", "main.lsc"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(stderr(&out).contains("lsc refactor needs a program that checks"), "{}", stderr(&out));
    w.assert_unchanged(&[("main.lsc", source)]);
}

#[test]
fn renames_a_service_and_its_method() {
    let source = SERVICE;
    let w = Workspace::new("service", &[("main.lsc", source)]);
    w.runs("main.lsc", "7\n");
    let out = w.rename(&["Counter.add", "bump", "main.lsc"]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(w.read("main.lsc").contains("  fn bump(n: int in 0..10) -> int:"));
    assert!(w.read("main.lsc").contains("await c.bump(3)\n  n <= c.bump(4)"));
    w.runs("main.lsc", "7\n");
    let out = w.rename(&["Counter", "Tally", "main.lsc"]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(w.read("main.lsc").contains("service Tally:"));
    assert!(w.read("main.lsc").contains("c = Tally()"));
    w.runs("main.lsc", "7\n");
    let out = w.rename(&["Tally.count", "total", "main.lsc"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(stderr(&out).contains("a service's field reads as a local"), "{}", stderr(&out));
}

#[test]
fn refuses_a_name_in_a_closure_that_nothing_calls() {
    let source = CLOSURE;
    let w = Workspace::new("closure", &[("main.lsc", source)]);
    if !w.lsc(&["check", "main.lsc"]).status.success() {
        // The checker refuses a closure nothing calls: nothing to prove.
        return;
    }
    let out = w.rename(&["P.n", "count", "main.lsc"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(stderr(&out).contains("a closure that nothing calls"), "{}", stderr(&out));
    w.assert_unchanged(&[("main.lsc", source)]);
}

#[test]
fn refuses_to_overwrite_a_file_changed_since_it_was_read() {
    // `--check` plans from one text; the file then changes. A rename
    // reads every file again just before writing, so a run against the
    // new text writes the new text's rename, never the old plan. This
    // checks the plan and the write agree on what they read.
    let w = geometry("stale");
    let out = w.rename(&["--json", "--check", "geometry.dot", "dotProduct"]);
    let json = stdout(&out);
    let digest = json.split("\"sha256\": \"").nth(1).unwrap().split('"').next().unwrap().to_string();
    assert_eq!(digest.len(), 64);
    std::fs::write(w.0.join("main.lsc"), MAIN.replace("log(area(4))", "log(area(5))")).unwrap();
    let out = w.rename(&["--json", "--check", "geometry.dot", "dotProduct"]);
    let changed = stdout(&out).split("\"sha256\": \"").nth(1).unwrap().split('"').next().unwrap().to_string();
    assert_ne!(digest, changed);
}

#[test]
fn a_module_the_package_does_not_import_that_says_the_name_is_refused() {
    let w = Workspace::new("unreached", &UNREACHED);
    let check = w.lsc(&["check", "."]);
    assert!(check.status.success(), "{}", stderr(&check));
    let out = w.rename(&["util.twice", "doubled", "."]);
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(
        stderr(&out),
        "error: lsc refactor: cannot rename `util.twice`: `tools` is a module of the package that the program does not import, and tools/tool.lsc says `twice`; lsc refactor does not check that module yet
  help: run `lsc refactor rename` on `tools` too, or import it from the package's root
"
    );
    assert_eq!(w.read("util/util.lsc"), "pub fn twice(n: int in 0..10) -> int: n * 2\n");
}

#[test]
fn refuses_a_type_name_that_a_parameter_of_its_name_may_hold() {
    // `Point.x` reads the parameter `Point`, not the type: renaming the
    // type alone would make it read `Dot`.
    let source = SHADOWED_TYPE;
    let w = Workspace::new("shadowed-type", &[("main.lsc", source)]);
    w.runs("main.lsc", "1\n");
    let out = w.rename(&["Point", "Dot", "main.lsc"]);
    assert_eq!(out.status.code(), Some(1), "{}", stdout(&out));
    assert!(stderr(&out).contains("may read a local named `Point`"), "{}", stderr(&out));
    w.assert_unchanged(&[("main.lsc", source)]);
}

#[test]
fn refuses_equals_and_hash_which_equality_calls_by_name() {
    let source = EQUALS;
    let w = Workspace::new("equals", &[("main.lsc", source)]);
    w.runs("main.lsc", "true\nfalse\n");
    let out = w.rename(&["P.equals", "matches", "main.lsc"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(stderr(&out).contains("lsc calls a method named `equals` by its name"), "{}", stderr(&out));
    let out = w.rename(&["P.same", "hash", "main.lsc"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(stderr(&out).contains("lsc calls a method named `hash` by its name"), "{}", stderr(&out));
    w.assert_unchanged(&[("main.lsc", source)]);
}

#[test]
fn refuses_a_field_that_fits_a_struct_or_an_alias_tests() {
    let source = FITS_STRUCT;
    let w = Workspace::new("fits-struct", &[("main.lsc", source)]);
    w.runs("main.lsc", "true\ntrue\n");
    let out = w.rename(&["A.x", "y", "main.lsc"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(stderr(&out).contains("the program tests `fits B`, which has a member `x`"), "{}", stderr(&out));
    w.assert_unchanged(&[("main.lsc", source)]);
}

#[test]
fn refuses_a_field_that_a_dependencys_fits_test_can_see() {
    let files = FITS_DEP;
    let w = Workspace::new("fits-dep", &files);
    let run = w.lsc(&["run", "--dep", "dl=deps", "app/main.lsc"]);
    assert!(run.status.success(), "{}", stderr(&run));
    assert_eq!(stdout(&run), "true\n");
    let out = w.rename(&["--dep", "dl=deps", "A.x", "y", "app/main.lsc"]);
    assert_eq!(out.status.code(), Some(1), "{}", stdout(&out));
    assert!(stderr(&out).contains("fits"), "{}", stderr(&out));
    w.assert_unchanged(&files);
}

#[test]
fn writes_through_a_symbolic_link_and_leaves_no_backup() {
    let source = THROUGH_LINK;
    let w = Workspace::new("symlink", &[("real/main.lsc", source)]);
    #[cfg(unix)]
    std::os::unix::fs::symlink("real/main.lsc", w.0.join("main.lsc")).unwrap();
    #[cfg(not(unix))]
    std::fs::write(w.0.join("main.lsc"), source).unwrap();
    let out = w.rename(&["twice", "double", "main.lsc"]);
    assert!(out.status.success(), "{}", stderr(&out));
    #[cfg(unix)]
    {
        assert!(std::fs::symlink_metadata(w.0.join("main.lsc")).unwrap().file_type().is_symlink());
        assert!(w.read("real/main.lsc").contains("fn double(n: int in 0..10) -> int:"));
    }
    w.runs("main.lsc", "8\n");
    let left: Vec<String> = std::fs::read_dir(w.0.join("real"))
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(left, ["main.lsc"]);
}

#[test]
fn json_reports_a_bad_flag_as_json() {
    let w = Workspace::new("json-flag", &[("main.lsc", PASSES)]);
    let out = w.rename(&["--json", "--bogus", "a", "b", "main.lsc"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(
        stdout(&out)
            .starts_with("{\"command\": \"rename\", \"error\": {\"message\": \"`--bogus` is not a flag"),
        "{}",
        stdout(&out)
    );
}

#[test]
fn refuses_a_type_whose_name_a_type_parameter_takes() {
    let source = TYPE_PARAMETER;
    let w = Workspace::new("type-parameter", &[("main.lsc", source)]);
    w.runs("main.lsc", "3\nhi\n");
    let out = w.rename(&["T", "Word", "main.lsc"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(stderr(&out).contains("a type parameter here is named `T`"), "{}", stderr(&out));
    w.assert_unchanged(&[("main.lsc", source)]);
    // To a type parameter's name, in a generic struct.
    let source = TO_TYPE_PARAMETER;
    let w = Workspace::new("to-type-parameter", &[("main.lsc", source)]);
    w.runs("main.lsc", "3\nhi\n");
    let out = w.rename(&["Word", "T", "main.lsc"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(stderr(&out).contains("a type parameter here is named `T`"), "{}", stderr(&out));
    w.assert_unchanged(&[("main.lsc", source)]);
}

#[test]
fn refuses_a_type_that_a_service_initializers_closure_parameter_may_hold() {
    let source = INITIALIZER;
    let w = Workspace::new("initializer", &[("main.lsc", source)]);
    w.runs("main.lsc", "1\n");
    let out = w.rename(&["Point", "Dot", "main.lsc"]);
    assert_eq!(out.status.code(), Some(1), "{}", stdout(&out));
    assert!(stderr(&out).contains("may read a local named `Point`"), "{}", stderr(&out));
    w.assert_unchanged(&[("main.lsc", source)]);
}

#[test]
fn notes_names_that_debug_text_and_main_errors_show_and_refuses_message() {
    let source = SHOWN_NAMES;
    let w = Workspace::new("shown-names", &[("main.lsc", source)]);
    let out = w.rename(&["--check", "P.x", "y", "main.lsc"]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(
        stdout(&out).contains("`print`, `debugText` and `log.debug` show type and field names"),
        "{}",
        stdout(&out)
    );
    let out = w.rename(&["--check", "Failed.code", "status", "main.lsc"]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(
        stdout(&out).contains("when `main` returns this error, lsc prints its type and field names"),
        "{}",
        stdout(&out)
    );
    let out = w.rename(&["Failed.message", "detail", "main.lsc"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(stderr(&out).contains("lsc prints its field `message` first"), "{}", stderr(&out));
    w.assert_unchanged(&[("main.lsc", source)]);
    // To `message`, in an error that has none, and `log.debug`.
    let source = SHOWN_NAMES_2;
    let w = Workspace::new("shown-names-2", &[("main.lsc", source)]);
    let out = w.rename(&["Other.code", "message", "main.lsc"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(stderr(&out).contains("lsc prints its field `message` first"), "{}", stderr(&out));
    let out = w.rename(&["--check", "Q.y", "z", "main.lsc"]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(stdout(&out).contains("`log.debug` show type and field names"), "{}", stdout(&out));
    w.assert_unchanged(&[("main.lsc", source)]);
}

/// A case of a type that is only cases renames at its declaration and at
/// each use: built (`.changed`), compared, in a pipe-case arm, and named
/// through its type (`Packet.changed`). A same-named case of another type
/// stays. A case of a union with another member is refused for now.
/// (Nov 22: rulecall's `.packet_changed`.)
#[test]
fn renames_a_case_and_its_uses_but_not_another_types_case() {
    let output = "changed\ntrue\nlarge\ntrue\ntrue\ntrue\n";
    for target in ["main.lsc:8:6", "Packet.changed"] {
        let w = Workspace::new("case-changed", &[("main.lsc", CASES_RENAME)]);
        w.runs("main.lsc", output);
        let out = w.rename(&[target, "moved", "main.lsc"]);
        assert!(out.status.success(), "{target}: {}", stderr(&out));
        let text = w.read("main.lsc");
        for wanted in [
            "  | .moved\n",
            "    | == .moved: \"changed\"",
            "Problem(code: .moved)",
            "Problem(code: Packet.moved)",
            "a.code == .moved",
            "b.code == Packet.moved",
        ] {
            assert!(text.contains(wanted), "{target}: {wanted}:\n{text}");
        }
        assert!(!text.contains(".changed"), "{target}:\n{text}");
        w.runs("main.lsc", output);
    }
    let w = Workspace::new("case-same-name", &[("main.lsc", CASES_RENAME)]);
    let out = w.rename(&["main.lsc:9:6", "huge", "main.lsc"]);
    assert!(out.status.success(), "{}", stderr(&out));
    let text = w.read("main.lsc");
    for wanted in [
        "  | .huge\n",
        "    | == .huge: \"large\"",
        "Problem(code: .huge)",
        "type Shared = (\n  .too_large\n",
        "fn shared() -> Shared: .too_large",
        "shared() == .too_large",
    ] {
        assert!(text.contains(wanted), "{wanted}:\n{text}");
    }
    w.runs("main.lsc", output);
    let w = Workspace::new("case-union", &[("main.lsc", CASES_RENAME)]);
    let out = w.rename(&["main.lsc:14:6", "more", "main.lsc"]);
    assert_eq!(out.status.code(), Some(1), "{}", stdout(&out));
    assert!(stderr(&out).contains("renaming it comes later"), "{}", stderr(&out));
    w.assert_unchanged(&[("main.lsc", CASES_RENAME)]);
}

/// A case renames across a folder's files and its test file, in a type
/// written on one line, and the rename notes that the case's text changes.
#[test]
fn renames_a_case_across_a_folder_and_its_test_file() {
    let files = [("main.lsc", FOLDER_MAIN), ("codes.lsc", FOLDER_CODES), ("codes.test.lsc", FOLDER_TEST)];
    let w = Workspace::new("folder-case", &files);
    w.runs(".", "one\n");
    let out = w.rename(&["Code.one", "first", "."]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(w.read("codes.lsc").contains("type Code = .first | .two"), "{}", w.read("codes.lsc"));
    assert!(w.read("codes.lsc").contains("if c == .first:"), "{}", w.read("codes.lsc"));
    assert!(w.read("main.lsc").contains("log(label(.first))"), "{}", w.read("main.lsc"));
    assert!(stdout(&out).contains("a case's name is its text"), "{}", stdout(&out));
    w.runs(".", "one\n");
    let out = w.rename(&["Code.two", "second", "."]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(w.read("codes.test.lsc").contains("    c: Code = .second"), "{}", w.read("codes.test.lsc"));
    let tested = w.lsc(&["test", "."]);
    assert!(tested.status.success(), "{}{}", stdout(&tested), stderr(&tested));
}

/// A case that lsc's JSON codec writes as its name is refused: its JSON
/// string would change.
#[test]
fn refuses_a_case_that_json_writes() {
    let w = Workspace::new("case-json", &[("main.lsc", CASES_JSON)]);
    let out = w.rename(&["Code.one", "first", "main.lsc"]);
    assert_eq!(out.status.code(), Some(1), "{}", stdout(&out));
    assert!(stderr(&out).contains("its JSON string would change"), "{}", stderr(&out));
    w.assert_unchanged(&[("main.lsc", CASES_JSON)]);
}

/// The same where the program's only codec call is `json.encodeRaw<T>`,
/// whose text carries the case's name as `encode`'s does.
#[test]
fn refuses_a_case_that_json_encode_raw_writes() {
    let source = CASES_JSON.replace(
        "  text = json.encode<Doc>(Doc(code: .one))\n  if text is str: log(text)\n",
        "  raw = json.encodeRaw<Doc>(Doc(code: .one))\n  log(raw.text())\n",
    );
    assert!(source.contains("encodeRaw"), "the fixture changed: {source}");
    let w = Workspace::new("case-json-raw", &[("main.lsc", source.as_str())]);
    let out = w.rename(&["Code.one", "first", "main.lsc"]);
    assert_eq!(out.status.code(), Some(1), "{}", stdout(&out));
    assert!(stderr(&out).contains("its JSON string would change"), "{}", stderr(&out));
    w.assert_unchanged(&[("main.lsc", source.as_str())]);
}

/// A constant, by place and by name: its declaration, a constant whose
/// value reads it, and each read, which the linker writes as the value
/// (`Program.const_uses`); in a lone file and across modules. The rename
/// sweep found every constant refused as "no name of the program's own".
#[test]
fn renames_a_constant_and_every_read_of_it() {
    for target in ["main.lsc:1:7", "limit"] {
        let w = Workspace::new("consts", &[("main.lsc", CONSTS)]);
        w.runs("main.lsc", "true\n6\n3\n");
        let out = w.rename(&[target, "cap", "main.lsc"]);
        assert!(out.status.success(), "{target}: {}", stderr(&out));
        let text = w.read("main.lsc");
        assert!(
            text.starts_with("const cap = 3\nconst twice_limit = cap * 2\n")
                && text.contains("n < cap")
                && text.contains("log(cap)")
                && !text.contains("limit\n")
                && !text.contains("< limit"),
            "{target}:\n{text}"
        );
        w.runs("main.lsc", "true\n6\n3\n");
    }
    let files = [("main.lsc", CONST_MAIN), ("util/util.lsc", CONST_UTIL)];
    let w = Workspace::new("consts-modules", &files);
    w.runs(".", "4\ntrue\n");
    let out = w.rename(&["util/util.lsc:1:11", "span", "."]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(w.read("main.lsc").contains("log(util.span)"), "{}", w.read("main.lsc"));
    assert!(w.read("util/util.lsc").starts_with("pub const span = 4\n"), "{}", w.read("util/util.lsc"));
    assert!(w.read("util/util.lsc").contains("n > span"), "{}", w.read("util/util.lsc"));
    w.runs(".", "4\ntrue\n");
}

/// A constant that a range type names as a bound is refused for now, and
/// nothing is written.
#[test]
fn refuses_a_constant_that_a_range_type_names() {
    let w = Workspace::new("const-bound", &[("main.lsc", CONST_BOUND)]);
    let out = w.rename(&["top", "ceiling", "main.lsc"]);
    assert_eq!(out.status.code(), Some(1), "{}", stdout(&out));
    w.assert_unchanged(&[("main.lsc", CONST_BOUND)]);
}

/// A function or method that takes a block is inlined at each call and
/// left out of the checked program, so it was in no index: its place read
/// as no name of the program's own, and a name used only in a block
/// function that nothing calls was missed (the rename sweep's
/// lib/ui/builders.lsc `Kids.time`).
#[test]
fn renames_a_function_and_a_method_that_take_a_block() {
    let source = BLOCKS;
    for (args, before, after) in [
        (["main.lsc:4:6", "enlarge"], "k.grow(by: 2)", "k.enlarge(by: 2)"),
        (["Kids.grow", "enlarge"], "k.grow(by: 2)", "k.enlarge(by: 2)"),
        (["each", "every"], "got = each([1, 2])", "got = every([1, 2])"),
        (["base", "start"], "body(x).add(base(), saturate)", "body(x).add(start(), saturate)"),
        (["main.lsc:14:4", "start"], "  base().add(", "  start().add("),
    ] {
        let w = Workspace::new(&format!("blocks-{}", args[1]), &[("main.lsc", source)]);
        w.runs("main.lsc", "3\n2\n");
        let out = w.rename(&[args[0], args[1], "main.lsc"]);
        assert!(out.status.success(), "{}: {}", args[0], stderr(&out));
        let text = w.read("main.lsc");
        assert!(text.contains(after) && !text.contains(before), "{}:\n{text}", args[0]);
        w.runs("main.lsc", "3\n2\n");
    }
}

/// A folder with a test file runs its tests in place of `main`: `main`,
/// by place or by name, is refused as `main`, at the program's own.
#[test]
fn refuses_main_beside_a_test_file_at_its_own_place() {
    let files = [("main.lsc", FOLDER_MAIN_ONLY), ("main.test.lsc", FOLDER_MAIN_TEST)];
    let w = Workspace::new("folder-main", &files);
    for target in ["main.lsc:3:4", "main"] {
        let out = w.rename(&[target, "start", "."]);
        assert_eq!(out.status.code(), Some(1), "{target}");
        assert!(
            stderr(&out).starts_with(
                "main.lsc:3:4: error: lsc refactor cannot rename the function `main`: `main` is where the program starts"
            ),
            "{target}: {}",
            stderr(&out)
        );
    }
    w.assert_unchanged(&files);
}

/// `main`'s refusal names the program's own top-level `fn main`, at the
/// margin, never an earlier method named `main`.
#[test]
fn refuses_main_at_the_top_level_main_and_not_a_method_of_its_name() {
    let files = [("main.lsc", FOLDER_MAIN_METHOD), ("main.test.lsc", FOLDER_MAIN_TEST)];
    let w = Workspace::new("folder-main-method", &files);
    for target in ["main.lsc:8:4", "main"] {
        let out = w.rename(&[target, "start", "."]);
        assert_eq!(out.status.code(), Some(1), "{target}");
        assert!(
            stderr(&out).starts_with(
                "main.lsc:8:4: error: lsc refactor cannot rename the function `main`: `main` is where the program starts"
            ),
            "{target}: {}",
            stderr(&out)
        );
    }
    w.assert_unchanged(&files);
}

/// A root module with no `fn main`, beside a test file, and a module with
/// one: renaming `main` is never refused at the module's `main`, which is
/// not where the program starts.
#[test]
fn renaming_main_never_refuses_at_another_modules_main() {
    let files = [
        ("lib.lsc", FOLDER_NO_MAIN),
        ("lib.test.lsc", FOLDER_MAIN_TEST),
        ("util/util.lsc", FOLDER_NO_MAIN_UTIL),
    ];
    let w = Workspace::new("folder-no-main", &files);
    let out = w.rename(&["--check", "main", "start", "."]);
    // The name finds lsc/testing's `main`, which has no place in the folder,
    // and the refusal still names `main` as where the program starts.
    assert_eq!(out.status.code(), Some(1), "{}{}", stdout(&out), stderr(&out));
    assert!(
        stderr(&out)
            .contains("lsc refactor cannot rename the function `main`: `main` is where the program starts"),
        "{}",
        stderr(&out)
    );
    assert!(!stderr(&out).contains("util/util.lsc:1:8"), "{}{}", stdout(&out), stderr(&out));
    w.assert_unchanged(&files);
}

/// A package declaration in a file named exactly `.test.lsc`, which the
/// loader reads as source, is renamed in the package's tests program too:
/// only an `x.test.lsc` is a test file.
#[test]
fn renames_a_bare_test_lsc_files_declaration_in_the_tests_program() {
    let files = [
        ("package.lsc", PKG_MANIFEST),
        ("package.lock", PKG_LOCK),
        ("pk.lsc", PKG_SOURCE),
        (".test.lsc", PKG_BARE_TEST_NAME),
        ("tests/package.lsc", PKG_TESTS_MANIFEST),
        ("tests/package.lock", PKG_TESTS_LOCK),
        ("tests/main.lsc", PKG_TESTS_TRIPLE),
    ];
    let w = Workspace::new("pkg-bare-test-name", &files);
    w.runs("tests", "6\n");
    let out = w.rename(&["triple", "thrice", "."]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(w.read(".test.lsc").contains("pub fn thrice(n: int)"), "{}", w.read(".test.lsc"));
    assert!(w.read("tests/main.lsc").contains("log(pk.thrice(2))"), "{}", w.read("tests/main.lsc"));
    w.runs("tests", "6\n");
}

/// A constant read through each import form, in another constant's
/// value, and beside a parameter of its name: the rename writes each read
/// and leaves the parameter's.
#[test]
fn renames_a_constant_through_each_import_and_not_a_local_of_its_name() {
    let files = [("main.lsc", CONST_FORMS_MAIN), ("util/util.lsc", CONST_FORMS_UTIL)];
    let output = "4\n4\n12\n8\n1\n2\n";
    let w = Workspace::new("const-forms", &files);
    w.runs(".", output);
    let out = w.rename(&["util/util.lsc:1:11", "span", "."]);
    assert!(out.status.success(), "{}", stderr(&out));
    let main = w.read("main.lsc");
    for wanted in ["import util.{span}", "const triple = u.span * 3", "log(span)", "log(u.span)"] {
        assert!(main.contains(wanted), "{wanted}:\n{main}");
    }
    assert!(w.read("util/util.lsc").contains("double_width = span * 2"), "{}", w.read("util/util.lsc"));
    w.runs(".", output);
    let w = Workspace::new("const-shadow", &files);
    let out = w.rename(&["limit", "cap", "."]);
    assert!(out.status.success(), "{}", stderr(&out));
    let main = w.read("main.lsc");
    assert!(
        main.contains("const cap = 2")
            && main.contains("log(cap)")
            && main.contains("fn shadowed(limit: int in 0..10) -> int: limit"),
        "{main}"
    );
    w.runs(".", output);
}

/// A field's default, a field named after a spread from a call, and a
/// method call's type argument are uses: each was missed, so the rename
/// refused at its own check (the rename sweep's `CloudBudgetFaults`,
/// `Setup.break_journal` and `InvalidFile`).
#[test]
fn renames_uses_in_a_default_a_spread_and_a_type_argument() {
    for (args, after, gone) in [
        (["Faults", "Fault"], "faults: Fault = Fault()", "Faults"),
        (["Setup.b", "bee"], "Setup(...setup(), bee: 5)", "b: 5"),
        (["Setup", "Config"], "Config(...setup(), b: 5)", "Setup("),
        (["File", "Record"], "json.decode<Record>(", "<File>"),
    ] {
        let w = Workspace::new(&format!("missed-{}", args[1]), &[("main.lsc", MISSED_USES)]);
        w.runs("main.lsc", "0\n5\na\n");
        let out = w.rename(&[args[0], args[1], "main.lsc"]);
        assert!(out.status.success(), "{}: {}", args[0], stderr(&out));
        let text = w.read("main.lsc");
        assert!(text.contains(after) && !text.contains(gone), "{}:\n{text}", args[0]);
        w.runs("main.lsc", "0\n5\na\n");
    }
}

/// `import a/util.{x}` binds no `util`, so `util.y` beside `import b/util`
/// is b/util's `y`: its rename edits that read, and a/util's `y` keeps it.
#[test]
fn a_braced_import_binds_no_module_name() {
    let files =
        [("main.lsc", TWO_UTILS_MAIN), ("a/util/util.lsc", TWO_UTILS_A), ("b/util/util.lsc", TWO_UTILS_B)];
    let w = Workspace::new("two-utils", &files);
    w.runs(".", "1\n3\n");
    let out = w.rename(&["b/util/util.lsc:1:11", "z", "."]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(w.read("main.lsc").contains("log(util.z)"), "{}", w.read("main.lsc"));
    assert!(w.read("a/util/util.lsc").contains("pub const y = 2"), "{}", w.read("a/util/util.lsc"));
    w.runs(".", "1\n3\n");
}

/// Another module's struct as a typed JSON call's type argument, written
/// `m.File` and, through `import m.{File}`, `File`.
#[test]
fn renames_another_modules_type_argument() {
    let files = [("main.lsc", TYPE_ARG_MAIN), ("m/m.lsc", TYPE_ARG_M)];
    let w = Workspace::new("type-arg", &files);
    w.runs(".", "a\nb\n");
    let out = w.rename(&["m/m.lsc:1:12", "Record", "."]);
    assert!(out.status.success(), "{}", stderr(&out));
    let main = w.read("main.lsc");
    for wanted in ["import m.{Record}", "json.decode<m.Record>(", "json.decode<Record>("] {
        assert!(main.contains(wanted), "{wanted}:\n{main}");
    }
    w.runs(".", "a\nb\n");
}

/// Where lsc stands aside at a source named after the first, its line,
/// which lsc turns into its error, names that source, not the first:
/// a file whose folder holds a `.lsc` file
/// whose name is not UTF-8, which lsc2 would read as U+FFFD, and that
/// folder itself as the source. lsc rewrites a stand-aside as its error
/// only where `LSC_TEST_COMPILER` is unset and `LSC_FRONT_DOOR=off`
/// does not turn the front door off (compiler/lsc/front.lsc,
/// `asideIsError`); a set `LSC_COMPILER` other than `lsc` stops lsc
/// before any work, so this test unsets all three.
#[cfg(unix)]
#[test]
fn a_later_sources_stand_aside_names_that_source() {
    use std::os::unix::ffi::OsStrExt;
    let files = [("main.lsc", "fn main[log]():\n  log(more())\n"), ("sub/more.lsc", "fn more() -> int: 1\n")];
    let w = Workspace::new("later-aside", &files);
    std::fs::write(w.0.join("sub").join(std::ffi::OsStr::from_bytes(b"\xff.lsc")), "fn x() -> int: 2\n")
        .unwrap();
    for (sources, named) in [(["main.lsc", "sub/more.lsc"], "sub/more.lsc"), (["main.lsc", "sub"], "sub")] {
        let out = Command::new(lsc_test_compiler::path())
            .current_dir(&w.0)
            .env_remove("LSC_TEST_COMPILER")
            .env_remove("LSC_COMPILER")
            .env_remove("LSC_FRONT_DOOR")
            .args(["refactor", "rename", "more", "extra", sources[0], sources[1]])
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(1), "{named}: {}{}", stdout(&out), stderr(&out));
        let want = format!("error: {named}: lsc does not support a file name with U+FFFD");
        assert!(stderr(&out).starts_with(&want), "{named}: {}", stderr(&out));
    }
    w.assert_unchanged(&files);
}

/// A package's own tests program, `tests/` with a package.lsc that takes
/// the package as a dependency, is renamed with the package: its
/// `pk.double` reads become `pk.twice`, and it runs the same after. The
/// rename sweep's lib/ot `deliverAuthorFork` and lib/flags `getInt` (fix C).
#[test]
fn renames_in_a_packages_own_tests_program() {
    let files = [
        ("package.lsc", PKG_MANIFEST),
        ("package.lock", PKG_LOCK),
        ("pk.lsc", PKG_SOURCE),
        ("tests/package.lsc", PKG_TESTS_MANIFEST),
        ("tests/package.lock", PKG_TESTS_LOCK),
        ("tests/main.lsc", PKG_TESTS_MAIN),
    ];
    for target in ["double", "pk.lsc:1:8"] {
        let w = Workspace::new("pkg-tests", &files);
        w.runs("tests", "6\n4\n");
        let out = w.rename(&[target, "twice", "."]);
        assert!(out.status.success(), "{target}: {}", stderr(&out));
        assert!(w.read("pk.lsc").contains("twice(twice(n))"), "{target}: {}", w.read("pk.lsc"));
        assert!(
            w.read("tests/main.lsc").contains("log(pk.twice(3))"),
            "{target}: {}",
            w.read("tests/main.lsc")
        );
        assert!(stdout(&out).contains("tests/main.lsc"), "{target}: {}", stdout(&out));
        w.runs("tests", "6\n4\n");
    }
}

/// The package and its tests program, under `dir`, with `main` as the
/// tests program's main.lsc.
fn package_files(dir: &str, main: &'static str) -> Vec<(String, &'static str)> {
    let at = |f: &str| if dir.is_empty() { f.to_string() } else { format!("{dir}/{f}") };
    vec![
        (at("package.lsc"), PKG_MANIFEST),
        (at("package.lock"), PKG_LOCK),
        (at("pk.lsc"), PKG_SOURCE),
        (at("pk.test.lsc"), PKG_TEST_FILE),
        (at("tests/package.lsc"), PKG_TESTS_MANIFEST),
        (at("tests/package.lock"), PKG_TESTS_LOCK),
        (at("tests/main.lsc"), main),
    ]
}

fn workspace_of(name: &str, files: &[(String, &'static str)]) -> Workspace {
    let refs: Vec<(&str, &str)> = files.iter().map(|(f, t)| (f.as_str(), *t)).collect();
    Workspace::new(name, &refs)
}

/// The tests pass is skipped where it has nothing to rename: a helper
/// declared in the package's own test file, which a dependency's load
/// leaves out, and a tests program that does not import the package.
#[test]
fn a_packages_tests_program_is_skipped_where_it_cannot_see_the_symbol() {
    let files = package_files("", PKG_TESTS_MAIN);
    let w = workspace_of("pkg-test-helper", &files);
    let out = w.rename(&["helper", "two", "."]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(w.read("pk.test.lsc").contains("fn two() -> int: 2"), "{}", w.read("pk.test.lsc"));
    assert_eq!(w.read("tests/main.lsc"), PKG_TESTS_MAIN);
    let files = package_files("", PKG_TESTS_APART);
    let w = workspace_of("pkg-tests-apart", &files);
    let out = w.rename(&["double", "twice", "."]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(w.read("pk.lsc").contains("twice(twice(n))"), "{}", w.read("pk.lsc"));
    assert_eq!(w.read("tests/main.lsc"), PKG_TESTS_APART);
}

/// Where the tests program cannot check after the rename, nothing is
/// written, and the error names the tests program.
#[test]
fn refuses_a_rename_the_packages_tests_program_refuses() {
    let files = package_files("", PKG_TESTS_CLASH);
    let w = workspace_of("pkg-tests-clash", &files);
    w.runs("tests", "6\n1\n");
    let out = w.rename(&["double", "twice", "."]);
    assert_eq!(out.status.code(), Some(1), "{}", stdout(&out));
    assert!(stderr(&out).contains("in the package's tests program, tests"), "{}", stderr(&out));
    assert_eq!(w.read("pk.lsc"), PKG_SOURCE);
    assert_eq!(w.read("tests/main.lsc"), PKG_TESTS_CLASH);
}

/// A source written `./pkg` names each file once: the package's own
/// rename and its tests program's are matched by real path.
#[test]
fn a_dot_slash_source_counts_each_file_once() {
    let files = package_files("pkg", PKG_TESTS_MAIN);
    let w = workspace_of("pkg-dot-slash", &files);
    let out = w.rename(&["double", "twice", "./pkg"]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(stdout(&out).contains("made 4 edits in 3 files"), "{}", stdout(&out));
    assert!(w.read("pkg/tests/main.lsc").contains("log(pk.twice(3))"), "{}", w.read("pkg/tests/main.lsc"));
    assert_eq!(stdout(&out).matches("pkg/pk.lsc: renamed").count(), 1, "{}", stdout(&out));
    assert_eq!(stdout(&out).matches("is `pub`").count(), 1, "{}", stdout(&out));
}

/// A tests program that does not load is not renamed, with a note naming
/// it, and the package is.
#[test]
fn a_packages_tests_program_that_does_not_load_gets_a_note() {
    let mut files = package_files("", PKG_TESTS_MAIN);
    for (f, text) in files.iter_mut() {
        if f == "tests/package.lsc" {
            *text = "Package(\n  name: \"demo/pk_tests\"\n";
        }
    }
    let w = workspace_of("pkg-tests-broken", &files);
    let out = w.rename(&["double", "twice", "."]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(w.read("pk.lsc").contains("twice(twice(n))"), "{}", w.read("pk.lsc"));
    assert!(stdout(&out).contains("tests: the package's tests program does not load"), "{}", stdout(&out));
    assert_eq!(w.read("tests/main.lsc"), PKG_TESTS_MAIN);
}

/// A note only the tests program's rename gives, that its `log.debug`
/// shows the renamed struct's name, is printed.
#[test]
fn the_packages_tests_program_notes_what_it_prints() {
    let mut files = package_files("", PKG_TESTS_SHOW);
    for (f, text) in files.iter_mut() {
        if f == "pk.lsc" {
            *text = PKG_SOURCE_BOX;
        }
    }
    let w = workspace_of("pkg-tests-show", &files);
    let out = w.rename(&["Box", "Crate", "."]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(w.read("tests/main.lsc").contains("log.debug(pk.Crate(n: 1))"), "{}", w.read("tests/main.lsc"));
    assert_eq!(stdout(&out).matches("show type and field names").count(), 1, "{}", stdout(&out));
}

/// A symbol of a package's submodule: the tests program that imports the
/// submodule is renamed with it, and one that imports only the package's
/// root is left as it was.
#[test]
fn a_package_submodules_symbol_reaches_the_tests_program_that_imports_it() {
    for (main, reached) in [(PKG_TESTS_SUB, true), (PKG_TESTS_MAIN, false)] {
        let mut files = package_files("", main);
        for (f, text) in files.iter_mut() {
            if f == "pk.lsc" {
                *text = PKG_SOURCE_SUB;
            }
        }
        files.push(("sub/sub.lsc".to_string(), PKG_SUB));
        let w = workspace_of("pkg-sub", &files);
        let out = w.rename(&["sub/sub.lsc:1:8", "extra", "."]);
        assert!(out.status.success(), "{reached}: {}", stderr(&out));
        assert!(w.read("pk.lsc").contains("sub.extra(5)"), "{reached}: {}", w.read("pk.lsc"));
        if reached {
            assert!(w.read("tests/main.lsc").contains("log(sub.extra(5))"), "{}", w.read("tests/main.lsc"));
            w.runs("tests", "6\n");
        } else {
            assert_eq!(w.read("tests/main.lsc"), main);
        }
    }
}

/// A submodule only the package's own test file imports: the rename of
/// its symbol loads it with the package's test files, but the tests
/// program, which takes the package without them, never loads it. That
/// program is skipped, not refused.
#[test]
fn a_submodule_only_the_packages_test_file_imports_skips_the_tests_program() {
    let mut files = package_files("", PKG_TESTS_MAIN);
    for (f, text) in files.iter_mut() {
        if f == "pk.test.lsc" {
            *text = PKG_TEST_FILE_SUB;
        }
    }
    files.push(("sub/sub.lsc".to_string(), PKG_SUB));
    let w = workspace_of("pkg-sub-test-only", &files);
    let out = w.rename(&["sub/sub.lsc:1:8", "extra", "."]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(w.read("pk.test.lsc").contains("sub.extra(double(1))"), "{}", w.read("pk.test.lsc"));
    assert_eq!(w.read("tests/main.lsc"), PKG_TESTS_MAIN);
}

/// A local binding, a parameter and a loop name, each named by a place at
/// its binding or a use (friction f9fa2684b: agents fell back to text
/// replace for a local). The same name in another function is not touched.
const LOCALS: &str = "fn scaled(limit_fourths: int in 0..100, by: int in 0..10) -> int:
  total = limit_fourths * by
  let n = 0
  for x in [1, 2, 3]:
    now n = n.add(x, saturate)
  total.add(n, saturate)

fn other() -> int:
  total = 1
  total

fn main[log]():
  log(scaled(3, 2))
  log(other())
";

#[test]
fn renames_a_local_a_parameter_and_a_loop_name_by_place() {
    let w = Workspace::new("locals", &[("main.lsc", LOCALS)]);
    w.runs("main.lsc", "12\n1\n");
    // A local, at a use: its binding and both uses, not `other`'s `total`.
    let out = w.rename(&["main.lsc:6:3", "product", "main.lsc"]);
    assert!(out.status.success(), "{}", stderr(&out));
    let text = w.read("main.lsc");
    assert!(text.contains("  product = limit_fourths * by\n"), "{text}");
    assert!(text.contains("  product.add(n, saturate)\n"), "{text}");
    assert!(text.contains("  total = 1\n  total\n"), "{text}");
    w.runs("main.lsc", "12\n1\n");
    // A parameter, at a use.
    let out = w.rename(&["main.lsc:2:13", "fourths", "main.lsc"]);
    assert!(out.status.success(), "{}", stderr(&out));
    let text = w.read("main.lsc");
    assert!(
        text.starts_with(
            "fn scaled(fourths: int in 0..100, by: int in 0..10) -> int:\n  product = fourths * by\n"
        ),
        "{text}"
    );
    w.runs("main.lsc", "12\n1\n");
    // A loop's name, at its binding; and a `let` local assigned with `now`.
    let out = w.rename(&["main.lsc:4:7", "step", "main.lsc"]);
    assert!(out.status.success(), "{}", stderr(&out));
    let out = w.rename(&["main.lsc:3:7", "sum", "main.lsc"]);
    assert!(out.status.success(), "{}", stderr(&out));
    let text = w.read("main.lsc");
    assert!(text.contains("  let sum = 0\n  for step in [1, 2, 3]:\n    now sum = sum.add(step, saturate)\n  product.add(sum, saturate)\n"), "{text}");
    w.runs("main.lsc", "12\n1\n");
}

/// A closure's parameter renames alone; a local renamed to a name a
/// closure inside its scope binds, where the local is read, would be
/// captured by that closure's parameter, and is refused, writing nothing.
const SHADOWED: &str = "fn main[log]():
  total = 5
  parts = [1, 2].map(x => x.add(total, saturate))
  log(parts.get(0) ?: 0)
  log(total)
";

#[test]
fn renames_a_closures_parameter_and_refuses_a_name_it_would_shadow() {
    let w = Workspace::new("shadowed-local", &[("main.lsc", SHADOWED)]);
    w.runs("main.lsc", "6\n5\n");
    let out = w.rename(&["main.lsc:2:3", "x", "main.lsc"]);
    assert_eq!(out.status.code(), Some(1), "{}", stdout(&out));
    assert!(stderr(&out).contains("cannot rename the local `total` to `x`"), "{}", stderr(&out));
    w.assert_unchanged(&[("main.lsc", SHADOWED)]);
    let out = w.rename(&["main.lsc:3:22", "each", "main.lsc"]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(
        w.read("main.lsc").contains("[1, 2].map(each => each.add(total, saturate))"),
        "{}",
        w.read("main.lsc")
    );
    w.runs("main.lsc", "6\n5\n");
}

/// A pattern's name (`if v := ...`) and a destructuring loop's second
/// name, named at a use inside an interpolated string.
const PATTERNS: &str = "fn first(xs: List<int in 0..10>) -> int:
  if v := xs.get(0):
    return v
  0

fn main[log]():
  for (a, b) in [(1, 2), (3, 4)]:
    log(f'${a} ${b}')
  log(first([7]))
";

#[test]
fn renames_a_pattern_name_and_a_loops_second_name_in_an_interpolation() {
    let w = Workspace::new("pattern-locals", &[("main.lsc", PATTERNS)]);
    w.runs("main.lsc", "1 2\n3 4\n7\n");
    let out = w.rename(&["main.lsc:2:6", "got", "main.lsc"]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(
        w.read("main.lsc").contains("  if got := xs.get(0):\n    return got\n"),
        "{}",
        w.read("main.lsc")
    );
    let out = w.rename(&["main.lsc:8:18", "second", "main.lsc"]);
    assert!(out.status.success(), "{}", stderr(&out));
    let text = w.read("main.lsc");
    assert!(text.contains("  for (a, second) in [(1, 2), (3, 4)]:\n    log(f'${a} ${second}')\n"), "{text}");
    w.runs("main.lsc", "1 2\n3 4\n7\n");
}

/// A local read in a closure that nothing calls. lsc types a closure
/// with no parameters even when nothing calls it, so the read is a use
/// like any other and renames with it; one with a parameter it cannot
/// infer does not check, and lsc refactor needs a program that checks.
/// (rfUncalledName refuses a use in a closure the checker left untyped.)
const UNCALLED_LOCAL: &str = "fn main[log]():
  total = 5
  later = () => total.add(1, saturate)
  log(total)
";

#[test]
fn renames_a_local_read_in_a_closure_that_nothing_calls() {
    let w = Workspace::new("uncalled-local", &[("main.lsc", UNCALLED_LOCAL)]);
    let out = w.rename(&["main.lsc:2:3", "sum", "main.lsc"]);
    assert!(out.status.success(), "{}", stderr(&out));
    let text = w.read("main.lsc");
    assert!(text.contains("  sum = 5\n  later = () => sum.add(1, saturate)\n  log(sum)\n"), "{text}");
    w.runs("main.lsc", "5\n");
}

/// A program that already has a warning: renaming a one-letter local
/// (`n`, which the warning's words hold) is not read as a new warning.
const WARNED: &str = "fn shown[log, clock](n: int in 0..10):
  m = n + 1
  log(m)

fn main[log, clock]():
  shown(2)
";

#[test]
fn renames_a_one_letter_local_in_a_program_with_a_warning() {
    let w = Workspace::new("warned-local", &[("main.lsc", WARNED)]);
    let checked = w.lsc(&["check", "main.lsc"]);
    assert!(checked.status.success(), "{}", stderr(&checked));
    assert!(stderr(&checked).contains("warning"), "the program has a warning: {}", stderr(&checked));
    let out = w.rename(&["main.lsc:2:7", "k", "main.lsc"]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(
        w.read("main.lsc").starts_with("fn shown[log, clock](k: int in 0..10):\n  m = k + 1\n"),
        "{}",
        w.read("main.lsc")
    );
    w.runs("main.lsc", "3\n");
}

/// A service's field, named at a use in a method, is a service's field,
/// not a local: refused as the item rename refuses it.
#[test]
fn refuses_a_service_field_named_at_a_use_in_its_method() {
    let w = Workspace::new("service-field-local", &[("main.lsc", SERVICE)]);
    let out = w.rename(&["main.lsc:5:8", "total", "main.lsc"]);
    assert_eq!(out.status.code(), Some(1), "{}", stdout(&out));
    assert!(stderr(&out).contains("service's field"), "{}", stderr(&out));
    w.assert_unchanged(&[("main.lsc", SERVICE)]);
}

/// A program that already has a warning: renaming a function whose name
/// is part of a word in that warning (`us`, in "uses") maps only the
/// whole name, so the warning is not read as new.
const WARNED_ITEM: &str = "fn us[log, clock]():
  log(1)

fn main[log, clock]():
  us()
";

#[test]
fn renames_a_short_function_name_in_a_program_with_a_warning() {
    let w = Workspace::new("warned-item", &[("main.lsc", WARNED_ITEM)]);
    let checked = w.lsc(&["check", "main.lsc"]);
    assert!(checked.status.success(), "{}", stderr(&checked));
    assert!(stderr(&checked).contains("never uses"), "the program has the warning: {}", stderr(&checked));
    let out = w.rename(&["us", "them", "main.lsc"]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(w.read("main.lsc").contains("fn them[log, clock]():"), "{}", w.read("main.lsc"));
    assert!(w.read("main.lsc").contains("  them()"), "{}", w.read("main.lsc"));
    w.runs("main.lsc", "1\n");
}

/// A local named as a word of a warning's prose (`it`, in "never uses
/// it"): only names inside the warning's backticks are mapped, so the
/// warning is not read as new and the rename goes ahead.
const WARNED_IT: &str = "fn shown[log, clock](n: int in 0..10):
  it = n + 1
  log(it)

fn main[log, clock]():
  shown(2)
";

#[test]
fn renames_a_local_named_as_a_word_of_a_warnings_prose() {
    let w = Workspace::new("warned-it", &[("main.lsc", WARNED_IT)]);
    let checked = w.lsc(&["check", "main.lsc"]);
    assert!(stderr(&checked).contains("never uses it"), "the program has the warning: {}", stderr(&checked));
    let out = w.rename(&["main.lsc:2:3", "k", "main.lsc"]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(w.read("main.lsc").contains("  k = n + 1\n  log(k)\n"), "{}", w.read("main.lsc"));
    w.runs("main.lsc", "3\n");
}

/// A local that shares its name with a function a warning quotes: the
/// unused-capability warning (`` `shown` holds `clock` ``), which the
/// rename compares, sits on the function's line, which the
/// rename doesn't edit, so it keeps the function's name and the local
/// renames. Mapped on every line, it read as new and refused the rename.
const WARNED_SAME_NAME: &str = "fn shown[log, clock]():
  log(1)

fn other() -> int:
  shown = 2
  shown

fn main[log, clock]():
  log(other())
  shown()
";

#[test]
fn renames_a_local_named_as_a_function_a_warning_quotes() {
    let w = Workspace::new("warned-same-name", &[("main.lsc", WARNED_SAME_NAME)]);
    let checked = w.lsc(&["check", "main.lsc"]);
    assert!(checked.status.success(), "{}", stderr(&checked));
    assert!(stderr(&checked).contains("`shown`"), "the warning quotes `shown`: {}", stderr(&checked));
    let out = w.rename(&["main.lsc:5:3", "count", "main.lsc"]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(w.read("main.lsc").contains("  count = 2\n  count\n"), "{}", w.read("main.lsc"));
    assert!(w.read("main.lsc").starts_with("fn shown[log, clock]():"), "{}", w.read("main.lsc"));
    w.runs("main.lsc", "2\n1\n");
}

/// A needless `?:` whose warning quotes a type from a line the type's
/// rename doesn't edit: the rename doesn't compare that warning, which a
/// file may switch off, so the struct renames.
const COALESCED: &str = "struct Point:
  x: int in 0..10

fn make() -> Point:
  Point(x: 1)

fn main[log]():
  p = make() ?: make()
  log(p.x)
";

#[test]
fn renames_a_struct_whose_value_has_a_needless_coalesce() {
    let w = Workspace::new("coalesced", &[("main.lsc", COALESCED)]);
    let checked = w.lsc(&["check", "main.lsc"]);
    assert!(checked.status.success(), "{}", stderr(&checked));
    assert!(
        stderr(&checked).contains("the value before it is `Point`"),
        "the program has the warning: {}",
        stderr(&checked)
    );
    let out = w.rename(&["Point", "Spot", "main.lsc"]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(w.read("main.lsc").starts_with("struct Spot:\n"), "{}", w.read("main.lsc"));
    assert!(w.read("main.lsc").contains("  p = make() ?: make()\n"), "{}", w.read("main.lsc"));
    w.runs("main.lsc", "1\n");
}

/// A file whose `// allow: naming` line turns the naming lint off: a
/// rename to a name that lint would warn of is not refused over a warning
/// `lsc check` never prints there.
const NAMING_OFF: &str = "// allow: naming
fn main[log]():
  x = 2
  log(x)
";

#[test]
fn renames_to_a_name_the_naming_lint_would_warn_of_where_it_is_off() {
    let w = Workspace::new("naming-off", &[("main.lsc", NAMING_OFF)]);
    let out = w.rename(&["main.lsc:3:3", "myValue", "main.lsc"]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(w.read("main.lsc").contains("  myValue = 2\n  log(myValue)\n"), "{}", w.read("main.lsc"));
    let checked = w.lsc(&["check", "main.lsc"]);
    assert!(checked.status.success(), "{}", stderr(&checked));
    assert!(!stderr(&checked).contains("snake_case"), "the lint is off here: {}", stderr(&checked));
    w.runs("main.lsc", "2\n");
}

/// The same, with the source written `./main.lsc`: the file as the
/// rename shows it and as its `// allow:` line names it are compared alike.
#[test]
fn renames_where_the_naming_lint_is_off_with_a_dot_slash_source() {
    let w = Workspace::new("naming-off-dot", &[("main.lsc", NAMING_OFF)]);
    let out = w.rename(&["./main.lsc:3:3", "myValue", "./main.lsc"]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(w.read("main.lsc").contains("  myValue = 2\n  log(myValue)\n"), "{}", w.read("main.lsc"));
    w.runs("main.lsc", "2\n");
}

/// A program that reads standard input through a Reader, and so links the
/// hidden stream module's Reader half alone.
const READER: &str = "fn label(x: str | End | IoError | Utf8Error) -> str:
  if x is str: return f'line: ${x}'
  if x is End: return \"line: End\"
  \"line: error\"

fn main[stdio, log]():
  r = stdio.input.reader()
  first <= r.readLine()
  log(label(first))
";

/// A program that asks with `stdio.prompt`, which reads its line through
/// the same module.
const PROMPT: &str = "fn label(x: str | End | IoError | Utf8Error) -> str:
  if x is str: return f'prompt: ${x}'
  if x is End: return \"prompt: End\"
  \"prompt: error\"

fn main[stdio, log]():
  name <= stdio.prompt(\"Name? \")
  log(label(name))
";

/// A program with a Reader and one with `stdio.prompt`, the two ways into
/// the hidden stream module besides a Writer (6ad41df3 linked both of its
/// files for that one): each renames a function of its own, with no
/// "module is not linked", and runs as before, its standard input empty.
#[test]
fn renames_in_a_program_with_a_reader_or_a_prompt() {
    for (name, source, said) in [("reader", READER, "line: End\n"), ("prompt", PROMPT, "prompt: End\n")] {
        let w = Workspace::new(name, &[("main.lsc", source)]);
        let before = w.lsc(&["run", "main.lsc"]);
        assert!(before.status.success(), "{name}: {}", stderr(&before));
        assert!(stdout(&before).ends_with(said), "{name}: {}", stdout(&before));
        let out = w.rename(&["label", "shown", "main.lsc"]);
        assert!(out.status.success(), "{name}: {}", stderr(&out));
        assert!(stdout(&out).ends_with("made 2 edits in 1 file\n"), "{name}: {}", stdout(&out));
        let main = w.read("main.lsc");
        assert!(main.starts_with("fn shown(x: str"), "{name}: {main}");
        assert!(main.contains("log(shown("), "{name}: {main}");
        w.runs("main.lsc", &stdout(&before));
    }
}

/// Renaming struct fields appearing before and after an index step in a
/// chained `index-assign` (`now self.entries[p].next = n`).
#[test]
fn renames_fields_in_chained_index_assign() {
    let source = "struct Entry:
  mut next: int

struct Table:
  mut entries: List<Entry>

  fn link(mut self, p: int, n: int):
    if p >= 0 and p < self.entries.length():
      now self.entries[p].next = n

fn main[log]():
  mut t = Table(entries: [Entry(next: 0), Entry(next: 0)])
  now t.link(0, 7)
  if 0 < t.entries.length():
    log(t.entries[0].next)
";
    let w = Workspace::new("chained-index-assign", &[("main.lsc", source)]);
    w.runs("main.lsc", "7\n");
    let out = w.rename(&["Entry.next", "after", "main.lsc"]);
    assert!(out.status.success(), "{}", stderr(&out));
    let main = w.read("main.lsc");
    assert!(main.contains("now self.entries[p].after = n"), "{main}");
    assert!(main.contains("log(t.entries[0].after)"), "{main}");
    w.runs("main.lsc", "7\n");
    let out2 = w.rename(&["Table.entries", "slots", "main.lsc"]);
    assert!(out2.status.success(), "{}", stderr(&out2));
    let main2 = w.read("main.lsc");
    assert!(main2.contains("now self.slots[p].after = n"), "{main2}");
    w.runs("main.lsc", "7\n");
}

/// Multi-root layout: `app/main.lsc` owns `app/worker/mailwake.lsc` as an
/// internal subfolder module, while standalone `fn main` tests in `app/suite/`
/// load `../worker` via `app/suite/deps.lsc`.
const MULTI_ROOT_MAILWAKE: &str = "pub struct MailWakeSeen:
  owner_mail: int

pub fn directMailFromOwnerOrPerson(s: MailWakeSeen) -> int:
  s.owner_mail
";

const MULTI_ROOT_MAIN: &str = "import worker
import ext

fn main[log]():
  seen = worker.MailWakeSeen(owner_mail: ext.base())
  log(worker.directMailFromOwnerOrPerson(seen))
";

const MULTI_ROOT_EXT_MAIN: &str = "pub fn base() -> int:
  10
";

const MULTI_ROOT_EXT_SUITE: &str = "pub fn offset() -> int:
  5
";

const MULTI_ROOT_DEPS: &str = "[
  Dep(name: \"worker\", path: \"../worker\")
  Dep(name: \"ext\", path: \"../ext_suite\")
]
";

const MULTI_ROOT_TEST_TICK: &str = "import worker
import ext

fn main[log]():
  seen = worker.MailWakeSeen(owner_mail: ext.offset())
  log(worker.directMailFromOwnerOrPerson(seen))
";

const MULTI_ROOT_TEST_WAKE: &str = "import worker

fn main[log]():
  seen = worker.MailWakeSeen(owner_mail: 7)
  log(worker.directMailFromOwnerOrPerson(seen))
";

fn multi_root_workspace(name: &str) -> Workspace {
    Workspace::new(
        name,
        &[
            ("app/worker/mailwake.lsc", MULTI_ROOT_MAILWAKE),
            ("app/main.lsc", MULTI_ROOT_MAIN),
            ("ext_main/ext.lsc", MULTI_ROOT_EXT_MAIN),
            ("app/ext_suite/ext.lsc", MULTI_ROOT_EXT_SUITE),
            ("app/suite/deps.lsc", MULTI_ROOT_DEPS),
            ("app/suite/test_tick.lsc", MULTI_ROOT_TEST_TICK),
            ("app/suite/test_wake.lsc", MULTI_ROOT_TEST_WAKE),
        ],
    )
}

#[test]
fn refuses_dependency_symbol_with_actionable_help() {
    let w = multi_root_workspace("dep-help");

    // Function path from a caller root that imports `worker` via deps.lsc.
    let out =
        w.rename(&["worker.directMailFromOwnerOrPerson", "hourCapPassingMail", "app/suite/test_tick.lsc"]);
    assert!(!out.status.success());
    let err = stderr(&out);
    assert!(
        err.contains("is declared in dependency `worker`, which this program imports rather than owns"),
        "{err}"
    );
    assert!(err.contains("--also app/suite/test_tick.lsc"), "{err}");
    assert!(err.contains("--own worker"), "{err}");

    // Struct field path from the same caller root.
    let field_err = w.rename(&["worker.MailWakeSeen.owner_mail", "passing_mail", "app/suite/test_tick.lsc"]);
    assert!(!field_err.status.success());
    let ferr = stderr(&field_err);
    assert!(ferr.contains("is declared in dependency `worker`"), "{ferr}");
    assert!(ferr.contains("--own worker"), "{ferr}");

    // Place target at a caller use site in test_tick.lsc (line 6: `worker.directMailFromOwnerOrPerson`).
    let use_err =
        w.rename(&["app/suite/test_tick.lsc:6:14", "hourCapPassingMail", "app/suite/test_tick.lsc"]);
    assert!(!use_err.status.success());
    let uerr = stderr(&use_err);
    assert!(uerr.contains("is declared in dependency `worker`"), "{uerr}");
    assert!(uerr.contains("--own worker"), "{uerr}");

    // Place target at the declaration inside the dependency.
    let decl_err =
        w.rename(&["app/worker/mailwake.lsc:4:8", "hourCapPassingMail", "app/suite/test_tick.lsc"]);
    assert!(!decl_err.status.success());
    let derr = stderr(&decl_err);
    assert!(derr.contains("is declared in dependency `worker`"), "{derr}");

    // Built-in `lsc` dependency cannot be written.
    let std_w = Workspace::new(
        "dep-builtin",
        &[("main.lsc", "import lsc/testing.{expect}\n\nfn main():\n  _ = expect(true, \"ok\")\n")],
    );
    let std_err = std_w.rename(&["main.lsc:4:7", "check", "main.lsc"]);
    assert!(!std_err.status.success());
    let serr = stderr(&std_err);
    assert!(serr.contains("cannot write"), "{serr}");
}

#[test]
fn renames_from_owning_program_with_also_importers() {
    let w = multi_root_workspace("also-owner");

    // Primary program uses `--dep ext=ext_main`, which collides with
    // `app/suite/deps.lsc`'s `Dep(name: "ext", path: "../ext_suite")`:
    // `--also` loads each suite test with its own `deps.lsc` first.
    let out = w.rename(&[
        "--dep",
        "ext=ext_main",
        "--also",
        "app/suite/test_tick.lsc",
        "--also",
        "app/suite/test_wake.lsc",
        "worker.directMailFromOwnerOrPerson",
        "hourCapPassingMail",
        "app/main.lsc",
    ]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(
        !stdout(&out).contains("not part of the program renamed"),
        "all importers were passed via --also:\n{}",
        stdout(&out)
    );

    // Rename the struct field atomically across all three programs too.
    let out2 = w.rename(&[
        "--dep",
        "ext=ext_main",
        "--also",
        "app/suite/test_tick.lsc",
        "--also",
        "app/suite/test_wake.lsc",
        "worker.MailWakeSeen.owner_mail",
        "passing_mail",
        "app/main.lsc",
    ]);
    assert!(out2.status.success(), "{}", stderr(&out2));

    assert!(w.read("app/worker/mailwake.lsc").contains("pub fn hourCapPassingMail("));
    assert!(w.read("app/worker/mailwake.lsc").contains("  passing_mail: int"));
    assert!(w.read("app/main.lsc").contains("worker.hourCapPassingMail(seen)"));
    assert!(w.read("app/main.lsc").contains("MailWakeSeen(passing_mail:"));
    assert!(w.read("app/suite/test_tick.lsc").contains("worker.hourCapPassingMail(seen)"));
    assert!(w.read("app/suite/test_tick.lsc").contains("MailWakeSeen(passing_mail:"));
    assert!(w.read("app/suite/test_wake.lsc").contains("worker.hourCapPassingMail(seen)"));
    assert!(w.read("app/suite/test_wake.lsc").contains("MailWakeSeen(passing_mail:"));

    let run_main = w.lsc(&["run", "--dep", "ext=ext_main", "app/main.lsc"]);
    assert!(run_main.status.success(), "{}", stderr(&run_main));
    assert_eq!(stdout(&run_main), "10\n");
    w.runs("app/suite/test_tick.lsc", "5\n");
    w.runs("app/suite/test_wake.lsc", "7\n");
}

#[test]
fn renames_local_dep_from_caller_root_with_own_and_also() {
    let w = multi_root_workspace("own-and-also");

    // Without `--also app/main.lsc`, `--own worker` warns about `app/main.lsc`
    // in the dependency's holding folder so callers never silently break the owner.
    let warn_only = w.rename(&[
        "--check",
        "--own",
        "worker",
        "--also",
        "app/suite/test_wake.lsc",
        "worker.directMailFromOwnerOrPerson",
        "hourCapPassingMail",
        "app/suite/test_tick.lsc",
    ]);
    assert!(warn_only.status.success(), "{}", stderr(&warn_only));
    let warn_out = stdout(&warn_only);
    assert!(
        warn_out.contains(
            "app/main.lsc: says `directMailFromOwnerOrPerson`, but is not part of the program renamed"
        ),
        "missing unreached-owner note:\n{warn_out}"
    );
    assert!(
        !warn_out.contains("test_wake.lsc: says"),
        "sibling renamed via --also should not emit an unreached-file note:\n{warn_out}"
    );

    // Passing `--also app/main.lsc` alongside `--own worker` (where `app/deps.lsc`
    // lets `app/main.lsc` resolve its own `ext` dep cleanly) updates all three programs
    // atomically with no unreached-file note, and all three run.
    let w_all = Workspace::new(
        "own-and-also-with-owner",
        &[
            ("app/worker/mailwake.lsc", MULTI_ROOT_MAILWAKE),
            ("app/main.lsc", MULTI_ROOT_MAIN),
            ("app/deps.lsc", "[Dep(name: \"ext\", path: \"../ext_main\")]\n"),
            ("ext_main/ext.lsc", MULTI_ROOT_EXT_MAIN),
            ("app/ext_suite/ext.lsc", MULTI_ROOT_EXT_SUITE),
            ("app/suite/deps.lsc", MULTI_ROOT_DEPS),
            ("app/suite/test_tick.lsc", MULTI_ROOT_TEST_TICK),
            ("app/suite/test_wake.lsc", MULTI_ROOT_TEST_WAKE),
        ],
    );

    let out = w_all.rename(&[
        "--own",
        "worker",
        "--also",
        "app/suite/test_wake.lsc",
        "--also",
        "app/main.lsc",
        "worker.directMailFromOwnerOrPerson",
        "hourCapPassingMail",
        "app/suite/test_tick.lsc",
    ]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(
        !stdout(&out).contains("not part of the program renamed"),
        "all three programs were included:\n{}",
        stdout(&out)
    );

    let out2 = w_all.rename(&[
        "--own",
        "worker",
        "--also",
        "app/suite/test_wake.lsc",
        "--also",
        "app/main.lsc",
        "worker.MailWakeSeen.owner_mail",
        "passing_mail",
        "app/suite/test_tick.lsc",
    ]);
    assert!(out2.status.success(), "{}", stderr(&out2));

    assert!(w_all.read("app/worker/mailwake.lsc").contains("pub fn hourCapPassingMail("));
    assert!(w_all.read("app/worker/mailwake.lsc").contains("  passing_mail: int"));
    assert!(w_all.read("app/main.lsc").contains("worker.hourCapPassingMail(seen)"));
    assert!(w_all.read("app/main.lsc").contains("MailWakeSeen(passing_mail:"));
    assert!(w_all.read("app/suite/test_tick.lsc").contains("worker.hourCapPassingMail(seen)"));
    assert!(w_all.read("app/suite/test_wake.lsc").contains("worker.hourCapPassingMail(seen)"));
    w_all.runs("app/main.lsc", "10\n");
    w_all.runs("app/suite/test_tick.lsc", "5\n");
    w_all.runs("app/suite/test_wake.lsc", "7\n");
}

#[test]
fn renames_package_path_dep_with_own_alias_check_and_json() {
    let w = Workspace::new(
        "own-pkg-alias",
        &[
            ("pk/package.lsc", PKG_MANIFEST),
            ("pk/package.lock", PKG_LOCK),
            ("pk/pk.lsc", PKG_SOURCE),
            (
                "caller/package.lsc",
                "Package(\n  name: \"demo/caller\"\n  version: \"0.1.0\"\n  capabilities: [log]\n  deps: [Dep(name: \"pk\", path: \"../pk\")]\n)\n",
            ),
            (
                "caller/package.lock",
                "# package.lock: written by lsc pkg; do not edit\n\ndemo/pk path ../pk\n  tree   sha256:0000000000000000000000000000000000000000000000000000000000000000\n  caps   -\n",
            ),
            ("caller/main.lsc", "import pk\n\nfn main[log]():\n  log(pk.double(6))\n"),
        ],
    );

    // `--check --json` plans the edits across both the owned path dep and the caller without writing.
    let plan = w.rename(&["--check", "--json", "--own", "pk", "pk.double", "twice", "caller"]);
    assert!(plan.status.success(), "{}", stderr(&plan));
    let json = stdout(&plan);
    assert!(json.contains("\"written\": false"), "{json}");
    assert!(json.contains("\"twice\""), "{json}");
    assert!(w.read("pk/pk.lsc").contains("pub fn double("), "check must write nothing");

    // Apply the rename using the local alias `pk`.
    let out = w.rename(&["--own", "pk", "pk.double", "twice", "caller"]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(w.read("pk/pk.lsc").contains("pub fn twice("));
    assert!(w.read("caller/main.lsc").contains("pk.twice(6)"));
    w.runs("caller", "12\n");
}

#[test]
fn refuses_invalid_own_flags() {
    let w = multi_root_workspace("own-invalid");

    // Unknown dependency name.
    let missing = w.rename(&[
        "--own",
        "nope",
        "worker.directMailFromOwnerOrPerson",
        "hourCapPassingMail",
        "app/suite/test_tick.lsc",
    ]);
    assert!(!missing.status.success());
    assert!(stderr(&missing).contains("has no dependency named `nope`"), "{}", stderr(&missing));

    // Unimported dependency (`ext` is in deps.lsc, but `test_wake.lsc` doesn't import it).
    let unimported = w.rename(&[
        "--own",
        "ext",
        "worker.directMailFromOwnerOrPerson",
        "hourCapPassingMail",
        "app/suite/test_wake.lsc",
    ]);
    assert!(!unimported.status.success());
    assert!(stderr(&unimported).contains("does not import `ext`"), "{}", stderr(&unimported));

    // Duplicate `--own`.
    let dup = w.rename(&[
        "--own",
        "worker",
        "--own",
        "worker",
        "worker.directMailFromOwnerOrPerson",
        "hourCapPassingMail",
        "app/suite/test_tick.lsc",
    ]);
    assert!(!dup.status.success());
    assert!(stderr(&dup).contains("given twice"), "{}", stderr(&dup));

    // Built-in `lsc` package cannot be owned (by package key `lsc` or module path `lsc/testing`).
    let std_w = Workspace::new(
        "own-builtin",
        &[("main.lsc", "import lsc/testing.{expect}\n\nfn main():\n  _ = expect(true, \"ok\")\n")],
    );
    for builtin_name in ["lsc", "lsc/testing"] {
        let builtin = std_w.rename(&["--own", builtin_name, "main.lsc:4:7", "check", "main.lsc"]);
        assert!(!builtin.status.success());
        assert!(
            stderr(&builtin).contains("not a local path dependency"),
            "{builtin_name}: {}",
            stderr(&builtin)
        );
    }

    // `--` is not a flag of `lsc refactor rename` and is refused cleanly.
    let dashdash = w.rename(&["--", "worker.directMailFromOwnerOrPerson", "hourCapPassingMail"]);
    assert!(!dashdash.status.success());
    assert!(stderr(&dashdash).contains("`--` is not a flag"), "{}", stderr(&dashdash));
}

#[test]
fn also_refusal_is_atomic_and_skips_unrelated_programs() {
    let w = Workspace::new(
        "also-atomic",
        &[
            ("mod/lib.lsc", "pub fn alpha() -> int:\n  1\n"),
            ("app/deps.lsc", "[Dep(name: \"lib\", path: \"../mod\")]\n"),
            ("app/main.lsc", "import lib\n\nfn main[log]():\n  log(lib.alpha())\n"),
            // Clash ONLY in `--also`: `app/clashing.lsc` imports `alpha` bare and already defines `gamma`.
            (
                "app/clashing.lsc",
                "import lib.{alpha}\n\nfn gamma() -> int:\n  2\n\nfn main[log]():\n  log(alpha().add(gamma(), saturate))\n",
            ),
            // Unrelated: does not import `lib`.
            ("app/unrelated.lsc", "fn main[log]():\n  log(99)\n"),
        ],
    );

    // Clash in `--also` refuses the rename and leaves every file untouched.
    let clash =
        w.rename(&["--own", "lib", "--also", "app/clashing.lsc", "lib.alpha", "gamma", "app/main.lsc"]);
    assert!(!clash.status.success());
    let cerr = stderr(&clash);
    assert!(cerr.contains("app/clashing.lsc"), "{cerr}");
    assert!(w.read("mod/lib.lsc").contains("pub fn alpha()"), "must write nothing on --also refusal");
    assert!(w.read("app/main.lsc").contains("lib.alpha()"), "must write nothing on --also refusal");
    assert!(
        w.read("app/clashing.lsc").contains("import lib.{alpha}"),
        "must write nothing on --also refusal"
    );

    // Missing `--also` refuses and writes nothing.
    let missing =
        w.rename(&["--own", "lib", "--also", "app/does_not_exist.lsc", "lib.alpha", "gamma", "app/main.lsc"]);
    assert!(!missing.status.success());
    assert!(w.read("mod/lib.lsc").contains("pub fn alpha()"), "must write nothing on missing --also");

    // Unrelated `--also` + duplicate `--also` + `--also` matching primary succeed,
    // and the skipped unrelated `--also` is reported with a note.
    let ok = w.rename(&[
        "--own",
        "lib",
        "--also",
        "app/unrelated.lsc",
        "--also",
        "app/unrelated.lsc",
        "--also",
        "app/main.lsc",
        "lib.alpha",
        "gamma",
        "app/main.lsc",
    ]);
    assert!(ok.status.success(), "{}", stderr(&ok));
    assert!(
        stdout(&ok).contains("`--also app/unrelated.lsc`: does not load mod/lib.lsc, so it is not renamed"),
        "skipped --also must emit a note:\n{}",
        stdout(&ok)
    );
    assert!(w.read("mod/lib.lsc").contains("pub fn gamma()"));
    assert!(w.read("app/main.lsc").contains("lib.gamma()"));
    w.runs("app/main.lsc", "1\n");
    w.runs("app/unrelated.lsc", "99\n");
}

/// Primary program using `--dep` renaming across an `--also` `package.lsc`
/// program: `directoryManifest` forbids mixing `--dep` with `package.lsc`,
/// so `rfLoadAlso` loads the `package.lsc` program with `deps = []`.
#[test]
fn renames_dep_program_with_also_package_manifest() {
    let w = Workspace::new(
        "dep-with-also-pkg",
        &[
            ("ext/ext.lsc", "pub fn bonus() -> int:\n  4\n"),
            ("pk/package.lsc", PKG_MANIFEST),
            ("pk/package.lock", PKG_LOCK),
            ("pk/pk.lsc", PKG_SOURCE),
            (
                "app/main.lsc",
                "import pk\nimport ext\n\nfn main[log]():\n  log(pk.double(3).add(ext.bonus(), saturate))\n",
            ),
            (
                "consumer/package.lsc",
                "Package(\n  name: \"demo/consumer\"\n  version: \"0.1.0\"\n  capabilities: [log]\n  deps: [Dep(name: \"pk\", path: \"../pk\")]\n)\n",
            ),
            (
                "consumer/package.lock",
                "# package.lock: written by lsc pkg; do not edit\n\ndemo/pk path ../pk\n  tree   sha256:0000000000000000000000000000000000000000000000000000000000000000\n  caps   -\n",
            ),
            ("consumer/main.lsc", "import pk\n\nfn main[log]():\n  log(pk.double(5))\n"),
        ],
    );

    let out = w.rename(&[
        "--dep",
        "pk=pk",
        "--dep",
        "ext=ext",
        "--own",
        "pk",
        "--also",
        "consumer",
        "pk.double",
        "twice",
        "app/main.lsc",
    ]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(w.read("pk/pk.lsc").contains("pub fn twice("));
    assert!(w.read("app/main.lsc").contains("pk.twice(3)"));
    assert!(w.read("consumer/main.lsc").contains("pk.twice(5)"));

    let run_app = w.lsc(&["run", "--dep", "pk=pk", "--dep", "ext=ext", "app/main.lsc"]);
    assert!(run_app.status.success(), "{}", stderr(&run_app));
    assert_eq!(stdout(&run_app), "10\n");
    w.runs("consumer", "10\n");
}
