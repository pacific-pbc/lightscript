//! What the tests of the LightScript OT package, lib/ot, share: the
//! vectors in lib/ot/tests/ (docs/ot.md, "Vector files"), the lines the
//! vectors program must print for them, the reference's property-test
//! digest, the vectors program and the benchmark in parts, and the node and
//! browser hosts. tests/ot_lsc.rs, tests/ot_lsc_vectors.rs,
//! tests/ot_lsc_node.rs and tests/ot_lsc_bench.rs each run some of the
//! parts, so that no test runs the whole of a program. Their tests share
//! one native build of each program, and each node test builds its part.
//! Each test file declares `mod ot;` (tests/ot/, the spec's reference),
//! which this module uses as `crate::ot`.
#![allow(dead_code)]

#[path = "../support/shared_build.rs"]
mod shared_build;

#[path = "../support/chrome.rs"]
mod chrome;
pub use chrome::*;

#[path = "../support/lsc_test_compiler.rs"]
mod lsc_test_compiler;

use crate::ot::crdt_reference::{hex, jcs, sha256};
use crate::ot::json;
use crate::ot::json::Json;
use crate::ot::reference::{
    APPLY_BUDGET, ATOM, Addr, Block, Charge, Component, Mark, Op, Side, TRANSFORM_BUDGET, Tail, Tree, Unit,
    Value, apply, apply_charged, mark_key, number, op_json, string, transform, tree_json,
};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::rc::Rc;

pub fn invoke(directory: &Path, arguments: &[&str]) -> Output {
    Command::new(lsc_test_compiler::path()).current_dir(directory).args(arguments).output().unwrap()
}

pub fn succeeded(output: Output) -> String {
    assert!(
        output.status.success(),
        "{:?}\nstdout:\n{}\nstderr:\n{}",
        output.status,
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

pub fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

pub fn tests_directory() -> PathBuf {
    root().join("lib/ot/tests")
}

/// Copies a test application outside `lib/ot` and points its relative
/// dependency paths at the library directories, as tests/l2_crdt.rs does.
pub fn workspace(name: &str, manifest: &str, source: &str, dependencies: &[(&str, &str)]) -> PathBuf {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("ot-lsc")
        .join(format!("{name}-{}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    write_workspace(&directory, manifest, source, dependencies);
    directory
}

/// `workspace`'s application, written into `directory`.
pub fn write_workspace(directory: &Path, manifest: &str, source: &str, dependencies: &[(&str, &str)]) {
    let mut manifest = manifest.to_string();
    for (relative, library) in dependencies {
        let absolute = root().join(library);
        manifest =
            manifest.replace(&format!("path: \"{relative}\""), &format!("path: \"{}\"", absolute.display()));
    }
    std::fs::write(directory.join("package.lsc"), manifest).unwrap();
    std::fs::write(directory.join("main.lsc"), source).unwrap();
    succeeded(invoke(directory, &["pkg", "lock", "."]));
}

pub fn vectors_program() -> PathBuf {
    workspace(
        "vectors",
        include_str!("../../lib/ot/tests/package.lsc"),
        include_str!("../../lib/ot/tests/main.lsc"),
        &[("..", "lib/ot"), ("../../json", "lib/json")],
    )
}

/// The file names in one vector directory, without `.json`, sorted.
pub fn stems(directory_name: &str) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(tests_directory().join(directory_name))
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .map(|file| file.strip_suffix(".json").unwrap().to_string())
        .collect();
    names.sort();
    names
}

/// The `name` of each case in one of the single-file vector sets.
pub fn case_names(file: &str) -> Vec<String> {
    section_names(file, "cases")
}

/// The `name` of each item in one section of a single-file vector set.
pub fn section_names(file: &str, section: &str) -> Vec<String> {
    let text = std::fs::read_to_string(tests_directory().join(file)).unwrap();
    let root = json::parse(&text).unwrap();
    root.field(section).list().iter().map(|case| case.field("name").str().to_string()).collect()
}

/// One set of vectors: what it is, and the `pass` line the vectors program
/// must print for each of its vectors, in file order. The names, and so the
/// count, come from the vector files themselves, never from a number
/// written here, so a spec PR that adds vectors needs no change to this
/// test.
pub struct VectorSet {
    pub what: &'static str,
    pub lines: Vec<String>,
}

pub fn vector_set(what: &'static str, prefix: &str, names: Vec<String>) -> VectorSet {
    assert!(!names.is_empty(), "{what}: the vector file holds no vectors");
    VectorSet { what, lines: names.iter().map(|name| format!("pass {prefix}{name}")).collect() }
}

/// Every vector set, in the order the vectors program runs them.
pub fn vector_sets() -> Vec<VectorSet> {
    vec![
        vector_set("scenario vectors", "", stems("vectors")),
        vector_set("error vectors", "error/", stems("error-vectors")),
        vector_set("limit vectors", "limit/", case_names("limit-vectors.json")),
        vector_set("wire vectors", "wire/", case_names("wire-vectors.json")),
        vector_set("canonical vectors", "canonical/", case_names("canonical-vectors.json")),
        vector_set("server-key vectors", "server-key/", case_names("server-key-vectors.json")),
        vector_set("server-fork vectors", "server-fork/", case_names("server-fork-vectors.json")),
        vector_set("kept proofs", "kept/", section_names("server-fork-vectors.json", "kept")),
        vector_set(
            "rotation proofs",
            "rotation-proof/",
            section_names("server-fork-vectors.json", "rotation_proofs"),
        ),
        vector_set(
            "shared proofs",
            "shared-proof/",
            section_names("server-fork-vectors.json", "shared_proofs"),
        ),
        vector_set("log vectors", "log/", case_names("log-vectors.json")),
        vector_set("author-fork vectors", "author-fork/", case_names("author-fork-vectors.json")),
    ]
}

/// No vector is skipped: for each set, the number of its vectors that the
/// program passed equals the number in its file, and each passes once.
pub fn assert_every_vector_ran(output: &[&str]) {
    for set in vector_sets() {
        let ran =
            set.lines.iter().filter(|line| output.iter().filter(|out| *out == line).count() == 1).count();
        let missing: Vec<&String> =
            set.lines.iter().filter(|line| !output.contains(&line.as_str())).collect();
        assert_eq!(
            ran,
            set.lines.len(),
            "{}: {ran} of the file's {} vectors ran natively; missing {missing:?}",
            set.what,
            set.lines.len()
        );
    }
}

/// Every line the vectors program must print, in order: one `pass` per
/// scenario, error, limit, wire, canonical-bytes, server-key, server-fork,
/// kept-proof, rotation-proof, shared-proof and log vector, then the
/// package's own cases, with the reference's property-test digest after
/// `tp1-random` and one `pass` per author-fork vector among them, then the
/// tally of `pass` lines. The program refuses a vector file with an unknown
/// top-level member, so no section is skipped.
pub fn expected_lines() -> Vec<String> {
    let sets = vector_sets();
    let [scenarios, errors, limits, rest @ .., author_forks] = sets.as_slice() else {
        unreachable!("vector_sets lists twelve sets")
    };
    let mut lines: Vec<String> = scenarios.lines.clone();
    lines.extend(errors.lines.iter().cloned());
    lines.push("pass limits".to_string());
    lines.extend(limits.lines.iter().cloned());
    lines.push("pass wire-limits".to_string());
    // The wire, canonical, server-key, server-fork, kept, rotation-proof,
    // shared-proof and log vectors.
    for set in rest {
        lines.extend(set.lines.iter().cloned());
    }
    for case in [
        "tamper",
        "error-kinds",
        "units",
        "marks",
        "markdown",
        "attacks",
        "ops",
        "tp1-random-checks",
        "tp1-random",
    ] {
        lines.push(format!("pass {case}"));
    }
    // The property test's outputs, chained: they must be the reference's.
    lines.push(format!("tp1-digest {}", reference_tp1_digest()));
    let cases = [
        "text-transform",
        "client-expired",
        "client-refusals",
        "client-message-cap",
        "client-body-cap",
        "client-fork",
        "wire",
        "negative-base",
        "server-checks-ops",
        "server-boundary",
        "reader",
        "ack-head-first",
        "clip",
        "client-prov",
        "client-restore",
        "client-restore-buffer",
        "client-restore-in-flight",
        "head-at-base",
        "retroactive-rotation",
        "rotation-fork",
        "two-rotations",
        "rotation-zero",
        "shared-proof",
        "server-rotates-once",
        "rotation-back",
        "log-end",
        "bare-ids",
        "shared-proof-cap",
        "shared-proof-reader",
        "key-form",
    ];
    for case in cases {
        lines.push(format!("pass {case}"));
    }
    lines.extend(author_forks.lines.iter().cloned());
    for case in [
        "author-fork-vectors",
        "author-fork-reader",
        "author-fork-histories",
        "author-fork-batch",
        "author-fork-transformed",
        "author-fork-chain-cap",
        "author-fork-fields",
        "author-fork-forgotten-in-chain",
        "author-fork",
        "client-ids",
        "note-binding",
        "log-keys",
        "host-kinds",
        "host-rule",
        "host-rule-replay",
        "message-count",
    ] {
        lines.push(format!("pass {case}"));
    }
    let passed = lines.iter().filter(|line| line.starts_with("pass ")).count();
    lines.push(format!("passed={passed} failed=0"));
    lines
}

// The reference's property test (tests/ot_vectors.rs, `Random` and
// `tp1_holds_on_random_op_pairs`), call for call, so that the vectors
// program's `tp1-random` case, which draws the same pairs, can be compared
// output for output. The generator is copied rather than shared because
// tests/ot/ and tests/ot_vectors.rs belong to the spec.

pub fn paragraph(id: &str, text: &str) -> Block {
    Block {
        kind: "paragraph".to_string(),
        props: BTreeMap::from([("id".to_string(), string(id))]),
        units: text.chars().map(|ch| Unit { ch, marks: BTreeMap::new() }).collect(),
        children: Vec::new(),
    }
}

pub fn mark(kind: &str) -> Mark {
    Mark { kind: kind.to_string(), props: BTreeMap::new() }
}

pub fn marked(mut block: Block, m: &Mark, from: usize, to: usize) -> Block {
    for unit in &mut block.units[from..to] {
        unit.marks.insert(Rc::from(mark_key(m).as_str()), Rc::new(m.clone()));
    }
    block
}

pub fn insert_block(slot: &[u64], block: Block) -> Component {
    Component::Insert { at: Addr { block: slot.to_vec(), tail: Tail::Node }, value: Value::Block(block) }
}

pub fn delete_block(path: &[u64]) -> Component {
    Component::Delete { at: Addr { block: path.to_vec(), tail: Tail::Node } }
}

pub struct Random {
    state: u64,
    fresh: u64,
}

impl Random {
    fn next(&mut self) -> u64 {
        self.state ^= self.state << 13;
        self.state ^= self.state >> 7;
        self.state ^= self.state << 17;
        self.state
    }

    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }

    fn pick<'a, T>(&mut self, items: &'a [T]) -> &'a T {
        &items[self.below(items.len() as u64) as usize]
    }

    fn text(&mut self, max: u64) -> Vec<char> {
        let pool = ['a', 'b', 'é', '😀', ATOM, ' '];
        (0..self.below(max + 1)).map(|_| *self.pick(&pool)).collect()
    }

    fn opaque(&mut self) -> Json {
        match self.below(4) {
            0 => number(self.below(100)),
            1 => string(if self.below(2) == 0 { "x" } else { "y" }),
            2 => Json::Bool(true),
            _ => Json::List(vec![number(1), Json::Null]),
        }
    }

    fn mark(&mut self) -> Mark {
        let kind = *self.pick(&["bold", "comment", "mention"]);
        let mut mark = mark(kind);
        if self.below(2) == 0 {
            mark.props.insert("id".to_string(), string("c1"));
        }
        mark
    }

    fn marks(&mut self, max: u64) -> Vec<Mark> {
        let mut by_key: BTreeMap<String, Mark> = BTreeMap::new();
        for _ in 0..self.below(max + 1) {
            let mark = self.mark();
            by_key.insert(mark_key(&mark), mark);
        }
        by_key.into_values().collect()
    }

    fn block(&mut self, depth: u32) -> Block {
        self.fresh += 1;
        let mut block = paragraph(&format!("n{}", self.fresh), "");
        block.kind = self.pick(&["paragraph", "heading"]).to_string();
        let text = self.text(4);
        block.units = text.iter().map(|ch| Unit { ch: *ch, marks: BTreeMap::new() }).collect();
        if self.below(2) == 0 {
            block.props.insert("k0".to_string(), self.opaque());
        }
        for _ in 0..self.below(3) {
            let len = block.units.len();
            if len == 0 {
                break;
            }
            let from = self.below(len as u64) as usize;
            let to = from + 1 + self.below((len - from) as u64) as usize;
            block = marked(block, &self.mark(), from, to);
        }
        if depth < 2 && self.below(2) == 0 {
            block.children = (0..self.below(3)).map(|_| self.block(depth + 1)).collect();
        }
        block
    }

    fn tree(&mut self) -> Tree {
        let mut meta = BTreeMap::new();
        if self.below(2) == 0 {
            meta.insert("k0".to_string(), self.opaque());
        }
        Tree { meta, body: (0..1 + self.below(3)).map(|_| self.block(0)).collect() }
    }

    fn component(&mut self, tree: &Tree) -> Component {
        let paths = block_paths(tree);
        let lists = {
            let mut lists = vec![Vec::new()];
            lists.extend(paths.iter().cloned());
            lists
        };
        loop {
            let kind = self.below(11);
            if paths.is_empty() && kind != 3 {
                continue;
            }
            let path = if paths.is_empty() { Vec::new() } else { self.pick(&paths).clone() };
            let empty = paragraph("none", "");
            let block = if paths.is_empty() { &empty } else { block_at(tree, &path) };
            let len = block.units.len() as u64;
            match kind {
                0 | 1 => {
                    let at = self.below(len + 1);
                    let text: Vec<char> =
                        (0..1 + self.below(2)).map(|_| *self.pick(&['x', 'y', ATOM])).collect();
                    let marks = self.marks(2);
                    return Component::TextInsert { block: path, at, text, marks };
                }
                2 if len > 0 => {
                    let at = self.below(len);
                    return Component::TextDelete { block: path, at, count: 1 + self.below(len - at) };
                }
                3 => {
                    let list = self.pick(&lists).clone();
                    let count = list_len(tree, &list);
                    let mut slot = list;
                    slot.push(self.below(count + 1));
                    let value = self.block(2);
                    return insert_block(&slot, value);
                }
                4 => return delete_block(&path),
                5 => {
                    let without = apply(tree, &[delete_block(&path)]).unwrap();
                    let mut lists = vec![Vec::new()];
                    lists.extend(block_paths(&without));
                    let list = self.pick(&lists).clone();
                    let count = list_len(&without, &list);
                    let mut slot = list;
                    slot.push(self.below(count + 1));
                    if slot == path {
                        continue;
                    }
                    return Component::Move { from: path, to: slot };
                }
                6 => {
                    return Component::Replace {
                        at: Addr { block: path, tail: Tail::Type },
                        value: string(self.pick(&["paragraph", "heading", "quote"])),
                    };
                }
                7 => {
                    let key = self.pick(&["k0", "k1"]).to_string();
                    let (props, at) = if self.below(3) == 0 {
                        (&tree.meta, Addr { block: Vec::new(), tail: Tail::Meta(key.clone()) })
                    } else {
                        (&block.props, Addr { block: path, tail: Tail::Prop(key.clone()) })
                    };
                    let value = self.opaque();
                    return if !props.contains_key(&key) {
                        Component::Insert { at, value: Value::Opaque(value) }
                    } else if self.below(2) == 0 {
                        Component::Delete { at }
                    } else {
                        Component::Replace { at, value }
                    };
                }
                8..=10 if len > 0 => {
                    let at = self.below(len);
                    let count = 1 + self.below(len - at);
                    let mark = self.mark();
                    return Component::Format { block: path, at, count, mark, add: self.below(2) == 0 };
                }
                _ => {}
            }
        }
    }

    fn op(&mut self, tree: &Tree) -> Op {
        let mut working = tree.clone();
        let mut op = Vec::new();
        for _ in 0..1 + self.below(3) {
            let component = self.component(&working);
            working = apply(&working, std::slice::from_ref(&component)).unwrap();
            op.push(component);
        }
        op
    }
}

pub fn block_paths(tree: &Tree) -> Vec<Vec<u64>> {
    fn walk(blocks: &[Block], prefix: &[u64], out: &mut Vec<Vec<u64>>) {
        for (i, block) in blocks.iter().enumerate() {
            let mut path = prefix.to_vec();
            path.push(i as u64);
            walk(&block.children, &path, out);
            out.push(path);
        }
    }
    let mut out = Vec::new();
    walk(&tree.body, &[], &mut out);
    out
}

pub fn block_at<'a>(tree: &'a Tree, path: &[u64]) -> &'a Block {
    let mut block = &tree.body[path[0] as usize];
    for index in &path[1..] {
        block = &block.children[*index as usize];
    }
    block
}

pub fn list_len(tree: &Tree, list: &[u64]) -> u64 {
    if list.is_empty() { tree.body.len() as u64 } else { block_at(tree, list).children.len() as u64 }
}

/// What `op` charges in the apply budget on `tree` (docs/ot.md, The server,
/// item 3.11.3).
pub fn charge_of(tree: &Tree, op: &[Component]) -> u64 {
    let mut charge = Charge::unlimited();
    apply_charged(tree, op, &mut charge).unwrap();
    charge.total
}

/// The SHA-256 chain the vectors program's `tp1-random` case prints: for
/// each of the reference's 5,000 random pairs, the JCS text of the tree,
/// both ops, `a` and `b` each transformed with each side, and the trees
/// `a` then `b` and `b` then `a` reach, each later op transformed with the
/// `Right` side, then the apply charges of `a` and `b` on the tree and of
/// each later op on the tree after the other, space-separated, then a
/// newline, hashed after the chain so far.
pub fn reference_tp1_digest() -> String {
    let mut random = Random { state: 0x9e3779b97f4a7c15, fresh: 0 };
    let mut digest = String::new();
    for _ in 0..5000 {
        let tree = random.tree();
        let a = random.op(&tree);
        let b = random.op(&tree);
        let b_right = transform(&b, &a, Side::Right);
        let a_right = transform(&a, &b, Side::Right);
        let after_a = apply(&tree, &a).unwrap();
        let after_b = apply(&tree, &b).unwrap();
        let one = apply(&after_a, &b_right).unwrap();
        let two = apply(&after_b, &a_right).unwrap();
        let parts = [
            jcs(&tree_json(&tree)),
            jcs(&op_json(&a)),
            jcs(&op_json(&b)),
            jcs(&op_json(&transform(&a, &b, Side::Left))),
            jcs(&op_json(&a_right)),
            jcs(&op_json(&transform(&b, &a, Side::Left))),
            jcs(&op_json(&b_right)),
            jcs(&tree_json(&one)),
            jcs(&tree_json(&two)),
            charge_of(&tree, &a).to_string(),
            charge_of(&tree, &b).to_string(),
            charge_of(&after_a, &b_right).to_string(),
            charge_of(&after_b, &a_right).to_string(),
        ];
        let line = format!("{}\n", parts.join(" "));
        digest = hex(&sha256(format!("{digest}{line}").as_bytes()));
    }
    digest
}

pub const NODE_SUFFIX: &str = ": not yet on the node target";

pub fn node_available() -> bool {
    let found = Command::new("node").arg("--version").output().is_ok_and(|o| o.status.success());
    // On CI the node runs must run: a missing `node` fails rather than skips.
    assert!(found || std::env::var_os("CI").is_none(), "`node` is not on PATH, and `CI` is set");
    found
}

/// The package's modules joined into one source, with imports and module
/// prefixes removed, and a pure `main` that reads, applies and transforms
/// an op and runs a server and a client, so that `lsc::node_blockers` can
/// list what else, past modules and capabilities, keeps lib/ot off node.
pub fn flattened_package() -> String {
    let mut source = String::new();
    for directory in ["lib/ot", "lib/json", "lib/sha256"] {
        let mut files: Vec<PathBuf> = std::fs::read_dir(root().join(directory))
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .filter(|path| path.extension().is_some_and(|e| e == "lsc") && !path.ends_with("package.lsc"))
            .collect();
        files.sort();
        for file in files {
            for line in std::fs::read_to_string(file).unwrap().lines() {
                if line.starts_with("import ") {
                    continue;
                }
                // Nothing is exported: an export boundary is its own node question.
                let line = line.strip_prefix("pub ").unwrap_or(line);
                source.push_str(&line.replace("json.", "").replace("sha256.", ""));
                source.push('\n');
            }
        }
    }
    source.push_str(
        r#"
struct ModelVerifier impl Verifier:
  fn verify(self, author: str, replica_key: str, bytes: str, sig: str) -> bool:
    sig == "valid"

struct ModelSigner impl Signer:
  fn key(self) -> str:
    "5e5e5e5e5e5e5e5e5e5e5e5e5e5e5e5e5e5e5e5e5e5e5e5e5e5e5e5e5e5e5e5e"
  fn sign(self, bytes: str) -> str:
    "valid"

struct ModelServerSigner impl ServerSigner:
  fn sign(self, server_key: str, bytes: str) -> str:
    "valid"

struct ModelServerVerifier impl StatementVerifier:
  fn verify(self, server_key: str, bytes: str, sig: str) -> bool:
    sig == "valid"

struct NoIds impl IdSource:
  fn random(self) -> str:
    ""

fn main[log]():
  op = parseOpText("[{\"at\": 1, \"marks\": [], \"p\": [\"body\", 0, \"text\"], \"ti\": \"x\"}]")
  tree = readTreeText("{\"body\": [{\"children\": [], \"marks\": [], \"props\": {\"id\": \"p\"}, \"text\": \"abc\", \"type\": \"paragraph\"}], \"meta\": {}}")
  if op is Op and tree is Tree:
    after = apply(tree, op)
    if after is Tree: print(markdown(after))
    print(opJson(transform(op, op, Left())))
    key = "6f6f6f6f6f6f6f6f6f6f6f6f6f6f6f6f6f6f6f6f6f6f6f6f6f6f6f6f6f6f6f6f"
    opened = newServer("n", key, tree, ModelServerSigner() as ServerSigner)
    made = newClient("a", "n", tree, key, ModelSigner() as Signer, ModelServerVerifier() as StatementVerifier, NoIds() as IdSource)
    if made is Client and opened is Server:
      mut server = opened
      mut client = made
      sent = now client.edit(op, 1)
      if sent is Message:
        reply = now server.receive(sent, ModelVerifier() as Verifier, PassAll() as Validator)
        print(replyJson("n", reply))
"#,
    );
    source
}

/// A LightScript string literal holding `text`.
pub fn literal(text: &str) -> String {
    let escaped = text.replace('\\', "\\\\").replace('"', "\\\"").replace('\n', "\\n");
    format!("\"{escaped}\"")
}

/// The vectors program cut before its `main[args, fs, log]`, and a body
/// for a function in its place: a statement that binds `scenarios` to
/// every scenario vector file as a literal, one that binds `errors` to the
/// error vector files, and the `Sources(...)` expression that holds them
/// and the other files.
pub fn pure_vectors_parts() -> (&'static str, String, String, String) {
    let source = include_str!("../../lib/ot/tests/main.lsc");
    let cut = source.find("fn main[args, fs, log]").expect("the vectors program's main");
    let read = |file: String| literal(&std::fs::read_to_string(tests_directory().join(file)).unwrap());
    let sources = |directory: &str| {
        stems(directory)
            .iter()
            .map(|name| {
                format!("Source(name: {}, text: {})", literal(name), read(format!("{directory}/{name}.json")))
            })
            .collect::<Vec<_>>()
            .join(", ")
    };
    let scenarios = format!("  scenarios: List<Source> = [{}]\n", sources("vectors"));
    let errors = format!("  errors: List<Source> = [{}]\n", sources("error-vectors"));
    let all = format!(
        "Sources(scenarios: scenarios, errors: errors, limits: {}, canonical: {}, keys: {}, forks: {}, wire: {}, logs: {}, author_forks: {})",
        read("limit-vectors.json".to_string()),
        read("canonical-vectors.json".to_string()),
        read("server-key-vectors.json".to_string()),
        read("server-fork-vectors.json".to_string()),
        read("wire-vectors.json".to_string()),
        read("log-vectors.json".to_string()),
        read("author-fork-vectors.json".to_string()),
    );
    (&source[..cut], scenarios, errors, all)
}

/// The vectors program with its `main[args, fs, log]` replaced by a
/// `main[log]` that holds every vector file as a literal: the node target
/// has no `args` or `fs` capability yet (docs/j1-js-backend.md).
pub fn pure_vectors_source() -> String {
    let (program, scenarios, errors, all) = pure_vectors_parts();
    format!("{program}fn main[log]() -> null | TestFailure:\n{scenarios}{errors}  runAll({all}).await\n")
}

/// Runs only the scenario vectors (`lib/ot/tests/vectors/`), each through
/// `runScenario` and `Tally.report` as `runAll` runs them, then prints the
/// tally. The browser test runs this subset: the node test runs the full
/// set on the same runtime text.
pub const RUN_SCENARIOS: &str = "fn runScenarios[log](mut tally: Tally, scenarios: List<Source>):
  for source in scenarios:
    world = runScenario(source.name, source.text)
    result = if world is TestFailure: world else: null
    await now tally.report(source.name, result)
  print(\"passed=\" + tally.passed.text() + \" failed=\" + tally.failed.text())

";

/// The scenario subset as a native program: the vectors program, cut
/// before its `main`, with `runScenarios` and a `main[log]` that runs it.
pub fn native_scenarios_source() -> String {
    let (program, scenarios, _, _) = pure_vectors_parts();
    format!(
        "{program}{RUN_SCENARIOS}fn main[log]():\n{scenarios}  mut tally = Tally(passed: 0, failed: 0)\n  \
         await runScenarios(mut tally, scenarios)\n"
    )
}

/// The same scenario subset as a library: no `main`, and one export,
/// `vectors() -> String`, that returns what `native_scenarios_source`
/// prints. A library export cannot take a capability, `log` included
/// (docs/j1-js-backend.md, "J2 slice C1", decision 10), so every `print`
/// appends to a `printed` field of `Tally` instead, each line with its
/// `\n`, and every function that listed `log` loses it. Each rewrite must
/// match at least once.
pub fn library_scenarios_source() -> String {
    let (program, scenarios, _, _) = pure_vectors_parts();
    let mut program = format!("{program}{RUN_SCENARIOS}");
    let rewrites = [
        ("fn runScenarios[log](", "fn runScenarios("),
        ("struct Tally:\n  mut passed: int\n", "struct Tally:\n  mut printed: str\n  mut passed: int\n"),
        ("fn report[log](mut self,", "fn report(mut self,"),
        (
            "_ <= log.out(\"FAIL \" + name + \": \" + result.message)",
            "now self.printed = self.printed + \"FAIL \" + name + \": \" + result.message + \"\\n\"",
        ),
        ("_ <= log.out(\"pass \" + name)", "now self.printed = self.printed + \"pass \" + name + \"\\n\""),
        ("fn authorForkVectors[log](", "fn authorForkVectors("),
        ("vectors <= authorForkVectors(", "vectors = authorForkVectors("),
        ("fn scenarioPart[log](", "fn scenarioPart("),
        ("fn errorPart[log](", "fn errorPart("),
        ("fn limitCases[log](", "fn limitCases("),
        ("fn limitPart[log](", "fn limitPart("),
        ("fn limitNodesPart[log](", "fn limitNodesPart("),
        ("fn limitKeysPart[log](", "fn limitKeysPart("),
        ("fn limitBytesPart[log](", "fn limitBytesPart("),
        ("fn wirePart[log](", "fn wirePart("),
        ("fn proofPart[log](", "fn proofPart("),
        ("fn modelPart[log](", "fn modelPart("),
        ("fn randomChecksPart[log](", "fn randomChecksPart("),
        ("fn randomPart[log](", "fn randomPart("),
        ("fn clientPart[log](", "fn clientPart("),
        ("fn restorePart[log](", "fn restorePart("),
        ("fn authorPart[log](", "fn authorPart("),
        ("fn authorChainPart[log](", "fn authorChainPart("),
        ("fn keysPart[log](", "fn keysPart("),
        (
            "fn runAll[log](sources: Sources) -> null | TestFailure:\n  mut tally = Tally(passed: 0, failed: 0)\n",
            "fn runAll(mut tally: Tally, sources: Sources) -> null | TestFailure:\n",
        ),
        (
            "_ <= log.out(\"tp1-digest \" + random)",
            "now tally.printed = tally.printed + \"tp1-digest \" + random + \"\\n\"",
        ),
        (
            "print(\"passed=\" + tally.passed.text() + \" failed=\" + tally.failed.text())",
            "now tally.printed = tally.printed + \"passed=\" + tally.passed.text() + \" failed=\" + tally.failed.text() + \"\\n\"",
        ),
        (
            "_ <= log.out(\"passed=\" + tally.passed.text() + \" failed=\" + tally.failed.text())",
            "now tally.printed = tally.printed + \"passed=\" + tally.passed.text() + \" failed=\" + tally.failed.text() + \"\\n\"",
        ),
    ];
    for (from, to) in rewrites {
        assert!(program.contains(from), "the vectors program no longer holds `{from}`");
        program = program.replace(from, to);
    }
    // Without `log`, no function here waits, so no call takes a wait: each
    // line's leading `await ` goes, and no string's (the one `<=`, on
    // `authorForkVectors`, became `=` above).
    program = program
        .split_inclusive('\n')
        .map(|line| {
            let code = line.trim_start();
            match code.strip_prefix("await ") {
                Some(rest) => format!("{}{rest}", &line[..line.len() - code.len()]),
                None => line.to_string(),
            }
        })
        .collect();
    assert!(
        !program.contains("print(") && !program.contains("log.out(") && !program.contains("[log"),
        "the library vectors program still prints"
    );
    format!(
        "{program}pub fn vectors() -> str:\n{scenarios}  mut tally = Tally(printed: \"\", passed: 0, failed: 0)\n  \
         runScenarios(mut tally, scenarios)\n  \
         tally.printed\n"
    )
}

/// Runs `script` under node, failing the test (with the lines printed so
/// far) if it takes longer than `LIMIT`, rather than hanging the suite.
pub fn node_within_limit(script: &Path, directory: &Path) -> Output {
    let mut node = Command::new("node");
    node.arg(script).current_dir(directory);
    within_limit(node, "lib/ot builds for node, but the vectors program")
}

/// 300 s, not 120 s: the tree-model vectors are slow on the node target,
/// so a longer limit beats a flaky one (Oct 1 2026).
pub const JS_LIMIT: std::time::Duration = std::time::Duration::from_secs(300);

/// Runs `command`, failing the test (with the last line it printed) if it
/// takes longer than `JS_LIMIT`. `what` names it in that failure.
pub fn within_limit(mut command: Command, what: &str) -> Output {
    use std::io::Read;
    use std::process::Stdio;
    use std::time::{Duration, Instant};
    const LIMIT: Duration = JS_LIMIT;
    let mut child = command.stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    let drain = |mut pipe: Box<dyn Read + Send>| {
        std::thread::spawn(move || {
            let mut bytes = Vec::new();
            pipe.read_to_end(&mut bytes).ok();
            bytes
        })
    };
    let stdout = drain(Box::new(child.stdout.take().unwrap()));
    let stderr = drain(Box::new(child.stderr.take().unwrap()));
    let deadline = Instant::now() + LIMIT;
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break status;
        }
        if Instant::now() > deadline {
            child.kill().ok();
            child.wait().ok();
            let printed = String::from_utf8_lossy(&stdout.join().unwrap()).into_owned();
            let last = printed.lines().last().unwrap_or("nothing").to_string();
            panic!("{what} ran longer than {LIMIT:?}; the last line it printed: {last}");
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    Output { status, stdout: stdout.join().unwrap(), stderr: stderr.join().unwrap() }
}

/// The page that imports the library and writes what `vectors()` returns
/// into the DOM, as the hex of its UTF-8 bytes between two markers, so
/// that `--dump-dom`'s HTML serialization cannot change a byte. A static
/// import: the module runs before the load event that `--dump-dom` waits
/// for.
pub const VECTORS_PAGE: &str = r#"<!doctype html>
<meta charset="utf-8">
<title>lib/ot vectors</title>
<pre id="out">lsc-none</pre>
<script type="module">
import { vectors } from "./vectors.mjs";
const out = document.getElementById("out");
try {
  const bytes = new TextEncoder().encode(vectors());
  let hex = "";
  for (const b of bytes) hex += b.toString(16).padStart(2, "0");
  out.textContent = "lsc-out:" + hex + ":lsc-end";
} catch (e) {
  out.textContent = "lsc-error:" + String((e && e.stack) || e) + ":lsc-end";
}
</script>
"#;

/// Runs the page in headless Chrome, with a profile of its own in
/// `directory` and file access for the page's import. With `sandbox`
/// false, it passes `--no-sandbox`.
pub fn chrome_dump(chrome: &Path, directory: &Path, sandbox: bool) -> Output {
    chrome_dump_page(chrome, directory, "vectors.html", sandbox)
}

// The vectors program in parts. Its `runAll` runs its parts in order, each
// a function that reports to one tally (lib/ot/tests/main.lsc). A test
// runs the program with a `main` that runs one part and prints that part's
// tally, so that no test runs the whole program. Natively, one build holds
// every part, and its second argument names the part to run: one build
// takes about 80 s, and the 16 parts' tests share it. On
// node, a test builds the program for its part alone.

/// The parts of the vectors program's `runAll`, in its order.
pub const PARTS: [&str; 16] = [
    "scenarioPart",
    "errorPart",
    "limitPart",
    "limitNodesPart",
    "limitKeysPart",
    "limitBytesPart",
    "wirePart",
    "proofPart",
    "modelPart",
    "randomChecksPart",
    "randomPart",
    "clientPart",
    "restorePart",
    "authorPart",
    "authorChainPart",
    "keysPart",
];

/// The lines `part` prints before its tally, in order: its share of
/// `expected_lines`. The limit vectors are split by their index in the
/// file, as `limitPart`, `limitNodesPart`, `limitKeysPart` and
/// `limitBytesPart` split them.
pub fn part_lines(part: &str) -> Vec<String> {
    let sets = vector_sets();
    let set = |what: &str| sets.iter().find(|set| set.what == what).unwrap().lines.clone();
    let limits = |from: usize, to: usize| {
        set("limit vectors").into_iter().skip(from).take(to.saturating_sub(from)).collect::<Vec<String>>()
    };
    let passes = |cases: &[&str]| cases.iter().map(|case| format!("pass {case}")).collect::<Vec<String>>();
    match part {
        "scenarioPart" => set("scenario vectors"),
        "errorPart" => set("error vectors"),
        "limitPart" => [vec!["pass limits".to_string()], limits(0, 9)].concat(),
        "limitNodesPart" => limits(9, 10),
        "limitKeysPart" => limits(10, 26),
        "limitBytesPart" => limits(26, usize::MAX),
        "wirePart" => [vec!["pass wire-limits".to_string()], set("wire vectors")].concat(),
        "proofPart" => [
            "canonical vectors",
            "server-key vectors",
            "server-fork vectors",
            "kept proofs",
            "rotation proofs",
            "shared proofs",
            "log vectors",
        ]
        .iter()
        .flat_map(|what| set(what))
        .collect(),
        "modelPart" => passes(&["tamper", "error-kinds", "units", "marks", "markdown", "attacks", "ops"]),
        "randomChecksPart" => passes(&["tp1-random-checks"]),
        "randomPart" => vec!["pass tp1-random".to_string(), format!("tp1-digest {}", reference_tp1_digest())],
        "clientPart" => passes(&[
            "text-transform",
            "client-expired",
            "client-refusals",
            "client-message-cap",
            "client-body-cap",
            "client-fork",
            "wire",
            "negative-base",
            "server-checks-ops",
            "server-boundary",
            "reader",
            "ack-head-first",
            "clip",
            "client-prov",
        ]),
        "restorePart" => passes(&[
            "client-restore",
            "client-restore-buffer",
            "client-restore-in-flight",
            "head-at-base",
            "retroactive-rotation",
            "rotation-fork",
            "two-rotations",
            "rotation-zero",
            "shared-proof",
            "server-rotates-once",
            "rotation-back",
            "log-end",
            "bare-ids",
            "shared-proof-cap",
            "shared-proof-reader",
            "key-form",
        ]),
        "authorPart" => [
            set("author-fork vectors"),
            passes(&[
                "author-fork-vectors",
                "author-fork-reader",
                "author-fork-histories",
                "author-fork-batch",
                "author-fork-transformed",
            ]),
        ]
        .concat(),
        "authorChainPart" => passes(&[
            "author-fork-chain-cap",
            "author-fork-fields",
            "author-fork-forgotten-in-chain",
            "author-fork",
        ]),
        "keysPart" => passes(&[
            "client-ids",
            "note-binding",
            "log-keys",
            "host-kinds",
            "host-rule",
            "host-rule-replay",
            "message-count",
        ]),
        _ => panic!("no part {part}"),
    }
}

/// `lines`, then the tally of their `pass` lines.
pub fn with_tally(mut lines: Vec<String>) -> Vec<String> {
    let passed = lines.iter().filter(|line| line.starts_with("pass ")).count();
    lines.push(format!("passed={passed} failed=0"));
    lines
}

/// `assert_every_vector_ran` for the vectors that `part` runs: each of the
/// vectors of a set that are `part`'s ran once.
pub fn assert_part_vectors_ran(part: &str, output: &[&str]) {
    let mine = part_lines(part);
    for set in vector_sets() {
        let lines: Vec<&String> = set.lines.iter().filter(|line| mine.contains(line)).collect();
        if lines.is_empty() {
            continue;
        }
        let ran = lines.iter().filter(|line| output.iter().filter(|out| *out == **line).count() == 1).count();
        let missing: Vec<&&String> = lines.iter().filter(|line| !output.contains(&line.as_str())).collect();
        assert_eq!(
            ran,
            lines.len(),
            "{}: {ran} of the part's {} vectors ran natively; missing {missing:?}",
            set.what,
            lines.len()
        );
    }
}

/// The part calls in the vectors program's `runAll`, in order.
pub fn run_all_parts() -> Vec<String> {
    let source = include_str!("../../lib/ot/tests/main.lsc");
    let start = source.find("fn runAll[log](").expect("the vectors program's runAll");
    let body = &source[start..];
    let end = body.find("\nfn ").unwrap_or(body.len());
    body[..end]
        .lines()
        .filter_map(|line| line.trim().trim_start_matches("await ").strip_suffix("(mut tally, sources)!"))
        .map(str::to_string)
        .collect()
}

/// A function that runs `part` with a tally of its own, then prints the
/// tally, as `runAll` does for all of them.
pub fn one_part(part: &str) -> String {
    assert!(PARTS.contains(&part), "no part {part}");
    format!(
        "fn runOnePart[log](sources: Sources) -> null | TestFailure:\n  mut tally = Tally(passed: 0, failed: 0)\n  \
         await {part}(mut tally, sources)!\n  \
         print(\"passed=\" + tally.passed.text() + \" failed=\" + tally.failed.text())\n  null\n\n"
    )
}

/// A function that runs the part named by `part`, one of `PARTS`, as
/// `one_part` runs its part. Any other name is a `TestFailure`.
pub fn any_part() -> String {
    let arms: String = PARTS
        .iter()
        .map(|part| format!("    | == \"{part}\": {part}(mut tally, sources).await!\n"))
        .collect();
    format!(
        "fn runOnePart[log](part: str, sources: Sources) -> null | TestFailure:\n  \
         mut tally = Tally(passed: 0, failed: 0)\n  if part:\n{arms}    \
         | else: return TestFailure(message: \"no part '\" + part + \"' in runAll\")\n  \
         print(\"passed=\" + tally.passed.text() + \" failed=\" + tally.failed.text())\n  null\n\n"
    )
}

/// The vectors program with its `main` calling `runOnePart` in place of
/// `runAll`, for the part that its second argument names.
pub fn native_parts_source() -> String {
    let source = include_str!("../../lib/ot/tests/main.lsc");
    let cut = source.find("fn main[args, fs, log]").expect("the vectors program's main");
    let call = "  await runAll(\n    Sources(";
    assert!(source[cut..].contains(call), "the vectors program's main no longer calls runAll");
    format!(
        "{}{}{}",
        &source[..cut],
        any_part(),
        source[cut..].replace(call, "  await runOnePart(\n    arguments.get(1) ?: \"\"\n    Sources(")
    )
}

/// The directories, relative to the repository, that the vectors program
/// is built from: lib/ot holds the program, lib/json and lib/sha256 the
/// packages that lib/ot imports.
const VECTORS_SOURCES: [&str; 3] = ["lib/ot", "lib/json", "lib/sha256"];

/// The arguments of `lsc` that build the vectors program, before `-o <file>`.
const VECTORS_BUILD: [&str; 5] = ["build", "--dev", ".", "--memory", "512_mib"];

/// The CPU time a build of the vectors program may take: one takes about
/// 80 s on a build host.
const VECTORS_BUILD_LIMIT: std::time::Duration = std::time::Duration::from_secs(300);

/// The vectors program with every part, built natively once for every test
/// process that shares this target directory and these sources
/// (tests/support/shared_build.rs), and whether this call built it.
pub fn native_vectors() -> (&'static Path, bool) {
    static VECTORS: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    let mut built = false;
    let path = VECTORS.get_or_init(|| {
        let source = native_parts_source();
        let command = |building: &Path| {
            write_workspace(
                building,
                include_str!("../../lib/ot/tests/package.lsc"),
                &source,
                &[("..", "lib/ot"), ("../../json", "lib/json")],
            );
            let mut command = Command::new(lsc_test_compiler::path());
            command.current_dir(building).args(VECTORS_BUILD).arg("-o").arg("ot-vectors");
            command
        };
        let inputs: Vec<&str> = std::iter::once(source.as_str()).chain(VECTORS_BUILD).collect();
        let program = shared_build::Program {
            name: "ot-vectors",
            compiler: lsc_test_compiler::path(),
            sources: &VECTORS_SOURCES,
            inputs: &inputs,
            limit: VECTORS_BUILD_LIMIT,
            command: &command,
        };
        let (path, here) = shared_build::build(&program);
        built = here;
        path
    });
    (path, built)
}

/// Runs `part` with the shared native build of the vectors program: it must
/// print exactly `part`'s lines and tally, with each of its vectors once.
pub fn run_native_part(part: &str) {
    let started = std::time::Instant::now();
    let (binary, built) = native_vectors();
    let waited = started.elapsed();
    let tests = tests_directory();
    let output = succeeded(
        Command::new(binary)
            .arg(tests.to_str().unwrap())
            .arg(part)
            .current_dir(binary.parent().unwrap())
            .output()
            .unwrap(),
    );
    let lines: Vec<&str> = output.lines().collect();
    let build = if built { "build" } else { "shared build, wait" };
    eprintln!("{part}, native: {build} {waited:.1?}, run {:.1?}", started.elapsed() - waited);
    assert_part_vectors_ran(part, &lines);
    assert_eq!(lines, with_tally(part_lines(part)), "{output}");
}

/// `pure_vectors_source` for `part`: a `main[log]` that holds every vector
/// file as a literal and runs `part` alone.
pub fn pure_part_source(part: &str) -> String {
    let (program, scenarios, errors, all) = pure_vectors_parts();
    format!(
        "{program}{}fn main[log]() -> null | TestFailure:\n{scenarios}{errors}  runOnePart({all}).await\n",
        one_part(part)
    )
}

/// What `run_node_part` found.
pub enum NodeRun {
    /// It built for node, ran, and printed what it prints natively.
    Ran,
    /// It built for node, but node is not on `PATH`.
    NoNode,
    /// It did not build for node, with this clean blocker on stderr.
    Blocked(String),
}

/// The node target for `part`: the program must either build for node and
/// print exactly `part`'s lines and tally, or fail cleanly with "not yet on
/// the node target".
pub fn run_node_part(part: &str) -> NodeRun {
    let directory = workspace(
        &format!("node-{part}"),
        &include_str!("../../lib/ot/tests/package.lsc").replace("[args, fs, log]", "[log]"),
        &pure_part_source(part),
        &[("..", "lib/ot"), ("../../json", "lib/json")],
    );
    // `--main`: a plain node build is a library, which never runs `main`.
    let started = std::time::Instant::now();
    let build = invoke(&directory, &["build", "--dev", ".", "--target", "node", "--main", "-o", "vectors"]);
    let built = started.elapsed();
    if build.status.success() {
        if !node_available() {
            eprintln!("lib/ot builds for node, but node is not on PATH: skipped");
            return NodeRun::NoNode;
        }
        let output = succeeded(node_within_limit(&directory.join("vectors.mjs"), &directory));
        eprintln!("{part}, node: build {built:.1?}, run {:.1?}", started.elapsed() - built);
        let lines: Vec<&str> = output.lines().collect();
        assert_part_vectors_ran(part, &lines);
        assert_eq!(lines, with_tally(part_lines(part)), "{output}");
        return NodeRun::Ran;
    }
    let stderr = String::from_utf8_lossy(&build.stderr).into_owned();
    assert!(stderr.trim_end().ends_with(NODE_SUFFIX), "not a clean node blocker:\n{stderr}");
    NodeRun::Blocked(stderr)
}

// The benchmark (lib/ot/tests/benchmark) in groups. With no argument it
// runs every group; with one, that group alone. Every group but `worst`
// first times the calibration, which the attacks' times are bounded by.

/// Every metric the benchmark prints with no argument, in order.
pub const BENCHMARK_KEYS: [&str; 38] = [
    "text_units",
    "a_components",
    "b_components",
    "parse_ms",
    "transform_left_ms",
    "transform_right_ms",
    "a_after_b_components",
    "b_after_a_components",
    "apply_four_ms",
    "tp1",
    "result_units",
    "keys_40000_ms",
    "path_10000_ms",
    "marks_65_ms",
    "nodes_131072_ms",
    "server_1000_ms",
    "verify_log_1000_ms",
    "calibration_steps",
    "calibration_ms",
    "empty_entries_ms",
    "big_insert_steps",
    "big_insert_ms",
    "many_runs_ms",
    "apply_runs_units",
    "apply_runs_ms",
    "apply_text_units",
    "apply_text_ms",
    "wide_body_ms",
    "apply_lists_units",
    "apply_lists_ms",
    "apply_depth_units",
    "apply_depth_ms",
    "deep_moves_units",
    "deep_moves_ms",
    "flat_moves_units",
    "flat_moves_ms",
    "split_units",
    "split_ms",
];

/// Each benchmark group and the metrics it prints, in order.
pub const BENCHMARK_GROUPS: [(&str, &[&str]); 4] = [
    (
        "worst",
        &[
            "text_units",
            "a_components",
            "b_components",
            "parse_ms",
            "transform_left_ms",
            "transform_right_ms",
            "a_after_b_components",
            "b_after_a_components",
            "apply_four_ms",
            "tp1",
            "result_units",
            "keys_40000_ms",
            "path_10000_ms",
            "marks_65_ms",
            "nodes_131072_ms",
            "server_1000_ms",
            "verify_log_1000_ms",
        ],
    ),
    (
        "steps",
        &[
            "calibration_steps",
            "calibration_ms",
            "empty_entries_ms",
            "big_insert_steps",
            "big_insert_ms",
            "deep_moves_units",
            "deep_moves_ms",
            "flat_moves_units",
            "flat_moves_ms",
            "split_units",
            "split_ms",
        ],
    ),
    ("runs", &["calibration_steps", "calibration_ms", "many_runs_ms", "apply_runs_units", "apply_runs_ms"]),
    (
        "applies",
        &[
            "calibration_steps",
            "calibration_ms",
            "apply_text_units",
            "apply_text_ms",
            "wide_body_ms",
            "apply_lists_units",
            "apply_lists_ms",
            "apply_depth_units",
            "apply_depth_ms",
        ],
    ),
];

/// The arguments of `lsc` that build the benchmark, before `-o <file>`.
const BENCHMARK_BUILD: [&str; 5] = ["build", "--dev", ".", "--memory", "512_mib"];

/// The benchmark, built natively once for every test process that shares
/// this target directory and these sources (tests/support/shared_build.rs).
/// Its package and source are under lib/ot, so `VECTORS_SOURCES` covers
/// them, and the time limit of the vectors program fits it.
pub fn benchmark_binary() -> &'static Path {
    static BENCHMARK: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    BENCHMARK.get_or_init(|| {
        let command = |building: &Path| {
            write_workspace(
                building,
                include_str!("../../lib/ot/tests/benchmark/package.lsc"),
                include_str!("../../lib/ot/tests/benchmark/main.lsc"),
                &[("../..", "lib/ot")],
            );
            let mut command = Command::new(lsc_test_compiler::path());
            command.current_dir(building).args(BENCHMARK_BUILD).arg("-o").arg("ot-benchmark");
            command
        };
        let program = shared_build::Program {
            name: "ot-benchmark",
            compiler: lsc_test_compiler::path(),
            sources: &VECTORS_SOURCES,
            inputs: &BENCHMARK_BUILD,
            limit: VECTORS_BUILD_LIMIT,
            command: &command,
        };
        shared_build::build(&program).0
    })
}

/// The attacks' times, each at most three calibrations and a second.
const CALIBRATED: [&str; 11] = [
    "empty_entries_ms",
    "big_insert_ms",
    "many_runs_ms",
    "apply_runs_ms",
    "apply_text_ms",
    "wide_body_ms",
    "apply_lists_ms",
    "apply_depth_ms",
    "deep_moves_ms",
    "flat_moves_ms",
    "split_ms",
];

/// The CPU time one group's run may take (tests/cpu_limit/), which stops a
/// hang: on a quiet build host a group took 56 to 72 s by the clock, 54 s of it
/// the calibration (Nov 3).
const GROUP_LIMIT: std::time::Duration = std::time::Duration::from_secs(600);

/// Runs the benchmark's `group` and checks the work it reports: every
/// assertion of the whole benchmark's test that concerns the group's
/// metrics. The attacks' times are bounded by a multiple of the
/// calibration's, timed in the same process, so a loaded runner slows
/// both. The run has a CPU limit, and in a group with no calibration a
/// 120 s bound on each metric catches one that runs away.
pub fn run_benchmark_group(group: &str) {
    let keys = BENCHMARK_GROUPS.iter().find(|(name, _)| *name == group).expect("a benchmark group").1;
    let started = std::time::Instant::now();
    let binary = benchmark_binary();
    let built = started.elapsed();
    let output = succeeded(
        shared_build::cpu_limit::run(
            Command::new(binary).arg(group).stdin(std::process::Stdio::null()),
            GROUP_LIMIT,
        )
        .unwrap_or_else(|error| panic!("benchmark {group}: {error}")),
    );
    eprintln!("benchmark {group}: build or wait {built:.1?}, run {:.1?}", started.elapsed() - built);
    let metrics: Vec<(&str, &str)> = output.lines().map(|line| line.split_once('=').unwrap()).collect();
    let printed: Vec<&str> = metrics.iter().map(|(key, _)| *key).collect();
    assert_eq!(printed, keys, "{output}");
    let has = |key: &str| keys.contains(&key);
    let value = |key: &str| metrics.iter().find(|(k, _)| *k == key).unwrap().1;
    let number = |key: &str| value(key).parse::<u64>().unwrap();
    if has("a_components") {
        // The same two ops through the reference: 4,096 one-unit inserts,
        // the k-th at 2k, and 4,096 one-unit deletes, the k-th at k + 1.
        let a: Op = (0..4096u64)
            .map(|k| Component::TextInsert { block: vec![0], at: 2 * k, text: vec!['x'], marks: Vec::new() })
            .collect();
        let b: Op =
            (0..4096u64).map(|k| Component::TextDelete { block: vec![0], at: k + 1, count: 1 }).collect();
        assert_eq!(number("a_components"), a.len() as u64);
        assert_eq!(number("b_components"), b.len() as u64);
        assert_eq!(number("a_after_b_components"), transform(&a, &b, Side::Left).len() as u64);
        assert_eq!(number("b_after_a_components"), transform(&b, &a, Side::Right).len() as u64);
        assert_eq!(value("tp1"), "true");
        assert_eq!(number("result_units"), number("text_units"));
    }
    // The calibration took 54 s on a quiet build host and 122 s at load 100 or
    // so, past a 120 s bound of its own (wave 2, Nov 2). Where there is a
    // calibration, the check below bounds every other time in the group by
    // it, and the run's CPU limit bounds it.
    for (key, _) in metrics.iter().filter(|(key, _)| key.ends_with("_ms")) {
        if has("calibration_ms") {
            assert!(*key == "calibration_ms" || CALIBRATED.contains(key), "{key}: no calibration bounds it");
        } else {
            assert!(number(key) < 120_000, "{key} = {} ms", number(key));
        }
    }
    // The calibration spends the budget exactly, and each structural step,
    // and the split delete, is at most the budget and at least half of it.
    if has("calibration_steps") {
        assert_eq!(number("calibration_steps"), TRANSFORM_BUDGET);
    }
    for key in ["deep_moves_units", "flat_moves_units", "split_units"].into_iter().filter(|key| has(key)) {
        assert!((TRANSFORM_BUDGET / 2..=TRANSFORM_BUDGET).contains(&number(key)), "{key} = {}", number(key));
    }
    // Each attack on the apply budget spends at most the budget and at least
    // half of it.
    for key in ["apply_runs_units", "apply_text_units", "apply_lists_units", "apply_depth_units"]
        .into_iter()
        .filter(|key| has(key))
    {
        assert!((APPLY_BUDGET / 2..=APPLY_BUDGET).contains(&number(key)), "{key} = {}", number(key));
    }
    // No attack costs more than three calibrations and a second: empty
    // entries cost a step each, the op cap does not scan a big insert's
    // text, no apply sweeps a block it does not touch, a component on a
    // wide body does not copy the body, a step's weight grows with the
    // paths it rewrites and the pieces a split can make, and the apply
    // budget bounds a message's applies.
    // On an idle M-series Mac each is under a calibration.
    if has("calibration_ms") {
        let calibration = number("calibration_ms");
        for key in CALIBRATED.into_iter().filter(|key| has(key)) {
            assert!(
                number(key) <= 3 * calibration + 1_000,
                "{key} = {} ms against a calibration of {calibration} ms",
                number(key)
            );
        }
    }
    eprintln!("lib/ot at the limits ({group}): {}", output.lines().collect::<Vec<_>>().join("; "));
}

/// The benchmark's groups print every metric of the whole benchmark, each
/// in the whole benchmark's order, and no other.
pub fn assert_benchmark_groups_cover_every_metric() {
    for key in BENCHMARK_KEYS {
        assert!(BENCHMARK_GROUPS.iter().any(|(_, keys)| keys.contains(&key)), "no group prints {key}");
    }
    for (group, keys) in BENCHMARK_GROUPS {
        let at: Vec<usize> = keys
            .iter()
            .map(|key| {
                BENCHMARK_KEYS.iter().position(|k| k == key).unwrap_or_else(|| panic!("{group}: {key}"))
            })
            .collect();
        assert!(at.windows(2).all(|w| w[0] < w[1]), "{group} prints out of the benchmark's order");
    }
}
