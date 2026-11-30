//! Reference implementations for the CRDT vectors: an LWW map, Fugue and
//! RGA. The operation format is in docs/crdt-vectors.md. These are test
//! oracles, written for clarity, not speed.
use super::json::Json;
use std::collections::{BTreeMap, HashMap};

/// A Lamport timestamp. The derived order compares `counter` first, then
/// `replica` as bytes (Rust's `String` order is byte order).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Id {
    pub counter: u64,
    pub replica: String,
}

impl std::fmt::Display for Id {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}{}", self.replica, self.counter)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Op {
    MapSet { id: Id, key: String, value: Json },
    MapDelete { id: Id, key: String },
    SeqInsert { id: Id, left: Option<Id>, right: Option<Id>, value: Json },
    SeqDelete { id: Id, target: Id },
}

impl Op {
    pub fn id(&self) -> &Id {
        match self {
            Op::MapSet { id, .. } | Op::MapDelete { id, .. } => id,
            Op::SeqInsert { id, .. } | Op::SeqDelete { id, .. } => id,
        }
    }

    /// The ops this op names. Causal delivery puts each of them first.
    pub fn names(&self) -> Vec<&Id> {
        match self {
            Op::SeqInsert { left, right, .. } => left.iter().chain(right.iter()).collect(),
            Op::SeqDelete { target, .. } => vec![target],
            _ => Vec::new(),
        }
    }

    pub fn is_map(&self) -> bool {
        matches!(self, Op::MapSet { .. } | Op::MapDelete { .. })
    }
}

/// The greatest counter: 2^53 - 1, the largest integer a JavaScript number
/// holds exactly.
pub const MAX_COUNTER: u64 = (1 << 53) - 1;

pub fn parse_id(json: &Json) -> Id {
    assert_eq!(json.members().len(), 2, "an id has exactly `counter` and `replica`: {json}");
    let counter = json.field("counter").uint();
    assert!((1..=MAX_COUNTER).contains(&counter), "counter {counter} is outside 1 to 2^53 - 1");
    Id { counter, replica: json.field("replica").str().to_string() }
}

fn parse_origin(json: &Json) -> Option<Id> {
    match json {
        Json::Null => None,
        other => Some(parse_id(other)),
    }
}

pub fn parse_op(json: &Json) -> Op {
    let id = parse_id(json.field("id"));
    let (op, fields): (Op, usize) = match json.field("op").str() {
        "map.set" => (
            Op::MapSet { id, key: json.field("key").str().to_string(), value: json.field("value").clone() },
            4,
        ),
        "map.delete" => (Op::MapDelete { id, key: json.field("key").str().to_string() }, 3),
        "seq.insert" => (
            Op::SeqInsert {
                id,
                left: parse_origin(json.field("left")),
                right: parse_origin(json.field("right")),
                value: json.field("value").clone(),
            },
            5,
        ),
        "seq.delete" => (Op::SeqDelete { id, target: parse_id(json.field("target")) }, 3),
        other => panic!("unknown op `{other}`"),
    };
    assert_eq!(json.members().len(), fields, "unexpected fields in {json}");
    op
}

/// Last writer wins per key, by id order. A delete is a tombstone.
#[derive(Default)]
pub struct LwwMap {
    entries: BTreeMap<String, (Id, Option<Json>)>,
}

impl LwwMap {
    pub fn apply(&mut self, id: &Id, key: &str, value: Option<&Json>) {
        match self.entries.get(key) {
            Some((current, _)) if current >= id => {}
            _ => {
                self.entries.insert(key.to_string(), (id.clone(), value.cloned()));
            }
        }
    }

    pub fn state(&self) -> Json {
        Json::Object(
            self.entries
                .iter()
                .filter_map(|(key, (_, value))| value.as_ref().map(|v| (key.clone(), v.clone())))
                .collect(),
        )
    }
}

/// One element of a sequence, in list order, tombstones included.
pub struct Element {
    pub id: Id,
    pub value: Json,
    pub deleted: bool,
}

struct Item {
    value: Json,
    deleted: bool,
}

/// Behaviour both sequence CRDTs share: an element table and tombstones.
pub trait Sequence {
    fn insert(&mut self, id: &Id, left: Option<&Id>, right: Option<&Id>, value: &Json);
    fn delete(&mut self, target: &Id);
    /// The whole list in order, tombstones included.
    fn elements(&self) -> Vec<Element>;

    fn state(&self) -> Json {
        Json::List(self.elements().into_iter().filter(|e| !e.deleted).map(|e| e.value).collect())
    }
}

fn sorted_descending(ids: &mut [Id]) {
    ids.sort_by(|a, b| b.cmp(a));
}

/// RGA as a tree: each element is a child of its left origin (the root for
/// `null`). Siblings are ordered by id, greatest first. The list is the
/// pre-order traversal. `right` is ignored.
#[derive(Default)]
pub struct Rga {
    items: HashMap<Id, Item>,
    children: HashMap<Option<Id>, Vec<Id>>,
}

impl Rga {
    fn walk(&self, parent: Option<&Id>, out: &mut Vec<Element>) {
        for child in self.children.get(&parent.cloned()).map(Vec::as_slice).unwrap_or_default() {
            let item = &self.items[child];
            out.push(Element { id: child.clone(), value: item.value.clone(), deleted: item.deleted });
            self.walk(Some(child), out);
        }
    }
}

impl Sequence for Rga {
    fn insert(&mut self, id: &Id, left: Option<&Id>, _right: Option<&Id>, value: &Json) {
        if let Some(left) = left {
            assert!(self.items.contains_key(left), "RGA: {id} arrived before its left origin {left}");
        }
        assert!(!self.items.contains_key(id), "RGA: {id} inserted twice");
        self.items.insert(id.clone(), Item { value: value.clone(), deleted: false });
        let siblings = self.children.entry(left.cloned()).or_default();
        siblings.push(id.clone());
        sorted_descending(siblings);
    }

    fn delete(&mut self, target: &Id) {
        self.items.get_mut(target).unwrap_or_else(|| panic!("RGA: delete of unknown {target}")).deleted =
            true;
    }

    fn elements(&self) -> Vec<Element> {
        let mut out = Vec::new();
        self.walk(None, &mut out);
        out
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Side {
    Left,
    Right,
}

/// Fugue (Weidner and Kleppmann, arXiv 2305.00583, Algorithm 1). Each
/// element is a left or right child of one parent. The list is the in-order
/// traversal: left children, the element, right children. Same-side
/// siblings are ordered by id, greatest first (the paper uses ascending ID
/// order; see docs/crdt-vectors.md).
///
/// The op carries `left` and `right` rather than parent and side. The
/// receiver recovers the side: at the origin, `right` is a descendant of
/// `left` exactly when `left` had right children, so the new element is a
/// left child of `right`; otherwise it is a right child of `left`.
#[derive(Default)]
pub struct Fugue {
    items: HashMap<Id, Item>,
    parents: HashMap<Id, Option<Id>>,
    children: HashMap<(Option<Id>, Side), Vec<Id>>,
}

impl Fugue {
    /// Whether `node` lies in the subtree of `ancestor` (`None` is the root).
    fn descends_from(&self, node: &Id, ancestor: Option<&Id>) -> bool {
        let Some(ancestor) = ancestor else { return true };
        let mut current = self.parents[node].as_ref();
        while let Some(parent) = current {
            if parent == ancestor {
                return true;
            }
            current = self.parents[parent].as_ref();
        }
        false
    }

    fn walk(&self, node: Option<&Id>, out: &mut Vec<Element>) {
        let key = |side| (node.cloned(), side);
        for child in self.children.get(&key(Side::Left)).map(Vec::as_slice).unwrap_or_default() {
            self.walk(Some(child), out);
        }
        if let Some(id) = node {
            let item = &self.items[id];
            out.push(Element { id: id.clone(), value: item.value.clone(), deleted: item.deleted });
        }
        for child in self.children.get(&key(Side::Right)).map(Vec::as_slice).unwrap_or_default() {
            self.walk(Some(child), out);
        }
    }
}

impl Sequence for Fugue {
    fn insert(&mut self, id: &Id, left: Option<&Id>, right: Option<&Id>, value: &Json) {
        for origin in left.iter().chain(right.iter()) {
            assert!(self.items.contains_key(*origin), "Fugue: {id} arrived before its origin {origin}");
        }
        assert!(!self.items.contains_key(id), "Fugue: {id} inserted twice");
        let (parent, side) = match right {
            Some(right) if self.descends_from(right, left) => (Some(right.clone()), Side::Left),
            _ => (left.cloned(), Side::Right),
        };
        self.items.insert(id.clone(), Item { value: value.clone(), deleted: false });
        self.parents.insert(id.clone(), parent.clone());
        let siblings = self.children.entry((parent, side)).or_default();
        siblings.push(id.clone());
        sorted_descending(siblings);
    }

    fn delete(&mut self, target: &Id) {
        self.items.get_mut(target).unwrap_or_else(|| panic!("Fugue: delete of unknown {target}")).deleted =
            true;
    }

    fn elements(&self) -> Vec<Element> {
        let mut out = Vec::new();
        self.walk(None, &mut out);
        out
    }
}

/// What an id resolved to, once its op has been settled (docs/crdt.md,
/// Scope item 6.3 and Error handling item 6.3).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Resolution {
    /// A `SeqInsert` that applied: a real member of the sequence.
    SequenceElement,
    /// An applied `MapSet`, `MapDelete` or `SeqDelete`: never a sequence
    /// member.
    NotSequenceElement,
    /// The op was rejected.
    Rejected,
}

/// One device: a map and both sequence CRDTs, fed the same ops, with the
/// buffering and rejection of docs/crdt.md Scope items 6.2 and 6.3. An op
/// whose `left`, `right` or `target` has not resolved yet is buffered; when
/// that id resolves, the buffered op is settled again.
#[derive(Default)]
pub struct Device {
    pub map: LwwMap,
    pub fugue: Fugue,
    pub rga: Rga,
    resolved: HashMap<Id, Resolution>,
    pending: HashMap<Id, Op>,
    waiting_on: HashMap<Id, Vec<Id>>,
}

impl Device {
    /// Applies `op`. A duplicate — an id already applied, buffered or
    /// rejected — changes nothing (docs/crdt.md, Error handling item 4 and
    /// Scope item 6.3.1).
    pub fn apply(&mut self, op: &Op) {
        let id = op.id().clone();
        if self.resolved.contains_key(&id) || self.pending.contains_key(&id) {
            return;
        }
        self.settle(op.clone());
    }

    /// The op's dependencies, in the order docs/crdt.md checks them: `left`,
    /// then `right`, or `target`.
    fn dependencies(op: &Op) -> Vec<Id> {
        match op {
            Op::SeqInsert { left, right, .. } => left.iter().chain(right.iter()).cloned().collect(),
            Op::SeqDelete { target, .. } => vec![target.clone()],
            Op::MapSet { .. } | Op::MapDelete { .. } => Vec::new(),
        }
    }

    /// Resolves `op`: applies it, buffers it under its first unresolved
    /// dependency, or rejects it. Scope item 6.3: an op is rejected if its
    /// first dependency that is not a sequence element is an applied op or
    /// a rejected op.
    fn settle(&mut self, op: Op) {
        let id = op.id().clone();
        for dep in Self::dependencies(&op) {
            match self.resolved.get(&dep).copied() {
                None => {
                    self.pending.insert(id.clone(), op);
                    self.waiting_on.entry(dep).or_default().push(id);
                    return;
                }
                Some(Resolution::SequenceElement) => continue,
                Some(Resolution::NotSequenceElement | Resolution::Rejected) => {
                    self.finish(id, Resolution::Rejected);
                    return;
                }
            }
        }
        let resolution = match &op {
            Op::MapSet { key, value, .. } => {
                self.map.apply(&id, key, Some(value));
                Resolution::NotSequenceElement
            }
            Op::MapDelete { key, .. } => {
                self.map.apply(&id, key, None);
                Resolution::NotSequenceElement
            }
            Op::SeqInsert { left, right, value, .. } => {
                self.fugue.insert(&id, left.as_ref(), right.as_ref(), value);
                self.rga.insert(&id, left.as_ref(), right.as_ref(), value);
                Resolution::SequenceElement
            }
            Op::SeqDelete { target, .. } => {
                self.fugue.delete(target);
                self.rga.delete(target);
                Resolution::NotSequenceElement
            }
        };
        self.finish(id, resolution);
    }

    /// Records `id`'s resolution and settles again everything that was
    /// waiting on it (docs/crdt.md, Scope item 6.3.2: transitive rejection).
    fn finish(&mut self, id: Id, resolution: Resolution) {
        self.resolved.insert(id.clone(), resolution);
        if let Some(waiters) = self.waiting_on.remove(&id) {
            for waiter in waiters {
                if let Some(op) = self.pending.remove(&waiter) {
                    self.settle(op);
                }
            }
        }
    }

    /// The rejected ids, sorted.
    pub fn rejected(&self) -> Vec<Id> {
        let mut ids: Vec<Id> = self
            .resolved
            .iter()
            .filter(|(_, resolution)| **resolution == Resolution::Rejected)
            .map(|(id, _)| id.clone())
            .collect();
        ids.sort();
        ids
    }

    /// The number of ops still buffered.
    pub fn pending(&self) -> usize {
        self.pending.len()
    }
}

// Signed CRDT ops (docs/identity/formats.md, "Signed CRDT ops", in
// a separate, private repository at commit 44a9777e): the canonical text and hash of
// an op, the version set of a forked id, its resolution (`resolve.rs`),
// the proof (`fork.rs`) and the cut (`cut.rs`). Test oracles for
// lib/crdt/fork.lsc, checked against the reference implementation's vectors in
// tests/crdt_vectors.rs.

/// SHA-256 (FIPS 180-4). The crate keeps no outside dependencies, so the
/// test carries its own.
pub fn sha256(message: &[u8]) -> [u8; 32] {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
        0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
        0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
        0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
        0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
        0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
        0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
    ];
    let mut state: [u32; 8] =
        [0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19];
    let mut padded = message.to_vec();
    padded.push(0x80);
    while padded.len() % 64 != 56 {
        padded.push(0);
    }
    padded.extend_from_slice(&((message.len() as u64) * 8).to_be_bytes());
    for block in padded.chunks(64) {
        let mut w = [0u32; 64];
        for (i, word) in block.chunks(4).enumerate() {
            w[i] = u32::from_be_bytes([word[0], word[1], word[2], word[3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = state;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ (!e & g);
            let t1 = h.wrapping_add(s1).wrapping_add(ch).wrapping_add(K[i]).wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            h = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        for (slot, value) in state.iter_mut().zip([a, b, c, d, e, f, g, h]) {
            *slot = slot.wrapping_add(value);
        }
    }
    let mut out = [0u8; 32];
    for (i, word) in state.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&word.to_be_bytes());
    }
    out
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// A JCS string (RFC 8785 section 3.2.2.2): `\b \f \n \r \t \" \\`, other
/// controls as lowercase `\u00xx`, everything else as is.
fn jcs_string(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// RFC 8785 JCS of a value: members sorted by UTF-16 code units, no
/// whitespace. Numbers keep an integer's digits; a fraction or exponent
/// goes through `f64`'s shortest round-trip form, which agrees with JCS
/// for the magnitudes the vectors hold.
pub fn jcs(json: &Json) -> String {
    match json {
        Json::Null => "null".to_string(),
        Json::Bool(b) => b.to_string(),
        Json::Number(text) => {
            if text.bytes().all(|b| b.is_ascii_digit() || b == b'-') {
                text.clone()
            } else {
                let value: f64 = text.parse().unwrap();
                if value.fract() == 0.0 && value.abs() < 1e21 {
                    format!("{}", value as i64)
                } else {
                    value.to_string()
                }
            }
        }
        Json::String(s) => jcs_string(s),
        Json::List(items) => format!("[{}]", items.iter().map(jcs).collect::<Vec<_>>().join(",")),
        Json::Object(members) => {
            let mut sorted: Vec<&(String, Json)> = members.iter().collect();
            sorted.sort_by(|a, b| {
                a.0.encode_utf16().collect::<Vec<u16>>().cmp(&b.0.encode_utf16().collect::<Vec<u16>>())
            });
            let body: Vec<String> =
                sorted.iter().map(|(key, value)| format!("{}:{}", jcs_string(key), jcs(value))).collect();
            format!("{{{}}}", body.join(","))
        }
    }
}

fn id_canonical(id: &Id) -> String {
    format!("{{\"counter\":{},\"replica\":{}}}", id.counter, jcs_string(&id.replica))
}

fn origin_canonical(id: Option<&Id>) -> String {
    id.map(id_canonical).unwrap_or_else(|| "null".to_string())
}

/// `Op::canonical`: the JCS text of the op's typed fields, in field order
/// (lib/crdt/hash.lsc `opCanonical`).
pub fn canonical(op: &Op) -> String {
    match op {
        Op::MapSet { id, key, value } => format!(
            "{{\"id\":{},\"key\":{},\"op\":\"map.set\",\"value\":{}}}",
            id_canonical(id),
            jcs_string(key),
            jcs(value)
        ),
        Op::MapDelete { id, key } => {
            format!("{{\"id\":{},\"key\":{},\"op\":\"map.delete\"}}", id_canonical(id), jcs_string(key))
        }
        Op::SeqInsert { id, left, right, value } => format!(
            "{{\"id\":{},\"left\":{},\"op\":\"seq.insert\",\"right\":{},\"value\":{}}}",
            id_canonical(id),
            origin_canonical(left.as_ref()),
            origin_canonical(right.as_ref()),
            jcs(value)
        ),
        Op::SeqDelete { id, target } => format!(
            "{{\"id\":{},\"op\":\"seq.delete\",\"target\":{}}}",
            id_canonical(id),
            id_canonical(target)
        ),
    }
}

/// `op_hash`: lowercase hex SHA-256 of the canonical text.
pub fn op_hash(op: &Op) -> String {
    hex(&sha256(canonical(op).as_bytes()))
}

/// One version of an id: an op with its canonical text and hash.
#[derive(Clone, Debug, PartialEq)]
pub struct Version {
    pub op: Op,
    pub hash: String,
    pub canonical: String,
}

pub fn version_of(op: &Op) -> Version {
    let canonical = canonical(op);
    Version { op: op.clone(), hash: hex(&sha256(canonical.as_bytes())), canonical }
}

/// Version order (hash, then canonical text), repeated texts dropped.
pub fn sort_versions(versions: &[Version]) -> Vec<Version> {
    let mut sorted = versions.to_vec();
    sorted.sort_by(|a, b| (&a.hash, &a.canonical).cmp(&(&b.hash, &b.canonical)));
    sorted.dedup_by(|a, b| a.canonical == b.canonical);
    sorted
}

/// What a set of versions resolves to (formats.md, "What a device does
/// with a proof"; the reference implementation's `resolve.rs`).
#[derive(Clone, Debug, PartialEq)]
pub enum ForkResolution {
    MapWinner { winner: String, needs_rebuild_if_applied: Vec<String> },
    SeqValueWinner { winner: String, replace_if_applied: Vec<String> },
    SeqHide { left: Option<Id>, right: Option<Id>, needs_rebuild_if_applied: Vec<String> },
    SeqDeleteAll { targets: Vec<Id> },
    Poison { hashes: Vec<String> },
}

impl ForkResolution {
    /// The vector form: `{"rule": ..., <fields>}`, ids as vector ids.
    pub fn to_json(&self) -> Json {
        let strings = |list: &[String]| Json::List(list.iter().map(|s| Json::String(s.clone())).collect());
        let origin = |id: &Option<Id>| id.as_ref().map(id_json).unwrap_or(Json::Null);
        let rule = |name: &str| ("rule".to_string(), Json::String(name.to_string()));
        Json::Object(match self {
            ForkResolution::MapWinner { winner, needs_rebuild_if_applied } => vec![
                rule("map-winner"),
                ("winner".to_string(), Json::String(winner.clone())),
                ("needs_rebuild_if_applied".to_string(), strings(needs_rebuild_if_applied)),
            ],
            ForkResolution::SeqValueWinner { winner, replace_if_applied } => vec![
                rule("seq-value-winner"),
                ("winner".to_string(), Json::String(winner.clone())),
                ("replace_if_applied".to_string(), strings(replace_if_applied)),
            ],
            ForkResolution::SeqHide { left, right, needs_rebuild_if_applied } => vec![
                rule("seq-hide"),
                ("left".to_string(), origin(left)),
                ("right".to_string(), origin(right)),
                ("needs_rebuild_if_applied".to_string(), strings(needs_rebuild_if_applied)),
            ],
            ForkResolution::SeqDeleteAll { targets } => vec![
                rule("seq-delete-all"),
                ("targets".to_string(), Json::List(targets.iter().map(id_json).collect())),
            ],
            ForkResolution::Poison { hashes } => {
                vec![rule("poison"), ("hashes".to_string(), strings(hashes))]
            }
        })
    }
}

/// An id as the vector format writes it: `{"counter": N, "replica": "X"}`.
pub fn id_json(id: &Id) -> Json {
    Json::Object(vec![
        ("counter".to_string(), Json::Number(id.counter.to_string())),
        ("replica".to_string(), Json::String(id.replica.clone())),
    ])
}

/// `resolve.rs`: resolve every version seen for one id. Order and repeats
/// in `versions` do not matter.
pub fn resolve_fork(versions: &[Version]) -> Result<ForkResolution, String> {
    let set = sort_versions(versions);
    let [lowest, rest @ ..] = set.as_slice() else {
        return Err("same bytes: a fork needs two versions".to_string());
    };
    if rest.is_empty() {
        return Err("same bytes: a fork needs two versions".to_string());
    }
    for other in rest {
        if other.op.id().replica != lowest.op.id().replica {
            return Err(format!("different replica: {} and {}", other.op.id(), lowest.op.id()));
        }
        if other.op.id().counter != lowest.op.id().counter {
            return Err(format!("different id: {} and {}", other.op.id(), lowest.op.id()));
        }
    }
    let hashes = |list: &[Version]| list.iter().map(|v| v.hash.clone()).collect::<Vec<_>>();
    if set.iter().all(|v| v.op.is_map()) {
        return Ok(ForkResolution::MapWinner {
            winner: lowest.hash.clone(),
            needs_rebuild_if_applied: hashes(rest),
        });
    }
    if let Op::SeqInsert { left, right, .. } = &lowest.op
        && set.iter().all(|v| matches!(v.op, Op::SeqInsert { .. }))
    {
        let moved: Vec<String> = rest
            .iter()
            .filter(|v| match &v.op {
                Op::SeqInsert { left: l, right: r, .. } => l != left || r != right,
                _ => false,
            })
            .map(|v| v.hash.clone())
            .collect();
        if moved.is_empty() {
            return Ok(ForkResolution::SeqValueWinner {
                winner: lowest.hash.clone(),
                replace_if_applied: hashes(rest),
            });
        }
        return Ok(ForkResolution::SeqHide {
            left: left.clone(),
            right: right.clone(),
            needs_rebuild_if_applied: moved,
        });
    }
    if set.iter().all(|v| matches!(v.op, Op::SeqDelete { .. })) {
        let targets = set
            .iter()
            .filter_map(|v| match &v.op {
                Op::SeqDelete { target, .. } => Some(target.clone()),
                _ => None,
            })
            .collect();
        return Ok(ForkResolution::SeqDeleteAll { targets });
    }
    Ok(ForkResolution::Poison { hashes: hashes(&set) })
}

/// Two versions of one id, `a` the lower (`fork.rs`). Signatures are the
/// caller's business here: the vectors' proofs were verified by the
/// reference implementation.
#[derive(Clone, Debug, PartialEq)]
pub struct ForkProof {
    pub id: Id,
    pub a: Version,
    pub b: Version,
}

impl ForkProof {
    /// Whether this proof alone rejects `id`: the forked replica's op with
    /// a greater counter.
    pub fn rejects(&self, id: &Id) -> bool {
        id.replica == self.id.replica && id.counter > self.id.counter
    }
}

pub fn fork_proof(x: &Op, y: &Op) -> Result<ForkProof, String> {
    if x.id() != y.id() {
        return Err(format!("different id: {} and {}", x.id(), y.id()));
    }
    let sorted = sort_versions(&[version_of(x), version_of(y)]);
    let [a, b] = sorted.as_slice() else {
        return Err(format!("same bytes: {}", x.id()));
    };
    Ok(ForkProof { id: x.id().clone(), a: a.clone(), b: b.clone() })
}

/// The version set a list of proofs holds, by forked id.
pub fn forks_of(proofs: &[ForkProof]) -> BTreeMap<Id, Vec<Version>> {
    let mut out: BTreeMap<Id, Vec<Version>> = BTreeMap::new();
    for proof in proofs {
        let versions = out.entry(proof.id.clone()).or_default();
        versions.push(proof.a.clone());
        versions.push(proof.b.clone());
        *versions = sort_versions(versions);
    }
    out
}

/// Every replica's cut: its lowest forked counter.
pub fn cuts_of(forks: &BTreeMap<Id, Vec<Version>>) -> BTreeMap<String, u64> {
    let mut cuts: BTreeMap<String, u64> = BTreeMap::new();
    for id in forks.keys() {
        let cut = cuts.entry(id.replica.clone()).or_insert(id.counter);
        *cut = (*cut).min(id.counter);
    }
    cuts
}

pub fn cut_of(forks: &BTreeMap<Id, Vec<Version>>, replica: &str) -> Option<u64> {
    cuts_of(forks).get(replica).copied()
}

/// `cut.rs`'s `rejected_with_poison`, or with `poison` false its
/// `rejected`: the sorted ids of every op in `log` above its replica's
/// cut, every poisoned id at a cut, and every op that names one of those,
/// transitively, judged by id.
pub fn rejected_by_cuts(forks: &BTreeMap<Id, Vec<Version>>, log: &[Op], poison: bool) -> Vec<Id> {
    let cuts = cuts_of(forks);
    let above = |id: &Id| cuts.get(&id.replica).is_some_and(|cut| id.counter > *cut);
    let mut poisoned: std::collections::BTreeSet<Id> = std::collections::BTreeSet::new();
    if poison {
        for (id, versions) in forks {
            if cuts.get(&id.replica) == Some(&id.counter)
                && matches!(resolve_fork(versions), Ok(ForkResolution::Poison { .. }))
            {
                poisoned.insert(id.clone());
            }
        }
    }
    let mut sorted: Vec<&Op> = log.iter().collect();
    sorted.sort_by(|a, b| a.id().cmp(b.id()));
    let mut out: std::collections::BTreeSet<Id> = std::collections::BTreeSet::new();
    for op in sorted {
        let rejected = |id: &Id| poisoned.contains(id) || above(id) || out.contains(id);
        if rejected(op.id()) || op.names().into_iter().any(rejected) {
            out.insert(op.id().clone());
        }
    }
    out.extend(poisoned);
    out.into_iter().collect()
}
