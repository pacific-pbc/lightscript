//! The OT test vectors in lib/ot/tests/, checked against the reference in
//! tests/ot/. The format is in docs/ot.md.
mod ot;

use ot::json::{self, Json};
use ot::reference::{
    APPLY_BUDGET, ATOM, Addr, AuthorForkProof, BatchOp, Block, Body, Charge, Component, ENTRY_PREFIX,
    ERROR_KINDS, ErrorKind, GENESIS_PREFIX, HEAD_PREFIX, HeadStatement, KeyRange, LoggedEntry, MAX_BATCH_OPS,
    MAX_BODY_BYTES, MAX_CHAIN_BYTES, MAX_COMPONENTS, MAX_COUNT, MAX_DEPTH, MAX_INSERT_UNITS, MAX_KEYS,
    MAX_MARKS, MAX_MESSAGE_BYTES, MAX_NODES, MAX_OP_BYTES, MAX_PROOF_BYTES, MAX_PROOF_DEPTH, MAX_PROV_BYTES,
    MAX_PROV_DEPTH, MAX_PROV_KEYS, MAX_QUOTE, MAX_SHARED_PROOF_BYTES, MAX_TEXT_UNITS, MAX_TREE_BYTES,
    MAX_VALUE_BYTES, MESSAGE_PREFIX, Mark, Message, OP_PREFIX, Op, Outcome, ROTATE_PREFIX, Reply, Rotation,
    RotationForkProof, Server, ServerForkProof, SharedSide, Side, SignedOp, Step, Tail, Tree, Unit, Value,
    apply, apply_charged, author_fork_json, block_json, body_json, canonical_bytes, check_author_fork,
    check_tp1, clip, digest, entry_hash, genesis_head, head_json, is_rotation_fork, is_server_fork,
    json_depth, mark_key, markdown, measure_transform, number, object, op_bytes, op_json, parse_local_op,
    parse_logged_op, parse_op, read_author_fork, read_block, read_body, read_message, read_shared_proof,
    read_tree, record_from_chain, replica_key, reply_json, rotation_json, run, runs, shared_proof_json,
    signed_rotation_json, step_cost, string, substitute_tokens, transform, transform_component, tree_bytes,
    tree_json, valid_name, verify_author_fork, verify_fork_proof, verify_head, verify_log, verify_log_keys,
    verify_rotation, verify_shared_proof,
};
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::rc::Rc;

/// Every scenario vector, by name. A file added or removed must change this
/// list.
const CASES: &[&str] = &[
    "atom-insert-a-first",
    "atom-insert-b-first",
    "block-delete-vs-edit-inside",
    "block-insert-concurrent",
    "client-drops-a-batch-refused-bad-signature",
    "client-drops-a-batch-refused-host-rule",
    "client-drops-a-refused-edit-and-its-buffer",
    "client-drops-a-refused-edit",
    "client-drops-edits-past-the-retry-cap",
    "client-keeps-prov-across-refusals",
    "client-rebases-on-revision-expired",
    "client-splits-a-batch-after-repeated-refusals",
    "client-splits-op-over-component-cap",
    "comment-across-blocks",
    "concurrent-insert-a-first",
    "concurrent-insert-b-first",
    "concurrent-moves-of-one-block",
    "delete-key-vs-replace",
    "delete-range-under-mark",
    "delete-same-range",
    "delete-vs-delete-overlap",
    "duplicate-op-id-retry",
    "format-vs-typing-at-edges",
    "format-vs-typing-inside",
    "format-vs-unformat-overlap",
    "in-flight-and-buffer",
    "insert-vs-delete-delete-first",
    "insert-vs-delete-insert-first",
    "key-ops-later-wins",
    "move-block-vs-edit-inside",
    "move-cycle-later-is-no-op",
    "move-into-deleted-subtree",
    "move-out-vs-delete-of-parent",
    "nested-comment-anchors",
    "non-ascii-scalars",
    "offline-batch-lost-ack",
    "offline-catch-up",
    "offline-resend-in-flight",
    "prov-in-the-log",
    "sequential-typing",
    "server-apply-budget",
    "server-batch-repeats-id",
    "server-block-id-reused-after-delete",
    "server-block-id-reused",
    "server-boundary-fields",
    "server-empty-batch",
    "server-head-mismatch",
    "server-host-rule-bad-kind",
    "server-host-rule-refused-retry",
    "server-id-squatting",
    "server-key-rotation",
    "server-length-checked-at-base",
    "server-number-fields",
    "server-op-id-reused",
    "server-prov-fields",
    "server-refused-retry",
    "server-revision-expired",
    "server-unknown-revision",
    "server-wrong-document",
    "type-toggle-concurrent",
    "underscore-ids",
];

/// Every error vector, by name. A file added or removed must change this
/// list.
const ERROR_CASES: &[&str] = &[
    "bad-component-block-shape",
    "bad-component-block-without-id",
    "bad-component-fraction",
    "bad-component-negative",
    "bad-component-number-in-value",
    "bad-component-run-past-text",
    "bad-component-ti-not-string",
    "bad-component-two-kinds",
    "bad-component-unknown-member",
    "bad-path-insert-at-text",
    "bad-path-key-for-index",
    "bad-path-move-to-text",
    "bad-path-props-id",
    "bad-path-replace-block",
    "bad-path-unknown-tail",
    "block-id-reused",
    "empty-component-mf",
    "empty-component-op",
    "empty-component-td",
    "empty-component-ti",
    "length-mismatch-delete-past-end",
    "length-mismatch-format-past-end",
    "length-mismatch-index-past-end",
    "length-mismatch-key-present",
    "length-mismatch-missing-key",
    "length-mismatch-move-into-own-subtree",
    "length-mismatch-offset-past-end",
    "not-normalized-marks-unsorted",
    "not-normalized-marks-utf16-order",
    "not-normalized-move-to-self",
    "not-normalized-runs-touching",
    "too-deep",
    "too-many-marks",
];

fn tests_directory() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("lib/ot/tests")
}

fn read_path(path: PathBuf) -> Json {
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    json::parse(&text).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn read(directory_name: &str, name: &str) -> Json {
    read_path(tests_directory().join(directory_name).join(format!("{name}.json")))
}

fn read_file(name: &str) -> Json {
    read_path(tests_directory().join(name))
}

fn listed(directory_name: &str) -> Vec<String> {
    let mut found: Vec<String> = std::fs::read_dir(tests_directory().join(directory_name))
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    found.sort();
    found
}

fn keys(json: &Json) -> Vec<&str> {
    json.members().iter().map(|(k, _)| k.as_str()).collect()
}

fn op(json: &Json, context: &str) -> Op {
    parse_local_op(json).unwrap_or_else(|e| panic!("{context}: {e}"))
}

fn tree(json: &Json, context: &str) -> Tree {
    read_tree(json).unwrap_or_else(|e| panic!("{context}: {e}"))
}

/// A client time: an integer from 0 to 2^53 - 1.
fn time(json: &Json, context: &str) -> u64 {
    let time = json.uint();
    assert!(time <= MAX_COUNT, "{context}: a time is at most 2^53 - 1");
    time
}

fn step(json: &Json, context: &str) -> Step {
    let name = |key: &str| json.field(key).str().to_string();
    match keys(json).as_slice() {
        ["client", "edit", "time"] => Step::Edit {
            client: name("client"),
            op: op(json.field("edit"), context),
            prov: None,
            time: time(json.field("time"), context),
        },
        // An edit whose body carries `prov` (docs/ot.md, Messages, item 2.10).
        ["client", "edit", "prov", "time"] => Step::Edit {
            client: name("client"),
            op: op(json.field("edit"), context),
            prov: Some(json.field("prov").clone()),
            time: time(json.field("time"), context),
        },
        ["receive"] => Step::Receive { client: name("receive"), sig_valid: true, rule: None },
        // A message whose every signature fails: `"sig": "invalid"`.
        ["receive", "sig"] => {
            assert_eq!(name("sig"), "invalid", "{context}: a receive's sig is \"invalid\"");
            Step::Receive { client: name("receive"), sig_valid: false, rule: None }
        }
        // A message whose every op the host's rule refuses with `rule`.
        ["receive", "rule"] => {
            Step::Receive { client: name("receive"), sig_valid: true, rule: Some(name("rule")) }
        }
        ["count", "deliver"] => {
            let count = json.field("count").uint();
            assert!(count >= 1, "{context}: a count is at least 1");
            Step::Deliver { client: name("deliver"), count }
        }
        ["disconnect"] => Step::Disconnect(name("disconnect")),
        ["reconnect"] => Step::Reconnect(name("reconnect")),
        // The wire text of a submitted message is its compact JSON.
        ["submit"] => Step::Submit(json.field("submit").to_string()),
        ["submit_text"] => Step::Submit(name("submit_text")),
        ["floor"] => Step::Floor(json.field("floor").uint()),
        ["rotate"] => Step::Rotate(name("rotate")),
        other => panic!("{context}: unknown step with fields {other:?}"),
    }
}

struct Vector {
    name: String,
    description: String,
    doc: String,
    server_key: String,
    initial: Tree,
    initial_json: Json,
    clients: Vec<String>,
    steps: Vec<Step>,
    steps_json: Vec<Json>,
    expected: Json,
}

const EXPECTED_FIELDS: [&str; 8] =
    ["genesis", "keys", "log", "markdown", "replies", "rotations", "sent", "tree"];

fn load(name: &str) -> Vector {
    let vector = from_json(name, &read("vectors", name));
    assert_eq!(keys(&vector.expected), EXPECTED_FIELDS, "{name}: expected fields");
    vector
}

/// The vector's inputs, and its `expected` as the file holds it, which the
/// generator may leave `null`.
fn from_json(name: &str, root: &Json) -> Vector {
    assert_eq!(
        keys(root),
        ["clients", "description", "doc", "expected", "initial", "name", "server_key", "steps", "v"],
        "{name}: top-level fields"
    );
    assert_eq!(root.field("v").uint(), 1, "{name}: format version");
    assert_eq!(root.field("name").str(), name, "{name}: name matches the file name");
    let description = root.field("description").str().to_string();
    assert!(!description.is_empty(), "{name}: description");
    let doc = root.field("doc").str().to_string();
    assert!(valid_name(&doc), "{name}: the doc is [a-z0-9_-]{{1,64}}");
    let server_key = root.field("server_key").str().to_string();
    let clients: Vec<String> = root.field("clients").list().iter().map(|c| c.str().to_string()).collect();
    assert!(!clients.is_empty(), "{name}: at least one client");
    assert!(clients.iter().all(|c| valid_name(c)), "{name}: client names are [a-z0-9_-]{{1,64}}");
    assert_eq!(
        clients.iter().collect::<BTreeSet<_>>().len(),
        clients.len(),
        "{name}: client names are unique"
    );
    let initial_json = root.field("initial").clone();
    let initial = tree(&initial_json, &format!("{name}: initial tree"));
    let steps_json: Vec<Json> = root.field("steps").list().to_vec();
    let steps = steps_json.iter().enumerate().map(|(i, s)| step(s, &format!("{name}: step {i}"))).collect();
    Vector {
        name: name.to_string(),
        description,
        doc,
        server_key,
        initial,
        initial_json,
        clients,
        steps,
        steps_json,
        expected: root.field("expected").clone(),
    }
}

/// A sent batch: `{"base", "base_head", "ops"}`, each op `{"id", "op",
/// "time"}`, with `prov` too when the op has one.
fn batch_json(m: &Message) -> Json {
    let ops = m
        .ops
        .iter()
        .map(|b| {
            let mut members = vec![("id", string(&b.id)), ("op", op_json(&b.op))];
            if let Some(prov) = &b.prov {
                members.push(("prov", prov.clone()));
            }
            members.push(("time", number(b.time)));
            object(members)
        })
        .collect();
    object(vec![("base", number(m.base)), ("base_head", string(&m.base_head)), ("ops", Json::List(ops))])
}

fn outcome_json(outcome: &Outcome) -> Json {
    let log = outcome
        .log
        .iter()
        .map(|e| {
            object(vec![
                ("body", body_json(&e.body)),
                ("hash", string(&e.hash)),
                ("op", op_json(&e.op)),
                ("prev", string(&e.prev)),
                ("revision", number(e.revision)),
                ("server_key", string(&e.server_key)),
            ])
        })
        .collect();
    let sent = outcome
        .sent
        .iter()
        .map(|(client, messages)| (client.clone(), Json::List(messages.iter().map(batch_json).collect())))
        .collect();
    let record = outcome
        .keys
        .iter()
        .map(|k| object(vec![("from_revision", number(k.from_revision)), ("key", string(&k.key))]))
        .collect();
    let rotations = outcome
        .rotations
        .iter()
        .map(|r| {
            object(vec![
                ("doc", string(&r.doc)),
                ("new_key", string(&r.new_key)),
                ("revision", number(r.revision)),
                ("server_key", string(&r.server_key)),
                ("sig", string("valid")),
            ])
        })
        .collect();
    let last = outcome.states.last().unwrap();
    object(vec![
        ("genesis", string(&outcome.heads[0])),
        ("keys", Json::List(record)),
        ("log", Json::List(log)),
        ("markdown", string(&markdown(last))),
        ("replies", Json::List(outcome.replies.iter().map(|r| reply_json(&outcome.doc, r)).collect())),
        ("rotations", Json::List(rotations)),
        ("sent", Json::Object(sent)),
        ("tree", tree_json(last)),
    ])
}

/// One value on one line, with a space after each `:` and `,`, and object
/// members in key order.
fn inline(json: &Json) -> String {
    match json {
        Json::List(items) => format!("[{}]", items.iter().map(inline).collect::<Vec<_>>().join(", ")),
        Json::Object(members) => {
            let mut sorted: Vec<&(String, Json)> = members.iter().collect();
            sorted.sort_by(|a, b| a.0.cmp(&b.0));
            format!(
                "{{{}}}",
                sorted
                    .iter()
                    .map(|(k, v)| format!("{}: {}", string(k), inline(v)))
                    .collect::<Vec<_>>()
                    .join(", ")
            )
        }
        other => other.to_string(),
    }
}

/// A list with one item per line, at `indent`.
fn lines(items: &[Json], indent: &str) -> String {
    if items.is_empty() {
        return "[]".to_string();
    }
    let body: Vec<String> = items.iter().map(|i| format!("{indent}  {}", inline(i))).collect();
    format!("[\n{}\n{indent}]", body.join(",\n"))
}

/// The `expected` field as the vector files lay it out.
fn layout_expected(expected: &Json) -> String {
    let sent: Vec<String> = expected
        .field("sent")
        .members()
        .iter()
        .map(|(client, messages)| format!("      {}: {}", string(client), lines(messages.list(), "      ")))
        .collect();
    format!(
        "{{\n    \"genesis\": {},\n    \"keys\": {},\n    \"log\": {},\n    \"markdown\": {},\n    \"replies\": {},\n    \"rotations\": {},\n    \"sent\": {{\n{}\n    }},\n    \"tree\": {}\n  }}",
        expected.field("genesis"),
        lines(expected.field("keys").list(), "    "),
        lines(expected.field("log").list(), "    "),
        expected.field("markdown"),
        lines(expected.field("replies").list(), "    "),
        lines(expected.field("rotations").list(), "    "),
        sent.join(",\n"),
        inline(expected.field("tree"))
    )
}

/// A whole scenario file, as the vector files lay it out.
fn render_vector(vector: &Vector, expected: &Json, steps: &[Json]) -> String {
    let clients = Json::List(vector.clients.iter().map(|c| string(c)).collect());
    format!(
        "{{\n  \"clients\": {},\n  \"description\": {},\n  \"doc\": {},\n  \"expected\": {},\n  \"initial\": {},\n  \"name\": {},\n  \"server_key\": {},\n  \"steps\": {},\n  \"v\": 1\n}}\n",
        inline(&clients),
        string(&vector.description),
        string(&vector.doc),
        layout_expected(expected),
        inline(&vector.initial_json),
        string(&vector.name),
        string(&vector.server_key),
        lines(steps, "  ")
    )
}

fn outcome(vector: &Vector) -> Outcome {
    run(&vector.doc, &vector.server_key, &vector.initial, &vector.clients, &vector.steps)
        .unwrap_or_else(|e| panic!("{}: {e}", vector.name))
}

/// The note the server-key, server-fork and log vectors are for.
const NOTE: &str = "note-1";

const KEY: &str = "5e5e5e5e5e5e5e5e5e5e5e5e5e5e5e5e5e5e5e5e5e5e5e5e5e5e5e5e5e5e5e5e";

// Small builders for trees and components.

fn paragraph(id: &str, text: &str) -> Block {
    Block {
        kind: "paragraph".to_string(),
        props: BTreeMap::from([("id".to_string(), string(id))]),
        units: text.chars().map(|ch| Unit { ch, marks: BTreeMap::new() }).collect(),
        children: Vec::new(),
    }
}

fn one_paragraph(id: &str, text: &str) -> Tree {
    Tree { meta: BTreeMap::new(), body: vec![paragraph(id, text)] }
}

/// A mark with no props.
fn mark(kind: &str) -> Mark {
    Mark { kind: kind.to_string(), props: BTreeMap::new() }
}

/// A mark with one string prop.
fn mark_with(kind: &str, key: &str, value: &str) -> Mark {
    Mark { kind: kind.to_string(), props: BTreeMap::from([(key.to_string(), string(value))]) }
}

/// Puts a mark on the units `[from, to)` of a block.
fn marked(mut block: Block, m: &Mark, from: usize, to: usize) -> Block {
    for unit in &mut block.units[from..to] {
        unit.marks.insert(Rc::from(mark_key(m).as_str()), Rc::new(m.clone()));
    }
    block
}

fn ti(block: &[u64], at: u64, text: &str) -> Component {
    Component::TextInsert { block: block.to_vec(), at, text: text.chars().collect(), marks: Vec::new() }
}

fn ti_marked(block: &[u64], at: u64, text: &str, marks: &[Mark]) -> Component {
    let mut marks = marks.to_vec();
    marks.sort_by_key(mark_key);
    Component::TextInsert { block: block.to_vec(), at, text: text.chars().collect(), marks }
}

fn format(block: &[u64], at: u64, count: u64, m: &Mark, add: bool) -> Component {
    Component::Format { block: block.to_vec(), at, count, mark: m.clone(), add }
}

fn td(block: &[u64], at: u64, count: u64) -> Component {
    Component::TextDelete { block: block.to_vec(), at, count }
}

fn insert_block(slot: &[u64], block: Block) -> Component {
    Component::Insert { at: Addr { block: slot.to_vec(), tail: Tail::Node }, value: Value::Block(block) }
}

fn delete_block(path: &[u64]) -> Component {
    Component::Delete { at: Addr { block: path.to_vec(), tail: Tail::Node } }
}

fn mv(from: &[u64], to: &[u64]) -> Component {
    Component::Move { from: from.to_vec(), to: to.to_vec() }
}

fn script(steps: &str) -> Vector {
    let initial = inline(&tree_json(&one_paragraph("p", "abc")));
    let text = format!(
        r#"{{"clients": ["a", "b"], "description": "x", "doc": "n",
            "expected": null,
            "initial": {initial}, "name": "bad", "server_key": "{KEY}", "steps": {steps}, "v": 1}}"#
    );
    from_json("bad", &json::parse(&text).unwrap())
}

/// b never receives a's op, so the script does not end synced.
#[test]
#[should_panic(expected = "bad: b does not end synced and quiet")]
fn a_script_that_ends_with_a_client_behind_is_refused() {
    outcome(&script(
        r#"[{"client": "a", "edit": [{"at": 0, "marks": [], "p": ["body", 0, "text"], "ti": "x"}], "time": 1}, {"receive": "a"}, {"count": 1, "deliver": "a"}]"#,
    ));
}

/// An edit is made against the client's own tree; this one runs past it.
#[test]
#[should_panic(expected = "bad: step 0: a's edit: length-mismatch")]
fn an_edit_that_does_not_fit_the_clients_tree_is_refused() {
    outcome(&script(
        r#"[{"client": "a", "edit": [{"at": 4, "marks": [], "p": ["body", 0, "text"], "ti": "x"}], "time": 1}]"#,
    ));
}

/// A client checks an edit's `prov` as the wire reader will check it.
#[test]
#[should_panic(expected = "bad: step 0: a's edit: bad-prov")]
fn an_edit_with_a_bad_prov_is_refused() {
    outcome(&script(
        r#"[{"client": "a", "edit": [{"at": 0, "marks": [], "p": ["body", 0, "text"], "ti": "x"}], "prov": {}, "time": 1}]"#,
    ));
}

/// A client refuses a `prov` that the wire reader's depth check would make
/// `unreadable` (wire vector prov-over-depth-limit).
#[test]
#[should_panic(expected = "bad: step 0: a's edit: bad-prov")]
fn an_edit_with_a_too_deep_prov_is_refused() {
    let prov = prov_of_depth(MAX_PROV_DEPTH + 1).to_string();
    outcome(&script(&format!(
        r#"[{{"client": "a", "edit": [{{"at": 0, "marks": [], "p": ["body", 0, "text"], "ti": "x"}}], "prov": {prov}, "time": 1}}]"#
    )));
}

/// In server-prov-fields, the refused batch and the accepted one differ
/// only in x-1's `prov`, and x-2's `after` is the digest of x-1's body with
/// the `prov` the author signed: a `prov` changed after signing breaks the
/// batch's chain, as any other change to the body does.
#[test]
fn a_changed_prov_breaks_the_batch_chain() {
    let vector = read("vectors", "server-prov-fields");
    let submits: Vec<&Json> = vector.field("steps").list().iter().filter_map(|s| s.get("submit")).collect();
    let bodies = |m: &Json| {
        let ops = m.field("ops").list();
        (ops[0].field("body").clone(), ops[1].field("body").clone())
    };
    let (changed, chained) = bodies(submits[submits.len() - 2]);
    let (signed, accepted) = bodies(submits[submits.len() - 1]);
    let without_prov =
        |b: &Json| Json::Object(b.members().iter().filter(|(k, _)| k != "prov").cloned().collect());
    assert_eq!(chained, accepted, "x-2 is the same in both batches");
    assert_eq!(without_prov(&changed), without_prov(&signed), "x-1 differs only in its prov");
    assert_ne!(changed.field("prov"), signed.field("prov"));
    assert_eq!(chained.field("after").str(), digest(OP_PREFIX, &signed));
    assert_ne!(chained.field("after").str(), digest(OP_PREFIX, &changed));
    // The digest the signature covers changes with the prov, too.
    let signed_body = read_body(&signed).unwrap();
    let changed_body = read_body(&changed).unwrap();
    assert_ne!(
        canonical_bytes(OP_PREFIX, &body_json(&signed_body)),
        canonical_bytes(OP_PREFIX, &body_json(&changed_body))
    );
}

/// The reference client applies `docs/ot.md` The client, item 2.1's body byte
/// cap: a multi-component op whose single-op body passes 256 KiB is split into
/// consecutive ops within `MAX_BODY_BYTES`, each keeping the original `time`
/// and `prov`.
#[test]
fn reference_client_splits_op_over_body_cap() {
    let initial =
        Tree { meta: BTreeMap::from([("k".to_string(), string(""))]), body: vec![paragraph("p1", "abc")] };
    let mut big_op = Vec::with_capacity(17);
    for i in 0..17 {
        let ch = if i == 16 { "b" } else { "a" };
        big_op.push(Component::Replace {
            at: Addr { block: Vec::new(), tail: Tail::Meta("k".to_string()) },
            value: string(&ch.repeat(16_000)),
        });
    }
    let prov = object(vec![("merge", string("mrg_01"))]);
    let steps = vec![
        Step::Edit { client: "a".to_string(), op: big_op, prov: Some(prov.clone()), time: 1000 },
        Step::Receive { client: "a".to_string(), sig_valid: true, rule: None },
        Step::Deliver { client: "a".to_string(), count: 1 },
        Step::Receive { client: "a".to_string(), sig_valid: true, rule: None },
        Step::Deliver { client: "a".to_string(), count: 1 },
        Step::Deliver { client: "b".to_string(), count: 2 },
    ];
    let clients = vec!["a".to_string(), "b".to_string()];
    let out = run("note-1", KEY, &initial, &clients, &steps).unwrap();
    let sent = &out.sent["a"];
    assert_eq!(sent.len(), 2, "expected 2 split batches, got {}", sent.len());
    assert_eq!(sent[0].ops.len(), 1);
    assert_eq!(sent[0].ops[0].id, "a-1");
    assert_eq!(sent[0].ops[0].op.len(), 16);
    assert_eq!(sent[0].ops[0].time, 1000);
    assert_eq!(sent[0].ops[0].prov.as_ref(), Some(&prov));
    assert_eq!(sent[1].ops.len(), 1);
    assert_eq!(sent[1].ops[0].id, "a-2");
    assert_eq!(sent[1].ops[0].op.len(), 1);
    assert_eq!(sent[1].ops[0].time, 1000);
    assert_eq!(sent[1].ops[0].prov.as_ref(), Some(&prov));
    assert_eq!(out.states.last().unwrap().meta.get("k"), Some(&string(&"b".repeat(16_000))));
}

/// The reference client applies `docs/ot.md` The client, items 2.1 and 2.4:
/// a batch ends before an op whose body passes 256 KiB, and when a single-
/// component op passes 256 KiB on its own at the front of the buffer, it and
/// the edits buffered behind it are dropped unsent and the client shows its
/// known tree.
#[test]
fn reference_client_drops_unsendable_single_component_and_buffer() {
    let initial = one_paragraph("p1", "");
    let steps = vec![
        Step::Edit { client: "a".to_string(), op: vec![ti(&[0], 0, "x")], prov: None, time: 1 },
        Step::Edit { client: "a".to_string(), op: vec![ti(&[0], 1, "y")], prov: None, time: 2 },
        Step::Edit {
            client: "a".to_string(),
            op: vec![ti(&[0], 2, &"😀".repeat(MAX_INSERT_UNITS))],
            prov: None,
            time: 3,
        },
        Step::Edit { client: "a".to_string(), op: vec![ti(&[0], 2, "z")], prov: None, time: 4 },
        Step::Receive { client: "a".to_string(), sig_valid: true, rule: None },
        Step::Deliver { client: "a".to_string(), count: 1 },
        Step::Receive { client: "a".to_string(), sig_valid: true, rule: None },
        Step::Deliver { client: "a".to_string(), count: 1 },
        Step::Edit { client: "a".to_string(), op: vec![ti(&[0], 2, "w")], prov: None, time: 5 },
        Step::Receive { client: "a".to_string(), sig_valid: true, rule: None },
        Step::Deliver { client: "a".to_string(), count: 1 },
        Step::Deliver { client: "b".to_string(), count: 3 },
    ];
    let clients = vec!["a".to_string(), "b".to_string()];
    let out = run("note-1", KEY, &initial, &clients, &steps).unwrap();
    let sent_ids: Vec<Vec<&str>> =
        out.sent["a"].iter().map(|m| m.ops.iter().map(|b| b.id.as_str()).collect()).collect();
    assert_eq!(sent_ids, vec![vec!["a-1"], vec!["a-2"], vec!["a-5"]]);
    assert_eq!(out.states.last().unwrap().body[0].text(), "xyw");
}

/// The reference client applies `docs/ot.md` The client, items 2.1 and 2.2:
/// a multi-op batch ends before the first op whose signed op (measured with a
/// 128-hex-digit signature) would take the wire message past 1 MiB, leaving
/// that op and later buffered ops for the next batch.
#[test]
fn reference_client_ends_batch_at_message_cap() {
    let initial = one_paragraph("p1", "");
    let emoji = "😀".repeat(60_000);
    let mut steps = vec![Step::Disconnect("a".to_string())];
    for k in 1..=6u64 {
        steps.push(Step::Edit {
            client: "a".to_string(),
            op: vec![ti(&[0], 0, &emoji)],
            prov: None,
            time: k,
        });
    }
    steps.extend([
        Step::Reconnect("a".to_string()),
        Step::Receive { client: "a".to_string(), sig_valid: true, rule: None },
        Step::Deliver { client: "a".to_string(), count: 1 },
        Step::Receive { client: "a".to_string(), sig_valid: true, rule: None },
        Step::Deliver { client: "a".to_string(), count: 1 },
        Step::Deliver { client: "b".to_string(), count: 6 },
    ]);
    let clients = vec!["a".to_string(), "b".to_string()];
    let out = run("note-1", KEY, &initial, &clients, &steps).unwrap();
    let sent_ids: Vec<Vec<&str>> =
        out.sent["a"].iter().map(|m| m.ops.iter().map(|b| b.id.as_str()).collect()).collect();
    assert_eq!(sent_ids, vec![vec!["a-1", "a-2", "a-3", "a-4"], vec!["a-5", "a-6"]]);
    assert_eq!(out.log.len(), 6);
}

#[test]
fn the_vector_directory_holds_exactly_the_listed_cases() {
    let want: Vec<String> = CASES.iter().map(|name| format!("{name}.json")).collect();
    assert_eq!(listed("vectors"), want);
}

#[test]
fn the_error_vector_directory_holds_exactly_the_listed_cases() {
    let want: Vec<String> = ERROR_CASES.iter().map(|name| format!("{name}.json")).collect();
    assert_eq!(listed("error-vectors"), want);
}

/// No finished vector carries a generator placeholder.
#[test]
fn no_vector_holds_a_placeholder() {
    for name in CASES {
        let text =
            std::fs::read_to_string(tests_directory().join("vectors").join(format!("{name}.json"))).unwrap();
        assert!(!text.contains("$head:") && !text.contains("$digest:"), "{name}: a placeholder");
    }
}

/// The server log with its hash chain, the replies, the key record, every
/// client's messages, the final tree and its Markdown match each vector's
/// `expected`. `run` also checks TP1 at every transform, each client's
/// state, head and key record after every step, that every client ends
/// synced, and that a replay of the signed bodies gives the same log. Every
/// client message goes over the wire and through the reader.
#[test]
fn every_script_reaches_the_expected_log_and_tree() {
    let mut failures = Vec::new();
    let mut tp1_checks = 0;
    for name in CASES {
        let vector = load(name);
        let outcome = outcome(&vector);
        tp1_checks += outcome.tp1_checks;
        let computed = outcome_json(&outcome);
        if computed != vector.expected {
            failures.push(format!("{name}: computed\n{}", layout_expected(&computed)));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    assert!(tp1_checks > 0);
}

/// Every stored op is in normal form: it reads back as itself, as a logged
/// op, which may have no components. The final tree reads back as itself
/// too.
#[test]
fn every_logged_op_and_tree_is_normalized() {
    for name in CASES {
        let outcome = outcome(&load(name));
        for entry in &outcome.log {
            let reread = parse_logged_op(&op_json(&entry.op))
                .unwrap_or_else(|e| panic!("{name}: {}: {e}", entry.body.id));
            assert_eq!(reread, entry.op, "{name}: {}", entry.body.id);
        }
        let last = outcome.states.last().unwrap();
        assert_eq!(read_tree(&tree_json(last)).unwrap(), *last, "{name}: the tree");
    }
}

/// A log whose transformed op was changed, or whose entries were reordered,
/// fails the replay.
#[test]
fn a_tampered_log_fails_verification() {
    let vector = load("in-flight-and-buffer");
    let outcome = outcome(&vector);
    verify_log(&vector.doc, &vector.server_key, &[], &vector.initial, &outcome.log).unwrap();
    let mut changed = outcome.log.clone();
    changed[3].op = vec![ti(&[0], 0, "!")];
    assert!(verify_log(&vector.doc, &vector.server_key, &[], &vector.initial, &changed).is_err());
    let mut swapped = outcome.log.clone();
    swapped.swap(1, 2);
    assert!(verify_log(&vector.doc, &vector.server_key, &[], &vector.initial, &swapped).is_err());
}

/// A batch as one op on its base: its ops' components, in order.
fn concatenated(m: &Message) -> Op {
    m.ops.iter().flat_map(|b| b.op.iter().cloned()).collect()
}

/// TP1 on every pair of messages from different clients that name one base
/// revision, both ways round: on their first ops, and on each whole batch
/// as one op.
#[test]
fn tp1_holds_for_every_pair_of_concurrent_messages() {
    let mut pairs = 0;
    for name in CASES {
        let outcome = outcome(&load(name));
        let messages: Vec<(&String, &Message)> =
            outcome.sent.iter().flat_map(|(client, list)| list.iter().map(move |m| (client, m))).collect();
        for (i, (client_a, a)) in messages.iter().enumerate() {
            for (client_b, b) in &messages[i + 1..] {
                if client_a == client_b || a.base != b.base {
                    continue;
                }
                let tree = &outcome.states[a.base as usize];
                for (x, y) in [(&a.ops[0].op, &b.ops[0].op), (&concatenated(a), &concatenated(b))] {
                    check_tp1(tree, x, y).unwrap_or_else(|e| panic!("{name}: {e}"));
                    check_tp1(tree, y, x).unwrap_or_else(|e| panic!("{name}: {e}"));
                }
                pairs += 1;
            }
        }
    }
    assert!(pairs > 0);
}

#[test]
fn every_error_vector_is_refused_with_its_kind() {
    let mut failures = Vec::new();
    for name in ERROR_CASES {
        let root = read("error-vectors", name);
        assert_eq!(
            keys(&root),
            ["description", "error", "name", "op", "tree", "v"],
            "{name}: top-level fields"
        );
        assert_eq!(root.field("v").uint(), 1, "{name}: format version");
        assert_eq!(root.field("name").str(), *name, "{name}: name matches the file name");
        assert!(!root.field("description").str().is_empty(), "{name}: description");
        let want =
            ErrorKind::parse(root.field("error").str()).unwrap_or_else(|| panic!("{name}: error kind"));
        assert!(name.starts_with(want.as_str()), "{name}: the file name starts with the error kind");
        let tree = tree(root.field("tree"), &format!("{name}: the tree is valid"));
        match parse_op(root.field("op")).and_then(|op| apply(&tree, &op)) {
            Ok(_) => failures.push(format!("{name}: accepted")),
            Err(e) if e.kind != want => failures.push(format!("{name}: {e}")),
            Err(_) => {}
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

// The limit vectors: lib/ot/tests/limit-vectors.json, built by the rules of
// docs/ot.md, "Limit vectors".

fn repeat(s: &str, n: u64) -> String {
    s.repeat(n as usize)
}

fn one_insert_batch(n: u64) -> Message {
    let ops = (1..=n)
        .map(|k| BatchOp {
            id: format!("x-{k}"),
            op: vec![ti(&[0], 0, "a")],
            prov: None,
            time: 0,
            sig_valid: true,
        })
        .collect();
    Message {
        author: "x".to_string(),
        base: 0,
        base_head: genesis_head("limits", KEY, &one_paragraph("p", "")),
        doc: "limits".to_string(),
        ops,
    }
}

fn nested_lists(k: u64) -> Json {
    let mut value = Json::List(Vec::new());
    for _ in 1..k {
        value = Json::List(vec![value]);
    }
    value
}

/// A chain of `levels` nested blocks `d1` to `d<levels>`, the innermost
/// with `text`.
fn chain(levels: usize, text: &str) -> Tree {
    let mut block = paragraph(&format!("d{levels}"), text);
    for level in (1..levels).rev() {
        let mut outer = paragraph(&format!("d{level}"), "");
        outer.children = vec![block];
        block = outer;
    }
    Tree { meta: BTreeMap::new(), body: vec![block] }
}

/// The `transformed-bytes` build (docs/ot.md, Limit vectors): the pieces of
/// a delete split around concurrent inserts, sized to exactly `n` bytes.
fn transformed_bytes(n: u64) -> Result<(), ErrorKind> {
    const PIECE: u64 = 419;
    let k = (n - 1) / PIECE;
    let e = n - 1 - PIECE * k;
    assert!(e <= k, "the build reaches {n} bytes");
    let gaps: Vec<u64> = (0..k).map(|i| if i < e { 10 } else { 1 }).collect();
    let g: u64 = gaps.iter().sum();
    let deep: Vec<u64> = vec![0; 30];
    let mut server = Server::new("limits", KEY, chain(30, &repeat("a", 10_000 + g))).unwrap();
    // The pieces and the inserts charge past the apply budget: this build is
    // about the op cap (docs/ot.md, Limit vectors).
    server.apply_budget = None;
    let genesis = server.heads[0].clone();
    let mut sum = 0;
    let ops: Vec<BatchOp> = (1..k)
        .map(|j| {
            sum += gaps[(j - 1) as usize];
            BatchOp {
                id: format!("y-{j}"),
                op: vec![ti(&deep, 10_000 + sum + (j - 1), "b")],
                prov: None,
                time: 0,
                sig_valid: true,
            }
        })
        .collect();
    let y = Message {
        author: "y".to_string(),
        base: 0,
        base_head: genesis.clone(),
        doc: "limits".to_string(),
        ops,
    };
    assert!(matches!(server.receive_text(&y.wire(KEY).to_string()).unwrap(), Reply::Ack { .. }));
    let x = Message {
        author: "x".to_string(),
        base: 0,
        base_head: genesis,
        doc: "limits".to_string(),
        ops: vec![BatchOp {
            id: "x-1".to_string(),
            op: vec![td(&deep, 10_000, g)],
            prov: None,
            time: 0,
            sig_valid: true,
        }],
    };
    match server.receive_text(&x.wire(KEY).to_string()).unwrap() {
        Reply::Ack { .. } => {
            assert_eq!(op_bytes(&server.log.last().unwrap().op), n as usize);
            Ok(())
        }
        Reply::Error { kind, .. } => Err(kind),
        other => panic!("transformed-bytes: {other:?}"),
    }
}

/// The `apply-charge` build (docs/ot.md, Limit vectors): one op of type
/// replaces on two blocks, whose charges at its base and at the head sum to
/// exactly `n`; for an odd `n`, a concurrent insert of one unit makes the
/// last replace cost one more at the head.
fn apply_charge(n: u64) -> Result<(), ErrorKind> {
    const QUARTER: u64 = 262_144;
    let k = n / 2;
    let m = (k - 2) / QUARTER;
    let l = k - 2 - m * QUARTER;
    let tree = Tree {
        meta: BTreeMap::new(),
        body: vec![paragraph("p", &repeat("a", l)), paragraph("q", &repeat("a", QUARTER - 2))],
    };
    let mut server = Server::new("limits", KEY, tree).unwrap();
    let genesis = server.heads[0].clone();
    let message = |author: &str, op: Op| Message {
        author: author.to_string(),
        base: 0,
        base_head: genesis.clone(),
        doc: "limits".to_string(),
        ops: vec![BatchOp { id: format!("{author}-1"), op, prov: None, time: 0, sig_valid: true }],
    };
    if n % 2 == 1 {
        let y = message("y", vec![ti(&[0], 0, "b")]);
        assert!(matches!(server.receive_text(&y.wire(KEY).to_string()).unwrap(), Reply::Ack { .. }));
    }
    let heading = |block: u64| Component::Replace {
        at: Addr { block: vec![block], tail: Tail::Type },
        value: string("heading"),
    };
    let mut op: Op = (0..m).map(|_| heading(1)).collect();
    op.push(heading(0));
    match server.receive_text(&message("x", op).wire(KEY).to_string()).unwrap() {
        Reply::Ack { .. } => Ok(()),
        Reply::Error { kind, .. } => Err(kind),
        other => panic!("apply-charge: {other:?}"),
    }
}

/// A tree of exactly `n` canonical bytes, and the block `q` that holds its
/// bulk: `T(P(p, ""), q)`, where `q`'s children `c0`, `c1`, ... each carry a
/// 16,000-byte prop `v`, and the last child's `v` is padded to hit `n`.
fn tree_of_bytes(n: usize) -> (Tree, Block) {
    let child = |i: usize, value: usize| {
        let mut block = paragraph(&format!("c{i}"), "");
        block.props.insert("v".to_string(), string(&repeat("a", value as u64)));
        block
    };
    let with = |full: usize, last: usize| {
        let mut q = paragraph("q", "");
        q.children = (0..full).map(|i| child(i, 16_000)).collect();
        q.children.push(child(full, last));
        let mut tree = one_paragraph("p", "");
        tree.body.push(q.clone());
        (tree, q)
    };
    let bare0 = tree_bytes(&with(0, 0).0);
    let per_child = tree_bytes(&with(1, 0).0) - bare0;
    // Ids grow from `c9` to `c10`, so the count is found near the estimate,
    // not computed from it.
    let mut full = (n - bare0) / per_child;
    let bare = loop {
        let bare = tree_bytes(&with(full, 0).0);
        if bare > n {
            full -= 1;
        } else if n - bare > MAX_VALUE_BYTES - 2 {
            full += 1;
        } else {
            break bare;
        }
    };
    let (tree, q) = with(full, n - bare);
    assert_eq!(tree_bytes(&tree), n);
    (tree, q)
}

/// The result of one limit case: `Ok` or the error kind.
fn limit_result(build: &str, n: u64) -> Result<(), ErrorKind> {
    let apply_to = |tree: &Tree, op: &[Component]| -> Result<(), ErrorKind> {
        let json = op_json(op);
        parse_op(&json).and_then(|op| apply(tree, &op)).map(|_| ()).map_err(|e| e.kind)
    };
    let meta_insert = |key: &str, value: Json| Component::Insert {
        at: Addr { block: Vec::new(), tail: Tail::Meta(key.to_string()) },
        value: Value::Opaque(value),
    };
    match build {
        "insert-units" => apply_to(&one_paragraph("p", ""), &[ti(&[0], 0, &repeat("a", n))]),
        "components" => {
            let op: Op = (0..n).map(|i| if i % 2 == 0 { ti(&[0], 0, "a") } else { td(&[0], 0, 1) }).collect();
            apply_to(&one_paragraph("p", ""), &op)
        }
        "text-units" => apply_to(&one_paragraph("p", &repeat("a", n - 1)), &[ti(&[0], 0, "b")]),
        "depth" => apply_to(&one_paragraph("p", ""), &[meta_insert("deep", nested_lists(n - 1))]),
        "nodes" => {
            let mut block = paragraph("q", "");
            block.children = (0..n - 2).map(|i| paragraph(&format!("c{i}"), "")).collect();
            apply_to(&one_paragraph("p", ""), &[insert_block(&[1], block)])
        }
        "keys" => {
            let mut block = paragraph("q", "");
            for i in 1..n {
                block.props.insert(format!("k{i}"), number(i));
            }
            apply_to(&one_paragraph("p", ""), &[insert_block(&[1], block)])
        }
        "marks" => {
            let marks: Vec<Mark> = (0..n).map(|i| mark(&format!("m{i:02}"))).collect();
            apply_to(&one_paragraph("p", ""), &[ti_marked(&[0], 0, "a", &marks)])
        }
        "value-bytes" => apply_to(&one_paragraph("p", ""), &[meta_insert("v", string(&repeat("a", n - 2)))]),
        "meta-keys" => {
            let mut tree = one_paragraph("p", "");
            for i in 1..n {
                tree.meta.insert(format!("k{i}"), number(i));
            }
            apply_to(&tree, &[meta_insert(&format!("k{n}"), number(n))])
        }
        "props-keys" => {
            let mut tree = one_paragraph("p", "");
            for i in 1..n - 1 {
                tree.body[0].props.insert(format!("k{i}"), number(i));
            }
            let at = Addr { block: vec![0], tail: Tail::Prop(format!("k{}", n - 1)) };
            apply_to(&tree, &[Component::Insert { at, value: Value::Opaque(number(n - 1)) }])
        }
        "tree-bytes" => {
            let (_, q) = tree_of_bytes(n as usize);
            apply_to(&one_paragraph("p", ""), &[insert_block(&[1], q)])
        }
        "genesis-bytes" => {
            let (tree, _) = tree_of_bytes(n as usize);
            Server::new("limits", KEY, tree).map(|_| ()).map_err(|e| e.kind)
        }
        "batch-ops" => {
            let mut server = Server::new("limits", KEY, one_paragraph("p", "")).unwrap();
            let text = one_insert_batch(n).wire(KEY).to_string();
            match server.receive_text(&text).unwrap() {
                Reply::Ack { .. } => Ok(()),
                Reply::Error { kind, .. } => Err(kind),
                other => panic!("batch-ops: {other:?}"),
            }
        }
        "transformed-bytes" => transformed_bytes(n),
        "apply-charge" => apply_charge(n),
        other => panic!("unknown build {other}"),
    }
}

fn limit_vectors() -> Json {
    read_file("limit-vectors.json")
}

#[test]
fn every_limit_vector_gives_its_result() {
    let root = limit_vectors();
    assert_eq!(keys(&root), ["cases", "description", "limits", "v"]);
    let limits = root.field("limits");
    let want = [
        ("batch_ops", MAX_BATCH_OPS),
        ("components", MAX_COMPONENTS),
        ("depth", MAX_DEPTH),
        ("insert_units", MAX_INSERT_UNITS),
        ("keys", MAX_KEYS),
        ("marks", MAX_MARKS),
        ("nodes", MAX_NODES),
        ("op_bytes", MAX_OP_BYTES),
        ("text_units", MAX_TEXT_UNITS),
        ("tree_bytes", MAX_TREE_BYTES),
        ("value_bytes", MAX_VALUE_BYTES),
    ];
    assert_eq!(keys(limits), want.iter().map(|(k, _)| *k).collect::<Vec<_>>());
    for (key, value) in want {
        assert_eq!(limits.field(key).uint(), value as u64, "limit {key}");
    }
    for case in root.field("cases").list() {
        assert_eq!(keys(case), ["build", "error", "n", "name"]);
        let name = case.field("name").str();
        let want = match case.field("error") {
            Json::Null => Ok(()),
            kind => Err(ErrorKind::parse(kind.str()).unwrap_or_else(|| panic!("{name}: kind"))),
        };
        assert_eq!(limit_result(case.field("build").str(), case.field("n").uint()), want, "{name}");
    }
}

// The wire vectors: lib/ot/tests/wire-vectors.json, built by the rules of
// docs/ot.md, "Wire vectors".

fn wire_tree() -> Tree {
    one_paragraph("p", "")
}

/// A signed op body whose canonical bytes are exactly `n`, from a text
/// insert of four-byte scalars padded with `a`, and `prov` if given.
fn body_of_size(n: usize, prov: Option<Json>) -> Message {
    let message = |insert: &str| Message {
        author: "x".to_string(),
        base: 0,
        base_head: genesis_head("wire", KEY, &wire_tree()),
        doc: "wire".to_string(),
        ops: vec![BatchOp {
            id: "x-1".to_string(),
            op: vec![ti(&[0], 0, insert)],
            prov: prov.clone(),
            time: 0,
            sig_valid: true,
        }],
    };
    let size = |m: &Message| canonical_bytes(OP_PREFIX, &body_json(&m.bodies()[0])).len();
    let bare = size(&message("x")) - 1;
    let fours = (n - bare) / 4;
    let text = format!("{}{}", "😀".repeat(fours), "a".repeat(n - bare - 4 * fours));
    let m = message(&text);
    assert_eq!(size(&m), n);
    m
}

/// A message whose wire text is exactly `n` bytes: five ops, each an insert
/// of 52,000 four-byte scalars, the last padded with `a`.
fn message_of_size(n: usize) -> String {
    let build = |pad: usize| {
        let ops = (1..=5)
            .map(|k| {
                let mut text = "😀".repeat(52_000);
                if k == 5 {
                    text.push_str(&"a".repeat(pad));
                }
                BatchOp {
                    id: format!("x-{k}"),
                    op: vec![ti(&[0], 0, &text)],
                    prov: None,
                    time: 0,
                    sig_valid: true,
                }
            })
            .collect();
        Message {
            author: "x".to_string(),
            base: 0,
            base_head: genesis_head("wire", KEY, &wire_tree()),
            doc: "wire".to_string(),
            ops,
        }
        .wire(KEY)
        .to_string()
    };
    let bare = build(0).len();
    let text = build(n - bare);
    assert_eq!(text.len(), n);
    text
}

/// `{"note": "a…a"}`, whose JCS text is exactly `n` bytes.
fn prov_of_bytes(n: usize) -> Json {
    let prov = object(vec![("note", string(&"a".repeat(n - 11)))]);
    assert_eq!(canonical_bytes("", &prov).len(), n);
    prov
}

/// `{"k1": 1, …, "k<n>": n}`: a `prov` of `n` members.
fn prov_of_keys(n: usize) -> Json {
    Json::Object((1..=n).map(|i| (format!("k{i}"), number(i as u64))).collect())
}

/// `{"deep": [[…[]…]]}`, whose deepest value sits `n` below it.
fn prov_of_depth(n: usize) -> Json {
    let lists = (1..n).fold(Json::List(vec![]), |inner, _| Json::List(vec![inner]));
    let prov = object(vec![("deep", lists)]);
    assert_eq!(json_depth(&prov), n);
    prov
}

/// One op from `x`, id `x-1`, base 0, time 0, a `ti` of `a` at 0, whose
/// body carries `prov`.
fn prov_message(prov: Json) -> Message {
    Message {
        author: "x".to_string(),
        base: 0,
        base_head: genesis_head("wire", KEY, &wire_tree()),
        doc: "wire".to_string(),
        ops: vec![BatchOp {
            id: "x-1".to_string(),
            op: vec![ti(&[0], 0, "a")],
            prov: Some(prov),
            time: 0,
            sig_valid: true,
        }],
    }
}

/// The `author-fork-prov-depth` rule (docs/ot.md, Wire vectors): a shared
/// author `ForkProof` for `wire` whose side a holds an `x-1` with a `prov`
/// `n` levels deep, in its `signed` body and in its entry's body. Two
/// servers for `wire` each log one `x-1`: the first `prov_message`'s, at
/// `min(n, 60)` levels, the second a `ti` of `b` with no `prov`. Past 60,
/// the proof's text takes `n - 60` more lists inside each `prov`: no
/// message reader takes such a `prov`, so no server logs one. `Ok` if a
/// receiver of `wire` reads the text and the proof proves, else the kind.
fn author_fork_prov_depth(n: usize) -> Result<(), ErrorKind> {
    let logged = n.min(MAX_PROV_DEPTH);
    let mut deep = Server::new("wire", KEY, wire_tree()).unwrap();
    acked(&mut deep, &prov_message(prov_of_depth(logged)));
    let mut plain = prov_message(prov_of_depth(1));
    plain.ops[0].op = vec![ti(&[0], 0, "b")];
    plain.ops[0].prov = None;
    let mut other = Server::new("wire", KEY, wire_tree()).unwrap();
    acked(&mut other, &plain);
    let side = |server: &Server| SharedSide { chain: Vec::new(), side: server.evidence(1, 1, KEY) };
    let text = author_fork_json(&AuthorForkProof { a: side(&deep), b: side(&other) }).to_string();
    let deep_prov = |k: usize| format!("\"deep\":{}{}", "[".repeat(k), "]".repeat(k));
    assert_eq!(text.matches(&deep_prov(logged)).count(), 2, "the signed body and the entry's body");
    let text = text.replace(&deep_prov(logged), &deep_prov(n));
    let read = read_author_fork(&text).map_err(|e| e.kind)?;
    verify_author_fork("wire", KEY, &BTreeSet::new(), &read)
        .map_err(|kind| ErrorKind::parse(kind).unwrap_or_else(|| panic!("author-fork-prov-depth: {kind}")))
}

fn wire_result(build: &str, n: u64) -> Result<(), ErrorKind> {
    if build == "author-fork-prov-depth" {
        return author_fork_prov_depth(n as usize);
    }
    let text = match build {
        "op-body-bytes" => body_of_size(n as usize, None).wire(KEY).to_string(),
        "op-body-bytes-prov" => {
            body_of_size(n as usize, Some(prov_of_bytes(MAX_PROV_BYTES))).wire(KEY).to_string()
        }
        "message-bytes" => message_of_size(n as usize),
        "prov-bytes" => prov_message(prov_of_bytes(n as usize)).wire(KEY).to_string(),
        "prov-keys" => prov_message(prov_of_keys(n as usize)).wire(KEY).to_string(),
        "prov-depth" => prov_message(prov_of_depth(n as usize)).wire(KEY).to_string(),
        other => panic!("unknown build {other}"),
    };
    let mut server = Server::new("wire", KEY, wire_tree()).unwrap();
    match server.receive_text(&text).unwrap() {
        Reply::Ack { .. } => Ok(()),
        Reply::Error { kind, .. } => Err(kind),
        other => panic!("{build}: {other:?}"),
    }
}

#[test]
fn every_wire_vector_gives_its_result() {
    let root = read_file("wire-vectors.json");
    assert_eq!(keys(&root), ["cases", "description", "limits", "v"]);
    let limits = root.field("limits");
    assert_eq!(
        keys(limits),
        ["body_bytes", "message_bytes", "proof_depth", "prov_bytes", "prov_depth", "prov_keys"]
    );
    assert_eq!(limits.field("body_bytes").uint(), MAX_BODY_BYTES as u64);
    assert_eq!(limits.field("message_bytes").uint(), MAX_MESSAGE_BYTES as u64);
    assert_eq!(limits.field("proof_depth").uint(), MAX_PROOF_DEPTH as u64);
    assert_eq!(limits.field("prov_bytes").uint(), MAX_PROV_BYTES as u64);
    assert_eq!(limits.field("prov_depth").uint(), MAX_PROV_DEPTH as u64);
    assert_eq!(limits.field("prov_keys").uint(), MAX_PROV_KEYS as u64);
    for case in root.field("cases").list() {
        assert_eq!(keys(case), ["build", "error", "n", "name"]);
        let name = case.field("name").str();
        let want = match case.field("error") {
            Json::Null => Ok(()),
            kind => Err(ErrorKind::parse(kind.str()).unwrap_or_else(|| panic!("{name}: kind"))),
        };
        assert_eq!(wire_result(case.field("build").str(), case.field("n").uint()), want, "{name}");
    }
}

/// A message over the byte cap is refused before it is parsed: its text
/// need not even be JSON.
#[test]
fn the_reader_caps_bytes_before_parsing() {
    let text = "x".repeat(MAX_MESSAGE_BYTES + 1);
    assert_eq!(read_message(&text).unwrap_err().kind, ErrorKind::Unreadable);
}

/// Error texts quote attacker input at most 64 scalar values long.
#[test]
fn error_texts_clip_attacker_input() {
    let long = "é".repeat(1000);
    assert_eq!(clip(&long).chars().count(), MAX_QUOTE + 1);
    let body = |id: &str| {
        format!(
            r#"{{"ops": [{{"body": {{"after": null, "author": "x", "base": 0, "base_head": "{KEY}", "batch_size": 1, "doc": "n", "id": "{id}", "op": [{{"at": 0, "p": ["body", 0, "text"], "td": 1}}], "time": 0}}, "replica_key": "{KEY}", "sig": "valid"}}]}}"#
        )
    };
    let e = read_message(&body(&"Z".repeat(1000))).unwrap_err();
    assert_eq!(e.kind, ErrorKind::BadId);
    assert!(e.message.chars().count() < 200, "{}", e.message);
    // An underscore is a name character; a dot and an uppercase letter are
    // not.
    assert!(read_message(&body("trellis_a-1")).is_ok());
    assert_eq!(read_message(&body("x.1")).unwrap_err().kind, ErrorKind::BadId);
    assert_eq!(read_message(&body("X-1")).unwrap_err().kind, ErrorKind::BadId);
    // Controls and non-printing characters are escaped as in JSON, so a
    // quoted id cannot forge a log line or reorder text on screen.
    assert_eq!(clip("a\nb\"c\\d\u{202e}e\u{7}"), "a\\nb\\\"c\\\\d\\u202ee\\u0007");
    // The Arabic letter mark and the interlinear annotation characters too.
    assert_eq!(clip("\u{61c}\u{fff9}\u{fffa}\u{fffb}"), "\\u061c\\ufff9\\ufffa\\ufffb");
    // The variation selectors, which change how the scalar before them
    // prints, and the tag characters, which print nothing: a tag above
    // U+FFFF is escaped as its UTF-16 pair, as JSON writes it.
    assert_eq!(clip("a\u{fe00}b\u{fe0f}"), "a\\ufe00b\\ufe0f");
    assert_eq!(clip("\u{e0000}\u{e0041}\u{e007f}"), "\\udb40\\udc00\\udb40\\udc41\\udb40\\udc7f");
    assert_eq!(clip("\u{fdff}\u{fe10}\u{e0080}"), "\u{fdff}\u{fe10}\u{e0080}", "the neighbors print");
}

/// The JSON profile of docs/ot.md, "The wire reader": RFC 8259 text, no
/// duplicate member names, nesting at most 64 below the top-level value, no
/// byte-order mark.
#[test]
fn the_reader_holds_to_the_json_profile() {
    assert!(json::parse(r#"{"a": 1, "a": 2}"#).is_err(), "duplicate names");
    let nested = |depth: usize| format!("{}{}", "[".repeat(depth + 1), "]".repeat(depth + 1));
    assert!(json::parse(&nested(64)).is_ok(), "depth 64");
    assert!(json::parse(&nested(65)).is_err(), "depth 65");
    assert_eq!(
        json_depth(&json::parse(&nested(64)).unwrap()),
        64,
        "the reference counts depth as the profile does"
    );
    assert!(json::parse("\u{feff}[]").is_err(), "a byte-order mark");
    let message = r#"{"ops": [], "ops": []}"#;
    assert_eq!(read_message(message).unwrap_err().kind, ErrorKind::Unreadable);
    assert_eq!(
        read_message(&format!("\u{feff}{}", r#"{"ops": []}"#)).unwrap_err().kind,
        ErrorKind::Unreadable
    );
}

/// The reviewer's cases, for the tree: a block with 40,000 props keys is
/// refused at the sixty-fifth, a path of 10,000 segments at the
/// sixty-fifth, and 131,072 marks in one inserted block at the cap, all in
/// under 5 seconds.
#[test]
fn oversized_values_and_paths_are_refused_fast() {
    let start = std::time::Instant::now();
    let mut block = block_json(&paragraph("q", ""));
    if let Json::Object(members) = &mut block {
        let props: Vec<(String, Json)> = (0..40_000).map(|i| (format!("k{i}"), number(0))).collect();
        members.retain(|(k, _)| k != "props");
        members.push(("props".to_string(), Json::Object(props)));
    }
    let op = Json::List(vec![object(vec![("i", block), ("p", Json::List(vec![string("body"), number(1)]))])]);
    assert_eq!(parse_op(&op).unwrap_err().kind, ErrorKind::TooManyKeys);
    let mut path = vec![string("body"), number(0)];
    for _ in 0..5_000 {
        path.extend([string("children"), number(0)]);
    }
    let op = Json::List(vec![object(vec![("d", Json::Bool(true)), ("p", Json::List(path))])]);
    assert_eq!(parse_op(&op).unwrap_err().kind, ErrorKind::BadPath);
    let many: Vec<Mark> = (0..=MAX_MARKS).map(|i| mark(&format!("m{i}"))).collect();
    let op = op_json(&[ti_marked(&[0], 0, "x", &many)]);
    assert_eq!(parse_op(&op).unwrap_err().kind, ErrorKind::TooManyMarks);
    let tree = Tree { meta: BTreeMap::new(), body: vec![marked(paragraph("p", "x"), &mark("m0"), 0, 1)] };
    let mut full = tree.clone();
    for m in &many[1..MAX_MARKS] {
        full = apply(&full, &[format(&[0], 0, 1, m, true)]).unwrap();
    }
    assert_eq!(
        apply(&full, &[format(&[0], 0, 1, &many[MAX_MARKS], true)]).unwrap_err().kind,
        ErrorKind::TooManyMarks
    );
    let mut block = paragraph("q", "");
    block.children = (0..MAX_NODES).map(|i| paragraph(&format!("c{i}"), "")).collect();
    assert_eq!(apply(&tree, &[insert_block(&[1], block)]).unwrap_err().kind, ErrorKind::TooManyNodes);
    // A quiet run takes 0.33 to 0.35 s. Under a whole-suite run on gbox-1, one
    // took 1.28 s, so the bound is 5 s: about 4 times that
    // and 15 times a quiet run, so that load on the box does not fail it.
    // A full run on Oct 4 2026 took 1.54 s (docs/l2-regex.md), under a third of 5 s.
    assert!(start.elapsed() < std::time::Duration::from_secs(5), "{:?}", start.elapsed());
}

/// The reviewer's case, for the tree: offsets and counts of 2^53 - 1 never
/// overflow; a delete past the text is `length-mismatch`, and a component
/// past the cap is `too-many-components`, never a panic.
#[test]
fn maximum_offsets_do_not_overflow() {
    let tree = one_paragraph("p", "a");
    let op = vec![td(&[0], MAX_COUNT, MAX_COUNT)];
    assert_eq!(apply(&tree, &op).unwrap_err().kind, ErrorKind::LengthMismatch);
    let op = vec![td(&[0], 1, MAX_COUNT)];
    assert_eq!(apply(&tree, &op).unwrap_err().kind, ErrorKind::LengthMismatch);
    let op = vec![ti(&[0], MAX_COUNT, "x")];
    assert_eq!(apply(&tree, &op).unwrap_err().kind, ErrorKind::LengthMismatch);
    let far = Component::Insert {
        at: Addr { block: vec![MAX_COUNT], tail: Tail::Node },
        value: Value::Block(paragraph("q", "")),
    };
    assert_eq!(apply(&tree, &[far]).unwrap_err().kind, ErrorKind::LengthMismatch);
    let components = |n: usize| {
        Json::List(
            (0..n)
                .map(|_| {
                    object(vec![
                        ("d", Json::Bool(true)),
                        ("p", Json::List(vec![string("body"), number(MAX_COUNT)])),
                    ])
                })
                .collect(),
        )
    };
    assert_eq!(
        apply(&tree, &parse_op(&components(MAX_COMPONENTS)).unwrap()).unwrap_err().kind,
        ErrorKind::LengthMismatch
    );
    assert_eq!(parse_op(&components(MAX_COMPONENTS + 1)).unwrap_err().kind, ErrorKind::TooManyComponents);
}

// The server-key and server-fork vectors.

fn record_of(json: &Json) -> Vec<KeyRange> {
    json.list()
        .iter()
        .map(|k| {
            assert_eq!(keys(k), ["from_revision", "key"]);
            KeyRange { key: k.field("key").str().to_string(), from_revision: k.field("from_revision").uint() }
        })
        .collect()
}

fn forgotten_of(json: &Json) -> BTreeSet<String> {
    json.list().iter().map(|k| k.str().to_string()).collect()
}

fn sig(json: &Json) -> bool {
    match json.field("sig").str() {
        "valid" => true,
        "invalid" => false,
        other => panic!("sig {other}"),
    }
}

fn head_statement(json: &Json) -> HeadStatement {
    assert_eq!(keys(json), ["doc", "head", "revision", "server_key", "sig"]);
    HeadStatement {
        doc: json.field("doc").str().to_string(),
        revision: json.field("revision").uint(),
        head: json.field("head").str().to_string(),
        server_key: json.field("server_key").str().to_string(),
        sig_valid: sig(json),
    }
}

fn rotation(json: &Json) -> Rotation {
    assert_eq!(keys(json), ["doc", "new_key", "revision", "server_key", "sig"]);
    Rotation {
        doc: json.field("doc").str().to_string(),
        revision: json.field("revision").uint(),
        new_key: json.field("new_key").str().to_string(),
        server_key: json.field("server_key").str().to_string(),
        sig_valid: sig(json),
    }
}

#[test]
fn server_key_vectors_verify_like_the_rule() {
    let root = read_file("server-key-vectors.json");
    assert_eq!(keys(&root), ["cases", "description", "v"]);
    for case in root.field("cases").list() {
        assert_eq!(keys(case), ["forgotten", "head", "name", "record", "result", "rotation", "signed_up_to"]);
        let name = case.field("name").str();
        let record = record_of(case.field("record"));
        let forgotten = forgotten_of(case.field("forgotten"));
        let signed_up_to = case.field("signed_up_to").uint();
        let result = match (case.field("head"), case.field("rotation")) {
            (Json::Null, r) => verify_rotation(NOTE, &record, &forgotten, signed_up_to, &rotation(r)),
            (h, Json::Null) => verify_head(NOTE, &record, &forgotten, &head_statement(h)),
            _ => panic!("{name}: a head or a rotation, not both"),
        };
        let want = match case.field("result") {
            Json::Null => Ok(()),
            kind => Err(ErrorKind::parse(kind.str()).unwrap_or_else(|| panic!("{name}: kind"))),
        };
        assert_eq!(result, want, "{name}");
    }
}

#[test]
fn server_fork_vectors_decide_like_the_rule() {
    let root = read_file("server-fork-vectors.json");
    assert_eq!(keys(&root), ["cases", "description", "kept", "rotation_proofs", "shared_proofs", "v"]);
    for case in root.field("cases").list() {
        assert_eq!(keys(case), ["a", "b", "forgotten", "fork", "name", "record"]);
        let name = case.field("name").str();
        let record = record_of(case.field("record"));
        let forgotten = forgotten_of(case.field("forgotten"));
        let (a, b) = (head_statement(case.field("a")), head_statement(case.field("b")));
        let want = matches!(case.field("fork"), Json::Bool(true));
        assert_eq!(is_server_fork(NOTE, &record, &forgotten, &a, &b), want, "{name}");
        assert_eq!(is_server_fork(NOTE, &record, &forgotten, &b, &a), want, "{name}: either order");
    }
    // A kept proof is checked against the record stored with it. The later
    // record is what a client holds afterwards; checked against that, the
    // proof would give `under_later`, which is why it is stored.
    for case in root.field("kept").list() {
        assert_eq!(keys(case), ["later_forgotten", "later_record", "name", "proof", "under_later"]);
        let name = case.field("name").str();
        let proof = case.field("proof");
        assert_eq!(keys(proof), ["a", "b", "forgotten", "record"]);
        let kept = ServerForkProof {
            a: head_statement(proof.field("a")),
            b: head_statement(proof.field("b")),
            record: record_of(proof.field("record")),
            forgotten: forgotten_of(proof.field("forgotten")),
        };
        assert!(verify_fork_proof(NOTE, &kept), "{name}: the kept proof verifies under its own record");
        let later = record_of(case.field("later_record"));
        let later_forgotten = forgotten_of(case.field("later_forgotten"));
        let want = matches!(case.field("under_later"), Json::Bool(true));
        assert_eq!(
            is_server_fork(NOTE, &later, &later_forgotten, &kept.a, &kept.b),
            want,
            "{name}: under later"
        );
    }
    // RotationForkProofs, of both kinds, checked against the record and
    // forgotten keys stored with each.
    for case in root.field("rotation_proofs").list() {
        assert_eq!(keys(case), ["a", "b", "forgotten", "kind", "name", "proof", "record"]);
        let name = case.field("name").str();
        let want = matches!(case.field("proof"), Json::Bool(true));
        let record = record_of(case.field("record"));
        let forgotten = forgotten_of(case.field("forgotten"));
        let proof = match case.field("kind").str() {
            "rotation-then-head" => RotationForkProof::RotationThenHead {
                rotation: rotation(case.field("a")),
                head: head_statement(case.field("b")),
            },
            "two-rotations" => {
                RotationForkProof::TwoRotations { a: rotation(case.field("a")), b: rotation(case.field("b")) }
            }
            other => panic!("{name}: kind {other}"),
        };
        assert_eq!(is_rotation_fork(NOTE, &record, &forgotten, &proof), want, "{name}");
        if let RotationForkProof::TwoRotations { a, b } = &proof {
            let swapped = RotationForkProof::TwoRotations { a: b.clone(), b: a.clone() };
            assert_eq!(is_rotation_fork(NOTE, &record, &forgotten, &swapped), want, "{name}: either order");
        }
    }
    // Proofs as one member sends them to another: with the signed rotation
    // chain from the genesis key, never a bare record. The receiver builds
    // the record from its own genesis key and forgotten keys.
    for case in root.field("shared_proofs").list() {
        assert_eq!(keys(case), ["a", "b", "chain", "forgotten", "genesis_key", "kind", "name", "proof"]);
        let name = case.field("name").str();
        let want = matches!(case.field("proof"), Json::Bool(true));
        let forgotten = forgotten_of(case.field("forgotten"));
        let genesis_key = case.field("genesis_key").str();
        // The case's own fields are the wire form's members; read it as a
        // shared proof, the way a receiver would (docs/ot.md, Signed
        // heads, item 8.4).
        let wire = object(vec![
            ("a", case.field("a").clone()),
            ("b", case.field("b").clone()),
            ("chain", case.field("chain").clone()),
            ("kind", case.field("kind").clone()),
        ]);
        let shared = read_shared_proof(&wire.to_string()).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(shared_proof_json(&shared), wire, "{name}: the proof reads back as itself");
        assert_eq!(verify_shared_proof(NOTE, genesis_key, &forgotten, &shared), want, "{name}");
    }
}

/// The reader for a shared `ServerForkProof` or `RotationForkProof` caps a
/// proof's bytes before it parses them, at 1 MiB, and holds to the shape
/// `{"a", "b", "chain", "kind"}` (docs/ot.md, Signed heads, item 8.4).
#[test]
fn the_shared_proof_reader_caps_bytes_and_checks_the_shape() {
    let root = read_file("server-fork-vectors.json");
    let case = &root.field("shared_proofs").list()[0];
    let wire = object(vec![
        ("a", case.field("a").clone()),
        ("b", case.field("b").clone()),
        ("chain", case.field("chain").clone()),
        ("kind", case.field("kind").clone()),
    ]);
    let text = wire.to_string();
    let padded = |n: usize| format!("{text}{}", " ".repeat(n - text.len()));
    assert!(read_shared_proof(&padded(MAX_SHARED_PROOF_BYTES)).is_ok());
    let over = read_shared_proof(&padded(MAX_SHARED_PROOF_BYTES + 1)).unwrap_err();
    assert_eq!((over.kind, over.message.as_str()), (ErrorKind::Unreadable, "the proof is over 1 MiB"));
    let with = |members: Vec<(String, Json)>| Json::Object(members).to_string();
    let without = |json: &Json, key: &str| -> Vec<(String, Json)> {
        json.members().iter().filter(|(k, _)| k != key).cloned().collect()
    };
    let mut extra = wire.members().to_vec();
    extra.push(("extra".to_string(), Json::Null));
    let other_kind: Vec<(String, Json)> = wire
        .members()
        .iter()
        .map(|(k, v)| if k == "kind" { (k.clone(), string("author-fork")) } else { (k.clone(), v.clone()) })
        .collect();
    for (what, text) in [
        ("a member beside a, b, chain and kind", with(extra)),
        ("no kind", with(without(&wire, "kind"))),
        ("another kind", with(other_kind)),
    ] {
        assert_eq!(read_shared_proof(&text).map(|_| ()).unwrap_err().kind, ErrorKind::Unreadable, "{what}");
    }
}

// The author fork vectors: lib/ot/tests/author-fork-vectors.json.

/// A message of text-insert ops from `author`, at `base` on `server`, each
/// inserting `text` at offset `at` of the first paragraph.
fn inserts(server: &Server, author: &str, base: u64, ids: &[String], at: u64, text: &str) -> Message {
    Message {
        author: author.to_string(),
        base,
        base_head: server.heads[base as usize].clone(),
        doc: server.doc.clone(),
        ops: ids
            .iter()
            .map(|id| BatchOp {
                id: id.clone(),
                op: vec![ti(&[0], at, text)],
                prov: None,
                time: 0,
                sig_valid: true,
            })
            .collect(),
    }
}

fn ids(names: &[&str]) -> Vec<String> {
    names.iter().map(|s| s.to_string()).collect()
}

fn acked(server: &mut Server, message: &Message) {
    let reply = server.receive(message).unwrap();
    assert!(matches!(reply, Reply::Ack { .. }), "{reply:?}");
}

/// Builds a message against the server's state, then sends it.
fn ack_with(server: &mut Server, build: impl FnOnce(&Server) -> Message) {
    let message = build(server);
    acked(server, &message);
}

#[test]
fn author_fork_vectors_decide_like_the_rule() {
    let root = read_file("author-fork-vectors.json");
    assert_eq!(keys(&root), ["cases", "description", "v"]);
    let mut accepted = 0;
    for case in root.field("cases").list() {
        assert_eq!(
            keys(case),
            ["description", "forgotten", "genesis_key", "name", "proof", "result", "server_fork"]
        );
        let name = case.field("name").str();
        let forgotten = forgotten_of(case.field("forgotten"));
        let genesis_key = case.field("genesis_key").str();
        // Every proof goes over its wire form and through the reader.
        let proof =
            read_author_fork(&case.field("proof").to_string()).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(author_fork_json(&proof), *case.field("proof"), "{name}: the proof reads back as itself");
        let want = match case.field("result") {
            Json::Null => Ok(()),
            kind => Err(kind.str()),
        };
        accepted += usize::from(want.is_ok());
        assert_eq!(verify_author_fork(NOTE, genesis_key, &forgotten, &proof), want, "{name}");
        let swapped = AuthorForkProof { a: proof.b.clone(), b: proof.a.clone() };
        assert_eq!(verify_author_fork(NOTE, genesis_key, &forgotten, &swapped), want, "{name}: either order");
        let record = record_from_chain(NOTE, genesis_key, &proof.a.chain, &forgotten).unwrap_or_default();
        let (a, b) = (&proof.a.side.statement, &proof.b.side.statement);
        let server_fork = is_server_fork(NOTE, &record, &forgotten, a, b);
        assert_eq!(server_fork, matches!(case.field("server_fork"), Json::Bool(true)), "{name}: server fork");
        // Two sides under two chains from one genesis: the chains' first
        // rotations are a two-rotations proof by the genesis key.
        if name == "split-key-record" {
            let genesis = vec![KeyRange { key: genesis_key.to_string(), from_revision: 0 }];
            let two =
                RotationForkProof::TwoRotations { a: proof.a.chain[0].clone(), b: proof.b.chain[0].clone() };
            assert!(is_rotation_fork(NOTE, &genesis, &forgotten, &two), "{name}: the chains conflict");
        }
        // Side a's chain rotates a key past the revision at which side b's
        // statement was signed by that same key: a rotation-then-head
        // proof, besides split-key-record's two-rotations one (docs/ot.md,
        // Signing, item 6.9.6).
        if name == "rotation-then-head" {
            let genesis = vec![KeyRange { key: genesis_key.to_string(), from_revision: 0 }];
            let rth = RotationForkProof::RotationThenHead {
                rotation: proof.a.chain[0].clone(),
                head: proof.b.side.statement.clone(),
            };
            assert!(
                is_rotation_fork(NOTE, &genesis, &forgotten, &rth),
                "{name}: the rotation and head conflict"
            );
        }
    }
    assert_eq!(accepted, 5, "five cases are proofs");
}

/// The reader caps a proof's bytes before it parses them, at 4 MiB, and
/// holds to the shape `{"a", "b", "kind"}`, each side `{"chain", "entries",
/// "signed", "statement"}`.
#[test]
fn the_author_proof_reader_caps_bytes_and_checks_the_shape() {
    let root = read_file("author-fork-vectors.json");
    let proof = root.field("cases").list()[0].field("proof");
    let text = proof.to_string();
    let padded = |n: usize| format!("{text}{}", " ".repeat(n - text.len()));
    assert!(read_author_fork(&padded(MAX_PROOF_BYTES)).is_ok());
    let over = read_author_fork(&padded(MAX_PROOF_BYTES + 1)).unwrap_err();
    assert_eq!((over.kind, over.message.as_str()), (ErrorKind::Unreadable, "the proof is over 4 MiB"));
    let with = |members: Vec<(String, Json)>| Json::Object(members).to_string();
    let without = |json: &Json, key: &str| -> Vec<(String, Json)> {
        json.members().iter().filter(|(k, _)| k != key).cloned().collect()
    };
    let mut extra = proof.members().to_vec();
    extra.push(("chain".to_string(), Json::List(Vec::new())));
    let other_kind: Vec<(String, Json)> = proof
        .members()
        .iter()
        .map(|(k, v)| if k == "kind" { (k.clone(), string("server-fork")) } else { (k.clone(), v.clone()) })
        .collect();
    let side_without_chain: Vec<(String, Json)> =
        proof
            .members()
            .iter()
            .map(|(k, v)| {
                if k == "b" { (k.clone(), Json::Object(without(v, "chain"))) } else { (k.clone(), v.clone()) }
            })
            .collect();
    for (what, text) in [
        ("a member beside the sides", with(extra)),
        ("no kind", with(without(proof, "kind"))),
        ("another kind", with(other_kind)),
        ("a side without its chain", with(side_without_chain)),
    ] {
        assert_eq!(read_author_fork(&text).map(|_| ()).unwrap_err().kind, ErrorKind::Unreadable, "{what}");
    }
}

/// A side's `chain`, as compact JCS text, is at most 1 MiB (1,048,576
/// bytes); over that is `unreadable` (docs/ot.md, Signing, item 6.7.5).
#[test]
fn a_sides_chain_over_1_mib_is_unreadable() {
    let root = read_file("author-fork-vectors.json");
    let proof = root.field("cases").list()[0].field("proof");
    let side_a = proof.field("a");
    // A rotation of `doc` length 1..=64 costs `base1 + bonus` bytes, alone,
    // for `bonus` 0..=63. A list of k such rotations costs
    // `1 + k*(base1+1) + extra` for `extra` 0..=63*k, spread as a bonus of
    // 0..=63 per entry. So any target from k*(base1+1)+1 up is reachable by
    // some k and some spread of bonuses, which this builds directly rather
    // than searching byte by byte.
    let new_key = "6f".repeat(32);
    let rotation_of = |bonus: usize| Rotation {
        doc: "d".repeat(1 + bonus),
        revision: 1,
        new_key: new_key.clone(),
        server_key: KEY.to_string(),
        sig_valid: true,
    };
    let base1 = canonical_bytes("", &signed_rotation_json(&rotation_of(0))).len();
    let chain_of_bytes = |target: usize| -> Json {
        let mut k = 1usize;
        loop {
            let minimal_total = 1 + k * (base1 + 1);
            let max_total = minimal_total + 63 * k;
            if target >= minimal_total && target <= max_total {
                let mut extra = target - minimal_total;
                let chain: Vec<Rotation> = (0..k)
                    .map(|_| {
                        let bonus = extra.min(63);
                        extra -= bonus;
                        rotation_of(bonus)
                    })
                    .collect();
                assert_eq!(extra, 0);
                let json = Json::List(chain.iter().map(signed_rotation_json).collect());
                assert_eq!(canonical_bytes("", &json).len(), target);
                return json;
            }
            k += 1;
        }
    };
    let with_chain = |chain_json: Json| -> String {
        let a_members: Vec<(String, Json)> = side_a
            .members()
            .iter()
            .map(|(k, v)| if k == "chain" { (k.clone(), chain_json.clone()) } else { (k.clone(), v.clone()) })
            .collect();
        let proof_members: Vec<(String, Json)> =
            proof
                .members()
                .iter()
                .map(|(k, v)| {
                    if k == "a" {
                        (k.clone(), Json::Object(a_members.clone()))
                    } else {
                        (k.clone(), v.clone())
                    }
                })
                .collect();
        Json::Object(proof_members).to_string()
    };
    assert!(read_author_fork(&with_chain(chain_of_bytes(MAX_CHAIN_BYTES))).is_ok());
    let over = read_author_fork(&with_chain(chain_of_bytes(MAX_CHAIN_BYTES + 1))).unwrap_err();
    assert_eq!((over.kind, over.message.as_str()), (ErrorKind::Unreadable, "the chain is over 1 MiB"));
}

/// An honest server never gives evidence for a body it refused: no run of
/// its entries holds the refused body. Two servers for one note, each given
/// one of the bodies, give a proof, and their heads are a ServerForkProof.
#[test]
fn only_two_histories_give_an_author_proof() {
    let key = replica_key("a");
    let record = vec![KeyRange { key: KEY.to_string(), from_revision: 0 }];
    let records = (record.as_slice(), record.as_slice());
    let none = BTreeSet::new();
    let mut honest = Server::new(NOTE, KEY, one_paragraph("p", "")).unwrap();
    let x = inserts(&honest, "a", 0, &ids(&["a-1"]), 0, "X");
    acked(&mut honest, &x);
    let y = inserts(&honest, "a", 0, &ids(&["a-1"]), 0, "Y");
    assert!(matches!(honest.receive(&y).unwrap(), Reply::Error { kind: ErrorKind::OpIdReused, .. }));
    let b = inserts(&honest, "b", 1, &ids(&["b-1", "b-2"]), 0, "b");
    acked(&mut honest, &b);
    let refused = SignedOp { body: y.bodies()[0].clone(), replica_key: key.clone(), sig_valid: true };
    let side_x = honest.evidence(1, 1, &key);
    for from in 1..=3 {
        for to in from..=3 {
            let mut side_y = honest.evidence(from, to, &key);
            side_y.signed = refused.clone();
            assert_eq!(
                check_author_fork(NOTE, records, &none, &side_x, &side_y),
                Err("not-accepted"),
                "entries {from} to {to}"
            );
        }
    }
    let mut other = Server::new(NOTE, KEY, one_paragraph("p", "")).unwrap();
    acked(&mut other, &y);
    let side_y = other.evidence(1, 1, &key);
    assert_eq!(side_y.signed, refused);
    assert_eq!(check_author_fork(NOTE, records, &none, &side_x, &side_y), Ok(()));
    assert!(is_server_fork(NOTE, &record, &none, &side_x.statement, &side_y.statement));
}

/// The transform budget: a server whose budget is spent refuses a message
/// that must be transformed past a logged op with `revision-expired`, the
/// floor's kind; a replay of the accepted log applies no budget.
#[test]
fn the_transform_budget_refuses_with_revision_expired() {
    let initial = one_paragraph("p", "abc");
    let mut server = Server::new(NOTE, KEY, initial.clone()).unwrap();
    ack_with(&mut server, |s| inserts(s, "b", 0, &ids(&["b-1"]), 0, "x"));
    server.budget = Some(0);
    let late = inserts(&server, "a", 0, &ids(&["a-1"]), 1, "y");
    assert!(matches!(server.receive(&late).unwrap(), Reply::Error { kind: ErrorKind::RevisionExpired, .. }));
    let current = inserts(&server, "a", 1, &ids(&["a-2"]), 1, "y");
    acked(&mut server, &current);
    server.budget = Some(1);
    let late = inserts(&server, "a", 0, &ids(&["a-3"]), 1, "z");
    assert!(matches!(server.receive(&late).unwrap(), Reply::Error { kind: ErrorKind::RevisionExpired, .. }));
    server.budget = Some(2);
    let late = inserts(&server, "a", 0, &ids(&["a-4"]), 1, "z");
    acked(&mut server, &late);
    verify_log(NOTE, KEY, &[], &initial, &server.log).unwrap();
    // A step costs at least one: an entry of no components, here a delete
    // transformed past the same delete, still counts.
    let mut emptied = Server::new(NOTE, KEY, initial.clone()).unwrap();
    let delete = |server: &Server, author: &str, id: &str| Message {
        author: author.to_string(),
        base: 0,
        base_head: server.heads[0].clone(),
        doc: NOTE.to_string(),
        ops: vec![BatchOp {
            id: id.to_string(),
            op: vec![td(&[0], 0, 1)],
            prov: None,
            time: 0,
            sig_valid: true,
        }],
    };
    ack_with(&mut emptied, |s| delete(s, "b", "b-1"));
    ack_with(&mut emptied, |s| delete(s, "c", "c-1"));
    assert!(emptied.log[1].op.is_empty(), "the second delete is logged as []");
    emptied.budget = Some(1);
    let late = inserts(&emptied, "a", 0, &ids(&["a-1"]), 0, "y");
    assert!(matches!(emptied.receive(&late).unwrap(), Reply::Error { kind: ErrorKind::RevisionExpired, .. }));
    emptied.budget = Some(2);
    let late = inserts(&emptied, "a", 0, &ids(&["a-2"]), 0, "y");
    acked(&mut emptied, &late);
}

/// The most steps of transform work one unit of a step's charge may buy
/// (docs/ot.md, The server, item 3.11.1.1): a step of work is one
/// component taken past one component, or 1,024 bytes of components copied.
/// A server step meets each pair of pieces four times, since each of its
/// two transforms takes each piece past the other both ways round; the rest
/// is copies.
const STEPS_PER_CHARGE: u64 = 8;

/// One server step of `c`, the incoming op, against `s`, a logged op: its
/// work in steps, both ways round as the server makes it, and its charge.
fn step_work(c: &[Component], s: &[Component]) -> (u64, u64) {
    let (_, work) = measure_transform(|| {
        let past = transform(s, c, Side::Left);
        let op = transform(c, s, Side::Right);
        (past, op)
    });
    (work.steps(), step_cost(c, s))
}

/// `m` one-unit inserts in one op, the k-th at `1 + 2k`, so that each lands
/// between two units of the base text.
fn spread_inserts(block: &[u64], m: u64, text: &str) -> Op {
    (0..m).map(|k| ti(block, 1 + 2 * k, text)).collect()
}

/// The charge bounds the transform's work (docs/ot.md, The server, item
/// 3.11.1.1): for each worst case of a split and of a payload, the steps of
/// work a server step does are at most `STEPS_PER_CHARGE` times its charge.
#[test]
fn the_transform_charge_bounds_the_work() {
    let n: u64 = 10_000;
    let mut worst: Vec<(String, u64, u64)> = Vec::new();
    let mut check = |name: String, c: &[Component], s: &[Component]| {
        for (x, y) in [(c, s), (s, c)] {
            let (steps, charge) = step_work(x, y);
            worst.push((name.clone(), steps, charge));
        }
    };
    // A delete of a whole text, split around m concurrent inserts.
    for m in [16, 256, 1024] {
        check(format!("delete around {m} inserts"), &[td(&[0], 0, n)], &spread_inserts(&[0], m, "x"));
    }
    // Eight formats of eight marks over one text, each split around 256
    // inserts.
    let formats: Op = (0..8).map(|i| format(&[0], 0, n, &mark(&format!("m{i}")), true)).collect();
    check("8 formats around 256 inserts".to_string(), &formats, &spread_inserts(&[0], 256, "x"));
    // An unformat around 256 inserts, against a format of the same mark
    // that the inserts' units keep.
    let mut both = spread_inserts(&[0], 256, "x");
    both.push(format(&[0], 0, n + 256, &mark("bold"), true));
    check(
        "unformat against inserts and a format".to_string(),
        &[format(&[0], 0, n, &mark("bold"), false)],
        &both,
    );
    // A block delete, split around 64 moves out of its subtree.
    let moves: Op = (0..64).map(|_| mv(&[0, 0], &[1])).collect();
    check("block delete around 64 moves out".to_string(), &[delete_block(&[0])], &moves);
    // A block insert and a text insert of large payloads, against 64
    // one-unit inserts.
    let mut big = paragraph("big", &repeat("a", 60_000));
    big = marked(big, &mark_with("comment", "id", &repeat("c", 1_000)), 0, 60_000);
    check(
        "block insert of 60,000 units".to_string(),
        &[insert_block(&[1], big)],
        &spread_inserts(&[0], 64, "x"),
    );
    let paste = ti(&[0], 0, &repeat("😀", 60_000));
    check("text insert of 60,000 scalars".to_string(), &[paste], &spread_inserts(&[0], 64, "x"));
    // A format with a 16 KiB mark, split around 64 inserts.
    let heavy = mark_with("comment", "id", &repeat("c", 16_000));
    check(
        "16 KiB mark around 64 inserts".to_string(),
        &[format(&[0], 0, n, &heavy, true)],
        &spread_inserts(&[0], 64, "x"),
    );
    for (name, steps, charge) in &worst {
        eprintln!("{name}: {steps} steps, charge {charge}, ratio {:.2}", *steps as f64 / *charge as f64);
    }
    for (name, steps, charge) in &worst {
        assert!(steps <= &(STEPS_PER_CHARGE * charge), "{name}: {steps} steps against a charge of {charge}");
    }
    // Random ops of up to eighteen components, most of them moves, on random
    // trees of up to nine top-level blocks, both ways round. A run of
    // 30,000 pairs at this round found at most 4.8 steps a unit of charge.
    let mut random = Random { state: 0x5851f42d4c957f2d, fresh: 0 };
    let mut most: (u64, u64) = (0, 1);
    for _ in 0..5_000 {
        let mut tree = random.tree();
        for _ in 0..random.below(6) {
            let more = random.block(0);
            tree.body.push(more);
        }
        let mut ops = Vec::new();
        for _ in 0..2 {
            let mut op = random.op(&tree);
            let mut working = apply(&tree, &op).unwrap();
            for _ in 0..random.below(16) {
                let c = loop {
                    let c = random.component(&working);
                    if matches!(c, Component::Move { .. }) || random.below(6) == 0 {
                        break c;
                    }
                };
                working = apply(&working, std::slice::from_ref(&c)).unwrap();
                op.push(c);
            }
            ops.push(op);
        }
        for (x, y) in [(&ops[0], &ops[1]), (&ops[1], &ops[0])] {
            let (steps, charge) = step_work(x, y);
            assert!(
                steps <= STEPS_PER_CHARGE * charge,
                "{steps} steps against {charge}: {} {}",
                op_json(x),
                op_json(y)
            );
            if steps * most.1 > most.0 * charge {
                most = (steps, charge);
            }
        }
    }
    eprintln!("random pairs: at most {} steps against a charge of {}", most.0, most.1);
}

/// A delete split around 1,024 concurrent inserts charges the pieces it can
/// become: 1,025 times 1,024, past the budget, so the server refuses it
/// before the step (docs/ot.md, The server, item 3.11.1.1). Its charge was
/// 1,024 by the count of components alone.
#[test]
fn a_split_charges_its_pieces() {
    let n: u64 = 10_000;
    let inserted = spread_inserts(&[0], 1024, "x");
    let delete = vec![td(&[0], 0, n)];
    assert_eq!(step_cost(&delete, &inserted), 1025 * 1024);
    assert_eq!(step_cost(&inserted, &delete), 1024 * 1025);
    // One-unit edits charge as before: a keystroke against a keystroke, a
    // one-unit delete against an insert, and an empty op.
    assert_eq!(step_cost(&[ti(&[0], 0, "a")], &[ti(&[0], 0, "b")]), 1);
    assert_eq!(step_cost(&[td(&[0], 0, 1)], &inserted), 1024);
    assert_eq!(step_cost(&[], &[]), 1);
    // The cases lib/ot/tests/main.lsc checks: a delete of 10 units against 4
    // inserts can become 5 pieces, and an insert of 2,048 units weighs 1 and
    // 2 for its 2 KiB.
    let spread = spread_inserts(&[0], 4, "x");
    assert_eq!(step_cost(&[td(&[0], 0, 10)], &spread), 20);
    assert_eq!(step_cost(&spread, &[td(&[0], 0, 10)]), 20);
    assert_eq!(step_cost(&[td(&[0], 0, 1)], &spread), 4);
    assert_eq!(step_cost(&[ti(&[0], 0, &repeat("a", 2048))], &[ti(&[0], 0, "y")]), 3);
    let initial = one_paragraph("p", &repeat("a", n));
    let mut server = Server::new(NOTE, KEY, initial).unwrap();
    // The inserts charge past the apply budget in a block this long: this
    // test is about the transform budget.
    server.apply_budget = None;
    let message = |server: &Server, id: &str, op: Op| Message {
        author: id[..1].to_string(),
        base: 0,
        base_head: server.heads[0].clone(),
        doc: NOTE.to_string(),
        ops: vec![BatchOp { id: id.to_string(), op, prov: None, time: 0, sig_valid: true }],
    };
    ack_with(&mut server, |s| message(s, "b-1", inserted.clone()));
    let late = message(&server, "a-1", delete.clone());
    assert!(matches!(server.receive(&late).unwrap(), Reply::Error { kind: ErrorKind::RevisionExpired, .. }));
    // Without the budget the same delete is logged, as 1,025 pieces.
    server.budget = None;
    ack_with(&mut server, |s| message(s, "a-2", delete.clone()));
    assert_eq!(server.log.last().unwrap().op.len(), 1025);
}

/// The apply budget (docs/ot.md, The server, item 3.11.3): each component
/// costs the lists its path indexes into, and an edit its block's units and
/// runs too, at the base and again at the head; a message whose total passes
/// the budget is refused with `revision-expired`, and a replay of the
/// accepted log applies no budget.
#[test]
fn the_apply_budget_refuses_with_revision_expired() {
    assert_eq!(APPLY_BUDGET, 4_194_304);
    // A text insert in `b`, inside `a`: the body's two blocks, `a`'s two
    // children and `b`'s three units. A move of `c` to the body's end: two
    // and two from, then two to, in the body without `c`. A key of `meta`:
    // 1. A block insert as `d`'s first child: the body's two, and `d`'s none.
    let mut a = paragraph("a", "");
    a.children = vec![paragraph("b", "xyz"), paragraph("c", "")];
    let nested = Tree { meta: BTreeMap::new(), body: vec![a, paragraph("d", "")] };
    let meta_insert = Component::Insert {
        at: Addr { block: Vec::new(), tail: Tail::Meta("k".to_string()) },
        value: Value::Opaque(number(1)),
    };
    let cases: [(u64, Op); 4] = [
        (7, vec![ti(&[0, 0], 0, "q")]),
        (6, vec![mv(&[0, 1], &[2])]),
        (1, vec![meta_insert.clone()]),
        (2, vec![insert_block(&[1, 0], paragraph("e", ""))]),
    ];
    for (want, op) in cases {
        let mut charge = Charge::unlimited();
        apply_charged(&nested, &op, &mut charge).unwrap();
        assert_eq!(charge.total, want, "{}", op_json(&op));
    }
    // One text insert on "abc" costs 1 + 3 at the base and again at the head.
    let initial = one_paragraph("p", "abc");
    let mut server = Server::new(NOTE, KEY, initial.clone()).unwrap();
    server.apply_budget = Some(7);
    let refused = inserts(&server, "a", 0, &ids(&["a-1"]), 0, "x");
    assert!(matches!(
        server.receive(&refused).unwrap(),
        Reply::Error { kind: ErrorKind::RevisionExpired, .. }
    ));
    server.apply_budget = Some(8);
    ack_with(&mut server, |s| inserts(s, "a", 0, &ids(&["a-2"]), 0, "x"));
    let keyed = |server: &Server, id: &str| Message {
        author: "a".to_string(),
        base: 1,
        base_head: server.heads[1].clone(),
        doc: NOTE.to_string(),
        ops: vec![BatchOp {
            id: id.to_string(),
            op: vec![meta_insert.clone()],
            prov: None,
            time: 0,
            sig_valid: true,
        }],
    };
    server.apply_budget = Some(1);
    let refused = keyed(&server, "a-3");
    assert!(matches!(
        server.receive(&refused).unwrap(),
        Reply::Error { kind: ErrorKind::RevisionExpired, .. }
    ));
    server.apply_budget = Some(2);
    ack_with(&mut server, |s| keyed(s, "a-4"));
    verify_log(NOTE, KEY, &[], &initial, &server.log).unwrap();
}

/// A run can hold a whole batch of 1,024 ops, from its first op to the
/// signed head its author's ack carries. One entry more is past the batch.
#[test]
fn a_run_holds_at_most_its_batch() {
    let key = replica_key("a");
    let record = vec![KeyRange { key: KEY.to_string(), from_revision: 0 }];
    let records = (record.as_slice(), record.as_slice());
    let none = BTreeSet::new();
    let mut long = Server::new(NOTE, KEY, one_paragraph("p", "")).unwrap();
    let batch_ids: Vec<String> = (1..=MAX_BATCH_OPS).map(|k| format!("a-{k}")).collect();
    let batch = inserts(&long, "a", 0, &batch_ids, 0, "X");
    acked(&mut long, &batch);
    let next = inserts(&long, "b", MAX_BATCH_OPS as u64, &ids(&["b-1"]), 0, "b");
    acked(&mut long, &next);
    let mut other = Server::new(NOTE, KEY, one_paragraph("p", "")).unwrap();
    let y = inserts(&other, "a", 0, &ids(&["a-1"]), 0, "Y");
    acked(&mut other, &y);
    let side_y = other.evidence(1, 1, &key);
    let whole = long.evidence(1, MAX_BATCH_OPS as u64, &key);
    assert_eq!(check_author_fork(NOTE, records, &none, &whole, &side_y), Ok(()));
    let past = long.evidence(1, MAX_BATCH_OPS as u64 + 1, &key);
    assert_eq!(check_author_fork(NOTE, records, &none, &past, &side_y), Err("not-accepted"));
}

/// A transformed op in the log is not held to the wire's component cap: a
/// delete transformed past 5,000 concurrent one-unit inserts has 5,001
/// components, under the 256 KiB op cap. Its evidence still reads and
/// proves.
#[test]
fn evidence_reads_a_transformed_op_past_the_component_cap() {
    let key = replica_key("a");
    let initial = one_paragraph("p", &"a".repeat(5_001));
    let mut server = Server::new(NOTE, KEY, initial.clone()).unwrap();
    server.check_tp1 = false;
    server.budget = None;
    server.apply_budget = None;
    let spread: Vec<BatchOp> = (0..5_000u64)
        .map(|k| BatchOp {
            id: format!("b-{k}"),
            op: vec![ti(&[0], 2 * k + 1, "x")],
            prov: None,
            time: 0,
            sig_valid: true,
        })
        .collect();
    for chunk in spread.chunks(MAX_BATCH_OPS) {
        let base = server.head();
        let message = Message {
            author: "b".to_string(),
            base,
            base_head: server.heads[base as usize].clone(),
            doc: NOTE.to_string(),
            ops: chunk.to_vec(),
        };
        acked(&mut server, &message);
    }
    let delete = |server: &Server, n: u64| Message {
        author: "a".to_string(),
        base: 0,
        base_head: server.heads[0].clone(),
        doc: NOTE.to_string(),
        ops: vec![BatchOp {
            id: "a-1".to_string(),
            op: vec![td(&[0], 0, n)],
            prov: None,
            time: 0,
            sig_valid: true,
        }],
    };
    let x = delete(&server, 5_001);
    acked(&mut server, &x);
    let logged = &server.log.last().unwrap().op;
    assert!(logged.len() > MAX_COMPONENTS, "{} components", logged.len());
    assert!(op_bytes(logged) <= MAX_OP_BYTES);
    let side_x = server.evidence(5_001, 5_001, &key);
    let mut other = Server::new(NOTE, KEY, initial).unwrap();
    let y = delete(&other, 5_000);
    acked(&mut other, &y);
    let proof = AuthorForkProof {
        a: SharedSide { chain: Vec::new(), side: side_x },
        b: SharedSide { chain: Vec::new(), side: other.evidence(1, 1, &key) },
    };
    let read = read_author_fork(&author_fork_json(&proof).to_string()).unwrap();
    assert_eq!(verify_author_fork(NOTE, KEY, &BTreeSet::new(), &read), Ok(()));
}

/// The log vectors: a scenario's log, maybe with one entry's signing key
/// changed, checked against the key record from the genesis key and the
/// rotations (docs/ot.md, "Verifying a log").
#[test]
fn log_vectors_check_each_entry_key() {
    let root = read_file("log-vectors.json");
    assert_eq!(keys(&root), ["cases", "description", "v"]);
    for case in root.field("cases").list() {
        assert_eq!(keys(case), ["name", "result", "scenario", "tamper"]);
        let name = case.field("name").str();
        let vector = load(case.field("scenario").str());
        let outcome = outcome(&vector);
        let mut log = outcome.log.clone();
        let mut rotations = outcome.rotations.clone();
        if let Json::Object(_) = case.field("tamper") {
            let tamper = case.field("tamper");
            match keys(tamper).as_slice() {
                ["revision", "server_key"] => {
                    let entry = &mut log[tamper.field("revision").uint() as usize - 1];
                    entry.server_key = tamper.field("server_key").str().to_string();
                }
                ["rotation_revision"] => rotations[0].revision = tamper.field("rotation_revision").uint(),
                other => panic!("{name}: tamper {other:?}"),
            }
        }
        let want = match case.field("result") {
            Json::Null => Ok(()),
            kind => Err(ErrorKind::parse(kind.str()).unwrap_or_else(|| panic!("{name}: kind"))),
        };
        assert_eq!(verify_log_keys(&vector.doc, &vector.server_key, &rotations, &log), want, "{name}");
        let whole = verify_log(&vector.doc, &vector.server_key, &rotations, &vector.initial, &log);
        assert_eq!(whole.is_ok(), want.is_ok(), "{name}: the whole verification");
    }
}

/// Each error kind has a vector: in error-vectors/, limit-vectors.json,
/// server-key-vectors.json, wire-vectors.json, or a scenario's replies.
#[test]
fn every_error_kind_has_a_vector() {
    let mut seen: BTreeSet<String> = BTreeSet::new();
    for name in ERROR_CASES {
        seen.insert(read("error-vectors", name).field("error").str().to_string());
    }
    for (file, field) in [
        ("limit-vectors.json", "error"),
        ("wire-vectors.json", "error"),
        ("server-key-vectors.json", "result"),
    ] {
        for case in read_file(file).field("cases").list() {
            if let Json::String(kind) = case.field(field) {
                seen.insert(kind.clone());
            }
        }
    }
    for name in CASES {
        for reply in &outcome(&load(name)).replies {
            if let Reply::Error { kind, .. } = reply {
                seen.insert(kind.as_str().to_string());
            }
        }
    }
    for kind in ERROR_KINDS {
        assert!(seen.contains(kind.as_str()), "no vector for {}", kind.as_str());
    }
}

// The canonical-bytes vectors: lib/ot/tests/canonical-vectors.json.

fn prefix_of(kind: &str) -> &'static str {
    match kind {
        "genesis" => GENESIS_PREFIX,
        "op" => OP_PREFIX,
        "entry" => ENTRY_PREFIX,
        "head" => HEAD_PREFIX,
        "message" => MESSAGE_PREFIX,
        "rotate" => ROTATE_PREFIX,
        other => panic!("unknown kind {other}"),
    }
}

#[test]
fn canonical_bytes_and_digests_match() {
    let root = read_file("canonical-vectors.json");
    assert_eq!(keys(&root), ["cases", "description", "v"]);
    let mut kinds = BTreeSet::new();
    for case in root.field("cases").list() {
        assert_eq!(keys(case), ["bytes", "kind", "name", "sha256", "value"]);
        let name = case.field("name").str();
        let kind = case.field("kind").str();
        kinds.insert(kind.to_string());
        let bytes = canonical_bytes(prefix_of(kind), case.field("value"));
        assert_eq!(String::from_utf8(bytes).unwrap(), case.field("bytes").str(), "{name}: bytes");
        assert_eq!(
            digest(prefix_of(kind), case.field("value")),
            case.field("sha256").str(),
            "{name}: sha256"
        );
    }
    assert_eq!(kinds.len(), 6, "every kind of canonical bytes has a vector");
}

/// The reference builds the genesis, head and rotation values exactly as
/// the canonical vectors spell them, and reads the op and entry values.
#[test]
fn the_reference_builds_canonical_values_like_the_vectors() {
    let root = read_file("canonical-vectors.json");
    for case in root.field("cases").list() {
        let value = case.field("value");
        match case.field("kind").str() {
            "genesis" => {
                let tree = read_tree(value.field("tree")).unwrap();
                assert_eq!(
                    genesis_head(value.field("doc").str(), value.field("server_key").str(), &tree),
                    case.field("sha256").str()
                );
            }
            "head" => assert_eq!(
                head_json(
                    value.field("doc").str(),
                    value.field("revision").uint(),
                    value.field("head").str(),
                    value.field("server_key").str()
                ),
                *value
            ),
            "rotate" => {
                let r = Rotation {
                    doc: value.field("doc").str().to_string(),
                    revision: value.field("revision").uint(),
                    new_key: value.field("new_key").str().to_string(),
                    server_key: KEY.to_string(),
                    sig_valid: true,
                };
                assert_eq!(rotation_json(&r), *value);
            }
            // An op body goes through the reader, `prov` included, and
            // reads back as itself.
            "op" => {
                let body = read_body(value).unwrap();
                assert_eq!(body_json(&body), *value);
            }
            "entry" => {
                parse_op(value.field("op")).unwrap();
                let body = read_body(value.field("body")).unwrap();
                assert_eq!(body_json(&body), *value.field("body"));
            }
            _ => {}
        }
    }
}

/// Every scenario's heads chain from its genesis, and each entry's hash is
/// the digest of its canonical bytes.
#[test]
fn every_log_is_a_hash_chain() {
    for name in CASES {
        let vector = load(name);
        let outcome = outcome(&vector);
        assert_eq!(
            outcome.heads[0],
            genesis_head(&vector.doc, &vector.server_key, &vector.initial),
            "{name}"
        );
        for entry in &outcome.log {
            assert_eq!(entry.prev, outcome.heads[entry.revision as usize - 1], "{name}");
            let value = object(vec![
                ("body", body_json(&entry.body)),
                ("op", op_json(&entry.op)),
                ("prev", string(&entry.prev)),
                ("revision", number(entry.revision)),
            ]);
            assert_eq!(entry.hash, digest(ENTRY_PREFIX, &value), "{name}");
        }
    }
}

// The tree model.

fn units(text: &str) -> usize {
    text.chars().count()
}

#[test]
fn text_offsets_count_scalar_values() {
    // U+1F44D U+1F3FD: two scalars, four UTF-16 code units, eight bytes.
    assert_eq!(units("👍🏽"), 2);
    // e and U+0301 COMBINING ACUTE ACCENT: two scalars.
    assert_eq!(units("e\u{301}"), 2);
    // Five scalars joined by U+200D.
    assert_eq!(units("👩‍👩‍👧"), 5);
    // A text delete of the second unit of `👍🏽` leaves `👍`.
    let after = apply(&one_paragraph("p", "👍🏽"), &[td(&[0], 1, 1)]).unwrap();
    assert_eq!(after.body[0].text(), "👍");
    // The atom placeholder is one unit like any other.
    assert_eq!(units("a\u{fffc}b"), 3);
    assert_eq!(ATOM, '\u{fffc}');
}

/// The runs of a block's marks, as `(from, to, type)`.
fn run_list(block: &Block) -> Vec<(usize, usize, String)> {
    runs(&block.units).iter().map(|r| (r.from, r.to, r.mark.kind.clone())).collect()
}

/// Marks are properties of units. A text insert carries the marks of the
/// units it inserts, so typing at a run's edge joins it only if the
/// inserter says so; a delete removes marked units with their marks; a
/// format changes the marks of existing units and moves no text. The
/// snapshot writes the maximal runs.
#[test]
fn marks_are_properties_of_units() {
    let bold = mark("bold");
    let block = marked(paragraph("p", "Hello world."), &bold, 6, 11);
    let tree = Tree { meta: BTreeMap::new(), body: vec![block] };
    assert_eq!(run_list(&tree.body[0]), [(6, 11, "bold".to_string())]);
    let after =
        apply(&tree, &[ti(&[0], 6, "big "), ti_marked(&[0], 15, "!", std::slice::from_ref(&bold))]).unwrap();
    assert_eq!(run_list(&after.body[0]), [(10, 16, "bold".to_string())], "the inserter chose the marks");
    let after = apply(&tree, &[td(&[0], 4, 5)]).unwrap();
    assert_eq!(run_list(&after.body[0]), [(4, 6, "bold".to_string())]);
    let after = apply(&tree, &[td(&[0], 6, 5)]).unwrap();
    assert!(run_list(&after.body[0]).is_empty(), "a run whose units are gone is gone");
    let after =
        apply(&tree, &[format(&[0], 0, 8, &bold, true), format(&[0], 9, 3, &mark("italic"), true)]).unwrap();
    assert_eq!(
        run_list(&after.body[0]),
        [(0, 11, "bold".to_string()), (9, 12, "italic".to_string())],
        "adjacent runs of one mark merge"
    );
    let after = apply(&tree, &[format(&[0], 8, 1, &bold, false)]).unwrap();
    assert_eq!(run_list(&after.body[0]), [(6, 8, "bold".to_string()), (9, 11, "bold".to_string())]);
    // The snapshot reads back as itself, and a snapshot with touching runs
    // of one mark is not in normal form.
    assert_eq!(read_tree(&tree_json(&after)).unwrap(), after);
    let mut touching = block_json(&after.body[0]);
    if let Json::Object(members) = &mut touching {
        let run = |from: u64, to: u64| {
            object(vec![
                ("from", number(from)),
                ("props", object(vec![])),
                ("to", number(to)),
                ("type", string("bold")),
            ])
        };
        members.retain(|(k, _)| k != "marks");
        members.push(("marks".to_string(), Json::List(vec![run(6, 8), run(8, 11)])));
    }
    assert_eq!(read_block(&touching, true).unwrap_err().kind, ErrorKind::NotNormalized);
}

/// The Markdown projection, on the block types and marks it knows.
#[test]
fn the_markdown_projection_is_deterministic() {
    let mut heading = paragraph("h", "Title");
    heading.kind = "heading".to_string();
    heading.props.insert("level".to_string(), number(2));
    let para = marked(paragraph("p", "Hello big world."), &mark("bold"), 6, 15);
    let para = marked(para, &mark_with("comment", "id", "c1"), 10, 15);
    let mention = marked(paragraph("m", "Hi \u{fffc}!"), &mark_with("mention", "user", "pat"), 3, 4);
    let mut list = paragraph("l", "one");
    list.kind = "bullet".to_string();
    let mut nested = paragraph("l2", "two");
    nested.kind = "bullet".to_string();
    list.children = vec![nested];
    let mut code = paragraph("c", "a < b");
    code.kind = "code".to_string();
    code.props.insert("lang".to_string(), string("lsc"));
    let mut view = paragraph("v", "");
    view.kind = "database-view".to_string();
    view.props.insert("source".to_string(), string("tasks"));
    let tree = Tree {
        meta: BTreeMap::from([
            ("title".to_string(), string("Note")),
            ("tags".to_string(), Json::List(vec![string("a")])),
        ]),
        body: vec![heading, para, mention, list, code, view],
    };
    let want = "---\ntags: [\"a\"]\ntitle: \"Note\"\n---\n\n## Title\n\nHello **big <comment id=\"c1\">world</comment>**.\n\nHi <mention user=\"pat\"/>!\n\n- one\n\n  - two\n\n```lsc\na < b\n```\n\n<database-view source=\"tasks\"></database-view>\n";
    assert_eq!(markdown(&tree), want);
    // Crossing marks close and reopen: bold [0, 5) and italic [3, 8) over
    // `abcdefgh`.
    let crossing = marked(marked(paragraph("x", "abcdefgh"), &mark("bold"), 0, 5), &mark("italic"), 3, 8);
    let tree = Tree { meta: BTreeMap::new(), body: vec![crossing] };
    assert_eq!(markdown(&tree), "**abc*de****fgh*\n");
}

/// A code span's text is written as it is, in a fence that no backtick run
/// inside closes, padded where a reader would take a space off (docs/ot.md,
/// The Markdown projection, item 3.1 to 3.3). Each text is the whole of a
/// paragraph's code run between `a ` and ` b`.
#[test]
fn a_code_span_is_written_as_it_reads() {
    let cases = [
        ("<id>", "a `<id>` b"),
        ("a[0]", "a `a[0]` b"),
        ("\\", "a `\\` b"),
        ("`x", "a `` `x `` b"),
        ("x``y", "a ```x``y``` b"),
        (" a ", "a `  a  ` b"),
        (" ", "a ` ` b"),
        ("x*_~#", "a `x*_~#` b"),
    ];
    for (inner, want) in cases {
        let text = format!("a {inner} b");
        let n = inner.chars().count();
        let para = marked(paragraph("p", &text), &mark("code"), 2, 2 + n);
        let tree = Tree { meta: BTreeMap::new(), body: vec![para] };
        assert_eq!(markdown(&tree), format!("{want}\n"), "the code span over {inner:?}");
    }
    // Bold over part of a code span: the bold delimiters go inside the
    // span's text as written, and the span's fence wraps them.
    let para = marked(marked(paragraph("p", "x<y>z"), &mark("code"), 0, 5), &mark("bold"), 1, 4);
    let tree = Tree { meta: BTreeMap::new(), body: vec![para] };
    assert_eq!(markdown(&tree), "`x**<y>**z`\n");
}

// The transform, case by case (docs/ot.md, Transform).

fn two_blocks() -> Tree {
    Tree { meta: BTreeMap::new(), body: vec![paragraph("a", "A"), paragraph("b", "B")] }
}

/// Both orders of a pair of ops converge, and the earlier op's transform is
/// what `want_left` says.
fn converge(tree: &Tree, first: &Op, second: &Op) -> Tree {
    check_tp1(tree, first, second).unwrap();
    apply(&apply(tree, first).unwrap(), &transform(second, first, Side::Right)).unwrap()
}

#[test]
fn a_move_cycle_makes_the_later_move_a_no_op() {
    let tree = two_blocks();
    let a_into_b = vec![mv(&[0], &[0, 0])];
    let b_into_a = vec![mv(&[1], &[0, 0])];
    assert_eq!(transform(&b_into_a, &a_into_b, Side::Right), Vec::<Component>::new());
    assert_eq!(transform(&a_into_b, &b_into_a, Side::Left), vec![mv(&[0, 0], &[1]), mv(&[0], &[0, 0])]);
    let result = converge(&tree, &a_into_b, &b_into_a);
    assert_eq!(result.body.len(), 1);
    assert_eq!(result.body[0].id(), "b");
    assert_eq!(result.body[0].children[0].id(), "a");
    let result = converge(&tree, &b_into_a, &a_into_b);
    assert_eq!(result.body[0].id(), "a");
    assert_eq!(result.body[0].children[0].id(), "b");
}

#[test]
fn two_moves_of_one_block_keep_the_later() {
    let mut tree = two_blocks();
    tree.body.push(paragraph("c", "C"));
    let to_front = vec![mv(&[2], &[0])];
    let to_middle = vec![mv(&[2], &[1])];
    let result = converge(&tree, &to_front, &to_middle);
    assert_eq!(result.body.iter().map(Block::id).collect::<Vec<_>>(), ["a", "c", "b"]);
    let result = converge(&tree, &to_middle, &to_front);
    assert_eq!(result.body.iter().map(Block::id).collect::<Vec<_>>(), ["c", "a", "b"]);
}

#[test]
fn a_delete_wins_over_a_move_out_of_or_into_its_subtree() {
    let mut section = paragraph("s", "");
    section.children = vec![paragraph("c", "child")];
    let tree = Tree { meta: BTreeMap::new(), body: vec![section, paragraph("p", "P")] };
    // Out: the child is moved to the body while the section is deleted.
    let out = vec![mv(&[0, 0], &[1])];
    let delete = vec![delete_block(&[0])];
    assert_eq!(transform(&delete, &out, Side::Left), vec![delete_block(&[1]), delete_block(&[0])]);
    assert_eq!(transform(&out, &delete, Side::Right), Vec::<Component>::new());
    for (first, second) in [(&out, &delete), (&delete, &out)] {
        let result = converge(&tree, first, second);
        assert_eq!(result.body.iter().map(Block::id).collect::<Vec<_>>(), ["p"]);
    }
    // Into: the paragraph is moved into the section while the section is
    // deleted: it dies with it.
    let into = vec![mv(&[1], &[0, 0, 0])];
    assert_eq!(transform(&into, &delete, Side::Right), vec![delete_block(&[0])]);
    for (first, second) in [(&into, &delete), (&delete, &into)] {
        let result = converge(&tree, first, second);
        assert!(result.body.is_empty());
    }
}

#[test]
fn an_edit_inside_a_moved_block_follows_it() {
    let tree = two_blocks();
    let move_b = vec![mv(&[1], &[0])];
    let edit = vec![ti(&[1], 1, "!")];
    assert_eq!(transform(&edit, &move_b, Side::Right), vec![ti(&[0], 1, "!")]);
    let result = converge(&tree, &move_b, &edit);
    assert_eq!(result.body[0].text(), "B!");
}

#[test]
fn concurrent_inserts_at_one_place_follow_the_side() {
    let tree = one_paragraph("p", "ac");
    let x = vec![ti(&[0], 1, "x")];
    let y = vec![ti(&[0], 1, "y")];
    let text = |t: &Tree| t.body[0].text();
    assert_eq!(text(&apply(&apply(&tree, &x).unwrap(), &transform(&y, &x, Side::Right)).unwrap()), "axyc");
    assert_eq!(text(&apply(&apply(&tree, &x).unwrap(), &transform(&y, &x, Side::Left)).unwrap()), "ayxc");
    let slot_a = vec![insert_block(&[1], paragraph("q", "Q"))];
    let slot_b = vec![insert_block(&[1], paragraph("r", "R"))];
    let result = converge(&tree, &slot_a, &slot_b);
    assert_eq!(result.body.iter().map(Block::id).collect::<Vec<_>>(), ["p", "q", "r"]);
}

#[test]
fn a_delete_splits_around_a_concurrent_insert() {
    let delete = td(&[0], 1, 4);
    let insert = ti(&[0], 3, "X");
    assert_eq!(transform_component(&delete, &insert, Side::Left), vec![td(&[0], 1, 2), td(&[0], 2, 2)]);
    assert_eq!(transform_component(&insert, &delete, Side::Right), vec![ti(&[0], 1, "X")]);
    // A format splits the same way, and the inserted units keep their own
    // marks: the range's second piece starts after the insert.
    let bold = mark("bold");
    let f = format(&[0], 1, 4, &bold, true);
    assert_eq!(
        transform_component(&f, &insert, Side::Left),
        vec![format(&[0], 1, 2, &bold, true), format(&[0], 4, 2, &bold, true)]
    );
    assert_eq!(transform_component(&insert, &f, Side::Right), vec![insert.clone()]);
}

/// One mark set and unset over overlapping units: the later op stands on
/// the overlap; the earlier keeps the rest of its range.
#[test]
fn a_format_and_an_unformat_of_one_mark_keep_the_later() {
    let bold = mark("bold");
    let tree = Tree { meta: BTreeMap::new(), body: vec![marked(paragraph("p", "abcdefgh"), &bold, 2, 6)] };
    let set = vec![format(&[0], 0, 5, &bold, true)];
    let unset = vec![format(&[0], 3, 5, &bold, false)];
    assert_eq!(transform(&set, &unset, Side::Left), vec![format(&[0], 0, 3, &bold, true)]);
    assert_eq!(transform(&set, &unset, Side::Right), set);
    assert_eq!(transform(&unset, &set, Side::Left), vec![format(&[0], 5, 3, &bold, false)]);
    let result = converge(&tree, &set, &unset);
    assert_eq!(run_list(&result.body[0]), [(0, 3, "bold".to_string())]);
    let result = converge(&tree, &unset, &set);
    assert_eq!(run_list(&result.body[0]), [(0, 5, "bold".to_string())]);
    // Two sets, or two unsets, never conflict.
    let other = vec![format(&[0], 1, 3, &bold, true)];
    assert_eq!(transform(&set, &other, Side::Left), set);
}

#[test]
fn key_ops_on_one_key_keep_the_later_value_and_a_delete_wins() {
    let mut tree = one_paragraph("p", "");
    tree.body[0].props.insert("color".to_string(), string("red"));
    let replace = |value: &str| Component::Replace {
        at: Addr { block: vec![0], tail: Tail::Prop("color".to_string()) },
        value: string(value),
    };
    let result = converge(&tree, &vec![replace("blue")], &vec![replace("green")]);
    assert_eq!(result.body[0].props["color"], string("green"));
    let delete = Component::Delete { at: Addr { block: vec![0], tail: Tail::Prop("color".to_string()) } };
    for (first, second) in
        [(vec![delete.clone()], vec![replace("blue")]), (vec![replace("blue")], vec![delete.clone()])]
    {
        let result = converge(&tree, &first, &second);
        assert!(!result.body[0].props.contains_key("color"));
    }
}

/// A small generator, so the property check below needs no dependency.
struct Random {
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

    /// Up to `max` distinct marks, in key order.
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

    /// One component that applies to `tree`.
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
                    return mv(&path, &slot);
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
                    return format(&path, at, count, &mark, self.below(2) == 0);
                }
                _ => {}
            }
        }
    }

    /// An op of one to three components, each valid after the ones before.
    fn op(&mut self, tree: &Tree) -> Op {
        let mut working = tree.clone();
        let mut op = Vec::new();
        for _ in 0..1 + self.below(3) {
            let component = self.component(&working);
            working = apply(&working, std::slice::from_ref(&component))
                .unwrap_or_else(|e| panic!("{e}: {}", op_json(std::slice::from_ref(&component))));
            op.push(component);
        }
        op
    }
}

/// The length of an op's JCS text, written out.
fn transformed_len(op: &Op) -> usize {
    canonical_bytes("", &op_json(op)).len()
}

fn block_paths(tree: &Tree) -> Vec<Vec<u64>> {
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

fn block_at<'a>(tree: &'a Tree, path: &[u64]) -> &'a Block {
    let mut block = &tree.body[path[0] as usize];
    for index in &path[1..] {
        block = &block.children[*index as usize];
    }
    block
}

fn list_len(tree: &Tree, list: &[u64]) -> u64 {
    if list.is_empty() { tree.body.len() as u64 } else { block_at(tree, list).children.len() as u64 }
}

/// Random ops on random small trees, with a fixed seed: TP1 holds both ways
/// round, every transformed op is in normal form, and every transformed op
/// applies.
#[test]
fn tp1_holds_on_random_op_pairs() {
    let mut random = Random { state: 0x9e3779b97f4a7c15, fresh: 0 };
    let mut moves = 0;
    for _ in 0..5000 {
        let tree = random.tree();
        let a = random.op(&tree);
        let b = random.op(&tree);
        moves += a.iter().chain(&b).filter(|c| matches!(c, Component::Move { .. })).count();
        for op in [&a, &b] {
            assert_eq!(parse_op(&op_json(op)).unwrap(), *op, "normal form: {}", op_json(op));
        }
        check_tp1(&tree, &a, &b).unwrap();
        check_tp1(&tree, &b, &a).unwrap();
        for (x, y, side) in [(&a, &b, Side::Left), (&b, &a, Side::Right)] {
            let transformed = transform(x, y, side);
            assert_eq!(
                parse_logged_op(&op_json(&transformed)).unwrap(),
                transformed,
                "normal form after transform"
            );
            assert_eq!(
                op_bytes(&transformed),
                transformed_len(&transformed),
                "the summed size is the JCS size"
            );
        }
        assert_eq!(op_bytes(&a), transformed_len(&a));
    }
    assert!(moves > 500, "{moves} moves");
}

/// A longer attack on the transform, for a spec round rather than every
/// run: 40,000 pairs of ops of up to five components on trees of up to five
/// blocks nested up to four deep, another seed. Run with
/// `cargo test --test ot_vectors -- --ignored tp1_attack`.
#[test]
#[ignore]
fn tp1_attack_on_more_random_op_pairs() {
    let mut random = Random { state: 0x2545f4914f6cdd1d, fresh: 0 };
    for _ in 0..40_000 {
        let mut tree = random.tree();
        for _ in 0..random.below(3) {
            let more = random.block(1);
            tree.body.push(more);
        }
        let mut a = random.op(&tree);
        let mut b = random.op(&tree);
        let mut working = apply(&tree, &a).unwrap();
        for _ in 0..random.below(3) {
            let c = random.component(&working);
            working = apply(&working, std::slice::from_ref(&c)).unwrap();
            a.push(c);
        }
        let mut working = apply(&tree, &b).unwrap();
        for _ in 0..random.below(3) {
            let c = random.component(&working);
            working = apply(&working, std::slice::from_ref(&c)).unwrap();
            b.push(c);
        }
        check_tp1(&tree, &a, &b).unwrap();
        check_tp1(&tree, &b, &a).unwrap();
        for (x, y, side) in [(&a, &b, Side::Left), (&b, &a, Side::Right)] {
            let transformed = transform(x, y, side);
            assert_eq!(
                parse_logged_op(&op_json(&transformed)).unwrap(),
                transformed,
                "normal form after transform"
            );
            assert!(
                transformed.len() <= x.len() * 2 + y.len(),
                "a transform grows by at most a split per component and one inverse per move"
            );
        }
    }
}

// The generator: rewrites the vectors that the reference computes. Run with
// `cargo test --test ot_vectors -- --ignored write_vectors`.

fn write(path: PathBuf, text: &str) {
    std::fs::write(&path, text).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
}

fn write_scenarios() {
    for name in CASES {
        let vector = from_json(name, &read("vectors", name));
        let outcome = outcome(&vector);
        let expected = outcome_json(&outcome);
        let steps: Vec<Json> = vector
            .steps_json
            .iter()
            .map(|step| match step.get("submit") {
                Some(message) => {
                    let text = substitute_tokens(&message.to_string(), &outcome.heads);
                    object(vec![("submit", json::parse(&text).unwrap())])
                }
                None => step.clone(),
            })
            .collect();
        write(
            tests_directory().join("vectors").join(format!("{name}.json")),
            &render_vector(&vector, &expected, &steps),
        );
    }
}

fn canonical_case(name: &str, kind: &str, value: Json) -> Json {
    let bytes = canonical_bytes(prefix_of(kind), &value);
    object(vec![
        ("bytes", Json::String(String::from_utf8(bytes).unwrap())),
        ("kind", string(kind)),
        ("name", string(name)),
        ("sha256", string(&digest(prefix_of(kind), &value))),
        ("value", value),
    ])
}

fn write_canonical_vectors() {
    let ones = "1".repeat(64);
    let threes = "3".repeat(64);
    let fours = "4".repeat(64);
    let escapes = marked(paragraph("p_1", "a\"b\\c\u{8}d\te😀\n"), &mark("bold"), 0, 3);
    let genesis = object(vec![
        ("doc", string(NOTE)),
        ("server_key", string(KEY)),
        (
            "tree",
            tree_json(&Tree {
                meta: BTreeMap::from([("title".to_string(), string("Ünïcode"))]),
                body: vec![escapes],
            }),
        ),
    ]);
    let body = |after: Json, id: &str, batch_size: u64, base: u64, op: Op, time: u64| {
        object(vec![
            ("after", after),
            ("author", string("a")),
            ("base", number(base)),
            ("base_head", string(&ones)),
            ("batch_size", number(batch_size)),
            ("doc", string(NOTE)),
            ("id", string(id)),
            ("op", op_json(&op)),
            ("time", number(time)),
        ])
    };
    let op_body = body(string(&threes), "a-2", 2, 0, vec![ti(&[0], 3, "é\u{fffc}")], 2000);
    // A body with `prov` (Messages, item 2.10), and the same body with one
    // member of its `prov` changed: the signed bytes and their digest
    // differ, so a signature over one is no signature over the other.
    let with_prov = |fork_revision: u64| {
        let prov = object(vec![
            ("fork", string("note-f")),
            ("fork_entry_hash", string(&"a".repeat(64))),
            ("fork_head", string(&"b".repeat(64))),
            ("fork_revision", number(fork_revision)),
            ("merge", string("mrg_01")),
        ]);
        let Json::Object(mut members) = body(Json::Null, "a-1", 1, 0, vec![ti(&[0], 0, "x")], 3000) else {
            unreachable!("a body is an object")
        };
        members.push(("prov".to_string(), prov));
        Json::Object(members)
    };
    // Two marks whose identities order one way bytewise over UTF-8 and the
    // other way by UTF-16 code units: U+E000 (EE 80 80; code unit E000)
    // before U+1F600 (F0 9F 98 80; code units D83D DE00).
    let ordered = body(
        Json::Null,
        "a-1",
        1,
        0,
        vec![ti_marked(
            &[0],
            0,
            "x",
            &[mark_with("comment", "id", "\u{e000}"), mark_with("comment", "id", "😀")],
        )],
        1000,
    );
    let entry = object(vec![
        ("body", body(Json::Null, "a-1", 1, 0, vec![ti(&[0], 3, "é\u{fffc}")], 1000)),
        ("op", op_json(&[ti(&[0], 4, "é\u{fffc}")])),
        ("prev", string(&ones)),
        ("revision", number(1)),
    ]);
    let head = head_json(NOTE, 3, &"2".repeat(64), KEY);
    let inserted = marked(paragraph("blk_01", "new"), &mark_with("comment", "id", "c1"), 0, 3);
    let message = object(vec![(
        "ops",
        Json::List(vec![
            body(Json::Null, "a-2", 2, 1, vec![insert_block(&[1], inserted)], 2000),
            body(string(&fours), "a-3", 2, 1, vec![delete_block(&[0]), mv(&[0], &[0, 0])], 3000),
        ]),
    )]);
    let rotate =
        object(vec![("doc", string(NOTE)), ("new_key", string(&"6f".repeat(32))), ("revision", number(5))]);
    let cases = vec![
        canonical_case("genesis-escapes", "genesis", genesis),
        canonical_case("op-body", "op", op_body),
        canonical_case("op-body-marks-utf8-order", "op", ordered),
        canonical_case("op-body-prov", "op", with_prov(1)),
        canonical_case("op-body-prov-changed", "op", with_prov(2)),
        canonical_case("entry", "entry", entry),
        canonical_case("head", "head", head),
        canonical_case("message-batch", "message", message),
        canonical_case("rotation", "rotate", rotate),
    ];
    let description = "The exact bytes that are hashed or signed (docs/ot.md, Canonical bytes): a domain prefix, then the RFC 8785 JCS text of the value. bytes is the whole input as a string, prefix and newline included; sha256 is its digest in lowercase hex. The after values here are placeholders of the right form; in a real batch each is the digest of the op body before it. A host signer's signature vectors sign exactly these bytes.";
    let text = format!(
        "{{\n  \"cases\": {},\n  \"description\": {},\n  \"v\": 1\n}}\n",
        lines(&cases, "  "),
        string(description)
    );
    write(tests_directory().join("canonical-vectors.json"), &text);
}

/// The histories the author-fork vectors are cut from (docs/ot.md, Author
/// fork vectors).
struct Histories {
    /// b-1, then a's batch a-1 to a-3 at revisions 2 to 4, then a-4 at 5.
    a: Server,
    /// b-1, c's batch of three, a rotation to 6f at 5, a's other a-1 at 5.
    b: Server,
    /// A, with a rotation to 71 at 2.
    a_prime: Server,
    /// One a-1 each at revision 1.
    x: Server,
    y: Server,
    /// Logs a-1 X, refuses a-1 Y.
    honest: Server,
    /// b-1, c-1, then a's batch at base 1 at revisions 3 to 5.
    c: Server,
    /// b-1, d-1, then a's batch at base 1 at revisions 3 to 5.
    d: Server,
    /// b's op with the id a-1 at revision 1.
    squat: Server,
    /// a-3 alone at revision 1, and a-2 alone at revision 1.
    a3: Server,
    a2: Server,
    /// a's batch of 1,024 ops at base 0, then a-1025 at 1,025.
    long: Server,
    /// The a-1 of the refused Y, as a message.
    y_message: Message,
    /// a rotates 5e to 6f at 5 and logs a-1 at 5; the other never rotates
    /// and logs a-1 at 6.
    rotated: Server,
    late: Server,
}

const KEY_6F: &str = "6f6f6f6f6f6f6f6f6f6f6f6f6f6f6f6f6f6f6f6f6f6f6f6f6f6f6f6f6f6f6f6f";
const KEY_71: &str = "7171717171717171717171717171717171717171717171717171717171717171";
const KEY_77: &str = "7777777777777777777777777777777777777777777777777777777777777777";
const KEY_88: &str = "8888888888888888888888888888888888888888888888888888888888888888";

fn histories(doc: &str) -> Histories {
    let start = || Server::new(doc, KEY, one_paragraph("p", "Hello")).unwrap();
    let b1 = |s: &Server| inserts(s, "b", 0, &ids(&["b-1"]), 5, "!");
    let a_batch = |s: &Server, base: u64| {
        let mut m = inserts(s, "a", base, &ids(&["a-1", "a-2", "a-3"]), 5, " X");
        m.ops[0].time = 2000;
        m.ops[1] = BatchOp {
            id: "a-2".to_string(),
            op: vec![ti(&[0], 7, "!")],
            prov: None,
            time: 2000,
            sig_valid: true,
        };
        m.ops[2] = BatchOp {
            id: "a-3".to_string(),
            op: vec![ti(&[0], 8, "?")],
            prov: None,
            time: 2000,
            sig_valid: true,
        };
        m
    };
    let mut a = start();
    ack_with(&mut a, b1);
    ack_with(&mut a, |s| a_batch(s, 1));
    let mut a4 = inserts(&a, "a", 4, &ids(&["a-4"]), 9, ".");
    a4.ops[0].time = 2000;
    acked(&mut a, &a4);
    let mut b = start();
    ack_with(&mut b, b1);
    ack_with(&mut b, |s| inserts(s, "c", 1, &ids(&["c-1", "c-2", "c-3"]), 0, "c"));
    b.rotate(KEY_6F).unwrap();
    let mut other_a1 = inserts(&b, "a", 4, &ids(&["a-1"]), 8, " Y");
    other_a1.ops[0].time = 2100;
    acked(&mut b, &other_a1);
    let mut a_prime = start();
    ack_with(&mut a_prime, b1);
    a_prime.rotate(KEY_71).unwrap();
    ack_with(&mut a_prime, |s| a_batch(s, 1));
    let mut x = start();
    let x_message = inserts(&x, "a", 0, &ids(&["a-1"]), 0, "X");
    acked(&mut x, &x_message);
    let mut y = start();
    let y_message = inserts(&y, "a", 0, &ids(&["a-1"]), 0, "Y");
    acked(&mut y, &y_message);
    let mut honest = start();
    acked(&mut honest, &x_message);
    assert!(matches!(honest.receive(&y_message).unwrap(), Reply::Error { kind: ErrorKind::OpIdReused, .. }));
    let mut c = start();
    ack_with(&mut c, b1);
    ack_with(&mut c, |s| inserts(s, "c", 1, &ids(&["c-1"]), 0, "c"));
    ack_with(&mut c, |s| a_batch(s, 1));
    let mut d = start();
    ack_with(&mut d, b1);
    ack_with(&mut d, |s| inserts(s, "d", 1, &ids(&["d-1"]), 0, "d"));
    ack_with(&mut d, |s| a_batch(s, 1));
    let mut squat = start();
    ack_with(&mut squat, |s| inserts(s, "b", 0, &ids(&["a-1"]), 0, "Y"));
    let mut a3 = start();
    ack_with(&mut a3, |s| inserts(s, "a", 0, &ids(&["a-3"]), 0, "?"));
    let mut a2 = start();
    ack_with(&mut a2, |s| inserts(s, "a", 0, &ids(&["a-2"]), 0, "!"));
    let mut long = start();
    let long_ids: Vec<String> = (1..=MAX_BATCH_OPS).map(|k| format!("a-{k}")).collect();
    ack_with(&mut long, |s| inserts(s, "a", 0, &long_ids, 0, "x"));
    ack_with(&mut long, |s| inserts(s, "a", MAX_BATCH_OPS as u64, &ids(&["a-1025"]), 0, "z"));
    let mut rotated = start();
    ack_with(&mut rotated, b1);
    ack_with(&mut rotated, |s| inserts(s, "c", 1, &ids(&["c-1", "c-2", "c-3"]), 0, "c"));
    rotated.rotate(KEY_6F).unwrap();
    let mut rotated_a1 = inserts(&rotated, "a", 4, &ids(&["a-1"]), 8, " Y");
    rotated_a1.ops[0].time = 2100;
    acked(&mut rotated, &rotated_a1);
    let mut late = start();
    ack_with(&mut late, b1);
    ack_with(&mut late, |s| inserts(s, "c", 1, &ids(&["c-1", "c-2", "c-3", "c-4"]), 0, "c"));
    let mut late_a1 = inserts(&late, "a", 5, &ids(&["a-1"]), 9, " Z");
    late_a1.ops[0].time = 2200;
    acked(&mut late, &late_a1);
    Histories { a, b, a_prime, x, y, honest, c, d, squat, a3, a2, long, y_message, rotated, late }
}

fn side(server: &Server, from: u64, to: u64, chain: &[Rotation]) -> SharedSide {
    SharedSide { chain: chain.to_vec(), side: server.evidence(from, to, &replica_key("a")) }
}

fn author_fork_case(
    name: &str,
    description: &str,
    forgotten: &[&str],
    a: SharedSide,
    b: SharedSide,
    want: Option<&str>,
) -> Json {
    let proof = AuthorForkProof { a, b };
    let forgotten_set: BTreeSet<String> = forgotten.iter().map(|k| k.to_string()).collect();
    let result = verify_author_fork(NOTE, KEY, &forgotten_set, &proof);
    assert_eq!(result, want.map_or(Ok(()), Err), "{name}");
    let read =
        read_author_fork(&author_fork_json(&proof).to_string()).unwrap_or_else(|e| panic!("{name}: {e}"));
    assert_eq!(author_fork_json(&read), author_fork_json(&proof), "{name}: reads back");
    let record = record_from_chain(NOTE, KEY, &proof.a.chain, &forgotten_set).unwrap_or_default();
    let server_fork =
        is_server_fork(NOTE, &record, &forgotten_set, &proof.a.side.statement, &proof.b.side.statement);
    object(vec![
        ("description", string(description)),
        ("forgotten", Json::List(forgotten.iter().map(|k| string(k)).collect())),
        ("genesis_key", string(KEY)),
        ("name", string(name)),
        ("proof", author_fork_json(&proof)),
        ("result", want.map_or(Json::Null, string)),
        ("server_fork", Json::Bool(server_fork)),
    ])
}

fn write_author_fork_vectors() {
    let h = histories(NOTE);
    let h2 = histories("note-2");
    let chain_b = h.b.rotations.clone();
    let chain_a_prime = h.a_prime.rotations.clone();
    let a_key = replica_key("a");
    let mut cases = vec![author_fork_case(
        "both-bodies-accepted",
        "Two histories from one genesis. History A logs a's a-1 at revision 2, with the signed head of revision 2. History B rotates 5e to 6f at 5 and logs a's other a-1 at 5. The receiver never saw that rotation: side b's chain binds 6f. The statements name different revisions, so they are not a ServerForkProof.",
        &[],
        side(&h.a, 2, 2, &[]),
        side(&h.b, 5, 5, &chain_b),
        None,
    )];
    cases.push(author_fork_case(
        "a-run-to-the-batchs-last-entry",
        "a-1 is the first of a batch of three at revisions 2 to 4. The run holds entries 2 to 4 with the signed head of 4, the head that a's own client holds from its ack.",
        &[],
        side(&h.a, 2, 4, &[]),
        side(&h.b, 5, 5, &chain_b),
        None,
    ));
    cases.push(author_fork_case(
        "both-at-one-revision",
        "Two histories each log one a-1 at revision 1. A proof, and the two statements are also a ServerForkProof: one revision, two heads.",
        &[],
        side(&h.x, 1, 1, &[]),
        side(&h.y, 1, 1, &[]),
        None,
    ));
    cases.push(author_fork_case(
        "split-key-record",
        "History A' rotates 5e to 71 at 2 and logs a-1 at 2; history B rotates 5e to 6f at 5 and logs the other a-1 at 5. Each side carries its own chain, so each verifies. The two rotations by 5e are also a two-rotations RotationForkProof.",
        &[],
        side(&h.a_prime, 2, 2, &chain_a_prime),
        side(&h.b, 5, 5, &chain_b),
        None,
    ));
    cases.push(author_fork_case(
        "rotation-chain-missing",
        "Side b's statement is under 6f, but its chain is empty. The receiver's record for that side is 5e alone, which covers revision 5.",
        &[],
        side(&h.a, 2, 2, &[]),
        side(&h.b, 5, 5, &[]),
        Some("wrong-server-key"),
    ));
    let from_88 = Rotation {
        doc: NOTE.to_string(),
        revision: 5,
        new_key: KEY_6F.to_string(),
        server_key: KEY_88.to_string(),
        sig_valid: true,
    };
    cases.push(author_fork_case(
        "chain-from-another-genesis",
        "Side b's chain starts at 88, not at the receiver's genesis key 5e. It fails at its first rotation.",
        &[],
        side(&h.a, 2, 2, &[]),
        side(&h.b, 5, 5, std::slice::from_ref(&from_88)),
        Some("wrong-server-key"),
    ));
    let refused =
        SignedOp { body: h.y_message.bodies()[0].clone(), replica_key: a_key.clone(), sig_valid: true };
    let mut never_logged = side(&h.honest, 1, 1, &[]);
    never_logged.side.signed = refused.clone();
    never_logged.side.entries = Vec::new();
    cases.push(author_fork_case(
        "one-body-never-logged",
        "An honest server logged a-1 X and refused a-1 Y with op-id-reused. A relay that holds Y has no entry for it: no entries, with the server's real head, is not acceptance.",
        &[],
        side(&h.x, 1, 1, &[]),
        never_logged,
        Some("not-accepted"),
    ));
    let mut borrowed = side(&h.honest, 1, 1, &[]);
    borrowed.side.signed = refused.clone();
    cases.push(author_fork_case(
        "refused-body-with-the-accepted-bodys-evidence",
        "The same refused a-1 Y, with the entry and signed head that the honest server made for a-1 X. The entry holds another body.",
        &[],
        side(&h.x, 1, 1, &[]),
        borrowed,
        Some("not-accepted"),
    ));
    let mut second_replica = side(&h.y, 1, 1, &[]);
    second_replica.side.signed.replica_key = replica_key("a-laptop");
    cases.push(author_fork_case(
        "two-replica-keys",
        "Two replicas of one author each sign an a-1, and two histories each log one. Each replica counts its own ids, so neither equivocated.",
        &[],
        side(&h.x, 1, 1, &[]),
        second_replica,
        Some("different-key"),
    ));
    cases.push(author_fork_case(
        "evidence-under-a-forgotten-key",
        "Both bodies accepted, but the receiver forgot 6f, which signed history B's head at 5.",
        &[KEY_6F],
        side(&h.a, 2, 2, &[]),
        side(&h.b, 5, 5, &chain_b),
        Some("wrong-server-key"),
    ));
    cases.push(author_fork_case(
        "evidence-under-a-forgotten-genesis-key",
        "Both bodies at revision 1 under 5e, which the receiver forgot. With every key forgotten, the statements are unknown-server.",
        &[KEY],
        side(&h.x, 1, 1, &[]),
        side(&h.y, 1, 1, &[]),
        Some("unknown-server"),
    ));
    let mut wrong_key = side(&h.y, 1, 1, &[]);
    wrong_key.side.statement.server_key = KEY_6F.to_string();
    cases.push(author_fork_case(
        "evidence-under-a-wrong-server-key",
        "A statement for revision 1 signed by 6f, with no chain: the receiver's record for that side, 5e alone, gives 5e for revision 1.",
        &[],
        side(&h.x, 1, 1, &[]),
        wrong_key,
        Some("wrong-server-key"),
    ));
    let mut members_key = side(&h.y, 1, 1, &[]);
    members_key.side.statement.server_key = KEY_77.to_string();
    members_key.chain = vec![Rotation {
        doc: NOTE.to_string(),
        revision: 1,
        new_key: KEY_77.to_string(),
        server_key: KEY_77.to_string(),
        sig_valid: true,
    }];
    cases.push(author_fork_case(
        "evidence-under-a-members-key",
        "A member signs a head under its own key 77, and a chain rotation to 77 that 77 signed. The chain fails at its first rotation, which 5e did not sign.",
        &[],
        side(&h.x, 1, 1, &[]),
        members_key,
        Some("wrong-server-key"),
    ));
    let mut bad_statement = side(&h.y, 1, 1, &[]);
    bad_statement.side.statement.sig_valid = false;
    cases.push(author_fork_case(
        "statement-bad-signature",
        "The statement's signature does not verify.",
        &[],
        side(&h.x, 1, 1, &[]),
        bad_statement,
        Some("bad-signature"),
    ));
    let mut other_note_statement = side(&h.y, 1, 1, &[]);
    other_note_statement.side.statement.doc = "note-2".to_string();
    cases.push(author_fork_case(
        "statement-for-another-note",
        "The statement was signed for note-2.",
        &[],
        side(&h.x, 1, 1, &[]),
        other_note_statement,
        Some("not-accepted"),
    ));
    cases.push(author_fork_case(
        "body-for-another-note",
        "Side b's body is for note-2, with note-2's real evidence. The two bodies name different notes.",
        &[],
        side(&h.x, 1, 1, &[]),
        side(&h2.y, 1, 1, &[]),
        Some("different-document"),
    ));
    cases.push(author_fork_case(
        "both-bodies-for-another-note",
        "A real fork of a-1 in note-2, sent to a receiver of note-1.",
        &[],
        side(&h2.x, 1, 1, &[]),
        side(&h2.y, 1, 1, &[]),
        Some("wrong-document"),
    ));
    let mut other_note_evidence = side(&h2.y, 1, 1, &[]);
    other_note_evidence.side.signed = refused.clone();
    cases.push(author_fork_case(
        "evidence-from-another-note",
        "The refused note-1 body a-1 Y, with note-2's entry and signed head for a like body. The entry holds note-2's body, not this one.",
        &[],
        side(&h.x, 1, 1, &[]),
        other_note_evidence,
        Some("not-accepted"),
    ));
    let mut other_author = side(&h.squat, 1, 1, &[]);
    other_author.side.signed = refused.clone();
    cases.push(author_fork_case(
        "evidence-from-another-author",
        "Ids are keyed by author, so b may use the id a-1. a's refused a-1 Y, with the entry that holds b's a-1, is not accepted.",
        &[],
        side(&h.x, 1, 1, &[]),
        other_author,
        Some("not-accepted"),
    ));
    let mut bad_author_sig = side(&h.y, 1, 1, &[]);
    bad_author_sig.side.signed.sig_valid = false;
    cases.push(author_fork_case(
        "author-bad-signature",
        "One body's author signature does not verify.",
        &[],
        side(&h.x, 1, 1, &[]),
        bad_author_sig,
        Some("bad-signature"),
    ));
    cases.push(author_fork_case(
        "different-ids",
        "a-1 and a-2 from one batch in history A.",
        &[],
        side(&h.a, 2, 2, &[]),
        side(&h.a, 3, 3, &[]),
        Some("different-id"),
    ));
    let mut b_side = side(&h.a, 1, 1, &[]);
    b_side.side.signed.replica_key = replica_key("b");
    cases.push(author_fork_case(
        "different-authors",
        "a's a-1 and b's b-1 from history A.",
        &[],
        side(&h.a, 2, 2, &[]),
        b_side,
        Some("different-author"),
    ));
    let (after_b, after_c) = {
        let mut after_b = Server::new(NOTE, KEY, one_paragraph("p", "Hello")).unwrap();
        let mut after_c = Server::new(NOTE, KEY, one_paragraph("p", "Hello")).unwrap();
        // One signed message at base 0, sent to both servers, so that its
        // bodies are one set of bytes in both histories.
        let mut same = inserts(&after_b, "a", 0, &ids(&["a-1"]), 5, " X");
        same.ops[0].time = 2000;
        ack_with(&mut after_b, |s| inserts(s, "b", 0, &ids(&["b-1"]), 5, "!"));
        ack_with(&mut after_c, |s| inserts(s, "c", 0, &ids(&["c-1"]), 5, "?"));
        acked(&mut after_b, &same);
        acked(&mut after_c, &same);
        (after_b, after_c)
    };
    cases.push(author_fork_case(
        "same-bytes-in-two-histories",
        "One body, a-1 X at base 0, logged at revision 2 in two histories, after b-1 in one and c-1 in the other, and transformed past each. Not an author fork: one body is one body, whatever the server did with it. The two statements are a ServerForkProof.",
        &[],
        side(&after_b, 2, 2, &[]),
        side(&after_c, 2, 2, &[]),
        Some("same-bytes"),
    ));
    let mut tampered_op = side(&h.y, 1, 1, &[]);
    tampered_op.side.entries[0].op = vec![ti(&[0], 0, "Z")];
    cases.push(author_fork_case(
        "tampered-entry-op",
        "The entry's op is changed and its hash kept. The hash is not the entry's own.",
        &[],
        side(&h.x, 1, 1, &[]),
        tampered_op,
        Some("entry-hash"),
    ));
    let mut gap = side(&h.a, 2, 4, &[]);
    gap.side.entries.remove(1);
    cases.push(author_fork_case(
        "a-gap-in-the-run",
        "Entries 2 and 4 of a's batch, without 3, with the signed head of 4.",
        &[],
        gap.clone(),
        side(&h.b, 5, 5, &chain_b),
        Some("not-accepted"),
    ));
    let mut spliced = side(&h.c, 3, 3, &[]);
    let d_side = side(&h.d, 3, 4, &[]);
    spliced.side.entries.push(d_side.side.entries[1].clone());
    spliced.side.statement = d_side.side.statement.clone();
    cases.push(author_fork_case(
        "a-run-that-does-not-chain-by-hash",
        "a's batch at base 1 is logged at revisions 3 to 5 in history C (after c-1) and in history D (after d-1), with the same bodies. C's entry 3, then D's entry 4 with D's head at 4. The bodies chain by after, but D's entry 4 names D's head at 3 as prev, not C's.",
        &[],
        spliced,
        side(&h.b, 5, 5, &chain_b),
        Some("not-accepted"),
    ));
    cases.push(author_fork_case(
        "a-run-past-the-batchs-last-entry",
        "a-3, the last op of a's batch at revision 4, then a-4 at 5, the first op of a's next batch, with the signed head of 5. The run is 2 entries, within the batch_size of 3, but a-4's after is null, not the digest of a-3's body. The other side is an a-3 that another history logged.",
        &[],
        side(&h.a, 4, 5, &[]),
        side(&h.a3, 1, 1, &[]),
        Some("not-accepted"),
    ));
    let made_up = {
        let genesis = h.x.heads[0].clone();
        let body1 = Body {
            after: None,
            author: "a".to_string(),
            base: 0,
            base_head: genesis.clone(),
            batch_size: 1,
            doc: NOTE.to_string(),
            id: "a-1".to_string(),
            op: vec![ti(&[0], 0, "X")],
            prov: None,
            time: 0,
        };
        let body2 = Body {
            after: Some(digest(OP_PREFIX, &body_json(&body1))),
            id: "a-2".to_string(),
            ..body1.clone()
        };
        let hash1 = entry_hash(&body1, &body1.op, &genesis, 1);
        let hash2 = entry_hash(&body2, &body2.op, &hash1, 2);
        SharedSide {
            chain: Vec::new(),
            side: ot::reference::Accepted {
                signed: SignedOp { body: body1.clone(), replica_key: a_key.clone(), sig_valid: true },
                entries: vec![
                    LoggedEntry {
                        body: body1.clone(),
                        hash: hash1.clone(),
                        op: body1.op.clone(),
                        prev: genesis,
                        revision: 1,
                    },
                    LoggedEntry {
                        body: body2.clone(),
                        hash: hash2.clone(),
                        op: body2.op.clone(),
                        prev: hash1,
                        revision: 2,
                    },
                ],
                statement: HeadStatement {
                    doc: NOTE.to_string(),
                    revision: 2,
                    head: hash2,
                    server_key: KEY.to_string(),
                    sig_valid: true,
                },
            },
        }
    };
    cases.push(author_fork_case(
        "a-run-longer-than-batch-size",
        "Two entries that a server made up: bodies a-1 and a-2 that chain by after and share every batch field, but each names a batch_size of 1.",
        &[],
        made_up,
        side(&h.y, 1, 1, &[]),
        Some("not-accepted"),
    ));
    cases.push(author_fork_case(
        "a-run-of-2-to-1025-into-the-next-batch",
        "a's batch of 1,024 ops at base 0, revisions 1 to 1,024, then a's next batch's a-1025 at revision 1,025, the first op after it. The run is entries 2 to 1,025, 1,024 entries, at the batch_size of 1,024, but a-1025's after is null, not the digest of a-1024's body, and its own batch_size is 1. The other side is an a-2 that another history logged.",
        &[],
        side(&h.long, 2, 1025, &[]),
        side(&h.a2, 1, 1, &[]),
        Some("not-accepted"),
    ));
    let mut three = Server::new(NOTE, KEY, one_paragraph("p", "Hello")).unwrap();
    ack_with(&mut three, |s| inserts(s, "a", 0, &ids(&["a-1", "a-2", "a-3"]), 0, "x"));
    let mut tampered_after = side(&three, 1, 3, &[]);
    tampered_after.side.entries[1].body.after = None;
    cases.push(author_fork_case(
        "tampered-entry-after",
        "a's batch of three, accepted at revisions 1 to 3. Entry a-2's after is set to null and its hash kept. The hash is not the entry's own.",
        &[],
        tampered_after,
        side(&h.y, 1, 1, &[]),
        Some("entry-hash"),
    ));
    let mut bad_chain_gap = gap;
    bad_chain_gap.chain = vec![from_88];
    cases.push(author_fork_case(
        "a-bad-chain-outranks-a-gap-in-the-run",
        "Side a is a-gap-in-the-run's side a (entries 2 and 4 of a's batch, without 3), with chain-from-another-genesis's side b's chain: a rotation from 88, not the receiver's genesis key 5e. The chain fails at its first rotation before the run's gap is ever checked.",
        &[],
        bad_chain_gap,
        side(&h.b, 5, 5, &chain_b),
        Some("wrong-server-key"),
    ));
    cases.push(author_fork_case(
        "rotation-then-head",
        "History A rotates 5e to 6f at revision 5 and logs a's a-1 at 5, with its own chain. History B never rotates: it logs a's other a-1 at revision 6, still under 5e. The rotation and the head are a rotation-then-head RotationForkProof: 5e signed past its own retirement.",
        &[],
        side(&h.rotated, 5, 5, &h.rotated.rotations),
        side(&h.late, 6, 6, &[]),
        None,
    ));
    let description = "Author ForkProofs with their evidence of acceptance, as one member sends them to another (docs/ot.md, Signing, item 6). The receiver's note is note-1, its genesis key is genesis_key, and it has forgotten the keys in forgotten. result is null for a proof, else the first check that fails. server_fork is whether the two statements alone are a ServerForkProof under the record from side a's chain.";
    let text = format!(
        "{{\n  \"cases\": {},\n  \"description\": {},\n  \"v\": 1\n}}\n",
        lines(&cases, "  "),
        string(description)
    );
    write(tests_directory().join("author-fork-vectors.json"), &text);
}

/// Rewrites every vector file the reference computes: the scenarios'
/// `expected`, the canonical bytes and the author-fork proofs.
#[test]
#[ignore]
fn write_vectors() {
    write_scenarios();
    write_canonical_vectors();
    write_author_fork_vectors();
}
