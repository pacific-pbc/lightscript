//! The CRDT test vectors in lib/crdt/tests/vectors/, checked against the
//! reference LWW map, Fugue and RGA in tests/crdt/. The format is in
//! docs/crdt-vectors.md.
mod crdt;

use crdt::json::{self, Json};
use crdt::reference::{
    Device, ForkProof, ForkResolution, Fugue, Id, MAX_COUNTER, Op, Sequence, Version, cut_of, fork_proof,
    forks_of, id_json, op_hash, parse_id, parse_op, rejected_by_cuts, resolve_fork, version_of,
};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::PathBuf;

/// Every vector file, by name. A file added or removed must change this list.
const CASES: &[&str] = &[
    "map-concurrent-set-delete",
    "map-delete-then-later-set",
    "map-equal-counters",
    "map-sequential-sets",
    "mixed-three-devices",
    "seq-backward-typing",
    "seq-concurrent-deletes",
    "seq-deep-right-origin",
    "seq-delete-concurrent-insert",
    "seq-forward-and-backward",
    "seq-forward-typing",
    "seq-insert-after-tombstone",
    "seq-same-position",
    "seq-sequential-typing",
    "seq-three-replicas",
];

fn vectors_directory() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("lib/crdt/tests/vectors")
}

/// Rejection vectors: docs/crdt-vectors.md, "Rejection". A separate
/// directory, so these do not change the count of lib/crdt/tests/vectors
/// that tests/l2_crdt.rs and `the_vector_directory_holds_exactly_the_listed_cases`
/// check.
fn reject_vectors_directory() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("lib/crdt/tests/reject-vectors")
}

/// Every rejection vector file, by name. A file added or removed must
/// change this list.
const REJECT_CASES: &[&str] = &[
    "seq-delete-target-is-map-op",
    "seq-insert-left-is-map-op",
    "seq-insert-rejected-chain",
    "seq-insert-right-buffered-before-map-op",
    "seq-insert-right-is-map-op",
    "seq-reject-duplicate-delivery",
    "seq-reject-mixed-with-concurrent-edits",
];

struct Vector {
    name: String,
    ops: Vec<Op>,
    devices: BTreeMap<String, Vec<usize>>,
    expected: Json,
    /// `expected.rejected`, if the vector has it: the ids that must end up
    /// rejected (docs/crdt-vectors.md, "Rejection").
    rejected: HashSet<Id>,
}

fn load(name: &str) -> Vector {
    let path = vectors_directory().join(format!("{name}.json"));
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    from_text(name, &text)
}

fn load_reject(name: &str) -> Vector {
    let path = reject_vectors_directory().join(format!("{name}.json"));
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    from_text(name, &text)
}

fn from_text(name: &str, text: &str) -> Vector {
    let root = json::parse(text).unwrap_or_else(|e| panic!("{name}: {e}"));
    let keys: Vec<&str> = root.members().iter().map(|(k, _)| k.as_str()).collect();
    assert_eq!(keys, ["description", "devices", "expected", "name", "ops", "v"], "{name}: top-level fields");
    assert_eq!(root.field("v").uint(), 1, "{name}: format version");
    assert_eq!(root.field("name").str(), name, "{name}: name matches the file name");
    assert!(!root.field("description").str().is_empty(), "{name}: description");
    let ops: Vec<Op> = root.field("ops").list().iter().map(parse_op).collect();
    let devices = root
        .field("devices")
        .members()
        .iter()
        .map(|(device, order)| {
            let order = order.list().iter().map(|i| i.uint() as usize).collect();
            (device.clone(), order)
        })
        .collect();
    let expected = root.field("expected").clone();
    let rejected = match expected.get("rejected") {
        Some(list) => list.list().iter().map(parse_id).collect(),
        None => HashSet::new(),
    };
    Vector { name: name.to_string(), ops, devices, expected, rejected }
}

/// The vector is well formed: ids are unique, every device receives every
/// op once, in a causal order, and every op agrees with its origin's state.
fn check_well_formed(vector: &Vector) {
    let name = &vector.name;
    let mut index: HashMap<&Id, usize> = HashMap::new();
    for (i, op) in vector.ops.iter().enumerate() {
        assert!(index.insert(op.id(), i).is_none(), "{name}: id {} used twice", op.id());
    }
    assert!(vector.devices.len() >= 2, "{name}: at least two devices");
    // What each op's origin had seen when it made the op: the ops ahead of
    // it in the origin's own delivery order.
    let seen_by_origin: Vec<Vec<usize>> = (0..vector.ops.len())
        .map(|i| {
            let origin = &vector.ops[i].id().replica;
            let order = vector
                .devices
                .get(origin)
                .unwrap_or_else(|| panic!("{name}: origin {origin} is not a device"));
            order.iter().copied().take_while(|&j| j != i).collect()
        })
        .collect();
    for (device, order) in &vector.devices {
        // Every op is received at least once. An op in `expected.rejected`
        // may be received more than once (a duplicate delivery, which
        // counts as seen, not re-rejected: docs/crdt.md Error handling item
        // 4); every other op is received exactly once.
        let mut counts: HashMap<usize, usize> = HashMap::new();
        for &i in order {
            *counts.entry(i).or_insert(0) += 1;
        }
        for i in 0..vector.ops.len() {
            let count = counts.get(&i).copied().unwrap_or(0);
            assert!(count >= 1, "{name}: {device} never receives op {}", vector.ops[i].id());
            assert!(
                count == 1 || vector.rejected.contains(vector.ops[i].id()),
                "{name}: {device} receives {} more than once, and it is not an expected rejection",
                vector.ops[i].id()
            );
        }
        let mut seen: HashMap<&Id, usize> = HashMap::new();
        let mut last_own: HashMap<&str, u64> = HashMap::new();
        for (position, &i) in order.iter().enumerate() {
            let op = &vector.ops[i];
            if seen.contains_key(op.id()) {
                // A duplicate delivery of a rejected op: already seen, and
                // exempt from the checks below (docs/crdt-vectors.md,
                // "Rejection").
                continue;
            }
            // An expected rejection may arrive before or after the ops it
            // names, on different devices: this is how a vector exercises
            // both the immediate rejection of an already-applied dependency
            // and the transitive rejection of a released, buffered one
            // (docs/crdt.md, Scope item 6.3.3). Every other op keeps full
            // causal delivery.
            if !vector.rejected.contains(op.id()) {
                for &j in &seen_by_origin[i] {
                    let earlier = vector.ops[j].id();
                    assert!(
                        seen.contains_key(earlier),
                        "{name}: {device} gets {} before {earlier}, which its origin had seen",
                        op.id()
                    );
                }
                for named in op.names() {
                    assert!(
                        seen.contains_key(named),
                        "{name}: {device} gets {} before {named}, which it names",
                        op.id()
                    );
                }
                let replica = op.id().replica.as_str();
                let counter = op.id().counter;
                assert!(
                    last_own.get(replica).is_none_or(|&c| c < counter),
                    "{name}: {device} gets {replica}'s ops out of order"
                );
                last_own.insert(replica, counter);
            }
            seen.insert(op.id(), position);
        }
    }
    // Each op's origin replica is a device; its state before the op is the
    // ops ahead of it in that device's order.
    for (i, op) in vector.ops.iter().enumerate() {
        let origin = &op.id().replica;
        let before: Vec<&Op> = seen_by_origin[i].iter().map(|&j| &vector.ops[j]).collect();
        let highest = before.iter().map(|o| o.id().counter).max().unwrap_or(0);
        assert!(op.id().counter > highest, "{name}: {} must have a counter above {highest}", op.id());
        // An expected rejection may name an id that is not a sequence
        // element at all (Scope item 6.3), so its origin-state visibility
        // is not checked here; docs/crdt-vectors.md, "Rejection".
        if vector.rejected.contains(op.id()) {
            continue;
        }
        let mut state = Fugue::default();
        // The right origin is checked against Fugue's order: RGA ignores
        // it. An earlier op that is itself an expected rejection never
        // became a sequence element, so it is left out of this trial state
        // too.
        for earlier in &before {
            if vector.rejected.contains(earlier.id()) {
                continue;
            }
            match earlier {
                Op::SeqInsert { id, left, right, value } => {
                    state.insert(id, left.as_ref(), right.as_ref(), value)
                }
                Op::SeqDelete { target, .. } => state.delete(target),
                _ => {}
            }
        }
        let elements = state.elements();
        let visible = |id: &Id| elements.iter().any(|e| e.id == *id && !e.deleted);
        match op {
            Op::SeqInsert { id, left, right, .. } => {
                if let Some(left) = left {
                    assert!(visible(left), "{name}: {id}'s left origin {left} is not visible at {origin}");
                }
                let start = match left {
                    None => 0,
                    Some(left) => elements.iter().position(|e| e.id == *left).unwrap() + 1,
                };
                let next = elements.get(start).map(|e| &e.id);
                assert_eq!(
                    next,
                    right.as_ref(),
                    "{name}: {id}'s right origin must be the element after its left origin at {origin}, tombstones included"
                );
            }
            Op::SeqDelete { id, target } => {
                assert!(visible(target), "{name}: {id} deletes {target}, which is not visible at {origin}")
            }
            _ => {}
        }
    }
}

/// Runs every device's order and returns the expected field as computed:
/// the reference decides `map`, `seq` and `rejected` the same way the
/// original 15 vectors' expected state was decided (crdt-vectors.md item 2:
/// "The expected states are its output, not hand-written").
fn compute(vector: &Vector) -> Json {
    let name = &vector.name;
    let mut states: Vec<(String, Json, Json, Json, Vec<Id>, usize)> = Vec::new();
    for (device, order) in &vector.devices {
        let mut replica = Device::default();
        for &i in order {
            replica.apply(&vector.ops[i]);
        }
        assert_eq!(replica.pending(), 0, "{name}: {device} still has ops buffered");
        states.push((
            device.clone(),
            replica.map.state(),
            replica.fugue.state(),
            replica.rga.state(),
            replica.rejected(),
            replica.pending(),
        ));
    }
    let (first, map, fugue, rga, rejected, _) = &states[0];
    for (device, other_map, other_fugue, other_rga, other_rejected, _) in &states[1..] {
        assert_eq!(map, other_map, "{name}: map on {first} and {device} diverge");
        assert_eq!(fugue, other_fugue, "{name}: Fugue on {first} and {device} diverge");
        assert_eq!(rga, other_rga, "{name}: RGA on {first} and {device} diverge");
        assert_eq!(rejected, other_rejected, "{name}: rejected ids on {first} and {device} diverge");
    }
    let mut expected = Vec::new();
    if vector.ops.iter().any(Op::is_map) {
        expected.push(("map".to_string(), map.clone()));
    }
    if vector.ops.iter().any(|op| !op.is_map()) {
        let seq = if fugue == rga {
            Json::Object(vec![("both".to_string(), fugue.clone())])
        } else {
            Json::Object(vec![("fugue".to_string(), fugue.clone()), ("rga".to_string(), rga.clone())])
        };
        expected.push(("seq".to_string(), seq));
    }
    if !rejected.is_empty() {
        expected.push(("rejected".to_string(), Json::List(rejected.iter().map(id_json).collect())));
    }
    Json::Object(expected)
}

#[test]
fn the_vector_directory_holds_exactly_the_listed_cases() {
    let mut found: Vec<String> = std::fs::read_dir(vectors_directory())
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    found.sort();
    let listed: Vec<String> = CASES.iter().map(|name| format!("{name}.json")).collect();
    assert_eq!(found, listed);
}

#[test]
fn every_device_order_converges_to_the_expected_state() {
    let mut failures = Vec::new();
    for name in CASES {
        let vector = load(name);
        check_well_formed(&vector);
        let computed = compute(&vector);
        // `both` is used exactly when Fugue and RGA agree; `compute` decides.
        if computed != vector.expected {
            failures.push(format!("{name}:\n  expected {}\n  computed {computed}", vector.expected));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn the_reject_vector_directory_holds_exactly_the_listed_cases() {
    let mut found: Vec<String> = std::fs::read_dir(reject_vectors_directory())
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    found.sort();
    let listed: Vec<String> = REJECT_CASES.iter().map(|name| format!("{name}.json")).collect();
    assert_eq!(found, listed);
}

/// Every rejection vector: every device order converges to the same map,
/// sequence and rejected set, docs/crdt.md Scope item 6.3.4 ("the result
/// does not depend on the order").
#[test]
fn every_device_order_converges_to_the_expected_rejections() {
    let mut failures = Vec::new();
    for name in REJECT_CASES {
        let vector = load_reject(name);
        assert!(!vector.rejected.is_empty(), "{name}: a rejection vector must declare expected.rejected");
        check_well_formed(&vector);
        let computed = compute(&vector);
        if computed != vector.expected {
            failures.push(format!("{name}:\n  expected {}\n  computed {computed}", vector.expected));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// b sees a1, then makes b2. Device c gets b2 first. b2 names no op, so only
/// full causal delivery refuses this order.
#[test]
#[should_panic(expected = "bad-causal: c gets b2 before a1, which its origin had seen")]
fn a_device_that_gets_an_op_before_its_origin_history_is_refused() {
    let vector = from_text(
        "bad-causal",
        r#"{"description": "x", "devices": {"a": [0, 1], "b": [0, 1], "c": [1, 0]},
            "expected": {"map": {"k": 2}}, "name": "bad-causal",
            "ops": [{"id": {"counter": 1, "replica": "a"}, "key": "k", "op": "map.set", "value": 1},
                    {"id": {"counter": 2, "replica": "b"}, "key": "k", "op": "map.set", "value": 2}],
            "v": 1}"#,
    );
    check_well_formed(&vector);
}

fn op_with_counter(counter: &str) -> Op {
    let text =
        format!(r#"{{"id": {{"counter": {counter}, "replica": "a"}}, "key": "k", "op": "map.delete"}}"#);
    parse_op(&json::parse(&text).unwrap())
}

#[test]
fn counters_run_from_one_to_two_to_the_53_minus_one() {
    assert_eq!(op_with_counter("1").id().counter, 1);
    assert_eq!(op_with_counter("9007199254740991").id().counter, MAX_COUNTER);
}

#[test]
#[should_panic(expected = "counter 0 is outside")]
fn a_zero_counter_is_refused() {
    op_with_counter("0");
}

#[test]
#[should_panic(expected = "counter 9007199254740992 is outside")]
fn a_counter_of_two_to_the_53_is_refused() {
    op_with_counter("9007199254740992");
}

#[test]
fn values_compare_by_structure_not_by_text() {
    assert_eq!(json::parse("[1, 2]").unwrap(), json::parse("[1,2.0]").unwrap());
    assert_eq!(json::parse(r#"{"a": 1, "b": 2}"#).unwrap(), json::parse(r#"{"b":2,"a":1}"#).unwrap());
    assert_ne!(json::parse("[1, 2]").unwrap(), json::parse("[2, 1]").unwrap());
    assert_ne!(json::parse("1").unwrap(), json::parse(r#""1""#).unwrap());
}

#[test]
fn replica_names_order_by_utf8_bytes() {
    let id = |replica: &str| Id { counter: 1, replica: replica.to_string() };
    assert!(id("B") < id("a") && id("a") < id("ab"));
    // U+FF5E is EF BD 9E in UTF-8 and FF5E in UTF-16; U+1F600 is F0 9F 98 80
    // in UTF-8 and D83D DE00 in UTF-16. UTF-8 puts U+1F600 last.
    assert!(id("\u{ff5e}") < id("\u{1f600}"));
}

// Foundry's fork vectors (lib/crdt/tests/fork-vectors.json: the `forks`,
// `multi_version`, `cuts`, `poison_cut` and `rejects` sections of
// crates/foundryos-id/tests/vectors/op.json at commit 44a9777e, signatures
// dropped), checked against the reference `resolve_fork`, `fork_proof`,
// `cut_of` and `rejected_by_cuts`. lib/crdt/tests/main.lsc checks
// `lsc/crdt` against the same file.

fn fork_vectors() -> Json {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("lib/crdt/tests/fork-vectors.json");
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    json::parse(&text).unwrap()
}

fn parse_ops(json: &Json) -> Vec<Op> {
    json.list().iter().map(parse_op).collect()
}

fn parse_ids(json: &Json) -> Vec<Id> {
    json.list().iter().map(parse_id).collect()
}

fn parse_indexes(json: &Json) -> Vec<usize> {
    json.list().iter().map(|i| i.uint() as usize).collect()
}

fn parse_proof(json: &Json) -> ForkProof {
    assert_eq!(json.field("op").str(), "fork.proof");
    let proof = fork_proof(&parse_op(json.field("a")), &parse_op(json.field("b"))).unwrap();
    assert_eq!(proof.id, parse_id(json.field("id")));
    // The vector lists `a` as the lower version already.
    assert_eq!(proof.a.op, parse_op(json.field("a")), "proof {}: a is the lower version", proof.id);
    proof
}

fn parse_proofs(json: &Json) -> Vec<ForkProof> {
    json.list().iter().map(parse_proof).collect()
}

fn versions_of(ops: &[Op]) -> Vec<Version> {
    ops.iter().map(version_of).collect()
}

fn resolution_json(versions: &[Version]) -> Json {
    resolve_fork(versions).unwrap().to_json()
}

#[test]
fn the_reference_sha256_matches_the_fips_examples() {
    use crdt::reference::{hex, sha256};
    assert_eq!(hex(&sha256(b"")), "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
    assert_eq!(hex(&sha256(b"abc")), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    assert_eq!(
        hex(&sha256(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq")),
        "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
    );
}

/// Each two-version fork: the hashes, the resolution in either version
/// order, and the proof's lower version.
#[test]
fn fork_vectors_resolve_like_foundry() {
    let root = fork_vectors();
    for fork in root.field("forks").list() {
        let name = fork.field("name").str();
        let versions = parse_ops(fork.field("versions"));
        let hashes: Vec<&str> = fork.field("hashes").list().iter().map(Json::str).collect();
        let computed: Vec<String> = versions.iter().map(op_hash).collect();
        assert_eq!(computed, hashes, "{name}: hashes");
        assert_eq!(resolution_json(&versions_of(&versions)), *fork.field("resolution"), "{name}: resolution");
        let mut reversed = versions.clone();
        reversed.reverse();
        assert_eq!(resolution_json(&versions_of(&reversed)), *fork.field("resolution"), "{name}: reversed");
        let proof = parse_proof(fork.field("proof"));
        let lower = hashes.iter().min().unwrap();
        assert_eq!(proof.a.hash, *lower, "{name}: the proof's a is the lower hash");
        assert!(resolve_fork(std::slice::from_ref(&proof.a)).is_err(), "{name}: one version is not a fork");
        assert!(fork_proof(&versions[0], &versions[0]).is_err(), "{name}: same bytes is not a proof");
    }
}

/// Three versions: the union's resolution, each pair's, and the resolution
/// after each proof of every arrival order.
#[test]
fn multi_version_vectors_resolve_like_foundry() {
    let root = fork_vectors();
    for case in root.field("multi_version").list() {
        let name = case.field("name").str();
        let versions = parse_ops(case.field("versions"));
        let hashes: Vec<&str> = case.field("hashes").list().iter().map(Json::str).collect();
        assert_eq!(versions.iter().map(op_hash).collect::<Vec<_>>(), hashes, "{name}: hashes");
        assert_eq!(resolution_json(&versions_of(&versions)), *case.field("resolution"), "{name}: union");
        let proofs = parse_proofs(case.field("proofs"));
        let pairs = case.field("pairs").list();
        let pair_resolutions = case.field("pair_resolutions").list();
        for (i, pair) in pairs.iter().enumerate() {
            let pair = parse_indexes(pair);
            let ops = [versions[pair[0]].clone(), versions[pair[1]].clone()];
            assert_eq!(resolution_json(&versions_of(&ops)), pair_resolutions[i], "{name}: pair {i}");
            let proof = fork_proof(&ops[0], &ops[1]).unwrap();
            assert_eq!(proof, proofs[i], "{name}: proof {i}");
        }
        for order in case.field("orders").list() {
            let arrival = parse_indexes(order.field("arrival"));
            let after = order.field("resolution_after_each").list();
            let mut held: Vec<Version> = Vec::new();
            for (step, &index) in arrival.iter().enumerate() {
                held.push(proofs[index].a.clone());
                held.push(proofs[index].b.clone());
                assert_eq!(resolution_json(&held), after[step], "{name}: order {arrival:?}, step {step}");
            }
            assert_eq!(crdt::reference::sort_versions(&held).len(), 3, "{name}: three versions held");
        }
    }
}

/// One arrival order of proofs over a log: the cut and the rejected set
/// after each proof.
fn check_cut_order(name: &str, order: &Json, log: &[Op], proofs: &[ForkProof], replica: &str) {
    let arrival = parse_indexes(order.field("arrival"));
    let cuts = parse_indexes(order.field("cut_after_each"));
    let rejected_after: Vec<Vec<Id>> =
        order.field("rejected_after_each").list().iter().map(parse_ids).collect();
    let mut so_far: Vec<ForkProof> = Vec::new();
    for (step, &index) in arrival.iter().enumerate() {
        so_far.push(proofs[index].clone());
        let forks = forks_of(&so_far);
        assert_eq!(
            cut_of(&forks, replica),
            Some(cuts[step] as u64),
            "{name}: order {arrival:?}, step {step}: cut"
        );
        let mut want = rejected_after[step].clone();
        want.sort();
        assert_eq!(
            rejected_by_cuts(&forks, log, true),
            want,
            "{name}: order {arrival:?}, step {step}: rejected"
        );
    }
}

#[test]
fn cut_vectors_reject_like_foundry() {
    let root = fork_vectors();
    let cuts = root.field("cuts");
    let log = parse_ops(cuts.field("log"));
    let proofs = parse_proofs(cuts.field("proofs"));
    let replica = cuts.field("replica").str();
    assert_eq!(cut_of(&forks_of(&proofs), replica), Some(cuts.field("cut").uint()), "cuts: cut");
    let mut want = parse_ids(cuts.field("rejected"));
    want.sort();
    assert_eq!(rejected_by_cuts(&forks_of(&proofs), &log, true), want, "cuts: rejected");
    for order in cuts.field("orders").list() {
        check_cut_order("cuts", order, &log, &proofs, replica);
    }
}

#[test]
fn poison_cut_vectors_reject_like_foundry() {
    let root = fork_vectors();
    let poison = root.field("poison_cut");
    let log = parse_ops(poison.field("log"));
    let proofs = parse_proofs(poison.field("proofs"));
    let replica = poison.field("replica").str();
    let forks = forks_of(&proofs);
    assert_eq!(cut_of(&forks, replica), Some(poison.field("cut").uint()), "poison_cut: cut");
    let mut want = parse_ids(poison.field("rejected"));
    want.sort();
    assert_eq!(rejected_by_cuts(&forks, &log, true), want, "poison_cut: rejected");
    let mut cut_only = parse_ids(poison.field("rejected_cut_only"));
    cut_only.sort();
    assert_eq!(rejected_by_cuts(&forks, &log, false), cut_only, "poison_cut: rejected by the cut alone");
    let resolutions = poison.field("resolutions").list();
    for (i, proof) in proofs.iter().enumerate() {
        assert_eq!(resolution_json(&forks[&proof.id]), resolutions[i], "poison_cut: resolution {i}");
    }
    assert!(
        matches!(resolve_fork(&forks[&proofs[1].id]), Ok(ForkResolution::Poison { .. })),
        "poison_cut: the second proof is poison"
    );
    for order in poison.field("orders").list() {
        check_cut_order("poison_cut", order, &log, &proofs, replica);
    }
    let proof_only = poison.field("proof_only");
    let only_log = parse_ops(proof_only.field("log"));
    assert_eq!(only_log.len() + 2, log.len(), "proof_only: the log without the forked id's versions");
    assert_eq!(rejected_by_cuts(&forks, &only_log, true), want, "proof_only: rejected");
    for order in proof_only.field("orders").list() {
        check_cut_order("proof_only", order, &only_log, &proofs, replica);
    }
}

#[test]
fn a_proof_rejects_the_forked_replicas_later_counters() {
    let root = fork_vectors();
    let rejects = root.field("rejects");
    let fork_name = rejects.field("fork").str();
    let fork = root.field("forks").list().iter().find(|f| f.field("name").str() == fork_name).unwrap();
    let versions = parse_ops(fork.field("versions"));
    let proof = fork_proof(&versions[0], &versions[1]).unwrap();
    for case in rejects.field("cases").list() {
        let id = parse_id(case.field("id"));
        let want = matches!(case.field("rejected"), Json::Bool(true));
        assert_eq!(proof.rejects(&id), want, "rejects: {id}");
    }
}

#[test]
fn the_reader_refuses_duplicate_keys_and_lone_surrogates() {
    assert!(json::parse(r#"{"a":1,"a":2}"#).is_err());
    let op = r#"{"id": {"counter": 1, "replica": "a"}, "key": "k", "key": "j", "op": "map.delete"}"#;
    assert!(json::parse(op).is_err(), "an op object with a duplicate key is invalid");
    assert_eq!(json::parse(r#""\uff5e""#).unwrap(), Json::String("\u{ff5e}".to_string()));
    assert!(json::parse(r#""\ud800""#).is_err());
    assert!(json::parse("01").is_err());
    assert_eq!(json::parse(r#""\ud83d\ude00""#).unwrap(), Json::String("😀".to_string()));
}
